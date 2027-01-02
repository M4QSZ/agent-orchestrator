//! Resolutor semántico y por `#id` de controles UIA/AX + ejecutor `pc_act` a 0 tokens de visión.
//!
//! Bucle rápido accessibility-first de Modo Dive In (macOS, Windows y Linux):
//! - Cachea el último `UiTreeSnapshot` (TTL 15s) para resolver referencias `#1`, `[2]` o `3` en O(1)
//!   sin volver a recorrer el árbol ni tomar capturas.
//! - Ilumina la caja del elemento objetivo y vuela el cursor personalizado de Cockpit hacia `(cx, cy)`.
//! - Protege campos sensibles (contraseñas / tarjetas) y acciones destructivas si `confirm_destructive` está activo.

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::{
    MouseAction, UiControlNode, UiTreeSnapshot, inspect_ui_tree, keyboard_action, mouse_action,
};

struct CachedUiTree {
    snapshot: UiTreeSnapshot,
    captured_at: Instant,
}

static LAST_UI_TREE: OnceLock<Mutex<Option<CachedUiTree>>> = OnceLock::new();
const UI_TREE_CACHE_TTL: Duration = Duration::from_secs(45);

#[derive(serde::Serialize, serde::Deserialize)]
struct PersistedUiTree {
    captured_at_ms: i64,
    snapshot: UiTreeSnapshot,
}

fn ui_tree_cache_file() -> std::path::PathBuf {
    std::env::temp_dir().join("cockpit_last_ui_tree.json")
}

pub fn store_cached_ui_tree(snapshot: UiTreeSnapshot) {
    let lock = LAST_UI_TREE.get_or_init(|| Mutex::new(None));
    if let Ok(mut g) = lock.lock() {
        *g = Some(CachedUiTree {
            snapshot: snapshot.clone(),
            captured_at: Instant::now(),
        });
    }
    let payload = PersistedUiTree {
        captured_at_ms: chrono::Utc::now().timestamp_millis(),
        snapshot,
    };
    if let Ok(bytes) = serde_json::to_vec(&payload) {
        let _ = std::fs::write(ui_tree_cache_file(), bytes);
    }
}

/// Returns the most recently inspected `UiTreeSnapshot` if still fresh (`<= 45s`),
/// falling back to the cross-process temp cache so `#id` targets stay O(1) across MCP restarts.
pub fn cached_ui_tree() -> Option<UiTreeSnapshot> {
    let lock = LAST_UI_TREE.get_or_init(|| Mutex::new(None));
    if let Ok(g) = lock.lock()
        && let Some(entry) = g.as_ref()
        && entry.captured_at.elapsed() <= UI_TREE_CACHE_TTL
    {
        return Some(entry.snapshot.clone());
    }
    let raw = std::fs::read(ui_tree_cache_file()).ok()?;
    let persisted: PersistedUiTree = serde_json::from_slice(&raw).ok()?;
    let age_ms = chrono::Utc::now()
        .timestamp_millis()
        .saturating_sub(persisted.captured_at_ms);
    if age_ms >= 0 && (age_ms as u64) <= UI_TREE_CACHE_TTL.as_millis() as u64 {
        Some(persisted.snapshot)
    } else {
        None
    }
}

/// Parses an element reference such as `"#3"`, `"[3]"`, `"ref:3"`, or `"3"` into its numeric node ID.
pub fn parse_element_ref_id(raw: &str) -> Option<usize> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let digits = if let Some(rest) = s.strip_prefix('#') {
        rest.trim()
    } else if let Some(rest) = s.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
        rest.trim()
    } else if let Some(rest) = s.strip_prefix("ref:").or_else(|| s.strip_prefix("id:")) {
        rest.trim()
    } else if s.bytes().all(|b| b.is_ascii_digit()) {
        s
    } else {
        return None;
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<usize>().ok().filter(|&id| id > 0)
}

/// Returns `true` when a control is a password, passcode, or payment secret field.
pub fn is_sensitive_control(control_type: &str, name: &str, automation_id: &str) -> bool {
    let ct = control_type.to_ascii_lowercase();
    if ct.contains("securetext") || ct.contains("password") {
        return true;
    }
    let combined = format!(
        "{} {}",
        name.to_ascii_lowercase(),
        automation_id.to_ascii_lowercase()
    );
    [
        "password",
        "passcode",
        "contraseña",
        "clave secreta",
        "pin code",
        "credit card",
        "card number",
        "cvv",
        "cvc",
        "security code",
        "número de tarjeta",
    ]
    .iter()
    .any(|kw| combined.contains(kw))
}

