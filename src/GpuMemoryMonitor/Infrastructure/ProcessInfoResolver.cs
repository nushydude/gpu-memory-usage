using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

namespace GpuMemoryMonitor.Infrastructure;

internal static partial class ProcessInfoResolver
{
    private const uint ProcessQueryLimitedInformation = 0x1000;

    public static bool TryResolve(int processId, out string? executablePath, out long startTimeUtcTicks)
    {
        executablePath = null;
        startTimeUtcTicks = 0;

        using var processHandle = OpenProcess(ProcessQueryLimitedInformation, false, processId);
        if (processHandle.IsInvalid)
        {
            return false;
        }

        if (GetProcessTimes(processHandle, out var creationTime, out _, out _, out _))
        {
            var fileTime = ((long)creationTime.HighDateTime << 32) | creationTime.LowDateTime;
            if (fileTime > 0)
            {
                startTimeUtcTicks = DateTime.FromFileTimeUtc(fileTime).Ticks;
            }
        }

        unsafe
        {
            const int initialLength = 1024;
            char* stackBuffer = stackalloc char[initialLength];
            var length = (uint)initialLength;
            if (QueryFullProcessImageName(processHandle, 0, stackBuffer, ref length) && length > 0)
            {
                executablePath = new string(stackBuffer, 0, (int)length);
            }
        }

        return executablePath is not null || startTimeUtcTicks != 0;
    }

    public static string? GetExecutablePath(int processId)
    {
        return TryResolve(processId, out var executablePath, out _) ? executablePath : null;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct FileTime
    {
        public uint LowDateTime;
        public uint HighDateTime;
    }

    [LibraryImport("kernel32.dll", SetLastError = true)]
    private static partial SafeProcessHandle OpenProcess(
        uint desiredAccess,
        [MarshalAs(UnmanagedType.Bool)] bool inheritHandle,
        int processId);

    [LibraryImport("kernel32.dll", EntryPoint = "QueryFullProcessImageNameW", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static unsafe partial bool QueryFullProcessImageName(
        SafeProcessHandle process,
        uint flags,
        char* executableName,
        ref uint size);

    [LibraryImport("kernel32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool GetProcessTimes(
        SafeProcessHandle process,
        out FileTime creationTime,
        out FileTime exitTime,
        out FileTime kernelTime,
        out FileTime userTime);
}
