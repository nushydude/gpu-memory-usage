<div align="center">

# 🎮 GPU Memory Monitor

### See exactly what's eating your VRAM — right from your Windows tray.

**~250 KB · zero dependencies · native Rust · one click to free your GPU**

[![Release](https://img.shields.io/github/v/release/nushydude/gpu-memory-usage?color=2ea44f&label=release)](https://github.com/nushydude/gpu-memory-usage/releases)
![Platform](https://img.shields.io/badge/platform-Windows%20x64-0078D6?logo=windows&logoColor=white)
![Rust](https://img.shields.io/badge/built%20with-Rust%202024-DEA584?logo=rust&logoColor=white)
![Dependencies](https://img.shields.io/badge/crates-0-brightgreen)
[![License](https://img.shields.io/github/license/nushydude/gpu-memory-usage)](LICENSE)

[**⬇️ Download**](https://github.com/nushydude/gpu-memory-usage/releases) · [**✨ Features**](#-why-youll-love-it) · [**🛠 Install**](#download--install) · [**📚 Docs**](#documentation)

<img src="docs/screenshots/flyout.png" alt="GPU Memory Monitor flyout showing per-process VRAM usage, temperature and power" width="380">

</div>

---

## 😤 The problem

Your game stutters. Your AI model runs out of memory. Your render crashes. **Something is hogging your VRAM — but Task Manager makes you dig to find out what.**

## 💡 The fix

GPU Memory Monitor lives in your system tray and shows live VRAM, GPU load, temperature and power draw. Click it to see **which process is using how much memory**, then end it in two clicks. No installer bloat, no background services, no telemetry.

## ✨ Why you'll love it

| | |
| --- | --- |
| 🧠 **Per-process VRAM** | Every app's dedicated GPU memory, sorted biggest first. Optionally group by process name. |
| 🌡️ **Full GPU vitals** | Utilization, temperature, instant board power and a 30-second average power (NVIDIA). |
| 🚦 **Live tray icon** | A chip icon that fills with your VRAM and turns green → amber → red as pressure grows. |
| 🔔 **High-VRAM alert** | Optional warning when memory hits 90%. |
| 🛑 **Safe process killing** | End a process or whole process tree, with a confirmation card verifying PID, name and start time. |
| 🪶 **Featherweight** | ~250 KB single `.exe`. Zero crates. Polls only while the flyout is open. |
| 🔒 **Private & local** | No network calls, no accounts. Settings and logs stay on your machine. |

## 📸 See it in action

<table>
  <tr>
    <td align="center"><b>Flyout</b><br>Live VRAM, vitals &amp; top processes</td>
    <td align="center"><b>Settings</b><br>Dark, clean, minimal</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/flyout.png" alt="Flyout" width="330"></td>
    <td><img src="docs/screenshots/settings.png" alt="Settings" width="440"></td>
  </tr>
</table>

> Screenshots use deterministic demo data (`--demo-shot`), so they're safe to regenerate with `python scripts/capture-screenshots.py`.

## ⚡ Quick start

1. Grab `gpu-memory-monitor-windows-x64.exe` from the [Releases page](https://github.com/nushydude/gpu-memory-usage/releases).
2. Run it. A chip icon appears in your tray.
3. Click it to see what's using your VRAM.

## 🔍 Feature details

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
