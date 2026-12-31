//! Floating desktop pet card composer with audio dictation (Mic),
//! conversational Live Voice (Gemini Live), and send controls.

use super::super::{Button, DesktopPet, PetLiveVoiceSnap, t};
use crate::app::live_voice_ui;
use crate::readability::ui_px;
use gpui::{prelude::FluentBuilder as _, *};
use gpui_kit::{
    assets::IconName as I,
    component::{
        Icon, Sizable as _, button::ButtonVariants as _, h_flex, input::Input, v_flex,
    },
    base::Disableable as _,
};
use orchestrator_runtime::live_voice::LiveVoiceState;

fn live_voice_label(state: LiveVoiceState, mic_active: bool, dive_in: bool) -> &'static str {
    if dive_in {
        return match state {
            LiveVoiceState::Connecting => t("Connecting Dive In…", "Conectando Dive In…"),
            LiveVoiceState::Listening if !mic_active => t("Dive In · Mic muted", "Dive In · Mic silenciado"),
            LiveVoiceState::Listening => t("Dive In · Listening…", "Dive In · Escuchando…"),
            LiveVoiceState::Speaking => t("Dive In · Speaking…", "Dive In · Hablando…"),
            LiveVoiceState::ExecutingTool => t("Dive In · Acting…", "Dive In · Actuando…"),
            LiveVoiceState::Error => t("Dive In error", "Error Dive In"),
            LiveVoiceState::Disconnected => "Dive In",
        };
    }
    match state {
        LiveVoiceState::Connecting => t("Connecting live voice…", "Conectando voz en vivo…"),
        LiveVoiceState::Listening if !mic_active => t("Mic muted", "Micrófono silenciado"),
        LiveVoiceState::Listening => t("Listening…", "Escuchando…"),
        LiveVoiceState::Speaking => t("Speaking…", "Hablando…"),
        LiveVoiceState::ExecutingTool => t("Working…", "Ejecutando…"),
        LiveVoiceState::Error => t("Live voice error", "Error de voz en vivo"),
        LiveVoiceState::Disconnected => t("Live voice", "Voz en vivo"),
    }
}

