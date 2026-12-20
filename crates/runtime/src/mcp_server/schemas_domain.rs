//! Esquemas MCP de delegación, LSP, pruebas, Blender 3D y edición de video (profundidad 0).

use super::*;

// Also available to lean delegates, which do not load depth-zero tools.
pub(super) fn fast_context_schema() -> Value {
    json!({
        "name": "fs_fast_context",
        "annotations": {"readOnlyHint": true},
        "description": "Search 1-16 strings in parallel under path (default cwd). TOON file:line hits, 32 by default (4-80). with_skeleton adds top 3 files.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "queries": { "type": "array", "items": { "type": "string" } },
                "path": { "type": "string" },
                "extensions": { "type": "array", "items": { "type": "string" } },
                "max_matches": { "type": "integer" },
                "with_skeleton": { "type": "boolean" }
            },
            "required": ["queries"]
        }
    })
}

pub(super) fn depth_zero_domain_schemas() -> Vec<Value> {
    let mut tools = Vec::new();
        tools.push(json!({
            "name": "cockpit_delegate_agent",
            "description": "Run a focused subtask. Inherit a pinned model and effort unless explicitly overridden. Supports `background: true` for long parallel tasks (>160s, up to 1200s with activity grace) tracked in `cockpit_tasks`, selective MCP `bridges`, and short model aliases (`hydrogen`, `hydrogen-low`, `neon`, `opus`, `sol`, `flash`).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "read_only": {"type": "boolean", "description": "Default false: allows subagent to edit files inside the project and returns a verified change report. Use true for read-only inspection/verification (keeps `roblox-studio/execute_luau` and `blender/execute_blender_code` allowed for single-shot queries). A read-only parent always stays read-only."},
                    "permission_profile": {"type": "string", "enum": ["read_only", "edit", "full"], "description": "Optional permission level (Lectura / Escritura / Total). Never exceeds the parent chat's permission level."},
                    "engine": { "type": "string", "enum": ["auto", "claude", "codex", "antigravity", "opencode"], "description": "Auto uses the chat's pinned model when available. Specify an engine only if requested." },
                    "model": { "type": "string", "description": "Optional exact model ID or short alias (always honored even with engine='auto': e.g. 'hydrogen', 'hydrogen-low', 'neon', 'opus', 'sonnet', 'sol', 'astra', 'flash', 'gemini-4-hydrogen-medium', 'claude-haiku-5-5', 'gpt-6-luna', 'opencode/deepseek-v4.1-flash-free')." },
                    "effort": { "type": "string", "enum": ["low", "medium", "high", "xhigh", "max", "ultra"], "description": "Defaults to the parent effort for the same pinned model." },
                    "task": { "type": "string", "description": "Objective, relevant files and acceptance check. Include only context the subagent needs." },
                    "tasks": { "type": "array", "maxItems": 5, "items": { "type": "object", "properties": { "task": { "type": "string" }, "working_dir": { "type": "string" }, "read_only": { "type": "boolean" }, "engine": { "type": "string" }, "model": { "type": "string" }, "effort": { "type": "string" }, "bridges": { "type": "array", "items": { "type": "string" } } }, "required": ["task"] }, "description": "Optional batch of up to 5 independent parallel background workers with disjoint file scopes, launched simultaneously and polled via `cockpit_tasks(action:'delegate_status', ids:[...])`." },
                    "working_dir": { "type": "string", "description": "Optional directory path (defaults to current working dir)" },
                    "concise": { "type": "boolean", "description": "Default true: instructs subagent to reply ultra-tersely to minimize tokens" },
                    "lean": { "type": "boolean", "description": "Limit Cockpit tools and optional bridges where supported. Defaults to true for read-only work unless `bridges` is provided. Offline Roblox Studio is automatically omitted for subagents." },
                    "bridges": { "type": "array", "items": { "type":"string" }, "description": "Optional selective MCP bridge allowlist (e.g. ['roblox-studio'] or ['blender']) to reduce startup schema tokens and prevent unrelated bridge calls." },
                    "background": { "type": "boolean", "description": "Default false. When true, runs asynchronously (up to 1200s without hitting the 180s MCP RPC deadline) and immediately returns a `task_id` queryable via `cockpit_tasks(action:'get', id:'<task_id>')` or `cockpit_tasks(action:'delegate_status', ids:[...])`." },
                    "isolate_worktree": { "type": "boolean", "description": "Optional. When omitted (auto) and read_only is false inside a Git repo, Cockpit automatically isolates into a Git worktree if another parallel subagent is already active on the same repo (pass false to force shared workspace, or true to always isolate)." },
                    "cascade": { "type": "boolean", "description": "RLM-Cascade (default false, or true if COCKPIT_RLM_CASCADE=1): tries a free/fast draft model first, runs verify_cmd if provided, and escalates to the flagship model ONLY on failure." },
                    "verify_cmd": { "type": "string", "description": "Optional shell verification command (e.g. 'cargo check -p orchestrator-runtime' or 'pytest -q') executed after a cascade draft to decide whether to accept at $0 or escalate." },
                    "timeout_secs": { "type": "integer", "description": "Timeout in seconds (sync: default 120 read-only / 155 edit, max 160 to finish cleanly before the 180s MCP RPC cutoff; background: default 180 read-only / 300 edit, max 1200 with up to +180s sliding grace while actively progressing)." }
                },
                "required": ["task"]
            }
        }));
        tools.push(json!({
            "name": "cockpit_lsp",
            "description": "On-demand LSP client (luau-lsp, basedpyright/pyright, typescript-language-server, rust-analyzer) with automatic 3-min idle-kill. Use for exact semantic definitions, references, hover types, and diagnostics.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["definition", "references", "hover", "diagnostics", "status", "shutdown"], "description": "LSP operation to run." },
                    "path": { "type": "string", "description": "Target source file path (required for definition/references/hover/diagnostics)." },
                    "working_dir": { "type": "string", "description": "Optional project root directory (defaults to current working dir)." },
                    "line": { "type": "integer", "description": "1-based line number (for definition/references/hover)." },
                    "character": { "type": "integer", "description": "1-based column number (for definition/references/hover)." }
                },
                "required": ["action"]
            }
        }));
        tools.push(json!({
            "name": "cockpit_rts",
            "description": "Regression Test Selection (RTS) + Termination Lag Guard: maps git-changed files to targeted module tests only (5-10x faster), auto-records first green snapshot, and warns on post-green regressions.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "working_dir": { "type": "string", "description": "Optional repo root (defaults to current working dir)." },
                    "run": { "type": "boolean", "description": "Default true: execute targeted tests. false: only show selected commands." },
                    "restore_green": { "type": "boolean", "description": "Default false. When true, restores the working tree back to the first verified green snapshot for this run." }
                }
            }
        }));
        tools.push(run_checks_schema());
        tools.push(json!({
            "name": "cockpit_retrace",
            "description": "RETRACE blind bidirectional diff verification at $0: sends ONLY `git diff` + `goal` (no chat history) to a free reviewer model to catch regressions and edge cases.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "goal": { "type": "string", "description": "Original user goal/requirement to verify against the git diff." },
                    "working_dir": { "type": "string", "description": "Optional repo root (defaults to current working dir)." }
                },
                "required": ["goal"]
            }
        }));
        tools.push(fast_context_schema());
        tools.push(json!({
            "name": "cockpit_compiled_flow",
            "description": "Compiled AI (#32): list, match, save, record, or run 0-token deterministic project workflows stored in .cockpit/compiled_flows.json.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "match", "save", "record", "run"] },
                    "working_dir": { "type": "string" },
                    "name": { "type": "string" },
                    "prompt": { "type": "string" },
                    "description": { "type": "string" },
                    "triggers": { "type": "array", "items": { "type": "string" } },
                    "steps": { "type": "array", "items": { "type": "object" } }
                },
                "required": ["action"]
            }
        }));
        tools.push(json!({
            "name": "cockpit_cartridge",
            "annotations": {"readOnlyHint": true},
            "description": "Text Cartridge (#37*): build or load KV-cache-safe compressed repo map (.cockpit/cartridge.md) keyed by repo fingerprint.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "working_dir": { "type": "string" },
                    "max_bytes": { "type": "integer", "description": "Max bytes (1500..16000, default 6000)." }
                }
            }
        }));
        tools.push(json!({
            "name": "cockpit_blender_audit",
            "description": "0-token Blender->Roblox 3D & Animation pipeline: use `ensure_mcp` to auto-launch Blender & connect localhost:9876 with 0 clicks, `pbr_fetch` to search/cache CC0 Poly Haven PBR textures (albedo/normal_gl/roughness/ao) so scenes never look untextured, and `plan_3d` FIRST to route Organic/Sculpted -> Cloud Image-to-3D (`colab_3d` ranked S->D Hunyuan3D-2.1/TRELLIS.2 + `--min-tier A` + Colab fallback; overlay separate `Neon` parts if glowing, never cut AI mesh) vs Hard-Surface/Architecture/Vehicles/Neon-first -> from-scratch Blender (`spawn_kit`/`mesh_op`) or Roblox Parts (`scripts/blender/3D_PLAYBOOK.md`). Also: `blender_to_roblox_pbr` (1-click Realize Instances, 1 stud=0.28m scale, pivot Z=0, PBR bake <=1024px + GLB <=10k tris/<=175 MeshParts/<20MB check), `audit` (Scene Graph + 4 views), `polish` (Quadriflow, part split, shaders, PBR bake, R15 rig, export), `setup_ik`, `retarget_r15`, `contact_sheet` (2x3), `articulate` (hinge/prismatic Luau).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "mode": { "type": "string", "enum": ["audit", "polish", "blender_to_roblox_pbr", "plan_3d", "colab_3d", "art_style", "ensure_mcp", "pbr_fetch", "bpy_docs", "bpy_lint", "place_relative", "scene_measure", "quad_view", "topology_xray", "mesh_op", "checkpoint", "undo", "spawn_kit", "cage_atlas", "layout_fix", "lods", "setup_ik", "retarget_r15", "contact_sheet", "articulate"], "description": "Default 'audit'. Use 'bpy_docs' with search_query for verified Blender 5.x API lookup ($0), 'bpy_lint' with code or script_path to block deprecated 3.x/4.x bpy APIs pre-execution ($0), 'blender_to_roblox_pbr' for 1-click Roblox SurfaceAppearance GLB export, 'ensure_mcp' if localhost:9876 is offline, 'pbr_fetch' for CC0 Poly Haven textures." },
                    "code": { "type": "string", "description": "Python bpy script source to validate in mode='bpy_lint'." },
                    "script_path": { "type": "string", "description": "Path to a Python bpy script file to validate in mode='bpy_lint'." },
                    "asset_id": { "type": "string", "description": "Poly Haven texture ID (e.g. 'asphalt_02', 'cobblestone_pavement') for mode='pbr_fetch'." },
                    "search_query": { "type": "string", "description": "Keyword search for Poly Haven CC0 textures in mode='pbr_fetch'." },
                    "resolution": { "type": "string", "enum": ["1k", "2k", "4k"], "description": "PBR texture resolution for mode='pbr_fetch' (default '1k')." },
                    "wait_secs": { "type": "integer", "description": "Seconds to wait for Blender localhost:9876 in mode='ensure_mcp' (default 14)." },
                    "working_dir": { "type": "string", "description": "Project dir for 'art_style' or 'plan_3d' Style Card loading." },
                    "style_card": { "type": "object", "description": "Optional ArtStyleCard JSON to save when mode='art_style'." },
                    "target_name": { "type": "string", "description": "Second object for place_relative, scene_measure, or boolean cutter." },
                    "relation": { "type": "string", "enum": ["snap_floor", "on_top_of", "underneath", "centered_on", "flush_against", "flush_left", "flush_right", "flush_front", "flush_back"], "description": "Relational placement for mode='place_relative'." },
                    "margin": { "type": "number", "description": "Margin in meters for mode='place_relative'." },
                    "mesh_op_name": { "type": "string", "enum": ["boolean_union", "boolean_diff", "boolean_intersect", "bevel_safe", "mirror_symmetrize", "apply_transforms", "fix_normals", "snap_pivot_bottom"], "description": "Atomic operator for mode='mesh_op'." },
                    "bevel_width": { "type": "number", "description": "Bevel width in meters for bevel_safe." },
                    "bevel_segments": { "type": "integer", "description": "Bevel segments 1..6 for bevel_safe." },
                    "kit_part": { "type": "string", "enum": ["wheel", "car_chassis", "pillar", "ramp", "arch", "crate", "tree"], "description": "Parametric part for mode='spawn_kit'." },
                    "scale": { "type": "number", "description": "Uniform scale factor for mode='spawn_kit'." },
                    "checkpoint_tag": { "type": "string", "description": "Snapshot tag for mode='checkpoint' or 'undo'." },
                    "wireframe": { "type": "boolean", "description": "Overlay wireframe in mode='quad_view' (default true)." },
                    "subject": { "type": "string", "description": "Asset description for mode='plan_3d'." },
                    "style": { "type": "string", "description": "Optional visual style for mode='plan_3d'." },
                    "blend_file": { "type": "string", "description": "Optional .blend (or .glb/.obj/.fbx) path for headless execution." },
                    "import_mesh": { "type": "string", "description": "Optional raw .glb/.gltf/.obj/.fbx/.stl path (e.g. from Colab TripoSR) to import & polish in 1 headless shot." },
                    "export_path": { "type": "string", "description": "Optional .glb/.fbx export path." },
                    "render_dir": { "type": "string", "description": "Optional directory for 4-view audit renders." },
                    "max_tris": { "type": "integer", "description": "Roblox MeshPart triangle cap (default 10000)." },
                    "retopo_quads": { "type": "boolean", "description": "Run Blender native CPU Quadriflow quad retopology." },
                    "target_faces": { "type": "integer", "description": "Optional target quad faces for Quadriflow." },
                    "separate_parts": { "type": "string", "enum": ["loose", "material"], "description": "Split monolithic mesh into Roblox MeshParts." },
                    "material_preset": { "type": "string", "enum": ["wood", "metal", "stone", "stylized_roblox"], "description": "Optional procedural PBR Shader Node preset." },
                    "bake_pbr_dir": { "type": "string", "description": "Optional dir to bake delighted Albedo + Normal + Roughness + AO PNGs." },
                    "bake_res": { "type": "integer", "description": "PBR bake resolution (default 1024; clamped to <=1024 in blender_to_roblox_pbr)." },
                    "target_studs": { "type": "number", "description": "Optional target height in Roblox studs (1 stud = 0.28m) for mode='blender_to_roblox_pbr'." },
                    "studs_to_meters": { "type": "boolean", "description": "Scale 1 BU = 1 stud by 0.28m for mode='blender_to_roblox_pbr' (default false)." },
                    "rig_r15": { "type": "boolean", "description": "Generate bounding-box-fitted Roblox R15 armature + CPU skin weights." },
                    "source_anim_path": { "type": "string", "description": "Source Mixamo/BVH .fbx/.bvh path for mode='retarget_r15'." },
                    "contact_sheet_path": { "type": "string", "description": "Output 2x3 image path for mode='contact_sheet'." },
                    "object_name": { "type": "string", "description": "Target mesh/armature name for 'setup_ik' or 'articulate'." },
                    "joint_type": { "type": "string", "enum": ["hinge", "prismatic"], "description": "Joint type for mode='articulate'." },
                    "joint_axis": { "type": "string", "enum": ["X", "Y", "Z"], "description": "Joint axis for mode='articulate'." },
                    "hinge_edge": { "type": "string", "enum": ["min_x", "max_x", "min_y", "max_y", "min_z", "max_z"], "description": "Pivot edge for mode='articulate'." },
                    "min_limit": { "type": "number", "description": "Min angle (deg) or slide distance (m)." },
                    "max_limit": { "type": "number", "description": "Max angle (deg) or slide distance (m)." },
                    "run_headless": { "type": "boolean", "description": "Default false (returns inline snippet for blender MCP). true runs blender --background." }
                }
            }
        }));
        tools.push(json!({
            "name": "cockpit_video_keyframes",
            "annotations": {"readOnlyHint": true},
            "description": "KTV/AKS video keyframe extractor (#57): runs ffmpeg scene-detect + sidecar .srt/.vtt/.ass alignment to compress videos 10x-50x into timestamped keyframes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "video_path": { "type": "string", "description": "Path to video file (.mp4/.mkv/.mov/.webm)." },
                    "out_dir": { "type": "string", "description": "Optional output directory for JPEG keyframes." },
                    "scene_threshold": { "type": "number", "description": "Scene change threshold 0.05..0.85 (default 0.30)." },
                    "max_frames": { "type": "integer", "description": "Max keyframes 1..32 (default 12)." },
                    "max_width": { "type": "integer", "description": "Keyframe JPEG width 240..1280 (default 640)." }
                },
                "required": ["video_path"]
            }
        }));
        tools.push(json!({
            "name": "cockpit_video_edit",
            "description": "Scarlet non-destructive video cut-list & frame annotation (Windows+Linux): manage cut_list.json, render via ffmpeg filter_complex, or draw boxes/circles/arrows on any frame/screenshot.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["create", "load", "add_cut", "remove_cut", "render", "annotate_frame"] },
                    "cut_list_path": { "type": "string", "description": "Path to cut_list.json." },
                    "source_video": { "type": "string", "description": "Original video path (for action='create')." },
                    "output_path": { "type": "string", "description": "Output video/image path (for 'render' or 'annotate_frame')." },
                    "resolution": { "type": "string", "description": "Default '1080x1920'." },
                    "fps": { "type": "integer", "description": "Default 30." },
                    "segment": { "type": "object", "description": "{id, start_secs, end_secs, speed?, mute?, caption?, note?} for 'add_cut'." },
                    "segment_id": { "type": "string", "description": "Segment id for 'remove_cut'." },
                    "input_image": { "type": "string", "description": "Frame/screenshot path for 'annotate_frame'." },
                    "annotations": { "type": "array", "items": { "type": "object" }, "description": "[{kind:'box'|'circle'|'arrow', x, y, x2_or_w, y2_or_h, color?, thickness?}]" }
                },
                "required": ["action"]
            }
        }));
        tools.push(json!({
            "name": "cockpit_colab",
            "description": "Use Google Colab on demand for Python/GPU execution, file upload/download, code models, 3D, audio, image resizing or cutout, subtitles and video. Supports status, connect, run, upload, download, start_llm, run_3d, run_audio, run_media, stop, and set_idle.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["status", "connect", "run", "upload", "download", "start_llm", "run_3d", "run_audio", "run_media", "stop", "set_idle"] },
                    "code": { "type": "string", "description": "Python code to execute on Colab runtime for action='run'." },
                    "script_path": { "type": "string", "description": "Optional local Python script file to execute for action='run'." },
                    "ephemeral": { "type": "boolean", "description": "For action='run': provision a fresh runtime and guarantee `colab stop` after execution." },
                    "timeout_secs": { "type": "integer", "description": "Execution timeout in seconds for action='run' (10..900, default 180)." },
                    "local_path": { "type": "string", "description": "Local file path for action='upload' or action='download'." },
                    "remote_path": { "type": "string", "description": "Remote Colab path under /content/... for action='upload' or action='download'." },
                    "size": { "type": "string", "enum": ["auto", "small", "medium", "large", "ultra"], "description": "Adaptive LLM size: auto (adapts to eligibleGpus), small (T4 16GB 7B), medium (L4 24GB 14B), large (A100/H100 32B), ultra (G4 96GB GLM-5.3)." },
                    "tier": { "type": "string", "enum": ["2.51", "3.05", "4.05"], "description": "GLM-5.3 quant tier when size='ultra' on G4 (default '2.51')." },
                    "ctx": { "type": "integer", "description": "Context window override for start_llm." },
                    "local_port": { "type": "integer", "description": "Loopback port (default 18100)." },
                    "task": { "type": "string", "enum": ["sfx", "music", "tts", "stems", "upscale", "cutout", "transcribe", "video"], "description": "run_audio: sfx/music/tts/stems. run_media: upscale/cutout/transcribe/video." },
                    "model": { "type": "string", "description": "3D: hunyuan3d2|trellis|triposg; Audio: stable_audio_open|ace_step|audiogen|chatterbox|f5_tts|demucs." },
                    "gpu": { "type": "string", "enum": ["auto", "t4", "l4", "a100", "h100", "g4"], "description": "Optional GPU override (default 'auto' adapts to account eligibleGpus)." },
                    "input_path": { "type": "string", "description": "Selected local image, audio or video file to send to Colab." },
                    "prompt": { "type": "string", "description": "Prompt text for 3D or Audio generation." },
                    "output_path": { "type": "string", "description": "Local output path (.glb/.wav/.ogg/.tar.gz/.png/.srt/.mp4)." },
                    "duration_secs": { "type": "integer", "description": "Audio duration in seconds (1..180)." },
                    "polish_roblox": { "type": "boolean", "description": "Run local Blender Roblox polish (<10k tris, Z=0) after 3D download (default true)." },
                    "session_id": { "type": "string", "description": "Optional session ID for connect/run/upload/download/stop." },
                    "force": { "type": "boolean", "description": "Force stop all sessions and verify 0.00 CU/hr." },
                    "idle_timeout_mins": { "type": "integer", "description": "Auto-stop inactivity timeout in minutes (5..120, default 15)." },
                    "working_dir": { "type": "string" }
                },
                "required": ["action"]
            }
        }));
    tools
}
