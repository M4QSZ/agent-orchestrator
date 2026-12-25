//! Sincronización de servidores MCP con Antigravity (`agy`) y OpenCode (`opencode.jsonc`),
//! más saneamiento en Windows para evitar ventanas visibles de `cmd.exe`.

use std::path::PathBuf;

use super::catalog::CATALOG;
use super::servers::{active_servers, opencode_servers};
use super::tools::{
    CHROME_WORK_CDP_PORT, ChromeAttachMode, browser_work_profile_dir, detect_chrome_attach_mode,
    find_chrome_executable, playwright_work_profile_dir,
};
#[cfg(windows)]
use super::tools::{find_roblox_studio_mcp_exe, stable_cockpit_mcp_target};
use super::types::{ServerSpec, ServerTransport, State};

/// Mantiene `~/.gemini/config/mcp_config.json` sincronizado con Cockpit y puentes activos,
/// eliminando cualquier BOM UTF-8 (`\u{feff}`) porque el parser Go de `agy` lo rechaza.
pub(super) fn sync_antigravity_config_mcp(state: &State, servers: &[ServerSpec]) {
    let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else {
        return;
    };
    let cfg_dir = PathBuf::from(home).join(".gemini").join("config");
    let cfg_path = cfg_dir.join("mcp_config.json");

    let mut root = match std::fs::read_to_string(&cfg_path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s.trim_start_matches('\u{feff}')).ok())
    {
        Some(serde_json::Value::Object(obj)) => serde_json::Value::Object(obj),
        _ => serde_json::json!({ "mcpServers": {} }),
    };

    let Some(root_obj) = root.as_object_mut() else {
        return;
    };
    let entry = root_obj
        .entry("mcpServers")
        .or_insert_with(|| serde_json::json!({}));
    if !entry.is_object() {
        *entry = serde_json::json!({});
    }
    let Some(map) = entry.as_object_mut() else {
        return;
    };

    for b in CATALOG {
        let enabled = state.get(b.id).is_some_and(|s| s.enabled);
        if !enabled {
            map.remove(b.id);
        }
    }

    for s in servers {
        let val = match &s.transport {
            ServerTransport::Stdio { command, args, env } => {
                #[cfg(windows)]
                let shim_opt = {
                    let exec_target = super::tools::stable_cockpit_exec_target();
                    if exec_target.is_file() {
                        Some(exec_target)
                    } else {
                        super::tools::stable_cockpit_exec_exe_path()
                            .or_else(|| Some(stable_cockpit_mcp_target()))
                    }
                };
                #[cfg(not(windows))]
                let shim_opt = super::tools::stable_cockpit_exec_exe_path();
                let (eff_cmd, eff_args) = if !s.id.eq_ignore_ascii_case("cockpit")
                    && let Some(shim) = shim_opt.as_deref()
                    && let Some((wrapped_cmd, wrapped_args)) =
                        super::mcp_gate::wrap_stdio_bridge_gated(&s.id, command, args, shim)
                {
                    (wrapped_cmd, wrapped_args)
                } else {
                    (command.clone(), args.clone())
                };

                let mut obj = serde_json::Map::new();
                obj.insert("command".into(), serde_json::json!(eff_cmd));
                obj.insert("args".into(), serde_json::json!(eff_args));
                if !env.is_empty() {
                    let env_map: serde_json::Map<String, serde_json::Value> = env
                        .iter()
                        .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
                        .collect();
                    obj.insert("env".into(), serde_json::Value::Object(env_map));
                }
                serde_json::Value::Object(obj)
            }
            ServerTransport::Http { url, headers } => {
                let mut obj = serde_json::Map::new();
                obj.insert("serverUrl".into(), serde_json::json!(url));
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

    if map.contains_key("roblox-studio") {
        map.remove("Roblox_Studio");
    }

    let _ = std::fs::create_dir_all(&cfg_dir);
    if let Ok(pretty) = serde_json::to_string_pretty(&root) {
        let write_if_changed = |target: &std::path::Path| {
            if std::fs::read_to_string(target).ok().as_deref() != Some(pretty.as_str()) {
                let _ = std::fs::write(target, &pretty);
            }
        };
        write_if_changed(&cfg_path);
        // Also keep ~/.gemini/antigravity/mcp_config.json in sync when Antigravity IDE/App is installed.
        if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            let agy_dir = PathBuf::from(home).join(".gemini").join("antigravity");
            if agy_dir.is_dir() {
                write_if_changed(&agy_dir.join("mcp_config.json"));
            }
        }
    }
}

/// Vista de validación con los mismos desplazamientos de bytes que el JSONC original.
struct Jsonc {
    masked: String,
    strict: Vec<u8>,
    comments: Vec<std::ops::Range<usize>>,
}

impl Jsonc {
    fn parse(raw: &str) -> Option<(Self, serde_json::Value)> {
        let bytes = raw.as_bytes();
        let mut masked = bytes.to_vec();
        let mut comments = Vec::new();
        let mut i = raw.len() - raw.strip_prefix('\u{feff}').unwrap_or(raw).len();
        masked[..i].fill(b' ');
        let mut last = None;
        let mut trailing = Vec::new();
        while i < bytes.len() {
            let start = i;
            match bytes[i] {
                b'"' => {
                    i += 1;
                    while *bytes.get(i)? != b'"' {
                        i += if bytes[i] == b'\\' { 2 } else { 1 };
                    }
                    i += 1;
                }
                b'/' => {
                    i += 2;
                    match bytes.get(start + 1)? {
                        b'/' => {
                            while i < bytes.len() && !matches!(bytes[i], b'\n' | b'\r') {
                                i += 1;
                            }
                        }
                        b'*' => i += raw[i..].find("*/")? + 2,
                        _ => return None,
                    }
                    masked[start..i].fill(b' ');
                    comments.push(start..i);
                    continue;
                }
                b' ' | b'\t' | b'\r' | b'\n' => {
                    i += 1;
                    continue;
                }
                b'}' | b']' => {
                    if let Some(comma) = last
                        && bytes[comma] == b','
                    {
                        trailing.push(comma);
                    }
                    i += 1;
                }
                b',' => {
                    // No aceptar {,}, [,] ni dos comas consecutivas.
                    if matches!(bytes[last?], b'{' | b'[' | b',') {
                        return None;
                    }
                    i += 1;
                }
                _ => i += 1,
            }
            last = Some(start);
        }
        let mut strict = masked.clone();
        for comma in trailing {
            strict[comma] = b' ';
        }
        let value = serde_json::from_slice(&strict).ok()?;
        Some((Self { masked: String::from_utf8(masked).ok()?, strict, comments }, value))
    }

    /// Aplica sólo las diferencias de objetos, de derecha a izquierda para conservar offsets.
    fn patch(
        &self,
        out: &mut String,
        start: usize,
        old: &serde_json::Value,
        new: &serde_json::Value,
    ) -> Option<()> {
        let (old, new) = (old.as_object()?, new.as_object()?);
        let json = &self.masked;
        let mut rest = json[start..].strip_prefix('{')?.trim_start();
        let mut fields = Vec::new();
        while !rest.starts_with('}') {
            let key_start = json.len() - rest.len();
            let mut key = serde_json::Deserializer::from_str(rest).into_iter::<String>();
            let name = key.next()?.ok()?;
            rest = rest[key.byte_offset()..].trim_start().strip_prefix(':')?.trim_start();
            let value_start = json.len() - rest.len();
            let mut value = serde_json::Deserializer::from_slice(&self.strict[value_start..])
                .into_iter::<serde::de::IgnoredAny>();
            value.next()?.ok()?;
            let end = value_start + value.byte_offset();
            rest = json[end..].trim_start();
            let comma = rest.starts_with(',').then(|| json.len() - rest.len());
            if comma.is_some() {
                rest = rest[1..].trim_start();
            }
            fields.push((name, key_start, value_start, end, comma));
        }
        if fields.len() != old.len() {
            return None; // Claves duplicadas, no hay una única edición segura.
        }

        let trailing = fields.last().is_some_and(|field| field.4.is_some());
        let mut retained = false;
        for (name, key_start, value_start, end, comma) in fields.into_iter().rev() {
            let before = old.get(&name)?;
            let after = new.get(&name);
            if let Some(pos) = comma
                && (after.is_none() || (!retained && !trailing))
            {
                out.remove(pos);
            }
            if let Some(after) = after {
                retained = true;
                if before == after {
                    continue;
                }
                if before.is_object() && after.is_object() {
                    self.patch(out, value_start, before, after)?;
                    continue;
                }
            }
            let from = if after.is_some() { value_start } else { key_start };
            let mut replacement = after.map(ToString::to_string).unwrap_or_default();
            for comment in &self.comments {
                if comment.start >= from && comment.end <= end {
                    replacement.push_str(&out[comment.clone()]);
                    replacement.push('\n');
                }
            }
            out.replace_range(from..end, &replacement);
        }
        let additions: serde_json::Map<_, _> = new
            .iter()
            .filter(|(name, _)| !old.contains_key(*name))
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect();
        if !additions.is_empty() {
            let object = serde_json::to_string(&additions).ok()?;
            let suffix = if retained { "," } else { "" };
            out.insert_str(start + 1, &format!("{}{suffix}", &object[1..object.len() - 1]));
        }
        Some(())
    }
}

fn update_opencode_jsonc(raw: &str, servers: &[ServerSpec], previous: &[ServerSpec]) -> Option<String> {
    let (doc, original) = Jsonc::parse(raw)?;
    let mut updated = original.clone();
    let mcp = updated.as_object_mut()?.entry("mcp").or_insert_with(|| serde_json::json!({}));
    let map = mcp.as_object_mut()?.entry("servers").or_insert_with(|| serde_json::json!({}));
    let map = map.as_object_mut()?;
    let prior = opencode_servers(previous);
    map.retain(|id, value| prior.get(id) != Some(&*value));
    for (id, server) in opencode_servers(servers) {
        // Respetar las entradas manuales. El puente interno sí debe reflejar los permisos.
        if id == "cockpit"
            && let Some(current) = map.get_mut(&id)
        {
            current.as_object_mut()?.extend(server.as_object()?.clone());
        } else {
            map.entry(id).or_insert(server);
        }
    }
    if updated == original {
        return Some(raw.to_owned());
    }
    let mut result = raw.to_owned();
    doc.patch(&mut result, doc.masked.find('{')?, &original, &updated)?;
    // No escribir si la edición no produce exactamente el árbol esperado.
    (Jsonc::parse(&result)?.1 == updated).then_some(result)
}

fn sync_opencode_file(path: &std::path::Path, servers: &[ServerSpec], previous: &[ServerSpec]) {
    // Al reemplazar atómicamente hay que conservar los enlaces a archivos de configuración.
    let target;
    let path = if path.is_symlink() {
        let Ok(resolved) = path.canonicalize() else { return };
        target = resolved;
        target.as_path()
    } else {
        path
    };
    let existing = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            r#"{ "$schema": "https://opencode.ai/config.json" }"#.to_string()
        }
        Err(_) => return,
    };
    if let Some(next) = update_opencode_jsonc(&existing, servers, previous)
        && next != existing
    {
        let _ = crate::workspace_state::atomic_write_bytes(path, next.as_bytes());
    }
}