/// Returns `true` when clicking/activating the target looks irreversible or financial.
pub fn is_destructive_target(name: &str, action: &str) -> bool {
    if matches!(action, "hover" | "focus" | "scroll") {
        return false;
    }
    let low = name.trim().to_ascii_lowercase();
    if low.is_empty() {
        return false;
    }
    [
        "delete permanently",
        "permanently delete",
        "empty trash",
        "erase disk",
        "format drive",
        "factory reset",
        "delete account",
        "borrar permanentemente",
        "vaciar papelera",
        "eliminar cuenta",
        "formatear",
        "pay now",
        "complete purchase",
        "place order",
        "confirm payment",
        "pagar ahora",
        "confirmar compra",
    ]
    .iter()
    .any(|kw| low.contains(kw))
}

/// Selecciona el nodo UIA con mejor puntuación por `#id`, coincidencia exacta o parcial
/// sobre `name`, `automation_id` y `control_type` opcional.
pub fn find_best_ui_node<'a>(
    nodes: &'a [UiControlNode],
    target: &str,
    control_type: Option<&str>,
) -> Option<&'a UiControlNode> {
    if let Some(ref_id) = parse_element_ref_id(target)
        && let Some(hit) = nodes.iter().find(|n| n.id == ref_id)
    {
        return Some(hit);
    }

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

/// Localiza un control mediante UI Automation / Accessibility y ejecuta `click`, `double_click`,
/// `right_click`, `hover`, `focus`, `scroll`, `type` o `clear_and_type` sin consumir tokens de visión.
pub fn act_on_ui_control(
    window_query: Option<&str>,
    target: &str,
    control_type: Option<&str>,
    action: &str,
    text: Option<&str>,
) -> Result<String, String> {
    act_on_ui_control_with_confirm(window_query, target, control_type, action, text, false)
}

/// Variant of [`act_on_ui_control`] with explicit `confirm` override for destructive actions.
pub fn act_on_ui_control_with_confirm(
    window_query: Option<&str>,
    target: &str,
    control_type: Option<&str>,
    action: &str,
    text: Option<&str>,
    confirm: bool,
) -> Result<String, String> {
    let act_norm = action.trim().to_ascii_lowercase();
    let overlay_st = crate::pc_overlay::load_state();

    // Fast path 0: numeric `#id` ref resolved directly from the cached Accessibility snapshot!
    let ref_id = parse_element_ref_id(target);
    let cached_hit = if let Some(id) = ref_id {
        cached_ui_tree().and_then(|snap| {
            let matches_win = window_query
                .map(str::trim)
                .filter(|q| !q.is_empty())
                .is_none_or(|q| snap.window_title.to_ascii_lowercase().contains(&q.to_ascii_lowercase()));
            if !matches_win {
                return None;
            }
            snap.nodes
                .iter()
                .find(|n| n.id == id)
                .cloned()
                .map(|node| (snap.window_title, node))
        })
    } else {
        None
    };

    if let Some((win_title, node)) = cached_hit {
        return execute_on_resolved_node(&win_title, &node, &act_norm, text, overlay_st.confirm_destructive, confirm);
    }

    let snap = inspect_ui_tree(window_query, 200)?;
    let Some(node) = find_best_ui_node(&snap.nodes, target, control_type).cloned() else {
        return Err(format!(
            "No UIA/AX control matching `{target}` in `{}` ({} controls inspected). Run `pc_ui_tree` (e.g. max_nodes: 200) to pick a `#id`, or use `cockpit_browser` / `pc_screenshot`.",
            snap.window_title,
            snap.nodes.len()
        ));
    };

    execute_on_resolved_node(
        &snap.window_title,
        &node,
        &act_norm,
        text,
        overlay_st.confirm_destructive,
        confirm,
    )
}

