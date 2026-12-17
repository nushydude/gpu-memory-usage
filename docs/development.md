# Development

Run these commands from the repository root (`gpu-memory-usage`) on Windows.

## Prerequisites

- **Rust toolchain** (`cargo`, `rustfmt`, `clippy`) for the primary v2.0.0 app in [`rust/`](../rust)
- **PowerShell 7 (`pwsh`)** for deployment and maintenance scripts
- **Node.js 24+** for backlog, agent-context, and release scripts
- **Python 3 + Pillow (`PIL`)** for regenerating README screenshots (`scripts/capture-screenshots.py`)
- **.NET 10 SDK** (optional, on `PATH` or under `.tools/dotnet/`) only if building or testing the legacy WinForms profiles

## Rust Build, Lint & Test

```powershell
cargo fmt --manifest-path rust/Cargo.toml --all -- --check
cargo clippy --manifest-path rust/Cargo.toml --locked --all-targets -- -D warnings
cargo test --manifest-path rust/Cargo.toml --locked -- --test-threads=1
cargo build --manifest-path rust/Cargo.toml --release --locked
```

Output binary: `rust/target/release/GpuMemoryMonitor.exe`.

> [!NOTE]
> Do not terminate or disturb a running installed instance (`C:\Apps\GpuMemoryMonitor\GpuMemoryMonitor.exe`) during routine builds or tests. Only one normal instance can run per Windows session; use `--demo-shot` when testing UI rendering alongside an active instance.

## Screenshots

Regenerate [`docs/screenshots/flyout.png`](screenshots/flyout.png) and [`docs/screenshots/settings.png`](screenshots/settings.png) after UI changes:

```powershell
cargo build --manifest-path rust/Cargo.toml --release --locked
python scripts/capture-screenshots.py
```

The script launches `GpuMemoryMonitor.exe --demo-shot flyout` and `--demo-shot settings` with deterministic showcase data, bypassing the single-instance mutex and tray icon so it runs safely alongside a live tray instance.

## Backlog & Agent Context

Check bounded area context and manage [`BACKLOG.md`](../BACKLOG.md):

```powershell
powershell -NoProfile -File scripts/agent-context.ps1 -All
powershell -NoProfile -File scripts/agent-context.ps1 -Area rust-ui
powershell -NoProfile -File scripts/agent-context.ps1 -Verify docs

node scripts/backlog.js list
node scripts/backlog.js check
node --test tests/backlog.test.js tests/agent-context.test.js tests/release-scripts.test.js
```

## Deployment Verification

Verify transactional install, launch failure recovery, interrupted update recovery, rollback, uninstall, and cleanup protections in an isolated fixture under `artifacts/`:

```powershell
pwsh -File tests/DeploymentSmoke.ps1
```

## Live GPU & Startup Checks

Compare live PDH process counters and NVIDIA `nvidia-smi` telemetry against the flyout:

```powershell
(Get-Counter '\GPU Process Memory(*)\Dedicated Usage').CounterSamples |
    Select-Object InstanceName, CookedValue

nvidia-smi -i 0 --query-gpu=name,memory.total,memory.used,memory.reserved,temperature.gpu,power.draw.instant --format=csv
```

Verify per-user startup process path after sign-in:

```powershell
Get-Process -Name GpuMemoryMonitor | Select-Object StartTime, SessionId, Path
```

## Legacy .NET 10 WinForms Build

The v1.0.0 C# implementation remains under [`src/GpuMemoryMonitor/`](../src/GpuMemoryMonitor) (`GpuMemoryMonitor.slnx`):

```powershell
pwsh -File .\scripts\dev.ps1 -Action Build
pwsh -File .\scripts\dev.ps1 -Action Publish -Profile Portable
pwsh -File .\scripts\dev.ps1 -Action FlyoutSmoke
pwsh -File .\scripts\dev.ps1 -Action SettingsSmoke
pwsh -File .\scripts\dev.ps1 -Action PowerSmoke
```

Preview and clean generated .NET/artifact outputs (protects active installs, startup targets, and reparse points):

```powershell
pwsh -File .\scripts\clean.ps1
pwsh -File .\scripts\clean.ps1 -Apply
```
