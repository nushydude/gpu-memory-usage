use std::collections::HashMap;
use std::ffi::c_void;

use crate::win32::*;

const NVML_SUCCESS: i32 = 0;
const NVML_ERROR_INSUFFICIENT_SIZE: i32 = 7;
const NVML_TEMPERATURE_GPU: u32 = 0;
const NVML_FI_DEV_POWER_INSTANT: u32 = 186;
const NVML_VALUE_TYPE_UNSIGNED_INT: i32 = 1;
const MAX_PROCESS_RETRIES: usize = 3;

#[repr(C)]
#[derive(Default)]
struct NvmlMemory {
    total: u64,
    free: u64,
    used: u64,
}

#[repr(C)]
#[derive(Default)]
struct NvmlMemoryV2 {
    version: u32,
    total: u64,
    reserved: u64,
    free: u64,
    used: u64,
}

#[repr(C)]
#[derive(Default)]
struct NvmlUtilization {
    gpu: u32,
    memory: u32,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct NvmlProcessInfo {
    pid: u32,
    used_gpu_memory: u64,
    gpu_instance_id: u32,
    compute_instance_id: u32,
}

#[repr(C)]
struct NvmlFieldValue {
    field_id: u32,
    _pad1: [u8; 20],
    value_type: i32,
    nvml_return: i32,
    unsigned_int: u32,
    _pad2: u32,
}

type FnInit = unsafe extern "C" fn() -> i32;
type FnShutdown = unsafe extern "C" fn() -> i32;
type FnGetCount = unsafe extern "C" fn(*mut u32) -> i32;
type FnGetHandle = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
type FnGetName = unsafe extern "C" fn(*mut c_void, *mut u8, u32) -> i32;
type FnGetMemory = unsafe extern "C" fn(*mut c_void, *mut NvmlMemory) -> i32;
type FnGetMemoryV2 = unsafe extern "C" fn(*mut c_void, *mut NvmlMemoryV2) -> i32;
type FnGetTemp = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32;
type FnGetUtil = unsafe extern "C" fn(*mut c_void, *mut NvmlUtilization) -> i32;
type FnGetPowerLimit = unsafe extern "C" fn(*mut c_void, *mut u32) -> i32;
type FnGetFan = unsafe extern "C" fn(*mut c_void, *mut u32) -> i32;
type FnGetFieldValues = unsafe extern "C" fn(*mut c_void, i32, *mut NvmlFieldValue) -> i32;
type FnGetPowerUsage = unsafe extern "C" fn(*mut c_void, *mut u32) -> i32;
type FnGetProcs = unsafe extern "C" fn(*mut c_void, *mut u32, *mut NvmlProcessInfo) -> i32;

pub struct DeviceSample {
    pub name: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub reserved_bytes: u64,
    pub temperature_c: Option<i32>,
    pub gpu_utilization_pct: Option<i32>,
    pub power_limit_w: Option<f64>,
    pub fan_speed_pct: Option<i32>,
}

pub struct NvmlClient {
    lib: HMODULE,
    device: *mut c_void,
    device_name: String,
    shutdown: FnShutdown,
    get_memory: Option<FnGetMemory>,
    get_memory_v2: Option<FnGetMemoryV2>,
    get_temp: Option<FnGetTemp>,
    get_util: Option<FnGetUtil>,
    get_power_limit: Option<FnGetPowerLimit>,
    get_fan: Option<FnGetFan>,
    get_field_values: Option<FnGetFieldValues>,
    get_power_usage: Option<FnGetPowerUsage>,
    get_gfx_procs: Option<FnGetProcs>,
    get_compute_procs: Option<FnGetProcs>,
    power_field_broken: bool,
    legacy_power_broken: bool,
}

unsafe impl Send for NvmlClient {}

unsafe fn sym<T>(lib: HMODULE, name: &[u8]) -> Option<T> {
    let ptr = unsafe { GetProcAddress(lib, name.as_ptr()) };
    if ptr.is_null() {
        None
    } else {
        Some(unsafe { std::mem::transmute_copy(&ptr) })
    }
}

impl NvmlClient {
    pub fn try_create() -> Option<Self> {
        let wide = to_wide("nvml.dll");
        let lib = unsafe { LoadLibraryW(wide.as_ptr()) };
        if lib == 0 {
            return None;
        }

        unsafe {
            let init: FnInit = sym(lib, b"nvmlInit_v2\0")?;
            let shutdown: FnShutdown = sym(lib, b"nvmlShutdown\0")?;
            let get_count: FnGetCount = sym(lib, b"nvmlDeviceGetCount_v2\0")?;
            let get_handle: FnGetHandle = sym(lib, b"nvmlDeviceGetHandleByIndex_v2\0")?;

            if init() != NVML_SUCCESS {
                FreeLibrary(lib);
                return None;
            }

            let mut count = 0u32;
            let mut device: *mut c_void = std::ptr::null_mut();
            if get_count(&mut count) != NVML_SUCCESS
                || count == 0
                || get_handle(0, &mut device) != NVML_SUCCESS
            {
                shutdown();
                FreeLibrary(lib);
                return None;
            }

            let get_name: Option<FnGetName> = sym(lib, b"nvmlDeviceGetName\0");
            let device_name = get_name
                .and_then(|f| {
                    let mut buf = [0u8; 96];
                    if f(device, buf.as_mut_ptr(), buf.len() as u32) == NVML_SUCCESS {
                        let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                        String::from_utf8(buf[..len].to_vec()).ok()
                    } else {
                        None
                    }
                })
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "NVIDIA GPU".to_string());

            Some(Self {
                lib,
                device,
                device_name,
                shutdown,
                get_memory: sym(lib, b"nvmlDeviceGetMemoryInfo\0"),
                get_memory_v2: sym(lib, b"nvmlDeviceGetMemoryInfo_v2\0"),
                get_temp: sym(lib, b"nvmlDeviceGetTemperature\0"),
                get_util: sym(lib, b"nvmlDeviceGetUtilizationRates\0"),
                get_power_limit: sym(lib, b"nvmlDeviceGetEnforcedPowerLimit\0"),
                get_fan: sym(lib, b"nvmlDeviceGetFanSpeed\0"),
                get_field_values: sym(lib, b"nvmlDeviceGetFieldValues\0"),
                get_power_usage: sym(lib, b"nvmlDeviceGetPowerUsage\0"),
                get_gfx_procs: sym(lib, b"nvmlDeviceGetGraphicsRunningProcesses_v3\0"),
                get_compute_procs: sym(lib, b"nvmlDeviceGetComputeRunningProcesses_v3\0"),
                power_field_broken: false,
                legacy_power_broken: false,
            })
        }
    }

