using System.Drawing.Drawing2D;
using GpuMemoryMonitor.Models;
using GpuMemoryMonitor.Services;

namespace GpuMemoryMonitor.UI;

internal sealed class GpuFlyoutForm : Form
{
    private readonly Label _adapterLabel;
    private readonly Label _usageLabel;
    private readonly Label _updatedLabel;
    private readonly Label _metricsLabel;
    private readonly Label _powerLabel;
    private readonly UsageBar _usageBar;
    private readonly Panel _processViewport;
    private readonly FlowLayoutPanel _processList;
    private readonly DarkScrollBar _processScrollBar;
    private readonly DarkDropdown _refreshInterval;
    private readonly Button _pinButton;
    private readonly Label _emptyLabel;
    private readonly ToolTip _sharedToolTip;
    private readonly Dictionary<string, GpuProcessRow> _rows = new(StringComparer.OrdinalIgnoreCase);
    private readonly List<string> _staleKeys = [];
    private string[] _displayedRowKeys = [];
    private bool _pinned;

    public event Action<int>? RefreshIntervalChanged;
    public event Action? SettingsRequested;
    public event Action<int, string, long, bool>? TerminateRequested;

    public GpuFlyoutForm()
    {
        DoubleBuffered = true;
        SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer |
                 ControlStyles.ResizeRedraw, true);
        FormBorderStyle = FormBorderStyle.None;
        ShowInTaskbar = false;
        StartPosition = FormStartPosition.Manual;
        TopMost = true;
        BackColor = UiTheme.Background;
        ForeColor = UiTheme.Text;
        Font = UiTheme.Body;
        ClientSize = new Size(390, 550);
        MinimumSize = new Size(390, 430);
        KeyPreview = true;

        _sharedToolTip = new ToolTip { InitialDelay = 450, ReshowDelay = 120, AutoPopDelay = 15000, ShowAlways = true };

        var header = new Panel
        {
            Dock = DockStyle.Top,
            Height = 54,
            Padding = new Padding(17, 12, 15, 8),
            BackColor = UiTheme.Background
        };
        var gpuGlyph = new GpuGlyph { Location = new Point(17, 14), Size = new Size(26, 26) };
        var title = UiTheme.CreateLabel("GPU Memory", UiTheme.Title);
        title.Location = new Point(53, 14);
        _adapterLabel = UiTheme.CreateLabel("Detecting GPU…", UiTheme.Small, UiTheme.Muted);
        _adapterLabel.Location = new Point(54, 37);

        _pinButton = UiTheme.CreateButton("Pin", UiTheme.Background, UiTheme.Muted);
        _pinButton.Font = UiTheme.Small;
        _pinButton.SetBounds(306, 12, 40, 24);
        _pinButton.FlatAppearance.BorderSize = 0;
        _pinButton.Click += (_, _) => TogglePin();
        _sharedToolTip.SetToolTip(_pinButton, "Keep flyout open while working");

        var close = UiTheme.CreateButton("×", UiTheme.Background, UiTheme.Muted);
        close.SetBounds(350, 11, 26, 26);
        close.FlatAppearance.BorderSize = 0;
        close.Click += (_, _) =>
        {
            _pinned = false;
            UpdatePinAppearance();
            Hide();
        };
        header.Controls.AddRange([gpuGlyph, title, _adapterLabel, _pinButton, close]);

        var usagePanel = new Panel
        {
            Dock = DockStyle.Top,
            Width = ClientSize.Width,
            Height = 124,
            Padding = new Padding(17, 5, 17, 8),
            BackColor = UiTheme.Background
        };
        _usageLabel = UiTheme.CreateLabel("-- / -- GB", UiTheme.Value);
        _usageLabel.Location = new Point(17, 4);
        _usageBar = new UsageBar { Location = new Point(18, 53), Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right };
        _usageBar.Width = 354;
        _updatedLabel = UiTheme.CreateLabel("Waiting for first sample…", UiTheme.Small, UiTheme.Muted);
        _updatedLabel.Location = new Point(17, 72);
        _metricsLabel = UiTheme.CreateLabel("", UiTheme.Small, UiTheme.Muted);
        _metricsLabel.AutoSize = false;
        _metricsLabel.TextAlign = ContentAlignment.MiddleRight;
        _metricsLabel.Anchor = AnchorStyles.Top | AnchorStyles.Right;
        _metricsLabel.SetBounds(212, 71, 160, 18);
        _powerLabel = UiTheme.CreateLabel("GPU power: unavailable", UiTheme.Small, UiTheme.Muted);
        _powerLabel.Name = "GpuPower";
        _powerLabel.Location = new Point(17, 96);
        usagePanel.Controls.AddRange([_usageLabel, _usageBar, _updatedLabel, _metricsLabel, _powerLabel]);
        usagePanel.Resize += (_, _) => _usageBar.Width = usagePanel.ClientSize.Width - 36;

