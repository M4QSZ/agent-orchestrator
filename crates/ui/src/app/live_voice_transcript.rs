//! Cajón expandible de transcripción en vivo para Voz en Vivo (extraído de `live_voice_banner.rs`).

use super::*;
use crate::readability::ui_px;
use orchestrator_runtime::live_voice::{LiveVoiceMode, LiveVoiceState};

impl AgentCockpitApp {
    pub(super) fn render_live_voice_transcript_drawer(
        &self,
        fg: gpui::Hsla,
        body_fg: gpui::Hsla,
        caption_muted: gpui::Hsla,
        err_hsla: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let st = self.live_voice.state;
        let ptt = self.live_voice.config.mode == LiveVoiceMode::PushToTalk;
        let mic_on = self.live_voice.mic_active;
        let err_opt = self.live_voice.error.clone();
        let out_txt = self.live_voice.output_transcript.trim().to_string();
        let in_txt = if !self.live_voice.input_partial.trim().is_empty() {
            self.live_voice.input_partial.trim().to_string()
        } else {
            self.live_voice.input_transcript.trim().to_string()
        };
        let notice_opt = self.live_voice.notice.clone();
        let backend_name =
            super::live_voice_dive_bar::backend_display_name(self.live_voice.config.backend, lang);
        let placeholder: String = if st == LiveVoiceState::Connecting {
            crate::i18n::format_text!(
                "Connecting to {backend_name}…",
                "Conectando con {backend_name}…"
            )
        } else if ptt && !mic_on {
            crate::i18n::tr(
                lang,
                "Click the microphone to speak…",
                "Pulsa el micrófono para hablar…",
            )
            .into()
        } else if self.live_voice.dive_in_active {
            if self.live_voice.config.dive_in_silent {
                crate::i18n::tr(
                    lang,
                    "Dive In active (silent) · Say what to do on screen…",
                    "Dive In activo (silencioso) · Di qué hacer en pantalla…",
                )
                .into()
            } else {
                crate::i18n::tr(
                    lang,
                    "Dive In active · Speak an action…",
                    "Dive In activo · Dicta una acción…",
                )
                .into()
            }
        } else {
            crate::i18n::tr(
                lang,
                "Listening… speak naturally",
                "Escuchando… habla con naturalidad",
            )
            .into()
        };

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
                                .text_size(if out_txt.is_empty() {
                                    ui_px(13.5)
                                } else {
                                    ui_px(11.5)
                                })
                                .line_height(if out_txt.is_empty() {
                                    ui_px(20.)
                                } else {
                                    ui_px(17.)
                                })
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
            )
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
