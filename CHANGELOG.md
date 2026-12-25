# Changelog

All notable changes to **Cockpit (`agent-orchestrator`)** will be documented in this file.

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

## 0.2.157 (2026-12-23)

- Stop premature turn-3 session rotations, fix Code Mode task/file tracking and silent persistent steps, and eliminate repeated prompt/read-dedup token leaks.
- Fix Claude re-login on boot with local-first credential inspection, safe `/usage` probing, VPN-ready gating, atomic `~/.claude.json` writes, and unified cancellable multi-AI login flows.
- Cut idle CPU, process spawns, and UI frame work across VPN monitoring, workspace SQLite persistence, streaming writers, macOS/Linux overlays, and shared 30 FPS animations.
- Reorganize Usage & Quotas into a 2-column Live Quotas + Session Breakdown by Model view, move Blind A/B Comparison out of `+`, promote AI Accounts and Devices & QR in Settings, and add one-click device removal and install-on-exit auto-updates.

## 0.2.156 (2026-12-21)

- Show the custom background photo in solid (non-glass) mode instead of painting the theme background over it.
- Restore Claude effort levels and context size by ignoring the badges-only model catalog.
- Display dotted model versions (`Claude Sonnet 5.6`).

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
