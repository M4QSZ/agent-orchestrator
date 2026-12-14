//! Editing an assignment never opens the target or copies its messages.
use crate::readability::ui_px;
use super::*;
use crate::i18n::t;
use orchestrator_runtime::assistant_bot::BotLink;

impl AgentCockpitApp {
    pub(super) fn detach_removed_assistants(&mut self) {
        // The shared registry may have changed while Cockpit was closed. An old
        // secondary conversation must never be claimed as the primary's legacy chat.
        for id in self
            .assistant_bots
            .retired_threads()
            .filter_map(AgentId::from_uuid_str)
        {
            if self.bot_for_thread(id).is_some() {
                continue;
            }
            if let Some(th) = self
                .threads
                .iter_mut()
                .find(|th| th.id == id && th.is_assistant_bot)
            {
                th.is_assistant_bot = false;
                th.archived = true;
                th.archived_at =
                    Some(orchestrator_runtime::autocomplete_usage::now_unix_secs() as i64);
                th.pinned = false;
                th.cli_sessions = [None, None, None, None];
                th.compact_pending = !th.turns.is_empty();
            }
        }
        #[cfg(target_os = "linux")]
        self.embedded_profiles
            .retain(|id| self.assistant_bots.iter().any(|bot| bot.profile_id == *id));
    }

