//! Construcción de especificaciones `ServerSpec` y serialización para Claude, Codex y OpenCode.

use super::catalog::CATALOG;
use super::storage::{load_custom_bridges, load_state};
#[cfg(windows)]
use super::sync::resolve_windows_npx_command;
#[cfg(not(windows))]
use super::sync::resolve_unix_npx_command;
#[cfg(not(windows))]
use super::tools::find_npx_exe;
use super::tools::{
    ChromeAttachMode, browser_work_profile_dir, cockpit_exe_path, is_chrome_work_cdp_live,
    detect_chrome_attach_mode_cached, expand, find_chrome_executable, find_roblox_studio_mcp_exe,
    find_scarlet_mcp_exe, find_uvx_exe, missing_requirement, needs_input,
    playwright_work_profile_dir,
};
use super::types::{CustomBridge, Input, ServerSpec, ServerTransport, State};

/// Construye la lista de servidores MCP únicamente desde el catálogo integrado.
pub fn build_servers(state: &State, check_requirements: bool) -> Vec<ServerSpec> {
    build_all_servers(state, &[], check_requirements, false, false)
}

/// En Unix (macOS/Linux), desenvuelve comandos `cmd.exe /c <bin> ...` hacia `<bin> ...`.
#[cfg(not(windows))]
fn unwrap_unix_cmd_wrapper(command: &mut String, args: &mut Vec<String>) {
    if (command.eq_ignore_ascii_case("cmd.exe") || command.eq_ignore_ascii_case("cmd"))
        && args.len() >= 2
        && args[0].eq_ignore_ascii_case("/c")
    {
        let next_cmd = args.remove(1);
        args.remove(0);
        *command = next_cmd;
    }
}

