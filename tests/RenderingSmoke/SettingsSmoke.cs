using GpuMemoryMonitor.Models;
using GpuMemoryMonitor.UI;

internal static class SettingsSmoke
{
    internal static void Run(bool preview)
    {
        var original = new AppSettings { StartWithWindows = false, MinimizeToTray = true, ShowTemperature = true, RefreshIntervalSeconds = 5 };
        using var form = new SettingsForm(original);
        var firstPaint = new Dictionary<Control, double>();
        foreach (var control in Descendants(form))
        {
            if (control is SettingsSwitch toggle)
                toggle.FramePainted += (_, _) => firstPaint.TryAdd(control, form.Opacity);
            else
                control.Paint += (_, _) => firstPaint.TryAdd(control, form.Opacity);
        }
        AppSettings? saved = null;
        form.SettingsSaved += settings => saved = settings;
        using var timer = new System.Windows.Forms.Timer { Interval = 400 };
        var stage = 0;
        timer.Tick += (_, _) =>
        {
            try
            {
                var controls = Descendants(form).ToArray();
                foreach (var control in controls.Where(c => c.Visible && c is Label or Button or SettingsSwitch or DarkDropdown))
                {
                    if (!firstPaint.TryGetValue(control, out var opacity) || opacity != 0)
                        throw new InvalidOperationException($"{control.GetType().Name} {control.Text} was revealed before painting (recorded: {firstPaint.ContainsKey(control)}, opacity: {opacity}, state: {form.WindowState}, visible: {form.Visible}).");
                    if (!control.Parent!.ClientRectangle.Contains(control.Bounds))
                        throw new InvalidOperationException($"{control.Text} is outside its container: {control.Bounds}.");
                }
                switch (stage++)
                {
                    case 0:
                        form.Hide();
                        firstPaint.Clear();
                        form.Show();
                        Console.WriteLine("PASS: settings paints before showing; all controls fit.");
                        break;
                    case 1:
                        form.WindowState = FormWindowState.Minimized;
                        if (form.Visible)
                            throw new InvalidOperationException("Minimizing did not hide settings to the tray.");
                        firstPaint.Clear();
                        form.RestoreAndShow();
                        Console.WriteLine("PASS: minimize and restore preserve the settings window.");
                        break;
                    case 2:
                        controls.OfType<CheckBox>().Single(c => c.AccessibleName == "Show GPU temperature").Checked = false;
                        controls.OfType<DarkDropdown>().Single().SelectedValue = 10;
                        if (!original.ShowTemperature || original.RefreshIntervalSeconds != 5)
                            throw new InvalidOperationException("Editing mutated the original settings before saving.");
                        if (preview) { timer.Stop(); return; }
                        controls.OfType<Button>().Single(b => b.Text == "Save changes").PerformClick();
                        if (saved is null || saved.ShowTemperature || saved.RefreshIntervalSeconds != 10)
                            throw new InvalidOperationException("Save did not emit edited settings.");
                        Console.WriteLine("PASS: reopen stays painted; edits save without mutating the source.");
                        timer.Stop();
                        break;
                }
            }
            catch (Exception exception)
            {
                Console.Error.WriteLine(exception);
                Environment.ExitCode = 1;
                timer.Stop();
                form.Close();
            }
        };
        form.Shown += (_, _) => timer.Start();
        Application.Run(form);
        if (!preview && Environment.ExitCode == 0)
        {
            using var cancel = new SettingsForm(original);
            cancel.SettingsSaved += _ => throw new InvalidOperationException("Cancel saved changes.");
            cancel.Shown += (_, _) => cancel.BeginInvoke(() =>
            {
                Descendants(cancel).OfType<CheckBox>().First().Checked = true;
                Descendants(cancel).OfType<Button>().Single(b => b.Text == "Cancel").PerformClick();
            });
            Application.Run(cancel);
            Console.WriteLine("PASS: cancel discards changes.");
        }
    }

    private static IEnumerable<Control> Descendants(Control parent)
    {
        foreach (Control child in parent.Controls)
        {
            yield return child;
            foreach (var descendant in Descendants(child)) yield return descendant;
        }
    }
}
