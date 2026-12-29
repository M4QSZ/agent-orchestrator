//! Secciones editables de proyectos (estilo ChatGPT / Slack), carpetas de proyecto
//! y soporte de arrastrar y soltar (chats dentro/fuera de proyectos y proyectos entre secciones).

use crate::readability::ui_px;
use super::*;
use super::sidebar::{ACTION_PAD, ACTION_SIZE, sidebar_action};
use super::sidebar::{ICON_GAP, ICON_PAD, NAV_ICON, ROW_H};

mod drag;
mod folder;
mod ordering;
mod section;
#[cfg(test)]
mod tests;

pub(in crate::app) use drag::{
    DraggedProjectFolderPreview,
    DraggedProjectSectionPreview,
    DraggedThreadPreview,
};
pub(in crate::app) use ordering::{
    assign_project_path_in_sections,
    drop_project_onto_project,
    drop_section_onto_section,
    expand_project_and_section,
    is_folder_visible_expanded,
    relink_project_in_collections,
    reorder_project_in_section,
    reorder_project_section,
    reorder_unassigned_project,
};

/// Pre-aggregated per-folder sidebar thread slice & badges computed in a single `self.threads` pass.
#[derive(Default)]
pub(in crate::app) struct FolderThreadBucket<'a> {
    pub(in crate::app) threads: Vec<&'a ChatThread>,
    pub(in crate::app) total_in_folder: usize,
    pub(in crate::app) unread_ready: usize,
    pub(in crate::app) any_error: bool,
    pub(in crate::app) any_running: bool,
}

impl AgentCockpitApp {
    pub(in crate::app) fn reveal_project_in_sidebar(&mut self, dir: &Path) {
        expand_project_and_section(dir, &mut self.collapsed_folders, &mut self.project_sections);
    }

    pub(in crate::app) fn is_project_folder_visible_expanded(&self, dir: &Path) -> bool {
        self.in_space(dir)
            && is_folder_visible_expanded(
                dir,
                &self.open_projects,
                &self.collapsed_folders,
                &self.project_sections,
            )
    }