/// Construye todos los servidores MCP activos (Cockpit integrado, catálogo y personalizados).
pub fn build_all_servers(
    state: &State,
    custom: &[CustomBridge],
    check_requirements: bool,
    include_cockpit: bool,
    allow_pc_control: bool,
) -> Vec<ServerSpec> {
    let mut out = Vec::new();
    let needs_chrome = ["chrome-devtools", "playwright"].iter()
        .any(|id| state.get(*id).is_some_and(|s| s.enabled));
    let chrome_mode = if cfg!(test) || !needs_chrome {
        ChromeAttachMode::IsolatedProfile
    } else {
        detect_chrome_attach_mode_cached()
    };

    if include_cockpit && let Some(exe) = cockpit_exe_path() {
        let mut args = vec!["--mcp-bridge".to_string()];
        if allow_pc_control {
            args.push("--pc-control".to_string());
        }
        out.push(ServerSpec {
            id: "cockpit".to_string(),
            transport: ServerTransport::Stdio {
                command: exe.to_string_lossy().to_string(),
                args,
                env: Vec::new(),
            },
        });
    }

    for b in CATALOG {
        let Some(s) = state.get(b.id).filter(|s| s.enabled) else {
            continue;
        };
        let trimmed_val = s.value.trim();
        if needs_input(b) && trimmed_val.is_empty() {
            continue;
        }
        if check_requirements && missing_requirement(b).is_some() {
            continue;
        }

        // Supabase modernizado: sin PAT conecta directo al MCP remoto oficial con OAuth 2.1;
        // con PAT conserva el servidor local `@supabase/mcp-server-supabase`.
        if b.id == "supabase" && trimmed_val.is_empty() {
            let mut headers = Vec::new();
            if let Some(tok) = super::oauth::valid_bearer_token(b.id) {
                headers.push(("Authorization".to_string(), format!("Bearer {tok}")));
            }
            out.push(ServerSpec {
                id: b.id.to_string(),
                transport: ServerTransport::Http {
                    url: "https://mcp.supabase.com/mcp".to_string(),
                    headers,
                },
            });
            continue;
        }

        // Servidores oficiales Streamable HTTP + OAuth 2.1 / Bearer (Canva, Notion, Figma, Linear, GitHub…).
        if b.command.starts_with("http://") || b.command.starts_with("https://") {
            let mut headers = Vec::new();
            if matches!(b.input, Input::BearerHeader { .. }) && !trimmed_val.is_empty() {
                let auth = if trimmed_val.to_ascii_lowercase().starts_with("bearer ") {
                    trimmed_val.to_string()
                } else {
                    format!("Bearer {trimmed_val}")
                };
                headers.push(("Authorization".to_string(), auth));
            } else if let Some(tok) = super::oauth::valid_bearer_token(b.id) {
                headers.push(("Authorization".to_string(), format!("Bearer {tok}")));
            }
            out.push(ServerSpec {
                id: b.id.to_string(),
                transport: ServerTransport::Http {
                    url: b.command.to_string(),
                    headers,
                },
            });
            continue;
        }

        let mut command = b.command.to_string();
        let mut args: Vec<String> = b.args.iter().map(|a| expand(a)).collect();
        if b.id == "google-cli" {
            let Some(exe) = cockpit_exe_path() else { continue };
            command = exe.to_string_lossy().to_string();
        } else if b.id == "roblox-studio"
            && let Some(studio_exe) = find_roblox_studio_mcp_exe()
        {
            command = studio_exe.to_string_lossy().to_string();
            args = vec!["--stdio".to_string()];
        } else if b.id == "scarlet"
            && let Some(scarlet_exe) = find_scarlet_mcp_exe()
        {
            command = scarlet_exe.to_string_lossy().to_string();
            args = vec!["mcp".to_string()];
        } else if b.command == "uvx"
            && let Some(uvx_exe) = find_uvx_exe()
        {
            command = uvx_exe.to_string_lossy().to_string();
        }

        configure_browser_args(b.id, &mut args, chrome_mode);

        let mut env = Vec::new();
        if b.id == "chrome-devtools" {
            env.push(("CHROME_DEVTOOLS_MCP_NO_USAGE_STATISTICS".to_string(), "1".to_string()));
        }
        match b.input {
            Input::None | Input::BearerHeader { .. } => {}
            Input::Env { var, .. } => env.push((var.to_string(), trimmed_val.to_string())),
            Input::OptionalEnv { var, .. } => {
                if !trimmed_val.is_empty() {
                    if b.id == "google-workspace"
                        && let Some((cid, csec)) = trimmed_val.split_once(':')
                    {
                        env.push(("GOOGLE_OAUTH_CLIENT_ID".to_string(), cid.trim().to_string()));
                        env.push(("GOOGLE_OAUTH_CLIENT_SECRET".to_string(), csec.trim().to_string()));
                        env.push(("OAUTHLIB_INSECURE_TRANSPORT".to_string(), "1".to_string()));
                    } else if b.id == "scarlet"
                        && let Some((server_url, token)) = trimmed_val.split_once('|')
                    {
                        if !server_url.trim().is_empty() {
                            env.push(("SCARLET_SERVER".to_string(), server_url.trim().to_string()));
                        }
                        if !token.trim().is_empty() {
                            env.push(("SCARLET_TOKEN".to_string(), token.trim().to_string()));
                        }
                    } else {
                        env.push((var.to_string(), trimmed_val.to_string()));
                    }
                }
            }
            Input::Arg { flag, .. } => {
                if let Some(f) = flag {
                    args.push(f.to_string());
                }
                args.push(trimmed_val.to_string());
            }
        }
        #[cfg(windows)]
        if let Some((node_cmd, node_args)) = resolve_windows_npx_command(&command, &args) {
            command = node_cmd;
            args = node_args;
        }
        #[cfg(not(windows))]
        {
            unwrap_unix_cmd_wrapper(&mut command, &mut args);
            if let Some((node_cmd, node_args)) = resolve_unix_npx_command(&command, &args) {
                command = node_cmd;
                args = node_args;
            } else if command == "npx"
                && let Some(npx_exe) = find_npx_exe()
            {
                command = npx_exe.to_string_lossy().to_string();
            }
        }

        out.push(ServerSpec {
            id: b.id.to_string(),
            transport: ServerTransport::Stdio { command, args, env },
        });
    }

    for cb in custom {
        if !cb.enabled || cb.command_or_url.trim().is_empty() {
            continue;
        }
        let transport = if cb.kind.eq_ignore_ascii_case("http") {
            ServerTransport::Http {
                url: cb.command_or_url.trim().to_string(),
                headers: Vec::new(),
            }
        } else {
            let mut command = cb.command_or_url.trim().to_string();
            let mut args = cb.args.clone();
            // Una copia importada del propio MCP tampoco puede restaurar el permiso.
            if !allow_pc_control && args.iter().any(|a| a == "--mcp-bridge") {
                args.retain(|a| a != "--pc-control");
            }
            #[cfg(windows)]
            if let Some((node_cmd, node_args)) = resolve_windows_npx_command(&command, &args) {
                command = node_cmd;
                args = node_args;
            }
            #[cfg(not(windows))]
            {
                unwrap_unix_cmd_wrapper(&mut command, &mut args);
                if let Some((node_cmd, node_args)) = resolve_unix_npx_command(&command, &args) {
                    command = node_cmd;
                    args = node_args;
                }
            }

            ServerTransport::Stdio {
                command,
                args,
                env: cb.env.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            }
        };
        out.push(ServerSpec {
            id: cb.id.clone(),
            transport,
        });
    }

    out
}

