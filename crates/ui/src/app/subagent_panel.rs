//! Panel lateral de inspección detallada de subagentes delegados.

use crate::readability::ui_px;
use super::*;

mod files;
mod labels;
mod names;
pub(in crate::app) use names::activity_id as subagent_activity_id;
mod panel;
mod retention;
#[cfg(test)]
mod tests;

pub(in crate::app) use labels::{
    compact_subagent_model_label,
    dedup_subagent_files,
    normalize_subagent_rel_path,
};
pub(in crate::app) use retention::{
    SUBAGENT_RETENTION_USER_TURNS,
    collect_expired_subagent_runs,
};

impl AgentCockpitApp {
    pub(in crate::app) fn submit_subagent_steer_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let raw = self.subagent_steer_input.read(cx).value().to_string();
        let text = raw.trim().to_string();
        if text.is_empty() {
            return;
        }
        let Some(session) = self.active_subagent_session().cloned() else {
            return;
        };
        let running = !matches!(session.status.as_str(), "Listo" | "Interrumpido" | "Error");
        self.subagent_steer_input.update(cx, |s, cx| {
            s.set_value(String::new(), window, cx);
        });
        if running {
            match orchestrator_runtime::coordination::send_subagent_steer(
                &session.run_id,
                "user",
                &text,
            ) {
                Ok(entry) => {
                    self.subagent_steers
                        .entry(session.run_id.clone())
                        .or_default()
                        .push(entry);
                    cx.notify();
                }
                Err(err) => {
                    self.prompt_opt_notice = Some(format!(
                        "No se pudo enviar guía al subagente: {err}"
                    ));
                    cx.notify();
                }
            }
        } else {
            let sub_kind = Self::subagent_engine_kind(&session.engine, &session.model);
            let short_model = compact_subagent_model_label(sub_kind, &session.model);
            let follow_up = format!("[Seguimiento · Subagente {short_model}]: {text}");
            self.prompt_input.update(cx, |s, cx| {
                s.set_value(follow_up, window, cx);
            });
            self.submit_prompt(false, window, cx);
        }
    }

    pub(in crate::app) fn has_other_right_panel_open(&self) -> bool {
        self.right_panel_menu_open
            || self.right_panel_terminal_open
            || self.right_panel_preview_open
            || self.right_panel_roblox_open
            || self.right_panel_changes_open
            || self.right_panel_media_open
    }

    pub(in crate::app) fn active_subagent_session(
        &self,
    ) -> Option<&orchestrator_runtime::coordination::ActiveSession> {
        if self.project_hub_dir.is_some() {
            return None;
        }
        let active_tid = self.active_thread?.to_string();
        let run_id = self.subagent_view.as_deref()?;
        let session = self.subagent_cache.get(run_id)?;
        (session.thread_id == active_tid).then_some(session)
    }

    pub(in crate::app) fn set_active_subagent_view(&mut self, run_id: Option<String>) {
        self.subagent_view = run_id.clone();
        if let Some(tid) = self.active_thread {
            match run_id {
                Some(rid) => {
                    self.subagent_views.insert(tid, rid);
                }
                None => {
                    self.subagent_views.remove(&tid);
                }
            }
        }
    }

    pub(in crate::app) fn switch_subagent_owner(&mut self) {
        let prev_tid = self.rendered_thread;
        let retain_prev = prev_tid
            .is_some_and(|id| self.threads.iter().any(|t| t.id == id && !t.is_trashed()));
        let other_panel_open = self.has_other_right_panel_open();
        let (next_view, next_open) = resolve_subagent_panel_switch(
            prev_tid,
            self.active_thread,
            retain_prev,
            self.project_hub_dir.is_some(),
            self.right_panel_open,
            other_panel_open,
            self.subagent_view.as_deref(),
            &mut self.subagent_views,
            &self.subagent_cache,
        );
        self.subagent_view = next_view;
        self.right_panel_open = next_open;
    }

    pub(in crate::app) fn sync_subagent_panel_visibility(&mut self) {
        if !self.has_other_right_panel_open()
            && self.subagent_view.is_some()
            && self.active_subagent_session().is_none()
        {
            self.subagent_view = None;
            if self.right_panel_open {
                self.right_panel_open = false;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(in crate::app) fn resolve_subagent_panel_switch(
    prev_tid: Option<ThreadId>,
    next_tid: Option<ThreadId>,
    retain_prev: bool,
    hub_active: bool,
    right_panel_open: bool,
    other_panel_open: bool,
    current_view: Option<&str>,
    saved_views: &mut HashMap<ThreadId, String>,
    cache: &HashMap<String, orchestrator_runtime::coordination::ActiveSession>,
) -> (Option<String>, bool) {
    let was_viewing_subagent = right_panel_open && !other_panel_open && current_view.is_some();

    if let Some(prev) = prev_tid {
        if retain_prev && was_viewing_subagent {
            if let Some(rid) = current_view
                && cache
                    .get(rid)
                    .is_some_and(|s| s.thread_id == prev.to_string())
            {
                saved_views.insert(prev, rid.to_string());
            }
        } else {
            saved_views.remove(&prev);
        }
    }

    if let Some(next) = next_tid
        && !hub_active
        && !other_panel_open
        && let Some(saved_rid) = saved_views.get(&next).cloned()
        && cache
            .get(&saved_rid)
            .is_some_and(|s| s.thread_id == next.to_string())
    {
        return (Some(saved_rid), true);
    }

    let next_open = if was_viewing_subagent {
        false
    } else {
        right_panel_open
    };
    (None, next_open)
}
