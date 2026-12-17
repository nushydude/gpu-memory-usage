use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

use crate::win32::*;

pub const ALLOWED_REFRESH_INTERVALS: [u32; 5] = [1, 2, 5, 10, 30];
const MAX_LOG_BYTES: u64 = 256 * 1024;
const RUN_KEY_PATH: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE_NAME: &str = "GpuMemoryMonitor";

static LOG_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppSettings {
    pub refresh_interval_seconds: u32,
    pub start_with_windows: bool,
    pub minimize_to_tray: bool,
    pub show_temperature: bool,
    pub high_memory_alert: bool,
    pub group_processes_by_name: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            refresh_interval_seconds: 5,
            start_with_windows: true,
            minimize_to_tray: true,
            show_temperature: true,
            high_memory_alert: true,
            group_processes_by_name: false,
        }
    }
}

impl AppSettings {
    pub fn normalize(&mut self) {
        if !ALLOWED_REFRESH_INTERVALS.contains(&self.refresh_interval_seconds) {
            self.refresh_interval_seconds = 5;
        }
    }
}

pub fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("GpuMemoryMonitor")
}

pub fn log_error(message: &str) {
    let _guard = LOG_LOCK.lock();
    let dir = app_data_dir();
    let _ = fs::create_dir_all(&dir);
    let log_path = dir.join("app.log");
    let backup_path = dir.join("app.log.1");

    if let Ok(meta) = fs::metadata(&log_path)
        && meta.len() > MAX_LOG_BYTES
    {
        let _ = fs::rename(&log_path, &backup_path);
    }

    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&log_path) {
        let mut st = SYSTEMTIME::default();
        unsafe { GetLocalTime(&mut st) };
        let _ = writeln!(
            file,
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02} {}",
            st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, message
        );
    }
}

pub fn load_settings() -> AppSettings {
    let path = app_data_dir().join("settings.json");
    let Ok(text) = fs::read_to_string(&path) else {
        return AppSettings::default();
    };
    let mut settings = AppSettings::default();
    if let Some(v) = parse_json_u32(&text, "RefreshIntervalSeconds") {
        settings.refresh_interval_seconds = v;
    }
    if let Some(v) = parse_json_bool(&text, "StartWithWindows") {
        settings.start_with_windows = v;
    }
    if let Some(v) = parse_json_bool(&text, "MinimizeToTray") {
        settings.minimize_to_tray = v;
    }
    if let Some(v) = parse_json_bool(&text, "ShowTemperature") {
        settings.show_temperature = v;
    }
    if let Some(v) = parse_json_bool(&text, "HighMemoryAlert") {
        settings.high_memory_alert = v;
    }
    if let Some(v) = parse_json_bool(&text, "GroupProcessesByName") {
        settings.group_processes_by_name = v;
    }
    settings.normalize();
    settings
}

pub fn save_settings(settings: &AppSettings) -> Result<(), String> {
    let mut normalized = settings.clone();
    normalized.normalize();
    let dir = app_data_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("settings.json");
    let tmp = dir.join("settings.json.tmp");
    let json = format!(
        "{{\r\n  \"RefreshIntervalSeconds\": {},\r\n  \"StartWithWindows\": {},\r\n  \"MinimizeToTray\": {},\r\n  \"ShowTemperature\": {},\r\n  \"HighMemoryAlert\": {},\r\n  \"GroupProcessesByName\": {}\r\n}}",
        normalized.refresh_interval_seconds,
        normalized.start_with_windows,
        normalized.minimize_to_tray,
        normalized.show_temperature,
        normalized.high_memory_alert,
        normalized.group_processes_by_name,
    );
    fs::write(&tmp, json).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

fn find_json_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let idx = text.find(&needle)?;
    let after_key = &text[idx + needle.len()..];
    let colon = after_key.find(':')?;
    Some(after_key[colon + 1..].trim_start())
}

fn parse_json_u32(text: &str, key: &str) -> Option<u32> {
    let v = find_json_value(text, key)?;
    let end = v.find(|c: char| !c.is_ascii_digit()).unwrap_or(v.len());
    v[..end].parse().ok()
}

