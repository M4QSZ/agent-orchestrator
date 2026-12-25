//! Persistencia en disco de puentes integrados, personalizados y utilidades de importación JSON.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::skills::app_data_dir;

use super::servers::{build_all_servers, previous_servers, servers_to_claude_json};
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

fn ai_activated_bridges_path() -> PathBuf {
    app_data_dir().join("ai-activated-bridges.json")
}

/// Records an MCP bridge enabled/added by the AI (`cockpit_toggle_bridge` / `cockpit_add_connection`)
/// so the very next turn on that thread automatically merges it into `cli_epoch_bridges` even when
/// the session started in `lean_mcp` mode.
pub fn record_ai_activated_bridge(thread_id: &str, bridge_id: &str) {
    let norm = super::servers::normalize_bridge_id(bridge_id);
    if norm.is_empty() || norm == "cockpit" {
        return;
    }
    let key = if thread_id.trim().is_empty() {
        "*".to_string()
    } else {
        thread_id.trim().to_string()
    };
    let path = ai_activated_bridges_path();
    let mut map: BTreeMap<String, Vec<String>> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let list = map.entry(key).or_default();
    if !list.iter().any(|b| b.eq_ignore_ascii_case(&norm)) {
        list.push(norm);
    }
    while map.len() > 32 {
        if let Some(first_k) = map.keys().next().cloned() {
            map.remove(&first_k);
        } else {
            break;
        }
    }
    if let Ok(bytes) = serde_json::to_vec(&map) {
        let _ = crate::workspace_state::atomic_write_bytes(&path, &bytes);
    }
}

/// Returns and clears any MCP bridges recently activated by the AI for `thread_id` (plus global `"*"`).
pub fn take_ai_activated_bridges(thread_id: &str) -> Vec<String> {
    let path = ai_activated_bridges_path();
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let Ok(mut map) = serde_json::from_str::<BTreeMap<String, Vec<String>>>(&raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(list) = map.remove(thread_id.trim()) {
        out.extend(list);
    }
    if let Some(global) = map.remove("*") {
        for id in global {
            if !out.iter().any(|b| b.eq_ignore_ascii_case(&id)) {
                out.push(id);
            }
        }
    }
    if !out.is_empty() {
        if map.is_empty() {
            let _ = std::fs::remove_file(&path);
        } else if let Ok(bytes) = serde_json::to_vec(&map) {
            let _ = crate::workspace_state::atomic_write_bytes(&path, &bytes);
        }
    }
    out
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

/// Un guardado sin permiso explícito no debe ampliar el acceso del último MCP.
/// load_snapshot() tiene un valor de respaldo permisivo si falta la configuración.
fn persisted_pc_control(dir: &Path) -> bool {
    if !crate::app_settings::load_snapshot_in(dir).is_some_and(|s| s.pc_control) {
        return false;
    }
    match std::fs::read(dir.join("bridges-mcp.json")) {
        Ok(bytes) => serde_json::from_slice::<serde_json::Value>(&bytes)
            .ok()
            .and_then(|v| {
                let args = v.pointer("/mcpServers/cockpit/args")?.as_array()?;
                Some(args.iter().any(|a| a == "--pc-control"))
            })
            .unwrap_or(false),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

/// Guarda los puentes personalizados y regenera los archivos MCP sincronizados.
pub fn save_custom_bridges(list: &[CustomBridge]) -> Result<(), String> {
    let dir = app_data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
    std::fs::write(custom_path(), json).map_err(|e| e.to_string())?;
    regenerate_mcp_file(&load_state(), list, persisted_pc_control(&dir))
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
    save_state_with_pc(state, persisted_pc_control(&app_data_dir()))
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

fn hash_mcp_regen_signature(next_json: &str, state: &State, allow_pc_control: bool) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut feed = |bytes: &[u8]| {
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x100000001b3);
        }
    };
    feed(next_json.as_bytes());
    feed(&[u8::from(allow_pc_control)]);
    for (id, s) in state {
        feed(id.as_bytes());
        feed(&[u8::from(s.enabled)]);
        feed(s.value.as_bytes());
    }
    h
}

fn hash_mcp_pre_signature(state: &State, custom: &[CustomBridge], allow_pc_control: bool) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x100000001b3);
        }
    };
    mix(&mut h, &[u8::from(allow_pc_control)]);
    for (id, st) in state {
        mix(&mut h, id.as_bytes());
        mix(&mut h, &[u8::from(st.enabled)]);
        mix(&mut h, st.value.as_bytes());
    }
    for c in custom {
        mix(&mut h, c.id.as_bytes());
        mix(&mut h, &[u8::from(c.enabled)]);
        mix(&mut h, c.command_or_url.as_bytes());
        for a in &c.args {
            mix(&mut h, a.as_bytes());
        }
    }
    h
}

