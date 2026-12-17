## Summary

<!-- Describe what changed and why. -->

## Verification

- [ ] `node scripts/bump-version.mjs --check`
- [ ] `node scripts/backlog.js check`
- [ ] `node --test tests/backlog.test.js tests/agent-context.test.js tests/release-scripts.test.js`
- [ ] `pwsh -File tests/DeploymentSmoke.ps1`
- [ ] `cargo fmt --manifest-path rust/Cargo.toml --all -- --check`
- [ ] `cargo clippy --manifest-path rust/Cargo.toml --locked --all-targets -- -D warnings`
- [ ] `cargo test --manifest-path rust/Cargo.toml --locked -- --test-threads=1`
- [ ] `cargo build --manifest-path rust/Cargo.toml --release --locked`

## Documentation

- [ ] Updated `README.md`, `CHANGELOG.md`, `BACKLOG.md`, or `docs/` if behavior, shortcuts, or modules changed
