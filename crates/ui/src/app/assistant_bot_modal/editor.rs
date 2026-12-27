// cockpit-size: La previsualización del asistente comparte estado de animación y los controles de edición del mismo formulario.
//! Only the form scrolls. The title and save actions stay in the standard modal.
//! Offers vector-only companion customization, 3 independent toggleable presets,
//! and a full Memory viewer/editor/delete/clear tab.
use super::desktop_pet as pet_art;
use super::desktop_pet::presets::{PetPreset, current_presets};
use super::*;
use crate::readability::ui_px;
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
        let preset_state = current_presets(cx);
        let name = inputs.bot_name_input.read(cx).value().trim().to_owned();
        let tagline = inputs.bot_tagline_input.read(cx).value().trim().to_owned();
        let touch = cfg!(any(target_os = "ios", target_os = "android"));
        let control_height = ui_px(if touch { 44. } else { 30. });
        let action_height = ui_px(if touch { 44. } else { 34. });

        let (active_tab, editing_index, add_input, edit_input) =
            if cx.has_global::<BotModalUiState>() {
                let ui = cx.global::<BotModalUiState>();
                (
                    ui.tab,
                    ui.editing_index,
                    ui.add_input.clone(),
                    ui.edit_input.clone(),
                )
            } else {
                (BotModalTab::Customize, None, None, None)
            };

        let title = |text: &'static str| {
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(muted)
                .child(text)
        };

        let preview = h_flex()
            .w_full()
            .min_w_0()
            .gap_3()
            .p_3()
            .items_center()
            .rounded(crate::theme::radius::surface())
            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .border_1()
            .border_color(accent.opacity(0.45))
            .bg(pal.pill_bg)
            .child(
                div()
                    .size(ui_px(76.))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(accent.opacity(if pal.is_dark { 0.14 } else { 0.10 }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(if let Some(id) = selected {
                        pet_art::tracking_with_pose(
                            id,
                            preset_state.visual_pose(),
                            pal.monochrome,
                            72.,
                        )
                    } else {
                        pet_art::icon(None, draft.accent_rgb_u32(), 38.)
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1p5()
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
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

        // Clean segmented pill tabs: Customize vs Memory (with live count badge).
        let mem_count = draft.memory_notes.len();
        let tab_bar = h_flex()
            .w_full()
            .p_1()
            .gap_1()
            .rounded_full()
            .map(|group| settings_section(group, pal.pill_bg, pal.hairline))
            .child(
                Button::new("bot-tab-customize")
                    .small()
                    .ghost()
                    .flex_1()
                    .h(ui_px(30.))
                    .rounded_full()
                    .when(active_tab == BotModalTab::Customize, |b| {
                        b.bg(accent.opacity(if pal.is_dark { 0.24 } else { 0.16 }))
                            .border_1()
                            .border_color(accent.opacity(0.45))
                    })
                    .child(
                        h_flex()
                            .items_center()
                            .justify_center()
                            .gap_1p5()
                            .child(
                                Icon::new(LucideIconName::Sparkles)
                                    .size(ui_px(13.))
                                    .text_color(if active_tab == BotModalTab::Customize {
                                        fg
                                    } else {
                                        muted
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(if active_tab == BotModalTab::Customize {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .text_color(if active_tab == BotModalTab::Customize {
                                        fg
                                    } else {
                                        muted
                                    })
                                    .child(label("Personalizar", "Customize")),
                            ),
                    )
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.default_global::<BotModalUiState>().tab = BotModalTab::Customize;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("bot-tab-memory")
                    .small()
                    .ghost()
                    .flex_1()
                    .h(ui_px(30.))
                    .rounded_full()
                    .when(active_tab == BotModalTab::Memory, |b| {
                        b.bg(accent.opacity(if pal.is_dark { 0.24 } else { 0.16 }))
                            .border_1()
                            .border_color(accent.opacity(0.45))
                    })
                    .child(
                        h_flex()
                            .items_center()
                            .justify_center()
                            .gap_1p5()
                            .child(
                                Icon::empty()
                                    .data(desktop_pet::controls_memory_svg())
                                    .size(ui_px(13.))
                                    .text_color(if active_tab == BotModalTab::Memory {
                                        fg
                                    } else {
                                        muted
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(if active_tab == BotModalTab::Memory {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .text_color(if active_tab == BotModalTab::Memory {
                                        fg
                                    } else {
                                        muted
                                    })
                                    .child(format!("{} ({mem_count})", label("Memoria", "Memory"))),
                            ),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.ensure_bot_memory_inputs(window, cx);
                        cx.default_global::<BotModalUiState>().tab = BotModalTab::Memory;
                        cx.notify();
                    })),
            );

        // 3 Independent Toggleable Presets section (not linked to any specific pet).
        let presets_section = v_flex()
            .w_full()
            .min_w_0()
            .gap_1p5()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(title(label("Modos rápidos", "Quick Presets")))
                    .child(
                        div()
                            .text_size(ui_px(10.5))
                            .text_color(muted)
                            .child(label(
                                "Independientes · funcionan con cualquier mascota",
                                "Independent · works with any pet",
                            )),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .gap_2()
                    .children(PetPreset::ALL.into_iter().enumerate().map(|(ix, preset)| {
                        let on = preset_state.is_active(preset);
                        let lbl = preset.label(english);
                        Button::new(("bot-modal-preset", ix))
                            .small()
                            .ghost()
                            .h(ui_px(32.))
                            .px_3()
                            .rounded_full()
                            .border_1()
                            .when(on, |b| {
                                b.border_color(accent.opacity(0.65))
                                    .bg(accent.opacity(if pal.is_dark { 0.24 } else { 0.16 }))
                            })
                            .when(!on, |b| b.border_color(pal.hairline).bg(pal.pill_bg))
                            .toggled(on)
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Icon::new(preset.icon())
                                            .size(ui_px(13.))
                                            .flex_shrink_0()
                                            .text_color(if on { fg } else { muted }),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(if on {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::MEDIUM
                                            })
                                            .text_color(if on { fg } else { muted })
                                            .child(lbl),
                                    ),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_pet_preset(preset, None, cx);
                            }))
                    })),
            );

        let body_el = if active_tab == BotModalTab::Customize {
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
                        .child(
                            Input::new(&inputs.bot_name_input)
                                .small()
                                .aria_label(label("Nombre del asistente", "Assistant name")),
                        ),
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
                        .child(
                            Input::new(&inputs.bot_tagline_input)
                                .small()
                                .aria_label(label(
                                    "Rol o descripción corta",
                                    "Role or short description",
                                )),
                        ),
                );
            let choices = pet_art::picker(
                selected,
                draft.accent_rgb_u32(),
                english,
                |this: &mut Self, pet_id, color, _| {
                    let draft = &mut this.bot_draft;
                    if let Some(pet_id) = pet_id {
                        draft.pet_id = Some(pet_id);
                    }
                    draft.accent_hex = format!("#{color:06x}");
                },
                cx,
            );
            let customize_body = v_flex()
                .w_full()
                .min_w_0()
                .gap_3()
                .child(fields)
                .child(presets_section)
                .when(draft.profile_id != 0, |col| col.child(self.bot_links(cx)))
                .when(draft.profile_id == 0, |col| {
                    col.child(div().text_xs().text_color(muted).child(label(
                        "Asistente principal en toda la app",
                        "Default assistant across the app",
                    )))
                })
                .child(
                    v_flex()
                        .w_full()
                        .min_w_0()
                        .gap_2()
                        .child(title(label(
                            "Personalizar mascota",
                            "Customize companion",
                        )))
                        .child(choices),
                )
                .child(
                    v_flex()
                        .w_full()
                        .gap_1()
                        .child(title(label(
                            "Personaje, personalidad e instrucciones",
                            "Character, personality & instructions",
                        )))
                        .child(Textarea::new(&inputs.bot_persona_input).aria_label(label(
                            "Personalidad e instrucciones",
                            "Personality and instructions",
                        ))),
                );
            crate::theme::motion::tab_switch(customize_body, "bot-tab-body-customize")
                .into_any_element()
        } else {
            // Memory tab: View, Add, Edit, Delete individual memories, or Clear All!
            let profile_id = draft.profile_id;
            let notes = draft.memory_notes.clone();
            let has_notes = !notes.is_empty();

            let memory_header = h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(fg)
                                .child(format!(
                                    "{} · {}",
                                    label("Memoria persistente", "Persistent memory"),
                                    if english {
                                        format!(
                                            "{} {}",
                                            mem_count,
                                            if mem_count == 1 { "item" } else { "items" }
                                        )
                                    } else {
                                        format!(
                                            "{} {}",
                                            mem_count,
                                            if mem_count == 1 { "recuerdo" } else { "recuerdos" }
                                        )
                                    }
                                )),
                        )
                        .child(
                            div()
                                .text_size(ui_px(11.))
                                .text_color(muted)
                                .child(label(
                                    "Se guarda entre limpiezas del chat. Puedes editar o borrar cualquier dato.",
                                    "Saved across chat clears. Edit or remove any memory at any time.",
                                )),
                        ),
                )
                .child(
                    Button::new("bot-memory-clear-all")
                        .xsmall()
                        .ghost()
                        .h(ui_px(28.))
                        .px_2p5()
                        .rounded_full()
                        .disabled(!has_notes)
                        .border_1()
                        .border_color(if has_notes {
                            pal.err.opacity(0.45)
                        } else {
                            pal.hairline
                        })
                        .bg(if has_notes {
                            pal.err.opacity(0.10)
                        } else {
                            pal.pill_bg
                        })
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Icon::empty()
                                        .data(todo_trash_modals::TRASH_ICON_SVG)
                                        .size(ui_px(12.))
                                        .when(has_notes, |i| i.text_color(pal.err))
                                        .when(!has_notes, |i| i.text_color(muted)),
                                )
                                .child(
                                    div()
                                        .text_size(ui_px(11.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .when(has_notes, |d| d.text_color(pal.err))
                                        .when(!has_notes, |d| d.text_color(muted))
                                        .child(label("Borrar todo", "Clear all")),
                                ),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Err(err) = this.clear_bot_memory(profile_id, cx) {
                                this.bot_notice = Some(err);
                                cx.notify();
                            }
                        })),
                );

            let add_row = add_input.map(|input_entity| {
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                Input::new(&input_entity)
                                    .small()
                                    .aria_label(label("Nuevo recuerdo", "New memory")),
                            ),
                    )
                    .child(
                        Button::new("bot-memory-add-btn")
                            .small()
                            .primary()
                            .rounded_full()
                            .h(ui_px(30.))
                            .px_3()
                            .icon(LucideIconName::Plus)
                            .label(label("Añadir", "Add"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.submit_new_bot_memory(window, cx);
                            })),
                    )
            });

            let list = if notes.is_empty() {
                v_flex()
                    .w_full()
                    .py_6()
                    .px_4()
                    .items_center()
                    .justify_center()
                    .gap_1p5()
                    .rounded(crate::theme::radius::surface())
                    .map(|group| settings_section(group, pal.pill_bg, pal.hairline))
                    .child(
                        Icon::empty()
                            .data(desktop_pet::controls_memory_svg())
                            .size(ui_px(24.))
                            .text_color(muted.opacity(0.7)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(fg)
                            .child(label(
                                "Sin recuerdos guardados todavía",
                                "No saved memories yet",
                            )),
                    )
                    .child(
                        div()
                            .text_size(ui_px(11.))
                            .text_center()
                            .text_color(muted)
                            .child(label(
                                "Añade preferencias, proyectos o datos importantes que quieras que tu mascota recuerde siempre.",
                                "Add preferences, ongoing work, or facts you want your companion to always remember.",
                            )),
                    )
                    .into_any_element()
            } else {
                v_flex()
                    .w_full()
                    .gap_1p5()
                    .children(notes.into_iter().enumerate().map(|(idx, note)| {
                        let is_editing = editing_index == Some(idx);
                        if is_editing
                            && let Some(ref edit_entity) = edit_input
                        {
                            h_flex()
                                .id(("bot-memory-row-edit", idx))
                                .w_full()
                                .items_center()
                                .gap_1p5()
                                .p_2()
                                .rounded(crate::theme::radius::control())
                                .border_1()
                                .border_color(accent.opacity(0.55))
                                .bg(pal.pill_bg)
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(Input::new(edit_entity).small()),
                                )
                                .child(
                                    Button::new(("bot-memory-save", idx))
                                        .xsmall()
                                        .primary()
                                        .rounded_full()
                                        .size(ui_px(26.))
                                        .px_0()
                                        .icon(LucideIconName::Check)
                                        .tooltip(label("Guardar", "Save"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.commit_edit_bot_memory(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new(("bot-memory-cancel", idx))
                                        .xsmall()
                                        .ghost()
                                        .rounded_full()
                                        .size(ui_px(26.))
                                        .px_0()
                                        .icon(LucideIconName::Close)
                                        .tooltip(label("Cancelar", "Cancel"))
                                        .on_click(cx.listener(|_, _, _, cx| {
                                            cx.default_global::<BotModalUiState>().editing_index =
                                                None;
                                            cx.notify();
                                        })),
                                )
                                .into_any_element()
                        } else {
                            h_flex()
                                .id(("bot-memory-row", idx))
                                .w_full()
                                .items_start()
                                .gap_2()
                                .px_3()
                                .py_2()
                                .rounded(crate::theme::radius::control())
                                .border_1()
                                .border_color(pal.hairline)
                                .bg(pal.pill_bg)
                                .child(
                                    div()
                                        .mt(ui_px(6.))
                                        .size(ui_px(5.))
                                        .flex_shrink_0()
                                        .rounded_full()
                                        .bg(accent),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_xs()
                                        .line_height(ui_px(17.))
                                        .text_color(fg)
                                        .whitespace_normal()
                                        .child(note),
                                )
                                .child(
                                    h_flex()
                                        .flex_shrink_0()
                                        .items_center()
                                        .gap_0p5()
                                        .child(
                                            Button::new(("bot-memory-edit", idx))
                                                .xsmall()
                                                .ghost()
                                                .rounded_full()
                                                .size(ui_px(26.))
                                                .px_0()
                                                .icon(LucideIconName::Pencil)
                                                .tooltip(label("Editar recuerdo", "Edit memory"))
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        this.begin_edit_bot_memory(idx, window, cx);
                                                    },
                                                )),
                                        )
                                        .child(
                                            Button::new(("bot-memory-del", idx))
                                                .xsmall()
                                                .ghost()
                                                .rounded_full()
                                                .size(ui_px(26.))
                                                .px_0()
                                                .tooltip(label("Eliminar recuerdo", "Delete memory"))
                                                .child(
                                                    Icon::empty()
                                                        .data(todo_trash_modals::TRASH_ICON_SVG)
                                                        .size(ui_px(13.))
                                                        .text_color(pal.err),
                                                )
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if let Err(err) =
                                                        this.delete_bot_memory(profile_id, idx, cx)
                                                    {
                                                        this.bot_notice = Some(err);
                                                        cx.notify();
                                                    }
                                                })),
                                        ),
                                )
                                .into_any_element()
                        }
                    }))
                    .into_any_element()
            };

            let memory_body = v_flex()
                .w_full()
                .min_w_0()
                .gap_3()
                .child(memory_header)
                .when_some(add_row, |col, row| col.child(row))
                .child(list);
            crate::theme::motion::tab_switch(memory_body, "bot-tab-body-memory")
                .into_any_element()
        };

        let form = v_flex()
            .w_full()
            .min_w_0()
            .gap_3()
            .child(preview)
            .child(tab_bar)
            .child(body_el);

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
                        if this.save_assistant_bot_form(cx) {
                            this.active_modal = None;
                        }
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
                        .child(
                            Icon::empty()
                                .data(todo_trash_modals::TRASH_ICON_SVG)
                                .size(ui_px(15.))
                                .text_color(pal.err),
                        )
                        .accessibility_label(remove)
                        .tooltip(remove)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.confirm_remove_bot(id, window, cx);
                        })),
                )
            });

        let _ = Role::Button;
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
                    .px_5()
                    .py_3()
                    .when_some(self.bot_notice.clone(), |col, note| {
                        col.child(div().text_xs().text_color(pal.err).child(note))
                    })
                    .child(actions),
            )
    }
}