/// Los argumentos usados por los CLI y las configuraciones sincronizadas deben coincidir.
pub(super) fn configure_browser_args(id: &str, args: &mut Vec<String>, mode: ChromeAttachMode) {
    match id {
        "chrome-devtools" => {
            let work_dir = browser_work_profile_dir();
            if mode == ChromeAttachMode::IsolatedProfile {
                let _ = std::fs::create_dir_all(&work_dir);
            }
            super::sync::reconcile_chrome_devtools_args(args, mode, &work_dir);
        }
        "playwright" => {
            let pw_dir = playwright_work_profile_dir();
            let pw_mode = super::tools::playwright_attach_mode(mode);
            let has_chrome = pw_mode == ChromeAttachMode::IsolatedProfile
                && !cfg!(test) && find_chrome_executable().is_some();
            if pw_mode == ChromeAttachMode::IsolatedProfile {
                let _ = std::fs::create_dir_all(&pw_dir);
            }
            super::sync::reconcile_playwright_args(args, pw_mode, &pw_dir, has_chrome);
        }
        _ => {}
    }
}

/// La aplicación local prepara el CLI antes de exportar COCKPIT_REMOTE_RUN.
/// Para un turno remoto, nunca heredar el Chrome principal del escritorio.
pub(crate) fn route_remote_browser_servers(servers: &mut [ServerSpec]) {
    let mode = std::cell::LazyCell::new(|| {
        if !cfg!(test) && is_chrome_work_cdp_live() {
            ChromeAttachMode::WorkCdp
        } else {
            ChromeAttachMode::IsolatedProfile
        }
    });
    for server in servers {
        if matches!(server.id.as_str(), "chrome-devtools" | "playwright")
            && let ServerTransport::Stdio { args, .. } = &mut server.transport
        {
            configure_browser_args(&server.id, args, *mode);
        }
    }
}

/// Devuelve todos los servidores MCP activos actualmente.
pub fn active_servers(include_cockpit: bool, allow_pc_control: bool) -> Vec<ServerSpec> {
    active_servers_scoped(include_cockpit, allow_pc_control, false)
}

/// Normaliza alias de puentes MCP (`roblox` -> `roblox-studio`, `chrome` -> `chrome-devtools`, `godot` -> `godot-mcp`, …).
pub fn normalize_bridge_id(raw: &str) -> String {
    let clean = raw.trim().to_ascii_lowercase().replace('_', "-");
    match clean.as_str() {
        "roblox" | "roblox-studio" | "studio" => "roblox-studio".to_string(),
        "blender" | "blender-mcp" => "blender".to_string(),
        "godot" | "godot-mcp" | "godot-editor" => "godot-mcp".to_string(),
        "chrome" | "chrome-devtools" | "devtools" | "browser" => "chrome-devtools".to_string(),
        "unity" | "unity-mcp" => "unity-mcp".to_string(),
        "google" | "gmail" | "gsuite" | "workspace" | "google-workspace" => {
            "google-workspace".to_string()
        }
        "canva" | "canva-mcp" => "canva".to_string(),
        "excel" | "xlsx" => "excel".to_string(),
        "word" | "docx" => "word".to_string(),
        "powerpoint" | "pptx" | "ppt" => "powerpoint".to_string(),
        "pdf" | "pdf-mcp" => "pdf-mcp".to_string(),
        "cockpit" => "cockpit".to_string(),
        _ => clean,
    }
}

/// Filtrar antes de resolver ejecutables, OAuth o puertos evita sondear puentes ajenos al turno.
pub(super) fn retain_requested_bridges(
    state: &mut State,
    custom: &mut Vec<CustomBridge>,
    wanted: &[String],
) {
    let requested = |id: &str| wanted.iter().any(|w| w.eq_ignore_ascii_case(id));
    state.retain(|id, _| requested(id));
    custom.retain(|bridge| requested(&bridge.id));
}

