use std::collections::HashMap;
use std::ffi::c_void;

use crate::win32::*;

const PDH_MORE_DATA: i32 = 0x8000_07D2u32 as i32;
const PDH_FMT_LARGE: u32 = 0x0000_0400;
const PDH_CSTATUS_VALID_DATA: u32 = 0;
const PDH_CSTATUS_NEW_DATA: u32 = 1;
const MAX_READ_RETRIES: usize = 3;

#[repr(C)]
struct PdhFmtCounterValue {
    cstatus: u32,
    large_value: i64,
}

#[repr(C)]
struct PdhFmtCounterValueItemW {
    sz_name: *const u16,
    fmt_value: PdhFmtCounterValue,
}

#[link(name = "pdh")]
unsafe extern "system" {
    fn PdhOpenQueryW(szDataSource: *const u16, dwUserData: usize, phQuery: *mut HANDLE) -> i32;
    fn PdhAddEnglishCounterW(
        hQuery: HANDLE,
        szFullCounterPath: *const u16,
        dwUserData: usize,
        phCounter: *mut HANDLE,
    ) -> i32;
    fn PdhCollectQueryData(hQuery: HANDLE) -> i32;
    fn PdhGetFormattedCounterArrayW(
        hCounter: HANDLE,
        dwFormat: u32,
        lpdwBufferSize: *mut u32,
        lpdwItemCount: *mut u32,
        ItemBuffer: *mut c_void,
    ) -> i32;
    fn PdhCloseQuery(hQuery: HANDLE) -> i32;
}

pub struct PdhGpuCounter {
    query: HANDLE,
    process_counter: HANDLE,
    adapter_counter: HANDLE,
    buffer: Vec<u8>,
}

unsafe impl Send for PdhGpuCounter {}

