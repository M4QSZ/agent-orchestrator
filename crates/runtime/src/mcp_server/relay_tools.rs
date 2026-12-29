//! Handlers MCP para `cockpit_chats` (lectura/envío cross-chat sin Bash) y `cockpit_relay` (bucle A <-> B persistente).

use serde_json::{Value, json};

use crate::chat_relay::chats::{list_chats_in, read_chat_in, resolve_thread_in, send_to_chat_in};
use crate::chat_relay::engine::start_relay_in;
use crate::chat_relay::store::{get_relay_in, list_events_in, list_relays_in, set_relay_state_in};
use crate::chat_relay::{CreateRelaySpec, OnCrashPolicy, RelayAction, RelayState};
use crate::skills::app_data_dir;

use super::*;

fn is_managed_child_chat() -> bool {
    std::env::var("COCKPIT_MANAGED_BY_BOT").as_deref() == Ok("1")
}

pub(super) fn handle_cockpit_chats(args: &Value) -> Value {
    let base = app_data_dir();
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("list")
        .trim()
        .to_ascii_lowercase();

    match action.as_str() {
        "list" => {
            let query = args.get("query").and_then(Value::as_str);
            let project = args.get("project").and_then(Value::as_str);
            let status = args.get("status").and_then(Value::as_str);
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(50) as usize;
            let chats = list_chats_in(&base, query, project, status, limit);
            ok_text(serde_json::to_string_pretty(&chats).unwrap_or_else(|_| "[]".into()))
        }
        "read" => {
            let tid_opt = args.get("thread_id").and_then(Value::as_str);
            let title_opt = args.get("title").and_then(Value::as_str);
            let tid = match resolve_thread_in(&base, tid_opt, title_opt) {
                Ok(c) => c.thread_id,
                Err(e) => return err_text(e),
            };
            let last_n = args.get("last_n").and_then(Value::as_u64).unwrap_or(1) as usize;
            let role = args
                .get("role")
                .and_then(Value::as_str)
                .unwrap_or("assistant");
            let max_chars = args
                .get("max_chars")
                .and_then(Value::as_u64)
                .unwrap_or(12_000) as usize;
            match read_chat_in(&base, &tid, last_n, role, max_chars) {
                Ok(res) => ok_text(serde_json::to_string_pretty(&res).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "send" => {
            if is_managed_child_chat() {
                return err_text(
                    "Blocked: a chat managed by an assistant bot cannot dispatch turns to other chats."
                        .into(),
                );
            }
            let tid_opt = args.get("thread_id").and_then(Value::as_str);
            let title_opt = args.get("title").and_then(Value::as_str);
            let tid = match resolve_thread_in(&base, tid_opt, title_opt) {
                Ok(c) => c.thread_id,
                Err(e) => return err_text(e),
            };
            let prompt = args.get("prompt").and_then(Value::as_str).unwrap_or("");
            let wait = args.get("wait").and_then(Value::as_bool).unwrap_or(false);
            let timeout_secs = args
                .get("timeout_secs")
                .and_then(Value::as_u64)
                .unwrap_or(300);
            let profile = Some(current_permission_profile());
            match send_to_chat_in(&base, &tid, prompt, wait, timeout_secs, profile) {
                Ok(val) => ok_text(serde_json::to_string_pretty(&val).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        other => err_text(format!(
            "Acción desconocida `{other}` para `cockpit_chats`. Usa: list, read, send."
        )),
    }
}

pub(super) fn handle_cockpit_relay(args: &Value) -> Value {
    let base = app_data_dir();
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("list")
        .trim()
        .to_ascii_lowercase();

    match action.as_str() {
        "start" => {
            if is_managed_child_chat() {
                return err_text(
                    "Blocked: a chat managed by an assistant bot cannot start a cross-chat relay."
                        .into(),
                );
            }
            let a = match resolve_thread_in(
                &base,
                args.get("thread_a").and_then(Value::as_str),
                args.get("title_a").and_then(Value::as_str),
            ) {
                Ok(c) => c,
                Err(e) => return err_text(format!("thread_a/title_a: {e}")),
            };
            let b = match resolve_thread_in(
                &base,
                args.get("thread_b").and_then(Value::as_str),
                args.get("title_b").and_then(Value::as_str),
            ) {
                Ok(c) => c,
                Err(e) => return err_text(format!("thread_b/title_b: {e}")),
            };
            let initial_prompt_a = args
                .get("initial_prompt_a")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Sigue")
                .to_string();
            let max_rounds = args
                .get("max_rounds")
                .and_then(Value::as_u64)
                .unwrap_or(5)
                .clamp(1, 200) as u32;
            let stop_phrases = args
                .get("stop_phrases")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect::<Vec<_>>()
                });
            let notify_thread_id = args
                .get("notify_thread_id")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
                .or_else(|| std::env::var("COCKPIT_THREAD_ID").ok().filter(|s| !s.trim().is_empty()));

            let spec = CreateRelaySpec {
                name: args
                    .get("name")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .or_else(|| Some(format!("{} ↔ {}", a.title, b.title))),
                thread_a: a.thread_id.clone(),
                thread_b: b.thread_id.clone(),
                initial_prompt_a,
                max_rounds,
                template_to_a: args.get("template_to_a").and_then(Value::as_str).map(ToOwned::to_owned),
                template_to_b: args.get("template_to_b").and_then(Value::as_str).map(ToOwned::to_owned),
                extract_fenced_tag: args.get("extract_fenced_tag").and_then(Value::as_str).map(ToOwned::to_owned),
                stop_phrases,
                max_turn_secs: args.get("max_turn_secs").and_then(Value::as_u64),
                cooldown_secs: args.get("cooldown_secs").and_then(Value::as_u64),
                max_consecutive_errors: args
                    .get("max_consecutive_errors")
                    .and_then(Value::as_u64)
                    .map(|n| n as u32),
                on_crash: args
                    .get("on_crash")
                    .and_then(Value::as_str)
                    .map(OnCrashPolicy::parse),
                notify_thread_id,
            };

            match start_relay_in(&base, spec) {
                Ok((relay, initial_action)) => {
                    let mut dispatched = Value::Null;
                    if let RelayAction::Dispatch {
                        target_thread_id,
                        prompt,
                        ..
                    } = initial_action
                    {
                        match crate::offload::dispatch_local(
                            &prompt,
                            None,
                            Some(&target_thread_id),
                            None,
                            None,
                            None,
                            Some(current_permission_profile()),
                            false,
                        ) {
                            Ok(d) => dispatched = d,
                            Err(e) => {
                                let _ = set_relay_state_in(
                                    &base,
                                    &relay.id,
                                    RelayState::Paused,
                                    Some(format!("Error al despachar turno inicial: {e}")),
                                );
                                return err_text(format!("Relay creado pero falló dispatch inicial: {e}"));
                            }
                        }
                    }
                    ok_text(
                        serde_json::to_string_pretty(&json!({
                            "ok": true,
                            "relay": relay,
                            "thread_a_title": a.title,
                            "thread_b_title": b.title,
                            "initial_dispatch": dispatched,
                        }))
                        .unwrap_or_default(),
                    )
                }
                Err(e) => err_text(e),
            }
        }
        "list" => {
            let active_only = args.get("active_only").and_then(Value::as_bool).unwrap_or(false);
            match list_relays_in(&base, active_only) {
                Ok(relays) => ok_text(serde_json::to_string_pretty(&relays).unwrap_or_else(|_| "[]".into())),
                Err(e) => err_text(e),
            }
        }
        "status" => {
            if let Some(id) = args.get("relay_id").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                match get_relay_in(&base, id) {
                    Ok(Some(relay)) => {
                        let events = list_events_in(&base, &relay.id, 10).unwrap_or_default();
                        ok_text(
                            serde_json::to_string_pretty(&json!({ "relay": relay, "recent_events": events }))
                                .unwrap_or_default(),
                        )
                    }
                    Ok(None) => err_text(format!("Relay `{id}` no encontrado.")),
                    Err(e) => err_text(e),
                }
            } else {
                match list_relays_in(&base, true) {
                    Ok(relays) => ok_text(serde_json::to_string_pretty(&relays).unwrap_or_else(|_| "[]".into())),
                    Err(e) => err_text(e),
                }
            }
        }
        "logs" => {
            let Some(id) = args.get("relay_id").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Falta `relay_id` para `cockpit_relay(action:'logs')`.".into());
            };
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(20) as usize;
            match list_events_in(&base, id, limit) {
                Ok(events) => ok_text(serde_json::to_string_pretty(&events).unwrap_or_else(|_| "[]".into())),
                Err(e) => err_text(e),
            }
        }
        "pause" | "resume" | "stop" => {
            let Some(id) = args.get("relay_id").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text(format!("Falta `relay_id` para `cockpit_relay(action:'{action}')`."));
            };
            let next_state = match action.as_str() {
                "pause" => RelayState::Paused,
                "resume" => RelayState::Running,
                _ => RelayState::Stopped,
            };
            match set_relay_state_in(&base, id, next_state, None) {
                Ok(relay) => ok_text(serde_json::to_string_pretty(&relay).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        other => err_text(format!(
            "Acción desconocida `{other}` para `cockpit_relay`. Usa: start, status, list, logs, pause, resume, stop."
        )),
    }
}
