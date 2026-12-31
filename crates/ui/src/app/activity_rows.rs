//! Renderizado unificado de pasos de actividad y burbujas de steer en línea.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn split_activity_step(text: &str) -> (String, Option<String>) {
        let (raw_verb, raw_detail) = if let Some((a, b)) = text.split_once(": ")
            && a.chars().count() <= 36
        {
            (a.to_string(), Some(b.to_string()))
        } else if let Some((a, b)) = text.split_once(" · ")
            && a.chars().count() <= 36
        {
            (a.to_string(), Some(b.to_string()))
        } else {
            (text.to_string(), None)
        };
        let cleaned_detail = raw_detail.map(|d| Self::clean_step_summary(&d)).filter(|d| !d.is_empty());
        if raw_verb.eq_ignore_ascii_case("paso")
            && let Some(ref d) = cleaned_detail
        {
            let dl = d.to_ascii_lowercase();
            if dl.contains("herramienta mcp") || dl.contains("call_mcp_tool") {
                return ("Herramienta".into(), Some(d.clone()));
            }
            if dl.contains("estado de proceso") || dl.contains("manage_task") {
                return ("Tarea".into(), Some(d.clone()));
            }
        }
        (raw_verb, cleaned_detail)
    }

    pub(in crate::app) fn clean_step_summary(raw: &str) -> String {
        let mut s = raw.trim().to_string();
        for suffix in [
            " (ACTIVE)",
            " (PENDING)",
            " (RUNNING)",
            " (DONE)",
            " (COMPLETED)",
            " (IN_PROGRESS)",
        ] {
            if let Some(stripped) = s.strip_suffix(suffix) {
                s = stripped.trim().to_string();
            }
        }
        for prefix in [
            "\"C:\\\\WINDOWS\\\\System32\\\\WindowsPowerShell\\\\v1.0\\\\powershell.exe\" -Command ",
            "\"C:\\WINDOWS\\System32\\WindowsPowerShell\\v1.0\\powershell.exe\" -Command ",
            "powershell.exe -Command ",
            "cmd /C ",
        ] {
            if let Some(rest) = s.strip_prefix(prefix) {
                s = rest.trim().trim_matches('\'').trim_matches('"').to_string();
                break;
            }
        }
        match s.to_ascii_lowercase().as_str() {
            "call_mcp_tool" => "herramienta MCP".into(),
            "manage_task" => "estado de proceso".into(),
            "update_steps" => "actualizando lista".into(),
            _ => s,
        }
    }

    /// Sleek right-aligned inline pill for mid-run `Guiar` corrections nestled at the exact step.
    pub(in crate::app) fn render_steer_inline_row(
        turn_id: usize,
        idx: usize,
        summary: &str,
        is_dark: bool,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
    ) -> impl IntoElement {
        let (seen, time, via, text) = parse_steer_entry(summary);
        let pill_bg = if is_dark { rgba(0xffffff10) } else { rgba(0x00000008) };
        let pill_border = if is_dark { rgba(0xffffff1a) } else { rgba(0x00000014) };
        let tip = if seen {
            match via {
                Some(v) if !time.is_empty() => format!("Guía leída en vivo a las {time} ({v})"),
                _ if !time.is_empty() => format!("Guía leída en vivo a las {time}"),
                _ => "Guía leída en vivo por la IA".to_string(),
            }
        } else if !time.is_empty() {
            format!("Guía enviada a las {time} · esperando lectura de la IA")
        } else {
            "Guía enviada · esperando lectura de la IA".to_string()
        };

        h_flex()
            .w_full()
            .justify_end()
            .py(ui_px(2.5))
            .child(
                h_flex()
                    .id(("steer-inline-pill", turn_id.wrapping_mul(128).wrapping_add(idx)))
                    .max_w(ui_px(460.))
                    .px_3()
                    .py_1()
                    .gap_1p5()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .bg(pill_bg)
                    .border_1()
                    .border_color(pill_border)
                    .items_center()
                    .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(fg)
                            .whitespace_normal()
                            .child(text.to_string()),
                    )
                    .child(if seen {
                        Icon::new(LucideIconName::Check)
                            .size(ui_px(11.))
                            .text_color(muted)
                            .into_any_element()
                    } else {
                        crate::usage_ring::orbital_arc(
                            ("steer-inline-arc", turn_id.wrapping_mul(128).wrapping_add(idx)),
                            11.,
                            muted,
                            is_dark,
                        )
                    }),
            )
    }

    pub(in crate::app) fn subagent_engine_kind(engine: &str, model: &str) -> AgentKind {
        let e = engine.to_ascii_lowercase();
        let m = model.to_ascii_lowercase();
        if e.contains("claude") || m.contains("claude") {
            AgentKind::ClaudeCode
        } else if e.contains("codex")
            || e.contains("openai")
            || m.starts_with("gpt")
            || m.starts_with("o1")
            || m.starts_with("o3")
            || m.starts_with("o4")
        {
            AgentKind::CodexCli
        } else if e.contains("antigravity")
            || e.contains("agy")
            || e.contains("gemini")
            || m.contains("gemini")
        {
            AgentKind::Antigravity
        } else {
            AgentKind::OpenCode
        }
    }
}
