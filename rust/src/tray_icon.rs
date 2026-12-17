use std::collections::HashMap;
use std::ffi::c_void;

use crate::win32::*;

pub struct TrayIconCache {
    icons: HashMap<i32, HICON>,
}

impl TrayIconCache {
    pub fn new() -> Self {
        Self {
            icons: HashMap::with_capacity(24),
        }
    }

    pub fn get_or_create(&mut self, usage_fraction: Option<f64>) -> HICON {
        let bucket = match usage_fraction {
            Some(f) => (f.clamp(0.0, 1.0) * 20.0).round() as i32,
            None => -1,
        };
        if let Some(&icon) = self.icons.get(&bucket) {
            return icon;
        }
        let fraction = if bucket < 0 {
            None
        } else {
            Some(bucket as f64 / 20.0)
        };
        let icon = render_tray_icon(fraction);
        self.icons.insert(bucket, icon);
        icon
    }
}

impl Drop for TrayIconCache {
    fn drop(&mut self) {
        for &icon in self.icons.values() {
            if icon != 0 {
                unsafe { DestroyIcon(icon) };
            }
        }
        self.icons.clear();
    }
}

fn accent_bgra(fraction: Option<f64>) -> u32 {
    match fraction {
        Some(f) if f >= 0.90 => 0xFF_C1_34_38, // Red (ARGB -> 0xAARRGGBB)
        Some(f) if f >= 0.75 => 0xFF_F5_B3_35, // Amber
        _ => 0xFF_4D_D9_5B,                    // Green
    }
}

fn render_tray_icon(usage_fraction: Option<f64>) -> HICON {
    const W: i32 = 32;
    const H: i32 = 32;
    let mut pixels = [0u32; (W * H) as usize];
    let color = accent_bgra(usage_fraction);

    let mut set_px = |x: i32, y: i32, c: u32| {
        if (0..W).contains(&x) && (0..H).contains(&y) {
            pixels[(y * W + x) as usize] = c;
        }
    };

    let mut fill_rect = |x0: i32, y0: i32, x1: i32, y1: i32, c: u32| {
        for y in y0..y1 {
            for x in x0..x1 {
                set_px(x, y, c);
            }
        }
    };

    // Outer chip border (3px thick around 6..26)
    fill_rect(6, 6, 26, 9, color);
    fill_rect(6, 23, 26, 26, color);
    fill_rect(6, 6, 9, 26, color);
    fill_rect(23, 6, 26, 26, color);

    // 3 pins on each side
    for idx in 0..3 {
        let o = 9 + idx * 6;
        fill_rect(o, 1, o + 3, 6, color);
        fill_rect(o, 26, o + 3, 31, color);
        fill_rect(1, o, 6, o + 3, color);
        fill_rect(26, o, 31, o + 3, color);
    }

    match usage_fraction {
        Some(f) => {
            // Subtle dark interior + live vertical VRAM fill
            fill_rect(9, 9, 23, 23, 0xCC_19_1C_20);
            let inner_h = 12;
            let fill_h = ((inner_h as f64) * f).round() as i32;
            let fill_h = if f > 0.01 {
                fill_h.clamp(2, inner_h)
            } else {
                0
            };
            if fill_h > 0 {
                fill_rect(10, 10 + (inner_h - fill_h), 22, 22, color);
            }
        }
        None => {
            // Static inner square when unknown
            fill_rect(12, 12, 20, 14, color);
            fill_rect(12, 18, 20, 20, color);
            fill_rect(12, 12, 14, 20, color);
            fill_rect(18, 12, 20, 20, color);
        }
    }

    unsafe {
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: W,
                biHeight: -H, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [0],
        };

        let mut bits_ptr: *mut c_void = std::ptr::null_mut();
        let color_bmp = CreateDIBSection(0, &bmi, DIB_RGB_COLORS, &mut bits_ptr, 0, 0);
        if color_bmp == 0 || bits_ptr.is_null() {
            return 0;
        }
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits_ptr as *mut u32, pixels.len());

        let mask_bmp = CreateBitmap(W, H, 1, 1, std::ptr::null());
        let info = ICONINFO {
            fIcon: TRUE,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };
        let icon = CreateIconIndirect(&info);
        DeleteObject(color_bmp);
        if mask_bmp != 0 {
            DeleteObject(mask_bmp);
        }
        icon
    }
}
