//! Compositor rápido del Project Hub (paridad visual con el compositor principal).

use super::*;

impl AgentCockpitApp {
    pub(super) fn render_hub_composer(
        &self,
        left_col_w: f32,
        hp: HubPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let pal = crate::theme::current_palette();
        let current_model = self.current_model();
        let dot = kind_accent(current_model.kind, is_dark);
        let floating_pal = floating_palette(is_dark);
        let recording = self.voice_recorder.is_some();
        let preparing_attachments = self.pending_attachments != 0;
        let hub_prompt_has_draft = !self
            .project_hub_prompt_input
            .read(cx)
            .value()
            .trim()
            .is_empty()
            || !self.attachments.is_empty()
            || !self.code_quotes.is_empty();
        // Size composer responsiveness against the actual left column width so Spanish labels
        // (`Editar` + `Habilidades` + Pin) stay aligned on a single row without an orphan icon.
        let hub_compact = left_col_w < 580.0;
        let hub_tight = left_col_w
            < if lang == crate::i18n::UiLanguage::Es {
                540.0
            } else {
                490.0
            };
        let hub_composer_bg = pal.glass_composer_bg();
        let hub_composer_border: gpui::Hsla = if recording {
            cx.theme().danger
        } else {
            gpui::rgb_to_hsla(pal.glass_composer_border())
        };

        v_flex()
            .id("hub-composer-drop-zone")
            .relative()
            .px(ui_px(if hub_compact { 12. } else { 18. }))
            .pt(ui_px(if hub_compact { 9. } else { 12. }))
            .pb(ui_px(if hub_compact { 8. } else { 10. }))
            .gap(ui_px(if hub_compact { 7. } else { 10. }))
            .rounded(crate::theme::radius::panel())
            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .bg(hub_composer_bg)
            .border_1()
            .border_color(hub_composer_border)
            .drag_over::<ExternalPaths>(|style, _, _, cx| style.border_color(cx.theme().primary))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.drop_external_paths(paths, cx);
            }))
            .when(!self.attachments.is_empty(), |col| {
                let chip_bg = floating_pal.pill_bg;
                col.child(
                    h_flex()
                        .flex_wrap()
                        .gap_1p5()
                        .children(self.attachments.iter().enumerate().map(|(ix, att)| {
                            h_flex()
                                .items_center()
                                .gap_1()
                                .px_2()
                                .py(ui_px(3.))
                                .rounded_full()
                                .bg(chip_bg)
                                .text_size(ui_px(11.))
                                .text_color(hp.fg)
                                .child(
                                    Icon::new(LucideIconName::Paperclip)
                                        .size(ui_px(11.))
                                        .text_color(hp.muted),
                                )
                                .child(att.name.clone())
                                .child(
                                    div()
                                        .id(("hub-rm-att", ix))
                                        .cursor_pointer()
                                        .text_color(hp.muted)
                                        .hover(move |s| s.text_color(hp.fg))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if ix < this.attachments.len() {
                                                this.attachments.remove(ix);
                                                this.schedule_draft_write(false, cx);
                                                cx.notify();
                                            }
                                        }))
                                        .child("×"),
                                )
                        })),
                )
            })
            .child(
                div()
                    .relative()
                    .w_full()
                    .min_w_0()
                    .child(Input::new(&self.project_hub_prompt_input).appearance(false))
                    .when_some(
                        (!self.project_hub_prompt_input.read(cx).value().trim().is_empty())
                            .then(|| self.inline_ghost_suggestion.clone())
                            .flatten(),
                        |box_div, ghost| {
                            let input_entity = self.project_hub_prompt_input.clone();
                            box_div.child(composer_ghost::render_inline_ghost_overlay(
                                ghost,
                                is_dark,
                                hp.muted,
                                move |window, cx| {
                                    composer_ghost::input_ghost_geometry(&input_entity, window, cx)
                                },
                            ))
                        },
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .when(!hub_compact, |r| r.flex_wrap())
                    .pt_1()
                    .items_center()
                    .justify_between()
                    .gap_x(if hub_compact { ui_px(4.) } else { ui_px(8.) })
                    .gap_y_1p5()
                    .child({
                        let disp = self.space_display();
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .when(!hub_tight, |r| r.flex_wrap())
                            .items_center()
                            .gap(if hub_compact { ui_px(2.) } else { ui_px(6.) })
                            .child(
                                h_flex()
                                    .min_w_0()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(ui_px(2.))
                                    .child(self.render_chat_actions(cx))
                                    .child(if disp.advanced_model_picker {
                                        self.render_model_popover(
                                            &current_model,
                                            dot,
                                            hub_compact,
                                            hub_tight,
                                            cx,
                                        )
                                    } else {
                                        self.render_simple_model_popover(
                                            &current_model,
                                            dot,
                                            hub_compact,
                                            hub_tight,
                                            cx,
                                        )
                                        .into_any_element()
                                    }),
                            )
                            .when(disp.permissions_and_skills, |row| {
                                row.child(self.render_permissions_popover(hub_tight, cx))
                            })
                            .into_any_element()
                    })
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .ml_auto()
                            .items_center()
                            .gap_1p5()
                            .child({
                                let hover_bg = floating_pal.row_hover;
                                let voice_tip: String = if self.voice_busy {
                                    crate::i18n::tr(lang, "Finishing dictation", "Finalizando dictado").into()
                                } else if recording {
                                    crate::i18n::tr(
                                        lang,
                                        "Stop recording\nClick to finish live dictation",
                                        "Detener grabación\nClic para terminar el dictado en vivo",
                                    )
                                    .into()
                                } else {
                                    crate::i18n::tr(
                                        lang,
                                        "Live voice dictation\nClick to record and see your words appear live",
                                        "Dictado por voz en vivo\nClic para grabar y ver lo que dices en tiempo real",
                                    )
                                    .into()
                                };
                                if recording || self.voice_busy {
                                    Button::new("hub-comp-voice-btn")
                                        .xsmall()
                                        .rounded_full()
                                        .when(recording, |b| b.danger())
                                        .when(!recording, |b| b.ghost())
                                        .icon(if recording {
                                            LucideIconName::MicOff
                                        } else {
                                            LucideIconName::Mic
                                        })
                                        .label(if self.voice_busy {
                                            "…"
                                        } else {
                                            crate::i18n::tr(lang, "Stop", "Parar")
                                        })
                                        .disabled(self.voice_busy)
                                        .tooltip(voice_tip)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.toggle_voice_recording(window, cx);
                                        }))
                                        .into_any_element()
                                } else {
                                    div()
                                        .id("hub-comp-voice-btn")
                                        .flex_shrink_0()
                                        .size(ui_px(26.))
                                        .rounded_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .text_color(hp.muted)
                                        .hover(move |s| s.bg(hover_bg).text_color(hp.fg))
                                        .tooltip(move |w, cx| {
                                            make_wrapped_tooltip(voice_tip.clone(), w, cx)
                                        })
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.toggle_voice_recording(window, cx);
                                        }))
                                        .child(Icon::new(LucideIconName::Mic).size(ui_px(14.)))
                                        .into_any_element()
                                }
                            })
                            .when(!(recording || self.voice_busy), |row| {
                                row.child({
                                    if hub_prompt_has_draft {
                                        let primary_bg = cx.theme().button_primary;
                                        let primary_hover = cx.theme().button_primary_hover;
                                        let primary_fg = cx.theme().button_primary_foreground;
                                        let send_tip: String = crate::i18n::tr(
                                            lang,
                                            "Start chat in this project (Enter)",
                                            "Iniciar chat en este proyecto (Enter)",
                                        )
                                        .into();
                                        div()
                                            .id("hub-send-prompt")
                                            .flex_shrink_0()
                                            .size(ui_px(26.))
                                            .rounded_full()
                                            .bg(primary_bg)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .when(preparing_attachments, |d| d.opacity(0.45))
                                            .when(!preparing_attachments, |d| {
                                                d.cursor_pointer()
                                                    .hover(move |s| s.bg(primary_hover))
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        this.submit_project_hub_prompt(window, cx);
                                                    }))
                                            })
                                            .tooltip(move |w, cx| {
                                                make_wrapped_tooltip(send_tip.clone(), w, cx)
                                            })
                                            .child(
                                                Icon::new(LucideIconName::ArrowUp)
                                                    .size(ui_px(14.))
                                                    .text_color(primary_fg),
                                            )
                                            .into_any_element()
                                    } else {
                                        self.render_unified_voice_action_button(cx)
                                            .into_any_element()
                                    }
                                })
                            }),
                    ),
            )
    }
}