pub(super) fn render_card_composer(
    pet: &DesktopPet,
    live: &PetLiveVoiceSnap,
    accent: Hsla,
    send_fg: Hsla,
    surface_bg: Hsla,
    _pill_border: Hsla,
    fg: Hsla,
    muted: Hsla,
    cx: &mut Context<DesktopPet>,
) -> AnyElement {
    let recording = pet.voice_recorder.is_some();
    let voice_busy = pet.voice_busy;
    let ok_col = rgb_to_hsla(crate::theme::current_palette().ok);
    let err_col = rgb_to_hsla(rgb(0xef4444));
    let white = hsla(0., 0., 1., 1.);

    let mic_tip = if voice_busy {
        t("Finishing dictation…", "Finalizando dictado…")
    } else if recording {
        t("Stop recording", "Detener grabación")
    } else {
        t("Dictate voice note", "Dictar nota de voz")
    };

    let live_on = live.active && !live.dive_in;
    let dive_on = live.active && live.dive_in;
    let live_tip = if live_on {
        t("End live conversation", "Finalizar conversación en vivo")
    } else {
        t("Start conversational Live Voice", "Iniciar Voz en Vivo conversacional")
    };
    let dive_tip = if dive_on {
        t("Stop Dive In Mode", "Detener Modo Dive In")
    } else {
        t(
            "Start Dive In Mode (talk & control screen immediately)",
            "Iniciar Modo Dive In (habla y controla pantalla de una)",
        )
    };

    let mic_btn = if recording || voice_busy {
        Button::new("pet-voice-dictate")
            .xsmall()
            .rounded_full()
            .when(recording, |b| b.danger())
            .when(!recording, |b| b.ghost())
            .icon(if recording { I::MicOff } else { I::Mic })
            .label(if voice_busy { "…" } else { t("Stop", "Parar") })
            .disabled(voice_busy)
            .accessibility_label(mic_tip)
            .tooltip(mic_tip)
            .on_click(cx.listener(|this, _, w, cx| {
                this.toggle_voice_recording(w, cx);
            }))
    } else {
        Button::new("pet-voice-dictate")
            .xsmall()
            .ghost()
            .size(ui_px(26.))
            .px_0()
            .rounded_full()
            .bg(surface_bg)
            .accessibility_label(mic_tip)
            .tooltip(mic_tip)
            .child(Icon::new(I::Mic).size(ui_px(13.)).text_color(muted))
            .on_click(cx.listener(|this, _, w, cx| {
                this.toggle_voice_recording(w, cx);
            }))
    };

    let live_btn = Button::new("pet-live-voice")
        .xsmall()
        .ghost()
        .size(ui_px(26.))
        .px_0()
        .rounded_full()
        .bg(if live_on { ok_col } else { surface_bg })
        .accessibility_label(live_tip)
        .tooltip(live_tip)
        .child(
            Icon::empty()
                .data(live_voice_ui::LIVE_VOICE_WAVE_SVG)
                .size(ui_px(13.))
                .text_color(if live_on { white } else { accent }),
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.toggle_live_voice(cx);
        }));

    let dive_btn = Button::new("pet-dive-in")
        .xsmall()
        .ghost()
        .size(ui_px(26.))
        .px_0()
        .rounded_full()
        .bg(if dive_on { ok_col } else { surface_bg })
        .accessibility_label(dive_tip)
        .tooltip(dive_tip)
        .child(
            Icon::new(I::Monitor)
                .size(ui_px(12.5))
                .text_color(if dive_on { white } else { accent }),
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.toggle_dive_in(cx);
        }));

    let send_btn = Button::new("send")
        .xsmall()
        .ghost()
        .size(ui_px(28.))
        .px_0()
        .rounded_full()
        .bg(accent)
        .hover(move |s| s.bg(accent.opacity(0.86)))
        .accessibility_label(t("Send", "Enviar"))
        .tooltip(t("Send", "Enviar"))
        .child(Icon::new(I::ArrowUp).size(ui_px(14.)).text_color(send_fg))
        .on_click(cx.listener(|this, _, w, cx| this.send(w, cx)));

    v_flex()
        .relative()
        .w_full()
        .gap_1()
        .when(live.active || recording || voice_busy, |col| {
            let status_text = if voice_busy {
                t("Finishing dictation…", "Finalizando dictado…")
            } else if recording {
                t("Recording… your words appear live", "Grabando… lo que dices sale en vivo")
            } else {
                live_voice_label(live.state, live.mic_active, live.dive_in)
            };
            let dot_col = if recording { err_col } else if voice_busy { accent } else { ok_col };
            col.child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .px_2p5()
                    .py_1()
                    .rounded_full()
                    .bg(dot_col.opacity(0.12))
                    .border_1()
                    .border_color(dot_col.opacity(0.32))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_1p5()
                            .child(div().size(ui_px(6.5)).flex_shrink_0().rounded_full().bg(dot_col))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(ui_px(11.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(fg)
                                    .child(status_text),
                            ),
                    )
                    .when(live.active, |row| {
                        let mute_tip = if live.mic_active {
                            t("Mute live mic", "Silenciar micrófono")
                        } else {
                            t("Unmute live mic", "Activar micrófono")
                        };
                        row.child(
                            Button::new("pet-live-mic-mute")
                                .xsmall()
                                .ghost()
                                .size(ui_px(22.))
                                .px_0()
                                .rounded_full()
                                .bg(surface_bg)
                                .accessibility_label(mute_tip)
                                .tooltip(mute_tip)
                                .child(
                                    Icon::new(if live.mic_active { I::Mic } else { I::MicOff })
                                        .size(ui_px(11.5))
                                        .text_color(if live.mic_active { fg } else { err_col }),
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_live_voice_mic(cx);
                                })),
                        )
                    }),
            )
            .when_some(live.pending_confirm.clone(), |col, summary| {
                let warn_col = rgb_to_hsla(crate::theme::current_palette().warn);
                col.child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .px_2()
                        .py_1()
                        .rounded(crate::theme::radius::control())
                        .bg(warn_col.opacity(0.14))
                        .border_1()
                        .border_color(warn_col.opacity(0.35))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(ui_px(10.5))
                                .text_color(fg)
                                .child(summary),
                        )
                        .child(
                            Button::new("pet-dive-approve")
                                .xsmall()
                                .primary()
                                .label(t("OK", "Sí"))
                                .on_click(cx.listener(|_, _, _, cx| {
                                    orchestrator_runtime::pc_overlay::approve_pending_confirmation();
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("pet-dive-deny")
                                .xsmall()
                                .ghost()
                                .label(t("No", "No"))
                                .on_click(cx.listener(|_, _, _, cx| {
                                    orchestrator_runtime::pc_overlay::deny_pending_confirmation();
                                    cx.notify();
                                })),
                        ),
                )
            })
            .when(live.pending_confirm.is_none() && live.paused_by_user, |col| {
                let warn_col = rgb_to_hsla(crate::theme::current_palette().warn);
                col.child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .px_2()
                        .py_1()
                        .rounded(crate::theme::radius::control())
                        .bg(warn_col.opacity(0.12))
                        .border_1()
                        .border_color(warn_col.opacity(0.30))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(ui_px(10.5))
                                .text_color(fg)
                                .child(t("Dive In paused", "Dive In en pausa")),
                        )
                        .child(
                            Button::new("pet-dive-resume")
                                .xsmall()
                                .primary()
                                .label(t("Resume", "Reanudar"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.resume_dive_in(cx);
                                })),
                        ),
                )
            })
        })
        .child(
            h_flex()
                .relative()
                .w_full()
                .items_center()
                .gap_1()
                .pl_2p5()
                .pr_1()
                .py_0p5()
                .rounded_full()
                .bg(surface_bg)
                .border_1()
                .border_color(if recording {
                    err_col.opacity(0.65)
                } else if live.active {
                    ok_col.opacity(0.55)
                } else {
                    accent.opacity(0.32)
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(Input::new(&pet.input).small().appearance(false)),
                )
                .child(mic_btn)
                .when(!(recording || voice_busy), |row| {
                    row.child(live_btn).child(dive_btn).child(send_btn)
                }),
        )
        .into_any_element()
}
