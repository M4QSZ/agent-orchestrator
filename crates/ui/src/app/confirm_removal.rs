//! Confirmation belongs to the selected item. Closing or cancelling never changes preferences.
use crate::readability::ui_px;
use super::{AgentCockpitApp, ThreadId, cockpit_button::keyboard_button};
use gpui::{
    App, Context, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, Window,
    div, prelude::FluentBuilder as _,
};
use gpui_kit::assets::IconName as LucideIconName;
use gpui_kit::component::{ActiveTheme, Icon, WindowExt, dialog::DialogFooter, h_flex};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Policy {
    Always,
    Ask,
    Skip,
}

fn policy(protected: bool, skip: bool) -> Policy {
    match (protected, skip) {
        (true, _) => Policy::Always,
        (false, false) => Policy::Ask,
        (false, true) => Policy::Skip,
    }
}

fn next_control(index: Option<usize>, backwards: bool, count: usize) -> usize {
    match (index, backwards) {
        (None, _) => 0,
        (Some(0), true) => count - 1,
        (Some(i), true) => i - 1,
        (Some(i), false) => (i + 1) % count,
    }
}

pub(super) fn ask(
    description: String,
    protected: bool,
    skip: bool,
    window: &mut Window,
    cx: &mut App,
    commit: impl FnOnce(bool, &mut Window, &mut App) + 'static,
) {
    if window.has_active_dialog(cx) {
        return;
    }
    let mode = policy(protected, skip);
    if mode == Policy::Skip {
        // The caller still holds the owner in its click listener. Re-enter after it returns.
        window.defer(cx, move |window, cx| commit(false, window, cx));
        return;
    }

    let remember = Rc::new(Cell::new(false));
    let pending = Rc::new(Cell::new(Some(commit)));
    let no = cx.focus_handle().tab_stop(true);
    let yes = cx.focus_handle().tab_stop(true);
    let option = (mode == Policy::Ask).then(|| cx.focus_handle().tab_stop(true));
    let first = no.clone();
    let mut order = vec![no.clone(), yes.clone()];
    order.extend(option.clone());
    let owner = window.window_handle();
    let cancel = pending.clone();
    // The dialog's built-in Confirm action binds Return regardless of focus.
    // Use focused click handlers instead, and keep navigation local to this window.
    let keys = cx.intercept_keystrokes(move |event, window, cx| {
        if window.window_handle() != owner {
            return;
        }
        let stroke = &event.keystroke;
        let index = order.iter().position(|f| f.is_focused(window));
        match stroke.key.as_str() {
            "escape" if !stroke.modifiers.modified() => {
                cancel.take();
                window.close_dialog(cx);
            }
            "tab" if stroke.modifiers.number_of_modifiers() == u8::from(stroke.modifiers.shift) => {
                let next = next_control(index, stroke.modifiers.shift, order.len());
                window.focus(&order[next], cx);
            }
            _ if index.is_none() => window.focus(&order[0], cx),
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
    });

    window.open_alert_dialog(cx, move |dialog, window, cx| {
        let _subscription = &keys;
        let pal = crate::theme::current_palette();
        let width = super::clamped_popover_w(360., window);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        // #1 & #21: Never display raw multi-segment disk paths; show clean heading + body.
        let mut lines = description.lines().map(str::trim).filter(|l| !l.is_empty());
        let first_line = lines.next().unwrap_or_default();
        let clean_subject = if (first_line.starts_with('/') || first_line.contains(":\\"))
            && first_line.len() > 28
        {
            super::short_file_label(first_line)
        } else {
            first_line.to_string()
        };
        let rest_body: String = lines.collect::<Vec<_>>().join(" ");

        let decision = |id: &'static str, label: &'static str, accept: bool| {
            let pending = pending.clone();
            let remember = remember.clone();
            let theme = cx.theme();
            let (bg, btn_fg, hover) = if accept {
                (
                    theme.button_danger,
                    theme.button_danger_foreground,
                    theme.button_danger_hover,
                )
            } else {
                (theme.button, theme.button_foreground, theme.button_hover)
            };
            let accessible = if accept {
                text("Sí, eliminar", "Yes, delete")
            } else {
                text("No, cancelar", "No, cancel")
            };
            keyboard_button(h_flex().id(id), accessible)
                .track_focus(if accept { &yes } else { &no })
                .capture_key_down(|event, window, cx| {
                    if event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                })
                .aria_description(description.clone())
                .justify_center()
                .min_w(ui_px(88.))
                .h(ui_px(34.))
                .px_4()
                .rounded_full()
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .cursor_pointer()
                .bg(bg)
                .text_color(btn_fg)
                .hover(move |s| s.bg(hover))
                // Preserve the destructive button's foreground and background together.
                .active(move |s| s.bg(hover).text_color(btn_fg))
                .child(label)
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    let Some(operation) = pending.take() else {
                        return;
                    };
                    window.close_dialog(cx);
                    if accept {
                        operation(mode == Policy::Ask && remember.get(), window, cx);
                    }
                })
        };
        // The component's focus trap does not forward its dialog role to AccessKit.
        // Put the accessible name, warning and all interactive controls on one group.
        let title = text("¿Eliminar elemento?", "Delete item?");
        let mut controls = div()
            .id("removal-alert")
            .role(gpui::Role::AlertDialog)
            .aria_modal(true)
            .aria_label(title)
            .aria_description(description.clone())
            .w_full()
            .flex()
            .flex_col()
            .items_stretch()
            .gap_3();
        let dialog = dialog
            .keyboard(false)
            .on_ok(|_, _, _| false)
            .width(width)
            .title(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_2p5()
                    .font_family(crate::theme::UI_FONT)
                    .child(
                        div()
                            .size(ui_px(32.))
                            .rounded_full()
                            .bg(crate::theme::rgba_with_alpha(pal.err_hex, 0.14))
                            .border_1()
                            .border_color(crate::theme::rgba_with_alpha(pal.err_hex, 0.30))
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .child(
                                Icon::new(LucideIconName::Trash)
                                    .size(ui_px(14.))
                                    .text_color(pal.err),
                            ),
                    )
                    .child(
                        div()
                            .text_size(crate::theme::type_scale::subtitle())
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .child(title),
                    ),
            )
            .description(
                gpui_kit::component::v_flex()
                    .w_full()
                    .gap_1p5()
                    .font_family(crate::theme::UI_FONT)
                    .when(!clean_subject.is_empty(), |col| {
                        col.child(
                            div()
                                .px_3()
                                .py_1p5()
                                .rounded(crate::theme::radius::control())
                                .bg(pal.pill_bg)
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(fg)
                                .truncate()
                                .child(clean_subject.clone()),
                        )
                    })
                    .when(!rest_body.is_empty(), |col| {
                        col.child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .whitespace_normal()
                                .child(rest_body.clone()),
                        )
                    }),
            );
        if let Some(focus) = &option {
            let flag = remember.clone();
            let label = text("No volver a preguntar", "Don't ask again");
            let checked = flag.get();
            controls = controls.child(
                keyboard_button(h_flex().id("remember-removal"), label)
                    .track_focus(focus)
                    .role(gpui::Role::CheckBox)
                    .aria_toggled(checked.into())
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded_full()
                    .cursor_pointer()
                    .hover(move |s| s.bg(pal.row_hover))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(ui_px(16.))
                            .rounded_full()
                            .border_1()
                            .border_color(if checked { pal.primary } else { pal.border })
                            .bg(if checked { pal.primary } else { gpui::rgba(0x00000000) })
                            .when(checked, |d| {
                                d.child(
                                    Icon::new(LucideIconName::Check)
                                        .size(ui_px(10.))
                                        .text_color(pal.primary_fg),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(label),
                    )
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        flag.set(!flag.get());
                        window.refresh();
                    }),
            );
        }
        dialog.footer(
            controls.child(
                DialogFooter::new()
                    .w_full()
                    .justify_end()
                    .gap_2()
                    .child(decision("keep-item", text("Cancelar", "Cancel"), false))
                    .child(decision("delete-item", text("Eliminar", "Delete"), true)),
            ),
        )
    });
    window.focus(&first, cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deletion_dialog_returns_to_no_and_cycles_only_available_controls() {
        for count in [2, 3] {
            assert_eq!(next_control(None, false, count), 0);
            assert_eq!(next_control(None, true, count), 0);
            assert_eq!(next_control(Some(0), true, count), count - 1);
            for index in 0..count {
                let next = next_control(Some(index), false, count);
                assert!(next < count);
                assert_eq!(next_control(Some(next), true, count), index);
            }
        }
    }

    #[test]
    fn protected_actions_always_ask_even_when_reversible_actions_were_disabled() {
        assert_eq!(policy(true, true), Policy::Always);
        assert_eq!(policy(true, false), Policy::Always);
        assert_eq!(policy(false, false), Policy::Ask);
        assert_eq!(policy(false, true), Policy::Skip);
    }
}

