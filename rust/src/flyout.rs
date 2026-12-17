use std::collections::HashMap;

use crate::monitor::{GpuPowerReading, GpuProcess, GpuSnapshot};
use crate::settings::{ALLOWED_REFRESH_INTERVALS, AppSettings, log_error};
use crate::win32::*;

// Theme colors (0x00BBGGRR)
const BG: COLORREF = rgb(25, 28, 32);
const SURFACE: COLORREF = rgb(33, 37, 43);
const SURFACE_HOVER: COLORREF = rgb(43, 53, 69);
const BORDER: COLORREF = rgb(58, 64, 73);
const BORDER_HOVER: COLORREF = rgb(91, 125, 170);
const TEXT: COLORREF = rgb(241, 243, 247);
const MUTED: COLORREF = rgb(157, 166, 180);
const BLUE: COLORREF = rgb(29, 139, 255);
const GREEN: COLORREF = rgb(77, 217, 91);
const AMBER: COLORREF = rgb(245, 179, 53);
const RED: COLORREF = rgb(193, 52, 56);
const TRACK: COLORREF = rgb(57, 64, 74);
const SCROLL_THUMB: COLORREF = rgb(91, 101, 116);
const SCROLL_THUMB_HOVER: COLORREF = rgb(137, 148, 164);

const FLYOUT_W: i32 = 390;
const FLYOUT_H: i32 = 550;
const LIST_TOP: i32 = 216;
const LIST_BOTTOM: i32 = 492;
const ROW_H: i32 = 46;
const CONFIRM_EXTRA_H: i32 = 96;

pub const WM_FLYOUT_REFRESH_INTERVAL: u32 = WM_APP + 20;
pub const WM_FLYOUT_OPEN_SETTINGS: u32 = WM_APP + 21;
pub const WM_FLYOUT_TERMINATE: u32 = WM_APP + 22;

type RowRectEntry = (usize, RECT, Option<RECT>, Option<(RECT, RECT)>);

#[derive(Clone)]
pub struct TerminateRequest {
    pub pid: u32,
    pub name: String,
    pub start_time: u64,
    pub entire_tree: bool,
}

#[derive(Clone)]
struct DisplayRow {
    key: String,
    process: GpuProcess,
    grouped_count: usize,
}

struct GdiCache {
    font_title: HFONT,
    font_value: HFONT,
    font_body: HFONT,
    font_small: HFONT,
    font_glyph: HFONT,
    font_close: HFONT,
    br_bg: HBRUSH,
    br_surface: HBRUSH,
    br_surface_hover: HBRUSH,
    br_track: HBRUSH,
    br_blue: HBRUSH,
    br_amber: HBRUSH,
    br_red: HBRUSH,
    br_scroll: HBRUSH,
    br_scroll_hover: HBRUSH,
    pen_border: HPEN,
    pen_border_hover: HPEN,
    pen_green: HPEN,
}