/// Sincroniza mcp.servers sin reserializar el resto de opencode.jsonc.
pub(super) fn sync_opencode_config_mcp(servers: &[ServerSpec], previous: &[ServerSpec]) {
    let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else {
        return;
    };
    let path = PathBuf::from(home).join(".config").join("opencode").join("opencode.jsonc");
    sync_opencode_file(&path, servers, previous);
}

#[cfg(test)]
mod opencode_tests {
    use super::*;

    fn remote(url: &str) -> ServerSpec {
        ServerSpec {
            id: "demo".into(),
            transport: ServerTransport::Http { url: url.into(), headers: vec![] },
        }
    }

    #[test]
    fn jsonc_preserves_comments_user_servers_and_escaped_strings() {
        let raw = concat!(
            "\u{feff}{\r\n  // mcp del usuario\r\n",
            r#"  "provider": { "url": "https://example.org/\"/*x*/", "list": [1, 2,], },"#,
            r#"  "mcp": { "enabled": false, "servers": {"#,
            r#"    "mine": { "command": ["keep"], }, /* mío */"#,
            r#"    "demo": {"url": /* endpoint */ "old", "type":"remote", "enabled":true,},"#,
            "  }, },\r\n}\r\n"
        );
        let old = [remote("old")];
        let active = [remote("https://example.org/new")];
        let next = update_opencode_jsonc(raw, &active, &old).unwrap();
        assert_eq!(next, raw.replace("\"old\"", "\"https://example.org/new\""));
        assert_eq!(update_opencode_jsonc(&next, &active, &active).unwrap(), next);
        let removed = update_opencode_jsonc(&next, &[], &active).unwrap();
        assert!(removed.contains("/* endpoint */"));
        assert!(removed.contains("/* mío */"));
        let config = Jsonc::parse(&removed).unwrap().1;
        assert!(config["mcp"]["servers"].get("demo").is_none());
        assert_eq!(config["mcp"]["servers"]["mine"]["command"][0], "keep");
    }

    #[test]
    fn opencode_skips_invalid_files_and_only_initializes_missing_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("opencode.jsonc");
        let active = [remote("https://example.org/mcp")];
        sync_opencode_file(&path, &active, &[]);
        let text = std::fs::read_to_string(&path).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed["$schema"], "https://opencode.ai/config.json");
        assert_eq!(parsed["mcp"]["servers"]["demo"]["type"], "remote");
        for raw in [
            "",
            "[1]",
            "{,}",
            r#"{"a":[,]}"#,
            r#"{"a":1,,}"#,
            r#"{"mcp":false}"#,
            r#"{"mcp":{"servers":[]}}"#,
            r#"{"mcp":{},"mcp":{}}"#,
            r#"{"broken": "#,
            r#"{"key":1} /* missing end"#,
            r#"{"x":1/* no token joining */2}"#,
        ] {
            std::fs::write(&path, raw).unwrap();
            sync_opencode_file(&path, &active, &[]);
            assert_eq!(std::fs::read_to_string(&path).unwrap(), raw);
        }
        std::fs::write(&path, [0xff, 0xfe]).unwrap();
        sync_opencode_file(&path, &active, &[]);
        assert_eq!(std::fs::read(&path).unwrap(), [0xff, 0xfe]);
    }

    #[test]
    fn opencode_adds_missing_keys_and_removes_only_unchanged_generated_entries() {
        let active = [remote("old")];
        for raw in [r#"{"theme":"dark"}"#, r#"{"mcp":{ /* keep */ }}"#, r#"{"mcp":{"servers":{}}}"#] {
            let next = update_opencode_jsonc(raw, &active, &[]).unwrap();
            let restored = update_opencode_jsonc(&next, &[], &active).unwrap();
            let parsed = Jsonc::parse(&restored).unwrap().1;
            assert_eq!(parsed["mcp"]["servers"], serde_json::json!({}));
            let edited = next.replace("\"old\"", "\"mine\"");
            assert_eq!(update_opencode_jsonc(&edited, &[], &active).unwrap(), edited);
            assert_eq!(update_opencode_jsonc(&edited, &active, &active).unwrap(), edited);
        }
    }
}

fn is_managed_loopback_cdp(url: &str) -> bool {
    let clean = url.trim().trim_end_matches('/').to_ascii_lowercase();
    clean == "chrome" || clean.split_once("://").is_some_and(|(scheme, addr)| {
        matches!(scheme, "http" | "ws") && addr.split_once(':').is_some_and(|(host, port)| {
            matches!(host, "127.0.0.1" | "localhost")
                && (port == "9222" || port == CHROME_WORK_CDP_PORT.to_string())
        })
    })
}

