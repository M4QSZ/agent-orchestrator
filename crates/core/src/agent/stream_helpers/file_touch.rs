use super::*;

fn build_code_diff_snippet(obj: &serde_json::Map<String, serde_json::Value>) -> Option<String> {
    let old_txt = ["old_string", "oldString", "target", "TargetContent"]
        .iter()
        .find_map(|k| obj.get(*k).and_then(|v| v.as_str()))
        .filter(|s| !s.is_empty());
    let new_txt = ["new_string", "newString", "replacement", "ReplacementContent"]
        .iter()
        .find_map(|k| obj.get(*k).and_then(|v| v.as_str()));

    if let (Some(old), Some(new)) = (old_txt, new_txt) {
        let mut out = String::new();
        out.push_str(&clip_lines_preview(old, "- ", 14));
        if !new.is_empty() {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&clip_lines_preview(new, "+ ", 18));
        }
        return (!out.is_empty()).then_some(out);
    }

    if let Some(patch) = [
        "patch",
        "diff",
        "CodeContent",
        "content",
        "new_string",
        "replacement",
    ]
    .iter()
    .find_map(|k| obj.get(*k).and_then(|v| v.as_str()))
    .filter(|s| !s.trim().is_empty())
    {
        return Some(clip_lines_preview(patch, "", 24));
    }
    if let Some(first_edit) = obj
        .get("edits")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|v| v.as_object())
    {
        return build_code_diff_snippet(first_edit);
    }
    None
}

fn extract_file_touch_event_direct(
    agent_id: AgentId,
    tool_name: &str,
    input: &serde_json::Value,
    timestamp: DateTime<Utc>,
) -> Option<AgentEvent> {
    let obj = input.as_object()?;
    let bare = short_tool_name(tool_name);
    let is_modify = matches!(
        bare.as_str(),
        "edit"
            | "multiedit"
            | "write"
            | "patch"
            | "apply_patch"
            | "fs_patch"
            | "replace_file_content"
            | "multi_replace_file_content"
            | "write_to_file"
    ) || (bare.contains("patch") || bare.contains("write") || bare.contains("edit"));

    let is_read = !is_modify
        && (matches!(
            bare.as_str(),
            "read"
                | "view_file"
                | "read_file"
                | "grep"
                | "grep_search"
                | "glob"
                | "find_by_name"
                | "ls"
                | "list_dir"
                | "fs_read_range"
                | "fs_search"
                | "fs_tree"
        ) || bare.contains("read")
            || bare.contains("search")
            || bare.contains("glob")
            || bare.contains("grep"));

    if !is_modify && !is_read {
        return None;
    }

    let path = [
        "file_path",
        "filePath",
        "path",
        "Path",
        "AbsolutePath",
        "TargetFile",
        "DirectoryPath",
        "SearchDirectory",
    ]
    .iter()
    .find_map(|k| obj.get(*k).and_then(|v| v.as_str()))
    .map(str::trim)
    .filter(|s| !s.is_empty())
    .or_else(|| {
        obj.get("pattern")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    })?
    .to_string();

    let snippet = if is_modify {
        build_code_diff_snippet(obj)
    } else {
        None
    };

    Some(AgentEvent::FileTouched {
        agent_id,
        path,
        modified: is_modify,
        snippet,
        timestamp,
    })
}

pub(in crate::agent) fn extract_file_touch_events(
    agent_id: AgentId,
    tool_name: &str,
    input: Option<&serde_json::Value>,
    timestamp: DateTime<Utc>,
) -> Vec<AgentEvent> {
    let Some(val) = input else {
        return Vec::new();
    };
    unwrap_mcp_tool_invocations(tool_name, val)
        .into_iter()
        .filter_map(|(inner_tool, inner_input)| {
            extract_file_touch_event_direct(agent_id, &inner_tool, &inner_input, timestamp)
        })
        .collect()
}

pub(in crate::agent) fn extract_file_touch_event(
    agent_id: AgentId,
    tool_name: &str,
    input: Option<&serde_json::Value>,
    timestamp: DateTime<Utc>,
) -> Option<AgentEvent> {
    let events = extract_file_touch_events(agent_id, tool_name, input, timestamp);
    if let Some(mod_ev) = events
        .iter()
        .find(|ev| matches!(ev, AgentEvent::FileTouched { modified: true, .. }))
    {
        return Some(mod_ev.clone());
    }
    events.into_iter().next()
}