impl GdiCache {
    fn new() -> Self {
        let face = to_wide("Segoe UI");
        let make_font = |height: i32, weight: i32| unsafe {
            CreateFontW(
                -height,
                0,
                0,
                0,
                weight,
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
        unsafe {
            Self {
                font_title: make_font(18, FW_SEMIBOLD),
                font_value: make_font(30, FW_SEMIBOLD),
                font_body: make_font(14, FW_NORMAL),
                font_small: make_font(12, FW_NORMAL),
                font_glyph: make_font(13, FW_BOLD),
                font_close: make_font(18, FW_NORMAL),
                br_bg: CreateSolidBrush(BG),
                br_surface: CreateSolidBrush(SURFACE),
                br_surface_hover: CreateSolidBrush(SURFACE_HOVER),
                br_track: CreateSolidBrush(TRACK),
                br_blue: CreateSolidBrush(BLUE),
                br_amber: CreateSolidBrush(AMBER),
                br_red: CreateSolidBrush(RED),
                br_scroll: CreateSolidBrush(SCROLL_THUMB),
                br_scroll_hover: CreateSolidBrush(SCROLL_THUMB_HOVER),
                pen_border: CreatePen(PS_SOLID, 1, BORDER),
                pen_border_hover: CreatePen(PS_SOLID, 1, BORDER_HOVER),
                pen_green: CreatePen(PS_SOLID, 2, GREEN),
            }
        }
    }
}

impl Drop for GdiCache {
    fn drop(&mut self) {
        unsafe {
            for obj in [
                self.font_title,
                self.font_value,
                self.font_body,
                self.font_small,
                self.font_glyph,
                self.font_close,
                self.br_bg,
                self.br_surface,
                self.br_surface_hover,
                self.br_track,
                self.br_blue,
                self.br_amber,
                self.br_red,
                self.br_scroll,
                self.br_scroll_hover,
                self.pen_border,
                self.pen_border_hover,
                self.pen_green,
            ] {
                if obj != 0 {
                    DeleteObject(obj);
                }
            }
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum HoverTarget {
    None,
    Pin,
    Close,
    Refresh,
    Settings,
    Scrollbar,
    Row(usize),
    RowEnd(usize),
    ConfirmCancel,
    ConfirmEnd,
}

pub struct FlyoutState {
    hwnd: HWND,
    owner_hwnd: HWND,
    gdi: GdiCache,
    snapshot: GpuSnapshot,
    power: GpuPowerReading,
    settings: AppSettings,
    rows: Vec<DisplayRow>,
    scroll_y: i32,
    pinned: bool,
    confirm_key: Option<String>,
    confirm_entire_tree: bool,
    hover: HoverTarget,
    dragging_scroll: bool,
    drag_scroll_offset: i32,
    tracking_mouse: bool,
    menu_open: bool,
    pub pending_terminate: Option<TerminateRequest>,
}

impl FlyoutState {
    pub fn create(hinstance: HINSTANCE, owner_hwnd: HWND, settings: AppSettings) -> Box<Self> {
        let class_name = to_wide("GpuMemoryMonitorFlyoutWnd");
        unsafe {
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_DROPSHADOW | CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(flyout_wnd_proc),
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

        let mut state = Box::new(Self {
            hwnd: 0,
            owner_hwnd,
            gdi: GdiCache::new(),
            snapshot: GpuSnapshot::unavailable("Waiting for GPU counters…"),
            power: GpuPowerReading::default(),
            settings,
            rows: Vec::new(),
            scroll_y: 0,
            pinned: false,
            confirm_key: None,
            confirm_entire_tree: false,
            hover: HoverTarget::None,
            dragging_scroll: false,
            drag_scroll_offset: 0,
            tracking_mouse: false,
            menu_open: false,
            pending_terminate: None,
        });

        let title = to_wide("GPU Memory");
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                0,
                0,
                FLYOUT_W,
                FLYOUT_H,
                0,
                0,
                hinstance,
                std::ptr::null(),
            )
        };
        state.hwnd = hwnd;

        unsafe {
            SetWindowLongPtrW(hwnd, -21, (&mut *state as *mut FlyoutState) as isize);
            let rgn = CreateRoundRectRgn(0, 0, FLYOUT_W + 1, FLYOUT_H + 1, 24, 24);
            SetWindowRgn(hwnd, rgn, FALSE);
        }
        state
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn is_visible(&self) -> bool {
        unsafe { IsWindowVisible(self.hwnd) != 0 }
    }

    pub fn update_settings(&mut self, settings: AppSettings) {
        self.settings = settings;
        self.rebuild_rows();
        self.invalidate();
    }

    pub fn apply_snapshot(&mut self, snapshot: GpuSnapshot) {
        self.snapshot = snapshot;
        self.rebuild_rows();
        self.clamp_scroll();
        if self.is_visible() {
            self.invalidate();
        }
    }

    pub fn apply_power(&mut self, power: GpuPowerReading) {
        self.power = power;
        if self.is_visible() {
            self.invalidate();
        }
    }

    pub fn show_near_cursor(&mut self, pt: POINT) {
        self.scroll_y = 0;
        self.confirm_key = None;
        self.hover = HoverTarget::None;

        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            rcMonitor: RECT::default(),
            rcWork: RECT::default(),
            dwFlags: 0,
        };
        let work = unsafe {
            let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            if mon != 0 && GetMonitorInfoW(mon, &mut mi) != 0 {
                mi.rcWork
            } else {
                RECT::new(0, 0, 1920, 1040)
            }
        };

        let x = (pt.x - FLYOUT_W / 2).clamp(work.left + 6, work.right - FLYOUT_W - 6);
        let y = if pt.y - work.top > work.height() / 2 {
            (pt.y - FLYOUT_H - 12).min(work.bottom - FLYOUT_H - 6)
        } else {
            (pt.y + 16).max(work.top + 6)
        };

        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                FLYOUT_W,
                FLYOUT_H,
                SWP_SHOWWINDOW,
            );
            ShowWindow(self.hwnd, SW_SHOW);
            SetForegroundWindow(self.hwnd);
            InvalidateRect(self.hwnd, std::ptr::null(), FALSE);
            UpdateWindow(self.hwnd);
        }
    }

    pub fn hide(&mut self) {
        self.pinned = false;
        self.confirm_key = None;
        self.hover = HoverTarget::None;
        unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    pub fn show_demo(&mut self, snapshot: GpuSnapshot, power: GpuPowerReading) {
        self.pinned = true;
        self.scroll_y = 0;
        self.confirm_key = None;
        self.hover = HoverTarget::None;
        self.apply_snapshot(snapshot);
        self.apply_power(power);
        unsafe {
            SetWindowPos(
                self.hwnd,
                0,
                120,
                120,
                FLYOUT_W,
                FLYOUT_H,
                SWP_SHOWWINDOW | SWP_NOZORDER,
            );
            ShowWindow(self.hwnd, SW_SHOW);
            InvalidateRect(self.hwnd, std::ptr::null(), FALSE);
            UpdateWindow(self.hwnd);
        }
    }

    fn invalidate(&self) {
        if self.hwnd != 0 {
            unsafe { InvalidateRect(self.hwnd, std::ptr::null(), FALSE) };
        }
    }

    fn rebuild_rows(&mut self) {
        self.rows.clear();
        if self.snapshot.processes.is_empty() {
            return;
        }
        if !self.settings.group_processes_by_name {
            for p in &self.snapshot.processes {
                self.rows.push(DisplayRow {
                    key: format!("pid:{}", p.pid),
                    process: p.clone(),
                    grouped_count: 1,
                });
            }
            return;
        }

        let mut grouped: HashMap<String, (GpuProcess, u64, usize)> = HashMap::new();
        for p in &self.snapshot.processes {
            let lower = p.name.to_ascii_lowercase();
            grouped
                .entry(lower)
                .and_modify(|e| {
                    e.1 += p.dedicated_bytes;
                    e.2 += 1;
                })
                .or_insert_with(|| (p.clone(), p.dedicated_bytes, 1));
        }

        for (lower, (mut lead, total, count)) in grouped {
            lead.dedicated_bytes = total;
            let key = if count == 1 {
                format!("pid:{}", lead.pid)
            } else {
                format!("grp:{lower}")
            };
            self.rows.push(DisplayRow {
                key,
                process: lead,
                grouped_count: count,
            });
        }
        self.rows.sort_by(|a, b| {
            b.process
                .dedicated_bytes
                .cmp(&a.process.dedicated_bytes)
                .then_with(|| {
                    a.process
                        .name
                        .to_ascii_lowercase()
                        .cmp(&b.process.name.to_ascii_lowercase())
                })
        });
    }

    fn content_height(&self) -> i32 {
        let mut h = 8;
        for row in &self.rows {
            h += ROW_H;
            if self.confirm_key.as_deref() == Some(row.key.as_str()) {
                h += CONFIRM_EXTRA_H;
            }
        }
        h
    }

    fn max_scroll(&self) -> i32 {
        (self.content_height() - (LIST_BOTTOM - LIST_TOP)).max(0)
    }

    fn clamp_scroll(&mut self) {
        self.scroll_y = self.scroll_y.clamp(0, self.max_scroll());
    }

    fn pin_rect(&self) -> RECT {
        if self.pinned {
            RECT::new(292, 12, 346, 36)
        } else {
            RECT::new(306, 12, 346, 36)
        }
    }
    fn close_rect(&self) -> RECT {
        RECT::new(350, 11, 376, 37)
    }
    fn refresh_rect(&self) -> RECT {
        RECT::new(68, 505, 174, 537)
    }
    fn settings_rect(&self) -> RECT {
        RECT::new(266, 503, 374, 539)
    }

    fn scrollbar_thumb_rect(&self) -> Option<RECT> {
        let max_s = self.max_scroll();
        if max_s <= 0 {
            return None;
        }
        let view_h = LIST_BOTTOM - LIST_TOP;
        let content_h = self.content_height().max(1);
        let thumb_h = ((view_h as f64 * view_h as f64) / content_h as f64)
            .round()
            .clamp(28.0, view_h as f64) as i32;
        let travel = (view_h - thumb_h).max(1);
        let top = LIST_TOP + ((travel as f64 * self.scroll_y as f64) / max_s as f64).round() as i32;
        Some(RECT::new(
            FLYOUT_W - 12,
            top + 2,
            FLYOUT_W - 5,
            top + thumb_h - 2,
        ))
    }

    fn row_rects(&self) -> Vec<RowRectEntry> {
        let mut out = Vec::new();
        let has_scroll = self.max_scroll() > 0;
        let row_right = if has_scroll {
            FLYOUT_W - 18
        } else {
            FLYOUT_W - 10
        };
        let mut y = LIST_TOP + 4 - self.scroll_y;
        for (i, row) in self.rows.iter().enumerate() {
            let confirming = self.confirm_key.as_deref() == Some(row.key.as_str());
            let h = ROW_H + if confirming { CONFIRM_EXTRA_H } else { 0 };
            let r = RECT::new(10, y, row_right, y + h);
            let end_btn = if !confirming && row.grouped_count <= 1 {
                Some(RECT::new(row_right - 34, y + 9, row_right - 6, y + 37))
            } else {
                None
            };
            let confirm_btns = if confirming {
                let cy = y + ROW_H + 38;
                let half = (r.width() - 32) / 2;
                let cancel = RECT::new(r.left + 12, cy, r.left + 12 + half, cy + 36);
                let confirm = RECT::new(cancel.right + 8, cy, r.right - 12, cy + 36);
                Some((cancel, confirm))
            } else {
                None
            };
            if r.bottom > LIST_TOP && r.top < LIST_BOTTOM {
                out.push((i, r, end_btn, confirm_btns));
            }
            y += h;
        }
        out
    }

    fn hit_test(&self, x: i32, y: i32) -> HoverTarget {
        if self.pin_rect().contains(x, y) {
            return HoverTarget::Pin;
        }
        if self.close_rect().contains(x, y) {
            return HoverTarget::Close;
        }
        if self.refresh_rect().contains(x, y) {
            return HoverTarget::Refresh;
        }
        if self.settings_rect().contains(x, y) {
            return HoverTarget::Settings;
        }
        if let Some(thumb) = self.scrollbar_thumb_rect()
            && RECT::new(FLYOUT_W - 16, LIST_TOP, FLYOUT_W, LIST_BOTTOM).contains(x, y)
            && thumb.contains(x, y)
        {
            return HoverTarget::Scrollbar;
        }
        if (LIST_TOP..LIST_BOTTOM).contains(&y) {
            for (idx, row_r, end_r, conf_r) in self.row_rects() {
                if let Some((cancel_r, confirm_r)) = conf_r {
                    if cancel_r.contains(x, y) {
                        return HoverTarget::ConfirmCancel;
                    }
                    if confirm_r.contains(x, y) {
                        return HoverTarget::ConfirmEnd;
                    }
                }
                if let Some(er) = end_r
                    && er.contains(x, y)
                {
                    return HoverTarget::RowEnd(idx);
                }
                if row_r.contains(x, y) {
                    return HoverTarget::Row(idx);
                }
            }
        }
        HoverTarget::None
    }

    fn paint(&self, hdc: HDC) {
        unsafe {
            let mem_dc = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, FLYOUT_W, FLYOUT_H);
            let old_bmp = SelectObject(mem_dc, bmp);

            let full = RECT::new(0, 0, FLYOUT_W, FLYOUT_H);
            FillRect(mem_dc, &full, self.gdi.br_bg);
            SetBkMode(mem_dc, TRANSPARENT);

            // Header
            draw_gpu_chip(mem_dc, 18, 14, 24, self.gdi.pen_green);
            draw_text(
                mem_dc,
                "GPU Memory",
                RECT::new(52, 12, 285, 34),
                self.gdi.font_title,
                TEXT,
                DT_LEFT | DT_VCENTER,
            );
            draw_text(
                mem_dc,
                &self.snapshot.adapter_name,
                RECT::new(53, 35, 290, 52),
                self.gdi.font_small,
                MUTED,
                DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
            );

            let pin_r = self.pin_rect();
            if self.hover == HoverTarget::Pin {
                fill_round_rect(mem_dc, pin_r, 6, self.gdi.br_surface_hover, 0);
            }
            draw_text(
                mem_dc,
                if self.pinned { "Pinned" } else { "Pin" },
                pin_r,
                self.gdi.font_small,
                if self.pinned { BLUE } else { MUTED },
                DT_CENTER | DT_VCENTER,
            );

            let close_r = self.close_rect();
            if self.hover == HoverTarget::Close {
                fill_round_rect(mem_dc, close_r, 6, self.gdi.br_surface_hover, 0);
            }
            draw_text(
                mem_dc,
                "×",
                close_r,
                self.gdi.font_close,
                MUTED,
                DT_CENTER | DT_VCENTER,
            );

            // Usage block
            let (usage_text, fraction) = if self.snapshot.total_bytes > 0 {
                (
                    format!(
                        "{:.1} / {:.1} GB",
                        to_gb(self.snapshot.used_bytes),
                        to_gb(self.snapshot.total_bytes)
                    ),
                    (self.snapshot.used_bytes as f64 / self.snapshot.total_bytes as f64)
                        .clamp(0.0, 1.0),
                )
            } else {
                (
                    format!("{:.1} GB in use", to_gb(self.snapshot.used_bytes)),
                    0.0,
                )
            };
            draw_text(
                mem_dc,
                &usage_text,
                RECT::new(17, 60, 373, 98),
                self.gdi.font_value,
                TEXT,
                DT_LEFT | DT_VCENTER,
            );

            // Progress bar
            let track_r = RECT::new(18, 108, 372, 118);
            fill_round_rect(mem_dc, track_r, 8, self.gdi.br_track, 0);
            let fill_w = ((track_r.width() as f64) * fraction).round() as i32;
            if fill_w > 0 {
                let fill_br = if fraction >= 0.90 {
                    self.gdi.br_red
                } else if fraction >= 0.75 {
                    self.gdi.br_amber
                } else {
                    self.gdi.br_blue
                };
                fill_round_rect(
                    mem_dc,
                    RECT::new(
                        track_r.left,
                        track_r.top,
                        track_r.left + fill_w.max(6),
                        track_r.bottom,
                    ),
                    8,
                    fill_br,
                    0,
                );
            }

            let updated_text = self
                .snapshot
                .status_message
                .clone()
                .unwrap_or_else(|| format!("Updated {}", self.snapshot.sampled_at_hms));
            draw_text(
                mem_dc,
                &updated_text,
                RECT::new(17, 126, 210, 144),
                self.gdi.font_small,
                MUTED,
                DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
            );

            let metrics_text = build_metrics_text(&self.snapshot, self.settings.show_temperature);
            if !metrics_text.is_empty() {
                draw_text(
                    mem_dc,
                    &metrics_text,
                    RECT::new(210, 126, 373, 144),
                    self.gdi.font_small,
                    MUTED,
                    DT_RIGHT | DT_VCENTER,
                );
            }

            let power_text = match (self.power.instant_watts, self.power.average_watts) {
                (Some(inst), Some(avg)) => {
                    format!("GPU power: {:.0} W now · {:.0} W avg (30s)", inst, avg)
                }
                _ => "GPU power: unavailable".to_string(),
            };
            draw_text(
                mem_dc,
                &power_text,
                RECT::new(17, 149, 373, 168),
                self.gdi.font_small,
                MUTED,
                DT_LEFT | DT_VCENTER,
            );

            // List header
            draw_text(
                mem_dc,
                "Process",
                RECT::new(17, 186, 220, 206),
                self.gdi.font_small,
                MUTED,
                DT_LEFT | DT_VCENTER,
            );
            draw_text(
                mem_dc,
                "GPU MEMORY",
                RECT::new(240, 186, 373, 206),
                self.gdi.font_small,
                MUTED,
                DT_RIGHT | DT_VCENTER,
            );
            draw_hline(mem_dc, 16, FLYOUT_W - 16, LIST_TOP - 1, self.gdi.pen_border);

            // Process rows
            if self.rows.is_empty() {
                draw_text(
                    mem_dc,
                    "No GPU processes found",
                    RECT::new(16, LIST_TOP, FLYOUT_W - 16, LIST_BOTTOM),
                    self.gdi.font_body,
                    MUTED,
                    DT_CENTER | DT_VCENTER,
                );
            } else {
                for (idx, row_r, end_r, conf_r) in self.row_rects() {
                    let row = &self.rows[idx];
                    let row_hovered = matches!(self.hover, HoverTarget::Row(i) | HoverTarget::RowEnd(i) if i == idx);
                    let top_r = RECT::new(row_r.left, row_r.top, row_r.right, row_r.top + ROW_H);
                    if row_hovered {
                        fill_round_rect(mem_dc, top_r, 6, self.gdi.br_surface, 0);
                    }

                    // Initial badge
                    let badge_color = hash_color(&row.process.name);
                    let badge_br = CreateSolidBrush(badge_color);
                    let badge_r = RECT::new(
                        row_r.left + 8,
                        row_r.top + 12,
                        row_r.left + 30,
                        row_r.top + 34,
                    );
                    fill_round_rect(mem_dc, badge_r, 6, badge_br, 0);
                    DeleteObject(badge_br);
                    let initial = row
                        .process
                        .name
                        .chars()
                        .next()
                        .map(|c| c.to_ascii_uppercase().to_string())
                        .unwrap_or_else(|| "?".to_string());
                    draw_text(
                        mem_dc,
                        &initial,
                        badge_r,
                        self.gdi.font_glyph,
                        rgb(255, 255, 255),
                        DT_CENTER | DT_VCENTER,
                    );

                    let name_text = if row.grouped_count > 1 {
                        format!("{} ({})", row.process.name, row.grouped_count)
                    } else {
                        row.process.name.clone()
                    };
                    let sub_text = if row.grouped_count > 1 {
                        format!("{} processes", row.grouped_count)
                    } else if row_hovered {
                        row.process
                            .executable_path
                            .as_deref()
                            .map(|p| p.to_string())
                            .unwrap_or_else(|| format!("PID {}", row.process.pid))
                    } else {
                        format!("PID {}", row.process.pid)
                    };

                    let mem_right = row_r.right - 40;
                    let name_right = mem_right - 74;
                    draw_text(
                        mem_dc,
                        &name_text,
                        RECT::new(row_r.left + 40, row_r.top + 5, name_right, row_r.top + 24),
                        self.gdi.font_body,
                        TEXT,
                        DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
                    );
                    draw_text(
                        mem_dc,
                        &sub_text,
                        RECT::new(row_r.left + 40, row_r.top + 24, name_right, row_r.top + 41),
                        self.gdi.font_small,
                        MUTED,
                        DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
                    );

                    let mem_text = format_memory(row.process.dedicated_bytes);
                    draw_text(
                        mem_dc,
                        &mem_text,
                        RECT::new(name_right + 4, row_r.top + 8, mem_right, row_r.top + 36),
                        self.gdi.font_body,
                        TEXT,
                        DT_RIGHT | DT_VCENTER,
                    );

                    if let Some(er) = end_r {
                        let br = if self.hover == HoverTarget::RowEnd(idx) {
                            self.gdi.br_surface_hover
                        } else {
                            self.gdi.br_surface
                        };
                        fill_round_rect(mem_dc, er, 6, br, 0);
                        draw_text(
                            mem_dc,
                            "×",
                            er,
                            self.gdi.font_close,
                            MUTED,
                            DT_CENTER | DT_VCENTER,
                        );
                    }

                    if let Some((cancel_r, confirm_r)) = conf_r {
                        let card_r = RECT::new(
                            row_r.left + 4,
                            row_r.top + ROW_H + 2,
                            row_r.right - 4,
                            row_r.bottom - 4,
                        );
                        fill_round_rect(
                            mem_dc,
                            card_r,
                            8,
                            self.gdi.br_surface,
                            self.gdi.pen_border,
                        );
                        let prompt = if self.confirm_entire_tree {
                            format!(
                                "End {} (PID {}) and child processes?",
                                row.process.name, row.process.pid
                            )
                        } else {
                            format!("End {} (PID {})?", row.process.name, row.process.pid)
                        };
                        draw_text(
                            mem_dc,
                            &prompt,
                            RECT::new(
                                card_r.left + 10,
                                card_r.top + 8,
                                card_r.right - 10,
                                card_r.top + 28,
                            ),
                            self.gdi.font_small,
                            TEXT,
                            DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS,
                        );

                        let cancel_br = if self.hover == HoverTarget::ConfirmCancel {
                            self.gdi.br_surface_hover
                        } else {
                            self.gdi.br_bg
                        };
                        fill_round_rect(mem_dc, cancel_r, 6, cancel_br, self.gdi.pen_border);
                        draw_text(
                            mem_dc,
                            "Cancel",
                            cancel_r,
                            self.gdi.font_body,
                            TEXT,
                            DT_CENTER | DT_VCENTER,
                        );

                        fill_round_rect(mem_dc, confirm_r, 6, self.gdi.br_red, 0);
                        let confirm_lbl = if self.confirm_entire_tree {
                            "End tree"
                        } else {
                            "End process"
                        };
                        draw_text(
                            mem_dc,
                            confirm_lbl,
                            confirm_r,
                            self.gdi.font_body,
                            TEXT,
                            DT_CENTER | DT_VCENTER,
                        );
                    }
                }

                // Mask any row overhang above LIST_TOP or below LIST_BOTTOM
                FillRect(
                    mem_dc,
                    &RECT::new(0, LIST_BOTTOM, FLYOUT_W, FLYOUT_H),
                    self.gdi.br_bg,
                );

                // Scrollbar
                if let Some(thumb) = self.scrollbar_thumb_rect() {
                    let br = if self.dragging_scroll || self.hover == HoverTarget::Scrollbar {
                        self.gdi.br_scroll_hover
                    } else {
                        self.gdi.br_scroll
                    };
                    fill_round_rect(mem_dc, thumb, 6, br, 0);
                }
            }

            // Footer
            draw_hline(mem_dc, 15, FLYOUT_W - 15, LIST_BOTTOM, self.gdi.pen_border);
            draw_text(
                mem_dc,
                "Refresh",
                RECT::new(17, 505, 64, 537),
                self.gdi.font_small,
                MUTED,
                DT_LEFT | DT_VCENTER,
            );

            let ref_r = self.refresh_rect();
            let ref_br = if self.hover == HoverTarget::Refresh {
                self.gdi.br_surface_hover
            } else {
                self.gdi.br_surface
            };
            let ref_pen = if self.hover == HoverTarget::Refresh {
                self.gdi.pen_border_hover
            } else {
                self.gdi.pen_border
            };
            fill_round_rect(mem_dc, ref_r, 8, ref_br, ref_pen);
            let interval_lbl = if self.settings.refresh_interval_seconds == 1 {
                "1 second".to_string()
            } else {
                format!("{} seconds", self.settings.refresh_interval_seconds)
            };
            draw_text(
                mem_dc,
                &interval_lbl,
                RECT::new(ref_r.left + 10, ref_r.top, ref_r.right - 22, ref_r.bottom),
                self.gdi.font_small,
                TEXT,
                DT_LEFT | DT_VCENTER,
            );
            draw_text(
                mem_dc,
                "▾",
                RECT::new(ref_r.right - 22, ref_r.top, ref_r.right - 6, ref_r.bottom),
                self.gdi.font_small,
                MUTED,
                DT_CENTER | DT_VCENTER,
            );

            let set_r = self.settings_rect();
            if self.hover == HoverTarget::Settings {
                fill_round_rect(mem_dc, set_r, 8, self.gdi.br_surface_hover, 0);
            }
            draw_text(
                mem_dc,
                "⚙  Settings",
                set_r,
                self.gdi.font_body,
                MUTED,
                DT_CENTER | DT_VCENTER,
            );

            // Subtle outer border
            let old_pen = SelectObject(mem_dc, self.gdi.pen_border);
            let old_br = SelectObject(mem_dc, GetStockObject(5)); // NULL_BRUSH
            RoundRect(mem_dc, 0, 0, FLYOUT_W, FLYOUT_H, 24, 24);
            SelectObject(mem_dc, old_br);
            SelectObject(mem_dc, old_pen);

            BitBlt(hdc, 0, 0, FLYOUT_W, FLYOUT_H, mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bmp);
            DeleteObject(bmp);
            DeleteDC(mem_dc);
        }
    }

    fn show_refresh_menu(&mut self) {
        self.menu_open = true;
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
                    | if sec == self.settings.refresh_interval_seconds {
                        MF_CHECKED
                    } else {
                        0
                    };
                AppendMenuW(menu, flags, sec as usize, wide.as_ptr());
            }
            let mut wr = RECT::default();
            GetWindowRect(self.hwnd, &mut wr);
            let rr = self.refresh_rect();
            let cmd = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
                wr.left + rr.left,
                wr.top + rr.top,
                0,
                self.hwnd,
                std::ptr::null(),
            );
            DestroyMenu(menu);
            self.menu_open = false;
            if cmd > 0 {
                PostMessageW(self.owner_hwnd, WM_FLYOUT_REFRESH_INTERVAL, cmd as usize, 0);
            }
        }
    }

    fn show_row_context_menu(&mut self, row_idx: usize) {
        let Some(row) = self.rows.get(row_idx).cloned() else {
            return;
        };
        if row.grouped_count > 1 {
            return;
        }
        self.menu_open = true;
        const CMD_OPEN_LOC: i32 = 1;
        const CMD_COPY_PID: i32 = 2;
        const CMD_COPY_PATH: i32 = 3;
        const CMD_END: i32 = 4;
        const CMD_END_TREE: i32 = 5;

        let has_path = row
            .process
            .executable_path
            .as_deref()
            .is_some_and(|p| std::path::Path::new(p).exists());
        unsafe {
            let menu = CreatePopupMenu();
            let s1 = to_wide("Open file location");
            let s2 = to_wide(&format!("Copy PID ({})", row.process.pid));
            let s3 = to_wide("Copy executable path");
            let s4 = to_wide("End process");
            let s5 = to_wide("End process tree");
            AppendMenuW(
                menu,
                MF_STRING | if has_path { 0 } else { MF_GRAYED },
                CMD_OPEN_LOC as usize,
                s1.as_ptr(),
            );
            AppendMenuW(menu, MF_STRING, CMD_COPY_PID as usize, s2.as_ptr());
            AppendMenuW(
                menu,
                MF_STRING
                    | if row.process.executable_path.is_some() {
                        0
                    } else {
                        MF_GRAYED
                    },
                CMD_COPY_PATH as usize,
                s3.as_ptr(),
            );
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(menu, MF_STRING, CMD_END as usize, s4.as_ptr());
            AppendMenuW(menu, MF_STRING, CMD_END_TREE as usize, s5.as_ptr());

            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            let cmd = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                std::ptr::null(),
            );
            DestroyMenu(menu);
            self.menu_open = false;

            match cmd {
                CMD_OPEN_LOC => {
                    if let Some(ref path) = row.process.executable_path {
                        let op = to_wide("open");
                        let file = to_wide("explorer.exe");
                        let args = to_wide(&format!("/select,\"{path}\""));
                        let res = ShellExecuteW(
                            0,
                            op.as_ptr(),
                            file.as_ptr(),
                            args.as_ptr(),
                            std::ptr::null(),
                            SW_SHOWNORMAL,
                        );
                        if res <= 32 {
                            log_error(&format!("ShellExecuteW failed opening {path}"));
                        }
                    }
                }
                CMD_COPY_PID => set_clipboard_text(&row.process.pid.to_string()),
                CMD_COPY_PATH => {
                    if let Some(ref path) = row.process.executable_path {
                        set_clipboard_text(path);
                    }
                }
                CMD_END => {
                    self.confirm_key = Some(row.key);
                    self.confirm_entire_tree = false;
                    self.invalidate();
                }
                CMD_END_TREE => {
                    self.confirm_key = Some(row.key);
                    self.confirm_entire_tree = true;
                    self.invalidate();
                }
                _ => {}
            }
        }
    }
}

