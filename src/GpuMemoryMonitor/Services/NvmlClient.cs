using System.Runtime.InteropServices;
using System.Text;

namespace GpuMemoryMonitor.Services;

/// <summary>Reads the first NVIDIA device's telemetry and fallback process list through NVML.</summary>
internal sealed partial class NvmlClient : IDisposable
{
    private const int NvmlSuccess = 0;
    private const int NvmlErrorInsufficientSize = 7;
    private const uint GpuTemperatureSensor = 0;
    private const uint PowerInstantField = 186; // NVML_FI_DEV_POWER_INSTANT
    private const int UnsignedIntValueType = 1; // NVML_VALUE_TYPE_UNSIGNED_INT
    private const int MaxProcessReadRetries = 3;

    private readonly IntPtr _device;
    private readonly IntPtr _library;
    private readonly string _deviceName;
    private bool _initialized;
    private bool _memoryV2Missing;
    private bool _powerFieldMissing;
    private bool _legacyPowerMissing;

    public bool HasPowerSupport => !(_powerFieldMissing && _legacyPowerMissing);

    private NvmlClient(IntPtr device, IntPtr library, string deviceName, bool initialized)
    {
        _device = device;
        _library = library;
        _deviceName = deviceName;
        _initialized = initialized;
    }

    public static NvmlClient? TryCreate()
    {
        if (!NativeLibrary.TryLoad("nvml.dll", out var library))
        {
            return null;
        }

        try
        {
            var status = NvmlInitV2();
            if (status != NvmlSuccess)
            {
                NativeLibrary.Free(library);
                return null;
            }

            if (NvmlDeviceGetCountV2(out var count) != NvmlSuccess || count == 0 ||
                NvmlDeviceGetHandleByIndexV2(0, out var device) != NvmlSuccess)
            {
                NvmlShutdown();
                NativeLibrary.Free(library);
                return null;
            }

            var name = ReadDeviceName(device) ?? "NVIDIA GPU";
            return new NvmlClient(device, library, name, initialized: true);
        }
        catch (EntryPointNotFoundException)
        {
            NativeLibrary.Free(library);
            return null;
        }
    }

    private static string? ReadDeviceName(IntPtr device)
    {
        unsafe
        {
            byte* buffer = stackalloc byte[96];
            if (NvmlDeviceGetName(device, buffer, 96) != NvmlSuccess)
            {
                return null;
            }

            var length = 0;
            while (length < 96 && buffer[length] != 0)
            {
                length++;
            }

            return length > 0 ? Encoding.ASCII.GetString(buffer, length) : null;
        }
    }

    public DeviceSnapshot Sample()
    {
        ulong total = 0;
        ulong used = 0;
        ulong reserved = 0;

        if (!TryReadMemoryV2(out total, out used, out reserved) &&
            NvmlDeviceGetMemoryInfo(_device, out var memory) == NvmlSuccess)
        {
            total = memory.Total;
            used = memory.Used;
        }

        int? temperature = NvmlDeviceGetTemperature(_device, GpuTemperatureSensor, out var degrees) == NvmlSuccess
            ? (int)degrees
            : null;

        int? gpuUtilization = NvmlDeviceGetUtilizationRates(_device, out var util) == NvmlSuccess
            ? (int)util.Gpu
            : null;

        double? powerLimitWatts = NvmlDeviceGetEnforcedPowerLimit(_device, out var limitMw) == NvmlSuccess && limitMw > 0
            ? limitMw / 1000d
            : null;

        int? fanSpeedPercent = NvmlDeviceGetFanSpeed(_device, out var fan) == NvmlSuccess
            ? (int)fan
            : null;

        return new DeviceSnapshot(_deviceName, total, used, reserved, temperature, gpuUtilization, powerLimitWatts, fanSpeedPercent);
    }

    private bool TryReadMemoryV2(out ulong total, out ulong used, out ulong reserved)
    {
        total = 0;
        used = 0;
        reserved = 0;
        if (_memoryV2Missing)
        {
            return false;
        }

        try
        {
            var memory = new NvmlMemoryInfoV2
            {
                Version = (uint)(Marshal.SizeOf<NvmlMemoryInfoV2>() | (2u << 24))
            };
            if (NvmlDeviceGetMemoryInfoV2(_device, ref memory) == NvmlSuccess)
            {
                total = memory.Total;
                used = memory.Used;
                reserved = memory.Reserved;
                return true;
            }
            return false;
        }
        catch (EntryPointNotFoundException)
        {
            _memoryV2Missing = true;
            return false;
        }
    }

