$RepositoryRoot = Split-Path -Parent $PSScriptRoot
$ProjectPath = Join-Path $RepositoryRoot 'src/GpuMemoryMonitor/GpuMemoryMonitor.csproj'
$DefaultInstallDirectory = 'C:\Apps\GpuMemoryMonitor'
$PayloadNames = @('GpuMemoryMonitor.exe', 'GpuMemoryMonitor.pdb')
$RunKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$RunName = 'GpuMemoryMonitor'
$DeploymentOwner = 'GpuMemoryMonitor deployment 1'

function Get-DotnetSdk {
    $command = Get-Command dotnet -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    foreach ($candidate in @($command.Source, (Join-Path $RepositoryRoot '.tools/dotnet/dotnet.exe'))) {
        if ($candidate -and (Test-Path -LiteralPath $candidate -PathType Leaf) -and
            (& $candidate --list-sdks | Select-String '^10\.')) {
            return $candidate
        }
    }
    throw 'Install the .NET 10 SDK or place it under .tools/dotnet, then retry.'
}

function Invoke-Dotnet {
    param([string[]]$Arguments)
    $sdk = Get-DotnetSdk
    Push-Location -LiteralPath $RepositoryRoot
    try {
        & $sdk @Arguments
        if ($LASTEXITCODE -ne 0) { throw "dotnet exited with code $LASTEXITCODE." }
    } finally {
        Pop-Location
    }
}

function Invoke-DeploymentLock {
    param([scriptblock]$Operation)
    $mutex = [Threading.Mutex]::new($false, 'Global\GpuMemoryMonitor.Deployment')
    try {
        try { $locked = $mutex.WaitOne(0) } catch [Threading.AbandonedMutexException] { $locked = $true }
        if (-not $locked) { throw 'Another GPU Memory Monitor deployment or maintenance command is running.' }
        try { & $Operation } finally { $mutex.ReleaseMutex() }
    } finally {
        $mutex.Dispose()
    }
}

function Assert-PlainPath {
    param([string]$Path)
    $current = [IO.Path]::GetFullPath($Path)
    while ($current) {
        $attributes = 0
        try {
            $attributes = [IO.File]::GetAttributes($current)
        } catch [IO.FileNotFoundException], [IO.DirectoryNotFoundException] {
            # Missing output paths are valid; still inspect every ancestor.
        }
        if ($attributes -band [IO.FileAttributes]::ReparsePoint) {
            throw "Reparse points are unsupported in managed paths. Found $current."
        }
        $current = [IO.Path]::GetDirectoryName($current)
    }
}

