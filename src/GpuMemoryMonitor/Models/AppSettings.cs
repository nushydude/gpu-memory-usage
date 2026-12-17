namespace GpuMemoryMonitor.Models;

public sealed record AppSettings
{
    public int RefreshIntervalSeconds { get; set; } = 5;
    public bool StartWithWindows { get; set; } = true;
    public bool MinimizeToTray { get; set; } = true;
    public bool ShowTemperature { get; set; } = true;
    public bool HighMemoryAlert { get; set; } = true;
    public bool GroupProcessesByName { get; set; }

    public static readonly int[] AllowedRefreshIntervals = [1, 2, 5, 10, 30];

    public AppSettings Copy() => this with { };

    public void Normalize()
    {
        if (!AllowedRefreshIntervals.Contains(RefreshIntervalSeconds))
        {
            RefreshIntervalSeconds = 5;
        }
    }
}
