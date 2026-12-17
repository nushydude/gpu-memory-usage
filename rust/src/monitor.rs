use std::collections::{HashSet, VecDeque};

use crate::nvml::NvmlClient;
use crate::pdh::PdhGpuCounter;
use crate::process_info::ProcessResolver;
use crate::settings::log_error;
use crate::win32::{GetTickCount64, local_time_hms};

const POWER_WINDOW_MS: u64 = 30_000;
const REINIT_BACKOFF_MS: u64 = 30_000;
const FAILURES_BEFORE_REINIT: u32 = 3;

#[derive(Clone, Debug)]
pub struct GpuProcess {
    pub pid: u32,
    pub name: String,
    pub dedicated_bytes: u64,
    pub start_time_filetime: u64,
    pub executable_path: Option<String>,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct GpuSnapshot {
    pub adapter_name: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub reserved_bytes: u64,
    pub processes: Vec<GpuProcess>,
    pub sampled_at_hms: String,
    pub sampled_tick_ms: u64,
    pub temperature_c: Option<i32>,
    pub gpu_utilization_pct: Option<i32>,
    pub power_limit_w: Option<f64>,
    pub fan_speed_pct: Option<i32>,
    pub status_message: Option<String>,
    pub processes_included: bool,
}

impl GpuSnapshot {
    pub fn unavailable(message: &str) -> Self {
        Self {
            adapter_name: "GPU memory monitor".to_string(),
            total_bytes: 0,
            used_bytes: 0,
            reserved_bytes: 0,
            processes: Vec::new(),
            sampled_at_hms: local_time_hms(),
            sampled_tick_ms: unsafe { GetTickCount64() },
            temperature_c: None,
            gpu_utilization_pct: None,
            power_limit_w: None,
            fan_speed_pct: None,
            status_message: Some(message.to_string()),
            processes_included: true,
        }
    }
}

#[derive(Copy, Clone, Debug, Default)]
pub struct GpuPowerReading {
    pub instant_watts: Option<f64>,
    pub average_watts: Option<f64>,
}

pub struct GpuPowerHistory {
    samples: VecDeque<(u64, f64)>,
    sum: f64,
}

impl GpuPowerHistory {
    pub fn new() -> Self {
        Self {
            samples: VecDeque::with_capacity(32),
            sum: 0.0,
        }
    }

    pub fn add(&mut self, now_ms: u64, watts: Option<f64>) -> GpuPowerReading {
        while let Some(&(ts, val)) = self.samples.front() {
            if now_ms.saturating_sub(ts) >= POWER_WINDOW_MS {
                self.samples.pop_front();
                self.sum -= val;
            } else {
                break;
            }
        }
        if self.samples.is_empty() {
            self.sum = 0.0;
        }
        let Some(value) = watts else {
            return GpuPowerReading::default();
        };
        self.samples.push_back((now_ms, value));
        self.sum += value;
        GpuPowerReading {
            instant_watts: Some(value),
            average_watts: Some(self.sum / self.samples.len() as f64),
        }
    }
}

pub struct GpuMonitorService {
    nvml: Option<NvmlClient>,
    pdh: Option<PdhGpuCounter>,
    pdh_init_attempted: bool,
    resolver: ProcessResolver,
    power_history: GpuPowerHistory,
    initialized: bool,
    last_init_tick: u64,
    consecutive_failures: u32,
}

impl GpuMonitorService {
    pub fn new() -> Self {
        Self {
            nvml: None,
            pdh: None,
            pdh_init_attempted: false,
            resolver: ProcessResolver::new(),
            power_history: GpuPowerHistory::new(),
            initialized: false,
            last_init_tick: 0,
            consecutive_failures: 0,
        }
    }

    pub fn has_power_support(&self) -> bool {
        !self.initialized || self.nvml.as_ref().is_some_and(|n| n.has_power_support())
    }

    fn init_providers(&mut self, force: bool) {
        let now = unsafe { GetTickCount64() };
        let should_init = force
            || !self.initialized
            || (self.nvml.is_none()
                && self.pdh.is_none()
                && now.saturating_sub(self.last_init_tick) >= REINIT_BACKOFF_MS);
        if !should_init {
            return;
        }

        if force {
            self.pdh = None;
            self.pdh_init_attempted = false;
            self.nvml = None;
        }

        self.initialized = true;
        self.last_init_tick = now;
        self.nvml = NvmlClient::try_create();
    }

    fn ensure_pdh(&mut self) {
        if self.pdh.is_some() || self.pdh_init_attempted {
            return;
        }
        self.pdh_init_attempted = true;
        match PdhGpuCounter::try_create() {
            Ok(pdh) => self.pdh = Some(pdh),
            Err(err) => log_error(&format!("Could not initialize Windows GPU counters: {err}")),
        }
    }

