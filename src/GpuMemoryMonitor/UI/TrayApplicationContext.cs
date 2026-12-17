using System.Diagnostics;
using System.Text;
using GpuMemoryMonitor.Infrastructure;
using GpuMemoryMonitor.Models;
using GpuMemoryMonitor.Services;

namespace GpuMemoryMonitor.UI;

internal sealed class TrayApplicationContext : ApplicationContext
{
    private const double HighMemoryAlertThreshold = 0.90;
    private const long AlertCooldownMilliseconds = 5 * 60_000;

    private readonly GpuMonitorService _monitor;
    private readonly NotifyIcon _trayIcon;
    private readonly ContextMenuStrip _trayMenu;
    private readonly ToolStripMenuItem _pauseMenuItem;
    private readonly GpuFlyoutForm _flyout;
    private readonly Control _uiDispatcher;
    private readonly System.Threading.Timer _pollTimer;
    private readonly System.Threading.Timer _powerTimer;
    private readonly object _monitorLock = new();
    private readonly object _powerLock = new();
    private GpuPowerReading _power;
    private int _samplingPower;
    private readonly bool _managedInstall;
    private AppSettings _settings;
    private GpuSnapshot _snapshot = GpuSnapshot.Unavailable("Waiting for GPU counters…");
    private int _sampling;
    private volatile bool _shuttingDown;
    private volatile bool _paused;
    private volatile bool _flyoutVisible;
    private long _lastAlertTick = -AlertCooldownMilliseconds;
    private SettingsForm? _settingsForm;

    public TrayApplicationContext(AppSettings settings, GpuMonitorService monitor, bool managedInstall)
    {
        _settings = settings;
        _monitor = monitor;
        _managedInstall = managedInstall;
        _settings.Normalize();

        _flyout = new GpuFlyoutForm();
        _uiDispatcher = new Control();
        _uiDispatcher.CreateControl();
        _ = _uiDispatcher.Handle;
        _flyout.SetRefreshInterval(_settings.RefreshIntervalSeconds);
        _flyout.RefreshIntervalChanged += SetRefreshInterval;
        _flyout.SettingsRequested += ShowSettings;
        _flyout.TerminateRequested += TerminateProcess;
        _flyout.VisibleChanged += (_, _) => _flyoutVisible = _flyout.Visible;

        _trayMenu = new ContextMenuStrip
        {
            BackColor = UiTheme.Surface,
            ForeColor = UiTheme.Text,
            Renderer = new DarkDropdown.DarkMenuRenderer()
        };
        _trayMenu.Items.Add("Open GPU Memory", null, (_, _) => ShowFlyout(Cursor.Position));
        _trayMenu.Items.Add("Refresh Now", null, (_, _) => RequestImmediateSample());
        _pauseMenuItem = new ToolStripMenuItem("Pause Monitoring", null, (_, _) => TogglePause());
        _trayMenu.Items.Add(_pauseMenuItem);
        _trayMenu.Items.Add(new ToolStripSeparator());
        _trayMenu.Items.Add("Copy GPU Summary", null, (_, _) => CopySummaryToClipboard());
        _trayMenu.Items.Add("Open Logs Folder", null, (_, _) => OpenLogsFolder());
        _trayMenu.Items.Add("Settings", null, (_, _) => ShowSettings());
        _trayMenu.Items.Add(new ToolStripSeparator());
        _trayMenu.Items.Add("Exit", null, (_, _) => ExitApplication());

        _trayIcon = new NotifyIcon
        {
            Icon = TrayIconFactory.Create(),
            Text = "GPU Memory · starting…",
            Visible = true,
            ContextMenuStrip = _trayMenu
        };
        _trayIcon.MouseClick += (_, args) =>
        {
            if (args.Button == MouseButtons.Left)
            {
                if (_flyout.Visible)
                {
                    _flyout.Hide();
                }
                else
                {
                    ShowFlyout(Cursor.Position);
                }
            }
        };

        _pollTimer = new System.Threading.Timer(_ => StartSampling(), null,
            Timeout.InfiniteTimeSpan, Timeout.InfiniteTimeSpan);
        _powerTimer = new System.Threading.Timer(_ => StartPowerSampling(), null, 0, 1000);
        _pollTimer.Change(TimeSpan.Zero, Timeout.InfiniteTimeSpan);
    }

