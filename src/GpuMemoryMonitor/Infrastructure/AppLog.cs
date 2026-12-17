namespace GpuMemoryMonitor.Infrastructure;

internal static class AppLog
{
    private const long MaxLogBytes = 256 * 1024;
    private static readonly object Gate = new();
    public static string LogDirectory { get; } = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "GpuMemoryMonitor");
    private static readonly string LogPath = Path.Combine(LogDirectory, "app.log");
    private static readonly string BackupLogPath = Path.Combine(LogDirectory, "app.log.1");

    public static void Error(string message, Exception exception)
    {
        try
        {
            lock (Gate)
            {
                Directory.CreateDirectory(LogDirectory);
                if (File.Exists(LogPath) && new FileInfo(LogPath).Length > MaxLogBytes)
                {
                    File.Move(LogPath, BackupLogPath, overwrite: true);
                }

                File.AppendAllText(LogPath,
                    $"{DateTimeOffset.Now:O} {message}: {exception}\r\n");
            }
        }
        catch
        {
            // Logging must never prevent tray monitoring from continuing.
        }
    }
}
