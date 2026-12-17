using GpuMemoryMonitor.Infrastructure;
using GpuMemoryMonitor.Services;
using GpuMemoryMonitor.UI;

namespace GpuMemoryMonitor;

internal static class Program
{
    private const string MutexName = "Local\\GpuMemoryMonitor.SingleInstance";

    [STAThread]
    private static int Main(string[] args)
    {
        using var instanceMutex = new Mutex(initiallyOwned: true, MutexName, out var isFirstInstance);
        if (!isFirstInstance)
        {
            return 2;
        }

        ApplicationConfiguration.Initialize();
        Application.SetUnhandledExceptionMode(UnhandledExceptionMode.CatchException);
        Application.ThreadException += (_, args) => AppLog.Error("Unhandled UI exception", args.Exception);
        AppDomain.CurrentDomain.UnhandledException += (_, args) =>
        {
            if (args.ExceptionObject is Exception exception)
            {
                AppLog.Error("Unhandled application exception", exception);
            }
        };

        var settings = SettingsStore.Load();
        var managedInstall = StartupRegistration.IsManagedInstall;
        using var ready = managedInstall && args is ["--ready-event", var eventName]
            ? EventWaitHandle.OpenExisting(eventName)
            : null;
        var context = new TrayApplicationContext(settings, new GpuMonitorService(), managedInstall);
        if (ready is not null)
        {
            void SignalReady(object? sender, EventArgs eventArgs)
            {
                Application.Idle -= SignalReady;
                ready.Set();
            }
            Application.Idle += SignalReady;
        }
        Application.Run(context);
        return 0;
    }
}
