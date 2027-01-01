//! Detección de recuperación de cuota en vivo para despertar hilos en `auto_resume_at`.

use super::*;

fn remaining_pct_in_telemetry(
    t: &accounts::AccountTelemetry,
    kind: AgentKind,
    model_id: &str,
) -> Option<f32> {
    match kind {
        AgentKind::Antigravity => accounts::agy_quota_remaining_for_model(&t.windows, model_id),
        AgentKind::ClaudeCode => accounts::claude_quota_windows_for_model(&t.windows, model_id)
            .map(|w| (100. - w.used_percent).clamp(0., 100.))
            .reduce(f32::min),
        AgentKind::OpenCode => {
            if model_id.starts_with("github-copilot/") {
                t.windows
                    .iter()
                    .map(|w| (100. - w.used_percent).clamp(0., 100.))
                    .reduce(f32::min)
            } else {
                None
            }
        }
        AgentKind::CodexCli => t
            .windows
            .iter()
            .map(|w| (100. - w.used_percent).clamp(0., 100.))
            .reduce(f32::min),
    }
}

/// Devuelve `true` cuando la telemetría fresca confirma que la cuota volvió a estar disponible
/// (pasó de agotada `< 5%` a `>= 5%` o subió al menos `+5%` respecto a la lectura previa).
pub(in crate::app) fn quota_recovered_for_model(
    prev: Option<&accounts::AccountTelemetry>,
    next: &accounts::AccountTelemetry,
    kind: AgentKind,
    model_id: &str,
) -> bool {
    let Some(new_rem) = remaining_pct_in_telemetry(next, kind, model_id) else {
        return false;
    };
    if new_rem < 5.0 {
        return false;
    }
    let Some(prev_rem) = prev.and_then(|p| remaining_pct_in_telemetry(p, kind, model_id)) else {
        return false;
    };
    prev_rem < 5.0 || new_rem >= prev_rem + 5.0
}

impl AgentCockpitApp {
    pub(in crate::app) fn has_waiting_auto_resume_for(&self, kind: AgentKind) -> bool {
        self.threads.iter().any(|t| {
            !t.is_trashed()
                && !t.is_running()
                && t.auto_resume_at.is_some()
                && t.last_kind == kind
        })
    }

    pub(in crate::app) fn refresh_waiting_auto_resume_quotas(&mut self, cx: &mut Context<Self>) {
        let mut seen = [false; 4];
        for t in &self.threads {
            if !t.is_trashed() && !t.is_running() && t.auto_resume_at.is_some() {
                seen[kind_slot(t.last_kind)] = true;
            }
        }
        let kinds = [
            AgentKind::ClaudeCode,
            AgentKind::CodexCli,
            AgentKind::Antigravity,
            AgentKind::OpenCode,
        ];
        for (slot, kind) in kinds.into_iter().enumerate() {
            if seen[slot] {
                self.refresh_account_telemetry_inner(kind, true, true, false, cx);
            }
        }
    }

    pub(in crate::app) fn wake_auto_resume_on_quota_recovery(
        &mut self,
        kind: AgentKind,
        prev: Option<&accounts::AccountTelemetry>,
        next: &accounts::AccountTelemetry,
        cx: &mut Context<Self>,
    ) {
        let avail = self.available_models();
        let due: Vec<ThreadId> = self
            .threads
            .iter()
            .filter(|t| {
                !t.is_trashed()
                    && !t.is_running()
                    && t.auto_resume_at.is_some()
                    && t.last_kind == kind
            })
            .filter(|t| {
                let model_id = avail
                    .iter()
                    .find(|m| m.kind == t.last_kind && m.label == t.last_model_label)
                    .or_else(|| avail.iter().find(|m| m.kind == t.last_kind))
                    .map(|m| m.id.as_str())
                    .unwrap_or("");
                quota_recovered_for_model(prev, next, kind, model_id)
            })
            .map(|t| t.id)
            .collect();
        if !due.is_empty() {
            self.engine_fail_cooldowns[kind_slot(kind)] = None;
            for tid in due {
                self.run_auto_resume_for_thread(tid, cx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tel_with_used(used_list: &[f32]) -> accounts::AccountTelemetry {
        let mut t = accounts::AccountTelemetry::default();
        t.windows = used_list
            .iter()
            .enumerate()
            .map(|(i, &u)| accounts::PlanQuotaWindow {
                label: format!("w{i}"),
                used_percent: u,
                reset_label: None,
                reset_at_epoch: None,
                window_minutes: None,
            })
            .collect();
        t
    }

    #[test]
    fn wakes_on_reset_or_increase_and_skips_unchanged_or_initial() {
        let empty = tel_with_used(&[100.0, 31.0]);
        let reset = tel_with_used(&[0.0, 31.0]);
        let stale = tel_with_used(&[88.0, 31.0]);
        let full = tel_with_used(&[0.0, 0.0]);
        let same = tel_with_used(&[30.0]);
        let tiny = tel_with_used(&[98.0]);

        assert!(quota_recovered_for_model(Some(&empty), &reset, AgentKind::CodexCli, "gpt"));
        assert!(quota_recovered_for_model(Some(&stale), &full, AgentKind::CodexCli, "gpt"));
        assert!(!quota_recovered_for_model(Some(&same), &same, AgentKind::CodexCli, "gpt"));
        assert!(!quota_recovered_for_model(None, &reset, AgentKind::CodexCli, "gpt"));
        assert!(!quota_recovered_for_model(Some(&empty), &tiny, AgentKind::CodexCli, "gpt"));
    }
}
