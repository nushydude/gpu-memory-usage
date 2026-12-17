[CmdletBinding()]
param(
    [ValidateSet('Build', 'Publish', 'FlyoutSmoke', 'SettingsSmoke', 'PowerSmoke')][string]$Action = 'Build',
    [ValidateSet('Portable', 'FrameworkDependent')][string]$Profile = 'Portable'
)

$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/common.ps1"
. "$PSScriptRoot/deployment.ps1"

Invoke-DeploymentLock {
    switch ($Action) {
        Build { Invoke-Dotnet @('build', $ProjectPath, '-c', 'Release') }
        Publish {
            $stage = New-DeploymentStage
            $artifacts = Split-Path -LiteralPath $stage
            try {
                Publish-ToStage $stage $Profile
                $output = Join-Path $artifacts ("build-$Profile-" + [guid]::NewGuid().ToString('N'))
                [IO.Directory]::Move((Join-Path $stage 'publish'), $output)
                Write-Host "Publish output is available at $output."
            } finally {
                Remove-OwnedTree $artifacts ([IO.Path]::GetFileName($stage))
            }
        }
        default {
            $project = Join-Path $RepositoryRoot 'tests/RenderingSmoke/RenderingSmoke.csproj'
            $options = @('run', '--project', $project, '-c', 'Release')
            if ($Action -eq 'SettingsSmoke') { $options += '--', '--settings' }
            if ($Action -eq 'PowerSmoke') { $options += '--', '--power' }
            Invoke-Dotnet $options
        }
    }
}