function Test-PathWithin {
    param([string]$Path, [string]$Directory)
    $pathFull = [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath($Path))
    $dirFull = [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath($Directory))
    return $pathFull -eq $dirFull -or $pathFull.StartsWith(
        $dirFull.TrimEnd('\', '/') + '\', [StringComparison]::OrdinalIgnoreCase)
}

function Remove-OwnedTree {
    param([string]$Parent, [string]$ChildName)
    if ([IO.Path]::GetFileName($ChildName) -ne $ChildName -or $ChildName -in '.', '..' -or -not $ChildName) {
        throw "Invalid cleanup directory name '$ChildName'."
    }
    $parentFull = [IO.Path]::GetFullPath($Parent)
    $target = [IO.Path]::GetFullPath((Join-Path $parentFull $ChildName))
    if ($target -eq $parentFull -or -not (Test-PathWithin $target $parentFull)) {
        throw "Unsafe cleanup target $target."
    }
    Assert-PlainPath $target
    if (-not [IO.Directory]::Exists($target)) { return }
    if (Get-ChildItem -LiteralPath $target -Recurse -Force -Attributes ReparsePoint) {
        throw "Cleanup refused because $target contains a reparse point."
    }
    Remove-Item -LiteralPath $target -Recurse -Force
}

function Get-Payload {
    param([string]$Directory)
    Assert-PlainPath $Directory
    $payload = @{}
    foreach ($name in $PayloadNames) {
        $path = Join-Path $Directory $name
        Assert-PlainPath $path
        if ([IO.File]::Exists($path)) {
            $payload[$name] = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
        } elseif ([IO.Directory]::Exists($path)) {
            throw "Expected a file at $path."
        }
    }
    return $payload
}

function Assert-Payload {
    param([string]$Directory, [System.Collections.IDictionary]$Expected)
    $actual = Get-Payload $Directory
    if ($actual.Count -ne $Expected.Count) { throw "Unexpected payload in $Directory." }
    foreach ($name in $Expected.Keys) {
        if ($name -notin $PayloadNames -or $actual[$name] -ne $Expected[$name]) {
            throw "Payload verification failed for $name in $Directory."
        }
    }
}

function Copy-Payload {
    param([string]$Source, [string]$Destination, [System.Collections.IDictionary]$Payload)
    Assert-Payload $Source $Payload
    $current = Get-Payload $Destination
    foreach ($name in $PayloadNames) {
        $target = Join-Path $Destination $name
        if ($Payload.Contains($name)) {
            if ($current[$name] -ne $Payload[$name]) {
                [IO.File]::Copy((Join-Path $Source $name), $target, $true)
            }
        } elseif ($current.ContainsKey($name)) {
            [IO.File]::Delete($target)
        }
    }
    Assert-Payload $Destination $Payload
}

function Get-StartupCommand {
    if (Test-Path -LiteralPath $RunKey) {
        $key = Get-Item -LiteralPath $RunKey
        try {
            if ($RunName -in $key.GetValueNames()) { return $key.GetValue($RunName) }
        } finally {
            $key.Dispose()
        }
    }
}

function Set-StartupCommand {
    param([AllowNull()][string]$Command)
    if ($Command) {
        if (-not (Test-Path -LiteralPath $RunKey)) { New-Item -Path $RunKey -Force | Out-Null }
        New-ItemProperty -LiteralPath $RunKey -Name $RunName -Value $Command -PropertyType String -Force | Out-Null
    } else {
        Remove-ItemProperty -LiteralPath $RunKey -Name $RunName -ErrorAction Stop
    }
}

function Get-StartupExecutable {
    param([string]$Command)
    if (-not $Command) { return }
    $commandText = $Command.Trim()
    if ($commandText -match '^"([^"]+)"' -or $commandText -match '^(.+?\.exe)(?:\s|$)') {
        $exe = [Environment]::ExpandEnvironmentVariables($Matches[1])
        if ([IO.Path]::IsPathFullyQualified($exe)) { return [IO.Path]::GetFullPath($exe) }
    }
}

function Get-MonitorProcesses {
    Get-Process -Name GpuMemoryMonitor -ErrorAction SilentlyContinue
}

function Assert-MonitorStopped {
    param([string]$Directory, [switch]$BeforeLaunch)
    foreach ($process in Get-MonitorProcesses) {
        if (-not $process.Path -or (Test-PathWithin $process.Path $Directory) -or
            ($BeforeLaunch -and $process.SessionId -eq (Get-Process -Id $PID).SessionId)) {
            throw 'Exit GPU Memory Monitor from its tray menu, then rerun this command.'
        }
    }
}

function Start-VerifiedMonitor {
    param([string]$Executable)
    $eventName = 'Local\GpuMemoryMonitor.Ready.' + [guid]::NewGuid().ToString('N')
    $ready = [Threading.EventWaitHandle]::new($false, [Threading.EventResetMode]::ManualReset, $eventName)
    $process = $null
    try {
        $process = Start-Process -FilePath $Executable -ArgumentList '--ready-event', $eventName -PassThru
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while ($clock.Elapsed.TotalSeconds -lt 20) {
            if ($ready.WaitOne(100) -and -not $process.HasExited) { return $process }
            if ($process.HasExited) { throw "GPU Memory Monitor exited before becoming ready (code $($process.ExitCode))." }
        }
        throw 'GPU Memory Monitor did not signal readiness within 20 seconds.'
    } catch {
        Stop-StartedMonitor $process
        throw
    } finally {
        $ready.Dispose()
    }
}

function Stop-StartedMonitor {
    param([Diagnostics.Process]$Process)
    if ($Process -and -not $Process.HasExited) {
        try { $Process.Kill() } catch [InvalidOperationException] {
            if (-not $Process.HasExited) { throw }
        }
        if (-not $Process.WaitForExit(5000)) { throw 'Could not stop the failed launch.' }
    }
}
