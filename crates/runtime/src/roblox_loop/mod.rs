//! Suite cerrada de ingeniería para Roblox (0 tokens LLM, Windows + Linux + macOS):
//! 1. Auditor estático Luau de 13 reglas (fugas, seguridad RemoteEvent, DataStore y fronteras cliente/servidor).
//! 2. Detector de proyectos Rojo (`*.project.json`), toolchain y ejecutor headless `lune`.
//! 3. Generador determinista de niveles verificados por BFS + código Luau listo para Studio.
//! 4. Inyector automático de capacidades Roblox/3D (`roblox_project_context_hint`).

mod auditor;
mod deps_graph;
mod detect;
mod level_gen;
mod spatial;
mod toolchain;

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

pub use auditor::{audit_luau_project, audit_luau_source};
pub use deps_graph::{
    LuauDepsGraph, LuauFileDeps, build_luau_deps_graph, extract_luau_file_deps,
    format_luau_deps_graph,
};
pub use detect::{detect_rojo_projects, is_roblox_project, roblox_project_context_hint};
pub use level_gen::generate_solvable_level;
pub use spatial::{
    GuiPreviewReport, GuiRectNode, LayoutPart, LayoutRequest, LayoutResult, SceneGeometryReport,
    UiStyleTokens, analyze_scene_geometry, build_gui_snapshot_luau, build_scene_snapshot_luau,
    build_ui_style_extractor_luau, compute_layout, extract_ui_style_from_project,
    extract_ui_tokens_from_source, render_view_gui_png, render_view_scene_png,
    wrap_luau_change_history,
};
pub use toolchain::{
    RobloxToolchainReport, ensure_default_selene_config, inspect_roblox_toolchain,
    run_lune_headless,
};

/// Hallazgo individual reportado por el auditor estático de Luau.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LuauFinding {
    pub file: String,
    pub line: usize,
    pub severity: String,
    pub rule: String,
    pub detail: String,
}

/// Resultado consolidado de auditar todos los scripts Luau de un repositorio.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LuauAuditReport {
    pub scripts_scanned: usize,
    pub rojo_projects: Vec<String>,
    pub findings: Vec<LuauFinding>,
}

/// Nivel 2D verificado por BFS con mapa ASCII y script generador para Roblox Studio.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SolvableLevelReport {
    pub width: usize,
    pub height: usize,
    pub seed: u64,
    pub start: (usize, usize),
    pub goal: (usize, usize),
    pub shortest_path_steps: usize,
    pub ascii_map: String,
    pub roblox_luau: String,
}
