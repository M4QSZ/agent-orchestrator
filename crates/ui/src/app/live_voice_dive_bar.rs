//! Constructor de contexto en vivo del chat para Voz en Vivo y Modo Dive In
//! (`read_active_chat`, `dispatch_to_cockpit`, órdenes Dive In) y nombre legible de motor.

use super::*;
use orchestrator_runtime::live_voice::{LiveChatTurn, LiveVoiceBackend, LiveVoiceContext};

pub(super) fn backend_display_name(backend: LiveVoiceBackend, lang: crate::i18n::UiLanguage) -> &'static str {
    match backend {
        LiveVoiceBackend::GeminiLive | LiveVoiceBackend::TinyAsr => "Gemini Live",
        LiveVoiceBackend::OpenAiRealtime => "OpenAI Realtime",
        LiveVoiceBackend::LocalOffline => crate::i18n::tr(lang, "Local Offline", "Local Offline"),
    }
}

impl AgentCockpitApp {
    /// Construye el snapshot vivo del hilo objetivo (título, borrador y últimos 8 turnos en memoria).
    pub(in crate::app) fn build_live_voice_context(
        &self,
        pinned_thread: Option<ThreadId>,
        dive_in: bool,
        auto_open_mic: bool,
        cx: &gpui::App,
    ) -> LiveVoiceContext {
        let eff_tid = pinned_thread.or(self.active_thread);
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
            pc_control_enabled: dive_in,
            auto_open_mic,
            active_thread_running: thread.is_some_and(|t| t.is_running()),
            composer_draft,
            recent_turns,
        }
    }

    /// Cheap fingerprint of active thread + live draft + latest turn length so the 1s timer
    /// pushes fresh context only when something actually changed.
    pub(super) fn live_voice_context_signature(
        &self,
        pinned_thread: Option<ThreadId>,
        cx: &gpui::App,
    ) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let eff_tid = pinned_thread.or(self.active_thread);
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
}
