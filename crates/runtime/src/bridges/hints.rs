//! Minificación de descripciones MCP y reglas contextuales para ahorrar tokens en cada turno.

use super::tools::{
    CHROME_WORK_CDP_PORT, is_blender_mcp_live, is_chrome_work_cdp_live, is_roblox_studio_running,
};
use super::types::State;

/// Minifica descripciones verbosas de herramientas MCP de terceros conservando su semántica.
pub fn minify_mcp_description(raw: &str, max_chars: usize) -> String {
    let mut cleaned = raw
        .replace("This tool allows you to ", "")
        .replace("Use this tool to ", "")
        .replace("A tool that ", "")
        .replace("Please note that ", "Note: ")
        .replace("Note that ", "");
    cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let cap = max_chars.max(40);
    if cleaned.chars().count() <= cap {
        return cleaned;
    }
    let truncated: String = cleaned.chars().take(cap.saturating_sub(1)).collect();
    format!("{}…", truncated.trim_end())
}

/// Instrucción concisa de enrutamiento para que los agentes prioricen herramientas quirúrgicas
/// de Cockpit (`fs_fast_context`, `fs_read_range`, `fs_patch`, Roblox, Blender, Godot, Navegador, Ofimática, Video y PC).
pub fn token_saving_bridge_hint(state: &State, pc_control: bool) -> Option<String> {
    let rbx = state.get("roblox-studio").is_some_and(|s| s.enabled);
    let bld = state.get("blender").is_some_and(|s| s.enabled);
    let uni = state.get("unity-mcp").is_some_and(|s| s.enabled);
    let gdt = state.get("godot-mcp").is_some_and(|s| s.enabled);
    let browser = state.get("chrome-devtools").is_some_and(|s| s.enabled)
        || state.get("playwright").is_some_and(|s| s.enabled);
    let office_active: Vec<&str> = [
        ("google-workspace", "Google Workspace"),
        ("google-cli", "Google CLI"),
        ("gmail-autoauth", "Gmail"),
        ("canva", "Canva"),
        ("excel", "Excel"),
        ("word", "Word"),
        ("powerpoint", "PowerPoint"),
        ("pdf-mcp", "PDF"),
        ("markitdown", "MarkItDown"),
        ("libreoffice", "LibreOffice"),
        ("ms365", "Microsoft 365"),
        ("notion", "Notion"),
        ("figma", "Figma"),
    ]
    .into_iter()
    .filter(|(id, _)| state.get(*id).is_some_and(|s| s.enabled))
    .map(|(_, label)| label)
    .collect();

    if !rbx && !bld && !uni && !gdt && !browser && office_active.is_empty() && !pc_control {
        return None;
    }
    let mut parts = vec![
        "Code (PREFER OVER repeated raw `read_file`/`run_command` to save 60-85% tokens): `fs_fast_context` (parallel search), `fs_read_range(compact:true)` (auto-dedup), `fs_patch(verify:true)`, `cockpit_rts` (impacted tests), `cockpit_batch` (filtered), `cockpit_docs_lookup`, `cockpit_lsp`, `cockpit_debug_probes`, `cockpit_diff_radar`, `cockpit_cartridge`, `cockpit_delegate_agent(auto)`".to_string(),
    ];
    if browser {
        let tag = if !cfg!(test) && is_chrome_work_cdp_live() {
            format!("Chrome Trabajo LIVE 127.0.0.1:{CHROME_WORK_CDP_PORT}, 0-popup")
        } else {
            "perfil persistente browser-work-profile, 0-popup (NO --autoConnect)".to_string()
        };
        parts.push(format!("Browser[{tag}]: usa `chrome-devtools`/`playwright` para Gmail/Drive/portales/web; `cockpit_web_read` ($0) para lectura estática"));
    }
    if !office_active.is_empty() {
        parts.push(format!("Ofimática/Diseño activos: {}", office_active.join(", ")));
    }
    if rbx {
        let studio_tag = if !cfg!(test) && is_roblox_studio_running() {
            "LIVE"
        } else {
            "OFFLINE (open .rbxlx in Roblox Studio to unlock StudioMCP tools)"
        };
        parts.push(format!(
            "Roblox[Studio:{studio_tag}]: MCP `roblox-studio` + `cockpit_roblox_audit` (`deps_graph`/`ui_audit`/`perf_check`/`audit`/`toolchain`/`lune`/`rojo`/`level_gen`/`vfx_flipbook`/`sfx_variants`/`pack_sprites`) + Explorer Watchlist (`Play` `Client`/`Server` live `$0`)"
        ));
    }
    if bld {
        let bld_tag = if !cfg!(test) && is_blender_mcp_live() {
            "LIVE :9876"
        } else {
            "OFFLINE :9876 -> call `cockpit_blender_audit(mode:'ensure_mcp')` FIRST to auto-launch & connect"
        };
        parts.push(format!(
            "Blender[{bld_tag}]: MCP `blender` + `cockpit_blender_audit` (`ensure_mcp`/`pbr_fetch` Poly Haven CC0 cache/`art_style`/`plan_3d`/`colab_3d`/`checkpoint`/`undo`/`spawn_kit`/`mesh_op`/`place_relative`/`scene_measure`/`quad_view`/`topology_xray`/`audit`/`polish`/`cage_atlas`/`layout_fix`/`lods`/`setup_ik`/`retarget_r15`/`contact_sheet`/`articulate`; 3D rule `scripts/blender/3D_PLAYBOOK.md`: organic/pets/statues -> `cloud_image_to_3d.py --min-tier A` [+ separate `Neon` overlays if glowing, never cut AI mesh]; hard-surface/buildings/vehicles/moving/Neon-first -> scratch Blender `spawn_kit`/`mesh_op` + `pbr_fetch` or Roblox Parts)"
        ));
    }
    if uni {
        parts.push("Unity: MCP `unity-mcp` + `cockpit_unity_audit` (`audit`/`toolchain`/`test`)".into());
    }
    if gdt {
        parts.push("Godot: MCP `godot-mcp` (`uvx godot-editor-mcp`) para escenas `.tscn`, nodos y GDScript en vivo".into());
    }
    parts.push("Math/Music: `cockpit_evolve` (`novelty_radar` OEIS+arXiv+Loogle+LeanSearch, `lean_verify` axioms+sorry-tree, `math_solve` Z3+CaDiCaL+OR-Tools+FLINT+CVXPY+PySR, `sat_solve`+DRAT, `music_render`, `midi_humanize`, `music_analyze` ITU-LUFS+TruePeak+Stereo+60-Chords, `music_master` Pedalboard/VST3/Matchering, `stem_separate` Stereo/Demucs, `audio_to_midi` BasicPitch/pYIN, `audio_preview`, `visual_feedback` 2x2 PNG, `faust_dsp` DawDreamer/Faust, `music_score` LilyPond, `map_elites`/`best`, `playbook`)".into());
    parts.push("Video: `cockpit_video_keyframes` + `cockpit_video_edit`".into());
    let tail = if pc_control {
        "; PC: `pc_ui_tree` -> `pc_act` first, then `pc_screenshot(low, diff_prev:true)` (no `@oai/sky`)."
    } else {
        "."
    };
    Some(format!("[Token-Save: {}{tail}]", parts.join("; ")))
}

