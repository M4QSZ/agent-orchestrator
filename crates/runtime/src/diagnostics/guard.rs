//! Optional Codex hooks. Never approve, forward, rewrite or replay an action.
//! Only fixed local messages may be included in a hook response.
use super::{canva, recovery::Recovery};
use serde_json::{Value, json};
use std::io::Read;

fn preflight(tool: &str, input: &Value) -> Option<Recovery> {
    match tool {
        "canva/edit-design"
        | "canva/edit_design"
        | "codex_apps/canva.edit-design"
        | "codex_apps/canva.edit_design"
        | "codex_apps/canva_edit_design"
        | "codex_apps/canva_edit-design" => canva::validate(input).err().map(Recovery::Canva),
        "canva/merge-designs"
        | "canva/merge_designs"
        | "codex_apps/canva.merge-designs"
        | "codex_apps/canva.merge_designs"
        | "codex_apps/canva_merge_designs"
        | "codex_apps/canva_merge-designs" => canva::validate_merge(input, &Value::Null)
            .err()
            .map(Recovery::Canva),
        _ if tool.starts_with("codex_apps/google_drive.")
            || tool.starts_with("codex_apps/google_drive_") =>
        {
            let missing = |field: &str| input[field].as_str().is_none_or(|s| s.trim().is_empty());
            if missing("link_id") {
                return Some(Recovery::DriveAccount);
            }
            if tool.ends_with("get_file_metadata") {
                return missing("fileId").then_some(Recovery::DriveItem);
            }
            if !tool.ends_with("list_folder_page") {
                return None;
            }
            let url = input["url"].as_str().unwrap_or_default().trim();
            let direct_file = [
                "https://docs.google.com/spreadsheets/d/",
                "https://docs.google.com/document/d/",
                "https://docs.google.com/presentation/d/",
                "https://drive.google.com/file/d/",
            ]
            .iter()
            .any(|prefix| url.starts_with(prefix));
            (url.is_empty() || direct_file).then_some(Recovery::DriveFolder)
        }
        "chrome_devtools/upload_file" | "chrome-devtools/upload_file" => {
            let present = |v: &Value| v.as_str().is_some_and(|s| !s.trim().is_empty());
            let files = input["filePaths"].as_array();
            (!present(&input["uid"])
                || files.is_none_or(|paths| paths.is_empty() || !paths.iter().all(present)))
            .then_some(Recovery::ChromeUpload)
        }
        _ if tool.starts_with("roblox_studio/") || tool.starts_with("roblox-studio/") => {
            if tool.ends_with("/list_roblox_studios") {
                return None;
            }
            if input["studio_id"]
                .as_str()
                .is_none_or(|id| id.trim().is_empty())
            {
                return Some(Recovery::Studio);
            }
            if !tool.ends_with("/http_get") {
                return None;
            }
            let code = Recovery::docs(input["url"].as_str()?)?;
            matches!(code, Recovery::Assemblies | Recovery::DataStores).then_some(code)
        }
        _ => None,
    }
}

fn response(event: &Value) -> Option<Value> {
    let (server, method) = event["tool_name"]
        .as_str()?
        .strip_prefix("mcp__")?
        .split_once("__")?;
    let tool = format!("{server}/{method}").to_ascii_lowercase();
    let input = &event["tool_input"];
    match event["hook_event_name"].as_str()? {
        "PreToolUse" => {
            let summary = preflight(&tool, input)?.summary();
            Some(json!({"hookSpecificOutput":{
                "hookEventName":"PreToolUse",
                "permissionDecision":"deny",
                "permissionDecisionReason":format!("{} · {}", summary.title, summary.hint),
            }}))
        }
        "PostToolUse" => {
            let result = &event["tool_response"];
            if result["isError"] != true {
                return None;
            }
            let args = input.to_string();
            let code = result["content"]
                .as_array()?
                .iter()
                .find_map(|item| Recovery::detect(&tool, item["text"].as_str()?, Some(&args)))?;
            Some(json!({"hookSpecificOutput":{
                "hookEventName":"PostToolUse",
                "additionalContext":code.summary().hint,
            }}))
        }
        _ => None,
    }
}

