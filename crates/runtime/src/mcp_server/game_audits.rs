//! Herramientas MCP de auditoría y automatización para Blender 3D, Roblox Studio y Unity.

use super::*;

pub(super) fn handle_blender_audit(args: &Value) -> Value {
    let mode = args.get("mode").and_then(Value::as_str).unwrap_or("audit");
    let project_root = resolve_fs_path(args.get("working_dir").and_then(Value::as_str));
    if mode.eq_ignore_ascii_case("art_style") {
        if let Some(card_val) = args.get("style_card") {
            let Ok(card) = serde_json::from_value::<crate::blender_audit::ArtStyleCard>(card_val.clone()) else {
                return err_text("Invalid `style_card` JSON (requires project_name, visual_style).".into());
            };
            return match crate::blender_audit::save_art_style(&project_root, &card) {
                Ok(p) => ok_text(format!("Saved project Art Style Card -> `{}`", p.display())),
                Err(e) => err_text(e),
            };
        }
        return match crate::blender_audit::load_art_style(&project_root) {
            Some(card) => ok_text(serde_json::to_string_pretty(&card).unwrap_or_default()),
            None => ok_text("No `.cockpit/art_style.json` yet; pass `style_card` to save project art direction.".into()),
        };
    }
    if mode.eq_ignore_ascii_case("ensure_mcp") {
        let bf = args.get("blend_file").and_then(Value::as_str);
        let wait_secs = args.get("wait_secs").and_then(Value::as_u64).unwrap_or(14);
        return match crate::blender_audit::ensure_blender_mcp_running(bf, wait_secs) {
            Ok(msg) => ok_text(msg),
            Err(e) => err_text(e),
        };
    }
    if mode.eq_ignore_ascii_case("pbr_fetch") {
        let repo_root = crate::bridges::detect_cockpit_repo_root()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(".")));
        let asset_id = args.get("asset_id").and_then(Value::as_str);
        let query = args.get("search_query").and_then(Value::as_str);
        let res = args.get("resolution").and_then(Value::as_str).unwrap_or("1k");
        return match crate::blender_audit::run_pbr_fetch(&repo_root, &project_root, asset_id, query, res) {
            Ok(json_out) => ok_text(json_out),
            Err(e) => err_text(e),
        };
    }
    if mode.eq_ignore_ascii_case("colab_3d") {
        let repo_root = crate::bridges::detect_cockpit_repo_root()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(".")));
        let info = crate::blender_audit::colab_3d_playbook(&repo_root);
        return ok_text(serde_json::to_string_pretty(&info).unwrap_or_default());
    }
    if mode.eq_ignore_ascii_case("plan_3d") {
        let Some(subject) = args.get("subject").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
            return err_text("Missing `subject` for `cockpit_blender_audit(mode:'plan_3d')`.".into());
        };
        let style = args.get("style").and_then(Value::as_str);
        let plan = crate::blender_audit::plan_3d_asset_in(&project_root, subject, style);
        return ok_text(serde_json::to_string_pretty(&plan).unwrap_or_default());
    }
    let repo_root = crate::bridges::detect_cockpit_repo_root()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(".")));
    let opts = crate::blender_audit::BlenderAuditOptions {
        mode: mode.to_string(),
        blend_file: args.get("blend_file").and_then(Value::as_str).map(str::to_string),
        import_mesh: args.get("import_mesh").and_then(Value::as_str).map(str::to_string),
        export_path: args.get("export_path").and_then(Value::as_str).map(str::to_string),
        render_dir: args.get("render_dir").and_then(Value::as_str).map(str::to_string),
        max_tris: args.get("max_tris").and_then(Value::as_u64).unwrap_or(10_000) as u32,
        retopo_quads: args.get("retopo_quads").and_then(Value::as_bool).unwrap_or(false),
        target_faces: args.get("target_faces").and_then(Value::as_u64).map(|n| n as u32),
        separate_parts: args.get("separate_parts").and_then(Value::as_str).map(str::to_string),
        material_preset: args.get("material_preset").and_then(Value::as_str).map(str::to_string),
        bake_pbr_dir: args.get("bake_pbr_dir").and_then(Value::as_str).map(str::to_string),
        bake_res: args.get("bake_res").and_then(Value::as_u64).unwrap_or(1024) as u32,
        rig_r15: args.get("rig_r15").and_then(Value::as_bool).unwrap_or(false),
        source_anim_path: args.get("source_anim_path").and_then(Value::as_str).map(str::to_string),
        contact_sheet_path: args.get("contact_sheet_path").and_then(Value::as_str).map(str::to_string),
        object_name: args.get("object_name").and_then(Value::as_str).map(str::to_string),
        joint_type: args.get("joint_type").and_then(Value::as_str).map(str::to_string),
        joint_axis: args.get("joint_axis").and_then(Value::as_str).map(str::to_string),
        hinge_edge: args.get("hinge_edge").and_then(Value::as_str).map(str::to_string),
        min_limit: args.get("min_limit").and_then(Value::as_f64),
        max_limit: args.get("max_limit").and_then(Value::as_f64),
        target_name: args.get("target_name").and_then(Value::as_str).map(str::to_string),
        relation: args.get("relation").and_then(Value::as_str).map(str::to_string),
        margin: args.get("margin").and_then(Value::as_f64),
        mesh_op_name: args.get("mesh_op_name").and_then(Value::as_str).map(str::to_string),
        bevel_width: args.get("bevel_width").and_then(Value::as_f64),
        bevel_segments: args.get("bevel_segments").and_then(Value::as_u64).map(|n| n as u32),
        kit_part: args.get("kit_part").and_then(Value::as_str).map(str::to_string),
        scale: args.get("scale").and_then(Value::as_f64),
        checkpoint_tag: args.get("checkpoint_tag").and_then(Value::as_str).map(str::to_string),
        wireframe: args.get("wireframe").and_then(Value::as_bool),
        target_studs: args.get("target_studs").and_then(Value::as_f64),
        studs_to_meters: args.get("studs_to_meters").and_then(Value::as_bool).unwrap_or(false),
    };
    let run_headless = args.get("run_headless").and_then(Value::as_bool).unwrap_or(false);
    if run_headless {
        match crate::blender_audit::run_headless(&repo_root, &opts) {
            Ok(json_out) => ok_text(json_out),
            Err(e) => err_text(e),
        }
    } else {
        let snippet = crate::blender_audit::build_mcp_snippet(&repo_root, &opts);
        ok_text(format!(
            "Run this 0-token deterministic pipeline in `blender::execute_blender_code`:\n```python\n{snippet}\n```"
        ))
    }
}


