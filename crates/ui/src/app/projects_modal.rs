//! Modal dedicado de Configuración por Proyecto (`Proyectos`) accesible desde el menú inferior.
//!
//! Centraliza reglas persistentes (`.cockpit/rules/learned.md`), defaults del
//! proyecto (`.cockpit/project.json`: permisos, modelo, esfuerzo, Caveman, MCP ligero),
//! puentes MCP específicos del repo, comando de verificación Stop-Gate e instrucciones/hooks.

use crate::readability::ui_px;
use super::*;
use orchestrator_runtime::project_config::{
    ProjectConfig, load_project_config, save_project_config,
};
use super::project_hub::{
    cached_project_config, cached_project_learned_rules, cached_workspace_hooks_state,
    invalidate_project_config_cache, invalidate_project_learned_rules_cache,
    invalidate_workspace_hooks_cache,
};

const QUICK_PROJECT_BRIDGES: &[&str] = &[
    "roblox-studio",
    "blender",
    "unity-mcp",
    "godot-mcp",
    "chrome-devtools",
    "playwright",
    "supabase",
    "github",
    "figma",
    "canva",
    "google-workspace",
    "excel",
    "notion",
];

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

    /// Opens a focused, single-project settings modal (no all-projects list, no general settings sidebar)
    /// when invoked from inside a specific Project Hub.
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
        self.project_modal_selected = Some(dir.clone());
        self.pin_rule_notice = None;
        self.pin_editor_owner = None;
        self.pin_rule_input.update(cx, |i, cx| i.set_value("", window, cx));
        self.project_verify_input
            .update(cx, |i, cx| i.set_value(verify_val, window, cx));
        self.project_instr_input
            .update(cx, |i, cx| i.set_value(instr_val, window, cx));
        cx.notify();
    }

    pub(in crate::app) fn current_modal_project_dir(&self) -> PathBuf {
        self.project_modal_selected.clone().unwrap_or_else(|| {
            self.active_thread_ref()
                .map(|t| t.working_dir.clone())
                .unwrap_or_else(|| self.working_dir.clone())
        })
    }

    fn update_modal_project_config(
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
            Err(e) => {
                self.attach_notice = Some(e);
            }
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

    /// Aplica los defaults configurados en `<proyecto>/.cockpit/project.json` al abrir un chat nuevo.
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
            let target = match prof.as_str() {
                "read_only" => Some(PermissionProfile::SafeReadOnly),
                "accept_edits" => Some(PermissionProfile::AcceptEdits),
                "full_access" => Some(PermissionProfile::FullAutoBypass),
                _ => None,
            };
            if let Some(p) = target {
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
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let surface = modal_surface_bg(is_dark);
        let row_hover = pal.row_hover;
        let lang = self.ui_language;
        let ok_col = gpui::rgb_to_hsla(if is_dark { rgb(0x4ade80) } else { rgb(0x16a34a) });

        let selected_dir = self.current_modal_project_dir();
        // Lista deduplicada de proyectos reales abiertos (solo cuando se muestra el selector global).
        let projects: Vec<PathBuf> = if show_project_list {
            let mut list: Vec<PathBuf> = self
                .open_projects
                .iter()
                .filter(|p| self.in_space(p) && !is_general_chat_dir(p))
                .cloned()
                .collect();
            if !is_general_chat_dir(&self.working_dir) && !list.contains(&self.working_dir) {
                list.insert(0, self.working_dir.clone());
            }
            if !is_general_chat_dir(&selected_dir) && !list.contains(&selected_dir) {
                list.insert(0, selected_dir.clone());
            }
            list.retain(|p|self.in_space(p));
            list
        } else {
            Vec::new()
        };

        let is_real_project = !is_general_chat_dir(&selected_dir);
        let is_active_project = selected_dir == self.working_dir
            || self
                .active_thread_ref()
                .is_some_and(|t| t.working_dir == selected_dir);
        let selected_name = selected_dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| selected_dir.display().to_string());

        let cfg = if is_real_project {
            cached_project_config(&selected_dir)
        } else {
            ProjectConfig::default()
        };
        let proj_rules = if is_real_project {
            cached_project_learned_rules(&selected_dir)
        } else {
            Vec::new()
        };
        let current_model_now = self.current_model();
        let current_model_id = current_model_now.id.clone();
        let current_model_label = compact_model_label(current_model_now.kind, &current_model_now.label);


        // Puentes candidatos: globales activos + populares de proyecto + ya configurados en el proyecto.
        let mut bridge_ids: Vec<String> = Vec::new();
        for b in bridges::CATALOG {
            let global_on = self.bridge_state.get(b.id).is_some_and(|s| s.enabled);
            if global_on
                || QUICK_PROJECT_BRIDGES.contains(&b.id)
                || cfg.enabled_bridges.iter().any(|x| x == b.id)
            {
                bridge_ids.push(b.id.to_string());
            }
        }
        for extra in &cfg.enabled_bridges {
            if !bridge_ids.iter().any(|b| b.eq_ignore_ascii_case(extra)) {
                bridge_ids.push(extra.clone());
            }
        }

        let (trust_status, has_hooks) = if is_real_project {
            let (trust, hooks) = cached_workspace_hooks_state(&selected_dir);
            (Some(trust), hooks)
        } else {
            (None, false)
        };
        let is_trusted_hooks = matches!(
            trust_status,
            Some(orchestrator_runtime::hooks::TrustStatus::Trusted)
        );

        let pill_btn = |id: gpui::ElementId, label: String, active: bool| {
            div()
                .id(id)
                .px_2p5()
                .py(ui_px(4.))
                .rounded(crate::theme::radius::compact())
                .cursor_pointer()
                .text_size(ui_px(11.))
                .border_1()
                .border_color(if active {
                    pal.row_active_border
                } else {
                    pal.hairline
                })
                .when(active, |d| {
                    d.bg(pal.pill_active_bg)
                        .text_color(fg)
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                })
                .when(!active, |d| {
                    d.bg(pal.pill_bg)
                        .text_color(muted)
                        .hover(move |s| s.bg(row_hover).text_color(fg))
                })
                .child(label)
        };

        let section_card = || {
            v_flex()
                .w_full()
                .p_3p5()
                .gap_2p5()
                .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                .bg(surface)
                .border_1()
                .border_color(pal.hairline)
        };

        h_flex()
            .w_full()
            .min_w_0()
            .items_start()
            .gap_4()
            // ── COLUMNA IZQUIERDA: LISTA DE PROYECTOS (solo en vista global Proyectos) ──
            .when(show_project_list, |row| {
                row.child(
                v_flex()
                    .w(ui_px(232.))
                    .flex_shrink_0()
                    .gap_2()
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .px_1()
                            .child(
                                div()
                                    .text_size(ui_px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(muted)
                                    .child(crate::i18n::tr(lang, "PROJECTS", "PROYECTOS")),
                            )
                            .child(
                                Button::new("proj-modal-add-folder")
                                    .xsmall()
                                    .ghost()
                                    .label(crate::i18n::tr(lang, "+ Folder", "+ Carpeta"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.add_project_folder_dialog(window, cx);
                                    })),
                            ),
                    )
                    .child(
                        v_flex()
                            .w_full()
                            .gap(ui_px(3.))
                            .children(projects.iter().enumerate().map(|(ix, proj)| {
                                let p_click = proj.clone();
                                let is_sel = *proj == selected_dir;
                                let is_cur = *proj == self.working_dir;
                                let pname = proj
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or_else(|| proj.display().to_string());
                                let p_rules = cached_project_learned_rules(proj).len();
                                let p_has_cfg = !cached_project_config(proj).is_empty();
                                let badge = if p_rules > 0 {
                                    format!("{p_rules}")
                                } else if p_has_cfg {
                                    "Cfg".into()
                                } else {
                                    String::new()
                                };
                                let tip = proj.display().to_string();
                                h_flex()
                                    .id(("proj-modal-item", ix))
                                    .w_full()
                                    .h(ui_px(34.))
                                    .px_2p5()
                                    .rounded(crate::theme::radius::control())
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .cursor_pointer()
                                    .border_1()
                                    .border_color(if is_sel {
                                        pal.row_active_border
                                    } else {
                                        rgba(0x00000000)
                                    })
                                    .when(is_sel, |d| d.bg(pal.row_active))
                                    .when(!is_sel, |d| d.hover(move |s| s.bg(row_hover)))
                                    .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.select_project_in_modal(p_click.clone(), window, cx);
                                    }))
                                    .child(
                                        h_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                Icon::new(LucideIconName::FolderOpen)
                                                    .size(ui_px(13.))
                                                    .text_color(if is_sel { fg } else { muted }),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_xs()
                                                    .font_weight(if is_sel {
                                                        gpui::FontWeight::SEMIBOLD
                                                    } else {
                                                        gpui::FontWeight::NORMAL
                                                    })
                                                    .text_color(if is_sel {
                                                        fg
                                                    } else {
                                                        gpui::Hsla { alpha: 0.86, ..fg }
                                                    })
                                                    .child(pname),
                                            ),
                                    )
                                    .child(
                                        h_flex()
                                            .flex_shrink_0()
                                            .items_center()
                                            .gap_1()
                                            .when(is_cur, |r| {
                                                r.child(
                                                    div()
                                                        .size(ui_px(6.))
                                                        .rounded_full()
                                                        .bg(ok_col),
                                                )
                                            })
                                            .when(!badge.is_empty(), |r| {
                                                r.child(menu_pill_badge(
                                                    badge,
                                                    p_rules > 0 || p_has_cfg,
                                                    false,
                                                    is_dark,
                                                    fg,
                                                    muted,
                                                ))
                                            }),
                                    )
                            })),
                    )
                    .when(projects.is_empty(), |col| {
                        col.child(
                            div()
                                .p_2p5()
                                .rounded(crate::theme::radius::control())
                                .bg(surface)
                                .border_1()
                                .border_color(pal.hairline)
                                .text_size(ui_px(11.))
                                .text_color(muted)
                                .child(crate::i18n::tr(
                                    lang,
                                    "Add a project folder to configure per-project rules, bridges and defaults.",
                                    "Añade una carpeta para configurar reglas, puentes y defaults por proyecto.",
                                )),
                        )
                    })
                    .child(
                        div()
                            .mt_1()
                            .p_2p5()
                            .rounded(crate::theme::radius::control())
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .text_size(ui_px(10.5))
                            .line_height(ui_px(14.5))
                            .text_color(muted)
                            .child(crate::i18n::tr(
                                lang,
                                "The AI can also update rules and project settings directly from chat via its MCP harness.",
                                "La IA también puede añadir, editar o quitar reglas y ajustes del proyecto directamente desde el chat.",
                            )),
                    ),
                )
            })
            // ── COLUMNA DERECHA: DETALLE DEL PROYECTO SELECCIONADO ───────────────
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_3()
                    // Cabecera del proyecto
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(ui_px(2.))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(fg)
                                                    .truncate()
                                                    .child(if is_real_project {
                                                        selected_name.clone()
                                                    } else {
                                                        crate::i18n::tr(
                                                            lang,
                                                            "General chats (no folder)",
                                                            "Chats generales (sin carpeta)",
                                                        )
                                                        .into()
                                                    }),
                                            )
                                            .when(is_active_project && is_real_project, |r| {
                                                r.child(menu_pill_badge(
                                                    crate::i18n::tr(lang, "Active", "Activo"),
                                                    true,
                                                    true,
                                                    is_dark,
                                                    fg,
                                                    muted,
                                                ))
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(ui_px(10.5))
                                            .text_color(muted)
                                            .truncate()
                                            .child(selected_dir.display().to_string()),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_1p5()
                                    .when(is_real_project && selected_dir != self.working_dir, |r| {
                                        let dir_act = selected_dir.clone();
                                        r.child(
                                            Button::new("proj-modal-activate")
                                                .xsmall()
                                                .ghost()
                                                .label(crate::i18n::tr(lang, "Set active", "Activar"))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.ensure_project_open(&dir_act);
                                                    this.working_dir = dir_act.clone();
                                                    this.reveal_project_in_sidebar(&dir_act);
                                                    this.refresh_workspace_entries(cx);
                                                    this.save_workspace_snapshot();
                                                    cx.notify();
                                                })),
                                        )
                                    })
                                    .when(is_real_project && !cfg.is_empty(), |r| {
                                        r.child(
                                            Button::new("proj-modal-reset-cfg")
                                                .xsmall()
                                                .ghost()
                                                .label(crate::i18n::tr(lang, "Reset", "Restablecer"))
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    let dir = this.current_modal_project_dir();
                                                    let _ = save_project_config(
                                                        &dir,
                                                        &ProjectConfig::default(),
                                                    );
                                                    invalidate_project_config_cache(&dir);
                                                    this.select_project_in_modal(dir, window, cx);
                                                })),
                                        )
                                    }),
                            ),
                    )
                    // ── BARRA DE PESTAÑAS DEL PROYECTO ──────────────────────────
                    .when(is_real_project, |col| {
                        let active_tab = self.projects_modal_tab;
                        col.child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .flex_wrap()
                                .gap_2()
                                .child(
                                    h_flex()
                                        .p(ui_px(3.))
                                        .gap(ui_px(2.))
                                        .rounded_full()
                                        .bg(surface)
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .children(ProjectsModalTab::ALL.into_iter().enumerate().map(
                                            |(ix, tab)| {
                                                let sel = active_tab == tab;
                                                div()
                                                    .id(("proj-modal-tab", ix))
                                                    .px_3()
                                                    .py(ui_px(4.))
                                                    .rounded_full()
                                                    .cursor_pointer()
                                                    .text_size(ui_px(11.5))
                                                    .font_weight(if sel {
                                                        gpui::FontWeight::SEMIBOLD
                                                    } else {
                                                        gpui::FontWeight::MEDIUM
                                                    })
                                                    .when(sel, |d| {
                                                        d.bg(pal.row_active)
                                                            .border_1()
                                                            .border_color(pal.row_active_border)
                                                            .text_color(fg)
                                                    })
                                                    .when(!sel, |d| {
                                                        d.border_1()
                                                            .border_color(rgba(0x00000000))
                                                            .text_color(muted)
                                                            .hover(move |s| {
                                                                s.bg(row_hover).text_color(fg)
                                                            })
                                                    })
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.projects_modal_tab = tab;
                                                        cx.notify();
                                                    }))
                                                    .child(tab.label(lang))
                                            },
                                        )),
                                ),
                        )
                    })
                    // ── PESTAÑA 1: GENERAL Y MODELO (DEFAULTS DEL PROYECTO) ─────
                    .when(
                        is_real_project
                            && self.projects_modal_tab == ProjectsModalTab::GeneralModel,
                        |col| {
                            let perm_now = cfg.permission_profile.as_deref();
                            let eff_now = cfg.default_effort.as_deref();
                            let model_now = cfg.default_model.as_deref();
                            let cur_id_btn = current_model_id.clone();

                            col.child(
                                section_card()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(crate::i18n::tr(
                                                lang,
                                                "Project defaults (.cockpit/project.json)",
                                                "Defaults del proyecto (.cockpit/project.json)",
                                            )),
                                    )
                                    // Permisos
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .flex_wrap()
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(muted)
                                                    .child(crate::i18n::tr(
                                                        lang,
                                                        "Permissions",
                                                        "Permisos",
                                                    )),
                                            )
                                            .child(
                                                h_flex()
                                                    .flex_wrap()
                                                    .items_center()
                                                    .gap_1()
                                                    .children(
                                                        [
                                                            (
                                                                None,
                                                                crate::i18n::tr(
                                                                    lang, "Inherit", "Heredar",
                                                                ),
                                                            ),
                                                            (
                                                                Some("read_only"),
                                                                crate::i18n::tr(
                                                                    lang,
                                                                    "Read-only",
                                                                    "Lectura",
                                                                ),
                                                            ),
                                                            (
                                                                Some("accept_edits"),
                                                                crate::i18n::tr(
                                                                    lang, "Edit", "Editar",
                                                                ),
                                                            ),
                                                            (Some("full_access"), "Turbo"),
                                                        ]
                                                        .into_iter()
                                                        .enumerate()
                                                        .map(|(ix, (val, lbl))| {
                                                            let active = perm_now == val;
                                                            pill_btn(
                                                                ("proj-perm", ix).into(),
                                                                lbl.to_string(),
                                                                active,
                                                            )
                                                            .on_click(cx.listener(
                                                                move |this, _, _, cx| {
                                                                    this.update_modal_project_config(
                                                                        cx,
                                                                        |c| {
                                                                            c.permission_profile =
                                                                                val.map(
                                                                                    str::to_string,
                                                                                );
                                                                        },
                                                                    );
                                                                },
                                                            ))
                                                        }),
                                                    ),
                                            ),
                                    )
                                    // Modelo
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .flex_wrap()
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(muted)
                                                    .child(crate::i18n::tr(
                                                        lang,
                                                        "Default model",
                                                        "Modelo por defecto",
                                                    )),
                                            )
                                            .child(
                                                h_flex()
                                                    .flex_wrap()
                                                    .items_center()
                                                    .gap_1()
                                                    .child(
                                                        pill_btn(
                                                            "proj-model-inherit".into(),
                                                            crate::i18n::tr(
                                                                lang, "Inherit", "Heredar",
                                                            )
                                                            .into(),
                                                            model_now.is_none(),
                                                        )
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.update_modal_project_config(
                                                                cx,
                                                                |c| {
                                                                    c.default_model = None;
                                                                },
                                                            );
                                                        })),
                                                    )
                                                    .child(
                                                        pill_btn(
                                                            "proj-model-auto".into(),
                                                            "Auto".into(),
                                                            model_now.is_some_and(|m| {
                                                                m.eq_ignore_ascii_case("auto")
                                                            }),
                                                        )
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.update_modal_project_config(
                                                                cx,
                                                                |c| {
                                                                    c.default_model =
                                                                        Some("auto".into());
                                                                },
                                                            );
                                                        })),
                                                    )
                                                    .child(
                                                        pill_btn(
                                                            "proj-model-current".into(),
                                                            format!(
                                                                "{} ({})",
                                                                crate::i18n::tr(
                                                                    lang,
                                                                    "Use current",
                                                                    "Usar actual"
                                                                ),
                                                                current_model_label
                                                            ),
                                                            model_now.is_some_and(|m| {
                                                                m.eq_ignore_ascii_case(
                                                                    &current_model_id,
                                                                )
                                                            }),
                                                        )
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                let id = cur_id_btn.clone();
                                                                this.update_modal_project_config(
                                                                    cx,
                                                                    |c| {
                                                                        c.default_model = Some(id);
                                                                    },
                                                                );
                                                            },
                                                        )),
                                                    )
                                                    .when_some(
                                                        model_now.filter(|m| {
                                                            !m.eq_ignore_ascii_case("auto")
                                                                && !m.eq_ignore_ascii_case(
                                                                    &current_model_id,
                                                                )
                                                        }),
                                                        |r, custom_m| {
                                                            r.child(menu_pill_badge(
                                                                custom_m.to_string(),
                                                                true,
                                                                true,
                                                                is_dark,
                                                                fg,
                                                                muted,
                                                            ))
                                                        },
                                                    ),
                                            ),
                                    )
                                    // Esfuerzo
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .flex_wrap()
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(muted)
                                                    .child(crate::i18n::tr(
                                                        lang,
                                                        "Effort for new chats",
                                                        "Esfuerzo para chats nuevos",
                                                    )),
                                            )
                                            .child(
                                                h_flex()
                                                    .flex_wrap()
                                                    .items_center()
                                                    .gap_1()
                                                    .children(
                                                        [
                                                            (
                                                                None,
                                                                crate::i18n::tr(
                                                                    lang, "Inherit", "Heredar",
                                                                ),
                                                            ),
                                                            (Some("auto"), "Auto"),
                                                            (
                                                                Some("low"),
                                                                crate::i18n::tr(
                                                                    lang, "Low", "Bajo",
                                                                ),
                                                            ),
                                                            (
                                                                Some("medium"),
                                                                crate::i18n::tr(
                                                                    lang, "Med", "Medio",
                                                                ),
                                                            ),
                                                            (
                                                                Some("high"),
                                                                crate::i18n::tr(
                                                                    lang, "High", "Alto",
                                                                ),
                                                            ),
                                                            (Some("max"), "Max"),
                                                        ]
                                                        .into_iter()
                                                        .enumerate()
                                                        .map(|(ix, (val, lbl))| {
                                                            pill_btn(
                                                                ("proj-eff", ix).into(),
                                                                lbl.to_string(),
                                                                eff_now == val,
                                                            )
                                                            .on_click(cx.listener(
                                                                move |this, _, _, cx| {
                                                                    this.update_modal_project_config(
                                                                        cx,
                                                                        |c| {
                                                                            c.default_effort = val
                                                                                .map(
                                                                                    str::to_string,
                                                                                );
                                                                        },
                                                                    );
                                                                },
                                                            ))
                                                        }),
                                                    ),
                                            ),
                                    )
                                    // Caveman + MCP ligero
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .flex_wrap()
                                            .items_center()
                                            .justify_between()
                                            .gap_3()
                                            .child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(muted)
                                                            .child("Caveman:"),
                                                    )
                                                    .children(
                                                        [
                                                            (
                                                                None,
                                                                crate::i18n::tr(
                                                                    lang, "Inherit", "Heredar",
                                                                ),
                                                            ),
                                                            (Some(true), "ON"),
                                                            (Some(false), "OFF"),
                                                        ]
                                                        .into_iter()
                                                        .enumerate()
                                                        .map(|(ix, (val, lbl))| {
                                                            pill_btn(
                                                                ("proj-cav", ix).into(),
                                                                lbl.to_string(),
                                                                cfg.caveman_mode == val,
                                                            )
                                                            .on_click(cx.listener(
                                                                move |this, _, _, cx| {
                                                                    this.update_modal_project_config(
                                                                        cx,
                                                                        |c| {
                                                                            c.caveman_mode = val;
                                                                        },
                                                                    );
                                                                },
                                                            ))
                                                        }),
                                                    ),
                                            )
                                            .child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(muted)
                                                            .child(crate::i18n::tr(
                                                                lang,
                                                                "Lean MCP:",
                                                                "MCP ligero:",
                                                            )),
                                                    )
                                                    .children(
                                                        [
                                                            (
                                                                None,
                                                                crate::i18n::tr(
                                                                    lang, "Inherit", "Heredar",
                                                                ),
                                                            ),
                                                            (Some(true), "ON"),
                                                            (Some(false), "OFF"),
                                                        ]
                                                        .into_iter()
                                                        .enumerate()
                                                        .map(|(ix, (val, lbl))| {
                                                            pill_btn(
                                                                ("proj-lean", ix).into(),
                                                                lbl.to_string(),
                                                                cfg.lean_mcp == val,
                                                            )
                                                            .on_click(cx.listener(
                                                                move |this, _, _, cx| {
                                                                    this.update_modal_project_config(
                                                                        cx,
                                                                        |c| {
                                                                            c.lean_mcp = val;
                                                                        },
                                                                    );
                                                                },
                                                            ))
                                                        }),
                                                    ),
                                            ),
                                    ),
                            )
                        },
                    )
                    // ── PESTAÑA 2: REGLAS E INSTRUCCIONES ───────────────────────
                    .when(
                        is_real_project
                            && self.projects_modal_tab == ProjectsModalTab::RulesInstructions,
                        |col| {
                            col.child(
                                section_card()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(crate::i18n::tr(
                                                lang,
                                                "Project rules",
                                                "Reglas del proyecto",
                                            )),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(muted)
                                            .whitespace_normal()
                                            .child(crate::i18n::tr(
                                                lang,
                                                "Applies to every chat in this project. Use the pin in a chat to set rules just for it.",
                                                "Se aplican a todos los chats del proyecto. Usa la chincheta del chat para fijar reglas solo allí.",
                                            )),
                                    )
                                    .child(self.render_rule_editor(&proj_rules, true, cx)),
                            )
                            .child(
                                section_card()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(crate::i18n::tr(
                                                lang,
                                                "Instructions for all project chats",
                                                "Instrucciones para todos los chats del proyecto",
                                            )),
                                    )
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div().flex_1().min_w_0().child(
                                                    Input::new(&self.project_instr_input).small(),
                                                ),
                                            )
                                            .child(
                                                Button::new("proj-save-instr")
                                                    .small()
                                                    .ghost()
                                                    .label(crate::i18n::tr(
                                                        lang, "Save", "Guardar",
                                                    ))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.save_project_modal_text_fields(cx);
                                                    })),
                                            ),
                                    ),
                            )
                        },
                    )
                    // ── PESTAÑA 3: MCP Y VERIFICACIÓN ───────────────────────────
                    .when(
                        is_real_project
                            && self.projects_modal_tab == ProjectsModalTab::McpVerification,
                        |col| {
                            col.child(
                                section_card()
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .child(
                                                v_flex()
                                                    .gap(ui_px(1.))
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(fg)
                                                            .child(crate::i18n::tr(
                                                                lang,
                                                                "Project MCP bridges",
                                                                "Puentes MCP del proyecto",
                                                            )),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(ui_px(10.5))
                                                            .text_color(muted)
                                                            .child(crate::i18n::tr(
                                                                lang,
                                                                "Empty = inherit global bridges. Pick a subset to reduce noise and tokens.",
                                                                "Vacío = hereda globales. Marca solo los que usa este repo para ahorrar tokens.",
                                                            )),
                                                    ),
                                            )
                                            .child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .child(menu_pill_badge(
                                                        if cfg.enabled_bridges.is_empty() {
                                                            crate::i18n::tr(
                                                                lang,
                                                                "Inherit global",
                                                                "Heredando globales",
                                                            )
                                                            .into()
                                                        } else {
                                                            format!(
                                                                "{} ON",
                                                                cfg.enabled_bridges.len()
                                                            )
                                                        },
                                                        !cfg.enabled_bridges.is_empty(),
                                                        !cfg.enabled_bridges.is_empty(),
                                                        is_dark,
                                                        fg,
                                                        muted,
                                                    ))
                                                    .when(!cfg.enabled_bridges.is_empty(), |r| {
                                                        r.child(
                                                            Button::new("proj-bridges-clear")
                                                                .xsmall()
                                                                .ghost()
                                                                .label(crate::i18n::tr(
                                                                    lang, "Inherit", "Heredar",
                                                                ))
                                                                .on_click(cx.listener(
                                                                    |this, _, _, cx| {
                                                                        this.update_modal_project_config(
                                                                            cx,
                                                                            |c| {
                                                                                c.enabled_bridges
                                                                                    .clear();
                                                                            },
                                                                        );
                                                                    },
                                                                )),
                                                        )
                                                    }),
                                            ),
                                    )
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .flex_wrap()
                                            .gap_1p5()
                                            .children(bridge_ids.iter().enumerate().map(
                                                |(ix, bid)| {
                                                    let selected = cfg
                                                        .enabled_bridges
                                                        .iter()
                                                        .any(|x| x.eq_ignore_ascii_case(bid));
                                                    let display = bridges::CATALOG
                                                        .iter()
                                                        .find(|b| b.id == bid)
                                                        .map(|b| b.name.to_string())
                                                        .unwrap_or_else(|| bid.clone());
                                                    let bid_click = bid.clone();
                                                    pill_btn(
                                                        ("proj-br", ix).into(),
                                                        display,
                                                        selected,
                                                    )
                                                    .on_click(cx.listener(
                                                        move |this, _, _, cx| {
                                                            let id = bid_click.clone();
                                                            this.update_modal_project_config(
                                                                cx,
                                                                |c| {
                                                                    if let Some(pos) = c
                                                                        .enabled_bridges
                                                                        .iter()
                                                                        .position(|x| {
                                                                            x.eq_ignore_ascii_case(
                                                                                &id,
                                                                            )
                                                                        })
                                                                    {
                                                                        c.enabled_bridges
                                                                            .remove(pos);
                                                                    } else {
                                                                        c.enabled_bridges.push(id);
                                                                    }
                                                                },
                                                            );
                                                        },
                                                    ))
                                                },
                                            )),
                                    ),
                            )
                            .child(
                                section_card()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(crate::i18n::tr(
                                                lang,
                                                "Verification & workspace hooks",
                                                "Verificación y hooks del proyecto",
                                            )),
                                    )
                                    .child(
                                        v_flex()
                                            .w_full()
                                            .gap(ui_px(4.))
                                            .child(
                                                div()
                                                    .text_size(ui_px(10.5))
                                                    .text_color(muted)
                                                    .child(crate::i18n::tr(
                                                        lang,
                                                        "Verification command (Stop-Gate)",
                                                        "Comando de verificación (Stop-Gate)",
                                                    )),
                                            )
                                            .child(
                                                h_flex()
                                                    .w_full()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        div().flex_1().min_w_0().child(
                                                            Input::new(&self.project_verify_input)
                                                                .small(),
                                                        ),
                                                    )
                                                    .child(
                                                        Button::new("proj-save-verify")
                                                            .small()
                                                            .ghost()
                                                            .label(crate::i18n::tr(
                                                                lang, "Save", "Guardar",
                                                            ))
                                                            .on_click(cx.listener(
                                                                |this, _, _, cx| {
                                                                    this.save_project_modal_text_fields(
                                                                        cx,
                                                                    );
                                                                },
                                                            )),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .pt_1()
                                            .border_t_1()
                                            .border_color(pal.hairline)
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        Icon::new(LucideIconName::ShieldCheck)
                                                            .size(ui_px(13.))
                                                            .text_color(if is_trusted_hooks {
                                                                ok_col
                                                            } else {
                                                                muted
                                                            }),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(fg)
                                                            .child(if !has_hooks {
                                                                crate::i18n::tr(
                                                                    lang,
                                                                    "Workspace hooks (.cockpit/hooks.json): none",
                                                                    "Hooks del proyecto (.cockpit/hooks.json): ninguno",
                                                                )
                                                            } else if is_trusted_hooks {
                                                                crate::i18n::tr(
                                                                    lang,
                                                                    "Workspace hooks (.cockpit/hooks.json): trusted",
                                                                    "Hooks del proyecto (.cockpit/hooks.json): confiado",
                                                                )
                                                            } else {
                                                                crate::i18n::tr(
                                                                    lang,
                                                                    "Workspace hooks (.cockpit/hooks.json): needs approval",
                                                                    "Hooks del proyecto (.cockpit/hooks.json): requiere aprobación",
                                                                )
                                                            }),
                                                    ),
                                            )
                                            .when(has_hooks, |r| {
                                                let is_trusted = is_trusted_hooks;
                                                let dir_trust = selected_dir.clone();
                                                r.child(
                                                    Button::new("proj-hooks-trust-btn")
                                                        .xsmall()
                                                        .ghost()
                                                        .label(if is_trusted {
                                                            crate::i18n::tr(
                                                                lang, "Revoke", "Revocar",
                                                            )
                                                        } else {
                                                            crate::i18n::tr(
                                                                lang, "Trust", "Confiar",
                                                            )
                                                        })
                                                        .on_click(cx.listener(
                                                            move |_, _, _, cx| {
                                                                if is_trusted {
                                                                    let _ = orchestrator_runtime::hooks::untrust_workspace(
                                                                        &dir_trust,
                                                                    );
                                                                } else {
                                                                    let _ = orchestrator_runtime::hooks::trust_workspace(
                                                                        &dir_trust,
                                                                    );
                                                                }
                                                                invalidate_workspace_hooks_cache(
                                                                    &dir_trust,
                                                                );
                                                                cx.notify();
                                                            },
                                                        )),
                                                )
                                            }),
                                    ),
                            )
                        },
                    ),
            )
    }
}
