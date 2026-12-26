# Cockpit (`agent-orchestrator`)

Cockpit is a native desktop workspace for **Claude Code**, **Codex CLI**, **Antigravity (`agy`)**, **OpenCode**, and local or API model providers. Use your own accounts and API keys in one fast Rust + GPUI interface, with native **Android** and **iOS** companion apps.

<p align="center">
  <a href="https://ckpit.pages.dev"><img src="https://img.shields.io/badge/Official_Website-ckpit.pages.dev-111827?style=for-the-badge" alt="Official Website" /></a>
  <a href="https://ckpit.pages.dev/#descargar"><img src="https://img.shields.io/badge/Download_v0.2.192-Win_%7C_macOS_%7C_Linux_%7C_Android_%7C_iOS-10b981?style=for-the-badge" alt="Download Cockpit v0.2.192" /></a>
  <a href="https://ckpit.pages.dev/#planes"><img src="https://img.shields.io/badge/Cockpit_Cloud_%26_Pro-4G_Relay_%2B_Live_Voice-6366f1?style=for-the-badge" alt="Cockpit Cloud & Pro" /></a>
</p>

> **Official Website & Cloud Plans:** Visit **[ckpit.pages.dev](https://ckpit.pages.dev)** for 1-click downloads, interactive showcase, and **[Cockpit Cloud & Pro](https://ckpit.pages.dev/#planes)** (Managed 4G E2EE Relay, Push Notifications, 24/7 WhatsApp Webhook & Managed Live Voice — instant activation via PayPal, USDT, or Binance Pay).

<p align="center">
  <img src="web/images/cockpit-windows-demo.jpg" alt="Cockpit Desktop — Multi-AI native Rust + GPUI workspace" width="100%" />
</p>

<details>
<summary><strong>More screenshots (Themes &amp; Mobile Companion)</strong></summary>
<br />
<table>
  <tr>
    <td><img src="web/images/desktop-tokyo-night.jpg" alt="Cockpit Tokyo Night theme" /></td>
    <td><img src="web/images/desktop-paper-light.jpg" alt="Cockpit Paper Light theme" /></td>
    <td width="22%"><img src="web/images/mobile-cockpit-graphite.png" alt="Cockpit Mobile Companion (Android / iOS)" /></td>
  </tr>
  <tr>
    <td align="center"><sub>Tokyo Night</sub></td>
    <td align="center"><sub>Paper Light</sub></td>
    <td align="center"><sub>Mobile E2EE Companion</sub></td>
  </tr>
</table>
</details>

## Download & Install

### 1-Click Direct Downloads (Recommended for most users)

Download directly from **[ckpit.pages.dev/#descargar](https://ckpit.pages.dev/#descargar)** or grab the latest release binary below:

| Platform | Direct Download (`v0.2.192`) |
|---|---|
| **Windows 10/11 (x64)** | [Download `Cockpit-windows-x86_64.zip`](https://github.com/M4QSZ/agent-orchestrator/releases/latest/download/Cockpit-windows-x86_64.zip) |
| **macOS (Apple Silicon)** | [Download `Cockpit-macos-arm64.dmg`](https://github.com/M4QSZ/agent-orchestrator/releases/latest/download/Cockpit-macos-arm64.dmg) |
| **Linux (x86_64)** | [Download `Cockpit-linux-x86_64.tar.gz`](https://github.com/M4QSZ/agent-orchestrator/releases/latest/download/Cockpit-linux-x86_64.tar.gz) |
| **Android 8.0+** | [Download `Cockpit-android.apk`](https://github.com/M4QSZ/agent-orchestrator/releases/latest/download/Cockpit-android.apk) |
| **iOS 16+ (personal signing required)** | [Download `Cockpit-iOS.ipa`](https://github.com/M4QSZ/agent-orchestrator/releases/latest/download/Cockpit-iOS.ipa) |

### Desktop spaces and permissions

Open **Spaces** in the header to create a workspace. The original projects and chats start in **General**. Select a project or a standalone chat, open **Spaces** and use **Move project** or **Move chat** beside its destination. Moving a project groups its conversations without moving its files. Each space remembers its name, emoji or initials, instructions and appearance. Assistants remain available across spaces. Spaces organize views and are not security boundaries.

**Persistent mode** is enabled per space. It can continue a local turn with unfinished tasks, up to 12 automatic follow-ups. Cancellation, blocked tasks, a paused queue and repeated lack of progress stop continuation. **Read** restricts changes. **Edit** allows project edits and routine commands. **Turbo** gives local tools full access without Cockpit prompts and is the initial desktop default. Choose Read or Edit before opening untrusted work. Operating system and provider consent still apply. Change the language under **Settings**.

### Personal assistants

Use **+** next to the assistant in the sidebar to create a profile. Open the first name and count to switch conversations. Select the pencil to change a character or choose **Icon only**. The editor opens in the center of the window. Use **Save** or **Save and open chat** at the bottom left. From iOS or Android, connect to a trusted desktop running Cockpit 0.2.86 or later to edit profiles. The mobile editor requests previews only while open.

Custom pets have four flight goggle styles. Choose Flight, Wings, North star or Orbit without losing your profile or color.

### Desktop chat history

Hover over a timeline mark beside the sidebar to preview the exchanges it contains. Select a prompt to jump to it, or select its trash icon and confirm to delete the prompt and all its replies. A star protects the whole exchange.

**Clear conversation** is available in the timeline and in the panels menu. It keeps your thread, starred exchanges, saved memory and draft. Wait for active and queued work to finish before editing history. This action changes local chat history. It does not undo file edits or delete external provider logs.

### CLI Auto-Installers (Optional)

#### Windows x64 (PowerShell 5.1+)

```powershell
irm https://raw.githubusercontent.com/M4QSZ/agent-orchestrator/main/scripts/install.ps1 | iex
```

Open **Cockpit** from the Start menu or run `cockpit` in a new terminal. A [WinGet manifest template](scripts/winget/M4QSZ.Cockpit.yaml) (plus `scripts/winget/update-manifest.ps1`) is also included.

#### macOS Apple Silicon and Linux x86_64

```sh
curl -fsSL https://raw.githubusercontent.com/M4QSZ/agent-orchestrator/main/scripts/install.sh | sh
```

The installer puts `cockpit` in `~/.local/bin` and, on macOS, installs `~/Applications/Cockpit.app`.

On macOS you can also download `Cockpit-macos-arm64.dmg` and drag **Cockpit** into **Applications**. The app is ad-hoc signed. If Gatekeeper blocks it, run `xattr -dr com.apple.quarantine /Applications/Cockpit.app`, or use `"$HOME/Applications/Cockpit.app"` for a per-user install. A [Homebrew Cask template](scripts/homebrew/cockpit.rb) is available for custom taps. [Latest GitHub Release](https://github.com/M4QSZ/agent-orchestrator/releases/latest)

If a release asset is unavailable for your platform, [build from source](#build-from-source).

## Core Multi-AI Native Orchestrator (Rust + GPUI)

- **Multi-engine orchestration** switches providers per turn, routes requests in Auto Mode using live quotas and benchmarks, and delegates work to parallel subagents. Supported providers include Ollama, LM Studio, OpenRouter, Groq, Anthropic, and Gemini.
- **Local coding tools** include built-in MCP over stdio and stateless HTTP JSON-RPC, structural code search across 20+ languages, symbol-level edits, LSP, impacted test selection, diff review, and context compaction.
- **Workspace trust and hooks** provide per-project approval, tamper detection, OS-specific process isolation, and lifecycle hooks for actions such as tool calls and file edits.
- **Desktop controls** include Gemini Live voice with your API key, a per-worktree terminal, a detachable preview, English and Spanish UI, and a high-contrast theme.
- **Local-first workspace and device sync** keep chats, rules, and credentials on your machine by default. Pair native Android and iOS apps or another desktop over LAN or a self-hosted encrypted relay. Cloud sync and telemetry are opt-in. [Privacy policy](PRIVACY.md)

## Optional Modular Studios & 1-Click MCP Bridges

Activate over **40 built-in MCP bridges** in one click from **MCP Bridges** inside Cockpit (all local tools run at `$0` / `0` GPU):

| Studio / Category | Built-in Bridges & Capabilities |
|---|---|
| **Unity 3D** | `unity-mcp` + `cockpit_unity_audit` — inspect live Unity scenes, audit C# scripts/prefabs, and automate editor workflows. |
| **Godot Engine** | `godot-mcp` — inspect and edit Godot scenes, node trees, and GDScript/C# projects directly from chat. |
| **Roblox Studio Live Explorer** | `roblox-studio` + `cockpit_roblox_audit` — live `Edit`/`Client`/`Server` scene explorer, Play Watchlist, UI layout audit, and dependency graph. |
| **Blender 3D** | `blender` + `cockpit_blender_audit` — procedural modeling, PBR caching, mesh/topology audits, LODs, R15/IK rigging, and cloud image-to-3D. |
| **Canva & Design Studio** | `canva`, `figma` + `cockpit_canva_studio` — generate editable `.pptx` packs for Canva Free/Pro, Magic Resize, 1-click rebrand, SVG stickers, and live design edits. |
| **Video & Music Production** | `davinci-resolve-mcp`, `remotion-mcp`, `reaper-mcp`, `fl-studio-mcp`, `ableton-mcp`, `suno-mcp`, `supercollider-mcp` + `cockpit_video_*` — keyframe extraction, non-destructive cuts, DAW automation, and synthesis. |
| **Math & Formal Verification Lab** | `lean-lsp-mcp`, `pantograph-lean` + `cockpit_evolve` — Lean 4 proofs, Z3/SymPy/CaDiCaL/OR-Tools, OEIS+arXiv+Loogle radar, audio-to-MIDI, and Faust DSP. |
| **WhatsApp Business & Personal** | `whatsapp-business`, `whatsapp-personal` + `cockpit_whatsapp` — Meta Cloud API + Coexistence, 24/7 Relay webhook, Whisper voice notes, and local SQLite FTS5 search. |
| **Office, Browser & DevOps** | `google-workspace`, `gmail-autoauth`, `excel`, `word`, `powerpoint`, `pdf-mcp`, `markitdown`, `libreoffice`, `ms365`, `notion`, `github`, `supabase`, `database`, `sqlite`, `linear`, `sentry`, `vercel`, `cloudflare`, `stripe`, `slack`, `atlassian`, `chrome-devtools`, `playwright`, `windows` (native PC control). |

### Cluster tasks and chats

On the same computer, open the admin profile in Cluster 0.2.34 or later. Choose **Messages > Cluster MCP > Connect Cockpit**. Keep Cluster open. The connection is local to this session and ends when you disconnect, switch teams or close Cluster.

Ask a Cockpit agent to list today's tasks, review a chat or edit an assignment. The built-in `cluster` tool can fetch just the rows you need. For example, call `{"action":"tasks","folder":"starred","limit":5}`. Use the returned `offset` for more rows and `{"action":"task","id":42}` for one task's details. In compact mode, discover the tool with `cockpit_tool_search` and use it through `cockpit_batch`.

The six read operations are `projects`, `members`, `tasks`, `task`, `chats` and `messages`. Writes are `create`, `edit`, `priority`, `stage`, `star`, `unstar`, `archive`, `trash`, `restore` and `new_project`. Creating projects is available in local teams. Task changes use Cluster's own access checks and Undo. To recover a chat from Trash, use `restore` with `kind` set to `chat`, its `id` and `folder` set to `trash`.

## Supported Platforms

| Platform | Release or build |
|---|---|
| **Windows 10/11** | x64 ZIP |
| **macOS** | Apple Silicon DMG and tarball. Intel builds from source. |
| **Linux (Wayland / X11)** | x86_64 tarball |
| **Android 8.0+** | Kotlin companion app. Build with `gradle -p android assembleDebug`. |
| **iOS 16+** | SwiftUI companion app. [Build instructions](ios/README.md) |

## Build from Source

### Prerequisites
- [Rust stable](https://rustup.rs/) (edition 2024)
- At least one supported CLI or local provider:
  - `claude` (`npm i -g @anthropic-ai/claude-code`)
  - `codex` (`npm i -g @openai/codex`)
  - `agy` (Antigravity CLI)
  - `opencode` (`npm i -g opencode-ai`)
  - Or Ollama / LM Studio / any OpenAI-compatible API

### Windows

```powershell
cargo build --release -p orchestrator-ui
.\target\release\orchestrator-ui.exe
```

### macOS and Linux

Run `bash scripts/setup-macos.sh` to build and create `~/Applications/Cockpit.app`. On Linux, run `bash scripts/setup-linux.sh` to install build dependencies, compile Cockpit, and create a desktop entry.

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
- `scripts/` — Release installers, source setup scripts, the self-hostable Cloudflare Relay Worker, and studio helpers.
- `web/` contains the interactive landing page. Run `npm start` to preview both languages and the guides. Rebuild with `npm run build` and publish `dist/website/` to the Cloudflare Pages project `ckpit`. Keep the Google verification HTML and its `_redirects` rule in every deployment.
- `scripts/site-guides.mjs` holds the worked examples. The build generates the English and Spanish pages, canonical URLs and sitemap. Run `node --test web/*.test.mjs` to verify them.
- `scripts/cockpit-web-redirect/` serves the permanent redirects for the old `cockpit-web` project. Keep these two deployment directories separate.

---

## Self-Hosting the 4G Relay (Optional, Free on Cloudflare)

Cockpit works over local Wi-Fi LAN with zero cloud services. To reach your PC over 4G/LTE without opening router ports:

1. Deploy `scripts/relay-worker/` to your own Cloudflare account (`npx wrangler deploy`).
2. In Cockpit Desktop, run `/remote relay https://<your-worker>.workers.dev` (or set `COCKPIT_RELAY_URL`).
3. Pair Android/iOS via the QR code in **Devices**. All payloads remain end-to-end encrypted (`AES-256-GCM`) so the relay never reads prompts or code.

---

## Forks & Updater Configuration

The installers and desktop updater default to `M4QSZ/agent-orchestrator`. Set `COCKPIT_REPO=owner/repo` in the installer's environment to use a fork's releases. The desktop updater accepts `COCKPIT_REPO_SLUG=owner/repo` at compile time or `COCKPIT_UPDATE_REPO=owner/repo` at runtime.

## Roadmap (v0.3)

- Support ACP (Agent Client Protocol) for compatible coding agents.
- Run Cockpit as a headless daemon with `cockpit --serve`.

## Trademarks & Non-Affiliation

Cockpit is an independent project with no affiliation, endorsement, or sponsorship from Anthropic, OpenAI, Google, GitHub, Microsoft, Canva, Meta (WhatsApp), Roblox Corporation, Blender Foundation, Unity Technologies, or Cloudflare. Product names, logos, and brands belong to their respective owners.

## Contributing & Security

- Contributions are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md).
- To report a vulnerability, see [SECURITY.md](SECURITY.md).

---

## Support the Project

Cockpit's local desktop workspace, Wi-Fi LAN E2EE companion, and BYOK mode are **free to use for personal use**. If Cockpit saves you time or tokens, you can support ongoing development, multi-OS builds, and infrastructure:

<p>
  <a href="https://ckpit.pages.dev/#planes"><img src="https://img.shields.io/badge/Cockpit_Cloud_%26_Pro-4G_Relay_%2B_Live_Voice-6366f1?style=for-the-badge" alt="Cockpit Cloud & Pro" /></a>
  <a href="https://www.paypal.com/cgi-bin/webscr?cmd=_xclick&business=9MHC9NXR5MQHE&currency_code=USD&item_name=Support+Cockpit+Open+Source&no_shipping=1"><img src="https://img.shields.io/badge/Donate-PayPal-00457C?style=for-the-badge&logo=paypal&logoColor=white" alt="Donate with PayPal" /></a>
  <img src="https://img.shields.io/badge/Binance_Pay_ID-775700028_(MQSZ)-F0B90B?style=for-the-badge&logo=binance&logoColor=black" alt="Binance Pay ID 775700028 (MQSZ)" />
</p>

- **Cockpit Cloud / Pro** — Instant activation via PayPal, USDT (NOWPayments), or Binance Pay ID at [ckpit.pages.dev/#planes](https://ckpit.pages.dev/#planes).
- **One-time donation (PayPal)** — [Donate via PayPal (USD)](https://www.paypal.com/cgi-bin/webscr?cmd=_xclick&business=9MHC9NXR5MQHE&currency_code=USD&item_name=Support+Cockpit+Open+Source&no_shipping=1).
- **Zero-fee crypto tip (Binance Pay)** — Send USDT to Binance Pay ID **`775700028`** (Alias: **`MQSZ`** · `0%` fee).

## License

**Proprietary — Source-Available (All Rights Reserved).** See [LICENSE](LICENSE).

The source code may be publicly viewable for reading and security auditing, and official unmodified binaries may be used according to Cockpit's terms, but **you may not copy, modify, redistribute, sublicense, train models on, or commercially use this codebase without prior written permission from M4QSZ (MAQZ Studios)**.
