# ADR 0002 — Use Windows counters and optional NVML

**Status** Accepted

## Context

Dedicated process memory is useful across GPU vendors. The flyout can also show adapter capacity and temperature when a driver exposes them. Sampling runs frequently and should avoid creating a helper process for each refresh.

## Decision

Read dedicated process and adapter memory through Windows PDH in-process. Use PDH as the primary source for process memory and aggregate its process readings by PID. Load NVIDIA's NVML when available for device index 0, and use it to supply the adapter name, memory capacity, used memory, and temperature.

Use PDH adapter usage if NVML capacity is unavailable. When PDH could not initialize, use NVML's graphics and compute process lists on that same device if available.

## Consequences

- Supported Windows counters provide process readings without a vendor-specific requirement or a per-sample shell command.
- The header and process list can have different adapter scope. Total capacity and temperature may be absent. [Reading semantics](../architecture.md#gpu-data)
- The app must restart to retry provider initialization. A later poll can recover from a transient error with an initialized provider.
- In v2.0.0, [ADR 0005](0005-flyout-gated-pdh-polling-and-nvml-v2-telemetry.md) refines this design with flyout-gated PDH process polling, NVML v2 telemetry, and automatic provider re-init backoff.