    public double? SampleInstantPowerWatts()
    {
        if (!_powerFieldMissing)
        {
            var field = new NvmlFieldValue { FieldId = PowerInstantField };
            try
            {
                if (NvmlDeviceGetFieldValues(_device, 1, ref field) == NvmlSuccess &&
                    field.Status == NvmlSuccess && field.ValueType == UnsignedIntValueType)
                {
                    return field.UnsignedIntValue / 1000d;
                }
            }
            catch (EntryPointNotFoundException)
            {
                _powerFieldMissing = true;
            }
        }

        if (!_legacyPowerMissing)
        {
            try
            {
                if (NvmlDeviceGetPowerUsage(_device, out var milliwatts) == NvmlSuccess)
                {
                    return milliwatts / 1000d;
                }
            }
            catch (EntryPointNotFoundException)
            {
                _legacyPowerMissing = true;
            }
        }

        return null;
    }

    public IReadOnlyList<Models.GpuProcess> SampleProcesses()
    {
        var processes = new Dictionary<int, ulong>();
        var supported = TryReadProcessList(NvmlDeviceGetGraphicsRunningProcessesV3, processes);
        supported |= TryReadProcessList(NvmlDeviceGetComputeRunningProcessesV3, processes);

        if (!supported)
        {
            return Array.Empty<Models.GpuProcess>();
        }

        var result = new Models.GpuProcess[processes.Count];
        var index = 0;
        foreach (var pair in processes)
        {
            result[index++] = GpuMonitorService.CreateProcess(pair.Key, pair.Value);
        }
        return result;
    }

    private bool TryReadProcessList(ProcessListGetter getter, Dictionary<int, ulong> processes)
    {
        try
        {
            uint count = 0;
            var status = getter(_device, ref count, IntPtr.Zero);
            if (status != NvmlErrorInsufficientSize && status != NvmlSuccess)
            {
                return false;
            }
            if (count == 0)
            {
                return true;
            }

            for (var attempt = 0; attempt < MaxProcessReadRetries; attempt++)
            {
                var capacity = count + 16;
                if (capacity > 2048)
                {
                    return false;
                }

                var items = new NvmlProcessInfo[capacity];
                uint readCount = capacity;
                unsafe
                {
                    fixed (NvmlProcessInfo* ptr = items)
                    {
                        status = getter(_device, ref readCount, (IntPtr)ptr);
                    }
                }

                if (status == NvmlErrorInsufficientSize)
                {
                    count = readCount;
                    continue;
                }

                if (status != NvmlSuccess)
                {
                    return false;
                }

                for (var index = 0; index < readCount; index++)
                {
                    ref readonly var process = ref items[index];
                    if (process.ProcessId > 0 && process.UsedGpuMemory != ulong.MaxValue)
                    {
                        var pid = checked((int)process.ProcessId);
                        processes[pid] = Math.Max(processes.GetValueOrDefault(pid), process.UsedGpuMemory);
                    }
                }
                return true;
            }

            return false;
        }
        catch (EntryPointNotFoundException)
        {
            return false;
        }
    }

    public void Dispose()
    {
        if (_initialized)
        {
            NvmlShutdown();
            _initialized = false;
        }
        NativeLibrary.Free(_library);
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NvmlMemoryInfo
    {
        public ulong Total;
        public ulong Free;
        public ulong Used;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NvmlMemoryInfoV2
    {
        public uint Version;
        public ulong Total;
        public ulong Reserved;
        public ulong Free;
        public ulong Used;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NvmlUtilization
    {
        public uint Gpu;
        public uint Memory;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NvmlProcessInfo
    {
        public uint ProcessId;
        public ulong UsedGpuMemory;
        public uint GpuInstanceId;
        public uint ComputeInstanceId;
    }

    // nvmlFieldValue_t ends with an eight-byte nvmlValue_t union.
    [StructLayout(LayoutKind.Explicit, Size = 40)]
    private struct NvmlFieldValue
    {
        [FieldOffset(0)] public uint FieldId;
        [FieldOffset(24)] public int ValueType;
        [FieldOffset(28)] public int Status;
        [FieldOffset(32)] public uint UnsignedIntValue;
    }

    private delegate int ProcessListGetter(IntPtr device, ref uint count, IntPtr infos);

    internal sealed record DeviceSnapshot(
        string? Name,
        ulong TotalBytes,
        ulong UsedBytes,
        ulong ReservedBytes,
        int? TemperatureCelsius,
        int? GpuUtilizationPercent,
        double? PowerLimitWatts,
        int? FanSpeedPercent);

    [LibraryImport("nvml.dll", EntryPoint = "nvmlInit_v2")]
    [UnmanagedCallConv(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvCdecl)])]
    private static partial int NvmlInitV2();

    [LibraryImport("nvml.dll", EntryPoint = "nvmlShutdown")]
    [UnmanagedCallConv(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvCdecl)])]
    private static partial int NvmlShutdown();

