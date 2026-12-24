//! Secciones editables de proyectos (estilo ChatGPT / Slack), carpetas de proyecto
//! y soporte de arrastrar y soltar (chats dentro/fuera de proyectos y proyectos entre secciones).

use crate::readability::ui_px;
use super::*;
use super::sidebar::{ACTION_PAD, ACTION_SIZE, sidebar_action};
use super::sidebar::{ICON_GAP, ICON_PAD, NAV_ICON, ROW_H};

/// Vista flotante minimalista mientras se arrastra un chat en la barra lateral.
pub(in crate::app) struct DraggedThreadPreview {
    pub(in crate::app) title: String,
}

impl gpui::Render for DraggedThreadPreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = floating_palette(cx.theme().is_dark());
        h_flex()
            .px_3()
            .py_1()
            .rounded_full()
            .bg(pal.card_bg)
            .border_1()
            .border_color(cx.theme().primary)
            .shadow(floating_card_shadow(cx.theme().is_dark(), false))
            .items_center()
            .gap_1p5()
            .max_w(ui_px(220.))
            .child(
                Icon::new(LucideIconName::MessageSquare)
                    .size(ui_px(12.))
                    .text_color(cx.theme().primary),
            )
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(cx.theme().foreground)
                    .child(self.title.clone()),
            )
    }
}

/// Vista flotante minimalista mientras se arrastra una carpeta de proyecto entre secciones.
pub(in crate::app) struct DraggedProjectFolderPreview {
    pub(in crate::app) name: String,
}

impl gpui::Render for DraggedProjectFolderPreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = floating_palette(cx.theme().is_dark());
        h_flex()
            .px_3()
            .py_1()
            .rounded_full()
            .bg(pal.card_bg)
            .border_1()
            .border_color(cx.theme().primary)
            .shadow(floating_card_shadow(cx.theme().is_dark(), false))
            .items_center()
            .gap_1p5()
            .max_w(ui_px(220.))
            .child(
                gpui::svg()
                    .data(SIDEBAR_FOLDER_CLOSED_SVG)
                    .size(ui_px(13.))
                    .text_color(cx.theme().primary),
            )
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(cx.theme().foreground)
                    .child(self.name.clone()),
            )
    }
}

/// Vista flotante minimalista mientras se arrastra una sección de proyectos para reordenarla.
pub(in crate::app) struct DraggedProjectSectionPreview {
    pub(in crate::app) name: String,
}

impl gpui::Render for DraggedProjectSectionPreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = floating_palette(cx.theme().is_dark());
        h_flex()
            .px_3()
            .py_1()
            .rounded_full()
            .bg(pal.card_bg)
            .border_1()
            .border_color(cx.theme().primary)
            .shadow(floating_card_shadow(cx.theme().is_dark(), false))
            .items_center()
            .gap_1p5()
            .max_w(ui_px(220.))
            .child(
                Icon::new(LucideIconName::List)
                    .size(ui_px(12.))
                    .text_color(cx.theme().primary),
            )
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(cx.theme().foreground)
                    .child(self.name.clone()),
            )
    }
}

/// Helper puro para asignar una ruta de proyecto a una sección (o quitarla de todas si `section_id` es `None`).
pub(in crate::app) fn assign_project_path_in_sections(
    sections: &mut [ProjectSection],
    project_path: &str,
    target_section_id: Option<&str>,
) {
    for sec in sections.iter_mut() {
        sec.projects.retain(|p| p != project_path);
    }
    if let Some(target_id) = target_section_id
        && let Some(sec) = sections.iter_mut().find(|s| s.id == target_id)
    {
        sec.projects.push(project_path.to_string());
        sec.collapsed = false;
    }
}

/// Helper puro para reordenar secciones arrastrando una sección sobre otra.
pub(in crate::app) fn drop_section_onto_section(
    sections: &mut Vec<ProjectSection>,
    dragged_section_id: &str,
    target_section_id: &str,
) -> bool {
    if dragged_section_id == target_section_id {
        return false;
    }
    let Some(from_idx) = sections.iter().position(|s| s.id == dragged_section_id) else {
        return false;
    };
    let Some(to_idx) = sections.iter().position(|s| s.id == target_section_id) else {
        return false;
    };
    let item = sections.remove(from_idx);
    sections.insert(to_idx, item);
    true
}

/// Helper puro para reordenar secciones (`delta = -1` subir, `+1` bajar).
#[allow(dead_code)]
pub(in crate::app) fn reorder_project_section(
    sections: &mut [ProjectSection],
    section_id: &str,
    delta: isize,
) -> bool {
    let Some(pos) = sections.iter().position(|s| s.id == section_id) else {
        return false;
    };
    let next = pos as isize + delta;
    if next < 0 || next >= sections.len() as isize {
        return false;
    }
    sections.swap(pos, next as usize);
    true
}

/// Helper puro para reordenar un proyecto dentro de una sección (`delta = -1` subir, `+1` bajar).
#[allow(dead_code)]
pub(in crate::app) fn reorder_project_in_section(
    sections: &mut [ProjectSection],
    section_id: &str,
    project_path: &str,
    delta: isize,
) -> bool {
    let Some(sec) = sections.iter_mut().find(|s| s.id == section_id) else {
        return false;
    };
    let Some(pos) = sec.projects.iter().position(|p| p == project_path) else {
        return false;
    };
    let next = pos as isize + delta;
    if next < 0 || next >= sec.projects.len() as isize {
        return false;
    }
    sec.projects.swap(pos, next as usize);
    true
}

