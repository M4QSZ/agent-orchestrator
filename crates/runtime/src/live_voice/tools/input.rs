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

pub(crate) fn resolve_mouse_coords(args: &Value, bounds: (i32, i32, i32, i32)) -> (i32, i32) {
    let raw_x = args.get("x").and_then(Value::as_f64).unwrap_or(0.0);
    let raw_y = args.get("y").and_then(Value::as_f64).unwrap_or(0.0);
    let space = args
        .get("coord_space")
        .and_then(Value::as_str)
        .unwrap_or("normalized_1000")
        .trim()
        .to_ascii_lowercase();
    if space == "pixels" || space == "px" || space == "screen" {
        (raw_x.round() as i32, raw_y.round() as i32)
    } else {
        let (sx, sy, sw, sh) = bounds;
        pc_control::map_normalized_1000_to_screen(raw_x, raw_y, sx, sy, sw, sh)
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
    let bounds = pc_control::screen_bounds();
    let (x, y) = resolve_mouse_coords(args, bounds);
    let delta = args.get("scroll_delta").and_then(Value::as_i64).unwrap_or(-4) as i32;
    match pc_control::mouse_action(act, x, y, None, None, delta) {
        Ok(()) => {
            let _ = ev_tx.send(LiveVoiceEvent::ToolDispatched {
                tool: "pc_mouse".into(),
                summary: format!("{act:?} ({x}, {y})"),
            });
            json!({ "ok": true, "screen_xy": [x, y] })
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
