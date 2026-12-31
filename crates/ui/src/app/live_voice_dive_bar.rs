//! Controles compactos exclusivos de Modo Dive In (badge, confirmación física y reanudación)
//! + constructor de contexto de chat en vivo para `read_active_chat` y `dispatch_to_cockpit`.

use super::*;
use crate::readability::ui_px;
use orchestrator_runtime::live_voice::{LiveChatTurn, LiveVoiceBackend, LiveVoiceContext};

pub(super) fn backend_display_name(backend: LiveVoiceBackend, lang: crate::i18n::UiLanguage) -> &'static str {
    match backend {
        LiveVoiceBackend::GeminiLive => "Gemini Live",
        LiveVoiceBackend::OpenAiRealtime => "OpenAI Realtime",
        LiveVoiceBackend::LocalOffline => crate::i18n::tr(lang, "Local Offline", "Local Offline"),
        LiveVoiceBackend::TinyAsr => "TinyASR (ES+EN $0)",
    }
}

impl AgentCockpitApp {
    /// Construye el snapshot vivo del hilo objetivo (título, borrador y últimos 8 turnos en memoria)
    /// para que Voz en Vivo pueda leer y enviar mensajes al chat sin truncados ni lag de disco.
    pub(in crate::app) fn build_live_voice_context(
        &self,
        pinned_thread: Option<ThreadId>,
        dive_in: bool,
        auto_open_mic: bool,
        cx: &gpui::App,
    ) -> LiveVoiceContext {
        let eff_tid = pinned_thread
            .or(self.live_voice.pinned_thread)
            .or(self.active_thread);
        let thread = eff_tid.and_then(|id| {
            self.threads
                .iter()
                .find(|t| t.id == id && !t.is_trashed())
        });
        let working_dir = thread
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.current_project());
        let composer_draft = if eff_tid == self.active_thread {
            self.prompt_input.read(cx).value().to_string()
        } else {
            thread.map(|t| t.draft_text.clone()).unwrap_or_default()
        };
        let recent_turns: Vec<LiveChatTurn> = thread
            .map(|th| {
                let tail_start = th.turns.len().saturating_sub(8);
                th.turns[tail_start..]
                    .iter()
                    .filter_map(|t| {
                        let raw = if t.is_user {
                            t.user_text.trim()
                        } else {
                            t.markdown_text.trim()
                        };
                        if raw.is_empty() && t.error_text.is_none() {
                            return None;
                        }
                        Some(LiveChatTurn {
                            role: if t.is_user { "user".into() } else { "assistant".into() },
                            text: clip_chars(raw, 4000),
                            model: t.model_label.clone(),
                            error: t.error_text.clone(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        LiveVoiceContext {
            thread_id: eff_tid.map(|id| id.to_string()),
            thread_title: thread.map(|t| t.title.clone()),
            working_dir,
            pc_control_enabled: dive_in && self.pc_control && self.live_voice.config.voice_computer_control,
            auto_open_mic,
            active_thread_running: thread.is_some_and(|t| t.is_running()),
            composer_draft,
            recent_turns,
        }
    }

    /// Cheap fingerprint of active thread + live draft + latest turn length so the 1s timer
    /// pushes fresh context only when something actually changed.
    pub(super) fn live_voice_context_signature(&self, cx: &gpui::App) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let eff_tid = self.live_voice.pinned_thread.or(self.active_thread);
        eff_tid.hash(&mut h);
        if eff_tid == self.active_thread {
            self.prompt_input.read(cx).value().hash(&mut h);
        }
        if let Some(th) = eff_tid.and_then(|id| self.threads.iter().find(|t| t.id == id)) {
            th.turns.len().hash(&mut h);
            th.is_running().hash(&mut h);
            th.draft_text.len().hash(&mut h);
            if let Some(last) = th.turns.last() {
                last.markdown_text.len().hash(&mut h);
                last.user_text.len().hash(&mut h);
                last.error_text.is_some().hash(&mut h);
            }
        }
        h.finish()
    }

    /// Pill compacto `"Dive In"` mostrado en el header de Voz SOLO cuando la sesión es Modo Dive In.
    pub(super) fn render_dive_in_badge(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        if !self.live_voice.dive_in_active {
            return None;
        }
        let lang = self.ui_language;
        let label = if self.live_voice.config.dry_run {
            crate::i18n::tr(lang, "Dry-Run", "Dry-Run")
        } else if self.live_voice.config.guide_only {
            crate::i18n::tr(lang, "Guide", "Guía")
        } else if self.live_voice.config.dive_in_delegate_to_agent {
            if self.live_voice.config.dive_in_silent {
                crate::i18n::tr(lang, "Silent · Agent", "Silencioso · Agente")
            } else {
                crate::i18n::tr(lang, "Agent Brain", "Agente")
            }
        } else if self.live_voice.config.dive_in_silent {
            crate::i18n::tr(lang, "Silent · Direct", "Silencioso · Directo")
        } else {
            crate::i18n::tr(lang, "Direct CUA", "Directo")
        };
        let primary = cx.theme().primary;
        Some(
            div()
                .flex_shrink_0()
                .px_2()
                .py(ui_px(2.))
                .rounded_full()
                .bg(primary.opacity(0.16))
                .border_1()
                .border_color(primary.opacity(0.36))
                .text_size(ui_px(10.5))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(primary)
                .child(label)
                .into_any_element(),
        )
    }

    /// Franja inline de confirmación física (`Approve [Enter] / Deny [Esc]`) o reanudación tras
    /// control humano, visible directamente en el banner activo sin tener que abrir Ajustes.
    pub(super) fn render_dive_in_inline_gates(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        if !self.live_voice.dive_in_active || self.live_voice.handle.is_none() {
            return None;
        }
        let lang = self.ui_language;
        let fg = cx.theme().foreground;
        let theme_pal = crate::theme::current_palette();
        let warn_hsla = gpui::rgb_to_hsla(theme_pal.warn);

        if let Some(gate) = orchestrator_runtime::pc_overlay::pending_confirmation() {
            return Some(
                h_flex()
                    .w_full()
                    .px_4()
                    .py_2()
                    .gap_2()
                    .items_center()
                    .justify_between()
                    .bg(warn_hsla.opacity(0.14))
                    .border_b_1()
                    .border_color(warn_hsla.opacity(0.32))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(fg)
                            .child(format!(
                                "{}: {}",
                                crate::i18n::tr(lang, "Confirm action", "Confirmar acción"),
                                gate.summary
                            )),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .gap_1p5()
                            .child(
                                Button::new("lv-banner-gate-approve")
                                    .xsmall()
                                    .primary()
                                    .label(crate::i18n::tr(lang, "Approve [Enter]", "Aprobar [Enter]"))
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        orchestrator_runtime::pc_overlay::approve_pending_confirmation();
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("lv-banner-gate-deny")
                                    .xsmall()
                                    .ghost()
                                    .label(crate::i18n::tr(lang, "Deny [Esc]", "Cancelar [Esc]"))
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        orchestrator_runtime::pc_overlay::deny_pending_confirmation();
                                        cx.notify();
                                    })),
                            ),
                    )
                    .into_any_element(),
            );
        }

        let ov = orchestrator_runtime::pc_overlay::load_state();
        if ov.paused_by_user || ov.aborted {
            let reason = ov
                .pause_reason
                .or(ov.abort_reason)
                .unwrap_or_else(|| {
                    crate::i18n::tr(lang, "Paused by user", "Pausado por el usuario").into()
                });
            return Some(
                h_flex()
                    .w_full()
                    .px_4()
                    .py_1p5()
                    .gap_2()
                    .items_center()
                    .justify_between()
                    .bg(warn_hsla.opacity(0.12))
                    .border_b_1()
                    .border_color(warn_hsla.opacity(0.28))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(fg)
                            .child(format!(
                                "Dive In · {reason}"
                            )),
                    )
                    .child(
                        Button::new("lv-banner-resume")
                            .xsmall()
                            .primary()
                            .label(crate::i18n::tr(lang, "Resume", "Reanudar"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.resume_dive_in_after_pause(cx);
                            })),
                    )
                    .into_any_element(),
            );
        }

        None
    }
}
