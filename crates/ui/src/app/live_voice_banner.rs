//! Panel acoplado de Voz en Vivo sobre el compositor (header con temporizador, controles circulares y transcripción expandible).

use crate::readability::ui_px;
use super::*;
use super::live_voice_ui::{SPEAKER_OFF_SVG, SPEAKER_ON_SVG};
use orchestrator_runtime::live_voice::{LiveVoiceMode, LiveVoiceState};

// Keep the clock and transcript outside the live region. Only meaningful
// changes to the voice session should be spoken automatically.
fn voice_status(lang: crate::i18n::UiLanguage, state: LiveVoiceState, mic: bool) -> &'static str {
    use crate::i18n::tr;
    match state {
        LiveVoiceState::Connecting => tr(lang, "Connecting Live Voice", "Conectando Voz en Vivo"),
        LiveVoiceState::Listening if !mic => tr(lang, "Microphone muted", "Micrófono silenciado"),
        LiveVoiceState::Listening => tr(lang, "Listening", "Escuchando"),
        LiveVoiceState::Speaking => tr(lang, "Speaking", "Hablando"),
        LiveVoiceState::ExecutingTool => tr(lang, "Sending instructions", "Enviando instrucciones"),
        LiveVoiceState::Disconnected => tr(lang, "Live Voice ended", "Voz en Vivo finalizada"),
        LiveVoiceState::Error => tr(lang, "Live Voice error", "Error de Voz en Vivo"),
    }
}

pub(super) fn status_region(
    lang: crate::i18n::UiLanguage,
    state: LiveVoiceState,
    mic: bool,
    session_ended: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id("voice-session-status")
        .absolute()
        .top_0()
        .left_0()
        .size(px(1.))
        .role(gpui::Role::Status)
        .when(state != LiveVoiceState::Disconnected || session_ended, |region| {
            region.aria_label(voice_status(lang, state, mic))
        })
        .aria_live(gpui::accesskit::Live::Polite)
        .aria_live_atomic(true)
}

#[cfg(test)]
#[test]
fn voice_status_is_polite_and_bilingual() {
    use crate::i18n::UiLanguage::{En, Es};
    use gpui::{Element, accesskit};
    for (lang, state, mic, text) in [
        (Es, LiveVoiceState::Listening, false, "Micrófono silenciado"),
        (En, LiveVoiceState::Listening, true, "Listening"),
        (Es, LiveVoiceState::Speaking, false, "Hablando"),
        (En, LiveVoiceState::Error, false, "Live Voice error"),
    ] {
        let status = status_region(lang, state, mic, false);
        let mut node = accesskit::Node::new(status.a11y_role().unwrap());
        status.write_a11y_info(&mut node);
        assert_eq!(node.role(), gpui::Role::Status);
        assert_eq!(node.label(), Some(text));
        assert_eq!(node.live(), Some(accesskit::Live::Polite));
        assert!(node.is_live_atomic());
        assert!(!node.supports_action(accesskit::Action::Focus));
    }
}

#[cfg(test)]
#[test]
fn voice_status_announces_session_end_but_not_initial_disconnect() {
    use crate::i18n::UiLanguage::{En, Es};
    use gpui::{Element, accesskit};
    for (lang, expected) in [(Es, "Voz en Vivo finalizada"), (En, "Live Voice ended")] {
        let active = status_region(lang, LiveVoiceState::Listening, true, false);
        for (ended, label) in [(false, None), (true, Some(expected))] {
            let status = status_region(lang, LiveVoiceState::Disconnected, false, ended);
            assert_eq!(Element::id(&status), Element::id(&active));
            let mut node = accesskit::Node::new(status.a11y_role().unwrap());
            status.write_a11y_info(&mut node);
            assert_eq!(node.label(), label);
            assert_eq!(node.live(), Some(accesskit::Live::Polite));
            assert!(node.is_live_atomic());
            assert!(!node.supports_action(accesskit::Action::Focus));
        }
    }
}

