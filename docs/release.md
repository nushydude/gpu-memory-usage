# Release Process & Branch Governance

GPU Memory Monitor uses an automated semantic versioning, CI verification, and GitHub Releases pipeline modeled on `nushydude/lightcommander`.

## Branch Protection & Merge Governance

The `main` branch is protected by a GitHub Repository Ruleset (`Protect main`) backed by [`.github/CODEOWNERS`](../.github/CODEOWNERS):

- Direct pushes, force-pushes, and branch deletions on `main` are blocked for non-admin actors.
- Pull requests into `main` require:
  - **1 approving review** (including Code Owner `@nushydude` approval; stale approvals dismissed on new pushes).
  - **All review threads resolved**.
  - **Required status checks**:
    - `Rust Dependency Advisory Gate` ([`.github/workflows/ci.yml`](../.github/workflows/ci.yml))
    - `Windows Quality & Build Gate` ([`.github/workflows/ci.yml`](../.github/workflows/ci.yml))
- Only `@nushydude` (Repository Admin / Code Owner) can approve and merge PRs into `main`.

## Version Synchronization

The release version lives in two synchronized files:

- [`rust/Cargo.toml`](../rust/Cargo.toml) (`package.version`)
- [`rust/Cargo.lock`](../rust/Cargo.lock) (`gpu-memory-monitor` package version)

Use [`scripts/bump-version.mjs`](../scripts/bump-version.mjs) to check or update both together:

```powershell
node scripts/bump-version.mjs --check
node scripts/bump-version.mjs patch --dry-run
node scripts/bump-version.mjs minor
```

## Cutting a Release

1. Ensure [`CHANGELOG.md`](../CHANGELOG.md) and [`BACKLOG.md`](../BACKLOG.md) are updated and all commits on the branch follow Conventional Commits (`feat(...)`, `fix(...)`, `perf(...)`, `docs(...)`, `chore(...)`), because [`scripts/generate-release-notes.mjs`](../scripts/generate-release-notes.mjs) builds GitHub release notes directly from commit subjects.
2. Bump the version in a release branch / PR:

   ```powershell
   node scripts/bump-version.mjs <patch|minor|major|x.y.z>
   ```

3. Open a PR to `main`, wait for CI (`Rust Dependency Advisory Gate` and `Windows Quality & Build Gate`), and have `@nushydude` approve and merge it.
4. Merging `rust/Cargo.toml` / `rust/Cargo.lock` changes onto `main` automatically triggers [`.github/workflows/release.yml`](../.github/workflows/release.yml):
   - `detect-release` checks `node scripts/bump-version.mjs --check --print` and confirms tag `v<version>` does not yet exist.
   - `publish-windows` runs `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, `cargo build --release --locked`, generates release notes, and packages `dist/`:
     - `gpu-memory-monitor-windows-x64.exe`
     - `gpu-memory-monitor-windows-x64.exe.sha256`
     - `gpu-memory-monitor-windows-x64.zip` (`GpuMemoryMonitor.exe`, `README.md`, `LICENSE`)
     - `latest.json` (`version`, `notes`, `pub_date`, `url`, `sha256`)
   - Creates or updates the GitHub Release `v<version>`.
   - If `<version>` contains a prerelease suffix (e.g., `2.1.0-rc.1`), `publish-preview-manifest` syncs `latest.json` to the `app-preview-channel` prerelease tag.

## Manual Release Dispatch

You can also run [`.github/workflows/release.yml`](../.github/workflows/release.yml) manually via **Actions → Release → Run workflow** with optional inputs:

- `draft: true` — upload assets as a draft GitHub Release without publishing.
- `force: true` — rebuild and re-upload assets even if tag `v<version>` already exists.
