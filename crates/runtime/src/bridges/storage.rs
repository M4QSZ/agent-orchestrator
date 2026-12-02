//! Persistencia en disco de puentes integrados, personalizados y utilidades de importación JSON.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::skills::app_data_dir;

use super::servers::{build_all_servers, servers_to_claude_json};
use super::sync::{sync_antigravity_config_mcp, sync_opencode_config_mcp};
use super::sync_clients::{sync_claude_config_mcp, sync_codex_config_mcp};
use super::types::{BridgeState, CustomBridge, State};

fn state_path() -> PathBuf {
    app_data_dir().join("bridges.json")
}

fn custom_path() -> PathBuf {
    app_data_dir().join("custom-bridges.json")
}

fn mcp_path() -> PathBuf {
    app_data_dir().join("bridges-mcp.json")
}

/// Devuelve la ruta al archivo `bridges-mcp.json` si ya existe en disco.
pub fn mcp_config_path() -> Option<PathBuf> {
    let p = mcp_path();
    p.is_file().then_some(p)
}

/// Carga el estado persistido de los puentes integrados.
pub fn load_state() -> State {
    let mut out = State::new();
    let Ok(text) = std::fs::read_to_string(state_path()) else {
        return out;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return out;
    };
    if let Some(obj) = v.as_object() {
        for (id, entry) in obj {
            out.insert(
                id.clone(),
                BridgeState {
                    enabled: entry.get("enabled").and_then(|e| e.as_bool()).unwrap_or(false),
                    value: entry
                        .get("value")
                        .and_then(|e| e.as_str())
                        .unwrap_or("")
                        .to_string(),
                },
            );
        }
    }
    out
}

/// Carga la lista de puentes personalizados desde `custom-bridges.json`.
pub fn load_custom_bridges() -> Vec<CustomBridge> {
    let Ok(text) = std::fs::read_to_string(custom_path()) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<CustomBridge>>(&text).unwrap_or_default()
}

/// Guarda los puentes personalizados y regenera los archivos MCP sincronizados.
pub fn save_custom_bridges(list: &[CustomBridge]) -> Result<(), String> {
    let dir = app_data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
    std::fs::write(custom_path(), json).map_err(|e| e.to_string())?;
    regenerate_mcp_file(&load_state(), list, true)
}

/// Convierte un nombre libre en un identificador slug seguro para puentes MCP.
pub fn slugify_id(raw: &str) -> String {
    let mut s = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            s.push(ch.to_ascii_lowercase());
        } else if (ch == '-' || ch == '_' || ch == ' ') && !s.ends_with('-') {
            s.push('-');
        }
    }
    let trimmed = s.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "custom-bridge".to_string()
    } else {
        trimmed
    }
}

/// Inserta o actualiza un puente personalizado por su `id`.
pub fn upsert_custom_bridge(bridge: CustomBridge) -> Result<(), String> {
    let mut list = load_custom_bridges();
    if let Some(existing) = list.iter_mut().find(|b| b.id == bridge.id) {
        *existing = bridge;
    } else {
        list.push(bridge);
    }
    save_custom_bridges(&list)
}

/// Elimina un puente personalizado por `id`; devuelve `true` si existía.
pub fn remove_custom_bridge(id: &str) -> Result<bool, String> {
    let mut list = load_custom_bridges();
    let before = list.len();
    list.retain(|b| b.id != id);
    if list.len() == before {
        return Ok(false);
    }
    save_custom_bridges(&list)?;
    Ok(true)
}

/// Persiste los interruptores de puentes integrados y regenera `bridges-mcp.json`.
pub fn save_state(state: &State) -> Result<(), String> {
    save_state_with_pc(state, true)
}

