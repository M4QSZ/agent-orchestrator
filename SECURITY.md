# Security Policy

## Reporting a Vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities.

Instead, report security issues privately using **GitHub Security Advisories** ("Report a vulnerability" in the repository's **Security** tab) with:

- Affected component (`crates/runtime`, `crates/ui`, `android/`, `ios/`, or `scripts/relay-worker/`)
- Clear reproduction steps or proof-of-concept
- Potential impact (e.g., command execution, E2EE bypass, token exposure, unauthorized remote access)

We aim to acknowledge reports within 72 hours and coordinate a fix before public disclosure.

## Security Model Notes

- **Local-first storage:** Tokens, workspace state, and pairing keys stay inside your local user data directory and are never uploaded by Cockpit.
- **Remote E2EE:** Mobile and cross-PC traffic over LAN or relay uses `AES-256-GCM` envelopes (`cockpit-mesh-v1`) with per-device keys and `±90s` anti-replay timestamps.
- **Process execution:** External CLIs and MCP bridges run with your local user permissions; review untrusted repositories and MCP servers before enabling them.
