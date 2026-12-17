//! Ejecución asíncrona (`NON_BLOCKING`) de herramientas invocadas desde Gemini Live Voice,
//! incluyendo control directo de escritorio (Modo Dive In, 0 screenshots) y navegador interno.

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::pc_control::{self, MouseAction};

use super::protocol::LiveToolCall;
use super::{LiveVoiceContext, LiveVoiceEvent};

pub fn spawn_live_tool(
    call: LiveToolCall,
    ctx: Arc<Mutex<LiveVoiceContext>>,
    tool_tx: flume::Sender<(String, String, Value)>,
    ev_tx: flume::Sender<LiveVoiceEvent>,
) {
    tokio::task::spawn_blocking(move || {
        let snapshot = ctx.lock().ok().map(|g| g.clone());
        let pc_allowed = snapshot.as_ref().is_none_or(|c| c.pc_control_enabled);
        let result = match call.name.as_str() {
            "dispatch_to_cockpit" => execute_dispatch_tool(&call.args, snapshot.as_ref(), &ev_tx),
            "get_cockpit_status" => execute_status_tool(snapshot.as_ref()),
            "pc_stop" => {
                crate::pc_overlay::abort_pc_control("Voz en Vivo: detener");
                let _ = ev_tx.send(LiveVoiceEvent::ToolDispatched {
                    tool: "pc_stop".into(),
                    summary: "Stopped Dive In Mode".into(),
                });
                json!({ "ok": true, "message": "Dive In Mode stopped." })
            }
            "pc_inspect_screen"
            | "pc_act"
            | "pc_keyboard"
            | "pc_mouse"
            | "pc_launch_app"
            | "pc_focus_window"
            | "browser_act"
                if !pc_allowed =>
            {
                json!({
                    "ok": false,
                    "error": "Dive In Mode is currently disabled in Cockpit Settings. Enable Dive In Mode to allow voice desktop actions."
                })
            }
            "pc_inspect_screen" => execute_pc_inspect(&call.args, &ev_tx),
            "pc_act" => execute_pc_act(&call.args, &ev_tx),
            "pc_keyboard" => execute_pc_keyboard(&call.args, &ev_tx),
            "pc_mouse" => execute_pc_mouse(&call.args, &ev_tx),
            "pc_launch_app" => execute_pc_launch_app(&call.args, &ev_tx),
            "pc_focus_window" => execute_pc_focus_window(&call.args, &ev_tx),
            "browser_act" => execute_browser_act(&call.args, snapshot.as_ref(), &ev_tx),
            other => json!({ "ok": false, "error": format!("Unknown tool `{other}`") }),
        };
        let _ = tool_tx.send((call.id, call.name, result));
    });
}

pub(crate) fn normalize_voice_dispatch_model(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|s| {
        !s.is_empty()
            && !s.eq_ignore_ascii_case("auto")
            && !s.eq_ignore_ascii_case("default")
            && !s.eq_ignore_ascii_case("current")
    })
}

fn execute_pc_inspect(args: &Value, ev_tx: &flume::Sender<LiveVoiceEvent>) -> Value {
    let win = args.get("window").and_then(Value::as_str);
    let max_nodes = args
        .get("max_nodes")
        .and_then(Value::as_u64)
        .unwrap_or(45)
        .clamp(10, 90) as usize;
    crate::pc_overlay::clear_pc_control_abort();
    let _ = crate::pc_overlay::begin_pc_action("Voz · Inspeccionando UI");
    let windows: Vec<String> = pc_control::list_windows()
        .into_iter()
        .take(10)
        .map(|w| {
            if w.active {
                format!("*{}", w.title.chars().take(48).collect::<String>())
            } else {
                w.title.chars().take(48).collect()
            }
        })
        .collect();
    match pc_control::inspect_ui_tree(win, max_nodes) {
        Ok(snap) => {
            let controls: Vec<String> = snap
                .nodes
                .iter()
                .map(|n| format!("#{} [{}] {} ({},{})", n.id, n.control_type, n.name, n.cx, n.cy))
                .collect();
            let _ = ev_tx.send(LiveVoiceEvent::ToolDispatched {
                tool: "pc_inspect_screen".into(),
                summary: format!("{} ({} controls)", snap.window_title, controls.len()),
            });
            json!({
                "ok": true,
                "window": snap.window_title,
                "windows": windows,
                "controls": controls,
            })
        }
        Err(e) => json!({ "ok": false, "windows": windows, "error": e }),
    }
}