/// Persiste los puentes integrados especificando si se habilita `--pc-control`.
pub fn save_state_with_pc(state: &State, allow_pc_control: bool) -> Result<(), String> {
    let dir = app_data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut obj = serde_json::Map::new();
    for (id, s) in state {
        obj.insert(
            id.clone(),
            serde_json::json!({ "enabled": s.enabled, "value": s.value }),
        );
    }
    std::fs::write(
        state_path(),
        serde_json::to_string_pretty(&serde_json::Value::Object(obj)).unwrap_or_default(),
    )
    .map_err(|e| e.to_string())?;

    let custom = load_custom_bridges();
    regenerate_mcp_file(state, &custom, allow_pc_control)
}

/// Regenera `bridges-mcp.json` y sincroniza `opencode.jsonc` y `mcp_config.json`.
pub fn regenerate_mcp_file(
    state: &State,
    custom: &[CustomBridge],
    allow_pc_control: bool,
) -> Result<(), String> {
    let servers = build_all_servers(state, custom, true, true, allow_pc_control);
    if servers.is_empty() {
        let _ = std::fs::remove_file(mcp_path());
    } else {
        let path = mcp_path();
        let next = servers_to_claude_json(&servers);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(next.as_str()) {
            std::fs::write(&path, next).map_err(|e| e.to_string())?;
        }
    }
    sync_opencode_config_mcp(&servers);
    sync_antigravity_config_mcp(state, &servers);
    sync_codex_config_mcp(&servers);
    sync_claude_config_mcp(&servers);
    Ok(())
}

/// Parsea un fragmento JSON estándar `{"mcpServers": { ... }}` en entradas `CustomBridge`.
pub fn parse_mcp_servers_json(raw: &str) -> Result<Vec<CustomBridge>, String> {
    let val: serde_json::Value =
        serde_json::from_str(raw.trim()).map_err(|e| format!("JSON inválido: {e}"))?;
    let obj = val
        .get("mcpServers")
        .or_else(|| val.get("mcp_servers"))
        .or_else(|| val.get("servers"))
        .and_then(|v| v.as_object())
        .or_else(|| val.as_object())
        .ok_or_else(|| "Se esperaba un objeto JSON con `mcpServers`.".to_string())?;

    let mut out = Vec::new();
    for (name, cfg) in obj {
        let Some(map) = cfg.as_object() else { continue };
        let url = map.get("url").or_else(|| map.get("serverUrl")).and_then(|v| v.as_str());
        let cmd = map.get("command").and_then(|v| v.as_str());
        let (kind, command_or_url) = if let Some(u) = url.filter(|s| !s.trim().is_empty()) {
            ("http".to_string(), u.trim().to_string())
        } else if let Some(c) = cmd.filter(|s| !s.trim().is_empty()) {
            ("stdio".to_string(), c.trim().to_string())
        } else {
            continue;
        };
        let args: Vec<String> = map
            .get("args")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let mut env = BTreeMap::new();
        if let Some(env_obj) = map.get("env").and_then(|v| v.as_object()) {
            for (k, v) in env_obj {
                if let Some(s) = v.as_str() {
                    env.insert(k.clone(), s.to_string());
                }
            }
        }
        let id: String = name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
            .collect::<String>()
            .trim_matches('-')
            .to_string();
        if id.is_empty() {
            continue;
        }
        out.push(CustomBridge {
            id,
            name: name.clone(),
            description: format!("Importado desde JSON ({kind})"),
            kind,
            command_or_url,
            args,
            env,
            enabled: true,
        });
    }
    if out.is_empty() {
        return Err("No se encontró ningún servidor MCP con `command` o `url` en el JSON.".into());
    }
    Ok(out)
}

/// Importa todos los servidores MCP de un fragmento JSON pegado en `custom-bridges.json`.
pub fn import_mcp_servers_json(raw: &str) -> Result<Vec<String>, String> {
    let parsed = parse_mcp_servers_json(raw)?;
    let mut existing = load_custom_bridges();
    let mut names = Vec::new();
    for bridge in parsed {
        names.push(bridge.name.clone());
        if let Some(slot) = existing.iter_mut().find(|b| b.id == bridge.id) {
            *slot = bridge;
        } else {
            existing.push(bridge);
        }
    }
    save_custom_bridges(&existing)?;
    Ok(names)
}
