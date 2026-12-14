//! Every assistant owns a stable profile and a dedicated chat, independently
//! of which chat is selected or which desktop windows are visible.

use orchestrator_runtime::assistant_bot::{
    BotProfiles, PersonalBotConfig, load_bot_profiles, update_bot_profiles,
};

use super::*;

mod switcher;
mod mobile;
mod links;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum BotModalTab {
    #[default]
    Customize,
    Memory,
}

/// UI state for the Assistant Bot modal tabs and inline memory viewer/editor.
/// Stored as a GPUI Global to keep `AgentCockpitApp` initialization minimal.
#[derive(Default)]
pub(super) struct BotModalUiState {
    pub(super) tab: BotModalTab,
    pub(super) editing_index: Option<usize>,
    pub(super) add_input: Option<Entity<InputState>>,
    pub(super) edit_input: Option<Entity<InputState>>,
}

impl gpui::Global for BotModalUiState {}

fn thread_of(bot: &PersonalBotConfig) -> Option<ThreadId> {
    bot.bot_thread_id.as_deref().and_then(AgentId::from_uuid_str)
}

fn normalize_memory_note(raw: &str) -> Option<String> {
    let compact: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = compact.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(280).collect())
}

impl AgentCockpitApp {
    pub(super) fn bot_for_thread(&self, tid: ThreadId) -> Option<&PersonalBotConfig> {
        self.assistant_bots.iter().find(|bot| thread_of(bot) == Some(tid))
    }

    pub(super) fn assistant_for_destination(&self, thread: &ChatThread) -> Option<&PersonalBotConfig> {
        if thread.is_assistant_bot {
            return self.bot_for_thread(thread.id);
        }
        Some(self.assistant_bots.for_work(&thread.working_dir, Some(&thread.id.to_string()), &self.todos))
    }

    pub(super) fn active_bot(&self) -> &PersonalBotConfig {
        self.active_thread_ref().and_then(|th| self.assistant_for_destination(th))
            .unwrap_or_else(|| self.assistant_bots.for_work(&self.working_dir, None, &self.todos))
    }

    pub(super) fn refresh_bot_profiles(&mut self) {
        let profiles = load_bot_profiles();
        if profiles != self.assistant_bots {
            self.install_bot_profiles(profiles);
            self.restore_bot_threads();
        }
    }

    fn install_bot_profiles(&mut self, profiles: BotProfiles) {
        for bot in profiles.iter() {
            let Some(tid) = thread_of(bot) else { continue };
            let Some(th) = self.threads.iter_mut().find(|t| t.id == tid && t.is_assistant_bot)
                else { continue };
            // Appearance-only edits must not reset a running conversation.
            if self.assistant_bots.iter().find(|old| old.profile_id == bot.profile_id)
                .is_some_and(|old| old.build_system_block() != bot.build_system_block()) {
                th.cli_sessions = [None, None, None, None];
                th.compact_pending = !th.turns.is_empty();
            }
            th.title = format!("{} · Asistente", bot.display_name());
        }
        self.assistant_bots = profiles;
        self.detach_removed_assistants();
    }

