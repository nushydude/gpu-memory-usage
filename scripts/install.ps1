[CmdletBinding()]
param(
    [string]$InstallDirectory = 'C:\Apps\GpuMemoryMonitor',
    [ValidateSet('Rust', 'Portable', 'FrameworkDependent')][string]$Profile = 'Rust',
    [switch]$Rollback,
    [switch]$Uninstall
)

$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/common.ps1"
. "$PSScriptRoot/deployment.ps1"

if ($Rollback -and $Uninstall) { throw 'Choose either -Rollback or -Uninstall.' }
$directory = [IO.Path]::TrimEndingDirectorySeparator(
    $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($InstallDirectory))
if (Test-PathWithin $RepositoryRoot $directory) { throw 'Choose a dedicated application directory.' }

Invoke-DeploymentLock {
    Assert-MonitorStopped $directory -BeforeLaunch:(-not $Uninstall)
    Assert-PlainPath $directory
    $exe = Join-Path $directory 'GpuMemoryMonitor.exe'
    $stateDirectory = $null
    $state = @{}
    if ($Uninstall -or (Test-Path -LiteralPath (Join-Path $directory '.gpu-memory-monitor'))) {
        $stateDirectory = Initialize-DeploymentState $directory -Removing:$Uninstall
        if ($stateDirectory) { $state = Restore-InterruptedDeployment $directory $stateDirectory }
    }
    if ($Uninstall) {
        if (-not $stateDirectory) {
            $startup = Get-StartupCommand
            if ((Get-StartupExecutable $startup) -eq $exe -and (Get-StartupCommand) -ceq $startup) {
                Set-StartupCommand $null
                Write-Host "Removed Windows startup for the missing installation at $directory."
            } else {
                Write-Host "No GPU Memory Monitor installation found at $directory."
            }
            return
        }
        Invoke-ReleaseChange $directory $stateDirectory $state $stateDirectory @{} -Removing
        foreach ($name in 'deployment.json', 'deployment.json.tmp', 'pending.json.tmp', 'owner') {
            $path = Join-Path $stateDirectory $name
            Assert-PlainPath $path
            [IO.File]::Delete($path)
        }
        if (-not (Get-ChildItem -LiteralPath $stateDirectory -Force | Select-Object -First 1)) {
            [IO.Directory]::Delete($stateDirectory)
        }
        Write-Host "Uninstalled GPU Memory Monitor from $directory. User settings and logs were retained."
        return
    }

    if ($Rollback) {
        if (-not $state.Rollback) { throw "No rollback is available in $directory." }
        $snapshot = Get-SnapshotPath $stateDirectory $state.Rollback
        Invoke-ReleaseChange $directory $stateDirectory $state $snapshot $state.RollbackPayload -VerifyLaunch:([bool]$state.RollbackReadyProtocol)
        if ($state.RollbackReadyProtocol) {
            Write-Host "Restored the previous release and verified startup from $directory."
        } else {
            Write-Host "Restored the legacy release to $directory. Start it manually."
        }
        return
    }

    $stage = New-DeploymentStage
    try {
        $publish = Join-Path $stage 'publish'
        Publish-ToStage $stage $Profile
        $payload = Get-Payload $publish
        if (-not $payload.ContainsKey('GpuMemoryMonitor.exe') -or
            (Get-ChildItem -LiteralPath $publish -Force | Where-Object { $_.PSIsContainer -or $_.Name -notin $PayloadNames })) {
            throw "Unexpected publish output for $Profile in $publish."
        }
        Assert-MonitorStopped $directory -BeforeLaunch

        if (-not $stateDirectory) { $stateDirectory = Initialize-DeploymentState $directory }
        $current = Get-Payload $directory
        $firstInstall = -not $current.ContainsKey('GpuMemoryMonitor.exe')
        $samePayload = $state.ReadyProtocol -and $current.Count -eq $payload.Count -and
            -not ($payload.Keys | Where-Object { $payload[$_] -ne $current[$_] })
        if ($samePayload) {
            $process = Start-VerifiedMonitor $exe
            $process.Dispose()
            Write-Host "This release is already installed. Verified startup from $directory."
        } else {
            Invoke-ReleaseChange $directory $stateDirectory $state $publish $payload -VerifyLaunch -InitializeStartup:$firstInstall
            Write-Host "Installed GPU Memory Monitor and verified startup from $directory."
        }
    } finally {
        try { Remove-OwnedTree (Split-Path -LiteralPath $stage) ([IO.Path]::GetFileName($stage)) } catch {
            Write-Warning "Could not clean the deployment stage at $stage. $($_.Exception.Message)"
        }
    }
}