fn extract_flag_values<'a>(args: &'a [String], names: &[&str]) -> Vec<&'a str> {
    let mut vals = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        let mut matched = false;
        for &name in names {
            if let Some(rest) = a.strip_prefix(name).and_then(|r| r.strip_prefix('=')) {
                vals.push(rest);
                matched = true;
                break;
            }
            if a == name {
                if let Some(next) = args.get(i + 1) {
                    vals.push(next.as_str());
                    i += 1;
                }
                matched = true;
                break;
            }
        }
        let _ = matched;
        i += 1;
    }
    vals
}

fn strip_flag_occurrences(args: &mut Vec<String>, names: &[&str]) {
    let mut out = Vec::with_capacity(args.len());
    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        let is_eq = names
            .iter()
            .any(|name| a.strip_prefix(name).is_some_and(|r| r.starts_with('=')));
        if is_eq {
            i += 1;
            continue;
        }
        if names.contains(&a) {
            i += 1;
            if i < args.len() {
                i += 1;
            }
            continue;
        }
        out.push(args[i].clone());
        i += 1;
    }
    *args = out;
}

fn strip_browser_chrome_flag(args: &mut Vec<String>) {
    let mut out = Vec::with_capacity(args.len());
    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        if a.eq_ignore_ascii_case("--browser=chrome") {
            i += 1;
            continue;
        }
        if a == "--browser"
            && args
                .get(i + 1)
                .is_some_and(|v| v.eq_ignore_ascii_case("chrome"))
        {
            i += 2;
            continue;
        }
        out.push(args[i].clone());
        i += 1;
    }
    *args = out;
}

fn has_browser_option(args: &[String], names: &[&str]) -> bool {
    args.iter().any(|arg| {
        let name = arg.split_once('=').map_or(arg.as_str(), |(name, _)| name);
        names.contains(&name)
    })
}

/// Reconcilia los argumentos administrados de `chrome-devtools-mcp`.
/// - `PersonalCdp`: `--browserUrl=http://127.0.0.1:9222`
/// - `WorkCdp`: `--browserUrl=http://127.0.0.1:9223` (Chrome Trabajo, 0-popup/4G)
/// - `PersonalAutoConnect`: `--autoConnect` (Chrome abierto del usuario vía `DevToolsActivePort`)
/// - `IsolatedProfile`: `--userDataDir <work_dir>` (reparando `:9222`/`--autoConnect` caídos)
pub(super) fn reconcile_chrome_devtools_args(
    args: &mut Vec<String>,
    mode: ChromeAttachMode,
    work_dir: &std::path::Path,
) -> bool {
    let orig = args.clone();
    if has_browser_option(args, &[
        "-w", "--wsEndpoint", "--ws-endpoint", "--isolated", "--headless",
        "--channel", "-e", "--executablePath", "--executable-path",
    ]) {
        return false;
    }
    let url_flags = ["--browserUrl", "--browser-url", "-u"];
    let dir_flags = ["--userDataDir", "--user-data-dir"];
    let has_unmanaged_url = extract_flag_values(args, &url_flags)
        .into_iter()
        .any(|v| !is_managed_loopback_cdp(v));
    let has_unmanaged_dir = extract_flag_values(args, &dir_flags)
        .into_iter()
        .any(|v| std::path::Path::new(v) != work_dir);

    if !has_unmanaged_url && !has_unmanaged_dir {
        args.retain(|a| {
            !a.eq_ignore_ascii_case("--autoConnect")
                && !a.eq_ignore_ascii_case("--auto-connect")
                && a != "--ignore-default-chrome-arg=--enable-automation"
                && a != "--chrome-arg=--disable-blink-features=AutomationControlled"
        });
        strip_flag_occurrences(args, &url_flags);
        strip_flag_occurrences(args, &dir_flags);
        match mode {
            ChromeAttachMode::WorkCdp => {
                args.push(format!("--browserUrl={}", crate::http_client::loopback_origin(CHROME_WORK_CDP_PORT)));
            }
            ChromeAttachMode::PersonalCdp(port) => {
                args.push(format!("--browserUrl={}", crate::http_client::loopback_origin(port)));
            }
            ChromeAttachMode::PersonalAutoConnect(_) => {
                args.push("--autoConnect".into());
            }
            ChromeAttachMode::IsolatedProfile => {
                args.push("--userDataDir".into());
                args.push(work_dir.to_string_lossy().to_string());
                // Remove Puppeteer's `--enable-automation` banner & `navigator.webdriver` flag
                // without passing `--disable-blink-features=AutomationControlled` (which triggers
                // Chrome 144+'s unsupported command-line flag warning bar).
                args.push("--ignore-default-chrome-arg=--enable-automation".into());
            }
        }
    } else {
        // Even with a custom CDP URL or profile dir, strip the stale flag that triggers Chrome's
        // unsupported command-line flag warning infobar.
        args.retain(|a| a != "--chrome-arg=--disable-blink-features=AutomationControlled");
    }

    let has_opt_out = args
        .iter()
        .any(|a| a == "--no-usage-statistics" || a == "--usageStatistics=false");
    if !has_opt_out {
        args.push("--no-usage-statistics".into());
    }
    let has_routing_opt = args.iter().any(|a| {
        a == "--no-page-id-routing"
            || a == "--page-id-routing"
            || a.starts_with("--pageIdRouting")
    });
    if !has_routing_opt {
        args.push("--no-page-id-routing".into());
    }
    let has_fs_opt = args.iter().any(|a| {
        a == "--allow-unrestricted-paths"
            || a == "--allowUnrestrictedPaths"
            || a == "--workspace"
            || a.starts_with("--workspace=")
            || a == "--filesystemRoot"
            || a.starts_with("--filesystemRoot=")
            || a == "--filesystem-root"
            || a.starts_with("--filesystem-root=")
    });
    if !has_fs_opt {
        args.push("--allow-unrestricted-paths".into());
    }
    *args != orig
}

/// Reconcilia los argumentos administrados de `@playwright/mcp`.
/// - `PersonalCdp`: `--cdp-endpoint http://127.0.0.1:9222` (solo cuando HTTP `/json/version` está vivo)
/// - `WorkCdp`: `--cdp-endpoint http://127.0.0.1:9223`
/// - `PersonalAutoConnect` / `IsolatedProfile`: `--browser chrome --user-data-dir <pw_dir>`
///   (nunca `--cdp-endpoint chrome`, porque Chrome 144+ bloquea `initializeServer` sin aprobación interactiva)
pub(super) fn reconcile_playwright_args(
    args: &mut Vec<String>,
    mode: ChromeAttachMode,
    pw_dir: &std::path::Path,
    has_chrome: bool,
) -> bool {
    let mode = super::tools::playwright_attach_mode(mode);
    let orig = args.clone();
    if has_browser_option(args, &[
        "--extension", "--endpoint", "--config", "--executable-path", "--isolated", "--headless",
    ]) || extract_flag_values(args, &["--browser"])
        .iter()
        .any(|value| !value.eq_ignore_ascii_case("chrome"))
    {
        return false;
    }
    let has_unmanaged_cdp = extract_flag_values(args, &["--cdp-endpoint"])
        .into_iter()
        .any(|v| !is_managed_loopback_cdp(v));
    let has_unmanaged_dir = extract_flag_values(args, &["--user-data-dir"])
        .into_iter()
        .any(|v| {
            let path = std::path::Path::new(v);
            path != pw_dir && path != browser_work_profile_dir()
        });

    if !has_unmanaged_cdp && !has_unmanaged_dir {
        strip_flag_occurrences(args, &["--cdp-endpoint", "--user-data-dir"]);
        match mode {
            ChromeAttachMode::WorkCdp => {
                strip_browser_chrome_flag(args);
                args.push("--cdp-endpoint".into());
                args.push(crate::http_client::loopback_origin(CHROME_WORK_CDP_PORT));
            }
            ChromeAttachMode::PersonalCdp(port) => {
                strip_browser_chrome_flag(args);
                args.push("--cdp-endpoint".into());
                args.push(crate::http_client::loopback_origin(port));
            }
            ChromeAttachMode::PersonalAutoConnect(_) | ChromeAttachMode::IsolatedProfile => {
                if has_chrome
                    && !args
                        .iter()
                        .any(|a| a == "--browser" || a.starts_with("--browser="))
                {
                    args.push("--browser".into());
                    args.push("chrome".into());
                }
                args.push("--user-data-dir".into());
                args.push(pw_dir.to_string_lossy().to_string());
            }
        }
    }
    *args != orig
}

