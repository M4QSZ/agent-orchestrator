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
}
