//! Integración GPUI de Voz en Vivo (Gemini Live 1 · OpenAI Realtime · Local $0) y Modo Dive In.
// cockpit-size: Live voice state, session lifecycle, event bridge, and action button share tightly coupled GPUI entity handles.

use super::*;
use orchestrator_runtime::live_voice::{
    self, LiveVoiceCommand, LiveVoiceConfig, LiveVoiceEvent, LiveVoiceHandle, LiveVoiceMode,
    LiveVoiceState,
};

pub(in crate::app) const LIVE_VOICE_WAVE_SVG: &[u8] = crate::duotone_icons::LIVE_VOICE_WAVE_DUOTONE_SVG;

pub(in crate::app) const COMPASS_STEER_SVG: &[u8] = crate::duotone_icons::COMPASS_DUOTONE_SVG;

pub(in crate::app) const SPEAKER_ON_SVG: &[u8] = crate::duotone_icons::SPEAKER_ON_DUOTONE_SVG;

pub(in crate::app) const SPEAKER_OFF_SVG: &[u8] = crate::duotone_icons::SPEAKER_OFF_DUOTONE_SVG;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum DiveFeedKind {
    UserSpeech,
    Dispatched,
    Status,
    Error,
}

#[derive(Debug, Clone)]
pub(in crate::app) struct DiveFeedEntry {
    pub kind: DiveFeedKind,
    pub text: String,
}

pub(in crate::app) struct LiveVoiceUiState {
    pub config: LiveVoiceConfig,
    pub state: LiveVoiceState,
    // Disconnected also describes startup and dismissing an error without a session.
    pub(super) session_ended: bool,
    pub dive_in_active: bool,
    /// Only `Some(tid)` when pinned to a specific thread (e.g. Desktop Pet).
    /// When `None`, Live Voice automatically follows `self.active_thread` across chat switches.
    pub pinned_thread: Option<ThreadId>,
    pub pending_dive_in: bool,
    pub pending_pinned_thread: Option<ThreadId>,
    pub last_context_sig: u64,
    pub mic_active: bool,
    pub speaker_muted: bool,
    pub collapsed: bool,
    pub started_at: Option<std::time::Instant>,
    pub handle: Option<LiveVoiceHandle>,
    pub event_task: Option<Task<()>>,
    pub timer_task: Option<Task<()>>,
    pub input_partial: String,
    pub audio_level: f32,
    pub dive_feed: std::collections::VecDeque<DiveFeedEntry>,
    pub dive_hud_window: Option<gpui::AnyWindowHandle>,
    pub input_transcript: String,
    pub output_transcript: String,
    pub input_turn_done: bool,
    pub output_turn_done: bool,
    pub notice: Option<String>,
    pub error: Option<String>,
    pub show_settings: bool,
    pub key_input: Entity<InputState>,
    pub openai_key_input: Entity<InputState>,
    pub ollama_url_input: Entity<InputState>,
    pub ollama_model_input: Entity<InputState>,
    pub whisper_model_input: Entity<InputState>,
    pub blackout_apps_input: Entity<InputState>,
}

