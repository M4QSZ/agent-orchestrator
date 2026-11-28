//! TOON (Token-Oriented Object Notation) encoder for compact LLM tool outputs.
//! Encodes uniform arrays of JSON objects as compact tabular blocks (`[N]{k1,k2}:`),
//! objects as clean indented `key: value` lines without braces/quotes, and primitives as scalars.

use serde_json::{Map, Value};

/// Encodes any `serde_json::Value` into compact TOON format.
pub fn encode_json_to_toon(val: &Value) -> String {
    let mut out = String::new();
    encode_value(val, 0, &mut out);
    out
}

/// Encodes a named table directly into compact TOON tabular format (`name[N]{h1,h2}:`).
pub fn encode_table(name: &str, headers: &[&str], rows: &[Vec<String>]) -> String {
    let mut out = format!("{name}[{}]{{{}}}:\n", rows.len(), headers.join(","));
    for row in rows {
        out.push_str("  ");
        for (idx, cell) in row.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push_str(&format_string(cell, true));
        }
        out.push('\n');
    }
    out.trim_end().to_string()
}

fn is_scalar(val: &Value) -> bool {
    matches!(
        val,
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_)
    )
}

fn format_scalar(val: &Value, in_table: bool) -> String {
    match val {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => format_string(s, in_table),
        _ => val.to_string(),
    }
}

fn format_string(s: &str, in_table: bool) -> String {
    let needs_quotes = s.is_empty()
        || s.contains('\n')
        || s.contains('\r')
        || s.starts_with(' ')
        || s.ends_with(' ')
        || (in_table && (s.contains(',') || s.contains('"')));
    if needs_quotes {
        let escaped = s
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\r', "\\r");
        format!("\"{escaped}\"")
    } else {
        s.to_string()
    }
}

/// Checks if `items` is a non-empty uniform array of flat JSON objects with identical keys
/// and scalar values, returning the ordered list of keys if so.
fn uniform_object_keys(items: &[Value]) -> Option<Vec<&str>> {
    let first = items.first()?.as_object()?;
    if first.is_empty() {
        return None;
    }
    let keys: Vec<&str> = first.keys().map(String::as_str).collect();
    for item in items {
        let obj = item.as_object()?;
        if obj.len() != keys.len() {
            return None;
        }
        for k in &keys {
            let v = obj.get(*k)?;
            if !is_scalar(v) {
                return None;
            }
        }
    }
    Some(keys)
}

fn push_indent(out: &mut String, indent: usize) {
    for _ in 0..indent {
        out.push_str("  ");
    }
}

fn encode_value(val: &Value, indent: usize, out: &mut String) {
    match val {
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {
            out.push_str(&format_scalar(val, false));
        }
        Value::Object(map) => encode_object(map, indent, out),
        Value::Array(items) => encode_array(None, items, indent, out),
    }
}

fn encode_object(map: &Map<String, Value>, indent: usize, out: &mut String) {
    if map.is_empty() {
        push_indent(out, indent);
        out.push_str("{}");
        return;
    }
    for (idx, (key, val)) in map.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        match val {
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {
                push_indent(out, indent);
                out.push_str(key);
                out.push_str(": ");
                out.push_str(&format_scalar(val, false));
            }
            Value::Object(child) => {
                push_indent(out, indent);
                if child.is_empty() {
                    out.push_str(key);
                    out.push_str(": {}");
                } else {
                    out.push_str(key);
                    out.push_str(":\n");
                    encode_object(child, indent + 1, out);
                }
            }
            Value::Array(items) => {
                encode_array(Some(key), items, indent, out);
            }
        }
    }
}

