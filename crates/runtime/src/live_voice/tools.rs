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

mod chat;
mod input;
mod screen;

#[cfg(test)]
pub(crate) use chat::normalize_voice_dispatch_model;
pub(crate) use input::resolve_mouse_coords;
use chat::{execute_dispatch_tool, execute_read_chat_tool, execute_status_tool};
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
/// Guarda `(tool_name, detail_key)` para no suprimir comandos distintos del mismo tipo.
#[derive(Debug, Default)]
pub struct RecentReflexCache {
    last: Mutex<Option<(&'static str, String, Instant)>>,
}

fn call_detail_key(tool_name: &str, args: &Value) -> String {
    match tool_name {
        "pc_launch_app" | "pc_act" => args
            .get("target")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase(),
        "pc_focus_window" => args
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase(),
        "pc_keyboard" => args
            .get("keys")
            .or_else(|| args.get("text"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase(),
        "pc_mouse" => {
            let delta = args.get("scroll_delta").and_then(Value::as_i64).unwrap_or(0);
            if delta < 0 { "scroll_down".into() } else if delta > 0 { "scroll_up".into() } else { String::new() }
        }
        _ => String::new(),
    }
}

impl RecentReflexCache {
    pub fn new() -> Self {
        Self::default()
    }

    fn reflex_key(reflex: &VoiceReflex) -> (&'static str, String) {
        match reflex {
            VoiceReflex::Abort => ("pc_stop", String::new()),
            VoiceReflex::Scroll { delta } => (
                "pc_mouse",
                if *delta < 0 { "scroll_down".into() } else { "scroll_up".into() },
            ),
            VoiceReflex::Hotkey { keys, .. } => ("pc_keyboard", keys.trim().to_ascii_lowercase()),
            VoiceReflex::BrowserTab { action } => ("browser_tab", format!("{action:?}").to_ascii_lowercase()),
            VoiceReflex::ShowNumbers => ("pc_ui_tree", "show_numbers".into()),
            VoiceReflex::TypeText { text } => ("pc_keyboard", text.trim().to_ascii_lowercase()),
            VoiceReflex::LaunchApp { target } => ("pc_launch_app", target.trim().to_ascii_lowercase()),
            VoiceReflex::FocusWindow { query } => ("pc_focus_window", query.trim().to_ascii_lowercase()),
            VoiceReflex::ClickTarget { target } => ("pc_act", target.trim().to_ascii_lowercase()),
            VoiceReflex::MouseAtCursor { label, .. } => ("pc_mouse", label.trim().to_ascii_lowercase()),
            VoiceReflex::AnnotateLabel { text } => ("pc_annotate", text.trim().to_ascii_lowercase()),
            VoiceReflex::Screenshot => ("pc_screenshot", String::new()),
        }
    }

    /// Returns `true` if the exact same local reflex already fired within `window`,
    /// preventing duplicate app launches / browser tabs from ASR partial+final races.
    /// Scroll and emergency stop are never suppressed so repeated "baja / para" stays instant.
    pub fn is_recent_reflex(&self, reflex: &VoiceReflex, window: Duration) -> bool {
        if matches!(reflex, VoiceReflex::Abort | VoiceReflex::Scroll { .. }) {
            return false;
        }
        let (kind, detail) = Self::reflex_key(reflex);
        let Ok(g) = self.last.lock() else {
            return false;
        };
        matches!(
            g.as_ref(),
            Some((prev_kind, prev_detail, at))
                if *prev_kind == kind && *prev_detail == detail && at.elapsed() <= window
        )
    }

    pub fn record(&self, reflex: &VoiceReflex) {
        let (kind, detail) = Self::reflex_key(reflex);
        if let Ok(mut g) = self.last.lock() {
            *g = Some((kind, detail, Instant::now()));
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn consume_if_duplicate(&self, tool_name: &str) -> bool {
        self.consume_if_duplicate_for(tool_name, &Value::Null)
    }

    pub fn consume_if_duplicate_for(&self, tool_name: &str, args: &Value) -> bool {
        let Ok(mut g) = self.last.lock() else {
            return false;
        };
        if let Some((kind, ref detail, at)) = *g
            && kind == tool_name
            && at.elapsed() <= REFLEX_DEDUP_WINDOW
        {
            let incoming = call_detail_key(tool_name, args);
            let same_target = detail.is_empty()
                || incoming.is_empty()
                || detail == &incoming
                || detail.contains(&incoming)
                || incoming.contains(detail.as_str());
            if same_target {
                *g = None;
                return true;
            }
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
        let (id, name, result) = run_live_tool_sync(call, &ctx, &reflex_cache, &video_tx, &ev_tx);
        let _ = tool_tx.send((id, name, result));
    });
}

pub(crate) fn run_live_tool_sync(
    call: LiveToolCall,
    ctx: &Arc<Mutex<LiveVoiceContext>>,
    reflex_cache: &Arc<RecentReflexCache>,
    video_tx: &flume::Sender<Vec<u8>>,
    ev_tx: &flume::Sender<LiveVoiceEvent>,
) -> (String, String, Value) {
    let snapshot = ctx.lock().ok().map(|g| g.clone());
    let pc_allowed = snapshot.as_ref().is_none_or(|c| c.pc_control_enabled);
    let guide_only = crate::pc_overlay::load_state().guide_only;

    if reflex_cache.consume_if_duplicate_for(&call.name, &call.args) {
        return (
            call.id,
            call.name,
            json!({ "ok": true, "already_executed_locally": true }),
        );
    }

        let result = match call.name.as_str() {
            "read_active_chat" => execute_read_chat_tool(&call.args, snapshot.as_ref(), ev_tx),
            "dispatch_to_cockpit" => execute_dispatch_tool(&call.args, snapshot.as_ref(), ev_tx),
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
                    "error": "Dive In Mode is currently disabled. Activate Dive In Mode from the '+' menu or Pet card to allow voice desktop actions."
                })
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
                if crate::pc_overlay::check_not_aborted().is_err() =>
            {
                let reason = crate::pc_overlay::check_not_aborted()
                    .err()
                    .unwrap_or_else(|| "Dive In paused or stopped by user.".into());
                json!({
                    "ok": false,
                    "paused_or_aborted": true,
                    "error": reason
                })
            }
            "pc_act" | "pc_keyboard" | "pc_mouse" | "pc_launch_app" if guide_only => {
                json!({
                    "ok": false,
                    "guide_only": true,
                    "error": "Guide Mode is ON (read-only). Do not click or type—use `pc_annotate` to highlight where the user should click."
                })
            }
            "browser_act"
                if guide_only
                    && !matches!(
                        call.args.get("action").and_then(Value::as_str).unwrap_or("inspect"),
                        "inspect" | "extract_markdown"
                    ) =>
            {
                json!({
                    "ok": false,
                    "guide_only": true,
                    "error": "Guide Mode is ON (read-only). Only `inspect` and `extract_markdown` are allowed."
                })
            }
            "browser_act"
                if crate::pc_overlay::is_dry_run()
                    && !matches!(
                        call.args.get("action").and_then(Value::as_str).unwrap_or("inspect"),
                        "inspect" | "extract_markdown"
                    ) =>
            {
                let summary = format!("[DRY RUN] browser_act {}", call.args);
                let _ = ev_tx.send(LiveVoiceEvent::ToolDispatched {
                    tool: "browser_act".into(),
                    summary: summary.clone(),
                });
                json!({ "ok": true, "dry_run": true, "message": summary })
            }
            "pc_keyboard" | "pc_mouse" | "pc_launch_app" if crate::pc_overlay::is_dry_run() => {
                let summary = format!("[DRY RUN] {} {}", call.name, call.args);
                if call.name == "pc_mouse"
                    && call.args.get("x").and_then(Value::as_f64).is_some()
                    && call.args.get("y").and_then(Value::as_f64).is_some()
                {
                    let (sx, sy) = resolve_mouse_coords(&call.args, pc_control::screen_bounds());
                    crate::pc_overlay::set_annotation(
                        [sx - 24, sy - 24, 48, 48],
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
            "pc_inspect_screen" => execute_pc_inspect(&call.args, ev_tx),
            "pc_screenshot" => execute_pc_screenshot(video_tx, ev_tx),
            "pc_annotate" => execute_pc_annotate(&call.args, ev_tx),
            "pc_act" => execute_pc_act(&call.args, ev_tx),
            "pc_keyboard" => execute_pc_keyboard(&call.args, ev_tx),
            "pc_mouse" => execute_pc_mouse(&call.args, ev_tx),
            "pc_launch_app" => execute_pc_launch_app(&call.args, ev_tx),
            "pc_focus_window" => execute_pc_focus_window(&call.args, ev_tx),
            "browser_act" => execute_browser_act(&call.args, snapshot.as_ref(), ev_tx),
            other => json!({ "ok": false, "error": format!("Unknown tool `{other}`") }),
        };

    // Post-action verification frame: immediately stream fresh desktop frame after mutating actions
    // so direct CUA sessions see the UI result without waiting 2.2s for the next vision tick.
    let is_mutating_desktop = matches!(
        call.name.as_str(),
        "pc_act" | "pc_keyboard" | "pc_mouse" | "pc_launch_app" | "pc_focus_window" | "browser_act"
    );
    if is_mutating_desktop
        && result.get("ok").and_then(Value::as_bool) == Some(true)
        && result.get("dry_run").and_then(Value::as_bool) != Some(true)
        && !video_tx.is_full()
    {
        std::thread::sleep(Duration::from_millis(120));
        if let Ok(Some(jpeg)) = screen_stream::capture_adaptive_live_frame(true) {
            let _ = video_tx.try_send(jpeg);
        }
    }

    (call.id, call.name, result)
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