        var listHeader = new Panel
        {
            Dock = DockStyle.Top,
            Width = ClientSize.Width,
            Height = 39,
            Padding = new Padding(17, 9, 17, 5),
            BackColor = UiTheme.Background
        };
        listHeader.Paint += (_, e) =>
            e.Graphics.DrawLine(UiTheme.BorderPen, 16, listHeader.Height - 1, listHeader.Width - 16, listHeader.Height - 1);
        var processesLabel = UiTheme.CreateLabel("Process", UiTheme.Small, UiTheme.Muted);
        processesLabel.Location = new Point(17, 9);
        var memoryLabel = UiTheme.CreateLabel("GPU MEMORY", UiTheme.Small, UiTheme.Muted);
        memoryLabel.Anchor = AnchorStyles.Top | AnchorStyles.Right;
        memoryLabel.AutoSize = false;
        memoryLabel.TextAlign = ContentAlignment.MiddleRight;
        memoryLabel.SetBounds(247, 8, 126, 18);
        listHeader.Controls.AddRange([processesLabel, memoryLabel]);

        _processList = new FlowLayoutPanel
        {
            Dock = DockStyle.Fill,
            FlowDirection = FlowDirection.TopDown,
            WrapContents = false,
            AutoScroll = true,
            BackColor = UiTheme.Background,
            Padding = new Padding(8, 4, 8, 4),
            Margin = new Padding(0)
        };
        _processViewport = new Panel { Dock = DockStyle.Fill, BackColor = UiTheme.Background, Margin = new Padding(0) };
        _processScrollBar = new DarkScrollBar(_processList);
        _processList.SizeChanged += (_, _) => UpdateProcessRowWidths();
        _processList.Scroll += (_, _) => _processScrollBar.Invalidate();
        _processList.Layout += (_, _) => _processScrollBar.SyncVisibility();
        _processViewport.Controls.Add(_processList);
        _processViewport.Controls.Add(_processScrollBar);
        _processScrollBar.SyncBounds(_processViewport);
        _processViewport.Resize += (_, _) =>
        {
            _processScrollBar.SyncBounds(_processViewport);
            UpdateProcessRowWidths();
        };
        _emptyLabel = UiTheme.CreateLabel("No GPU processes found", UiTheme.Body, UiTheme.Muted);
        _emptyLabel.AutoSize = false;
        _emptyLabel.TextAlign = ContentAlignment.MiddleCenter;
        _emptyLabel.Dock = DockStyle.Fill;

        var footer = new Panel
        {
            Dock = DockStyle.Bottom,
            Height = 58,
            Padding = new Padding(15, 10, 15, 9),
            BackColor = UiTheme.Background
        };
        footer.Paint += (_, e) =>
            e.Graphics.DrawLine(UiTheme.BorderPen, 15, 0, footer.Width - 15, 0);
        var refreshLabel = UiTheme.CreateLabel("Refresh", UiTheme.Small, UiTheme.Muted);
        refreshLabel.Location = new Point(17, 20);
        _refreshInterval = new DarkDropdown(["1 second", "2 seconds", "5 seconds", "10 seconds", "30 seconds"])
        {
            Width = 106,
            Location = new Point(68, 13)
        };
        _refreshInterval.SelectionChanged += seconds => RefreshIntervalChanged?.Invoke(seconds);
        var settingsButton = UiTheme.CreateButton("⚙  Settings", UiTheme.Background, UiTheme.Muted);
        settingsButton.SetBounds(261, 10, 114, 36);
        settingsButton.FlatAppearance.BorderSize = 0;
        settingsButton.Click += (_, _) => SettingsRequested?.Invoke();
        footer.Controls.AddRange([refreshLabel, _refreshInterval, settingsButton]);
        footer.Resize += (_, _) => settingsButton.Left = footer.ClientSize.Width - settingsButton.Width - 14;

