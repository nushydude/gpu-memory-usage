use crate::settings::{ALLOWED_REFRESH_INTERVALS, AppSettings};
use crate::win32::*;

const BG: COLORREF = rgb(25, 28, 32);
const SURFACE: COLORREF = rgb(33, 37, 43);
const SURFACE_HOVER: COLORREF = rgb(43, 53, 69);
const BORDER: COLORREF = rgb(58, 64, 73);
const TEXT: COLORREF = rgb(241, 243, 247);
const MUTED: COLORREF = rgb(157, 166, 180);
const BLUE: COLORREF = rgb(29, 139, 255);

const WIN_W: i32 = 540;
const WIN_H: i32 = 520;

pub const WM_SETTINGS_SAVED: u32 = WM_APP + 30;

pub struct SettingsWindow {
    hwnd: HWND,
    owner_hwnd: HWND,
    can_configure_startup: bool,
    pub draft: AppSettings,
    minimize_to_tray_active: bool,
    font_title: HFONT,
    font_body: HFONT,
    font_small: HFONT,
    br_bg: HBRUSH,
    br_surface: HBRUSH,
    br_surface_hover: HBRUSH,
    br_blue: HBRUSH,
    br_border: HBRUSH,
    br_text: HBRUSH,
    pen_border: HPEN,
}

