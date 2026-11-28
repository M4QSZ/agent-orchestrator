//! Operaciones públicas de consulta en vivo contra Roblox Studio vía MCP.

use serde_json::json;

use super::parse_inspect::parse_inspect_payload;
use super::parse_tree::{
    parse_state_text, parse_studios_payload, parse_tree_payload, sort_children, sort_root_services,
};
use super::session::{shutdown, with_session};
use super::types::{RobloxNodeInspect, RobloxTreeNode, StudioInstanceInfo};

/// Lista todas las instancias abiertas de Roblox Studio conectadas a StudioMCP.
pub fn list_studios() -> Result<Vec<StudioInstanceInfo>, String> {
    if !crate::bridges::is_roblox_studio_running() {
        shutdown();
        return Ok(Vec::new());
    }
    let text = with_session(|s| s.call_tool_text("list_roblox_studios", json!({})))?;
    parse_studios_payload(&text)
}

/// Consulta el modo actual de Studio (`Edit`/`Play`) y los DataModels disponibles (`Edit`/`Client`/`Server`).
pub fn get_studio_state(studio_id: &str) -> Result<(String, Vec<String>), String> {
    let text = with_session(|s| {
        s.call_tool_text("get_studio_state", json!({ "studio_id": studio_id }))
    })?;
    Ok(parse_state_text(&text))
}

/// Obtiene hijos directos (`max_depth: 1`) de la raíz (`path: None`) o de una ruta separada por puntos.
pub fn fetch_children(
    studio_id: &str,
    datamodel_type: &str,
    path: Option<&str>,
    include_hidden_services: bool,
) -> Result<Vec<RobloxTreeNode>, String> {
    let mut args = json!({
        "studio_id": studio_id,
        "datamodel_type": datamodel_type,
        "max_depth": 1,
        "head_limit": if path.is_none() { 250 } else { 200 },
    });
    if let Some(p) = path.filter(|s| !s.trim().is_empty()) {
        args["path"] = json!(p);
    }
    let text = with_session(|s| s.call_tool_text("search_game_tree", args))?;
    let mut nodes = parse_tree_payload(&text)?;
    if let Some(p) = path.filter(|s| !s.trim().is_empty()) {
        sort_children(&mut nodes, p);
    } else {
        sort_root_services(&mut nodes, include_hidden_services);
    }
    Ok(nodes)
}

/// Ejecuta una búsqueda por palabras clave del lado de Studio (`search_game_tree`).
pub fn search_nodes(
    studio_id: &str,
    datamodel_type: &str,
    keywords: &str,
    path: Option<&str>,
) -> Result<Vec<RobloxTreeNode>, String> {
    let clean = keywords.trim();
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    let mut args = json!({
        "studio_id": studio_id,
        "datamodel_type": datamodel_type,
        "keywords": clean,
        "max_depth": 8,
        "head_limit": 120,
    });
    if let Some(p) = path.filter(|s| !s.trim().is_empty()) {
        args["path"] = json!(p);
    }
    let text = with_session(|s| s.call_tool_text("search_game_tree", args))?;
    let mut nodes = parse_tree_payload(&text)?;
    nodes.retain(|n| n.class_name != "DataModel");
    nodes.sort_by(|a, b| {
        a.full_path
            .to_ascii_lowercase()
            .cmp(&b.full_path.to_ascii_lowercase())
    });
    Ok(nodes)
}

/// Inspecciona una instancia concreta para obtener propiedades, atributos y descendientes (`$0`).
pub fn inspect_node(studio_id: &str, path: &str) -> Result<RobloxNodeInspect, String> {
    let text = with_session(|s| {
        s.call_tool_text(
            "inspect_instance",
            json!({
                "studio_id": studio_id,
                "path": path,
            }),
        )
    })?;
    parse_inspect_payload(&text)
}
