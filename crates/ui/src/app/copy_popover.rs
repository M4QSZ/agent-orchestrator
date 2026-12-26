//! Tarjeta desplegable de copiado por secciones y reporte compacto de subagentes.

use crate::readability::ui_px;
use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::app) struct CopyPart {
    pub(in crate::app) label: String,
    pub(in crate::app) preview: String,
    pub(in crate::app) content: String,
}

pub(in crate::app) fn format_subagent_session_report(
    session: &orchestrator_runtime::coordination::ActiveSession,
) -> String {
    let is_en = crate::i18n::current() == crate::i18n::UiLanguage::En;
    let mut out = if is_en {
        format!(
            "Subagent: {}\nEngine: {} · {}\nStatus: {}\nTokens: {} input / {} output\nFolder: {}",
            session.title,
            session.engine,
            session.model,
            session.status,
            session.input_tokens,
            session.output_tokens,
            session.working_dir.display()
        )
    } else {
        format!(
            "Subagente: {}\nMotor: {} · {}\nEstado: {}\nTokens: {} entrada / {} salida\nCarpeta: {}",
            session.title,
            session.engine,
            session.model,
            session.status,
            session.input_tokens,
            session.output_tokens,
            session.working_dir.display()
        )
    };
    let prompt_body = if !session.prompt_text.trim().is_empty() {
        session.prompt_text.trim().to_string()
    } else {
        orchestrator_runtime::coordination::clean_subagent_title(&session.title)
    };
    if !prompt_body.is_empty() {
        out.push_str(&format!(
            "\n\n{}:\n{}",
            crate::i18n::t("Task", "Tarea"),
            prompt_body
        ));
    }
    let response_body = if !session.response_text.trim().is_empty() {
        session.response_text.trim()
    } else {
        session.result_preview.as_deref().unwrap_or("").trim()
    };
    if !response_body.is_empty() {
        out.push_str(&format!(
            "\n\n{}:\n{}",
            crate::i18n::t("Response", "Respuesta"),
            response_body
        ));
    }
    out.push_str(&format!(
        "\n\n{} ({}):",
        crate::i18n::t("Modified files", "Archivos modificados"),
        session.modified_files.len()
    ));
    if session.modified_files.is_empty() {
        out.push_str(crate::i18n::t("\n- None", "\n- Ninguno"));
    } else {
        for f in &session.modified_files {
            out.push_str(&format!("\n- {f}"));
        }
    }
    out.push_str(&format!(
        "\n\n{} ({}):",
        crate::i18n::t("Reviewed files", "Archivos revisados"),
        session.active_files.len()
    ));
    if session.active_files.is_empty() {
        out.push_str(crate::i18n::t("\n- None", "\n- Ninguno"));
    } else {
        for f in &session.active_files {
            out.push_str(&format!("\n- {f}"));
        }
    }
    out.push_str(&format!(
        "\n\n{} ({}):",
        crate::i18n::t("Activity", "Actividad"),
        session.activity.len()
    ));
    if session.activity.is_empty() {
        out.push_str(crate::i18n::t(
            "\n- No activity recorded",
            "\n- Sin actividad registrada",
        ));
    } else {
        for act in &session.activity {
            out.push_str(&format!("\n- {act}"));
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub(in crate::app) fn render_copy_parts_popover(
    pop_id: (&'static str, usize),
    btn_id: (&'static str, usize),
    scroll_id: (&'static str, usize),
    item_prefix: &'static str,
    turn_id: usize,
    anchor: Anchor,
    label: String,
    tooltip: &'static str,
    parts: std::sync::Arc<Vec<CopyPart>>,
    is_dark: bool,
) -> impl IntoElement {
    style_menu_popover(
        Popover::new(pop_id)
            .anchor(anchor),
        is_dark,
    )
        .trigger(
            Button::new(btn_id)
                .xsmall()
                .rounded_full()
                .outline()
                .icon(LucideIconName::Copy)
                .label(label)
                .tooltip(tooltip),
        )
        .content(move |_, window, pop_cx| {
            let dark_now = pop_cx.theme().is_dark();
            let pal = floating_palette(dark_now);
            let pop_fg = pop_cx.theme().foreground;
            let pop_muted = pop_cx.theme().muted_foreground;
            let card_bg = modal_surface_bg(dark_now);
            let row_hover = pal.row_hover;
            v_flex()
                .w(clamped_popover_w(POPOVER_MENU_W, window))
                .max_h(clamped_popover_max_h(POPOVER_MENU_MAX_H, window))
                .gap(ui_px(4.))
                .child(menu_section_header(
                    crate::i18n::t("SECTIONS TO COPY", "APARTADOS PARA COPIAR"),
                    pop_muted,
                ))
                .child(
                    div()
                        .id(scroll_id)
                        .w_full()
                        .max_h(clamped_popover_max_h(320., window))
                        .overflow_y_scroll()
                        .pr_1()
                        .child(
                            v_flex()
                                .w_full()
                                .gap(ui_px(4.))
                                .children(parts.iter().enumerate().map(|(ix, part)| {
                                    let preview_txt = clip_chars(&part.content, 160);
                                    h_flex()
                                        .w_full()
                                        .items_start()
                                        .justify_between()
                                        .gap_2()
                                        .px_2p5()
                                        .py_2()
                                        .rounded(crate::theme::radius::control())
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .bg(card_bg)
                                        .hover(move |s| s.bg(row_hover))
                                        .child(
                                            v_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .gap(ui_px(2.))
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(gpui::Hsla { alpha: 0.92, ..pop_fg })
                                                        .child(part.label.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(ui_px(10.5))
                                                        .text_color(gpui::Hsla { alpha: 0.78, ..pop_muted })
                                                        .whitespace_normal()
                                                        .child(preview_txt),
                                                ),
                                        )
                                        .child(
                                            Clipboard::new((item_prefix, turn_id * 32 + ix))
                                                .xsmall()
                                                .tooltip(crate::i18n::t("Copy this section", "Copiar este apartado"))
                                                .value(part.content.clone()),
                                        )
                                })),
                        ),
                )
        })
}