pub(super) fn handle_unity_audit(args: &Value) -> Value {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("audit");
    let root = resolve_fs_path(args.get("working_dir").and_then(Value::as_str));
    match action {
        "toolchain" => {
            let rep = crate::unity_audit::inspect_unity_toolchain(&root);
            ok_text(serde_json::to_string_pretty(&rep).unwrap_or_default())
        }
        "test" => {
            let platform = args.get("test_platform").and_then(Value::as_str).unwrap_or("EditMode");
            match crate::unity_audit::run_unity_tests(&root, platform) {
                Ok(out) => ok_text(out),
                Err(e) => err_text(e),
            }
        }
        _ => {
            let max_findings = args.get("max_findings").and_then(Value::as_u64).unwrap_or(60) as usize;
            let rep = crate::unity_audit::audit_unity_project(&root, max_findings);
            ok_text(serde_json::to_string_pretty(&rep).unwrap_or_default())
        }
    }
}

pub(super) fn handle_roblox_audit(args: &Value) -> Value {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("audit");
    let root = resolve_fs_path(args.get("working_dir").and_then(Value::as_str));
    match action {
        "ensure_edit" | "stop_play" => {
            let studio_id = args.get("studio_id").and_then(Value::as_str);
            match crate::roblox_explorer::ensure_edit_mode(studio_id) {
                Ok(msg) => ok_text(msg),
                Err(e) => err_text(e),
            }
        }
        "deps_graph" => {
            let max_files = args.get("max_files").and_then(Value::as_u64).unwrap_or(400) as usize;
            let graph = crate::roblox_loop::build_luau_deps_graph(&root, max_files);
            ok_text(crate::roblox_loop::format_luau_deps_graph(&graph))
        }
        "ui_audit" => {
            let target_path = args.get("target_path").and_then(Value::as_str);
            let dm = args.get("datamodel_type").and_then(Value::as_str);
            let studio_id = args.get("studio_id").and_then(Value::as_str);
            let min_tap = args.get("min_tap_px").and_then(Value::as_u64).unwrap_or(44) as u32;
            let emit_only = args.get("emit_luau_only").and_then(Value::as_bool).unwrap_or(false);
            if emit_only {
                return match crate::roblox_explorer::build_ui_audit_luau(target_path, min_tap) {
                    Ok(code) => ok_text(format!(
                        "# Roblox UI Audit Luau ($0)\nRun via `roblox-studio::execute_luau`:\n```lua\n{code}\n```"
                    )),
                    Err(e) => err_text(e),
                };
            }
            match crate::roblox_explorer::run_live_ui_audit(studio_id, dm, target_path, min_tap) {
                Ok(rep) => ok_text(crate::roblox_explorer::format_ui_audit_report(&rep)),
                Err(e) => err_text(e),
            }
        }
        "perf_check" => {
            let dm = args.get("datamodel_type").and_then(Value::as_str);
            let studio_id = args.get("studio_id").and_then(Value::as_str);
            let sample_secs = args.get("sample_secs").and_then(Value::as_f64).unwrap_or(2.0) as f32;
            let emit_only = args.get("emit_luau_only").and_then(Value::as_bool).unwrap_or(false);
            if emit_only {
                let code = crate::roblox_explorer::build_perf_memory_check_luau(sample_secs);
                return ok_text(format!(
                    "# Roblox Perf / Memory Check Luau ($0)\nRun via `roblox-studio::execute_luau`:\n```lua\n{code}\n```"
                ));
            }
            match crate::roblox_explorer::run_live_perf_check(studio_id, dm, sample_secs) {
                Ok(rep) => ok_text(crate::roblox_explorer::format_perf_report(&rep)),
                Err(e) => err_text(e),
            }
        }
        "toolchain" => {
            let run_checks = args.get("run_checks").and_then(Value::as_bool).unwrap_or(false);
            let rep = crate::roblox_loop::inspect_roblox_toolchain(&root, run_checks);
            ok_text(serde_json::to_string_pretty(&rep).unwrap_or_default())
        }
        "rojo" => {
            let projects = crate::roblox_loop::detect_rojo_projects(&root);
            ok_text(format!(
                "Rojo projects in `{}`: {}",
                root.display(),
                if projects.is_empty() { "none".into() } else { projects.join(", ") }
            ))
        }
        "lune" => {
            let Some(script) = args.get("script").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing `script` path for `cockpit_roblox_audit(action:'lune')`.".into());
            };
            let extra: Vec<String> = args
                .get("args")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default();
            match crate::roblox_loop::run_lune_headless(&root, std::path::Path::new(script), &extra) {
                Ok(out) => ok_text(out),
                Err(e) => err_text(e),
            }
        }
        "level_gen" => {
            let w = args.get("width").and_then(Value::as_u64).unwrap_or(12) as usize;
            let h = args.get("height").and_then(Value::as_u64).unwrap_or(12) as usize;
            let seed = args.get("seed").and_then(Value::as_u64).unwrap_or(42);
            let dens = args.get("wall_density_pct").and_then(Value::as_u64).unwrap_or(32) as u8;
            let lvl = crate::roblox_loop::generate_solvable_level(w, h, seed, dens);
            ok_text(format!(
                "# Solvable Roblox Level ({}x{}, seed={}, BFS shortest={} steps)\n```text\n{}\n```\n```lua\n{}\n```",
                lvl.width, lvl.height, lvl.seed, lvl.shortest_path_steps, lvl.ascii_map, lvl.roblox_luau
            ))
        }
        "vfx_flipbook" => {
            let kind = args.get("kind").and_then(Value::as_str).unwrap_or("spark");
            let Some(out_path) = args.get("out_path").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing `out_path` for `cockpit_roblox_audit(action:'vfx_flipbook')`.".into());
            };
            let grid = args.get("grid").and_then(Value::as_u64).unwrap_or(4) as u32;
            let tile = args.get("tile_px").and_then(Value::as_u64).unwrap_or(128) as u32;
            match crate::roblox_assets::generate_vfx_flipbook(kind, std::path::Path::new(out_path), grid, tile) {
                Ok(res) => ok_text(serde_json::to_string_pretty(&res).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "sfx_variants" => {
            let Some(inp) = args.get("input_audio").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing `input_audio` for `sfx_variants`.".into());
            };
            let Some(out_dir) = args.get("out_path").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing `out_path` directory for `sfx_variants`.".into());
            };
            let count = args.get("count").and_then(Value::as_u64).unwrap_or(5) as usize;
            match crate::roblox_assets::generate_sfx_variants(std::path::Path::new(inp), std::path::Path::new(out_dir), count) {
                Ok(files) => ok_text(format!("Generated {} SFX variants:\n{}", files.len(), files.join("\n"))),
                Err(e) => err_text(e),
            }
        }
        "pack_sprites" => {
            let inputs: Vec<std::path::PathBuf> = args
                .get("input_images")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(std::path::PathBuf::from).collect())
                .unwrap_or_default();
            let Some(out_png) = args.get("out_path").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing `out_path` PNG for `pack_sprites`.".into());
            };
            let out_json = args
                .get("out_json")
                .and_then(Value::as_str)
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| std::path::Path::new(out_png).with_extension("json"));
            match crate::roblox_assets::pack_sprite_sheet(&inputs, std::path::Path::new(out_png), &out_json) {
                Ok(res) => ok_text(serde_json::to_string_pretty(&res).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        _ => {
            let max_findings = args.get("max_findings").and_then(Value::as_u64).unwrap_or(60) as usize;
            let report = crate::roblox_loop::audit_luau_project(&root, max_findings);
            let rows: Vec<Vec<String>> = report
                .findings
                .iter()
                .map(|f| {
                    vec![
                        f.severity.clone(),
                        f.file.clone(),
                        f.line.to_string(),
                        f.rule.clone(),
                        f.detail.clone(),
                    ]
                })
                .collect();
            let table = crate::toon::encode_table(
                "luau_findings",
                &["sev", "file", "line", "rule", "detail"],
                &rows,
            );
            ok_text(format!(
                "# Roblox Luau Audit ({} scripts, rojo={:?}, {} findings)\n{table}",
                report.scripts_scanned,
                report.rojo_projects,
                report.findings.len()
            ))
        }
    }
}