impl SettingsWindow {
    pub fn create(
        hinstance: HINSTANCE,
        owner_hwnd: HWND,
        settings: AppSettings,
        can_configure_startup: bool,
    ) -> Box<Self> {
        let class_name = to_wide("GpuMemoryMonitorSettingsWnd");
        unsafe {
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(settings_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: 0,
                hCursor: LoadCursorW(0, IDC_ARROW),
                hbrBackground: 0,
                lpszMenuName: std::ptr::null(),
                lpszClassName: class_name.as_ptr(),
                hIconSm: 0,
            };
            RegisterClassExW(&wc);
        }

        let face = to_wide("Segoe UI");
        let make_font = |h: i32, w: i32| unsafe {
            CreateFontW(
                -h,
                0,
                0,
                0,
                w,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                DEFAULT_PITCH,
                face.as_ptr(),
            )
        };

        let mut state = Box::new(Self {
            hwnd: 0,
            owner_hwnd,
            can_configure_startup,
            minimize_to_tray_active: settings.minimize_to_tray,
            draft: settings,
            font_title: make_font(24, FW_SEMIBOLD),
            font_body: make_font(14, FW_NORMAL),
            font_small: make_font(12, FW_NORMAL),
            br_bg: unsafe { CreateSolidBrush(BG) },
            br_surface: unsafe { CreateSolidBrush(SURFACE) },
            br_surface_hover: unsafe { CreateSolidBrush(SURFACE_HOVER) },
            br_blue: unsafe { CreateSolidBrush(BLUE) },
            br_border: unsafe { CreateSolidBrush(BORDER) },
            br_text: unsafe { CreateSolidBrush(TEXT) },
            pen_border: unsafe { CreatePen(PS_SOLID, 1, BORDER) },
        });

        let title = to_wide("GPU Memory Settings");
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
                200,
                140,
                WIN_W,
                WIN_H,
                0,
                0,
                hinstance,
                std::ptr::null(),
            )
        };
        state.hwnd = hwnd;

        unsafe {
            SetWindowLongPtrW(hwnd, -21, (&mut *state as *mut SettingsWindow) as isize);
            let dark: i32 = 1;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const i32 as *const std::ffi::c_void,
                std::mem::size_of::<i32>() as u32,
            );
        }
        state
    }

    pub fn open(&mut self, settings: AppSettings, can_configure_startup: bool) {
        self.draft = settings.clone();
        self.minimize_to_tray_active = settings.minimize_to_tray;
        self.can_configure_startup = can_configure_startup;
        unsafe {
            ShowWindow(self.hwnd, SW_RESTORE);
            SetForegroundWindow(self.hwnd);
            InvalidateRect(self.hwnd, std::ptr::null(), FALSE);
            UpdateWindow(self.hwnd);
        }
    }

    pub fn hide(&self) {
        unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    fn switch_rect(row_y: i32) -> RECT {
        RECT::new(WIN_W - 96, row_y + 10, WIN_W - 48, row_y + 36)
    }
    fn refresh_rect() -> RECT {
        RECT::new(WIN_W - 166, 224, WIN_W - 48, 256)
    }
    fn cancel_rect() -> RECT {
        RECT::new(WIN_W - 238, WIN_H - 96, WIN_W - 152, WIN_H - 60)
    }
    fn save_rect() -> RECT {
        RECT::new(WIN_W - 142, WIN_H - 96, WIN_W - 28, WIN_H - 60)
    }

    fn paint(&self, hdc: HDC) {
        let mut cr = RECT::default();
        unsafe { GetClientRect(self.hwnd, &mut cr) };
        let w = cr.width().max(1);
        let h = cr.height().max(1);

        unsafe {
            let mem = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, w, h);
            let old_bmp = SelectObject(mem, bmp);

            FillRect(mem, &cr, self.br_bg);
            SetBkMode(mem, TRANSPARENT);

            draw_text(
                mem,
                "Settings",
                RECT::new(24, 14, w - 24, 46),
                self.font_title,
                TEXT,
                DT_LEFT | DT_VCENTER,
            );
            draw_text(
                mem,
                "Make GPU Memory work the way you do.",
                RECT::new(24, 46, w - 24, 66),
                self.font_small,
                MUTED,
                DT_LEFT | DT_VCENTER,
            );

            // General group
            draw_text(
                mem,
                "GENERAL",
                RECT::new(24, 78, w - 24, 96),
                self.font_small,
                MUTED,
                DT_LEFT | DT_VCENTER,
            );
            fill_round_rect(
                mem,
                RECT::new(24, 100, w - 24, 198),
                8,
                self.br_surface,
                self.pen_border,
            );
            self.draw_toggle_row(
                mem,
                104,
                "Start with Windows",
                if self.can_configure_startup {
                    "Keep GPU usage a click away after sign-in."
                } else {
                    "Available for installed copies."
                },
                self.draft.start_with_windows && self.can_configure_startup,
            );
            self.draw_toggle_row(
                mem,
                150,
                "Minimize to system tray",
                "Keep monitoring when the settings window is minimized.",
                self.draft.minimize_to_tray,
            );

            // Monitoring group
            draw_text(
                mem,
                "MONITORING",
                RECT::new(24, 204, w - 24, 222),
                self.font_small,
                MUTED,
                DT_LEFT | DT_VCENTER,
            );
            fill_round_rect(
                mem,
                RECT::new(24, 220, w - 24, 412),
                8,
                self.br_surface,
                self.pen_border,
            );

            draw_text(
                mem,
                "Refresh interval",
                RECT::new(40, 224, w - 180, 244),
                self.font_body,
                TEXT,
                DT_LEFT | DT_VCENTER,
            );
            draw_text(
                mem,
                "How often GPU usage and processes update.",
                RECT::new(40, 242, w - 180, 260),
                self.font_small,
                MUTED,
                DT_LEFT | DT_VCENTER,
            );
            let rr = Self::refresh_rect();
            fill_round_rect(mem, rr, 6, self.br_bg, self.pen_border);
            let lbl = if self.draft.refresh_interval_seconds == 1 {
                "1 second".to_string()
            } else {
                format!("{} seconds", self.draft.refresh_interval_seconds)
            };
            draw_text(
                mem,
                &lbl,
                RECT::new(rr.left + 10, rr.top, rr.right - 22, rr.bottom),
                self.font_small,
                TEXT,
                DT_LEFT | DT_VCENTER,
            );
            draw_text(
                mem,
                "▾",
                RECT::new(rr.right - 22, rr.top, rr.right - 6, rr.bottom),
                self.font_small,
                MUTED,
                DT_CENTER | DT_VCENTER,
            );

            self.draw_toggle_row(
                mem,
                268,
                "Show GPU temperature",
                "Display temperature when your GPU supports it.",
                self.draft.show_temperature,
            );
            self.draw_toggle_row(
                mem,
                314,
                "High memory alert",
                "Show a tray alert when dedicated VRAM reaches 90%.",
                self.draft.high_memory_alert,
            );
            self.draw_toggle_row(
                mem,
                360,
                "Group processes by name",
                "Combine multi-process apps into one summed row.",
                self.draft.group_processes_by_name,
            );

            // Footer buttons
            let cancel_r = Self::cancel_rect();
            fill_round_rect(mem, cancel_r, 6, self.br_surface, self.pen_border);
            draw_text(
                mem,
                "Cancel",
                cancel_r,
                self.font_body,
                TEXT,
                DT_CENTER | DT_VCENTER,
            );

            let save_r = Self::save_rect();
            fill_round_rect(mem, save_r, 6, self.br_blue, 0);
            draw_text(
                mem,
                "Save changes",
                save_r,
                self.font_body,
                TEXT,
                DT_CENTER | DT_VCENTER,
            );

            BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old_bmp);
            DeleteObject(bmp);
            DeleteDC(mem);
        }
    }

    fn draw_toggle_row(&self, hdc: HDC, y: i32, title: &str, desc: &str, checked: bool) {
        unsafe {
            draw_text(
                hdc,
                title,
                RECT::new(40, y + 4, WIN_W - 110, y + 24),
                self.font_body,
                TEXT,
                DT_LEFT | DT_VCENTER,
            );
            draw_text(
                hdc,
                desc,
                RECT::new(40, y + 22, WIN_W - 110, y + 40),
                self.font_small,
                MUTED,
                DT_LEFT | DT_VCENTER,
            );
            let sr = Self::switch_rect(y);
            fill_round_rect(
                hdc,
                sr,
                24,
                if checked {
                    self.br_blue
                } else {
                    self.br_border
                },
                0,
            );
            let d = sr.height() - 6;
            let kx = if checked {
                sr.right - d - 3
            } else {
                sr.left + 3
            };
            let old_br = SelectObject(hdc, self.br_text);
            let old_pen = SelectObject(hdc, GetStockObject(NULL_PEN));
            Ellipse(hdc, kx, sr.top + 3, kx + d, sr.top + 3 + d);
            SelectObject(hdc, old_pen);
            SelectObject(hdc, old_br);
        }
    }

    fn show_refresh_menu(&mut self) {
        unsafe {
            let menu = CreatePopupMenu();
            for &sec in &ALLOWED_REFRESH_INTERVALS {
                let label = if sec == 1 {
                    "1 second".to_string()
                } else {
                    format!("{sec} seconds")
                };
                let wide = to_wide(&label);
                let flags = MF_STRING
                    | if sec == self.draft.refresh_interval_seconds {
                        MF_CHECKED
                    } else {
                        0
                    };
                AppendMenuW(menu, flags, sec as usize, wide.as_ptr());
            }
            let mut wr = RECT::default();
            GetWindowRect(self.hwnd, &mut wr);
            let rr = Self::refresh_rect();
            let cmd = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
                wr.left + rr.left + 8,
                wr.top + rr.bottom + 30,
                0,
                self.hwnd,
                std::ptr::null(),
            );
            DestroyMenu(menu);
            if cmd > 0 {
                self.draft.refresh_interval_seconds = cmd as u32;
                self.draft.normalize();
                InvalidateRect(self.hwnd, std::ptr::null(), FALSE);
            }
        }
    }
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        unsafe {
            if self.hwnd != 0 {
                DestroyWindow(self.hwnd);
            }
            for obj in [
                self.font_title,
                self.font_body,
                self.font_small,
                self.br_bg,
                self.br_surface,
                self.br_surface_hover,
                self.br_blue,
                self.br_border,
                self.br_text,
                self.pen_border,
            ] {
                if obj != 0 {
                    DeleteObject(obj);
                }
            }
        }
    }
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, -21) } as *mut SettingsWindow;
    if ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let state = unsafe { &mut *ptr };

    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            state.paint(hdc);
            unsafe { EndPaint(hwnd, &ps) };
            0
        }
        WM_CLOSE => {
            if state.owner_hwnd == 0 {
                unsafe {
                    DestroyWindow(hwnd);
                    PostQuitMessage(0);
                }
            } else {
                state.hide();
            }
            0
        }
        WM_SIZE => {
            if wparam == SIZE_MINIMIZED && state.minimize_to_tray_active {
                state.hide();
            }
            0
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            if SettingsWindow::switch_rect(104).contains(x, y) && state.can_configure_startup {
                state.draft.start_with_windows = !state.draft.start_with_windows;
                unsafe { InvalidateRect(hwnd, std::ptr::null(), FALSE) };
            } else if SettingsWindow::switch_rect(150).contains(x, y) {
                state.draft.minimize_to_tray = !state.draft.minimize_to_tray;
                unsafe { InvalidateRect(hwnd, std::ptr::null(), FALSE) };
            } else if SettingsWindow::refresh_rect().contains(x, y) {
                state.show_refresh_menu();
            } else if SettingsWindow::switch_rect(268).contains(x, y) {
                state.draft.show_temperature = !state.draft.show_temperature;
                unsafe { InvalidateRect(hwnd, std::ptr::null(), FALSE) };
            } else if SettingsWindow::switch_rect(314).contains(x, y) {
                state.draft.high_memory_alert = !state.draft.high_memory_alert;
                unsafe { InvalidateRect(hwnd, std::ptr::null(), FALSE) };
            } else if SettingsWindow::switch_rect(360).contains(x, y) {
                state.draft.group_processes_by_name = !state.draft.group_processes_by_name;
                unsafe { InvalidateRect(hwnd, std::ptr::null(), FALSE) };
            } else if SettingsWindow::cancel_rect().contains(x, y) {
                state.hide();
            } else if SettingsWindow::save_rect().contains(x, y) {
                state.draft.normalize();
                state.minimize_to_tray_active = state.draft.minimize_to_tray;
                state.hide();
                unsafe { PostMessageW(state.owner_hwnd, WM_SETTINGS_SAVED, 0, 0) };
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe fn draw_text(
    hdc: HDC,
    text: &str,
    mut rect: RECT,
    font: HFONT,
    color: COLORREF,
    flags: u32,
) {
    let wide = to_wide(text);
    unsafe {
        let old = SelectObject(hdc, font);
        SetTextColor(hdc, color);
        DrawTextW(
            hdc,
            wide.as_ptr(),
            (wide.len() - 1) as i32,
            &mut rect,
            flags | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(hdc, old);
    }
}

unsafe fn fill_round_rect(hdc: HDC, r: RECT, radius: i32, brush: HBRUSH, pen: HPEN) {
    unsafe {
        let old_br = SelectObject(hdc, brush);
        let old_pen = SelectObject(
            hdc,
            if pen != 0 {
                pen
            } else {
                GetStockObject(NULL_PEN)
            },
        );
        RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius, radius);
        SelectObject(hdc, old_pen);
        SelectObject(hdc, old_br);
    }
}
