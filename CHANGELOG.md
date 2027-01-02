# Changelog

All notable changes to **Cockpit (`agent-orchestrator`)** will be documented in this file.

## 0.2.291 (2027-01-02)

- Choose Original, Candy, Hologram, Neon, Fluted, Schoolbook or Spectrum under Personalization → App icon. Cockpit remembers the choice on this device and keeps the logo inside the app unchanged.
- The new icon appears in the macOS Dock, on the Windows taskbar and in supported Linux desktops. Wayland needs a relaunch and a compositor with toplevel icon support.
- Cockpit flags files outside the active project before editing. Blocked edits stay in the permissions log without raising a new bug alert.

## 0.2.290 (2027-01-02)

- **Runtime:** Bounded BFS for macOS pc_ui_tree, cross-process #id cache, and inline image support in fs_read_range.

## 0.2.289 (2027-01-01)

- **Icons:** Use official Grok orbital SVG logo across Desktop, Web, Android, and iOS.

## 0.2.288 (2027-01-01)

- **UI, Android & iOS:** Add Grok (xAI logo & name) across Desktop, Kotlin, and Swift.

## 0.2.287 (2027-01-01)

- **UI:** Scalable provider layouts (picker 1A, accounts rail 2B, smart quota tooltip 4, onboarding banner+2x2 5).

## 0.2.286 (2027-01-01)

- **Auto Resume:** Resume immediately on quota recovery and trim reset margin.

## 0.2.285 (2027-01-01)

- **UI:** Default Session & performance panel to session scope and include live pending usage.

## 0.2.284 (2027-01-01)

- **Persistence:** Default persistent mode to opt-in (off) and migrate legacy spaces.

## 0.2.283 (2027-01-01)

- **Dive In:** Visual screen perception, HiDPI 4x SSAA cursor, unclipped HUD, pet dedup and chat log.

## 0.2.282 (2026-12-31)

- **Dive In:** Instant live-steer routing, zero duplicate launches, fast probes and Skydive cursor.

## 0.2.281 (2026-12-31)

- **Dive In:** CDP browser tabs, ES/EN lexicon, live cursor/pet animations, and in-process PRA worker.

## 0.2.280 (2026-12-31)

- **Android:** Coalesce nullable headRead Int? in CockpitWallpaper.

## 0.2.279 (2026-12-31)

- **Wallpaper:** Support animated GIF and looping video wallpapers across desktop, remote, Android, and iOS.

## 0.2.278 (2026-12-31)

- **Storage:** Auto-prune stale Cargo incremental/deps/staging across Cockpit Suite.

## 0.2.277 (2026-12-31)

- **Pc Overlay:** Keep read-only window/UI queries silent and label non-Dive-In pill Control PC.

## 0.2.276 (2026-12-31)

- **Dive In & Voice:** Decouple Dive In TinyASR HUD from Live Voice and expand local <10ms reflexes.

## 0.2.275 (2026-12-31)

- **Dive In:** Defer HUD window open/close/maintain outside GPUI entity borrows to prevent re-entrant crash.

## 0.2.274 (2026-12-31)

- **Voice & Diagnostics:** Live streaming dictation, Stop-only recording UI, and filter 7 Cockpit bug false positives.

## 0.2.273 (2026-12-31)

- **Agy:** Add split agy_settings module (mod, edit_rules, readonly_rules) and unit tests.
- **Agy:** Allow routine commands in AcceptEdits headless settings and split agy_settings module.

## 0.2.272 (2026-12-31)

- **Voice:** Integrate Telegram TinyASR (ES+EN), unified cpal capture, and top-center Pet Dive In HUD.
- Integrate pure-Rust `tinyasr` (rev c2e03f26) with automatic ES+EN model downloader (`en-es-it-pt.tzf`, `silero_vad.onnx`, `tinylid.bin`) and real-time streaming + second-pass decoding.
- Replace obsolete Win32 MCI voice recording with unified `cpal` (WASAPI/CoreAudio/ALSA) supporting F32/I16/U16/I32, Hann-windowed sinc anti-aliasing resampling, input-only mode, and live RMS metering.
- Make TinyASR the default $0 bilingual ear for Dive In Mode and Mic dictation; fix GeminiLive WS reconnection/TurnComplete, OpenAI Realtime PTT/server_vad conflict, LocalOffline audio error handling, and local Dive In dispatch losing `pc_*` permissions as remote turns.

## 0.2.271 (2026-12-31)

- **UI:** Compact session panel and unify right-panel menus and typography.

## 0.2.270 (2026-12-31)

- **UI:** Iconify sidebar attention, align theme checks, and ship warm filter.

## 0.2.269 (2026-12-31)

- **Runtime:** Bound osascript timeouts, Canva schema guard, LoopGuard read-only loops, graceful delegate_steer, and Gemini 429 image fallback.

## 0.2.268 (2026-12-31)

- **UI:** Polish right drawer glass, subagents, scrollbar, and inline quota timer.

## 0.2.267 (2026-12-30)

- Align sidebar attention status and hover dismiss action on the right.

## 0.2.266 (2026-12-30)

- **UI:** Keep active timeline slot as circular dot at rest.

## 0.2.265 (2026-12-30)

- **UI:** Editorial inline failure and quota row above copy bar.

## 0.2.264 (2026-12-30)

- **UI & Mobile:** Add session tokens and PC performance panel across desktop, web, Android, and iOS.

## 0.2.263 (2026-12-30)

- **UI:** Editorial inline modified files row with compact review card above copy bar.

## 0.2.262 (2026-12-30)

- **UI:** Restore native turn card chrome, always-open task list, 60fps breath dot, and animated 3-row trail.

## 0.2.261 (2026-12-30)

- **UI:** Restore three animated bars with rounded caps on desktop, iOS, Android and web.
- **Release:** Trigger macOS fallback retries on runner-acquisition cancellation.

## 0.2.260 (2026-12-30)

- **UI:** Editorial live activity trail, compact task list, and unified turn cards.

## 0.2.259 (2026-12-30)

- **UI, Mobile & Web:** Smooth 60fps chat timeline and unify sidebar thinking ripple.
- **Release:** Add macos-latest/macos-15 fallback retries for macOS release builds.

## 0.2.258 (2026-12-30)

- **UI & Core:** Dots-to-capsules chat timeline with continuous hover, scrub pill, and starred landmarks.

## 0.2.257 (2026-12-30)

- **UI & Runtime:** Add AppRootShell true GPUI retention, virtualized sidebar, async UI I/O, circuit-breaker, and persist chat alerts across restart.

## 0.2.256 (2026-12-30)

- **Pets, UI, Runtime & Core:** Make Flat Glyphs default pet style with Classic and Dark Glass as options.

## 0.2.255 (2026-12-30)

- **UI & Core:** Oval-capped timeline bars and frosted glass scroll-to-bottom button.

## 0.2.254 (2026-12-30)

- **Runtime:** Deduplicate staged image attachments and verify FTS5 detail=column migration.

## 0.2.253 (2026-12-30)

- **UI, Runtime & Predictive:** Eliminate UI freezes, add GPUI retained islands at 60fps, optimize SQLite FTS5, Code Intel, predictive & PWA long-poll.

## 0.2.252 (2026-12-30)

- **UI, Runtime & CI:** Fix 3 P0 crashes, stop 60fps idle redraw storm, extract cockpit-predictive & speed up GitHub builds.

## 0.2.251 (2026-12-30)

- **Runtime, UI & Mobile:** Checkpoint dive-in, predictive EN/ES, timeline & desktop pet upgrades.

## 0.2.250 (2026-12-29)

- **UI, Runtime & CI:** Rich changelog & What's New modal, selectable chat text, timeline UTF-8 fix, and macos-latest release concurrency.

## 0.2.249 (2026-12-29)

- **Desktop Pet:** Keep pet animations, blinking, reactions, and cursor gaze active while held in place with right-click.

## 0.2.248 (2026-12-29)

- **UI & Core:** Adaptive compact chat timeline with hover spring and voice/audio reactivity.

## 0.2.247 (2026-12-29)

- **Predictive:** Cache custom_vocab stat checks with 2s TTL.

## 0.2.246 (2026-12-29)

- **UI & Runtime:** Pet portal animations, flat glyph parity, transient states, visual style picker, pet voice controls, pet scrim, sounds & predictive upgrades.

## 0.2.245 (2026-12-29)

- **Suite:** Replace Tess with Cluster, drop WOW label and Test button, enforce live-window toggle.

## 0.2.244 (2026-12-29)

- **Predictive & UI:** Fix tier starvation, expand ES/EN lexicons & multi-cand n-grams, add /vocab and unify Tab ghost across composers.

## 0.2.243 (2026-12-29)