/// Helper puro para reordenar un proyecto fuera de secciones (sin asignar) en `open_projects`.
#[allow(dead_code)]
pub(in crate::app) fn reorder_unassigned_project(
    sections: &[ProjectSection],
    open_projects: &mut [PathBuf],
    project_path: &Path,
    delta: isize,
) -> bool {
    let assigned: HashSet<&str> = sections
        .iter()
        .flat_map(|s| s.projects.iter().map(String::as_str))
        .collect();
    let unassigned_indices: Vec<usize> = open_projects
        .iter()
        .enumerate()
        .filter(|(_, p)| !assigned.contains(p.display().to_string().as_str()))
        .map(|(ix, _)| ix)
        .collect();
    let Some(pos_in_unassigned) = unassigned_indices
        .iter()
        .position(|&ix| open_projects[ix] == project_path)
    else {
        return false;
    };
    let next_in_unassigned = pos_in_unassigned as isize + delta;
    if next_in_unassigned < 0 || next_in_unassigned >= unassigned_indices.len() as isize {
        return false;
    }
    open_projects.swap(
        unassigned_indices[pos_in_unassigned],
        unassigned_indices[next_in_unassigned as usize],
    );
    true
}

/// Helper puro para soltar un proyecto sobre otro proyecto (reordena dentro de su sección,
/// mueve entre secciones a esa posición exacta, o reordena fuera de secciones).
pub(in crate::app) fn drop_project_onto_project(
    sections: &mut [ProjectSection],
    open_projects: &mut Vec<PathBuf>,
    dragged_path: &Path,
    target_path: &Path,
) -> bool {
    if dragged_path == target_path {
        return false;
    }
    let dragged_key = dragged_path.display().to_string();
    let target_key = target_path.display().to_string();

    if let Some(target_sec_ix) = sections
        .iter()
        .position(|s| s.projects.iter().any(|p| p == &target_key))
    {
        let same_section = sections[target_sec_ix]
            .projects
            .iter()
            .any(|p| p == &dragged_key);
        if same_section {
            let Some(from_idx) = sections[target_sec_ix]
                .projects
                .iter()
                .position(|p| p == &dragged_key)
            else {
                return false;
            };
            let Some(to_idx) = sections[target_sec_ix]
                .projects
                .iter()
                .position(|p| p == &target_key)
            else {
                return false;
            };
            let item = sections[target_sec_ix].projects.remove(from_idx);
            sections[target_sec_ix].projects.insert(to_idx, item);
        } else {
            for sec in sections.iter_mut() {
                sec.projects.retain(|p| p != &dragged_key);
            }
            let to_idx = sections[target_sec_ix]
                .projects
                .iter()
                .position(|p| p == &target_key)
                .unwrap_or(sections[target_sec_ix].projects.len());
            sections[target_sec_ix].projects.insert(to_idx, dragged_key);
            sections[target_sec_ix].collapsed = false;
        }
        return true;
    }

    // Target está fuera de secciones: quitar `dragged` de cualquier sección y reordenar en `open_projects`.
    let mut was_in_section = false;
    for sec in sections.iter_mut() {
        let before = sec.projects.len();
        sec.projects.retain(|p| p != &dragged_key);
        if sec.projects.len() != before {
            was_in_section = true;
        }
    }
    if !open_projects.iter().any(|p| p == target_path) {
        open_projects.push(target_path.to_path_buf());
    }
    if !open_projects.iter().any(|p| p == dragged_path) {
        open_projects.push(dragged_path.to_path_buf());
    }
    if was_in_section {
        open_projects.retain(|p| p != dragged_path);
        let to_idx = open_projects
            .iter()
            .position(|p| p == target_path)
            .unwrap_or(open_projects.len());
        open_projects.insert(to_idx, dragged_path.to_path_buf());
    } else {
        let Some(from_idx) = open_projects.iter().position(|p| p == dragged_path) else {
            return false;
        };
        let Some(to_idx) = open_projects.iter().position(|p| p == target_path) else {
            return false;
        };
        let item = open_projects.remove(from_idx);
        open_projects.insert(to_idx, item);
    }
    true
}

pub(in crate::app) fn expand_project_and_section(
    dir: &Path,
    collapsed_folders: &mut HashSet<PathBuf>,
    project_sections: &mut [ProjectSection],
) {
    if is_general_chat_dir(dir) {
        return;
    }
    collapsed_folders.remove(dir);
    let dir_key = dir.display().to_string();
    for sec in project_sections.iter_mut() {
        let contains = if cfg!(windows) {
            sec.projects.iter().any(|p| p.eq_ignore_ascii_case(&dir_key))
        } else {
            sec.projects.iter().any(|p| p == &dir_key)
        };
        if contains {
            sec.collapsed = false;
        }
    }
}

/// Pre-aggregated per-folder sidebar thread slice & badges computed in a single `self.threads` pass.
#[derive(Default)]
pub(in crate::app) struct FolderThreadBucket<'a> {
    pub(in crate::app) threads: Vec<&'a ChatThread>,
    pub(in crate::app) total_in_folder: usize,
    pub(in crate::app) unread_ready: usize,
    pub(in crate::app) any_error: bool,
    pub(in crate::app) any_running: bool,
}

pub(in crate::app) fn is_folder_visible_expanded(
    dir: &Path,
    open_projects: &[PathBuf],
    collapsed_folders: &HashSet<PathBuf>,
    project_sections: &[ProjectSection],
) -> bool {
    if is_general_chat_dir(dir)
        || !open_projects.iter().any(|p| p == dir)
        || collapsed_folders.contains(dir)
    {
        return false;
    }
    if !project_sections.iter().any(|sec| sec.collapsed) {
        return true;
    }
    let matches_key = |p: &str, key: &str| {
        if cfg!(windows) {
            p.eq_ignore_ascii_case(key)
        } else {
            p == key
        }
    };
    match dir.to_str() {
        Some(dir_key) => !project_sections
            .iter()
            .any(|sec| sec.collapsed && sec.projects.iter().any(|p| matches_key(p, dir_key))),
        None => {
            let dir_key = dir.to_string_lossy();
            !project_sections.iter().any(|sec| {
                sec.collapsed
                    && sec
                        .projects
                        .iter()
                        .any(|p| matches_key(p, dir_key.as_ref()))
            })
        }
    }
}

