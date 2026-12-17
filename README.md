# GPU Memory Monitor

Lightweight, zero-dependency Windows system tray app written in native Rust (`edition = "2024"`) for monitoring dedicated GPU memory, utilization, temperature, power draw, and per-process VRAM usage—with verified process and process-tree termination.

## Screenshots

### Flyout

![GPU Memory Monitor Flyout](docs/screenshots/flyout.png)

### Settings

![GPU Memory Monitor Settings](docs/screenshots/settings.png)

## Features

- **Tiny single-file native binary**: Zero external Rust crates; builds directly against Win32, GDI, PDH, and DWM APIs into a ~250 KB `GpuMemoryMonitor.exe`.
- **Live tray icon & tooltip**: Dynamic 32×32 chip icon showing live VRAM fill level and threshold colors (green `< 75%`, amber `75–89%`, red `≥ 90%`), plus hover tooltip with total/used VRAM, temperature, instant power, and top GPU process. Automatically recovers on Explorer restart (`TaskbarCreated`).
- **Dark GDI flyout**:
  - Header with adapter name, **Pin** toggle (keeps the flyout open when clicking elsewhere), and **Close** (`×`).
  - Usage summary bar, GPU utilization `%`, temperature `°C`, instantaneous board power, and rolling 30-second average power.
  - Per-process dedicated GPU memory list sorted highest-first, with hover executable path inspection and optional **Group processes by name**.
  - Row context menu (**Open file location**, **Copy PID**, **Copy executable path**, **End process**, **End process tree**) plus inline confirmation card with PID, executable name, and process start-time verification before termination.
  - Quick **Refresh** interval selector (`1`, `2`, `5`, `10`, or `30` seconds; default `5` seconds).
- **Tray menu actions**: **Open GPU Memory**, **Refresh Now**, **Pause / Resume Monitoring**, **Copy GPU Summary** (clipboard), **Open Logs Folder**, **Settings**, and **Exit**.
- **High-VRAM tray alert**: Optional balloon warning when dedicated VRAM reaches `90%` (with a 5-minute cooldown).
- **Managed deployment**: Transactional install, verified startup readiness handshake (`--ready-event`), single retained rollback, and clean uninstall via PowerShell scripts.

## Download & Install

### Option 1: Portable Release Binary

Download `gpu-memory-monitor-windows-x64.exe` (and verify against `gpu-memory-monitor-windows-x64.exe.sha256`) or `gpu-memory-monitor-windows-x64.zip` from the [Releases page](https://github.com/nushydude/gpu-memory-usage/releases), then run `GpuMemoryMonitor.exe` directly from any folder.

### Option 2: Managed Install from Source

Requires Windows x64, PowerShell 7 (`pwsh`), and the Rust toolchain (`cargo`). Exit any running copy from its tray menu before updating.

```powershell
pwsh -File .\scripts\install.ps1
```

This builds the `Rust` release binary (`-Profile Rust`, default) and installs it to `C:\Apps\GpuMemoryMonitor`, verifies startup readiness within 20 seconds, and retains one rollback snapshot on updates.

Use `-InstallDirectory` for a custom location:

```powershell
pwsh -File .\scripts\install.ps1 -InstallDirectory 'C:\Your Apps\GPU Memory Monitor'
```

On a new installation, **Start with Windows** is enabled automatically if no existing startup entry is present and saved settings allow it. Upgrades preserve the existing registration.

#### Legacy .NET 10 WinForms Profiles

The previous v1.0.0 C#/.NET 10 WinForms implementation remains in `src/GpuMemoryMonitor/` and can still be installed with `-Profile Portable` or `-Profile FrameworkDependent` (requires the x64 .NET 10 SDK / Desktop Runtime). See [Development](docs/development.md#legacy-net-10-winforms-build).

### Roll Back or Uninstall

Exit the tray app first, passing `-InstallDirectory` if you used a custom folder:

```powershell
pwsh -File .\scripts\install.ps1 -Rollback
pwsh -File .\scripts\install.ps1 -Uninstall
```

Uninstall removes managed files and clears the per-user startup entry only if it points to that installed copy. User settings and logs in `%LOCALAPPDATA%\GpuMemoryMonitor\` are preserved.

## Build & Verify

```powershell
cargo fmt --manifest-path rust/Cargo.toml --all -- --check
cargo clippy --manifest-path rust/Cargo.toml --locked --all-targets -- -D warnings
cargo test --manifest-path rust/Cargo.toml --locked -- --test-threads=1
cargo build --manifest-path rust/Cargo.toml --release --locked
```

Repository automation & smoke checks:

```powershell
node scripts/bump-version.mjs --check
node scripts/backlog.js check
node --test tests/backlog.test.js tests/agent-context.test.js tests/release-scripts.test.js
pwsh -File tests/DeploymentSmoke.ps1
```

## Understand the Readings

- **Per-process memory**: Read in-process via Windows PDH (`\GPU Process Memory(*)\Dedicated Usage`), summed by PID across adapter instances while excluding the monitor's own PID. PDH process enumeration runs only while the flyout is open. If PDH initialization fails, NVIDIA NVML graphics/compute process queries are used as a fallback when available.
- **Adapter telemetry (NVIDIA NVML)**: On NVIDIA GPUs (`nvml.dll`, device index `0`), the header displays adapter name, `used / total` dedicated VRAM (`nvmlDeviceGetMemoryInfo_v2` or fallback), GPU utilization, temperature, and 1-second sampled board power (with rolling 30-second average).
- **Non-NVIDIA or missing NVML**: When NVML total capacity is unavailable, the monitor sums `\GPU Adapter Memory(*)\Dedicated Usage` from PDH and omits total capacity.

## Settings & Data Files

All copies run by the same Windows user share:

- **Settings**: `%LOCALAPPDATA%\GpuMemoryMonitor\settings.json` (`RefreshIntervalSeconds`, `StartWithWindows`, `MinimizeToTray`, `ShowTemperature`, `HighMemoryAlert`, `GroupProcessesByName`)
- **Logs**: `%LOCALAPPDATA%\GpuMemoryMonitor\app.log` (automatically rotated to `app.log.1` when exceeding 256 KiB)
- **Windows startup**: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` → `GpuMemoryMonitor` (managed installs only)

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| App exits immediately on launch | Only one instance can run per Windows session (duplicate launches exit with code `2`). Check the system tray overflow area. |
| Missing after Windows sign-in | Confirm **Start with Windows** is enabled in Settings on an installed copy and active under Windows **Settings → Apps → Startup**. |
| Empty process list | Open the flyout while an application is actively using dedicated VRAM. Check `%LOCALAPPDATA%\GpuMemoryMonitor\app.log` for PDH errors. |
| No temperature or power readings | Requires an NVIDIA driver exposing `nvml.dll`. Confirm **Show GPU temperature** is enabled in Settings. |
| Installer refuses to modify folder | Exit the tray app first and verify the path is writable, has no reparse points, and contains no unrelated `GpuMemoryMonitor.exe`. |

## Documentation

- [Architecture & Runtime Behavior](docs/architecture.md)
- [Development, Verification & Screenshots](docs/development.md)
- [Release Process & Branch Governance](docs/release.md)
- [Architecture Decision Records](docs/adr/README.md)
- [Project Backlog](BACKLOG.md)
- [Changelog](CHANGELOG.md)
