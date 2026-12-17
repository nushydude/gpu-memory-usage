#![windows_subsystem = "windows"]

mod flyout;
mod monitor;
mod nvml;
mod pdh;
mod process_info;
mod settings;
mod settings_ui;
mod tray_icon;
mod win32;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use flyout::{
    FlyoutState, WM_FLYOUT_OPEN_SETTINGS, WM_FLYOUT_REFRESH_INTERVAL, WM_FLYOUT_TERMINATE,
};
use monitor::{GpuMonitorService, GpuPowerReading, GpuProcess, GpuSnapshot};
use process_info::terminate_process_verified;
use settings::{
    AppSettings, app_data_dir, is_managed_install, is_startup_enabled, load_settings, log_error,
    save_settings, set_startup_enabled,
};
use settings_ui::{SettingsWindow, WM_SETTINGS_SAVED};
use tray_icon::TrayIconCache;
use win32::*;

const MUTEX_NAME: &str = "Local\\GpuMemoryMonitor.SingleInstance";
const TRAY_ICON_ID: u32 = 1;
const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
const WM_WORKER_SNAPSHOT: u32 = WM_APP + 2;
const WM_WORKER_POWER: u32 = WM_APP + 3;

const HIGH_MEM_THRESHOLD: f64 = 0.90;
const ALERT_COOLDOWN_MS: u64 = 5 * 60_000;

struct SharedWorkerState {
    shutdown: AtomicBool,
    paused: AtomicBool,
    flyout_visible: AtomicBool,
    refresh_seconds: AtomicU32,
    wake_lock: Mutex<bool>,
    wake_cv: Condvar,
    latest_snapshot: Mutex<Option<GpuSnapshot>>,
    latest_power: Mutex<GpuPowerReading>,
}

impl SharedWorkerState {
    fn wake(&self) {
        let mut flag = self.wake_lock.lock().unwrap();
        *flag = true;
        self.wake_cv.notify_all();
    }
}

struct AppHost {
    tray_hwnd: HWND,
    taskbar_created_msg: u32,
    managed_install: bool,
    settings: AppSettings,
    snapshot: GpuSnapshot,
    power: GpuPowerReading,
    icons: TrayIconCache,
    current_icon: HICON,
    flyout: Box<FlyoutState>,
    settings_win: Box<SettingsWindow>,
    shared: Arc<SharedWorkerState>,
    last_alert_tick: u64,
    startup_was_enabled: bool,
}

impl AppHost {
    fn add_tray_icon(&self) -> bool {
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.tray_hwnd;
        nid.uID = TRAY_ICON_ID;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY_CALLBACK;
        nid.hIcon = self.current_icon;
        copy_wide_trunc("GPU Memory · starting…", &mut nid.szTip);
        unsafe { Shell_NotifyIconW(NIM_ADD, &nid) != 0 }
    }

    fn update_tray(&mut self, show_balloon: Option<(&str, &str)>) {
        let fraction = if self.snapshot.total_bytes > 0 {
            Some(self.snapshot.used_bytes as f64 / self.snapshot.total_bytes as f64)
        } else {
            None
        };
        let next_icon = self.icons.get_or_create(fraction);
        let tip = if self.shared.paused.load(Ordering::Relaxed) {
            "GPU Memory · paused".to_string()
        } else {
            build_tooltip(&self.snapshot, self.power, self.settings.show_temperature)
        };

        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.tray_hwnd;
        nid.uID = TRAY_ICON_ID;
        nid.uFlags = NIF_TIP;
        copy_wide_trunc(&tip, &mut nid.szTip);

        if next_icon != self.current_icon {
            self.current_icon = next_icon;
            nid.uFlags |= NIF_ICON;
            nid.hIcon = next_icon;
        }

        if let Some((title, body)) = show_balloon {
            nid.uFlags |= NIF_INFO;
            nid.dwInfoFlags = NIIF_WARNING;
            copy_wide_trunc(title, &mut nid.szInfoTitle);
            copy_wide_trunc(body, &mut nid.szInfo);
        }

        unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
    }

