//! Orquestación opt-in de chats desde mascotas + reportes resumidos sin mezclar hilos ajenos.

#[path = "managed_state.rs"]
mod managed_state;

use orchestrator_runtime::offload::{LocalChatAction, LocalDispatchRequest};
use orchestrator_runtime::ui_sounds::{self, SoundCue};

use crate::app::*;
pub(in crate::app) use managed_state::{MAX_MANAGED_PER_BOT, PET_REPORT_STATUS_HINT};
use managed_state::{BatchCompletion, PetManagedChats, build_batch_summary_prompt};

pub(in crate::app) fn is_managed_child(cx: &gpui::App, tid: ThreadId) -> bool {
    cx.try_global::<PetManagedChats>()
        .is_some_and(|m| m.is_managed(tid))
}

pub(super) fn notice_for_pet(cx: &gpui::App, bot_tid: ThreadId) -> Option<String> {
    cx.try_global::<PetManagedChats>()
        .and_then(|m| m.notice_for(bot_tid).map(str::to_owned))
}

pub(in crate::app) fn clear_pet_notice(cx: &mut gpui::App, bot_tid: ThreadId) {
    if cx.has_global::<PetManagedChats>() {
        cx.global_mut::<PetManagedChats>().clear_notice(bot_tid);
    }
}

impl AgentCockpitApp {
    pub(in crate::app) fn bot_profile_id_for_thread(&self, tid: ThreadId) -> Option<u64> {
        self.bot_for_thread(tid).map(|b| b.profile_id)
    }

    pub(in crate::app) fn play_pet_cue_for_thread(
        &self,
        bot_tid: ThreadId,
        cue: SoundCue,
        focused_and_active: bool,
    ) -> bool {
        let profile_id = self.bot_profile_id_for_thread(bot_tid).unwrap_or(0);
        ui_sounds::play_pet_for_event(cue, profile_id, focused_and_active)
    }

    /// Si el hilo es un bot/mascota, reproduce su cue propio (`PetReportReady` / `PetNeedsAttention`)
    /// con pitch estable por `profile_id` y devuelve `Some(played)` para evitar sonido duplicado.
    pub(in crate::app) fn notify_pet_turn_outcome(
        &self,
        thread_id: ThreadId,
        is_error: bool,
        focused_and_active: bool,
    ) -> Option<bool> {
        let bot = self.bot_for_thread(thread_id)?;
        let cue = if is_error {
            SoundCue::PetNeedsAttention
        } else {
            SoundCue::PetReportReady
        };
        Some(ui_sounds::play_pet_for_event(
            cue,
            bot.profile_id,
            focused_and_active,
        ))
    }

    /// Devuelve el `profile_id` de una mascota abierta si hay que avisar con `PetNeedsAttention`.
    pub(in crate::app) fn active_pet_profile_for_approval(&self) -> Option<u64> {
        let bot_tid = self
            .desktop_pets
            .iter()
            .find_map(|(tid, b)| b.view.upgrade().map(|_| *tid))?;
        self.bot_profile_id_for_thread(bot_tid)
    }

    /// Valida límites de aislamiento y procesa `Steer`/`Stop` locales desde mascotas o coordinadores.
    /// Devuelve `true` si la solicitud ya fue consumida o bloqueada y no debe seguir a `Dispatch`.
    pub(in crate::app) fn prehandle_local_chat_request(
        &mut self,
        req: &LocalDispatchRequest,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(owner_bot) = req.owner_bot_thread {
            let targets_bot = req.thread_id == owner_bot
                || self
                    .threads
                    .iter()
                    .any(|t| t.id == req.thread_id && t.is_assistant_bot);
            if targets_bot {
                return true;
            }
        }
        match req.action {
            LocalChatAction::Steer => {
                if self
                    .threads
                    .iter()
                    .any(|t| t.id == req.thread_id && !t.is_trashed() && !t.is_assistant_bot)
                {
                    self.push_steer_chat_bubble(
                        req.thread_id,
                        req.prompt.clone(),
                        Vec::new(),
                        false,
                        cx,
                    );
                    if let Some(bot_tid) = req.owner_bot_thread {
                        self.play_pet_cue_for_thread(bot_tid, SoundCue::PetDispatched, false);
                    }
                }
                true
            }
            LocalChatAction::Stop => {
                if let Some(th) = self
                    .threads
                    .iter_mut()
                    .find(|t| t.id == req.thread_id && !t.is_trashed() && !t.is_assistant_bot)
                {
                    th.queue_paused = true;
                    if let Some(run) = th.active_run_id {
                        self.orchestrator.stop_agent(run);
                    }
                    self.save_workspace_snapshot();
                    if let Some(bot_tid) = req.owner_bot_thread {
                        self.play_pet_cue_for_thread(bot_tid, SoundCue::PetDispatched, false);
                    }
                    cx.notify();
                }
                true
            }
            LocalChatAction::Dispatch => {
                if let Some(owner_bot) = req.owner_bot_thread {
                    let active = cx
                        .try_global::<PetManagedChats>()
                        .map_or(0, |m| m.running_count_for_bot(owner_bot));
                    if active >= MAX_MANAGED_PER_BOT {
                        let msg = crate::i18n::t(
                            "Limit reached (4 parallel managed chats).",
                            "Límite alcanzado (4 chats gestionados en paralelo).",
                        );
                        cx.default_global::<PetManagedChats>()
                            .set_notice(owner_bot, msg.into());
                        self.play_pet_cue_for_thread(owner_bot, SoundCue::PetNeedsAttention, false);
                        cx.notify();
                        return true;
                    }
                }
                false
            }
        }
    }

