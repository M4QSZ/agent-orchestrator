//! Resolutor semántico de controles UIA y ejecutor `pc_act` a 0 tokens de visión.

use super::{MouseAction, UiControlNode, inspect_ui_tree, keyboard_action, mouse_action};

/// Selecciona el nodo UIA con mejor puntuación por coincidencia exacta o parcial
/// sobre `name`, `automation_id` y `control_type` opcional.
pub fn find_best_ui_node<'a>(
    nodes: &'a [UiControlNode],
    target: &str,
    control_type: Option<&str>,
) -> Option<&'a UiControlNode> {
    let q = target.trim().to_ascii_lowercase();
    if q.is_empty() {
        return None;
    }
    let type_filter = control_type
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    nodes
        .iter()
        .filter_map(|n| {
            let ct = n.control_type.to_ascii_lowercase();
            if let Some(ref tf) = type_filter
                && !ct.contains(tf)
            {
                return None;
            }
            let name = n.name.to_ascii_lowercase();
            let aid = n.automation_id.to_ascii_lowercase();
            let mut score = 0usize;
            if name == q || aid == q {
                score += 100;
            } else {
                if name.contains(&q) {
                    score += 60;
                }
                if aid.contains(&q) {
                    score += 50;
                }
            }
            if score == 0 {
                return None;
            }
            // En caso de empate prioriza controles interactivos sobre texto estático (Windows UIA, macOS AX, Linux AT-SPI2).
            if matches!(
                ct.as_str(),
                "button"
                    | "pushbutton"
                    | "togglebutton"
                    | "menubutton"
                    | "popupbutton"
                    | "radiobutton"
                    | "edit"
                    | "textfield"
                    | "textarea"
                    | "entry"
                    | "menuitem"
                    | "tabitem"
                    | "tab"
                    | "pagetab"
                    | "checkbox"
                    | "combobox"
                    | "hyperlink"
                    | "link"
            ) {
                score += 15;
            }
            Some((score, n))
        })
        .max_by_key(|(s, _)| *s)
        .map(|(_, n)| n)
}

/// Localiza un control mediante UI Automation y ejecuta `click`, `double_click`,
/// `right_click` o `type` sin consumir tokens de visión.
pub fn act_on_ui_control(
    window_query: Option<&str>,
    target: &str,
    control_type: Option<&str>,
    action: &str,
    text: Option<&str>,
) -> Result<String, String> {
    // 1) Intenta primero UIA3 en background (InvokePattern / ValuePattern / TogglePattern / SelectionItemPattern)
    //    para operar controles Win32/Electron sin mover el cursor ni robar foco al usuario.
    if let Some(res) = super::try_uia_background_act(window_query, target, control_type, action, text) {
        return res;
    }

    let snap = inspect_ui_tree(window_query, 100)?;
    let Some(node) = find_best_ui_node(&snap.nodes, target, control_type) else {
        return Err(format!(
            "No UIA control matching `{target}` in `{}` ({} controls inspected); fallback to pc_screenshot.",
            snap.window_title,
            snap.nodes.len()
        ));
    };
    let act_norm = action.trim().to_ascii_lowercase();
    match act_norm.as_str() {
        "double_click" => {
            mouse_action(MouseAction::DoubleClick, node.cx, node.cy, None, None, 0)?;
        }
        "right_click" => {
            mouse_action(MouseAction::RightClick, node.cx, node.cy, None, None, 0)?;
        }
        "type" => {
            mouse_action(MouseAction::Click, node.cx, node.cy, None, None, 0)?;
            std::thread::sleep(std::time::Duration::from_millis(60));
            if let Some(t) = text {
                keyboard_action(Some(t), None)?;
            }
        }
        _ => {
            mouse_action(MouseAction::Click, node.cx, node.cy, None, None, 0)?;
        }
    }
    Ok(format!(
        "OK `{act_norm}` on {} `{}` at ({}, {}) in `{}` (0 vision tokens).",
        node.control_type, node.name, node.cx, node.cy, snap.window_title
    ))
}
