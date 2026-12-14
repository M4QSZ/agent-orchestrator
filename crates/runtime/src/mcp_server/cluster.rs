//! Small local MCP surface. Cluster holds the active session and performs every access check.
//! Never accept a hostname, file path, account or SQL statement from the caller.
use super::*;
use std::{
    fs,
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    time::Duration,
};

pub(super) fn definition() -> Value {
    json!({
        "name":"cluster",
        "description":"Cluster. Lists return rows, next offset. Tasks [id,title,stage,due,project], chats/projects [id,name], messages (chat id) or comments (task id) [id,author,text]. Comments include task stage. Use project for create/filter. Restore needs folder.",
        "inputSchema":{"type":"object","required":["action"],"additionalProperties":false,"properties":{
            "action":{"type":"string","enum":["projects","tasks","chats","task","messages","comments","members","create","edit","priority","stage","star","unstar","archive","trash","restore","new_project"]},
            "id":{"type":"integer"},"project":{"type":"integer"},"title":{"type":"string"},"notes":{"type":"string"},
            "due":{"type":"string","description":"YYYY-MM-DD"},"assignees":{"type":"array","items":{"type":"string"}},
            "priority":{"type":"string","enum":["none","low","medium","high"]},
            "stage":{"type":"string","enum":["todo","doing","done"]},"kind":{"type":"string","enum":["task","chat"]},
            "folder":{"type":"string","enum":["active","starred","archive","trash"]},"q":{"type":"string"},
            "limit":{"type":"integer","minimum":1,"maximum":50},"offset":{"type":"integer","minimum":0}
        }}
    })
}

pub(super) fn read_only(args: &Value) -> bool {
    matches!(
        args["action"].as_str(),
        Some("tasks" | "projects" | "chats" | "task" | "messages" | "comments" | "members")
    )
}

pub(super) fn invoke(args: &Value) -> Value {
    let path = crate::skills::app_data_dir().join("cluster-link-v1");
    let Ok(config) = fs::read_to_string(path) else {
        return err_text("Cluster > Profile > Messages > Cluster MCP > Connect Cockpit".into());
    };
    match exchange(&config, args) {
        Ok(value) => match value["error"].as_str() {
            Some(e) => err_text(e.to_owned()),
            None => ok_text(value.to_string()),
        },
        Err(e) => err_text(format!(
            "Cluster: {e}. Check connection and task state before retrying."
        )),
    }
}
fn exchange(config: &str, args: &Value) -> Result<Value, String> {
    let (port, key) = config.split_once(' ').ok_or("invalid endpoint")?;
    let address = SocketAddr::from((
        [127, 0, 0, 1],
        port.parse::<u16>().map_err(|_| "invalid endpoint")?,
    ));
    if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("invalid session".into());
    }
    let bytes = format!("{key} {args}\n");
    if bytes.len() > 16_384 {
        return Err("input too large".into());
    }
    let mut tcp =
        TcpStream::connect_timeout(&address, Duration::from_secs(1)).map_err(|_| "offline")?;
    tcp.set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|_| "socket")?;
    tcp.set_read_timeout(Some(Duration::from_secs(7)))
        .map_err(|_| "socket")?;
    tcp.write_all(bytes.as_bytes())
        .map_err(|_| "write failed")?;
    let mut output = Vec::new();
    tcp.take(65_537)
        .read_to_end(&mut output)
        .map_err(|_| "timeout")?;
    if output.len() > 65_536 {
        return Err("response too large".into());
    }
    serde_json::from_slice(&output).map_err(|_| "session closed".into())
}

