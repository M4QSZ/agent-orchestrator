# Privacy & Transparent Telemetry in Cockpit

Cockpit is **Local-First**: you can use every desktop feature and QR/Wi-Fi mobile pairing **without creating an account and without sharing any data**.

If you choose to help improve Cockpit, you explicitly pick what to share via **two independent toggles** (both **off by default** until you enable them), and you can inspect the **exact JSON payload** before it leaves your machine under **Profile & Session → Privacy** or during onboarding.

---

## 1. What NEVER Leaves Your Machine (Hard Red Line)

We never collect or transmit:
- Your prompts, chat messages, AI responses, or reasoning/thinking traces.
- Source code, diffs, file attachments, or screenshots.
- Local filesystem paths (`C:\Users\...`, `/home/...`), folder names, repository names, or Git branches.
- Environment variables, API keys, cookies, or provider OAuth tokens.
- Dollar spend or any link between an optional account and anonymous telemetry metrics.

---

## 2. What You Can Opt In to Share (100% Optional)

### A. Crash & CLI Failure Reports (`share_crash_reports`)
Helps detect and fix real-world failures faster:
- Cockpit version, operating system (`windows`/`linux`/`macos`), CPU architecture (`x86_64`/`aarch64`), and coarse RAM bucket (`8`/`16`/`32` GB).
- A local random identifier (`install_hash`, generated on your PC and **unlinked from any account**).
- Aggregated failure counters grouped by `engine` (`AGY`, `Claude`, `Codex`, `OpenCode`), category (`Agent`, `Delegation`, `Permission`, `Supabase`), classified error kind (`watchdog`, `mcp_timeout`, `quota`, `context`, etc.), and `exit_code`.
- **Never** includes raw stderr/stdout messages, paths, CLI arguments, or prompts.

### B. Anonymous Usage, Performance & Token Metrics (`share_usage_metrics`)
Helps calibrate **Auto Mode**, improve UI responsiveness, and measure local token savings:
- A truncated local random identifier (`ih`, 16 hex chars / 8 bytes, **never linked to your email or account** and automatically purged after 2 days).
- A compact feature bitmask (`fm`, 4 bytes: `simple_mode`, `auto_mode`, `relay_4g`, `roblox_explorer`, `worktrees`, etc.).
- Built-in MCP tool health and average latency (`th`: tuple `[tool, ok, fail, avg_ms]`).
- Count of slow UI frames (`jk`).
- **Anonymous token deltas per `(engine, model_id)`** (`mt`: only new deltas since the last upload — `input`, `output`, `cache`, turns, `ttft_ms`, cache-hit %) plus local filter savings (`ts`: `cli_filter`, `fs_read_range`, compaction).
- **Minimal retention (daily rollup):** the server aggregates deltas directly into daily counters (`cockpit_metrics.daily_*`) without storing raw per-user rows, and purges temporary hashes every 2 days.

---

## 3. Optional Cockpit Account (Pair PCs & Phones Without QR)

- **No account required:** Cockpit works 100% locally; connect your phone or laptop by scanning a QR code or entering the 8-digit pairing code.
- **With an optional self-hosted account (Google, GitHub, Discord, Apple, or Email):**
  - Authentication is handled via **Supabase Auth** (browser PKCE or email OTP/password).
  - The `user_devices` table enforces strict **Row-Level Security (RLS)**: only your authenticated session can view, update, or delete your own devices.
  - Stores only connection metadata (`device_name`, `platform`, `lan_origin`, `relay_origin`, last seen timestamp, and an ephemeral 2-minute OTP code for automatic pairing without scanning a QR).
  - Once devices are paired, all traffic between PC and phone is end-to-end encrypted (**Cockpit Mesh AES-256-GCM**) over local Wi-Fi or your self-hosted Cloudflare Relay; **Supabase never sees chats or code**.
