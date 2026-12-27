//! Advanced tab: MCP bridges, Stop-Gate verification command, workspace hooks, Caveman & Lean MCP.

use crate::readability::ui_px;
use super::*;

const QUICK_PROJECT_BRIDGES: &[&str] = &[
    "roblox-studio", "blender", "unity-mcp", "godot-mcp", "chrome-devtools", "playwright",
    "supabase", "github", "figma", "canva", "google-workspace", "excel", "notion",
];

fn tri_state_dropdown<F>(
    pop_id: &'static str,
    trigger_id: &'static str,
    row_prefix: &'static str,
    current: Option<bool>,
    lang: crate::i18n::UiLanguage,
    is_dark: bool,
    fg: gpui::Hsla,
    muted: gpui::Hsla,
    view: gpui::Entity<AgentCockpitApp>,
    on_select: F,
) -> gpui::AnyElement
where
    F: Fn(&mut AgentCockpitApp, Option<bool>, &mut Context<AgentCockpitApp>) + Clone + 'static,
{
    let inherit = crate::i18n::tr(lang, "Inherit", "Heredar");
    let yes = crate::i18n::tr(lang, "Yes", "Sí");
    let current_lbl: SharedString = match current {
        None => inherit.into(),
        Some(true) => yes.into(),
        Some(false) => "No".into(),
    };
    let opts = vec![
        DropdownOption { value: None, label: inherit.into(), selected: current.is_none() },
        DropdownOption { value: Some(true), label: yes.into(), selected: current == Some(true) },
        DropdownOption { value: Some(false), label: "No".into(), selected: current == Some(false) },
    ];
    project_dropdown_popover(
        pop_id, trigger_id, row_prefix, current_lbl, opts, is_dark, fg, muted, view, on_select,
    )
    .into_any_element()
}

