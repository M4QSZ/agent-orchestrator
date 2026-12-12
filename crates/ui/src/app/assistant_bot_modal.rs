//! Modal y acciones del Asistente Personal editable dentro de Cockpit (estilo DOT de ChatGPT):
//! permite editar nombre, icono/emoji, color de acento, rol, personaje e iniciar chats dedicados.

use orchestrator_runtime::assistant_bot::{
    BOT_ACCENT_CHOICES, BOT_EMOJI_CHOICES, BOT_PERSONA_PRESETS, BOT_PET_PRESETS, save_personal_bot,
};

use super::*;

impl AgentCockpitApp {
    /// Sincroniza los inputs del formulario del asistente personal con la configuración actual.
    pub(in crate::app) fn sync_assistant_bot_inputs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cfg = self.assistant_bot.clone();
        self.bot_draft = cfg.clone();
        self.bot_name_input.update(cx, |i, cx| i.set_value(&cfg.name, window, cx));
        self.bot_emoji_input.update(cx, |i, cx| i.set_value(&cfg.avatar_emoji, window, cx));
        self.bot_tagline_input.update(cx, |i, cx| i.set_value(&cfg.role_tagline, window, cx));
        self.bot_persona_input.update(cx, |i, cx| i.set_value(&cfg.persona_prompt, window, cx));
        self.bot_notice = None;
    }

    /// Abre el editor de asistente personal cargando los valores actuales en los campos
    /// como modal independiente (sin la barra lateral de ajustes).
    pub(in crate::app) fn open_assistant_bot_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sync_assistant_bot_inputs(window, cx);
        self.modal_standalone = true;
        self.active_modal = Some(ActiveModal::AssistantBot);
        cx.notify();
    }

    /// Guarda los campos del formulario del bot en disco y actualiza el título del hilo dedicado si existe.
    pub(in crate::app) fn save_assistant_bot_form(&mut self, cx: &mut Context<Self>) {
        self.assistant_bot.pet_id = self.bot_draft.pet_id.clone();
        self.assistant_bot.accent_hex = self.bot_draft.accent_hex.clone();
        self.assistant_bot.enabled = self.bot_draft.enabled;
        let name = self.bot_name_input.read(cx).value().trim().to_string();
        let emoji = self.bot_emoji_input.read(cx).value().trim().to_string();
        let tagline = self.bot_tagline_input.read(cx).value().trim().to_string();
        let persona = self.bot_persona_input.read(cx).value().trim().to_string();

        self.assistant_bot.name = if name.is_empty() { "Dot".into() } else { name.chars().take(40).collect() };
        self.assistant_bot.avatar_emoji = if emoji.is_empty() { "●".into() } else { emoji.chars().take(4).collect() };
        self.assistant_bot.role_tagline = tagline.chars().take(90).collect();
        self.assistant_bot.persona_prompt = persona;

        // Si el bot tiene un hilo dedicado abierto, fuerza re-inyección limpia del nuevo personaje en el siguiente turno.
        if let Some(ref tid_s) = self.assistant_bot.bot_thread_id
            && let Some(tid) = AgentId::from_uuid_str(tid_s)
            && let Some(th) = self.threads.iter_mut().find(|t| t.id == tid)
        {
            th.cli_sessions = [None, None, None, None];
            th.compact_pending = !th.turns.is_empty();
            th.title = format!("{} · Asistente", self.assistant_bot.display_name());
            self.sync_saved_pet(tid, cx);
        }

        match save_personal_bot(&self.assistant_bot) {
            Ok(()) => {
                self.bot_notice = Some(format!(
                    "{} guardado correctamente.",
                    self.assistant_bot.display_name()
                ));
            }
            Err(e) => {
                self.bot_notice = Some(format!("Error guardando asistente: {e}"));
            }
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

    /// Garantiza que exista un único hilo dedicado al asistente personal (reutiliza el existente
    /// o crea uno solo si aún no existe, y consolida duplicados si quedara alguno antiguo).
    pub(in crate::app) fn ensure_single_personal_bot_thread(&mut self) -> ThreadId {
        let mut target_id = self
            .assistant_bot
            .bot_thread_id
            .as_deref()
            .and_then(AgentId::from_uuid_str)
            .filter(|tid| self.threads.iter().any(|t| t.id == *tid));

        if target_id.is_none() {
            target_id = self
                .threads
                .iter()
                .find(|t| t.is_assistant_bot)
                .map(|t| t.id);
        }

        let id = if let Some(existing_id) = target_id {
            if let Some(th) = self.threads.iter_mut().find(|t| t.id == existing_id) {
                th.is_assistant_bot = true;
                th.pinned = false;
                if th.turns.is_empty() {
                    th.title = format!("{} · Asistente", self.assistant_bot.display_name());
                }
            }
            // Mantener estrictamente un solo chat del asistente personal.
            self.threads
                .retain(|t| t.id == existing_id || !t.is_assistant_bot);
            existing_id
        } else {
            let new_id = ThreadId::new();
            let model = self.current_model();
            let dir = general_chat_dir();
            let title = format!("{} · Asistente", self.assistant_bot.display_name());
            let mut thread =
                ChatThread::blank(new_id, title, dir, model.kind, model.label.clone());
            thread.is_assistant_bot = true;
            thread.pinned = false;
            thread.permission_profile = PermissionProfile::AcceptEdits;
            thread.model_selection = Some(SavedModelSelection {
                kind: model.kind,
                id: model.id.clone(),
                label: model.label.clone(),
                automatic: self.auto_mode,
                coordinator: self.coordinator_mode,
                effort: self.effort_choice.map(str::to_owned),
            });
            self.threads.push(thread);
            new_id
        };

        if self.assistant_bot.bot_thread_id.as_deref() != Some(&id.to_string()) {
            self.assistant_bot.bot_thread_id = Some(id.to_string());
            let _ = save_personal_bot(&self.assistant_bot);
        }
        id
    }

    /// Abre el único hilo persistente del asistente personal.
    pub(in crate::app) fn open_or_create_personal_bot_chat(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = self.ensure_single_personal_bot_thread();
        self.active_modal = None;
        self.switch_to_thread(id, window, cx);
        self.save_workspace_snapshot();
        cx.notify();
    }

    /// Vacía los mensajes visibles del único chat del asistente personal SIN borrar su memoria persistente.
    pub(in crate::app) fn clear_personal_bot_chat(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = self.ensure_single_personal_bot_thread();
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
            self.assistant_bot.archive_turns_to_memory(&pairs);
            let _ = save_personal_bot(&self.assistant_bot);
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
            th.title = format!("{} · Asistente", self.assistant_bot.display_name());
        }

        let mem_count = self.assistant_bot.memory_notes.len();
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
                self.assistant_bot.display_name().to_string()
            } else {
                v
            }
        };
        let preview_emoji = {
            let v = self.bot_emoji_input.read(cx).value().trim().to_string();
            if v.is_empty() {
                self.assistant_bot.display_emoji().to_string()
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
                            .child(
                                if let Some(id) = self.bot_draft.pet_id.as_deref() {
                                    div().flex_shrink_0().rounded_lg().overflow_hidden()
                                        .child(desktop_pet::portrait(id, self.theme_monochrome_accent, 108.))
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
                                    .child(desktop_pet::avatar(self.bot_draft.pet_id.as_deref(), preview_emoji, "idle", self.theme_monochrome_accent, 40.))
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
                                this.assistant_bot.enabled = this.bot_draft.enabled;
                                if let Some(tid) = this.assistant_bot.bot_thread_id.as_deref().and_then(AgentId::from_uuid_str) {
                                    this.sync_saved_pet(tid, cx);
                                }
                                let _ = save_personal_bot(&this.assistant_bot);
                                cx.notify();
                            })),
                    ),
            )
            // Quick presets (Dot, Nova, Atlas, Luna)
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
                            .children(BOT_PERSONA_PRESETS.iter().chain(BOT_PET_PRESETS).enumerate().map(|(ix, preset)| {
                                let p_accent = gpui::rgb_to_hsla(rgb(
                                    u32::from_str_radix(preset.accent_hex.trim_start_matches('#'), 16)
                                        .unwrap_or(0x6366f1),
                                ));
                                let p_accent = if self.theme_monochrome_accent { muted } else { p_accent };
                                let is_sel = self.bot_draft.pet_id.as_deref() == preset.pet
                                    && (preset.pet.is_some() || self.bot_draft.name.eq_ignore_ascii_case(preset.name));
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
                                        this.bot_emoji_input.update(cx, |i, cx| i.set_value(preset.avatar_emoji, window, cx));
                                        this.bot_tagline_input.update(cx, |i, cx| i.set_value(preset.role_tagline, window, cx));
                                        this.bot_persona_input.update(cx, |i, cx| i.set_value(preset.persona_prompt, window, cx));
                                        this.bot_notice = Some(format!("Plantilla {} aplicada · pulsa Guardar.", preset.name));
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
            .when(self.bot_draft.pet_id.is_some(), |col| {
                col.child(Button::new("bot-desktop").small().outline()
                    .icon(LucideIconName::Monitor)
                    .label(crate::i18n::tr(lang, "Open on desktop for this chat", "Abrir en el escritorio para este chat"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.active_thread.is_none() {
                            this.save_assistant_bot_form(cx);
                            this.open_or_create_personal_bot_chat(window, cx);
                        }
                        this.launch_pet(window, cx);
                    })))
            })
            // Name + Emoji + Tagline inputs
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
                    .child(
                        v_flex()
                            .w(px(110.))
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(muted)
                                    .child(crate::i18n::tr(lang, "Icon / Emoji", "Icono / Emoji")),
                            )
                            .child(Input::new(&self.bot_emoji_input).small()),
                    ),
            )
            // Emoji & Accent color quick pickers
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .children(BOT_EMOJI_CHOICES.iter().enumerate().map(|(ix, em)| {
                                let em_s = (*em).to_string();
                                div()
                                    .id(("bot-emoji-opt", ix))
                                    .size(px(26.))
                                    .rounded(crate::theme::radius::compact())
                                    .bg(pal.pill_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .text_xs()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.bot_draft.pet_id = None;
                                        this.bot_draft.avatar_emoji = em_s.clone();
                                        this.bot_emoji_input.update(cx, |i, cx| i.set_value(&em_s, window, cx));
                                        cx.notify();
                                    }))
                                    .child(desktop_pet::avatar(None, em.to_string(), "idle", false, 24.))
                            })),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .children(BOT_ACCENT_CHOICES.iter().enumerate().map(|(ix, (label, hex))| {
                                let rgb_val = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0x6366f1);
                                let swatch = gpui::rgb_to_hsla(rgb(rgb_val));
                                let active = self.bot_draft.accent_hex.eq_ignore_ascii_case(hex);
                                let hex_s = (*hex).to_string();
                                let tip = (*label).to_string();
                                div()
                                    .id(("bot-color-opt", ix))
                                    .size(px(20.))
                                    .rounded_full()
                                    .bg(swatch)
                                    .border_2()
                                    .border_color(if active {
                                        cx.theme().foreground
                                    } else {
                                        gpui::transparent_black()
                                    })
                                    .cursor_pointer()
                                    .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.bot_draft.accent_hex = hex_s.clone();
                                        cx.notify();
                                    }))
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
                                self.assistant_bot.memory_notes.len(),
                                crate::i18n::tr(
                                    lang,
                                    "preserved when clearing chat",
                                    "se conserva al vaciar el chat",
                                ),
                            )),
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
            // Footer actions
            .child(
                h_flex()
                    .pt_1()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        Button::new("bot-clear-chat-btn")
                            .small()
                            .outline()
                            .icon(LucideIconName::RefreshCw)
                            .label(crate::i18n::tr(
                                lang,
                                "Clear chat (keep memory)",
                                "Vaciar chat (conservar memoria)",
                            ))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.save_assistant_bot_form(cx);
                                this.clear_personal_bot_chat(window, cx);
                            })),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Button::new("bot-save-btn")
                                    .small()
                                    .outline()
                                    .icon(LucideIconName::Check)
                                    .label(crate::i18n::tr(lang, "Save", "Guardar"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_assistant_bot_form(cx);
                                    })),
                            )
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
                                        this.save_assistant_bot_form(cx);
                                        this.open_or_create_personal_bot_chat(window, cx);
                                    })),
                            ),
                    ),
            )
    }
}