- **UI:** Center large clickable pet header and restore model headers in bot turns.

## 0.2.242 (2026-12-29)

- **UI & Runtime:** Stop marking completed turns as failed on source_size and clean inline autocomplete ghost.

## 0.2.241 (2026-12-29)

- **Relay, MCP & UI:** Add persistent cross-chat relay, fix MCP schema introspection, simplify pet header, and enhance predictive/slash completion.

## 0.2.240 (2026-12-29)

- **Predictive:** Prevent tier starvation and keep inline Tab badge visible.

## 0.2.239 (2026-12-29)

- **Diagnostics & MCP:** Filter ordinary fs noise, classify workspace blocks, and improve suite_live timeouts.

## 0.2.238 (2026-12-29)

- **Persistence:** Optimize blackout durability, incremental SQLite, and draft backups.

## 0.2.237 (2026-12-29)

- **Pets:** Add dedicated pet sounds and opt-in chat manager.
- Modularize ui_sounds into synth/worker/tests and add PetDispatched, PetReportReady, PetNeedsAttention, and PetReact cues with per-pet pitch.
- Extend cockpit_offload local control with batch dispatch (<=4 chats), steer_local, stop_local, $0 digest, and anti-recursion/bot-isolation guards.
- Add opt-in PetPreset::ChatManager with $0 completion notices, batch executive summaries, and auto-detachment of child chats after batch close.

## 0.2.236 (2026-12-28)

- **Predictive:** Keep predictive text inline right with Tab, remove top chip bar.

## 0.2.235 (2026-12-28)

- **Release:** Avoid literal loopback URL in live_voice default_ollama_url.

## 0.2.234 (2026-12-28)

- **Suite:** Add Cockpit Suite live-view prefs, auto-launcher & settings modal.

## 0.2.233 (2026-12-28)

- **Predictive:** Expand bilingual ES/EN lexicons (~38k words each), n-grams & sentence tense coherence.

## 0.2.232 (2026-12-28)

- **Dive In:** Physical confirm gate, dry-run, local OCR, OpenAI Realtime & offline Ollama/Whisper.

## 0.2.231 (2026-12-28)

- **Predictive:** Add Gboard-style reversible autocorrect and contextual suggestion chips.

## 0.2.230 (2026-12-28)

- **UI:** Stop left mouse-down propagation on sidebar folder and section hover actions.
- **Release:** Merge iOS build into build-macos to use single macos-15 runner.

## 0.2.229 (2026-12-28)

- **UI:** Clip theme card corners, decouple git publish modal, declutter right panel navbars and add terminal tabs.

## 0.2.228 (2026-12-28)

- **Predictive:** Prioritize recent turns and recover after repeated rejections.

## 0.2.227 (2026-12-28)

- **Settings:** Redesign bugs, benchmarks, updates, game mode routing, help & pets UI.

## 0.2.226 (2026-12-28)

- **Settings:** Polish search, telemetry, usage charts, devices, MCP & skills headers.

## 0.2.225 (2026-12-27)

- **Pets:** Add 3-style companion picker (Classic, Dark Glass + Neon, Flat Glyphs) with cursor eye tracking.

## 0.2.224 (2026-12-27)

- **Predictive:** Bilingual ES/EN Kneser-Ney LM + conversation cache.

## 0.2.223 (2026-12-27)

- **Settings:** Unify settings primitives, bilingual rail search, master-detail projects, and glass sidebar fix.

## 0.2.222 (2026-12-27)

- **Settings:** Simplify the full settings UI and verify nested Cargo workspaces separately.

## 0.2.221 (2026-12-27)

- **Predictive:** Adaptive tier calibration, interaction-cost gate, style profile, and context-boosted Markov.
- **Release:** Cache release builds on main and drop duplicate unit tests.

## 0.2.220 (2026-12-27)

- **RTS:** Cargo metadata selector, git-root rebase, dependents, and non-empty Rust fallback.

## 0.2.219 (2026-12-27)

- **UI:** Center settings gear icon and improve sidebar contrast.

## 0.2.218 (2026-12-27)

- **Android:** Route wallpaper results separately from QR scans.

## 0.2.217 (2026-12-27)

- Refactor Cockpit modules, enforce source size guidance and fix mobile touch targets.

## 0.2.216 (2026-12-27)

- **UI:** Polish subagent panel hierarchy, glass composer pill, and sticky code-block copy.

## 0.2.215 (2026-12-27)

- **UI & macOS:** Keep sidebar footer clickable above scroll fade, add settings icon, match macOS window corner radius.
- **Linux:** Pass -- before negative PGID in unix kill to avoid procps 3.3.17 kill(-1) runner/session shutdown.
- **Sidebar:** Declutter footer pill, separate quota button, add bottom fade scrim.
- **Predictive:** Symmetric ES/EN language anchoring, isolation, and phrase-ahead continuations.
- **Android:** Full-bleed horizontal strips and reliable wallpaper picker.
- **Subagent:** Cancel active subagents when stopping main run and add stop button.
- **Linux & UI:** Pin ubuntu-22.04 GLIBC release, X11 Liquid Glass blur, and Git glass surfaces.
- **Subagent:** Live steer channel (user + coordinator) and cleaner subagent panel header.
- **Mobile & Web:** Native label wallpaper picker and full-width mobile chat layout.
- **Predictive, Live Voice & Pc Overlay:** Contextual ES/EN predictive engine, live voice screen stream, and overlay/mobile updates.
- **UI & Runtime:** Restore 60 FPS animations, multi-monitor 1px frame fix, and chat-style subagent view.
- **Predictive:** Wire known-entity template mining, project-aware Markov, persisted Esc rejects, acceptance telemetry and cache-hit fast path.

## 0.2.214 (2026-12-27)

- **Linux:** Pass -- before negative PGID in unix kill to avoid procps 3.3.17 kill(-1) runner/session shutdown.

## 0.2.213 (2026-12-27)

- **Sidebar:** Declutter footer pill, separate quota button, add bottom fade scrim.

## 0.2.212 (2026-12-27)

- **Predictive:** Symmetric ES/EN language anchoring, isolation, and phrase-ahead continuations.

## 0.2.211 (2026-12-27)

- **Android:** Full-bleed horizontal strips and reliable wallpaper picker.

## 0.2.210 (2026-12-26)

- **Subagent:** Cancel active subagents when stopping main run and add stop button.

## 0.2.209 (2026-12-26)

- **Linux & UI:** Pin ubuntu-22.04 GLIBC release, X11 Liquid Glass blur, and Git glass surfaces.

## 0.2.208 (2026-12-26)

- **Subagent:** Live steer channel (user + coordinator) and cleaner subagent panel header.

## 0.2.207 (2026-12-26)

- **Mobile & Web:** Native label wallpaper picker and full-width mobile chat layout.

## 0.2.206 (2026-12-26)

- **Predictive, Live Voice & Pc Overlay:** Contextual ES/EN predictive engine, live voice screen stream, and overlay/mobile updates.

## 0.2.205 (2026-12-26)

- **UI & Runtime:** Restore 60 FPS animations, multi-monitor 1px frame fix, and chat-style subagent view.

## 0.2.204 (2026-12-26)

- **Predictive:** Wire known-entity template mining, project-aware Markov, persisted Esc rejects, acceptance telemetry and cache-hit fast path.

## 0.2.203 (2026-12-26)

- **UI:** Area-calibrate vertical liquid Cockpit logo quota fill with meniscus.

## 0.2.202 (2026-12-26)

- **Predictive:** Bilingual ES/EN grammar, anti-typo, W-TinyLFU staging and clause cap.

## 0.2.201 (2026-12-26)

- **Predictive:** Entity-aware ghost-text, deep repo scanner, rich @ mentions and unified scoring.

## 0.2.200 (2026-12-26)

- **UI:** Split liquid Cockpit logo into top 5h and bottom 7d strokes with single-quota fallback.

## 0.2.199 (2026-12-26)

- **Predictive:** Contextual index, templates with slots, and entropy gating.

## 0.2.198 (2026-12-26)

- **UI:** Animated liquid Cockpit logo quota indicator and active-model-first tooltip.

## 0.2.197 (2026-12-26)

- **Android:** Resilient wallpaper photo picker, 3-tier decoding, and immediate chat backdrop refresh.

## 0.2.196 (2026-12-26)

- **Mobile:** Route Live Voice audio output to Bluetooth headphones (Android & iOS).

## 0.2.195 (2026-12-26)

- **Android:** Live glass blur everywhere, wallpaper fix & desktop sync, consolidate drawer options in profile menu.

## 0.2.194 (2026-12-26)

- **Android:** Prevent LiquidGlassBlurContainer from inflating composer/topBar to full screen and restore bars on scroll idle.

## 0.2.193 (2026-12-26)