/// Sanea los `mcp_config.json` de Antigravity: mantiene `chrome-devtools`/`playwright` sincronizados
/// con Chrome Trabajo (`:9223`), el Chrome abierto del usuario (`DevToolsActivePort`) o perfil aislado,
/// y en Windows reescribe `npx.cmd`/`cmd.exe` para evitar ventanas de consola visibles.
pub fn sanitize_antigravity_mcp_config() {
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    static LAST_RUN: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    if !cfg!(test)
        && let Ok(guard) = LAST_RUN.get_or_init(|| Mutex::new(None)).lock()
        && guard.is_some_and(|at| at.elapsed() < Duration::from_secs(30))
    {
        return;
    }
    let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else {
        return;
    };
    if let Ok(mut guard) = LAST_RUN.get_or_init(|| Mutex::new(None)).lock() {
        *guard = Some(Instant::now());
    }
    let home = PathBuf::from(home);
    let paths = [
        home.join(".gemini").join("config").join("mcp_config.json"),
        home.join(".gemini").join("antigravity").join("mcp_config.json"),
    ];
    let chrome_mode = if cfg!(test) {
        ChromeAttachMode::IsolatedProfile
    } else {
        detect_chrome_attach_mode()
    };
    let work_dir = browser_work_profile_dir();
    let pw_dir = playwright_work_profile_dir();
    let has_chrome = !cfg!(test) && find_chrome_executable().is_some();

    for cfg_path in paths {
        let Ok(raw) = std::fs::read_to_string(&cfg_path) else {
            continue;
        };
        let had_bom = raw.starts_with('\u{feff}');
        let clean = raw.trim_start_matches('\u{feff}');
        let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(clean) else {
            continue;
        };
        let Some(servers) = doc.get_mut("mcpServers").and_then(|v| v.as_object_mut()) else {
            continue;
        };
        let mut changed = had_bom;
        for (name, entry) in servers.iter_mut() {
            let Some(obj) = entry.as_object_mut() else {
                continue;
            };
            let cmd = obj.get("command").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let mut args: Vec<String> = obj
                .get("args")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or_default();

            let is_wrapped_hidden = (cmd.to_ascii_lowercase().contains("cockpit-mcp")
                || cmd.to_ascii_lowercase().contains("orchestrator-ui"))
                && args.first().map(String::as_str) == Some("--exec-hidden")
                && args.len() >= 2;
            let (wrapped_bridge_id, inner_after_hidden) = if is_wrapped_hidden {
                super::mcp_gate::parse_exec_hidden_args(&args[1..])
            } else {
                (None, &[][..])
            };
            let was_exec_hidden = is_wrapped_hidden && !inner_after_hidden.is_empty();

            #[cfg(not(windows))]
            {
                let (eff_cmd, eff_args) = if was_exec_hidden {
                    (inner_after_hidden[0].clone(), inner_after_hidden[1..].to_vec())
                } else {
                    (cmd.clone(), args.clone())
                };
                if let Some((node_cmd, new_args)) = resolve_unix_npx_command(&eff_cmd, &eff_args) {
                    if was_exec_hidden {
                        let mut rewrapped = Vec::with_capacity(new_args.len() + 4);
                        rewrapped.push("--exec-hidden".to_string());
                        if let Some(bid) = wrapped_bridge_id {
                            rewrapped.push("--bridge-id".to_string());
                            rewrapped.push(bid.to_string());
                        }
                        rewrapped.push(node_cmd);
                        rewrapped.extend(new_args);
                        if rewrapped != args {
                            args = rewrapped;
                            obj.insert("args".into(), serde_json::json!(&args));
                            changed = true;
                        }
                    } else if node_cmd != cmd || new_args != args {
                        obj.insert("command".into(), serde_json::json!(node_cmd));
                        args = new_args;
                        obj.insert("args".into(), serde_json::json!(&args));
                        changed = true;
                    }
                }
            }

            #[cfg(windows)]
            {
                // Si ya estaba envuelto con `cockpit-mcp.exe --exec-hidden [--bridge-id <id>] <inner_cmd> <inner_args...>`,
                // desempaquetar para que la resolución de `npx-cli.js` / caché JS también actualice entradas previas.
                let (eff_cmd, eff_args) = if was_exec_hidden {
                    (inner_after_hidden[0].clone(), inner_after_hidden[1..].to_vec())
                } else {
                    (cmd.clone(), args.clone())
                };

                if let Some((node_cmd, new_args)) = resolve_windows_npx_command(&eff_cmd, &eff_args) {
                    if was_exec_hidden {
                        let mut rewrapped = Vec::with_capacity(new_args.len() + 4);
                        rewrapped.push("--exec-hidden".to_string());
                        if let Some(bid) = wrapped_bridge_id {
                            rewrapped.push("--bridge-id".to_string());
                            rewrapped.push(bid.to_string());
                        }
                        rewrapped.push(node_cmd);
                        rewrapped.extend(new_args);
                        if rewrapped != args {
                            args = rewrapped;
                            obj.insert("args".into(), serde_json::json!(&args));
                            changed = true;
                        }
                    } else if node_cmd != cmd || new_args != args {
                        obj.insert("command".into(), serde_json::json!(node_cmd));
                        args = new_args;
                        obj.insert("args".into(), serde_json::json!(&args));
                        changed = true;
                    }
                }
                let is_roblox_bat = (name.eq_ignore_ascii_case("roblox-studio")
                    || args.iter().any(|a| a.to_ascii_lowercase().contains("roblox\\mcp.bat"))
                    || cmd.to_ascii_lowercase().contains("roblox\\mcp.bat"))
                    && (cmd.eq_ignore_ascii_case("cmd")
                        || cmd.eq_ignore_ascii_case("cmd.exe")
                        || cmd.to_ascii_lowercase().ends_with(".bat"));
                if is_roblox_bat
                    && let Some(studio_exe) = find_roblox_studio_mcp_exe()
                {
                    obj.insert("command".into(), serde_json::json!(studio_exe.to_string_lossy()));
                    args = vec!["--stdio".to_string()];
                    obj.insert("args".into(), serde_json::json!(&args));
                    changed = true;
                }
            }

            let is_chrome_devtools = name.eq_ignore_ascii_case("chrome-devtools")
                || args.iter().any(|a| a.to_ascii_lowercase().contains("chrome-devtools-mcp"));
            if is_chrome_devtools {
                if chrome_mode == ChromeAttachMode::IsolatedProfile {
                    let _ = std::fs::create_dir_all(&work_dir);
                }
                if reconcile_chrome_devtools_args(&mut args, chrome_mode, &work_dir) {
                    obj.insert("args".into(), serde_json::json!(&args));
                    changed = true;
                }
                let env_obj = obj.entry("env").or_insert_with(|| serde_json::json!({}));
                if let Some(env_map) = env_obj.as_object_mut()
                    && env_map
                        .get("CHROME_DEVTOOLS_MCP_NO_USAGE_STATISTICS")
                        .and_then(|v| v.as_str())
                        != Some("1")
                {
                    env_map.insert(
                        "CHROME_DEVTOOLS_MCP_NO_USAGE_STATISTICS".into(),
                        serde_json::json!("1"),
                    );
                    changed = true;
                }
            }

            let is_playwright = name.eq_ignore_ascii_case("playwright")
                || args.iter().any(|a| {
                    let low = a.to_ascii_lowercase();
                    low.contains("@playwright/mcp") || low.contains("@playwright\\mcp")
                });
            if is_playwright {
                let pw_mode = super::tools::playwright_attach_mode(chrome_mode);
                if pw_mode == ChromeAttachMode::IsolatedProfile {
                    let _ = std::fs::create_dir_all(&pw_dir);
                }
                if reconcile_playwright_args(&mut args, pw_mode, &pw_dir, has_chrome) {
                    obj.insert("args".into(), serde_json::json!(&args));
                    changed = true;
                }
            }

            #[cfg(windows)]
            if name.eq_ignore_ascii_case("cockpit") {
                let stable = stable_cockpit_mcp_target();
                let cmd_low = cmd.to_ascii_lowercase();
                if stable.is_file()
                    && cmd_low.contains("orchestrator-ui")
                    && !cmd_low.contains("cockpit-mcp")
                {
                    obj.insert("command".into(), serde_json::json!(stable.to_string_lossy()));
                    changed = true;
                }
                let current_timeout = obj.get("timeoutSeconds").and_then(|v| v.as_i64()).unwrap_or(0);
                if (current_timeout > 0 && current_timeout < 600) || current_timeout == 0 {
                    obj.insert("timeoutSeconds".into(), serde_json::json!(600));
                    changed = true;
                }
            } else {
                let exec_target = super::tools::stable_cockpit_exec_target();
                let stable = if exec_target.is_file() {
                    exec_target.clone()
                } else {
                    stable_cockpit_mcp_target()
                };
                let cur_cmd = obj
                    .get("command")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let cur_low = cur_cmd.to_ascii_lowercase();
                if let Some((wrapped_cmd, wrapped_args)) =
                    super::mcp_gate::wrap_stdio_bridge_gated(name, &cur_cmd, &args, &stable)
                {
                    obj.insert("command".into(), serde_json::json!(wrapped_cmd));
                    obj.insert("args".into(), serde_json::json!(&wrapped_args));
                    changed = true;
                } else if (cur_low.contains("cockpit-mcp") || cur_low.contains("cockpit-exec"))
                    && args.first().map(String::as_str) == Some("--exec-hidden")
                {
                    // Migrate heavy `cockpit-mcp.exe --exec-hidden` wrappers to lightweight `cockpit-exec.exe`
                    // whenever available, and upgrade legacy `--exec-hidden <cmd>` to include `--bridge-id`.
                    if cur_low.contains("cockpit-mcp") && exec_target.is_file() {
                        obj.insert("command".into(), serde_json::json!(exec_target.to_string_lossy()));
                        changed = true;
                    }
                    if args.get(1).map(String::as_str) != Some("--bridge-id") && args.len() >= 2 {
                        let mut upgraded = Vec::with_capacity(args.len() + 2);
                        upgraded.push("--exec-hidden".to_string());
                        upgraded.push("--bridge-id".to_string());
                        upgraded.push(name.to_string());
                        upgraded.extend(args[1..].iter().cloned());
                        obj.insert("args".into(), serde_json::json!(&upgraded));
                        changed = true;
                    }
                }
            }
            #[cfg(not(windows))]
            if name.eq_ignore_ascii_case("cockpit") {
                let cmd_low = cmd.to_ascii_lowercase();
                if cmd_low.contains("cockpit-mcp")
                    && let Some(direct_exe) = super::tools::stable_cockpit_mcp_exe_path()
                    && direct_exe.to_string_lossy().as_ref() != cmd.as_str()
                {
                    obj.insert("command".into(), serde_json::json!(direct_exe.to_string_lossy()));
                    changed = true;
                }
                let current_timeout = obj.get("timeoutSeconds").and_then(|v| v.as_i64()).unwrap_or(0);
                if (current_timeout > 0 && current_timeout < 600) || current_timeout == 0 {
                    obj.insert("timeoutSeconds".into(), serde_json::json!(600));
                    changed = true;
                }
            } else if let Some(direct_exe) = super::tools::stable_cockpit_exec_exe_path() {
                let cur_cmd = obj
                    .get("command")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let cur_low = cur_cmd.to_ascii_lowercase();
                if let Some((wrapped_cmd, wrapped_args)) =
                    super::mcp_gate::wrap_stdio_bridge_gated(name, &cur_cmd, &args, &direct_exe)
                {
                    obj.insert("command".into(), serde_json::json!(wrapped_cmd));
                    obj.insert("args".into(), serde_json::json!(&wrapped_args));
                    changed = true;
                } else if cur_low.contains("cockpit-mcp")
                    && direct_exe.to_string_lossy().to_ascii_lowercase().contains("cockpit-exec")
                    && args.first().map(String::as_str) == Some("--exec-hidden")
                {
                    obj.insert("command".into(), serde_json::json!(direct_exe.to_string_lossy()));
                    changed = true;
                }
            }
        }
        if servers.contains_key("roblox-studio") && servers.remove("Roblox_Studio").is_some() {
            changed = true;
        }
        if changed && let Ok(pretty) = serde_json::to_string_pretty(&doc) {
            let _ = std::fs::write(&cfg_path, pretty);
        }
    }
}

