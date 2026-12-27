//! Projects & Rules settings modal (master-detail with General, Rules, and Advanced tabs).

use orchestrator_runtime::project_config::{
    ProjectConfig, load_project_config, save_project_config,
};

use super::project_hub::{
    cached_project_config, cached_project_learned_rules, cached_workspace_hooks_state,
    invalidate_project_config_cache, invalidate_project_learned_rules_cache,
    invalidate_workspace_hooks_cache,
};
use super::*;

mod advanced;
mod general;
mod header;
mod list;
mod rules;

use self::general::{DropdownOption, project_dropdown_popover};

impl AgentCockpitApp {
    pub(in crate::app) fn open_projects_modal(
        &mut self,
        target: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selected = target
            .or_else(|| {
                let active = self
                    .active_thread_ref()
                    .map(|t| t.working_dir.clone())
                    .unwrap_or_else(|| self.working_dir.clone());
                if !is_general_chat_dir(&active) {
                    Some(active)
                } else {
                    self.open_projects
                        .iter()
                        .find(|p| self.in_space(p) && !is_general_chat_dir(p))
                        .cloned()
                }
            })
            .unwrap_or_else(|| self.working_dir.clone());

        self.select_project_in_modal(selected, window, cx);
        self.active_modal = Some(ActiveModal::Projects);
        cx.notify();
    }

    /// Opens a focused, single-project settings modal when invoked from a Project Hub.
    pub(in crate::app) fn open_project_settings_modal(
        &mut self,
        target: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_project_in_modal(target, window, cx);
        self.active_modal = Some(ActiveModal::ProjectSettings);
        cx.notify();
    }

    pub(in crate::app) fn select_project_in_modal(
        &mut self,
        dir: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        invalidate_project_config_cache(&dir);
        invalidate_project_learned_rules_cache(&dir);
        invalidate_workspace_hooks_cache(&dir);
        let cfg = cached_project_config(&dir);
        let verify_val = cfg.verify_command.clone().unwrap_or_default();
        let instr_val = cfg.custom_instructions.clone().unwrap_or_default();
        self.project_modal_selected = Some(dir);
        self.pin_rule_notice = None;
        self.pin_editor_owner = None;
        self.pin_rule_input.update(cx, |i, cx| i.set_value("", window, cx));
        self.project_verify_input.update(cx, |i, cx| i.set_value(verify_val, window, cx));
        self.project_instr_input.update(cx, |i, cx| i.set_value(instr_val, window, cx));
        cx.notify();
    }

    pub(in crate::app) fn current_modal_project_dir(&self) -> PathBuf {
        self.project_modal_selected.clone().unwrap_or_else(|| {
            self.active_thread_ref()
                .map(|t| t.working_dir.clone())
                .unwrap_or_else(|| self.working_dir.clone())
        })
    }