    fn maybe_alert_high_memory(&mut self) -> Option<(String, String)> {
        if !self.settings.high_memory_alert || self.snapshot.total_bytes == 0 {
            return None;
        }
        let f = self.snapshot.used_bytes as f64 / self.snapshot.total_bytes as f64;
        if f < HIGH_MEM_THRESHOLD {
            return None;
        }
        let now = unsafe { GetTickCount64() };
        if self.last_alert_tick != 0 && now.saturating_sub(self.last_alert_tick) < ALERT_COOLDOWN_MS
        {
            return None;
        }
        self.last_alert_tick = now;
        let pct = (f * 100.0).round() as i32;
        let mut msg = format!(
            "{:.1} / {:.1} GB ({pct}%) dedicated GPU memory in use.",
            to_gb(self.snapshot.used_bytes),
            to_gb(self.snapshot.total_bytes)
        );
        if let Some(top) = self.snapshot.processes.first() {
            msg.push_str(&format!(
                " Top: {} ({}).",
                top.name,
                format_memory(top.dedicated_bytes)
            ));
        }
        Some(("High GPU Memory Usage".to_string(), msg))
    }

    fn show_tray_menu(&mut self) {
        const CMD_OPEN: i32 = 1;
        const CMD_REFRESH: i32 = 2;
        const CMD_PAUSE: i32 = 3;
        const CMD_COPY: i32 = 4;
        const CMD_LOGS: i32 = 5;
        const CMD_SETTINGS: i32 = 6;
        const CMD_EXIT: i32 = 7;

        let paused = self.shared.paused.load(Ordering::Relaxed);
        unsafe {
            let menu = CreatePopupMenu();
            let s_open = to_wide("Open GPU Memory");
            let s_ref = to_wide("Refresh Now");
            let s_pause = to_wide(if paused {
                "Resume Monitoring"
            } else {
                "Pause Monitoring"
            });
            let s_copy = to_wide("Copy GPU Summary");
            let s_logs = to_wide("Open Logs Folder");
            let s_set = to_wide("Settings");
            let s_exit = to_wide("Exit");

            AppendMenuW(menu, MF_STRING, CMD_OPEN as usize, s_open.as_ptr());
            AppendMenuW(menu, MF_STRING, CMD_REFRESH as usize, s_ref.as_ptr());
            AppendMenuW(menu, MF_STRING, CMD_PAUSE as usize, s_pause.as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(menu, MF_STRING, CMD_COPY as usize, s_copy.as_ptr());
            AppendMenuW(menu, MF_STRING, CMD_LOGS as usize, s_logs.as_ptr());
            AppendMenuW(menu, MF_STRING, CMD_SETTINGS as usize, s_set.as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(menu, MF_STRING, CMD_EXIT as usize, s_exit.as_ptr());

            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            SetForegroundWindow(self.tray_hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
                pt.x,
                pt.y,
                0,
                self.tray_hwnd,
                std::ptr::null(),
            );
            DestroyMenu(menu);

            match cmd {
                CMD_OPEN => self.toggle_flyout(pt, true),
                CMD_REFRESH => self.shared.wake(),
                CMD_PAUSE => {
                    let next = !paused;
                    self.shared.paused.store(next, Ordering::Relaxed);
                    if !next {
                        self.shared.wake();
                    }
                    self.update_tray(None);
                }
                CMD_COPY => self.copy_summary(),
                CMD_LOGS => {
                    let dir = app_data_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    let op = to_wide("open");
                    let file = to_wide("explorer.exe");
                    let args = to_wide(&format!("\"{}\"", dir.display()));
                    ShellExecuteW(
                        0,
                        op.as_ptr(),
                        file.as_ptr(),
                        args.as_ptr(),
                        std::ptr::null(),
                        SW_SHOWNORMAL,
                    );
                }
                CMD_SETTINGS => self.open_settings(),
                CMD_EXIT => PostQuitMessage(0),
                _ => {}
            }
        }
    }

    fn toggle_flyout(&mut self, pt: POINT, force_open: bool) {
        if self.flyout.is_visible() && !force_open {
            self.flyout.hide();
            self.shared.flyout_visible.store(false, Ordering::Relaxed);
            return;
        }
        self.flyout.apply_snapshot(self.snapshot.clone());
        self.flyout.apply_power(self.power);
        self.flyout.show_near_cursor(pt);
        self.shared.flyout_visible.store(true, Ordering::Relaxed);

        let now = unsafe { GetTickCount64() };
        if !self.shared.paused.load(Ordering::Relaxed)
            && (!self.snapshot.processes_included
                || now.saturating_sub(self.snapshot.sampled_tick_ms) > 2000)
        {
            self.shared.wake();
        }
    }

    fn open_settings(&mut self) {
        self.flyout.hide();
        self.shared.flyout_visible.store(false, Ordering::Relaxed);
        self.startup_was_enabled = self.managed_install && is_startup_enabled();
        let mut editable = self.settings.clone();
        editable.start_with_windows = self.startup_was_enabled;
        self.settings_win.open(editable, self.managed_install);
    }

    fn copy_summary(&self) {
        let mut s = format!("{}: ", self.snapshot.adapter_name);
        if self.snapshot.total_bytes > 0 {
            s.push_str(&format!(
                "{:.1} / {:.1} GB",
                to_gb(self.snapshot.used_bytes),
                to_gb(self.snapshot.total_bytes)
            ));
        } else {
            s.push_str(&format!("{:.1} GB used", to_gb(self.snapshot.used_bytes)));
        }
        if let Some(u) = self.snapshot.gpu_utilization_pct {
            s.push_str(&format!(" · {u}% GPU"));
        }
        if let Some(t) = self.snapshot.temperature_c {
            s.push_str(&format!(" · {t}°C"));
        }
        if let Some(w) = self.power.instant_watts {
            if let Some(limit) = self.snapshot.power_limit_w {
                s.push_str(&format!(" · {w:.0}/{limit:.0} W"));
            } else {
                s.push_str(&format!(" · {w:.0} W"));
            }
        }
        if let Some(fan) = self.snapshot.fan_speed_pct {
            s.push_str(&format!(" · Fan {fan}%"));
        }
        for p in self.snapshot.processes.iter().take(5) {
            s.push_str(&format!(
                "\r\n  {} (PID {}): {}",
                p.name,
                p.pid,
                format_memory(p.dedicated_bytes)
            ));
        }
        set_clipboard_text(&s);
    }
}

fn build_tooltip(snapshot: &GpuSnapshot, power: GpuPowerReading, show_temp: bool) -> String {
    let mut s = String::from("GPU ");
    if snapshot.total_bytes > 0 {
        s.push_str(&format!(
            "{:.1}/{:.1} GB",
            to_gb(snapshot.used_bytes),
            to_gb(snapshot.total_bytes)
        ));
    } else {
        s.push_str(&format!("{:.1} GB", to_gb(snapshot.used_bytes)));
    }
    if show_temp && let Some(t) = snapshot.temperature_c {
        s.push_str(&format!(" · {t}°C"));
    }
    if let Some(w) = power.instant_watts {
        s.push_str(&format!(" · {w:.0}W"));
    }
    if let Some(top) = snapshot.processes.first() {
        s.push_str(&format!(
            "\nTop: {} {}",
            top.name,
            format_memory(top.dedicated_bytes)
        ));
    }
    s
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, -21) } as *mut AppHost;
    if ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let app = unsafe { &mut *ptr };

