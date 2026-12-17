//! Detección de proyectos Roblox/Rojo y generación del contexto automático de herramientas.

use std::path::{Path, PathBuf};

fn is_ignored_luau_scan_dir(low: &str) -> bool {
    matches!(
        low,
        ".git"
            | "node_modules"
            | "packages"
            | "devpackages"
            | "target"
            | ".cockpit"
            | "artifacts"
            | "artifact"
            | "backups"
            | "backup"
            | "respaldos"
            | "respaldo"
            | "archive"
            | "archives"
            | "dist"
            | "build"
            | "out"
            | "tmp"
            | "temp"
            | ".venv"
            | "venv"
            | "__pycache__"
            | "canva_packs"
    ) || low.starts_with("respaldo")
        || low.starts_with("backup")
        || low.starts_with("_backup")
}

/// Comprobación rápida y acotada para detectar si existe al menos un archivo `.luau`/`.lua`
/// sin recorrer árboles masivos en proyectos no-Roblox.
fn has_any_luau_file(dir: &Path, depth: usize, visited: &mut usize) -> bool {
    const MAX_DEPTH: usize = 4;
    const MAX_ENTRIES: usize = 400;
    if depth > MAX_DEPTH || *visited >= MAX_ENTRIES {
        return false;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut subdirs = Vec::new();
    for entry in rd.flatten() {
        if *visited >= MAX_ENTRIES {
            break;
        }
        *visited += 1;
        let name = entry.file_name().to_string_lossy().into_owned();
        let low = name.to_ascii_lowercase();
        if is_ignored_luau_scan_dir(&low) {
            continue;
        }
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_file() {
            if low.ends_with(".luau") || low.ends_with(".lua") {
                return true;
            }
        } else if ft.is_dir() && depth < MAX_DEPTH {
            subdirs.push(entry.path());
        }
    }
    for sub in subdirs {
        if *visited >= MAX_ENTRIES {
            break;
        }
        if has_any_luau_file(&sub, depth + 1, visited) {
            return true;
        }
    }
    false
}

/// Recorre recursivamente el proyecto recopilando archivos `.luau` y `.lua`.
pub(super) fn collect_luau_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 8 || out.len() >= 2_500 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        if out.len() >= 2_500 {
            break;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let low = name.to_ascii_lowercase();
        if is_ignored_luau_scan_dir(&low) {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            collect_luau_files(&path, depth + 1, out);
        } else if path.is_file() {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(ext.as_str(), "luau" | "lua") {
                out.push(path);
            }
        }
    }
}

/// Detecta manifiestos de Rojo (`default.project.json`, `*.project.json`) en `root`.
pub fn detect_rojo_projects(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    if let Ok(rd) = std::fs::read_dir(root) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".project.json") && entry.path().is_file() {
                found.push(name);
            }
        }
    }
    found.sort();
    found
}

/// Indica si `working_dir` es un proyecto Roblox/Luau (Rojo, `.rbxl`/`.rbxlx` o scripts `.luau`).
pub fn is_roblox_project(working_dir: &Path) -> bool {
    if !working_dir.is_dir() {
        return false;
    }
    if !detect_rojo_projects(working_dir).is_empty() {
        return true;
    }
    if let Ok(rd) = std::fs::read_dir(working_dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.ends_with(".rbxl")
                || name.ends_with(".rbxlx")
                || name.ends_with(".luau")
                || name == "wally.toml"
                || name == "aftman.toml"
                || name == "rokit.toml"
            {
                return true;
            }
        }
    }
    let mut visited = 0usize;
    has_any_luau_file(working_dir, 0, &mut visited)
}

