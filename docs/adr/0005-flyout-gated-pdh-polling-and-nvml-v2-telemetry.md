# ADR 0005 — Flyout-gated PDH polling and NVML v2 telemetry

**Status** Accepted (extends [ADR 0002](0002-use-windows-counters-and-optional-nvml.md))

## Context

In the initial implementation, PDH process counter queries ran on every background refresh interval even when the flyout was hidden, wasting CPU/kernel overhead when only the tray icon and tooltip needed adapter totals. Additionally, `nvmlDeviceGetMemoryInfo` on Windows WDDM includes driver-reserved memory in `used` without exposing `reserved`, and permanent provider init failures required restarting the app.

## Decision

1. **Flyout-gated PDH process enumeration**: Lazily initialize `PdhGpuCounter` only when process rows are requested (flyout visible) or when NVML total capacity is unavailable (`total_bytes == 0`). Skip `\GPU Process Memory(*)\Dedicated Usage` while the flyout is closed, and trigger an immediate worker wakeup on flyout open if the cached snapshot is missing processes or older than 2 seconds.
2. **NVML v2 & extended device telemetry**: Prefer `nvmlDeviceGetMemoryInfo_v2` (separating `used` and `reserved`), falling back to `nvmlDeviceGetMemoryInfo`, and also query GPU utilization (`nvmlDeviceGetUtilizationRates`), enforced power limit, and fan speed. Sample instant power (`NVML_FI_DEV_POWER_INSTANT` with `nvmlDeviceGetPowerUsage` fallback) every 1 second for a rolling 30-second average.
3. **Automatic provider recovery**: After 3 consecutive failures when NVML is absent (`FAILURES_BEFORE_REINIT = 3`), re-initialize providers with a 30-second backoff (`REINIT_BACKOFF_MS = 30_000`) instead of requiring a manual app restart.
4. **Verified single & tree termination**: Re-verify live executable filename and process creation `FILETIME` before calling `TerminateProcess`, and support optional descendant tree termination via `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)`.

## Consequences

- Background CPU overhead while the flyout is closed drops sharply because PDH process enumeration is skipped.
- Reopening the flyout may show the last cached process list briefly until the immediate wakeup sample completes.
- Multi-GPU adapter selection beyond device index `0` remains future work tracked in `BL-003`.