    private void StartPowerSampling()
    {
        if (_shuttingDown || _paused || Interlocked.Exchange(ref _samplingPower, 1) != 0) return;

        try
        {
            GpuPowerReading power;
            bool powerSupported;
            lock (_monitorLock)
            {
                if (_shuttingDown) return;
                power = _monitor.SamplePower();
                powerSupported = _monitor.HasPowerSupport;
            }

            if (!powerSupported)
            {
                try
                {
                    _powerTimer.Change(Timeout.InfiniteTimeSpan, Timeout.InfiniteTimeSpan);
                }
                catch (ObjectDisposedException)
                {
                }
                return;
            }

            lock (_powerLock)
            {
                _power = power;
            }

            if (_shuttingDown || !_flyoutVisible) return;

            _uiDispatcher.BeginInvoke(() =>
            {
                if (_shuttingDown || _uiDispatcher.IsDisposed) return;
                if (_flyout.Visible) _flyout.ApplyPower(power);
            });
        }
        catch (InvalidOperationException) when (_shuttingDown)
        {
            // The dispatcher may be disposed during shutdown.
        }
        catch (Exception exception)
        {
            AppLog.Error("GPU power polling failed", exception);
        }
        finally
        {
            Interlocked.Exchange(ref _samplingPower, 0);
        }
    }

    private void StartSampling()
    {
        if (_shuttingDown || _paused || Interlocked.Exchange(ref _sampling, 1) != 0)
        {
            return;
        }

        try
        {
            var includeProcesses = _flyoutVisible;
            GpuSnapshot snapshot;
            lock (_monitorLock)
            {
                if (_shuttingDown) return;
                snapshot = _monitor.Sample(includeProcesses);
            }

            if (!_shuttingDown)
            {
                GpuPowerReading currentPower;
                lock (_powerLock) currentPower = _power;

                _uiDispatcher.BeginInvoke(() =>
                {
                    if (_uiDispatcher.IsDisposed || _shuttingDown)
                    {
                        return;
                    }

                    // Preserve the previous process list if this was a lightweight hidden-mode poll.
                    _snapshot = snapshot.ProcessesIncluded
                        ? snapshot
                        : snapshot with { Processes = _snapshot.Processes };

                    double? fraction = _snapshot.TotalBytes > 0
                        ? (double)_snapshot.UsedBytes / _snapshot.TotalBytes
                        : null;

                    var nextIcon = TrayIconFactory.GetOrCreate(fraction);
                    if (!ReferenceEquals(_trayIcon.Icon, nextIcon))
                    {
                        _trayIcon.Icon = nextIcon;
                    }

                    _trayIcon.Text = BuildTooltip(_snapshot, currentPower, _settings.ShowTemperature);
                    MaybeNotifyHighMemory(_snapshot, fraction);

                    if (_flyout.Visible)
                    {
                        _flyout.ApplySnapshot(_snapshot, _settings.ShowTemperature, _settings.GroupProcessesByName);
                    }
                });
            }
        }
        catch (Exception exception)
        {
            AppLog.Error("GPU polling failed", exception);
        }
        finally
        {
            Interlocked.Exchange(ref _sampling, 0);
            if (!_shuttingDown && !_paused)
            {
                try
                {
                    _pollTimer.Change(TimeSpan.FromSeconds(_settings.RefreshIntervalSeconds), Timeout.InfiniteTimeSpan);
                }
                catch (ObjectDisposedException) when (_shuttingDown)
                {
                }
            }
        }
    }

    private void MaybeNotifyHighMemory(GpuSnapshot snapshot, double? fraction)
    {
        if (!_settings.HighMemoryAlert || fraction is not double f || f < HighMemoryAlertThreshold)
        {
            return;
        }

        var now = Environment.TickCount64;
        if (now - _lastAlertTick < AlertCooldownMilliseconds)
        {
            return;
        }

        _lastAlertTick = now;
        var percent = (int)Math.Round(f * 100);
        var message = $"{UiTheme.ToGb(snapshot.UsedBytes):0.0} / {UiTheme.ToGb(snapshot.TotalBytes):0.0} GB ({percent}%) dedicated GPU memory in use.";
        if (snapshot.Processes.Count > 0)
        {
            var top = snapshot.Processes[0];
            message += $" Top: {top.Name} ({UiTheme.FormatMemory(top.DedicatedBytes)}).";
        }
        _trayIcon.ShowBalloonTip(5000, "High GPU Memory Usage", message, ToolTipIcon.Warning);
    }

