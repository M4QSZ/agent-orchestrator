//! Esquemas MCP de depuración, Roblox/Unity, laboratorio matemático-musical y benchmarks.
// cockpit-size: Unified static JSON schema registry for depth-zero extended MCP tools avoids scattering schema definitions.

use super::*;

fn document_schema() -> Value {
    let mut doc = json!({
        "name": "cockpit_doc",
        "description": "Document Engine: `index` lists headings or sheets in PDF/DOCX/XLSX/MD/CSV, `read_range` reads selected lines.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["index", "read_range"], "description": "Default 'index'." },
                "path": { "type": "string", "description": "Document path for index/read_range." },
                "start_line": { "type": "integer", "description": "For read_range (default 1)." },
                "end_line": { "type": "integer", "description": "For read_range (default 120)." }
            },
            "required": ["path"]
        }
    });
    if current_permission_profile() == orchestrator_core::PermissionProfile::SafeReadOnly {
        doc["annotations"] = json!({ "readOnlyHint": true });
        return doc;
    }

    doc["description"] = json!("Document Engine ($0 / 0-GPU): `index` (headings/sheets index of PDF/DOCX/XLSX/MD/CSV without dumping the whole file), `read_range` (read only Lstart..Lend), `export_xlsx` (create formatted .xlsx from headers+rows for Web->Excel workflows).");
    let props = &mut doc["inputSchema"]["properties"];
    props["action"]["enum"] = json!(["index", "read_range", "export_xlsx"]);
    props["path"]["description"] = json!("Document path (for index/read_range) or output .xlsx path (for export_xlsx).");
    props["sheet"] = json!({ "type": "string", "description": "Sheet name for export_xlsx (default 'Datos')." });
    props["headers"] = json!({ "type": "array", "items": { "type": "string" }, "description": "Column headers for export_xlsx." });
    props["rows"] = json!({ "type": "array", "items": { "type": "array", "items": { "type": "string" } }, "description": "Table rows for export_xlsx." });
    doc
}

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
            "description": "Roblox Engineering & Asset Suite (0 GPU, $0): `gatekeeper` (1-call PASS/FAIL pre-Play check: 14-rule Luau + orphan Remotes + Selene/toolchain + live UI audit), `import_verify` (post-import Blender .glb/Creator Store QA in live Studio: MeshPart<=175, scale vs R15, SurfaceAppearance PBR, Anchored, grounding, backdoor scripts + optional Edit auto_fix), `ugc_audit` (Roblox Marketplace UGC Accessory / Layered Clothing / R15 Avatar validation + auto_setup_avatar check), `compute_layout` (exact CFrame/Size math + atomic ChangeHistoryService Luau for wall_with_door, wall_with_window, room, stairs, arch, ring, roof_gable), `view_scene` (pure-Rust 2x2 orthographic PNG + floating/overlap audit), `view_gui` (pure-Rust ScreenGui preview PNG without Play + OOB/overlap detection), `ui_style` (StarterGui/Luau design tokens), `deps_graph`, `ui_audit`, `perf_check`, `audit`, `toolchain`, `lune`, `rojo`, `level_gen`, `vfx_flipbook`, `sfx_variants`, `pack_sprites`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["audit", "gatekeeper", "import_verify", "ugc_audit", "deps_graph", "ui_audit", "perf_check", "compute_layout", "view_scene", "view_gui", "ui_style", "toolchain", "lune", "rojo", "level_gen", "vfx_flipbook", "sfx_variants", "pack_sprites"], "description": "Default 'audit'. Use 'gatekeeper' for unified 1-call pre-Play verification, 'import_verify' right after importing a Blender .glb/FBX or Creator Store model into Studio, 'ugc_audit' before publishing UGC accessories/clothing/avatars, 'compute_layout' before placing architectural Parts, 'view_scene' for 2x2 orthographic blueprints, 'view_gui' to preview ScreenGui without Play, 'ui_style' before creating new ScreenGuis, 'deps_graph' before reading many scripts, 'ui_audit' before UI screenshots, and 'perf_check' during /verify-play." },
                    "working_dir": { "type": "string" },
                    "subpath": { "type": "string", "description": "Optional subfolder inside working_dir (e.g. 'src') to scope 'gatekeeper' scans faster (artifacts/ and respaldo*/backup* are always excluded)." },
                    "expected_height_studs": { "type": "number", "description": "For action='import_verify': optional expected asset height in studs to flag scale drift (>25%)." },
                    "auto_fix": { "type": "boolean", "description": "For action='import_verify': when true in Edit mode, atomically anchors unanchored static parts and grounds floating/sunk models via ChangeHistoryService (default false)." },
                    "ugc_type": { "type": "string", "enum": ["auto", "accessory", "clothing", "avatar"], "description": "For action='ugc_audit': target UGC category (default 'auto')." },
                    "gui_nodes": { "type": "array", "items": { "type": "object" }, "description": "For action='view_gui': optional array of {name, class_name, x, y, w, h, bg_rgb, bg_alpha, z_index, interactive}; if omitted, snapshots StarterGui live." },
                    "layout_type": { "type": "string", "enum": ["wall_with_door", "wall_with_window", "room", "stairs", "arch", "ring", "roof_gable"], "description": "For action='compute_layout': structure type." },
                    "origin": { "type": "array", "items": { "type": "number" }, "description": "For action='compute_layout': [x, y, z] origin in studs." },
                    "depth": { "type": "number", "description": "For action='compute_layout': depth in studs." },
                    "thickness": { "type": "number", "description": "For action='compute_layout': wall/pillar thickness in studs." },
                    "opening_width": { "type": "number", "description": "For action='compute_layout': door/window width in studs." },
                    "opening_height": { "type": "number", "description": "For action='compute_layout': door/window height in studs." },
                    "sill_height": { "type": "number", "description": "For action='compute_layout': window sill height in studs." },
                    "radius": { "type": "number", "description": "For action='compute_layout': ring/columns radius in studs." },
                    "model_name": { "type": "string", "description": "For action='compute_layout': Roblox Model name." },
                    "include_roof": { "type": "boolean", "description": "For action='compute_layout' room: include flat roof." },
                    "parts": { "type": "array", "items": { "type": "object" }, "description": "For action='view_scene': optional array of {name, pos, size, rot_deg, color, shape}; if omitted, pulls live from Roblox Studio." },
                    "max_parts": { "type": "integer", "description": "For action='view_scene': max live Studio parts to snapshot (default 250)." },
                    "max_files": { "type": "integer", "description": "For action='deps_graph': max Luau files to scan (default 400)." },
                    "target_path": { "type": "string", "description": "For action='ui_audit': optional ScreenGui/Frame path (e.g. 'StarterGui.MainHUD'); defaults to PlayerGui in Play or StarterGui in Edit." },
                    "datamodel_type": { "type": "string", "enum": ["Edit", "Client", "Server"], "description": "For action='ui_audit' or 'perf_check': target Roblox Studio DataModel (defaults to active focused DataModel)." },
                    "studio_id": { "type": "string", "description": "Optional Roblox Studio instance id for 'ui_audit'/'perf_check'/'view_scene'/'view_gui'." },
                    "min_tap_px": { "type": "integer", "description": "For action='ui_audit': minimum mobile tap target size in px (default 44)." },
                    "sample_secs": { "type": "number", "description": "For action='perf_check': Heartbeat/memory delta sampling window in seconds (0.5..4.0, default 2.0)." },
                    "emit_luau_only": { "type": "boolean", "description": "For 'ui_audit'/'perf_check'/'view_scene'/'view_gui': return only the ready-to-run Luau snippet without connecting to StudioMCP (default false)." },
                    "run_checks": { "type": "boolean", "description": "For action='toolchain': run selene and stylua --check if installed (default false)." },
                    "script": { "type": "string", "description": "Luau script path for action='lune'." },
                    "args": { "type": "array", "items": { "type": "string" } },
                    "max_findings": { "type": "integer", "description": "Default 60." },
                    "width": { "type": "number", "description": "Width in studs for 'compute_layout' (default 24), grid width (6..32) for 'level_gen', or viewport px for 'view_gui' (default 1280)." },
                    "height": { "type": "number", "description": "Height in studs for 'compute_layout' (default 12; auto-raised to opening_height+2 when opening_height is given without height), grid height (6..32) for 'level_gen', or viewport px for 'view_gui' (default 720)." },
                    "seed": { "type": "integer", "description": "Deterministic seed for 'level_gen'." },
                    "wall_density_pct": { "type": "integer", "description": "Wall density 10..55 for 'level_gen'." },
                    "kind": { "type": "string", "enum": ["spark", "ring", "slash", "smoke", "aura"], "description": "VFX preset for 'vfx_flipbook'." },
                    "out_path": { "type": "string", "description": "Output PNG/dir path for compute_layout/view_scene/view_gui/vfx_flipbook/sfx_variants/pack_sprites." },
                    "grid": { "type": "integer", "description": "Flipbook grid size (2, 4, or 8; default 4)." },
                    "tile_px": { "type": "integer", "description": "Tile size in px (64..256; default 128)." },
                    "input_audio": { "type": "string", "description": "Base SFX audio path for 'sfx_variants'." },
                    "count": { "type": "integer", "description": "Number of steps/pillars for 'compute_layout', or SFX variants 1..8 (default 5)." },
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
            "description": "Token-saving Web Reader ($0 / 0-GPU): fetches clean Markdown for a `url` via Jina Reader (r.jina.ai) + pure-Rust HTML strip fallback (-80% to -90% tokens vs browser DOM), or performs a clean web search when `query` is provided without `url`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "url": { "type": "string", "description": "HTTP(S) URL to read." },
                    "query": { "type": "string", "description": "Optional web search query when no exact URL is known yet." },
                    "token_budget": { "type": "integer", "description": "Optional Jina X-Token-Budget (default 3500)." },
                    "max_chars": { "type": "integer", "description": "Max returned chars (default 14000)." }
                }
            }
        }));
        tools.push(document_schema());
        tools.push(json!({
            "name": "cockpit_canva_studio",
            "description": "Use validate_merge with merge or validate_edit with edit to check known edit-design fields locally without writing. Canva Editable Template & Design Upgrade Studio ($0 / 0-GPU, pure Rust + Chrome/Edge HQ Google Fonts render, Win/Mac/Linux, Canva Free & Pro): `presets` (20 parametric archetypes, safe-zones, Free/Pro fonts, Canva MCP live-edit status), `extract_style` (clone palette/mood/fonts from screenshot), `compose_pack` (PREFERRED for new packs: 20 archetypes + `slots` + optional `fill_photos:true`), `import_pptx` (parse existing Canva/PowerPoint `.pptx` -> `DesignPack` preserving her real photos/logos + `$0` audit), `polish_pack` (deterministic auto-fix WCAG contrast, safe-zones, Canva fonts, text overflow, alignment + automatic `before_after.png`), `remove_bg` (transparent PNG cutout: Rust perceptual + auto-upgrade `rembg` if installed), `vectorize_svg` (logo/icon PNG/JPG -> `<=5` flat-color Canva-recolorable `.svg`), `before_after` (side-by-side ANTES vs DESPUÉS PNG), `scaffold_pack`, `calibration_pack`, `build_pptx`, `audit`, `verify_parity`, `contact_sheet`, `resize_pack` (Magic Resize $0), `rebrand`, `svg_pack`, `generate_background`, `fetch_photo`, `sales_kit`, `upload_plan`, `stage_ephemeral_url`, `open_for_drag`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": [
                            "validate_edit",
                            "validate_merge",
                            "presets",
                            "extract_style",
                            "compose_pack",
                            "scaffold_pack",
                            "calibration_pack",
                            "import_pptx",
                            "polish_pack",
                            "build_pptx",
                            "audit",
                            "verify_parity",
                            "contact_sheet",
                            "before_after",
                            "resize_pack",
                            "rebrand",
                            "svg_pack",
                            "vectorize_svg",
                            "remove_bg",
                            "generate_background",
                            "fetch_photo",
                            "sales_kit",
                            "upload_plan",
                            "stage_ephemeral_url",
                            "open_for_drag"
                        ],
                        "description": "Default 'presets'."
                    },
                    "merge": { "type": "object", "description": "Proposed merge-designs arguments for validate_merge. No request is sent." },
                    "document_types": { "type": "object", "description": "Optional known document types by design ID for local merge validation only." },
                    "edit": { "type": "object", "description": "For validate_edit, pass the proposed edit-design arguments. Does not check server state, permissions or ID freshness." },
                    "working_dir": { "type": "string" },
                    "output_dir": { "type": "string", "description": "Output folder for generated pack/SVG/sales files." },
                    "output_path": { "type": "string", "description": "Optional explicit file output path (.pptx, .png, .json)." },
                    "slides": {
                        "type": "array",
                        "items": { "type": "object" },
                        "description": "For `compose_pack`: array of `{ archetype, slots: { badge, title, subtitle, body, bullets, stat, author, left_title, left_items, right_title, right_items, cta, photo_label }, background_hex? }` using the 20 parametric archetypes (0 raw coordinates)."
                    },
                    "open_browser": { "type": "boolean", "description": "For `open_for_drag`: open https://www.canva.com/ in browser (default true)." },
                    "fill_photos": { "type": "boolean", "description": "For `compose_pack`/`scaffold_pack` in own_brand mode: auto-fetch CC0/stock photo and embed into `[FOTO]` slots." },
                    "photo_query": { "type": "string", "description": "Keyword query for `fetch_photo` or `fill_photos`." },
                    "query": { "type": "string", "description": "Alias for `photo_query` in `fetch_photo`." },
                    "orientation": { "type": "string", "enum": ["portrait", "landscape", "square"], "description": "Preferred photo orientation for `fetch_photo`." },
                    "render_via_soffice": { "type": "boolean", "description": "For `verify_parity`: if LibreOffice + pdftoppm are installed, also render actual .pptx slides to PNG." },
                    "ttl_secs": { "type": "integer", "description": "For `stage_ephemeral_url`: link expiry in seconds 60..600 (default 300)." },
                    "spec_path": { "type": "string", "description": "Path to design_spec.json for build_pptx/audit/contact_sheet/resize_pack/rebrand/sales_kit/upload_plan." },
                    "spec": { "type": "object", "description": "Inline DesignPack JSON alternative to spec_path." },
                    "brand_kit_path": { "type": "string", "description": "Path to brand_kit.json." },
                    "brand_kit": { "type": "object", "description": "Inline BrandKit JSON (palette, fonts, handle, name)." },
                    "brand_name": { "type": "string" },
                    "handle": { "type": "string", "description": "Social handle e.g. '@tumarca'." },
                    "pack_name": { "type": "string" },
                    "topic": { "type": "string", "description": "Topic/niche for scaffold_pack." },
                    "format": { "type": "string", "description": "ig_post | ig_square | ig_story | pinterest | yt_thumb | pitch_deck | linkedin_carousel | a4_portrait | letter_portrait | fb_cover." },
                    "target_format": { "type": "string", "description": "Destination format for Magic Resize (`resize_pack`)." },
                    "slide_count": { "type": "integer", "description": "Number of slides 1..30 (default 6)." },
                    "copy_mode": { "type": "string", "enum": ["own_brand", "sell_template"], "description": "Publish-ready brand copy vs clean Etsy/Gumroad template placeholders." },
                    "language": { "type": "string", "enum": ["es", "en"], "description": "Default 'es'." },
                    "canva_plan": { "type": "string", "enum": ["free", "pro"], "description": "Target Canva tier ('free' works universally on Free & Pro; 'pro' unlocks Canva Pro fonts & template-link guidance)." },
                    "image_path": { "type": "string", "description": "Reference screenshot/photo path for `extract_style`." },
                    "reference_image": { "type": "string", "description": "Optional inspiration screenshot for `scaffold_pack` to auto-clone palette & mood." },
                    "background_style": { "type": "string", "enum": ["paper_grain", "soft_gradient", "arch_minimal", "organic_blobs", "grid_editorial", "linen"], "description": "Procedural watermark-free background texture." },
                    "include_svg_pack": { "type": "boolean", "description": "Also generate 12 Canva-recolorable <=5-color SVG stickers in scaffold_pack." },
                    "include_sales_kit": { "type": "boolean", "description": "Also generate Etsy/IG mockup PNG + clickable delivery PDF in scaffold_pack." },
                    "canva_template_url": { "type": "string", "description": "Canva share template URL embedded in the clickable delivery PDF." },
                    "auto_fix_contrast": { "type": "boolean", "description": "Default true for `rebrand`: guarantees WCAG contrast after palette swap." },
                    "update_handle": { "type": "boolean", "description": "Default true for `rebrand`: replaces footer handle across all slides." },
                    "show_safe_zones": { "type": "boolean", "description": "Default true: draw platform safe-zone overlay on contact_sheet." },
                    "svg_path": { "type": "string", "description": "Validate a single .svg file for Canva recolorability (<=5 flat colors)." },
                    "pptx_path": { "type": "string", "description": "PPTX file path for `import_pptx`, `verify_parity`, `stage_ephemeral_url`, `open_for_drag`, or `upload_plan`." },
                    "before_path": { "type": "string", "description": "Original image path for `before_after`." },
                    "after_path": { "type": "string", "description": "Improved image path for `before_after`." },
                    "before_label": { "type": "string", "description": "Left badge label for `before_after` (default 'ANTES')." },
                    "after_label": { "type": "string", "description": "Right badge label for `before_after` (default 'DESPUÉS')." },
                    "mode": { "type": "string", "enum": ["auto", "studio", "color", "ai"], "description": "Cutout mode for `remove_bg` (default 'auto')." },
                    "tolerance": { "type": "number", "description": "Color distance tolerance for `remove_bg` / `vectorize_svg` (default 28)." },
                    "feather_px": { "type": "integer", "description": "Soft edge feather radius 0..3 for `remove_bg` (default 2)." },
                    "target_hex": { "type": "string", "description": "Optional explicit background hex to remove in `remove_bg`." },
                    "trim_transparent": { "type": "boolean", "description": "Trim excess transparent borders in `remove_bg` (default false)." },
                    "max_colors": { "type": "integer", "description": "Flat color count 1..5 for `vectorize_svg` (default 4, Canva <=5 limit)." },
                    "strip_bg": { "type": "boolean", "description": "Auto-strip outer solid background in `vectorize_svg` (default true)." },
                    "unify_fonts": { "type": "boolean", "description": "For `polish_pack`: normalize fonts to Canva Free/Pro whitelist (default true)." },
                    "fix_contrast": { "type": "boolean", "description": "For `polish_pack`: enforce WCAG 2.1 contrast (default true)." },
                    "fix_safe_zones": { "type": "boolean", "description": "For `polish_pack`: clamp text/CTAs into platform safe-zones (default true)." },
                    "fix_overflow": { "type": "boolean", "description": "For `polish_pack`: expand/fit overflowing text boxes with +15% Canva margin (default true)." },
                    "snap_alignment": { "type": "boolean", "description": "For `polish_pack`: snap jittery elements to clean left/center axes (default true)." },
                    "svg_dir": { "type": "string", "description": "Optional SVG stickers folder for `upload_plan`." },
                    "headline": { "type": "string", "description": "Mockup cover headline for `sales_kit`." },
                    "badge": { "type": "string", "description": "Mockup top badge text for `sales_kit`." },
                    "subtitle": { "type": "string", "description": "Mockup subtitle for `sales_kit`." },
                    "cols": { "type": "integer" },
                    "tile_width": { "type": "integer" },
                    "max_slides": { "type": "integer" },
                    "width_px": { "type": "integer" },
                    "height_px": { "type": "integer" },
                    "seed": { "type": "integer" }
                }
            }
        }));
        tools.push(json!({
            "name": "cockpit_whatsapp",
            "description": "WhatsApp Business Cloud API v23.0 + Coexistence + 24/7 Relay Webhook + Private Local SQLite FTS5 Brain ($0, Win/Mac/Linux): `status`, `setup` (Cloud API creds + push webhook verify_token/app_secret HMAC to Cloudflare Relay), `sync_webhook` (pull queued Meta events + auto-download & Whisper-transcribe `.ogg` voice notes + prompt-injection taint guard), `ingest_webhook` (ingest raw Meta JSON incl. Coexistence `smb_message_echoes`/`history`), `inbox`, `thread`, `search` (instant BM25 across chats & voice transcripts), `contacts` (local CRM notes/tags), `check_window` (Meta 24h window guard), `download_media`, `transcribe_audio`, `send_text`, `send_template`, `send_buttons`, `send_list`, `send_flow` (WhatsApp Flows v3), `send_catalog`, `send_media` (upload & send local files like Canva Studio PDFs/mockups), `list_drafts`, `approve_draft` (Human-in-the-Loop confirmation), `cancel_draft`, `mark_read`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": [
                            "status",
                            "setup",
                            "sync_webhook",
                            "ingest_webhook",
                            "inbox",
                            "thread",
                            "search",
                            "contacts",
                            "check_window",
                            "download_media",
                            "transcribe_audio",
                            "send_text",
                            "send_template",
                            "send_buttons",
                            "send_list",
                            "send_flow",
                            "send_catalog",
                            "send_media",
                            "list_drafts",
                            "approve_draft",
                            "cancel_draft",
                            "mark_read"
                        ],
                        "description": "Default 'status'."
                    },
                    "to": { "type": "string", "description": "Recipient phone in E.164 international format (e.g. '34612345678')." },
                    "phone": { "type": "string", "description": "Alias for `to` / contact phone filter." },
                    "text": { "type": "string", "description": "Message body text." },
                    "caption": { "type": "string", "description": "Caption for `send_media`." },
                    "file_path": { "type": "string", "description": "Local file to upload & send (`send_media`, e.g. Canva PDF/PNG) or transcribe (`transcribe_audio`)." },
                    "media_url": { "type": "string", "description": "Public HTTPS media URL alternative for `send_media`." },
                    "media_type": { "type": "string", "enum": ["image", "document", "audio", "video"] },
                    "media_id": { "type": "string", "description": "Meta media ID for `download_media`." },
                    "template_name": { "type": "string", "description": "Approved Meta template name for `send_template` (required outside 24h window)." },
                    "language_code": { "type": "string", "description": "Template language code (default 'es')." },
                    "body_params": { "type": "array", "items": { "type": "string" }, "description": "Template body variables." },
                    "header_image_url": { "type": "string" },
                    "buttons": { "type": "array", "items": { "type": "object" }, "description": "1..3 buttons `{ id, title }` (max 20 chars) for `send_buttons`." },
                    "button_label": { "type": "string", "description": "List CTA button label for `send_list`." },
                    "sections": { "type": "array", "items": { "type": "object" }, "description": "Sections `{ title, rows: [{ id, title, description? }] }` for `send_list`." },
                    "flow_id": { "type": "string", "description": "Meta WhatsApp Flow ID for `send_flow`." },
                    "flow_cta": { "type": "string", "description": "CTA button label for `send_flow` (max 20 chars)." },
                    "flow_token": { "type": "string" },
                    "screen": { "type": "string", "description": "Initial screen ID for `send_flow`." },
                    "mode": { "type": "string", "enum": ["published", "draft"], "description": "Flow mode (default 'published')." },
                    "data": { "type": "object", "description": "Initial screen data for `send_flow`." },
                    "catalog_id": { "type": "string", "description": "Meta catalog ID for `send_catalog`." },
                    "product_retailer_id": { "type": "string", "description": "Optional single product SKU for `send_catalog`." },
                    "header": { "type": "string" },
                    "footer": { "type": "string" },
                    "preview_url": { "type": "boolean" },
                    "draft_id": { "type": "string", "description": "Draft ID for `approve_draft` or `cancel_draft`." },
                    "approved_by_user": { "type": "boolean", "description": "ONLY set true if the user explicitly confirmed this exact send." },
                    "wa_msg_id": { "type": "string", "description": "Message ID for `mark_read`." },
                    "query": { "type": "string", "description": "Full-text search query across chats and voice transcripts (`search`)." },
                    "name": { "type": "string", "description": "Contact display name (`contacts`)." },
                    "notes": { "type": "string", "description": "Local CRM notes (`contacts`)." },
                    "tags": { "type": "string", "description": "Comma-separated CRM tags (`contacts`)." },
                    "payload": { "type": "object", "description": "Raw Meta webhook JSON for `ingest_webhook`." },
                    "auto_transcribe": { "type": "boolean", "description": "Auto-transcribe incoming `.ogg` voice notes via Whisper (default true)." },
                    "phone_number_id": { "type": "string", "description": "Meta Cloud API Phone Number ID (`setup`)." },
                    "waba_id": { "type": "string", "description": "Meta WhatsApp Business Account ID (`setup`)." },
                    "access_token": { "type": "string", "description": "Meta System User access token (`setup`)." },
                    "verify_token": { "type": "string", "description": "Webhook verify token (`setup`)." },
                    "app_secret": { "type": "string", "description": "Meta App Secret for HMAC-SHA256 webhook verification (`setup`)." },
                    "business_name": { "type": "string" },
                    "coexistence_mode": { "type": "boolean", "description": "Enable Meta Coexistence notes & echo awareness (`setup`)." },
                    "require_confirm": { "type": "boolean", "description": "Enforce Human-in-the-Loop draft before send (default true)." },
                    "max_outbound_per_hour": { "type": "integer", "description": "Anti-ban hourly outbound cap (default 40)." },
                    "configure_relay_webhook": { "type": "boolean", "description": "Push verify_token/app_secret to Cloudflare Relay (`setup`)." },
                    "only_pending": { "type": "boolean" },
                    "limit": { "type": "integer" },
                    "db_path": { "type": "string", "description": "Optional SQLite path override." }
                }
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
                        "enum": ["status", "dispatch", "dispatch_local", "steer_local", "stop_local", "chats", "digest", "watch", "game_mode"],
                        "description": "Default 'status'. 'chats' lists local+remote chats & RAM; 'digest' returns a $0 compact executive summary of local chats (excluding bots by default); 'watch' tracks a thread_id's progress; 'dispatch' starts/continues a remote chat on a paired PC; 'dispatch_local' opens a new visible local chat (or batch of up to 4 independent chats via `batch`) on THIS PC; 'steer_local' sends live guidance to a local chat; 'stop_local' stops/pauses a local chat; 'game_mode' reads/toggles Modo Juego."
                    },
                    "prompt": { "type": "string", "description": "Task or message to evaluate, dispatch, or steer." },
                    "batch": {
                        "type": "array",
                        "description": "For 'dispatch_local': up to 4 independent tasks [{prompt, project?, thread_id?, title?, model?, effort?}] dispatched in parallel under one batch_id without stealing focus.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "prompt": { "type": "string" },
                                "project": { "type": "string" },
                                "thread_id": { "type": "string" },
                                "title": { "type": "string" },
                                "model": { "type": "string" },
                                "effort": { "type": "string" }
                            },
                            "required": ["prompt"]
                        }
                    },
                    "thread_ids": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional list of thread_ids to filter for action='digest'."
                    },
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
            "description": "Inspect real empirical comparative benchmarks (`action:\"status\"`), analyze sanitized black-box behavioral trajectory traces (`action:\"traces\"`), audit local session efficiency offline from transcript.jsonl (`action:\"audit_sessions\"`), or execute a live timed comparison (`action:\"run\"`) across Claude, Codex, Antigravity, OpenCode Free, and Copilot Free models.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["status", "run", "traces", "audit_sessions"], "description": "'status' returns recorded benchmarks + subagent ranking; 'traces' analyzes traces/trace_log.jsonl; 'audit_sessions' audits local agy/Claude/Codex session logs offline (cache hit rate, turns/10 actions, tool bytes, spills, optional A/B); 'run' executes real probes." },
                    "include_live_usage": { "type": "boolean", "description": "For status, query current account quotas (default true). Set false for an offline ranking." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100, "description": "For audit_sessions: max recent sessions to scan (default 10)." },
                    "since": { "type": "string", "description": "For audit_sessions: optional ISO-8601 or epoch-seconds lower bound." },
                    "before_since": { "type": "string", "description": "For audit_sessions A/B: cutoff timestamp for the 'before' bucket." },
                    "after_since": { "type": "string", "description": "For audit_sessions A/B: cutoff timestamp for the 'after' bucket." },
                    "format": { "type": "string", "enum": ["tsv", "json"], "description": "For audit_sessions: compact 'tsv' (default) or 'json'." },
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
                    "action": { "type": "string", "enum": ["recall", "remember", "list", "forget", "supersede", "reinforce", "search_threads"], "description": "Default 'recall'. Use 'supersede' to retire stale rules (ACE/Decay) or 'reinforce' to boost a verified rule." },
                    "scope": { "type": "string", "description": "'global' or 'project' (default 'global')." },
                    "category": { "type": "string", "description": "'preference'|'decision'|'fact'|'rule'|'note'." },
                    "title": { "type": "string" },
                    "content": { "type": "string" },
                    "tags": { "type": "string" },
                    "query": { "type": "string" },
                    "id": { "type": "integer" },
                    "replaced_by": { "type": "integer", "description": "Optional newer memory id when action='supersede'." },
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
