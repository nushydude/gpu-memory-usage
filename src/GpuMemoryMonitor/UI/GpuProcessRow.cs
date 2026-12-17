using System.Diagnostics;
using System.Drawing.Drawing2D;
using GpuMemoryMonitor.Infrastructure;
using GpuMemoryMonitor.Models;

namespace GpuMemoryMonitor.UI;

internal sealed class GpuProcessRow : Panel
{
    private readonly ProcessGlyph _icon;
    private readonly Label _nameLabel;
    private readonly Label _pidLabel;
    private readonly Label _memoryLabel;
    private readonly Button _endButton;
    private readonly ToolTip _toolTip;
    private readonly Action<int, string, long, bool> _endRequested;

    private Panel? _confirmationPanel;
    private Label? _confirmationLabel;
    private Button? _cancelButton;
    private Button? _confirmButton;
    private bool _confirmEntireTree;

    private readonly int _processId;
    private string _processName;
    private long _processStartUtcTicks;
    private string? _executablePath;
    private bool _pathResolved;
    private int _groupedCount;
    private string? _lastTooltip;

    public GpuProcessRow(
        GpuProcess process,
        ToolTip sharedToolTip,
        Action<int, string, long, bool> endRequested,
        int groupedCount = 1)
    {
        _processId = process.ProcessId;
        _processName = process.Name;
        _processStartUtcTicks = process.ProcessStartUtcTicks;
        _executablePath = process.ExecutablePath;
        _pathResolved = !string.IsNullOrWhiteSpace(process.ExecutablePath);
        _groupedCount = groupedCount;
        _toolTip = sharedToolTip;
        _endRequested = endRequested;

        BackColor = UiTheme.Background;
        Margin = new Padding(0);
        Padding = new Padding(10, 3, 9, 3);
        Height = 46;
        MinimumSize = new Size(330, 46);
        Dock = DockStyle.Top;

        _icon = new ProcessGlyph(process.Name) { Location = new Point(10, 12), Size = new Size(22, 22) };
        _nameLabel = UiTheme.CreateLabel(FormatDisplayName(process.Name, groupedCount), UiTheme.Body);
        _nameLabel.AutoSize = false;
        _nameLabel.SetBounds(43, 5, 155, 20);
        _nameLabel.AutoEllipsis = true;

        _pidLabel = UiTheme.CreateLabel(FormatSubtitle(process.ProcessId, groupedCount), UiTheme.Small, UiTheme.Muted);
        _pidLabel.AutoSize = false;
        _pidLabel.SetBounds(43, 25, 155, 16);
        _pidLabel.AutoEllipsis = true;

        _memoryLabel = UiTheme.CreateLabel(UiTheme.FormatMemory(process.DedicatedBytes), UiTheme.Body);
        _memoryLabel.Anchor = AnchorStyles.Top | AnchorStyles.Right;
        _memoryLabel.AutoSize = false;
        _memoryLabel.TextAlign = ContentAlignment.MiddleRight;
        _memoryLabel.SetBounds(248, 8, 72, 26);

        _endButton = UiTheme.CreateButton("×", UiTheme.Surface, UiTheme.Muted);
        _endButton.Font = UiTheme.CloseGlyph;
        _endButton.SetBounds(326, 7, 28, 28);
        _endButton.FlatAppearance.BorderSize = 0;
        _endButton.Visible = groupedCount <= 1;
        _endButton.Click += (_, _) => SetConfirming(true, entireTree: false);
        _toolTip.SetToolTip(_endButton, "End this process");

        _icon.MouseEnter += (_, _) => ResolvePathForTooltip();
        _nameLabel.MouseEnter += (_, _) => ResolvePathForTooltip();
        _memoryLabel.MouseEnter += (_, _) => ResolvePathForTooltip();

        MouseUp += OnRowMouseUp;
        _icon.MouseUp += OnRowMouseUp;
        _nameLabel.MouseUp += OnRowMouseUp;
        _pidLabel.MouseUp += OnRowMouseUp;
        _memoryLabel.MouseUp += OnRowMouseUp;

        Controls.AddRange([_icon, _nameLabel, _pidLabel, _memoryLabel, _endButton]);
        UpdateDetails(process);
        LayoutRow();
        Resize += (_, _) => LayoutRow();
    }