/// Genera una pista compacta de capacidades cuando una IA trabaja en un proyecto Roblox.
pub fn roblox_project_context_hint(working_dir: &Path) -> Option<String> {
    if !is_roblox_project(working_dir) {
        return None;
    }
    let rojo = detect_rojo_projects(working_dir);
    let rojo_tag = if rojo.is_empty() {
        "Luau repo".to_string()
    } else {
        format!("Rojo({})", rojo.join(","))
    };
    let style_note = crate::blender_audit::load_art_style(working_dir)
        .map(|c| {
            format!(
                " | StyleCard({}: {}, palette=[{}], max_tris<={})",
                c.project_name,
                c.visual_style,
                c.palette.join(","),
                c.max_tris_per_part
            )
        })
        .unwrap_or_default();
    Some(format!(
        "[Roblox-Tech-Ready ({rojo_tag}{style_note}): You have full Roblox & 3D CAD-grade tooling at $0 — USE THEM: \
         (1) `fs_fast_context` + `cockpit_lsp` (`luau-lsp`) for parallel search & exact Luau types; \
         (2) `roblox-studio` MCP + live Cockpit Roblox Explorer ($0 drawer): when the user clicks/drags exact refs like `game.<path> [<Class>]`, `[Studio Ref: ...]`, or `[Studio Watchlist ($0): ...]` into the prompt, treat those paths/values as live-verified in Studio and jump straight to `inspect_instance`/`script_read`/`execute_luau` without redundant `search_game_tree` discovery calls (users can direct-edit Attributes/Tags/props in `Edit`, pin & live-tune Attributes/`ValueBase` in `Play` `Client`/`Server` via Watchlist, and run 1-click UI Audit at $0); \
         (3) `cockpit_roblox_audit` (`deps_graph` Luau `require`+Remotes+orphan-remote architecture map at $0 — call FIRST before reading 15 scripts; `import_verify` $0 post-import Blender `.glb`/Creator Store QA in live Studio [bounds vs R15, MeshPart<=175, SurfaceAppearance PBR, Anchored, grounding, backdoors + optional `auto_fix:true`]; `ugc_audit` $0 Marketplace Accessory/Layered Clothing/R15 Avatar validation; `ui_audit` $0 live `ScreenGui` layout/overlap/offscreen/`TextFits`/mobile tap-target & `UIAspectRatioConstraint` audit — run BEFORE spending vision tokens on UI screenshots; `perf_check` $0 Playtest Perf/Memory delta via `Stats:GetTotalMemoryUsageMb()`, `LuaHeap`, `Stats.InstanceCount`, `Heartbeat` p95/max spikes & `pcall` `require(\"@rbx/LibMP\")`; `audit` 14-rule leaks/RemoteEvent security+rate-limit+NaN/ProfileStore/Heartbeat netcode; `toolchain` Rokit+Rojo+Selene+StyLua+Blink+ProfileStore+AnalyticsService; `lune` headless tests; `level_gen` BFS-solvable obby/dungeon; `vfx_flipbook` alpha ParticleEmitter PNG; `sfx_variants`; `pack_sprites`); \
         (3b) Playtest-Driven Verification (`/verify-play [objetivo]`): before reporting runtime success, confirm Studio is in `Edit` -> apply edits -> `start_stop_play(is_start:true, studio_id)` -> read `get_console_output` (0 errors) + run `perf_check` ($0 `Stats`/`LuaHeap`/`@rbx/LibMP`) + `ui_audit` ($0 if UI changed) + `screen_capture(capture_id, studio_id)` (and for movement/physics/doors/camera/animations: `character_navigation`/`user_keyboard_input` + `video_capture` -> `cockpit_video_keyframes`) -> ALWAYS finish with `start_stop_play(is_start:false, studio_id)` -> fix any console/perf/UI/visual error in `Edit` and repeat; \
         (3c) Official Studio MCP Creation & Assets: use `roblox-studio` directly for `generate_mesh`, `generate_material`, `generate_procedural_model`, `generate_texture`, `segment_mesh`, `auto_setup_avatar` (full R15 rig/skin/cages/FACS), and `search_asset`/`insert_asset` (always follow with `import_verify`); \
         (4) `cockpit_blender_audit` (`art_style` Style Card, `plan_3d` 4-view + hybrid router, `colab_3d` 0-click $0 GPU `scripts/blender/cloud_image_to_3d.py` ranked S->D cascade [S:Hunyuan3D-2.1/TRELLIS.2 > A:TRELLIS/Hunyuan3D-2 > B:TripoSG/SF3D > C:InstantMesh > D:TripoSR-CPU last-resort; use `--min-tier A` hero, `B` normal, `D` bg] + Colab 200u fallback + 1-shot `import_mesh` polish, `checkpoint`/`undo`, `spawn_kit` wheel/car_chassis/ramp/pillar/arch/crate/tree, `mesh_op` boolean/bevel/mirror, `place_relative`, `scene_measure`, `quad_view` 2x2 wireframe, `topology_xray`, `polish` Quadriflow/UV equalize/PBR/R15, `cage_atlas` OpenGL Y+ 1-SurfaceAppearance, `layout_fix`, `lods`, `setup_ik`, `retarget_r15`, `contact_sheet` 2x3, `articulate` Hinge/Prismatic Luau); \
         (5) `cockpit_debug_probes` (`-- __COCKPIT_PROBE__` inject/clean) & `cockpit_diff_radar`; \
         (6) STACK PLAYBOOK (when to use each): \
         DataStores -> `ProfileStore` (session-locking, 0 dupes/data loss); \
         Security -> 100% server-authoritative (`typeof` + NaN `n~=n` + range + `os.clock()` rate-limit on every RemoteEvent); \
         Toolchain/CI -> `Rokit` + `Pesde` + `Rojo` + `Selene` + `StyLua` + `Lune` (`cockpit_roblox_audit(action:'toolchain', run_checks:true)` before Studio); \
         Avatars/3D -> Studio `Avatar Auto-Setup` for R15 auto-rig/skin/caging/FACS, or `cockpit_blender_audit(mode:'retarget_r15')` for FBX/BVH (AccuRIG/Mixamo/Cascadeur); \
         3D-Routing (NO desperdiciar tokens; detalle en `scripts/blender/3D_PLAYBOOK.md`) -> Orgánico/mascota/criatura/estatua/personaje/prop esculpido: `cloud_image_to_3d.py --min-tier A` (Hunyuan3D-2.1/TRELLIS.2 base + polish `<=10k`, si lleva Neon superponer piezas `Enum.Material.Neon` separadas encima, NUNCA cortar la malla AI) | Hard-surface/arquitectura/vehículos/armas mecánicas/piezas móviles/carteles o tiras Neon: DESDE 0 en Blender (`spawn_kit`/`mesh_op` quads; calles/rotondas/urbanismo con CAD 2D `shapely` + plano cenital PNG `matplotlib` + validación `trimesh` + cámara peatón `Y=9 st` en Blender MCP `:9876`) o Parts nativos de Roblox con `Enum.Material.Neon` (NO usar Image-to-3D); \
         Netcode -> `Blink`/`Zap` ONLY for high-frequency per-frame sync (karts/vehicles/projectiles, NOT slow UI/shop events); \
         Perf/Live-Ops -> `StreamingEnabled` + MicroProfiler for large Blender maps, `AnalyticsService` for funnels/economy/retention; \
         Scale-only -> `Parallel Luau (Actors)` / `Jecs` / `Vide` ONLY for heavy CPU or 100+ entities (do NOT rewrite working Luau systems unnecessarily).]"
    ))
}
