//! Generador de snippets Python inline para ejecutar `asset_polish_roblox.py` vía Blender MCP.

use std::path::{Path, PathBuf};

use super::types::BlenderAuditOptions;

pub(super) const SCRIPT_REL_PATH: &str = "scripts/blender/asset_polish_roblox.py";

/// Resuelve la ubicación de `scripts/blender/asset_polish_roblox.py` en el repo actual o en Cockpit.
pub fn resolve_script_path(repo_root: &Path) -> Option<PathBuf> {
    let direct = repo_root.join(SCRIPT_REL_PATH);
    if direct.is_file() {
        return Some(direct);
    }
    crate::bridges::detect_cockpit_repo_root()
        .map(|r| r.join(SCRIPT_REL_PATH))
        .filter(|p| p.is_file())
}

fn py_opt_str(val: Option<&str>) -> String {
    val.map(|p| format!("r'{}'", p.replace('\'', "")))
        .unwrap_or_else(|| "None".into())
}

fn resolve_render_output_path(
    explicit: Option<&str>,
    render_dir: Option<&str>,
    default_file: &str,
) -> String {
    if let Some(p) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        return p.to_string();
    }
    if let Some(dir) = render_dir.map(str::trim).filter(|s| !s.is_empty()) {
        let low = dir.to_ascii_lowercase();
        if low.ends_with(".jpg") || low.ends_with(".jpeg") || low.ends_with(".png") {
            return dir.to_string();
        }
        return Path::new(dir)
            .join(default_file)
            .to_string_lossy()
            .replace('\\', "/");
    }
    default_file.to_string()
}

