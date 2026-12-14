//! Tarjetas colapsables de UI Layout / Overlap Audit y Watchlist en vivo (`$0`).

use crate::readability::ui_px;
use super::super::*;
use orchestrator_runtime::roblox_explorer::{self, RobloxUiAuditReport};

impl AgentCockpitApp {
    pub(super) fn render_roblox_ui_audit_card(
        &self,
        rep: RobloxUiAuditReport,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let pal = floating_palette(is_dark);
        let row_hover = pal.row_hover;
        let errs = rep.issues.iter().filter(|i| i.severity == "error").count();
        let warns = rep.issues.len().saturating_sub(errs);
        let prompt_text = roblox_explorer::format_ui_audit_report(&rep);
        let total_issues = rep.issues.len();
        let visible_issues: Vec<_> = rep.issues.iter().take(8).cloned().collect();

        v_flex()
            .w_full()
            .px_3()
            .py_2()
            .gap_1()
            .border_t_1()
            .border_color(pal.hairline)
            .bg(if is_dark { rgba(0xf59e0b0c) } else { rgba(0xf59e0b0a) })
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(ui_px(10.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .truncate()
                            .child(format!(
                                "UI Audit ($0 · {}) {:.0}x{:.0} · {errs}E/{warns}W",
                                rep.datamodel, rep.viewport[0], rep.viewport[1]
                            )),
                    )
                    .child(
                        Button::new("rbx-ui-audit-prompt")
                            .xsmall()
                            .outline()
                            .label(crate::i18n::t("+ Prompt", "+ Mensaje"))
                            .tooltip(crate::i18n::t("Add the UI audit report ($0) to the prompt to fix issues without screenshots", "Insertar reporte UI Audit ($0) en el composer para arreglar sin screenshots"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.insert_roblox_ref_into_composer(&prompt_text, window, cx);
                            })),
                    )
                    .child(
                        Button::new("rbx-ui-audit-close")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::Close)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.roblox_explorer.ui_audit_report = None;
                                cx.notify();
                            })),
                    ),
            )
            .when(visible_issues.is_empty(), |c| {
                c.child(
                    div()
                        .text_size(ui_px(10.))
                        .text_color(if is_dark { rgb(0x4ade80) } else { rgb(0x15803d) })
                        .child(format!(
                            "OK · {} ScreenGui(s), {} GuiObjects sin solapes ni recortes.",
                            rep.screen_guis_scanned, rep.elements_scanned
                        )),
                )
            })
            .children(visible_issues.into_iter().enumerate().map(|(ix, issue)| {
                let clean_path = issue
                    .path
                    .strip_prefix("game.")
                    .unwrap_or(&issue.path)
                    .to_string();
                let ref_str = format!("game.{clean_path} [GuiObject]");
                let sev_col = if issue.severity == "error" {
                    if is_dark { rgb(0xf87171) } else { rgb(0xb91c1c) }
                } else if is_dark {
                    rgb(0xfbbf24)
                } else {
                    rgb(0xb45309)
                };
                v_flex()
                    .id(("rbx-ui-issue", ix))
                    .w_full()
                    .px_1p5()
                    .py(ui_px(2.))
                    .rounded(crate::theme::radius::micro())
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.insert_roblox_ref_into_composer(&ref_str, window, cx);
                    }))
                    .child(
                        h_flex()
                            .w_full()
                            .gap_1()
                            .items_center()
                            .child(
                                div()
                                    .text_size(ui_px(9.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(sev_col)
                                    .flex_shrink_0()
                                    .child(issue.kind.clone()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(ui_px(9.5))
                                    .font_family(crate::theme::MONO_FONT)
                                    .text_color(fg)
                                    .truncate()
                                    .child(clean_path),
                            ),
                    )
                    .child(
                        div()
                            .text_size(ui_px(9.5))
                            .text_color(muted)
                            .whitespace_normal()
                            .child(issue.detail),
                    )
            }))
            .when(total_issues > 8, |c| {
                c.child(
                    div()
                        .text_size(ui_px(9.5))
                        .text_color(muted)
                        .child(format!(
                            "+{} {}",
                            total_issues - 8,
                            crate::i18n::t(
                                "more (use '+ Prompt' to attach the full report)",
                                "más (usa '+ Mensaje' para adjuntar el informe completo)",
                            )
                        )),
                )
            })
    }

    pub(super) fn render_roblox_watchlist_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let pal = floating_palette(is_dark);
        let badge_bg = if is_dark { rgba(0xffffff10) } else { rgba(0x0000000a) };
        let items = self.roblox_explorer.watchlist.clone();
        let busy = self.roblox_explorer.watchlist_busy;
        let auto_on = self.roblox_explorer.watchlist_auto;
        let edit_ix = self.roblox_explorer.watch_edit_ix;
        let prompt_snippet = roblox_explorer::format_watchlist_prompt_snippet(&items);

        v_flex()
            .w_full()
            .px_3()
            .py_2()
            .gap_1p5()
            .border_t_1()
            .border_color(pal.hairline)
            .bg(if is_dark { rgba(0x38bdf80a) } else { rgba(0x0284c708) })
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(
                        div()
                            .text_size(ui_px(10.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .child(format!("Watchlist ($0 · {})", items.len())),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("rbx-watch-auto")
                                    .xsmall()
                                    .ghost()
                                    .label(if auto_on { "Auto 2s ✓" } else { "Auto 2s" })
                                    .tooltip(crate::i18n::t("Refresh all pinned variables in one batch every 2 seconds without freezing Studio", "Refresca todos los pins en 1 llamada batch cada 2s (sin congelar Studio)"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.roblox_explorer_toggle_watch_auto(cx);
                                    })),
                            )
                            .child(
                                Button::new("rbx-watch-refresh")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::RefreshCw)
                                    .loading(busy)
                                    .tooltip(crate::i18n::t("Read all pinned variables in one RPC batch ($0)", "Leer todas las variables fijadas en 1 RPC batch ($0)"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.roblox_explorer_refresh_watchlist(cx);
                                    })),
                            )
                            .when(!items.is_empty(), |r| {
                                r.child(
                                    Button::new("rbx-watch-prompt")
                                        .xsmall()
                                        .outline()
                                        .label(crate::i18n::t("+ Prompt", "+ Mensaje"))
                                        .tooltip(crate::i18n::t("Attach the current watchlist to the prompt", "Adjuntar snapshot actual del Watchlist al composer"))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.insert_roblox_ref_into_composer(
                                                &prompt_snippet,
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                            })
                            .child(
                                Button::new("rbx-watch-close")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Close)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.roblox_explorer.watchlist_open = false;
                                        this.roblox_explorer.watchlist_auto = false;
                                        this.roblox_explorer.watchlist_auto_task = None;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .when(items.is_empty(), |c| {
                c.child(
                    div()
                        .text_size(ui_px(10.))
                        .text_color(muted)
                        .whitespace_normal()
                        .child(crate::i18n::t("Inspect (👁) a node. Pin (📌) an Attribute or select '+ Watch' on a ValueBase to read and edit live in Play (Client/Server) or Edit without print().", "Inspecciona (👁) un nodo y pulsa 📌 en un Attribute o '+ Watch' en un ValueBase para leer/editar en vivo en Play (Client/Server) o Edit sin print().")),
                )
            })
            .children(items.into_iter().enumerate().map(|(ix, item)| {
                let dm_short = match item.datamodel.as_str() {
                    "Client" => "C",
                    "Server" => "S",
                    _ => "E",
                };
                let dm_bg = match item.datamodel.as_str() {
                    "Client" => {
                        if is_dark { rgba(0x38bdf828) } else { rgba(0x0284c71c) }
                    }
                    "Server" => {
                        if is_dark { rgba(0x4ade8028) } else { rgba(0x16a34a1c) }
                    }
                    _ => badge_bg,
                };
                let label = item.short_label();
                let val_text = if let Some(err) = item.error.as_deref() {
                    format!("! {err}")
                } else {
                    item.last_value.clone().unwrap_or_else(|| "…".into())
                };
                let is_bool = item.value_type.as_deref() == Some("boolean")
                    || matches!(item.last_value.as_deref(), Some("true") | Some("false"));
                let cur_val_for_edit = item.last_value.clone().unwrap_or_default();
                let toggled_bool = if item.last_value.as_deref() == Some("true") {
                    "false"
                } else {
                    "true"
                };
                let is_editing = edit_ix == Some(ix);

                v_flex()
                    .w_full()
                    .gap_1()
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .px_1()
                                    .py(ui_px(1.))
                                    .rounded(crate::theme::radius::micro())
                                    .bg(dm_bg)
                                    .text_size(ui_px(9.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .flex_shrink_0()
                                    .child(dm_short),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(ui_px(10.))
                                    .font_family(crate::theme::MONO_FONT)
                                    .text_color(fg)
                                    .truncate()
                                    .child(label),
                            )
                            .child(
                                div()
                                    .id(("rbx-watch-val", ix))
                                    .px_1p5()
                                    .py(ui_px(1.5))
                                    .rounded(crate::theme::radius::micro())
                                    .bg(badge_bg)
                                    .border_1()
                                    .border_color(if is_editing { pal.border } else { pal.hairline })
                                    .cursor_pointer()
                                    .text_size(ui_px(10.))
                                    .font_family(crate::theme::MONO_FONT)
                                    .text_color(if item.error.is_some() {
                                        cx.theme().danger
                                    } else {
                                        fg
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if is_bool && item.error.is_none() {
                                            this.roblox_explorer_write_watch(
                                                ix,
                                                toggled_bool.to_string(),
                                                cx,
                                            );
                                        } else if this.roblox_explorer.watch_edit_ix == Some(ix) {
                                            this.roblox_explorer.watch_edit_ix = None;
                                            cx.notify();
                                        } else {
                                            this.roblox_explorer.watch_edit_ix = Some(ix);
                                            this.roblox_explorer
                                                .watch_edit_input
                                                .update(cx, |i, cx| {
                                                    i.set_value(&cur_val_for_edit, window, cx);
                                                    i.focus(window, cx);
                                                });
                                            cx.notify();
                                        }
                                    }))
                                    .child(val_text),
                            )
                            .child(
                                div()
                                    .id(("rbx-watch-del", ix))
                                    .cursor_pointer()
                                    .px_1()
                                    .text_size(ui_px(10.))
                                    .text_color(muted)
                                    .hover(|s| s.text_color(cx.theme().danger))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.roblox_explorer_unpin_watch(ix, cx);
                                    }))
                                    .child("×"),
                            ),
                    )
                    .when(is_editing, |row| {
                        row.child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .gap_1()
                                .child(
                                    div().flex_1().min_w_0().child(
                                        Input::new(&self.roblox_explorer.watch_edit_input).xsmall(),
                                    ),
                                )
                                .child(
                                    Button::new(("rbx-watch-set", ix))
                                        .xsmall()
                                        .outline()
                                        .label(crate::i18n::t("Set", "Aplicar"))
                                        .loading(busy)
                                        .tooltip(crate::i18n::t("Write a live value ($0 · client changes do not replicate to the server)", "Escribir valor en vivo ($0 · Client no replica a Server)"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let v = this
                                                .roblox_explorer
                                                .watch_edit_input
                                                .read(cx)
                                                .value()
                                                .to_string();
                                            this.roblox_explorer_write_watch(ix, v, cx);
                                        })),
                                ),
                        )
                    })
            }))
    }
}
