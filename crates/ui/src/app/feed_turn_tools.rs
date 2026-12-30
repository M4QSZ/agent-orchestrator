//! Rastro progresivo en vivo (últimas 3 acciones, no desplegable) con Brillo editorial.

use crate::readability::ui_px;
use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
struct LiveActivityItem {
    verb: String,
    detail: Option<String>,
}

fn live_action_verb(tool: &str, fallback: &str, is_en: bool) -> String {
    let low = tool.trim().to_ascii_lowercase();
    let bare = low.rsplit('/').next().unwrap_or(&low).rsplit("__").next().unwrap_or(&low);
    if low.contains("read") || low.contains("view_file") || bare == "fs_read_range" {
        if is_en { "Reading" } else { "Leyendo" }.into()
    } else if low.contains("search") || low.contains("grep") || low.contains("glob")
        || low.contains("find") || low.contains("fast_context") || low.contains("skeleton")
        || bare == "fs_tree"
    {
        if is_en { "Searching" } else { "Buscando" }.into()
    } else if low.contains("edit") || low.contains("write") || low.contains("patch") {
        if is_en { "Editing" } else { "Editando" }.into()
    } else if low.contains("verify") || low.contains("audit") || low.contains("test") || bare == "cockpit_rts" {
        if is_en { "Verifying" } else { "Verificando" }.into()
    } else if low.contains("bash") || low.contains("shell") || low.contains("command") || low.contains("exec") {
        if is_en { "Running" } else { "Ejecutando" }.into()
    } else if low.contains("chrome") || low.contains("browser") || low.contains("navigate") || low.contains("web") {
        if is_en { "Browsing" } else { "Navegando" }.into()
    } else if low.contains("delegate") || low.contains("subagent") || bare == "swarm" {
        if is_en { "Delegating" } else { "Delegando" }.into()
    } else if bare == "update_steps" || bare == "cockpit_tasks" || bare == "todowrite" {
        if is_en { "Planning" } else { "Actualizando plan" }.into()
    } else {
        fallback.to_string()
    }
}

fn classify_live_activity(tool: &str, sum: &str, is_en: bool) -> LiveActivityItem {
    let friendly = orchestrator_core::agent::friendly_activity(tool, sum);
    let (fallback_verb, raw_detail) = match friendly.split_once(" · ") {
        Some((v, rest)) => (v, Some(rest)),
        None => (friendly.as_str(), None),
    };
    let verb = live_action_verb(tool, fallback_verb, is_en);
    let detail = raw_detail.and_then(|rest| {
        let clean = if rest.contains('\\') || rest.contains('/') {
            short_file_label(rest)
        } else {
            clip_chars(rest, 76)
        };
        (!clean.trim().is_empty()).then_some(clean)
    });
    LiveActivityItem { verb, detail }
}

fn recent_activity_trail(tools: &[(String, String)], is_en: bool) -> Vec<LiveActivityItem> {
    let mut items: Vec<LiveActivityItem> = Vec::new();
    for (tool, sum) in tools {
        if tool == STEER_TOOL_KEY {
            continue;
        }
        let item = classify_live_activity(tool, sum, is_en);
        if items.last() != Some(&item) {
            items.push(item);
        }
    }
    let skip = items.len().saturating_sub(3);
    items.split_off(skip)
}