/// Construye un bloque compacto de Python listo para `blender::execute_blender_code`.
pub fn build_mcp_snippet(repo_root: &Path, opts: &BlenderAuditOptions) -> String {
    let script_path = resolve_script_path(repo_root)
        .unwrap_or_else(|| repo_root.join(SCRIPT_REL_PATH))
        .to_string_lossy()
        .replace('\\', "/");
    let header = format!(
        "import importlib.util, json\n\
         spec = importlib.util.spec_from_file_location('asset_polish_roblox', r'{script_path}')\n\
         mod = importlib.util.module_from_spec(spec); spec.loader.exec_module(mod)\n"
    );
    match opts.mode.to_ascii_lowercase().as_str() {
        "blender_to_roblox_pbr" => {
            let ts = opts
                .target_studs
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|v| format!("{v}"))
                .unwrap_or_else(|| "None".into());
            format!(
                "{header}res = mod.blender_to_roblox_pbr(export_path={export}, bake_pbr_dir={bake}, \
                 bake_res={bres}, max_tris={max_tris}, target_studs={ts}, studs_to_meters={s2m}, \
                 material_preset={mat}, import_mesh={imp})\n\
                 print(json.dumps(res, ensure_ascii=False))",
                export = py_opt_str(opts.export_path.as_deref()),
                bake = py_opt_str(opts.bake_pbr_dir.as_deref()),
                bres = opts.bake_res.clamp(256, 1024),
                max_tris = opts.max_tris.clamp(100, 10_000),
                s2m = if opts.studs_to_meters { "True" } else { "False" },
                mat = py_opt_str(opts.material_preset.as_deref()),
                imp = py_opt_str(opts.import_mesh.as_deref()),
            )
        }
        "setup_ik" => format!(
            "{header}res = mod.setup_r15_ik(armature_name={})\nprint(json.dumps(res, ensure_ascii=False))",
            py_opt_str(opts.object_name.as_deref())
        ),
        "contact_sheet" => {
            let out = resolve_render_output_path(
                opts.contact_sheet_path
                    .as_deref()
                    .or(opts.export_path.as_deref()),
                opts.render_dir.as_deref(),
                "contact_sheet_2x3.jpg",
            );
            format!(
                "{header}res = mod.render_contact_sheet(r'{}')\nprint(json.dumps(res, ensure_ascii=False))",
                out.replace('\'', "")
            )
        }
        "retarget_r15" => format!(
            "{header}res = mod.retarget_to_r15(source_anim_path={}, export_path={}, floor_clamp=True)\nprint(json.dumps(res, ensure_ascii=False))",
            py_opt_str(opts.source_anim_path.as_deref()),
            py_opt_str(opts.export_path.as_deref())
        ),
        "articulate" => format!(
            "{header}res = mod.articulate_mechanical(obj_name={}, joint_type='{}', axis='{}', hinge_edge='{}', min_limit={}, max_limit={})\nprint(json.dumps(res, ensure_ascii=False))",
            py_opt_str(opts.object_name.as_deref()),
            opts.joint_type.as_deref().unwrap_or("hinge"),
            opts.joint_axis.as_deref().unwrap_or("Z"),
            opts.hinge_edge.as_deref().unwrap_or("min_x"),
            opts.min_limit.unwrap_or(0.0),
            opts.max_limit.unwrap_or(90.0),
        ),
        "cage_atlas" => format!(
            "{header}res = mod.bake_cage_atlas(atlas_dir={}, res={})\nprint(json.dumps(res, ensure_ascii=False))",
            py_opt_str(Some(opts.bake_pbr_dir.as_deref().unwrap_or("atlas_out"))),
            opts.bake_res.clamp(256, 4096),
        ),
        "layout_fix" => format!(
            "{header}res = mod.layout_ground_and_resolve(floor_z=0.0)\nprint(json.dumps(res, ensure_ascii=False))"
        ),
        "lods" => format!(
            "{header}res = mod.generate_lods(out_dir={}, base_name='{}')\nprint(json.dumps(res, ensure_ascii=False))",
            py_opt_str(Some(opts.render_dir.as_deref().unwrap_or("lods_out"))),
            opts.object_name.as_deref().unwrap_or("asset").replace('\'', ""),
        ),
        "place_relative" => format!(
            "{header}res = mod.place_relative(obj_name={}, relation='{}', target_name={}, margin={})\nprint(json.dumps(res, ensure_ascii=False))",
            py_opt_str(opts.object_name.as_deref()),
            opts.relation.as_deref().unwrap_or("snap_floor").replace('\'', ""),
            py_opt_str(opts.target_name.as_deref()),
            opts.margin.unwrap_or(0.0),
        ),
        "scene_measure" => format!(
            "{header}res = mod.scene_measure(obj_a={}, obj_b={})\nprint(json.dumps(res, ensure_ascii=False))",
            py_opt_str(opts.object_name.as_deref()),
            py_opt_str(opts.target_name.as_deref()),
        ),
        "quad_view" => {
            let out = resolve_render_output_path(
                opts.contact_sheet_path.as_deref(),
                opts.render_dir.as_deref(),
                "quad_view.jpg",
            );
            format!(
                "{header}res = mod.render_quad_view(out_path={}, wireframe={})\nprint(json.dumps(res, ensure_ascii=False))",
                py_opt_str(Some(&out)),
                if opts.wireframe.unwrap_or(true) { "True" } else { "False" },
            )
        }
        "topology_xray" => {
            let out = resolve_render_output_path(
                opts.contact_sheet_path.as_deref(),
                opts.render_dir.as_deref(),
                "topology_xray.jpg",
            );
            format!(
                "{header}res = mod.topology_xray(out_path={}, obj_name={})\nprint(json.dumps(res, ensure_ascii=False))",
                py_opt_str(Some(&out)),
                py_opt_str(opts.object_name.as_deref()),
            )
        }
        "mesh_op" => format!(
            "{header}res = mod.mesh_op(op='{}', obj_name={}, target_name={}, bevel_width={}, bevel_segments={}, axis='{}')\nprint(json.dumps(res, ensure_ascii=False))",
            opts.mesh_op_name.as_deref().unwrap_or("bevel_safe").replace('\'', ""),
            py_opt_str(opts.object_name.as_deref()),
            py_opt_str(opts.target_name.as_deref()),
            opts.bevel_width.unwrap_or(0.02),
            opts.bevel_segments.unwrap_or(2).clamp(1, 6),
            opts.joint_axis.as_deref().unwrap_or("X").replace('\'', ""),
        ),
        "checkpoint" => format!(
            "{header}res = mod.scene_checkpoint(tag='{}')\nprint(json.dumps(res, ensure_ascii=False))",
            opts.checkpoint_tag.as_deref().unwrap_or("default").replace('\'', ""),
        ),
        "undo" => format!(
            "{header}res = mod.scene_undo(tag='{}')\nprint(json.dumps(res, ensure_ascii=False))",
            opts.checkpoint_tag.as_deref().unwrap_or("default").replace('\'', ""),
        ),
        "spawn_kit" => format!(
            "{header}res = mod.spawn_kit_part(part_kind='{}', name={}, scale={})\nprint(json.dumps(res, ensure_ascii=False))",
            opts.kit_part.as_deref().unwrap_or("wheel").replace('\'', ""),
            py_opt_str(opts.object_name.as_deref()),
            opts.scale.unwrap_or(1.0),
        ),
        other => {
            let mode = if other == "polish" { "polish" } else { "audit" };
            let tf = opts
                .target_faces
                .map(|n| n.clamp(200, 50_000).to_string())
                .unwrap_or_else(|| "None".into());
            format!(
                "{header}res = mod.run_pipeline(mode='{mode}', max_tris={max_tris}, export_path={export}, render_dir={render}, \
                 retopo_quads={retopo}, target_faces={tf}, separate_parts={sep}, material_preset={mat}, \
                 bake_pbr_dir={bake}, bake_res={bres}, rig_r15={rig}, import_mesh={imp})\n\
                 print(json.dumps(res, ensure_ascii=False))",
                max_tris = opts.max_tris.clamp(100, 100_000),
                export = py_opt_str(opts.export_path.as_deref()),
                render = py_opt_str(opts.render_dir.as_deref()),
                retopo = if opts.retopo_quads { "True" } else { "False" },
                sep = py_opt_str(opts.separate_parts.as_deref()),
                mat = py_opt_str(opts.material_preset.as_deref()),
                bake = py_opt_str(opts.bake_pbr_dir.as_deref()),
                bres = opts.bake_res.clamp(256, 4096),
                rig = if opts.rig_r15 { "True" } else { "False" },
                imp = py_opt_str(opts.import_mesh.as_deref()),
            )
        }
    }
}
