function Write-DeploymentJson {
    param([string]$Path, $Value)
    $temporary = "$Path.tmp"
    Assert-PlainPath $Path
    Assert-PlainPath $temporary
    [IO.File]::WriteAllText($temporary, (ConvertTo-Json -InputObject $Value -Depth 5 -Compress))
    [IO.File]::Move($temporary, $Path, $true)
}

function Read-DeploymentJson {
    param([string]$Path)
    Assert-PlainPath $Path
    if ([IO.File]::Exists($Path)) {
        return ConvertFrom-Json -AsHashtable -InputObject ([IO.File]::ReadAllText($Path))
    }
    return @{}
}

function Get-SnapshotPath {
    param([string]$StateDirectory, [string]$Name)
    if ($Name -cnotmatch '^snapshot-[0-9a-f]{32}$') { throw "Invalid rollback snapshot '$Name'." }
    return Join-Path $StateDirectory $Name
}

function Remove-OldSnapshots {
    param([string]$StateDirectory, [string]$Keep)
    $registered = Get-StartupExecutable (Get-StartupCommand)
    foreach ($item in Get-ChildItem -LiteralPath $StateDirectory -Directory -Force) {
        if ($item.Name -cmatch '^snapshot-[0-9a-f]{32}$' -and $item.Name -ne $Keep) {
            Assert-PlainPath $item.FullName
            if ($registered -and (Test-PathWithin $registered $item.FullName)) {
                throw "Windows startup still points into rollback folder $($item.FullName)."
            }
            Assert-MonitorStopped $item.FullName
            $entries = @(Get-ChildItem -LiteralPath $item.FullName -Force)
            foreach ($entry in $entries) {
                if ($entry.PSIsContainer -or $entry.Name -notin $PayloadNames) {
                    throw "Unexpected content in rollback folder $($item.FullName)."
                }
                Assert-PlainPath $entry.FullName
            }
            foreach ($entry in $entries) { [IO.File]::Delete($entry.FullName) }
            [IO.Directory]::Delete($item.FullName)
        }
    }
}

function Initialize-DeploymentState {
    param([string]$Directory, [switch]$Removing)
    Assert-PlainPath $Directory
    $state = Join-Path $Directory '.gpu-memory-monitor'
    $marker = Join-Path $state 'owner'
    Assert-PlainPath $marker
    $existing = Get-Payload $Directory
    if (-not [IO.Directory]::Exists($state)) {
        $exe = Join-Path $Directory 'GpuMemoryMonitor.exe'
        if (($existing.Count -gt 0 -and -not $existing.ContainsKey('GpuMemoryMonitor.exe')) -or
            ($existing.ContainsKey('GpuMemoryMonitor.exe') -and
            [Diagnostics.FileVersionInfo]::GetVersionInfo($exe).OriginalFilename -ne 'GpuMemoryMonitor.dll')) {
            throw "Found files with reserved names in $Directory that do not belong to GPU Memory Monitor."
        }
        if ($Removing -and $existing.Count -eq 0) { return }
        [void][IO.Directory]::CreateDirectory($state)
    }
    if (-not [IO.File]::Exists($marker) -and
        -not (Get-ChildItem -LiteralPath $state -Force | Select-Object -First 1)) {
        [IO.File]::WriteAllText($marker, $DeploymentOwner)
    }
    if (-not [IO.File]::Exists($marker) -or [IO.File]::ReadAllText($marker) -cne $DeploymentOwner) {
        throw "Unexpected deployment metadata at $state."
    }
    return $state
}

function Restore-InterruptedDeployment {
    param([string]$Directory, [string]$StateDirectory)
    $statePath = Join-Path $StateDirectory 'deployment.json'
    $journalPath = Join-Path $StateDirectory 'pending.json'
    $state = Read-DeploymentJson $statePath
    $pending = Read-DeploymentJson $journalPath
    if ($pending.Count -gt 0) {
        if ($state.Transaction -ne $pending.Transaction) {
            $snapshot = Get-SnapshotPath $StateDirectory $pending.Transaction
            Copy-Payload $snapshot $Directory $pending.PreviousPayload
            if ($pending.StartupChanged -and (Get-StartupCommand) -ceq $pending.StartupAfter) {
                Set-StartupCommand $pending.StartupBefore
            }
            Write-Warning "Restored the previous files after an interrupted deployment in $Directory."
        }
        [IO.File]::Delete($journalPath)
    }
    Remove-OldSnapshots $StateDirectory $state.Rollback
    return $state
}