impl AgentCockpitApp {
    /// Panel acoplado sobre el compositor mientras Voz en Vivo está activa o reportando aviso/error.
    pub(in crate::app) fn render_live_voice_dock_strip(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let lang = self.ui_language;
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let st = self.live_voice.state;
        let active = self.live_voice.handle.is_some();
        let ptt = self.live_voice.config.mode == LiveVoiceMode::PushToTalk;
        let mic_on = self.live_voice.mic_active;
        let speaker_muted = self.live_voice.speaker_muted;
        let vision_on = self.live_voice.config.screen_vision_enabled;
        let guide_on = self.live_voice.config.guide_only;
        let collapsed = self.live_voice.collapsed;
        let elapsed = self.live_voice.elapsed_label();

        let (status_suffix, dot_hsla, animate_dots) = match st {
            LiveVoiceState::Connecting => (
                Some(crate::i18n::tr(lang, "Connecting…", "Conectando…")),
                gpui::rgb_to_hsla(theme_pal.warn),
                true,
            ),
            LiveVoiceState::Listening => (
                if !mic_on {
                    Some(crate::i18n::tr(lang, "Mic muted", "Mic silenciado"))
                } else {
                    None
                },
                if mic_on {
                    cx.theme().primary
                } else {
                    muted
                },
                mic_on,
            ),
            LiveVoiceState::Speaking => (None, cx.theme().primary, true),
            LiveVoiceState::ExecutingTool => (
                Some(crate::i18n::tr(lang, "Working…", "Ejecutando…")),
                cx.theme().primary,
                true,
            ),
            LiveVoiceState::Error => (
                Some(crate::i18n::tr(lang, "Error", "Error")),
                gpui::rgb_to_hsla(theme_pal.err),
                false,
            ),
            LiveVoiceState::Disconnected => (None, muted, false),
        };

        let should_animate_dots = animate_dots
            && self.window_active
            && !cx.reduce_motion()
            && !crate::tray::is_hidden_in_tray();
        let dot_indicator = if should_animate_dots {
            h_flex()
                .flex_shrink_0()
                .h(ui_px(14.))
                .items_center()
                .gap(ui_px(3.))
                .with_animation(
                    "lv-dock-dots",
                    Animation::new(Duration::from_millis(1200))
                        .repeat_synced(),
                    move |row, delta| {
                        row.children([0usize, 1, 2].into_iter().map(move |ix| {
                            let phase = (delta - ix as f32 * 0.22) * std::f32::consts::TAU;
                            let pulse = 0.5 + 0.5 * phase.sin();
                            div()
                                .size(ui_px(3.5))
                                .rounded_full()
                                .bg(dot_hsla)
                                .opacity(0.32 + 0.68 * pulse)
                        }))
                    },
                )
                .into_any_element()
        } else {
            h_flex()
                .flex_shrink_0()
                .h(ui_px(14.))
                .items_center()
                .gap(ui_px(3.))
                .children([0.45f32, 0.72, 0.45].into_iter().map(move |op| {
                    div()
                        .size(ui_px(3.5))
                        .rounded_full()
                        .bg(dot_hsla)
                        .opacity(op)
                }))
                .into_any_element()
        };

        let err_hsla = gpui::rgb_to_hsla(theme_pal.err);
        let err_soft_bg = gpui::Hsla {
            alpha: if is_dark { 0.16 } else { 0.12 },
            ..err_hsla
        };
        let err_soft_hover = gpui::Hsla {
            alpha: if is_dark { 0.26 } else { 0.20 },
            ..err_hsla
        };
        let err_soft_border = gpui::Hsla {
            alpha: if theme_pal.high_contrast { 0.85 } else { 0.34 },
            ..err_hsla
        };

        let end_bg: gpui::Rgba = if theme_pal.monochrome {
            theme_pal.fg
        } else if is_dark {
            rgb(0xd44c47)
        } else {
            rgb(0xdc2626)
        };
        let end_hover: gpui::Rgba = if theme_pal.monochrome {
            theme_pal.primary
        } else if is_dark {
            rgb(0xe15c57)
        } else {
            rgb(0xb91c1c)
        };
        let end_fg: gpui::Rgba = if theme_pal.monochrome {
            theme_pal.primary_fg
        } else {
            rgb(0xffffff)
        };

        let circle_bg = pal.pill_bg;
        let row_hover = pal.row_hover;
        let border = pal.border;
        let hairline = pal.hairline;
        let hc = theme_pal.high_contrast;

        let mic_tip: String = if ptt {
            if mic_on {
                crate::i18n::tr(
                    lang,
                    "Pause microphone\nStop sending voice (Push-to-Talk)",
                    "Soltar micrófono\nDeja de enviar audio (Push-to-Talk)",
                )
                .into()
            } else {
                crate::i18n::tr(
                    lang,
                    "Talk (Push-to-Talk)\nClick to open mic and speak",
                    "Hablar (Push-to-Talk)\nClic para abrir el micrófono",
                )
                .into()
            }
        } else if mic_on {
            crate::i18n::tr(
                lang,
                "Mute microphone\nKeeps Live Voice connected without sending audio",
                "Silenciar micrófono\nMantiene la llamada activa sin enviar audio",
            )
            .into()
        } else {
            crate::i18n::tr(
                lang,
                "Unmute microphone\nResume speaking in Live Voice",
                "Activar micrófono\nVuelve a enviar tu voz en vivo",
            )
            .into()
        };

        let speaker_tip: String = if speaker_muted {
            crate::i18n::tr(
                lang,
                "Unmute assistant audio\nResume voice playback through speakers",
                "Activar audio del asistente\nVuelve a reproducir la voz por los altavoces",
            )
            .into()
        } else {
            crate::i18n::tr(
                lang,
                "Mute assistant audio\nKeep reading live captions silently",
                "Silenciar audio del asistente\nSigue leyendo la transcripción en silencio",
            )
            .into()
        };

        let mode_str = if ptt {
            crate::i18n::tr(lang, "Push-to-Talk", "Pulsar para hablar")
        } else {
            crate::i18n::tr(lang, "Continuous", "Continuo")
        };
        let settings_tip = format!(
            "{}\n{} · {}",
            crate::i18n::tr(lang, "Live Voice settings", "Ajustes de Voz en Vivo"),
            self.live_voice.config.voice_name,
            mode_str
        );
        let collapse_tip: String = if collapsed {
            crate::i18n::tr(lang, "Expand live transcript", "Expandir transcripción en vivo").into()
        } else {
            crate::i18n::tr(lang, "Collapse live transcript", "Minimizar transcripción en vivo").into()
        };
        let end_tip: String = if active {
            crate::i18n::tr(
                lang,
                "End Live Voice\nDisconnect voice session",
                "Finalizar Voz en Vivo\nCuelga y cierra la sesión de audio",
            )
            .into()
        } else {
            crate::i18n::tr(lang, "Dismiss notice", "Cerrar aviso").into()
        };

        let collapsed_preview: Option<(String, bool)> = if collapsed {
            if let Some(ref err) = self.live_voice.error {
                Some((err.clone(), true))
            } else if !self.live_voice.output_transcript.is_empty() {
                Some((self.live_voice.output_transcript.clone(), false))
            } else if !self.live_voice.input_transcript.is_empty() {
                Some((self.live_voice.input_transcript.clone(), false))
            } else {
                self.live_voice.notice.clone().map(|n| (n, false))
            }
        } else {
            None
        };

        let body_fg = gpui::Hsla {
            alpha: if hc { 0.98 } else { 0.86 },
            ..fg
        };
        let caption_muted = gpui::Hsla {
            alpha: if hc { 0.90 } else { 0.62 },
            ..muted
        };

        v_flex()
            .id("lv-dock-drawer")
            .w_full()
            .min_w_0()
            .child(
                // Header bar (Antigravity-style clean docked bar)
                h_flex()
                    .w_full()
                    .min_w_0()
                    .h(ui_px(44.))
                    .px_4()
                    .gap_3()
                    .items_center()
                    .justify_between()
                    .when(!collapsed, |hdr| hdr.border_b_1().border_color(hairline))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_2()
                            .child(dot_indicator)
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(ui_px(12.5))
                                    .line_height(ui_px(16.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(fg)
                                    .child("Cockpit"),
                            )
                            .when_some(elapsed, |row, clk| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .font_family(crate::theme::MONO_FONT)
                                        .text_size(ui_px(11.5))
                                        .line_height(ui_px(16.))
                                        .text_color(muted)
                                        .child(clk),
                                )
                            })
                            .when_some(status_suffix, |row, lbl| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(ui_px(11.))
                                        .line_height(ui_px(16.))
                                        .text_color(if st == LiveVoiceState::Error {
                                            err_hsla
                                        } else {
                                            caption_muted
                                        })
                                        .child(format!("· {lbl}")),
                                )
                            })
                            .when_some(collapsed_preview, |row, (txt, is_err)| {
                                row.child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(ui_px(11.5))
                                        .line_height(ui_px(16.))
                                        .text_color(if is_err { err_hsla } else { muted })
                                        .child(txt),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap(ui_px(6.))
                            .when(active, |row| {
                                row.child(
                                    // Mic toggle circle
                                    div()
                                        .id("lv-mic-toggle")
                                        .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(lang, "Microphone", "Micrófono")))
                                        .aria_toggled(mic_on.into())
                                        .aria_description(mic_tip.clone())
                                        .flex_shrink_0()
                                        .size(ui_px(30.))
                                        .rounded_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .when(mic_on, |b| {
                                            b.bg(circle_bg)
                                                .when(hc, |b| b.border_1().border_color(border))
                                                .hover(move |s| s.bg(row_hover))
                                        })
                                        .when(!mic_on, |b| {
                                            b.bg(err_soft_bg)
                                                .border_1()
                                                .border_color(err_soft_border)
                                                .hover(move |s| s.bg(err_soft_hover))
                                        })
                                        .tooltip(move |w, cx| make_wrapped_tooltip(mic_tip.clone(), w, cx))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.toggle_live_voice_mic(cx);
                                        }))
                                        .child(
                                            Icon::new(if mic_on {
                                                LucideIconName::Mic
                                            } else {
                                                LucideIconName::MicOff
                                            })
                                            .size(ui_px(14.))
                                            .text_color(if mic_on { fg } else { err_hsla }),
                                        ),
                                )
                                .child(
                                    // Speaker mute toggle circle
                                    div()
                                        .id("lv-speaker-toggle")
                                        .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(lang, "Assistant audio", "Audio del asistente")))
                                        .aria_toggled((!speaker_muted).into())
                                        .aria_description(speaker_tip.clone())
                                        .flex_shrink_0()
                                        .size(ui_px(30.))
                                        .rounded_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .when(!speaker_muted, |b| {
                                            b.bg(circle_bg)
                                                .when(hc, |b| b.border_1().border_color(border))
                                                .hover(move |s| s.bg(row_hover))
                                        })
                                        .when(speaker_muted, |b| {
                                            b.bg(err_soft_bg)
                                                .border_1()
                                                .border_color(err_soft_border)
                                                .hover(move |s| s.bg(err_soft_hover))
                                        })
                                        .tooltip(move |w, cx| make_wrapped_tooltip(speaker_tip.clone(), w, cx))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.toggle_live_voice_speaker(cx);
                                        }))
                                        .child(
                                            Icon::empty()
                                                .data(if speaker_muted {
                                                    SPEAKER_OFF_SVG
                                                } else {
                                                    SPEAKER_ON_SVG
                                                })
                                                .size(ui_px(14.))
                                                .text_color(if speaker_muted { err_hsla } else { fg }),
                                        ),
                                )
                                .child(
                                    Button::new("lv-hud-vision")
                                        .xsmall()
                                        .rounded_full()
                                        .when(vision_on, |b| b.primary())
                                        .when(!vision_on, |b| b.ghost())
                                        .label(if vision_on {
                                            crate::i18n::tr(lang, "Vision", "Visión")
                                        } else {
                                            crate::i18n::tr(lang, "Audio", "Audio")
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let next = !this.live_voice.config.screen_vision_enabled;
                                            this.live_voice.config.screen_vision_enabled = next;
                                            let _ = orchestrator_runtime::live_voice::save_config(
                                                &this.live_voice.config,
                                            );
                                            if let Some(ref h) = this.live_voice.handle {
                                                h.send(
                                                    orchestrator_runtime::live_voice::LiveVoiceCommand::SetScreenVision(next),
                                                );
                                            }
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("lv-hud-guide")
                                        .xsmall()
                                        .rounded_full()
                                        .when(guide_on, |b| b.primary())
                                        .when(!guide_on, |b| b.ghost())
                                        .label(if guide_on {
                                            crate::i18n::tr(lang, "Guide", "Guía")
                                        } else {
                                            crate::i18n::tr(lang, "Act", "Actuar")
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let next = !this.live_voice.config.guide_only;
                                            this.live_voice.config.guide_only = next;
                                            let _ = orchestrator_runtime::live_voice::save_config(
                                                &this.live_voice.config,
                                            );
                                            orchestrator_runtime::pc_overlay::set_guide_only(next);
                                            if let Some(ref h) = this.live_voice.handle {
                                                h.send(
                                                    orchestrator_runtime::live_voice::LiveVoiceCommand::SetGuideOnly(next),
                                                );
                                            }
                                            cx.notify();
                                        })),
                                )
                            })
                            .child(
                                // Voice & audio settings pill
                                h_flex()
                                    .id("lv-settings-toggle")
                                    .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(lang, "Live Voice settings", "Ajustes de Voz en Vivo")))
                                    .flex_shrink_0()
                                    .h(ui_px(30.))
                                    .px_2p5()
                                    .gap_1()
                                    .rounded_full()
                                    .bg(circle_bg)
                                    .when(hc, |b| b.border_1().border_color(border))
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(row_hover))
                                    .tooltip(move |w, cx| make_wrapped_tooltip(settings_tip.clone(), w, cx))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_live_voice_modal(cx);
                                    }))
                                    .child(
                                        Icon::new(LucideIconName::SlidersHorizontal)
                                            .size(ui_px(13.))
                                            .text_color(fg),
                                    )
                                    .child(
                                        Icon::new(LucideIconName::ChevronDown)
                                            .size(ui_px(11.5))
                                            .text_color(muted),
                                    ),
                            )
                            .child(
                                // Expand / collapse transcript drawer
                                div()
                                    .id("lv-collapse-toggle")
                                    .map(|b| cockpit_button::keyboard_button(b, collapse_tip.clone()))
                                    .aria_expanded(!collapsed)
                                    .flex_shrink_0()
                                    .size(ui_px(28.))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .text_color(muted)
                                    .hover(move |s| s.bg(row_hover).text_color(fg))
                                    .tooltip(move |w, cx| make_wrapped_tooltip(collapse_tip.clone(), w, cx))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_live_voice_collapsed(cx);
                                    }))
                                    .child(
                                        Icon::new(if collapsed {
                                            LucideIconName::ChevronUp
                                        } else {
                                            LucideIconName::ChevronDown
                                        })
                                        .size(ui_px(14.)),
                                    ),
                            )
                            .child(div().w(px(1.)).h(ui_px(16.)).mx(ui_px(2.)).bg(hairline))
                            .child(
                                // Solid coral-red End pill button
                                h_flex()
                                    .id("lv-close-btn")
                                    .map(|b| cockpit_button::keyboard_button(b, end_tip.clone()))
                                    .flex_shrink_0()
                                    .h(ui_px(30.))
                                    .px_3()
                                    .gap_1p5()
                                    .rounded_full()
                                    .bg(end_bg)
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(end_hover))
                                    .tooltip(move |w, cx| make_wrapped_tooltip(end_tip.clone(), w, cx))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.stop_live_voice(cx);
                                        this.live_voice.error = None;
                                        this.live_voice.notice = None;
                                        cx.notify();
                                    }))
                                    .child(
                                        Icon::new(LucideIconName::Close)
                                            .size(ui_px(12.5))
                                            .text_color(end_fg),
                                    )
                                    .child(
                                        div()
                                            .text_size(ui_px(12.))
                                            .line_height(ui_px(16.))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(end_fg)
                                            .child(if active {
                                                crate::i18n::tr(lang, "End", "Fin")
                                            } else {
                                                crate::i18n::tr(lang, "Close", "Cerrar")
                                            }),
                                    ),
                            ),
                    ),
            )
            .when(!collapsed, |drawer| {
                let err_opt = self.live_voice.error.clone();
                let out_txt = self.live_voice.output_transcript.trim().to_string();
                let in_txt = self.live_voice.input_transcript.trim().to_string();
                let notice_opt = self.live_voice.notice.clone();
                let placeholder = if st == LiveVoiceState::Connecting {
                    crate::i18n::tr(
                        lang,
                        "Connecting to Gemini Live…",
                        "Conectando con Gemini Live…",
                    )
                } else if ptt && !mic_on {
                    crate::i18n::tr(
                        lang,
                        "Click the microphone to speak…",
                        "Pulsa el micrófono para hablar…",
                    )
                } else {
                    crate::i18n::tr(
                        lang,
                        "Listening… speak naturally",
                        "Escuchando… habla con naturalidad",
                    )
                };

                drawer.child(
                    div()
                        .id("lv-transcript-scroll")
                        .w_full()
                        .min_h(ui_px(116.))
                        .max_h(ui_px(196.))
                        .overflow_y_scroll()
                        .px_4()
                        .pt_3p5()
                        .pb_4()
                        .child(
                            v_flex()
                                .w_full()
                                .min_w_0()
                                .gap_2p5()
                                .when_some(err_opt.clone(), |col, err| {
                                    col.child(
                                        div()
                                            .w_full()
                                            .text_size(ui_px(13.))
                                            .line_height(ui_px(20.))
                                            .text_color(err_hsla)
                                            .whitespace_normal()
                                            .child(err),
                                    )
                                })
                                .when(err_opt.is_none() && !out_txt.is_empty(), |col| {
                                    let (greeting, body) = split_live_greeting(&out_txt);
                                    col.when_some(greeting.map(str::to_string), |c, lead| {
                                        c.child(
                                            div()
                                                .w_full()
                                                .text_size(ui_px(14.5))
                                                .line_height(ui_px(20.))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .whitespace_normal()
                                                .child(lead),
                                        )
                                    })
                                    .when(!body.is_empty(), |c| {
                                        c.child(
                                            div()
                                                .w_full()
                                                .text_size(ui_px(13.5))
                                                .line_height(ui_px(21.))
                                                .text_color(body_fg)
                                                .whitespace_normal()
                                                .child(body.to_string()),
                                        )
                                    })
                                })
                                .when(err_opt.is_none() && !in_txt.is_empty(), |col| {
                                    let prefix = crate::i18n::tr(lang, "You: ", "Tú: ");
                                    col.child(
                                        div()
                                            .w_full()
                                            .text_size(if out_txt.is_empty() { ui_px(13.5) } else { ui_px(11.5) })
                                            .line_height(if out_txt.is_empty() { ui_px(20.) } else { ui_px(17.) })
                                            .text_color(caption_muted)
                                            .whitespace_normal()
                                            .child(format!("{prefix}{in_txt}")),
                                    )
                                })
                                .when_some(notice_opt.clone(), |col, msg| {
                                    col.child(
                                        div()
                                            .w_full()
                                            .text_size(ui_px(12.))
                                            .line_height(ui_px(18.))
                                            .text_color(cx.theme().primary)
                                            .whitespace_normal()
                                            .child(msg),
                                    )
                                })
                                .when(
                                    err_opt.is_none()
                                        && out_txt.is_empty()
                                        && in_txt.is_empty()
                                        && notice_opt.is_none(),
                                    |col| {
                                        col.child(
                                            div()
                                                .w_full()
                                                .text_size(ui_px(13.5))
                                                .line_height(ui_px(20.))
                                                .text_color(caption_muted)
                                                .whitespace_normal()
                                                .child(placeholder),
                                        )
                                    },
                                ),
                        ),
                )
            })
    }
}

/// Splits a short opening greeting (e.g. `"¡Hola!"` or first short line) so the transcript matches a crisp headline + body layout.
fn split_live_greeting(text: &str) -> (Option<&str>, &str) {
    let trimmed = text.trim();
    if let Some((first, rest)) = trimmed.split_once('\n') {
        let f = first.trim();
        let r = rest.trim();
        if !f.is_empty() && !r.is_empty() && f.chars().count() <= 42 {
            return (Some(f), r);
        }
    }
    for (idx, ch) in trimmed.char_indices() {
        if matches!(ch, '!' | '?' | '.') {
            let end = idx + ch.len_utf8();
            let head = trimmed[..end].trim();
            let tail = trimmed[end..].trim();
            if !tail.is_empty() && head.chars().count() <= 32 {
                return (Some(head), tail);
            }
            break;
        }
    }
    (None, trimmed)
}
