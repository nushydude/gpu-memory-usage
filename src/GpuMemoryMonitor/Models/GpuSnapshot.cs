namespace GpuMemoryMonitor.Models;

public sealed record GpuProcess(
    int ProcessId,
    string Name,
    ulong DedicatedBytes,
    long ProcessStartUtcTicks = 0,
    string? ExecutablePath = null);

public sealed record GpuSnapshot(
    string AdapterName,
    ulong TotalBytes,
    ulong UsedBytes,
    IReadOnlyList<GpuProcess> Processes,
    DateTimeOffset SampledAt,
    int? TemperatureCelsius,
    string? StatusMessage = null,
    int? GpuUtilizationPercent = null,
    double? PowerLimitWatts = null,
    int? FanSpeedPercent = null,
    ulong ReservedBytes = 0,
    bool ProcessesIncluded = true)
{
    public static GpuSnapshot Unavailable(string message) => new(
        "GPU memory monitor", 0, 0, Array.Empty<GpuProcess>(), DateTimeOffset.Now, null, message);
}
