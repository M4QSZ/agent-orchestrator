//! Minimal read-only stdio adapter. Current gws no longer implements "gws mcp".
use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const LIMIT: usize = 1024 * 1024;
const TOOLS: [(&str, &str, &str); 5] = [
    ("gws_drive_list", "Find Drive files by name", "query"),
    (
        "gws_gmail_search",
        "Find Gmail message IDs using Gmail search syntax",
        "query",
    ),
    (
        "gws_calendar_list",
        "Find events in the primary calendar",
        "query",
    ),
    ("gws_doc_read", "Read a Google document by ID", "id"),
    (
        "gws_sheet_info",
        "Read workbook and tab metadata by spreadsheet ID",
        "id",
    ),
];

fn plan(name: &str, args: &Value) -> Result<(&'static [&'static str], Value), &'static str> {
    let &(_, _, key) = TOOLS.iter().find(|t| t.0 == name).ok_or("Unknown tool")?;
    let fields = args.as_object().ok_or("Expected arguments")?;
    if fields.len() != 1 {
        return Err("Expected one argument");
    }
    let value = args[key]
        .as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= 512 && !s.chars().any(char::is_control))
        .ok_or("Invalid argument")?;
    if key == "id"
        && !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err("Invalid Google ID");
    }
    Ok(match name {
        "gws_drive_list" => (
            &["drive", "files", "list"],
            json!({"q":format!("trashed = false and name contains '{}'",value.replace('\\',"\\\\").replace('\'',"\\'")),"pageSize":20,"fields":"files(id,name,mimeType,webViewLink)"}),
        ),
        "gws_gmail_search" => (
            &["gmail", "users", "messages", "list"],
            json!({"userId":"me","q":value,"maxResults":20}),
        ),
        "gws_calendar_list" => (
            &["calendar", "events", "list"],
            json!({"calendarId":"primary","q":value,"maxResults":20,"fields":"items(id,summary,start,end,htmlLink)"}),
        ),
        "gws_doc_read" => (
            &["docs", "documents", "get"],
            json!({"documentId":value,"fields":"title,body(content(paragraph(elements(textRun(content)))))"}),
        ),
        "gws_sheet_info" => (
            &["sheets", "spreadsheets", "get"],
            json!({"spreadsheetId":value,"fields":"spreadsheetId,properties(title),sheets(properties)"}),
        ),
        _ => return Err("Unknown tool"),
    })
}

fn execute(name: &str, args: &Value) -> Result<String, &'static str> {
    let (method, params) = plan(name, args)?;
    let path = crate::cli_catalog::gws_path().ok_or("Install @googleworkspace/cli")?;
    let mut cmd = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd
        .args(method)
        .arg("--params")
        .arg(params.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Cannot start gws")?;
    let stdout = child.stdout.take().ok_or("Cannot read gws")?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        stdout
            .take((LIMIT + 1) as u64)
            .read_to_end(&mut buf)
            .map(|_| buf)
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return Err("gws failed. Check gws auth status and Google API access."),
            Ok(None) if start.elapsed() < Duration::from_secs(25) => {
                std::thread::sleep(Duration::from_millis(30))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("gws timeout");
            }
        }
    }
    let bytes = reader
        .join()
        .ok()
        .and_then(Result::ok)
        .ok_or("Cannot read gws")?;
    if bytes.len() > LIMIT {
        return Err("Result exceeds 1 MiB");
    }
    let data: Value = serde_json::from_slice(&bytes).map_err(|_| "Invalid gws response")?;
    if data.get("error").is_some() {
        return Err("Check gws auth status and Google API access.");
    }
    Ok(data.to_string())
}

fn reply(r: &Value) -> Option<Value> {
    let id = r.get("id")?;
    let result = match r["method"].as_str()? {
        "initialize" => {
            json!({"protocolVersion":r["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"),"capabilities":{"tools":{}},"serverInfo":{"name":"cockpit-gws","version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        "tools/list" => {
            json!({"tools":TOOLS.iter().map(|&(name,desc,key)|json!({"name":name,"description":desc,"annotations":{"readOnlyHint":true},"inputSchema":{"type":"object","properties":{(key):{"type":"string","minLength":1,"maxLength":512}},"required":[key],"additionalProperties":false}})).collect::<Vec<_>>()})
        }
        "tools/call" => {
            let p = &r["params"];
            let response = execute(p["name"].as_str().unwrap_or(""), &p["arguments"]);
            json!({"isError":response.is_err(),"content":[{"type":"text","text":response.unwrap_or_else(str::to_owned)}]})
        }
        _ => {
            return Some(
                json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not found"}}),
            );
        }
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

pub fn run() {
    let mut input = std::io::stdin().lock();
    let mut out = std::io::stdout().lock();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match input
            .by_ref()
            .take((LIMIT + 1) as u64)
            .read_until(b'\n', &mut buf)
        {
            Ok(n) if n > 0 && n <= LIMIT => {}
            _ => break,
        }
        let result = match serde_json::from_slice(&buf) {
            Ok(r) => reply(&r),
            Err(_) => Some(
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}),
            ),
        };
        if let Some(r) = result
            && (writeln!(out, "{r}").is_err() || out.flush().is_err())
        {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_scoped_reads() {
        assert!(plan("gws_drive_delete", &json!({"id":"1"})).is_err());
        assert!(plan("gws_sheet_info", &json!({"id":"../bad"})).is_err());
        assert!(plan("gws_gmail_search", &json!({"query":"test","send":true})).is_err());
        let (method, params) = plan("gws_drive_list", &json!({"query":"O'Brien"})).unwrap();
        assert_eq!(method, ["drive", "files", "list"]);
        assert_eq!(params["q"], "trashed = false and name contains 'O\\'Brien'");
        for (tool, _, key) in TOOLS {
            assert!(plan(tool, &json!({(key):"demo"})).is_ok());
        }
    }
    #[test]
    fn read_only_discovery_is_offline() {
        assert!(reply(&json!({"method":"notifications/initialized"})).is_none());
        let v = reply(&json!({"id":2,"method":"tools/list"})).unwrap();
        let rows = v["result"]["tools"].as_array().unwrap();
        assert_eq!(rows.len(), 5);
        assert!(
            rows.iter()
                .all(|t| t["annotations"]["readOnlyHint"] == true)
        );
    }
}
