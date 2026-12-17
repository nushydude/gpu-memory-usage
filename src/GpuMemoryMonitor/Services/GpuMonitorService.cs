using System.Collections.Concurrent;
using System.ComponentModel;
using System.Diagnostics;
using GpuMemoryMonitor.Infrastructure;
using GpuMemoryMonitor.Models;

namespace GpuMemoryMonitor.Services;

/// <summary>Combines Windows PDH process readings with optional NVML device readings.</summary>
internal sealed class GpuMonitorService : IDisposable
{
    private static readonly ConcurrentDictionary<int, CachedProcessIdentity> ProcessIdentityCache = new();
    private const long ProcessIdentityCacheMilliseconds = 60_000;
    private const long ReinitBackoffMilliseconds = 30_000;
    private const int ConsecutiveFailuresBeforeReinit = 3;

    private readonly GpuPowerHistory _powerHistory = new();
    private NvmlClient? _nvml;
    private PdhGpuCounter? _pdh;
    private bool _providersInitialized;
    private long _lastInitAttemptTick;
    private int _consecutiveFailures;

    public bool HasPowerSupport => !_providersInitialized || (_nvml?.HasPowerSupport ?? false);

    public GpuMonitorService()
    {
        // Counter setup can involve native library and PDH initialization. Keep
        // construction cheap so the tray UI can start before that work begins.
    }

    private void InitializeProviders(bool forceReinit = false)
    {
        var now = Environment.TickCount64;
        if (_providersInitialized && !forceReinit)
        {
            if (_pdh is null && _nvml is null && now - _lastInitAttemptTick >= ReinitBackoffMilliseconds)
            {
                forceReinit = true;
            }
            else
            {
                return;
            }
        }

        if (forceReinit)
        {
            _pdh?.Dispose();
            _pdh = null;
            _nvml?.Dispose();
            _nvml = null;
        }

        _providersInitialized = true;
        _lastInitAttemptTick = now;
        _nvml = NvmlClient.TryCreate();
        try
        {
            _pdh = new PdhGpuCounter();
        }
        catch (Exception exception)
        {
            AppLog.Error("Could not initialize Windows GPU counters", exception);
        }
    }

    public GpuPowerReading SamplePower()
    {
        InitializeProviders();
        var watts = _nvml?.SampleInstantPowerWatts();
        return _powerHistory.Add(Environment.TickCount64, watts);
    }

    public GpuSnapshot Sample(bool includeProcesses = true)
    {
        try
        {
            InitializeProviders();
            var device = _nvml?.Sample();
            var needAdapterUsage = device is null || device.TotalBytes == 0;

            IReadOnlyList<GpuProcess> processes = Array.Empty<GpuProcess>();
            ulong adapterUsage = 0;

            if (_pdh is not null)
            {
                if (includeProcesses || needAdapterUsage)
                {
                    var pdhSample = _pdh.Sample(includeProcesses, needAdapterUsage);
                    processes = pdhSample.Processes;
                    adapterUsage = pdhSample.AdapterUsageBytes;
                }
            }
            else if (includeProcesses)
            {
                processes = _nvml?.SampleProcesses() ?? Array.Empty<GpuProcess>();
            }

            if (includeProcesses)
            {
                PruneProcessCache(processes, Environment.TickCount64);
            }

            var total = device?.TotalBytes ?? 0;
            var used = device?.UsedBytes ?? 0;
            var name = device?.Name;

            if (total == 0 && _pdh is not null)
            {
                used = adapterUsage;
            }

            _consecutiveFailures = 0;

            GpuProcess[] ordered = processes.Count == 0
                ? Array.Empty<GpuProcess>()
                : processes
                    .OrderByDescending(process => process.DedicatedBytes)
                    .ThenBy(process => process.Name, StringComparer.OrdinalIgnoreCase)
                    .ToArray();

            return new GpuSnapshot(
                string.IsNullOrWhiteSpace(name) ? "GPU memory" : name,
                total,
                used,
                ordered,
                DateTimeOffset.Now,
                device?.TemperatureCelsius,
                includeProcesses && ordered.Length == 0 && _pdh is null ? "GPU memory counters are unavailable." : null,
                device?.GpuUtilizationPercent,
                device?.PowerLimitWatts,
                device?.FanSpeedPercent,
                device?.ReservedBytes ?? 0,
                includeProcesses);
        }
        catch (Exception exception)
        {
            AppLog.Error("GPU sample failed", exception);
            if (++_consecutiveFailures >= ConsecutiveFailuresBeforeReinit &&
                Environment.TickCount64 - _lastInitAttemptTick >= ReinitBackoffMilliseconds)
            {
                _consecutiveFailures = 0;
                InitializeProviders(forceReinit: true);
            }
            return GpuSnapshot.Unavailable("GPU memory is temporarily unavailable.");
        }
    }