    pub fn sample_power(&mut self) -> GpuPowerReading {
        self.init_providers(false);
        let watts = self
            .nvml
            .as_mut()
            .and_then(|n| n.sample_instant_power_watts());
        let now = unsafe { GetTickCount64() };
        self.power_history.add(now, watts)
    }

    pub fn sample(&mut self, include_processes: bool) -> GpuSnapshot {
        self.init_providers(false);
        let now = unsafe { GetTickCount64() };
        let device = self.nvml.as_ref().map(|n| n.sample());
        let need_adapter_usage = device.as_ref().is_none_or(|d| d.total_bytes == 0);

        let mut pid_map = std::collections::HashMap::new();
        let mut adapter_usage = 0u64;
        let mut pdh_failed = false;

        if include_processes || need_adapter_usage {
            self.ensure_pdh();
        }

        if let Some(pdh) = self.pdh.as_mut() {
            if include_processes || need_adapter_usage {
                match pdh.sample(include_processes, need_adapter_usage) {
                    Ok((procs, usage)) => {
                        pid_map = procs;
                        adapter_usage = usage;
                    }
                    Err(err) => {
                        log_error(&format!("PDH sample failed: {err}"));
                        pdh_failed = true;
                    }
                }
            }
        } else if include_processes && let Some(nvml) = self.nvml.as_ref() {
            pid_map = nvml.sample_processes();
        }

        if pdh_failed && device.is_none() {
            self.consecutive_failures += 1;
            if self.consecutive_failures >= FAILURES_BEFORE_REINIT
                && now.saturating_sub(self.last_init_tick) >= REINIT_BACKOFF_MS
            {
                self.consecutive_failures = 0;
                self.init_providers(true);
            }
            return GpuSnapshot::unavailable("GPU memory is temporarily unavailable.");
        }

        self.consecutive_failures = 0;

        let mut processes = Vec::with_capacity(pid_map.len());
        if include_processes {
            let mut active_pids = HashSet::with_capacity(pid_map.len());
            for (pid, bytes) in pid_map {
                active_pids.insert(pid);
                let (name, executable_path, start_time_filetime) = self.resolver.resolve(pid, now);
                processes.push(GpuProcess {
                    pid,
                    name,
                    dedicated_bytes: bytes,
                    start_time_filetime,
                    executable_path,
                });
            }
            self.resolver.prune(&active_pids, now);
            processes.sort_by(|a, b| {
                b.dedicated_bytes.cmp(&a.dedicated_bytes).then_with(|| {
                    a.name
                        .to_ascii_lowercase()
                        .cmp(&b.name.to_ascii_lowercase())
                })
            });
        }

        let total_bytes = device.as_ref().map_or(0, |d| d.total_bytes);
        let mut used_bytes = device.as_ref().map_or(0, |d| d.used_bytes);
        if total_bytes == 0 && self.pdh.is_some() {
            used_bytes = adapter_usage;
        }
        let adapter_name = device
            .as_ref()
            .map(|d| d.name.clone())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| "GPU memory".to_string());

        let status_message = if include_processes && processes.is_empty() && self.pdh.is_none() {
            Some("GPU memory counters are unavailable.".to_string())
        } else {
            None
        };

        GpuSnapshot {
            adapter_name,
            total_bytes,
            used_bytes,
            reserved_bytes: device.as_ref().map_or(0, |d| d.reserved_bytes),
            processes,
            sampled_at_hms: local_time_hms(),
            sampled_tick_ms: now,
            temperature_c: device.as_ref().and_then(|d| d.temperature_c),
            gpu_utilization_pct: device.as_ref().and_then(|d| d.gpu_utilization_pct),
            power_limit_w: device.as_ref().and_then(|d| d.power_limit_w),
            fan_speed_pct: device.as_ref().and_then(|d| d.fan_speed_pct),
            status_message,
            processes_included: include_processes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_history_tracks_rolling_30s_average_and_expiry() {
        let mut history = GpuPowerHistory::new();

        let first = history.add(1_000, Some(100.0));
        assert_eq!(first.instant_watts, Some(100.0));
        assert_eq!(first.average_watts, Some(100.0));

        let second = history.add(11_000, Some(200.0));
        assert_eq!(second.instant_watts, Some(200.0));
        assert_eq!(second.average_watts, Some(150.0));

        // 30_000 ms after the 1_000 ms sample, the first sample expires.
        let third = history.add(31_000, Some(120.0));
        assert_eq!(third.instant_watts, Some(120.0));
        assert_eq!(third.average_watts, Some(160.0));

        let missing = history.add(32_000, None);
        assert!(missing.instant_watts.is_none());
        assert!(missing.average_watts.is_none());
    }
}