    [LibraryImport("nvml.dll", EntryPoint = "nvmlDeviceGetCount_v2")]
    [UnmanagedCallConv(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvCdecl)])]
    private static partial int NvmlDeviceGetCountV2(out uint count);

    [LibraryImport("nvml.dll", EntryPoint = "nvmlDeviceGetHandleByIndex_v2")]
    [UnmanagedCallConv(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvCdecl)])]
    private static partial int NvmlDeviceGetHandleByIndexV2(uint index, out IntPtr device);

    [LibraryImport("nvml.dll", EntryPoint = "nvmlDeviceGetName")]
    [UnmanagedCallConv(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvCdecl)])]
    private static unsafe partial int NvmlDeviceGetName(IntPtr device, byte* name, uint length);

    [LibraryImport("nvml.dll", EntryPoint = "nvmlDeviceGetMemoryInfo")]
    [UnmanagedCallConv(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvCdecl)])]
    private static partial int NvmlDeviceGetMemoryInfo(IntPtr device, out NvmlMemoryInfo memory);

    [LibraryImport("nvml.dll", EntryPoint = "nvmlDeviceGetMemoryInfo_v2")]
    [UnmanagedCallConv(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvCdecl)])]
    private static partial int NvmlDeviceGetMemoryInfoV2(IntPtr device, ref NvmlMemoryInfoV2 memory);

    [LibraryImport("nvml.dll", EntryPoint = "nvmlDeviceGetTemperature")]
    [UnmanagedCallConv(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvCdecl)])]
    private static partial int NvmlDeviceGetTemperature(IntPtr device, uint sensorType, out uint temperature);

    [LibraryImport("nvml.dll", EntryPoint = "nvmlDeviceGetUtilizationRates")]
    [UnmanagedCallConv(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvCdecl)])]
    private static partial int NvmlDeviceGetUtilizationRates(IntPtr device, out NvmlUtilization utilization);

    [LibraryImport("nvml.dll", EntryPoint = "nvmlDeviceGetEnforcedPowerLimit")]
    [UnmanagedCallConv(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvCdecl)])]
    private static partial int NvmlDeviceGetEnforcedPowerLimit(IntPtr device, out uint limitMilliwatts);

    [LibraryImport("nvml.dll", EntryPoint = "nvmlDeviceGetFanSpeed")]
    [UnmanagedCallConv(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvCdecl)])]
    private static partial int NvmlDeviceGetFanSpeed(IntPtr device, out uint speedPercent);

    [LibraryImport("nvml.dll", EntryPoint = "nvmlDeviceGetFieldValues")]
    [UnmanagedCallConv(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvCdecl)])]
    private static partial int NvmlDeviceGetFieldValues(IntPtr device, int count, ref NvmlFieldValue field);

    [LibraryImport("nvml.dll", EntryPoint = "nvmlDeviceGetPowerUsage")]
    [UnmanagedCallConv(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvCdecl)])]
    private static partial int NvmlDeviceGetPowerUsage(IntPtr device, out uint powerMilliwatts);

    [LibraryImport("nvml.dll", EntryPoint = "nvmlDeviceGetGraphicsRunningProcesses_v3")]
    [UnmanagedCallConv(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvCdecl)])]
    private static partial int NvmlDeviceGetGraphicsRunningProcessesV3(IntPtr device, ref uint count, IntPtr infos);

    [LibraryImport("nvml.dll", EntryPoint = "nvmlDeviceGetComputeRunningProcesses_v3")]
    [UnmanagedCallConv(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvCdecl)])]
    private static partial int NvmlDeviceGetComputeRunningProcessesV3(IntPtr device, ref uint count, IntPtr infos);
}