- **Android:** Expose isUpdateBannerReady helper for Kotlin lateinit check.

## 0.2.192 (2026-12-26)

- **Mobile:** Deduplicate completion notifications and suppress alerts for already-seen chats.

## 0.2.191 (2026-12-26)

- **Mobile:** Add GitHub Releases OTA updater and live Liquid Glass composer blur on Android and iOS.

## 0.2.190 (2026-12-26)

- **Mobile, Web & Remote:** Wire composer + button to real photo/file attachments via /v1/upload.

## 0.2.189 (2026-12-26)

- **Mobile & Web:** Place working EQ bars on right side and fix edge-to-edge top cutoff on side panels.

## 0.2.188 (2026-12-26)

- **Mobile & Web:** Match desktop sidebar header space dropdown and clean chat rows without AI icons.

## 0.2.187 (2026-12-26)

- **Mobile & Web:** Make right panel full-width and add swipe-to-open gestures for both side panels.

## 0.2.186 (2026-12-26)

- **Mobile & Web:** Wrap top navbar in Liquid Glass capsule for chat legibility.

## 0.2.185 (2026-12-26)

- **Android:** Rename clearWallpaper to clearCustomWallpaper to avoid ContextWrapper collision.

## 0.2.184 (2026-12-26)

- **Mobile, Web & Runtime:** Add spaces parity, right panel drawer, scroll-to-bottom FAB, and profile appearance menu.

## 0.2.183 (2026-12-26)

- **UI & Runtime:** Add cross-platform UI sound system, packs, MCP settings, and web client audio.

## 0.2.182 (2026-12-26)

- **Runtime:** XOR-mask secret detector prefixes in .rdata to avoid thin-LTO scanner false positives.

## 0.2.181 (2026-12-25)

- **UI, Runtime & Release:** Mimalloc, thin LTO, lazy resource_guard workers, incremental SQLite persistence, and single-threaded cursor-skip GPU blur.

## 0.2.180 (2026-12-25)

- Fix Android JVM setter name clash (`updateNavBarsHidden`) in `CockpitActivity.kt` so all 5 platforms (Windows, macOS, Linux, Android, iOS) build and publish cleanly with the Mobile/PWA Liquid Glass, exact Gemini 4-color mark, `+` New Chat, `En proceso` chats, collapsed composer, scroll-hide navbars, and `↑ Inicio` updates.

## 0.2.179 (2026-12-25)

- Fix Android Kotlin visibility and backing-field access (`CockpitBgWatcherService`, `CockpitOnlineDocs`, `CockpitActivity`, `CockpitLayout`, `CockpitChatView`) so all 5 platforms (Windows, macOS, Linux, Android, iOS) build and publish cleanly with the `v0.2.178` Mobile/PWA Liquid Glass, exact Gemini 4-color mark, `+` New Chat, `En proceso` chats, collapsed composer, scroll-hide navbars, and `↑ Inicio` button updates.

## 0.2.178 (2026-12-25)

- Upgrade Android, iOS, and Web PWA visual parity with Cockpit Desktop: sync all 23 Desktop palettes + Liquid Glass blur/tint surfaces, unify soft duotone iconography, add inline online-document cards & image lightbox/share flows, add mascot header/editor parity, and enable background turn completion & attention notifications across Desktop (Windows/macOS/Linux), Android, iOS, and Web PWA.
- Fix the official 4-color Google Gemini brand mark placement (red top, yellow left, green bottom, blue right) across Web PWA, Android, and iOS so every quadrant matches `gemini-color.svg`.
- Polish Mobile & Web PWA chat ergonomics: simplify the New Chat action to `+` (matching Desktop), surface active and queued chats in an `En proceso` (`In progress`) section at the top of the drawer plus a compact top strip (always preserved in Desktop `/v1/state` snapshots), keep the bottom composer collapsed to a minimal single-row capsule (`+` on the left) until tapped to write, auto-hide the top and bottom navbars while scrolling with zero layout shift, and add a floating `↑ Inicio` button to jump back to the start of the conversation.

## 0.2.177 (2026-12-25)

- Add interactive Cockpit Performance & Token Savings web dashboard (`/performance`, `web/performance.html`, `web/performance.css`, `web/performance.js`, `web/performance_logic.mjs`) with bilingual ES/EN support, Nadir/Luna themes, before/after comparison bars, KV-Cache & compression breakdowns, monthly savings calculator, searchable 4-phase timeline, and live local telemetry (`GET /api/local-metrics` in `scripts/dev-preview-server.mjs` plus zero-upload client-side JSONL loader).
- Fix two reported Cockpit tool bugs: allow `cockpit_tasks` inside `remote_tool_allowed` (`crates/runtime/src/mcp_server/dispatch.rs`) so mobile/remote turns can track checklists without permission errors, and classify caller-inverted `fs_read_range` line-bounds errors (`< start_line`, `> total lines`) as ordinary lookup misses in `crates/runtime/src/diagnostics/classify.rs` instead of Cockpit bugs.
- Raise Mobile & PWA parity with Desktop across Android, iOS, and `web_client.html`: serialize per-file `+N -M` counts, compact dirs, and capped inline `diff_lines` in Desktop remote snapshots (`crates/ui/src/app/remote_tick.rs`), render tap-to-expand red/green inline diffs in `Archivos modificados`, add a one-tap `Copiar` / `Copy` bar below completed replies, tighten the Android & iOS header to a compact single row, and port `v0.2.176` vector AI brand logos, orbital/ripple/EQ animations, and `[Android · <uuid>]` prefix stripping to the embedded web PWA.

## 0.2.176 (2026-12-25)

- Cut Desktop UI main-thread redraws and CPU under active streaming across Windows, macOS, and Linux: unify `TimelineAudioBarsView` into `SharedAnimTicker` (`125 ms`, removing the duplicate 90 ms timeline timer), coalesce streaming/tool event batches to `66/50 ms`, and refresh `check_workspace_trust_cached` off the UI thread after first evaluation.
- Remove raw `[Android · <uuid>]` / `[Cockpit remoto · <uuid>]` markers from user prompts, chat titles, and LLM context (`~15 tok/turn` saved) using bounded O(1) prompt-ID deduplication, while cleanly stripping legacy prefixes across Desktop, Android, and iOS and shortening verbose device names.
- Upgrade Android and iOS chat aesthetics to match Cockpit Desktop: add native vector AI brand logos (Claude, OpenAI/Codex, 4-color Gemini & Antigravity, Copilot, OpenCode, DeepSeek, Qwen, Nvidia, Meta, Mistral, xAI, OpenRouter, Auto) across chat headers, composer pills, model pickers, quotas, and drawers; replace frozen mobile thinking indicators with live monotonic Cockpit Orbital Spinner, Thinking Ripple, and 3-bar Equalizer animations (including an active streaming footer and animated in-progress task steps).
- Add commit-backed performance and token-savings engineering report (`docs/PERFORMANCE_AND_TOKEN_SAVINGS_REPORT.md`) covering both the last 7 days (`v0.2.126` → `v0.2.176`) and full app history since `v0.1.0` (`2026-11-28`).

## 0.2.175 (2026-12-25)

- Fix Android (`CockpitChatView.kt`) and iOS (`ComposerDockView.swift`) compilation errors in the mobile suggestion cache so all 5 platforms (Windows, macOS, Linux, Android, iOS) build and publish cleanly with the `0.2.174` updates.

## 0.2.174 (2026-12-25)

- Add zero-cost `fs_graph` code dependency graph (`crates/runtime/src/code_intel/graph.rs`) in Cockpit MCP (Code Mode, read-only & remote allowlists) with real import/module resolution (Rust multi-crate, TS/JS, Python, Go, Kotlin/Java, C/C++, Luau), Git co-change edges, OS user-cache persistence, and `hubs`, `path(from,to)`, and `neighbors(file,depth)` queries.
- Cut desktop CPU, RAM, and disk overhead across Windows, macOS, and Linux: direct `paint_image` pet rendering + unified 90 ms animation tickers, ultra-lightweight `cockpit-cli-shims` crate (`cockpit-exec` ~340 KB / `cockpit-shim` ~380 KB) with automatic self-heal & OTA sync, incremental SQLite vacuum, and WebView2/session cache hygiene.
- Upgrade token optimizer & preserve dynamic MCP activation: stop `cli_filter`/JSON collapse corruption in Code Mode, pin `cli_epoch_effort` on resumed turns, order `STATIC -> DYNAMIC -> USER_REQUEST` for KV-cache hits, add `go`/`eslint`/`ruff`/`mypy`/`pyright`/`biome` CLI shims, persist AI-enabled bridges (`ai-activated-bridges.json`), and enable `ENABLE_TOOL_SEARCH=true` for multi-MCP Claude sessions.
- Upgrade mobile (Android & iOS) parity and sub-50 ms LAN / ~150 ms 4G latency: render attachments, file chips, thinking, modified files, task plans, and usage in turns, remove the chat divider, add 2-way per-chat model/effort (`XHigh`)/profile sync via `POST /v1/thread/config`, wake desktop GPUI via `flume` event channel on remote POSTs, add long-poll `GET /v1/state?wait=0..10`, and decouple mobile outbox sends from polling/LAN probes.
- Fix Cockpit bugs & cross-platform releases: accept `action:"list"` in `cockpit_tasks`, invalidate AGY model cache and refresh/failover cleanly on `invalid model selection`, suppress false bug entries when stale AGY HTTP 400 / OpenCode sessions auto-heal on retry 1/1, split secret-detector prefixes in `.rodata` to fix macOS release packaging false positives, and include `cockpit-cli-shims` in `auto-version.yml` `Cargo.lock` bumping.

