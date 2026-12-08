//! Parseo y ordenamiento del árbol `DataModel` y lista de instancias de Roblox Studio.

use serde_json::Value;

use super::types::{RobloxTreeNode, StudioInstanceInfo};

/// Servicios de primer nivel en el orden canónico del Explorer de Roblox Studio.
const CANONICAL_SERVICES: &[&str] = &[
    "Workspace",
    "Players",
    "Lighting",
    "MaterialService",
    "ReplicatedFirst",
    "ReplicatedStorage",
    "ServerScriptService",
    "ServerStorage",
    "StarterGui",
    "StarterPack",
    "StarterPlayer",
    "Teams",
    "SoundService",
    "TextChatService",
    "VoiceChatService",
    "LocalizationService",
    "TestService",
];

pub(super) fn extract_json_slice(raw: &str, expect_array: bool) -> Option<&str> {
    let trimmed = raw.trim();
    let needle = if expect_array { '[' } else { '{' };
    if trimmed.starts_with(needle) {
        return Some(trimmed);
    }
    // `search_game_tree` suele anteponer notas de truncado antes del JSON.
    trimmed.find(needle).map(|ix| &trimmed[ix..])
}

/// Extrae el DataModel enfocado y la lista de DataModels disponibles del texto de estado.
pub fn parse_state_text(state_text: &str) -> (String, Vec<String>) {
    let mut mode = String::from("Edit");
    let mut available: Vec<String> = Vec::new();
    let mut focused: Option<String> = None;
    for line in state_text.lines() {
        let trimmed = line.trim().trim_start_matches('-').trim();
        let low = trimmed.to_ascii_lowercase();
        if low.starts_with("current studio mode:")
            && let Some((_, v)) = trimmed.split_once(':')
        {
            let m = v.trim();
            if !m.is_empty() {
                mode = m.to_string();
            }
        } else if low.starts_with("available datamodels:")
            && let Some((_, v)) = trimmed.split_once(':')
        {
            for tok in v.split([',', '|', '/']) {
                let dm = tok.trim();
                if matches!(dm, "Edit" | "Client" | "Server") && !available.iter().any(|x| x == dm) {
                    available.push(dm.to_string());
                }
            }
        } else if low.starts_with("focused datamodel")
            && let Some((_, v)) = trimmed.split_once(':')
        {
            let f = v.trim();
            if matches!(f, "Edit" | "Client" | "Server") {
                focused = Some(f.to_string());
            }
        }
    }
    if available.is_empty() {
        if mode.eq_ignore_ascii_case("Play") {
            available.push("Client".into());
            available.push("Server".into());
        } else {
            available.push("Edit".into());
        }
    }
    let chosen = focused
        .filter(|f| available.iter().any(|a| a == f))
        .unwrap_or_else(|| available[0].clone());
    (chosen, available)
}

/// Parsea el JSON de `list_roblox_studios` a una lista de `StudioInstanceInfo`.
pub fn parse_studios_payload(raw: &str) -> Result<Vec<StudioInstanceInfo>, String> {
    let slice = extract_json_slice(raw, false)
        .or_else(|| extract_json_slice(raw, true))
        .unwrap_or(raw.trim());
    let doc: Value = serde_json::from_str(slice)
        .map_err(|e| format!("JSON inválido en list_roblox_studios: {e}"))?;
    let arr = doc
        .get("studios")
        .and_then(Value::as_array)
        .or_else(|| doc.as_array())
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(id) = item
            .get("id")
            .or_else(|| item.get("studio_id"))
            .and_then(Value::as_str)
            .map(str::trim)
        else {
            continue;
        };
        if id.is_empty() {
            continue;
        }
        let name = item
            .get("name")
            .or_else(|| item.get("file"))
            .and_then(Value::as_str)
            .unwrap_or(id)
            .to_string();
        let mode = item
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or("Edit")
            .to_string();
        let state_txt = item.get("state").and_then(Value::as_str).unwrap_or("");
        let (focused, available) = if state_txt.is_empty() {
            if mode.eq_ignore_ascii_case("Play") {
                ("Client".to_string(), vec!["Client".into(), "Server".into()])
            } else {
                ("Edit".to_string(), vec!["Edit".into()])
            }
        } else {
            parse_state_text(state_txt)
        };
        out.push(StudioInstanceInfo {
            id: id.to_string(),
            name,
            mode,
            available_datamodels: available,
            focused_datamodel: focused,
        });
    }
    Ok(out)
}

