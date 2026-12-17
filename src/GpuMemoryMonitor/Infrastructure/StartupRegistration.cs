using Microsoft.Win32;

namespace GpuMemoryMonitor.Infrastructure;

internal static class StartupRegistration
{
    private const string RunKeyPath = @"Software\Microsoft\Windows\CurrentVersion\Run";
    private const string ValueName = "GpuMemoryMonitor";
    private static readonly string OwnerMarker = Path.Combine(AppContext.BaseDirectory, ".gpu-memory-monitor", "owner");

    public static bool IsManagedInstall =>
        File.Exists(OwnerMarker) && File.ReadAllText(OwnerMarker) == "GpuMemoryMonitor deployment 1";

    public static bool IsEnabled()
    {
        using var key = Registry.CurrentUser.OpenSubKey(RunKeyPath, writable: false);
        return OwnsCommand(key?.GetValue(ValueName) as string);
    }

    public static void SetEnabled(bool enabled)
    {
        using var key = Registry.CurrentUser.CreateSubKey(RunKeyPath, writable: true);
        if (enabled)
        {
            key.SetValue(ValueName, $"\"{Application.ExecutablePath}\"", RegistryValueKind.String);
        }
        else if (OwnsCommand(key.GetValue(ValueName) as string))
        {
            key.DeleteValue(ValueName, throwOnMissingValue: false);
        }
    }

    private static bool OwnsCommand(string? command)
    {
        var value = command?.Trim();
        if (string.IsNullOrEmpty(value))
        {
            return false;
        }
        var endQuote = value[0] == '"' ? value.IndexOf('"', 1) : -1;
        var executable = endQuote > 0 ? value[1..endQuote] : value;
        return string.Equals(executable, Application.ExecutablePath, StringComparison.OrdinalIgnoreCase);
    }
}