impl LiveVoiceUiState {
    pub fn new(window: &mut Window, cx: &mut Context<AgentCockpitApp>) -> Self {
        let config = live_voice::load_config();
        let key_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(crate::i18n::t(
                    "Paste your Google AI Studio GEMINI_API_KEY (AIza…)",
                    "Pega tu GEMINI_API_KEY de Google AI Studio (AIza…)",
                ))
        });
        let openai_key_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(crate::i18n::t(
                    "Paste your OPENAI_API_KEY (sk-…)",
                    "Pega tu OPENAI_API_KEY (sk-…)",
                ))
        });
        let init_ollama_url = config.ollama_url.clone();
        let ollama_url_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx)
                .placeholder(live_voice::local_offline::default_ollama_url());
            st.set_value(init_ollama_url, window, cx);
            st
        });
        let init_ollama_model = config.ollama_model.clone();
        let ollama_model_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx).placeholder("qwen2.5:7b");
            st.set_value(init_ollama_model, window, cx);
            st
        });
        let init_whisper_model = config.whisper_model.clone();
        let whisper_model_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx).placeholder(crate::i18n::t(
                "Path to ggml-base.bin (optional)",
                "Ruta a ggml-base.bin (opcional)",
            ));
            st.set_value(init_whisper_model, window, cx);
            st
        });
        let init_blackout = config.privacy_blackout_apps.join(", ");
        let blackout_apps_input = cx.new(|cx| {
            let mut st = InputState::new(window, cx).placeholder(crate::i18n::t(
                "WhatsApp, My Bank, Private…",
                "WhatsApp, Mi Banco, Privado…",
            ));
            st.set_value(init_blackout, window, cx);
            st
        });
        Self {
            config,
            state: LiveVoiceState::Disconnected,
            session_ended: false,
            dive_in_active: false,
            pinned_thread: None,
            pending_dive_in: false,
            pending_pinned_thread: None,
            last_context_sig: 0,
            mic_active: false,
            speaker_muted: false,
            collapsed: false,
            started_at: None,
            handle: None,
            event_task: None,
            timer_task: None,
            input_partial: String::new(),
            audio_level: 0.0,
            dive_feed: std::collections::VecDeque::with_capacity(8),
            dive_hud_window: None,
            input_transcript: String::new(),
            output_transcript: String::new(),
            input_turn_done: false,
            output_turn_done: false,
            notice: None,
            error: None,
            show_settings: false,
            key_input,
            openai_key_input,
            ollama_url_input,
            ollama_model_input,
            whisper_model_input,
            blackout_apps_input,
        }
    }

    pub fn push_dive_feed(&mut self, kind: DiveFeedKind, text: impl Into<String>) {
        let clean = text.into().trim().to_string();
        if clean.is_empty() {
            return;
        }
        if self.dive_feed.back().is_some_and(|last| last.kind == kind && last.text == clean) {
            return;
        }
        if self.dive_feed.len() >= 6 {
            self.dive_feed.pop_front();
        }
        self.dive_feed.push_back(DiveFeedEntry { kind, text: clean });
    }

    pub fn is_active(&self) -> bool {
        self.handle.is_some()
            && !matches!(self.state, LiveVoiceState::Disconnected | LiveVoiceState::Error)
    }

    pub fn has_top_hud(&self) -> bool {
        self.handle.is_some() || self.error.is_some()
    }

    pub fn elapsed_label(&self) -> Option<String> {
        let secs = self.started_at?.elapsed().as_secs();
        Some(format!("{}:{:02}", secs / 60, secs % 60))
    }
}

impl AgentCockpitApp {
    pub(in crate::app) fn open_live_voice_modal(&mut self, cx: &mut Context<Self>) {
        self.live_voice.show_settings = true;
        self.active_modal = Some(ActiveModal::LiveVoice);
        cx.notify();
    }

    pub(in crate::app) fn toggle_live_voice(&mut self, cx: &mut Context<Self>) {
        let _ = self.toggle_live_voice_for_thread(None, cx);
    }

    /// Toggles clean conversational Live Voice (chat read + dispatch, no desktop takeover).
    /// Pass `Some(tid)` to pin to a Desktop Pet thread, or `None` to follow `self.active_thread`.
    /// Returns `true` if the setup modal was opened for missing credentials.
    pub(in crate::app) fn toggle_live_voice_for_thread(
        &mut self,
        pinned_thread: Option<ThreadId>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.live_voice.handle.is_some() {
            self.stop_live_voice(cx);
            return false;
        }
        if !live_voice::has_dive_in_credentials(&self.live_voice.config) {
            let (en, es) = live_voice::missing_credentials_notice(&self.live_voice.config);
            self.live_voice.pending_dive_in = false;
            self.live_voice.pending_pinned_thread = pinned_thread;
            self.live_voice.error = None;
            self.live_voice.notice = Some(crate::i18n::tr(self.ui_language, en, es).into());
            self.open_live_voice_modal(cx);
            return true;
        }
        self.start_live_voice_session(pinned_thread, false, true, cx);
        false
    }

    /// Toggles full Dive In Mode (desktop/browser control + chat read/dispatch + mic open immediately).
    /// Pass `Some(tid)` to pin to a Desktop Pet thread, or `None` to follow `self.active_thread`.
    /// Returns `true` if the setup modal was opened for missing credentials.
    pub(in crate::app) fn toggle_dive_in_for_thread(
        &mut self,
        pinned_thread: Option<ThreadId>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.live_voice.handle.is_some() && self.live_voice.dive_in_active {
            self.stop_live_voice(cx);
            return false;
        }
        if !live_voice::has_dive_in_credentials(&self.live_voice.config) {
            let (en, es) = live_voice::missing_credentials_notice(&self.live_voice.config);
            self.live_voice.pending_dive_in = true;
            self.live_voice.pending_pinned_thread = pinned_thread;
            self.live_voice.error = None;
            self.live_voice.notice = Some(crate::i18n::tr(self.ui_language, en, es).into());
            self.open_live_voice_modal(cx);
            return true;
        }
        if !self.pc_control {
            self.pc_control = true;
            self.persist_bridges();
            self.save_workspace_snapshot();
        }
        if !self.live_voice.config.voice_computer_control {
            self.live_voice.config.voice_computer_control = true;
            let _ = live_voice::save_config(&self.live_voice.config);
        }
        self.start_live_voice_session(pinned_thread, true, true, cx);
        false
    }