    fn ensure_bot_memory_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let needs_add = !cx.has_global::<BotModalUiState>()
            || cx.global::<BotModalUiState>().add_input.is_none();
        let needs_edit = !cx.has_global::<BotModalUiState>()
            || cx.global::<BotModalUiState>().edit_input.is_none();
        if !needs_add && !needs_edit {
            return;
        }
        let add_input = if needs_add {
            let input = cx.new(|cx| {
                InputState::new(window, cx).placeholder(crate::i18n::t(
                    "Add a preference, goal, or fact to remember…",
                    "Añade una preferencia, meta o dato para recordar…",
                ))
            });
            cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit_new_bot_memory(window, cx);
                }
            })
            .detach();
            Some(input)
        } else {
            None
        };
        let edit_input = if needs_edit {
            let input = cx.new(|cx| {
                InputState::new(window, cx).placeholder(crate::i18n::t(
                    "Edit memory note…",
                    "Editar recuerdo…",
                ))
            });
            cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.commit_edit_bot_memory(window, cx);
                }
            })
            .detach();
            Some(input)
        } else {
            None
        };
        let ui = cx.default_global::<BotModalUiState>();
        if let Some(input) = add_input {
            ui.add_input = Some(input);
        }
        if let Some(input) = edit_input {
            ui.edit_input = Some(input);
        }
    }

    fn set_bot_draft(&mut self, mut cfg: PersonalBotConfig, window: &mut Window, cx: &mut Context<Self>) {
        // Automatically migrate legacy pixel-art pet IDs to smooth vector pets when editing.
        if let Some(raw) = cfg.pet_id.as_deref()
            && !desktop_pet::has_art(raw)
        {
            cfg.pet_id = Some(desktop_pet::effective_pet_id(&cfg));
        }
        self.bot_name_input.update(cx, |i, cx| i.set_value(&cfg.name, window, cx));
        self.bot_tagline_input.update(cx, |i, cx| i.set_value(&cfg.role_tagline, window, cx));
        self.bot_persona_input.update(cx, |i, cx| i.set_value(&cfg.persona_prompt, window, cx));
        self.bot_form_scroll = Default::default();
        self.pixel_pets_open = false;
        self.bot_links_open = false;
        self.creating_bot = false;
        self.bot_original_links.clone_from(&cfg.cockpit_links);
        self.bot_draft = cfg;
        self.bot_notice = None;
        self.ensure_bot_memory_inputs(window, cx);
        let ui = cx.default_global::<BotModalUiState>();
        ui.editing_index = None;
        if let Some(add_input) = ui.add_input.clone() {
            add_input.update(cx, |i, cx| i.set_value("", window, cx));
        }
    }

    pub(super) fn sync_assistant_bot_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_bot_draft(self.active_bot().clone(), window, cx);
    }

    pub(super) fn open_bot_editor(&mut self, profile: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        let draft = match profile {
            Some(id) => self.assistant_bots.iter().find(|bot| bot.profile_id == id).cloned(),
            None => {
                let n = (2..).find(|n| !self.assistant_bots.iter().any(|bot| {
                    bot.display_name() == format!("Assistant {n}") || bot.display_name() == format!("Asistente {n}")
                })).unwrap();
                let name = format!("{} {n}", crate::i18n::t("Assistant", "Asistente"));
                match PersonalBotConfig::new_profile(name) {
                    Ok(bot) => Some(bot),
                    Err(error) => {
                        self.bot_notice = Some(error);
                        cx.notify();
                        return;
                    }
                }
            }
        };
        let Some(draft) = draft else { return };
        self.set_bot_draft(draft, window, cx);
        cx.default_global::<BotModalUiState>().tab = BotModalTab::Customize;
        self.creating_bot = profile.is_none();
        self.modal_standalone = true;
        self.active_modal = Some(ActiveModal::AssistantBot);
        cx.notify();
    }

    pub(super) fn open_bot_memory_modal(&mut self, profile: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.open_bot_editor(Some(profile), window, cx);
        cx.default_global::<BotModalUiState>().tab = BotModalTab::Memory;
        cx.notify();
    }

    pub(super) fn open_assistant_bot_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_bot_editor(Some(self.active_bot().profile_id), window, cx);
    }

    pub(super) fn save_assistant_bot_form(&mut self, cx: &mut Context<Self>) -> bool {
        let draft = &mut self.bot_draft;
        let name = self.bot_name_input.read(cx).value();
        draft.name = if name.trim().is_empty() {
            crate::i18n::t("Assistant", "Asistente").into()
        } else {
            name.trim().chars().take(40).collect()
        };
        draft.role_tagline = self.bot_tagline_input.read(cx).value().trim().chars().take(90).collect();
        draft.persona_prompt = self.bot_persona_input.read(cx).value().trim().to_owned();
        let profile = draft.profile_id;
        let creating = self.creating_bot;
        let pending_notes = draft.memory_notes.clone();
        let result = update_bot_profiles(&self.assistant_bots, |bots| {
            bots.save_draft(draft, creating)?;
            if creating && !pending_notes.is_empty() {
                bots.get_mut(profile)?.memory_notes = pending_notes;
            }
            if profile != 0 && self.bot_original_links != draft.cockpit_links {
                bots.assign(profile, &self.bot_original_links, &draft.cockpit_links, &self.assistant_bots)?;
            }
            Ok(())
        });
        let profiles = match result {
            Ok(bots) => bots,
            Err(error) => {
                self.bot_notice = Some(format!("{}: {error}", crate::i18n::t(
                    "Could not save the assistant", "No se pudo guardar el asistente"
                )));
                cx.notify();
                return false;
            }
        };
        self.creating_bot = false;
        self.bot_original_links.clone_from(&draft.cockpit_links);
        self.install_bot_profiles(profiles);
        self.bot_notice = None;
        let saved = self.ensure_bot_thread(profile).is_some();
        self.save_workspace_snapshot();
        cx.notify();
        saved
    }

    pub(super) fn add_bot_memory(
        &mut self,
        profile: u64,
        raw: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some(note) = normalize_memory_note(raw) else {
            return Ok(());
        };
        if self.creating_bot && self.bot_draft.profile_id == profile {
            if !self.bot_draft.memory_notes.iter().any(|n| n == &note) {
                self.bot_draft.memory_notes.push(note);
            }
            cx.notify();
            return Ok(());
        }
        let profiles = update_bot_profiles(&self.assistant_bots, |bots| {
            let bot = bots.get_mut(profile)?;
            if !bot.memory_notes.iter().any(|n| n == &note) {
                bot.memory_notes.push(note.clone());
            }
            Ok(())
        })?;
        self.install_bot_profiles(profiles);
        if self.bot_draft.profile_id == profile
            && let Some(saved) = self.assistant_bots.iter().find(|b| b.profile_id == profile)
        {
            self.bot_draft.memory_notes.clone_from(&saved.memory_notes);
        }
        self.bot_notice = None;
        cx.notify();
        Ok(())
    }

    pub(super) fn update_bot_memory(
        &mut self,
        profile: u64,
        index: usize,
        raw: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some(note) = normalize_memory_note(raw) else {
            return self.delete_bot_memory(profile, index, cx);
        };
        if self.creating_bot && self.bot_draft.profile_id == profile {
            if let Some(slot) = self.bot_draft.memory_notes.get_mut(index) {
                *slot = note;
            }
            cx.notify();
            return Ok(());
        }
        let profiles = update_bot_profiles(&self.assistant_bots, |bots| {
            let bot = bots.get_mut(profile)?;
            let slot = bot
                .memory_notes
                .get_mut(index)
                .ok_or_else(|| crate::i18n::t("Memory item not found", "Recuerdo no encontrado").to_owned())?;
            *slot = note.clone();
            Ok(())
        })?;
        self.install_bot_profiles(profiles);
        if self.bot_draft.profile_id == profile
            && let Some(saved) = self.assistant_bots.iter().find(|b| b.profile_id == profile)
        {
            self.bot_draft.memory_notes.clone_from(&saved.memory_notes);
        }
        self.bot_notice = None;
        cx.notify();
        Ok(())
    }

    pub(super) fn delete_bot_memory(
        &mut self,
        profile: u64,
        index: usize,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.creating_bot && self.bot_draft.profile_id == profile {
            if index < self.bot_draft.memory_notes.len() {
                self.bot_draft.memory_notes.remove(index);
            }
            cx.notify();
            return Ok(());
        }
        let profiles = update_bot_profiles(&self.assistant_bots, |bots| {
            let bot = bots.get_mut(profile)?;
            if index < bot.memory_notes.len() {
                bot.memory_notes.remove(index);
            }
            Ok(())
        })?;
        self.install_bot_profiles(profiles);
        if self.bot_draft.profile_id == profile
            && let Some(saved) = self.assistant_bots.iter().find(|b| b.profile_id == profile)
        {
            self.bot_draft.memory_notes.clone_from(&saved.memory_notes);
        }
        self.bot_notice = None;
        cx.notify();
        Ok(())
    }

    pub(super) fn clear_bot_memory(
        &mut self,
        profile: u64,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.creating_bot && self.bot_draft.profile_id == profile {
            self.bot_draft.memory_notes.clear();
            cx.default_global::<BotModalUiState>().editing_index = None;
            cx.notify();
            return Ok(());
        }
        let profiles = update_bot_profiles(&self.assistant_bots, |bots| {
            bots.get_mut(profile)?.memory_notes.clear();
            Ok(())
        })?;
        self.install_bot_profiles(profiles);
        if self.bot_draft.profile_id == profile {
            self.bot_draft.memory_notes.clear();
        }
        cx.default_global::<BotModalUiState>().editing_index = None;
        self.bot_notice = None;
        cx.notify();
        Ok(())
    }

    pub(super) fn submit_new_bot_memory(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = cx
            .has_global::<BotModalUiState>()
            .then(|| cx.global::<BotModalUiState>().add_input.clone())
            .flatten()
        else {
            return;
        };
        let text = input.read(cx).value().to_string();
        let profile = self.bot_draft.profile_id;
        match self.add_bot_memory(profile, &text, cx) {
            Ok(()) => {
                input.update(cx, |i, cx| i.set_value("", window, cx));
            }
            Err(error) => {
                self.bot_notice = Some(error);
                cx.notify();
            }
        }
    }

    pub(super) fn begin_edit_bot_memory(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ensure_bot_memory_inputs(window, cx);
        let current = self.bot_draft.memory_notes.get(index).cloned().unwrap_or_default();
        let edit_input = {
            let ui = cx.default_global::<BotModalUiState>();
            ui.editing_index = Some(index);
            ui.edit_input.clone()
        };
        if let Some(input) = edit_input {
            input.update(cx, |i, cx| {
                i.set_value(current, window, cx);
                i.focus(window, cx);
            });
        }
        cx.notify();
    }

    pub(super) fn commit_edit_bot_memory(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (editing, edit_input) = if cx.has_global::<BotModalUiState>() {
            let ui = cx.global::<BotModalUiState>();
            (ui.editing_index, ui.edit_input.clone())
        } else {
            (None, None)
        };
        let (Some(index), Some(input)) = (editing, edit_input) else {
            return;
        };
        let text = input.read(cx).value().to_string();
        let profile = self.bot_draft.profile_id;
        match self.update_bot_memory(profile, index, &text, cx) {
            Ok(()) => {
                cx.default_global::<BotModalUiState>().editing_index = None;
                input.update(cx, |i, cx| i.set_value("", window, cx));
            }
            Err(error) => {
                self.bot_notice = Some(error);
            }
        }
        cx.notify();
    }

    // Recover an unlinked legacy conversation only for the original assistant.
    // Never adopt an ordinary chat or one already assigned to another profile.
    fn legacy_bot_thread(&self) -> Option<ThreadId> {
        self.threads.iter().find(|thread| {
            thread.is_assistant_bot && !thread.archived && !thread.is_trashed() && self.bot_for_thread(thread.id).is_none()
        }).map(|thread| thread.id)
    }

    pub(super) fn ensure_bot_thread(&mut self, profile: u64) -> Option<ThreadId> {
        let config = self.assistant_bots.iter().find(|bot| bot.profile_id == profile)?;
        let current = thread_of(config);
        let id = current
            .or_else(|| (profile == 0).then(|| self.legacy_bot_thread()).flatten())
            .unwrap_or_else(ThreadId::new);
        if self.threads.iter().any(|t| t.id == id && !t.is_assistant_bot) {
            self.bot_notice = Some(crate::i18n::t("Chat is already assigned", "El chat ya está asignado").into());
            return None;
        }
        if current.is_none() {
            match update_bot_profiles(&self.assistant_bots, |bots| {
                let bot = bots.get_mut(profile)?;
                if thread_of(bot).is_some_and(|other| other != id) {
                    return Err("El asistente cambió en otra ventana".into());
                }
                bot.bot_thread_id = Some(id.to_string());
                Ok(())
            }) {
                Ok(profiles) => self.install_bot_profiles(profiles),
                Err(error) => {
                    self.bot_notice = Some(error);
                    return None;
                }
            }
        }
        let title = format!("{} · Asistente", self.bot_for_thread(id)?.display_name());
        if let Some(th) = self.threads.iter_mut().find(|t| t.id == id) {
            th.pinned = false;
            th.archived = false;
            th.archived_at = None;
            th.trashed_at = None;
            th.title = title;
        } else {
            // A new assistant is a separate chat. Do not inherit settings from
            // an unrelated foreground conversation or force editing permission.
            let pin = self.new_chat_selection();
            let mut thread =
                ChatThread::blank(id, title, general_chat_dir(), pin.kind, pin.label.clone());
            thread.is_assistant_bot = true;
            thread.permission_profile = self.access;
            thread.model_selection = Some(pin);
            self.threads.push(thread);
        }
        Some(id)
    }

    pub(super) fn restore_bot_threads(&mut self) {
        self.detach_removed_assistants();
        // Cluster can create profiles before Cockpit has ever opened their chats.
        let ids = self.assistant_bots.iter().filter(|bot| bot.profile_id != 0
            || !self.assistant_bots.additional_assistants.is_empty()
            || thread_of(bot).is_none() && self.legacy_bot_thread().is_some())
            // Refresh only missing chats. A profile edit on a different device
            // must never restore another user's archived or trashed thread.
            .filter(|bot| !thread_of(bot).is_some_and(|id| self.threads.iter().any(|t| t.id == id)))
            .map(|bot| bot.profile_id).collect::<Vec<_>>();
        for id in ids {
            self.ensure_bot_thread(id);
        }
    }

    pub(super) fn open_bot_chat(&mut self, profile: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.ensure_bot_thread(profile) else {
            self.show_bot_error(profile, window, cx);
            return;
        };
        self.active_modal = None;
        self.switch_to_thread(id, window, cx);
        self.sync_pet_preset_instructions(Some(id), cx);
        self.save_workspace_snapshot();
        cx.notify();
    }

    fn show_bot_error(&mut self, profile: u64, window: &mut Window, cx: &mut Context<Self>) {
        let notice = self.bot_notice.take();
        self.open_bot_editor(Some(profile), window, cx);
        self.bot_notice = notice;
        cx.notify();
    }

    pub(super) fn clear_personal_bot_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(profile) = self.active_thread.and_then(|tid| self.bot_for_thread(tid))
            .map(|bot| bot.profile_id) {
            self.clear_bot_chat(profile, window, cx);
        }
    }

    pub(super) fn clear_bot_chat(&mut self, profile: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.ensure_bot_thread(profile) else {
            self.show_bot_error(profile, window, cx);
            return;
        };
        self.switch_to_thread(id, window, cx);
        self.confirm_history_edit(id, super::chat_history::HistoryTarget::Conversation, window, cx);
    }

    pub(super) fn keep_bot_memory(&mut self, id: ThreadId, pairs: &[(String, String)]) -> Result<(), String> {
        let Some(profile) = self.bot_for_thread(id).map(|b| b.profile_id) else {
            return Err(crate::i18n::t("Assistant not found", "No se encontró el asistente").into());
        };
        let profiles = update_bot_profiles(&self.assistant_bots, |bots| {
            let bot = bots.get_mut(profile)?;
            if thread_of(bot) != Some(id) {
                return Err("El asistente cambió en otra ventana".into());
            }
            bot.archive_turns_to_memory(pairs);
            Ok(())
        })?;
        self.install_bot_profiles(profiles);
        Ok(())
    }
}

#[cfg(test)]
mod memory_tests {
    use super::normalize_memory_note;

    #[test]
    fn memory_notes_normalize_whitespace_and_reject_blank_entries() {
        assert_eq!(normalize_memory_note("   \n\t  "), None);
        assert_eq!(
            normalize_memory_note("  Prefers   concise\nSpanish   replies  "),
            Some("Prefers concise Spanish replies".into())
        );
        let long = "a".repeat(320);
        assert_eq!(normalize_memory_note(&long).unwrap().chars().count(), 280);
    }
}

mod editor;
