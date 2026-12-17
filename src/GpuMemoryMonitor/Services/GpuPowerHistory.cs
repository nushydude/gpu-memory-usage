namespace GpuMemoryMonitor.Services;

internal readonly record struct GpuPowerReading(double? InstantWatts, double? AverageWatts);

internal sealed class GpuPowerHistory
{
    private const long WindowMilliseconds = 30_000;
    private readonly Queue<(long Timestamp, double Watts)> _samples = new(32);
    private double _sum;

    public GpuPowerReading Add(long now, double? watts)
    {
        while (_samples.TryPeek(out var first) && now - first.Timestamp >= WindowMilliseconds)
        {
            _sum -= _samples.Dequeue().Watts;
        }

        if (_samples.Count == 0)
        {
            _sum = 0;
        }

        if (watts is not double value)
        {
            return default;
        }

        _samples.Enqueue((now, value));
        _sum += value;
        return new GpuPowerReading(value, _sum / _samples.Count);
    }
}
