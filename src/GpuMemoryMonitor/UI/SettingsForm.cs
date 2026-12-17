using System.ComponentModel;
using System.Drawing.Drawing2D;
using System.Runtime.InteropServices;
using GpuMemoryMonitor.Models;

namespace GpuMemoryMonitor.UI;

internal sealed partial class SettingsForm : Form
{
    private readonly AppSettings _settings;
    private readonly CheckBox _startupToggle;
    private readonly CheckBox _trayToggle;
    private readonly CheckBox _temperatureToggle;
    private readonly CheckBox _highMemoryAlertToggle;
    private readonly CheckBox _groupProcessesToggle;
    private readonly DarkDropdown _refreshInterval;
    private bool _restoring;
    public event Action<AppSettings>? SettingsSaved;
    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public bool MinimizeToTray { get; set; } = true;

    public SettingsForm(AppSettings settings, bool canConfigureStartup = true)
    {
        _settings = settings.Copy();
        _settings.Normalize();
        SuspendLayout();
        Text = "GPU Memory Settings";
        FormBorderStyle = FormBorderStyle.FixedDialog;
        StartPosition = FormStartPosition.CenterScreen;
        MinimizeBox = true;
        MaximizeBox = false;
        BackColor = UiTheme.Background;
        ForeColor = UiTheme.Text;
        Font = UiTheme.Body;
        AutoScaleMode = AutoScaleMode.Dpi;
        ClientSize = new Size(640, 640);
        DoubleBuffered = true;

        var header = new Panel { Dock = DockStyle.Top, Height = 88 };
        var heading = UiTheme.CreateLabel("Settings", UiTheme.Value);
        heading.Location = new Point(28, 14);
        var subtitle = UiTheme.CreateLabel("Make GPU Memory work the way you do.", UiTheme.Body, UiTheme.Muted);
        subtitle.Location = new Point(30, 56);
        header.Controls.AddRange([heading, subtitle]);

        var content = new TableLayoutPanel
        {
            Dock = DockStyle.Fill, Padding = new Padding(28, 4, 28, 10),
            ColumnCount = 1, RowCount = 4
        };
        content.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        content.RowStyles.Add(new RowStyle(SizeType.Absolute, 26));
        content.RowStyles.Add(new RowStyle(SizeType.Absolute, 128));
        content.RowStyles.Add(new RowStyle(SizeType.Absolute, 38));
        content.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
        content.Controls.Add(UiTheme.CreateLabel("GENERAL", UiTheme.Small, UiTheme.Muted), 0, 0);
        var general = CreateGroup(2);
        _startupToggle = new SettingsSwitch
        {
            Checked = _settings.StartWithWindows, Enabled = canConfigureStartup, AccessibleName = "Start with Windows"
        };
        _trayToggle = new SettingsSwitch { Checked = _settings.MinimizeToTray, AccessibleName = "Minimize to system tray" };
        AddSettingRow(general, "Start with Windows", canConfigureStartup
            ? "Keep GPU usage a click away after sign-in." : "Available for installed copies.", _startupToggle, 0);
        AddSettingRow(general, "Minimize to system tray", "Keep monitoring when the settings window is minimized.", _trayToggle, 1);
        content.Controls.Add(general, 0, 1);

        var monitoringHeading = UiTheme.CreateLabel("MONITORING", UiTheme.Small, UiTheme.Muted);
        monitoringHeading.Margin = new Padding(3, 16, 3, 3);
        content.Controls.Add(monitoringHeading, 0, 2);
        var monitoring = CreateGroup(4);
        _refreshInterval = new DarkDropdown(["1 second", "2 seconds", "5 seconds", "10 seconds", "30 seconds"])
        {
            Size = new Size(136, 34), AccessibleName = "Refresh interval"
        };
        _refreshInterval.SelectedValue = _settings.RefreshIntervalSeconds;
        _temperatureToggle = new SettingsSwitch { Checked = _settings.ShowTemperature, AccessibleName = "Show GPU temperature" };
        _highMemoryAlertToggle = new SettingsSwitch { Checked = _settings.HighMemoryAlert, AccessibleName = "High memory alert" };
        _groupProcessesToggle = new SettingsSwitch { Checked = _settings.GroupProcessesByName, AccessibleName = "Group processes by name" };
        AddSettingRow(monitoring, "Refresh interval", "How often GPU usage and processes update.", _refreshInterval, 0);
        AddSettingRow(monitoring, "Show GPU temperature", "Display temperature when your GPU supports it.", _temperatureToggle, 1);
        AddSettingRow(monitoring, "High memory alert", "Show a tray alert when dedicated VRAM reaches 90%.", _highMemoryAlertToggle, 2);
        AddSettingRow(monitoring, "Group processes by name", "Combine multi-process apps into one summed row.", _groupProcessesToggle, 3);
        content.Controls.Add(monitoring, 0, 3);

        var footer = new Panel { Dock = DockStyle.Bottom, Height = 78 };
        footer.Paint += (_, e) => e.Graphics.DrawLine(UiTheme.BorderPen, 28, 0, footer.Width - 28, 0);
        var note = UiTheme.CreateLabel("Processes are sorted by GPU memory usage.", UiTheme.Small, UiTheme.Muted);
        note.Location = new Point(28, 32);
        var cancel = UiTheme.CreateButton("Cancel", UiTheme.Surface);
        cancel.SetBounds(392, 20, 88, 38);
        cancel.Anchor = AnchorStyles.Top | AnchorStyles.Right;
        cancel.Click += (_, _) => Close();
        var save = UiTheme.CreateButton("Save changes", UiTheme.Blue);
        save.SetBounds(490, 20, 122, 38);
        save.Anchor = AnchorStyles.Top | AnchorStyles.Right;
        save.Click += SaveChanges;
        footer.Width = ClientSize.Width;
        footer.Controls.AddRange([note, cancel, save]);
        AcceptButton = save;
        CancelButton = cancel;
        Controls.Add(content);
        Controls.Add(header);
        Controls.Add(footer);
        Resize += (_, _) =>
        {
            // Hide directly: restoring a minimized form first produces a visible bounce.
            if (!_restoring && WindowState == FormWindowState.Minimized && MinimizeToTray) Hide();
        };
        ResumeLayout(true);
    }