    match msg {
        WM_TRAY_CALLBACK => {
            let mouse_msg = (lparam & 0xFFFF) as u32;
            if mouse_msg == WM_LBUTTONUP {
                let mut pt = POINT::default();
                unsafe { GetCursorPos(&mut pt) };
                app.toggle_flyout(pt, false);
            } else if mouse_msg == WM_RBUTTONUP {
                app.show_tray_menu();
            }
            0
        }
        WM_WORKER_SNAPSHOT => {
            let next_snap = app.shared.latest_snapshot.lock().unwrap().take();
            if let Some(snap) = next_snap {
                app.snapshot = if snap.processes_included {
                    snap
                } else {
                    let mut merged = snap;
                    merged.processes = app.snapshot.processes.clone();
                    merged
                };
                app.power = *app.shared.latest_power.lock().unwrap();
                let alert = app.maybe_alert_high_memory();
                let alert_ref = alert.as_ref().map(|(t, b)| (t.as_str(), b.as_str()));
                app.update_tray(alert_ref);
                let visible = app.flyout.is_visible();
                app.shared.flyout_visible.store(visible, Ordering::Relaxed);
                if visible {
                    app.flyout.apply_snapshot(app.snapshot.clone());
                }
            }
            0
        }
        WM_WORKER_POWER => {
            app.power = *app.shared.latest_power.lock().unwrap();
            if app.flyout.is_visible() {
                app.flyout.apply_power(app.power);
            }
            0
        }
        WM_FLYOUT_REFRESH_INTERVAL => {
            app.settings.refresh_interval_seconds = wparam as u32;
            app.settings.normalize();
            let _ = save_settings(&app.settings);
            app.shared
                .refresh_seconds
                .store(app.settings.refresh_interval_seconds, Ordering::Relaxed);
            app.flyout.update_settings(app.settings.clone());
            if !app.shared.paused.load(Ordering::Relaxed) {
                app.shared.wake();
            }
            0
        }
        WM_FLYOUT_OPEN_SETTINGS => {
            app.open_settings();
            0
        }
        WM_FLYOUT_TERMINATE => {
            if let Some(req) = app.flyout.pending_terminate.take() {
                match terminate_process_verified(
                    req.pid,
                    &req.name,
                    req.start_time,
                    req.entire_tree,
                ) {
                    Ok(()) => app.shared.wake(),
                    Err(err) => {
                        log_error(&format!("Terminate PID {} failed: {err}", req.pid));
                        let title = to_wide("GPU Memory");
                        let text = to_wide(&err);
                        let icon = if err.contains("stale") {
                            MB_ICONINFORMATION
                        } else {
                            MB_ICONWARNING
                        };
                        unsafe { MessageBoxW(0, text.as_ptr(), title.as_ptr(), MB_OK | icon) };
                        app.shared.wake();
                    }
                }
            }
            0
        }
        WM_SETTINGS_SAVED => {
            let mut next = app.settings_win.draft.clone();
            next.normalize();
            let change_startup =
                app.managed_install && next.start_with_windows != app.startup_was_enabled;
            if !change_startup {
                next.start_with_windows = app.settings.start_with_windows;
            }
            if let Err(err) = save_settings(&next) {
                log_error(&format!("Could not save settings: {err}"));
                return 0;
            }
            if change_startup && let Err(err) = set_startup_enabled(next.start_with_windows) {
                log_error(&format!("Could not update startup entry: {err}"));
                let _ = save_settings(&app.settings);
                return 0;
            }
            app.settings = next;
            app.shared
                .refresh_seconds
                .store(app.settings.refresh_interval_seconds, Ordering::Relaxed);
            app.flyout.update_settings(app.settings.clone());
            app.update_tray(None);
            if !app.shared.paused.load(Ordering::Relaxed) {
                app.shared.wake();
            }
            0
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => {
            if app.taskbar_created_msg != 0 && msg == app.taskbar_created_msg {
                let _ = app.add_tray_icon();
                app.update_tray(None);
                return 0;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

fn spawn_worker(shared: Arc<SharedWorkerState>, tray_hwnd: HWND) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut monitor = GpuMonitorService::new();
        let mut last_sample_ms = 0u64;
        let mut last_power_ms = 0u64;
        let mut power_enabled = true;

        loop {
            if shared.shutdown.load(Ordering::Relaxed) {
                break;
            }

            let paused = shared.paused.load(Ordering::Relaxed);
            let now = unsafe { GetTickCount64() };
            let refresh_ms = (shared.refresh_seconds.load(Ordering::Relaxed).max(1) as u64) * 1000;

            if !paused {
                let mut wake_forced = false;
                {
                    let mut guard = shared.wake_lock.lock().unwrap();
                    if *guard {
                        *guard = false;
                        wake_forced = true;
                    }
                }

                if wake_forced
                    || last_sample_ms == 0
                    || now.saturating_sub(last_sample_ms) >= refresh_ms
                {
                    let include_procs = shared.flyout_visible.load(Ordering::Relaxed);
                    let snap = monitor.sample(include_procs);
                    last_sample_ms = unsafe { GetTickCount64() };
                    *shared.latest_snapshot.lock().unwrap() = Some(snap);
                    unsafe { PostMessageW(tray_hwnd, WM_WORKER_SNAPSHOT, 0, 0) };
                    power_enabled = monitor.has_power_support();
                }

                if power_enabled
                    && (last_power_ms == 0 || now.saturating_sub(last_power_ms) >= 1000)
                {
                    let pwr = monitor.sample_power();
                    last_power_ms = unsafe { GetTickCount64() };
                    power_enabled = monitor.has_power_support();
                    *shared.latest_power.lock().unwrap() = pwr;
                    if shared.flyout_visible.load(Ordering::Relaxed) {
                        unsafe { PostMessageW(tray_hwnd, WM_WORKER_POWER, 0, 0) };
                    }
                }
            }

            let wait_ms = if paused {
                5000
            } else if power_enabled {
                1000
            } else {
                refresh_ms
            };

            let guard = shared.wake_lock.lock().unwrap();
            if !*guard && !shared.shutdown.load(Ordering::Relaxed) {
                let _ = shared
                    .wake_cv
                    .wait_timeout(guard, Duration::from_millis(wait_ms));
            }
        }
    })
}

fn signal_ready_event_if_requested(managed_install: bool) {
    if !managed_install {
        return;
    }
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 3 && args[1] == "--ready-event" {
        let wide = to_wide(&args[2]);
        unsafe {
            let evt = OpenEventW(EVENT_MODIFY_STATE, FALSE, wide.as_ptr());
            if evt != 0 {
                SetEvent(evt);
                CloseHandle(evt);
            }
        }
    }
}

fn build_demo_snapshot() -> (GpuSnapshot, GpuPowerReading) {
    let gb = 1024u64 * 1024 * 1024;
    let mb = 1024u64 * 1024;
    let snapshot = GpuSnapshot {
        adapter_name: "NVIDIA GeForce RTX 5070 Ti".to_string(),
        total_bytes: 16 * gb,
        used_bytes: 11_489_037_517,
        reserved_bytes: 512 * mb,
        processes: vec![
            GpuProcess {
                pid: 14820,
                name: "python.exe".to_string(),
                dedicated_bytes: 7_800 * mb,
                start_time_filetime: 0,
                executable_path: Some(r"C:\Tools\Python\python.exe".to_string()),
            },
            GpuProcess {
                pid: 9412,
                name: "blender.exe".to_string(),
                dedicated_bytes: 1_536 * mb,
                start_time_filetime: 0,
                executable_path: Some(
                    r"C:\Program Files\Blender Foundation\blender.exe".to_string(),
                ),
            },
            GpuProcess {
                pid: 7204,
                name: "obs64.exe".to_string(),
                dedicated_bytes: 584 * mb,
                start_time_filetime: 0,
                executable_path: Some(
                    r"C:\Program Files\obs-studio\bin\64bit\obs64.exe".to_string(),
                ),
            },
            GpuProcess {
                pid: 11340,
                name: "chrome.exe".to_string(),
                dedicated_bytes: 422 * mb,
                start_time_filetime: 0,
                executable_path: Some(
                    r"C:\Program Files\Google\Chrome\Application\chrome.exe".to_string(),
                ),
            },
            GpuProcess {
                pid: 1844,
                name: "dwm.exe".to_string(),
                dedicated_bytes: 242 * mb,
                start_time_filetime: 0,
                executable_path: Some(r"C:\Windows\System32\dwm.exe".to_string()),
            },
            GpuProcess {
                pid: 6512,
                name: "Code.exe".to_string(),
                dedicated_bytes: 186 * mb,
                start_time_filetime: 0,
                executable_path: Some(r"C:\Program Files\Microsoft VS Code\Code.exe".to_string()),
            },
        ],
        sampled_at_hms: "20:45:12".to_string(),
        sampled_tick_ms: 0,
        temperature_c: Some(58),
        gpu_utilization_pct: Some(42),
        power_limit_w: Some(300.0),
        fan_speed_pct: Some(38),
        status_message: None,
        processes_included: true,
    };
    let power = GpuPowerReading {
        instant_watts: Some(148.0),
        average_watts: Some(152.0),
    };
    (snapshot, power)
}

fn run_demo_shot(mode: &str) {
    let hinstance = unsafe { GetModuleHandleW(std::ptr::null()) };
    let settings = AppSettings::default();
    let (snapshot, power) = build_demo_snapshot();

    let mut flyout = if mode == "flyout" {
        let mut f = FlyoutState::create(hinstance, 0, settings.clone());
        f.show_demo(snapshot, power);
        Some(f)
    } else {
        None
    };

    let mut settings_win = if mode == "settings" {
        let mut s = SettingsWindow::create(hinstance, 0, settings.clone(), true);
        s.open(settings, true);
        Some(s)
    } else {
        None
    };

    if flyout.is_none() && settings_win.is_none() {
        return;
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        drop(flyout.take());
        drop(settings_win.take());
        CoUninitialize();
    }
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED);
    }

    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "--demo-shot" {
        run_demo_shot(&args[2]);
        return;
    }

