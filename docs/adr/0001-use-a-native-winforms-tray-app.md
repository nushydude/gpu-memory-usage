# ADR 0001 — Use a native WinForms tray app

**Status** Superseded by [ADR 0004](0004-rewrite-tray-app-in-zero-dependency-rust-win32.md) (retained for legacy `.NET 10` build profiles)

## Context

The app stays resident in the Windows notification area, shows a compact flyout on demand, and repeatedly queries GPU data. It needs to open quickly and keep the desktop responsive while sampling.

## Decision

Use .NET 10 Windows Forms for the application lifetime, tray icon, and windows. Use GDI-based painting for the custom controls. Keep native counter initialization and sampling on a thread-pool timer, with the UI thread responsible for applying the latest snapshot. Guard against overlapping samples and schedule the next poll after the current one finishes.

Lay out and paint the flyout and Settings windows before revealing them. Reset flyout focus and scroll on open to keep the list at the top even if a process button had focus when it closed.

## Consequences

- The app uses the Windows desktop stack and has no embedded browser runtime.
- Sampling duration adds to the configured delay between sample starts.
- Rendering regressions need checks that exercise real WinForms windows, including reopening and restoring. [Rendering smoke checks](../development.md#verify-changes)
