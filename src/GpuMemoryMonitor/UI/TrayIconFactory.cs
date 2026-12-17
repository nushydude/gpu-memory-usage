using System.Drawing.Drawing2D;
using System.Runtime.InteropServices;

namespace GpuMemoryMonitor.UI;

internal static partial class TrayIconFactory
{
    private static readonly Dictionary<int, Icon> IconCache = [];

    public static Icon Create() => GetOrCreate(null);

    /// <summary>Returns a cached dynamic tray icon reflecting GPU memory fill level and load color.</summary>
    public static Icon GetOrCreate(double? usageFraction)
    {
        var bucket = usageFraction is double f ? Math.Clamp((int)Math.Round(f * 20), 0, 20) : -1;
        if (IconCache.TryGetValue(bucket, out var cached))
        {
            return cached;
        }

        var icon = RenderIcon(bucket < 0 ? null : bucket / 20d);
        IconCache[bucket] = icon;
        return icon;
    }

    public static void DisposeCache()
    {
        foreach (var icon in IconCache.Values)
        {
            icon.Dispose();
        }
        IconCache.Clear();
    }

    private static Icon RenderIcon(double? usageFraction)
    {
        using var bitmap = new Bitmap(32, 32);
        using (var graphics = Graphics.FromImage(bitmap))
        {
            graphics.Clear(Color.Transparent);
            graphics.SmoothingMode = SmoothingMode.AntiAlias;
            var accent = UiTheme.GetTrayAccentColor(usageFraction);
            using var pen = new Pen(accent, 3f);

            // Outer chip + pins
            graphics.DrawRectangle(pen, 7, 7, 17, 17);
            for (var index = 0; index < 3; index++)
            {
                var offset = 9 + index * 7;
                graphics.DrawLine(pen, offset, 1, offset, 7);
                graphics.DrawLine(pen, offset, 24, offset, 30);
                graphics.DrawLine(pen, 1, offset, 7, offset);
                graphics.DrawLine(pen, 24, offset, 30, offset);
            }

            if (usageFraction is double fraction)
            {
                // Fill inner die vertically proportional to VRAM usage.
                var innerHeight = 13;
                var fillHeight = Math.Clamp((int)Math.Round(innerHeight * fraction), fraction > 0.01 ? 2 : 0, innerHeight);
                if (fillHeight > 0)
                {
                    using var fillBrush = new SolidBrush(accent);
                    graphics.FillRectangle(fillBrush, 9, 9 + (innerHeight - fillHeight), 13, fillHeight);
                }
            }
            else
            {
                graphics.DrawRectangle(pen, 12, 12, 7, 7);
            }
        }

        var handle = bitmap.GetHicon();
        try
        {
            using var temporary = Icon.FromHandle(handle);
            return (Icon)temporary.Clone();
        }
        finally
        {
            DestroyIcon(handle);
        }
    }

    [LibraryImport("user32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool DestroyIcon(IntPtr icon);
}