    pub(in crate::app) fn start_live_voice(&mut self, cx: &mut Context<Self>) {
        let want_dive = self.live_voice.pending_dive_in || self.live_voice.dive_in_active;
        let pinned = self
            .live_voice
            .pending_pinned_thread
            .take()
            .or(self.live_voice.pinned_thread);
        self.live_voice.pending_dive_in = false;
        if want_dive {
            if !self.pc_control {
                self.pc_control = true;
                self.persist_bridges();
                self.save_workspace_snapshot();
            }
            if !self.live_voice.config.voice_computer_control {
                self.live_voice.config.voice_computer_control = true;
                let _ = live_voice::save_config(&self.live_voice.config);
            }
        }
        self.start_live_voice_session(pinned, want_dive, true, cx);
    }

    pub(in crate::app) fn start_live_voice_session(
        &mut self,
        pinned_thread: Option<ThreadId>,
        dive_in: bool,
        auto_open_mic: bool,
        cx: &mut Context<Self>,
    ) {
        self.stop_live_voice(cx);
        self.live_voice.session_ended = false;
        self.live_voice.dive_in_active = dive_in;
        self.live_voice.pinned_thread = pinned_thread;
        self.live_voice.pending_dive_in = false;
        self.live_voice.pending_pinned_thread = None;
        let ctx = self.build_live_voice_context(pinned_thread, dive_in, auto_open_mic, cx);
        self.live_voice.last_context_sig = self.live_voice_context_signature(cx);
        let cfg = self.live_voice.config.clone();
        orchestrator_runtime::pc_overlay::set_guide_only(cfg.guide_only);
        orchestrator_runtime::pc_overlay::set_dry_run(cfg.dry_run);
        match live_voice::start_session(cfg.clone(), ctx) {
            Ok(handle) => {
                let rx = handle.events.clone();
                self.live_voice.mic_active = auto_open_mic || cfg.mode == LiveVoiceMode::Continuous;
                self.live_voice.speaker_muted = dive_in && cfg.dive_in_silent;
                self.live_voice.collapsed = false;
                self.live_voice.started_at = Some(std::time::Instant::now());
                self.live_voice.state = LiveVoiceState::Connecting;
                self.live_voice.error = None;
                self.live_voice.notice = None;
                self.live_voice.show_settings = false;
                if matches!(self.active_modal, Some(ActiveModal::LiveVoice | ActiveModal::ComputerControl)) {
                    self.active_modal = None;
                }
                self.live_voice.input_partial.clear();
                self.live_voice.audio_level = 0.0;
                self.live_voice.dive_feed.clear();
                self.live_voice.input_transcript.clear();
                self.live_voice.output_transcript.clear();
                self.live_voice.input_turn_done = false;
                self.live_voice.output_turn_done = false;
                self.live_voice.handle = Some(handle);
                if dive_in {
                    orchestrator_runtime::pc_overlay::set_dive_in_pet_hud(true);
                    self.open_dive_in_hud(cx);
                }
                orchestrator_runtime::ui_sounds::play(
                    orchestrator_runtime::ui_sounds::SoundCue::LiveVoiceStart,
                );
                orchestrator_runtime::ui_sounds::set_suppressed(true);
                self.live_voice.event_task = Some(cx.spawn(async move |weak, cx| {
                    while let Ok(ev) = rx.recv_async().await {
                        let ok = weak.update(cx, |this, cx| {
                            this.apply_live_voice_event(ev, cx);
                        });
                        if ok.is_err() {
                            break;
                        }
                    }
                }));
                self.live_voice.timer_task = Some(cx.spawn(async move |weak, cx| {
                    loop {
                        cx.background_executor().timer(Duration::from_secs(1)).await;
                        let keep = weak
                            .update(cx, |this, cx| {
                                if this.live_voice.handle.is_some() {
                                    let sig = this.live_voice_context_signature(cx);
                                    if sig != this.live_voice.last_context_sig {
                                        this.live_voice.last_context_sig = sig;
                                        this.sync_live_voice_context(cx);
                                    }
                                    cx.notify();
                                    true
                                } else {
                                    false
                                }
                            })
                            .unwrap_or(false);
                        if !keep {
                            break;
                        }
                    }
                }));
                cx.notify();
            }
            Err(err) => {
                self.live_voice.dive_in_active = false;
                self.live_voice.pinned_thread = None;
                self.live_voice.state = LiveVoiceState::Error;
                self.live_voice.error = Some(err);
                self.open_live_voice_modal(cx);
            }
        }
    }

