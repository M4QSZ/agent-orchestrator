//! Show a pointer range or a single keyboard preview without editing the chat.
use crate::readability::ui_px;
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

fn can_toggle(checked: bool, busy: bool, starred: bool) -> bool {
    checked || (!busy && !starred)
}

fn exchange_control(
    row: gpui::Stateful<gpui::Div>,
    label: String,
    enabled: bool,
    activate: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    if enabled {
        cockpit_button::keyboard_button(row, label).cursor_pointer().on_click(activate)
    } else {
        row.role(gpui::Role::Button).aria_label(label).aria_disabled(true)
    }
}

#[cfg(test)]
#[test]
fn protected_rows_allow_only_deselection_in_selection_mode() {
    use gpui::{Element, accesskit::{Action, Node}};
    for busy in [false, true] {
        for starred in [false, true] {
            for checked in [false, true] {
                let row = exchange_control(
                    div().id("demo-row"), "Intercambio 1".into(),
                    can_toggle(checked, busy, starred), |_, _, _| {},
                );
                let mut node = Node::new(row.a11y_role().unwrap());
                row.write_a11y_info(&mut node);
                let blocked = !checked && (busy || starred);
                assert_eq!(node.is_disabled(), blocked);
                assert_eq!(node.supports_action(Action::Click), !blocked);
                assert_eq!(node.supports_action(Action::Focus), !blocked);
            }
        }
    }
}

impl AgentCockpitApp {
    pub(in crate::app) fn reset_timeline_selection(&mut self) {
        self.timeline_selection.reset();
        self.reset_timeline_hover();
    }

    pub(in crate::app) fn reset_timeline_hover(&mut self) {
        self.timeline_close_task = None;
        self.timeline_menu_hovered = false;
        self.timeline_hovered = false;
        self.timeline_hover_slot = None;
        self.timeline_keyboard_turn = None;
    }

