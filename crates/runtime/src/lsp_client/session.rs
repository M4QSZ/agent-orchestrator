//! Gestión del ciclo de vida de una sesión LSP activa (spawn, handshake, sync y shutdown).

use std::collections::HashMap;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::language::{LspLanguage, resolve_server_command};
use super::transport::{path_to_uri, read_lsp_frame, write_lsp_frame};

pub(super) struct SharedState {
    pub(super) pending: HashMap<i64, std::sync::mpsc::Sender<Value>>,
    pub(super) diagnostics: HashMap<String, Vec<Value>>,
}

pub(super) struct LspSession {
    pub(super) lang: LspLanguage,
    pub(super) root: PathBuf,
    pub(super) server_bin: String,
    child: Child,
    stdin: ChildStdin,
    next_id: i64,
    pub(super) opened: HashMap<String, i32>,
    pub(super) shared: Arc<Mutex<SharedState>>,
    pub(super) last_used: Instant,
}

impl LspSession {
    /// Inicia el servidor LSP correspondiente, lanza el hilo lector y realiza `initialize`/`initialized`.
    pub(super) fn spawn(lang: LspLanguage, root: &Path) -> Result<Self, String> {
        let Some((bin_path, args)) = resolve_server_command(lang) else {
            return Err(format!(
                "No se encontró servidor LSP para `{}`. {}",
                lang.name(),
                lang.install_hint()
            ));
        };
        let mut cmd = Command::new(&bin_path);
        cmd.args(args)
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("No se pudo iniciar `{}`: {e}", bin_path.display()))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "LSP stdin unavailable".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "LSP stdout unavailable".to_string())?;

        let shared = Arc::new(Mutex::new(SharedState {
            pending: HashMap::new(),
            diagnostics: HashMap::new(),
        }));
        let shared_bg = Arc::clone(&shared);
        std::thread::Builder::new()
            .name(format!("cockpit-lsp-{}", lang.name()))
            .spawn(move || {
                let mut reader = BufReader::new(stdout);
                while let Some(msg) = read_lsp_frame(&mut reader) {
                    if let Some(id) = msg.get("id").and_then(|v| v.as_i64())
                        && (msg.get("result").is_some() || msg.get("error").is_some())
                    {
                        if let Some(tx) = shared_bg.lock().unwrap().pending.remove(&id) {
                            let _ = tx.send(msg);
                        }
                    } else if msg.get("method").and_then(|v| v.as_str())
                        == Some("textDocument/publishDiagnostics")
                    {
                        if let Some(params) = msg.get("params")
                            && let Some(uri) = params.get("uri").and_then(|v| v.as_str())
                        {
                            let diags = params
                                .get("diagnostics")
                                .and_then(|v| v.as_array())
                                .cloned()
                                .unwrap_or_default();
                            shared_bg
                                .lock()
                                .unwrap()
                                .diagnostics
                                .insert(uri.to_string(), diags);
                        }
                    }
                }
            })
            .map_err(|e| format!("Failed to spawn LSP reader: {e}"))?;

        let mut session = Self {
            lang,
            root: root.to_path_buf(),
            server_bin: bin_path
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| lang.name().into()),
            child,
            stdin,
            next_id: 1,
            opened: HashMap::new(),
            shared,
            last_used: Instant::now(),
        };

        let root_uri = path_to_uri(root);
        let init_params = json!({
            "processId": std::process::id(),
            "rootUri": root_uri,
            "workspaceFolders": [{
                "uri": root_uri,
                "name": root.file_name().and_then(|s| s.to_str()).unwrap_or("workspace")
            }],
            "capabilities": {
                "textDocument": {
                    "definition": { "linkSupport": false },
                    "references": {},
                    "hover": { "contentFormat": ["plaintext", "markdown"] },
                    "publishDiagnostics": {}
                }
            }
        });
        let _ = session.request("initialize", init_params, Duration::from_secs(12))?;
        session.notify("initialized", json!({}))?;
        Ok(session)
    }

    /// Envía una petición JSON-RPC y espera la respuesta hasta `timeout`.
    pub(super) fn request(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        self.last_used = Instant::now();
        let id = self.next_id;
        self.next_id += 1;
        let (tx, rx) = std::sync::mpsc::channel();
        self.shared.lock().unwrap().pending.insert(id, tx);
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        if let Err(e) = write_lsp_frame(&mut self.stdin, &req) {
            self.shared.lock().unwrap().pending.remove(&id);
            return Err(e);
        }
        match rx.recv_timeout(timeout) {
            Ok(resp) => {
                if let Some(err) = resp.get("error") {
                    Err(format!("LSP error ({method}): {err}"))
                } else {
                    Ok(resp.get("result").cloned().unwrap_or(Value::Null))
                }
            }
            Err(_) => {
                self.shared.lock().unwrap().pending.remove(&id);
                Err(format!("LSP timeout ({method}) after {}s", timeout.as_secs()))
            }
        }
    }

    /// Envía una notificación JSON-RPC sin esperar respuesta.
    pub(super) fn notify(&mut self, method: &str, params: Value) -> Result<(), String> {
        self.last_used = Instant::now();
        let note = json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        });
        write_lsp_frame(&mut self.stdin, &note)
    }

    /// Sincroniza el contenido actual en disco con el servidor mediante `didOpen` o `didChange`.
    pub(super) fn sync_file(&mut self, path: &Path) -> Result<String, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("No se pudo leer `{}`: {e}", path.display()))?;
        let uri = path_to_uri(path);
        if let Some(ver) = self.opened.get_mut(&uri) {
            *ver += 1;
            let version = *ver;
            self.notify(
                "textDocument/didChange",
                json!({
                    "textDocument": { "uri": uri, "version": version },
                    "contentChanges": [{ "text": text }]
                }),
            )?;
        } else {
            self.opened.insert(uri.clone(), 1);
            self.notify(
                "textDocument/didOpen",
                json!({
                    "textDocument": {
                        "uri": uri,
                        "languageId": self.lang.language_id(path),
                        "version": 1,
                        "text": text
                    }
                }),
            )?;
        }
        Ok(uri)
    }

    /// Cierra limpiamente el servidor LSP y libera el proceso hijo.
    pub(super) fn shutdown(mut self) {
        let _ = write_lsp_frame(
            &mut self.stdin,
            &json!({"jsonrpc":"2.0","id":self.next_id,"method":"shutdown","params":null}),
        );
        let _ = write_lsp_frame(
            &mut self.stdin,
            &json!({"jsonrpc":"2.0","method":"exit","params":null}),
        );
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
