//! Gestión de sesión JSON-RPC persistente por stdio contra `StudioMCP.exe --stdio`.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn validate_target(name: &str, arguments: &Value) -> Result<(), String> {
    if name != "list_roblox_studios"
        && arguments["studio_id"].as_str().is_none_or(|id| id.trim().is_empty())
    {
        return Err("Falta studio_id. Consulta list_roblox_studios y selecciona el lugar correcto.".into());
    }
    Ok(())
}

#[test]
fn studio_calls_require_a_target_except_discovery() {
    assert!(validate_target("list_roblox_studios", &json!({})).is_ok());
    for name in ["get_best_practices", "list_roblox_skills", "execute_luau"] {
        for args in [json!({}), json!({"studio_id":"  "}), json!({"studio_id":null})] {
            assert!(validate_target(name, &args).is_err());
        }
        assert!(validate_target(name, &json!({"studio_id":"demo"})).is_ok());
    }
}

pub(super) const RPC_TIMEOUT: Duration = Duration::from_secs(8);

pub(super) struct StudioMcpSession {
    child: Child,
    #[cfg(windows)]
    job_guard: Option<crate::bridges::run_exec_hidden::WinJobGuard>,
    stdin: ChildStdin,
    lines_rx: Receiver<String>,
    next_id: u64,
}

impl Drop for StudioMcpSession {
    fn drop(&mut self) {
        #[cfg(windows)]
        if let Some(job_guard) = self.job_guard.take() {
            drop(job_guard);
        } else {
            let _ = crate::resource_guard::kill_pid_tree(self.child.id());
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl StudioMcpSession {
    fn spawn() -> Result<Self, String> {
        let exe = crate::bridges::find_roblox_studio_mcp_exe().ok_or_else(|| {
            "No se encontró StudioMCP. Instala o abre Roblox Studio.".to_string()
        })?;
        let mut cmd = Command::new(&exe);
        cmd.arg("--stdio")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("No se pudo lanzar StudioMCP: {e}"))?;
        #[cfg(windows)]
        let job_guard = crate::bridges::run_exec_hidden::attach_kill_on_close_job(&child);
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "StudioMCP sin stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "StudioMCP sin stdout".to_string())?;
        let (tx, rx) = mpsc::channel::<String>();
        let mut session = Self {
            child,
            #[cfg(windows)]
            job_guard,
            stdin,
            lines_rx: rx,
            next_id: 1,
        };
        std::thread::Builder::new()
            .name("cockpit-roblox-explorer-mcp".into())
            .spawn(move || {
                let reader = BufReader::new(stdout);
                for line in reader.lines().map_while(Result::ok) {
                    if tx.send(line).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| format!("No se pudo iniciar lector StudioMCP: {e}"))?;

        session.initialize()?;
        Ok(session)
    }

    fn send_json(&mut self, msg: &Value) -> Result<(), String> {
        let mut raw = serde_json::to_string(msg).map_err(|e| e.to_string())?;
        raw.push('\n');
        self.stdin
            .write_all(raw.as_bytes())
            .and_then(|_| self.stdin.flush())
            .map_err(|e| format!("Error enviando a StudioMCP: {e}"))
    }

    fn read_response_for(&mut self, expected_id: u64, timeout: Duration) -> Result<Value, String> {
        let deadline = Instant::now() + timeout;
        loop {
            let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
                return Err("Timeout esperando respuesta de Roblox Studio MCP".into());
            };
            let line = self
                .lines_rx
                .recv_timeout(rem)
                .map_err(|_| "StudioMCP cerró la conexión o excedió el tiempo".to_string())?;
            let trimmed = line.trim();
            if trimmed.is_empty() || !trimmed.starts_with('{') {
                continue;
            }
            let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };
            if val.get("id").and_then(Value::as_u64) == Some(expected_id) {
                if let Some(err) = val.get("error") {
                    let msg = err
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("Error JSON-RPC de StudioMCP");
                    return Err(msg.to_string());
                }
                return Ok(val.get("result").cloned().unwrap_or(Value::Null));
            }
        }
    }

    fn initialize(&mut self) -> Result<(), String> {
        let id = self.next_id;
        self.next_id += 1;
        self.send_json(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "cockpit-roblox-explorer", "version": "0.1.0" }
            }
        }))?;
        let _ = self.read_response_for(id, RPC_TIMEOUT)?;
        self.send_json(&json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized",
            "params": {}
        }))
    }

    pub(super) fn call_tool_text(&mut self, name: &str, arguments: Value) -> Result<String, String> {
        self.call_tool_text_timeout(name, arguments, RPC_TIMEOUT)
    }

    pub(super) fn call_tool_text_timeout(
        &mut self,
        name: &str,
        arguments: Value,
        timeout: Duration,
    ) -> Result<String, String> {
        validate_target(name, &arguments)?;
        let id = self.next_id;
        self.next_id += 1;
        self.send_json(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": name, "arguments": arguments }
        }))?;
        let result = self.read_response_for(id, timeout)?;
        let is_err = result
            .get("isError")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let text = result
            .get("content")
            .and_then(Value::as_array)
            .and_then(|arr| {
                let joined = arr
                    .iter()
                    .filter_map(|item| item.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("\n");
                (!joined.is_empty()).then_some(joined)
            })
            .unwrap_or_default();
        if is_err {
            return Err(if text.trim().is_empty() {
                format!("StudioMCP devolvió error en `{name}`")
            } else {
                text.trim().to_string()
            });
        }
        Ok(text)
    }
}

static SESSION: OnceLock<Mutex<Option<StudioMcpSession>>> = OnceLock::new();

pub(super) fn with_session<T>(
    f: impl FnOnce(&mut StudioMcpSession) -> Result<T, String>,
) -> Result<T, String> {
    let lock = SESSION.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    let needs_spawn = match guard.as_mut() {
        Some(sess) => matches!(sess.child.try_wait(), Ok(Some(_)) | Err(_)),
        None => true,
    };
    if needs_spawn {
        *guard = Some(StudioMcpSession::spawn()?);
    }
    let res = {
        let sess = guard.as_mut().expect("session initialized");
        f(sess)
    };
    if res.is_err() {
        let is_transport_err = res.as_ref().err().is_some_and(|e| {
            e.contains("Timeout") || e.contains("cerró la conexión") || e.contains("Error enviando")
        });
        if is_transport_err {
            *guard = None;
        }
    }
    res
}

/// Cierra limpiamente el proceso en segundo plano `StudioMCP --stdio` si está activo.
pub fn shutdown() {
    shutdown_session();
}

pub(crate) fn shutdown_session() {
    if let Some(lock) = SESSION.get() {
        let session = lock.lock().unwrap_or_else(|e| e.into_inner()).take();
        drop(session);
    }
}