    pub(in crate::app) fn relink_project_folder(
        &mut self,
        old_dir: &Path,
        new_dir: PathBuf,
        cx: &mut Context<Self>,
    ) -> usize {
        if old_dir == new_dir || is_general_chat_dir(&new_dir) || !usable_working_dir(&new_dir) {
            return 0;
        }
        let unavail_es = unavailable_project(crate::i18n::UiLanguage::Es);
        let unavail_en = unavailable_project(crate::i18n::UiLanguage::En);
        let mut moved = 0usize;
        for th in &mut self.threads {
            if th.is_assistant_bot || th.is_trashed() || th.working_dir != old_dir {
                continue;
            }
            let tid_s = th.id.to_string();
            let _ = orchestrator_runtime::long_run::move_run(old_dir, &new_dir, &tid_s);
            th.working_dir = new_dir.clone();
            th.cli_sessions = [None, None, None, None];
            th.compact_pending = !th.turns.is_empty();
            if matches!(th.needs_attention.as_deref(), Some(s) if s == unavail_es || s == unavail_en) {
                th.needs_attention = None;
            }
            moved += 1;
        }
        relink_project_in_collections(
            old_dir,
            &new_dir,
            &mut self.open_projects,
            &mut self.project_sections,
            &mut self.pinned_projects,
            &mut self.collapsed_folders,
            &mut self.expanded_folder_all,
        );
        let old_key = old_dir.to_string_lossy().to_string();
        let new_key = new_dir.to_string_lossy().to_string();
        if let Some(space_id) = self.spaces.projects.remove(&old_key) {
            self.spaces.projects.entry(new_key.clone()).or_insert(space_id);
        }
        if let Some(icon) = self.spaces.project_icons.remove(&old_key) {
            self.spaces.project_icons.entry(new_key).or_insert(icon);
        }
        if self.working_dir == old_dir {
            self.working_dir = new_dir.clone();
            self.refresh_workspace_entries(cx);
        }
        self.reveal_project_in_sidebar(&new_dir);
        self.sync_tray_attention_badge();
        let label = new_dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| new_dir.display().to_string());
        self.attach_notice = Some(crate::i18n::format_text!(
            "Project relinked to {label} ({moved} chats updated).",
            "Proyecto re-vinculado a {label} ({moved} chats actualizados)."
        ));
        self.save_workspace_snapshot();
        cx.notify();
        moved
    }

    pub(in crate::app) fn relink_project_folder_dialog(
        &mut self,
        old_dir: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(
                crate::i18n::t(
                    "Select the real folder on disk for this project",
                    "Selecciona la carpeta real en disco para este proyecto",
                )
                .into(),
            ),
        });
        cx.spawn(async move |weak_self, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(new_dir) = paths.into_iter().next()
            {
                let _ = weak_self.update(cx, |this, cx| {
                    this.relink_project_folder(&old_dir, new_dir, cx);
                });
            }
        })
        .detach();
    }
    pub(in crate::app) fn start_new_section(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.adding_section = true;
        self.new_section_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    pub(in crate::app) fn commit_new_section(&mut self, cx: &mut Context<Self>) {
        let name = self.new_section_input.read(cx).value().trim().to_string();
        self.adding_section = false;
        if !name.is_empty() {
            let id = format!("sec-{}", orchestrator_core::AgentId::new());
            self.project_sections.push(ProjectSection {
                id,
                name: name.chars().take(48).collect(),
                projects: Vec::new(),
                collapsed: false,
            });
            self.save_workspace_snapshot();
        }
        cx.notify();
    }

    pub(in crate::app) fn cancel_new_section(&mut self, cx: &mut Context<Self>) {
        if self.adding_section {
            self.adding_section = false;
            cx.notify();
        }
    }

    pub(in crate::app) fn start_rename_section(
        &mut self,
        section_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(cur_name) = self
            .project_sections
            .iter()
            .find(|s| s.id == section_id)
            .map(|s| s.name.clone())
        else {
            return;
        };
        self.renaming_section = Some(section_id);
        self.rename_section_input.update(cx, |input, cx| {
            input.set_value(cur_name, window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    pub(in crate::app) fn commit_rename_section(&mut self, cx: &mut Context<Self>) {
        let Some(sec_id) = self.renaming_section.take() else {
            return;
        };
        let raw = self.rename_section_input.read(cx).value().trim().to_string();
        if !raw.is_empty()
            && let Some(sec) = self.project_sections.iter_mut().find(|s| s.id == sec_id)
        {
            sec.name = raw.chars().take(48).collect();
            self.save_workspace_snapshot();
        }
        cx.notify();
    }

    pub(in crate::app) fn cancel_rename_section(&mut self, cx: &mut Context<Self>) {
        if self.renaming_section.take().is_some() {
            cx.notify();
        }
    }

    pub(in crate::app) fn toggle_section_collapsed(&mut self, section_id: &str, cx: &mut Context<Self>) {
        if let Some(sec) = self.project_sections.iter_mut().find(|s| s.id == section_id) {
            sec.collapsed = !sec.collapsed;
            orchestrator_runtime::ui_sounds::play(if sec.collapsed {
                orchestrator_runtime::ui_sounds::SoundCue::FolderCollapse
            } else {
                orchestrator_runtime::ui_sounds::SoundCue::FolderExpand
            });
            self.save_workspace_snapshot();
            cx.notify();
        }
    }

    #[allow(dead_code)]
    pub(in crate::app) fn move_section_order(
        &mut self,
        section_id: &str,
        delta: isize,
        cx: &mut Context<Self>,
    ) {
        if reorder_project_section(&mut self.project_sections, section_id, delta) {
            self.save_workspace_snapshot();
            cx.notify();
        }
    }

    pub(in crate::app) fn drop_section_onto_target(
        &mut self,
        dragged_section_id: &str,
        target_section_id: &str,
        cx: &mut Context<Self>,
    ) {
        if drop_section_onto_section(
            &mut self.project_sections,
            dragged_section_id,
            target_section_id,
        ) {
            orchestrator_runtime::ui_sounds::play(
                orchestrator_runtime::ui_sounds::SoundCue::ItemDrop,
            );
            self.save_workspace_snapshot();
            cx.notify();
        }
    }

    pub(in crate::app) fn delete_section(&mut self, section_id: &str, cx: &mut Context<Self>) {
        if self.renaming_section.as_deref() == Some(section_id) {
            self.renaming_section = None;
        }
        let before = self.project_sections.len();
        self.project_sections.retain(|s| s.id != section_id);
        if self.project_sections.len() != before {
            self.save_workspace_snapshot();
            cx.notify();
        }
    }

    pub(in crate::app) fn sync_open_projects_from_threads(&mut self) {
        if !is_general_chat_dir(&self.working_dir) && !self.open_projects.contains(&self.working_dir)
        {
            self.open_projects.push(self.working_dir.clone());
        }
        for t in &self.threads {
            if !t.is_assistant_bot
                && !is_general_chat_dir(&t.working_dir)
                && !self.open_projects.contains(&t.working_dir)
            {
                self.open_projects.push(t.working_dir.clone());
            }
        }
    }

    pub(in crate::app) fn toggle_project_folder(
        &mut self,
        folder: PathBuf,
        count: usize,
        cx: &mut Context<Self>,
    ) {
        if count == 0 {
            let changed = self.working_dir != folder || self.collapsed_folders.contains(&folder);
            if self.working_dir != folder {
                self.working_dir = folder.clone();
                self.refresh_workspace_entries(cx);
            }
            self.collapsed_folders.remove(&folder);
            if changed {
                orchestrator_runtime::ui_sounds::play(
                    orchestrator_runtime::ui_sounds::SoundCue::FolderExpand,
                );
            }
        } else if self.collapsed_folders.contains(&folder) {
            self.collapsed_folders.remove(&folder);
            if self.working_dir != folder {
                self.working_dir = folder.clone();
                self.refresh_workspace_entries(cx);
            }
            orchestrator_runtime::ui_sounds::play(
                orchestrator_runtime::ui_sounds::SoundCue::FolderExpand,
            );
        } else {
            self.collapsed_folders.insert(folder);
            orchestrator_runtime::ui_sounds::play(
                orchestrator_runtime::ui_sounds::SoundCue::FolderCollapse,
            );
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn assign_project_to_section(
        &mut self,
        folder: &Path,
        section_id: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        self.sync_open_projects_from_threads();
        let key = folder.display().to_string();
        assign_project_path_in_sections(&mut self.project_sections, &key, section_id);
        orchestrator_runtime::ui_sounds::play(
            orchestrator_runtime::ui_sounds::SoundCue::ItemDrop,
        );
        self.save_workspace_snapshot();
        cx.notify();
    }

    #[allow(dead_code)]
    pub(in crate::app) fn move_project_order(
        &mut self,
        folder: &Path,
        section_id: Option<&str>,
        delta: isize,
        cx: &mut Context<Self>,
    ) {
        self.sync_open_projects_from_threads();
        let moved = if let Some(sec_id) = section_id {
            let key = folder.display().to_string();
            reorder_project_in_section(&mut self.project_sections, sec_id, &key, delta)
        } else {
            reorder_unassigned_project(
                &self.project_sections,
                &mut self.open_projects,
                folder,
                delta,
            )
        };
        if moved {
            self.save_workspace_snapshot();
            cx.notify();
        }
    }

    pub(in crate::app) fn drop_project_onto_target(
        &mut self,
        dragged: &Path,
        target: &Path,
        cx: &mut Context<Self>,
    ) {
        self.sync_open_projects_from_threads();
        if drop_project_onto_project(
            &mut self.project_sections,
            &mut self.open_projects,
            dragged,
            target,
        ) {
            orchestrator_runtime::ui_sounds::play(
                orchestrator_runtime::ui_sounds::SoundCue::ItemDrop,
            );
            self.save_workspace_snapshot();
            cx.notify();
        }
    }
}