    public void UpdateProcess(GpuProcess process, int groupedCount = 1)
    {
        if (_processStartUtcTicks != process.ProcessStartUtcTicks)
        {
            _executablePath = process.ExecutablePath;
            _pathResolved = !string.IsNullOrWhiteSpace(process.ExecutablePath);
        }

        _processName = process.Name;
        _processStartUtcTicks = process.ProcessStartUtcTicks;
        _groupedCount = groupedCount;

        var displayName = FormatDisplayName(process.Name, groupedCount);
        if (_nameLabel.Text != displayName) _nameLabel.Text = displayName;

        var subtitle = FormatSubtitle(process.ProcessId, groupedCount);
        if (_pidLabel.Text != subtitle) _pidLabel.Text = subtitle;

        var memText = UiTheme.FormatMemory(process.DedicatedBytes);
        if (_memoryLabel.Text != memText) _memoryLabel.Text = memText;

        if (_confirmationPanel is null || !_confirmationPanel.Visible)
        {
            _endButton.Visible = groupedCount <= 1;
        }
        else if (_confirmationLabel is not null)
        {
            _confirmationLabel.Text = BuildConfirmationText();
        }

        UpdateDetails(process);
    }

    public void ShowError(string message)
    {
        EnsureConfirmationPanel();
        _confirmationLabel!.Text = message;
        _confirmButton!.Enabled = false;
        SetConfirming(true, _confirmEntireTree);
    }

    private void EnsureConfirmationPanel()
    {
        if (_confirmationPanel is not null) return;

        _confirmationPanel = new Panel
        {
            BackColor = UiTheme.Surface,
            Dock = DockStyle.Bottom,
            Height = 94,
            Visible = false,
            Padding = new Padding(10, 7, 10, 7)
        };
        _confirmationLabel = UiTheme.CreateLabel(BuildConfirmationText(), UiTheme.Small, UiTheme.Text);
        _confirmationLabel.BackColor = UiTheme.Surface;
        _confirmationLabel.Location = new Point(10, 7);
        _cancelButton = UiTheme.CreateButton("Cancel", UiTheme.Background);
        _cancelButton.SetBounds(10, 37, 116, 38);
        _cancelButton.Click += (_, _) => SetConfirming(false, false);
        _confirmButton = UiTheme.CreateButton("End process", UiTheme.Red);
        _confirmButton.SetBounds(134, 37, 174, 38);
        _confirmButton.Click += (_, _) => _endRequested(_processId, _processName, _processStartUtcTicks, _confirmEntireTree);
        _confirmationPanel.Controls.AddRange([_confirmationLabel, _cancelButton, _confirmButton]);
        Controls.Add(_confirmationPanel);
    }

    private string BuildConfirmationText() => _confirmEntireTree
        ? $"End {_processName} (PID {_processId}) and child processes?"
        : $"End {_processName} (PID {_processId})?";

    private void SetConfirming(bool value, bool entireTree)
    {
        _confirmEntireTree = entireTree;
        if (value)
        {
            EnsureConfirmationPanel();
            _confirmationLabel!.Text = BuildConfirmationText();
            _confirmButton!.Text = entireTree ? "End process tree" : "End process";
            _confirmButton.Enabled = true;
            _confirmationPanel!.Visible = true;
        }
        else if (_confirmationPanel is not null)
        {
            _confirmationPanel.Visible = false;
        }

        _endButton.Visible = !value && _groupedCount <= 1;
        Height = value ? 145 : 46;
        LayoutRow();
    }

    private void LayoutRow()
    {
        var memoryLeft = Width - 112;
        var nameWidth = Math.Max(80, memoryLeft - _nameLabel.Left - 10);
        _nameLabel.Width = nameWidth;
        _pidLabel.Width = nameWidth;
        _memoryLabel.SetBounds(memoryLeft, 9, 72, 26);
        _endButton.Left = Width - 38;
        if (_confirmationPanel is not null && _cancelButton is not null && _confirmButton is not null)
        {
            _confirmationPanel.Width = Width;
            _cancelButton.Width = Math.Max(90, (Width - 36) / 2);
            _confirmButton.Left = _cancelButton.Right + 8;
            _confirmButton.Width = Math.Max(100, Width - _confirmButton.Left - 12);
        }
    }

