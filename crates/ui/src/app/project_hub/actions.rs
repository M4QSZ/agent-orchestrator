//! Acciones de estado y persistencia del Project Hub sobre `AgentCockpitApp`.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn open_project_hub(
        &mut self,
        dir: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if is_general_chat_dir(&dir) {
            self.open_projects_modal(None, window, cx);
            return;
        }
        self.active_modal = None;
        self.ensure_project_open(&dir);
        if self.working_dir != dir {
            self.working_dir = dir.clone();
            self.reveal_project_in_sidebar(&dir);
            self.refresh_workspace_entries(cx);
        } else {
            self.reveal_project_in_sidebar(&dir);
        }
        invalidate_project_config_cache(&dir);
        invalidate_project_learned_rules_cache(&dir);
        let mem_scope_open = memory_db::normalize_project_scope(&dir);
        invalidate_project_memories_cache(Some(&mem_scope_open));
        let cfg = cached_project_config(&dir);
        if cfg.pinned {
            self.pinned_projects.insert(dir.clone());
        } else {
            self.pinned_projects.remove(&dir);
        }
        let desc = cfg.description.clone().unwrap_or_default();
        let instr = cfg.custom_instructions.clone().unwrap_or_default();
        self.project_hub_desc_input
            .update(cx, |i, cx| i.set_value(desc, window, cx));
        self.project_hub_instr_input
            .update(cx, |i, cx| i.set_value(instr, window, cx));
        self.project_hub_editing_desc = false;
        self.project_hub_editing_instr = false;
        self.project_hub_desc_expanded = false;
        self.project_hub_adding_cloud_link = false;
        self.project_hub_todo_target_chat = None;
        self.project_hub_todo_input
            .update(cx, |i, cx| i.set_value("", window, cx));
        if let Some(prev) = self.active_thread
            && let Some(prev_th) = self.threads.iter_mut().find(|x| x.id == prev)
            && prev_th.active_run_id.is_none()
        {
            for turn in &mut prev_th.turns {
                turn.evict_heavy_ui_state();
            }
        }
        self.store_current_draft_before_switch(cx);
        let changed_hub = self.project_hub_dir.as_deref() != Some(dir.as_path());
        self.project_hub_dir = Some(dir.clone());
        if changed_hub {
            orchestrator_runtime::ui_sounds::play(
                orchestrator_runtime::ui_sounds::SoundCue::PanelOpen,
            );
        }
        self.restore_draft_into_input(window, cx);
        self.refresh_project_hub_files(&dir, cx);
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn refresh_project_hub_files(&mut self, dir: &Path, cx: &mut Context<Self>) {
        let dir_bg = dir.to_path_buf();
        if self.project_hub_cached_files.0.as_deref() != Some(dir) {
            self.project_hub_cached_files = (Some(dir_bg.clone()), Vec::new());
        }
        cx.spawn(async move |weak, cx| {
            let (dir_done, items) = cx
                .background_executor()
                .spawn(async move {
                    let items = scan_project_files(&dir_bg);
                    (dir_bg, items)
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this.project_hub_dir.as_deref() == Some(dir_done.as_path()) {
                    this.project_hub_cached_files = (Some(dir_done), items);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn update_hub_project_config(
        &mut self,
        dir: &Path,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut ProjectConfig),
    ) {
        if is_general_chat_dir(dir) {
            return;
        }
        let mut cfg = load_project_config(dir);
        f(&mut cfg);
        match save_project_config(dir, &cfg) {
            Ok(()) => {
                invalidate_project_config_cache(dir);
                if cfg.pinned {
                    self.pinned_projects.insert(dir.to_path_buf());
                } else {
                    self.pinned_projects.remove(dir);
                }
                self.attach_notice = None;
            }
            Err(e) => {
                self.attach_notice = Some(e);
            }
        }
        cx.notify();
    }

    pub(in crate::app) fn toggle_pin_project(&mut self, dir: &Path, cx: &mut Context<Self>) {
        orchestrator_runtime::ui_sounds::play(
            orchestrator_runtime::ui_sounds::SoundCue::ItemPin,
        );
        self.update_hub_project_config(dir, cx, |c| {
            c.pinned = !c.pinned;
        });
    }

    pub(in crate::app) fn save_project_hub_description(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.project_hub_dir.clone() else {
            return;
        };
        let val = self.project_hub_desc_input.read(cx).value().trim().to_string();
        self.update_hub_project_config(&dir, cx, |cfg| {
            cfg.description = if val.is_empty() { None } else { Some(val) };
        });
        self.project_hub_editing_desc = false;
        cx.notify();
    }

    pub(in crate::app) fn save_project_hub_instructions(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.project_hub_dir.clone() else {
            return;
        };
        let val = self.project_hub_instr_input.read(cx).value().trim().to_string();
        self.update_hub_project_config(&dir, cx, |cfg| {
            cfg.custom_instructions = if val.is_empty() { None } else { Some(val) };
        });
        self.project_hub_editing_instr = false;
        cx.notify();
    }

    pub(in crate::app) fn submit_project_hub_prompt(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dir) = self.project_hub_dir.clone() else {
            return;
        };
        let text = self
            .project_hub_prompt_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if self.pending_attachments != 0
            || self.composers.owner != drafts::Owner::New(dir.clone())
            || (text.is_empty() && self.attachments.is_empty() && self.code_quotes.is_empty())
        {
            return;
        }
        self.prompt_input
            .update(cx, |i, cx| i.set_value(text, window, cx));
        self.new_chat_in_folder(dir, window, cx);
        // The compact hub does not display code excerpts. Show them in the
        // full composer for review instead of silently sending hidden content.
        if self.code_quotes.is_empty() {
            self.submit_prompt(false, window, cx);
        }
    }

    pub(in crate::app) fn submit_project_hub_memory(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dir) = self.project_hub_dir.clone() else {
            return;
        };
        let raw = self
            .project_hub_memory_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if raw.is_empty() {
            return;
        }
        let scope = memory_db::normalize_project_scope(&dir);
        let title: String = raw.chars().take(64).collect();
        match memory_db::remember(&scope, "project", &title, &raw, "project-hub") {
            Ok(_) => {
                invalidate_project_memories_cache(Some(&scope));
                self.project_hub_memory_input
                    .update(cx, |i, cx| i.set_value(String::new(), window, cx));
                self.attach_notice = None;
            }
            Err(e) => {
                self.attach_notice = Some(e);
            }
        }
        cx.notify();
    }

    pub(in crate::app) fn submit_project_hub_cloud_link(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dir) = self.project_hub_dir.clone() else {
            return;
        };
        let label = self
            .project_hub_cloud_label_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let url = self
            .project_hub_cloud_url_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if url.is_empty() {
            return;
        }
        let provider = ProjectCloudLink::inferred_provider(&url).to_string();
        let final_label = if label.is_empty() {
            provider.clone()
        } else {
            label
        };
        self.update_hub_project_config(&dir, cx, |cfg| {
            cfg.cloud_links.push(ProjectCloudLink {
                label: final_label,
                url,
                provider,
            });
        });
        self.project_hub_cloud_label_input
            .update(cx, |i, cx| i.set_value(String::new(), window, cx));
        self.project_hub_cloud_url_input
            .update(cx, |i, cx| i.set_value(String::new(), window, cx));
        self.project_hub_adding_cloud_link = false;
        cx.notify();
    }
}