impl PdhGpuCounter {
    pub fn try_create() -> Result<Self, String> {
        let mut query: HANDLE = 0;
        let status = unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut query) };
        if status != 0 {
            return Err(format!("PdhOpenQueryW failed (0x{:08X})", status as u32));
        }

        let proc_path = to_wide("\\GPU Process Memory(*)\\Dedicated Usage");
        let adapter_path = to_wide("\\GPU Adapter Memory(*)\\Dedicated Usage");
        let mut process_counter: HANDLE = 0;
        let mut adapter_counter: HANDLE = 0;

        unsafe {
            let s1 = PdhAddEnglishCounterW(query, proc_path.as_ptr(), 0, &mut process_counter);
            if s1 != 0 {
                PdhCloseQuery(query);
                return Err(format!(
                    "PdhAddEnglishCounterW(process) failed (0x{:08X})",
                    s1 as u32
                ));
            }
            let s2 = PdhAddEnglishCounterW(query, adapter_path.as_ptr(), 0, &mut adapter_counter);
            if s2 != 0 {
                PdhCloseQuery(query);
                return Err(format!(
                    "PdhAddEnglishCounterW(adapter) failed (0x{:08X})",
                    s2 as u32
                ));
            }
            let s3 = PdhCollectQueryData(query);
            if s3 != 0 {
                PdhCloseQuery(query);
                return Err(format!(
                    "PdhCollectQueryData(init) failed (0x{:08X})",
                    s3 as u32
                ));
            }
        }

        Ok(Self {
            query,
            process_counter,
            adapter_counter,
            buffer: Vec::new(),
        })
    }

    pub fn sample(
        &mut self,
        include_processes: bool,
        include_adapter_usage: bool,
    ) -> Result<(HashMap<u32, u64>, u64), String> {
        if !include_processes && !include_adapter_usage {
            return Ok((HashMap::new(), 0));
        }

        let status = unsafe { PdhCollectQueryData(self.query) };
        if status != 0 {
            return Err(format!(
                "PdhCollectQueryData failed (0x{:08X})",
                status as u32
            ));
        }

        let mut by_pid = HashMap::new();
        if include_processes {
            let self_pid = unsafe { GetCurrentProcessId() };
            let count = self.read_counter_into_buffer(self.process_counter)?;
            let items = self.buffer.as_ptr() as *const PdhFmtCounterValueItemW;
            for i in 0..count {
                let item = unsafe { &*items.add(i) };
                if item.fmt_value.large_value <= 0
                    || (item.fmt_value.cstatus != PDH_CSTATUS_VALID_DATA
                        && item.fmt_value.cstatus != PDH_CSTATUS_NEW_DATA)
                    || item.sz_name.is_null()
                {
                    continue;
                }
                if let Some(pid) = unsafe { parse_pid_from_utf16(item.sz_name) }
                    && pid > 0
                    && pid != self_pid
                {
                    *by_pid.entry(pid).or_insert(0) += item.fmt_value.large_value as u64;
                }
            }
        }

        let mut adapter_bytes = 0u64;
        if include_adapter_usage {
            let count = self.read_counter_into_buffer(self.adapter_counter)?;
            let items = self.buffer.as_ptr() as *const PdhFmtCounterValueItemW;
            for i in 0..count {
                let item = unsafe { &*items.add(i) };
                if item.fmt_value.large_value > 0
                    && (item.fmt_value.cstatus == PDH_CSTATUS_VALID_DATA
                        || item.fmt_value.cstatus == PDH_CSTATUS_NEW_DATA)
                {
                    adapter_bytes += item.fmt_value.large_value as u64;
                }
            }
        }

        Ok((by_pid, adapter_bytes))
    }

    fn read_counter_into_buffer(&mut self, counter: HANDLE) -> Result<usize, String> {
        let mut buf_size = self.buffer.len() as u32;
        let mut item_count = 0u32;

        for _ in 0..MAX_READ_RETRIES {
            let ptr = if buf_size > 0 {
                self.buffer.as_mut_ptr() as *mut c_void
            } else {
                std::ptr::null_mut()
            };
            let status = unsafe {
                PdhGetFormattedCounterArrayW(
                    counter,
                    PDH_FMT_LARGE,
                    &mut buf_size,
                    &mut item_count,
                    ptr,
                )
            };
            if status == 0 {
                return Ok(item_count as usize);
            }
            if status != PDH_MORE_DATA {
                return Err(format!(
                    "PdhGetFormattedCounterArrayW failed (0x{:08X})",
                    status as u32
                ));
            }
            if buf_size == 0 {
                return Ok(0);
            }
            let required = (buf_size as usize).saturating_add(4096);
            if self.buffer.len() < required {
                self.buffer.resize(required, 0);
            }
            buf_size = self.buffer.len() as u32;
        }

        Ok(0)
    }
}

impl Drop for PdhGpuCounter {
    fn drop(&mut self) {
        if self.query != 0 {
            unsafe { PdhCloseQuery(self.query) };
            self.query = 0;
        }
    }
}

unsafe fn parse_pid_from_utf16(ptr: *const u16) -> Option<u32> {
    let mut len = 0usize;
    while len < 512 && unsafe { *ptr.add(len) } != 0 {
        len += 1;
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
    if slice.len() < 5 {
        return None;
    }
    for i in 0..=slice.len() - 4 {
        let c0 = slice[i];
        let c1 = slice[i + 1];
        let c2 = slice[i + 2];
        let c3 = slice[i + 3];
        if (c0 == b'p' as u16 || c0 == b'P' as u16)
            && (c1 == b'i' as u16 || c1 == b'I' as u16)
            && (c2 == b'd' as u16 || c2 == b'D' as u16)
            && c3 == b'_' as u16
        {
            let mut pid = 0u32;
            let mut digits = 0usize;
            for &ch in &slice[i + 4..] {
                if ch >= b'0' as u16 && ch <= b'9' as u16 {
                    pid = pid
                        .checked_mul(10)?
                        .checked_add((ch - b'0' as u16) as u32)?;
                    digits += 1;
                } else {
                    break;
                }
            }
            if digits > 0 {
                return Some(pid);
            }
        }
    }
    None
}