fn parse_json_bool(text: &str, key: &str) -> Option<bool> {
    let v = find_json_value(text, key)?;
    if v.starts_with("true") {
        Some(true)
    } else if v.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

pub fn is_managed_install() -> bool {
    let exe = PathBuf::from(current_exe_path());
    let Some(dir) = exe.parent() else {
        return false;
    };
    let marker = dir.join(".gpu-memory-monitor").join("owner");
    fs::read_to_string(marker)
        .map(|s| s == "GpuMemoryMonitor deployment 1")
        .unwrap_or(false)
}

pub fn is_startup_enabled() -> bool {
    let subkey = to_wide(RUN_KEY_PATH);
    let value_name = to_wide(RUN_VALUE_NAME);
    let mut hkey: HKEY = 0;
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return false;
        }
        let mut buf = [0u16; 1024];
        let mut byte_len = (buf.len() * 2) as u32;
        let mut reg_type = 0u32;
        let status = RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            buf.as_mut_ptr() as *mut u8,
            &mut byte_len,
        );
        RegCloseKey(hkey);
        if status != 0 || reg_type != REG_SZ {
            return false;
        }
        let chars = (byte_len as usize / 2).min(buf.len());
        let raw = String::from_utf16_lossy(&buf[..chars]);
        owns_startup_command(raw.trim_end_matches('\0'))
    }
}

pub fn set_startup_enabled(enabled: bool) -> Result<(), String> {
    let subkey = to_wide(RUN_KEY_PATH);
    let value_name = to_wide(RUN_VALUE_NAME);
    let mut hkey: HKEY = 0;
    unsafe {
        let status = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            std::ptr::null(),
            0,
            KEY_READ | KEY_WRITE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        );
        if status != 0 {
            return Err(format!("RegCreateKeyExW failed ({status})"));
        }
        let result = if enabled {
            let cmd = format!("\"{}\"", current_exe_path());
            let wide = to_wide(&cmd);
            let st = RegSetValueExW(
                hkey,
                value_name.as_ptr(),
                0,
                REG_SZ,
                wide.as_ptr() as *const u8,
                (wide.len() * 2) as u32,
            );
            if st == 0 {
                Ok(())
            } else {
                Err(format!("RegSetValueExW failed ({st})"))
            }
        } else {
            let mut buf = [0u16; 1024];
            let mut byte_len = (buf.len() * 2) as u32;
            let mut reg_type = 0u32;
            let q = RegQueryValueExW(
                hkey,
                value_name.as_ptr(),
                std::ptr::null_mut(),
                &mut reg_type,
                buf.as_mut_ptr() as *mut u8,
                &mut byte_len,
            );
            if q == 0 && reg_type == REG_SZ {
                let chars = (byte_len as usize / 2).min(buf.len());
                let raw = String::from_utf16_lossy(&buf[..chars]);
                if owns_startup_command(raw.trim_end_matches('\0')) {
                    let _ = RegDeleteValueW(hkey, value_name.as_ptr());
                }
            }
            Ok(())
        };
        RegCloseKey(hkey);
        result
    }
}

fn owns_startup_command(command: &str) -> bool {
    let value = command.trim();
    if value.is_empty() {
        return false;
    }
    let exe = if let Some(stripped) = value.strip_prefix('"') {
        stripped.split('"').next().unwrap_or(stripped)
    } else {
        value
    };
    exe.eq_ignore_ascii_case(&current_exe_path())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_normalize_resets_unsupported_intervals() {
        for &valid in &ALLOWED_REFRESH_INTERVALS {
            let mut s = AppSettings {
                refresh_interval_seconds: valid,
                ..Default::default()
            };
            s.normalize();
            assert_eq!(s.refresh_interval_seconds, valid);
        }

        for invalid in [0, 3, 15, 60] {
            let mut s = AppSettings {
                refresh_interval_seconds: invalid,
                ..Default::default()
            };
            s.normalize();
            assert_eq!(s.refresh_interval_seconds, 5);
        }
    }

    #[test]
    fn json_value_parsers_extract_fields() {
        let sample = r#"{
  "RefreshIntervalSeconds": 10,
  "StartWithWindows": false,
  "ShowTemperature": true
}"#;
        assert_eq!(parse_json_u32(sample, "RefreshIntervalSeconds"), Some(10));
        assert_eq!(parse_json_bool(sample, "StartWithWindows"), Some(false));
        assert_eq!(parse_json_bool(sample, "ShowTemperature"), Some(true));
        assert_eq!(parse_json_bool(sample, "Missing"), None);
    }
}
