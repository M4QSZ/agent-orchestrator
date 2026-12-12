//! Only the form scrolls. The title and save actions stay in the standard modal.
use super::desktop_pet as pet_art;
use super::*;

impl AgentCockpitApp {
    pub(crate) fn render_assistant_bot_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let inputs = self;
        let draft = &inputs.bot_draft;
        let selected = draft.pet_id().filter(|id| pet_art::has_art(id));
        let english = self.ui_language.code() == "en";
        let label = |es: &'static str, en: &'static str| if english { en } else { es };
        let pal = crate::theme::current_palette();
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let accent = if pal.monochrome {
            muted
        } else {
            gpui::rgb_to_hsla(rgb(draft.accent_rgb_u32()))
        };
        let name = inputs.bot_name_input.read(cx).value().trim().to_owned();
        let tagline = inputs.bot_tagline_input.read(cx).value().trim().to_owned();
        let touch = cfg!(any(target_os = "ios", target_os = "android"));
        let title = |text: &'static str| {
            div()
                .text_xs()
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(muted)
                .child(text)
        };
        let preview = h_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .p_2()
            .items_center()
            .rounded(crate::theme::radius::surface())
            .rounded_smoothing_ios()
            .border_1()
            .border_color(accent.opacity(0.45))
            .bg(pal.pill_bg)
            .child(
                div()
                    .size(px(72.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(if let Some(id) = selected {
                        pet_art::tracking(id, pal.monochrome, 72.)
                    } else {
                        pet_art::icon(None, draft.accent_rgb_u32(), 38.)
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .child(if name.is_empty() {
                                label("Asistente", "Assistant").to_owned()
                            } else {
                                name
                            }),
                    )
                    .when(!tagline.is_empty(), |column| {
                        column.child(div().text_xs().truncate().text_color(muted).child(tagline))
                    })
                    .child(
                        h_flex()
                            .w_full()
                            .gap_1p5()
                            .flex_wrap()
                            .justify_start()
                            .child(
                                Button::new("bot-toggle-enabled")
                                    .small()
                                    .outline()
                                    .when(touch, |b| b.h(px(44.)))
                                    .toggled(draft.enabled)
                                    .label(if draft.enabled {
                                        label("Activo", "Active")
                                    } else {
                                        label("En pausa", "Paused")
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let draft = &mut this.bot_draft;
                                        draft.enabled = !draft.enabled;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("bot-icon-only")
                                    .small()
                                    .outline()
                                    .when(touch, |b| b.h(px(44.)))
                                    .toggled(selected.is_none())
                                    .when(selected.is_none(), |b| b.bg(accent.opacity(0.15)))
                                    .child(pet_art::icon(None, draft.accent_rgb_u32(), 16.))
                                    .label(label("Solo icono", "Icon only"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.bot_draft.use_icon();
                                        cx.notify();
                                    })),
                            ),
                    ),
            );
        let fields = h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap_3()
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(170.))
                    .gap_1()
                    .child(title(label("Nombre del asistente", "Assistant name")))
                    .child(Input::new(&inputs.bot_name_input).small()),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(190.))
                    .gap_1()
                    .child(title(label(
                        "Rol o descripción corta",
                        "Role or short description",
                    )))
                    .child(Input::new(&inputs.bot_tagline_input).small()),
            );
        let choices = pet_art::picker(
            selected,
            draft.accent_rgb_u32(),
            english,
            |this: &mut Self, pet, color, _| {
                let draft = &mut this.bot_draft;
                if let Some(pet) = pet {
                    draft.pet_id = Some(pet.id());
                }
                draft.accent_hex = format!("#{color:06x}");
            },
            cx,
        );
        let characters = BOT_PET_PRESETS
            .iter()
            .enumerate()
            .filter_map(|(ix, preset)| {
                let id = preset.pet.filter(|id| pet_art::has_art(id))?;
                let chosen = selected == Some(id);
                let color = u32::from_str_radix(preset.accent_hex.trim_start_matches('#'), 16)
                    .unwrap_or(0x6366f1);
                let tint = if pal.monochrome {
                    muted
                } else {
                    gpui::rgb_to_hsla(rgb(color))
                };
                // A single live preview follows the pointer. Grid thumbnails stay still.
                let portrait = pet_art::avatar(Some(id), "✦".into(), "paused", pal.monochrome, 44.);
                let tile = v_flex()
                    .id(("bot-preset-chip", ix))
                    .role(gpui::Role::Button)
                    .aria_label(preset.name)
                    .aria_toggled(if chosen {
                        gpui::Toggled::True
                    } else {
                        gpui::Toggled::False
                    })
                    .tab_stop(true)
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .w(px(if touch { 80. } else { 94. }))
                    .h(px(76.))
                    .rounded(crate::theme::radius::control())
                    .border_1()
                    .border_color(pal.hairline)
                    .bg(pal.pill_bg)
                    .when(chosen, |tile| {
                        tile.border_color(accent).bg(accent.opacity(0.14))
                    })
                    .when(!chosen, |tile| {
                        tile.hover(move |s| s.border_color(tint).bg(tint.opacity(0.08)))
                    })
                    .focus_visible(move |s| s.border_color(fg))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.bot_draft.apply_preset(preset);
                        this.bot_name_input
                            .update(cx, |i, cx| i.set_value(preset.name, window, cx));
                        this.bot_tagline_input
                            .update(cx, |i, cx| i.set_value(preset.role_tagline, window, cx));
                        this.bot_persona_input
                            .update(cx, |i, cx| i.set_value(preset.persona_prompt, window, cx));
                        this.bot_notice = None;
                        cx.notify();
                    }))
                    .child(div().size(px(44.)).child(portrait).map(|body| {
                        if chosen {
                            crate::theme::motion::selection(body, ("character-lift", ix))
                                .into_any_element()
                        } else {
                            body.into_any_element()
                        }
                    }))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(fg)
                            .child(preset.name),
                    );
                Some(tile)
            });
        let form = v_flex()
            .w_full()
            .min_w_0()
            .gap_3()
            .child(preview)
            .child(fields)
            .child(choices)
            .child(
                v_flex()
                    .w_full()
                    .gap_1p5()
                    .child(title(label("Elige un personaje", "Choose a character")))
                    .child(
                        h_flex()
                            .w_full()
                            .flex_wrap()
                            .justify_start()
                            .gap_2()
                            .children(characters),
                    ),
            )
            .child(
                v_flex()
                    .w_full()
                    .gap_1()
                    .child(title(label(
                        "Personaje, personalidad e instrucciones",
                        "Character, personality & instructions",
                    )))
                    .child(Textarea::new(&inputs.bot_persona_input)),
            )
            .child(div().text_xs().text_color(muted).child(format!(
                "{} ({}) · {}",
                label("Memoria persistente", "Persistent memory"),
                draft.memory_notes.len(),
                label(
                    "Se conserva al vaciar el chat",
                    "Preserved when clearing chat"
                )
            )));
        let actions = h_flex()
            .w_full()
            .justify_start()
            .items_center()
            .gap_2()
            .flex_wrap()
            .child(
                Button::new("bot-save-btn")
                    .small()
                    .primary()
                    .when(touch, |b| b.h(px(44.)))
                    .label(label("Guardar", "Save"))
                    .on_click(cx.listener(|this, _, _window, cx| {
                        if this.save_assistant_bot_form(cx) {
                            this.active_modal = None;
                        }
                    })),
            )
            .child(
                Button::new("bot-open-chat-btn")
                    .small()
                    .outline()
                    .when(touch, |b| b.h(px(44.)))
                    .icon(LucideIconName::MessageSquare)
                    .label(label("Guardar y abrir el chat", "Save and open chat"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.save_assistant_bot_form(cx) {
                            this.open_bot_chat(this.bot_draft.profile_id, window, cx);
                        }
                    })),
            );
        v_flex()
            .flex_1()
            .w_full()
            .h_full()
            .min_h_0()
            .min_w_0()
            .child(
                div()
                    .id("bot-modal-scroll")
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_y_scroll()
                    .overflow_x_hidden()
                    .px_5()
                    .py_4()
                    .child(form),
            )
            .child(
                v_flex()
                    .w_full()
                    .flex_shrink_0()
                    .gap_1p5()
                    .border_t_1()
                    .border_color(pal.hairline)
                    .px_5()
                    .py_3()
                    .when_some(self.bot_notice.clone(), |col, note| {
                        col.child(div().text_xs().text_color(pal.err).child(note))
                    })
                    .child(actions),
            )
    }
}