fn encode_array(key: Option<&str>, items: &[Value], indent: usize, out: &mut String) {
    push_indent(out, indent);
    if items.is_empty() {
        if let Some(k) = key {
            out.push_str(k);
            out.push_str("[0]:");
        } else {
            out.push_str("[0]:");
        }
        return;
    }

    // 1. Uniform array of flat objects -> compact tabular header `[N]{k1,k2}:`
    if let Some(keys) = uniform_object_keys(items) {
        if let Some(k) = key {
            out.push_str(k);
        }
        out.push('[');
        out.push_str(&items.len().to_string());
        out.push_str("]{");
        out.push_str(&keys.join(","));
        out.push_str("}:");
        for item in items {
            out.push('\n');
            push_indent(out, indent + 1);
            let obj = item.as_object().expect("verified uniform object");
            for (c_idx, col) in keys.iter().enumerate() {
                if c_idx > 0 {
                    out.push(',');
                }
                out.push_str(&format_scalar(&obj[*col], true));
            }
        }
        return;
    }

    // 2. Array of primitives -> single-line comma-separated `[N]: v1,v2,...`
    if items.iter().all(is_scalar) {
        if let Some(k) = key {
            out.push_str(k);
        }
        out.push('[');
        out.push_str(&items.len().to_string());
        out.push_str("]: ");
        for (idx, item) in items.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push_str(&format_scalar(item, true));
        }
        return;
    }

    // 3. Mixed or nested array -> indented list items
    if let Some(k) = key {
        out.push_str(k);
    }
    out.push('[');
    out.push_str(&items.len().to_string());
    out.push_str("]:");
    for item in items {
        out.push('\n');
        match item {
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {
                push_indent(out, indent + 1);
                out.push_str("- ");
                out.push_str(&format_scalar(item, false));
            }
            Value::Object(obj) => {
                if obj.is_empty() {
                    push_indent(out, indent + 1);
                    out.push_str("- {}");
                } else {
                    let mut first = true;
                    for (k, v) in obj {
                        if first {
                            push_indent(out, indent + 1);
                            out.push_str("- ");
                            first = false;
                        } else {
                            out.push('\n');
                            push_indent(out, indent + 2);
                        }
                        if is_scalar(v) {
                            out.push_str(k);
                            out.push_str(": ");
                            out.push_str(&format_scalar(v, false));
                        } else if let Value::Object(sub) = v {
                            if sub.is_empty() {
                                out.push_str(k);
                                out.push_str(": {}");
                            } else {
                                out.push_str(k);
                                out.push_str(":\n");
                                encode_object(sub, indent + 3, out);
                            }
                        } else if let Value::Array(sub) = v {
                            out.push_str(k);
                            out.push_str(":\n");
                            encode_array(None, sub, indent + 3, out);
                        }
                    }
                }
            }
            Value::Array(sub) => {
                push_indent(out, indent + 1);
                out.push_str("-\n");
                encode_array(None, sub, indent + 2, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn encodes_uniform_object_array_as_compact_table() {
        let data = json!([
            {"a": 1, "b": "x"},
            {"a": 2, "b": "y"}
        ]);
        let toon = encode_json_to_toon(&data);
        assert_eq!(toon, "[2]{a,b}:\n  1,x\n  2,y");

        let pretty = serde_json::to_string_pretty(&data).unwrap();
        assert!(
            toon.len() < pretty.len(),
            "expected TOON ({} bytes) < pretty JSON ({} bytes)",
            toon.len(),
            pretty.len()
        );
    }

    #[test]
    fn encodes_nested_objects_and_tables_shorter_than_pretty_json() {
        let data = json!({
            "status": "ok",
            "count": 3,
            "models": [
                {"id": "deepseek-v4.1-flash-free", "cost": 0, "tier": "free"},
                {"id": "gpt-6-luna", "cost": 1, "tier": "plus"},
                {"id": "claude-sonnet-5-5", "cost": 2, "tier": "pro"}
            ],
            "meta": {
                "cached": true,
                "tags": ["fast", "local"]
            }
        });
        let toon = encode_json_to_toon(&data);
        assert!(toon.contains("status: ok"));
        assert!(toon.contains("count: 3"));
        assert!(toon.contains("models[3]{cost,id,tier}:") || toon.contains("models[3]{id,cost,tier}:"));
        assert!(toon.contains("cached: true"));
        assert!(toon.contains("tags[2]: fast,local"));
        assert!(!toon.contains('{') || toon.contains("models[3]{"));

        let pretty = serde_json::to_string_pretty(&data).unwrap();
        assert!(
            toon.len() < pretty.len(),
            "expected TOON ({} bytes) < pretty JSON ({} bytes)",
            toon.len(),
            pretty.len()
        );
    }

    #[test]
    fn encodes_primitives_compactly() {
        assert_eq!(encode_json_to_toon(&json!(null)), "null");
        assert_eq!(encode_json_to_toon(&json!(true)), "true");
        assert_eq!(encode_json_to_toon(&json!(42)), "42");
        assert_eq!(encode_json_to_toon(&json!("hello")), "hello");
    }

    #[test]
    fn quotes_tabular_cells_containing_commas() {
        let data = json!([
            {"name": "Smith, Jane", "role": "dev"},
            {"name": "Doe", "role": "ops"}
        ]);
        let toon = encode_json_to_toon(&data);
        assert_eq!(toon, "[2]{name,role}:\n  \"Smith, Jane\",dev\n  Doe,ops");
    }
}
