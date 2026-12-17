# Project Backlog

Canonical, git-tracked backlog for deferred enhancements, performance work, bug fixes, tech debt, and cleanups. Record new backlog items here (or via `node scripts/backlog.js add`) instead of creating standalone backlog markdown files.

## Conventions

- **Priority:** `P0` (critical), `P1` (high), `P2` (medium), `P3` (low / structural)
- **Category:** `perf`, `ux`, `cleanup`, `bug`, `feature`, `arch`
- **Area:** matches `docs/agent-context.json` areas (`deploy`, `docs`, `dotnet-legacy`, `release`, `rust-app`, `rust-monitor`, `rust-ui`, `scripts`)
- **Effort:** `S` (< half day), `M` (1-2 days), `L` (multi-day; split before implementing)
- **Status:** `open`, `in-progress`, `blocked`, `done`, `wontfix`

```powershell
node scripts/backlog.js list --priority P1
node scripts/backlog.js add --title "..." --priority P2 --category ux --area rust-ui --effort S --ref "rust/src/flyout.rs"
node scripts/backlog.js status BL-001 done --note "Shipped in PR #..."
node scripts/backlog.js check
```

## Agent Execution Contract

Follow this lifecycle whenever asked to work one or more `BL-###` items:

1. **Select & scope:** Pick the requested `BL-###` ID (or the highest-priority `open` item via `node scripts/backlog.js list --priority P1`). Read the item's `Ref / Notes` and inspect the area's bounded context via `powershell -File scripts/agent-context.ps1 -Area <area>`.
2. **Claim before editing:** Mark the item in progress (`node scripts/backlog.js status BL-NNN in-progress`). Keep one item (or one tightly coupled small batch) per PR. Split `L`-effort items into smaller `S`/`M` items via `node scripts/backlog.js add` before coding.
3. **Hard guardrails:**
   - Do not terminate or disturb the user's running installed instance (`C:\Apps\GpuMemoryMonitor\GpuMemoryMonitor.exe`) during development or tests.
   - Never bump versions (`scripts/bump-version.mjs`), push directly to `main`, or trigger releases unless the user explicitly asks.
   - Keep `rust/Cargo.toml` and `rust/Cargo.lock` versions synchronized (`node scripts/bump-version.mjs --check`).
4. **Implement & verify:** Add or update focused unit/regression tests alongside the change. Run the area verification commands from `scripts/agent-context.ps1 -Area <area>` plus:
   - `cargo fmt --manifest-path rust/Cargo.toml --all -- --check`
   - `cargo clippy --manifest-path rust/Cargo.toml --locked --all-targets -- -D warnings`
   - `cargo test --manifest-path rust/Cargo.toml --locked -- --test-threads=1`
   - `node scripts/backlog.js check`
5. **Close, changelog, and commit:**
   - Mark the item closed in `BACKLOG.md` with `node scripts/backlog.js status BL-NNN done --note "<short outcome>"` (or `blocked --note "<reason>"` if blocked on hardware or user input).
   - Add a concise bullet under `CHANGELOG.md` -> `## Unreleased`.
   - Use Conventional Commit subjects (`feat(scope): ...`, `fix(scope): ...`, `perf(scope): ...`, `refactor(scope): ...`, `docs(scope): ...`, `chore(scope): ...`) explaining **why** the change was made, because `scripts/generate-release-notes.mjs` builds GitHub release notes from commit subjects.
6. **Log discoveries:** Record newly discovered out-of-scope bugs, cleanups, or follow-ups via `node scripts/backlog.js add ...` instead of expanding the current PR or creating standalone backlog docs.

## Active Backlog

| ID | Priority | Category | Area | Effort | Status | Title | Ref / Notes |
|---|---|---|---|---|---|---|---|
| BL-001 | P1 | ux | rust-ui | M | open | Add Per-Monitor DPI scaling to Rust flyout and Settings GDI layout | `rust/src/flyout.rs`, `rust/src/settings_ui.rs` currently use fixed 96-DPI coordinates (`390x550`, `540x520`) |
| BL-002 | P2 | feature | rust-app | M | open | Add background GitHub Releases update checker consuming `latest.json` with SHA-256 verification | `rust/src/main.rs`, `.github/workflows/release.yml` (`dist/latest.json`) |
| BL-003 | P2 | feature | rust-monitor | M | open | Support selecting active GPU adapter index on multi-GPU systems | `rust/src/nvml.rs` currently binds device index 0 only |
| BL-004 | P2 | cleanup | rust-monitor | S | open | Expand Rust unit test coverage for PDH UTF-16 PID parsing, process grouping, and tooltip formatting | `rust/src/pdh.rs`, `rust/src/flyout.rs`, `rust/src/main.rs` |
| BL-005 | P3 | cleanup | dotnet-legacy | M | open | Evaluate retiring legacy .NET 10 WinForms source and RenderingSmoke once Rust parity and DPI scaling are complete | `src/GpuMemoryMonitor/`, `tests/RenderingSmoke/`, `GpuMemoryMonitor.slnx` |

## Completed

| ID | Priority | Category | Area | Effort | Status | Title | Closed / Notes |
|---|---|---|---|---|---|---|---|