    public void Dispose()
    {
        _pdh?.Dispose();
        _nvml?.Dispose();
    }

    internal static GpuProcess CreateProcess(int processId, ulong dedicatedBytes)
    {
        var now = Environment.TickCount64;
        if (ProcessIdentityCache.TryGetValue(processId, out var cached) && cached.ExpiresAtMilliseconds > now)
        {
            return new GpuProcess(processId, cached.Name, dedicatedBytes, cached.StartTimeUtcTicks, cached.ExecutablePath);
        }

        string? name = null;
        string? executablePath = null;
        long startTimeUtcTicks = 0;
        var isFallbackName = false;

        if (ProcessInfoResolver.TryResolve(processId, out executablePath, out startTimeUtcTicks) &&
            !string.IsNullOrWhiteSpace(executablePath))
        {
            name = Path.GetFileName(executablePath);
        }

        if (string.IsNullOrWhiteSpace(name))
        {
            try
            {
                using var process = Process.GetProcessById(processId);
                try
                {
                    name = process.ProcessName;
                }
                catch (Win32Exception)
                {
                }

                if (startTimeUtcTicks == 0)
                {
                    try
                    {
                        startTimeUtcTicks = process.StartTime.ToUniversalTime().Ticks;
                    }
                    catch (Win32Exception)
                    {
                    }
                }
            }
            catch (ArgumentException)
            {
            }
            catch (InvalidOperationException)
            {
            }
            catch (Win32Exception)
            {
            }
        }

        if (string.IsNullOrWhiteSpace(name))
        {
            name = $"Process {processId}";
            isFallbackName = true;
        }
        else if (!isFallbackName && !name.EndsWith(".exe", StringComparison.OrdinalIgnoreCase))
        {
            name += ".exe";
        }

        ProcessIdentityCache[processId] = new CachedProcessIdentity(
            name, startTimeUtcTicks, executablePath, now + ProcessIdentityCacheMilliseconds);
        return new GpuProcess(processId, name, dedicatedBytes, startTimeUtcTicks, executablePath);
    }

    private static void PruneProcessCache(IReadOnlyList<GpuProcess> activeProcesses, long now)
    {
        if (ProcessIdentityCache.Count <= activeProcesses.Count + 16)
        {
            return;
        }

        var activePids = new HashSet<int>(activeProcesses.Count);
        for (var index = 0; index < activeProcesses.Count; index++)
        {
            activePids.Add(activeProcesses[index].ProcessId);
        }

        foreach (var entry in ProcessIdentityCache)
        {
            if (entry.Value.ExpiresAtMilliseconds <= now || !activePids.Contains(entry.Key))
            {
                ProcessIdentityCache.TryRemove(entry.Key, out _);
            }
        }
    }

    private sealed record CachedProcessIdentity(
        string Name,
        long StartTimeUtcTicks,
        string? ExecutablePath,
        long ExpiresAtMilliseconds);
}