    pub(super) fn confirm_remove_bot(
        &mut self,
        profile: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(bot) = self
            .assistant_bots
            .additional_assistants
            .iter()
            .find(|b| b.profile_id == profile)
        else {
            return;
        };
        let saved = bot.clone();
        let detail = format!(
            "{}\n\n{}",
            bot.display_name(),
            t(
                "This assistant will be removed from Cockpit and Cluster. Its pet will close and its links will stop. The chat will be archived with its memory, stars and draft.",
                "Se eliminará de Cockpit y Cluster, se cerrará su mascota y dejarán de usarse sus vínculos. El chat se archivará con su memoria, destacados y borrador."
            )
        );
        let answer = window.prompt(
            gpui::PromptLevel::Warning,
            t("Remove assistant?", "¿Eliminar asistente?"),
            Some(&detail),
            &[
                gpui::PromptButton::Cancel(t("Cancel", "Cancelar").into()),
                gpui::PromptButton::Other(t("Remove", "Eliminar").into()),
            ],
            cx,
        );
        cx.spawn_in(window, async move |view, cx| {
            if answer.await.ok() != Some(1) {
                return;
            }
            let _ = view.update_in(cx, |this, window, cx| {
                let tid = thread_of(&saved);
                let busy = this
                    .threads
                    .iter()
                    .any(|th| Some(th.id) == tid && th.history_busy());
                let result = if busy {
                    Err(t(
                        "Wait until the chat and queue finish.",
                        "Espera a que terminen el chat y su cola.",
                    )
                    .to_owned())
                } else {
                    update_bot_profiles(&this.assistant_bots, |profiles| {
                        if *profiles.get_mut(profile)? != saved {
                            return Err(t(
                                "The assistant changed. Reopen it.",
                                "El asistente cambió. Vuelve a abrirlo.",
                            )
                            .into());
                        }
                        profiles.remove_secondary(profile)
                    })
                };
                match result {
                    Ok(profiles) => {
                        this.install_bot_profiles(profiles);
                        this.active_modal = None;
                        if tid.is_some() && this.active_thread == tid {
                            this.open_bot_chat(0, window, cx);
                        }
                        this.save_workspace_snapshot();
                    }
                    Err(e) => {
                        if this.bot_draft.profile_id != profile
                            || this.active_modal != Some(ActiveModal::AssistantBot)
                        {
                            this.open_bot_editor(Some(profile), window, cx);
                        }
                        this.bot_notice = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn bot_link_choices(&self) -> Vec<(BotLink, String)> {
        let mut entries = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        let mut push = |key: BotLink, label: String| {
            if seen.insert(key.clone()) {
                entries.push((key, label));
            }
        };
        let folder = |dir: &Path| {
            dir.file_name()
                .unwrap_or(dir.as_os_str())
                .to_string_lossy()
                .into_owned()
        };
        let chats = || {
            self.threads
                .iter()
                .filter(|th| !th.is_trashed() && !th.is_assistant_bot && !th.archived)
        };
        let general = general_chat_dir();
        for dir in self
            .open_projects
            .iter()
            .chain(chats().map(|th| &th.working_dir))
        {
            if *dir != general {
                push(BotLink::Project(dir.clone()), folder(dir));
            }
        }
        for th in chats() {
            let label = if th.working_dir != general {
                format!("{} · {}", th.title, folder(&th.working_dir))
            } else {
                th.title.clone()
            };
            push(BotLink::Chat(th.id.to_string()), label);
        }
        for task in self.todos.iter().filter(|item| !item.completed) {
            let suffix = task
                .project_dir
                .as_deref()
                .map(|p| format!(" · {}", folder(Path::new(p))))
                .unwrap_or_default();
            push(
                BotLink::Task(task.id.clone()),
                format!("{}{suffix}", task.title),
            );
        }
        // Closed or moved targets must remain removable.
        for link in self
            .bot_draft
            .cockpit_links
            .iter()
            .chain(&self.bot_original_links)
        {
            let label = match link {
                BotLink::Project(path) => folder(path),
                BotLink::Task(id) | BotLink::Chat(id) => id.clone(),
            };
            push(link.clone(), label);
        }
        entries
    }

    pub(super) fn bot_links(&self, cx: &Context<Self>) -> gpui::AnyElement {
        let pal = crate::theme::current_palette();
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let draft = &self.bot_draft;
        let label = t(
            "Link to projects, chats and tasks",
            "Vincular a proyectos, chats y tareas",
        );
        let expanded = self.bot_links_open;
        let anchor = gpui::ScrollAnchor::for_handle(self.bot_form_scroll.clone());
        let height = ui_px(if cfg!(any(target_os = "ios", target_os = "android")) {
            44.
        } else {
            34.
        });
        v_flex().w_full().min_w_0().gap_2().child(
            h_flex().id("bot-toggle-links").anchor_scroll(Some(anchor.clone())).role(gpui::Role::Button).aria_label(label).focusable().tab_stop(true)
                .aria_expanded(expanded).h(height).w_full().min_w_0().items_center().gap_2()
                .pl_3().pr_1p5().rounded_full().border_1().border_color(pal.hairline).bg(pal.pill_bg)
                .hover(move |s|s.bg(pal.row_hover)).focus_visible(move|s|s.border_color(fg)).cursor_pointer()
                .on_click(cx.listener(move |this,_,window,cx|{
                    if !expanded { anchor.scroll_to(window,cx); }
                    this.bot_links_open=!this.bot_links_open;
                    cx.notify();
                }))
                .child(div().flex_1().min_w_0().truncate().text_xs().font_weight(gpui::FontWeight::MEDIUM).child(label))
                .child(div().text_xs().text_color(muted).child(draft.cockpit_links.len().to_string()))
                .child(div().size(ui_px(22.)).flex_shrink_0().flex().items_center().justify_center()
                    .child(Icon::new(if expanded{LucideIconName::ChevronUp}else{LucideIconName::ChevronDown}).size(ui_px(14.))))
        ).when(expanded,|col|{
            let entries=self.bot_link_choices();
            let note=if entries.is_empty(){
                t("Create a project, chat or task first.","Crea primero un proyecto, chat o tarea.")
            }else{
                t("The first linked open task in a chat takes priority, then its chat and project. Saving replaces the assistant shown for each selected item.",
                  "Tiene prioridad la primera tarea pendiente vinculada al chat, luego el chat y el proyecto. Al guardar se sustituye al asistente indicado en cada selección.")
            };
            col.child(div().text_xs().text_color(muted).child(note))
            .child(v_flex().id("bot-link-items").max_h(ui_px(218.)).overflow_y_scroll().w_full().gap_0p5()
                .children(entries.into_iter().enumerate().map(|(index,(link,title))|{
                    let kind=match &link {BotLink::Project(_)=>t("Project","Proyecto"), BotLink::Chat(_)=>t("Chat","Chat"),BotLink::Task(_)=>t("Task","Tarea")};
                    let on=draft.cockpit_links.contains(&link);
                    let owner=self.assistant_bots.owner(&link).filter(|b|b.profile_id!=draft.profile_id).map(|b|b.display_name().to_owned());
                    let tip=match &link {BotLink::Project(path)=>path.display().to_string(),_=>title.clone()};
                    h_flex().id(("bot-link",index)).w_full().min_w_0().h(height).flex_shrink_0().px_2().gap_2().items_center()
                        .role(gpui::Role::Button).focusable().tab_stop(true).aria_label(format!("{kind} · {title}"))
                        .aria_toggled(if on {gpui::Toggled::True}else{gpui::Toggled::False})
                        .rounded_full().cursor_pointer().when(on,|r|r.bg(pal.row_active))
                        .hover(move|r|r.bg(pal.row_hover)).focus_visible(move|r|r.bg(pal.pill_active_bg))
                        .tooltip(move|w,cx|make_wrapped_tooltip(tip.clone(),w,cx))
                        .child(div().size(ui_px(16.)).flex_shrink_0().when(on,|r|r.child(Icon::new(LucideIconName::Check).size(ui_px(14.)))))
                        .child(div().text_xs().text_color(muted).child(kind))
                        .child(div().flex_1().min_w_0().text_xs().truncate().child(title))
                        .when_some(owner,|row,name|row.child(div().max_w(ui_px(90.)).text_xs().truncate().text_color(muted).child(name)))
                        .on_click(cx.listener(move|this,_,_,cx|{
                            let links=&mut this.bot_draft.cockpit_links;
                            if !links.remove(&link){links.insert(link.clone());}
                            cx.notify();
                        }))
                })))
        }).into_any_element()
    }
}