fn execute_on_resolved_node(
    window_title: &str,
    node: &UiControlNode,
    act_norm: &str,
    text: Option<&str>,
    confirm_destructive: bool,
    confirm: bool,
) -> Result<String, String> {
    if is_sensitive_control(&node.control_type, &node.name, &node.automation_id)
        && matches!(act_norm, "type" | "clear_and_type")
    {
        return Err(format!(
            "Paused for human input: `{}` ({}) looks like a password or payment field. Ask the user to enter sensitive credentials manually.",
            node.name, node.control_type
        ));
    }
    let target_rect = (node.width > 0 && node.height > 0)
        .then_some([node.x, node.y, node.width, node.height]);
    let is_click = !matches!(act_norm, "hover" | "move" | "scroll");
    let label = format!("{act_norm} · {}", node.name.chars().take(42).collect::<String>());

    // Dry-Run preview mode (OpenDive pattern): animate glowing cursor & highlight without injecting input.
    if crate::pc_overlay::is_dry_run() {
        let preview_label = format!("Dry-Run · {label}");
        let _ = crate::pc_overlay::begin_pc_action(&preview_label);
        if let Some(rect) = target_rect {
            crate::pc_overlay::set_annotation(rect, &preview_label, 3_500);
        } else {
            crate::pc_overlay::set_cursor_target(node.cx, node.cy, None, act_norm, false);
        }
        return Ok(format!(
            "[DRY RUN] Would `{act_norm}` on `{}` ({}) at ({}, {}) in `{window_title}`.",
            node.name, node.control_type, node.cx, node.cy
        ));
    }

    // Non-bypassable local physical confirmation gate (DeskDive pattern):
    // even if an LLM/MCP passes `confirm: true`, destructive/payment actions require physical Enter/UI click.
    if confirm_destructive && is_destructive_target(&node.name, act_norm) {
        let _ = confirm;
        let gate_id = crate::pc_overlay::request_physical_confirmation(
            &format!("{act_norm} on `{}` in `{window_title}`", node.name),
            &node.name,
            act_norm,
            window_title,
            target_rect,
            15_000,
        );
        crate::pc_overlay::wait_for_physical_confirmation(gate_id, Duration::from_secs(15))?;
    }

    crate::pc_overlay::begin_pc_action(&label)?;
    crate::pc_overlay::set_cursor_target(node.cx, node.cy, target_rect, act_norm, is_click);
    if is_click {
        let pause = crate::pc_overlay::preflight_pause_ms();
        if pause > 0 {
            std::thread::sleep(Duration::from_millis(pause));
            crate::pc_overlay::check_not_aborted()?;
        }
    }

    // Zero-cursor-theft fast path: invoke UIA3 / AX patterns directly on the resolved node
    // (works for BOTH `#id` refs and names!) while Cockpit's own glowing cursor animates above.
    if let Some(bg_res) = super::try_uia_background_act_on_node(window_title, node, act_norm, text) {
        return bg_res;
    }

    match act_norm {
        "hover" | "move" => {
            mouse_action(MouseAction::Move, node.cx, node.cy, None, None, 0)?;
        }
        "double_click" => {
            mouse_action(MouseAction::DoubleClick, node.cx, node.cy, None, None, 0)?;
        }
        "right_click" => {
            mouse_action(MouseAction::RightClick, node.cx, node.cy, None, None, 0)?;
        }
        "scroll" => {
            let delta = text
                .and_then(|t| t.trim().parse::<i32>().ok())
                .unwrap_or(-4);
            mouse_action(MouseAction::Scroll, node.cx, node.cy, None, None, delta)?;
        }
        "focus" => {
            mouse_action(MouseAction::Click, node.cx, node.cy, None, None, 0)?;
        }
        "clear_and_type" => {
            mouse_action(MouseAction::Click, node.cx, node.cy, None, None, 0)?;
            std::thread::sleep(std::time::Duration::from_millis(45));
            let select_all = if cfg!(target_os = "macos") {
                "cmd+a"
            } else {
                "ctrl+a"
            };
            keyboard_action(None, Some(select_all))?;
            std::thread::sleep(std::time::Duration::from_millis(20));
            keyboard_action(None, Some("backspace"))?;
            if let Some(t) = text {
                keyboard_action(Some(t), None)?;
            }
        }
        "type" => {
            mouse_action(MouseAction::Click, node.cx, node.cy, None, None, 0)?;
            std::thread::sleep(std::time::Duration::from_millis(45));
            if let Some(t) = text {
                keyboard_action(Some(t), None)?;
            }
        }
        _ => {
            mouse_action(MouseAction::Click, node.cx, node.cy, None, None, 0)?;
        }
    }
    Ok(format!(
        "OK `{act_norm}` on #{} {} `{}` at ({}, {}) in `{window_title}` (0 vision tokens).",
        node.id, node.control_type, node.name, node.cx, node.cy
    ))
}