    pub(in crate::app) fn stop_live_voice(&mut self, cx: &mut Context<Self>) {
        let was_active = self.live_voice.handle.is_some();
        let was_dive_in = self.live_voice.dive_in_active;
        self.live_voice.session_ended = was_active;
        self.live_voice.dive_in_active = false;
        self.live_voice.pinned_thread = None;
        if let Some(h) = self.live_voice.handle.take() {
            h.stop();
        }
        if was_dive_in {
            self.close_dive_in_hud(cx);
            orchestrator_runtime::pc_overlay::set_dive_in_pet_hud(false);
            orchestrator_runtime::pc_overlay::notify_stop_pc_control(false);
        }
        orchestrator_runtime::ui_sounds::set_suppressed(false);
        if was_active {
            orchestrator_runtime::ui_sounds::play(
                orchestrator_runtime::ui_sounds::SoundCue::LiveVoiceStop,
            );
        }
        self.live_voice.event_task = None;
        self.live_voice.timer_task = None;
        self.live_voice.started_at = None;
        self.live_voice.mic_active = false;
        self.live_voice.speaker_muted = false;
        self.live_voice.input_partial.clear();
        self.live_voice.audio_level = 0.0;
        self.live_voice.dive_feed.clear();
        self.live_voice.input_turn_done = false;
        self.live_voice.output_turn_done = false;
        self.live_voice.state = LiveVoiceState::Disconnected;
        cx.notify();
    }

    pub(in crate::app) fn resume_dive_in_after_pause(&mut self, cx: &mut Context<Self>) {
        orchestrator_runtime::pc_overlay::clear_pc_control_abort();
        orchestrator_runtime::pc_overlay::resume_pc_control();
        if let Some(ref h) = self.live_voice.handle {
            h.send(LiveVoiceCommand::ResumePcControl);
        }
        self.live_voice.notice = Some(
            crate::i18n::tr(self.ui_language, "Dive In resumed.", "Modo Dive In reanudado.").into(),
        );
        cx.notify();
    }

