# ADR 0004 — Rewrite tray app in zero-dependency Rust Win32

**Status** Accepted (supersedes [ADR 0001](0001-use-a-native-winforms-tray-app.md))

## Context

The v1.0.0 .NET 10 Windows Forms tray app required either bundling the .NET Desktop Runtime (~60+ MB self-contained output) or requiring a pre-installed .NET 10 Desktop Runtime on the target PC, and incurred managed GC/WinForms startup overhead for a resident utility that runs at sign-in.

## Decision

Rewrite the tray application in native Rust (`edition = "2024"`) under `rust/` with zero third-party crates, calling Win32, GDI, PDH, DWM, and Shell APIs directly via minimal `extern "system"` FFI bindings (`rust/src/win32.rs`). Compile release binaries with `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, and `strip = true`.

Keep the original .NET 10 WinForms source (`src/GpuMemoryMonitor/`) and `Portable` / `FrameworkDependent` publish profiles available in `scripts/install.ps1` and `scripts/dev.ps1` until Rust feature parity (including Per-Monitor DPI scaling, tracked in `BL-001`) is complete.

## Consequences

- Produces a standalone ~250 KB `GpuMemoryMonitor.exe` with zero runtime prerequisites, instant startup, minimal resident memory footprint, and zero external RustSec supply-chain dependencies.
- All UI rendering (`flyout.rs`, `settings_ui.rs`, `tray_icon.rs`) uses custom double-buffered GDI painting, so layout changes require careful coordinate updates and Per-Monitor DPI scaling remains a tracked follow-up (`BL-001`).
- CI enforces `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and `rustsec/audit-check` on every pull request.
