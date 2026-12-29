//! Modal minimalista de configuración y primera vez para Voz en Vivo (Gemini Live · BYOK).

use crate::readability::ui_px;
use super::*;
use orchestrator_runtime::live_voice::{
    self, LIVE_VOICE_VOICES, LiveVoiceCommand, LiveVoiceMode,
};

impl AgentCockpitApp {
    pub(in crate::app) fn render_live_voice_settings_body(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let lang = self.ui_language;
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let tile_bg = modal_tile_bg(is_dark);

        let cur_voice = self.live_voice.config.voice_name.clone();
        let echo_on = self.live_voice.config.speaker_echo_guard;
        let voice_pc_on = self.live_voice.config.voice_computer_control;
        let voice_reflex_on = self.live_voice.config.voice_fast_reflexes;
        let vision_on = self.live_voice.config.screen_vision_enabled;
        let guide_on = self.live_voice.config.guide_only;
        let is_ptt = self.live_voice.config.mode == LiveVoiceMode::PushToTalk;

        v_flex()
            .w_full()
            .gap_3p5()
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .whitespace_normal()
                    .child(crate::i18n::tr(
                        lang,
                        "Choose Gemini Live, OpenAI Realtime, or 100% Local Offline ($0). Audio streams only while live.",
                        "Elige Gemini Live, OpenAI Realtime o 100% Local Offline ($0). El audio solo se envía en vivo.",
                    )),
            )
            // --- Backend credentials / local engine card ---
            .child(self.render_live_voice_credentials_card(
                tile_bg,
                pal.hairline,
                fg,
                muted,
                is_dark,
                cx,
            ))
            // --- Voice & Mode section ---
            .child(
                v_flex()
                    .p_3()
                    .gap_2()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|group| settings_section(group, tile_bg, pal.hairline))
                    .child(modal_section_label(
                        crate::i18n::tr(lang, "VOICE & AUDIO", "VOZ Y AUDIO"),
                        muted,
                    ))
                    .child(
                        h_flex().w_full().flex_wrap().child(
                            settings_segmented_shell(is_dark)
                                .flex_wrap()
                                .children(LIVE_VOICE_VOICES.iter().enumerate().map(|(ix, &voice)| {
                                    let sel = cur_voice == voice;
                                    settings_segment(("lv-voice-pick", ix), sel, voice, is_dark, fg, muted)
                                        .child(voice)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.live_voice.config.voice_name = voice.to_string();
                                            let _ = live_voice::save_config(&this.live_voice.config);
                                            cx.notify();
                                        }))
                                })),
                        ),
                    )
                    .child(settings_row(
                        crate::i18n::tr(lang, "Listening mode", "Modo de escucha"),
                        None,
                        settings_segmented_shell(is_dark)
                            .child(
                                settings_segment(
                                    "lv-cfg-mode-cont",
                                    !is_ptt,
                                    crate::i18n::tr(lang, "Continuous", "Continuo"),
                                    is_dark,
                                    fg,
                                    muted,
                                )
                                .child(crate::i18n::tr(lang, "Continuous", "Continuo"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if this.live_voice.config.mode == LiveVoiceMode::PushToTalk {
                                        this.toggle_live_voice_mode(cx);
                                    }
                                })),
                            )
                            .child(
                                settings_segment(
                                    "lv-cfg-mode-ptt",
                                    is_ptt,
                                    "Push-to-Talk",
                                    is_dark,
                                    fg,
                                    muted,
                                )
                                .child("Push-to-Talk")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if this.live_voice.config.mode != LiveVoiceMode::PushToTalk {
                                        this.toggle_live_voice_mode(cx);
                                    }
                                })),
                            )
                            .into_any_element(),
                        fg,
                        muted,
                    ))
                    .child(settings_row(
                        crate::i18n::tr(lang, "Speaker echo guard", "Anti-eco de altavoz"),
                        None,
                        settings_switch(
                            "lv-cfg-echo",
                            echo_on,
                            crate::i18n::tr(lang, "Speaker echo guard", "Anti-eco de altavoz"),
                            is_dark,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let next = !this.live_voice.config.speaker_echo_guard;
                            this.live_voice.config.speaker_echo_guard = next;
                            let _ = live_voice::save_config(&this.live_voice.config);
                            if let Some(ref h) = this.live_voice.handle {
                                h.send(LiveVoiceCommand::SetEchoGuard(next));
                            }
                            cx.notify();
                        }))
                        .into_any_element(),
                        fg,
                        muted,
                    ))
                    .child(settings_row(
                        crate::i18n::tr(lang, "Dive In Voice Control", "Control por voz Dive In"),
                        Some(
                            crate::i18n::tr(
                                lang,
                                "Click, type, open apps, and steer Browser directly by voice.",
                                "Clicar, escribir, abrir apps y controlar el navegador por voz.",
                            )
                            .into(),
                        ),
                        settings_switch(
                            "lv-cfg-pc-ctrl",
                            voice_pc_on,
                            crate::i18n::tr(lang, "Dive In Voice Control", "Control por voz Dive In"),
                            is_dark,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let next = !this.live_voice.config.voice_computer_control;
                            this.live_voice.config.voice_computer_control = next;
                            let _ = live_voice::save_config(&this.live_voice.config);
                            if let Some(ref h) = this.live_voice.handle {
                                h.send(LiveVoiceCommand::SetComputerControl(
                                    next && this.pc_control && this.live_voice.dive_in_active,
                                ));
                            }
                            cx.notify();
                        }))
                        .into_any_element(),
                        fg,
                        muted,
                    ))
                    .child(settings_row(
                        crate::i18n::tr(lang, "Instant reflexes (<10ms)", "Reflejos rápidos (<10ms)"),
                        Some(
                            crate::i18n::tr(
                                lang,
                                "Emergency stop ('stop'/'para') and fast local commands.",
                                "Freno de emergencia ('para'/'stop') y comandos rápidos locales.",
                            )
                            .into(),
                        ),
                        settings_switch(
                            "lv-cfg-reflex",
                            voice_reflex_on,
                            crate::i18n::tr(lang, "Instant reflexes", "Reflejos rápidos"),
                            is_dark,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let next = !this.live_voice.config.voice_fast_reflexes;
                            this.live_voice.config.voice_fast_reflexes = next;
                            let _ = live_voice::save_config(&this.live_voice.config);
                            if let Some(ref h) = this.live_voice.handle {
                                h.send(LiveVoiceCommand::SetFastReflexes(next));
                            }
                            cx.notify();
                        }))
                        .into_any_element(),
                        fg,
                        muted,
                    ))
                    .child(settings_row(
                        crate::i18n::tr(lang, "Screen Vision", "Visión de pantalla"),
                        Some(
                            crate::i18n::tr(
                                lang,
                                "Diff-gated desktop frames (0 when idle) with password masking.",
                                "Frames solo cuando cambia (0 en reposo) con máscara de contraseñas.",
                            )
                            .into(),
                        ),
                        settings_switch(
                            "lv-cfg-vision",
                            vision_on,
                            crate::i18n::tr(lang, "Screen Vision", "Visión de pantalla"),
                            is_dark,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let next = !this.live_voice.config.screen_vision_enabled;
                            this.live_voice.config.screen_vision_enabled = next;
                            let _ = live_voice::save_config(&this.live_voice.config);
                            if let Some(ref h) = this.live_voice.handle {
                                h.send(LiveVoiceCommand::SetScreenVision(next));
                            }
                            cx.notify();
                        }))
                        .into_any_element(),
                        fg,
                        muted,
                    ))
                    .child(settings_row(
                        crate::i18n::tr(lang, "Guide Mode", "Modo Guía"),
                        Some(
                            crate::i18n::tr(
                                lang,
                                "Read-only co-pilot: highlights targets without clicking.",
                                "Copiloto solo lectura: señala dónde clicar sin tocar nada.",
                            )
                            .into(),
                        ),
                        settings_switch(
                            "lv-cfg-guide",
                            guide_on,
                            crate::i18n::tr(lang, "Guide Mode", "Modo Guía"),
                            is_dark,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let next = !this.live_voice.config.guide_only;
                            this.live_voice.config.guide_only = next;
                            let _ = live_voice::save_config(&this.live_voice.config);
                            orchestrator_runtime::pc_overlay::set_guide_only(next);
                            if let Some(ref h) = this.live_voice.handle {
                                h.send(LiveVoiceCommand::SetGuideOnly(next));
                            }
                            cx.notify();
                        }))
                        .into_any_element(),
                        fg,
                        muted,
                    ))
                    .child(self.render_dive_in_extra_rows(fg, muted, is_dark, cx)),
            )
            .when_some(self.live_voice.error.clone(), |col, err| {
                col.child(
                    div()
                        .text_size(ui_px(11.))
                        .text_color(gpui::rgb_to_hsla(theme_pal.err))
                        .whitespace_normal()
                        .child(err),
                )
            })
            .when_some(self.live_voice.notice.clone(), |col, note| {
                col.child(
                    div()
                        .text_size(ui_px(11.))
                        .text_color(gpui::Hsla { alpha: 0.78, ..fg })
                        .whitespace_normal()
                        .child(note),
                )
            })
            // --- Clean footer CTA ---
            .child(
                h_flex()
                    .w_full()
                    .justify_end()
                    .items_center()
                    .gap_2()
                    .child(
                        settings_soft_button(
                            "lv-save-only",
                            crate::i18n::tr(lang, "Save", "Guardar"),
                            is_dark,
                            fg,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.apply_live_voice_settings_inputs(window, cx);
                            match live_voice::save_config(&this.live_voice.config) {
                                Ok(()) => {
                                    this.live_voice.error = None;
                                    this.live_voice.notice = Some(
                                        crate::i18n::tr(this.ui_language, "Settings saved.", "Ajustes guardados.").into(),
                                    );
                                }
                                Err(e) => this.live_voice.error = Some(e),
                            }
                            cx.notify();
                        })),
                    )
                    .child(
                        Button::new("lv-save-and-connect")
                            .small()
                            .primary()
                            .label(if self.live_voice.handle.is_some() {
                                crate::i18n::tr(lang, "Reconnect", "Reconectar")
                            } else {
                                crate::i18n::tr(lang, "Connect voice", "Conectar voz")
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.apply_live_voice_settings_inputs(window, cx);
                                if let Err(e) = live_voice::save_config(&this.live_voice.config) {
                                    this.live_voice.error = Some(e);
                                    cx.notify();
                                    return;
                                }
                                this.start_live_voice(cx);
                            })),
                    ),
            )
    }
}
