[CmdletBinding(SupportsShouldProcess)]
param(
    [string]$InstallDirectory = 'C:\Apps\GpuMemoryMonitor',
    [switch]$Apply,
    [switch]$IncludeLocalPublishes,
    [ValidateSet('before-opening-fix', 'before-settings-fix', 'previous-install')]
    [string[]]$RemoveSnapshots = @()
)

$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/common.ps1"
. "$PSScriptRoot/deployment.ps1"

function Test-ReleaseDirectory {
    param([string]$Path)
    $payload = Get-Payload $Path
    return $payload.ContainsKey('GpuMemoryMonitor.exe') -and
        -not (Get-ChildItem -LiteralPath $Path -Force | Where-Object { $_.PSIsContainer -or $_.Name -notin $PayloadNames })
}

function Assert-CleanupTarget {
    param([string]$Path)
    Assert-PlainPath $Path
    $startup = Get-StartupCommand
    $registered = Get-StartupExecutable $startup
    if ($startup -and -not $registered) { throw 'The Windows startup command could not be resolved.' }
    if ($registered -and (Test-PathWithin $registered $Path)) { throw 'Windows startup points here.' }
    foreach ($process in Get-MonitorProcesses) {
        if (-not $process.Path -or (Test-PathWithin $process.Path $Path)) {
            throw 'A running GPU Memory Monitor process could be using this directory.'
        }
    }
    if (Get-ChildItem -LiteralPath $Path -Recurse -Force -Attributes ReparsePoint) {
        throw 'A reparse point exists in this directory.'
    }
    if (Get-ChildItem -LiteralPath $Path -Recurse -Force -Directory -Filter '.gpu-memory-monitor') {
        throw 'This directory contains installation metadata.'
    }
}

$artifactRoot = Join-Path $RepositoryRoot 'artifacts'
$installed = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($InstallDirectory)
Invoke-DeploymentLock {
    Assert-PlainPath $artifactRoot
    $targets = @(
        foreach ($project in 'src/GpuMemoryMonitor', 'tests/RenderingSmoke') {
            foreach ($output in 'bin', 'obj') { Join-Path $RepositoryRoot "$project/$output" }
        }
        foreach ($stage in Get-DeploymentStages) { $stage.FullName }
    )

    $publish = Join-Path $artifactRoot 'publish'
    if ([IO.Directory]::Exists($publish)) {
        try {
            if (-not (Test-ReleaseDirectory $publish)) { throw 'The directory does not contain just a release payload.' }
            Assert-Payload $installed (Get-Payload $publish)
            if (Test-PathWithin $installed $publish) { throw 'This is the installed copy.' }
            $targets += $publish
        } catch {
            Write-Warning "Keeping $publish. $($_.Exception.Message)"
        }
    }
    if ($IncludeLocalPublishes -and [IO.Directory]::Exists($artifactRoot)) {
        foreach ($publishDirectory in Get-ChildItem -LiteralPath $artifactRoot -Directory -Force) {
            if ($publishDirectory.Name -match '^build-(Portable|FrameworkDependent)-[0-9a-f]{32}$') {
                try {
                    if (Test-ReleaseDirectory $publishDirectory.FullName) { $targets += $publishDirectory.FullName }
                } catch {
                    Write-Warning "Keeping $($publishDirectory.FullName). $($_.Exception.Message)"
                }
            }
        }
    }
    foreach ($snapshot in $RemoveSnapshots) {
        $path = Join-Path $artifactRoot $snapshot
        if ([IO.Directory]::Exists($path) -and (Test-ReleaseDirectory $path)) { $targets += $path }
    }

    foreach ($path in $targets | Sort-Object -Unique) {
        if (-not [IO.Directory]::Exists($path)) { continue }
        try {
            if (Test-PathWithin $installed $path) { throw 'This directory contains the installation path.' }
            Assert-CleanupTarget $path
            $bytes = [long](Get-ChildItem -LiteralPath $path -Recurse -Force -File | Measure-Object Length -Sum).Sum
            if ($Apply -and $PSCmdlet.ShouldProcess($path, 'Remove generated output')) {
                Remove-OwnedTree (Split-Path -LiteralPath $path) ([IO.Path]::GetFileName($path))
                Write-Host "Removed $path ($bytes bytes)"
            } elseif (-not $Apply) {
                Write-Host "Would remove $path ($bytes bytes)"
            }
        } catch {
            Write-Warning "Keeping $path. $($_.Exception.Message)"
        }
    }
    if (-not $Apply) { Write-Host 'Preview only. Use -Apply to remove eligible paths.' }
}