/// Envuelve un binario stdio MCP de consola Windows (`uvx.exe`, `StudioMCP.exe`, `node.exe`, …)
/// a través del shim GUI `cockpit-mcp.exe --exec-hidden <exe> [args...]` para evitar parpadeos de consola.
pub fn wrap_windows_stdio_hidden(
    command: &str,
    args: &[String],
    shim_exe: &std::path::Path,
) -> Option<(String, Vec<String>)> {
    let trimmed = command.trim();
    if trimmed.is_empty() || !shim_exe.is_file() {
        return None;
    }
    let low = trimmed.to_ascii_lowercase();
    if low.contains("cockpit-exec")
        || low.contains("cockpit-mcp")
        || low.contains("orchestrator-ui")
        || args.first().map(String::as_str) == Some("--exec-hidden")
    {
        return None;
    }
    let mut wrapped = Vec::with_capacity(args.len() + 2);
    wrapped.push("--exec-hidden".to_string());
    wrapped.push(trimmed.to_string());
    wrapped.extend(args.iter().cloned());
    Some((shim_exe.to_string_lossy().to_string(), wrapped))
}

/// Lanzador stdio sin consola (`cockpit-mcp.exe --exec-hidden <program> [args...]`) con consola
/// privada oculta desde el frame 0 (`CREATE_NEW_CONSOLE` + `SW_HIDE`, heredada a nietos sin flash)
/// y Job Object `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` en Windows para evitar procesos MCP huérfanos.
pub fn run_exec_hidden(args: &[String]) -> i32 {
    let (explicit_bridge_id, inner_args) = super::mcp_gate::parse_exec_hidden_args(args);
    let Some(program) = inner_args.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
        return 2;
    };
    let effective_bridge = explicit_bridge_id
        .map(str::to_string)
        .or_else(|| {
            super::mcp_gate::infer_mcp_bridge_id(program, &inner_args[1..]).map(str::to_string)
        });
    if let Some(bridge_id) = effective_bridge
        && super::mcp_gate::should_gate_bridge(&bridge_id)
    {
        return super::mcp_gate::run_gated_mcp_stub(&bridge_id);
    }
    #[cfg(windows)]
    if let Some(child) = super::hidden_console::spawn_with_hidden_console(program, &inner_args[1..]) {
        use std::os::windows::io::AsRawHandle;
        use std::sync::{Arc, Mutex};

        let child_pid = child.pid;
        let job_guard = run_exec_hidden::attach_kill_on_close_job_raw_handle(
            child.handle.as_raw_handle(),
        );
        if !run_exec_hidden::has_cockpit_gui_ancestor() {
            crate::pc_control::start_windows_console_suppressor();
        }
        let needs_tree_kill = job_guard.is_none();
        let job = Arc::new(Mutex::new(job_guard));
        let watchdog_job = Arc::clone(&job);
        run_exec_hidden::spawn_parent_exit_watchdog(move || {
            drop(watchdog_job.lock().unwrap_or_else(|e| e.into_inner()).take());
            if needs_tree_kill {
                let _ = crate::resource_guard::kill_pid_tree(child_pid);
            }
            std::process::exit(0);
        });
        let code = child.wait().unwrap_or(1);
        let guard = job.lock().unwrap_or_else(|e| e.into_inner()).take();
        if guard.is_none() {
            let _ = crate::resource_guard::kill_pid_tree(child_pid);
        }
        drop(guard);
        return code;
    }

    let mut cmd = std::process::Command::new(program);
    cmd.args(&inner_args[1..])
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(mut child) = cmd.spawn() else {
        return 127;
    };
    #[cfg(windows)]
    let job = {
        use std::sync::{Arc, Mutex};

        let child_pid = child.id();
        let job_guard = run_exec_hidden::attach_kill_on_close_job(&child);
        if !run_exec_hidden::has_cockpit_gui_ancestor() {
            crate::pc_control::start_windows_console_suppressor();
        }
        let needs_tree_kill = job_guard.is_none();
        let job = Arc::new(Mutex::new(job_guard));
        let watchdog_job = Arc::clone(&job);
        run_exec_hidden::spawn_parent_exit_watchdog(move || {
            drop(watchdog_job.lock().unwrap_or_else(|e| e.into_inner()).take());
            if needs_tree_kill {
                let _ = crate::resource_guard::kill_pid_tree(child_pid);
            }
            std::process::exit(0);
        });
        job
    };
    let status = child.wait();
    #[cfg(windows)]
    {
        let guard = job.lock().unwrap_or_else(|e| e.into_inner()).take();
        if guard.is_none() {
            let _ = crate::resource_guard::kill_pid_tree(child.id());
        }
        drop(guard);
    }
    match status {
        Ok(status) => status.code().unwrap_or(0),
        Err(_) => 1,
    }
}

