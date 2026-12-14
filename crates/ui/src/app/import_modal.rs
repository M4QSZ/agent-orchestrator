//! Modal de importación de historial desde sesiones previas de CLIs locales.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_import_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let surface = modal_surface_bg(is_dark);
        let row_hover = pal.row_hover;
        let filtered: Vec<&ImportedConversation> = self
            .history_items
            .iter()
            .filter(|c| match self.history_filter {
                HistoryFilter::All => true,
                HistoryFilter::Kind(k) => c.kind == k,
            })
            .collect();

        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        h_flex()
                            .p(ui_px(2.))
                            .gap(ui_px(2.))
                            .rounded(crate::theme::radius::control())
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .children(
                                [
                                    (crate::i18n::t("All", "Todas"), HistoryFilter::All),
                                    ("Claude", HistoryFilter::Kind(AgentKind::ClaudeCode)),
                                    ("Codex", HistoryFilter::Kind(AgentKind::CodexCli)),
                                    ("Antigravity", HistoryFilter::Kind(AgentKind::Antigravity)),
                                ]
                                .into_iter()
                                .enumerate()
                                .map(|(ix, (label, f))| {
                                    let active = self.history_filter == f;
                                    div()
                                        .id(("hist-filter", ix))
                                        .px_2p5()
                                        .py(ui_px(3.5))
                                        .rounded(crate::theme::radius::compact())
                                        .cursor_pointer()
                                        .text_size(ui_px(11.))
                                        .when(active, |d| {
                                            d.bg(pal.pill_active_bg)
                                                .text_color(fg)
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                        })
                                        .when(!active, |d| {
                                            d.text_color(muted)
                                                .hover(move |s| s.bg(row_hover).text_color(fg))
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.history_filter = f;
                                            cx.notify();
                                        }))
                                        .child(label)
                                }),
                            ),
                    )
                    .child(
                        div()
                            .text_size(ui_px(11.))
                            .text_color(muted)
                            .child(crate::i18n::t("Click to continue here", "Clic para continuar aquí")),
                    ),
            )
            .when(self.history_loading, |col| {
                col.child(
                    div()
                        .p_3()
                        .text_xs()
                        .text_color(muted)
                        .child(crate::i18n::t("Searching conversations on this PC…", "Buscando conversaciones en este PC…")),
                )
            })
            .when(!self.history_loading && filtered.is_empty(), |col| {
                col.child(
                    div()
                        .p_3()
                        .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .border_1()
                        .border_color(pal.hairline)
                        .bg(surface)
                        .text_xs()
                        .text_color(muted)
                        .child(crate::i18n::t("No conversations found.", "No se encontraron conversaciones.")),
                )
            })
            .children(filtered.into_iter().enumerate().map(|(ix, item)| {
                let clone_item = item.clone();
                let dot = kind_accent(item.kind, is_dark);
                let msgs_lbl = crate::i18n::t("messages", "mensajes");
                let meta = match &item.working_dir {
                    Some(p) => format!(
                        "{} · {} {msgs_lbl} · {}",
                        kind_short(item.kind),
                        item.turns.len(),
                        p.display()
                    ),
                    None => format!(
                        "{} · {} {msgs_lbl}",
                        kind_short(item.kind),
                        item.turns.len()
                    ),
                };

                div()
                    .id(("hist-row", ix))
                    .px_3()
                    .py_2p5()
                    .rounded(crate::theme::radius::control())
                    .cursor_pointer()
                    .border_1()
                    .border_color(pal.hairline)
                    .bg(surface)
                    .hover(move |s| s.bg(row_hover).border_color(pal.border))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.import_conversation(clone_item.clone(), cx);
                    }))
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2p5()
                            .child(
                                div()
                                    .size(ui_px(26.))
                                    .rounded(crate::theme::radius::control())
                                    .bg(pal.pill_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(crate::usage_ring::provider_mark(item.kind, dot, 13.)),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .truncate()
                                            .child(item.title.clone()),
                                    )
                                    .child(div().text_size(ui_px(10.5)).text_color(muted).truncate().child(meta)),
                            ),
                    )
            }))
    }
}
