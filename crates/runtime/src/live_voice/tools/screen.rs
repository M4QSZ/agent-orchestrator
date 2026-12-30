use super::*;

pub(super) fn execute_pc_screenshot(
    video_tx: &flume::Sender<Vec<u8>>,
    ev_tx: &flume::Sender<LiveVoiceEvent>,
) -> Value {
    match screen_stream::capture_adaptive_live_frame(true) {
        Ok(Some(jpeg)) => {
            let bytes = jpeg.len();
            let _ = video_tx.try_send(jpeg);
            let _ = ev_tx.send(LiveVoiceEvent::ToolDispatched {
                tool: "pc_screenshot".into(),
                summary: format!("Captured desktop frame ({} KB)", bytes / 1024),
            });
            let (sx, sy, sw, sh) = pc_control::screen_bounds();
            json!({
                "ok": true,
                "screen_bounds": { "x": sx, "y": sy, "width": sw, "height": sh },
                "coord_space": "normalized_1000",
                "message": "Fresh privacy-masked desktop frame streamed to vision input. Use coord_space='normalized_1000' (0..1000) for pc_mouse."
            })
        }
        Ok(None) => json!({
            "ok": false,
            "error": "Screen capture permission is not granted. Use `pc_inspect_screen` (Accessibility) instead."
        }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

pub(super) fn execute_pc_annotate(args: &Value, ev_tx: &flume::Sender<LiveVoiceEvent>) -> Value {
    let label = args
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or("Aquí")
        .trim();
    let ttl_ms = args
        .get("ttl_ms")
        .and_then(Value::as_u64)
        .unwrap_or(4500)
        .clamp(1000, 15000);

    let rect = if let Some(target) = args
        .get("target")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let hit = pc_control::cached_ui_tree()
            .and_then(|snap| pc_control::find_best_ui_node(&snap.nodes, target, None).cloned())
            .or_else(|| {
                pc_control::inspect_ui_tree(None, 80)
                    .ok()
                    .and_then(|snap| pc_control::find_best_ui_node(&snap.nodes, target, None).cloned())
            });
        match hit {
            Some(node) if node.width > 0 && node.height > 0 => [node.x, node.y, node.width, node.height],
            _ => {
                return json!({
                    "ok": false,
                    "error": format!("No accessible control matching `{target}`. Pass explicit x/y/width/height.")
                });
            }
        }
    } else if let (Some(x), Some(y)) = (
        args.get("x").and_then(Value::as_i64),
        args.get("y").and_then(Value::as_i64),
    ) {
        let w = args.get("width").and_then(Value::as_i64).unwrap_or(120).clamp(16, 2000) as i32;
        let h = args.get("height").and_then(Value::as_i64).unwrap_or(44).clamp(16, 1200) as i32;
        [x as i32, y as i32, w, h]
    } else {
        return json!({ "ok": false, "error": "Provide `target` or (`x`, `y`)." });
    };

    crate::pc_overlay::set_annotation(rect, label, ttl_ms);
    let _ = ev_tx.send(LiveVoiceEvent::ToolDispatched {
        tool: "pc_annotate".into(),
        summary: format!("Guide: {label}"),
    });
    json!({ "ok": true, "rect": rect, "label": label, "ttl_ms": ttl_ms })
}

pub(super) fn execute_pc_inspect(args: &Value, ev_tx: &flume::Sender<LiveVoiceEvent>) -> Value {
    let win = args.get("window").and_then(Value::as_str);
    let max_nodes = args
        .get("max_nodes")
        .and_then(Value::as_u64)
        .unwrap_or(45)
        .clamp(10, 90) as usize;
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
        Ok(mut snap) => {
            let mut used_ocr = false;
            if snap.nodes.len() < 3 {
                let start_id = snap.nodes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
                if let Ok(ocr_nodes) = pc_control::ocr_screen_nodes(start_id, max_nodes)
                    && !ocr_nodes.is_empty()
                {
                    snap.nodes.extend(ocr_nodes);
                    pc_control::store_cached_ui_tree(snap.clone());
                    used_ocr = true;
                }
            }
            let controls: Vec<String> = snap
                .nodes
                .iter()
                .map(|n| format!("#{} [{}] {} ({},{})", n.id, n.control_type, n.name, n.cx, n.cy))
                .collect();
            let _ = ev_tx.send(LiveVoiceEvent::ToolDispatched {
                tool: "pc_inspect_screen".into(),
                summary: format!(
                    "{} ({} controls{})",
                    snap.window_title,
                    controls.len(),
                    if used_ocr { " + OCR" } else { "" }
                ),
            });
            let (sx, sy, sw, sh) = pc_control::screen_bounds();
            json!({
                "ok": true,
                "window": snap.window_title,
                "screen_bounds": { "x": sx, "y": sy, "width": sw, "height": sh },
                "windows": windows,
                "controls": controls,
                "ocr_fallback": used_ocr,
            })
        }
        Err(e) => json!({ "ok": false, "windows": windows, "error": e }),
    }
}
