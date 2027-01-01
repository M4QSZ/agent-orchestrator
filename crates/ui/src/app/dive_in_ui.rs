//! Estado y ciclo de vida dedicados exclusivamente a **Modo Dive In** (TinyASR local `$0`, silencioso).
//!
//! Totalmente desacoplado de Voz en Vivo conversacional (`live_voice_ui.rs`):
//! - Nunca abre ni levanta la caja/cajón de llamada sobre el compositor del chat.
//! - Nunca requiere API keys de Google Live ni OpenAI (usa TinyASR ES+EN `$0` automáticamente).
//! - Solo muestra el HUD flotante superior-centro con la mascota y el feed ascendente.

use super::*;
use orchestrator_runtime::live_voice::{
    self, LiveVoiceCommand, LiveVoiceEvent, LiveVoiceHandle, LiveVoiceState,
};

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

pub(in crate::app) struct DiveInUiState {
    pub state: LiveVoiceState,
    pub pinned_thread: Option<ThreadId>,
    pub last_context_sig: u64,
    pub mic_active: bool,
    pub audio_level: f32,
    pub input_partial: String,
    pub feed: std::collections::VecDeque<DiveFeedEntry>,
    pub hud_window: Option<gpui::AnyWindowHandle>,
    pub handle: Option<LiveVoiceHandle>,
    pub event_task: Option<Task<()>>,
    pub timer_task: Option<Task<()>>,
    pub notice: Option<String>,
    pub error: Option<String>,
}

impl DiveInUiState {
    pub fn new() -> Self {
        Self {
            state: LiveVoiceState::Disconnected,
            pinned_thread: None,
            last_context_sig: 0,
            mic_active: false,
            audio_level: 0.0,
            input_partial: String::new(),
            feed: std::collections::VecDeque::with_capacity(8),
            hud_window: None,
            handle: None,
            event_task: None,
            timer_task: None,
            notice: None,
            error: None,
        }
    }

    pub fn push_feed(&mut self, kind: DiveFeedKind, text: impl Into<String>) {
        let clean = text.into().trim().to_string();
        if clean.is_empty() {
            return;
        }
        if self.feed.back().is_some_and(|last| last.kind == kind && last.text == clean) {
            return;
        }
        if self.feed.len() >= 6 {
            self.feed.pop_front();
        }
        self.feed.push_back(DiveFeedEntry { kind, text: clean });
    }

    pub fn is_active(&self) -> bool {
        self.handle.is_some()
            && !matches!(self.state, LiveVoiceState::Disconnected | LiveVoiceState::Error)
    }

    pub fn is_hud_alive(&self) -> bool {
        self.handle.is_some() || self.error.is_some()
    }
}

impl AgentCockpitApp {
    /// Activa o detiene Modo Dive In (TinyASR `$0` local + reflejos `<10ms` + agente activo, silencioso).
    /// Jamás abre la barra conversacional del compositor ni pide claves de Google Live.
    pub(in crate::app) fn toggle_dive_in_for_thread(
        &mut self,
        pinned_thread: Option<ThreadId>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.dive_in.handle.is_some() || self.dive_in.error.is_some() {
            self.stop_dive_in(cx);
            return false;
        }
        if !self.pc_control {
            self.pc_control = true;
            self.persist_bridges();
            self.save_workspace_snapshot();
        }
        // Automatic Skydive defaults: local TinyASR $0, silent, fast reflexes, active chat agent.
        let cfg = &mut self.live_voice.config;
        let dirty = !cfg.voice_computer_control
            || !cfg.dive_in_use_tiny_asr
            || !cfg.dive_in_silent
            || !cfg.dive_in_delegate_to_agent
            || !cfg.voice_fast_reflexes;
        cfg.voice_computer_control = true;
        cfg.dive_in_use_tiny_asr = true;
        cfg.dive_in_silent = true;
        cfg.dive_in_delegate_to_agent = true;
        cfg.voice_fast_reflexes = true;
        if dirty {
            let _ = live_voice::save_config(cfg);
        }
        self.start_dive_in_session(pinned_thread, cx);
        false
    }

