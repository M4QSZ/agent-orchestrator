# Contributing to Cockpit

Thank you for your interest in contributing to **Cockpit (`agent-orchestrator`)**!

## Development Setup

1. Install [Rust stable](https://rustup.rs/).
2. On Linux, install system libraries (`bash scripts/setup-linux.sh` or the `apt-get` list in `.github/workflows/release.yml`).
3. Verify tests before making changes:
   ```bash
   cargo test -p orchestrator-core -p orchestrator-runtime --lib
   cargo test -p orchestrator-ui
   ```

## Guidelines

- **Cross-platform parity:** Keep Windows, macOS, and Linux compiling and working cleanly (`#[cfg(...)]` guards, `creation_flags(0x0800_0000)` on Windows `Command` calls so no console windows flash, and `crate::theme::MONO_FONT` in UI).
- **Focused PRs:** Keep pull requests small and targeted, with unit tests for parsing, crypto, routing, or path logic.
- **No secrets or personal paths:** Never commit API keys, `.conf` VPN profiles, personal usernames, or local `.cockpit/` state.
- **Licensing:** Contributions are dual-licensed under **MIT OR Apache-2.0**.