    pub fn has_power_support(&self) -> bool {
        let field_ok = self.get_field_values.is_some() && !self.power_field_broken;
        let legacy_ok = self.get_power_usage.is_some() && !self.legacy_power_broken;
        field_ok || legacy_ok
    }

    pub fn sample(&self) -> DeviceSample {
        let mut total = 0u64;
        let mut used = 0u64;
        let mut reserved = 0u64;

        unsafe {
            let mut got_v2 = false;
            if let Some(f) = self.get_memory_v2 {
                let mut m2 = NvmlMemoryV2 {
                    version: (std::mem::size_of::<NvmlMemoryV2>() as u32) | (2u32 << 24),
                    ..Default::default()
                };
                if f(self.device, &mut m2) == NVML_SUCCESS {
                    total = m2.total;
                    used = m2.used;
                    reserved = m2.reserved;
                    got_v2 = true;
                }
            }
            if !got_v2 && let Some(f) = self.get_memory {
                let mut m = NvmlMemory::default();
                if f(self.device, &mut m) == NVML_SUCCESS {
                    total = m.total;
                    used = m.used;
                }
            }

            let temperature_c = self.get_temp.and_then(|f| {
                let mut deg = 0u32;
                (f(self.device, NVML_TEMPERATURE_GPU, &mut deg) == NVML_SUCCESS)
                    .then_some(deg as i32)
            });

            let gpu_utilization_pct = self.get_util.and_then(|f| {
                let mut u = NvmlUtilization::default();
                (f(self.device, &mut u) == NVML_SUCCESS).then_some(u.gpu as i32)
            });

            let power_limit_w = self.get_power_limit.and_then(|f| {
                let mut mw = 0u32;
                (f(self.device, &mut mw) == NVML_SUCCESS && mw > 0).then_some(mw as f64 / 1000.0)
            });

            let fan_speed_pct = self.get_fan.and_then(|f| {
                let mut fan = 0u32;
                (f(self.device, &mut fan) == NVML_SUCCESS).then_some(fan as i32)
            });

            DeviceSample {
                name: self.device_name.clone(),
                total_bytes: total,
                used_bytes: used,
                reserved_bytes: reserved,
                temperature_c,
                gpu_utilization_pct,
                power_limit_w,
                fan_speed_pct,
            }
        }
    }