/// Devuelve servidores MCP activos aplicando filtro explícito `allowed_bridges` o modo `lean_mcp`.
pub fn active_servers_filtered(
    include_cockpit: bool,
    allow_pc_control: bool,
    lean_mcp: bool,
    allowed_bridges: Option<&[String]>,
) -> Vec<ServerSpec> {
    if let Some(filter) = allowed_bridges
        && !filter.is_empty()
    {
        let wanted: Vec<String> = filter
            .iter()
            .map(|s| normalize_bridge_id(s))
            .filter(|s| !s.is_empty())
            .collect();
        if !wanted.is_empty() {
            let want_cockpit = include_cockpit && wanted.iter().any(|w| w == "cockpit");
            let mut state = load_state();
            let mut custom = load_custom_bridges();
            retain_requested_bridges(&mut state, &mut custom, &wanted);
            return build_all_servers(
                &state,
                &custom,
                true,
                want_cockpit,
                allow_pc_control && want_cockpit,
            );
        }
    }
    if lean_mcp {
        return build_all_servers(&State::new(), &[], true, include_cockpit, allow_pc_control);
    }
    build_all_servers(
        &load_state(),
        &load_custom_bridges(),
        true,
        include_cockpit,
        allow_pc_control,
    )
}

/// Devuelve servidores activos; en modo `lean_mcp` adjunta solo `cockpit` para ahorrar tokens.
pub fn active_servers_scoped(
    include_cockpit: bool,
    allow_pc_control: bool,
    lean_mcp: bool,
) -> Vec<ServerSpec> {
    active_servers_filtered(include_cockpit, allow_pc_control, lean_mcp, None)
}

#[cfg(windows)]
fn windows_stdio_command(
    id: &str,
    command: &str,
    args: &[String],
) -> (String, Vec<String>) {
    if !cfg!(test) && !id.eq_ignore_ascii_case("cockpit") {
        let shim = super::tools::stable_cockpit_mcp_exe_path()
            .unwrap_or_else(super::tools::stable_cockpit_mcp_target);
        if let Some(wrapped) = super::sync::wrap_windows_stdio_hidden(command, args, &shim) {
            return wrapped;
        }
    }
    (command.to_owned(), args.to_vec())
}

/// Serializa la lista de servidores al formato `{"mcpServers": ...}` de Claude Code.
pub fn servers_to_claude_json(servers: &[ServerSpec]) -> String {
    let mut map = serde_json::Map::new();
    for s in servers {
        let val = match &s.transport {
            ServerTransport::Stdio { command, args, env } => {
                #[cfg(windows)]
                let (wrapped_command, wrapped_args) = windows_stdio_command(&s.id, command, args);
                #[cfg(windows)]
                let (command, args) = (&wrapped_command, &wrapped_args);
                let env_map: serde_json::Map<String, serde_json::Value> = env
                    .iter()
                    .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
                    .collect();
                serde_json::json!({ "command": command, "args": args, "env": env_map })
            }
            ServerTransport::Http { url, headers } => {
                let mut obj = serde_json::Map::new();
                obj.insert("type".into(), serde_json::json!("http"));
                obj.insert("url".into(), serde_json::json!(url));
                if !headers.is_empty() {
                    let hmap: serde_json::Map<String, serde_json::Value> = headers
                        .iter()
                        .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
                        .collect();
                    obj.insert("headers".into(), serde_json::Value::Object(hmap));
                }
                serde_json::Value::Object(obj)
            }
        };
        map.insert(s.id.clone(), val);
    }
    serde_json::to_string_pretty(&serde_json::json!({ "mcpServers": map })).unwrap_or_default()
}

/// Reconstruye sólo lo que Cockpit escribió en su propio bridges-mcp.json.
/// Permite reconocer las entradas anteriores sin fiarse sólo del nombre del puente.
pub(super) fn previous_servers(raw: &str) -> Vec<ServerSpec> {
    use std::collections::BTreeMap;

    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Stdio {
            command: String,
            args: Vec<String>,
            env: BTreeMap<String, String>,
        },
        Http {
            url: String,
            #[serde(default)]
            headers: BTreeMap<String, String>,
        },
    }

    #[derive(serde::Deserialize)]
    struct Config {
        #[serde(rename = "mcpServers")]
        servers: BTreeMap<String, Saved>,
    }

    let Ok(config) = serde_json::from_str::<Config>(raw) else {
        return Vec::new();
    };
    config
        .servers
        .into_iter()
        .map(|(id, saved)| {
            let transport = match saved {
                Saved::Stdio { command, args, env } => {
                    ServerTransport::Stdio { command, args, env: env.into_iter().collect() }
                }
                Saved::Http { url, headers } => {
                    ServerTransport::Http { url, headers: headers.into_iter().collect() }
                }
            };
            ServerSpec { id, transport }
        })
        .collect()
}

/// Serializa la lista de servidores al formato `{"mcp": {"servers": ...}}` de OpenCode.
pub fn servers_to_opencode_json(servers: &[ServerSpec]) -> String {
    let map = opencode_servers(servers);
    serde_json::to_string(&serde_json::json!({ "mcp": { "servers": map } })).unwrap_or_default()
}