## 0.2.173 (2026-12-25)

- Upgrade Predictive Text across Desktop (Windows/macOS/Linux), Android, and iOS: add bilingual English + Spanish mid-sentence clause & collocation continuations, trailing-preposition recent-file injection (`"arregla en "` / `"fix in "` -> active file), live conversation word harvesting + curated EN/ES vocabulary completion, stricter project isolation and `count >= 2` gating so one-off typos/rants never hijack suggestions, prioritize contextual AI replies over stale history, and add legible ghost contrast + an inline `Tab` hint badge on Desktop.
- Fix reported tool errors: bypass `cli_shims/` inside `cockpit_diff_radar` (`diff_radar.rs`) so internal `git diff` never fails on stale shims, gate the `Suite-IPC` prompt hint (`hints.rs`) behind `pc_control`, and add single-file `{path, pattern}` inference test coverage in `codemode.rs`.

## 0.2.172 (2026-12-25)

- Fix OTA updater (`ota.rs`) to atomically update sibling `cockpit-mcp`, ship a dedicated console-subsystem `cockpit-shim.exe` on Windows, sync `%LOCALAPPDATA%\agent-orchestrator\bin\cockpit-mcp.exe` from headless `cockpit-mcp` instead of overwriting it with the GUI binary, refresh `cli_shims/`, and remove applied `updates/v*` folders immediately after install.
- Fix Windows CLI shims (`cli_filter`) so `git`, `cargo`, and `npm` run through console-subsystem `cockpit-shim.exe` (preserving synchronous execution, captured output, and `$LASTEXITCODE` in PowerShell 5.1), fix `writing_log_file()` using `GetFileType == FILE_TYPE_DISK` so piped agent shells actually filter and save tokens, and add `--supports-cli-shims` probing so stale binaries never break agent shells.
- Tighten automatic disk cleanup (`cleanup.rs`) to purge expired `updates/cockpit-updater.*`, already-installed `updates/v*` directories, and stale `bin/cockpit-{mcp,shim}.{old,staging}.*` leftovers after 60s.

## 0.2.171 (2026-12-25)

- Cut desktop CPU, RAM, and disk usage across Windows, macOS, and Linux: SQLite WAL-only autosaves, 15-min dormant VPN monitor, refcounted wake-lock thread, adaptive idle sysinfo/queue polling, 1-per-line `StyledText` diff rendering, zero-clone model lookups, and automatic pruning of stale updates/history/logs.
- Close token optimizer leaks and restore lossless compression: eliminate turn-1 `[Math-Music-Lab]` false positives, deduplicate `[Parallel sessions]` per workspace, restore `cli_filter` shims + Claude hook via `cockpit-mcp`, replace hard 8 KB Code Mode truncation with `@spill:<id>`, fix `speculative_cache` keys/prefetch, and wire `StreamLoopGuards` into live headless turns.
- Upgrade Predictive Mode to bilingual English + Spanish across Desktop, Android, and iOS: auto-detect language from the user's draft, filter synthetic/secret prompt contamination, preserve accents in Markov completions, add `Esc` dismissal + `Option+Right` macOS word-accept, and add interactive zero-cost predictive chips (`/` commands, `@files`, phrase completions, and contextual follow-ups) on Android and iOS.
- Improve Android and iOS battery, scroll smoothness, and memory: stop remote polling in offline local AI mode, add idle 304 polling backoff and 60s LAN re-probes, cache and downsample inline/pet images, compact local AI history to a 16k-char budget, and show Pro Mode step/token telemetry on completed turns.

## 0.2.170 (2026-12-25)

- **Cockpit & Mobile:** Cross-platform speed, token optimizer fixes, and bilingual EN/ES predictive mode.

## 0.2.169 (2026-12-24)

- **Runtime & UI:** Prevent AGY --model/--effort conflict and 1px fullscreen gap.

## 0.2.168 (2026-12-24)

- **UI & Runtime:** Symmetric right-panel overlay, multi-hop subagent billing failover, and RAM/CPU/disk tuning.

## 0.2.167 (2026-12-24)

- **UI & Runtime:** Responsive top breadcrumb & panel auto-collapse, zero-freeze predictions, lossless Guiar, and subagent billing failover.

## 0.2.166 (2026-12-24)

- **Runtime & UI:** Wire adaptive effort, Anthropic 1h KV-cache, gzip/long-poll events, and shared HTTP pools.

## 0.2.165 (2026-12-24)

- **All Os:** 2026 token-saving upgrades and desktop/android/ios perf fixes.

## 0.2.164 (2026-12-24)

- **MCP & CI:** Infer readonly flat ops in cockpit_execute and pin macos-15 runners.

## 0.2.163 (2026-12-24)

- **UI & Runtime:** Optimize speed, RAM, token efficiency, and upgrade predictive chat.

## 0.2.162 (2026-12-24)

- **Release:** Pass -p orchestrator-ui -p orchestrator-runtime with both --bin targets.

## 0.2.161 (2026-12-24)

- **Release:** Build both orchestrator-ui and cockpit-mcp binaries in release workflow.

## 0.2.160 (2026-12-24)

- **Runtime:** Add open cockpit_suite_live IPC hook, MCP redundancy suppression, and Suite-IPC routing hints.

## 0.2.159 (2026-12-24)

- **Release:** Package cockpit-mcp & harden CLI shims; perf + token-savings pass.

## 0.2.158 (2026-12-24)

- **Performance:** Optimize runtime I/O, caches, CLI shims, MCP dispatch, and UI persistence.

## 0.2.157 (2026-12-23)

- Stop premature turn-3 session rotations, fix Code Mode task/file tracking and silent persistent steps, and eliminate repeated prompt/read-dedup token leaks.
- Fix Claude re-login on boot with local-first credential inspection, safe `/usage` probing, VPN-ready gating, atomic `~/.claude.json` writes, and unified cancellable multi-AI login flows.
- Cut idle CPU, process spawns, and UI frame work across VPN monitoring, workspace SQLite persistence, streaming writers, macOS/Linux overlays, and shared 30 FPS animations.
- Reorganize Usage & Quotas into a 2-column Live Quotas + Session Breakdown by Model view, move Blind A/B Comparison out of `+`, promote AI Accounts and Devices & QR in Settings, and add one-click device removal and install-on-exit auto-updates.

## 0.2.156 (2026-12-21)

- Show the custom background photo in solid (non-glass) mode instead of painting the theme background over it.
- Restore Claude effort levels and context size by ignoring the badges-only model catalog.
- Display dotted model versions (`Claude Sonnet 5.6`).

## 0.2.155 (2026-12-22)

- **Fix:** Filter AGY system_message leaks, load Claude v1 models, clean skills modal.

## 0.2.154 (2026-12-21)

- **Skills:** Unify cross-engine skill discovery, sync, MCP prompt hints, and permissions.

## 0.2.153 (2026-12-21)

- **Feature:** Auto-sign Android APK in release, per-chat subagent panel, and Liquid Glass mobile chat overlays.

## 0.2.152 (2026-12-21)

- **Fix:** Exact maximized frame on Windows; MCP tool error resilience.
- Legacy_frame: maximized window fills work area exactly (no offset).
- Cockpit_tasks: accept items/steps alias and nested ops batches.
- Pc_run_command_queued cancel on finished job is a no-op, not an error.

## 0.2.151 (2026-12-21)

- **UI:** Harmonize liquid glass panel tint per theme, add wallpaper backdrop and sidebar menu polish.

## 0.2.150 (2026-12-20)

- Tighten spacing between chat actions and model picker to 2px.

## 0.2.149 (2026-12-20)

- Group chat actions under + and restore lighter glass panels and full GPU maximization.

## 0.2.148 (2026-12-20)

