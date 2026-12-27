use super::*;

pub(super) struct StepMemory {
    pub(in crate::mcp_server) id: String,
    pub(in crate::mcp_server) text: String,
    pub(in crate::mcp_server) parsed: Option<Value>,
    pub(in crate::mcp_server) is_err: bool,
}

impl StepMemory {
    fn resolve_path(&self, path: &[&str]) -> Option<Value> {
        if path.is_empty() {
            return Some(
                self.parsed
                    .clone()
                    .unwrap_or_else(|| Value::String(self.text.clone())),
            );
        }
        // Allow optional `.result.` prefix (e.g. `$0.result.id` or `$0.id`).
        let effective = if path.first() == Some(&"result") {
            &path[1..]
        } else {
            path
        };
        if effective.is_empty() {
            return Some(
                self.parsed
                    .clone()
                    .unwrap_or_else(|| Value::String(self.text.clone())),
            );
        }
        if effective == ["text"] {
            return Some(Value::String(self.text.clone()));
        }
        if effective == ["ok"] {
            return Some(Value::Bool(!self.is_err));
        }
        let mut cur = self.parsed.as_ref()?;
        for seg in effective {
            if let Ok(idx) = seg.parse::<usize>()
                && let Some(arr) = cur.as_array()
            {
                cur = arr.get(idx)?;
            } else {
                cur = cur.get(*seg)?;
            }
        }
        Some(cur.clone())
    }
}

fn lookup_step_ref(expr: &str, history: &[StepMemory]) -> Option<Value> {
    let clean = expr
        .trim()
        .trim_start_matches('$')
        .trim_start_matches('{')
        .trim_end_matches('}');
    if clean.is_empty() {
        return None;
    }
    let parts: Vec<&str> = clean.split('.').filter(|s| !s.is_empty()).collect();
    let head = *parts.first()?;
    let tail = &parts[1..];
    let step = if head == "prev" {
        history.last()?
    } else if let Ok(idx) = head.parse::<usize>() {
        history.get(idx)?
    } else {
        history.iter().rev().find(|s| !s.id.is_empty() && s.id == head)?
    };
    step.resolve_path(tail)
}

pub(super) fn value_to_inline_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn interpolate_string_refs(s: &str, history: &[StepMemory]) -> Value {
    if history.is_empty() || !s.contains('$') {
        return Value::String(s.to_string());
    }
    let trimmed = s.trim();
    // Exact full-token ref preserves native JSON type (int/bool/array/object/string).
    if trimmed.starts_with('$')
        && !trimmed.contains(char::is_whitespace)
        && trimmed.matches('$').count() == 1
        && let Some(val) = lookup_step_ref(trimmed, history)
    {
        return val;
    }
    // Inline template interpolation for `$prev.foo`, `$0.result.id`, `${step1.path}`.
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'$' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                if let Some(rel_end) = s[i + 2..].find('}') {
                    let token = &s[i + 2..i + 2 + rel_end];
                    if let Some(val) = lookup_step_ref(token, history) {
                        out.push_str(&value_to_inline_str(&val));
                        i = i + 2 + rel_end + 1;
                        continue;
                    }
                }
            } else {
                let start = i + 1;
                let mut end = start;
                while end < bytes.len() {
                    let b = bytes[end];
                    if b.is_ascii_alphanumeric() || b == b'_' || b == b'.' || b == b'-' {
                        end += 1;
                    } else {
                        break;
                    }
                }
                while end > start && bytes[end - 1] == b'.' {
                    end -= 1;
                }
                if end > start {
                    let token = &s[start..end];
                    if let Some(val) = lookup_step_ref(token, history) {
                        out.push_str(&value_to_inline_str(&val));
                        i = end;
                        continue;
                    }
                }
            }
        }
        let ch = s[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    Value::String(out)
}

pub(super) fn resolve_args_refs(val: &Value, history: &[StepMemory]) -> Value {
    match val {
        Value::String(s) => interpolate_string_refs(s, history),
        Value::Array(arr) => Value::Array(arr.iter().map(|v| resolve_args_refs(v, history)).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), resolve_args_refs(v, history)))
                .collect(),
        ),
        other => other.clone(),
    }
}