impl AgentCockpitApp {
    pub(super) fn render_project_advanced_tab(
        &self,
        selected_dir: &Path,
        cfg: &ProjectConfig,
        is_dark: bool,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let pal = floating_palette(is_dark);
        let view = cx.entity().clone();
        let ok_dot = if is_dark { rgb(0x4ade80) } else { rgb(0x16a34a) };
        let warn_dot = if is_dark { rgb(0xfbbf24) } else { rgb(0xd97706) };
        let idle_dot = if is_dark { rgb(0x64748b) } else { rgb(0x94a3b8) };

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

        let (trust_status, has_hooks) = cached_workspace_hooks_state(selected_dir);
        let is_trusted_hooks = matches!(
            trust_status,
            orchestrator_runtime::hooks::TrustStatus::Trusted
        );
        let (hooks_label, hooks_dot) = if !has_hooks {
            (crate::i18n::tr(lang, "None", "Ninguno"), idle_dot)
        } else if is_trusted_hooks {
            (crate::i18n::tr(lang, "Trusted", "Confiado"), ok_dot)
        } else {
            (crate::i18n::tr(lang, "Needs approval", "Requiere aprobación"), warn_dot)
        };

        let dir_trust = selected_dir.to_path_buf();
        let hooks_control = h_flex()
            .items_center().gap_2()
            .child(settings_status_text(hooks_label, hooks_dot, muted))
            .when(has_hooks, |r| {
                r.child(
                    settings_soft_button(
                        "proj-hooks-trust-btn",
                        if is_trusted_hooks {
                            crate::i18n::tr(lang, "Revoke", "Revocar")
                        } else {
                            crate::i18n::tr(lang, "Trust", "Confiar")
                        },
                        is_dark,
                        fg,
                    )
                    .on_click(cx.listener(move |_, _, _, cx| {
                        if is_trusted_hooks {
                            let _ = orchestrator_runtime::hooks::untrust_workspace(&dir_trust);
                        } else {
                            let _ = orchestrator_runtime::hooks::trust_workspace(&dir_trust);
                        }
                        invalidate_workspace_hooks_cache(&dir_trust);
                        cx.notify();
                    })),
                )
            });

        let cav_control = tri_state_dropdown(
            "proj-cav-pop", "proj-cav-trigger", "proj-cav",
            cfg.caveman_mode, lang, is_dark, fg, muted, view.clone(),
            |this, val, cx| this.update_modal_project_config(cx, |c| c.caveman_mode = val),
        );
        let lean_control = tri_state_dropdown(
            "proj-lean-pop", "proj-lean-trigger", "proj-lean",
            cfg.lean_mcp, lang, is_dark, fg, muted, view,
            |this, val, cx| this.update_modal_project_config(cx, |c| c.lean_mcp = val),
        );

        v_flex()
            .w_full().gap_3()
            // 1. MCP bridges
            .child(
                v_flex()
                    .w_full().gap_2().pb_3().border_b_1().border_color(pal.hairline)
                    .child(
                        h_flex()
                            .w_full().items_center().justify_between().gap_2()
                            .child(
                                v_flex().flex_1().min_w_0().gap(px(2.))
                                    .child(
                                        div().text_size(ui_px(13.)).font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(fg)
                                            .child(crate::i18n::tr(lang, "MCP bridges", "Puentes MCP")),
                                    )
                                    .child(
                                        div().text_size(ui_px(11.5)).text_color(muted).truncate()
                                            .child(crate::i18n::tr(
                                                lang,
                                                "Empty inherits global bridges. Pick a subset for this repo.",
                                                "Vacío hereda globales. Marca solo los que usa este repo.",
                                            )),
                                    ),
                            )
                            .when(!cfg.enabled_bridges.is_empty(), |r| {
                                r.child(
                                    settings_soft_button(
                                        "proj-bridges-clear",
                                        crate::i18n::tr(lang, "Inherit global", "Heredar globales"),
                                        is_dark,
                                        fg,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.update_modal_project_config(cx, |c| c.enabled_bridges.clear());
                                    })),
                                )
                            }),
                    )
                    .child(
                        h_flex().w_full().flex_wrap().gap_1p5().children(
                            bridge_ids.iter().enumerate().map(|(ix, bid)| {
                                let selected = cfg.enabled_bridges.iter().any(|x| x.eq_ignore_ascii_case(bid));
                                let display = bridges::CATALOG
                                    .iter().find(|b| b.id == bid)
                                    .map(|b| b.name.to_string())
                                    .unwrap_or_else(|| bid.clone());
                                let bid_click = bid.clone();
                                settings_select_card(("proj-br", ix), selected, is_dark)
                                    .px_2p5().py(ui_px(5.)).cursor_pointer()
                                    .text_size(ui_px(11.5))
                                    .font_weight(if selected {
                                        gpui::FontWeight::MEDIUM
                                    } else {
                                        gpui::FontWeight::NORMAL
                                    })
                                    .text_color(if selected { fg } else { muted })
                                    .child(display)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let id = bid_click.clone();
                                        this.update_modal_project_config(cx, |c| {
                                            if let Some(pos) = c.enabled_bridges.iter().position(|x| x.eq_ignore_ascii_case(&id)) {
                                                c.enabled_bridges.remove(pos);
                                            } else {
                                                c.enabled_bridges.push(id);
                                            }
                                        });
                                    }))
                            }),
                        ),
                    ),
            )
            // 2. Stop-Gate verification command
            .child(
                v_flex()
                    .w_full().gap_2().pb_3().border_b_1().border_color(pal.hairline)
                    .child(
                        div().text_size(ui_px(13.)).font_weight(gpui::FontWeight::MEDIUM).text_color(fg)
                            .child(crate::i18n::tr(
                                lang,
                                "Verification command (Stop-Gate)",
                                "Comando de verificación (Stop-Gate)",
                            )),
                    )
                    .child(
                        h_flex().w_full().items_center().gap_2()
                            .child(div().flex_1().min_w_0().child(Input::new(&self.project_verify_input).small()))
                            .child(
                                settings_soft_button(
                                    "proj-save-verify",
                                    crate::i18n::tr(lang, "Save", "Guardar"),
                                    is_dark,
                                    fg,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.save_project_modal_text_fields(cx);
                                })),
                            ),
                    ),
            )
            // 3. Hooks + Caveman + Lean MCP
            .child(
                v_flex().w_full()
                    .child(div().w_full().border_b_1().border_color(pal.hairline).child(settings_row(
                        crate::i18n::tr(lang, "Workspace hooks", "Hooks del proyecto"),
                        None,
                        hooks_control.into_any_element(),
                        fg,
                        muted,
                    )))
                    .child(div().w_full().border_b_1().border_color(pal.hairline).child(settings_row(
                        "Caveman",
                        Some(crate::i18n::tr(
                            lang,
                            "Ultra-concise responses for this project.",
                            "Respuestas ultraconcisas en este proyecto.",
                        ).into()),
                        cav_control,
                        fg,
                        muted,
                    )))
                    .child(settings_row(
                        crate::i18n::tr(lang, "Lean MCP", "MCP ligero"),
                        Some(crate::i18n::tr(
                            lang,
                            "Expose minimal MCP schema to save tokens.",
                            "Expone el esquema MCP mínimo para ahorrar tokens.",
                        ).into()),
                        lean_control,
                        fg,
                        muted,
                    )),
            )
    }
}