- **UI & Runtime:** Harden AGY permissions, stabilize UI/tray/ring animations, and cut streaming stalls.
- Runtime: allow safe project dev commands in AGY AcceptEdits profile, add AGY MCP call_mcp_tool hint, tighten diagnostics/recovery & trust hooks, migrate Work space label, fix codemode/schema hints.
- Ui: offload tray badge updates off GPUI thread, smooth continuous usage_ring animations, reduce cloud/remote streaming tick stalls, fix header/sidebar collapsed logo & thread/steer/fork state.

## 0.2.147 (2026-12-20)

- **UI & Runtime:** Brand space dropdown, project-free chat, code-only coordinator, and theme-tinted composer.

## 0.2.146 (2026-12-20)

- **Runtime:** Respect inherited CI env value in run_checks unit test.

## 0.2.145 (2026-12-20)

- **UI & Runtime:** Spaces UX, Liquid Glass parity, mode-aware MCP read-only profile, session audit and run_checks.

## 0.2.144 (2026-12-20)

- **UI & Runtime:** Simplify model popover with Options sub-view, pill sliders, and numeric cockpit_tasks IDs.

## 0.2.143 (2026-12-20)

- **Runtime:** Add nested cockpit_execute recovery hints and filter Windows pc_ui_tree window misses.

## 0.2.142 (2026-12-20)

- **UI:** Match macOS dark/light Liquid Glass parity on Windows and keep backdrop stable on side drawers.

## 0.2.141 (2026-12-20)

- **UI:** Add opt-in GPU blur for rounded Windows 10 windows and refine glass contrast.

## 0.2.140 (2026-12-20)

- **UI:** Restore rounded Win10 corners with region-clipped blur, unified Liquid Glass side panels, compact header title.

## 0.2.139 (2026-12-20)

- **UI:** Clean Win10 Acrylic frame, continuous top chat fade, and macOS-parity Liquid Glass sidebars.

## 0.2.138 (2026-12-20)

- **UI:** Reduce persistent-mode polling chatter and continuation prompt overhead.

## 0.2.137 (2026-12-20)

- **UI:** Remove redundant back-to-menu button next to close in right panels.

## 0.2.136 (2026-12-20)

- **UI:** Continuous Liquid Glass backdrop, non-overlapping header, and compact Areas pill.

## 0.2.135 (2026-12-19)

- **UI:** Real Liquid Glass optics, frame-exact panel cutouts, and Win10/11 rounded corners.

## 0.2.134 (2026-12-19)

- **UI & Runtime:** Sidebar spaces + Alt shortcuts, per-chat persistent mode, CLI speed tiers, helium delegate fix.

## 0.2.133 (2026-12-19)

- **UI:** Eliminate startup freeze across OSes, keep full-width header above right panel, and return to panel menu on sub-panel close.

## 0.2.132 (2026-12-19)

- **UI:** Strip [CONTINUE_WORK] live/intermediate markers and honor persistent backoff timer.

## 0.2.131 (2026-12-19)

- **UI:** Align right panel below Windows titlebar and open panel menu inside right drawer.

## 0.2.130 (2026-12-19)

- **MCP:** Infer cockpit_timer action/aliases and fallback flat tool when ops is empty.

## 0.2.129 (2026-12-19)

- **App:** Prevent freeze on update/close and add per-CLI VPN routing hub.

## 0.2.128 (2026-12-19)

- **MCP:** Accept text/content/value/instruction/index aliases for cockpit_settings rules.

## 0.2.127 (2026-12-19)

- **Runtime & UI:** Non-blocking workspace persistence, sqlite store, codemode subagents, diagnostics & license update.

## 0.2.126 (2026-12-18)

- **MCP:** Accept brief/prompt/instructions/description aliases for cockpit_delegate_agent task.

## 0.2.125 (2026-12-17)

- **Mobile & Desktop:** Full-width chats drawer, auto-detect account PCs & clear expired cloud session.

## 0.2.124 (2026-12-17)

- **Cockpit:** AGY 400 session self-heal, bot chat isolation, github bridge & MCP aliases.

## 0.2.123 (2026-12-17)

- Refine Dive In Mode cursor size across macOS, Windows, and Linux v0.2.123.

## 0.2.122 (2026-12-17)

- Add Dive In Mode for macOS, Windows, and Linux v0.2.122.

## 0.2.121 (2026-12-17)

- **MCP:** Flat {tool,args}/ops_json schema to prevent AGY null-ops drops & fix Linux mcp_gate stem.
- Expose optional flat {tool,args} and ops_json/steps_json in cockpit_execute & cockpit_batch schemas (remove required:ops) while staying <=350 tokens (98.36% reduction).
- Guide [Coordinator], [Cockpit tools], and MCP instructions to dispatch large delegate/patch payloads as separate parallel flat {tool,args} calls instead of packing multi-KB briefs into one ops array.
- Fix bridges::mcp_gate::program_stem_lower to split on both / and \\ so Windows paths parse identically on Linux/macOS CI.

## 0.2.120 (2026-12-17)

- **Cockpit:** Skills 2026 UX/dedup, native subagent liveness watchdog, Code Mode null-op resilience & stage_only self-rebuild.
- Built-in Team & Non-Code skills, Tier-1/Tier-3 progressive disclosure, per-chat pin/mute/dedup, /skill command, category tabs & live composer chips (Win/Mac/Linux).
- Native CLI subagent transcript liveness probe (long_run_liveness.rs) to avoid false silent-hang watchdog triggers.
- Resilient cockpit_execute / cockpit_batch payload handling (null-op diagnostics, JSON string/object ops, additionalProperties:true).
- **Cockpit:** Zero-spawn MCP gate, headless cockpit-mcp bin, 30 FPS spinner, parallel cached status & lossless cli_filter/dedup.
- **Cockpit:** KV-cache, Auto-Lean selective bridges, Code Mode UI, 60/30 FPS spinners, runtime & mobile optimizations.

## 0.2.119 (2026-12-16)

- Add guided CLI activation, scoped pins and round workspace icons, clear titlebar overlays v0.2.119.

## 0.2.118 (2026-12-16)

- **Fix:** Construct HTTP origins using bound service ports and reject malformed local authorities.
- **Fix:** Validate terminal ports, scan wide strings correctly and clean Xcode icons.
- **Fix:** Scrub regenerated Mac icon metadata before signing.
- **Docs:** Document offline signing and Drive guard scope.
- **Fix:** Distinguish SVG token names from credentials and gate release drafts on all platforms.
- **Fix:** Isolate and inspect five-platform builds, scrub assets and validate Drive connections.
- Validate Canva and Drive calls, handle task batches and image quotas, and resolve macOS windows by title.

## 0.2.117 (2026-12-15)

- Cockpit v0.2.117: workspace views, persistent tasks, per-engine permissions and release fixes.

## 0.2.116 (2026-12-15)

- **Tests:** Make whats_new date timezone-independent and normalize CRLF in colab python scripts.

## 0.2.115 (2026-12-15)

- **Approvals:** Enforce Turbo/FullAutoBypass without spurious prompts across platforms.

## 0.2.114 (2026-12-14)

- **MCP:** Cloudflare Code Mode (2 tools: cockpit_search + cockpit_execute) + TSV/MD compression.
- Cockpit v0.2.114: fix corner bleeds, Coding icon, ⌘ font & token-saving defaults.
- **macOS:** Strip all xattrs before codesign to prevent iCloud detritus failure.

## 0.2.112 (2026-12-14)

- **UI & Runtime:** Polish rounded surfaces, shortcut glyphs, 270px sidebar, and exact session restore (v0.2.112).
- Eliminate square-corner background bleed in modals, pet ambient glow/rim, and chat header banners.
- Remove double-bordered personal composer wrapper in main chat.
- Fix Coding preset icon (`SquareTerminal`) + flex_shrink_0 across all preset pills.

## 0.2.111 (2026-12-14)

- **Cockpit:** V0.2.111 Liquid Glass 20-95%, softer 23 themes, PlusJakartaSans-Light, flat emoji spacing & unified Appearance.

## 0.2.107 (2026-12-13)

- Unify interface zoom across text, icons, controls, spacing and hit areas in uniform 20% increments (`20%` to `200%`).
- Enforce WCAG contrast for rest, hover and pressed action buttons across all 23 palettes and keep light/dark surfaces legible.
- Add per-device Chat Accessibility controls (size, spacing, compact mode) to Cockpit iOS and Android.
- Improve desktop companion reduced-motion handling, drag anchors and Wayland profile identity.

## 0.2.106 (2026-12-13)

- Keep terminal sessions, drafts, command output and timer controls separate for chats in the same project.
- Use the active chat for /run and scope command listings and cancellation to the owning chat.
- Add keyboard access and accessible labels to CLI controls. Record MCP failures with empty error results.

## 0.2.105 (2026-12-13)