/// Formats a compact checklist (`☐ En curso...` / `☑ Completado...`) suitable for
/// syncing task progress to Cluster's local bridge without verbose payloads.
pub fn format_compact_checklist<S: AsRef<str>>(
    items: &[(S, orchestrator_core::TaskStatus)],
) -> String {
    use orchestrator_core::TaskStatus;
    items
        .iter()
        .filter_map(|(title, status)| {
            let clean = title.as_ref().trim();
            if clean.is_empty() {
                return None;
            }
            let prefix = match status {
                TaskStatus::Completed => "☑ Completado:",
                TaskStatus::InProgress => "☐ En curso:",
                TaskStatus::Reopened => "☐ Reabierto:",
                TaskStatus::Blocked => "☐ Bloqueado:",
                TaskStatus::Pending => "☐ Pendiente:",
            };
            Some(format!("{prefix} {clean}"))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Flattens a `TaskPlan` (leaf tasks) into a compact checklist string for Cluster sync.
pub fn format_plan_compact_checklist(plan: &orchestrator_core::TaskPlan) -> String {
    let mut leaves: Vec<(String, orchestrator_core::TaskStatus)> = Vec::new();
    fn collect(
        nodes: &[orchestrator_core::TaskNode],
        out: &mut Vec<(String, orchestrator_core::TaskStatus)>,
    ) {
        for n in nodes {
            if n.children.is_empty() {
                out.push((n.title.clone(), n.status));
            } else {
                collect(&n.children, out);
            }
        }
    }
    collect(&plan.tasks, &mut leaves);
    format_compact_checklist(&leaves)
}

fn sync_checklist_with_config(
    config: &str,
    cluster_task_id: u64,
    checklist: &str,
) -> Result<Value, String> {
    if checklist.trim().is_empty() {
        return Ok(json!({"skipped": true}));
    }
    let payload = json!({
        "action": "edit",
        "id": cluster_task_id,
        "notes": checklist,
    });
    exchange(config, &payload)
}

/// Non-blocking, best-effort sync of a task checklist to Cluster's local bridge when a
/// `cluster_task_id` is linked. Silently does nothing when Cluster is not linked or offline.
pub fn sync_checklist_to_cluster_async(cluster_task_id: u64, checklist: String) {
    if checklist.trim().is_empty() || cluster_task_id == 0 {
        return;
    }
    let path = crate::skills::app_data_dir().join("cluster-link-v1");
    let Ok(config) = fs::read_to_string(path) else {
        return;
    };
    let _ = std::thread::Builder::new()
        .name("cluster-checklist-sync".into())
        .spawn(move || {
            let _ = sync_checklist_with_config(&config, cluster_task_id, &checklist);
        });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_queries_in_read_mode() {
        let actions = definition()["inputSchema"]["properties"]["action"]["enum"].clone();
        for a in ["tasks", "task", "messages", "comments", "projects", "chats", "members"] {
            assert!(actions.as_array().unwrap().contains(&json!(a)));
            assert!(super::super::dispatch::is_readonly_allowed_tool(
                "cluster",
                &json!({"action":a})
            ));
        }
        for a in [
            "create",
            "edit",
            "trash",
            "priority",
            "stage",
            "archive",
            "star",
            "unstar",
            "restore",
            "new_project",
            "unknown",
            "",
        ] {
            assert!(!super::super::dispatch::is_readonly_allowed_tool(
                "cluster",
                &json!({"action":a})
            ));
        }
    }
    #[test]
    fn remote_agents_cannot_reach_cluster_even_inside_a_batch() {
        super::super::dispatch::with_remote_run_for_test(true, || {
            let args = json!({"action":"tasks"});
            let result = dispatch_tool_with_depth("cluster", &args, true, 0);
            assert_eq!(result["isError"], true);
            let batch = json!({"steps":[{"tool":"cluster","args":args}]});
            let result = dispatch_tool_with_depth("cockpit_batch", &batch, true, 0);
            assert!(result.to_string().contains("no autorizada"));
        });
    }

    #[test]
    fn exchange_is_bounded_and_local() {
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let key = "d".repeat(64);
        let endpoint = format!("{} {key}", socket.local_addr().unwrap().port());
        assert!(exchange(&endpoint, &json!({"q":"x".repeat(16_384)})).is_err());
        assert!(exchange("http://host key", &json!({})).is_err());
        let worker = std::thread::spawn(move || {
            let (mut stream, _) = socket.accept().unwrap();
            let mut buf = String::new();
            std::io::BufReader::new(&stream)
                .read_line(&mut buf)
                .unwrap();
            assert_eq!(buf, format!("{key} {{\"action\":\"tasks\"}}\n"));
            stream.write_all(br#"{"rows":[[2,"Test"]]}"#).unwrap();
        });
        let rv = exchange(&endpoint, &json!({"action":"tasks"})).unwrap();
        assert_eq!(rv["rows"][0][0], 2);
        worker.join().unwrap();
    }

    #[test]
    fn formats_compact_checklist_and_forwards_to_cluster_bridge() {
        use orchestrator_core::TaskStatus;
        let text = format_compact_checklist(&[
            ("Diseñar arquitectura", TaskStatus::Completed),
            ("Conectar puente local", TaskStatus::InProgress),
            ("Correr pruebas", TaskStatus::Pending),
        ]);
        assert_eq!(
            text,
            "☑ Completado: Diseñar arquitectura\n☐ En curso: Conectar puente local\n☐ Pendiente: Correr pruebas"
        );

        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let key = "e".repeat(64);
        let endpoint = format!("{} {key}", socket.local_addr().unwrap().port());
        let expected_notes = text.clone();
        let worker = std::thread::spawn(move || {
            let (mut stream, _) = socket.accept().unwrap();
            let mut buf = String::new();
            std::io::BufReader::new(&stream)
                .read_line(&mut buf)
                .unwrap();
            let (_, json_part) = buf.trim().split_once(' ').unwrap();
            let parsed: Value = serde_json::from_str(json_part).unwrap();
            assert_eq!(parsed["action"], "edit");
            assert_eq!(parsed["id"], 42);
            assert_eq!(parsed["notes"], expected_notes);
            stream.write_all(br#"{"ok":true}"#).unwrap();
        });
        let resp = sync_checklist_with_config(&endpoint, 42, &text).unwrap();
        assert_eq!(resp["ok"], true);
        worker.join().unwrap();
    }
}
