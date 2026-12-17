"""Capture clean screenshots of GPU Memory Monitor's flyout and settings windows."""

from __future__ import annotations

import ctypes
import subprocess
import time
from ctypes import wintypes
from pathlib import Path

from PIL import Image, ImageDraw

REPO_ROOT = Path(__file__).resolve().parent.parent
EXE_PATH = REPO_ROOT / "rust" / "target" / "release" / "GpuMemoryMonitor.exe"
OUT_DIR = REPO_ROOT / "docs" / "screenshots"

WM_CLOSE = 0x0010
PW_RENDERFULLCONTENT = 0x00000002
DWMWA_EXTENDED_FRAME_BOUNDS = 9
DIB_RGB_COLORS = 0
BI_RGB = 0


class BITMAPINFOHEADER(ctypes.Structure):
    _fields_ = [
        ("biSize", wintypes.DWORD),
        ("biWidth", wintypes.LONG),
        ("biHeight", wintypes.LONG),
        ("biPlanes", wintypes.WORD),
        ("biBitCount", wintypes.WORD),
        ("biCompression", wintypes.DWORD),
        ("biSizeImage", wintypes.DWORD),
        ("biXPelsPerMeter", wintypes.LONG),
        ("biYPelsPerMeter", wintypes.LONG),
        ("biClrUsed", wintypes.DWORD),
        ("biClrImportant", wintypes.DWORD),
    ]


class BITMAPINFO(ctypes.Structure):
    _fields_ = [
        ("bmiHeader", BITMAPINFOHEADER),
        ("bmiColors", wintypes.DWORD * 3),
    ]


user32 = ctypes.windll.user32
gdi32 = ctypes.windll.gdi32
dwmapi = ctypes.windll.dwmapi

try:
    user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
except Exception:
    pass


def find_hwnd_for_pid(pid: int, class_name: str, timeout_s: float = 10.0) -> int:
    deadline = time.monotonic() + timeout_s
    found: list[int] = []
    enum_proc_t = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

    def callback(hwnd: int, _lp: int) -> bool:
        if not user32.IsWindowVisible(hwnd):
            return True
        proc_id = wintypes.DWORD(0)
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(proc_id))
        if proc_id.value != pid:
            return True
        cls = ctypes.create_unicode_buffer(128)
        user32.GetClassNameW(hwnd, cls, 128)
        if cls.value == class_name:
            found.append(hwnd)
            return False
        return True

    cb = enum_proc_t(callback)
    while time.monotonic() < deadline:
        found.clear()
        user32.EnumWindows(cb, 0)
        if found:
            return found[0]
        time.sleep(0.05)
    raise RuntimeError(f"Timed out waiting for {class_name} (pid={pid})")


def apply_rounded_alpha(img: Image.Image, radius: int) -> Image.Image:
    scale = 4
    w, h = img.size
    mask = Image.new("L", (w * scale, h * scale), 0)
    draw = ImageDraw.Draw(mask)
    draw.rounded_rectangle(
        (0, 0, w * scale - 1, h * scale - 1),
        radius=radius * scale,
        fill=255,
    )
    mask = mask.resize((w, h), Image.Resampling.LANCZOS)
    rgba = img.convert("RGBA")
    rgba.putalpha(mask)
    return rgba


def capture_window(hwnd: int, out_path: Path, *, round_radius: int | None = None) -> None:
    win_rc = wintypes.RECT()
    if not user32.GetWindowRect(hwnd, ctypes.byref(win_rc)):
        raise ctypes.WinError()

    w = win_rc.right - win_rc.left
    h = win_rc.bottom - win_rc.top
    if w <= 0 or h <= 0:
        raise RuntimeError(f"Invalid window dimensions: {w}x{h}")

    screen_dc = user32.GetDC(0)
    mem_dc = gdi32.CreateCompatibleDC(screen_dc)
    bmi = BITMAPINFO()
    bmi.bmiHeader.biSize = ctypes.sizeof(BITMAPINFOHEADER)
    bmi.bmiHeader.biWidth = w
    bmi.bmiHeader.biHeight = -h
    bmi.bmiHeader.biPlanes = 1
    bmi.bmiHeader.biBitCount = 32
    bmi.bmiHeader.biCompression = BI_RGB

    bits = ctypes.c_void_p()
    hbmp = gdi32.CreateDIBSection(
        mem_dc, ctypes.byref(bmi), DIB_RGB_COLORS, ctypes.byref(bits), None, 0
    )
    if not hbmp:
        gdi32.DeleteDC(mem_dc)
        user32.ReleaseDC(0, screen_dc)
        raise ctypes.WinError()

    old_bmp = gdi32.SelectObject(mem_dc, hbmp)
    try:
        ok = user32.PrintWindow(hwnd, mem_dc, PW_RENDERFULLCONTENT)
        if not ok:
            raise RuntimeError("PrintWindow failed")
        raw = ctypes.string_at(bits.value, w * h * 4)
    finally:
        gdi32.SelectObject(mem_dc, old_bmp)
        gdi32.DeleteObject(hbmp)
        gdi32.DeleteDC(mem_dc)
        user32.ReleaseDC(0, screen_dc)

    img = Image.frombuffer("RGBA", (w, h), raw, "raw", "BGRA", 0, 1).convert("RGB")

    ext_rc = wintypes.RECT()
    hr = dwmapi.DwmGetWindowAttribute(
        hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, ctypes.byref(ext_rc), ctypes.sizeof(ext_rc)
    )
    if hr == 0:
        left = max(0, ext_rc.left - win_rc.left)
        top = max(0, ext_rc.top - win_rc.top)
        right = min(w, ext_rc.right - win_rc.left)
        bottom = min(h, ext_rc.bottom - win_rc.top)
        if right > left and bottom > top:
            img = img.crop((left, top, right, bottom))

    if round_radius is not None:
        img = apply_rounded_alpha(img, round_radius)

    out_path.parent.mkdir(parents=True, exist_ok=True)
    img.save(out_path, format="PNG", optimize=True)


def run_shot(mode: str, class_name: str, out_name: str, *, round_radius: int | None = None) -> None:
    proc = subprocess.Popen([str(EXE_PATH), "--demo-shot", mode])
    try:
        hwnd = find_hwnd_for_pid(proc.pid, class_name)
        time.sleep(0.5)
        capture_window(hwnd, OUT_DIR / out_name, round_radius=round_radius)
        user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.terminate()
    finally:
        if proc.poll() is None:
            proc.terminate()
            proc.wait(timeout=5)


def main() -> None:
    if not EXE_PATH.exists():
        raise FileNotFoundError(
            f"Release binary not found at {EXE_PATH}. Run: cargo build --manifest-path rust/Cargo.toml --release --locked"
        )

    run_shot("flyout", "GpuMemoryMonitorFlyoutWnd", "flyout.png", round_radius=12)
    run_shot("settings", "GpuMemoryMonitorSettingsWnd", "settings.png")
    print("Captured docs/screenshots/flyout.png and docs/screenshots/settings.png")


if __name__ == "__main__":
    main()