        Controls.Add(_processViewport);
        Controls.Add(_emptyLabel);
        Controls.Add(footer);
        Controls.Add(listHeader);
        Controls.Add(usagePanel);
        Controls.Add(header);
        KeyDown += (_, args) =>
        {
            if (args.KeyCode == Keys.Escape)
            {
                _pinned = false;
                UpdatePinAppearance();
                Hide();
            }
        };
        Deactivate += (_, _) =>
        {
            if (!_pinned && IsHandleCreated && !IsDisposed)
            {
                BeginInvoke(Hide);
            }
        };
        Resize += (_, _) => UpdateRoundedRegion();
        UpdateRoundedRegion();
    }

    private void TogglePin()
    {
        _pinned = !_pinned;
        UpdatePinAppearance();
    }

    private void UpdatePinAppearance()
    {
        _pinButton.ForeColor = _pinned ? UiTheme.Blue : UiTheme.Muted;
        _pinButton.Text = _pinned ? "Pinned" : "Pin";
        _pinButton.SetBounds(_pinned ? 292 : 306, 12, _pinned ? 54 : 40, 24);
    }

    public void SetRefreshInterval(int seconds)
    {
        _refreshInterval.SelectedValue = seconds;
    }

    public void ApplyPower(GpuPowerReading power)
    {
        var text = power.InstantWatts is double instant && power.AverageWatts is double average
            ? $"GPU power: {instant:0} W now · {average:0} W avg (30s)"
            : "GPU power: unavailable";
        if (_powerLabel.Text != text) _powerLabel.Text = text;
    }

    public void ApplySnapshot(GpuSnapshot snapshot, bool showTemperature, bool groupByName = false)
    {
        if (_adapterLabel.Text != snapshot.AdapterName) _adapterLabel.Text = snapshot.AdapterName;

        string usageText;
        if (snapshot.TotalBytes > 0)
        {
            usageText = $"{UiTheme.ToGb(snapshot.UsedBytes):0.0} / {UiTheme.ToGb(snapshot.TotalBytes):0.0} GB";
            _usageBar.Fraction = (double)snapshot.UsedBytes / snapshot.TotalBytes;
        }
        else
        {
            usageText = $"{UiTheme.ToGb(snapshot.UsedBytes):0.0} GB in use";
            _usageBar.Fraction = 0;
        }
        if (_usageLabel.Text != usageText) _usageLabel.Text = usageText;

        var updatedText = snapshot.StatusMessage ?? $"Updated {snapshot.SampledAt:HH:mm:ss}";
        if (_updatedLabel.Text != updatedText) _updatedLabel.Text = updatedText;

        var metricsText = BuildMetricsText(snapshot, showTemperature);
        if (_metricsLabel.Text != metricsText) _metricsLabel.Text = metricsText;

        var entries = BuildRowEntries(snapshot.Processes, groupByName);

        _processList.SuspendLayout();
        try
        {
            var currentKeys = new HashSet<string>(entries.Length, StringComparer.OrdinalIgnoreCase);
            for (var i = 0; i < entries.Length; i++)
            {
                currentKeys.Add(entries[i].Key);
            }

            _staleKeys.Clear();
            foreach (var existingKey in _rows.Keys)
            {
                if (!currentKeys.Contains(existingKey))
                {
                    _staleKeys.Add(existingKey);
                }
            }

            for (var i = 0; i < _staleKeys.Count; i++)
            {
                var key = _staleKeys[i];
                var row = _rows[key];
                _processList.Controls.Remove(row);
                row.Dispose();
                _rows.Remove(key);
            }

            var currentOrder = new string[entries.Length];
            for (var index = entries.Length - 1; index >= 0; index--)
            {
                var entry = entries[index];
                currentOrder[index] = entry.Key;
                if (!_rows.TryGetValue(entry.Key, out var row))
                {
                    row = new GpuProcessRow(
                        entry.Process,
                        _sharedToolTip,
                        (processId, name, startTime, entireTree) =>
                            TerminateRequested?.Invoke(processId, name, startTime, entireTree),
                        entry.Count);
                    row.Width = ProcessRowWidth;
                    _rows.Add(entry.Key, row);
                    _processList.Controls.Add(row);
                }
                else
                {
                    row.UpdateProcess(entry.Process, entry.Count);
                }
            }

            if (!_displayedRowKeys.AsSpan().SequenceEqual(currentOrder))
            {
                for (var index = currentOrder.Length - 1; index >= 0; index--)
                {
                    _processList.Controls.SetChildIndex(_rows[currentOrder[index]], 0);
                }
                _displayedRowKeys = currentOrder;
            }

            _emptyLabel.Visible = entries.Length == 0;
            _processViewport.Visible = entries.Length > 0;
        }
        finally
        {
            _processList.ResumeLayout(true);
        }
        _processScrollBar.SyncVisibility();
    }

    private static string BuildMetricsText(GpuSnapshot snapshot, bool showTemperature)
    {
        var hasUtil = snapshot.GpuUtilizationPercent is int;
        var hasTemp = showTemperature && snapshot.TemperatureCelsius is int;
        return (hasUtil, hasTemp) switch
        {
            (true, true) => $"GPU {snapshot.GpuUtilizationPercent}% · {snapshot.TemperatureCelsius}°C",
            (true, false) => $"GPU {snapshot.GpuUtilizationPercent}%",
            (false, true) => $"{snapshot.TemperatureCelsius}°C",
            _ => string.Empty
        };
    }

    private readonly record struct RowEntry(string Key, GpuProcess Process, int Count);

    private static RowEntry[] BuildRowEntries(IReadOnlyList<GpuProcess> processes, bool groupByName)
    {
        if (processes.Count == 0) return [];

        if (!groupByName)
        {
            var list = new RowEntry[processes.Count];
            for (var i = 0; i < processes.Count; i++)
            {
                var p = processes[i];
                list[i] = new RowEntry($"pid:{p.ProcessId}", p, 1);
            }
            Array.Sort(list, static (a, b) =>
            {
                var cmp = b.Process.DedicatedBytes.CompareTo(a.Process.DedicatedBytes);
                return cmp != 0 ? cmp : string.Compare(a.Process.Name, b.Process.Name, StringComparison.OrdinalIgnoreCase);
            });
            return list;
        }

        var grouped = new Dictionary<string, (GpuProcess Lead, ulong TotalBytes, int Count)>(StringComparer.OrdinalIgnoreCase);
        for (var i = 0; i < processes.Count; i++)
        {
            var p = processes[i];
            if (grouped.TryGetValue(p.Name, out var acc))
            {
                grouped[p.Name] = (acc.Lead, acc.TotalBytes + p.DedicatedBytes, acc.Count + 1);
            }
            else
            {
                grouped[p.Name] = (p, p.DedicatedBytes, 1);
            }
        }

        var result = new RowEntry[grouped.Count];
        var idx = 0;
        foreach (var pair in grouped)
        {
            var (lead, totalBytes, count) = pair.Value;
            var key = count == 1 ? $"pid:{lead.ProcessId}" : $"grp:{pair.Key}";
            var proc = count == 1 ? lead : lead with { DedicatedBytes = totalBytes };
            result[idx++] = new RowEntry(key, proc, count);
        }

        Array.Sort(result, static (a, b) =>
        {
            var cmp = b.Process.DedicatedBytes.CompareTo(a.Process.DedicatedBytes);
            return cmp != 0 ? cmp : string.Compare(a.Process.Name, b.Process.Name, StringComparison.OrdinalIgnoreCase);
        });
        return result;
    }

    private int ProcessRowWidth => Math.Max(330,
        _processViewport.ClientSize.Width - SystemInformation.VerticalScrollBarWidth -
        _processList.Padding.Horizontal - 2);

    private void UpdateProcessRowWidths()
    {
        var width = ProcessRowWidth;
        foreach (Control row in _processList.Controls)
        {
            row.Width = width;
        }
        _processScrollBar.SyncVisibility();
    }

    public void PositionNearTray(Point cursor)
    {
        _processList.AutoScrollPosition = Point.Empty;
        _processScrollBar.SyncVisibility();
        var screen = Screen.FromPoint(cursor);
        var area = screen.WorkingArea;
        var x = Math.Clamp(cursor.X - Width / 2, area.Left + 6, area.Right - Width - 6);
        var y = cursor.Y - area.Top > area.Height / 2
            ? Math.Min(cursor.Y - Height - 12, area.Bottom - Height - 6)
            : Math.Max(cursor.Y + 16, area.Top + 6);
        Location = new Point(x, y);
    }

    protected override void SetVisibleCore(bool value)
    {
        if (!value || Visible)
        {
            base.SetVisibleCore(value);
            return;
        }

        // Keep the first frame invisible until every child window has painted.
        // Form buffering alone does not cover the native child HWNDs.
        Opacity = 0;
        try
        {
            // Restoring focus to a process button makes AutoScroll bring that
            // row into view after Show, undoing an earlier scroll reset.
            ActiveControl = _refreshInterval;
            base.SetVisibleCore(true);
            PerformLayout();
            _processList.AutoScrollPosition = Point.Empty;
            _processScrollBar.SyncVisibility();
            UiTheme.PaintControlTree(this);
        }
        finally
        {
            Opacity = 1;
        }
    }

    private void UpdateRoundedRegion()
    {
        if (Width <= 0 || Height <= 0)
        {
            return;
        }

        using var path = UiTheme.CreateRoundedRectPath(new Rectangle(0, 0, Width, Height), 14);
        Region?.Dispose();
        Region = new Region(path);
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            _sharedToolTip.Dispose();
        }
        base.Dispose(disposing);
    }

    protected override CreateParams CreateParams
    {
        get
        {
            var parameters = base.CreateParams;
            parameters.ClassStyle |= 0x00020000;
            // WS_EX_COMPOSITED can leave child windows as unpainted rectangles on
            // first show. The form and custom controls already buffer their paints.
            return parameters;
        }
    }

    private sealed class GpuGlyph : Control
    {
        public GpuGlyph()
        {
            BackColor = UiTheme.Background;
            SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint |
                     ControlStyles.OptimizedDoubleBuffer, true);
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            e.Graphics.Clear(BackColor);
            e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
            UiTheme.DrawGpuChip(e.Graphics, Width, Height, UiTheme.GpuGreenPen);
        }
    }
}
