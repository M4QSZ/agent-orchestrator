//! Every assistant owns a stable profile and a dedicated chat, independently
//! of which chat is selected or which desktop windows are visible.

use orchestrator_runtime::assistant_bot::{
    BOT_PET_PRESETS, BotProfiles, PersonalBotConfig, load_bot_profiles, update_bot_profiles,
};

use super::*;

mod switcher;

fn thread_of(bot: &PersonalBotConfig) -> Option<ThreadId> {
    bot.bot_thread_id.as_deref().and_then(AgentId::from_uuid_str)
}

impl AgentCockpitApp {
    pub(super) fn bot_for_thread(&self, tid: ThreadId) -> Option<&PersonalBotConfig> {
        self.assistant_bots.iter().find(|bot| thread_of(bot) == Some(tid))
    }

    pub(super) fn active_bot(&self) -> &PersonalBotConfig {
        self.active_thread_ref().filter(|t| t.is_assistant_bot)
            .and_then(|t| self.bot_for_thread(t.id))
            .unwrap_or(&self.assistant_bots.primary)
    }

    pub(super) fn refresh_bot_profiles(&mut self) {
        let profiles = load_bot_profiles();
        if profiles != self.assistant_bots {
            self.install_bot_profiles(profiles);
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
    }

    fn set_bot_draft(&mut self, cfg: PersonalBotConfig, window: &mut Window, cx: &mut Context<Self>) {
        self.bot_name_input.update(cx, |i, cx| i.set_value(&cfg.name, window, cx));
        self.bot_tagline_input.update(cx, |i, cx| i.set_value(&cfg.role_tagline, window, cx));
        self.bot_persona_input.update(cx, |i, cx| i.set_value(&cfg.persona_prompt, window, cx));
        self.bot_draft = cfg;
        self.bot_notice = None;
    }

    pub(super) fn sync_assistant_bot_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_bot_draft(self.active_bot().clone(), window, cx);
    }