    private void OnRowMouseUp(object? sender, MouseEventArgs args)
    {
        if (args.Button != MouseButtons.Right || _groupedCount > 1) return;

        ResolvePathForTooltip();
        var menu = new ContextMenuStrip
        {
            BackColor = UiTheme.Surface,
            ForeColor = UiTheme.Text,
            Renderer = new DarkDropdown.DarkMenuRenderer()
        };

        var hasPath = !string.IsNullOrWhiteSpace(_executablePath) && File.Exists(_executablePath);
        var openLocation = new ToolStripMenuItem("Open file location") { Enabled = hasPath };
        openLocation.Click += (_, _) =>
        {
            if (hasPath)
            {
                try
                {
                    Process.Start(new ProcessStartInfo("explorer.exe", $"/select,\"{_executablePath}\"") { UseShellExecute = true });
                }
                catch (Exception ex)
                {
                    AppLog.Error("Could not open file location", ex);
                }
            }
        };

        var copyPid = new ToolStripMenuItem($"Copy PID ({_processId})");
        copyPid.Click += (_, _) => SafeSetClipboard(_processId.ToString());

        var copyPath = new ToolStripMenuItem("Copy executable path") { Enabled = !string.IsNullOrWhiteSpace(_executablePath) };
        copyPath.Click += (_, _) =>
        {
            if (!string.IsNullOrWhiteSpace(_executablePath))
            {
                SafeSetClipboard(_executablePath);
            }
        };

        var endItem = new ToolStripMenuItem("End process");
        endItem.Click += (_, _) => SetConfirming(true, entireTree: false);

        var endTreeItem = new ToolStripMenuItem("End process tree");
        endTreeItem.Click += (_, _) => SetConfirming(true, entireTree: true);

        menu.Items.AddRange([openLocation, copyPid, copyPath, new ToolStripSeparator(), endItem, endTreeItem]);
        menu.Closed += (_, _) => menu.Dispose();

        var source = sender as Control ?? this;
        menu.Show(source, args.Location);
    }

    private static void SafeSetClipboard(string text)
    {
        try
        {
            Clipboard.SetText(text);
        }
        catch (Exception ex)
        {
            AppLog.Error("Could not copy to clipboard", ex);
        }
    }

    private static string FormatDisplayName(string name, int groupedCount) =>
        groupedCount > 1 ? $"{name} ({groupedCount})" : name;

    private static string FormatSubtitle(int processId, int groupedCount) =>
        groupedCount > 1 ? $"{groupedCount} processes" : $"PID {processId}";

    private void UpdateDetails(GpuProcess process)
    {
        _executablePath = process.ExecutablePath ?? _executablePath;
        var details = _groupedCount > 1
            ? $"{process.Name}\r\n{_groupedCount} processes combined"
            : $"{process.Name}\r\nPID: {process.ProcessId}" +
              (string.IsNullOrWhiteSpace(_executablePath)
                  ? "\r\nPath: hover to look up"
                  : $"\r\nPath: {_executablePath}");

        ApplyTooltipIfChanged(details);
    }

    private void ResolvePathForTooltip()
    {
        if (_pathResolved || _groupedCount > 1)
        {
            return;
        }

        _pathResolved = true;
        _executablePath = ProcessInfoResolver.GetExecutablePath(_processId);
        var details = $"{_processName}\r\nPID: {_processId}\r\n" +
                      (string.IsNullOrWhiteSpace(_executablePath)
                          ? "Executable path unavailable (protected or exited)."
                          : $"Path: {_executablePath}");
        ApplyTooltipIfChanged(details);
    }

    private void ApplyTooltipIfChanged(string details)
    {
        if (string.Equals(_lastTooltip, details, StringComparison.Ordinal))
        {
            return;
        }

        _lastTooltip = details;
        _toolTip.SetToolTip(this, details);
        _toolTip.SetToolTip(_icon, details);
        _toolTip.SetToolTip(_nameLabel, details);
        _toolTip.SetToolTip(_pidLabel, details);
        _toolTip.SetToolTip(_memoryLabel, details);
    }

    private sealed class ProcessGlyph : Control
    {
        private readonly string _name;
        private readonly Color _color;

        public ProcessGlyph(string name)
        {
            _name = name;
            var hue = (name.GetHashCode(StringComparison.Ordinal) & int.MaxValue) % 360;
            _color = ColorFromHsv(hue, 0.58, 0.88);
            BackColor = UiTheme.Background;
            SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer, true);
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            e.Graphics.Clear(BackColor);
            using var brush = new SolidBrush(_color);
            e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
            e.Graphics.FillRoundedRectangle(brush, new Rectangle(1, 1, Width - 2, Height - 2), 5);
            TextRenderer.DrawText(e.Graphics, _name.Length == 0 ? "?" : _name[..1].ToUpperInvariant(),
                UiTheme.ProcessGlyphFont, ClientRectangle, Color.White,
                TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPadding);
        }

        private static Color ColorFromHsv(int hue, double saturation, double value)
        {
            var sector = hue / 60d;
            var chroma = value * saturation;
            var x = chroma * (1 - Math.Abs(sector % 2 - 1));
            var (r, g, b) = sector switch
            {
                < 1 => (chroma, x, 0d),
                < 2 => (x, chroma, 0d),
                < 3 => (0d, chroma, x),
                < 4 => (0d, x, chroma),
                < 5 => (x, 0d, chroma),
                _ => (chroma, 0d, x)
            };
            var match = value - chroma;
            return Color.FromArgb((int)((r + match) * 255), (int)((g + match) * 255), (int)((b + match) * 255));
        }
    }
}
