# Privacy & Transparent Telemetry in Cockpit

You can use local chats and pair a device over Wi-Fi without a Cockpit account or automatic reporting. In **Profile & Session → Privacy**, crash reports and usage metrics are independent and off by default. The preview shows the aggregate payload and the next batch of queued incidents at the time you open it. The background sender can deliver incidents before you open this view.

---

## 1. Data excluded from automatic diagnostics

Automatic reports exclude the following data.
- Your prompts, chat messages, AI responses, or reasoning/thinking traces.
- Source code, diffs, file attachments, or screenshots.
- Local filesystem paths (`C:\Users\...`, `/home/...`), folder names, repository names, or Git branches.
- Environment variables, API keys, cookies, or provider OAuth tokens.
- Dollar spend or any link between an optional account and anonymous telemetry metrics.

---

## 2. What You Can Opt In to Share (100% Optional)

### A. Crash and error reports (`share_crash_reports`)

**Private Cockpit inbox.** Each recorded failure can send the application name, operating system, version, time in seconds, component, error code, optional source line number and exit code. Each occurrence carries a single event ID to avoid double counting after a network retry. The inbox receives no installation identifier. For example, a failed Windows connection sends `cua_native_pipe` without the command, window list or raw error. An unexpected exit can include a power loss or a forced quit.

The optional **Other Cockpit Suite crashes** switch adds new OS crash records for Cluster, Kepler, Tess and Obliterate on this computer. Cockpit checks recognized report names, modification times and, on macOS, the bounded first header line for the matching app and version. The file, memory contents and stack trace stay local. The event ID for an OS report is a one-way digest so that rescanning it does not add a second occurrence.

On iOS and Android, enable error sharing separately on each device under the Cockpit account sheet. Reports cover failures caught by the mobile client. iOS also processes crash and hang notifications delivered by MetricKit. Reporting depends on the operating system, available storage and another chance to run the app.

The managed Cockpit service uses a Cloudflare Worker and a private SQLite store. It uses network addresses for request limits. The inbox database does not store them. Delivery is separate from the Supabase aggregate counters. Diagnostic events currently remain on the service until removed by its operator. Turning reporting off discards unsent incidents. It cannot recall reports already delivered or in flight.

Only approved Cockpit maintainers can read the inbox after GitHub verification. A GitHub Actions run for access verification is visible in the project, including the requesting maintainer's identity and a one-time challenge hash. No incident content or GitHub account token is posted to the repository. Sending a manual report to your configured Supabase project is a separate action. Review the selected text and note before sending.

**Aggregate counters.** Existing aggregate reports can also include the following fields.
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
