//! Ejecución asíncrona (`NON_BLOCKING`) de herramientas invocadas desde Gemini Live Voice,
//! incluyendo control directo de escritorio (Modo Dive In), visión adaptativa, Modo Guía y navegador interno.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::pc_control::{self, MouseAction};

use super::protocol::LiveToolCall;
use super::screen_stream;
use super::voice_reflex::VoiceReflex;
use super::{LiveVoiceContext, LiveVoiceEvent};

mod input;
mod screen;

use input::{
    execute_pc_act,
    execute_pc_focus_window,
    execute_pc_keyboard,
    execute_pc_mouse,
};
use screen::{execute_pc_annotate, execute_pc_inspect, execute_pc_screenshot};

const REFLEX_DEDUP_WINDOW: Duration = Duration::from_millis(1800);

/// Deduplicador ligero de reflejos locales `<10ms` para evitar que un comando ejecutado
/// localmente al recibir `InputTranscript` vuelva a ejecutarse cuando llega el `ToolCall`.
#[derive(Debug, Default)]
pub struct RecentReflexCache {
    last: Mutex<Option<(&'static str, Instant)>>,
}

impl RecentReflexCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&self, reflex: &VoiceReflex) {
        let kind = match reflex {
            VoiceReflex::Abort => "pc_stop",
            VoiceReflex::Scroll { .. } => "pc_mouse",
            VoiceReflex::Hotkey { .. } | VoiceReflex::TypeText { .. } => "pc_keyboard",
            VoiceReflex::LaunchApp { .. } => "pc_launch_app",
            VoiceReflex::FocusWindow { .. } => "pc_focus_window",
            VoiceReflex::ClickTarget { .. } => "pc_act",
        };
        if let Ok(mut g) = self.last.lock() {
            *g = Some((kind, Instant::now()));
        }
    }

    pub fn consume_if_duplicate(&self, tool_name: &str) -> bool {
        let Ok(mut g) = self.last.lock() else {
            return false;
        };
        if let Some((kind, at)) = *g
            && kind == tool_name
            && at.elapsed() <= REFLEX_DEDUP_WINDOW
        {
            *g = None;
            return true;
        }
        false
    }
}

pub fn spawn_live_tool(
    call: LiveToolCall,
    ctx: Arc<Mutex<LiveVoiceContext>>,
    reflex_cache: Arc<RecentReflexCache>,
    video_tx: flume::Sender<Vec<u8>>,
    tool_tx: flume::Sender<(String, String, Value)>,
    ev_tx: flume::Sender<LiveVoiceEvent>,
) {
    tokio::task::spawn_blocking(move || {
        let snapshot = ctx.lock().ok().map(|g| g.clone());
        let pc_allowed = snapshot.as_ref().is_none_or(|c| c.pc_control_enabled);
        let guide_only = crate::pc_overlay::load_state().guide_only;

        if reflex_cache.consume_if_duplicate(&call.name) {
            let _ = tool_tx.send((
                call.id,
                call.name,
                json!({ "ok": true, "already_executed_locally": true }),
            ));
            return;
        }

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
            | "pc_screenshot"
            | "pc_annotate"
            | "browser_act"
                if !pc_allowed =>
            {
                json!({
                    "ok": false,
                    "error": "Dive In Mode is currently disabled in Cockpit Settings. Enable Dive In Mode to allow voice desktop actions."
                })
            }
            "pc_act" | "pc_keyboard" | "pc_mouse" | "pc_launch_app" if guide_only => {
                json!({
                    "ok": false,
                    "guide_only": true,
                    "error": "Guide Mode is ON (read-only). Do not click or type—use `pc_annotate` to highlight where the user should click."
                })
            }
            "pc_keyboard" | "pc_mouse" | "pc_launch_app" if crate::pc_overlay::is_dry_run() => {
                let summary = format!("[DRY RUN] {} {}", call.name, call.args);
                if call.name == "pc_mouse"
                    && let (Some(x), Some(y)) = (
                        call.args.get("x").and_then(Value::as_i64),
                        call.args.get("y").and_then(Value::as_i64),
                    )
                {
                    crate::pc_overlay::set_annotation(
                        [x as i32 - 24, y as i32 - 24, 48, 48],
                        "Dry-Run · Mouse",
                        3_000,
                    );
                }
                let _ = ev_tx.send(LiveVoiceEvent::ToolDispatched {
                    tool: call.name.clone(),
                    summary: summary.clone(),
                });
                json!({
                    "ok": true,
                    "dry_run": true,
                    "would_execute": call.name,
                    "args": call.args,
                    "message": summary
                })
            }
            "pc_inspect_screen" => execute_pc_inspect(&call.args, &ev_tx),
            "pc_screenshot" => execute_pc_screenshot(&video_tx, &ev_tx),
            "pc_annotate" => execute_pc_annotate(&call.args, &ev_tx),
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
