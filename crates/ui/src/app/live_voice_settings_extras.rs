//! Extra Dive In Mode controls extracted from `live_voice_settings.rs` for cohesion:
//! - Dry-Run visual preview toggle (OpenDive pattern)
//! - Multi-backend Voice Engine selector (Gemini Live / OpenAI Realtime / Local $0 Ollama+Whisper)
//! - Physical confirmation Approve/Deny banner when a destructive action gate is pending (DeskDive pattern)

use super::*;
use orchestrator_runtime::live_voice::{self, LiveVoiceBackend, LiveVoiceCommand};

impl AgentCockpitApp {
    pub(in crate::app) fn render_dive_in_extra_rows(
        &self,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let dry_run_on = self.live_voice.config.dry_run;
        let cur_backend = self.live_voice.config.backend;
        let pending_gate = orchestrator_runtime::pc_overlay::pending_confirmation();

        let backend_btns = [
            ("lv-backend-gemini", LiveVoiceBackend::GeminiLive, "Gemini"),
            ("lv-backend-openai", LiveVoiceBackend::OpenAiRealtime, "OpenAI"),
            ("lv-backend-local", LiveVoiceBackend::LocalOffline, "Local $0"),
        ]
        .into_iter()
        .map(|(id, b, lbl)| {
            let sel = cur_backend == b;
            Button::new(id)
                .xsmall()
                .label(lbl)
                .when(sel, |btn| btn.primary())
                .when(!sel, |btn| btn.ghost())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.live_voice.config.backend = b;
                    let _ = live_voice::save_config(&this.live_voice.config);
                    cx.notify();
                }))
        });

        v_flex()
            .w_full()
            .gap_2()
            .child(settings_row(
                crate::i18n::tr(lang, "Dry-Run Preview", "Simulación Dry-Run"),
                Some(
                    crate::i18n::tr(
                        lang,
                        "Animate cursor & target boxes without clicking or typing.",
                        "Anima cursor y objetivos sin hacer clics ni escribir.",
                    )
                    .into(),
                ),
                settings_switch(
                    "lv-cfg-dry-run",
                    dry_run_on,
                    crate::i18n::tr(lang, "Dry-Run Preview", "Simulación Dry-Run"),
                    is_dark,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let next = !this.live_voice.config.dry_run;
                    this.live_voice.config.dry_run = next;
                    let _ = live_voice::save_config(&this.live_voice.config);
                    orchestrator_runtime::pc_overlay::set_dry_run(next);
                    if let Some(ref h) = this.live_voice.handle {
                        h.send(LiveVoiceCommand::SetDryRun(next));
                    }
                    cx.notify();
                }))
                .into_any_element(),
                fg,
                muted,
            ))
            .child(settings_row(
                crate::i18n::tr(lang, "Voice Engine", "Motor de voz"),
                Some(
                    crate::i18n::tr(
                        lang,
                        "Gemini Live, OpenAI Realtime, or 100% Local Offline (Ollama+Whisper).",
                        "Gemini Live, OpenAI Realtime o 100% Local Offline (Ollama+Whisper).",
                    )
                    .into(),
                ),
                h_flex().gap_1().children(backend_btns).into_any_element(),
                fg,
                muted,
            ))
            .when_some(pending_gate, |col, gate| {
                col.child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .p_2()
                        .rounded(crate::theme::radius::control())
                        .child(
                            div()
                                .text_xs()
                                .text_color(fg)
                                .child(format!("Confirm: {}", gate.summary)),
                        )
                        .child(
                            h_flex()
                                .gap_1()
                                .child(
                                    Button::new("lv-gate-approve")
                                        .xsmall()
                                        .primary()
                                        .label(crate::i18n::tr(lang, "Approve [Enter]", "Aprobar [Enter]"))
                                        .on_click(cx.listener(|_, _, _, cx| {
                                            orchestrator_runtime::pc_overlay::approve_pending_confirmation();
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("lv-gate-deny")
                                        .xsmall()
                                        .ghost()
                                        .label(crate::i18n::tr(lang, "Deny [Esc]", "Cancelar [Esc]"))
                                        .on_click(cx.listener(|_, _, _, cx| {
                                            orchestrator_runtime::pc_overlay::deny_pending_confirmation();
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
            })
    }
}
