using GpuMemoryMonitor.Models;
using GpuMemoryMonitor.UI;
using GpuMemoryMonitor.Services;

internal static class RenderingSmoke
{
    [STAThread]
    private static void Main(string[] args)
    {
        if (args.Contains("--power") || args.Contains("--power-live"))
        {
            PowerSmoke.Run(args.Contains("--power-live"));
            return;
        }
        ApplicationConfiguration.Initialize();
        if (args.Contains("--settings") || args.Contains("--settings-preview"))
        {
            SettingsSmoke.Run(args.Contains("--settings-preview"));
            return;
        }
        using var form = new GpuFlyoutForm { Text = "GPU Memory Rendering Check" };
        using var monitor = new GpuMonitorService();
        Application.ThreadException += (_, args) =>
        {
            Console.Error.WriteLine(args.Exception);
            Environment.ExitCode = 1;
            form.Close();
        };
        form.ShowInTaskbar = args.Contains("--preview");
        if (args.Contains("--preview"))
            form.Deactivate += (_, _) => form.BeginInvoke(() => form.Show());
        form.Location = new Point(100, 100);
        form.SetRefreshInterval(5);
        form.ApplySnapshot(GpuSnapshot.Unavailable("Waiting for first sample…"), true);
        var painted = new HashSet<Control>();
        var firstPaintOpacity = new Dictionary<Control, double>();
        var tracked = new HashSet<Control>();
        void TrackControls()
        {
            foreach (var control in Descendants(form))
                if (tracked.Add(control))
                    control.Paint += (_, _) =>
                    {
                        painted.Add(control);
                        firstPaintOpacity.TryAdd(control, form.Opacity);
                    };
        }
        TrackControls();

        var stage = 0;
        using var timer = new System.Windows.Forms.Timer { Interval = 1000 };
        timer.Tick += (_, _) =>
        {
            try
            {
                if (!form.Visible) throw new InvalidOperationException("The test flyout was hidden before verification.");
                var controls = Descendants(form).ToArray();
                var power = controls.OfType<Label>().SingleOrDefault(label => label.Name == "GpuPower");
                if (power is null || !power.Visible || !power.Parent!.ClientRectangle.Contains(power.Bounds))
                    throw new InvalidOperationException("GPU power is missing or clipped.");
                var expectedPower = stage is 1 or 2 ? "GPU power: 61 W now · 74 W avg (30s)" : "GPU power: unavailable";
                if (power.Text != expectedPower)
                    throw new InvalidOperationException($"Expected '{expectedPower}', got '{power.Text}'.");
                var memoryHeading = controls.OfType<Label>().Single(label => label.Text == "GPU MEMORY");
                if (!memoryHeading.Parent!.ClientRectangle.Contains(memoryHeading.Bounds))
                    throw new InvalidOperationException("GPU memory heading is outside the flyout.");
                var visiblePaintControls = controls.Where(control => control.Visible &&
                    control.Width > 0 && control.Height > 0 &&
                    control is Label or Button or UsageBar or DarkDropdown &&
                    IsOnScreen(control)).ToArray();
                var missing = visiblePaintControls.Where(control => !painted.Contains(control)).ToArray();
                if (missing.Length > 0)
                    throw new InvalidOperationException("Visible controls did not paint: " +
                        string.Join(", ", missing.Select(control => $"{control.GetType().Name} ({control.Text}) {control.Bounds}, parent {control.Parent?.Bounds}")));
                if (stage is 0 or 2 && visiblePaintControls.Any(control => firstPaintOpacity[control] != 0))
                    throw new InvalidOperationException("Opening exposed a control before its first paint completed.");
                Console.WriteLine($"PASS: stage {stage}, visible controls painted.");
                painted.Clear();
                switch (stage++)
                {
                    case 0:
                        form.ApplySnapshot(new GpuSnapshot("Rendering test GPU", 16UL << 30, 4UL << 30,
                            Enumerable.Range(1, 20).Select(index => new GpuProcess(index,
                                $"Test process {index}", (ulong)index << 25)).ToArray(),
                            DateTimeOffset.Now, 45), true);
                        form.ApplyPower(new GpuPowerReading(61.4, 74.2));
                        TrackControls();
                        form.Invalidate(true);
                        break;
                    case 1:
                        var processList = controls.OfType<FlowLayoutPanel>().Single();
                        var lastRow = processList.Controls[processList.Controls.Count - 1];
                        form.ActiveControl = lastRow.Controls.OfType<Button>().First(button => button.Visible);
                        processList.AutoScrollPosition = new Point(0, processList.DisplayRectangle.Height);
                        if (processList.AutoScrollPosition.Y == 0)
                            throw new InvalidOperationException("The scroll test did not reach the bottom.");
                        firstPaintOpacity.Clear();
                        form.Hide();
                        form.BeginInvoke(() =>
                        {
                            form.PositionNearTray(new Point(500, 700));
                            form.Show();
                            form.Activate();
                            form.Invalidate(true);
                        });
                        break;
                    case 2:
                        var reopenedList = controls.OfType<FlowLayoutPanel>().Single();
                        if (reopenedList.AutoScrollPosition != Point.Empty)
                            throw new InvalidOperationException("Reopening the flyout did not reset scrolling to the top.");
                        form.ApplySnapshot(GpuSnapshot.Unavailable("No GPU processes found"), false);
                        form.ApplyPower(default);
                        form.Invalidate(true);
                        break;
                    default:
                        timer.Stop();
                        if (args.Contains("--preview"))
                        {
                            form.ApplySnapshot(monitor.Sample(), true);
                            form.ApplyPower(monitor.SamplePower());
                        }
                        else
                            form.Close();
                        break;
                }
            }
            catch (Exception exception)
            {
                Console.Error.WriteLine(exception.Message);
                Environment.ExitCode = 1;
                timer.Stop();
                if (!args.Contains("--preview")) form.Close();
            }
        };
        form.Shown += (_, _) => timer.Start();
        Application.Run(form);
    }

    private static IEnumerable<Control> Descendants(Control parent)
    {
        foreach (Control child in parent.Controls)
        {
            yield return child;
            foreach (var descendant in Descendants(child)) yield return descendant;
        }
    }

    private static bool IsOnScreen(Control control)
    {
        var visibleBounds = control.RectangleToScreen(control.ClientRectangle);
        for (var parent = control.Parent; parent is not null; parent = parent.Parent)
            visibleBounds.Intersect(parent.RectangleToScreen(parent.ClientRectangle));
        return visibleBounds.Width > 0 && visibleBounds.Height > 0;
    }
}
