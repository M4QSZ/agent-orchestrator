//! Modal y acciones del Asistente Personal editable dentro de Cockpit (estilo DOT de ChatGPT):
//! permite editar nombre, icono/emoji, color de acento, rol, personaje e iniciar chats dedicados.

use orchestrator_runtime::assistant_bot::{
    BOT_ACCENT_CHOICES, BOT_EMOJI_CHOICES, BOT_PERSONA_PRESETS, save_personal_bot,
};

use super::*;

impl AgentCockpitApp {
    /// Abre el editor de asistente personal cargando los valores actuales en los campos.
    pub(in crate::app) fn open_assistant_bot_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cfg = self.assistant_bot.clone();
        self.bot_name_input.update(cx, |i, cx| i.set_value(&cfg.name, window, cx));
        self.bot_emoji_input.update(cx, |i, cx| i.set_value(&cfg.avatar_emoji, window, cx));
        self.bot_tagline_input.update(cx, |i, cx| i.set_value(&cfg.role_tagline, window, cx));
        self.bot_persona_input.update(cx, |i, cx| i.set_value(&cfg.persona_prompt, window, cx));
        self.bot_notice = None;
        self.active_modal = Some(ActiveModal::AssistantBot);
        cx.notify();
    }

    /// Guarda los campos del formulario del bot en disco y actualiza el título del hilo dedicado si existe.
    pub(in crate::app) fn save_assistant_bot_form(&mut self, cx: &mut Context<Self>) {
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
            if th.turns.is_empty() {
                th.title = format!("{} · Asistente", self.assistant_bot.display_name());
            }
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

    /// Abre el hilo persistente del asistente personal o crea uno nuevo si aún no existe.
    pub(in crate::app) fn open_or_create_personal_bot_chat(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(ref tid_s) = self.assistant_bot.bot_thread_id
            && let Some(tid) = AgentId::from_uuid_str(tid_s)
            && self.threads.iter().any(|t| t.id == tid)
        {
            self.active_modal = None;
            self.switch_to_thread(tid, window, cx);
            return;
        }
        self.create_fresh_personal_bot_chat(window, cx);
    }

    /// Crea un chat nuevo dedicado al asistente personal con su identidad y personaje activos.
    pub(in crate::app) fn create_fresh_personal_bot_chat(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = ThreadId::new();
        let model = self.current_model();
        let dir = general_chat_dir();
        let title = format!("{} · Asistente", self.assistant_bot.display_name());
        let mut thread = ChatThread::blank(id, title, dir.clone(), model.kind, model.label.clone());
        thread.is_assistant_bot = true;
        thread.permission_profile = PermissionProfile::AcceptEdits;
        thread.model_selection = Some(SavedModelSelection {
            kind: model.kind,
            id: model.id.clone(),
            label: model.label.clone(),
            automatic: self.auto_mode,
            coordinator: self.coordinator_mode,
            effort: self.effort_choice.map(str::to_owned),
        });
        self.threads.insert(0, thread);
        self.active_thread = Some(id);
        self.working_dir = dir;
        self.assistant_bot.bot_thread_id = Some(id.to_string());
        let _ = save_personal_bot(&self.assistant_bot);
        self.active_modal = None;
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
        let bot_accent = gpui::rgb_to_hsla(rgb(self.assistant_bot.accent_rgb_u32()));
        let enabled = self.assistant_bot.enabled;

        v_flex()
            .gap_3()
            // Live preview card
            .child(
                h_flex()
                    .p_3()
                    .rounded(px(12.))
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
                                    .child(preview_emoji),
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
                                this.assistant_bot.enabled = !this.assistant_bot.enabled;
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
                                "Starter characters (1-click, fully editable)",
                                "Personajes base (1 clic, 100% editables)",
                            )),
                    )
                    .child(
                        h_flex()
                            .gap_1p5()
                            .flex_wrap()
                            .children(BOT_PERSONA_PRESETS.iter().enumerate().map(|(ix, preset)| {
                                let p_accent = gpui::rgb_to_hsla(rgb(
                                    u32::from_str_radix(preset.accent_hex.trim_start_matches('#'), 16)
                                        .unwrap_or(0x6366f1),
                                ));
                                let is_sel = self.assistant_bot.name.eq_ignore_ascii_case(preset.name);
                                h_flex()
                                    .id(("bot-preset-chip", ix))
                                    .px_2p5()
                                    .py_1()
                                    .rounded(px(8.))
                                    .border_1()
                                    .when(is_sel, |d| d.border_color(p_accent).bg(p_accent.opacity(0.14)))
                                    .when(!is_sel, |d| d.border_color(pal.hairline).bg(pal.pill_bg))
                                    .items_center()
                                    .gap_1p5()
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.assistant_bot.apply_preset(preset);
                                        this.bot_name_input.update(cx, |i, cx| i.set_value(preset.name, window, cx));
                                        this.bot_emoji_input.update(cx, |i, cx| i.set_value(preset.avatar_emoji, window, cx));
                                        this.bot_tagline_input.update(cx, |i, cx| i.set_value(preset.role_tagline, window, cx));
                                        this.bot_persona_input.update(cx, |i, cx| i.set_value(preset.persona_prompt, window, cx));
                                        this.bot_notice = Some(format!("Plantilla {} aplicada · pulsa Guardar.", preset.name));
                                        cx.notify();
                                    }))
                                    .child(div().text_xs().text_color(p_accent).child(preset.avatar_emoji))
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
                                    .child(crate::i18n::tr(lang, "Bot name", "Nombre del bot")),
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
                                    .rounded(px(6.))
                                    .bg(pal.pill_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .text_xs()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.assistant_bot.avatar_emoji = em_s.clone();
                                        this.bot_emoji_input.update(cx, |i, cx| i.set_value(&em_s, window, cx));
                                        cx.notify();
                                    }))
                                    .child(*em)
                            })),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .children(BOT_ACCENT_CHOICES.iter().enumerate().map(|(ix, (label, hex))| {
                                let rgb_val = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0x6366f1);
                                let swatch = gpui::rgb_to_hsla(rgb(rgb_val));
                                let active = self.assistant_bot.accent_hex.eq_ignore_ascii_case(hex);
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
                                        this.assistant_bot.accent_hex = hex_s.clone();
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
                        Button::new("bot-new-chat-btn")
                            .small()
                            .outline()
                            .icon(LucideIconName::Plus)
                            .label(crate::i18n::tr(lang, "New chat with bot", "Nuevo chat con el bot"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.save_assistant_bot_form(cx);
                                this.create_fresh_personal_bot_chat(window, cx);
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