    pub fn sample_instant_power_watts(&mut self) -> Option<f64> {
        if !self.power_field_broken
            && let Some(f) = self.get_field_values
        {
            let mut field = NvmlFieldValue {
                field_id: NVML_FI_DEV_POWER_INSTANT,
                _pad1: [0; 20],
                value_type: 0,
                nvml_return: 0,
                unsigned_int: 0,
                _pad2: 0,
            };
            let status = unsafe { f(self.device, 1, &mut field) };
            if status == NVML_SUCCESS
                && field.nvml_return == NVML_SUCCESS
                && field.value_type == NVML_VALUE_TYPE_UNSIGNED_INT
            {
                return Some(field.unsigned_int as f64 / 1000.0);
            }
            self.power_field_broken = true;
        }

        if !self.legacy_power_broken
            && let Some(f) = self.get_power_usage
        {
            let mut mw = 0u32;
            if unsafe { f(self.device, &mut mw) } == NVML_SUCCESS {
                return Some(mw as f64 / 1000.0);
            }
            self.legacy_power_broken = true;
        }

        None
    }

    pub fn sample_processes(&self) -> HashMap<u32, u64> {
        let mut by_pid = HashMap::new();
        if let Some(f) = self.get_gfx_procs {
            self.read_proc_list(f, &mut by_pid);
        }
        if let Some(f) = self.get_compute_procs {
            self.read_proc_list(f, &mut by_pid);
        }
        by_pid
    }

    fn read_proc_list(&self, getter: FnGetProcs, by_pid: &mut HashMap<u32, u64>) {
        let mut count = 0u32;
        let status = unsafe { getter(self.device, &mut count, std::ptr::null_mut()) };
        if (status != NVML_ERROR_INSUFFICIENT_SIZE && status != NVML_SUCCESS) || count == 0 {
            return;
        }

        for _ in 0..MAX_PROCESS_RETRIES {
            let cap = count.saturating_add(16);
            if cap > 2048 {
                return;
            }
            let mut buf = vec![NvmlProcessInfo::default(); cap as usize];
            let mut read_count = cap;
            let st = unsafe { getter(self.device, &mut read_count, buf.as_mut_ptr()) };
            if st == NVML_ERROR_INSUFFICIENT_SIZE {
                count = read_count;
                continue;
            }
            if st != NVML_SUCCESS {
                return;
            }
            for item in &buf[..read_count as usize] {
                if item.pid > 0 && item.used_gpu_memory != u64::MAX {
                    let entry = by_pid.entry(item.pid).or_insert(0);
                    if item.used_gpu_memory > *entry {
                        *entry = item.used_gpu_memory;
                    }
                }
            }
            return;
        }
    }
}

impl Drop for NvmlClient {
    fn drop(&mut self) {
        unsafe {
            (self.shutdown)();
            FreeLibrary(self.lib);
        }
    }
}
