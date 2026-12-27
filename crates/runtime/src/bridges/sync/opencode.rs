use super::*;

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
pub(in crate::bridges) fn sync_opencode_config_mcp(servers: &[ServerSpec], previous: &[ServerSpec]) {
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