- Desktop accessibility settings offer live previews, text size, link underlining, list density, compact chat, group spacing and zoom.
- Opt in to two queued processes from separate chats under Usage > Performance. Each chat stays ordered and resource limits still apply.

## 0.2.104 (2026-12-13)

- Run Colab jobs for proportional image enlargement, background removal, SRT transcription and video processing from chat or MCP.
- Preserve Python indentation in 3D and audio jobs. Keep existing output files and support quoted paths.
- Use the selected SSH identity for the Colab model and its proxy. An automatic request can retry on T4 after an HTTP 503. Stop only the selected session, including after a failed download.

## 0.2.103 (2026-12-13)

- When Computer Use reports a closed connection, Cockpit now queues a reminder to reconnect and check the last action before trying again. It never replays the input.

## 0.2.102 (2026-12-13)

- Dismiss an individual alert from the keyboard. The accessible button name includes the chat title.
- Show completed background chats in the selected language when opening Triage.

## 0.2.101 (2026-12-13)

- Open /cli to find local AI programs, pin up to four and switch between project sessions.
- Preserve MCP settings and PC control permissions. Report oversized batches before running any steps.
- Check OAuth expiry and Google setup. Add the ElevenLabs remote MCP and a read-only adapter for current gws.
- Bundle Media Studio scripts. The explicit elevenlabs_tts and elevenlabs_sfx actions use ELEVENLABS_API_KEY separately from OAuth.

## 0.2.100 (2026-12-13)

- See companion activity even with the chat bubble closed. Releasing the command queue lock explicitly lets Cockpit recover interrupted jobs while another process starts. A closing MCP bridge leaves later jobs for the next client or the desktop worker.
- Tab now reaches the assistant presets, pet colors, links and coordinator switch.
- Tab to a chat title and press Delete or Backspace to review the Trash confirmation. Cancelling an exchange deletion returns keyboard focus to the timeline.
- If a project folder is offline, its chats, drafts and queued files stay with that project. Reconnect the folder or choose a new one before sending.
- Live corrections keep their full text and file paths, including when you choose Send now or the next turn starts automatically.

- Quick actions leave draft attachments alone. Editing a queued message keeps the original draft separate, even when another message moves to the front. Save or cancel to return to the draft.
- Reopen a chat to continue a queue edit. Cockpit saves file references and checks quoted lines against their source before sending.

- Keep code quotes, pending attachments and project drafts in the chat or project where they started. An undo that finishes after you switch chats leaves the current draft intact.
- Chat shortcuts skip Trash. If a queued message disappears while you edit it, the composer keeps your text and files.

- The Cluster connector can read a task’s comments and status by task ID, separately from channel messages.

- Forked chats keep the project and selected history. Each has separate private rules and a fresh provider session.
- Updating a subtask keeps it under its parent. Unknown task IDs no longer add empty rows.
- Moving a chat or project to Trash pauses queued work. A timer for a removed conversation cannot run in the active chat.
- On iPhone, the chat, menu and welcome screen follow your text size. The chat title stays out of the way while the menu is open. On Mac, system permission prompts explain access in English or Spanish.
- On iOS and Android, ignore stale refreshes when leaving the app. Screen readers can announce the ten assistant colors by name in English and Spanish. Message and search hints now use the active palette for contrast.
- Keep queue and terminal status valid JSON for long build logs. The job ID, status and exit code stay readable even when the output is shortened.
- Speed up panels, trim composer travel and honor reduced motion. Limit thumbnail decoding to two concurrent files and release replaced browser frames as they arrive.
- Keep chat controls and history in place during updates. Give web actions 44 px touch targets and animate the drawer, changes and notices only when motion is enabled.
- Read a queued command by ID and flag interrupted jobs after their worker and process exit. Keep the last output without replaying a command.
- Restore MCP startup in Codex CLI and delegated sessions. Look up tools by name without loading unrelated schemas. Reuse the catalog within each permission profile.
- Add Firecrawl, Perplexity, PostHog and Composio to the bridge catalog. Detect local Chrome before falling back to the work profile. Locate command line tools when the build queue starts from the desktop.
- Announce new replies, queue changes and delivery errors in the web chat. Keep drafts when a message fails and preserve focus during updates.
- Ask for notification access only from the bell button. Isolate runtime test data so a simulated logout cannot overwrite paired devices or append events to the real audit log.

### Español (2026-12-13)

- Las acciones rápidas dejan los adjuntos en el borrador. Puedes editar un mensaje en cola aunque otro pase al primer lugar. Al guardar o cancelar recuperas tu borrador.
- Al reabrir el chat puedes continuar la edición en cola. Cockpit guarda las referencias a los archivos y verifica el código citado antes de enviarlo.

- Las citas de código, los adjuntos en curso y los borradores se quedan en su chat o proyecto. Si cambias de chat mientras se deshace un cambio, se conserva el borrador actual.
- Los atajos de chat omiten la papelera. Si un mensaje en cola desaparece mientras lo editas, se conservan el texto y los archivos.

- El conector de Cluster permite consultar el estado y los comentarios de una tarea por su identificador, por separado de los mensajes de canal.

- Las ramas conservan el proyecto y el historial elegido. Cada chat tiene sus propias reglas privadas y una sesión nueva.
- Las subtareas conservan su posición al actualizarlas. Los identificadores inexistentes ya no crean filas vacías.
- Al enviar un chat o proyecto a la papelera, se pausa la cola. El temporizador de una conversación eliminada ya no se ejecuta en el chat activo.
- En iPhone, el chat, el menú y la bienvenida respetan el tamaño de texto que elijas. El título del chat deja de estar activo mientras el menú está abierto. En Mac, las solicitudes de permisos explican el acceso en español o inglés.
- En iOS y Android, las respuestas pendientes al suspender la app ya no cambian la vista al volver. El lector reconoce diez colores del asistente y el texto de ayuda usa la paleta activa.
- La cola y la terminal conservan el identificador, el estado y el código de salida al acortar registros largos.
- Los paneles se abren más rápido y el editor se desplaza menos. Se respeta el movimiento reducido. La galería procesa un máximo de dos archivos a la vez y el navegador libera el fotograma anterior al recibir otro.
- El chat web conserva el foco y el historial durante las actualizaciones. Las acciones táctiles miden al menos 44 px y el menú, los cambios y los avisos respetan la preferencia de movimiento.
- La cola consulta cada comando por su identificador. Si desaparecen el coordinador y su proceso, conserva la última salida y marca la interrupción sin repetir el comando.
- Se corrigió la conexión MCP de Codex y sus subagentes. La búsqueda por nombre devuelve solo la herramienta solicitada y reutiliza el catálogo según los permisos.
- Puentes MCP incluye Firecrawl, Perplexity, PostHog y Composio. El navegador local comprueba primero Chrome principal. La cola encuentra las herramientas de desarrollo al abrir la app desde el escritorio.
- El chat web anuncia respuestas, cambios de cola y errores de envío. Conserva el borrador cuando falla la entrega y mantiene el foco al actualizarse.
- Solo la campana solicita permiso para notificaciones. Las pruebas de conexión usan datos temporales para evitar que un cierre de sesión de prueba sobrescriba los dispositivos emparejados o añada eventos al historial real.

### Earlier changes (2026-12-13)

- Give icon buttons and composer actions accessible names, mark disabled controls, and improve keyboard navigation in the header and sidebar.
- Check known Canva edit fields locally with `validate_edit`. Review drafts with the current Canva tools and distinguish destination folder access from local permissions.
- Keep distinct recovery tips for concurrent MCP failures. Recover Chrome page selection, handle macOS capture and session errors, and point to the updated Roblox Assemblies guide. See the [optional Codex hooks](docs/mcp-guard.md).

## [0.2.99] - 2026-12-12

- Deliver a recovery tip on the next Cockpit tool response in the affected run. Preserve the original error and never replay desktop input.
- Keep local Suite release checks discoverable in compact tool modes. Validate Studio targets and point to the current Data Stores guide.
- Give delegated agents isolated in-memory checklists without changing the parent plan.

## [0.2.98] - 2026-12-12

- Recover a missing Coordinator folder from the same chat's open project. Keep delegation inside that project.
- Save plans in the project folder, isolate them by conversation and report failed writes.
- Scroll task lists independently of chat. All agents can track progress without desktop control. Read-only sessions keep the checklist in memory.

## [0.2.97] - 2026-12-12

- Keep desktop pet greetings and pinning independent of live peer windows. Coalesce native Windows moves and limit animation work for groups.
- Add a private GitHub-verified Cockpit inbox with app and platform filters, opt-in reporting, and offline retry.
- Query suite releases with local GitHub CLI access. Distinguish a missing window ID from an unavailable Windows native pipe.

