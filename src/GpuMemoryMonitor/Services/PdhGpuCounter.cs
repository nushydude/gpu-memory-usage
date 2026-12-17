using System.Runtime.InteropServices;
using GpuMemoryMonitor.Models;

namespace GpuMemoryMonitor.Services;

/// <summary>Reads Windows GPU process and adapter memory counters through one native PDH query.</summary>
internal sealed partial class PdhGpuCounter : IDisposable
{
    private const int PdhMoreData = unchecked((int)0x800007D2);
    private const uint PdhFormatLarge = 0x00000400;
    private const uint PdhStatusValidData = 0;
    private const uint PdhStatusNewData = 1;
    private const int MaxReadRetries = 3;

    private IntPtr _query;
    private IntPtr _processMemoryCounter;
    private IntPtr _adapterMemoryCounter;
    private IntPtr _buffer;
    private int _bufferCapacity;
    private readonly Dictionary<int, ulong> _byProcess = new(32);

    public PdhGpuCounter()
    {
        Check(PdhOpenQuery(null, UIntPtr.Zero, out _query), "PdhOpenQuery");
        try
        {
            Check(PdhAddEnglishCounter(_query, @"\GPU Process Memory(*)\Dedicated Usage", UIntPtr.Zero,
                out _processMemoryCounter), "GPU Process Memory counter");
            Check(PdhAddEnglishCounter(_query, @"\GPU Adapter Memory(*)\Dedicated Usage", UIntPtr.Zero,
                out _adapterMemoryCounter), "GPU Adapter Memory counter");
            Collect();
        }
        catch
        {
            Dispose();
            throw;
        }
    }

    public (IReadOnlyList<GpuProcess> Processes, ulong AdapterUsageBytes) Sample(bool includeProcesses, bool includeAdapterUsage)
    {
        if (!includeProcesses && !includeAdapterUsage)
        {
            return (Array.Empty<GpuProcess>(), 0);
        }

        Collect();

        IReadOnlyList<GpuProcess> processes = Array.Empty<GpuProcess>();
        if (includeProcesses)
        {
            _byProcess.Clear();
            ReadProcessMemory(_processMemoryCounter, _byProcess);

            if (_byProcess.Count > 0)
            {
                var result = new GpuProcess[_byProcess.Count];
                var index = 0;
                foreach (var pair in _byProcess)
                {
                    result[index++] = GpuMonitorService.CreateProcess(pair.Key, pair.Value);
                }
                processes = result;
            }
        }

        ulong adapterUsage = includeAdapterUsage ? ReadSum(_adapterMemoryCounter) : 0;
        return (processes, adapterUsage);
    }

    private void Collect() => Check(PdhCollectQueryData(_query), "PdhCollectQueryData");

    private unsafe void ReadProcessMemory(IntPtr counter, Dictionary<int, ulong> byProcess)
    {
        var itemCount = ReadCounterBuffer(counter);
        if (itemCount <= 0)
        {
            return;
        }

        var selfPid = Environment.ProcessId;
        var items = (PdhCounterValueItem*)_buffer;
        for (var index = 0; index < itemCount; index++)
        {
            ref readonly var item = ref items[index];
            if (item.Value.LargeValue <= 0 ||
                item.Value.Status is not (PdhStatusValidData or PdhStatusNewData) ||
                item.Name == IntPtr.Zero)
            {
                continue;
            }

            var instance = MemoryMarshal.CreateReadOnlySpanFromNullTerminated((char*)item.Name);
            if (!TryParseProcessId(instance, out var processId) || processId <= 0 || processId == selfPid)
            {
                continue;
            }

            byProcess[processId] = byProcess.GetValueOrDefault(processId) + (ulong)item.Value.LargeValue;
        }
    }