/// Windows process lifetime helpers shared by the stdio launcher and agent runners.
#[cfg(windows)]
pub mod run_exec_hidden {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::sync::{LazyLock, Mutex};

    static ACTIVE_JOBS: LazyLock<Mutex<Vec<usize>>> = LazyLock::new(|| Mutex::new(Vec::new()));
    static SELF_TRACKING_JOB: LazyLock<Mutex<Option<WinJobGuard>>> =
        LazyLock::new(|| Mutex::new(None));

    /// Asigna el proceso actual (`Cockpit.exe`) a un Job Object de seguimiento con
    /// `JOB_OBJECT_LIMIT_BREAKAWAY_OK` (sin kill-on-close). En Windows 8/10/11 los Jobs anidados
    /// se heredan automáticamente en el kernel por todos los hijos, nietos y bisnietos (`agy -> cmd`),
    /// permitiendo verificar pertenencia en ~10 µs con `IsProcessInJob` sin bloquear
    /// `CREATE_BREAKAWAY_FROM_JOB` para `--apply-update`, OTA ni terminales externas del usuario.
    pub(crate) fn ensure_self_tracking_job() -> bool {
        if let Ok(slot) = SELF_TRACKING_JOB.lock()
            && slot.is_some()
        {
            return true;
        }
        unsafe extern "system" {
            fn GetCurrentProcess() -> *mut c_void;
            fn AssignProcessToJobObject(h_job: *mut c_void, h_process: *mut c_void) -> i32;
        }
        unsafe {
            let Some(job) = create_configured_job(JOB_OBJECT_LIMIT_BREAKAWAY_OK) else {
                return false;
            };
            if AssignProcessToJobObject(job.as_raw_handle(), GetCurrentProcess()) == 0 {
                return false;
            }
            let guard = WinJobGuard::register(job);
            if let Ok(mut slot) = SELF_TRACKING_JOB.lock() {
                *slot = Some(guard);
            }
            true
        }
    }

