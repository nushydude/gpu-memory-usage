# Architecture decision records

These records document key architectural decisions for GPU Memory Monitor. For current runtime behavior and developer workflows, see the [architecture guide](../architecture.md), [development guide](../development.md), and [release guide](../release.md).

1. [Use a native WinForms tray app](0001-use-a-native-winforms-tray-app.md) *(Superseded by ADR 0004; legacy `.NET 10` profiles retained)*
2. [Use Windows counters and optional NVML](0002-use-windows-counters-and-optional-nvml.md) *(Accepted; extended by ADR 0005)*
3. [Manage installs with verified replacement](0003-manage-installs-with-verified-replacement.md) *(Accepted)*
4. [Rewrite tray app in zero-dependency Rust Win32](0004-rewrite-tray-app-in-zero-dependency-rust-win32.md) *(Accepted)*
5. [Flyout-gated PDH polling and NVML v2 telemetry](0005-flyout-gated-pdh-polling-and-nvml-v2-telemetry.md) *(Accepted)*
6. [Automated semver releases and branch governance](0006-automated-semver-releases-and-branch-governance.md) *(Accepted)*
