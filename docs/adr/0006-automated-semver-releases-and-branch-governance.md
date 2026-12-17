# ADR 0006 — Automated semver releases and branch governance

**Status** Accepted

## Context

Previously the project had no git history, no automated CI verification, no canonical backlog tracking, and no repeatable binary release distribution pipeline. Adopting a consistent release and backlog model across personal desktop tools (`lightcommander`, `stablediffusionautomate`) reduces release mistakes and keeps `main` always buildable.

## Decision

1. **GitHub Actions CI & Release pipeline**:
   - Gate `main` PRs with `.github/workflows/ci.yml`: `Rust Dependency Advisory Gate` (`rustsec/audit-check@v2.0.0` on `rust/`) and `Windows Quality & Build Gate` (`bump-version.mjs --check`, `backlog.js check`, Node script tests, `tests/DeploymentSmoke.ps1`, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, `cargo build --release --locked`).
   - Automate releases via `.github/workflows/release.yml` when synchronized version changes (`scripts/bump-version.mjs`) land on `main` (or via manual `workflow_dispatch`), generating categorized Conventional Commit release notes (`scripts/generate-release-notes.mjs`) and uploading `.exe`, `.sha256`, `.zip`, and `latest.json` (plus `app-preview-channel` sync for prereleases).
2. **Owner-only merge governance**:
   - Protect `main` with a GitHub Repository Ruleset (`Protect main`) requiring PRs, 1 approving review, Code Owner review (`.github/CODEOWNERS` -> `* @nushydude`), resolved review threads, and both CI status checks, while restricting bypass to the Repository Admin role (`@nushydude`).
3. **Canonical git-tracked backlog**:
   - Track deferred work in `BACKLOG.md` validated by `scripts/backlog.js` and scoped via `docs/agent-context.json` / `scripts/agent-context.ps1`.

## Consequences

- Every release binary is reproducible from CI with an authoritative SHA-256 checksum and `latest.json` manifest ready for a future self-updater (`BL-002`).
- Contributors and AI agents must open PRs rather than pushing directly to `main`; only `@nushydude` can approve and merge.
- Commit subjects on `main` must remain clean (ideally Conventional Commits) so automated release notes stay accurate.
