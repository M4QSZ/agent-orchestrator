//! Despacho de herramientas de control local del escritorio (`pc_*`).

use super::*;

pub(super) fn dispatch_pc_tool(name: &str, args: &Value) -> Value {
    match name {
        "pc_act" => {
            let ref_target = args
                .get("ref_id")
                .and_then(Value::as_u64)
                .filter(|&id| id > 0)
                .map(|id| format!("#{id}"));
            let target_owned = args
                .get("target")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .or(ref_target);
            let Some(target) = target_owned else {
                return err_text("Missing `target` or `ref_id` for `pc_act`.".into());
            };
            let action = args.get("action").and_then(Value::as_str).unwrap_or("click");
            let text = args.get("text").and_then(Value::as_str);
            let control_type = args.get("control_type").and_then(Value::as_str);
            let window = args.get("window").and_then(Value::as_str);
            let confirm = args.get("confirm").and_then(Value::as_bool).unwrap_or(false);
            match pc_control::act_on_ui_control_with_confirm(
                window,
                &target,
                control_type,
                action,
                text,
                confirm,
            ) {
                Ok(msg) => ok_text(msg),
                Err(e) => err_text(e),
            }
        }
        "pc_ui_tree" => {
            let win_q = args.get("window").and_then(Value::as_str);
            let max_nodes = args.get("max_nodes").and_then(Value::as_u64).unwrap_or(60) as usize;
            match pc_control::inspect_ui_tree(win_q, max_nodes) {
                Ok(snap) => {
                    let rows: Vec<Vec<String>> = snap
                        .nodes
                        .iter()
                        .map(|n| {
                            vec![
                                n.id.to_string(),
                                n.control_type.clone(),
                                n.name.clone(),
                                n.automation_id.clone(),
                                format!("{},{}", n.cx, n.cy),
                                format!("{}x{}", n.width, n.height),
                            ]
                        })
                        .collect();
                    let table = crate::toon::encode_table(
                        "ui_nodes",
                        &["id", "type", "name", "aid", "click_xy", "size"],
                        &rows,
                    );
                    ok_text(format!(
                        "# UIA `{}` ({} controls; click directly with pc_mouse screen coords or fallback to pc_screenshot)\n{table}",
                        snap.window_title,
                        snap.nodes.len()
                    ))
                }
                Err(e) => err_text(e),
            }
        }
        "pc_screenshot" => {
            let detail = args.get("detail").and_then(|v| v.as_str()).unwrap_or("medium");
            let (def_w, q) = match detail {
                "low" => (768u32, 62u8),
                "high" => (1440u32, 84u8),
                _ => (960u32, 72u8),
            };
            let max_w = args
                .get("max_width")
                .and_then(|v| v.as_u64())
                .map(|n| n as u32)
                .unwrap_or(def_w);
            let diff_prev = args.get("diff_prev").and_then(Value::as_bool).unwrap_or(false);
            let region = args.get("region").and_then(|r| {
                Some((
                    r.get("x")?.as_i64()? as i32,
                    r.get("y")?.as_i64()? as i32,
                    r.get("width")?.as_i64()? as i32,
                    r.get("height")?.as_i64()? as i32,
                ))
            });
            if diff_prev {
                match pc_control::capture_screen_diff(max_w, q, region) {
                    Ok(pc_control::ScreenDiffCapture::Unchanged { changed_pct }) => ok_text(format!(
                        "UNCHANGED ({changed_pct:.2}% pixels changed vs previous screenshot; 0 vision tokens spent)."
                    )),
                    Ok(pc_control::ScreenDiffCapture::Changed {
                        capture: cap,
                        changed_pct,
                        cropped_diff,
                    }) => json!({
                        "content": [
                            {
                                "type": "image",
                                "data": cap.base64_data,
                                "mimeType": cap.mime_type
                            },
                            {
                                "type": "text",
                                "text": format!(
                                    "Diff-captured {}x{} {} ({:.1}% changed, cropped={cropped_diff}, origin ({}, {}), real {}x{}). Pass screenshot_width={} screenshot_height={} (+ origin offsets) to pc_mouse.",
                                    cap.image_width, cap.image_height, cap.mime_type,
                                    changed_pct,
                                    cap.screen_x, cap.screen_y,
                                    cap.screen_width, cap.screen_height,
                                    cap.image_width, cap.image_height
                                )
                            }
                        ]
                    }),
                    Err(e) => err_text(e),
                }
            } else {
                match pc_control::capture_screen_opt(max_w, q, region) {
                    Ok(cap) => json!({
                        "content": [
                            {
                                "type": "image",
                                "data": cap.base64_data,
                                "mimeType": cap.mime_type
                            },
                            {
                                "type": "text",
                                "text": format!(
                                    "Captured {}x{} {} (origin ({}, {}), real {}x{}). Pass screenshot_width={} screenshot_height={} (+ region offsets via origin) to pc_mouse.",
                                    cap.image_width, cap.image_height, cap.mime_type,
                                    cap.screen_x, cap.screen_y,
                                    cap.screen_width, cap.screen_height,
                                    cap.image_width, cap.image_height
                                )
                            }
                        ]
                    }),
                    Err(e) => err_text(e),
                }
            }
        }
        "pc_list_windows" => {
            if let Err(e) = crate::pc_overlay::begin_pc_action("Listando ventanas") {
                return err_text(e);
            }
            let list = pc_control::list_windows();
            let rows: Vec<Vec<String>> = list
                .into_iter()
                .map(|w| {
                    vec![
                        w.title.chars().take(72).collect(),
                        w.x.to_string(),
                        w.y.to_string(),
                        w.width.to_string(),
                        w.height.to_string(),
                        if w.minimized { "min" } else { "-" }.to_string(),
                        if w.active { "active" } else { "-" }.to_string(),
                    ]
                })
                .collect();
            ok_text(to_toon_table(
                "windows",
                &["title", "x", "y", "w", "h", "min", "act"],
                &rows,
            ))
        }
        "pc_focus_window" => {
            let title = ["title", "title_contains", "window_title", "query"]
                .iter()
                .find_map(|k| {
                    args.get(*k)
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                })
                .unwrap_or("");
            match pc_control::focus_window(title) {
                Ok(msg) => ok_text(msg),
                Err(e) => err_text(e),
            }
        }
        "pc_mouse" => {
            let action = match args.get("action").and_then(|v| v.as_str()).unwrap_or("") {
                "move" => MouseAction::Move,
                "click" => MouseAction::Click,
                "double_click" => MouseAction::DoubleClick,
                "right_click" => MouseAction::RightClick,
                "drag" => MouseAction::Drag,
                "scroll" => MouseAction::Scroll,
                other => return err_text(format!("Unknown mouse action `{other}`")),
            };
            let Some(x) = args.get("x").and_then(|v| v.as_f64()) else {
                return err_text("Missing `x`".into());
            };
            let Some(y) = args.get("y").and_then(|v| v.as_f64()) else {
                return err_text("Missing `y`".into());
            };

            let coord_space = args
                .get("coord_space")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase());
            let (sx, sy, ex, ey) = if matches!(
                coord_space.as_deref(),
                Some("normalized_1000") | Some("normalized")
            ) {
                let (vx, vy, vw, vh) = pc_control::screen_bounds();
                let (sx, sy) = pc_control::map_normalized_1000_to_screen(x, y, vx, vy, vw, vh);
                let end = match (
                    args.get("end_x").and_then(|v| v.as_f64()),
                    args.get("end_y").and_then(|v| v.as_f64()),
                ) {
                    (Some(ex_f), Some(ey_f)) => {
                        let (ex, ey) =
                            pc_control::map_normalized_1000_to_screen(ex_f, ey_f, vx, vy, vw, vh);
                        (Some(ex), Some(ey))
                    }
                    _ => (None, None),
                };
                (sx, sy, end.0, end.1)
            } else if let (Some(sw), Some(sh)) = (
                args.get("screenshot_width").and_then(|v| v.as_u64()),
                args.get("screenshot_height").and_then(|v| v.as_u64()),
            ) {
                let (vx, vy, vw, vh) = pc_control::screen_bounds();
                let (sx, sy) = pc_control::map_image_to_screen(x, y, sw as u32, sh as u32, vx, vy, vw, vh);
                let end = match (
                    args.get("end_x").and_then(|v| v.as_f64()),
                    args.get("end_y").and_then(|v| v.as_f64()),
                ) {
                    (Some(ex_f), Some(ey_f)) => {
                        let (ex, ey) = pc_control::map_image_to_screen(
                            ex_f, ey_f, sw as u32, sh as u32, vx, vy, vw, vh,
                        );
                        (Some(ex), Some(ey))
                    }
                    _ => (None, None),
                };
                (sx, sy, end.0, end.1)
            } else {
                (
                    x.round() as i32,
                    y.round() as i32,
                    args.get("end_x").and_then(|v| v.as_f64()).map(|v| v.round() as i32),
                    args.get("end_y").and_then(|v| v.as_f64()).map(|v| v.round() as i32),
                )
            };

            let scroll_delta = args
                .get("scroll_delta")
                .and_then(|v| v.as_i64())
                .unwrap_or(-3) as i32;
            match pc_control::mouse_action(action, sx, sy, ex, ey, scroll_delta) {
                Ok(()) => ok_text(format!("Executed mouse `{action:?}` at screen ({sx}, {sy})")),
                Err(e) => err_text(e),
            }
        }
        "pc_keyboard" => {
            let text = args.get("text").and_then(|v| v.as_str());
            let keys = args.get("keys").and_then(|v| v.as_str());
            if text.is_none() && keys.is_none() {
                return err_text("Provide `text` and/or `keys`".into());
            }
            match pc_control::keyboard_action(text, keys) {
                Ok(()) => ok_text("Keyboard input sent cleanly.".into()),
                Err(e) => err_text(e),
            }
        }
        "pc_launch_app" => {
            let target = args.get("target").and_then(|v| v.as_str()).unwrap_or("");
            match pc_control::launch_app(target) {
                Ok(()) => ok_text(format!("Launched `{target}`")),
                Err(e) => err_text(e),
            }
        }
        "pc_annotate" => {
            let label = args.get("label").and_then(Value::as_str).unwrap_or("Guía").trim();
            let ttl_ms = args.get("ttl_ms").and_then(Value::as_u64).unwrap_or(4500);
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
                    _ => return err_text(format!("No UI control matching `{target}`. Provide x/y/width/height.")),
                }
            } else if let (Some(x), Some(y)) = (
                args.get("x").and_then(Value::as_i64),
                args.get("y").and_then(Value::as_i64),
            ) {
                let w = args.get("width").and_then(Value::as_i64).unwrap_or(120).clamp(16, 2000) as i32;
                let h = args.get("height").and_then(Value::as_i64).unwrap_or(44).clamp(16, 1200) as i32;
                [x as i32, y as i32, w, h]
            } else {
                return err_text("Provide `target` or (`x`, `y`) for `pc_annotate`.".into());
            };
            crate::pc_overlay::clear_pc_control_abort();
            crate::pc_overlay::set_annotation(rect, label, ttl_ms);
            ok_text(format!("Annotated {:?} with `{label}` for {ttl_ms}ms (Guide Mode, 0 clicks).", rect))
        }
        _ => err_text(format!("Unknown PC tool `{name}`")),
    }
}
