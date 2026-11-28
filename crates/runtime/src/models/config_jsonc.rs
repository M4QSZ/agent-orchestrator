//! Lectura de proveedores conectados de OpenCode desde `auth.json`, `account.json` y `opencode.jsonc`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub(super) fn strip_jsonc(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    let mut quoted = false;
    while let Some(ch) = chars.next() {
        match ch {
            '\\' if quoted => {
                out.push(ch);
                if let Some(escaped) = chars.next() {
                    out.push(escaped);
                }
            }
            '"' => {
                quoted = !quoted;
                out.push(ch);
            }
            '/' if !quoted && chars.peek() == Some(&'/') => {
                for comment in chars.by_ref() {
                    if comment == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            '/' if !quoted && chars.peek() == Some(&'*') => {
                chars.next();
                out.push(' ');
                while let Some(comment) = chars.next() {
                    if comment == '*' && chars.peek() == Some(&'/') {
                        chars.next();
                        break;
                    }
                    if comment == '\n' {
                        out.push('\n');
                    }
                }
            }
            _ => out.push(ch),
        }
    }
    out
}

pub(super) fn strip_trailing_commas(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    let mut quoted = false;
    while let Some(ch) = chars.next() {
        match ch {
            '\\' if quoted => {
                out.push(ch);
                if let Some(escaped) = chars.next() {
                    out.push(escaped);
                }
            }
            '"' => {
                quoted = !quoted;
                out.push(ch);
            }
            ',' if !quoted
                && matches!(
                    chars.clone().find(|ch| !ch.is_whitespace()),
                    Some('}' | ']')
                ) => {}
            _ => out.push(ch),
        }
    }
    out
}

fn resolved_config_value(mut value: &str) -> bool {
    if value.trim().is_empty() {
        return false;
    }
    while let Some((_, reference)) = value.split_once("{env:") {
        let Some((name, rest)) = reference.split_once('}') else {
            return false;
        };
        if name.is_empty() || !std::env::var_os(name).is_some_and(|value| !value.is_empty()) {
            return false;
        }
        value = rest;
    }
    true
}

pub(super) fn parse_provider_config(raw: &str) -> Vec<String> {
    let json = strip_trailing_commas(&strip_jsonc(raw.trim_start_matches('\u{feff}')));
    let Ok(config) = serde_json::from_str::<serde_json::Value>(&json) else {
        return Vec::new();
    };
    let Some(providers) = config.get("provider").and_then(serde_json::Value::as_object) else {
        return Vec::new();
    };
    providers
        .iter()
        .filter_map(|(id, provider)| {
            let options = provider.get("options")?.as_object()?;
            let base_url = options.get("baseURL").and_then(serde_json::Value::as_str);
            let has_route = match options.get("apiKey") {
                Some(key) => {
                    key.as_str().is_some_and(resolved_config_value)
                        && base_url.is_none_or(resolved_config_value)
                }
                None => base_url.is_some_and(resolved_config_value),
            };
            has_route.then(|| id.clone())
        })
        .collect()
}

/// Lee los proveedores conectados de OpenCode usando el directorio home y `OPENCODE_CONFIG_DIR`.
pub(crate) fn read_opencode_connected_providers() -> Vec<String> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    let config_dir = std::env::var_os("OPENCODE_CONFIG_DIR").filter(|value| !value.is_empty());
    read_opencode_providers(home.as_deref(), config_dir.as_deref().map(Path::new))
}

/// Inspecciona `auth.json`, `account.json` y `opencode.jsonc`/`opencode.json` en las rutas dadas.
pub(crate) fn read_opencode_providers(
    home: Option<&Path>,
    config_dir: Option<&Path>,
) -> Vec<String> {
    let mut set = BTreeSet::new();
    if let Some(home) = home {
        let share = home.join(".local").join("share").join("opencode");
        if let Ok(raw) = std::fs::read_to_string(share.join("auth.json"))
            && let Ok(serde_json::Value::Object(map)) = serde_json::from_str(&raw)
        {
            set.extend(map.into_iter().map(|(id, _)| id));
        }
        if let Ok(raw) = std::fs::read_to_string(share.join("account.json"))
            && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
            && let Some(accs) = val.get("accounts").and_then(|v| v.as_object())
        {
            for entry in accs.values() {
                if let Some(id) = entry.get("serviceID").and_then(|v| v.as_str()) {
                    set.insert(id.to_string());
                }
            }
        }
    }
    let config_dir = config_dir
        .map(Path::to_path_buf)
        .or_else(|| home.map(|home| home.join(".config").join("opencode")));
    if let Some(dir) = config_dir {
        for file in ["opencode.jsonc", "opencode.json"] {
            if let Ok(raw) = std::fs::read_to_string(dir.join(file)) {
                set.extend(parse_provider_config(&raw));
            }
        }
    }
    set.retain(|id| !id.trim().is_empty() && !id.eq_ignore_ascii_case("github-models"));
    set.into_iter().collect()
}