    pub(super) fn timeline_pointer(&mut self, menu: bool, inside: bool, window: &mut Window, cx: &mut Context<Self>) {
        let changed = if menu {
            let prev = self.timeline_menu_hovered;
            self.timeline_menu_hovered = inside;
            prev != inside
        } else {
            let prev = self.timeline_hovered;
            self.timeline_hovered = inside;
            prev != inside
        };
        self.timeline_close_task = None;
        if inside && changed {
            cx.notify();
        }
        if !self.timeline_hovered && !self.timeline_menu_hovered {
            // Let a pointer cross the seam between independent hit targets.
            self.timeline_close_task = Some(cx.spawn_in(window, async move |weak, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(140))
                    .await;
                let _ = weak.update_in(cx, |this, window, cx| {
                    let menu_child_focused = this.timeline_focus.contains_focused(window, cx)
                        && !this.timeline_focus.is_focused(window);
                    if this.timeline_hovered
                        || this.timeline_menu_hovered
                        || this.timeline_keyboard_turn.is_some()
                        || menu_child_focused
                    {
                        return;
                    }
                    this.timeline_keyboard_turn = None;
                    this.timeline_hover_slot = None;
                    cx.notify();
                });
            }));
        }
    }

    pub(super) fn timeline_selection_actions(
        &self,
        id: ThreadId,
        ids: &HashSet<usize>,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let count = ids.len();
        let selected = ids.clone();
        let label = format!("{} ({count})", t("Delete selected", "Eliminar selección"));
        h_flex()
            .w_full()
            .h(ui_px(47.))
            .items_center()
            .justify_between()
            .gap_1()
            .child(
                Button::new("timeline-cancel-selection")
                    .small().ghost().tab_stop(true)
                    .label(t("Cancel", "Cancelar"))
                    .tooltip(t("Deselect all (Esc)", "Desmarcar todo (Esc)"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        if this.timeline_selection.ids_for(id).is_some() {
                            window.focus(&this.timeline_focus, cx);
                            this.reset_timeline_selection();
                            cx.notify();
                        }
                    })),
            )
            .child(
                Button::new("timeline-delete-selected")
                    .small().danger().tab_stop(!busy && count != 0)
                    .label(label)
                    .disabled(busy || count == 0)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.confirm_history_edit(id, HistoryTarget::Selected(selected.clone()), window, cx);
                    })),
            )
            .into_any_element()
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
        let selection = self.timeline_selection.ids_for(id);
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
            let checked = selection.is_some_and(|ids| ids.contains(&turn_id));
            let selectable = can_toggle(checked, busy, starred);
            let enabled = selection.is_none() || selectable;
            let protection = if starred {
                t("Starred exchange is protected", "Este intercambio está destacado y protegido")
            } else {
                summary
            };
            let snippet = preview(turn);
            let full = snippet.clone();
            h_flex()
                .w_full()
                .flex_shrink_0()
                .h(ui_px(row_height))
                .items_center()
                .gap_1()
                .when(checked, |row| row.rounded(crate::theme::radius::control()).bg(pal.row_active))
                .when(selection.is_some() && selectable, |row| {
                    let tip = if checked {
                        t("Deselect exchange", "Desmarcar intercambio")
                    } else {
                        t("Select exchange", "Seleccionar intercambio")
                    };
                    row.child(
                        Button::new(("timeline-select", turn_id))
                            .xsmall().size(ui_px(30.)).px_0().ghost()
                            .tab_stop(true)
                            .accessibility_label(format!("{tip} {}", pos + 1))
                            .icon(if checked { LucideIconName::Check } else { LucideIconName::Square })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                if busy || starred {
                                    window.focus(&this.timeline_focus, cx);
                                }
                                this.toggle_timeline_exchange(id, turn_id, cx);
                            })),
                    )
                })
                .child(
                    h_flex()
                        .id(("timeline-jump", turn_id))
                        .map(|b| {
                            let action = if selection.is_none() {
                                t("Go to exchange", "Ir al intercambio")
                            } else if checked {
                                t("Deselect exchange", "Desmarcar intercambio")
                            } else {
                                t("Select exchange", "Seleccionar intercambio")
                            };
                            exchange_control(b, format!("{action} {}", pos + 1), enabled,
                                cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    if this.timeline_selection.ids_for(id).is_some() {
                                        if busy || starred {
                                            window.focus(&this.timeline_focus, cx);
                                        }
                                        this.toggle_timeline_exchange(id, turn_id, cx);
                                        return;
                                    }
                                    window.focus(&this.timeline_focus, cx);
                                    this.reset_timeline_hover();
                                    if let Some(i) = this.active_thread_ref()
                                        .filter(|t| t.id == id)
                                        .and_then(|t| t.turns.iter().position(|turn| {
                                            turn.id == turn_id && turn.is_user
                                        }))
                                    {
                                        this.jump_to_turn(i, cx);
                                    }
                                }),
                            )
                        })
                        .when(selection.is_some(), |b| b.aria_toggled(checked.into()))
                        .aria_description(if busy || starred {
                            format!("{snippet}. {protection}")
                        } else {
                            snippet.clone()
                        })
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .items_center()
                        .px_2()
                        .gap_2()
                        .rounded(crate::theme::radius::control())
                        .when(enabled, |b| b.hover(move |s| s.bg(pal.row_hover)))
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
                        .tooltip(move |w, cx| make_wrapped_tooltip(full.clone(), w, cx)),
                )
                .child(if starred || busy {
                    let tip = protection;
                    h_flex()
                        .id(("timeline-protected", turn_id))
                        .size(ui_px(30.))
                        .items_center()
                        .justify_center()
                        .child(if starred {
                            Icon::empty()
                                .data(sidebar_rows::STAR_FILLED_ICON_SVG)
                                .size(ui_px(15.))
                                .text_color(turn_cards::starred_output_color(dark))
                        } else {
                            Icon::new(LucideIconName::Clock)
                                .size(ui_px(14.))
                                .text_color(muted)
                        })
                        .tooltip(move |w, cx| make_wrapped_tooltip(tip.into(), w, cx))
                        .into_any_element()
                } else if selection.is_some() {
                    div().into_any_element()
                } else {
                    let tip = t("Delete exchange", "Eliminar intercambio");
                    h_flex()
                        .id(("timeline-delete", turn_id))
                        .map(|b| cockpit_button::keyboard_button(b, format!("{tip} {}", pos + 1)))
                        .size(ui_px(30.))
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .text_color(muted)
                        .cursor_pointer()
                        .hover(move |s| s.bg(pal.row_hover).text_color(colors.err))
                        .child(
                            Icon::empty()
                                .data(todo_trash_modals::TRASH_ICON_SVG)
                                .size(ui_px(15.)),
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
            .left(ui_px(range.left))
            .top(ui_px(top))
            .w(ui_px(310.))
            .occlude()
            .p(ui_px(6.))
            .rounded(crate::theme::radius::surface())
            .bg(colors.popover)
            .border_1()
            .border_color(pal.border)
            .shadow(floating_card_shadow(dark, false))
            .on_hover(
                cx.listener(|this, inside: &bool, window, cx| this.timeline_pointer(true, *inside, window, cx)),
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .child(
                h_flex()
                    .w_full()
                    .h(ui_px(24.))
                    .px_2()
                    .items_center()
                    .gap_2()
                    .justify_between()
                    .text_xs()
                    .text_color(muted)
                    .child(
                        div()
                            .id("timeline-position")
                            .when(self.timeline_keyboard_turn.is_some(), |header| {
                                let text = preview(markers[first - 1].1);
                                header.role(gpui::Role::Status)
                                    .aria_live(gpui::accesskit::Live::Polite)
                                    .aria_live_atomic(true)
                                    .aria_label(format!("{label} · {text}"))
                            })
                            .flex_shrink_0()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .child(label),
                    )
                    .when(selection.is_some() || busy, |row| row.child(div().min_w_0().truncate().child(range.status)))
                    .when(selection.is_none() && !busy, |row| row.child(
                        Button::new("timeline-select-many")
                            .xsmall().ghost().rounded_full().tab_stop(true)
                            .h(ui_px(24.)).px_2()
                            .label(t("Select multiple", "Seleccionar varios"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                if this.active_thread == Some(id) && !this.simple_mode && this.chat_timeline_open {
                                    window.focus(&this.timeline_focus, cx);
                                    this.timeline_selection.begin(id);
                                    cx.notify();
                                }
                            })),
                    )),
            )
            .child(
                v_flex()
                    .id(("timeline-group", first))
                    .w_full()
                    .h(ui_px(list_h))
                    .overflow_y_scroll()
                    .children(rows),
            )
            .child(div().mx_2().my(ui_px(3.)).h(px(1.)).bg(pal.hairline))
            .child(if let Some(ids) = selection {
                self.timeline_selection_actions(id, ids, busy, cx)
            } else {
                h_flex()
                    .id("timeline-clear")
                    .role(gpui::Role::Button)
                    .aria_label(t("Clear conversation", "Vaciar conversación"))
                    .aria_disabled(busy)
                    .when(!busy, |b| b.focusable().tab_stop(true).focus_visible(move |s| s.bg(pal.row_hover)))
                    .w_full()
                    .h(ui_px(47.))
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
                            .size(ui_px(15.))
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
                    )
                    .into_any_element()
            })
            .into_any_element()
    }
}
