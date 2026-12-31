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
                        "Conversational voice chat with Cockpit (reads replies & sends prompts). Desktop actions live separately in Dive In Mode.",
                        "Voz conversacional con tu chat (lee respuestas y envía prompts). El control de pantalla vive aparte en Modo Dive In.",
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
            // --- Voice & Audio section (pure Live Voice, decoupled from Dive In) ---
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
                    .child(self.render_voice_engine_row(fg, muted, cx))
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
                    )),
            )
            // --- Clean shortcut to separate Dive In settings ---
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded(crate::theme::radius::surface())
                    .map(|group| settings_section(group, tile_bg, pal.hairline))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(muted)
                            .child(crate::i18n::tr(
                                lang,
                                "Dive In (automatic TinyASR $0 local, floating mascot HUD & desktop cursor) lives separately.",
                                "Modo Dive In (TinyASR $0 local automático, mascota flotante y cursor) funciona aparte.",
                            )),
                    )
                    .child(
                        settings_soft_button(
                            "lv-open-dive-in-modal",
                            crate::i18n::tr(lang, "Open Dive In", "Abrir Dive In"),
                            is_dark,
                            fg,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_computer_control_modal(window, cx);
                        })),
                    ),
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