    pub(in crate::app) fn start_dive_in_session(
        &mut self,
        pinned_thread: Option<ThreadId>,
        cx: &mut Context<Self>,
    ) {
        self.stop_dive_in(cx);
        if self.live_voice.handle.is_some() {
            self.stop_live_voice(cx);
        }
        self.dive_in.pinned_thread = pinned_thread;
        let ctx = self.build_live_voice_context(pinned_thread, true, true, cx);
        self.dive_in.last_context_sig = self.live_voice_context_signature(pinned_thread, cx);
        let cfg = self.live_voice.config.clone();
        orchestrator_runtime::pc_overlay::set_guide_only(cfg.guide_only);
        orchestrator_runtime::pc_overlay::set_dry_run(cfg.dry_run);
        match live_voice::start_session(cfg, ctx) {
            Ok(handle) => {
                let rx = handle.events.clone();
                self.dive_in.mic_active = true;
                self.dive_in.state = LiveVoiceState::Connecting;
                self.dive_in.error = None;
                self.dive_in.notice = None;
                self.dive_in.input_partial.clear();
                self.dive_in.audio_level = 0.0;
                self.dive_in.feed.clear();
                self.dive_in.handle = Some(handle);
                if matches!(self.active_modal, Some(ActiveModal::ComputerControl)) {
                    self.active_modal = None;
                }
                let (sx, sy, sw, sh) = orchestrator_runtime::pc_control::screen_bounds();
                let (cx_pos, cy_pos) = orchestrator_runtime::pc_control::cursor_position()
                    .unwrap_or((sx + sw / 2, sy + sh / 2));
                orchestrator_runtime::pc_overlay::activate_dive_in_presence(
                    cx_pos,
                    cy_pos,
                    crate::i18n::tr(self.ui_language, "Dive In · Listening", "Dive In · Escuchando"),
                );
                self.open_dive_in_hud(cx);
                orchestrator_runtime::ui_sounds::play(
                    orchestrator_runtime::ui_sounds::SoundCue::LiveVoiceStart,
                );
                self.dive_in.event_task = Some(cx.spawn(async move |weak, cx| {
                    while let Ok(ev) = rx.recv_async().await {
                        let ok = weak.update(cx, |this, cx| {
                            this.apply_dive_in_event(ev, cx);
                        });
                        if ok.is_err() {
                            break;
                        }
                    }
                }));
                self.dive_in.timer_task = Some(cx.spawn(async move |weak, cx| {
                    loop {
                        cx.background_executor().timer(Duration::from_secs(1)).await;
                        let keep = weak
                            .update(cx, |this, cx| {
                                if this.dive_in.handle.is_some() {
                                    let sig = this.live_voice_context_signature(
                                        this.dive_in.pinned_thread,
                                        cx,
                                    );
                                    if sig != this.dive_in.last_context_sig {
                                        this.dive_in.last_context_sig = sig;
                                        this.sync_dive_in_context(cx);
                                    }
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
                self.dive_in.state = LiveVoiceState::Error;
                self.dive_in.error = Some(err.clone());
                self.dive_in.push_feed(DiveFeedKind::Error, err.clone());
                self.computer_control_notice = Some(err);
                self.open_dive_in_hud(cx);
                cx.notify();
            }
        }
    }

    pub(in crate::app) fn stop_dive_in(&mut self, cx: &mut Context<Self>) {
        let was_active = self.dive_in.handle.is_some();
        self.dive_in.pinned_thread = None;
        if let Some(h) = self.dive_in.handle.take() {
            h.stop();
        }
        self.close_dive_in_hud(cx);
        orchestrator_runtime::pc_overlay::set_dive_in_pet_hud(false);
        if was_active {
            orchestrator_runtime::pc_overlay::notify_stop_pc_control(false);
            orchestrator_runtime::ui_sounds::play(
                orchestrator_runtime::ui_sounds::SoundCue::LiveVoiceStop,
            );
        }
        self.dive_in.event_task = None;
        self.dive_in.timer_task = None;
        self.dive_in.mic_active = false;
        self.dive_in.input_partial.clear();
        self.dive_in.audio_level = 0.0;
        self.dive_in.feed.clear();
        self.dive_in.notice = None;
        self.dive_in.error = None;
        self.dive_in.state = LiveVoiceState::Disconnected;
        cx.notify();
    }

    pub(in crate::app) fn toggle_dive_in_mic(&mut self, cx: &mut Context<Self>) {
        let next = !self.dive_in.mic_active;
        self.dive_in.mic_active = next;
        if let Some(ref h) = self.dive_in.handle {
            h.send(LiveVoiceCommand::SetMicActive(next));
        }
        cx.notify();
    }

    pub(in crate::app) fn resume_dive_in_after_pause(&mut self, cx: &mut Context<Self>) {
        orchestrator_runtime::pc_overlay::clear_pc_control_abort();
        orchestrator_runtime::pc_overlay::resume_pc_control();
        if let Some(ref h) = self.dive_in.handle {
            h.send(LiveVoiceCommand::ResumePcControl);
        }
        let msg = crate::i18n::tr(self.ui_language, "Dive In resumed.", "Dive In reanudado.");
        self.dive_in.notice = Some(msg.into());
        self.dive_in.push_feed(DiveFeedKind::Status, msg);
        cx.notify();
    }

    pub(in crate::app) fn sync_dive_in_context(&self, cx: &gpui::App) {
        if let Some(ref h) = self.dive_in.handle {
            let ctx = self.build_live_voice_context(
                self.dive_in.pinned_thread,
                true,
                self.dive_in.mic_active,
                cx,
            );
            h.send(LiveVoiceCommand::UpdateContext(Box::new(ctx)));
        }
    }

    fn record_dive_in_chat_log(&mut self, is_user: bool, text: &str, is_error: bool) {
        let clean = text.trim();
        if clean.is_empty() {
            return;
        }
        let target_tid = self
            .dive_in
            .pinned_thread
            .or(self.active_thread)
            .or_else(|| self.threads.iter().find(|t| t.is_assistant_bot).map(|t| t.id));
        let Some(tid) = target_tid else { return };
        let Some(t_ix) = self.threads.iter().position(|t| t.id == tid) else { return };
        let next_id = self.next_turn_uid;
        let cwd = self.threads[t_ix].working_dir.clone();
        let kind = self.threads[t_ix].last_kind;
        if !is_user
            && let Some(last) = self.threads[t_ix].turns.last_mut()
            && !last.is_user
            && last.model_label == "Dive In"
        {
            if last.markdown_text.lines().last().is_some_and(|l| l.trim_start_matches("- ").trim() == clean) {
                return;
            }
            if !last.markdown_text.is_empty() {
                last.markdown_text.push('\n');
            }
            last.markdown_text.push_str(&format!("- {clean}"));
            if is_error {
                last.error_text = Some(clean.to_string());
                last.status = AgentStatus::Error;
            }
            last.frozen_markdown = None;
            last.markdown_state = None;
            self.save_workspace_snapshot();
            return;
        }
        self.next_turn_uid = self.next_turn_uid.saturating_add(1);
        self.threads[t_ix].turns.push(ChatTurn {
            id: next_id,
            is_user,
            user_text: if is_user { format!("[Dive In] {clean}") } else { String::new() },
            attachments: Vec::new(),
            kind,
            model_label: "Dive In".into(),
            working_dir: cwd,
            status: if is_error { AgentStatus::Error } else { AgentStatus::Completed },
            status_reason: None,
            thinking_text: String::new(),
            show_thinking: false,
            analyzed_files: Vec::new(),
            show_analyzed: false,
            modified_files: Vec::new(),
            show_diffs: false,
            markdown_text: if is_user { String::new() } else { format!("- {clean}") },
            frozen_markdown: None,
            markdown_state: None,
            ansi_parser: None,
            ansi_lines: Vec::new(),
            show_raw: false,
            tools: Vec::new(),
            process_logs: Vec::new(),
            show_tools: false,
            usage: UsageTotals::default(),
            error_text: is_error.then(|| clean.to_string()),
            cached_image_paths: Vec::new(),
            task_plan: None,
            show_tasks: false,
            compacted_note: None,
            starred: false,
        });
        self.save_workspace_snapshot();
    }

    fn apply_dive_in_event(&mut self, ev: LiveVoiceEvent, cx: &mut Context<Self>) {
        match ev {
            LiveVoiceEvent::StateChanged(st) => {
                self.dive_in.state = st;
                if matches!(st, LiveVoiceState::Disconnected) {
                    self.dive_in.handle = None;
                    self.dive_in.timer_task = None;
                    self.dive_in.mic_active = false;
                    self.dive_in.input_partial.clear();
                    self.dive_in.audio_level = 0.0;
                    if self.dive_in.error.is_none() {
                        self.close_dive_in_hud(cx);
                        orchestrator_runtime::pc_overlay::set_dive_in_pet_hud(false);
                    }
                }
            }
            LiveVoiceEvent::InputPartial(partial) => {
                self.dive_in.input_partial = partial;
            }
            LiveVoiceEvent::AudioLevel(level) => {
                if (self.dive_in.audio_level - level).abs() < 0.015 {
                    return;
                }
                self.dive_in.audio_level = level;
            }
            LiveVoiceEvent::ModelDownloadProgress { file, pct } => {
                let msg = format!("TinyASR · {file} ({pct}%)");
                self.dive_in.notice = Some(msg.clone());
                if pct == 0 || pct == 100 || pct % 25 == 0 {
                    self.dive_in.push_feed(DiveFeedKind::Status, msg);
                }
            }
            LiveVoiceEvent::InputTranscript(txt) => {
                self.dive_in.input_partial.clear();
                self.dive_in.push_feed(DiveFeedKind::UserSpeech, txt.clone());
                self.record_dive_in_chat_log(true, &txt, false);
            }
            LiveVoiceEvent::OutputTranscript(_) => {}
            LiveVoiceEvent::ToolDispatched { tool, summary } => {
                let is_chat_agent = tool == "dive_in_agent" || tool == "dispatch_to_cockpit";
                if is_chat_agent {
                    self.tick_local_dispatch(cx);
                    self.sync_dive_in_context(cx);
                } else {
                    self.record_dive_in_chat_log(false, &summary, false);
                }
                self.dive_in.push_feed(DiveFeedKind::Dispatched, summary.clone());
                self.dive_in.notice = Some(summary);
            }
            LiveVoiceEvent::Notice(msg) => {
                self.dive_in.push_feed(DiveFeedKind::Status, msg.clone());
                self.dive_in.notice = Some(msg.clone());
                if !msg.starts_with("TinyASR ·") {
                    self.record_dive_in_chat_log(false, &msg, false);
                }
            }
            LiveVoiceEvent::Error(err) => {
                self.dive_in.handle = None;
                self.dive_in.timer_task = None;
                self.dive_in.mic_active = false;
                self.dive_in.input_partial.clear();
                self.dive_in.audio_level = 0.0;
                self.dive_in.state = LiveVoiceState::Error;
                self.dive_in.error = Some(err.clone());
                self.dive_in.push_feed(DiveFeedKind::Error, err.clone());
                self.record_dive_in_chat_log(false, &err, true);
                self.computer_control_notice = Some(err);
                orchestrator_runtime::pc_overlay::set_dive_in_pet_hud(false);
            }
        }
        cx.notify();
    }
}