    /// Registra la propiedad efímera de un chat recién despachado por una mascota y dispara `PetDispatched`.
    pub(in crate::app) fn record_pet_managed_dispatch(
        &mut self,
        req: &LocalDispatchRequest,
        cx: &mut Context<Self>,
    ) {
        let Some(owner_bot) = req.owner_bot_thread else {
            return;
        };
        let (title, project) = self
            .threads
            .iter()
            .find(|t| t.id == req.thread_id)
            .map(|t| (t.title.clone(), t.working_dir.display().to_string()))
            .unwrap_or_else(|| {
                (
                    req.title.clone().unwrap_or_else(|| "Chat".into()),
                    req.project.clone().unwrap_or_default(),
                )
            });
        let batch_id = req
            .batch_id
            .clone()
            .unwrap_or_else(|| format!("single-{}", req.id));
        let mgr = cx.default_global::<PetManagedChats>();
        mgr.register(req.thread_id, owner_bot, batch_id, title.clone(), project);
        let english = matches!(self.ui_language, crate::i18n::UiLanguage::En);
        let notice = if english {
            format!("Dispatched: {title}")
        } else {
            format!("Enviado: {title}")
        };
        mgr.set_notice(owner_bot, notice);
        self.play_pet_cue_for_thread(owner_bot, SoundCue::PetDispatched, false);
    }

    /// Al terminar/fallar un chat hijo delegado por una mascota:
    /// 1) Actualiza el aviso `$0` al instante en la mascota.
    /// 2) Cuando termina TODO el lote, desacopla los hijos y encola 1 reporte ejecutivo resumido.
    pub(in crate::app) fn on_managed_thread_finished(
        &mut self,
        thread_id: ThreadId,
        turn_ix: usize,
        is_error: bool,
        error_hint: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        if !is_managed_child(cx, thread_id) {
            return;
        }
        let (summary_line, modified_files) = self
            .threads
            .iter()
            .find(|t| t.id == thread_id)
            .and_then(|th| th.turns.get(turn_ix))
            .map(|turn| {
                let line = error_hint
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| clip_chars(s, 180))
                    .or_else(|| {
                        turn.markdown_text
                            .lines()
                            .map(|l| l.trim().trim_start_matches(['#', '-', '*', '>', '`', ' ']))
                            .find(|l| !l.is_empty())
                            .map(|l| clip_chars(l, 180))
                    })
                    .unwrap_or_default();
                let files: Vec<String> = turn
                    .modified_files
                    .iter()
                    .map(|f| f.path.clone())
                    .take(8)
                    .collect();
                (line, files)
            })
            .unwrap_or_else(|| (error_hint.unwrap_or_default().to_owned(), Vec::new()));

        let completion = cx.default_global::<PetManagedChats>().mark_finished(
            thread_id,
            is_error,
            summary_line,
            modified_files,
        );
        let Some(completion) = completion else {
            return;
        };
        let english = matches!(self.ui_language, crate::i18n::UiLanguage::En);
        match completion {
            BatchCompletion::Partial {
                owner_bot_thread,
                done,
                total,
                child_title,
                is_error,
            } => {
                let msg = if is_error {
                    if english {
                        format!("Error in {child_title} ({done}/{total})")
                    } else {
                        format!("Error en {child_title} ({done}/{total})")
                    }
                } else if english {
                    format!("Done {done}/{total}: {child_title}")
                } else {
                    format!("Listo {done}/{total}: {child_title}")
                };
                cx.default_global::<PetManagedChats>()
                    .set_notice(owner_bot_thread, msg);
                if is_error {
                    self.play_pet_cue_for_thread(
                        owner_bot_thread,
                        SoundCue::PetNeedsAttention,
                        false,
                    );
                }
                cx.notify();
            }
            BatchCompletion::Ready {
                owner_bot_thread,
                entries,
            } => {
                let any_err = entries.iter().any(|e| e.is_error);
                let count = entries.len();
                let instant_notice = if any_err {
                    if english {
                        format!("{count} managed chat(s) finished (with errors) — summarizing…")
                    } else {
                        format!("{count} chat(s) delegados terminaron (con errores) — resumiendo…")
                    }
                } else if english {
                    format!("{count} managed chat(s) done — summarizing…")
                } else {
                    format!("{count} chat(s) delegados listos — resumiendo…")
                };
                cx.default_global::<PetManagedChats>()
                    .set_notice(owner_bot_thread, instant_notice);

                let prompt = build_batch_summary_prompt(&entries, english);
                if !self.enqueue_pet_summary_turn(owner_bot_thread, prompt, cx) {
                    let cue = if any_err {
                        SoundCue::PetNeedsAttention
                    } else {
                        SoundCue::PetReportReady
                    };
                    self.play_pet_cue_for_thread(owner_bot_thread, cue, false);
                }
                cx.notify();
            }
        }
    }

    fn enqueue_pet_summary_turn(
        &mut self,
        bot_tid: ThreadId,
        prompt: String,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.bot_for_thread(bot_tid).is_some_and(|b| b.enabled) {
            return false;
        }
        let models = self.available_models();
        let Some(th) = self
            .threads
            .iter_mut()
            .find(|t| t.id == bot_tid && !t.is_trashed() && !t.archived)
        else {
            return false;
        };
        let Some(model) = th.model_index(&models).and_then(|ix| models.get(ix)) else {
            return false;
        };
        let enqueue = th.should_enqueue_message();
        th.queued_prompts.push(QueuedPrompt {
            text: prompt,
            attachments: Vec::new(),
            model_kind: model.kind,
            model_id: model.id.clone(),
            model_label: model.label.to_string(),
            effort: Some("low"),
            routing_reason: Some(PET_REPORT_STATUS_HINT.into()),
        });
        if !enqueue {
            self.pop_and_run_next_queued(bot_tid, cx);
        }
        self.save_workspace_snapshot();
        true
    }
}
