# ADR 0003 — Manage installs with verified replacement

**Status** Accepted

## Context

Running a published executable is sufficient for a manual copy. An installed copy also needs predictable updates, a way to recover from a failed launch or interrupted file replacement, and ownership of Windows startup and uninstall behavior.

## Decision

Publish into a fresh stage and replace only the known executable and optional PDB. Serialize build and maintenance entry points with a deployment mutex. Store the owner marker, committed state, pending journal, and previous payload within the install directory. Check payload hashes when copying files.

Before committing a new release, launch it and wait for a readiness signal from the tray message loop. On interruption, use the journal and committed transaction ID to decide whether to restore the previous payload or finish cleaning up. Keep one previous release after a changed update.

Keep startup registration per user. Let an installed copy configure startup, and leave startup changes out of manual builds and publishes. Keep settings and logs in the user profile so they survive release changes and uninstall.

## Consequences

- Installs and updates require the relevant app process to exit before replacing files. Launch verification requires an interactive Windows desktop session.
- Staging and the retained rollback require additional disk space. Legacy releases can be restored for manual launch.
- Readiness verifies startup through the first idle event. GPU counter and driver behavior remain hardware-dependent. [Managed deployment](../architecture.md#managed-deployment)
- In v2.0.0, `scripts/install.ps1` defaults to `-Profile Rust` while preserving the same verified replacement protocol, `--ready-event` handshake, and rollback/uninstall semantics.