pub(in crate::app) fn relink_project_in_collections(
    old_dir: &Path,
    new_dir: &Path,
    open_projects: &mut Vec<PathBuf>,
    project_sections: &mut [ProjectSection],
    pinned_projects: &mut HashSet<PathBuf>,
    collapsed_folders: &mut HashSet<PathBuf>,
    expanded_folder_all: &mut HashSet<PathBuf>,
) {
    let already_open = open_projects.iter().any(|p| p == new_dir);
    if already_open {
        open_projects.retain(|p| p != old_dir);
    } else if let Some(slot) = open_projects.iter_mut().find(|p| p.as_path() == old_dir) {
        *slot = new_dir.to_path_buf();
    } else {
        open_projects.push(new_dir.to_path_buf());
    }

    let old_key = old_dir.display().to_string();
    let new_key = new_dir.display().to_string();
    for sec in project_sections.iter_mut() {
        let mut touched = false;
        let has_new = if cfg!(windows) {
            sec.projects.iter().any(|p| p.eq_ignore_ascii_case(&new_key))
        } else {
            sec.projects.iter().any(|p| p == &new_key)
        };
        if has_new {
            let before = sec.projects.len();
            if cfg!(windows) {
                sec.projects.retain(|p| !p.eq_ignore_ascii_case(&old_key));
            } else {
                sec.projects.retain(|p| p != &old_key);
            }
            if sec.projects.len() != before {
                touched = true;
            }
        } else {
            for item in &mut sec.projects {
                let matches = if cfg!(windows) {
                    item.eq_ignore_ascii_case(&old_key)
                } else {
                    *item == old_key
                };
                if matches {
                    *item = new_key.clone();
                    touched = true;
                }
            }
        }
        if touched {
            sec.collapsed = false;
        }
    }

    if pinned_projects.remove(old_dir) {
        pinned_projects.insert(new_dir.to_path_buf());
    }
    collapsed_folders.remove(old_dir);
    collapsed_folders.remove(new_dir);
    if expanded_folder_all.remove(old_dir) {
        expanded_folder_all.insert(new_dir.to_path_buf());
    }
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

    pub(in crate::app) fn assign_project_to_section(
        &mut self,
        folder: &Path,
        section_id: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        self.sync_open_projects_from_threads();
        let key = folder.display().to_string();
        assign_project_path_in_sections(&mut self.project_sections, &key, section_id);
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
            self.save_workspace_snapshot();
            cx.notify();
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::app) fn render_sidebar_project_section(
        &self,
        s_ix: usize,
        total_sections: usize,
        section: &ProjectSection,
        section_folders: Vec<(usize, PathBuf)>,
        can_close_project: bool,
        is_dark: bool,
        row_hover_bg: gpui::Rgba,
        muted: gpui::Hsla,
        folder_buckets: &HashMap<&Path, FolderThreadBucket<'_>>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let lang = self.ui_language;
        let pal = crate::theme::current_palette();
        let sec_id = section.id.clone();
        let sec_id_toggle = sec_id.clone();
        let sec_id_hover = sec_id.clone();
        let sec_id_drop = sec_id.clone();
        let sec_id_drop_sec = sec_id.clone();
        let sec_id_rename = sec_id.clone();
        let sec_id_del = sec_id.clone();
        let sec_name = section.name.clone();
        let drag_section_payload = DraggedProjectSection {
            section_id: sec_id,
            name: sec_name.clone(),
        };
        let _ = total_sections;
        let is_collapsed = section.collapsed;
        let is_renaming = self.renaming_section.as_deref() == Some(section.id.as_str());
        let proj_count = section_folders.len();
        let section_label_col = gpui::Hsla { alpha: 0.78, ..muted };

        v_flex()
            .gap(ui_px(crate::theme::controls::ROW_GAP))
            .mt(ui_px(3.))
            .child(
                h_flex()
                    .id(("proj-sec-hdr", s_ix))
                    .child(crate::pet_surfaces::edge(("proj-sec-hdr", s_ix)))
                    .relative()
                    .h(ui_px(crate::theme::controls::HEADER_CTRL_SIZE))
                    .pl(ui_px(ICON_PAD)).pr(ui_px(ACTION_PAD))
                    .rounded_full()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover_bg))
                    .drag_over::<DraggedProjectFolder>(|style, _, _, cx| {
                        style
                            .bg(cx.theme().primary.opacity(0.16))
                            .border_1()
                            .border_color(cx.theme().primary)
                    })
                    .on_drop(cx.listener(move |this, dragged: &DraggedProjectFolder, _, cx| {
                        this.assign_project_to_section(&dragged.path, Some(&sec_id_drop), cx);
                    }))
                    .drag_over::<DraggedProjectSection>(|style, _, _, cx| {
                        style
                            .bg(cx.theme().primary.opacity(0.14))
                            .border_t_2()
                            .border_color(cx.theme().primary)
                    })
                    .on_drop(cx.listener(move |this, dragged: &DraggedProjectSection, _, cx| {
                        this.drop_section_onto_target(&dragged.section_id, &sec_id_drop_sec, cx);
                    }))
                    .when(!is_renaming, |d| {
                        d.on_drag(drag_section_payload, move |drag, _pos, _window, cx| {
                            let name = drag.name.clone();
                            cx.new(move |_| DraggedProjectSectionPreview { name })
                        })
                        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                            let next = if *hovered {
                                if this.active_modal.is_some()
                                    || this.renaming_section.as_deref() == Some(sec_id_hover.as_str())
                                {
                                    return;
                                }
                                Some(s_ix)
                            } else if this.hovered_section_ix == Some(s_ix) {
                                None
                            } else {
                                return;
                            };
                            let cleared_other = *hovered
                                && (this.hovered_sidebar_row.is_some()
                                    || this.hovered_folder_ix.is_some());
                            if this.hovered_section_ix != next || cleared_other {
                                this.hovered_section_ix = next;
                                if *hovered {
                                    this.hovered_sidebar_row = None;
                                    this.hovered_folder_ix = None;
                                }
                                cx.notify();
                            }
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_section_collapsed(&sec_id_toggle, cx);
                        }))
                    })
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(ui_px(ICON_GAP))
                            .child(
                                Icon::new(if is_collapsed {
                                    LucideIconName::ChevronRight
                                } else {
                                    LucideIconName::ChevronDown
                                })
                                .size(ui_px(NAV_ICON))
                                .flex_shrink_0()
                                .text_color(section_label_col),
                            )
                            .child(if is_renaming {
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                    .child(Input::new(&self.rename_section_input).xsmall())
                                    .into_any_element()
                            } else {
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(ui_px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(section_label_col)
                                    .child(sec_name)
                                    .into_any_element()
                            })
                            .when(!is_renaming && self.hovered_section_ix != Some(s_ix), |row| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .min_w(ui_px(ACTION_SIZE)).text_center()
                                            .text_size(ui_px(9.5))
                                        .text_color(gpui::Hsla { alpha: 0.55, ..muted })
                                        .child(format!("{proj_count}")),
                                )
                            }),
                    )
                    .when(is_renaming, |row| {
                        row.child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_0p5()
                                .child(
                                    sidebar_action(("sec-save-rename", s_ix))
                                        .ghost()
                                        .icon(LucideIconName::Check)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.commit_rename_section(cx);
                                        })),
                                )
                                .child(
                                    sidebar_action(("sec-cancel-rename", s_ix))
                                        .ghost()
                                        .icon(LucideIconName::Close)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.cancel_rename_section(cx);
                                        })),
                                ),
                        )
                    })
                    .when(!is_renaming && self.hovered_section_ix == Some(s_ix), |row| {
                        row.child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap(ui_px(1.))
                                .child(
                                    sidebar_action(("sec-rename", s_ix))
                                        .ghost()
                                        .icon(LucideIconName::Pencil)
                                        .tooltip(crate::i18n::tr(lang, "Rename section", "Renombrar sección"))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.start_rename_section(sec_id_rename.clone(), window, cx);
                                        })),
                                )
                                .child(
                                    sidebar_action(("sec-delete", s_ix))
                                        .ghost()
                                        .icon(LucideIconName::Close)
                                        .tooltip(crate::i18n::tr(
                                            lang,
                                            "Delete section (projects stay)",
                                            "Eliminar sección (los proyectos se conservan)",
                                        ))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            let id = sec_id_del.clone();
                                            let Some(section) = this.project_sections.iter().find(|s| s.id == id) else { return; };
                                            let info = crate::i18n::t("Delete this section and keep its projects?", "¿Eliminar la sección y conservar sus proyectos?");
                                            let description = format!("{}\n{info}", section.name);
                                            let owner = cx.weak_entity();
                                            super::confirm_removal::ask(description, false, this.skip_list_delete_prompt, window, cx, move |remember, _, cx| {
                                                let _ = owner.update(cx, |this, cx| {
                                                    if this.project_sections.iter().any(|s| s.id == id) {
                                                        this.skip_list_delete_prompt |= remember;
                                                        this.delete_section(&id, cx);
                                                    }
                                                });
                                            });
                                        })),
                                ),
                        )
                    }),
            )
            .when(!is_collapsed, |col| {
                if section_folders.is_empty() {
                    let drop_id_empty = section.id.clone();
                    col.child(
                        div()
                            .id(("proj-sec-empty", s_ix))
                            .ml(ui_px(12.))
                            .px_3()
                            .py(ui_px(4.))
                            .rounded_full()
                            .border_1()
                            .border_color(pal.hairline)
                            .text_size(ui_px(10.))
                            .text_color(gpui::Hsla { alpha: 0.55, ..muted })
                            .drag_over::<DraggedProjectFolder>(|style, _, _, cx| {
                                style
                                    .bg(cx.theme().primary.opacity(0.16))
                                    .border_color(cx.theme().primary)
                            })
                            .on_drop(cx.listener(move |this, dragged: &DraggedProjectFolder, _, cx| {
                                this.assign_project_to_section(&dragged.path, Some(&drop_id_empty), cx);
                            }))
                            .child(crate::i18n::tr(
                                lang,
                                "Drop a project here",
                                "Arrastra un proyecto aquí",
                            )),
                    )
                } else {
                    let sec_id_for_items = section.id.clone();
                    col.child(
                        v_flex()
                            .gap(ui_px(crate::theme::controls::ROW_GAP))
                            .children(section_folders.into_iter().enumerate().map(|(p_ix, (f_ix, folder))| {
                                self.render_sidebar_project_folder(
                                    f_ix,
                                    folder,
                                    Some(sec_id_for_items.clone()),
                                    p_ix,
                                    proj_count,
                                    can_close_project,
                                    is_dark,
                                    row_hover_bg,
                                    muted,
                                    folder_buckets,
                                    cx,
                                )
                            })),
                    )
                }
            })
            .into_any_element()
    }

    fn is_folder_usable_cached(&self, folder: &PathBuf) -> bool {
        const TTL: std::time::Duration = std::time::Duration::from_secs(10);
        let now = std::time::Instant::now();
        let mut cache = self.folder_usable_cache.borrow_mut();
        if let Some(&(usable, checked_at)) = cache.get(folder)
            && now.saturating_duration_since(checked_at) < TTL
        {
            return usable;
        }
        if cache.len() >= 128 {
            cache.retain(|_, &mut (_, ts)| now.saturating_duration_since(ts) < TTL);
            if cache.len() >= 128 {
                cache.clear();
            }
        }
        let usable = usable_working_dir(folder);
        cache.insert(folder.clone(), (usable, now));
        usable
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::app) fn render_sidebar_project_folder(
        &self,
        f_ix: usize,
        folder: PathBuf,
        section_id: Option<String>,
        pos_in_group: usize,
        group_len: usize,
        can_close_project: bool,
        is_dark: bool,
        row_hover_bg: gpui::Rgba,
        muted: gpui::Hsla,
        folder_buckets: &HashMap<&Path, FolderThreadBucket<'_>>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let lang = self.ui_language;
        let folder_name = folder
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| folder.display().to_string());
        let folder_path_tip = folder.display().to_string();
        let folder_missing = !self.is_folder_usable_cached(&folder);
        let collapsed = self.collapsed_folders.contains(&folder);
        let is_cur_folder = self.working_dir == folder;
        let is_expanded = !collapsed;

        let bucket = folder_buckets.get(folder.as_path());
        let folder_threads: &[&ChatThread] = bucket.map_or(&[], |b| b.threads.as_slice());
        let total_in_folder = bucket.map_or(0, |b| b.total_in_folder);
        let unread_ready = bucket.map_or(0, |b| b.unread_ready);
        let any_error = bucket.is_some_and(|b| b.any_error);
        let any_running = bucket.is_some_and(|b| b.any_running);
        let count = folder_threads.len();
        let show_all_in_folder = self.expanded_folder_all.contains(&folder);
        let visible_limit = 7usize;
        let project_icon = self.spaces.project_icons.get(folder.to_string_lossy().as_ref())
            .and_then(|key| super::spaces::project_glyph(key));
        let f_more = folder.clone();
        let f_toggle = folder.clone();
        let f_dbl = folder.clone();
        let f_pin = folder.clone();
        let f_hub = folder.clone();
        let f_new = folder.clone();
        let f_relink = folder.clone();
        let f_relink_badge = folder.clone();
        let f_close = folder.clone();
        let f_drop = folder.clone();
        let f_drop_proj = folder.clone();
        let is_pinned_folder = self.pinned_projects.contains(&folder);
        let _ = (section_id, pos_in_group, group_len);
        let drag_folder_payload = DraggedProjectFolder {
            path: folder.clone(),
            name: folder_name.clone(),
        };

        let pal = crate::theme::current_palette();
        let active_folder_bg = pal.row_active;
        let unread_pill_bg = pal.pill_active_bg;
        let unread_pill_fg = gpui::Hsla { alpha: 0.88, ..cx.theme().foreground };
        let eq_bar_col = pal.primary;
        let err_dot_col = pal.err;
        let is_folder_hovered = self.hovered_folder_ix == Some(f_ix);

        v_flex()
            .gap(ui_px(crate::theme::controls::ROW_GAP))
            .child(
                h_flex()
                    .id(("folder-grp", f_ix))
                    .child(crate::pet_surfaces::edge(("folder-grp", f_ix)))
                    .relative()
                    .h(ui_px(ROW_H))
                    .pl(ui_px(ICON_PAD))
                    .pr(ui_px(ACTION_PAD))
                    .rounded_full()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .cursor_pointer()
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        let next = if *hovered {
                            if this.active_modal.is_some() {
                                return;
                            }
                            Some(f_ix)
                        } else if this.hovered_folder_ix == Some(f_ix) {
                            None
                        } else {
                            return;
                        };
                        let cleared_other = *hovered
                            && (this.hovered_sidebar_row.is_some()
                                || this.hovered_section_ix.is_some());
                        if this.hovered_folder_ix != next || cleared_other {
                            this.hovered_folder_ix = next;
                            if *hovered {
                                this.hovered_sidebar_row = None;
                                this.hovered_section_ix = None;
                            }
                            cx.notify();
                        }
                    }))
                    .tooltip(move |w, cx| {
                        let hint = if folder_missing {
                            crate::i18n::tr(
                                lang,
                                "Folder not found on disk · Click Re-link to point chats to the real path",
                                "Carpeta no encontrada en disco · Pulsa Re-vincular para apuntar los chats a la ruta real",
                            )
                        } else {
                            crate::i18n::tr(
                                lang,
                                "Double-click to open Project Hub",
                                "Doble clic para abrir Project Hub",
                            )
                        };
                        make_wrapped_tooltip(
                            format!("{folder_path_tip} · {total_in_folder} chats\n{hint}"),
                            w,
                            cx,
                        )
                    })
                    .when(is_cur_folder, |d| d.bg(active_folder_bg))
                    .when(!is_cur_folder, |d| d.hover(move |s| s.bg(row_hover_bg)))
                    .on_drag(drag_folder_payload, move |drag, _pos, _window, cx| {
                        let name = drag.name.clone();
                        cx.new(move |_| DraggedProjectFolderPreview { name })
                    })
                    .drag_over::<DraggedProjectFolder>(|style, _, _, cx| {
                        style
                            .bg(cx.theme().primary.opacity(0.14))
                            .border_t_2()
                            .border_color(cx.theme().primary)
                    })
                    .on_drop(cx.listener(move |this, dragged: &DraggedProjectFolder, _, cx| {
                        this.drop_project_onto_target(&dragged.path, &f_drop_proj, cx);
                    }))
                    .drag_over::<DraggedThread>(|style, _, _, cx| {
                        style
                            .bg(cx.theme().primary.opacity(0.18))
                            .border_1()
                            .border_color(cx.theme().primary)
                    })
                    .on_drop(cx.listener(move |this, dragged: &DraggedThread, _, cx| {
                        this.move_thread_to_dir(dragged.thread_id, f_drop.clone(), cx);
                    }))
                    .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, _window, cx| {
                        // Double-click is handled on `on_mouse_down` (before `.on_drag` can
                        // swallow `ClickEvent::click_count`); ignore the 2nd click here so it
                        // does not collapse the folder right after opening Project Hub.
                        if ev.click_count() >= 2 {
                            return;
                        }
                        if count == 0 {
                            if this.working_dir != f_toggle {
                                this.working_dir = f_toggle.clone();
                                this.refresh_workspace_entries(cx);
                            }
                            this.collapsed_folders.remove(&f_toggle);
                        } else if this.collapsed_folders.contains(&f_toggle) {
                            this.collapsed_folders.remove(&f_toggle);
                            if this.working_dir != f_toggle {
                                this.working_dir = f_toggle.clone();
                                this.refresh_workspace_entries(cx);
                            }
                        } else {
                            this.collapsed_folders.insert(f_toggle.clone());
                        }
                        this.save_workspace_snapshot();
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(ui_px(ICON_GAP))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &gpui::MouseDownEvent, window, cx| {
                                    if ev.click_count >= 2 {
                                        cx.stop_propagation();
                                        this.collapsed_folders.remove(&f_dbl);
                                        this.open_project_hub(f_dbl.clone(), window, cx);
                                        this.save_workspace_snapshot();
                                    }
                                }),
                            )
                            .child({
                                let theme_pal = crate::theme::current_palette();
                                let folder_col = if is_cur_folder {
                                    crate::duotone_icons::theme_icon_color(
                                        &theme_pal,
                                        crate::duotone_icons::IconRole::Folder,
                                        true,
                                        cx.theme().foreground,
                                        muted,
                                    )
                                } else if is_expanded {
                                    crate::duotone_icons::theme_icon_color(
                                        &theme_pal,
                                        crate::duotone_icons::IconRole::Neutral,
                                        true,
                                        cx.theme().foreground,
                                        muted,
                                    )
                                } else {
                                    crate::duotone_icons::theme_icon_color(
                                        &theme_pal,
                                        crate::duotone_icons::IconRole::Folder,
                                        false,
                                        cx.theme().foreground,
                                        muted,
                                    )
                                };
                                if let Some(icon) = project_icon {
                                    Icon::new(icon).size(ui_px(NAV_ICON)).text_color(folder_col).into_any_element()
                                } else {
                                    gpui::svg()
                                    .data(if is_expanded || is_cur_folder {
                                        SIDEBAR_FOLDER_OPEN_SVG
                                    } else {
                                        SIDEBAR_FOLDER_CLOSED_SVG
                                    })
                                    .size(ui_px(NAV_ICON))
                                    .flex_shrink_0()
                                    .text_color(folder_col).into_any_element()
                                }
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_xs()
                                    .font_weight(if is_cur_folder {
                                        gpui::FontWeight::MEDIUM
                                    } else {
                                        gpui::FontWeight::NORMAL
                                    })
                                    .text_color(if is_cur_folder {
                                        cx.theme().foreground
                                    } else {
                                        gpui::Hsla { alpha: 0.80, ..cx.theme().foreground }
                                    })
                                    .truncate()
                                    .child(folder_name),
                            )
                            .when(folder_missing && !is_folder_hovered, |r| {
                                r.child(
                                    sidebar_action(("folder-missing-relink", f_ix))
                                        .ghost()
                                        .icon(LucideIconName::TriangleAlert)
                                        .tooltip(crate::i18n::tr(
                                            lang,
                                            "Folder missing on disk · Click to relink",
                                            "Carpeta faltante en disco · Clic para re-vincular",
                                        ))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.relink_project_folder_dialog(
                                                f_relink_badge.clone(),
                                                cx,
                                            );
                                        })),
                                )
                            })
                            .when(is_pinned_folder && !is_folder_hovered, |r| {
                                r.child(
                                    Icon::new(LucideIconName::Pin)
                                        .size(ui_px(11.))
                                        .flex_shrink_0()
                                        .text_color(cx.theme().primary),
                                )
                            })
                            .when(!is_expanded && any_running && !is_folder_hovered, |r| {
                                r.child(
                                    div()
                                        .flex_shrink_0()
                                        .child(crate::usage_ring::sidebar_eq_bars(
                                            ("sb-folder-eq", f_ix),
                                            gpui::rgb_to_hsla(eq_bar_col),
                                        )),
                                )
                            })
                            .when(!is_expanded && any_error && !is_folder_hovered, |r| {
                                r.child(
                                    div()
                                        .flex_shrink_0()
                                        .size(ui_px(5.))
                                        .rounded_full()
                                        .bg(err_dot_col),
                                )
                            })
                            .when(!is_expanded && unread_ready > 0 && !is_folder_hovered, |r| {
                                r.child(
                                    div()
                                        .flex_shrink_0()
                                        .px_1p5()
                                        .py(ui_px(0.5))
                                        .rounded_full()
                                        .bg(unread_pill_bg)
                                        .text_size(ui_px(9.5))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(unread_pill_fg)
                                        .child(unread_ready.to_string()),
                                )
                            }),
                    )
                    // In-flow hover actions so long project names cleanly truncate with `...`
                    // instead of rendering behind the hover buttons.
                    .when(is_folder_hovered, |row| {
                        row.child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_0p5()
                            .when(folder_missing, |r| {
                                r.child(
                                    sidebar_action(("folder-relink-proj", f_ix))
                                        .ghost()
                                        .icon(LucideIconName::FolderOpen)
                                        .tooltip(crate::i18n::tr(
                                            lang,
                                            "Relink missing folder",
                                            "Re-vincular carpeta faltante",
                                        ))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.relink_project_folder_dialog(
                                                f_relink.clone(),
                                                cx,
                                            );
                                        })),
                                )
                            })
                            .child(
                                sidebar_action(("folder-pin-proj", f_ix))
                                    .when(is_pinned_folder, |b| b.primary())
                                    .when(!is_pinned_folder, |b| b.ghost())
                                    .icon(LucideIconName::Pin)
                                    .tooltip(if is_pinned_folder {
                                        crate::i18n::tr(lang, "Unpin project", "Desfijar proyecto")
                                    } else {
                                        crate::i18n::tr(lang, "Pin project", "Fijar proyecto")
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.toggle_pin_project(&f_pin, cx);
                                    })),
                            )
                            .child(
                                sidebar_action(("folder-open-hub", f_ix))
                                    .ghost()
                                    .icon(LucideIconName::SlidersHorizontal)
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "Project hub (files, cloud, memory, instructions)",
                                        "Menú del proyecto (archivos, cloud, memoria, instrucciones)",
                                    ))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.open_project_hub(f_hub.clone(), window, cx);
                                    })),
                            )
                            .child(
                                sidebar_action(("folder-new-chat", f_ix))
                                    .ghost()
                                    .icon(LucideIconName::Plus)
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "New chat in this project",
                                        "Nuevo chat en este proyecto",
                                    ))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.new_chat_in_folder(f_new.clone(), window, cx);
                                    })),
                            )
                            .when(can_close_project, |r| {
                                r.child(
                                    sidebar_action(("folder-close-proj", f_ix))
                                        .ghost()
                                        .icon(LucideIconName::Close)
                                        .tooltip(crate::i18n::tr(
                                            lang,
                                            "Move project to Trash (15d recovery)",
                                            "Mover proyecto a la papelera (recuperable 15d)",
                                        ))
                                        .on_click(cx.listener(move |_, _, window, cx| {
                                            cx.stop_propagation();
                                            let path = f_close.clone();
                                            let info = crate::i18n::t(
                                                "Move this project and its conversations to Trash? Files on disk will be kept.",
                                                "¿Mover este proyecto y sus conversaciones a la papelera? Se conservarán los archivos del disco.",
                                            );
                                            let owner = cx.weak_entity();
                                            let proj_name = short_file_label(&path.to_string_lossy());
                                            super::confirm_removal::ask(format!("{proj_name}\n{info}"), true, false, window, cx, move |_, _, cx| {
                                                let _ = owner.update(cx, |this, cx| {
                                                    if this.open_projects.contains(&path) {
                                                        this.close_project(&path, cx);
                                                    }
                                                });
                                            });
                                        })),
                                )
                            }),
                        )
                    }),
            )
            // Hijos de la carpeta indentados limpiamente sin línea vertical.
            .when(is_expanded && count > 0, |grp| {
                let visible_iter: Vec<&ChatThread> = if show_all_in_folder {
                    folder_threads.to_vec()
                } else {
                    let mut shown: Vec<&ChatThread> =
                        folder_threads.iter().copied().take(visible_limit).collect();
                    if let Some(active_id) = self.active_thread
                        && !shown.iter().any(|t| t.id == active_id)
                        && let Some(active_th) =
                            folder_threads.iter().copied().find(|t| t.id == active_id)
                    {
                        shown.push(active_th);
                    }
                    shown
                };
                let hidden_count = if show_all_in_folder {
                    0
                } else {
                    count.saturating_sub(visible_iter.len())
                };
                grp.child(
                    v_flex()
                        .pl(ui_px(14.))
                        .mt(ui_px(1.5))
                        .mb(ui_px(3.))
                        .gap(ui_px(crate::theme::controls::ROW_GAP))
                        .children(visible_iter.into_iter().map(|t| {
                            self.render_sidebar_thread_row(t, 1, is_dark, cx)
                        }))
                        .when(hidden_count > 0 || (show_all_in_folder && count > visible_limit), |list| {
                            list.child(
                                div()
                                    .id(("folder-toggle-all", f_ix))
                                    .px_3()
                                    .py(ui_px(3.5))
                                    .rounded_full()
                                    .cursor_pointer()
                                    .text_size(ui_px(10.))
                                    .text_color(gpui::Hsla { alpha: 0.65, ..muted })
                                    .hover(move |s| s.bg(row_hover_bg))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if !this.expanded_folder_all.remove(&f_more) {
                                            this.expanded_folder_all.insert(f_more.clone());
                                        }
                                        cx.notify();
                                    }))
                                    .child(if hidden_count > 0 {
                                        if lang == crate::i18n::UiLanguage::En {
                                            format!("Show all ({count})")
                                        } else {
                                            format!("Ver todos ({count})")
                                        }
                                    } else {
                                        crate::i18n::tr(lang, "Show less", "Mostrar menos").to_string()
                                    }),
                            )
                        }),
                )
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assign_and_reorder_project_sections_cleanly() {
        let mut sections = vec![
            ProjectSection {
                id: "s1".into(),
                name: "Clientes".into(),
                projects: vec!["/repo/a".into()],
                collapsed: true,
            },
            ProjectSection {
                id: "s2".into(),
                name: "Personal".into(),
                projects: vec![],
                collapsed: true,
            },
        ];

        assign_project_path_in_sections(&mut sections, "/repo/a", Some("s2"));
        assert!(sections[0].projects.is_empty());
        assert_eq!(sections[1].projects, vec!["/repo/a"]);
        assert!(!sections[1].collapsed);

        assign_project_path_in_sections(&mut sections, "/repo/a", None);
        assert!(sections[1].projects.is_empty());

        assert!(reorder_project_section(&mut sections, "s2", -1));
        assert_eq!(sections[0].id, "s2");
        assert!(!reorder_project_section(&mut sections, "s2", -1));

        // Drag-and-drop section reordering
        sections.push(ProjectSection {
            id: "s3".into(),
            name: "Archivo".into(),
            projects: vec![],
            collapsed: false,
        });
        assert!(drop_section_onto_section(&mut sections, "s3", "s2"));
        assert_eq!(
            sections.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            vec!["s3", "s2", "s1"]
        );
        assert!(!drop_section_onto_section(&mut sections, "s3", "s3"));
    }

    #[test]
    fn reorder_and_drop_projects_inside_and_outside_sections() {
        let mut sections = vec![ProjectSection {
            id: "s1".into(),
            name: "Clientes".into(),
            projects: vec!["/repo/a".into(), "/repo/b".into(), "/repo/c".into()],
            collapsed: false,
        }];
        let mut open_projects = vec![
            PathBuf::from("/repo/a"),
            PathBuf::from("/repo/x"),
            PathBuf::from("/repo/b"),
            PathBuf::from("/repo/y"),
            PathBuf::from("/repo/z"),
        ];

        // Reorder inside section
        assert!(reorder_project_in_section(&mut sections, "s1", "/repo/c", -1));
        assert_eq!(sections[0].projects, vec!["/repo/a", "/repo/c", "/repo/b"]);

        // Drag-and-drop inside section: move /repo/b onto /repo/a -> moves before /repo/a
        assert!(drop_project_onto_project(
            &mut sections,
            &mut open_projects,
            Path::new("/repo/b"),
            Path::new("/repo/a"),
        ));
        assert_eq!(sections[0].projects, vec!["/repo/b", "/repo/a", "/repo/c"]);

        // Reorder unassigned projects outside sections (skips assigned entries cleanly)
        assert!(reorder_unassigned_project(
            &sections,
            &mut open_projects,
            Path::new("/repo/y"),
            -1,
        ));
        let unassigned: Vec<&str> = open_projects
            .iter()
            .filter(|p| !sections[0].projects.iter().any(|s| s == &p.display().to_string()))
            .map(|p| p.to_str().unwrap())
            .collect();
        assert_eq!(unassigned, vec!["/repo/y", "/repo/x", "/repo/z"]);

        // Drag-and-drop unassigned /repo/z onto /repo/y -> moves before /repo/y
        assert!(drop_project_onto_project(
            &mut sections,
            &mut open_projects,
            Path::new("/repo/z"),
            Path::new("/repo/y"),
        ));
        let unassigned_after: Vec<&str> = open_projects
            .iter()
            .filter(|p| !sections[0].projects.iter().any(|s| s == &p.display().to_string()))
            .map(|p| p.to_str().unwrap())
            .collect();
        assert_eq!(unassigned_after, vec!["/repo/z", "/repo/y", "/repo/x"]);

        // Drag project from inside section onto an unassigned project -> detaches and places at target
        assert!(drop_project_onto_project(
            &mut sections,
            &mut open_projects,
            Path::new("/repo/a"),
            Path::new("/repo/y"),
        ));
        assert_eq!(sections[0].projects, vec!["/repo/b", "/repo/c"]);
        let pos_a = open_projects.iter().position(|p| p == Path::new("/repo/a")).unwrap();
        let pos_y = open_projects.iter().position(|p| p == Path::new("/repo/y")).unwrap();
        assert!(pos_a <= pos_y);
    }

    #[test]
    fn multi_expand_auto_reveal_and_relink_collections() {
        let mut open_projects = vec![PathBuf::from("/repo/a"), PathBuf::from("/repo/b")];
        let mut collapsed = HashSet::from([PathBuf::from("/repo/a")]);
        let mut pinned = HashSet::from([PathBuf::from("/repo/a")]);
        let mut expanded_all = HashSet::from([PathBuf::from("/repo/a")]);
        let mut sections = vec![ProjectSection {
            id: "s1".into(),
            name: "Suite".into(),
            projects: vec!["/repo/a".into()],
            collapsed: true,
        }];

        // Collapsed folder and collapsed section both hide /repo/a, while /repo/b stays visible-expanded.
        assert!(!is_folder_visible_expanded(
            Path::new("/repo/a"),
            &open_projects,
            &collapsed,
            &sections
        ));
        assert!(is_folder_visible_expanded(
            Path::new("/repo/b"),
            &open_projects,
            &collapsed,
            &sections
        ));

        // Auto-reveal expands both the folder and its parent section without collapsing /repo/b.
        expand_project_and_section(Path::new("/repo/a"), &mut collapsed, &mut sections);
        assert!(!sections[0].collapsed);
        assert!(is_folder_visible_expanded(
            Path::new("/repo/a"),
            &open_projects,
            &collapsed,
            &sections
        ));
        assert!(is_folder_visible_expanded(
            Path::new("/repo/b"),
            &open_projects,
            &collapsed,
            &sections
        ));

        // Relinking /repo/a -> /repo/a-real preserves section, pin, expanded_all, and order.
        relink_project_in_collections(
            Path::new("/repo/a"),
            Path::new("/repo/a-real"),
            &mut open_projects,
            &mut sections,
            &mut pinned,
            &mut collapsed,
            &mut expanded_all,
        );
        assert_eq!(open_projects, vec![PathBuf::from("/repo/a-real"), PathBuf::from("/repo/b")]);
        assert_eq!(sections[0].projects, vec!["/repo/a-real"]);
        assert!(pinned.contains(Path::new("/repo/a-real")));
        assert!(expanded_all.contains(Path::new("/repo/a-real")));
    }
}
