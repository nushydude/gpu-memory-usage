using GpuMemoryMonitor.Services;

internal static class PowerSmoke
{
    public static void Run(bool live)
    {
        var history = new GpuPowerHistory();
        Expect(null, null, history.Add(0, null));
        Expect(0, 0, history.Add(1000, 0));
        Expect(30, 15, history.Add(2000, 30));
        Expect(null, null, history.Add(3000, null));
        Expect(90, 60, history.Add(31001, 90));
        Expect(60, 60, history.Add(62000, 60));
        Console.WriteLine("PASS: zero, missing samples, rolling mean, expiry, and resuming after a gap.");

        if (!live) return;
        using var monitor = new GpuMonitorService();
        for (var sample = 0; sample < 33; sample++)
        {
            var power = monitor.SamplePower();
            if (power.InstantWatts is not double instant || !double.IsFinite(instant) || instant <= 0 ||
                power.AverageWatts is not double average || !double.IsFinite(average) || average <= 0)
                throw new InvalidOperationException("No valid live NVIDIA power readings were received.");
            if (sample is 0 or 15 or 32)
                Console.WriteLine($"PASS: sample {sample + 1}: {instant:0.0} W now, {average:0.0} W rolling average.");
            if (sample < 32) Thread.Sleep(1000);
        }
    }

    private static void Expect(double? instant, double? average, GpuPowerReading actual)
    {
        if (actual.InstantWatts != instant || actual.AverageWatts != average)
            throw new InvalidOperationException($"Expected {instant}/{average} W, got {actual}.");
    }
}