    pub(super) fn open_bot_editor(&mut self, profile: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        let draft = match profile {
            Some(id) => self.assistant_bots.iter().find(|bot| bot.profile_id == id).cloned(),
            None => {
                let n = self.assistant_bots.iter().count() + 1;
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
        self.modal_standalone = true;
        self.active_modal = Some(ActiveModal::AssistantBot);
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
        let result = update_bot_profiles(&self.assistant_bots, |bots| {
            bots.save_draft(draft);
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
        self.install_bot_profiles(profiles);
        self.bot_notice = None;
        let saved = self.ensure_bot_thread(profile).is_some();
        self.save_workspace_snapshot();
        cx.notify();
        saved
    }

    // Recover an unlinked legacy conversation only for the original assistant.
    // Never adopt an ordinary chat or one already assigned to another profile.
    fn legacy_bot_thread(&self) -> Option<ThreadId> {
        self.threads.iter().find(|thread| {
            thread.is_assistant_bot && !thread.is_trashed() && self.bot_for_thread(thread.id).is_none()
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
            let model = self.current_model();
            let mut thread =
                ChatThread::blank(id, title, general_chat_dir(), model.kind, model.label.clone());
            thread.is_assistant_bot = true;
            thread.permission_profile = PermissionProfile::AcceptEdits;
            thread.model_selection = Some(SavedModelSelection {
                kind: model.kind,
                id: model.id.clone(),
                label: model.label.clone(),
                automatic: self.automatic_model(),
                coordinator: self.coordinator_mode,
                effort: self.current_effort().map(str::to_owned),
            });
            self.threads.push(thread);
        }
        Some(id)
    }

    pub(super) fn restore_bot_threads(&mut self) {
        // Cluster can create profiles before Cockpit has ever opened their chats.
        let ids = self.assistant_bots.iter().filter(|bot| bot.profile_id != 0
            || !self.assistant_bots.additional_assistants.is_empty()
            || thread_of(bot).is_none() && self.legacy_bot_thread().is_some())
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
        if self.threads.iter().any(|t| t.id == id && t.is_running()) {
            self.bot_notice = Some(crate::i18n::t(
                "Stop the response before clearing this chat.",
                "Detén la respuesta antes de vaciar este chat.",
            ).into());
            self.show_bot_error(profile, window, cx);
            return;
        }
        let mut pairs: Vec<(String, String)> = Vec::new();
        if let Some(th) = self.threads.iter().find(|t| t.id == id) {
            let mut pending_user: Option<String> = None;
            for turn in &th.turns {
                if turn.is_user {
                    if let Some(prev_u) = pending_user.take() {
                        pairs.push((prev_u, String::new()));
                    }
                    let u = turn.user_text.trim().to_string();
                    if !u.is_empty() {
                        pending_user = Some(u);
                    }
                } else {
                    let reply = turn.markdown_text.trim().to_string();
                    if let Some(u) = pending_user.take() {
                        pairs.push((u, reply));
                    }
                }
            }
            if let Some(last_u) = pending_user {
                pairs.push((last_u, String::new()));
            }
        }

        if !pairs.is_empty() {
            match update_bot_profiles(&self.assistant_bots, |bots| {
                let bot = bots.get_mut(profile)?;
                if thread_of(bot) != Some(id) {
                    return Err("El asistente cambió en otra ventana".into());
                }
                bot.archive_turns_to_memory(&pairs);
                Ok(())
            }) {
                Ok(profiles) => self.install_bot_profiles(profiles),
                Err(error) => {
                    self.bot_notice = Some(error);
                    self.show_bot_error(profile, window, cx);
                    return;
                }
            }
        }

        if let Some(th) = self.threads.iter_mut().find(|t| t.id == id) {
            th.turns.clear();
            th.cli_sessions = [None, None, None, None];
            th.cli_synced_turns = [0, 0, 0, 0];
            th.cli_epoch_start = [0, 0, 0, 0];
            th.compaction_anchor = None;
            th.compact_pending = false;
            th.needs_attention = None;
            th.action_plan = None;
            th.queued_prompts.clear();
            th.draft_text.clear();
            th.draft_attachments.clear();
            th.auto_resume_at = None;
            th.auto_resume_prompt = None;
        }

        let mem_count = self.bot_for_thread(id).map_or(0, |bot| bot.memory_notes.len());
        self.bot_notice = Some(if mem_count > 0 {
            format!("Chat vaciado · memoria conservada ({mem_count} recuerdos).")
        } else {
            "Chat vaciado · listo para continuar.".to_string()
        });
        self.active_modal = None;
        self.switch_to_thread(id, window, cx);
        self.prompt_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn render_assistant_bot_modal(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let muted = cx.theme().muted_foreground;
        let pal = floating_palette(is_dark);
        let lang = self.ui_language;

        let preview_name = {
            let v = self.bot_name_input.read(cx).value().trim().to_string();
            if v.is_empty() {
                crate::i18n::t("Assistant", "Asistente").to_string()
            } else {
                v
            }
        };
        let preview_tagline = self.bot_tagline_input.read(cx).value().trim().to_string();
        let bot_accent = if self.theme_monochrome_accent { muted } else { gpui::rgb_to_hsla(rgb(self.bot_draft.accent_rgb_u32())) };
        let enabled = self.bot_draft.enabled;

        v_flex()
            .gap_3()
            // Live preview card
            .child(
                h_flex()
                    .p_3()
                    .when(self.bot_draft.pet_id.is_some(), |el| el.py_0().pl_0())
                    .rounded(crate::theme::radius::surface()).rounded_smoothing_ios()
                    .bg(pal.pill_bg)
                    .border_1()
                    .border_color(bot_accent.opacity(0.45))
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_3()
                            .when(self.bot_draft.pet_id.is_some(), |el| el.gap_2())
                            .child(
                                if let Some(id) = self.bot_draft.pet_id.as_deref() {
                                    div().flex_shrink_0()
                                        .child(desktop_pet::tracking(id, false, 96.))
                                } else {
                                div()
                                    .flex_shrink_0()
                                    .size(px(44.))
                                    .rounded_full()
                                    .bg(bot_accent.opacity(if is_dark { 0.24 } else { 0.16 }))
                                    .border_2()
                                    .border_color(bot_accent)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(20.))
                                    .text_color(bot_accent)
                                    .child(desktop_pet::icon(None, self.bot_draft.accent_rgb_u32(), 30.))
                                },
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .truncate()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(cx.theme().foreground)
                                            .child(preview_name.clone()),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_xs()
                                            .text_color(muted)
                                            .child(if preview_tagline.is_empty() {
                                                crate::i18n::tr(lang, "Personal assistant", "Asistente personal").to_string()
                                            } else {
                                                preview_tagline
                                            }),
                                    ),
                            ),
                    )
                    .child(
                        Button::new("bot-toggle-enabled")
                            .xsmall()
                            .outline()
                            .label(if enabled {
                                crate::i18n::tr(lang, "Persona ON", "Personaje activo")
                            } else {
                                crate::i18n::tr(lang, "Persona OFF", "Personaje pausado")
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.bot_draft.enabled = !this.bot_draft.enabled;
                                cx.notify();
                            })),
                    ),
            )
            // Name and icon-only mode
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        v_flex()
                            .flex_1()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(muted)
                                    .child(crate::i18n::tr(lang, "Assistant name", "Nombre del asistente")),
                            )
                            .child(Input::new(&self.bot_name_input).small()),
                    )
                    .items_end()
                    .child(
                        Button::new("bot-icon-only")
                            .small().outline()
                            .when(self.bot_draft.pet_id.is_none(), |b| b.bg(bot_accent.opacity(0.15)))
                            .child(desktop_pet::icon(None, self.bot_draft.accent_rgb_u32(), 16.))
                            .label(crate::i18n::tr(lang, "Icon only", "Solo icono"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.bot_draft.use_icon();
                                cx.notify();
                            })),
                    ),
            )
            .when_some(self.bot_notice.clone(), |col, note| {
                col.child(
                    div()
                        .text_xs()
                        .text_color(bot_accent)
                        .child(note),
                )
            })
            .child(desktop_pet::picker(
                self.bot_draft.pet_id.as_deref(), self.bot_draft.accent_rgb_u32(),
                lang.code() == "en", |this: &mut Self, pet, accent, _| {
                    if let Some(pet) = pet {
                        this.bot_draft.pet_id = Some(pet.id());
                    }
                    this.bot_draft.accent_hex = format!("#{accent:06x}");
                }, cx,
            ))
            // Animal companions
            .child(
                v_flex()
                    .gap_1p5()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(muted)
                            .child(crate::i18n::tr(
                                lang,
                                "Choose a character",
                                "Elige un personaje",
                            )),
                    )
                    .child(
                        h_flex()
                            .gap_1p5()
                            .flex_wrap()
                            .justify_center()
                            .children(BOT_PET_PRESETS.iter().enumerate().map(|(ix, preset)| {
                                let p_accent = gpui::rgb_to_hsla(rgb(
                                    u32::from_str_radix(preset.accent_hex.trim_start_matches('#'), 16)
                                        .unwrap_or(0x6366f1),
                                ));
                                let p_accent = if self.theme_monochrome_accent { muted } else { p_accent };
                                let is_sel = self.bot_draft.pet_id.as_deref() == preset.pet;
                                v_flex()
                                    .id(("bot-preset-chip", ix))
                                    .flex_shrink_0()
                                    .justify_center()
                                    .w(px(75.))
                                    .h(px(80.))
                                    .rounded(crate::theme::radius::control())
                                    .border_1()
                                    .when(is_sel, |d| d.border_color(p_accent).bg(p_accent.opacity(0.14)))
                                    .when(!is_sel, |d| d.bg(pal.pill_bg).border_color(pal.hairline)
                                        .when(preset.pet.is_some(), |d| d.border_color(p_accent.opacity(0.65))
                                            .hover(move |s| s.border_color(p_accent))))
                                    .items_center()
                                    .gap_1p5()
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.bot_draft.apply_preset(preset);
                                        this.bot_name_input.update(cx, |i, cx| i.set_value(preset.name, window, cx));
                                        this.bot_tagline_input.update(cx, |i, cx| i.set_value(preset.role_tagline, window, cx));
                                        this.bot_persona_input.update(cx, |i, cx| i.set_value(preset.persona_prompt, window, cx));
                                        this.bot_notice = None;
                                        cx.notify();
                                    }))
                                    .child(div().size(px(44.)).flex().items_center().justify_center()
                                        .text_size(px(22.)).text_color(p_accent)
                                        .child(desktop_pet::avatar(preset.pet, preset.avatar_emoji.to_owned(),
                                            "idle", self.theme_monochrome_accent, 44.)))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(cx.theme().foreground)
                                            .child(preset.name),
                                    )
                            })),
                    ),
            )
            // Tagline
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(muted)
                            .child(crate::i18n::tr(lang, "Role / Tagline", "Rol o descripción corta")),
                    )
                    .child(Input::new(&self.bot_tagline_input).small()),
            )
            // Character / Persona textarea
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(muted)
                            .child(crate::i18n::tr(
                                lang,
                                "Character, personality & instructions",
                                "Personaje, personalidad e instrucciones",
                            )),
                    )
                    .child(Textarea::new(&self.bot_persona_input)),
            )
            // Memory status note
            .child(
                h_flex()
                    .px_2p5()
                    .py_1p5()
                    .rounded(crate::theme::radius::control())
                    .bg(pal.pill_bg)
                    .border_1()
                    .border_color(pal.hairline)
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(format!(
                                "{}: {} · {}",
                                crate::i18n::tr(lang, "Persistent memory", "Memoria persistente"),
                                self.bot_draft.memory_notes.len(),
                                crate::i18n::tr(
                                    lang,
                                    "preserved when clearing chat",
                                    "se conserva al vaciar el chat",
                                ),
                            )),
                    ),
            )
            // Footer actions
            .child(
                h_flex()
                    .pt_1()
                    .items_center()
                    .justify_end()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Button::new("bot-open-chat-btn")
                                    .small()
                                    .primary()
                                    .icon(LucideIconName::MessageSquare)
                                    .label(format!(
                                        "{} {}",
                                        crate::i18n::tr(lang, "Chat with", "Hablar con"),
                                        preview_name
                                    ))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if this.save_assistant_bot_form(cx) {
                                            this.open_bot_chat(this.bot_draft.profile_id, window, cx);
                                        }
                                    })),
                            ),
                    ),
            )
    }
}
