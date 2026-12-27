use super::*;

impl AgentCockpitApp {
    /// Enforces bounded in-memory caps on session-long caches so RAM stays flat over multi-day runs.
    pub(in crate::app) fn enforce_memory_caps(&mut self) {
        if self.telemetry_events.len() > crate::app::runtime_events_usage::MAX_TELEMETRY_EVENTS_IN_RAM {
            let excess =
                self.telemetry_events.len() - crate::app::runtime_events_usage::MAX_TELEMETRY_EVENTS_IN_RAM;
            self.telemetry_events.drain(..excess);
        }
        if self.usage_events.len() > crate::app::runtime_events_usage::MAX_USAGE_EVENTS_IN_RAM {
            let excess =
                self.usage_events.len() - crate::app::runtime_events_usage::MAX_USAGE_EVENTS_IN_RAM;
            self.usage_events.drain(..excess);
        }
        while self.cached_git_diff_stat.len() > 32 {
            let Some(oldest) = self
                .cached_git_diff_stat
                .iter()
                .min_by_key(|(_, (ts, _))| *ts)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.cached_git_diff_stat.remove(&oldest);
        }
        {
            let mut copy_cache = self.copy_parts_cache.borrow_mut();
            if copy_cache.len() > 64 {
                copy_cache.clear();
            }
        }
    }
}

impl AgentCockpitApp {
    pub(in crate::app) fn request_compaction(&mut self, cx: &mut Context<Self>) {
        if let Some(thread) = self.active_thread_mut().filter(|thread| !thread.turns.is_empty()) {
            thread.compact_pending = true;
            self.save_workspace_snapshot();
            cx.notify();
        } else {
            self.command_result("No hay historial que compactar.".into(), cx);
        }
    }

    /// Instant handoff: summary built locally from the chat (0 tokens, no wait).
    /// `/compact ia` keeps the slower model-written summary.
    pub(in crate::app) fn compact_to_new_chat(&mut self, cx: &mut Context<Self>) {
        let Some(thread) = self.active_thread_ref() else { return; };
        if thread.is_running() { self.command_result("Espera a que termine la respuesta para compactar.".into(), cx); return; }
        let cwd = thread.working_dir.clone();
        let summary = thread.history_capsule(0, "").text;
        self.start_from_summary(cwd, summary, cx);
    }

    pub(in crate::app) fn start_from_summary(&mut self, cwd: PathBuf, body: String, cx: &mut Context<Self>) {
        self.active_thread = None;
        self.working_dir = cwd;
        let summary = format!("Contexto de transición del chat anterior:\n{body}\nContinúa desde la siguiente acción pendiente; verifica primero el estado de los archivos.");
        let (model, effort, _) = self.resolve_model_for_send(&summary, false);
        let kind = model.kind;
        self.active_modal = None;
        self.dispatch_turn_with(summary, model, kind, kind_slot(kind), Vec::new(), effort, Some("Continuando con resumen compacto".into()), cx);
    }

    pub(in crate::app) fn compact_with_model(&mut self, cx: &mut Context<Self>) {
        if self.compact_busy { return; }
        if !self.coordinating() {
            self.command_result(crate::i18n::t("Enable Coordinator for AI compaction, or use /compact.",
                "Activa Coordinador para compactar con IA o usa /compact.").into(), cx);
            return;
        }
        let Some(thread) = self.active_thread_ref() else { return; };
        if thread.is_running() { self.command_result("Espera a que termine la respuesta para compactar.".into(), cx); return; }
        let cwd = thread.working_dir.clone();
        let context = thread.history_capsule(0, "").text;
        let prompt = format!("Genera un resumen de transición de hasta 600 tokens: objetivo, restricciones, archivos, decisiones, pruebas observadas y siguiente acción pendiente. No ejecutes herramientas ni cambies archivos. Conserva rutas y errores exactos.\n{context}");
        let (model, effort, _) = self.resolve_model_for_send("resume en pocas palabras", false);
        let mut spec = AgentLaunchSpec::new(model.kind, prompt, cwd.clone());
        (spec.model, spec.effort) = resolve_active_model(&model, effort);
        spec.lean_mcp = true;
        spec.permission_profile = PermissionProfile::SafeReadOnly;
        spec.proxy_url = self.vpn_proxy().map(str::to_string);
        self.compact_busy = true; self.command_result("Generando resumen compacto; el chat original se conserva…".into(), cx);
        cx.spawn(async move |weak, cx| {
            let result = cx.background_executor().spawn(async move { orchestrator_runtime::agent_runner::run_delegated_subagent(spec, 180) }).await;
            let _ = weak.update(cx, |this, cx| {
                this.compact_busy = false;
                match result {
                    Ok(result) if result.exit_code == Some(0) && !result.output.trim().is_empty() => {
                        this.start_from_summary(cwd, result.output, cx);
                    }
                    Ok(result) => this.command_result(format!("No se creó un chat nuevo: resumen incompleto ({:?}).", result.exit_code), cx),
                    Err(e) => this.command_result(format!("No se pudo resumir: {e}"), cx),
                }
            });
        }).detach();
    }
}
