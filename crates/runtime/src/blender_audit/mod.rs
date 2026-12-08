//! Pipeline 3D para Blender (`bpy` CPU, 0 GPU) + Router Híbrido 3D orientado a Roblox y juegos.
//!
//! Incluye tarjetas de estilo (`.cockpit/art_style.json`), generación de prompts 4-vistas,
//! router orgánico vs. hard-surface, snippets MCP sin consumo extra de tokens, ejecución
//! headless multiplataforma (Windows/Linux/macOS) y descarga de texturas PBR CC0.

mod bpy_docs;
mod pbr;
mod planner;
mod runner;
mod snippet;
mod types;

#[cfg(test)]
mod tests;

pub use bpy_docs::{
    BpyDocEntry, BpyDocsResult, BpyLintIssue, BpyLintReport, format_bpy_lint_inline,
    lint_bpy_5x_script, lookup_bpy_5x_docs,
};

pub use planner::{
    build_four_view_turnaround_prompt, colab_3d_playbook, plan_3d_asset, plan_3d_asset_in,
    resolve_colab_notebook_path,
};
pub use runner::{ensure_blender_mcp_running, run_headless, run_pbr_fetch};
pub use snippet::{build_mcp_snippet, resolve_script_path};
pub use types::{
    ArtStyleCard, Asset3DPlan, BlenderAuditOptions, Route3DKind, load_art_style, save_art_style,
};