    fn apply_live_voice_event(&mut self, ev: LiveVoiceEvent, cx: &mut Context<Self>) {
        match ev {
            LiveVoiceEvent::StateChanged(st) => {
                self.live_voice.state = st;
                if matches!(st, LiveVoiceState::Listening) && !self.live_voice.output_transcript.is_empty() {
                    self.live_voice.output_turn_done = true;
                }
                if matches!(st, LiveVoiceState::Speaking) {
                    self.live_voice.input_turn_done = true;
                }
                if matches!(st, LiveVoiceState::Disconnected) {
                    orchestrator_runtime::ui_sounds::set_suppressed(false);
                    self.live_voice.session_ended = self.live_voice.handle.is_some();
                    if self.live_voice.dive_in_active {
                        self.close_dive_in_hud(cx);
                        orchestrator_runtime::pc_overlay::set_dive_in_pet_hud(false);
                    }
                    self.live_voice.dive_in_active = false;
                    self.live_voice.pinned_thread = None;
                    self.live_voice.handle = None;
                    self.live_voice.timer_task = None;
                    self.live_voice.started_at = None;
                    self.live_voice.mic_active = false;
                    self.live_voice.speaker_muted = false;
                    self.live_voice.input_partial.clear();
                    self.live_voice.audio_level = 0.0;
                }
            }
            LiveVoiceEvent::InputPartial(partial) => {
                self.live_voice.input_partial = partial;
            }
            LiveVoiceEvent::AudioLevel(level) => {
                if (self.live_voice.audio_level - level).abs() < 0.015 {
                    return;
                }
                self.live_voice.audio_level = level;
            }
            LiveVoiceEvent::ModelDownloadProgress { file, pct } => {
                let msg = format!("TinyASR · {file} ({pct}%)");
                self.live_voice.notice = Some(msg.clone());
                if pct == 0 || pct == 100 || pct % 25 == 0 {
                    self.live_voice.push_dive_feed(DiveFeedKind::Status, msg);
                }
            }
            LiveVoiceEvent::InputTranscript(txt) => {
                self.live_voice.input_partial.clear();
                if self.live_voice.input_turn_done {
                    self.live_voice.input_transcript.clear();
                    self.live_voice.input_turn_done = false;
                }
                self.live_voice.input_transcript =
                    append_live_transcript(&self.live_voice.input_transcript, &txt, 400);
                if self.live_voice.dive_in_active {
                    self.live_voice.push_dive_feed(DiveFeedKind::UserSpeech, txt);
                }
            }
            LiveVoiceEvent::OutputTranscript(txt) => {
                if self.live_voice.output_turn_done {
                    self.live_voice.output_transcript.clear();
                    self.live_voice.output_turn_done = false;
                }
                self.live_voice.output_transcript =
                    append_live_transcript(&self.live_voice.output_transcript, &txt, 2400);
            }
            LiveVoiceEvent::ToolDispatched { tool, summary } => {
                if tool == "dive_in_agent" {
                    self.tick_local_dispatch(cx);
                    self.sync_live_voice_context(cx);
                    self.live_voice.push_dive_feed(DiveFeedKind::Dispatched, summary.clone());
                    self.live_voice.notice = Some(crate::i18n::format_text!(
                        "Dive In → Agent: {summary}",
                        "Dive In → Agente: {summary}"
                    ));
                } else if tool == "dispatch_to_cockpit" {
                    self.tick_local_dispatch(cx);
                    self.sync_live_voice_context(cx);
                    self.live_voice.push_dive_feed(DiveFeedKind::Dispatched, summary.clone());
                    self.live_voice.notice = Some(crate::i18n::format_text!(
                        "Sent to chat: {summary}",
                        "Enviado al chat: {summary}"
                    ));
                } else if tool == "read_active_chat" {
                    self.live_voice.notice = Some(crate::i18n::format_text!(
                        "Reading chat: {summary}",
                        "Leyendo chat: {summary}"
                    ));
                } else {
                    self.live_voice.push_dive_feed(DiveFeedKind::Dispatched, summary.clone());
                    self.live_voice.notice = Some(crate::i18n::format_text!(
                        "Dive In: {summary}",
                        "Dive In: {summary}"
                    ));
                }
            }
            LiveVoiceEvent::Notice(msg) => {
                if self.live_voice.dive_in_active {
                    self.live_voice.push_dive_feed(DiveFeedKind::Status, msg.clone());
                }
                self.live_voice.notice = Some(msg);
            }
            LiveVoiceEvent::Error(err) => {
                orchestrator_runtime::ui_sounds::set_suppressed(false);
                if self.live_voice.dive_in_active {
                    self.close_dive_in_hud(cx);
                    orchestrator_runtime::pc_overlay::set_dive_in_pet_hud(false);
                }
                self.live_voice.dive_in_active = false;
                self.live_voice.pinned_thread = None;
                self.live_voice.error = Some(err);
                self.live_voice.handle = None;
                self.live_voice.timer_task = None;
                self.live_voice.started_at = None;
                self.live_voice.mic_active = false;
                self.live_voice.speaker_muted = false;
                self.live_voice.input_partial.clear();
                self.live_voice.audio_level = 0.0;
                self.live_voice.state = LiveVoiceState::Error;
            }
        }
        cx.notify();
    }

    pub(in crate::app) fn toggle_live_voice_mic(&mut self, cx: &mut Context<Self>) {
        let next = !self.live_voice.mic_active;
        self.live_voice.mic_active = next;
        if let Some(ref h) = self.live_voice.handle {
            h.send(LiveVoiceCommand::SetMicActive(next));
        }
        cx.notify();
    }

    pub(in crate::app) fn toggle_live_voice_speaker(&mut self, cx: &mut Context<Self>) {
        let next = !self.live_voice.speaker_muted;
        self.live_voice.speaker_muted = next;
        if self.live_voice.dive_in_active {
            self.live_voice.config.dive_in_silent = next;
            let _ = live_voice::save_config(&self.live_voice.config);
        }
        if let Some(ref h) = self.live_voice.handle {
            if self.live_voice.dive_in_active {
                h.send(LiveVoiceCommand::SetDiveInSilent(next));
            } else {
                h.send(LiveVoiceCommand::SetSpeakerMuted(next));
            }
        }
        cx.notify();
    }

