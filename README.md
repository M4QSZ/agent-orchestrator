# Cockpit (`agent-orchestrator`)

Native cross-platform desktop orchestrator built in **Rust + GPUI** (no Electron) with native **Android (Kotlin)** and **iOS (SwiftUI)** companion apps.

Cockpit unifies **Claude Code**, **Codex CLI**, **Antigravity (`agy`)**, **OpenCode**, and local/API providers (Ollama, LM Studio, OpenRouter, Groq, Anthropic, Gemini) in a single high-speed workspace — using **your own accounts and API keys** with zero token resale.

---

## Highlights

- **Multi-Engine Orchestration:** Switch engines or models per turn (`Claude Code`, `Codex CLI`, `Antigravity`, `OpenCode`), run Auto Mode based on live quota and benchmarks, or delegate parallel subagents.
- **Token-Saving Code & MCP Tools (`$0` local):** Built-in MCP server over `stdio` and stateless HTTP JSON-RPC (`--mcp-http`, `/.well-known/mcp.json`, `tasks/list|get|cancel`) with multi-language structural code intel (20+ languages including Rust, TS/JS, Python, Luau, Go, C/C++, C#, Swift), symbol-level `fs_read_range`/`fs_patch`, hybrid BM25 + zero-dep bilingual feature-hashed vector RRF memory/code search, LSP across 9 languages, impacted test selection, stateful multiline syntax-highlighted diffs, and KV-cache-safe compaction.
- **Workspace Trust, Hook Sandbox & Lifecycle Hooks:** Explicit per-project trust with SHA-256 tamper detection for `.cockpit/hooks.json`, hook command isolation (macOS Seatbelt & Linux Bubblewrap for FS/network; Windows Job Objects for RAM/process caps + secret-scrubbed env on all OSes), and wired lifecycle hooks (`SessionStart`, `PreToolUse`, `PostToolUse`, `OnFileEdit`, `PermissionRequest`, `PreCompact`, `SubagentStart`, `SubagentStop`, `Stop`) with `command`, `http`, `mcp`, `block`, and `note` handlers.
- **Live Voice (BYOK), Lightweight PTY Console & 0-MB Detachable Preview:** Real-time bidirectional voice (`Gemini Live API` BYOK, `cpal`) with floating top visual audio HUD and unified composer Send/Voice action, lazy per-worktree PTY command console (`/terminal`), detachable 0-MB snapshot/launcher preview panel (`/preview`), `EN`/`ES` UI toggle, and 18 visual themes with **WCAG AAA High Contrast** mode.
- **Creator & Engineering Bridges:** 1-click MCP integration for **Roblox Studio** (with live `$0` Explorer & UI Audit), **Blender 3D**, **Unity**, **Lean 4**, **REAPER / FL Studio / Ableton**, **Playwright**, **Chrome DevTools**, **Supabase**, and more.
- **Encrypted Mobile & Multi-PC Control:** AES-256-GCM E2EE sync over local Wi-Fi LAN (`TCP 47823` / `UDP 47824`) or self-hosted Cloudflare Relay Worker (`scripts/relay-worker/`), with zero third-party VPN apps.
- **Local-First by Default:** Chats, rules, workspace state, and credentials stay on your machine. Optional cloud device sync (self-hosted Supabase) and anonymous telemetry/crash reports are strictly opt-in and off by default (see [PRIVACY.md](PRIVACY.md)).

---

## Supported Platforms

| Platform | Tech | Build / Install |
|---|---|---|
| **Windows 10/11 (x64)** | Rust + GPUI (DirectX) | `cargo build --release -p orchestrator-ui` |
| **macOS (Apple Silicon / Intel)** | Rust + GPUI (Metal) | `bash scripts/setup-macos.sh` |
| **Linux (Wayland / X11)** | Rust + GPUI (Vulkan) | `bash scripts/setup-linux.sh` |
| **Android 8.0+** | Kotlin + Native Views + AES-256-GCM | `cd android && ./gradlew assembleDebug` |
| **iOS 16+** | Swift 5.9 + SwiftUI + CryptoKit | `cd ios && xcodegen generate` |

> **Unsigned pre-release notice:** Early binaries built by CI are not yet code-signed/notarized. On macOS, run `xattr -dr com.apple.quarantine ~/Applications/Cockpit.app`; on Windows, choose *More info → Run anyway* in SmartScreen, or compile directly from source.

---

## Quick Start (From Source)

### Prerequisites
- [Rust stable](https://rustup.rs/) (edition 2024)
- At least one supported CLI or local provider:
  - `claude` (`npm i -g @anthropic-ai/claude-code`)
  - `codex` (`npm i -g @openai/codex`)
  - `agy` (Antigravity CLI)
  - `opencode` (`npm i -g opencode-ai`)
  - Or Ollama / LM Studio / any OpenAI-compatible API

### Build & Run

```bash
# Windows
cargo build --release -p orchestrator-ui
.\target\release\orchestrator-ui.exe

# macOS (builds release + creates ~/Applications/Cockpit.app)
bash scripts/setup-macos.sh

# Linux (installs Vulkan/Wayland/X11/ALSA deps + builds release + .desktop)
bash scripts/setup-linux.sh
```

### Run Tests

```bash
cargo test -p orchestrator-core -p orchestrator-runtime --lib
cargo test -p orchestrator-ui
```

---

## Project Structure

- `crates/core/` — Unified NDJSON event parsers, agent types, and stream helpers.
- `crates/runtime/` — Process runner, live quota inspection, smart router, built-in MCP server, bridges, E2EE remote server, relay bridge, and math/music lab.
- `crates/ui/` — GPUI desktop UI, theme presets, diff review, subagent inspector, Roblox Explorer, and device pairing.
- `android/` & `ios/` — Native encrypted mobile companions (LAN + 4G relay + on-device BYOK mode).
- `scripts/` — Setup scripts (`setup-macos.sh`, `setup-linux.sh`, `installer.iss`), self-hostable Cloudflare Relay Worker (`scripts/relay-worker/`), and optional Blender/observatory helpers.
- `web/` — Interactive landing page and local preview showcase.

---

## Self-Hosting the 4G Relay (Optional, Free on Cloudflare)

Cockpit works over local Wi-Fi LAN with zero cloud services. To reach your PC over 4G/LTE without opening router ports:

1. Deploy `scripts/relay-worker/` to your own Cloudflare account (`npx wrangler deploy`).
2. In Cockpit Desktop, run `/remote relay https://<your-worker>.workers.dev` (or set `COCKPIT_RELAY_URL`).
3. Pair Android/iOS via the QR code in **Devices**. All payloads remain end-to-end encrypted (`AES-256-GCM`) so the relay never reads prompts or code.

---

## Contributing & Security

- Contributions are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md).
- To report a vulnerability, see [SECURITY.md](SECURITY.md).

## License

Dual-licensed under **MIT** ([LICENSE-MIT](LICENSE-MIT)) or **Apache-2.0** ([LICENSE-APACHE](LICENSE-APACHE)), at your option.