    private void ShowFlyout(Point cursor)
    {
        GpuPowerReading currentPower;
        lock (_powerLock) currentPower = _power;

        _flyout.SetRefreshInterval(_settings.RefreshIntervalSeconds);
        _flyout.PositionNearTray(cursor);
        _flyout.ApplySnapshot(_snapshot, _settings.ShowTemperature, _settings.GroupProcessesByName);
        _flyout.ApplyPower(currentPower);
        _flyout.Show();
        _flyout.Activate();

        if (!_paused && (!_snapshot.ProcessesIncluded || DateTimeOffset.Now - _snapshot.SampledAt > TimeSpan.FromSeconds(2)))
        {
            RequestImmediateSample();
        }
    }

    private void RequestImmediateSample()
    {
        if (_shuttingDown) return;
        try
        {
            _pollTimer.Change(TimeSpan.Zero, Timeout.InfiniteTimeSpan);
        }
        catch (ObjectDisposedException)
        {
        }
    }

    private void TogglePause()
    {
        _paused = !_paused;
        _pauseMenuItem.Text = _paused ? "Resume Monitoring" : "Pause Monitoring";
        if (_paused)
        {
            _trayIcon.Text = "GPU Memory · paused";
        }
        else
        {
            RequestImmediateSample();
        }
    }

    private void CopySummaryToClipboard()
    {
        try
        {
            GpuPowerReading currentPower;
            lock (_powerLock) currentPower = _power;

            var sb = new StringBuilder();
            sb.Append(_snapshot.AdapterName).Append(": ");
            if (_snapshot.TotalBytes > 0)
            {
                sb.Append($"{UiTheme.ToGb(_snapshot.UsedBytes):0.0} / {UiTheme.ToGb(_snapshot.TotalBytes):0.0} GB");
            }
            else
            {
                sb.Append($"{UiTheme.ToGb(_snapshot.UsedBytes):0.0} GB used");
            }
            if (_snapshot.GpuUtilizationPercent is int util) sb.Append($" · {util}% GPU");
            if (_snapshot.TemperatureCelsius is int temp) sb.Append($" · {temp}°C");
            if (currentPower.InstantWatts is double watts) sb.Append($" · {watts:0} W");
            sb.AppendLine();

            var count = Math.Min(5, _snapshot.Processes.Count);
            for (var i = 0; i < count; i++)
            {
                var p = _snapshot.Processes[i];
                sb.AppendLine($"  {p.Name} (PID {p.ProcessId}): {UiTheme.FormatMemory(p.DedicatedBytes)}");
            }

            Clipboard.SetText(sb.ToString().TrimEnd());
        }
        catch (Exception exception)
        {
            AppLog.Error("Could not copy GPU summary", exception);
        }
    }

    private static void OpenLogsFolder()
    {
        try
        {
            Directory.CreateDirectory(AppLog.LogDirectory);
            Process.Start(new ProcessStartInfo("explorer.exe", $"\"{AppLog.LogDirectory}\"") { UseShellExecute = true });
        }
        catch (Exception exception)
        {
            AppLog.Error("Could not open logs folder", exception);
        }
    }

    private void ShowSettings()
    {
        _flyout.Hide();
        if (_settingsForm is { IsDisposed: false } existing)
        {
            existing.RestoreAndShow();
            return;
        }
        var editableSettings = _settings.Copy();
        var startupWasEnabled = _managedInstall && StartupRegistration.IsEnabled();
        editableSettings.StartWithWindows = startupWasEnabled;
        var settingsForm = new SettingsForm(editableSettings, _managedInstall);
        _settingsForm = settingsForm;
        settingsForm.MinimizeToTray = _settings.MinimizeToTray;
        settingsForm.SettingsSaved += settings => ApplySettings(settings, startupWasEnabled);
        settingsForm.FormClosed += (_, _) => _settingsForm = null;
        settingsForm.Show();
        settingsForm.Activate();
    }