    let mutex_name = to_wide(MUTEX_NAME);
    let mutex = unsafe { CreateMutexW(std::ptr::null(), TRUE, mutex_name.as_ptr()) };
    if mutex == 0 || unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        if mutex != 0 {
            unsafe { CloseHandle(mutex) };
        }
        std::process::exit(2);
    }

    let hinstance = unsafe { GetModuleHandleW(std::ptr::null()) };
    let settings = load_settings();
    let managed = is_managed_install();

    let tray_class = to_wide("GpuMemoryMonitorTrayHost");
    unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(tray_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: 0,
            hCursor: 0,
            hbrBackground: 0,
            lpszMenuName: std::ptr::null(),
            lpszClassName: tray_class.as_ptr(),
            hIconSm: 0,
        };
        RegisterClassExW(&wc);
    }

    let tray_hwnd = unsafe {
        CreateWindowExW(
            0,
            tray_class.as_ptr(),
            tray_class.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            hinstance,
            std::ptr::null(),
        )
    };

    let shared = Arc::new(SharedWorkerState {
        shutdown: AtomicBool::new(false),
        paused: AtomicBool::new(false),
        flyout_visible: AtomicBool::new(false),
        refresh_seconds: AtomicU32::new(settings.refresh_interval_seconds),
        wake_lock: Mutex::new(true),
        wake_cv: Condvar::new(),
        latest_snapshot: Mutex::new(None),
        latest_power: Mutex::new(GpuPowerReading::default()),
    });

    let mut icons = TrayIconCache::new();
    let initial_icon = icons.get_or_create(None);
    let flyout = FlyoutState::create(hinstance, tray_hwnd, settings.clone());
    let settings_win = SettingsWindow::create(hinstance, tray_hwnd, settings.clone(), managed);

    let mut app = Box::new(AppHost {
        tray_hwnd,
        taskbar_created_msg: unsafe { RegisterWindowMessageW(to_wide("TaskbarCreated").as_ptr()) },
        managed_install: managed,
        settings,
        snapshot: GpuSnapshot::unavailable("Waiting for GPU counters…"),
        power: GpuPowerReading::default(),
        icons,
        current_icon: initial_icon,
        flyout,
        settings_win,
        shared: shared.clone(),
        last_alert_tick: 0,
        startup_was_enabled: false,
    });

    unsafe {
        SetWindowLongPtrW(tray_hwnd, -21, (&mut *app as *mut AppHost) as isize);
        if !app.add_tray_icon() {
            log_error(&format!(
                "Shell_NotifyIconW(NIM_ADD) failed (error 0x{:08X})",
                GetLastError()
            ));
        }
    }

    let worker = spawn_worker(shared.clone(), tray_hwnd);
    signal_ready_event_if_requested(managed);

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    shared.shutdown.store(true, Ordering::Relaxed);
    shared.wake();
    let _ = worker.join();

    unsafe {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = tray_hwnd;
        nid.uID = TRAY_ICON_ID;
        Shell_NotifyIconW(NIM_DELETE, &nid);
        DestroyWindow(app.flyout.hwnd());
        DestroyWindow(tray_hwnd);
        CloseHandle(mutex);
        CoUninitialize();
    }
}