fn execute_pc_act(args: &Value, ev_tx: &flume::Sender<LiveVoiceEvent>) -> Value {
    let target = args
        .get("target")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if target.is_empty() {
        return json!({ "ok": false, "error": "Missing `target`." });
    }
    let action = args.get("action").and_then(Value::as_str).unwrap_or("click");
    let text = args.get("text").and_then(Value::as_str);
    let window = args.get("window").and_then(Value::as_str);
    let confirm = args.get("confirm").and_then(Value::as_bool).unwrap_or(false);
    crate::pc_overlay::clear_pc_control_abort();
    match pc_control::act_on_ui_control_with_confirm(window, target, None, action, text, confirm) {
        Ok(msg) => {
            let _ = ev_tx.send(LiveVoiceEvent::ToolDispatched {
                tool: "pc_act".into(),
                summary: format!("{action} {target}"),
            });
            json!({ "ok": true, "message": msg })
        }
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

fn execute_pc_keyboard(args: &Value, ev_tx: &flume::Sender<LiveVoiceEvent>) -> Value {
    let text = args.get("text").and_then(Value::as_str);
    let keys = args.get("keys").and_then(Value::as_str);
    if text.is_none() && keys.is_none() {
        return json!({ "ok": false, "error": "Provide `text` or `keys`." });
    }
    crate::pc_overlay::clear_pc_control_abort();
    match pc_control::keyboard_action(text, keys) {
        Ok(()) => {
            let summary = keys
                .map(|k| format!("key {k}"))
                .unwrap_or_else(|| "typed text".into());
            let _ = ev_tx.send(LiveVoiceEvent::ToolDispatched {
                tool: "pc_keyboard".into(),
                summary,
            });
            json!({ "ok": true })
        }
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

fn execute_pc_mouse(args: &Value, ev_tx: &flume::Sender<LiveVoiceEvent>) -> Value {
    let act = match args.get("action").and_then(Value::as_str).unwrap_or("click") {
        "move" => MouseAction::Move,
        "double_click" => MouseAction::DoubleClick,
        "right_click" => MouseAction::RightClick,
        "scroll" => MouseAction::Scroll,
        _ => MouseAction::Click,
    };
    let x = args.get("x").and_then(Value::as_i64).unwrap_or(0) as i32;
    let y = args.get("y").and_then(Value::as_i64).unwrap_or(0) as i32;
    let delta = args.get("scroll_delta").and_then(Value::as_i64).unwrap_or(-4) as i32;
    crate::pc_overlay::clear_pc_control_abort();
    match pc_control::mouse_action(act, x, y, None, None, delta) {
        Ok(()) => {
            let _ = ev_tx.send(LiveVoiceEvent::ToolDispatched {
                tool: "pc_mouse".into(),
                summary: format!("{act:?} ({x}, {y})"),
            });
            json!({ "ok": true })
        }
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

fn execute_pc_launch_app(args: &Value, ev_tx: &flume::Sender<LiveVoiceEvent>) -> Value {
    let target = args
        .get("target")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if target.is_empty() {
        return json!({ "ok": false, "error": "Missing `target`." });
    }
    crate::pc_overlay::clear_pc_control_abort();
    let res = {
        #[cfg(target_os = "macos")]
        {
            if !target.contains("://") && !target.starts_with('/') && !target.starts_with('~') {
                let _ = crate::pc_overlay::begin_pc_action(&format!("Abriendo {target}"));
                std::process::Command::new("open")
                    .args(["-a", target])
                    .spawn()
                    .map(|_| ())
                    .or_else(|_| pc_control::launch_app(target))
            } else {
                pc_control::launch_app(target)
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            pc_control::launch_app(target)
        }
    };
    match res {
        Ok(()) => {
            let _ = ev_tx.send(LiveVoiceEvent::ToolDispatched {
                tool: "pc_launch_app".into(),
                summary: format!("Opened {target}"),
            });
            json!({ "ok": true, "launched": target })
        }
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

fn execute_pc_focus_window(args: &Value, ev_tx: &flume::Sender<LiveVoiceEvent>) -> Value {
    let title = args
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if title.is_empty() {
        return json!({ "ok": false, "error": "Missing `title`." });
    }
    crate::pc_overlay::clear_pc_control_abort();
    match pc_control::focus_window(title) {
        Ok(msg) => {
            let _ = ev_tx.send(LiveVoiceEvent::ToolDispatched {
                tool: "pc_focus_window".into(),
                summary: format!("Focused {title}"),
            });
            json!({ "ok": true, "message": msg })
        }
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

fn execute_browser_act(
    args: &Value,
    ctx: Option<&LiveVoiceContext>,
    ev_tx: &flume::Sender<LiveVoiceEvent>,
) -> Value {
    let Some(thread_id) = ctx.and_then(|c| c.thread_id.as_deref()).filter(|s| !s.is_empty()) else {
        return json!({
            "ok": false,
            "error": "No active Cockpit chat thread for built-in browser bridge."
        });
    };
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("inspect");
    match crate::browser_snapshot::snapshot_for_thread(thread_id, args) {
        Ok(val) => {
            let _ = ev_tx.send(LiveVoiceEvent::ToolDispatched {
                tool: "browser_act".into(),
                summary: format!("browser {action}"),
            });
            json!({ "ok": true, "browser": val })
        }
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

fn execute_dispatch_tool(
    args: &Value,
    ctx: Option<&LiveVoiceContext>,
    ev_tx: &flume::Sender<LiveVoiceEvent>,
) -> Value {
    let prompt = args.get("prompt").and_then(Value::as_str).unwrap_or("").trim();
    if prompt.is_empty() {
        return json!({ "ok": false, "error": "Missing `prompt`." });
    }
    let new_chat = args.get("new_chat").and_then(Value::as_bool).unwrap_or(false);
    let project_arg = args
        .get("project")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| ctx.map(|c| c.working_dir.to_string_lossy().to_string()));
    let model = normalize_voice_dispatch_model(args.get("model").and_then(Value::as_str));
    let thread_id = if new_chat {
        None
    } else {
        ctx.and_then(|c| c.thread_id.as_deref())
    };
    match crate::offload::dispatch_local(
        prompt,
        project_arg.as_deref(),
        thread_id,
        None,
        model,
        None,
        None,
        true,
    ) {
        Ok(val) => {
            let preview: String = prompt.chars().take(72).collect();
            let _ = ev_tx.send(LiveVoiceEvent::ToolDispatched {
                tool: "dispatch_to_cockpit".into(),
                summary: preview,
            });
            json!({ "ok": true, "dispatched": val })
        }
        Err(err) => json!({ "ok": false, "error": err }),
    }
}

fn execute_status_tool(ctx: Option<&LiveVoiceContext>) -> Value {
    let active_dir = ctx
        .map(|c| c.working_dir.to_string_lossy().to_string())
        .unwrap_or_default();
    let active_thread = ctx.and_then(|c| c.thread_id.clone());
    let chats = crate::offload::inspect_local_chats(active_thread.as_deref(), 2);
    json!({
        "ok": true,
        "active_project": active_dir,
        "active_thread_id": active_thread,
        "pc_control_enabled": ctx.is_some_and(|c| c.pc_control_enabled),
        "local_chats": chats,
    })
}
