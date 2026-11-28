//! Parseo de respuestas de inspección (`inspect_instance`) de Roblox Studio.

use serde_json::Value;

use super::parse_tree::extract_json_slice;
use super::types::RobloxNodeInspect;

const PRIORITY_PROPS: &[&str] = &[
    "CFrame.Position",
    "Position",
    "Size",
    "Anchored",
    "CanCollide",
    "Transparency",
    "Material",
    "Color",
    "Enabled",
    "Disabled",
    "Text",
    "Value",
    "MeshId",
    "TextureID",
    "SoundId",
];

fn value_to_short_str(v: &Value) -> String {
    match v {
        Value::String(s) => {
            if s.chars().count() > 48 {
                format!("{}…", s.chars().take(48).collect::<String>())
            } else {
                s.clone()
            }
        }
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::Null => "nil".into(),
        other => {
            let s = other.to_string();
            if s.chars().count() > 48 {
                format!("{}…", s.chars().take(48).collect::<String>())
            } else {
                s
            }
        }
    }
}

/// Parsea el JSON de `inspect_instance` priorizando propiedades geométricas y visuales clave.
pub fn parse_inspect_payload(raw: &str) -> Result<RobloxNodeInspect, String> {
    let slice = extract_json_slice(raw, false).unwrap_or(raw.trim());
    let doc: Value = serde_json::from_str(slice)
        .map_err(|e| format!("JSON inválido en inspect_instance: {e}"))?;
    let entry = doc
        .get("matches")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .unwrap_or(&doc);
    let name = entry
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let class_name = entry
        .get("className")
        .and_then(Value::as_str)
        .unwrap_or("Instance")
        .to_string();
    let path = entry
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or(&name)
        .to_string();

    let mut properties = Vec::new();
    if let Some(map) = entry.get("properties").and_then(Value::as_object) {
        for &p in PRIORITY_PROPS {
            if let Some(v) = map.get(p) {
                properties.push((p.to_string(), value_to_short_str(v)));
            }
        }
        if properties.len() < 8 {
            let mut rest: Vec<(&String, &Value)> = map
                .iter()
                .filter(|(k, _)| !PRIORITY_PROPS.contains(&k.as_str()))
                .collect();
            rest.sort_by(|a, b| a.0.cmp(b.0));
            for (k, v) in rest.into_iter().take(8 - properties.len()) {
                properties.push((k.clone(), value_to_short_str(v)));
            }
        }
    }

    let mut attributes = Vec::new();
    if let Some(map) = entry.get("attributes").and_then(Value::as_object) {
        let mut pairs: Vec<(&String, &Value)> = map.iter().collect();
        pairs.sort_by(|a, b| a.0.cmp(b.0));
        for (k, v) in pairs {
            attributes.push((k.clone(), value_to_short_str(v)));
        }
    }

    let children_count = entry
        .get("children")
        .and_then(|c| c.get("childrenCount"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let total_descendants = entry
        .get("children")
        .and_then(|c| c.get("totalDescendants"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;

    Ok(RobloxNodeInspect {
        name,
        class_name,
        path,
        properties,
        attributes,
        tags: Vec::new(),
        children_count,
        total_descendants,
    })
}