    private void ApplySettings(AppSettings settings, bool startupWasEnabled)
    {
        settings.Normalize();
        var changeStartup = _managedInstall && settings.StartWithWindows != startupWasEnabled;
        if (!changeStartup)
        {
            settings.StartWithWindows = _settings.StartWithWindows;
        }
        SettingsStore.Save(settings);
        if (changeStartup)
        {
            try
            {
                StartupRegistration.SetEnabled(settings.StartWithWindows);
            }
            catch
            {
                SettingsStore.Save(_settings);
                throw;
            }
        }
        _settings = settings;
        if (!_paused)
        {
            RequestImmediateSample();
        }
        if (_flyout.Visible)
        {
            _flyout.SetRefreshInterval(settings.RefreshIntervalSeconds);
            _flyout.ApplySnapshot(_snapshot, settings.ShowTemperature, settings.GroupProcessesByName);
        }
    }

    private void SetRefreshInterval(int seconds)
    {
        _settings.RefreshIntervalSeconds = seconds;
        SettingsStore.Save(_settings);
        if (!_paused)
        {
            RequestImmediateSample();
        }
    }

    private void TerminateProcess(int processId, string expectedName, long expectedStartTimeUtcTicks, bool entireTree)
    {
        Process? process = null;
        try
        {
            process = Process.GetProcessById(processId);
            var expectedProcessName = Path.GetFileNameWithoutExtension(expectedName);
            if (!string.Equals(process.ProcessName, expectedProcessName, StringComparison.OrdinalIgnoreCase))
            {
                MessageBox.Show("This process entry is stale. The process list will refresh before you try again.",
                    "GPU Memory", MessageBoxButtons.OK, MessageBoxIcon.Information);
                RequestImmediateSample();
                return;
            }
            if (expectedStartTimeUtcTicks != 0 &&
                process.StartTime.ToUniversalTime().Ticks != expectedStartTimeUtcTicks)
            {
                MessageBox.Show("This process entry is stale. The process list will refresh before you try again.",
                    "GPU Memory", MessageBoxButtons.OK, MessageBoxIcon.Information);
                RequestImmediateSample();
                return;
            }
            process.Kill(entireProcessTree: entireTree);
            _ = RefreshAfterTerminationAsync(process);
            process = null;
        }
        catch (ArgumentException)
        {
            RequestImmediateSample();
        }
        catch (Exception exception)
        {
            AppLog.Error($"Could not terminate process {processId}", exception);
            MessageBox.Show($"Could not end this process.\r\n\r\n{exception.Message}",
                "GPU Memory", MessageBoxButtons.OK, MessageBoxIcon.Warning);
        }
        finally
        {
            process?.Dispose();
        }
    }

    private async Task RefreshAfterTerminationAsync(Process process)
    {
        try
        {
            await process.WaitForExitAsync();
        }
        catch (Exception exception)
        {
            AppLog.Error("Could not confirm process termination", exception);
        }
        finally
        {
            process.Dispose();
            if (!_shuttingDown && !_paused)
            {
                RequestImmediateSample();
            }
        }
    }

    private void ExitApplication()
    {
        _shuttingDown = true;
        _pollTimer.Dispose();
        _powerTimer.Dispose();
        _trayIcon.Visible = false;
        _trayIcon.Dispose();
        _trayMenu.Dispose();
        TrayIconFactory.DisposeCache();
        _flyout.Dispose();
        _settingsForm?.Dispose();
        _uiDispatcher.Dispose();
        lock (_monitorLock) _monitor.Dispose();
        ExitThread();
    }

    protected override void ExitThreadCore()
    {
        if (!_shuttingDown)
        {
            ExitApplication();
        }
        base.ExitThreadCore();
    }

    private static string BuildTooltip(GpuSnapshot snapshot, GpuPowerReading power, bool showTemperature)
    {
        var sb = new StringBuilder("GPU ", 64);
        if (snapshot.TotalBytes > 0)
        {
            sb.Append($"{UiTheme.ToGb(snapshot.UsedBytes):0.0}/{UiTheme.ToGb(snapshot.TotalBytes):0.0} GB");
        }
        else
        {
            sb.Append($"{UiTheme.ToGb(snapshot.UsedBytes):0.0} GB");
        }

        if (showTemperature && snapshot.TemperatureCelsius is int temp)
        {
            sb.Append($" · {temp}°C");
        }

        if (power.InstantWatts is double watts)
        {
            sb.Append($" · {watts:0}W");
        }

        var value = sb.ToString();
        return value.Length <= 63 ? value : value[..63];
    }
}
