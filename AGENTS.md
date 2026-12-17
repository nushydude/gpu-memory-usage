# Repository Instructions

## Agent Message Board

Follow [`board.md`](board.md) for all Agent Message Board coordination on project `gpu-memory-usage` (including proactive milestone/PR/blocker updates to `owner`).

## Project Overview

GPU Memory Monitor is a Windows x64 system tray app for monitoring per-process GPU memory, VRAM utilization, temperature, and board power.

- **Primary implementation (v2.0.0):** Zero-dependency native Rust Win32/GDI app under `rust/` (`edition = "2024"`, binary `GpuMemoryMonitor.exe`).
- **Legacy implementation (v1.0.0):** .NET 10 Windows Forms app under `src/GpuMemoryMonitor/` (`GpuMemoryMonitor.slnx`), retained for `-Profile Portable` / `-Profile FrameworkDependent` fallback.

## Non-Negotiable Policy

- Do not kill, restart, or disturb the user's running installed instance (`C:\Apps\GpuMemoryMonitor\GpuMemoryMonitor.exe`) during development or automated tests. Use `--demo-shot <flyout|settings>` for isolated UI/screenshot verification.
- Never bump versions (`scripts/bump-version.mjs`), push directly to `main`, or trigger releases unless the user explicitly asks.
- Keep `rust/Cargo.toml` and `rust/Cargo.lock` versions synchronized (`node scripts/bump-version.mjs --check`).
- Use Conventional Commit subjects (`feat(scope): ...`, `fix(scope): ...`, `perf(scope): ...`, `refactor(scope): ...`, `docs(scope): ...`, `chore(scope): ...`) explaining **why** the change was made, because `scripts/generate-release-notes.mjs` builds GitHub release notes from commit subjects.

## Routing & Backlog

Run `powershell -NoProfile -File scripts/agent-context.ps1 -Area <area>` (or `-All`) for bounded entry points, canonical docs, tests, and verification commands.

| Area | Read next |
| --- | --- |
| Architecture & threading | [`docs/architecture.md`](docs/architecture.md) |
| Development & testing | [`docs/development.md`](docs/development.md) |
| Release & branch governance | [`docs/release.md`](docs/release.md) |
| Architecture decisions | [`docs/adr/README.md`](docs/adr/README.md) |
| Backlog / deferred work | [`BACKLOG.md`](BACKLOG.md), [`scripts/backlog.js`](scripts/backlog.js) |
| Area context index | [`docs/agent-context.json`](docs/agent-context.json), [`scripts/agent-context.ps1`](scripts/agent-context.ps1) |

Record new deferred improvements, audit findings, and follow-ups in [`BACKLOG.md`](BACKLOG.md) via `node scripts/backlog.js add` instead of creating standalone backlog docs. When implementing a `BL-###` item, follow the **Agent Execution Contract** in [`BACKLOG.md`](BACKLOG.md).

## Verification

```powershell
node scripts/bump-version.mjs --check
node scripts/backlog.js check
node --test tests/backlog.test.js tests/agent-context.test.js tests/release-scripts.test.js
pwsh -File tests/DeploymentSmoke.ps1
cargo fmt --manifest-path rust/Cargo.toml --all -- --check
cargo clippy --manifest-path rust/Cargo.toml --locked --all-targets -- -D warnings
cargo test --manifest-path rust/Cargo.toml --locked -- --test-threads=1
cargo build --manifest-path rust/Cargo.toml --release --locked
```
