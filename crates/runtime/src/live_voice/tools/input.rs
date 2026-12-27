use super::*;

pub(super) fn execute_pc_act(args: &Value, ev_tx: &flume::Sender<LiveVoiceEvent>) -> Value {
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

pub(super) fn execute_pc_keyboard(args: &Value, ev_tx: &flume::Sender<LiveVoiceEvent>) -> Value {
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

pub(super) fn execute_pc_mouse(args: &Value, ev_tx: &flume::Sender<LiveVoiceEvent>) -> Value {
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

pub(super) fn execute_pc_focus_window(args: &Value, ev_tx: &flume::Sender<LiveVoiceEvent>) -> Value {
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