/// Reglas contextuales ultra-cortas inyectadas cuando `roblox-studio`, `blender` o el navegador de trabajo están activos.
pub fn active_bridge_guardrail_hint(
    roblox_active: bool,
    blender_active: bool,
    browser_active: bool,
    max_parallel_heavy_3d: usize,
) -> Option<String> {
    let mut lines = Vec::new();
    if roblox_active {
        lines.push(
            "- Roblox Studio: NO recarga cambios externos en disco del `.rbxlx` abierto (aplica vía `execute_luau` + `save_place`); ANTES de `execute_luau`/`save_place`/`multi_edit` confirma `get_studio_state` en modo `Edit` (en `Play` el DataModel `Edit` NO existe: llama `start_stop_play(Stop)` primero o pasa `datamodel_type:\"Client\"|\"Server\"` solo para auditar en vivo; si `studio_id` desconecta, refresca con `list_roblox_studios`). Playtest (`/verify-play`): `Edit` -> `start_stop_play(Play)` -> `get_console_output` + `perf_check` + `ui_audit` + `screen_capture(capture_id, studio_id)` -> `start_stop_play(Stop)` -> corrige en `Edit`.".to_string(),
        );
        lines.push(
            "- Importación GLB Roblox: máx `<=175` MeshParts, `<=10k` tris/mesh, `<20 MB`, `<=2048` studs; usa `cockpit_roblox_audit(action:'deps_graph')` ($0) antes de leer varios scripts y `action:'ui_audit'` ($0) antes de capturas UI (bridge exclusivo: máx 1 subagente activo).".to_string(),
        );
    }
    if blender_active {
        lines.push(format!(
            "- Blender: respeta `host_limits.max_parallel_heavy_3d={}` para renders EEVEE/Cycles (bridge exclusivo: máx 1 subagente activo).",
            max_parallel_heavy_3d.max(1)
        ));
    }
    if browser_active {
        lines.push(format!(
            "- Navegador Trabajo (sin popups, apto 4G): usa el perfil persistente dedicado de Cockpit (`browser-work-profile` / CDP `127.0.0.1:{CHROME_WORK_CDP_PORT}`, sin `--autoConnect`). Si falta sesión en Gmail/Drive/Canva/portales, indica abrir `Abrir Chrome` en Puentes MCP una sola vez para guardar cookies."
        ));
    }
    if lines.is_empty() {
        None
    } else {
        Some(format!("[Reglas Bridge]\n{}", lines.join("\n")))
    }
}
