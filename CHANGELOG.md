# Changelog

All notable changes to GPU Memory Monitor are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Unreleased

## [2.0.0] - 2026-12-17

### Added

- Zero-dependency native Rust Win32 tray app (`rust/`) replacing the .NET 10 WinForms runtime with a ~250 KB single-file `GpuMemoryMonitor.exe`.
- Dynamic 32×32 GDI tray icon showing live VRAM fill level and color thresholds (`<75%` green, `75–89%` amber, `≥90%` red) with `TaskbarCreated` recovery.
- High-VRAM tray alert (`≥90%`, 5-minute cooldown), **Group processes by name** setting, **Pause / Resume Monitoring**, **Copy GPU Summary**, **Open Logs Folder**, and flyout **Pin** toggle.
- Process row context menu (**Open file location**, **Copy PID**, **Copy executable path**, **End process**, **End process tree**) with verified PID/name/start-time checks.
- NVML v2 telemetry (VRAM used vs. reserved, GPU utilization, power limit, fan speed) and automatic provider re-init backoff after consecutive failures.
- Isolated `--demo-shot <flyout|settings>` mode and `scripts/capture-screenshots.py` for deterministic README screenshots.
- Git-tracked backlog & agent-context system (`BACKLOG.md`, `scripts/backlog.js`, `docs/agent-context.json`, `scripts/agent-context.ps1`).
- Automated CI, RustSec advisory gate, semver version bump/release-notes scripts, and GitHub Releases pipeline (`.github/workflows/ci.yml`, `.github/workflows/release.yml`).

### Changed

- Updated `scripts/install.ps1` and `scripts/deployment.ps1` to default to `-Profile Rust` while retaining `-Profile Portable` and `-Profile FrameworkDependent` for legacy .NET 10 builds.
- Restricted Windows PDH process enumeration to run only while the flyout is open.

## [1.0.0] - 2026-12-05

### Added

- Initial .NET 10 Windows Forms tray app (`src/GpuMemoryMonitor/`) with Windows PDH process memory counters, optional NVIDIA NVML adapter telemetry and 30-second rolling power average, Settings window, and transactional installer with verified startup readiness (`--ready-event`), single rollback, and clean uninstall.