fn text(es: &'static str, en: &'static str) -> &'static str {
    crate::i18n::t(en, es)
}

impl AgentCockpitApp {
    pub(super) fn confirm_todo_delete(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(item) = self.todos.iter().find(|t| t.id == id).cloned() else {
            return;
        };
        let view = cx.weak_entity();
        let info = text(
            "Se quitará de la lista de tareas.",
            "This item will be removed from the task list.",
        );
        ask(
            format!("{}\n{info}", item.title),
            false,
            self.skip_list_delete_prompt,
            window,
            cx,
            move |remember, _, cx| {
                let _ = view.update(cx, |this, cx| {
                    if this.todos.contains(&item) {
                        this.skip_list_delete_prompt |= remember;
                        this.delete_todo_item(&item.id, cx);
                    }
                });
            },
        );
    }

    pub(super) fn confirm_chat_batch(&self, window: &mut Window, cx: &mut Context<Self>) {
        let selected: Vec<_> = self
            .threads
            .iter()
            .filter(|chat| eligible(chat.is_trashed(), chat.archived, chat.is_assistant_bot))
            .map(|chat| chat.id)
            .collect();
        if selected.is_empty() {
            return;
        }
        let info = text(
            "Chats que se moverán a la papelera. Se detendrán las ejecuciones activas. Podrás restaurar los chats durante 15 días.",
            "Chats to move to Trash. Active runs will stop. You can restore the chats for 15 days.",
        );
        let owner = cx.weak_entity();
        ask(
            format!("{} · {info}", selected.len()),
            true,
            false,
            window,
            cx,
            move |_, _, cx| {
                let _ = owner.update(cx, |this, cx| {
                    for id in selected {
                        if this.threads.iter().any(|chat| {
                            chat.id == id
                                && eligible(chat.is_trashed(), chat.archived, chat.is_assistant_bot)
                        }) {
                            this.trash_thread_without_snapshot(id);
                        }
                    }
                    this.sync_tray_attention_badge();
                    this.save_workspace_snapshot();
                    cx.notify();
                });
            },
        );
    }