unsafe extern "system" fn flyout_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, -21) } as *mut FlyoutState;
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
        WM_ACTIVATE => {
            if (wparam & 0xFFFF) == WA_INACTIVE && !state.pinned && !state.menu_open {
                state.hide();
            }
            0
        }
        WM_KEYDOWN => {
            if wparam == VK_ESCAPE {
                state.hide();
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) as u16) as i16;
            let step = 46;
            if delta > 0 {
                state.scroll_y -= step;
            } else {
                state.scroll_y += step;
            }
            state.clamp_scroll();
            state.invalidate();
            0
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            if !state.tracking_mouse {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe { TrackMouseEvent(&mut tme) };
                state.tracking_mouse = true;
            }

            if state.dragging_scroll {
                let view_h = LIST_BOTTOM - LIST_TOP;
                let thumb_h = state.scrollbar_thumb_rect().map_or(28, |r| r.height());
                let travel = (view_h - thumb_h).max(1);
                let rel = (y - LIST_TOP - state.drag_scroll_offset).clamp(0, travel);
                state.scroll_y =
                    ((state.max_scroll() as f64 * rel as f64) / travel as f64).round() as i32;
                state.clamp_scroll();
                state.invalidate();
                return 0;
            }

            let next = state.hit_test(x, y);
            if next != state.hover {
                state.hover = next;
                state.invalidate();
            }
            0
        }
        WM_MOUSELEAVE => {
            state.tracking_mouse = false;
            if state.hover != HoverTarget::None {
                state.hover = HoverTarget::None;
                state.invalidate();
            }
            0
        }
        WM_SETCURSOR => {
            if (lparam & 0xFFFF) == HTCLIENT {
                let clickable = !matches!(state.hover, HoverTarget::None | HoverTarget::Row(_));
                let cur = unsafe { LoadCursorW(0, if clickable { IDC_HAND } else { IDC_ARROW }) };
                unsafe { SetCursor(cur) };
                return 1;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            match state.hit_test(x, y) {
                HoverTarget::Pin => {
                    state.pinned = !state.pinned;
                    state.invalidate();
                }
                HoverTarget::Close => state.hide(),
                HoverTarget::Refresh => state.show_refresh_menu(),
                HoverTarget::Settings => {
                    state.hide();
                    unsafe { PostMessageW(state.owner_hwnd, WM_FLYOUT_OPEN_SETTINGS, 0, 0) };
                }
                HoverTarget::Scrollbar => {
                    if let Some(thumb) = state.scrollbar_thumb_rect() {
                        state.dragging_scroll = true;
                        state.drag_scroll_offset = y - thumb.top;
                        unsafe { SetCapture(hwnd) };
                    }
                }
                HoverTarget::RowEnd(idx) => {
                    if let Some(row) = state.rows.get(idx) {
                        state.confirm_key = Some(row.key.clone());
                        state.confirm_entire_tree = false;
                        state.invalidate();
                    }
                }
                HoverTarget::ConfirmCancel => {
                    state.confirm_key = None;
                    state.invalidate();
                }
                HoverTarget::ConfirmEnd => {
                    if let Some(ref key) = state.confirm_key.clone()
                        && let Some(row) = state.rows.iter().find(|r| &r.key == key)
                    {
                        state.pending_terminate = Some(TerminateRequest {
                            pid: row.process.pid,
                            name: row.process.name.clone(),
                            start_time: row.process.start_time_filetime,
                            entire_tree: state.confirm_entire_tree,
                        });
                        state.confirm_key = None;
                        state.invalidate();
                        unsafe { PostMessageW(state.owner_hwnd, WM_FLYOUT_TERMINATE, 0, 0) };
                    }
                }
                _ => {}
            }
            0
        }
        WM_LBUTTONUP => {
            if state.dragging_scroll {
                state.dragging_scroll = false;
                unsafe { ReleaseCapture() };
                state.invalidate();
            }
            0
        }
        WM_RBUTTONUP => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            if let HoverTarget::Row(idx) | HoverTarget::RowEnd(idx) = state.hit_test(x, y) {
                state.show_row_context_menu(idx);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn build_metrics_text(snapshot: &GpuSnapshot, show_temperature: bool) -> String {
    match (
        snapshot.gpu_utilization_pct,
        show_temperature.then_some(snapshot.temperature_c).flatten(),
    ) {
        (Some(u), Some(t)) => format!("GPU {u}% · {t}°C"),
        (Some(u), None) => format!("GPU {u}%"),
        (None, Some(t)) => format!("{t}°C"),
        (None, None) => String::new(),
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

unsafe fn draw_hline(hdc: HDC, x1: i32, x2: i32, y: i32, pen: HPEN) {
    unsafe {
        let old = SelectObject(hdc, pen);
        MoveToEx(hdc, x1, y, std::ptr::null_mut());
        LineTo(hdc, x2, y);
        SelectObject(hdc, old);
    }
}

unsafe fn draw_gpu_chip(hdc: HDC, x: i32, y: i32, size: i32, pen: HPEN) {
    unsafe {
        let old_pen = SelectObject(hdc, pen);
        let old_br = SelectObject(hdc, GetStockObject(5)); // NULL_BRUSH
        Rectangle(hdc, x + 5, y + 5, x + size - 5, y + size - 5);
        Rectangle(hdc, x + 9, y + 9, x + size - 9, y + size - 9);
        for i in 0..3 {
            let o = 7 + i * 5;
            MoveToEx(hdc, x + o, y + 1, std::ptr::null_mut());
            LineTo(hdc, x + o, y + 5);
            MoveToEx(hdc, x + o, y + size - 5, std::ptr::null_mut());
            LineTo(hdc, x + o, y + size - 1);
            MoveToEx(hdc, x + 1, y + o, std::ptr::null_mut());
            LineTo(hdc, x + 5, y + o);
            MoveToEx(hdc, x + size - 5, y + o, std::ptr::null_mut());
            LineTo(hdc, x + size - 1, y + o);
        }
        SelectObject(hdc, old_br);
        SelectObject(hdc, old_pen);
    }
}

fn hash_color(name: &str) -> COLORREF {
    let mut h: u32 = 2166136261;
    for b in name.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    let hue = (h % 360) as f64;
    let s = 0.58;
    let v = 0.88;
    let sector = hue / 60.0;
    let c = v * s;
    let x = c * (1.0 - ((sector % 2.0) - 1.0).abs());
    let (r, g, b) = if sector < 1.0 {
        (c, x, 0.0)
    } else if sector < 2.0 {
        (x, c, 0.0)
    } else if sector < 3.0 {
        (0.0, c, x)
    } else if sector < 4.0 {
        (0.0, x, c)
    } else if sector < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let m = v - c;
    rgb(
        ((r + m) * 255.0) as u8,
        ((g + m) * 255.0) as u8,
        ((b + m) * 255.0) as u8,
    )
}
