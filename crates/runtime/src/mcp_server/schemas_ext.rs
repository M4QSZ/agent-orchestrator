//! Esquemas MCP de depuración, Roblox/Unity, laboratorio matemático-musical y benchmarks.

use super::*;

pub(super) fn depth_zero_ext_schemas() -> Vec<Value> {
    let mut tools = Vec::new();
        tools.push(json!({
            "name": "cockpit_debug_probes",
            "description": "Debug Probes (Windows+Linux): inject language-aware `__COCKPIT_PROBE__` logs (Rust/Python/Luau/TS), list active probes, or atomically clean all probes after verifying fix.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["inject", "list", "clean"] },
                    "working_dir": { "type": "string" },
                    "path": { "type": "string", "description": "File path for 'inject'." },
                    "line": { "type": "integer", "description": "1-based line number for 'inject'." },
                    "tag": { "type": "string", "description": "Short probe label for 'inject'." },
                    "expr": { "type": "string", "description": "Optional expression/variable to log." },
                    "after": { "type": "boolean", "description": "Default true (insert after line)." }
                },
                "required": ["action"]
            }
        }));
        tools.push(json!({
            "name": "cockpit_skills_sync",
            "description": "Git Sync (Windows<->Linux) & Spec-Driven scaffold: sync /skills, AGENTS.md, rules, compiled_flows via Git (`status`/`init`/`push`/`pull`) or create `.cockpit/specs/<slug>/` (`spec`).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["status", "init", "push", "pull", "spec"] },
                    "working_dir": { "type": "string" },
                    "remote_url": { "type": "string", "description": "Git remote URL for action='init'." },
                    "feature": { "type": "string", "description": "Feature name for action='spec'." }
                },
                "required": ["action"]
            }
        }));
        tools.push(json!({
            "name": "cockpit_security_scan",
            "annotations": {"readOnlyHint": true},
            "description": "Security Guard: score shell command risk (0..100) and scan untrusted MCP/web text for prompt-injection, tool-poisoning, or invisible Unicode spoofing.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "command": { "type": "string", "description": "Optional shell command to risk-score." },
                    "text": { "type": "string", "description": "Optional untrusted output/schema text to scan for tool-poisoning." }
                }
            }
        }));
        tools.push(json!({
            "name": "cockpit_roblox_audit",
            "description": "Roblox Engineering & Asset Suite (0 GPU, $0): `deps_graph` (Luau require + RemoteEvent/RemoteFunction map + orphan remotes), `ui_audit` (live ScreenGui overlap/offscreen/TextFits/tap-target/UIAspectRatioConstraint audit without screenshots), `perf_check` (live Stats + LuaHeap + InstanceCount + Heartbeat p95/max spikes & @rbx/LibMP with fallback), `audit` (14-rule Luau leaks, RemoteEvent security+rate-limit+NaN, ProfileStore session-lock, Heartbeat netcode, client/server boundary), `toolchain` (Rokit/Rojo/Selene/StyLua/Blink/ProfileStore/AnalyticsService inspector + optional lint/format check), `lune` headless runner, `rojo` detector, `level_gen` (BFS-solvable obby/dungeon + Luau), `vfx_flipbook` (transparent RGBA ParticleEmitter PNG), `sfx_variants` (ffmpeg pitch/EQ variations), `pack_sprites` (2D UI atlas + JSON).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["audit", "deps_graph", "ui_audit", "perf_check", "toolchain", "lune", "rojo", "level_gen", "vfx_flipbook", "sfx_variants", "pack_sprites"], "description": "Default 'audit'. Use 'deps_graph' before reading many scripts, 'ui_audit' before UI screenshots, and 'perf_check' during /verify-play." },
                    "working_dir": { "type": "string" },
                    "max_files": { "type": "integer", "description": "For action='deps_graph': max Luau files to scan (default 400)." },
                    "target_path": { "type": "string", "description": "For action='ui_audit': optional ScreenGui/Frame path (e.g. 'StarterGui.MainHUD'); defaults to PlayerGui in Play or StarterGui in Edit." },
                    "datamodel_type": { "type": "string", "enum": ["Edit", "Client", "Server"], "description": "For action='ui_audit' or 'perf_check': target Roblox Studio DataModel (defaults to active focused DataModel)." },
                    "studio_id": { "type": "string", "description": "Optional Roblox Studio instance id for 'ui_audit'/'perf_check'." },
                    "min_tap_px": { "type": "integer", "description": "For action='ui_audit': minimum mobile tap target size in px (default 44)." },
                    "sample_secs": { "type": "number", "description": "For action='perf_check': Heartbeat/memory delta sampling window in seconds (0.5..4.0, default 2.0)." },
                    "emit_luau_only": { "type": "boolean", "description": "For 'ui_audit'/'perf_check': return only the ready-to-run Luau snippet without connecting to StudioMCP (default false)." },
                    "run_checks": { "type": "boolean", "description": "For action='toolchain': run selene and stylua --check if installed (default false)." },
                    "script": { "type": "string", "description": "Luau script path for action='lune'." },
                    "args": { "type": "array", "items": { "type": "string" } },
                    "max_findings": { "type": "integer", "description": "Default 60." },
                    "width": { "type": "integer", "description": "Grid width for 'level_gen' (6..32)." },
                    "height": { "type": "integer", "description": "Grid height for 'level_gen' (6..32)." },
                    "seed": { "type": "integer", "description": "Deterministic seed for 'level_gen'." },
                    "wall_density_pct": { "type": "integer", "description": "Wall density 10..55 for 'level_gen'." },
                    "kind": { "type": "string", "enum": ["spark", "ring", "slash", "smoke", "aura"], "description": "VFX preset for 'vfx_flipbook'." },
                    "out_path": { "type": "string", "description": "Output PNG/dir path for vfx_flipbook/sfx_variants/pack_sprites." },
                    "grid": { "type": "integer", "description": "Flipbook grid size (2, 4, or 8; default 4)." },
                    "tile_px": { "type": "integer", "description": "Tile size in px (64..256; default 128)." },
                    "input_audio": { "type": "string", "description": "Base SFX audio path for 'sfx_variants'." },
                    "count": { "type": "integer", "description": "Number of SFX variants 1..8 (default 5)." },
                    "input_images": { "type": "array", "items": { "type": "string" }, "description": "Input PNG paths for 'pack_sprites'." },
                    "out_json": { "type": "string", "description": "Output JSON metadata path for 'pack_sprites'." }
                }
            }
        }));
        tools.push(json!({
            "name": "cockpit_unity_audit",
            "annotations": {"readOnlyHint": true},
            "description": "Unity 6 / C# Engineering & Audit Suite (0 GPU, $0): `audit` (10-rule C# GC/Update/Find/Camera.main/event-leak/Resources.Load/legacy-Input/InitTestScene/asmdef scanner), `toolchain` (Unity version, Editor exe, render pipeline, packages, dotnet, uvx), `test` (headless Unity Test Framework EditMode/PlayMode runner).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["audit", "toolchain", "test"], "description": "Default 'audit'." },
                    "working_dir": { "type": "string", "description": "Unity project root (contains ProjectSettings/ProjectVersion.txt and Assets/)." },
                    "max_findings": { "type": "integer", "description": "Default 60." },
                    "test_platform": { "type": "string", "enum": ["EditMode", "PlayMode"], "description": "For action='test' (default 'EditMode')." }
                }
            }
        }));
        tools.push(json!({
            "name": "cockpit_web_read",
            "annotations": {"readOnlyHint": true},
            "description": "Token-saving Web Reader ($0 / 0-GPU): fetches clean Markdown via Jina Reader (r.jina.ai) with X-Token-Budget + pure-Rust HTML strip fallback (-80% to -90% tokens vs browser DOM).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "url": { "type": "string", "description": "HTTP(S) URL to read." },
                    "token_budget": { "type": "integer", "description": "Optional Jina X-Token-Budget (default 3500)." },
                    "max_chars": { "type": "integer", "description": "Max returned chars (default 14000)." }
                },
                "required": ["url"]
            }
        }));
        tools.push(json!({
            "name": "cockpit_doc",
            "description": "Document Engine ($0 / 0-GPU): `index` (headings/sheets index of PDF/DOCX/XLSX/MD/CSV without dumping the whole file), `read_range` (read only Lstart..Lend), `export_xlsx` (create formatted .xlsx from headers+rows for Web->Excel workflows).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["index", "read_range", "export_xlsx"], "description": "Default 'index'." },
                    "path": { "type": "string", "description": "Document path (for index/read_range) or output .xlsx path (for export_xlsx)." },
                    "start_line": { "type": "integer", "description": "For read_range (default 1)." },
                    "end_line": { "type": "integer", "description": "For read_range (default 120)." },
                    "sheet": { "type": "string", "description": "Sheet name for export_xlsx (default 'Datos')." },
                    "headers": { "type": "array", "items": { "type": "string" }, "description": "Column headers for export_xlsx." },
                    "rows": { "type": "array", "items": { "type": "array", "items": { "type": "string" } }, "description": "Table rows for export_xlsx." }
                },
                "required": ["path"]
            }
        }));
        tools.push(json!({
            "name": "cockpit_evolve",
            "description": "Math & Music Discovery/Production Lab + AlphaEvolve/MAP-Elites Archive ($0 / 0-GPU, async + timeout): `playbook`, `novelty_radar` (parallel OEIS + arXiv + Loogle + LeanSearch), `lean_verify` (Lean 4 + `#print axioms` + `sorry` lines + auto Mathlib search), `math_solve` (Z3 + SymPy + CaDiCaL + NetworkX + opt-in OR-Tools/FLINT/CVXPY/PySR), `sat_solve` (CaDiCaL195 + DRAT + `drat-trim` check), `music_render`, `midi_humanize` (swing/micro-timing groove), `music_analyze` (ITU-R BS.1770-4 LUFS, 4x True Peak dBTP, Stereo/Mono, Beat-Aligned 60-Chords, Structure), `music_master` (real Pedalboard + optional VST3 + Matchering + target LUFS), `stem_separate` (Stereo HPSS or HTDemucs), `audio_to_midi` (real Basic Pitch + pYIN fallback), `audio_preview` (instant playback/stop), `visual_feedback` (2x2 dark PNG), `faust_dsp` (real DawDreamer/Faust CLI), `music_score` (LilyPond PDF), `map_elites` / `log` / `best`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": [
                            "best",
                            "map_elites",
                            "log",
                            "playbook",
                            "novelty_radar",
                            "lean_verify",
                            "math_solve",
                            "sat_solve",
                            "music_render",
                            "midi_humanize",
                            "music_analyze",
                            "music_master",
                            "stem_separate",
                            "audio_to_midi",
                            "audio_preview",
                            "visual_feedback",
                            "faust_dsp",
                            "music_score"
                        ],
                        "description": "Default 'best'. Call 'playbook' to inspect all Math & Music resources."
                    },
                    "working_dir": { "type": "string" },
                    "domain": { "type": "string", "enum": ["math", "music", "code", "game"], "description": "Experiment domain." },
                    "hypothesis": { "type": "string", "description": "For action='log' or auto-logging." },
                    "score": { "type": "number", "description": "Numeric score for action='log'." },
                    "parent_id": { "type": "string" },
                    "artifact_path": { "type": "string" },
                    "notes": { "type": "string" },
                    "niche": { "type": "string", "description": "Optional MAP-Elites diversity niche tag (e.g. 'low_complexity', 'ramsey_5')." },
                    "island": { "type": "string", "description": "Optional AlphaEvolve island name (e.g. 'sat', 'ortools', 'lean')." },
                    "code": { "type": "string", "description": "Python script, Lean 4 proof (lean_verify), or DIMACS CNF (sat_solve). Print `SCORE=<num>` to auto-log." },
                    "use_pysr": { "type": "boolean", "description": "For math_solve: include PySR (SymbolicRegression.jl) for Pareto equation discovery." },
                    "use_ortools": { "type": "boolean", "description": "For math_solve: include Google OR-Tools CP-SAT + MIP." },
                    "use_flint": { "type": "boolean", "description": "For math_solve: include python-flint + mpmath (C-speed number theory & arbitrary precision)." },
                    "use_cvxpy": { "type": "boolean", "description": "For math_solve: include CVXPY + HiGHS convex/LP/SDP optimization." },
                    "use_demucs": { "type": "boolean", "description": "For stem_separate: true runs HTDemucs 4-stem stereo separation; false runs instant 0-GPU stereo HPSS." },
                    "extra_packages": { "type": "array", "items": { "type": "string" }, "description": "Extra PyPI packages for uv run (e.g. ['pedalboard','dawdreamer'])." },
                    "sequence": { "type": "string", "description": "For novelty_radar: integer sequence (e.g. '1,1,2,3,5,8,13') for OEIS API." },
                    "query": { "type": "string", "description": "For novelty_radar/lean_verify: theorem/topic query for arXiv + Loogle + LeanSearch." },
                    "audio_path": { "type": "string", "description": "Input .wav/.mp3/.ogg/.mid for music_analyze, music_master, stem_separate, audio_to_midi, audio_preview, or visual_feedback." },
                    "reference_path": { "type": "string", "description": "Optional reference track .wav for music_master (Matchering)." },
                    "vst3_path": { "type": "string", "description": "Optional local .vst3 plugin path for music_master (Pedalboard load_plugin)." },
                    "target_lufs": { "type": "number", "description": "For music_master: target ITU-R BS.1770-4 loudness in LUFS (default -14.0)." },
                    "midi_path": { "type": "string", "description": "Input .mid for visual_feedback, midi_humanize, or music_score." },
                    "output_path": { "type": "string", "description": "Output file or directory path (.mid, .png, .wav, .ly)." },
                    "polyphonic": { "type": "boolean", "description": "For audio_to_midi: true runs real Spotify Basic Pitch (with Librosa pYIN fallback)." },
                    "swing": { "type": "number", "description": "For midi_humanize: eighth-note swing ratio 0.0..0.35 (default 0.08)." },
                    "jitter_ms": { "type": "number", "description": "For midi_humanize: micro-timing jitter std in ms 0..35 (default 8.0)." },
                    "stop": { "type": "boolean", "description": "For audio_preview: true stops current playback." },
                    "dsp_code": { "type": "string", "description": "For faust_dsp: functional Faust DSP code (`process = ...;`)." },
                    "freq_hz": { "type": "number", "description": "For faust_dsp: preview frequency in Hz (default 220)." },
                    "duration_secs": { "type": "number", "description": "For faust_dsp: preview duration in seconds (default 2.0)." },
                    "timeout_secs": { "type": "integer", "description": "Execution timeout in seconds (10..600, default 120)." },
                    "limit": { "type": "integer", "description": "For action='best' (default 10)." }
                }
            }
        }));
        tools.push(json!({
            "name": "cockpit_docs_lookup",
            "annotations": {"readOnlyHint": true},
            "description": "Exact Installed Docs Grounding (0 tokens): resolves exact Cargo.lock / package.json version and extracts matching public API signatures from local Cargo registry, node_modules .d.ts, or .cockpit/llms/.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "package": { "type": "string", "description": "Crate or npm package name (e.g. 'gpui-ce', 'reqwest', 'zod')." },
                    "symbol": { "type": "string", "description": "Function/struct/method/trait name to inspect." },
                    "working_dir": { "type": "string" },
                    "max_hits": { "type": "integer", "description": "Default 8." }
                },
                "required": ["package", "symbol"]
            }
        }));
        tools.push(json!({
            "name": "cockpit_diff_radar",
            "annotations": {"readOnlyHint": true},
            "description": "Diff Risk Heatmap (Meta RADAR-lite, 0 tokens): scores git diff hunks by security/concurrency/churn risk and returns highest-risk hunks first in TOON.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "working_dir": { "type": "string" },
                    "diff": { "type": "string", "description": "Optional unified diff string (defaults to live `git diff`)." }
                }
            }
        }));
        tools.push(json!({
            "name": "cockpit_offload",
            "description": "Multi-PC Auto-Offload, Modo Juego & Cross-Chat Progress Inspector (local + paired Wi-Fi/Relay peers).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["status", "dispatch", "dispatch_local", "chats", "watch", "game_mode"],
                        "description": "Default 'status'. 'chats' lists local+remote chats & RAM; 'watch' tracks a thread_id's progress; 'dispatch' starts/continues a remote chat on a paired PC; 'dispatch_local' opens a new visible local chat (or continues thread_id) in Cockpit on THIS PC (great for parallel tasks or fresh context handoffs); 'game_mode' reads/toggles Modo Juego."
                    },
                    "prompt": { "type": "string", "description": "Task or message to evaluate or dispatch." },
                    "peer": { "type": "string", "description": "Optional peer label/id/origin filter." },
                    "project": { "type": "string", "description": "Optional project directory (local or remote)." },
                    "thread_id": { "type": "string", "description": "Optional chat thread_id to watch or continue." },
                    "title": { "type": "string", "description": "Optional chat title when creating a new local chat via 'dispatch_local'." },
                    "model": { "type": "string", "description": "Optional model id/label override for 'dispatch_local' (omit or 'auto' for Auto routing)." },
                    "effort": { "type": "string", "description": "Optional reasoning effort ('low'|'medium'|'high'|'max') for 'dispatch_local'." },
                    "focus": { "type": "boolean", "description": "For 'dispatch_local': switch active tab to the new/target chat (default false)." },
                    "max_turns": { "type": "integer", "description": "Max recent turns to return for 'chats'/'watch' (default 3, max 12)." },
                    "enabled": { "type": "boolean", "description": "For action='game_mode', set true/false (omit to read)." },
                    "force": { "type": "boolean", "description": "Default false." }
                }
            }
        }));
        tools.push(json!({
            "name": "cockpit_style_profile",
            "description": "CSAP/TRACE Style Learner (0 tokens): distills DiffFeedback acceptance/rejection history into `.cockpit/rules/style.md` or reads the current profile.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["distill", "read"], "description": "Default 'distill'." },
                    "working_dir": { "type": "string" }
                }
            }
        }));
        tools.push(json!({
            "name": "cockpit_benchmark_models",
            "description": "Inspect real empirical comparative benchmarks (`action:\"status\"`), analyze sanitized black-box behavioral trajectory traces (`action:\"traces\"`), or execute a live timed comparison (`action:\"run\"`) across Claude, Codex, Antigravity, OpenCode Free, and Copilot Free models.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["status", "run", "traces"], "description": "'status' returns recorded benchmarks + subagent ranking; 'traces' analyzes traces/trace_log.jsonl behavioral fingerprints; 'run' executes real probes." },
                    "include_live_usage": { "type": "boolean", "description": "For status, query current account quotas (default true). Set false for an offline ranking." },
                    "models": {
                        "type": "array",
                        "description": "Optional list of `engine/model` strings to benchmark when action='run' (defaults to a representative cross-engine set).",
                        "items": { "type": "string" }
                    }
                }
            }
        }));
        tools.push(json!({
            "name": "cockpit_memory",
            "description": "SQLite FTS5 Brain ($0, cross-platform): persist & BM25-recall global user preferences (Modo Simple) and project architecture decisions (Modo Pro), or search past chat threads via FTS5.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["recall", "remember", "list", "forget", "search_threads"], "description": "Default 'recall'." },
                    "scope": { "type": "string", "description": "'global' or 'project' (default 'global')." },
                    "category": { "type": "string", "description": "'preference'|'decision'|'fact'|'rule'|'note'." },
                    "title": { "type": "string" },
                    "content": { "type": "string" },
                    "tags": { "type": "string" },
                    "query": { "type": "string" },
                    "id": { "type": "integer" },
                    "working_dir": { "type": "string" },
                    "limit": { "type": "integer" }
                }
            }
        }));
        tools.push(json!({
            "name": "cockpit_personal",
            "description": "Chat-first daily assistant tools for Modo Simple & Pro ($0, 100% Rust): local Markdown notes (`save_note`/`list_notes`/`read_note`), reminders (`add_reminder`/`list_reminders`/`complete_reminder`), and local + Google Calendar agenda (`list_calendar`/`add_event`).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["save_note", "list_notes", "read_note", "add_reminder", "list_reminders", "complete_reminder", "list_calendar", "add_event"] },
                    "title": { "type": "string" },
                    "body": { "type": "string" },
                    "append": { "type": "boolean" },
                    "query": { "type": "string" },
                    "in_minutes": { "type": "integer" },
                    "include_done": { "type": "boolean" },
                    "id": { "type": "integer" },
                    "days_ahead": { "type": "integer" },
                    "start": { "type": "string" },
                    "end": { "type": "string" },
                    "notes": { "type": "string" }
                },
                "required": ["action"]
            }
        }));
        tools.push(json!({
            "name": "cockpit_research",
            "description": "Durable Deep Research dossier engine ($0, anti-injection protected): `start`, `fetch_source`, `record`, `read`, `list` under `.cockpit/research/<slug>.md`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["start", "fetch_source", "record", "read", "list"] },
                    "working_dir": { "type": "string" },
                    "topic": { "type": "string" },
                    "slug": { "type": "string" },
                    "url": { "type": "string" },
                    "max_chars": { "type": "integer" },
                    "findings": { "type": "array", "items": { "type": "string" } },
                    "summary": { "type": "string" }
                },
                "required": ["action"]
            }
        }));
        tools.push(json!({
            "name": "cockpit_preset",
            "description": "1-click reusable presets for Modo Pro & Modo Simple (`list`, `save`, `delete`).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "save", "delete"] },
                    "working_dir": { "type": "string" },
                    "mode": { "type": "string", "enum": ["pro", "simple", "both"] },
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "description": { "type": "string" },
                    "preferred_model": { "type": "string" },
                    "effort": { "type": "string", "enum": ["low", "medium", "high"] },
                    "token_budget": { "type": "integer" },
                    "system_instructions": { "type": "string" }
                }
            }
        }));
    tools
}
