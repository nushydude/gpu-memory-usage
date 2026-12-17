$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/../scripts/common.ps1"
. "$PSScriptRoot/../scripts/deployment.ps1"

# Inject startup and launch outcomes while exercising real disk writes and recovery.
$script:startup = $null
$script:rejectLaunch = $false
function Get-StartupCommand { return $script:startup }
function Set-StartupCommand([string]$Command) { $script:startup = if ($Command) { $Command } }
function Test-DefaultStartupPreference { return $true }
function Start-VerifiedMonitor([string]$Executable) {
    if (-not [IO.File]::Exists($Executable)) { throw 'Test expected an executable.' }
    if ($script:rejectLaunch) { throw 'Injected startup failure' }
}
function Assert-Condition([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw $Message }
}

$root = Join-Path $RepositoryRoot 'artifacts'
$name = 'deployment-smoke-' + [guid]::NewGuid().ToString('N')
$fixture = Join-Path $root $name
Assert-PlainPath $fixture
try {
    $target = Join-Path $fixture 'install[custom]'
    $stage = Join-Path $fixture 'stage[new]'
    $empty = Join-Path $fixture 'empty'
    foreach ($directory in $target, $stage, $empty) { [void][IO.Directory]::CreateDirectory($directory) }
    $exe = Join-Path $target 'GpuMemoryMonitor.exe'
    $stagedExe = Join-Path $stage 'GpuMemoryMonitor.exe'
    $symbols = Join-Path $stage 'GpuMemoryMonitor.pdb'
    $sentinel = Join-Path $target 'unrelated.txt'
    $stale = Join-Path $stage 'unrelated-old-output.dll'
    [IO.File]::WriteAllText($sentinel, 'keep')
    [IO.File]::WriteAllText($stale, 'never copy')
    [IO.File]::WriteAllText($stagedExe, 'release one')
    [IO.File]::WriteAllText($symbols, 'release one symbols')
    $stateDirectory = Initialize-DeploymentState $target
    $state = Restore-InterruptedDeployment $target $stateDirectory
    $one = Get-Payload $stage
    Invoke-ReleaseChange $target $stateDirectory $state $stage $one -VerifyLaunch -InitializeStartup
    Assert-Payload $target $one
    Assert-Condition ($script:startup -eq ('"' + $exe + '"')) 'Fresh install did not set startup.'
    Assert-Condition (-not [IO.File]::Exists((Join-Path $target 'unrelated-old-output.dll'))) 'Copied stale output.'
    $state = Restore-InterruptedDeployment $target $stateDirectory
    Assert-Condition (-not $state.Rollback) 'A first install should not have a rollback.'

    [IO.File]::WriteAllText($stagedExe, 'release two')
    [IO.File]::Delete($symbols)
    $two = Get-Payload $stage
    $script:rejectLaunch = $true
    try {
        Invoke-ReleaseChange $target $stateDirectory $state $stage $two -VerifyLaunch
        throw 'Expected launch failure.'
    } catch {
        if ($_.Exception.Message -ne 'Injected startup failure') { throw }
    }
    Assert-Payload $target $one

    $script:rejectLaunch = $false
    Invoke-ReleaseChange $target $stateDirectory $state $stage $two -VerifyLaunch
    Assert-Payload $target $two
    $state = Restore-InterruptedDeployment $target $stateDirectory
    $snapshot = Get-SnapshotPath $stateDirectory $state.Rollback
    Assert-Condition ([bool]$state.RollbackReadyProtocol) 'Rollback lost the previous launch protocol.'
    Assert-Payload $snapshot $one
    Invoke-ReleaseChange $target $stateDirectory $state $snapshot $state.RollbackPayload -VerifyLaunch
    Assert-Payload $target $one
    $state = Restore-InterruptedDeployment $target $stateDirectory
    Assert-Condition (@(Get-ChildItem -LiteralPath $stateDirectory -Directory).Count -eq 1) 'Expected exactly one rollback.'

    # Simulate a process interruption after changing only the installed EXE.
    $transaction = 'snapshot-' + [guid]::NewGuid().ToString('N')
    $pendingSnapshot = Get-SnapshotPath $stateDirectory $transaction
    [void][IO.Directory]::CreateDirectory($pendingSnapshot)
    Copy-Payload $target $pendingSnapshot $one
    Write-DeploymentJson (Join-Path $stateDirectory 'pending.json') @{ Transaction = $transaction; PreviousPayload = $one }
    [IO.File]::WriteAllText($exe, 'partially replaced')
    $state = Restore-InterruptedDeployment $target $stateDirectory
    Assert-Payload $target $one

    # Simulate interruption just after committing, with the journal still present.
    Write-DeploymentJson (Join-Path $stateDirectory 'pending.json') @{ Transaction = $state.Transaction; PreviousPayload = $two }
    $state = Restore-InterruptedDeployment $target $stateDirectory
    Assert-Payload $target $one

    $script:startup = '"C:\Elsewhere\GpuMemoryMonitor.exe"'
    Invoke-ReleaseChange $target $stateDirectory $state $empty @{} -Removing
    Assert-Payload $target @{}
    Assert-Condition ($script:startup -eq '"C:\Elsewhere\GpuMemoryMonitor.exe"') 'Removed another copy from startup.'
    Assert-Condition ([IO.File]::ReadAllText($sentinel) -eq 'keep') 'Changed an unrelated file.'
    $state = Restore-InterruptedDeployment $target $stateDirectory
    Assert-Condition (@(Get-ChildItem -LiteralPath $stateDirectory -Directory).Count -eq 0) 'Uninstall left a rollback behind.'

    Invoke-ReleaseChange $target $stateDirectory $state $stage $two -VerifyLaunch
    $state = Restore-InterruptedDeployment $target $stateDirectory
    $script:startup = '"' + $exe + '"'
    Invoke-ReleaseChange $target $stateDirectory $state $empty @{} -Removing
    Assert-Condition (-not $script:startup) 'The removed installation still owns startup.'
    Assert-Payload $target @{}
    Write-Host 'PASS - deployment, failed launch recovery, interrupted update, rollback, and uninstall.'

    $checkout = Join-Path $fixture 'checkout'
    [void][IO.Directory]::CreateDirectory($checkout)
    Copy-Item -LiteralPath (Join-Path $RepositoryRoot 'scripts') -Destination $checkout -Recurse
    $generated = Join-Path $checkout 'src/GpuMemoryMonitor/bin'
    $registered = Join-Path $checkout 'tests/RenderingSmoke/bin'
    $retained = Join-Path $checkout 'artifacts/previous-install'
    foreach ($path in $generated, $registered, $retained) { [void][IO.Directory]::CreateDirectory($path) }
    $protectedExecutable = Join-Path $registered 'GpuMemoryMonitor.exe'
    $protectedStartup = '"' + $protectedExecutable + '"'
    [IO.File]::WriteAllText($protectedExecutable, 'registered')
    [IO.File]::WriteAllText((Join-Path $retained 'GpuMemoryMonitor.exe'), 'retained')
    [IO.File]::AppendAllText((Join-Path $checkout 'scripts/common.ps1'), @'

function Get-StartupCommand { return $protectedStartup }
function Get-MonitorProcesses { }
'@)
    $cleanup = Join-Path $checkout 'scripts/clean.ps1'
    $junction = Join-Path $checkout 'src/GpuMemoryMonitor/obj'
    New-Item -ItemType Junction -Path $junction -Target $target | Out-Null
    try {
        & $cleanup
        Assert-Condition ([IO.Directory]::Exists($generated)) 'Preview removed generated output.'
        & $cleanup -Apply
        Assert-Condition (-not [IO.Directory]::Exists($generated)) 'Cleanup left unused generated output.'
        Assert-Condition ([IO.Directory]::Exists($junction)) 'Cleanup removed a junction.'
        Assert-Condition ([IO.File]::Exists($protectedExecutable)) 'Cleanup removed the registered executable.'
        Assert-Condition ([IO.Directory]::Exists($retained)) 'Cleanup removed an unselected snapshot.'
        Assert-Condition ([IO.File]::Exists($sentinel)) 'Cleanup crossed the junction.'
    } finally {
        [IO.Directory]::Delete($junction)
    }
    Write-Host 'PASS - cleanup preview, generated output, startup protection, junctions, and snapshot retention.'
} finally {
    Remove-OwnedTree $root $name
}
