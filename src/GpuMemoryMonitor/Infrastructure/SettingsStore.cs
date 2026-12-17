using System.Text.Json;
using System.Text.Json.Serialization;
using GpuMemoryMonitor.Models;

namespace GpuMemoryMonitor.Infrastructure;

internal static class SettingsStore
{
    private static readonly string SettingsPath = Path.Combine(
        AppLog.LogDirectory, "settings.json");

    public static AppSettings Load()
    {
        try
        {
            if (File.Exists(SettingsPath))
            {
                var loaded = JsonSerializer.Deserialize(
                    File.ReadAllText(SettingsPath),
                    AppSettingsJsonContext.Default.AppSettings);
                if (loaded is not null)
                {
                    loaded.Normalize();
                    return loaded;
                }
            }
        }
        catch (Exception exception)
        {
            AppLog.Error("Could not read settings", exception);
        }

        return new AppSettings();
    }

    public static void Save(AppSettings settings)
    {
        settings.Normalize();
        var directory = Path.GetDirectoryName(SettingsPath)!;
        Directory.CreateDirectory(directory);
        var temporaryPath = SettingsPath + ".tmp";
        File.WriteAllText(
            temporaryPath,
            JsonSerializer.Serialize(settings, AppSettingsJsonContext.Default.AppSettings));
        File.Move(temporaryPath, SettingsPath, overwrite: true);
    }
}

[JsonSourceGenerationOptions(WriteIndented = true)]
[JsonSerializable(typeof(AppSettings))]
internal sealed partial class AppSettingsJsonContext : JsonSerializerContext;
