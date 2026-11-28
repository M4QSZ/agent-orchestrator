//! Etiquetas legibles en español para actividad de herramientas y resúmenes compactos de rutas.

pub(super) fn compact_path_for_summary(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.chars().count() <= 72 {
        return trimmed.to_string();
    }
    let norm = trimmed.replace('\\', "/");
    let parts: Vec<&str> = norm.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() >= 2 {
        let mut tail = parts[parts.len() - 1].to_string();
        for seg in parts[..parts.len() - 1].iter().rev().take(2) {
            let candidate = format!("{seg}/{tail}");
            if candidate.chars().count() <= 68 {
                tail = candidate;
            } else {
                break;
            }
        }
        return tail;
    }
    trimmed.chars().take(72).collect()
}

pub(super) fn summarize_tool_input(input: Option<&serde_json::Value>) -> Option<String> {
    let obj = input?.as_object()?;
    if let Some(tname) = obj
        .get("ToolName")
        .or_else(|| obj.get("tool_name"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let server = obj
            .get("ServerName")
            .or_else(|| obj.get("server_name"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let head = match server {
            Some(srv) => format!("{srv}/{tname}"),
            None => tname.to_string(),
        };
        let nested = obj
            .get("Arguments")
            .or_else(|| obj.get("arguments"))
            .and_then(|v| summarize_tool_input(Some(v)));
        return Some(match nested {
            Some(arg_hint) if !arg_hint.is_empty() => format!("{head} · {arg_hint}"),
            _ => head,
        });
    }
    for key in [
        "toolSummary",
        "command",
        "CommandLine",
        "Command",
        "file_path",
        "filePath",
        "path",
        "Path",
        "AbsolutePath",
        "TargetFile",
        "DirectoryPath",
        "SearchDirectory",
        "pattern",
        "query",
        "Query",
        "url",
        "skill",
        "Action",
        "action",
        "description",
        "Description",
    ] {
        if let Some(val) = obj.get(key).and_then(|v| v.as_str())
            && !val.trim().is_empty()
        {
            let is_path_key = matches!(
                key,
                "file_path"
                    | "filePath"
                    | "path"
                    | "Path"
                    | "AbsolutePath"
                    | "TargetFile"
                    | "DirectoryPath"
                    | "SearchDirectory"
            );
            let clean = if is_path_key {
                compact_path_for_summary(val)
            } else {
                val.trim()
                    .lines()
                    .next()
                    .unwrap_or(val.trim())
                    .chars()
                    .take(72)
                    .collect()
            };
            return Some(clean);
        }
    }
    None
}

fn strip_tool_state_suffix(raw: &str) -> &str {
    let mut s = raw.trim();
    for suffix in [
        " (ACTIVE)",
        " (PENDING)",
        " (RUNNING)",
        " (DONE)",
        " (COMPLETED)",
        " (IN_PROGRESS)",
    ] {
        if let Some(stripped) = s.strip_suffix(suffix) {
            s = stripped.trim();
        }
    }
    s
}

/// Genera una etiqueta concisa en español para mostrar la actividad de una herramienta en la UI.
pub fn friendly_activity(tool: &str, summary: &str) -> String {
    let clean_tool = tool.trim();
    let lower = clean_tool.to_ascii_lowercase();
    let bare = lower
        .rsplit('/')
        .next()
        .unwrap_or(&lower)
        .rsplit("__")
        .next()
        .unwrap_or(&lower);
    let summary_stripped = strip_tool_state_suffix(summary);
    let summary_low = summary_stripped.to_ascii_lowercase();

    let verb = if lower.contains("delegate") || lower.contains("subagent") || bare == "swarm" {
        "Subagente"
    } else if bare == "update_steps" || bare == "cockpit_tasks" || bare == "todowrite" {
        "Plan"
    } else if bare == "manage_task" || summary_low == "manage_task" {
        "Tarea"
    } else if bare.starts_with("pc_") {
        "Control PC"
    } else if lower.contains("roblox") {
        "Roblox"
    } else if lower.contains("blender") {
        "Blender"
    } else if lower.contains("chrome") {
        "Navegador"
    } else if lower.contains("read")
        || lower.contains("search")
        || lower.contains("glob")
        || lower.contains("grep")
        || lower.contains("skeleton")
        || lower.contains("fast_context")
        || lower.contains("fs_tree")
        || lower.starts_with("list_")
        || lower.starts_with("inspect_")
        || lower.starts_with("get_")
    {
        "Analizando"
    } else if lower.contains("edit") || lower.contains("write") || lower.contains("patch") {
        "Editando"
    } else if lower.contains("bash")
        || lower.contains("shell")
        || lower.contains("command")
        || lower.contains("exec")
    {
        "Ejecutando"
    } else if lower.contains("checkpoint") {
        "Punto de restauración"
    } else if bare == "call_mcp_tool" || summary_low == "call_mcp_tool" {
        "Herramienta"
    } else {
        "Paso"
    };

    let value = serde_json::from_str::<serde_json::Value>(summary_stripped).ok();
    let extracted = value.as_ref().and_then(|v| {
        summarize_tool_input(Some(v)).or_else(|| {
            ["command", "file_path", "path", "description", "task"]
                .into_iter()
                .find_map(|key| v.get(key).and_then(|v| v.as_str()).map(String::from))
        })
    });
    let detail_raw = extracted.as_deref().unwrap_or(summary_stripped);
    let detail_line = strip_tool_state_suffix(detail_raw.lines().next().unwrap_or(detail_raw));
    let detail_human = match detail_line.to_ascii_lowercase().as_str() {
        "" => match bare {
            "call_mcp_tool" => "herramienta MCP",
            "manage_task" => "estado de proceso",
            "update_steps" => "actualizando lista",
            "list_resources" => "recursos MCP",
            _ if !clean_tool.is_empty() && !clean_tool.eq_ignore_ascii_case("tool") => clean_tool,
            _ => "",
        },
        "call_mcp_tool" => "herramienta MCP",
        "manage_task" => "estado de proceso",
        "update_steps" => "actualizando lista",
        _ => detail_line,
    };

    if detail_human.is_empty() {
        verb.to_string()
    } else {
        format!(
            "{verb} · {}",
            detail_human.chars().take(140).collect::<String>()
        )
    }
}
