use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::win32::*;

const CACHE_TTL_MS: u64 = 60_000;

#[derive(Clone, Debug)]
pub struct CachedProcess {
    pub name: String,
    pub executable_path: Option<String>,
    pub start_time_filetime: u64,
    pub expires_at_ms: u64,
}

pub struct ProcessResolver {
    cache: HashMap<u32, CachedProcess>,
}

impl ProcessResolver {
    pub fn new() -> Self {
        Self {
            cache: HashMap::with_capacity(64),
        }
    }

    pub fn resolve(&mut self, pid: u32, now_ms: u64) -> (String, Option<String>, u64) {
        if let Some(entry) = self.cache.get(&pid)
            && entry.expires_at_ms > now_ms
        {
            return (
                entry.name.clone(),
                entry.executable_path.clone(),
                entry.start_time_filetime,
            );
        }

        let (exe_path, start_time) = query_process_info(pid);
        let name = if let Some(ref path) = exe_path {
            Path::new(path)
                .file_name()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("Process {pid}"))
        } else {
            format!("Process {pid}")
        };

        self.cache.insert(
            pid,
            CachedProcess {
                name: name.clone(),
                executable_path: exe_path.clone(),
                start_time_filetime: start_time,
                expires_at_ms: now_ms.saturating_add(CACHE_TTL_MS),
            },
        );
        (name, exe_path, start_time)
    }

    pub fn prune(&mut self, active_pids: &HashSet<u32>, now_ms: u64) {
        if self.cache.len() <= active_pids.len() + 16 {
            return;
        }
        self.cache
            .retain(|pid, entry| entry.expires_at_ms > now_ms && active_pids.contains(pid));
    }
}

pub fn query_process_info(pid: u32) -> (Option<String>, u64) {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
        if handle == 0 {
            return (None, 0);
        }

        let mut creation = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        let start_time =
            if GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) != 0 {
                ((creation.dwHighDateTime as u64) << 32) | (creation.dwLowDateTime as u64)
            } else {
                0
            };

        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let path =
            if QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) != 0 && len > 0 {
                Some(String::from_utf16_lossy(&buf[..len as usize]))
            } else {
                None
            };

        CloseHandle(handle);
        (path, start_time)
    }
}

pub fn terminate_process_verified(
    pid: u32,
    expected_name: &str,
    expected_start_time: u64,
    entire_tree: bool,
) -> Result<(), String> {
    let (live_path, live_start) = query_process_info(pid);
    if live_path.is_none() && live_start == 0 {
        return Err("Process already exited or access denied.".to_string());
    }

    if expected_start_time != 0 && live_start != 0 && live_start != expected_start_time {
        return Err("This process entry is stale. Refreshing the list.".to_string());
    }

    if let Some(ref path) = live_path
        && let Some(file_name) = Path::new(path).file_name().and_then(|s| s.to_str())
        && !file_name.eq_ignore_ascii_case(expected_name)
    {
        return Err("This process entry is stale. Refreshing the list.".to_string());
    }

    if entire_tree {
        let children = collect_descendant_pids(pid);
        for child in children {
            let _ = kill_single(child);
        }
    }

    kill_single(pid)
}

fn kill_single(pid: u32) -> Result<(), String> {
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, FALSE, pid);
        if handle == 0 {
            let err = GetLastError();
            return Err(format!(
                "Windows denied access to end PID {pid} (error {err})."
            ));
        }
        let ok = TerminateProcess(handle, 1);
        let err = GetLastError();
        CloseHandle(handle);
        if ok != 0 {
            Ok(())
        } else {
            Err(format!("Could not terminate PID {pid} (error {err})."))
        }
    }
}

fn collect_descendant_pids(root_pid: u32) -> Vec<u32> {
    let mut pairs: Vec<(u32, u32)> = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap == 0 {
            return Vec::new();
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                pairs.push((entry.th32ProcessID, entry.th32ParentProcessID));
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }

    let mut result = Vec::new();
    let mut frontier = vec![root_pid];
    while let Some(parent) = frontier.pop() {
        for &(pid, ppid) in &pairs {
            if ppid == parent && pid != root_pid && !result.contains(&pid) {
                result.push(pid);
                frontier.push(pid);
            }
        }
    }
    result
}
