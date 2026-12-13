//! Confirmation belongs to the selected item. Closing or cancelling never changes preferences.
use super::{AgentCockpitApp, ThreadId};
use gpui::{App, Context, ParentElement, Window, px};
use gpui_kit::component::{WindowExt, button::ButtonVariant, checkbox::Checkbox};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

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
        commit(false, window, cx);
        return;
    }
    let remember = Rc::new(Cell::new(false));
    let pending = Rc::new(RefCell::new(Some(commit)));
    window.open_alert_dialog(cx, move |dialog, window, _| {
        let width = (window.viewport_size().width.as_f32() - 32.).clamp(160., 372.);
        let mut dialog = dialog
            .confirm()
            .width(px(width))
            .title(text("¿Eliminar?", "Delete?"))
            .description(description.clone())
            .cancel_text(text("No", "No"))
            .ok_text(text("Sí", "Yes"))
            .ok_variant(ButtonVariant::Danger);
        if mode == Policy::Ask {
            let flag = remember.clone();
            dialog = dialog.child(
                Checkbox::new("remember-removal")
                    .label(text("No volver a preguntar", "Don't ask again"))
                    .checked(remember.get())
                    .on_change(move |value, w, _| {
                        flag.set(*value);
                        w.refresh();
                    }),
            );
        }
        let flag = remember.clone();
        let action = pending.clone();
        dialog.on_ok(move |_, w, cx| {
            let selected = action.borrow_mut().take();
            if let Some(run) = selected {
                run(mode == Policy::Ask && flag.get(), w, cx);
            }
            true
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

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
