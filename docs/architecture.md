# Architecture

GPU Memory Monitor (v2.0.0) is a zero-dependency native Windows x64 application written in Rust (`edition = "2024"`) using raw Win32, GDI, PDH, DWM, and dynamically loaded NVIDIA NVML bindings. A legacy .NET 10 Windows Forms implementation (v1.0.0) is retained in [`src/GpuMemoryMonitor/`](../src/GpuMemoryMonitor). See the [Architecture Decision Records](adr/README.md) for rationale behind major design choices.

## Rust Module Map

| Module | Responsibilities |
| --- | --- |
| [`rust/src/main.rs`](../rust/src/main.rs) | STA setup, Per-Monitor v2 DPI awareness, single-instance mutex (`Local\GpuMemoryMonitor.SingleInstance`), tray host window, context menu, high-VRAM balloon alert, `--ready-event` handshake, `--demo-shot` showcase mode, and worker orchestration |
| [`rust/src/monitor.rs`](../rust/src/monitor.rs) | `GpuMonitorService` combining NVML and PDH samples into `GpuSnapshot`, rolling 30s `GpuPowerHistory`, and 3-failure/30s provider re-init backoff |
| [`rust/src/nvml.rs`](../rust/src/nvml.rs) | Dynamic `LoadLibraryW("nvml.dll")` client for device 0 memory v2/v1, temperature, utilization, power limit, fan speed, instant board power (`NVML_FI_DEV_POWER_INSTANT` + legacy fallback), and NVML process fallback |
| [`rust/src/pdh.rs`](../rust/src/pdh.rs) | In-process Windows PDH query for `\GPU Process Memory(*)\Dedicated Usage` and `\GPU Adapter Memory(*)\Dedicated Usage`, reusable formatted counter buffer, and UTF-16 `pid_<N>` parser |
| [`rust/src/process_info.rs`](../rust/src/process_info.rs) | `ProcessResolver` (60s TTL cache via `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `QueryFullProcessImageNameW` + `GetProcessTimes`) and verified single/tree termination |
| [`rust/src/flyout.rs`](../rust/src/flyout.rs) | Double-buffered `390×550` dark GDI rounded flyout, Pin toggle, grouped/ungrouped process list, custom scrollbar, hover path reveal, inline confirmation card, and row context menu |
| [`rust/src/settings_ui.rs`](../rust/src/settings_ui.rs) | Double-buffered `540×520` dark GDI Settings window with DWM dark title bar, refresh-interval menu, and toggle switches |
| [`rust/src/tray_icon.rs`](../rust/src/tray_icon.rs) | `TrayIconCache` rendering 20 bucketed 32×32 ARGB DIB chip icons showing live VRAM fill and threshold accent color |
| [`rust/src/settings.rs`](../rust/src/settings.rs) | Atomic `settings.json` persistence, `app.log` rotation (>256 KiB → `app.log.1`), managed-install detection, and `HKCU\...\Run` startup registration |
| [`rust/src/win32.rs`](../rust/src/win32.rs) | Minimal `extern "system"` Win32/GDI/DWM/Shell/Registry bindings, UTF-16 helpers, clipboard writer, and formatting helpers |

## Startup, Threading, and Message Loop

1. `main()` enables `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` and initializes COM (`COINIT_APARTMENTTHREADED`).
2. If `--demo-shot <flyout|settings>` is passed, it launches an isolated showcase window without acquiring the single-instance mutex, adding a tray icon, or starting the worker thread.
3. Normal launches acquire `Local\GpuMemoryMonitor.SingleInstance`; a second instance exits immediately with code `2`.
4. `AppHost` creates the hidden `GpuMemoryMonitorTrayHost` message window, `FlyoutState`, `SettingsWindow`, and initial tray icon (`Shell_NotifyIconW`), then spawns one background worker thread sharing `Arc<SharedWorkerState>` (`AtomicBool` / `AtomicU32` / `Condvar` / `Mutex`).
5. On managed installs launched with `--ready-event <name>`, `main()` opens and signals the Win32 named event once the window and worker are initialized.
6. The worker posts `WM_WORKER_SNAPSHOT` and `WM_WORKER_POWER` to `tray_hwnd`; all GDI painting and UI state mutations stay on the STA UI thread. `TaskbarCreated` re-adds and refreshes the tray icon if Explorer restarts.

## GPU Telemetry & Polling Strategy

| Reading | Source and Scope |
| --- | --- |
| Dedicated memory by process | [`pdh.rs`](../rust/src/pdh.rs) queries `\GPU Process Memory(*)\Dedicated Usage` **only while the flyout is visible** (`include_processes = true`), summing positive values by PID across adapters and excluding the monitor's own PID. |
| Process list fallback | [`nvml.rs`](../rust/src/nvml.rs) queries `nvmlDeviceGetGraphicsRunningProcesses_v3` and `nvmlDeviceGetComputeRunningProcesses_v3` on device `0` when PDH is unavailable. |
| Adapter VRAM, temp, util, fan, power limit | [`nvml.rs`](../rust/src/nvml.rs) reads device `0` via `nvmlDeviceGetMemoryInfo_v2` (falling back to `nvmlDeviceGetMemoryInfo`). When NVML capacity is `0`/unavailable, [`pdh.rs`](../rust/src/pdh.rs) supplies `\GPU Adapter Memory(*)\Dedicated Usage`. |
| Instant & 30s average power | Sampled every `1000 ms` via `NVML_FI_DEV_POWER_INSTANT` (with `nvmlDeviceGetPowerUsage` fallback) and averaged over `POWER_WINDOW_MS = 30_000`. |

When both PDH fails and NVML is absent for `FAILURES_BEFORE_REINIT` (`3`) consecutive cycles, `GpuMonitorService` triggers provider re-initialization subject to `REINIT_BACKOFF_MS` (`30_000 ms`).

## Process Actions & Safety

- Hovering a process row reveals the cached executable path (`QueryFullProcessImageNameW`); right-clicking an ungrouped row exposes **Open file location** (`explorer.exe /select,"..."`), **Copy PID**, **Copy executable path**, **End process**, and **End process tree**.
- Before terminating any process, `terminate_process_verified()` in [`process_info.rs`](../rust/src/process_info.rs) re-queries the live PID's image path and creation `FILETIME` to reject stale/reused PIDs, then optionally walks descendant PIDs via `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)`.

## Settings, Logs, and Managed Deployment

- **Settings**: [`settings.rs`](../rust/src/settings.rs) reads/writes `%LOCALAPPDATA%\GpuMemoryMonitor\settings.json` atomically via `settings.json.tmp` and normalizes refresh intervals to `[1, 2, 5, 10, 30]`.
- **Logs**: `log_error()` appends timestamped lines to `%LOCALAPPDATA%\GpuMemoryMonitor\app.log`, rotating to `app.log.1` when size exceeds `256 KiB`.
- **Managed deployment**: [`scripts/install.ps1`](../scripts/install.ps1) and [`scripts/deployment.ps1`](../scripts/deployment.ps1) verify payload SHA-256 hashes (`GpuMemoryMonitor.exe` + optional `.pdb`), write a pending journal under `.gpu-memory-monitor/`, launch with `--ready-event`, retain one rollback snapshot, and recover interrupted updates on rerun. See [ADR 0003](adr/0003-manage-installs-with-verified-replacement.md).

## Legacy .NET 10 WinForms Implementation

The original v1.0.0 C# implementation lives under [`src/GpuMemoryMonitor/`](../src/GpuMemoryMonitor) (`GpuMemoryMonitor.slnx`) and remains available via `-Profile Portable` and `-Profile FrameworkDependent` in [`scripts/install.ps1`](../scripts/install.ps1) and [`scripts/dev.ps1`](../scripts/dev.ps1). See [ADR 0004](adr/0004-rewrite-tray-app-in-zero-dependency-rust-win32.md).