    fn trash_contents(&self) -> (Vec<(ThreadId, Option<i64>)>, Vec<(String, i64)>) {
        let chats = self
            .threads
            .iter()
            .filter(|t| t.is_trashed())
            .map(|t| (t.id, t.trashed_at))
            .collect();
        let projects = self
            .trashed_projects
            .iter()
            .map(|p| (p.path.clone(), p.trashed_at))
            .collect();
        (chats, projects)
    }

    pub(super) fn confirm_permanent_removal(
        &self,
        label: String,
        window: &mut Window,
        cx: &mut Context<Self>,
        apply: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let snapshot = self.trash_contents();
        let owner = cx.weak_entity();
        let detail = text(
            "Esta acción es permanente y no se puede deshacer.",
            "This action is permanent and cannot be undone.",
        );
        ask(
            format!("{label}\n{detail}"),
            true,
            false,
            window,
            cx,
            move |_, _, cx| {
                let _ = owner.update(cx, |this, cx| {
                    if this.trash_contents() == snapshot {
                        apply(this, cx);
                    }
                });
            },
        );
    }

    pub(super) fn confirm_gallery_clear(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(thread) = self.active_thread else {
            return;
        };
        let snapshot = |this: &Self| {
            this.active_thread_ref()
                .map(|chat| {
                    chat.cached_images
                        .iter()
                        .filter(|i| !this.is_image_favorited(&i.path))
                        .map(|i| i.path.clone())
                        .collect::<std::collections::HashSet<_>>()
                })
                .unwrap_or_default()
        };
        let files = snapshot(self);
        if files.is_empty() {
            return;
        }
        let info = text(
            "Se eliminarán las imágenes sin estrella del chat y sus copias locales sin uso. Se conservarán las favoritas.",
            "Delete unstarred images from this chat and remove unused local copies. Starred images will be kept.",
        );
        let owner = cx.weak_entity();
        ask(
            format!("{} · {info}", files.len()),
            true,
            false,
            window,
            cx,
            move |_, _, cx| {
                let _ = owner.update(cx, |this, cx| {
                    if this.active_thread == Some(thread) && snapshot(this) == files {
                        this.clear_thread_images(cx);
                    }
                });
            },
        );
    }

    pub(super) fn confirm_image_removal(
        &self,
        target: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(thread) = self.active_thread else {
            return;
        };
        if self.is_image_favorited(target) {
            return;
        }
        let path = target.to_owned();
        let owner = cx.weak_entity();
        let info = text(
            "Se quitará la imagen de este chat. Se borrará la copia local de Cockpit si ya no se usa.",
            "Remove this image from the chat. Delete the local Cockpit copy if it is no longer in use.",
        );
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        ask(
            format!("{name}\n{info}"),
            true,
            false,
            window,
            cx,
            move |_, _, cx| {
                let _ = owner.update(cx, |this, cx| {
                    if this.active_thread == Some(thread) {
                        this.delete_thread_image(&path, cx);
                    }
                });
            },
        );
    }
}

pub(super) fn eligible(trashed: bool, archived: bool, assistant: bool) -> bool {
    !trashed && !archived && !assistant
}

#[test]
fn bulk_move_excludes_archived_assistant_and_already_trashed_chats() {
    let chats = [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ];
    let moved: Vec<_> = chats
        .iter()
        .enumerate()
        .filter_map(|(id, &(t, a, p))| eligible(t, a, p).then_some(id))
        .collect();
    assert_eq!(moved, vec![0]);
}