pub(super) fn opencode_servers(servers: &[ServerSpec]) -> serde_json::Map<String, serde_json::Value> {
    let mut map = serde_json::Map::new();
    for s in servers {
        let val = match &s.transport {
            ServerTransport::Stdio { command, args, env } => {
                #[cfg(windows)]
                let (wrapped_command, wrapped_args) = windows_stdio_command(&s.id, command, args);
                #[cfg(windows)]
                let (command, args) = (&wrapped_command, &wrapped_args);
                let mut cmd_vec = Vec::with_capacity(1 + args.len());
                cmd_vec.push(command.clone());
                cmd_vec.extend(args.iter().cloned());
                let mut entry = serde_json::json!({
                    "type": "local",
                    "command": cmd_vec,
                    "enabled": true,
                });
                if !env.is_empty()
                    && let Some(obj) = entry.as_object_mut()
                {
                    let env_map: serde_json::Map<String, serde_json::Value> = env
                        .iter()
                        .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
                        .collect();
                    obj.insert("environment".into(), serde_json::Value::Object(env_map));
                }
                entry
            }
            ServerTransport::Http { url, headers } => {
                let mut obj = serde_json::Map::new();
                obj.insert("type".into(), serde_json::json!("remote"));
                obj.insert("url".into(), serde_json::json!(url));
                obj.insert("enabled".into(), serde_json::json!(true));
                if !headers.is_empty() {
                    let hmap: serde_json::Map<String, serde_json::Value> = headers
                        .iter()
                        .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
                        .collect();
                    obj.insert("headers".into(), serde_json::Value::Object(hmap));
                }
                serde_json::Value::Object(obj)
            }
        };
        map.insert(s.id.clone(), val);
    }
    map
}

pub(super) fn codex_server_id(id: &str) -> String {
    id.replace('-', "_")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect()
}

fn toml_inline_key(k: &str) -> Option<String> {
    if k.is_empty() || k.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return None;
    }
    if k.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        Some(k.to_string())
    } else {
        serde_json::to_string(k).ok()
    }
}

/// Genera los argumentos `-c key=value` para registrar servidores MCP en una ejecución de Codex CLI.
pub fn codex_overrides(servers: &[ServerSpec]) -> Vec<String> {
    let js = |s: &str| serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into());
    let mut out = Vec::new();
    for s in servers {
        let safe_id = codex_server_id(&s.id);
        if safe_id.is_empty() {
            continue;
        }
        let key = format!("mcp_servers.{safe_id}");
        match &s.transport {
            ServerTransport::Stdio { command, args, env } => {
                #[cfg(windows)]
                let (wrapped_command, wrapped_args) = windows_stdio_command(&s.id, command, args);
                #[cfg(windows)]
                let (command, args) = (&wrapped_command, &wrapped_args);
                out.push("-c".to_string());
                out.push(format!("{key}.command={}", js(command)));
                out.push("-c".to_string());
                out.push(format!(
                    "{key}.args=[{}]",
                    args.iter().map(|a| js(a)).collect::<Vec<_>>().join(",")
                ));
                let env_entries: Vec<String> = env
                    .iter()
                    .filter_map(|(k, v)| toml_inline_key(k).map(|tk| format!("{tk}={}", js(v))))
                    .collect();
                if !env_entries.is_empty() {
                    out.push("-c".to_string());
                    out.push(format!("{key}.env={{{}}}", env_entries.join(",")));
                }
                if matches!(
                    s.id.as_str(),
                    "roblox-studio" | "blender" | "unity-mcp" | "godot-mcp"
                ) {
                    out.push("-c".to_string());
                    out.push(format!("{key}.tool_timeout_sec=120"));
                }
            }
            ServerTransport::Http { url, headers } => {
                out.push("-c".to_string());
                out.push(format!("{key}.url={}", js(url)));
                if s.id.eq_ignore_ascii_case("canva") || s.id.eq_ignore_ascii_case("whatsapp-business") {
                    out.push("-c".to_string());
                    out.push(format!("{key}.tool_timeout_sec=90"));
                }
                let hdr_entries: Vec<String> = headers
                    .iter()
                    .filter_map(|(k, v)| toml_inline_key(k).map(|tk| format!("{tk}={}", js(v))))
                    .collect();
                if !hdr_entries.is_empty() {
                    out.push("-c".to_string());
                    out.push(format!("{key}.http_headers={{{}}}", hdr_entries.join(",")));
                }
            }
        }
    }
    out
}