    pub(super) fn update_modal_project_config(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut ProjectConfig),
    ) {
        let dir = self.current_modal_project_dir();
        if is_general_chat_dir(&dir) {
            return;
        }
        let mut cfg = load_project_config(&dir);
        f(&mut cfg);
        match save_project_config(&dir, &cfg) {
            Ok(()) => {
                invalidate_project_config_cache(&dir);
                self.attach_notice = None;
            }
            Err(e) => self.attach_notice = Some(e),
        }
        cx.notify();
    }

    pub(in crate::app) fn save_project_modal_text_fields(&mut self, cx: &mut Context<Self>) {
        let verify = self.project_verify_input.read(cx).value().trim().to_string();
        let instr = self.project_instr_input.read(cx).value().trim().to_string();
        self.update_modal_project_config(cx, |cfg| {
            cfg.verify_command = if verify.is_empty() { None } else { Some(verify) };
            cfg.custom_instructions = if instr.is_empty() { None } else { Some(instr) };
        });
    }

    /// Applies per-project defaults when starting a new chat.
    pub(in crate::app) fn apply_project_defaults_for_new_chat(&mut self, dir: &Path) {
        self.access = self.default_access;
        if is_general_chat_dir(dir) {
            return;
        }
        let cfg = load_project_config(dir);
        if cfg.is_empty() {
            return;
        }
        if let Some(ref prof) = cfg.permission_profile {
            if let Some(p) = match prof.as_str() {
                "read_only" => Some(PermissionProfile::SafeReadOnly),
                "accept_edits" => Some(PermissionProfile::AcceptEdits),
                "full_access" => Some(PermissionProfile::FullAutoBypass),
                _ => None,
            } {
                self.access = p;
            }
        }
        if let Some(ref eff) = cfg.default_effort {
            self.effort_choice = match eff.as_str() {
                "low" => Some("low"),
                "medium" => Some("medium"),
                "high" => Some("high"),
                "xhigh" => Some("xhigh"),
                "max" => Some("max"),
                "ultra" => Some("ultra"),
                _ => None,
            };
        }
        if let Some(ref wanted) = cfg.default_model {
            if wanted.eq_ignore_ascii_case("auto") {
                self.auto_mode = true;
            } else if let Some(ix) = self.available_models().iter().position(|m| {
                m.id.eq_ignore_ascii_case(wanted) || m.label.eq_ignore_ascii_case(wanted)
            }) {
                self.selected_model_ix = ix;
                self.new_chat_model = None;
                self.auto_mode = false;
            }
        }
    }

    pub(in crate::app) fn render_projects_modal(
        &self,
        show_project_list: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let lang = self.ui_language;

        let selected_dir = self.current_modal_project_dir();
        let projects: Vec<PathBuf> = if show_project_list {
            let mut list: Vec<PathBuf> = self
                .open_projects
                .iter()
                .filter(|p| self.in_space(p) && !is_general_chat_dir(p))
                .cloned()
                .collect();
            for p in [&self.working_dir, &selected_dir] {
                if !is_general_chat_dir(p) && !list.contains(p) {
                    list.insert(0, p.clone());
                }
            }
            list.retain(|p| self.in_space(p));
            list
        } else {
            Vec::new()
        };

        let is_real_project = !is_general_chat_dir(&selected_dir);
        let selected_name = selected_dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| selected_dir.display().to_string());
        let cfg = if is_real_project { cached_project_config(&selected_dir) } else { ProjectConfig::default() };
        let proj_rules = if is_real_project { cached_project_learned_rules(&selected_dir) } else { Vec::new() };
        let active_tab = self.projects_modal_tab;
        let tab_specs = [
            (ProjectsModalTab::GeneralModel, "General"),
            (ProjectsModalTab::RulesInstructions, crate::i18n::tr(lang, "Rules", "Reglas")),
            (ProjectsModalTab::McpVerification, crate::i18n::tr(lang, "Advanced", "Avanzado")),
        ];

        h_flex()
            .w_full().min_w_0().items_start().gap_4()
            .when(show_project_list, |row| {
                row.child(self.render_projects_list(&projects, &selected_dir, is_dark, fg, muted, cx))
            })
            .child(
                v_flex()
                    .flex_1().min_w_0().gap_3()
                    .child(self.render_project_header(
                        &selected_dir, &selected_name, is_real_project, &cfg, is_dark, fg, muted, cx,
                    ))
                    .when(is_real_project, |col| {
                        col.child(h_flex().w_full().items_center().child(
                            settings_segmented_shell(is_dark).children(
                                tab_specs.into_iter().enumerate().map(|(ix, (tab, lbl))| {
                                    settings_segment(("proj-modal-tab", ix), active_tab == tab, lbl, is_dark, fg, muted)
                                        .child(lbl)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.projects_modal_tab = tab;
                                            cx.notify();
                                        }))
                                }),
                            ),
                        ))
                    })
                    .when(is_real_project && active_tab == ProjectsModalTab::GeneralModel, |col| {
                        col.child(self.render_project_general_tab(&cfg, is_dark, fg, muted, cx))
                    })
                    .when(is_real_project && active_tab == ProjectsModalTab::RulesInstructions, |col| {
                        col.child(self.render_project_rules_tab(&proj_rules, is_dark, fg, muted, cx))
                    })
                    .when(is_real_project && active_tab == ProjectsModalTab::McpVerification, |col| {
                        col.child(self.render_project_advanced_tab(&selected_dir, &cfg, is_dark, fg, muted, cx))
                    }),
            )
    }
}
