//! The rail stays narrow. Only the hovered range gets an interactive preview.
use super::*;
use crate::app::chat_history::{HistoryTarget, preview};
use crate::i18n::t;

pub(super) struct PreviewRange {
    pub positions: std::ops::Range<usize>,
    pub anchor: f32,
    pub left: f32,
    pub max_height: f32,
    pub status: String,
}

impl AgentCockpitApp {
    pub(in crate::app) fn reset_timeline_hover(&mut self) {
        self.timeline_close_task = None;
        self.timeline_menu_hovered = false;
        self.timeline_hovered = false;
        self.timeline_hover_slot = None;
    }

    pub(super) fn timeline_pointer(&mut self, menu: bool, inside: bool, cx: &mut Context<Self>) {
        if menu {
            self.timeline_menu_hovered = inside;
        } else {
            self.timeline_hovered = inside;
        }
        self.timeline_close_task = None;
        if !self.timeline_hovered && !self.timeline_menu_hovered {
            // Let a pointer cross the seam between independent hit targets.
            self.timeline_close_task = Some(cx.spawn(async move |weak, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(140))
                    .await;
                let _ = weak.update(cx, |this, cx| {
                    this.timeline_hover_slot = None;
                    cx.notify();
                });
            }));
        }
    }

    pub(super) fn timeline_menu(
        &self,
        thread: &ChatThread,
        markers: &[(usize, &ChatTurn)],
        range: PreviewRange,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let dark = cx.theme().is_dark();
        let pal = floating_palette(dark);
        let colors = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let id = thread.id;
        let total = markers.len();
        let busy = thread.history_busy();
        let first = range.positions.start + 1;
        let last = range.positions.end;
        let label = if first == last {
            format!(
                "{} {first} {} {total}",
                t("Exchange", "Intercambio"),
                t("of", "de")
            )
        } else {
            format!(
                "{} {first} {} {last}",
                t("Exchanges", "Intercambios"),
                t("to", "a")
            )
        };
        let row_height = 34.;
        let list_h = (range.positions.len() as f32 * row_height)
            .min(5. * row_height)
            .min((range.max_height - 92.).max(row_height));
        let height = list_h + 92.;
        let top = (range.anchor - height * 0.5).clamp(0., (range.max_height - height).max(0.));
        let summary = if busy {
            t(
                "Wait for the chat to finish",
                "Espera a que termine el chat",
            )
        } else {
            t(
                "Keeps memory and starred exchanges",
                "Conserva memoria y destacados",
            )
        };
        let rows = range.positions.map(|pos| {
            let (index, turn) = markers[pos];
            let end = markers.get(pos + 1).map_or(thread.turns.len(), |(i, _)| *i);
            let starred = thread.turns[index..end].iter().any(|t| t.starred);
            let turn_id = turn.id;
            let snippet = preview(turn);
            let full = snippet.clone();
            h_flex()
                .w_full()
                .flex_shrink_0()
                .h(px(row_height))
                .items_center()
                .gap_1()
                .child(
                    h_flex()
                        .id(("timeline-jump", turn_id))
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .items_center()
                        .px_2()
                        .gap_2()
                        .rounded(crate::theme::radius::control())
                        .cursor_pointer()
                        .hover(move |s| s.bg(pal.row_hover))
                        .when(first != last, |d| {
                            d.child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(format!("{}", pos + 1)),
                            )
                        })
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .truncate()
                                .text_sm()
                                .text_color(fg)
                                .child(snippet),
                        )
                        .tooltip(move |w, cx| make_wrapped_tooltip(full.clone(), w, cx))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.reset_timeline_hover();
                            if let Some(i) = this
                                .active_thread_ref()
                                .filter(|t| t.id == id)
                                .and_then(|t| {
                                    t.turns
                                        .iter()
                                        .position(|turn| turn.id == turn_id && turn.is_user)
                                })
                            {
                                this.jump_to_turn(i, cx);
                            }
                        })),
                )
                .child(if starred || busy {
                    let tip = if starred {
                        t(
                            "Starred exchange is protected",
                            "Este intercambio está destacado y protegido",
                        )
                    } else {
                        summary
                    };
                    h_flex()
                        .id(("timeline-protected", turn_id))
                        .size(px(30.))
                        .items_center()
                        .justify_center()
                        .child(if starred {
                            Icon::empty()
                                .data(sidebar_rows::STAR_FILLED_ICON_SVG)
                                .size(px(15.))
                                .text_color(turn_cards::starred_output_color(dark))
                        } else {
                            Icon::new(LucideIconName::Clock)
                                .size(px(14.))
                                .text_color(muted)
                        })
                        .tooltip(move |w, cx| make_wrapped_tooltip(tip.into(), w, cx))
                        .into_any_element()
                } else {
                    let tip = t("Delete exchange", "Eliminar intercambio");
                    h_flex()
                        .id(("timeline-delete", turn_id))
                        .size(px(30.))
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .text_color(muted)
                        .cursor_pointer()
                        .hover(move |s| s.bg(pal.row_hover).text_color(colors.err))
                        .child(
                            Icon::empty()
                                .data(todo_trash_modals::TRASH_ICON_SVG)
                                .size(px(15.)),
                        )
                        .tooltip(move |w, cx| make_wrapped_tooltip(tip.into(), w, cx))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.confirm_history_edit(
                                id,
                                HistoryTarget::Exchange(turn_id),
                                window,
                                cx,
                            );
                        }))
                        .into_any_element()
                })
        });
        v_flex()
            .id("timeline-menu")
            .absolute()
            .left(px(range.left))
            .top(px(top))
            .w(px(310.))
            .occlude()
            .p(px(6.))
            .rounded(crate::theme::radius::surface())
            .bg(colors.popover)
            .border_1()
            .border_color(pal.border)
            .shadow(floating_card_shadow(dark, false))
            .on_hover(
                cx.listener(|this, inside: &bool, _, cx| this.timeline_pointer(true, *inside, cx)),
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .child(
                h_flex()
                    .w_full()
                    .h(px(24.))
                    .px_2()
                    .items_center()
                    .gap_2()
                    .justify_between()
                    .text_xs()
                    .text_color(muted)
                    .child(
                        div()
                            .flex_shrink_0()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .child(label),
                    )
                    .child(div().min_w_0().truncate().child(range.status)),
            )
            .child(
                v_flex()
                    .id(("timeline-group", first))
                    .w_full()
                    .h(px(list_h))
                    .overflow_y_scroll()
                    .children(rows),
            )
            .child(div().mx_2().my(px(3.)).h(px(1.)).bg(pal.hairline))
            .child(
                h_flex()
                    .id("timeline-clear")
                    .w_full()
                    .h(px(47.))
                    .items_center()
                    .px_2()
                    .gap_2p5()
                    .rounded(crate::theme::radius::control())
                    .when(!busy, |d| {
                        d.cursor_pointer()
                            .hover(move |s| s.bg(pal.row_hover))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.confirm_history_edit(
                                    id,
                                    HistoryTarget::Conversation,
                                    window,
                                    cx,
                                );
                            }))
                    })
                    .child(
                        Icon::empty()
                            .data(todo_trash_modals::TRASH_ICON_SVG)
                            .size(px(15.))
                            .text_color(if busy {
                                muted
                            } else {
                                gpui::rgb_to_hsla(colors.err)
                            }),
                    )
                    .child(
                        v_flex()
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(if busy { muted } else { fg })
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .child(t("Clear conversation", "Vaciar conversación")),
                            )
                            .child(div().truncate().text_xs().text_color(muted).child(summary)),
                    ),
            )
            .into_any_element()
    }
}