/// Parsea la respuesta de `search_game_tree` en nodos `RobloxTreeNode`.
pub fn parse_tree_payload(raw: &str) -> Result<Vec<RobloxTreeNode>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "[]" {
        return Ok(Vec::new());
    }
    let Some(slice) = extract_json_slice(trimmed, true) else {
        if trimmed.to_ascii_lowercase().contains("no instances found")
            || trimmed.to_ascii_lowercase().contains("no matching")
        {
            return Ok(Vec::new());
        }
        return Err(format!(
            "Respuesta inesperada de search_game_tree: {}",
            trimmed.chars().take(160).collect::<String>()
        ));
    };
    let arr: Vec<Value> = serde_json::from_str(slice)
        .map_err(|e| format!("JSON inválido en search_game_tree: {e}"))?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let class_name = item
            .get("className")
            .and_then(Value::as_str)
            .unwrap_or("Instance")
            .to_string();
        let full_path = item
            .get("fullPath")
            .and_then(Value::as_str)
            .unwrap_or(&name)
            .to_string();
        if full_path.is_empty() {
            continue;
        }
        let parent_name = item
            .get("parentName")
            .and_then(Value::as_str)
            .map(str::to_string);
        let unexplored_child_count = item
            .get("unexploredChildCount")
            .and_then(Value::as_u64)
            .unwrap_or(0) as u32;
        let child_summary = item
            .get("childSummary")
            .and_then(Value::as_str)
            .map(str::to_string);
        out.push(RobloxTreeNode {
            name,
            class_name,
            full_path,
            parent_name,
            unexplored_child_count,
            child_summary,
        });
    }
    Ok(out)
}

fn canonical_service_rank(name: &str, class_name: &str) -> Option<usize> {
    CANONICAL_SERVICES
        .iter()
        .position(|s| s.eq_ignore_ascii_case(name) || s.eq_ignore_ascii_case(class_name))
}

/// Filtra y ordena los servicios raíz siguiendo el orden estándar de Roblox Studio.
pub fn sort_root_services(nodes: &mut Vec<RobloxTreeNode>, include_hidden_services: bool) {
    nodes.retain(|n| {
        if n.class_name == "DataModel" {
            return false;
        }
        include_hidden_services || canonical_service_rank(&n.name, &n.class_name).is_some()
    });
    nodes.sort_by(|a, b| {
        let ra = canonical_service_rank(&a.name, &a.class_name).unwrap_or(usize::MAX);
        let rb = canonical_service_rank(&b.name, &b.class_name).unwrap_or(usize::MAX);
        ra.cmp(&rb).then_with(|| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        })
    });
}

/// Filtra el nodo padre consultado y ordena hijos por categoría (carpetas, modelos, scripts, UI).
pub fn sort_children(nodes: &mut Vec<RobloxTreeNode>, queried_path: &str) {
    let q_clean = queried_path.strip_prefix("game.").unwrap_or(queried_path);
    nodes.retain(|n| {
        if n.class_name == "DataModel" {
            return false;
        }
        let n_clean = n.full_path.strip_prefix("game.").unwrap_or(&n.full_path);
        !n_clean.eq_ignore_ascii_case(q_clean)
    });
    let kind_rank = |cls: &str| match cls {
        "Folder" => 0u8,
        "Model" => 1,
        "ModuleScript" | "Script" | "LocalScript" => 2,
        "RemoteEvent" | "RemoteFunction" | "BindableEvent" | "BindableFunction" => 3,
        "ScreenGui" | "Frame" | "ScrollingFrame" => 4,
        _ => 5,
    };
    nodes.sort_by(|a, b| {
        kind_rank(&a.class_name)
            .cmp(&kind_rank(&b.class_name))
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
    });
}