    private unsafe ulong ReadSum(IntPtr counter)
    {
        var itemCount = ReadCounterBuffer(counter);
        if (itemCount <= 0)
        {
            return 0;
        }

        ulong total = 0;
        var items = (PdhCounterValueItem*)_buffer;
        for (var index = 0; index < itemCount; index++)
        {
            ref readonly var item = ref items[index];
            if (item.Value.LargeValue > 0 &&
                item.Value.Status is (PdhStatusValidData or PdhStatusNewData))
            {
                total += (ulong)item.Value.LargeValue;
            }
        }
        return total;
    }

    private int ReadCounterBuffer(IntPtr counter)
    {
        var bufferSize = _bufferCapacity;
        var itemCount = 0;

        for (var attempt = 0; attempt < MaxReadRetries; attempt++)
        {
            var status = PdhGetFormattedCounterArray(counter, PdhFormatLarge, ref bufferSize, ref itemCount,
                _bufferCapacity > 0 ? _buffer : IntPtr.Zero);

            if (status == 0)
            {
                return itemCount;
            }

            if (status != PdhMoreData)
            {
                Check(status, "PdhGetFormattedCounterArray");
            }

            if (bufferSize <= 0)
            {
                return 0;
            }

            // Allocate with small headroom to avoid another PDH_MORE_DATA on bursty process starts.
            var required = checked(bufferSize + 4096);
            EnsureBuffer(required);
            bufferSize = _bufferCapacity;
        }

        return 0;
    }

    private void EnsureBuffer(int requiredBytes)
    {
        if (requiredBytes <= _bufferCapacity && _buffer != IntPtr.Zero)
        {
            return;
        }

        if (_buffer != IntPtr.Zero)
        {
            Marshal.FreeHGlobal(_buffer);
            _buffer = IntPtr.Zero;
            _bufferCapacity = 0;
        }

        _buffer = Marshal.AllocHGlobal(requiredBytes);
        _bufferCapacity = requiredBytes;
    }

    private static bool TryParseProcessId(ReadOnlySpan<char> instance, out int processId)
    {
        processId = 0;
        var marker = instance.IndexOf("pid_", StringComparison.OrdinalIgnoreCase);
        if (marker < 0)
        {
            return false;
        }

        var start = marker + 4;
        var end = start;
        while (end < instance.Length && char.IsAsciiDigit(instance[end]))
        {
            end++;
        }

        return end > start && int.TryParse(instance[start..end], out processId);
    }

    private static void Check(int status, string operation)
    {
        if (status != 0)
        {
            throw new InvalidOperationException($"{operation} failed (PDH 0x{status:X8}).");
        }
    }

    public void Dispose()
    {
        if (_buffer != IntPtr.Zero)
        {
            Marshal.FreeHGlobal(_buffer);
            _buffer = IntPtr.Zero;
            _bufferCapacity = 0;
        }

        if (_query != IntPtr.Zero)
        {
            PdhCloseQuery(_query);
            _query = IntPtr.Zero;
            _processMemoryCounter = IntPtr.Zero;
            _adapterMemoryCounter = IntPtr.Zero;
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct PdhCounterValueItem
    {
        public IntPtr Name;
        public PdhFormattedValue Value;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct PdhFormattedValue
    {
        public uint Status;
        public long LargeValue;
    }

    [LibraryImport("pdh.dll", StringMarshalling = StringMarshalling.Utf16)]
    private static partial int PdhOpenQuery(string? dataSource, UIntPtr userData, out IntPtr query);

    [LibraryImport("pdh.dll", EntryPoint = "PdhAddEnglishCounterW", StringMarshalling = StringMarshalling.Utf16)]
    private static partial int PdhAddEnglishCounter(IntPtr query, string fullCounterPath, UIntPtr userData,
        out IntPtr counter);

    [LibraryImport("pdh.dll")]
    private static partial int PdhCollectQueryData(IntPtr query);

    [LibraryImport("pdh.dll", EntryPoint = "PdhGetFormattedCounterArrayW")]
    private static partial int PdhGetFormattedCounterArray(IntPtr counter, uint format, ref int bufferSize,
        ref int itemCount, IntPtr items);

    [LibraryImport("pdh.dll")]
    private static partial int PdhCloseQuery(IntPtr query);
}
