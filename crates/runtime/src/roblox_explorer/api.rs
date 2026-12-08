//! Operaciones públicas de consulta en vivo contra Roblox Studio vía MCP.

use serde_json::json;

use super::parse_inspect::parse_inspect_payload;
use super::parse_tree::{
    parse_state_text, parse_studios_payload, parse_tree_payload, sort_children, sort_root_services,
};
use super::session::{shutdown, with_session};
use super::types::{RobloxNodeInspect, RobloxTreeNode, StudioInstanceInfo};

/// Lista todas las instancias abiertas de Roblox Studio conectadas a StudioMCP.
/// Cuando `StudioMCP --stdio` acaba de arrancar en un proceso MCP nuevo, Studio tarda ~300–1200 ms
/// en registrar su `studio_id`, así que reintenta brevemente si el proceso de Studio sí está corriendo.
pub fn list_studios() -> Result<Vec<StudioInstanceInfo>, String> {
    if !crate::bridges::is_roblox_studio_running() {
        shutdown();
        return Ok(Vec::new());
    }
    let backoffs_ms = [0u64, 350, 650, 1000];
    let mut last_err: Option<String> = None;
    for delay in backoffs_ms {
        if delay > 0 {
            std::thread::sleep(std::time::Duration::from_millis(delay));
        }
        match with_session(|s| s.call_tool_text("list_roblox_studios", json!({})))
            .and_then(|text| parse_studios_payload(&text))
        {
            Ok(studios) if !studios.is_empty() => return Ok(studios),
            Ok(_) => {}
            Err(e) => last_err = Some(e),
        }
    }
    if let Some(err) = last_err {
        return Err(err);
    }
    Ok(Vec::new())
}

/// Consulta el modo actual de Studio (`Edit`/`Play`) y los DataModels disponibles (`Edit`/`Client`/`Server`).
pub fn get_studio_state(studio_id: &str) -> Result<(String, Vec<String>), String> {
    let text = with_session(|s| {
        s.call_tool_text("get_studio_state", json!({ "studio_id": studio_id }))
    })?;
    Ok(parse_state_text(&text))
}

/// Garantiza que Roblox Studio esté en modo `Edit` (`$0`): si estaba colgado en `Play`
/// (`Client`/`Server`), detiene la sesión (`start_stop_play(is_start:false)`) y re-verifica.
pub fn ensure_edit_mode(studio_id: Option<&str>) -> Result<String, String> {
    let resolved_id = match studio_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(id) => id.to_string(),
        None => {
            let studios = list_studios()?;
            studios
                .into_iter()
                .next()
                .map(|s| s.id)
                .ok_or_else(|| "No live Roblox Studio instance found (open a .rbxlx place in Studio).".to_string())?
        }
    };
    let (mode, available) = get_studio_state(&resolved_id)?;
    if mode.eq_ignore_ascii_case("Edit") || available.iter().any(|d| d.eq_ignore_ascii_case("Edit")) {
        return Ok(format!(
            "Studio `{resolved_id}` already in Edit mode (available: {}).",
            available.join(", ")
        ));
    }
    let _ = with_session(|s| {
        s.call_tool_text(
            "start_stop_play",
            json!({
                "studio_id": resolved_id,
                "is_start": false,
            }),
        )
    })?;
    let (next_mode, next_avail) = get_studio_state(&resolved_id)?;
    Ok(format!(
        "Stopped Play mode on Studio `{resolved_id}` -> now `{next_mode}` (available: {}).",
        next_avail.join(", ")
    ))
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