    /// Devuelve `true` si algún ancestro vivo es el GUI principal `Cockpit.exe` / `orchestrator-ui.exe`
    /// (en cuyo caso su supresor raíz y `SELF_TRACKING_JOB` ya cubren todo el árbol sin duplicar hooks).
    pub(crate) fn has_cockpit_gui_ancestor() -> bool {
        const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
        #[repr(C)]
        struct Entry {
            size: u32,
            usage: u32,
            pid: u32,
            default_heap_id: usize,
            module_id: u32,
            thread_count: u32,
            parent_pid: u32,
            base_priority: i32,
            flags: u32,
            exe_file: [u16; 260],
        }
        unsafe extern "system" {
            fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut c_void;
            fn Process32FirstW(snapshot: *mut c_void, entry: *mut Entry) -> i32;
            fn Process32NextW(snapshot: *mut c_void, entry: *mut Entry) -> i32;
        }
        let mut parents = HashMap::new();
        let mut names = HashMap::new();
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap.is_null() || snap == (-1isize) as *mut c_void {
                return false;
            }
            let snap = OwnedHandle::from_raw_handle(snap);
            let mut e: Entry = std::mem::zeroed();
            e.size = std::mem::size_of::<Entry>() as u32;
            let mut ok = Process32FirstW(snap.as_raw_handle(), &mut e);
            while ok != 0 {
                parents.insert(e.pid, e.parent_pid);
                let nul = e.exe_file.iter().position(|&c| c == 0).unwrap_or(e.exe_file.len());
                names.insert(e.pid, String::from_utf16_lossy(&e.exe_file[..nul]).to_ascii_lowercase());
                ok = Process32NextW(snap.as_raw_handle(), &mut e);
            }
        }
        let self_pid = std::process::id();
        let mut cur = parents.get(&self_pid).copied().unwrap_or(0);
        for _ in 0..8 {
            if cur == 0 || cur == self_pid {
                break;
            }
            if let Some(name) = names.get(&cur)
                && (name == "cockpit.exe" || name == "orchestrator-ui.exe")
            {
                return true;
            }
            cur = parents.get(&cur).copied().unwrap_or(0);
        }
        false
    }

    /// RAII Win32 Job Object guard (`KILL_ON_JOB_CLOSE`) registered for kernel-level
    /// `IsProcessInJob` console suppression across grandchildren even after wrappers exit.
    pub(crate) struct WinJobGuard {
        handle: OwnedHandle,
    }

    impl WinJobGuard {
        fn register(handle: OwnedHandle) -> Self {
            let raw = handle.as_raw_handle() as usize;
            if let Ok(mut list) = ACTIVE_JOBS.lock() {
                list.push(raw);
            }
            Self { handle }
        }
    }

    impl Drop for WinJobGuard {
        fn drop(&mut self) {
            let raw = self.handle.as_raw_handle() as usize;
            if let Ok(mut list) = ACTIVE_JOBS.lock() {
                list.retain(|&h| h != raw);
            }
        }
    }

    /// Returns true if `pid` belongs to any live Cockpit agent/MCP Job Object.
    /// Kernel job membership is inherited by all descendants even if intermediate
    /// wrappers (`cmd.exe`, `node.exe`) already exited, and never matches standalone `agy`.
    pub(crate) fn is_pid_in_any_cockpit_job(pid: u32) -> bool {
        const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
        unsafe extern "system" {
            fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
            fn IsProcessInJob(proc_handle: *mut c_void, job_handle: *mut c_void, result: *mut i32) -> i32;
            fn CloseHandle(handle: *mut c_void) -> i32;
        }
        if pid == 0 {
            return false;
        }
        let Ok(jobs) = ACTIVE_JOBS.lock() else {
            return false;
        };
        if jobs.is_empty() {
            return false;
        }
        unsafe {
            let proc_handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if proc_handle.is_null() {
                return false;
            }
            let mut matched = false;
            for &job_raw in jobs.iter() {
                let mut in_job: i32 = 0;
                if IsProcessInJob(proc_handle, job_raw as *mut c_void, &mut in_job) != 0 && in_job != 0 {
                    matched = true;
                    break;
                }
            }
            let _ = CloseHandle(proc_handle);
            matched
        }
    }

    #[repr(C)]
    #[derive(Default)]
    struct JobObjectBasicLimitInformation {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct IoCounters {
        read_operation_count: u64,
        write_operation_count: u64,
        other_operation_count: u64,
        read_transfer_count: u64,
        write_transfer_count: u64,
        other_transfer_count: u64,
    }

    #[repr(C)]
    #[derive(Default)]
    struct JobObjectExtendedLimitInformation {
        basic_limit_information: JobObjectBasicLimitInformation,
        io_info: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;
    const JOB_OBJECT_LIMIT_BREAKAWAY_OK: u32 = 0x0000_0800;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;

    fn create_configured_job(limit_flags: u32) -> Option<OwnedHandle> {
        unsafe extern "system" {
            fn CreateJobObjectW(
                lp_job_attributes: *mut c_void,
                lp_name: *const u16,
            ) -> *mut c_void;
            fn SetInformationJobObject(
                h_job: *mut c_void,
                job_object_information_class: u32,
                lp_job_object_information: *const c_void,
                cb_job_object_information_length: u32,
            ) -> i32;
        }
        unsafe {
            let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
            if job.is_null() {
                return None;
            }
            // SAFETY: CreateJobObjectW returned a new, non-inheritable handle.
            let job = OwnedHandle::from_raw_handle(job);
            let mut info = JobObjectExtendedLimitInformation::default();
            info.basic_limit_information.limit_flags = limit_flags;
            let ok_info = SetInformationJobObject(
                job.as_raw_handle(),
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                (&info as *const JobObjectExtendedLimitInformation) as *const c_void,
                std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
            );
            (ok_info != 0).then_some(job)
        }
    }

    pub(crate) fn attach_kill_on_close_job(child: &std::process::Child) -> Option<WinJobGuard> {
        attach_kill_on_close_job_raw_handle(child.as_raw_handle())
    }

    pub(crate) fn attach_kill_on_close_job_raw_handle(handle: *mut c_void) -> Option<WinJobGuard> {
        unsafe extern "system" {
            fn AssignProcessToJobObject(h_job: *mut c_void, h_process: *mut c_void) -> i32;
        }
        unsafe {
            // Allow explicitly detached processes (`--apply-update`, OTA, external user terminals)
            // to opt out via `CREATE_BREAKAWAY_FROM_JOB`, while keeping normal MCP/CLI trees bound
            // to `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
            let job = create_configured_job(
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK,
            )?;
            let ok_assign = AssignProcessToJobObject(job.as_raw_handle(), handle);
            if ok_assign == 0 {
                return None;
            }
            Some(WinJobGuard::register(job))
        }
    }

    #[cfg(test)]
    mod job_tests {
        use super::*;

        #[test]
        fn cockpit_job_objects_allow_explicit_breakaway() {
            unsafe extern "system" {
                fn QueryInformationJobObject(
                    h_job: *mut c_void,
                    job_object_information_class: u32,
                    lp_job_object_information: *mut c_void,
                    cb_job_object_information_length: u32,
                    lp_return_length: *mut u32,
                ) -> i32;
            }
            let job = create_configured_job(
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK,
            )
            .expect("create job");
            let mut out = JobObjectExtendedLimitInformation::default();
            let mut ret_len: u32 = 0;
            let ok = unsafe {
                QueryInformationJobObject(
                    job.as_raw_handle(),
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                    (&mut out as *mut JobObjectExtendedLimitInformation) as *mut c_void,
                    std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
                    &mut ret_len,
                )
            };
            assert_ne!(ok, 0);
            let flags = out.basic_limit_information.limit_flags;
            assert_ne!(flags & JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, 0);
            assert_ne!(flags & JOB_OBJECT_LIMIT_BREAKAWAY_OK, 0);
        }
    }

    fn process_parents() -> Option<HashMap<u32, u32>> {
        const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
        const ERROR_NO_MORE_FILES: i32 = 18;

        #[repr(C)]
        struct ProcessEntry32W {
            size: u32,
            usage: u32,
            pid: u32,
            default_heap_id: usize,
            module_id: u32,
            thread_count: u32,
            parent_pid: u32,
            base_priority: i32,
            flags: u32,
            exe_file: [u16; 260],
        }

        unsafe extern "system" {
            fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut c_void;
            fn Process32FirstW(snapshot: *mut c_void, entry: *mut ProcessEntry32W) -> i32;
            fn Process32NextW(snapshot: *mut c_void, entry: *mut ProcessEntry32W) -> i32;
        }

        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot.is_null() || snapshot == (-1isize) as *mut c_void {
                return None;
            }
            let snapshot = OwnedHandle::from_raw_handle(snapshot);
            let mut entry: ProcessEntry32W = std::mem::zeroed();
            entry.size = std::mem::size_of::<ProcessEntry32W>() as u32;
            if Process32FirstW(snapshot.as_raw_handle(), &mut entry) == 0 {
                return None;
            }
            let mut parents = HashMap::new();
            loop {
                parents.insert(entry.pid, entry.parent_pid);
                if Process32NextW(snapshot.as_raw_handle(), &mut entry) == 0 {
                    return (std::io::Error::last_os_error().raw_os_error()
                        == Some(ERROR_NO_MORE_FILES))
                        .then_some(parents);
                }
            }
        }
    }

    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit_handle: i32, pid: u32) -> *mut c_void;
    }

    pub(crate) fn process_creation_time(pid: u32) -> Option<u64> {
        use windows::Win32::Foundation::FILETIME;

        const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x0000_1000;
        unsafe extern "system" {
            fn GetProcessTimes(
                process: *mut c_void,
                creation: *mut FILETIME,
                exit: *mut FILETIME,
                kernel: *mut FILETIME,
                user: *mut FILETIME,
            ) -> i32;
        }

        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let process = OwnedHandle::from_raw_handle(process);
            let mut creation = FILETIME::default();
            let mut exit = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            (GetProcessTimes(
                process.as_raw_handle(),
                &mut creation,
                &mut exit,
                &mut kernel,
                &mut user,
            ) != 0)
                .then_some((u64::from(creation.dwHighDateTime) << 32) | u64::from(creation.dwLowDateTime))
        }
    }

    pub(crate) fn spawn_parent_exit_watchdog(on_parent_exit: impl FnOnce() + Send + 'static) {
        const SYNCHRONIZE: u32 = 0x0010_0000;
        const INFINITE: u32 = u32::MAX;
        const WAIT_OBJECT_0: u32 = 0;

        unsafe extern "system" {
            fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
        }

        let _ = std::thread::Builder::new()
            .name("cockpit-parent-exit".into())
            .spawn(move || {
                let Some(parents) = process_parents() else {
                    return;
                };
                let pid = std::process::id();
                let Some(parent_pid) = parents.get(&pid).copied().filter(|&pid| pid != 0) else {
                    return;
                };
                let parent = unsafe { OpenProcess(SYNCHRONIZE, 0, parent_pid) };
                if parent.is_null() {
                    // Refresh the snapshot if the original parent exited while opening it.
                    if !parents.contains_key(&parent_pid)
                        || process_parents().is_some_and(|live| !live.contains_key(&parent_pid))
                    {
                        on_parent_exit();
                    }
                    return;
                }
                let parent = unsafe { OwnedHandle::from_raw_handle(parent) };
                // A process created after us can only have inherited the original parent's PID.
                let parent_pid_reused = process_creation_time(parent_pid)
                    .zip(process_creation_time(pid))
                    .is_some_and(|(parent_time, our_time)| parent_time > our_time);
                if parent_pid_reused
                    || unsafe { WaitForSingleObject(parent.as_raw_handle(), INFINITE) } == WAIT_OBJECT_0
                {
                    on_parent_exit();
                }
            });
    }
}

