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

        let managed_ready = self.license_state.can_use_managed_voice();
        let key_ready = live_voice::resolve_api_key(&self.live_voice.config).is_ok() || managed_ready;
        let key_status = match live_voice::resolve_api_key(&self.live_voice.config) {
            Ok((k, "saved")) => format!(
                "{}: {}",
                crate::i18n::tr(lang, "Saved BYOK key", "Clave BYOK guardada"),
                live_voice::mask_api_key(&k)
            ),
            Ok((k, _)) => format!(
                "GEMINI_API_KEY ({})",
                live_voice::mask_api_key(&k)
            ),
            Err(_) if managed_ready => {
                if self.license_state.daily_voice_cap > 0 {
                    format!(
                        "{} · {} min ({}/{} 24h)",
                        self.license_state.effective_tier().display_name(),
                        self.license_state.voice_minutes_remaining,
                        self.license_state.daily_voice_used,
                        self.license_state.daily_voice_cap,
                    )
                } else {
                    format!(
                        "{} · {} min",
                        self.license_state.effective_tier().display_name(),
                        self.license_state.voice_minutes_remaining
                    )
                }
            }
            Err(_) => crate::i18n::tr(
                lang,
                "No BYOK key or Cloud/Pro license configured yet",
                "Sin clave BYOK ni licencia Cloud/Pro configurada",
            )
            .to_string(),
        };
        let has_saved = !self.live_voice.config.api_key.trim().is_empty();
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
                        "Use your own Google AI Studio GEMINI_API_KEY (Free Tier or pay-as-you-go). Audio streams only while the live session is active.",
                        "Usa tu propia GEMINI_API_KEY de Google AI Studio (Free Tier o pago por uso). El audio solo se envía mientras la sesión esté activa.",
                    )),
            )
            // --- API Key section ---
            .child(
                v_flex()
                    .p_3()
                    .gap_2()
                    .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .bg(tile_bg)
                    .border_1()
                    .border_color(pal.hairline)
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(modal_section_label("GEMINI_API_KEY (BYOK)", muted))
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Button::new("lv-open-plans")
                                            .xsmall()
                                            .ghost()
                                            .icon(LucideIconName::ExternalLink)
                                            .label(crate::i18n::tr(lang, "Voice Plans", "Planes Voz"))
                                            .tooltip(crate::i18n::tr(
                                                lang,
                                                "Get Managed Live Voice minutes without configuring an API key",
                                                "Obtén minutos de Voz en Vivo gestionada sin configurar API key",
                                            ))
                                            .on_click(cx.listener(|_, _, _, _| {
                                                let _ = orchestrator_runtime::browser_open::open_url(
                                                    orchestrator_runtime::license::PLANS_WEB_URL,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new("lv-open-aistudio")
                                            .xsmall()
                                            .ghost()
                                            .icon(LucideIconName::ExternalLink)
                                            .label("AI Studio")
                                            .tooltip(crate::i18n::tr(
                                                lang,
                                                "Open Google AI Studio to get an API key",
                                                "Abrir Google AI Studio para obtener tu clave",
                                            ))
                                            .on_click(cx.listener(|_, _, _, _| {
                                                let _ = orchestrator_runtime::browser_open::open_url("https://aistudio.google.com/apikey");
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&self.live_voice.key_input).small().mask_toggle()),
                            )
                            .when(has_saved, |row| {
                                row.child(
                                    Button::new("lv-clear-key")
                                        .xsmall()
                                        .ghost()
                                        .label(crate::i18n::tr(lang, "Clear", "Borrar"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.live_voice.config.api_key.clear();
                                            let _ = live_voice::save_config(&this.live_voice.config);
                                            this.live_voice.notice = Some(
                                                crate::i18n::tr(
                                                    this.ui_language,
                                                    "Saved key removed.",
                                                    "Clave guardada eliminada.",
                                                )
                                                .into(),
                                            );
                                            cx.notify();
                                        })),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(status_dot(if key_ready { theme_pal.ok } else { theme_pal.warn }))
                            .child(div().text_size(ui_px(10.5)).text_color(muted).child(key_status)),
                    ),
            )
            // --- Voice & Mode section ---
            .child(
                v_flex()
                    .p_3()
                    .gap_2p5()
                    .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .bg(tile_bg)
                    .border_1()
                    .border_color(pal.hairline)
                    .child(modal_section_label(
                        crate::i18n::tr(lang, "VOICE & AUDIO", "VOZ Y AUDIO"),
                        muted,
                    ))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .items_center()
                            .gap_1()
                            .children(LIVE_VOICE_VOICES.iter().enumerate().map(|(ix, &voice)| {
                                let sel = cur_voice == voice;
                                Button::new(("lv-voice-pick", ix))
                                    .xsmall()
                                    .rounded_full()
                                    .when(sel, |b| b.primary())
                                    .when(!sel, |b| b.ghost())
                                    .label(voice)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.live_voice.config.voice_name = voice.to_string();
                                        let _ = live_voice::save_config(&this.live_voice.config);
                                        cx.notify();
                                    }))
                            })),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .flex_wrap()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new("lv-cfg-mode")
                                    .xsmall()
                                    .rounded_full()
                                    .outline()
                                    .label(if is_ptt {
                                        crate::i18n::tr(lang, "Push-to-Talk", "Push-to-Talk")
                                    } else {
                                        crate::i18n::tr(lang, "Continuous", "Continuo")
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_live_voice_mode(cx);
                                    })),
                            )
                            .child(
                                Button::new("lv-cfg-echo")
                                    .xsmall()
                                    .rounded_full()
                                    .when(echo_on, |b| b.outline())
                                    .when(!echo_on, |b| b.ghost())
                                    .label(if echo_on {
                                        crate::i18n::tr(lang, "Echo guard: ON", "Anti-eco: ON")
                                    } else {
                                        crate::i18n::tr(lang, "Echo guard: OFF", "Anti-eco: OFF")
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let next = !this.live_voice.config.speaker_echo_guard;
                                        this.live_voice.config.speaker_echo_guard = next;
                                        let _ = live_voice::save_config(&this.live_voice.config);
                                        if let Some(ref h) = this.live_voice.handle {
                                            h.send(LiveVoiceCommand::SetEchoGuard(next));
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("lv-cfg-pc-ctrl")
                                    .xsmall()
                                    .rounded_full()
                                    .when(voice_pc_on, |b| b.primary())
                                    .when(!voice_pc_on, |b| b.ghost())
                                    .label(if voice_pc_on {
                                        crate::i18n::tr(lang, "Dive In Voice Control: ON", "Control por voz Dive In: ON")
                                    } else {
                                        crate::i18n::tr(lang, "Dive In Voice Control: OFF", "Control por voz Dive In: OFF")
                                    })
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "Allow Live Voice to directly click, type, launch apps, and steer Cockpit Browser without slow chat turns",
                                        "Permite a Voz en Vivo hacer clic, escribir, abrir apps y controlar el navegador de Cockpit al instante",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let next = !this.live_voice.config.voice_computer_control;
                                        this.live_voice.config.voice_computer_control = next;
                                        let _ = live_voice::save_config(&this.live_voice.config);
                                        if let Some(ref h) = this.live_voice.handle {
                                            h.send(LiveVoiceCommand::SetComputerControl(next && this.pc_control));
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("lv-cfg-reflex")
                                    .xsmall()
                                    .rounded_full()
                                    .when(voice_reflex_on, |b| b.outline())
                                    .when(!voice_reflex_on, |b| b.ghost())
                                    .label(if voice_reflex_on {
                                        crate::i18n::tr(lang, "Instant reflexes: ON", "Reflejos rápidos: ON")
                                    } else {
                                        crate::i18n::tr(lang, "Instant reflexes: OFF", "Reflejos rápidos: OFF")
                                    })
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "Fire emergency voice stops ('stop'/'para') and fast local commands with <10ms latency",
                                        "Ejecuta frenos de emergencia ('para'/'stop') y comandos rápidos locales en <10ms",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let next = !this.live_voice.config.voice_fast_reflexes;
                                        this.live_voice.config.voice_fast_reflexes = next;
                                        let _ = live_voice::save_config(&this.live_voice.config);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("lv-cfg-vision")
                                    .xsmall()
                                    .rounded_full()
                                    .when(vision_on, |b| b.primary())
                                    .when(!vision_on, |b| b.ghost())
                                    .label(if vision_on {
                                        crate::i18n::tr(lang, "Screen Vision: ON", "Visión pantalla: ON")
                                    } else {
                                        crate::i18n::tr(lang, "Screen Vision: OFF", "Visión pantalla: OFF")
                                    })
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "Stream diff-gated desktop frames (0 frames when idle) with local password-window masking",
                                        "Envía frames del escritorio solo cuando cambia (0 en reposo) con máscara local de contraseñas",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let next = !this.live_voice.config.screen_vision_enabled;
                                        this.live_voice.config.screen_vision_enabled = next;
                                        let _ = live_voice::save_config(&this.live_voice.config);
                                        if let Some(ref h) = this.live_voice.handle {
                                            h.send(LiveVoiceCommand::SetScreenVision(next));
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("lv-cfg-guide")
                                    .xsmall()
                                    .rounded_full()
                                    .when(guide_on, |b| b.primary())
                                    .when(!guide_on, |b| b.ghost())
                                    .label(if guide_on {
                                        crate::i18n::tr(lang, "Guide Mode: ON", "Modo Guía: ON")
                                    } else {
                                        crate::i18n::tr(lang, "Guide Mode: OFF", "Modo Guía: OFF")
                                    })
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "Read-only co-pilot: highlights where to click with glowing boxes without clicking for you",
                                        "Copiloto solo lectura: señala dónde clicar con cajas luminosas sin tocar nada",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let next = !this.live_voice.config.guide_only;
                                        this.live_voice.config.guide_only = next;
                                        let _ = live_voice::save_config(&this.live_voice.config);
                                        orchestrator_runtime::pc_overlay::set_guide_only(next);
                                        if let Some(ref h) = this.live_voice.handle {
                                            h.send(LiveVoiceCommand::SetGuideOnly(next));
                                        }
                                        cx.notify();
                                    })),
                            ),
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
                        Button::new("lv-save-only")
                            .small()
                            .outline()
                            .label(crate::i18n::tr(lang, "Save", "Guardar"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                let raw = this.live_voice.key_input.read(cx).value().trim().to_string();
                                if !raw.is_empty() {
                                    this.live_voice.config.api_key = raw;
                                    this.live_voice.key_input.update(cx, |i, cx| i.set_value("", window, cx));
                                }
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
                                let raw = this.live_voice.key_input.read(cx).value().trim().to_string();
                                if !raw.is_empty() {
                                    this.live_voice.config.api_key = raw;
                                    this.live_voice.key_input.update(cx, |i, cx| i.set_value("", window, cx));
                                }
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
