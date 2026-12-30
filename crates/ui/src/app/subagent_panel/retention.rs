//! Ciclo de vida por turnos para chats de subagentes: cierra el panel y borra datos en RAM/disco
//! cuando el chat principal avanza suficientes turnos como para que el subagente pierda contexto.

use super::*;

/// Número de turnos de usuario posteriores al turno donde nació un subagente tras los cuales
/// un subagente ya finalizado se cierra y purga de RAM y disco.
///
/// - Turno origen (`0` posteriores): ejecución en vivo y revisión inmediata.
/// - Turno `+1`: seguimiento/corrección directa sobre lo reportado por el subagente.
/// - Turno `+2` (al iniciar el 3.er intercambio): el reporte ya quedó absorbido por el coordinador
///   y el historial principal; mantener el panel y los JSON abiertos solo desperdicia RAM/disco.
pub(in crate::app) const SUBAGENT_RETENTION_USER_TURNS: usize = 2;

fn is_session_finished(status: &str) -> bool {
    matches!(status, "Listo" | "Interrumpido" | "Error")
}

/// Devuelve los `run_id` de subagentes **finalizados** pertenecientes a `thread_id` que ya
/// cumplieron al menos `max_newer_user_turns` turnos de usuario posteriores en el chat padre.
pub(in crate::app) fn collect_expired_subagent_runs<'a>(
    thread_id: &str,
    turns: &[ChatTurn],
    turn_run_ids: &HashMap<usize, String>,
    sessions: impl IntoIterator<Item = &'a orchestrator_runtime::coordination::ActiveSession>,
    max_newer_user_turns: usize,
) -> Vec<String> {
    let mut user_turns_after: HashMap<&str, usize> = HashMap::new();
    let mut seen_users_from_tail = 0usize;
    for turn in turns.iter().rev() {
        if turn.is_user {
            seen_users_from_tail += 1;
        } else if let Some(rid) = turn_run_ids.get(&turn.id) {
            user_turns_after.insert(rid.as_str(), seen_users_from_tail);
        }
    }
    let total_user_turns = seen_users_from_tail;

    let mut expired = Vec::new();
    let mut seen = HashSet::new();
    for s in sessions {
        if s.thread_id != thread_id || s.parent_run.is_none() || !is_session_finished(&s.status) {
            continue;
        }
        let stale = match s
            .parent_run
            .as_deref()
            .and_then(|pr| user_turns_after.get(pr).copied())
        {
            Some(newer_users) => newer_users >= max_newer_user_turns,
            None => total_user_turns >= max_newer_user_turns,
        };
        if stale && seen.insert(s.run_id.clone()) {
            expired.push(s.run_id.clone());
        }
    }
    expired
}

impl AgentCockpitApp {
    /// Cierra y purga (RAM + disco) los chats de subagentes finalizados del hilo `thread_id`
    /// que ya superaron `SUBAGENT_RETENTION_USER_TURNS` turnos de usuario posteriores.
    pub(in crate::app) fn prune_expired_subagents_for_thread(
        &mut self,
        thread_id: ThreadId,
        cx: &mut Context<Self>,
    ) {
        let tid_str = thread_id.to_string();
        let Some(thread) = self.threads.iter().find(|t| t.id == thread_id) else {
            return;
        };
        let expired = collect_expired_subagent_runs(
            &tid_str,
            &thread.turns,
            &self.turn_run_ids,
            self.delegated.iter().chain(self.subagent_cache.values()),
            SUBAGENT_RETENTION_USER_TURNS,
        );
        if expired.is_empty() {
            return;
        }
        let expired_set: HashSet<&str> = expired.iter().map(String::as_str).collect();
        self.delegated
            .retain(|s| !expired_set.contains(s.run_id.as_str()));
        self.subagent_cache
            .retain(|k, _| !expired_set.contains(k.as_str()));
        self.subagent_md_cache
            .retain(|k, _| !expired_set.contains(k.as_str()));
        self.subagent_steers
            .retain(|k, _| !expired_set.contains(k.as_str()));
        self.subagent_expanded_sections.retain(|k| {
            !expired
                .iter()
                .any(|rid| k == rid || k.starts_with(&format!("{rid}:")))
        });
        if self
            .subagent_views
            .get(&thread_id)
            .is_some_and(|rid| expired_set.contains(rid.as_str()))
        {
            self.subagent_views.remove(&thread_id);
        }
        if self
            .subagent_view
            .as_deref()
            .is_some_and(|rid| expired_set.contains(rid))
        {
            self.subagent_view = None;
            if !self.has_other_right_panel_open() {
                self.right_panel_open = false;
            }
        }
        cx.background_executor()
            .spawn(async move {
                let _ = orchestrator_runtime::coordination::purge_session_artifacts(&expired);
            })
            .detach();
    }
}
