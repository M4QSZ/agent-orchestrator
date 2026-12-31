//! Extra Dive In Mode controls extracted from `live_voice_settings.rs` for cohesion:
//! - Dry-Run visual preview toggle (OpenDive pattern)
//! - Multi-backend Voice Engine selector (Gemini Live / OpenAI Realtime / Local $0 Ollama+Whisper)
//! - Physical confirmation Approve/Deny banner when a destructive action gate is pending (DeskDive pattern)

use super::*;
use crate::readability::ui_px;
use orchestrator_runtime::live_voice::{self, LiveVoiceBackend, LiveVoiceCommand};

impl AgentCockpitApp {
    pub(super) fn render_live_voice_credentials_card(
        &self,
        tile_bg: gpui::Rgba,
        hairline: gpui::Rgba,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let theme_pal = crate::theme::current_palette();
        let managed_ready = self.license_state.can_use_managed_voice();
        let cur_backend = self.live_voice.config.backend;
        let key_ready = match cur_backend {
            LiveVoiceBackend::GeminiLive => {
                live_voice::resolve_api_key(&self.live_voice.config).is_ok() || managed_ready
            }
            LiveVoiceBackend::OpenAiRealtime => {
                live_voice::openai_realtime::resolve_openai_key(&self.live_voice.config).is_ok()
            }
            LiveVoiceBackend::LocalOffline | LiveVoiceBackend::TinyAsr => true,
        };
        let key_status = match cur_backend {
            LiveVoiceBackend::GeminiLive => match live_voice::resolve_api_key(&self.live_voice.config) {
                Ok((k, "saved")) => format!(
                    "{}: {}",
                    crate::i18n::tr(lang, "Saved BYOK key", "Clave BYOK guardada"),
                    live_voice::mask_api_key(&k)
                ),
                Ok((k, _)) => format!("GEMINI_API_KEY ({})", live_voice::mask_api_key(&k)),
                Err(_) if managed_ready => format!(
                    "{} · {} min",
                    self.license_state.effective_tier().display_name(),
                    self.license_state.voice_minutes_remaining
                ),
                Err(_) => crate::i18n::tr(
                    lang,
                    "No BYOK key or Cloud/Pro license configured yet",
                    "Sin clave BYOK ni licencia Cloud/Pro configurada",
                )
                .to_string(),
            },
            LiveVoiceBackend::OpenAiRealtime => {
                match live_voice::openai_realtime::resolve_openai_key(&self.live_voice.config) {
                    Ok(k) => format!("OPENAI_API_KEY ({})", live_voice::mask_api_key(&k)),
                    Err(_) => crate::i18n::tr(
                        lang,
                        "Paste OPENAI_API_KEY above or set OPENAI_API_KEY env var",
                        "Pega tu OPENAI_API_KEY arriba o defínela en el entorno",
                    )
                    .to_string(),
                }
            }
            LiveVoiceBackend::LocalOffline => format!(
                "{} · {} ({})",
                crate::i18n::tr(lang, "100% Local $0 (no cloud key)", "100% Local $0 (sin clave nube)"),
                self.live_voice.config.ollama_model,
                self.live_voice.config.ollama_url
            ),
            LiveVoiceBackend::TinyAsr => {
                let ready = orchestrator_runtime::tiny_asr::is_ready();
                crate::i18n::tr(
                    lang,
                    if ready { "TinyASR ES+EN ready locally ($0 · Silero VAD + EOU)" } else { "TinyASR ES+EN auto-downloads once on start ($0 local)" },
                    if ready { "TinyASR ES+EN listo en disco ($0 · Silero VAD + EOU)" } else { "TinyASR ES+EN se descarga automáticamente 1 sola vez ($0 local)" },
                )
                .to_string()
            }
        };
        let has_saved = match cur_backend {
            LiveVoiceBackend::GeminiLive => !self.live_voice.config.api_key.trim().is_empty(),
            LiveVoiceBackend::OpenAiRealtime => !self.live_voice.config.openai_api_key.trim().is_empty(),
            LiveVoiceBackend::LocalOffline | LiveVoiceBackend::TinyAsr => false,
        };

        v_flex()
            .p_3()
            .gap_2()
            .rounded(crate::theme::radius::surface())
            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .map(|group| settings_section(group, tile_bg, hairline))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(modal_section_label(
                        match cur_backend {
                            LiveVoiceBackend::GeminiLive => "GEMINI_API_KEY (BYOK)",
                            LiveVoiceBackend::OpenAiRealtime => "OPENAI_API_KEY (BYOK)",
                            LiveVoiceBackend::LocalOffline => "OLLAMA + TINYASR (LOCAL $0)",
                            LiveVoiceBackend::TinyAsr => "TINYASR ES+EN (TELEGRAM · LOCAL $0)",
                        },
                        muted,
                    ))
                    .when(cur_backend == LiveVoiceBackend::GeminiLive, |row| {
                        row.child(
                            h_flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    settings_soft_button(
                                        "lv-open-plans",
                                        crate::i18n::tr(lang, "Voice Plans", "Planes Voz"),
                                        is_dark,
                                        fg,
                                    )
                                    .on_click(cx.listener(|_, _, _, _| {
                                        let _ = orchestrator_runtime::browser_open::open_url(
                                            orchestrator_runtime::license::PLANS_WEB_URL,
                                        );
                                    })),
                                )
                                .child(
                                    settings_soft_button("lv-open-aistudio", "AI Studio", is_dark, fg)
                                        .on_click(cx.listener(|_, _, _, _| {
                                            let _ = orchestrator_runtime::browser_open::open_url(
                                                "https://aistudio.google.com/apikey",
                                            );
                                        })),
                                ),
                        )
                    }),
            )
            .child(match cur_backend {
                LiveVoiceBackend::GeminiLive => h_flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w_0().child(Input::new(&self.live_voice.key_input).small().mask_toggle()))
                    .when(has_saved, |row| {
                        row.child(
                            settings_danger_button("lv-clear-key", crate::i18n::tr(lang, "Clear", "Borrar"), is_dark)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.live_voice.config.api_key.clear();
                                    let _ = live_voice::save_config(&this.live_voice.config);
                                    cx.notify();
                                })),
                        )
                    })
                    .into_any_element(),
                LiveVoiceBackend::OpenAiRealtime => h_flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w_0().child(Input::new(&self.live_voice.openai_key_input).small().mask_toggle()))
                    .when(has_saved, |row| {
                        row.child(
                            settings_danger_button("lv-clear-openai-key", crate::i18n::tr(lang, "Clear", "Borrar"), is_dark)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.live_voice.config.openai_api_key.clear();
                                    let _ = live_voice::save_config(&this.live_voice.config);
                                    cx.notify();
                                })),
                        )
                    })
                    .into_any_element(),
                LiveVoiceBackend::LocalOffline => v_flex()
                    .w_full()
                    .gap_1p5()
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .child(div().flex_1().min_w_0().child(Input::new(&self.live_voice.ollama_url_input).small()))
                            .child(div().w(ui_px(160.)).child(Input::new(&self.live_voice.ollama_model_input).small())),
                    )
                    .child(div().w_full().child(Input::new(&self.live_voice.whisper_model_input).small()))
                    .into_any_element(),
                LiveVoiceBackend::TinyAsr => div()
                    .w_full()
                    .text_xs()
                    .text_color(muted)
                    .child(crate::i18n::tr(
                        lang,
                        "Pure-Rust Telegram TinyASR (ES + EN auto-detect, Silero VAD, zero API keys).",
                        "TinyASR de Telegram en Rust puro (detección ES + EN, Silero VAD, sin API keys).",
                    ))
                    .into_any_element(),
            })
            .child(settings_status_text(
                key_status,
                if key_ready { theme_pal.ok } else { theme_pal.warn },
                muted,
            ))
    }

    pub(super) fn apply_live_voice_settings_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw_gem = self.live_voice.key_input.read(cx).value().trim().to_string();
        if !raw_gem.is_empty() {
            self.live_voice.config.api_key = raw_gem;
            self.live_voice.key_input.update(cx, |i, cx| i.set_value("", window, cx));
        }
        let raw_oai = self.live_voice.openai_key_input.read(cx).value().trim().to_string();
        if !raw_oai.is_empty() {
            self.live_voice.config.openai_api_key = raw_oai;
            self.live_voice.openai_key_input.update(cx, |i, cx| i.set_value("", window, cx));
        }
        let url = self.live_voice.ollama_url_input.read(cx).value().trim().to_string();
        if !url.is_empty() {
            self.live_voice.config.ollama_url = url;
        }
        let mdl = self.live_voice.ollama_model_input.read(cx).value().trim().to_string();
        if !mdl.is_empty() {
            self.live_voice.config.ollama_model = mdl;
        }
        self.live_voice.config.whisper_model =
            self.live_voice.whisper_model_input.read(cx).value().trim().to_string();
        let blackout: Vec<String> = self
            .live_voice
            .blackout_apps_input
            .read(cx)
            .value()
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        self.live_voice.config.privacy_blackout_apps = blackout.clone();
        orchestrator_runtime::live_voice::screen_stream::set_custom_blackout_apps(blackout.clone());
        if let Some(ref h) = self.live_voice.handle {
            h.send(LiveVoiceCommand::SetBlackoutApps(blackout));
        }
    }

    pub(in crate::app) fn render_voice_engine_row(
        &self,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let cur_backend = self.live_voice.config.backend;
        let backend_btns = [
            ("lv-backend-tinyasr", LiveVoiceBackend::TinyAsr, "TinyASR $0"),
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

        settings_row(
            crate::i18n::tr(lang, "Voice Engine", "Motor de voz"),
            Some(
                crate::i18n::tr(
                    lang,
                    "Gemini Live, OpenAI Realtime, or 100% Local Offline ($0).",
                    "Gemini Live, OpenAI Realtime o 100% Local Offline ($0).",
                )
                .into(),
            ),
            h_flex().gap_1().children(backend_btns).into_any_element(),
            fg,
            muted,
        )
    }

    /// Controles exclusivos de Dive In (Ejecución silenciosa Skydive, Cerebro Agente real,
    /// Dry-Run, privacidad blackout y puerta de confirmación), mostrados en el modal Dive In.
    pub(in crate::app) fn render_dive_in_extra_rows(
        &self,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let silent_on = self.live_voice.config.dive_in_silent;
        let delegate_on = self.live_voice.config.dive_in_delegate_to_agent;
        let dry_run_on = self.live_voice.config.dry_run;
        let pending_gate = orchestrator_runtime::pc_overlay::pending_confirmation();

        v_flex()
            .w_full()
            .gap_2()
            .child(settings_row(
                crate::i18n::tr(lang, "Silent Action Mode (Skydive)", "Ejecución silenciosa (Skydive)"),
                Some(
                    crate::i18n::tr(
                        lang,
                        "Execute actions visually without the AI talking back over speakers.",
                        "Actúa en pantalla en silencio sin que la IA responda hablando encima.",
                    )
                    .into(),
                ),
                settings_switch(
                    "cc-dive-silent",
                    silent_on,
                    crate::i18n::tr(lang, "Silent Action Mode", "Ejecución silenciosa"),
                    is_dark,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let next = !this.live_voice.config.dive_in_silent;
                    this.live_voice.config.dive_in_silent = next;
                    let _ = live_voice::save_config(&this.live_voice.config);
                    if this.live_voice.dive_in_active {
                        this.live_voice.speaker_muted = next;
                        if let Some(ref h) = this.live_voice.handle {
                            h.send(LiveVoiceCommand::SetDiveInSilent(next));
                        }
                    }
                    cx.notify();
                }))
                .into_any_element(),
                fg,
                muted,
            ))
            .child(settings_row(
                crate::i18n::tr(lang, "Brain: Active Chat Agent", "Cerebro: Agente del chat activo"),
                Some(
                    crate::i18n::tr(
                        lang,
                        "Route voice orders to your real AI (Claude/Codex/Gemini) with UIA context instead of Gemini Live.",
                        "Enruta órdenes de voz a tu IA real (Claude/Codex/Gemini) con contexto UIA en lugar de Gemini Live.",
                    )
                    .into(),
                ),
                settings_switch(
                    "cc-dive-delegate",
                    delegate_on,
                    crate::i18n::tr(lang, "Brain: Active Chat Agent", "Cerebro: Agente del chat activo"),
                    is_dark,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let next = !this.live_voice.config.dive_in_delegate_to_agent;
                    this.live_voice.config.dive_in_delegate_to_agent = next;
                    let _ = live_voice::save_config(&this.live_voice.config);
                    if this.live_voice.dive_in_active
                        && let Some(ref h) = this.live_voice.handle
                    {
                        h.send(LiveVoiceCommand::SetDiveInDelegateToAgent(next));
                    }
                    cx.notify();
                }))
                .into_any_element(),
                fg,
                muted,
            ))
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
            .child(
                v_flex()
                    .w_full()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(crate::i18n::tr(
                                lang,
                                "Privacy blackout apps (comma-separated, masked black in screen vision)",
                                "Apps ocultas en privacidad (separadas por coma, en negro en visión)",
                            )),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .gap_1p5()
                            .child(div().flex_1().min_w_0().child(Input::new(&self.live_voice.blackout_apps_input).small()))
                            .child(
                                settings_soft_button(
                                    "cc-apply-blackout",
                                    crate::i18n::tr(lang, "Apply", "Aplicar"),
                                    is_dark,
                                    fg,
                                )
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.apply_live_voice_settings_inputs(window, cx);
                                    let _ = live_voice::save_config(&this.live_voice.config);
                                    cx.notify();
                                })),
                            ),
                    ),
            )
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