## [0.2.96] - 2026-12-12

- Desktop pets move between connected monitors and recover when a display disconnects.
- Use white neutral icons on transparent toolbars and keep high contrast overrides.

## [0.2.95] - 2026-12-12

- Start new profiles with Pit. Pick a shape and eyes, expand the pixel grid or pin multiple pets side by side.
- Assign extra assistants to projects, chats and tasks. Removing one archives its history and keeps private notes separate.
- Control subagents from the effort selector. Turn Coordinator off to keep the selected model.
- Select multiple exchanges on the developer timeline. Simple mode offers Clear chat and preserves memory, stars and drafts.
- Keep the current turn active while Codex reconnects so a temporary disconnect cannot prompt a duplicate run.

## [0.2.94] - 2026-12-12

- Match the assistant shortcut to the other sidebar buttons and pause embedded pet animation in inactive windows.
- Pin rules directly from the chat composer. Each conversation keeps its own rules, including after a restart.
- Keep project instructions in project settings and apply them to new and resumed chats.
- Include all saved rules on each turn and report storage errors or limits before confirming a change.

## [0.2.93] - 2026-12-12

- Group the 18 existing palettes into four collections and keep saved IDs on desktop, web, iOS and Android.
- Place Drafts beside New chat, group assistant actions and isolate Windows caption controls from drag regions.
- Give custom pets action-specific animations and support walking on visible message and composer edges.

## [0.2.92] - 2026-12-12

- Show update results in Settings and What's New, keep restart available, and save the live composer before restarting.
- Use the system WebView identity and offer a manual browser handoff for Canva, including Linux.

## [0.2.91] - 2026-12-12

- Open Drafts from the sidebar to resume unsent messages. Save chat text automatically and keep new conversations separate by project.
- Restore the correct composer after changing chats, switching split panes or restarting the app.

## [0.2.90] - 2026-12-12

- Center the chat timeline beside the sidebar. Preview individual exchanges and confirm before removing them or clearing a conversation. Preserve starred exchanges, drafts and memory.
- Give custom pets four original flight goggle expressions and a curved blink.
- Distinguish tool restrictions, capture interruptions, intentional closes and unsupported Canva operations in diagnostics.

## [0.2.89] - 2026-12-12

- Keep the edit and add buttons inside one assistant pill on iOS and Android, including with multiple profiles.
- Highlight the dialog close button when it receives keyboard focus.

## [0.2.88] - 2026-12-12

- Center the assistant editor in the full window, align choices to the left and keep Save visible while scrolling.
- Match the assistant button to the main sidebar pill for one or several profiles. Keep touch controls accessible on phones.
- Shorten modal and list transitions, animate only the selected tile and respect reduced motion on macOS and Windows.

## [0.2.87] - 2026-12-11

- Connect to a running Cluster desktop session. Query selected tasks and chats, change assignments and restore items from the library.
- Keep the current request intact when trimming old context. Use the chat's selected model and limit local Turbo approvals to the requested tools.
- Refresh desktop pets with the display, reuse recent animations and improve their silhouettes and eyes. Align the editor and preview on the right.
- Use GitHub publication times in the local time zone for What's New.

## [0.2.86] - 2026-12-11

- Use a single patched ZIP library for office files and desktop updates.
- Add and edit assistants from a trusted iPhone or Android phone with a live character preview. Each assistant keeps its own conversation.
- Show a conversation in just one place when its folder is expanded. Keep archived and trashed conversations out of the mobile drawer.
- Apply the selected model and effort to the intended chat. Avoid loading extra tools when common words happen to contain short tool names.
- Keep walking animations in time and restore desktop pet stacking on macOS and Windows without taking focus.

## [0.2.85] - 2026-12-11

- Add multiple assistants, individual chat histories, original character shapes and pet interactions.
- Restore deleted tasks using Undo and dismiss transient notices after 20 seconds.
- Display the local date of a release and keep manually selected models when the list changes.

## [0.2.6] - 2026-12-09

### Added
- **Async Chat Image Gallery, ★ Favorites & 48h Auto-Cleanup:** Eliminated startup and open-chat UI freezes on long conversations (even with thousands of images) by moving thread image indexing off the UI thread (`background_executor`), fixing O(N²) dedup to O(N), capping inline thumbnails per turn (6 + `+N más en Galería`), and paginating the right-panel gallery newest-first (24 per page + `Mostrar más`). Added persistent **★ Favorita** toggles (`favorite_images.json`) and automatic 48-hour retention cleanup (`prune_expired_chat_images_in`) for non-favorite images with graceful expired placeholders.
- **What's New Version Popup (`ActiveModal::WhatsNew`):** Shows a localized ES/EN changelog modal automatically once after updating to a new version (`last_seen_version.txt`), also accessible anytime from Settings → Version → `Novedades`.
- **Blender → Roblox Studio QA & UGC Validation (`cockpit_roblox_audit`):** Added `$0` live Studio `import_verify` (bounds vs R15, `MeshPart <= 175`, `SurfaceAppearance` PBR check, `Anchored`, grounding raycast, backdoor script scan, and atomic `ChangeHistoryService` `auto_fix`) and `ugc_audit` (Marketplace Accessory, Layered Clothing `WrapLayer`, and R15 Avatar + `WrapTarget`/`FaceControls` validation with `auto_setup_avatar` guidance).
- **Official Roblox Studio MCP Wiring & Video Playtest Verification:** Routed official Studio MCP tools (`generate_mesh`, `generate_material`, `generate_procedural_model`, `auto_setup_avatar`, `segment_mesh`, `search_asset`/`insert_asset`) across skills/hints and extended `/verify-play` with motion verification (`character_navigation` + `user_keyboard_input` + `video_capture` → `cockpit_video_keyframes`).

## [0.2.5] - 2026-12-08

### Added
- **Per-Project Settings (`Proyectos` Modal & `.cockpit/project.json`):** New `Proyectos` section in the bottom-left menu with a 2-column modal for per-project rules (`.cockpit/rules/learned.md`), active-chat rules, project defaults (permissions, model, effort, Caveman, lean MCP), per-project MCP bridges, Stop-Gate verification command, harness instructions, and `.cockpit/hooks.json` trust.
- **Autonomous AI Harness Config (`cockpit_settings`):** Extended `cockpit_settings` MCP tool with `project_get`, `project_set`, `rule_list`, `rule_add`, `rule_remove`, and `rule_clear` (live-synced to the UI) and removed the intrusive composer Pin button/banner.
- **Level A + Background Level B Context Compaction:** Tail-biased code-balanced excerpts, `OPEN_TASKS`/`VERIFIED`/`DECISIONS`/`DEAD_ENDS` sections, `INITIAL_GOAL` + `ACTIVE_GOAL` pivoting, `CONSTRAINT` question/quote filtering, untracked-aware structural micro-diffs, TOC-indexed snapshots, and precomputed background `CompactionAnchor` with automatic Level A fallback.
- **Persistent Frecency Autocomplete (`autocomplete_usage.json`):** `/commands`, `@files`, and inline ghost-text now rank by persistent frequency + recency instead of dropping popular entries.
- **`asset-art-director` Auto-Skill & Custom YAML `triggers:`:** Built-in visual curation skill for Blender/Roblox 3D assets plus `.cockpit/skills/` YAML `triggers:` auto-activation.

### Fixed
- **Smooth GPU-Isolated Spinners (`orbital_arc` & `thinking_ripple`):** Isolated spinner animations into a dedicated GPUI view using monotonic `Instant` phases and subpixel GPU transforms (0 `AgentCockpitApp` re-renders per frame).
- **UI Polish:** Clean SVG `Download` icon, streamlined sidebar `Atención` section (Error / Approval / Ready only), and clearer `Temas` label in the profile menu.
- **Diagnostics & MCP Hardening:** Flexible `fs_fast_context` query parsing (strings and objects), preserved `[Timeout]`/`[Error]` reasons in compacted subagent diagnostics, higher sync `read_only` delegate timeout (`145s`), and clearer Supabase DB auth error tagging.

## [0.2.4] - 2026-12-07

### Fixed
- **macOS UI Thread Freeze (Beachball) on Send:** Moved skill expansion, optional-bridge workspace scanning, SQLite memory lookup, and handoff/merit enrichment off the GPUI main thread in `dispatch_turns.rs` (`cx.background_executor()`).
- **Non-Blocking Agent Launch & Faster Turn Completion:** Offloaded `spawn_agent_headless` to `tokio::task::spawn_blocking` in `orchestrator.rs` (with pending-cancel tracking) and reduced post-result exit wait from `3s` to `500ms` in `headless.rs`.
- **SQLite Lock & Repeated DDL Overhead:** Added `1500ms` `busy_timeout` and per-path `OnceLock` schema initialization cache in `memory_db.rs`.
- **macOS `scutil` & Non-Git `git` Shim Guard:** Cached `this_device_label()` via `OnceLock` in `lan.rs` so `scutil` is never called repeatedly on the UI thread, and added pure-Rust `.git` ancestor guards before spawning `git` in `compact_context/text.rs`, `git_diff_helpers.rs`, and `turn_steer_fork.rs`.