function Invoke-ReleaseChange {
    param(
        [string]$Directory,
        [string]$StateDirectory,
        [System.Collections.IDictionary]$State,
        [string]$Source,
        [System.Collections.IDictionary]$Payload,
        [switch]$VerifyLaunch,
        [switch]$Removing,
        [switch]$InitializeStartup
    )
    Assert-Payload $Source $Payload
    $oldPayload = Get-Payload $Directory
    $transaction = 'snapshot-' + [guid]::NewGuid().ToString('N')
    $snapshot = Get-SnapshotPath $StateDirectory $transaction
    [void][IO.Directory]::CreateDirectory($snapshot)
    Copy-Payload $Directory $snapshot $oldPayload

    $exe = Join-Path $Directory 'GpuMemoryMonitor.exe'
    $startupBefore = Get-StartupCommand
    $startupAfter = $startupBefore
    if ($Removing -and (Get-StartupExecutable $startupBefore) -eq $exe) {
        $startupAfter = $null
    } elseif ($InitializeStartup -and -not $startupBefore) {
        try {
            if (Test-DefaultStartupPreference) { $startupAfter = '"' + $exe + '"' }
        } catch {
            Write-Warning "Could not read the startup preference. Configure it from Settings. $($_.Exception.Message)"
        }
    }
    $startupChanged = $startupAfter -cne $startupBefore
    $journalPath = Join-Path $StateDirectory 'pending.json'
    Write-DeploymentJson $journalPath @{
        Transaction = $transaction
        PreviousPayload = $oldPayload
        StartupBefore = $startupBefore
        StartupAfter = $startupAfter
        StartupChanged = $startupChanged
    }

    $process = $null
    try {
        Copy-Payload $Source $Directory $Payload
        if ($VerifyLaunch) { $process = Start-VerifiedMonitor $exe }
        if ($startupChanged -and (Get-StartupCommand) -ceq $startupBefore) {
            try { Set-StartupCommand $startupAfter } catch {
                if ($Removing) { throw }
                Write-Warning "Could not enable Windows startup. Configure it from Settings. $($_.Exception.Message)"
            }
        }

        $keepBackup = -not $Removing -and $oldPayload.ContainsKey('GpuMemoryMonitor.exe')
        Write-DeploymentJson (Join-Path $StateDirectory 'deployment.json') @{
            Transaction = $transaction
            ReadyProtocol = [bool]$VerifyLaunch
            ActiveExecutableHash = $Payload['GpuMemoryMonitor.exe']
            Rollback = if ($keepBackup) { $transaction }
            RollbackPayload = if ($keepBackup) { $oldPayload }
            RollbackReadyProtocol = [bool]$State.ReadyProtocol -and
                $State.ActiveExecutableHash -eq $oldPayload['GpuMemoryMonitor.exe']
        }
    } catch {
        Stop-StartedMonitor $process
        try {
            [void](Restore-InterruptedDeployment $Directory $StateDirectory)
        } catch {
            throw "Deployment failed and recovery could not finish. Exit the tray app and rerun the command to retry recovery. $($_.Exception.Message)"
        }
        throw
    } finally {
        if ($process) { $process.Dispose() }
    }

    try {
        [void](Restore-InterruptedDeployment $Directory $StateDirectory)
    } catch {
        if ($Removing) { throw "Files were uninstalled. Rerun uninstall to finish cleanup. $($_.Exception.Message)" }
        Write-Warning "Deployment committed. Run maintenance again to finish removing obsolete backup files. $($_.Exception.Message)"
    }
}

function Test-DefaultStartupPreference {
    $settings = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'GpuMemoryMonitor/settings.json'
    if ([IO.File]::Exists($settings)) {
        $saved = ConvertFrom-Json -AsHashtable -InputObject ([IO.File]::ReadAllText($settings))
        if ($saved.StartWithWindows -eq $false) { return $false }
    }
    return $true
}

function Get-DeploymentStages {
    $artifactRoot = Join-Path $RepositoryRoot 'artifacts'
    Assert-PlainPath $artifactRoot
    if (-not [IO.Directory]::Exists($artifactRoot)) { return }
    foreach ($stage in Get-ChildItem -LiteralPath $artifactRoot -Directory -Force) {
        if ($stage.Name -cmatch '^\.deploy-[0-9a-f]{32}$') {
            $marker = Join-Path $stage.FullName 'owner'
            Assert-PlainPath $marker
            if ([IO.File]::Exists($marker) -and [IO.File]::ReadAllText($marker) -ceq $DeploymentOwner) { $stage }
        }
    }
}

function New-DeploymentStage {
    $artifactRoot = Join-Path $RepositoryRoot 'artifacts'
    $stage = Join-Path $artifactRoot ('.deploy-' + [guid]::NewGuid().ToString('N'))
    Assert-PlainPath $stage
    [void][IO.Directory]::CreateDirectory($stage)
    [IO.File]::WriteAllText((Join-Path $stage 'owner'), $DeploymentOwner)
    return $stage
}

function Publish-ToStage {
    param([string]$Stage, [string]$PublishProfile)
    $publishDir = Join-Path $Stage 'publish'
    if ($PublishProfile -eq 'Rust') {
        $manifest = Join-Path $RepositoryRoot 'rust/Cargo.toml'
        & cargo build --release --manifest-path $manifest
        if ($LASTEXITCODE -ne 0) { throw "cargo build exited with code $LASTEXITCODE." }
        [void][IO.Directory]::CreateDirectory($publishDir)
        [IO.File]::Copy((Join-Path $RepositoryRoot 'rust/target/release/GpuMemoryMonitor.exe'), (Join-Path $publishDir 'GpuMemoryMonitor.exe'), $true)
        return
    }
    Invoke-Dotnet @('publish', $ProjectPath, '-c', 'Release', "-p:PublishProfile=$PublishProfile",
        '--artifacts-path', (Join-Path $Stage 'build'), '-o', $publishDir)
}