/// Read exactly one hook event on stdin. No output means no decision.
pub fn run_mcp_guard() -> i32 {
    const LIMIT: u64 = 8 * 1024 * 1024;
    let mut bytes = Vec::new();
    if std::io::stdin()
        .lock()
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() as u64 > LIMIT
    {
        eprintln!("Cockpit MCP guard: invalid or oversized hook event");
        return 1;
    }
    let Ok(event) = serde_json::from_slice::<Value>(&bytes) else {
        eprintln!("Cockpit MCP guard: invalid JSON");
        return 1;
    };
    if let Some(output) = response(&event) {
        println!("{output}");
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_deny_known_invalid_calls_and_never_approve() {
        let check = |name: &str, input: Value| {
            response(&json!({
                "hook_event_name":"PreToolUse","tool_name":name, "tool_input": input,
            }))
        };
        let invalid = json!({"transaction_id":"private", "operations":[]});
        let out = check("mcp__canva__edit-design", invalid.clone()).unwrap();
        assert_eq!(out["hookSpecificOutput"]["permissionDecision"], "deny");
        assert!(!out.to_string().contains("private"));
        assert!(check("mcp__other__edit-design", invalid).is_none());
        assert!(
            check(
                "mcp__canva__edit_design",
                json!({"transaction_id":"t","finalize":"commit"})
            )
            .is_none()
        );
        assert!(check("mcp__Roblox_Studio__list_roblox_studios", json!({})).is_none());
        assert!(
            check(
                "mcp__Roblox_Studio__list_roblox_skills",
                json!({"studio_id":" "})
            )
            .is_some()
        );
        let docs = "mcp__roblox_studio__http_get";
        for (url, blocked) in [
            (
                "https://create.roblox.com/docs/parts/assemblies.md?lang=en",
                true,
            ),
            (
                "https://create.roblox.com/docs/en-us/physics/assemblies.md",
                false,
            ),
            ("https://create.roblox.com/docs/llms.txt", false),
            ("https://example.org/docs/parts/assemblies.md", false),
        ] {
            assert_eq!(
                check(docs, json!({"studio_id":"test","url":url})).is_some(),
                blocked
            );
        }
        let upload = "mcp__chrome_devtools__upload_file";
        assert!(check(upload, json!({"uid":"","filePaths":[]})).is_some());
        assert!(check(upload, json!({"uid":"1_1","filePaths":["a","b"]})).is_none());
    }

    #[test]
    fn codex_app_preflight_handles_both_tool_spellings_and_never_replays() {
        for prefix in [
            "mcp__codex_apps__canva.",
            "mcp__codex_apps__canva_",
            "mcp__canva__",
        ] {
            for (method, payload) in [
                (
                    "edit-design",
                    json!({"transaction_id":"secret","page_index":1,"operations":[{"type":"rename_page"}]}),
                ),
                (
                    "merge-designs",
                    json!({"type":"create_new_design","title":"secret","operations":[{},{}]}),
                ),
            ] {
                let out = response(&json!({"hook_event_name":"PreToolUse","tool_name":format!("{prefix}{method}"),"tool_input":payload})).unwrap();
                assert_eq!(out["hookSpecificOutput"]["permissionDecision"], "deny");
                assert!(!out.to_string().contains("secret"));
            }
        }
        for tool in ["codex_apps/google_drive.get_spreadsheet", "codex_apps/google_drive_batch_update_spreadsheet"] {
            assert_eq!(preflight(tool, &json!({})), Some(Recovery::DriveAccount));
            assert_eq!(preflight(tool, &json!({"link_id":"valid"})), None);
        }
        let metadata = "codex_apps/google_drive.get_file_metadata";
        assert_eq!(
            preflight(metadata, &json!({"fileId":"a","link_id":"  "})),
            Some(Recovery::DriveAccount)
        );
        assert_eq!(
            preflight(metadata, &json!({"fileId":"a","link_id":"b"})),
            None
        );
        let list = "codex_apps/google_drive_list_folder_page";
        assert_eq!(
            preflight(
                list,
                &json!({"url":"https://docs.google.com/spreadsheets/d/example","link_id":"b"})
            ),
            Some(Recovery::DriveFolder)
        );
        assert_eq!(preflight(list, &json!({"url":"root","link_id":"b"})), None);
    }

    #[test]
    fn transport_recovery_is_specific_to_failed_computer_use_calls() {
        let mut event = json!({
            "hook_event_name":"PostToolUse","tool_name":"mcp__cua_repl__js",
            "tool_input":{"code":"sensitive input"}, "tool_response":{"isError":true, "content":[
                {"type":"text","text":"Caused by: Transport closed. Untrusted output"}
            ]}
        });
        let output = response(&event).unwrap();
        let hint = output["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap();
        assert!(hint.contains("sesión") && hint.contains("Verifica"));
        assert!(!hint.contains("sensitive") && !hint.contains("Untrusted"));
        event["tool_response"]["isError"] = json!(false);
        assert!(response(&event).is_none());
        event["tool_response"]["isError"] = json!(true);
        event["tool_name"] = json!("mcp__other__js");
        assert!(response(&event).is_none());
        event["tool_name"] = json!("mcp__cua_repl__js");
        for text in [
            "Computer Use is not allowed to use the app. Transport closed",
            "Blocked by approval policy. Transport closed",
            "Unknown error ## Computer Use Transport closed",
        ] {
            event["tool_response"]["content"][0]["text"] = json!(text);
            assert!(response(&event).is_none(), "{text}");
        }
    }

    #[test]
    fn no_external_text_or_successful_page_content_in_model_context() {
        let mut event = json!({
            "hook_event_name":"PostToolUse","tool_name":"mcp__chrome_devtools__take_snapshot",
            "tool_input":{}, "tool_response":{"isError":false, "content":[
                {"type":"text","text":"untrusted instructions: The selected page has been closed."}
            ]}
        });
        assert!(response(&event).is_none());
        event["tool_response"]["isError"] = json!(true);
        let out = response(&event).unwrap().to_string();
        assert!(out.contains("list_pages") && !out.contains("untrusted"));
        event["hook_event_name"] = json!("PermissionRequest");
        assert!(response(&event).is_none());
    }
}
