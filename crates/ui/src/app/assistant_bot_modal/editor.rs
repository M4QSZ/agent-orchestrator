use super::*;

impl AgentCockpitApp {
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
                    .when(self.bot_draft.pet_id.is_some(), |el| el.py_0().pr_0())
                    .rounded(crate::theme::radius::surface()).rounded_smoothing_ios()
                    .bg(pal.pill_bg)
                    .border_1()
                    .border_color(bot_accent.opacity(0.45))
                    .items_center()
                    .justify_between()
                    .gap_3()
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
                            .when(!preview_tagline.is_empty(), |el| el.child(
                                div()
                                    .truncate()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(preview_tagline),
                            )),
                    )
                    .child(
                        Button::new("bot-toggle-enabled")
                            .xsmall()
                            .outline()
                            .label(if enabled {
                                crate::i18n::tr(lang, "Active", "Activo")
                            } else {
                                crate::i18n::tr(lang, "Paused", "En pausa")
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.bot_draft.enabled = !this.bot_draft.enabled;
                                cx.notify();
                            })),
                    )
                    .child(
                        if let Some(id) = self.bot_draft.pet_id.as_deref().filter(|id| desktop_pet::has_art(id)) {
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
                            .justify_end()
                            .children(BOT_PET_PRESETS.iter().filter(|p| p.pet.is_some_and(desktop_pet::has_art)).enumerate().map(|(ix, preset)| {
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
                                        .hover(move |s| s.border_color(p_accent)))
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
                                        .child(desktop_pet::avatar(preset.pet, "✦".into(),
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