impl AgentCockpitApp {
    /// Standalone, left-aligned, non-expandable progressive activity trail (up to last 3 live steps).
    #[allow(clippy::too_many_arguments)]
    pub(in crate::app) fn render_turn_activity_section(
        &self,
        _thread_id: ThreadId,
        _turn_ix: usize,
        turn: &ChatTurn,
        _has_plan: bool,
        real_tool_count: usize,
        has_steers: bool,
        _analyzed_count: usize,
        _analyzed_tip: String,
        _show_tools: bool,
        is_active: bool,
        is_dark: bool,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        _header_hover: gpui::Rgba,
        _cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let pal = crate::theme::current_palette();
        let ok_col: gpui::Hsla = gpui::rgb_to_hsla(pal.ok);
        let err_col: gpui::Hsla = gpui::rgb_to_hsla(pal.err);
        let is_turn_error = turn.status == orchestrator_core::agent::AgentStatus::Error;
        let is_en = crate::i18n::current() == crate::i18n::UiLanguage::En;
        let trail = recent_activity_trail(&turn.tools, is_en);

        let mut col = v_flex().w_full().min_w_0().gap(ui_px(3.)).px_0p5().py(ui_px(2.));

        if is_active {
            if trail.is_empty() {
                let heading = crate::i18n::t("Thinking…", "Pensando…");
                col = col.child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .items_center()
                        .gap_2()
                        .child(crate::usage_ring::thinking_breath_dot(("think-breath-empty", turn.id), fg))
                        .child(crate::usage_ring::editorial_shimmer_text(("think-verb-empty", turn.id), heading, fg)),
                );
            } else {
                let len = trail.len();
                for (ix, item) in trail.into_iter().enumerate() {
                    let is_current = ix + 1 == len;
                    if is_current {
                        col = col.child(
                            h_flex()
                                .w_full()
                                .min_w_0()
                                .items_center()
                                .gap_2()
                                .child(crate::usage_ring::thinking_breath_dot(("think-breath", turn.id), fg))
                                .child(crate::usage_ring::editorial_shimmer_text(
                                    ("think-verb", turn.id),
                                    item.verb,
                                    fg,
                                ))
                                .when_some(item.detail, |row, det| {
                                    row.child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_xs()
                                            .text_color(muted)
                                            .child(det),
                                    )
                                }),
                        );
                    } else {
                        let fade = if len == 3 && ix == 0 { 0.44 } else { 0.68 };
                        let dot_col = gpui::Hsla { alpha: fade * 0.72, ..muted };
                        let txt_col = gpui::Hsla { alpha: fade, ..muted };
                        col = col.child(
                            h_flex()
                                .w_full()
                                .min_w_0()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .size(ui_px(15.))
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(div().size(ui_px(5.)).rounded_full().bg(dot_col)),
                                )
                                .child(div().flex_shrink_0().text_xs().text_color(txt_col).child(item.verb))
                                .when_some(item.detail, |row, det| {
                                    row.child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_xs()
                                            .text_color(txt_col)
                                            .child(det),
                                    )
                                }),
                        );
                    }
                }
            }
        } else if is_turn_error {
            let last_detail = trail.last().and_then(|i| i.detail.clone());
            col = col.child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .size(ui_px(15.))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(Icon::new(LucideIconName::Close).size(ui_px(11.5)).text_color(err_col)),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_xs()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(err_col)
                            .child(crate::i18n::t("Error", "Error")),
                    )
                    .when_some(last_detail, |row, det| {
                        row.child(div().flex_1().min_w_0().truncate().text_xs().text_color(muted).child(det))
                    }),
            );
        } else if real_tool_count > 0 {
            let summary = if is_en {
                format!("Completed · {real_tool_count} action{}", if real_tool_count == 1 { "" } else { "s" })
            } else {
                format!("Completado · {real_tool_count} acci{}", if real_tool_count == 1 { "ón" } else { "ones" })
            };
            col = col.child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .size(ui_px(15.))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Icon::new(LucideIconName::Check)
                                    .size(ui_px(11.))
                                    .text_color(gpui::Hsla { alpha: 0.80, ..ok_col }),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(gpui::Hsla { alpha: 0.80, ..muted })
                            .child(summary),
                    ),
            );
        }

        if has_steers {
            col = col.children(turn.tools.iter().enumerate().filter_map(|(i, (k, v))| {
                (k == STEER_TOOL_KEY).then(|| Self::render_steer_inline_row(turn.id, i, v, is_dark, fg, muted))
            }));
        }

        col.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{classify_live_activity, recent_activity_trail, STEER_TOOL_KEY};

    #[test]
    fn classifies_common_tools_with_crisp_live_verbs() {
        let r = classify_live_activity("read_file", r#"{"path":"crates/ui/src/app/turn_plan.rs"}"#, false);
        assert_eq!(r.verb, "Leyendo");
        assert!(r.detail.as_deref().unwrap_or("").contains("turn_plan.rs"));

        let s = classify_live_activity("fs_search", r#"{"query":"render_feed"}"#, false);
        assert_eq!(s.verb, "Buscando");

        let e = classify_live_activity("edit_file", r#"{"path":"src/main.rs"}"#, true);
        assert_eq!(e.verb, "Editing");

        let c = classify_live_activity("run_command", r#"{"command":"cargo check"}"#, false);
        assert_eq!(c.verb, "Ejecutando");
    }

    #[test]
    fn recent_trail_caps_to_last_three_and_skips_steers() {
        let tools = vec![
            ("read_file".into(), "a.rs".into()),
            ("fs_search".into(), "foo".into()),
            (STEER_TOOL_KEY.into(), "12:00|user steer".into()),
            ("edit_file".into(), "b.rs".into()),
            ("run_command".into(), "cargo test".into()),
        ];
        let trail = recent_activity_trail(&tools, false);
        assert_eq!(trail.len(), 3);
        assert_eq!(trail[0].verb, "Buscando");
        assert_eq!(trail[1].verb, "Editando");
        assert_eq!(trail[2].verb, "Ejecutando");
    }
}