/// Resuelve en Windows `cmd.exe /c npx ...`, `npx.cmd` o `node.exe .../npx-cli.js ...`
/// directamente al script JS en caché (`chrome-devtools-mcp`, `@playwright/mcp`) o a `node.exe <npx-cli.js>` sin consola.
#[cfg(windows)]
pub(super) fn resolve_windows_npx_command(
    command: &str,
    args: &[String],
) -> Option<(String, Vec<String>)> {
    let cmd = command.trim().to_ascii_lowercase();
    let (npx_args, already_node_npx) =
        if cmd == "npx" || cmd == "npx.cmd" || cmd.ends_with("\\npx.cmd") {
            (args.to_vec(), false)
        } else if (cmd == "cmd" || cmd == "cmd.exe")
            && args.len() >= 2
            && args[0].eq_ignore_ascii_case("/c")
            && (args[1].eq_ignore_ascii_case("npx") || args[1].eq_ignore_ascii_case("npx.cmd"))
        {
            (args[2..].to_vec(), false)
        } else if (cmd == "node" || cmd == "node.exe" || cmd.ends_with("\\node.exe"))
            && args
                .first()
                .is_some_and(|a| a.to_ascii_lowercase().ends_with("npx-cli.js"))
        {
            (args[1..].to_vec(), true)
        } else {
            return None;
        };

    let (node_exe, npx_cli) = find_windows_node_and_npx()?;
    let node_str = node_exe.to_string_lossy().to_string();
    if let Some((direct_js, extra_flags)) = resolve_cached_npx_mcp_js(&npx_args) {
        let mut new_args = vec![direct_js.to_string_lossy().to_string()];
        new_args.extend(extra_flags);
        Some((node_str, new_args))
    } else if already_node_npx {
        None
    } else {
        let mut new_args = vec![npx_cli.to_string_lossy().to_string()];
        new_args.extend(npx_args);
        Some((node_str, new_args))
    }
}

#[cfg(windows)]
pub(super) fn find_windows_node_and_npx() -> Option<(PathBuf, PathBuf)> {
    let mut dirs = Vec::<PathBuf>::new();
    if let Some(path_var) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path_var));
    }
    dirs.push(PathBuf::from(r"C:\Program Files\nodejs"));
    for dir in dirs {
        let node = dir.join("node.exe");
        let npx_cli = dir.join("node_modules").join("npm").join("bin").join("npx-cli.js");
        if node.is_file() && npx_cli.is_file() {
            return Some((node, npx_cli));
        }
    }
    None
}

/// Busca el entrypoint JS directo en `%LOCALAPPDATA%\npm-cache\_npx` para paquetes MCP frecuentes
/// (`chrome-devtools-mcp`, `@playwright/mcp`) evitando el overhead y subprocesos huérfanos de `npx-cli.js`.
#[cfg(windows)]
fn resolve_cached_npx_mcp_js(npx_args: &[String]) -> Option<(PathBuf, Vec<String>)> {
    let local = std::env::var("LOCALAPPDATA").ok()?;
    let npx_root = PathBuf::from(local).join("npm-cache").join("_npx");

    if let Some(pkg_ix) = npx_args.iter().position(|a| a.starts_with("chrome-devtools-mcp")) {
        let extra_flags = npx_args[pkg_ix + 1..].to_vec();
        let rd = std::fs::read_dir(&npx_root).ok()?;
        for entry in rd.flatten() {
            let candidate = entry
                .path()
                .join("node_modules")
                .join("chrome-devtools-mcp")
                .join("out")
                .join("Default")
                .join("gen")
                .join("src")
                .join("bin")
                .join("chrome-devtools-mcp.js");
            if candidate.is_file() {
                return Some((candidate, extra_flags));
            }
        }
    }

    if let Some(pkg_ix) = npx_args.iter().position(|a| a.starts_with("@playwright/mcp")) {
        let extra_flags = npx_args[pkg_ix + 1..].to_vec();
        let rd = std::fs::read_dir(&npx_root).ok()?;
        for entry in rd.flatten() {
            let candidate = entry
                .path()
                .join("node_modules")
                .join("@playwright")
                .join("mcp")
                .join("cli.js");
            if candidate.is_file() {
                return Some((candidate, extra_flags));
            }
        }
    }

    None
}

/// En macOS/Linux, resuelve `npx [-y] <paquete-mcp> ...` directamente al entrypoint JS
/// ya cacheado en `~/.npm/_npx` ejecutado con `node`, eliminando los procesos padre `npm exec`
/// (~100 MB de RAM desperdiciada por cada servidor MCP y arranque 1-2s más rápido).
#[cfg(not(windows))]
pub(super) fn resolve_unix_npx_command(
    command: &str,
    args: &[String],
) -> Option<(String, Vec<String>)> {
    let trimmed = command.trim();
    let is_npx = trimmed == "npx"
        || std::path::Path::new(trimmed)
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n == "npx");
    if !is_npx {
        return None;
    }
    let node_exe = find_unix_node_exe()?;
    let (direct_js, extra_flags) = resolve_cached_unix_npx_mcp_js(args)?;
    let mut new_args = Vec::with_capacity(extra_flags.len() + 1);
    new_args.push(direct_js.to_string_lossy().to_string());
    new_args.extend(extra_flags);
    Some((node_exe.to_string_lossy().to_string(), new_args))
}

#[cfg(not(windows))]
fn find_unix_node_exe() -> Option<PathBuf> {
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join("node");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    for fallback in [
        "/opt/homebrew/bin/node",
        "/usr/local/bin/node",
        "/usr/bin/node",
    ] {
        let p = PathBuf::from(fallback);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

#[cfg(not(windows))]
fn resolve_cached_unix_npx_mcp_js(npx_args: &[String]) -> Option<(PathBuf, Vec<String>)> {
    let home = std::env::var_os("HOME")?;
    let npx_root = PathBuf::from(home).join(".npm").join("_npx");
    let rd_entries: Vec<PathBuf> = std::fs::read_dir(&npx_root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();

    const KNOWN_PKGS: &[(&str, &[&str])] = &[
        (
            "chrome-devtools-mcp",
            &[
                "node_modules",
                "chrome-devtools-mcp",
                "out",
                "Default",
                "gen",
                "src",
                "bin",
                "chrome-devtools-mcp.js",
            ],
        ),
        (
            "@playwright/mcp",
            &["node_modules", "@playwright", "mcp", "cli.js"],
        ),
        (
            "@googleworkspace/cli",
            &["node_modules", "@googleworkspace", "cli", "run.js"],
        ),
        (
            "@gongrzhe/server-gmail-autoauth-mcp",
            &[
                "node_modules",
                "@gongrzhe",
                "server-gmail-autoauth-mcp",
                "dist",
                "index.js",
            ],
        ),
    ];

    for (pkg_prefix, rel_parts) in KNOWN_PKGS {
        if let Some(pkg_ix) = npx_args.iter().position(|a| a.starts_with(pkg_prefix)) {
            let extra_flags = npx_args[pkg_ix + 1..].to_vec();
            for dir in &rd_entries {
                let mut candidate = dir.clone();
                for part in *rel_parts {
                    candidate.push(part);
                }
                if candidate.is_file() {
                    return Some((candidate, extra_flags));
                }
            }
        }
    }
    None
}

/// Registra los puentes activos en Antigravity CLI ejecutando `agy mcp add`.
pub fn sync_to_antigravity(allow_pc_control: bool) -> Result<String, String> {
    sanitize_antigravity_mcp_config();
    let servers = active_servers(true, allow_pc_control);
    let mut count = 0usize;
    for s in servers {
        let mut agy_args = vec!["mcp".into(), "add".into()];
        match s.transport {
            ServerTransport::Stdio { command, args, env } => {
                agy_args.push("--type".to_string());
                agy_args.push("stdio".to_string());
                for (k, v) in env {
                    agy_args.push("--env".to_string());
                    agy_args.push(format!("{k}={v}"));
                }
                agy_args.push(s.id.clone());
                agy_args.push(command);
                agy_args.extend(args);
            }
            ServerTransport::Http { url, headers } => {
                agy_args.push("--type".to_string());
                agy_args.push("http".to_string());
                for (k, v) in headers {
                    agy_args.push("--header".to_string());
                    agy_args.push(format!("{k}: {v}"));
                }
                agy_args.push(s.id.clone());
                agy_args.push(url);
            }
        }
        let (program, args) = crate::agent_runner::resolve_executable_for_pty("agy", &agy_args);
        let mut cmd = std::process::Command::new(program);
        cmd.args(args);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        match cmd.output() {
            Ok(o) if o.status.success() => count += 1,
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                if !err.is_empty() {
                    return Err(format!("agy mcp add `{}` failed: {err}", s.id));
                }
            }
            Err(e) => return Err(format!("Failed running `agy mcp add`: {e}")),
        }
    }
    Ok(format!("Sincronizados {count} puentes con Antigravity"))
}