/// Regenera `bridges-mcp.json` y sincroniza `opencode.jsonc` y `mcp_config.json`.
pub fn regenerate_mcp_file(
    state: &State,
    custom: &[CustomBridge],
    allow_pc_control: bool,
) -> Result<(), String> {
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    static LAST_PRE_REGEN: OnceLock<Mutex<Option<(u64, Instant)>>> = OnceLock::new();
    static LAST_REGEN: OnceLock<Mutex<Option<(u64, Instant)>>> = OnceLock::new();
    static LAST_SKILLS_SYNC: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();

    let path = mcp_path();
    let pre_sig = hash_mcp_pre_signature(state, custom, allow_pc_control);
    if !cfg!(test)
        && path.is_file()
        && let Ok(guard) = LAST_PRE_REGEN.get_or_init(|| Mutex::new(None)).lock()
        && let Some((prev_sig, at)) = *guard
        && prev_sig == pre_sig
        && at.elapsed() < Duration::from_secs(60)
    {
        return Ok(());
    }

    let servers = build_all_servers(state, custom, true, true, allow_pc_control);
    let next = if servers.is_empty() {
        String::new()
    } else {
        servers_to_claude_json(&servers)
    };
    let sig = hash_mcp_regen_signature(&next, state, allow_pc_control);
    let file_matches_empty = if servers.is_empty() {
        !path.exists()
    } else {
        path.is_file()
    };
    if !cfg!(test)
        && file_matches_empty
        && let Ok(guard) = LAST_REGEN.get_or_init(|| Mutex::new(None)).lock()
        && let Some((prev_sig, at)) = *guard
        && prev_sig == sig
        && at.elapsed() < Duration::from_secs(60)
    {
        if let Ok(mut pre_g) = LAST_PRE_REGEN.get_or_init(|| Mutex::new(None)).lock() {
            *pre_g = Some((pre_sig, Instant::now()));
        }
        return Ok(());
    }

    let existing = std::fs::read_to_string(&path).ok();
    let previous = existing.as_deref().map(previous_servers).unwrap_or_default();
    if servers.is_empty() {
        let _ = std::fs::remove_file(&path);
    } else if existing.as_deref() != Some(next.as_str()) {
        std::fs::write(&path, &next).map_err(|e| e.to_string())?;
    }
    sync_opencode_config_mcp(&servers, &previous);
    sync_antigravity_config_mcp(state, &servers);
    sync_codex_config_mcp(&servers, &previous);
    sync_claude_config_mcp(&servers);
    let should_sync_skills = cfg!(test)
        || LAST_SKILLS_SYNC
            .get_or_init(|| Mutex::new(None))
            .lock()
            .ok()
            .is_none_or(|g| g.is_none_or(|at| at.elapsed() >= Duration::from_secs(60)));
    if should_sync_skills {
        let _ = crate::skills::sync_user_skills_across_engines();
        if let Ok(mut g) = LAST_SKILLS_SYNC.get_or_init(|| Mutex::new(None)).lock() {
            *g = Some(Instant::now());
        }
    }
    if let Ok(mut guard) = LAST_REGEN.get_or_init(|| Mutex::new(None)).lock() {
        *guard = Some((sig, Instant::now()));
    }
    if let Ok(mut pre_g) = LAST_PRE_REGEN.get_or_init(|| Mutex::new(None)).lock() {
        *pre_g = Some((pre_sig, Instant::now()));
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_settings::{AppSettingsSnapshot, save_snapshot_in};

    #[test]
    fn imported_cockpit_bridge_respects_pc_permission() {
        let custom = parse_mcp_servers_json(
            r#"{"copy":{"command":"cockpit","args":["--mcp-bridge","--pc-control"]}}"#,
        )
        .unwrap();
        for allow_pc in [false, true] {
            let servers = build_all_servers(&State::new(), &custom, false, false, allow_pc);
            let json = servers_to_claude_json(&servers);
            assert!(json.contains("--mcp-bridge"));
            assert_eq!(json.contains("--pc-control"), allow_pc);
        }
    }

    #[test]
    fn custom_save_never_restores_restricted_pc_control() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let path = base.join("bridges-mcp.json");
        let enabled = r#"{"mcpServers":{"cockpit":{"args":["--mcp-bridge","--pc-control"]}}}"#;
        std::fs::write(&path, enabled).unwrap();
        assert!(!persisted_pc_control(base));
        let mut settings = AppSettingsSnapshot::default();
        save_snapshot_in(base, &settings).unwrap();
        assert!(!persisted_pc_control(base));

        settings.pc_control = true;
        save_snapshot_in(base, &settings).unwrap();
        assert!(persisted_pc_control(base));
        for restricted in [r#"{"mcpServers":{"cockpit":{"args":["--mcp-bridge"]}}}"#, "{"] {
            std::fs::write(&path, restricted).unwrap();
            assert!(!persisted_pc_control(base));
        }
    }
}