    protected override void SetVisibleCore(bool value)
    {
        if (!value || Visible) { base.SetVisibleCore(value); return; }
        var previousOpacity = Opacity;
        Opacity = 0;
        try
        {
            base.SetVisibleCore(true);
            PerformLayout();
            UiTheme.PaintControlTree(this);
        }
        finally { Opacity = previousOpacity; }
    }

    public void RestoreAndShow()
    {
        // Restoring WindowState can reveal a hidden native window before Show.
        Opacity = 0;
        _restoring = true;
        try
        {
            WindowState = FormWindowState.Normal;
            Show();
            WindowState = FormWindowState.Normal;
            PerformLayout();
            UiTheme.PaintControlTree(this);
        }
        finally { _restoring = false; Opacity = 1; }
        Activate();
    }

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        var enabled = 1;
        _ = DwmSetWindowAttribute(Handle, 20, ref enabled, sizeof(int));
    }

    [LibraryImport("dwmapi.dll")]
    private static partial int DwmSetWindowAttribute(IntPtr window, int attribute, ref int value, int size);

    private static TableLayoutPanel CreateGroup(int rows)
    {
        var group = new TableLayoutPanel
        {
            Dock = DockStyle.Fill, BackColor = UiTheme.Surface,
            ColumnCount = 2, RowCount = rows, Padding = new Padding(16, 0, 16, 0), Margin = Padding.Empty
        };
        group.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        group.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 140));
        for (var row = 0; row < rows; row++) group.RowStyles.Add(new RowStyle(SizeType.Percent, 100f / rows));
        return group;
    }

    private static void AddSettingRow(TableLayoutPanel parent, string title, string description, Control value, int row)
    {
        var labels = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 1, RowCount = 2, Margin = new Padding(0, 10, 0, 8) };
        labels.RowStyles.Add(new RowStyle(SizeType.Absolute, 22));
        labels.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
        var titleLabel = UiTheme.CreateLabel(title);
        var descriptionLabel = UiTheme.CreateLabel(description, UiTheme.Small, UiTheme.Muted);
        foreach (var label in new[] { titleLabel, descriptionLabel })
        {
            label.BackColor = UiTheme.Surface;
            label.AutoSize = false;
            label.Dock = DockStyle.Fill;
            label.Margin = Padding.Empty;
        }
        labels.Controls.Add(titleLabel, 0, 0);
        labels.Controls.Add(descriptionLabel, 0, 1);
        parent.Controls.Add(labels, 0, row);
        value.Anchor = AnchorStyles.Right;
        value.Margin = Padding.Empty;
        parent.Controls.Add(value, 1, row);
    }

    private void SaveChanges(object? sender, EventArgs args)
    {
        try
        {
            _settings.StartWithWindows = _startupToggle.Checked;
            _settings.MinimizeToTray = _trayToggle.Checked;
            _settings.ShowTemperature = _temperatureToggle.Checked;
            _settings.HighMemoryAlert = _highMemoryAlertToggle.Checked;
            _settings.GroupProcessesByName = _groupProcessesToggle.Checked;
            _settings.RefreshIntervalSeconds = _refreshInterval.SelectedValue;
            _settings.Normalize();
            SettingsSaved?.Invoke(_settings.Copy());
            Close();
        }
        catch (Exception exception)
        {
            MessageBox.Show(this, $"Settings could not be saved.\r\n\r\n{exception.Message}",
                "GPU Memory", MessageBoxButtons.OK, MessageBoxIcon.Error);
        }
    }
}

internal sealed class SettingsSwitch : CheckBox
{
    internal event EventHandler? FramePainted;
    public SettingsSwitch()
    {
        // Keep the checkbox HWND from painting its themed border underneath us.
        FlatStyle = FlatStyle.Flat;
        SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint |
                 ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
        AutoSize = false;
        Size = new Size(48, 28);
        BackColor = UiTheme.Surface;
        Cursor = Cursors.Hand;
        Text = string.Empty;
        AccessibleRole = AccessibleRole.CheckButton;
    }

    protected override void OnCheckedChanged(EventArgs e) { base.OnCheckedChanged(e); Invalidate(); }
    protected override void OnPaintBackground(PaintEventArgs e) => e.Graphics.Clear(BackColor);
    protected override void OnPaint(PaintEventArgs e)
    {
        e.Graphics.Clear(BackColor);
        e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
        var track = new Rectangle(2, 3, Width - 5, Height - 7);
        e.Graphics.FillRoundedRectangle(Checked ? UiTheme.BlueBrush : UiTheme.BorderBrush, track, track.Height / 2);
        var diameter = track.Height - 6;
        var x = Checked ? track.Right - diameter - 3 : track.Left + 3;
        e.Graphics.FillEllipse(UiTheme.TextBrush, x, track.Top + 3, diameter, diameter);
        if (Focused && ShowFocusCues)
            ControlPaint.DrawFocusRectangle(e.Graphics, ClientRectangle, UiTheme.Text, BackColor);
        // CheckBox.OnPaint would draw the native checkbox over this switch.
        FramePainted?.Invoke(this, EventArgs.Empty);
    }
}
