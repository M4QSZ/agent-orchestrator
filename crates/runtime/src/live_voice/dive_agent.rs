//! In-process Perception-Reasoning-Action (PRA) worker for **Dive In Mode**.
//!
//! Replaces the slow coding-CLI cold-start (`5–25s` + chat bubbles) with a lightweight direct
//! `provider_api` loop (`<1s` first action, ~260-token prompt, 0 `AGENTS.md`, 0 MCP spawn,
//! 0 chat bubbles) and real **barge-in** cancellation via `DIVE_RUN_GEN`.

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::Deserialize;

use crate::cdp_browser::list_cdp_pages;
use crate::pc_control::{self, MouseAction};

use super::cdp_probe::any_cdp_port_listening;
use super::dive_agent_backend::call_fast_pra_model;
use super::voice_reflex::{
    BrowserTabAction, SearchEngine, VoiceReflex, execute_voice_reflex, fold_latin_diacritics,
};
use super::{LiveVoiceContext, LiveVoiceEvent, LiveVoiceState};

const MAX_PRA_STEPS: usize = 6;
static DIVE_RUN_GEN: AtomicU64 = AtomicU64::new(1);

const DIVE_PRA_SYSTEM_PROMPT: &str = "\
You are Cockpit Dive In, a fast multimodal desktop automation & vision worker (Windows/macOS/Linux).
Respond ONLY with a single JSON object (no markdown fences, no prose):
{\"action\":\"click|click_xy|double_click_xy|right_click_xy|move_xy|type|hotkey|scroll|launch|focus|browser_tab|browser_search|annotate|annotate_xy|done|ask_code_agent\",\
\"target\":\"#id or control/app/window/url/query\",\"x\":500,\"y\":500,\"text\":\"optional\",\"keys\":\"optional\",\
\"delta\":-6,\"engine\":\"google|youtube|github\",\"label\":\"clear ES/EN status or visual answer\"}
Rules:
- Prefer `#id` from UIA controls for `click`/`type` when the target is listed in Controls.
- When a screenshot is attached, INSPECT IT CAREFULLY (thumbnails/miniaturas, images, icons, text, layout):
  - For visual questions/reviews (e.g. 'mira/ve esta miniatura', 'qué dice', 'qué opinas'), return `done` with a concrete, helpful `label` describing what you actually see (<=180 chars, user's language).
  - For clicking/opening/pointing at a visual element (thumbnail, video, image, canvas button) not in UIA, use `click_xy`/`double_click_xy`/`move_xy`/`annotate_xy` with normalized `x,y` in `0..=1000` (0,0=top-left, 1000,1000=bottom-right).
- Use `browser_tab` (target=url or 'new'/'close'/'next'/'prev') or `browser_search` (target=query, engine=google|youtube|github) for web tasks.
- Use `annotate`/`annotate_xy` in guide_only mode (never click/type in guide_only).
- Return `done` with a clear `label` once the user's goal is achieved.
- Return `ask_code_agent` ONLY if the task requires editing code files or running terminal commands.";

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub(super) struct PraAction {
    pub action: String,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub x: Option<i32>,
    #[serde(default)]
    pub y: Option<i32>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub keys: String,
    #[serde(default)]
    pub delta: i32,
    #[serde(default)]
    pub engine: String,
    #[serde(default)]
    pub label: String,
}

/// Cancels any currently running in-process PRA loop (barge-in when the user speaks again).
pub fn cancel_active_pra_run() -> u64 {
    DIVE_RUN_GEN.fetch_add(1, Ordering::AcqRel) + 1
}

/// Returns `true` if the user explicitly asked to escalate to the full coding chat agent.
pub fn wants_code_agent_escalation(utterance: &str) -> bool {
    let low = super::voice_reflex::fold_latin_diacritics(utterance);
    [
        "agente de codigo",
        "dile al agente",
        "dile al chat",
        "en el chat",
        "ask the code agent",
        "send to chat",
        "in the chat",
    ]
    .iter()
    .any(|k| low.contains(k))
}

/// Parses a model response into a [`PraAction`], tolerating optional ```json fences.
pub(super) fn parse_pra_action(raw: &str) -> Option<PraAction> {
    let trimmed = raw.trim();
    let json_slice = if let Some(start) = trimmed.find('{')
        && let Some(end) = trimmed.rfind('}')
        && end >= start
    {
        &trimmed[start..=end]
    } else {
        trimmed
    };
    serde_json::from_str::<PraAction>(json_slice).ok()
}

pub(super) fn pra_action_dedup_key(act: &PraAction) -> (String, String) {
    let kind = act.action.trim().to_ascii_lowercase();
    let detail = if !act.target.trim().is_empty() {
        act.target.trim().to_ascii_lowercase()
    } else if !act.keys.trim().is_empty() {
        act.keys.trim().to_ascii_lowercase()
    } else {
        act.text.trim().to_ascii_lowercase()
    };
    (kind, detail)
}

pub(super) fn is_compound_goal(utterance: &str) -> bool {
    let low = fold_latin_diacritics(utterance);
    [" y ", " and ", " luego ", " despues ", " then ", " after ", ","]
        .iter()
        .any(|sep| low.contains(sep))
}

pub(super) fn needs_visual_perception(utterance: &str, controls_count: usize, last_had_error: bool) -> bool {
    if last_had_error || controls_count < 4 {
        return true;
    }
    let low = fold_latin_diacritics(utterance);
    [
        "miniatura", "thumbnail", "imagen", "foto", "picture", "image", "video",
        "pantalla", "captura", "mira", "ve ", "ver ", "ves", "observa", "revisa",
        "analiza", "describe", "que dice", "que ves", "que hay", "que opinas",
        "como se ve", "color", "diseno", "icono", "icon", "look", "see ", "view ",
        "watch", "inspect", "what is", "what does", "arriba", "abajo", "izquierda",
        "derecha", "centro", "esquina", "rojo", "azul", "verde", "primer", "segund",
        "tercer", "ultim", "left", "right", "top", "bottom",
    ]
    .iter()
    .any(|kw| low.contains(kw))
}

pub(super) fn normalized_to_screen_xy(nx: i32, ny: i32, bounds: (i32, i32, i32, i32)) -> (i32, i32) {
    let (sx, sy, sw, sh) = bounds;
    let cx = sx + (nx.clamp(0, 1000) as i64 * sw.max(1) as i64 / 1000) as i32;
    let cy = sy + (ny.clamp(0, 1000) as i64 * sh.max(1) as i64 / 1000) as i32;
    (cx, cy)
}

fn is_terminal_single_shot_action(kind: &str) -> bool {
    matches!(
        kind,
        "launch" | "browser_tab" | "browser_search" | "hotkey" | "annotate" | "annotate_xy" | "move_xy"
    )
}

fn perceive_desktop_compact() -> (String, usize) {
    let windows: Vec<String> = pc_control::list_windows()
        .into_iter()
        .take(6)
        .map(|w| {
            let t: String = w.title.chars().take(36).collect();
            if w.active { format!("*{t}") } else { t }
        })
        .collect();
    let ui_snap = pc_control::inspect_ui_tree_quiet(None, 24)
        .ok()
        .or_else(pc_control::cached_ui_tree);
    let active_win = ui_snap.as_ref().map(|s| s.window_title.as_str()).unwrap_or("");
    let controls: Vec<String> = ui_snap
        .as_ref()
        .map(|s| {
            s.nodes
                .iter()
                .take(20)
                .map(|n| format!("#{} [{}] {}", n.id, n.control_type, n.name.chars().take(28).collect::<String>()))
                .collect()
        })
        .unwrap_or_default();
    let tabs: Vec<String> = if any_cdp_port_listening() {
        list_cdp_pages()
            .ok()
            .map(|p| {
                p.into_iter()
                    .take(6)
                    .map(|t| {
                        format!(
                            "{} ({})",
                            t.title.chars().take(28).collect::<String>(),
                            t.url.chars().take(40).collect::<String>()
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let mut out = String::new();
    if !active_win.is_empty() {
        out.push_str(&format!("ActiveWindow: {active_win}\n"));
    }
    if !windows.is_empty() {
        out.push_str(&format!("Windows: {}\n", windows.join(" | ")));
    }
    if !tabs.is_empty() {
        out.push_str(&format!("ChromeTabs: {}\n", tabs.join(" | ")));
    }
    let controls_count = controls.len();
    if !controls.is_empty() {
        out.push_str("Controls:\n");
        for c in controls {
            out.push_str("  ");
            out.push_str(&c);
            out.push('\n');
        }
    }
    (out, controls_count)
}

fn execute_pra_step(act: &PraAction, guide_only: bool) -> Result<String, String> {
    let kind = act.action.trim().to_ascii_lowercase();
    let bounds = pc_control::screen_bounds();
    if guide_only && !matches!(kind.as_str(), "annotate" | "annotate_xy" | "done" | "ask_code_agent") {
        let (rx, ry) = match (act.x, act.y) {
            (Some(nx), Some(ny)) => normalized_to_screen_xy(nx, ny, bounds),
            _ => (bounds.0 + bounds.2 / 2, bounds.1 + bounds.3 / 2),
        };
        let rect = [rx - 90, ry - 28, 180, 56];
        let lbl = if act.label.is_empty() { &act.target } else { &act.label };
        crate::pc_overlay::set_annotation(rect, lbl, 4_000);
        return Ok(format!("Guía: {lbl}"));
    }
    match kind.as_str() {
        "click" => pc_control::act_on_ui_control(None, &act.target, None, "click", None),
        "click_xy" | "double_click_xy" | "right_click_xy" | "move_xy" => {
            let (nx, ny) = (
                act.x.ok_or_else(|| "Missing `x` for coordinate action.".to_string())?,
                act.y.ok_or_else(|| "Missing `y` for coordinate action.".to_string())?,
            );
            let (px, py) = normalized_to_screen_xy(nx, ny, bounds);
            let ma = match kind.as_str() {
                "double_click_xy" => MouseAction::DoubleClick,
                "right_click_xy" => MouseAction::RightClick,
                "move_xy" => MouseAction::Move,
                _ => MouseAction::Click,
            };
            pc_control::mouse_action(ma, px, py, None, None, 0)?;
            Ok(format!("{kind} ({px},{py})"))
        }
        "annotate_xy" => {
            let (nx, ny) = (act.x.unwrap_or(500), act.y.unwrap_or(500));
            let (px, py) = normalized_to_screen_xy(nx, ny, bounds);
            let rect = [px - 90, py - 50, 180, 100];
            let lbl = if act.label.is_empty() { &act.target } else { &act.label };
            crate::pc_overlay::set_annotation(rect, lbl, 5_000);
            crate::pc_overlay::set_cursor_target(px, py, Some(rect), "annotate", false);
            Ok(format!("Señalado `{lbl}` en ({px},{py})."))
        }
        "type" => {
            if !act.target.trim().is_empty() {
                pc_control::act_on_ui_control(None, &act.target, None, "type", Some(&act.text))
            } else {
                pc_control::keyboard_action(Some(&act.text), None)?;
                Ok(format!("Typed `{}`.", act.text.chars().take(36).collect::<String>()))
            }
        }
        "hotkey" => {
            let k = if !act.keys.is_empty() { &act.keys } else { &act.target };
            pc_control::keyboard_action(None, Some(k))?;
            Ok(format!("Hotkey `{k}`."))
        }
        "scroll" => {
            let (sx, sy, sw, sh) = pc_control::screen_bounds();
            let (cx, cy) = pc_control::cursor_position().unwrap_or((sx + sw / 2, sy + sh / 2));
            let d = if act.delta == 0 { -6 } else { act.delta };
            pc_control::mouse_action(MouseAction::Scroll, cx, cy, None, None, d)?;
            Ok(format!("Scrolled {d}."))
        }
        "launch" => {
            pc_control::launch_app(&act.target)?;
            Ok(format!("Launched `{}`.", act.target))
        }
        "focus" => pc_control::focus_window(&act.target),
        "browser_tab" => {
            let t = act.target.trim();
            let action = match t.to_ascii_lowercase().as_str() {
                "" | "new" => BrowserTabAction::New,
                "close" => BrowserTabAction::Close,
                "next" => BrowserTabAction::Next,
                "prev" | "previous" => BrowserTabAction::Prev,
                _ if t.starts_with("http") => BrowserTabAction::OpenUrl { url: t.into() },
                _ => BrowserTabAction::SwitchByTitle { query: t.into() },
            };
            execute_voice_reflex(&VoiceReflex::BrowserTab { action })
        }
        "browser_search" => {
            let eng = match act.engine.trim().to_ascii_lowercase().as_str() {
                "youtube" => SearchEngine::YouTube,
                "github" => SearchEngine::GitHub,
                "wikipedia" => SearchEngine::Wikipedia,
                _ => SearchEngine::Google,
            };
            execute_voice_reflex(&VoiceReflex::BrowserTab {
                action: BrowserTabAction::Search {
                    engine: eng,
                    query: act.target.clone(),
                },
            })
        }
        "annotate" => {
            let (sx, sy, sw, sh) = pc_control::screen_bounds();
            let rect = [sx + sw / 2 - 120, sy + sh / 2 - 24, 240, 48];
            let lbl = if act.label.is_empty() { &act.target } else { &act.label };
            crate::pc_overlay::set_annotation(rect, lbl, 4_000);
            Ok(format!("Annotated `{lbl}`."))
        }
        other => Err(format!("Unknown PRA action `{other}`.")),
    }
}

/// Runs the in-process PRA loop for `utterance`.
/// Returns `Ok(Some(summary))` if handled in-process, `Ok(None)` if it should escalate to the chat agent.
pub fn run_in_process_pra(
    utterance: &str,
    _ctx: &Arc<Mutex<LiveVoiceContext>>,
    guide_only: bool,
    dry_run: bool,
    ev_tx: &flume::Sender<LiveVoiceEvent>,
) -> Result<Option<String>, String> {
    if wants_code_agent_escalation(utterance) {
        return Ok(None);
    }
    let my_gen = cancel_active_pra_run();
    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::ExecutingTool));
    let mut history: Vec<String> = Vec::new();
    let mut seen_actions: HashSet<(String, String)> = HashSet::new();
    let compound_goal = is_compound_goal(utterance);
    let mut last_had_error = false;
    let mut final_summary = String::new();

    for step in 1..=MAX_PRA_STEPS {
        if DIVE_RUN_GEN.load(Ordering::Acquire) != my_gen {
            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
            return Ok(Some("Interrumpido por nueva orden.".into()));
        }
        if crate::pc_overlay::check_not_aborted().is_err() {
            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
            return Ok(Some("Detenido.".into()));
        }

        let _ = crate::pc_overlay::begin_pc_action(&format!("Pensando ({step}/{MAX_PRA_STEPS})…"));
        let (perception, controls_count) = perceive_desktop_compact();
        let use_vision = needs_visual_perception(utterance, controls_count, last_had_error);
        let screen_cap = if use_vision {
            pc_control::capture_screen_opt_quiet(1024, 68, None).ok()
        } else {
            None
        };
        let mode_str = if guide_only {
            "guide_only"
        } else if dry_run {
            "dry_run"
        } else {
            "drive"
        };
        let vision_note = if screen_cap.is_some() {
            "Screenshot: attached (use normalized x,y in 0..=1000 for visual elements/thumbnails)\n"
        } else {
            ""
        };
        let prompt = format!(
            "Goal: {utterance}\nMode: {mode_str}\nStep: {step}/{MAX_PRA_STEPS}\nPrior: {}\n{vision_note}{perception}",
            if history.is_empty() { "none".into() } else { history.join(" -> ") }
        );

        let image_ref = screen_cap
            .as_ref()
            .map(|c| (c.mime_type.as_str(), c.base64_data.as_str()));
        let reply = match call_fast_pra_model(DIVE_PRA_SYSTEM_PROMPT, &prompt, image_ref) {
            Ok(r) => r,
            Err(e) if e == "no_direct_provider" => {
                let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
                return Ok(None);
            }
            Err(e) => {
                let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
                return Err(e);
            }
        };

        if DIVE_RUN_GEN.load(Ordering::Acquire) != my_gen {
            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
            return Ok(Some("Redirigido por nueva orden.".into()));
        }

        let Some(act) = parse_pra_action(&reply) else {
            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
            return Ok(Some(reply.chars().take(90).collect()));
        };

        if act.action.eq_ignore_ascii_case("ask_code_agent") {
            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
            return Ok(None);
        }
        if act.action.eq_ignore_ascii_case("done") {
            final_summary = if act.label.is_empty() { "Listo.".into() } else { act.label };
            break;
        }

        let dedup_key = pra_action_dedup_key(&act);
        if !matches!(dedup_key.0.as_str(), "scroll" | "click" | "type")
            && !seen_actions.insert(dedup_key.clone())
        {
            if final_summary.is_empty() {
                final_summary = "Listo.".into();
            }
            break;
        }

        let step_label = if !act.label.is_empty() {
            act.label.clone()
        } else {
            format!("{} {}", act.action, act.target)
        };
        let _ = ev_tx.send(LiveVoiceEvent::ToolDispatched {
            tool: "dive_pra".into(),
            summary: step_label.clone(),
        });

        match execute_pra_step(&act, guide_only) {
            Ok(res) => {
                last_had_error = false;
                history.push(format!("{}: {res}", act.action));
                final_summary = step_label;
                if !compound_goal && is_terminal_single_shot_action(&dedup_key.0) {
                    break;
                }
            }
            Err(err) => {
                last_had_error = true;
                history.push(format!("ERR({}): {err}", act.action));
                final_summary = err;
            }
        }
        let settle_ms = if matches!(dedup_key.0.as_str(), "launch" | "browser_tab" | "browser_search") {
            420
        } else {
            120
        };
        std::thread::sleep(std::time::Duration::from_millis(settle_ms));
    }

    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
    Ok(Some(final_summary))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pra_json_with_or_without_fences() {
        let fenced = "```json\n{\"action\":\"browser_search\",\"target\":\"rust async\",\"engine\":\"google\",\"label\":\"Buscando rust\"}\n```";
        let act = parse_pra_action(fenced).expect("should parse fenced JSON");
        assert_eq!(act.action, "browser_search");
        assert_eq!(act.target, "rust async");
        assert_eq!(act.engine, "google");
        assert!(wants_code_agent_escalation("dile al agente de código que arregle el test"));
        assert!(!wants_code_agent_escalation("abre youtube y pon música"));
    }
}