    pub(in crate::app) fn toggle_live_voice_collapsed(&mut self, cx: &mut Context<Self>) {
        self.live_voice.collapsed = !self.live_voice.collapsed;
        cx.notify();
    }

    pub(in crate::app) fn toggle_live_voice_mode(&mut self, cx: &mut Context<Self>) {
        let next = match self.live_voice.config.mode {
            LiveVoiceMode::PushToTalk => LiveVoiceMode::Continuous,
            LiveVoiceMode::Continuous => LiveVoiceMode::PushToTalk,
        };
        self.live_voice.config.mode = next;
        self.live_voice.mic_active = next == LiveVoiceMode::Continuous;
        let _ = live_voice::save_config(&self.live_voice.config);
        if let Some(ref h) = self.live_voice.handle {
            h.send(LiveVoiceCommand::SetMode(next));
        }
        cx.notify();
    }

    pub(in crate::app) fn sync_live_voice_context(&self, cx: &gpui::App) {
        if let Some(ref h) = self.live_voice.handle {
            let ctx = self.build_live_voice_context(
                self.live_voice.pinned_thread,
                self.live_voice.dive_in_active,
                self.live_voice.mic_active,
                cx,
            );
            h.send(LiveVoiceCommand::UpdateContext(Box::new(ctx)));
        }
    }

    /// Botón unificado circular perfecto (26x26) en el composer cuando el input está vacío (inicia/cuelga Voz en Vivo).
    pub(in crate::app) fn render_unified_voice_action_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.live_voice.is_active();
        let lang = self.ui_language;
        let theme_pal = crate::theme::current_palette();
        let (btn_bg, btn_hover, icon_color) = if active {
            let ok_hsla = gpui::rgb_to_hsla(theme_pal.ok);
            (
                ok_hsla,
                gpui::Hsla { alpha: 0.86, ..ok_hsla },
                cx.theme().button_primary_foreground,
            )
        } else {
            (
                cx.theme().button_primary,
                cx.theme().button_primary_hover,
                cx.theme().button_primary_foreground,
            )
        };
        let tip: String = if active {
            crate::i18n::tr(
                lang,
                "Live Voice active\nClick to hang up · Type above to send directly to chat",
                "Voz en Vivo activa\nClic para colgar · Escribe arriba para enviar por chat",
            )
            .into()
        } else {
            crate::i18n::tr(
                lang,
                "Live Voice\nClick to talk live · Type above to send by chat",
                "Voz en Vivo\nClic para hablar en vivo · Escribe arriba para enviar por chat",
            )
            .into()
        };

        div()
            .id("comp-action-voice")
            .map(|b| cockpit_button::keyboard_button(b, if active {
                crate::i18n::tr(lang, "End Live Voice", "Finalizar Voz en Vivo")
            } else {
                crate::i18n::tr(lang, "Start Live Voice", "Iniciar Voz en Vivo")
            }))
            .flex_shrink_0()
            .size(crate::readability::ui_px(26.))
            .rounded_full()
            .bg(btn_bg)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |s| s.bg(btn_hover))
            .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_live_voice(cx);
            }))
            .child(
                Icon::empty()
                    .data(LIVE_VOICE_WAVE_SVG)
                    .size(crate::readability::ui_px(14.))
                    .text_color(icon_color),
            )
    }
}

fn append_live_transcript(existing: &str, delta: &str, max_chars: usize) -> String {
    if delta.is_empty() {
        return existing.to_string();
    }
    let no_space_before = delta
        .chars()
        .next()
        .is_some_and(|c| c.is_whitespace() || matches!(c, '.' | ',' | '!' | '?' | ';' | ':' | ')' | ']' | '\'' | '"'));
    let no_space_after = existing
        .chars()
        .last()
        .is_some_and(|c| c.is_whitespace() || matches!(c, '¡' | '¿' | '(' | '[' | '\'' | '"'));
    let mut combined = if existing.is_empty() || no_space_before || no_space_after {
        format!("{existing}{delta}")
    } else {
        format!("{existing} {delta}")
    };
    let total = combined.chars().count();
    if total > max_chars {
        let skip = total - max_chars;
        if let Some((byte_ix, _)) = combined.char_indices().nth(skip) {
            combined = combined[byte_ix..].trim_start().to_string();
        }
    }
    combined
}