## [0.2.3] - 2026-12-06

### Added
- **In-App 1-Click OTA Auto-Updater (macOS, Windows, Linux):** Automatically detects new GitHub Releases on startup and every 4 hours, downloads and verifies the archive silently in the background (`.tar.gz` with signed `Cockpit.app` on macOS, `.zip` on Windows, `.tar.gz` on Linux), clears macOS quarantine, and atomically replaces & relaunches Cockpit on 1 click (`Reiniciar y actualizar` / `Actualizar`) with rollback protection and an `Auto-actualizar` toggle in Settings.
- **20+ Built-in 2026 Skills & Blender→Roblox PBR Pipeline:** Auto-activating skills, `blender-studio` preset, 1-click `blender_to_roblox_pbr`, and Roblox Studio `ensure_edit` recovery + UI/anti-exploit checks.

### Fixed
- **macOS MCP Hang (`cockpit-mcp` Quarantine/Codesign):** Use `current_exe()` directly inside `Cockpit.app` on macOS/Linux instead of copying the binary outside the signed bundle (and auto-heal existing `mcp_config.json` entries).
- **Git Checkpoints Hanging on macOS / `$HOME`:** Pure-Rust `.git` ancestor check (never spawns `/usr/bin/git` without `.git`), `$HOME`/root exclusion (avoids macOS TCC prompts), 4s subprocess timeout, and off-thread `checkpoints::finish`.
- **macOS App Nap & 4G Relay Mobile Sync:** Added `NSAppSleepDisabled` to macOS `Info.plist`, raised 4G Relay per-minute burst limits (`180/300/600 req/min`), whitelisted `/v1/approvals` + `/v1/approvals/decide` in Relay 4G, increased remote publish cadence during active runs (~900ms), and fixed PWA status display.
- **UI `"Pensando…"` State Machine & Codex Warning:** Flush buffered `MarkdownDelta` before `Completed`/`Error`/`StatusChanged`, guard stale `StatusChanged` events against closed runs, show real `status_reason` in thinking indicator, pass `-c approval_policy="never"` to non-interactive `codex exec`, and reap Unix child process groups (`-PGID`).

## [0.2.2] - 2026-12-03

### Added
- **Interactive Command Approvals (PC + 4G Mobile):** High-risk shell commands can be approved once, allowed for the session, or denied live from Desktop or the 4G companion web/mobile client.
- **`cockpit.json` Worktree Lifecycle Hooks:** Portable per-repo `.env`/path copying and `runOnWorktreeCreate` / `runOnWorktreeRemove` hooks with path-traversal protection.
- **ANSI/VT100 Embedded Terminal v1:** Colored ANSI spans, carriage-return progress updates, clear-screen sequences, and live PTY resize.
- **Clean First-Run UX & Distribution Templates:** Streamlined onboarding/welcome screen, updated 1-line installers (`install.sh` / `install.ps1`), Homebrew Cask (`scripts/homebrew/cockpit.rb`), and WinGet manifest (`scripts/winget/M4QSZ.Cockpit.yaml`).

## [0.2.1] - 2026-12-03

### Fixed
- **macOS Startup Deadlock:** Avoided `gpui_ce_macos 0.3.0` startup deadlock on Apple Silicon.

## [0.2.0] - 2026-12-03

### Added
- **Ed25519 `ckpt2` Cloud Licensing & Zero-Subsidy Managed 4G Relay:** Asymmetric offline/online license verification (`crates/runtime/src/license.rs`), 1-click Managed 4G Relay auto-connect over WebSocket Hibernation (`scripts/relay-worker/worker.js` + `relay_bridge.rs`) with per-tier daily request/bandwidth/push/Canva/WhatsApp fair-use quotas, and automatic Managed Live Voice short-lease renewal.
- **Canva Editable Template Studio 2026** builds editable PowerPoint packs for Canva and includes previews, rebranding, resizing, and sales-kit exports.
- **WhatsApp Business 2026** connects to Meta's WhatsApp Business Cloud API with Coexistence support and local SQLite FTS5 message search.
- **macOS release packaging** adds a draggable Apple Silicon DMG, a Retina `.icns` bundle icon, tag-derived app versions, and ad-hoc signing. Releases also include a tarball.
- **One-command installers** install the latest GitHub Release on Windows, macOS, and Linux. A Homebrew Cask template points to the Apple Silicon DMG.
- **Workspace Trust & Hook Sandbox:** Per-project approval with SHA-256 tamper detection for `.cockpit/hooks.json`, composer 1-click trust banner, `/trust` command, secret-scrubbed env, and OS-specific hook isolation (macOS Seatbelt & Linux Bubblewrap for FS/network; Windows Job Objects for RAM/process caps).
- **Wired Lifecycle Hooks Engine:** Runtime triggers for `SessionStart`, `PreToolUse`, `PostToolUse`, `OnFileEdit`, `PermissionRequest`, `PreCompact`, `SubagentStart`, `SubagentStop`, and `Stop` with `command`, `http`, `mcp` (with recursion & trust guards), `block`, and `note` handlers.
- **MCP Stateless HTTP JSON-RPC & Tasks:** `/mcp` + `/.well-known/mcp.json` (`server/discover`), `--mcp-http [port]` standalone mode, `tasks/list|get|cancel`, and `cockpit://security/trust` resource (stateless JSON-RPC without SSE/OAuth 2.1).
- **Multi-Language Code Intel & Stateful Multiline Diff Highlighting:** Structural extractors expanded to 20+ languages (adding Luau/Lua, Go, C/C++, C#, Swift, Markdown, TOML/YAML/JSON, SQL, CSS, Shell), symbol-level `fs_read_range(symbol)` and `fs_patch(symbol)`, and stateful multiline syntax highlighting (`/* ... */`, `r#"..."#`, `` `...` ``, `"""..."""`) in unified & split diffs.
- **Hybrid BM25 + Feature-Hashed Vector Memory & Code Search:** Zero-dependency 256-dim bilingual ES/EN feature-hashed vectors with Reciprocal Rank Fusion (RRF) over SQLite FTS5 plus incremental codebase symbol indexing (`cockpit_memory(action:"code_search")`).
- **Live Voice (BYOK) Top Visual HUD, Unified Composer Action & EN/ES Toggle:** Real-time Gemini Live API audio (`cpal`) with floating top animated audio HUD, minimalist first-run/settings modal, unified Send/Voice primary button, Compass steer icon, `EN`/`ES` UI language switch, lazy per-worktree PTY command console (`/terminal`), detachable 0-MB preview panel (`/preview`), and WCAG AAA High Contrast mode across all 18 themes.

### Fixed
- Sidebar row hover actions (`actions_mask_bg`) now adapt cleanly to the active theme's sidebar palette instead of hardcoded RGBs.
- De-cluttered top-right header to show only the quota indicator; moved current-session token stats into the refreshed **Usage & Real Limits** modal with cleaner billion (`B`) formatting and refined 2×2 cards.
- Chat feed now spans full height behind the floating bottom dock/composer instead of clipping text on contact.
- Removed nested scroll clipping in the `Archivos modificados` card so every file row is visible and clickable.
- Expanded right-panel resize range up to `78%` of viewport width and adapted the Stop button to the active theme.

## [0.1.0] - 2026-11-28

### Added
- Native Rust + GPUI desktop orchestrator unifying **Claude Code**, **Codex CLI**, **Antigravity (`agy`)**, **OpenCode**, and local/API providers.
- Simple Mode + 1-click zero-config onboarding with official AI provider icons and zero-friction Google/Antigravity OAuth (1-click localhost callback + automatic clipboard/inline code flow).
- Built-in `$0` stdio MCP server (`fs_fast_context`, `fs_skeleton`, `fs_read_range`, `fs_patch`, LSP, impacted test runner, diff radar, and KV-cache-safe compaction).
- 1-click MCP bridges for Roblox Studio (with live `$0` Explorer & UI Audit), Blender 3D, Unity, Lean 4, DAWs, Playwright, Chrome DevTools, and Supabase.
- AES-256-GCM E2EE mobile & multi-PC sync over Wi-Fi LAN or self-hosted Cloudflare Relay Worker, with native Android (Kotlin) and iOS (SwiftUI) apps.
- Dual license (`MIT OR Apache-2.0`), privacy policy (`PRIVACY.md`), security policy (`SECURITY.md`), and multi-OS release workflow.
