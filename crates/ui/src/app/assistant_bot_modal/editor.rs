//! Only the form scrolls. The title and save actions stay in the standard modal.
use crate::readability::ui_px;
use super::desktop_pet as pet_art;
use super::*;
use gpui::{FontWeight, Role};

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
        let control_height = ui_px(if touch { 44. } else { 30. });
        let action_height = ui_px(if touch { 44. } else { 34. });
        let expanded = inputs.pixel_pets_open;
        let pixel_label = label("Mascotas pixel", "Pixel pets");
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
                    .size(ui_px(72.))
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
                                draft.display_name().to_owned()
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
                            .gap_2()
                            .flex_wrap()
                            .justify_start()
                            .child(
                                Button::new("bot-toggle-enabled")
                                    .small()
                                    .outline()
                                    .rounded_full()
                                    .h(control_height)
                                    .px_3()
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
                                    .rounded_full()
                                    .h(control_height)
                                    .px_3()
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
                    .min_w(ui_px(170.))
                    .gap_1()
                    .child(title(label("Nombre del asistente", "Assistant name")))
                    .child(Input::new(&inputs.bot_name_input).small()
                        .aria_label(label("Nombre del asistente", "Assistant name"))),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w(ui_px(190.))
                    .gap_1()
                    .child(title(label(
                        "Rol o descripción corta",
                        "Role or short description",
                    )))
                    .child(Input::new(&inputs.bot_tagline_input).small()
                        .aria_label(label("Rol o descripción corta", "Role or short description"))),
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
        let anchor = gpui::ScrollAnchor::for_handle(inputs.bot_form_scroll.clone());
        let pixel_toggle = h_flex()
            .id("bot-pixel-pets")
            .anchor_scroll(Some(anchor.clone()))
            .role(Role::Button)
            .aria_label(pixel_label)
            .aria_expanded(expanded)
            .focusable().tab_stop(true)
            .w_full()
            .h(action_height)
            .flex_shrink_0()
            .items_center()
            .gap_2()
            .pl_3()
            .pr_1p5()
            .rounded_full()
            .border_1()
            .border_color(pal.hairline)
            .bg(pal.pill_bg)
            .hover(move |s| s.bg(pal.row_hover))
            .focus_visible(move |s| s.border_color(fg))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                if !expanded {
                    this.bot_form_scroll.scroll_to_bottom();
                    anchor.scroll_to(window, cx);
                }
                this.pixel_pets_open = !this.pixel_pets_open;
                cx.notify();
            }))
            .child(div().flex_1().min_w_0().truncate().text_xs()
                .font_weight(FontWeight::MEDIUM).child(pixel_label))
            .when_some(BOT_PET_PRESETS.iter().find(|p| p.pet == selected && selected.is_some()), |row, pet| {
                row.child(div().text_xs().text_color(muted).child(pet.name))
            })
            .child(div().size(ui_px(22.)).flex_shrink_0().flex().items_center().justify_center()
                .child(Icon::new(if expanded {
                    LucideIconName::ChevronUp
                } else {
                    LucideIconName::ChevronDown
                }).size(ui_px(14.))));
        // Lazy iteration keeps the atlas and the tab order out of a closed section.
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
                let portrait =
                    pet_art::avatar(Some(id), "✦".into(), "paused", pal.monochrome, 44.);
                let tile = v_flex()
                    .id(("bot-preset-chip", ix))
                    .role(gpui::Role::Button)
                    .aria_label(preset.name)
                    .aria_toggled(if chosen {
                        gpui::Toggled::True
                    } else {
                        gpui::Toggled::False
                    })
                    .focusable().tab_stop(true)
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .w(ui_px(if touch { 76. } else { 82. }))
                    .h(ui_px(72.))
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
                        // Only suggest template copy in untouched fields on a new
                        // profile. Picking a pet must not erase a typed name.
                        let form = this;
                        let bot = &mut form.bot_draft;
                        if !form.creating_bot {
                            bot.use_pixel_pet(preset);
                            cx.notify();
                            return;
                        }
                        let suggest_name = form.bot_name_input.read(cx).value().as_ref() == bot.name.as_str();
                        let suggest_role = form.bot_tagline_input.read(cx).value().as_ref() == bot.role_tagline.as_str();
                        let suggest_persona = form.bot_persona_input.read(cx).value().as_ref() == bot.persona_prompt.as_str();
                        bot.apply_preset(preset);
                        if suggest_name {
                            form.bot_name_input.update(cx, |i, cx| i.set_value(&bot.name, window, cx));
                        }
                        if suggest_role {
                            form.bot_tagline_input.update(cx, |i, cx| i.set_value(&bot.role_tagline, window, cx));
                        }
                        if suggest_persona {
                            form.bot_persona_input.update(cx, |i, cx| i.set_value(&bot.persona_prompt, window, cx));
                        }
                        cx.notify();
                    }))
                    .child(div().size(ui_px(44.)).child(portrait).map(|body| {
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
            .when(draft.profile_id != 0, |col| col.child(self.bot_links(cx)))
            .when(draft.profile_id == 0, |col| col.child(div().text_xs().text_color(muted)
                .child(label("Asistente principal en toda la app", "Default assistant across the app"))))
            .child(
                v_flex().w_full().min_w_0().gap_2()
                    .child(title(label("Personalizar Pit", "Customize Pit")))
                    .child(choices),
            )
            .child(
                v_flex()
                    .w_full()
                    .gap_2()
                    .child(pixel_toggle)
                    .when(expanded, |column| {
                        column.child(h_flex()
                            .w_full()
                            .flex_wrap()
                            .justify_start()
                            .gap_2()
                            .children(characters))
                    }),
            )
            .child(
                v_flex()
                    .w_full()
                    .gap_1()
                    .child(title(label(
                        "Personaje, personalidad e instrucciones",
                        "Character, personality & instructions",
                    )))
                    .child(Textarea::new(&inputs.bot_persona_input)
                        .aria_label(label("Personalidad e instrucciones", "Personality and instructions"))),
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
            .gap_2p5()
            .flex_wrap()
            .child(
                Button::new("bot-save-btn")
                    .small()
                    .primary()
                    .rounded_full()
                    .h(action_height)
                    .px_4()
                    .label(label("Guardar", "Save"))
                    .on_click(cx.listener(|this, _, _window, cx| {
                        if this.save_assistant_bot_form(cx) { this.active_modal = None; }
                    })),
            )
            .child(
                Button::new("bot-open-chat-btn")
                    .small()
                    .outline()
                    .rounded_full()
                    .h(action_height)
                    .px_3()
                    .icon(LucideIconName::MessageSquare)
                    .label(label("Guardar y abrir el chat", "Save and open chat"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.save_assistant_bot_form(cx) {
                            this.open_bot_chat(this.bot_draft.profile_id, window, cx);
                        }
                    })),
            )
            .when(!inputs.creating_bot && draft.profile_id != 0, |row| {
                let id = draft.profile_id;
                let remove = label("Eliminar asistente", "Remove assistant");
                row.child(div().flex_1()).child(
                    Button::new("bot-remove-btn")
                        .small()
                        .ghost()
                        .rounded_full()
                        .size(action_height)
                        .px_0()
                        .child(Icon::empty().data(todo_trash_modals::TRASH_ICON_SVG).size(ui_px(15.)).text_color(pal.err))
                        .accessibility_label(remove)
                        .tooltip(remove)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.confirm_remove_bot(id, window, cx);
                        })),
                )
            });
        v_flex()
            .flex_1()
            .w_full()
            .h_full()
            .min_h_0()
            .min_w_0()
            .child(
                div()
                    .id("bot-modal-scroll")
                    .track_scroll(&inputs.bot_form_scroll)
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
                    .when_some(
                        self.bot_notice.clone(),
                        |col, note| col.child(div().text_xs().text_color(pal.err).child(note)),
                    )
                    .child(actions),
            )
    }
}
