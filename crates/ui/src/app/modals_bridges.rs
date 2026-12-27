// cockpit-size: La cuadrícula comparte filtros, estado de conexión y callbacks GPUI con la barra de búsqueda.
//! Modal visual en cuadrícula de 3 columnas con íconos oficiales HiDPI, barra superior minimalista,
//! búsqueda instantánea y filtros segmentados por categoría para administrar puentes MCP.

use crate::readability::ui_px;
use gpui::ColorExt;

use super::*;
use crate::bridge_icons::{bridge_visual_meta, render_bridge_icon};

fn bridge_matches_group(cat: &str, group: BridgesCategoryFilter) -> bool {
    match group {
        BridgesCategoryFilter::All => true,
        BridgesCategoryFilter::Code3d => {
            matches!(cat, "Desarrollo" | "Juegos y 3D" | "Media y Ciencia")
        }
        BridgesCategoryFilter::OfficeWeb => {
            matches!(cat, "Ofimática" | "Diseño" | "Navegador")
        }
        BridgesCategoryFilter::Custom => false,
    }
}

fn clean_ui_copy(raw: &str) -> String {
    raw.replace('`', "")
}

impl AgentCockpitApp {
    pub(in crate::app) fn render_bridges_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let surface = modal_surface_bg(is_dark);
        let icon_well_bg = if is_dark { rgba(0xffffff0a) } else { rgba(0x00000005) };
        let editing = self.bridge_edit;
        let blender_addon_ok = bridges::blender_addon_installed();
        let chrome_mode = bridges::detect_chrome_attach_mode_cached();
        let chrome_live = !matches!(chrome_mode, bridges::ChromeAttachMode::IsolatedProfile);

        let skills_count = self.skills.len();
        let active_catalog_bridges = self.bridge_state.values().filter(|b| b.enabled).count();
        let active_custom_bridges = self.custom_bridges.iter().filter(|b| b.enabled).count();
        let active_bridges = active_catalog_bridges + active_custom_bridges;
        let total_bridges = bridges::CATALOG.len();
        let active_group = self.bridges_category_filter;
        let query = self
            .bridge_search_input
            .read(cx)
            .value()
            .trim()
            .to_ascii_lowercase();

        let filtered_custom_indices: Vec<usize> = if matches!(
            active_group,
            BridgesCategoryFilter::All | BridgesCategoryFilter::Custom
        ) {
            self.custom_bridges
                .iter()
                .enumerate()
                .filter(|(_, cb)| {
                    if query.is_empty() {
                        return true;
                    }
                    cb.name.to_ascii_lowercase().contains(&query)
                        || cb.id.to_ascii_lowercase().contains(&query)
                        || cb.command_or_url.to_ascii_lowercase().contains(&query)
                        || cb.kind.to_ascii_lowercase().contains(&query)
                })
                .map(|(ix, _)| ix)
                .collect()
        } else {
            Vec::new()
        };

        let filtered_indices: Vec<usize> = bridges::CATALOG
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                if !bridge_matches_group(b.category, active_group) {
                    return false;
                }
                if query.is_empty() {
                    return true;
                }
                b.name.to_ascii_lowercase().contains(&query)
                    || b.id.to_ascii_lowercase().contains(&query)
                    || b.category.to_ascii_lowercase().contains(&query)
                    || b.description.to_ascii_lowercase().contains(&query)
                    || b.note.to_ascii_lowercase().contains(&query)
            })
            .map(|(ix, _)| ix)
            .collect();

        let total_all = total_bridges + self.custom_bridges.len();
        let editing_name = editing
            .and_then(|id| bridges::CATALOG.iter().find(|b| b.id == id))
            .map(|b| b.name)
            .unwrap_or_else(|| crate::i18n::t("Configure bridge", "Configurar puente"));

        let active_status = if lang == crate::i18n::UiLanguage::En {
            format!("{active_bridges} active")
        } else {
            format!("{active_bridges} activos")
        };

        let overflow_menu = {
            let view = cx.entity().clone();
            let tip = crate::i18n::tr(lang, "More actions", "Más acciones");
            let chrome_label: SharedString = match chrome_mode {
                bridges::ChromeAttachMode::WorkCdp => {
                    crate::i18n::tr(lang, "Work Chrome (live)", "Chrome Trabajo (activo)").into()
                }
                bridges::ChromeAttachMode::PersonalCdp(port)
                | bridges::ChromeAttachMode::PersonalAutoConnect(port) => {
                    if lang == crate::i18n::UiLanguage::En {
                        format!("Your Chrome :{port}").into()
                    } else {
                        format!("Tu Chrome :{port}").into()
                    }
                }
                bridges::ChromeAttachMode::IsolatedProfile => {
                    crate::i18n::tr(lang, "Open Chrome", "Abrir Chrome").into()
                }
            };
            style_menu_popover(
                Popover::new("bridges-overflow-popover").anchor(Anchor::BottomRight),
                is_dark,
            )
            .trigger(
                Button::new("bridges-overflow-trigger")
                    .xsmall()
                    .ghost()
                    .rounded_full()
                    .size(ui_px(28.))
                    .px_0()
                    .accessibility_label(tip)
                    .tooltip(tip)
                    .label("⋯"),
            )
            .content(move |_, window, pop_cx| {
                let dark_now = pop_cx.theme().is_dark();
                let pop_pal = floating_palette(dark_now);
                let pop_theme = crate::theme::current_palette();
                let pop_fg = pop_cx.theme().foreground;
                let pop_muted = pop_cx.theme().muted_foreground;
                let hover = pop_pal.row_hover;
                let (codemode_now, lean_now) = {
                    let app = view.read(pop_cx);
                    (app.is_codemode_enabled(), app.lean_mcp)
                };

                let menu_row = |id: &'static str, icon: LucideIconName, label: SharedString| {
                    cockpit_button::keyboard_button(h_flex().id(id), label.clone())
                        .w_full()
                        .px_2()
                        .h(ui_px(30.))
                        .gap_2()
                        .items_center()
                        .rounded(crate::theme::radius::control())
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover))
                        .child(
                            Icon::new(icon)
                                .size(ui_px(14.))
                                .flex_shrink_0()
                                .text_color(pop_muted),
                        )
                        .child(div().text_xs().text_color(pop_fg).child(label))
                };

                let v_chrome = view.clone();
                let v_json = view.clone();
                let v_sync = view.clone();
                let v_acc = view.clone();
                let v_skills = view.clone();
                let v_code = view.clone();
                let v_lean = view.clone();

                v_flex()
                    .w(clamped_popover_w(268., window))
                    .gap(ui_px(2.))
                    .child(
                        cockpit_button::keyboard_button(
                            h_flex().id("bridges-pop-chrome"),
                            chrome_label.clone(),
                        )
                        .w_full()
                        .px_2()
                        .h(ui_px(30.))
                        .gap_2()
                        .items_center()
                        .rounded(crate::theme::radius::control())
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover))
                        .child(status_dot(if chrome_live {
                            pop_theme.ok
                        } else {
                            rgba(0x71717aff)
                        }))
                        .child(div().text_xs().text_color(pop_fg).child(chrome_label.clone()))
                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                            pop.dismiss(window, cx);
                            v_chrome.update(cx, |this, cx| {
                                this.launch_chrome_work_action(cx);
                            });
                        })),
                    )
                    .child(
                        menu_row(
                            "bridges-pop-json",
                            LucideIconName::Copy,
                            crate::i18n::tr(lang, "Import JSON", "Importar JSON").into(),
                        )
                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                            pop.dismiss(window, cx);
                            v_json.update(cx, |this, cx| {
                                let clip = cx
                                    .read_from_clipboard()
                                    .and_then(|item| item.text())
                                    .unwrap_or_default();
                                match bridges::import_mcp_servers_json(&clip) {
                                    Ok(names) => {
                                        this.custom_bridges = bridges::load_custom_bridges();
                                        this.bridge_notice = Some(
                                            if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                format!("✓ Imported {} MCP(s): {}", names.len(), names.join(", "))
                                            } else {
                                                format!("✓ Importados {} MCP(s): {}", names.len(), names.join(", "))
                                            },
                                        );
                                    }
                                    Err(err) => {
                                        this.bridge_notice = Some(err);
                                    }
                                }
                                cx.notify();
                            });
                        })),
                    )
                    .child(
                        menu_row(
                            "bridges-pop-sync",
                            LucideIconName::RefreshCw,
                            crate::i18n::tr(lang, "Sync to AGY", "Sincronizar").into(),
                        )
                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                            pop.dismiss(window, cx);
                            v_sync.update(cx, |this, cx| {
                                this.sync_bridges_to_antigravity(cx);
                            });
                        })),
                    )
                    .child(
                        menu_row(
                            "bridges-pop-accounts",
                            LucideIconName::User,
                            crate::i18n::tr(lang, "Accounts", "Cuentas").into(),
                        )
                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                            pop.dismiss(window, cx);
                            v_acc.update(cx, |this, cx| {
                                this.active_modal = Some(ActiveModal::Accounts);
                                this.refresh_all_accounts_telemetry(cx);
                                cx.notify();
                            });
                        })),
                    )
                    .child(
                        menu_row(
                            "bridges-pop-skills",
                            LucideIconName::Sparkles,
                            format!("Skills · {skills_count}").into(),
                        )
                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                            pop.dismiss(window, cx);
                            v_skills.update(cx, |this, cx| {
                                this.active_modal = Some(ActiveModal::Skills);
                                cx.notify();
                            });
                        })),
                    )
                    .child(div().my_1().h(px(1.)).w_full().bg(pop_pal.hairline))
                    .child(
                        div().px_2().child(settings_row(
                            "Code Mode",
                            Some(
                                crate::i18n::tr(
                                    lang,
                                    "2 tools · ~90% fewer tokens",
                                    "2 tools · ~90% menos tokens",
                                )
                                .into(),
                            ),
                            settings_switch("bridges-pop-codemode", codemode_now, "Code Mode", dark_now)
                                .on_click(pop_cx.listener(move |_, _, _, cx| {
                                    v_code.update(cx, |this, cx| {
                                        this.toggle_codemode(cx);
                                    });
                                }))
                                .into_any_element(),
                            pop_fg,
                            pop_muted,
                        )),
                    )
                    .child(
                        div().px_2().child(settings_row(
                            crate::i18n::tr(lang, "Lean MCP", "MCP Ligero"),
                            Some(
                                crate::i18n::tr(
                                    lang,
                                    "Cockpit MCP only",
                                    "Solo MCP de Cockpit",
                                )
                                .into(),
                            ),
                            settings_switch("bridges-pop-lean", lean_now, "Lean MCP", dark_now)
                                .on_click(pop_cx.listener(move |_, _, _, cx| {
                                    v_lean.update(cx, |this, cx| {
                                        this.lean_mcp = !this.lean_mcp;
                                        this.save_workspace_snapshot();
                                        cx.notify();
                                    });
                                }))
                                .into_any_element(),
                            pop_fg,
                            pop_muted,
                        )),
                    )
            })
        };

        v_flex()
            .gap_3()
            // ── Single clean top bar: Search + quiet active count + Primary + Nueva + Overflow ⋯ ──
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_1p5()
                            .pl_2p5()
                            .pr_1()
                            .rounded(crate::theme::radius::control())
                            .bg(surface)
                            .border_1()
                            .border_color(pal.hairline)
                            .child(
                                Icon::new(LucideIconName::Search)
                                    .size(ui_px(13.5))
                                    .text_color(muted),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&self.bridge_search_input).appearance(false)),
                            ),
                    )
                    .child(settings_status_text(
                        active_status,
                        if active_bridges > 0 {
                            theme_pal.ok
                        } else {
                            rgba(0x71717aff)
                        },
                        muted,
                    ))
                    .child(
                        Button::new("modal-new-custom-bridge")
                            .xsmall()
                            .rounded_full()
                            .primary()
                            .icon(LucideIconName::Plus)
                            .label(if self.show_new_bridge_form {
                                crate::i18n::tr(lang, "Hide", "Ocultar")
                            } else {
                                crate::i18n::tr(lang, "New", "Nueva")
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_new_bridge_form = !this.show_new_bridge_form;
                                cx.notify();
                            })),
                    )
                    .child(overflow_menu),
            )
            // ── Category segmented tabs ──
            .child(
                settings_segmented_shell(is_dark)
                    .w_full()
                    .flex_wrap()
                    .children(BridgesCategoryFilter::ALL.into_iter().enumerate().map(|(cix, group)| {
                        let count = match group {
                            BridgesCategoryFilter::All => total_all,
                            BridgesCategoryFilter::Custom => self.custom_bridges.len(),
                            _ => bridges::CATALOG
                                .iter()
                                .filter(|b| bridge_matches_group(b.category, group))
                                .count(),
                        };
                        let selected = active_group == group;
                        let label = group.label(lang);
                        let count_col = if selected {
                            fg.opacity(0.70)
                        } else {
                            muted.opacity(0.70)
                        };
                        settings_segment(("bridge-cat-group", cix), selected, label, is_dark, fg, muted)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.bridges_category_filter = group;
                                cx.notify();
                            }))
                            .child(label)
                            .child(
                                div()
                                    .text_size(ui_px(10.5))
                                    .text_color(count_col)
                                    .child(format!("{count}")),
                            )
                    })),
            )
            .when_some(self.bridge_notice.clone(), |col, note| {
                col.child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded(crate::theme::radius::control())
                        .bg(pal.pill_bg)
                        .border_1()
                        .border_color(pal.hairline)
                        .text_xs()
                        .text_color(fg)
                        .child(note),
                )
            })
            .when(self.show_new_bridge_form, |col| {
                col.child(
                    v_flex()
                        .p_3()
                        .gap_2()
                        .rounded(crate::theme::radius::surface())
                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .map(|group| settings_section(group, surface, pal.border))
                        .child(modal_section_label(
                            crate::i18n::t(
                                "ADD CUSTOM MCP CONNECTION (STDIO OR HTTP)",
                                "AÑADIR CONEXIÓN MCP PERSONALIZADA (STDIO O HTTP)",
                            ),
                            muted,
                        ))
                        .child(Input::new(&self.new_bridge_name))
                        .child(Input::new(&self.new_bridge_cmd))
                        .child(Input::new(&self.new_bridge_args))
                        .child(
                            h_flex()
                                .justify_end()
                                .gap_1p5()
                                .child(
                                    settings_soft_button(
                                        "test-custom-bridge-btn",
                                        crate::i18n::t("Test command", "Probar comando"),
                                        is_dark,
                                        fg,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let cmd = this.new_bridge_cmd.read(cx).value().to_string();
                                        this.bridge_notice = Some(match bridges::test_bridge_command(&cmd) {
                                            Ok(ok) => ok,
                                            Err(err) => err,
                                        });
                                        cx.notify();
                                    })),
                                )
                                .child(
                                    Button::new("save-custom-bridge-btn")
                                        .xsmall()
                                        .rounded_full()
                                        .primary()
                                        .label(crate::i18n::t("Save connection", "Guardar conexión"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.save_new_custom_bridge(window, cx);
                                        })),
                                ),
                        ),
                )
            })
            .when_some(
                self.bridge_input.clone().filter(|_| editing.is_some()),
                |col, input| {
                    col.child(
                        v_flex()
                            .p_2p5()
                            .gap_1p5()
                            .rounded(crate::theme::radius::control())
                            .map(|group| settings_section(group, surface, pal.border))
                            .child(
                                div()
                                    .text_size(ui_px(11.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                        format!("Configure {editing_name}")
                                    } else {
                                        format!("Configurar {editing_name}")
                                    }),
                            )
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .child(div().flex_1().child(Input::new(&input)))
                                    .child(
                                        Button::new("modal-bridge-save")
                                            .primary()
                                            .rounded_full()
                                            .xsmall()
                                            .label(crate::i18n::t("Save & enable", "Guardar y activar"))
                                            .on_click(cx.listener(|this, _, _, cx| this.save_bridge_edit(cx))),
                                    )
                                    .child(
                                        settings_soft_button(
                                            "modal-bridge-cancel",
                                            crate::i18n::t("Cancel", "Cancelar"),
                                            is_dark,
                                            fg,
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.bridge_edit = None;
                                            this.bridge_input = None;
                                            cx.notify();
                                        })),
                                    ),
                            ),
                    )
                },
            )
            // ── Custom MCP cards ──
            .when(!filtered_custom_indices.is_empty(), |col| {
                col.child(modal_section_label(
                    crate::i18n::tr(
                        lang,
                        "CUSTOM CONNECTIONS",
                        "CONEXIONES PERSONALIZADAS",
                    ),
                    muted,
                ))
                .child(
                    div()
                        .grid()
                        .grid_cols(3)
                        .gap_2p5()
                        .children(filtered_custom_indices.iter().map(|&ix| {
                            let cb = &self.custom_bridges[ix];
                            let id_toggle = cb.id.clone();
                            let id_del = cb.id.clone();
                            let name_del = cb.name.clone();
                            let switch_lbl = format!("Toggle {}", cb.name);
                            settings_select_card(("cb-card", ix), cb.enabled, is_dark)
                                .flex()
                                .flex_col()
                                .p_3()
                                .gap_2()
                                .justify_between()
                                .child(
                                    v_flex()
                                        .gap_1()
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_1p5()
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(fg)
                                                        .truncate()
                                                        .child(cb.name.clone()),
                                                )
                                                .child(menu_pill_badge(
                                                    cb.kind.to_uppercase(),
                                                    false,
                                                    false,
                                                    is_dark,
                                                    fg,
                                                    muted,
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(10.5))
                                                .text_color(muted)
                                                .truncate()
                                                .child(format!(
                                                    "{} {}",
                                                    cb.command_or_url,
                                                    cb.args.join(" ")
                                                )),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .pt_1p5()
                                        .items_center()
                                        .justify_between()
                                        .gap_1p5()
                                        .child(
                                            Button::new(("cb-del", ix))
                                                .xsmall()
                                                .ghost()
                                                .rounded_full()
                                                .icon(LucideIconName::Trash)
                                                .tooltip(crate::i18n::tr(lang, "Remove", "Eliminar"))
                                                .on_click(cx.listener(move |_, _, window, cx| {
                                                    let view = cx.entity().downgrade();
                                                    let bridge_id = id_del.clone();
                                                    let desc = format!(
                                                        "{name_del}\n{}",
                                                        crate::i18n::t(
                                                            "This custom MCP connection will be removed from Cockpit.",
                                                            "Esta conexión MCP personalizada se eliminará de Cockpit.",
                                                        )
                                                    );
                                                    super::confirm_removal::ask(
                                                        desc,
                                                        true,
                                                        false,
                                                        window,
                                                        cx,
                                                        move |_, _, cx| {
                                                            let _ = view.update(cx, |this, cx| {
                                                                this.remove_custom_bridge_by_id(&bridge_id, cx);
                                                            });
                                                        },
                                                    );
                                                })),
                                        )
                                        .child(
                                            settings_switch(("cb-toggle", ix), cb.enabled, switch_lbl, is_dark)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.toggle_custom_bridge(&id_toggle, cx);
                                                })),
                                        ),
                                )
                        })),
                )
            })
            // ── Custom empty state ──
            .when(
                active_group == BridgesCategoryFilter::Custom && filtered_custom_indices.is_empty(),
                |col| {
                    col.child(
                        v_flex()
                            .py_10()
                            .px_6()
                            .items_center()
                            .justify_center()
                            .gap_2p5()
                            .rounded(crate::theme::radius::surface())
                            .border_1()
                            .border_color(pal.hairline)
                            .bg(surface)
                            .child(
                                Icon::new(LucideIconName::Plug)
                                    .size(ui_px(24.))
                                    .text_color(muted),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(if self.custom_bridges.is_empty() {
                                        crate::i18n::tr(
                                            lang,
                                            "No custom MCP connections yet.",
                                            "Aún no tienes conexiones MCP personalizadas.",
                                        )
                                    } else {
                                        crate::i18n::tr(
                                            lang,
                                            "No custom connections match that search.",
                                            "Ninguna conexión personalizada coincide con esa búsqueda.",
                                        )
                                    }),
                            )
                            .when(self.custom_bridges.is_empty(), |box_v| {
                                box_v.child(
                                    Button::new("bridge-empty-add-custom")
                                        .xsmall()
                                        .rounded_full()
                                        .primary()
                                        .icon(LucideIconName::Plus)
                                        .label(crate::i18n::tr(lang, "New connection", "Nueva conexión"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.show_new_bridge_form = true;
                                            cx.notify();
                                        })),
                                )
                            }),
                    )
                },
            )
            // ── Catalog MCP grid ──
            .when(active_group != BridgesCategoryFilter::Custom, |col| {
                col.child(if filtered_indices.is_empty() {
                    v_flex()
                        .py_10()
                        .px_6()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .rounded(crate::theme::radius::surface())
                        .border_1()
                        .border_color(pal.hairline)
                        .bg(surface)
                        .child(
                            Icon::new(LucideIconName::Search)
                                .size(ui_px(22.))
                                .text_color(muted),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(crate::i18n::tr(
                                    lang,
                                    "No connections match that filter.",
                                    "Ninguna conexión coincide con ese filtro.",
                                )),
                        )
                        .into_any_element()
                } else {
                    div()
                        .grid()
                        .grid_cols(3)
                        .gap_2p5()
                        .children(filtered_indices.into_iter().map(|ix| {
                            let b = &bridges::CATALOG[ix];
                            let on = self.bridge_state.get(b.id).is_some_and(|s| s.enabled);
                            let missing = bridges::missing_requirement(b);
                            let configured = self
                                .bridge_state
                                .get(b.id)
                                .is_some_and(|s| !s.value.trim().is_empty());
                            let configurable = bridges::has_configurable_input(b);
                            let oauth_remote = bridges::is_oauth_remote_bridge(b, &self.bridge_state);
                            let oauth_url = bridges::oauth_bridge_url(b);
                            let oauth_connected = oauth_remote && bridges::has_oauth_token(b.id);
                            let check_google = on
                                && matches!(b.id, "google-workspace" | "google-cli" | "gmail-autoauth");
                            let vis = bridge_visual_meta(b.id);

                            let tag_label: &'static str = if check_google {
                                crate::i18n::tr(lang, "Check OAuth", "Revisar OAuth")
                            } else if oauth_remote {
                                if oauth_connected {
                                    crate::i18n::tr(lang, "Connected", "Conectado")
                                } else if on {
                                    crate::i18n::tr(lang, "Sign in", "Falta login")
                                } else {
                                    vis.tag
                                }
                            } else {
                                vis.tag
                            };
                            let tag_accent =
                                on && !check_google && (!oauth_remote || oauth_connected);
                            let toggle_label = format!("Toggle {}", b.name);

                            settings_select_card(("m-bridge-card", ix), on, is_dark)
                                .flex()
                                .flex_col()
                                .p_3()
                                .gap_2()
                                .justify_between()
                                .child(
                                    v_flex()
                                        .gap_2()
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .gap_2p5()
                                                .child(
                                                    div()
                                                        .w(ui_px(36.))
                                                        .h(ui_px(36.))
                                                        .flex_shrink_0()
                                                        .rounded(crate::theme::radius::control())
                                                        .border_1()
                                                        .border_color(pal.hairline)
                                                        .bg(icon_well_bg)
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .child(render_bridge_icon(vis, 22.0, is_dark)),
                                                )
                                                .child(
                                                    v_flex()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .gap_0p5()
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                .text_color(fg)
                                                                .truncate()
                                                                .child(b.name),
                                                        )
                                                        .child(h_flex().items_center().child(
                                                            menu_pill_badge(
                                                                tag_label,
                                                                tag_accent,
                                                                false,
                                                                is_dark,
                                                                fg,
                                                                muted,
                                                            ),
                                                        )),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(11.))
                                                .line_height(ui_px(15.))
                                                .max_h(ui_px(31.))
                                                .overflow_hidden()
                                                .text_color(muted)
                                                .whitespace_normal()
                                                .child(clean_ui_copy(b.description)),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .pt_1p5()
                                        .items_center()
                                        .justify_between()
                                        .gap_1p5()
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .gap_1()
                                                .when(configurable, |r| {
                                                    let tip = if configured {
                                                        crate::i18n::tr(lang, "Edit configuration", "Editar configuración")
                                                    } else {
                                                        crate::i18n::tr(lang, "Configure", "Configurar")
                                                    };
                                                    r.child(
                                                        Button::new(("m-bridge-set", ix))
                                                            .xsmall()
                                                            .ghost()
                                                            .rounded_full()
                                                            .icon(LucideIconName::Settings)
                                                            .accessibility_label(tip)
                                                            .tooltip(tip)
                                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                                this.open_bridge_edit(&bridges::CATALOG[ix], window, cx);
                                                            })),
                                                    )
                                                })
                                                .when(oauth_remote && oauth_url.is_some(), |r| {
                                                    let url = oauth_url.unwrap_or("");
                                                    let tip = if oauth_connected {
                                                        crate::i18n::tr(lang, "Reconnect OAuth", "Reconectar OAuth")
                                                    } else {
                                                        crate::i18n::tr(lang, "Connect OAuth", "Conectar OAuth")
                                                    };
                                                    r.child(
                                                        Button::new(("m-bridge-oauth", ix))
                                                            .xsmall()
                                                            .ghost()
                                                            .rounded_full()
                                                            .icon(LucideIconName::Link)
                                                            .accessibility_label(tip)
                                                            .tooltip(tip)
                                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                                this.connect_bridge_oauth_action(
                                                                    b.id, b.name, url, cx,
                                                                );
                                                            })),
                                                    )
                                                })
                                                .when(b.id == "chrome-devtools", |r| {
                                                    let tip = crate::i18n::tr(lang, "Open Work Chrome", "Abrir Chrome Trabajo");
                                                    r.child(
                                                        Button::new(("m-bridge-chrome-open", ix))
                                                            .xsmall()
                                                            .ghost()
                                                            .rounded_full()
                                                            .icon(LucideIconName::ExternalLink)
                                                            .accessibility_label(tip)
                                                            .tooltip(tip)
                                                            .on_click(cx.listener(|this, _, _, cx| {
                                                                this.launch_chrome_work_action(cx);
                                                            })),
                                                    )
                                                })
                                                .when(b.id == "blender" && !blender_addon_ok, |r| {
                                                    let tip = crate::i18n::tr(lang, "Install Blender add-on", "Instalar add-on de Blender");
                                                    r.child(
                                                        Button::new("install-blender-addon")
                                                            .xsmall()
                                                            .ghost()
                                                            .rounded_full()
                                                            .icon(LucideIconName::Download)
                                                            .accessibility_label(tip)
                                                            .tooltip(tip)
                                                            .on_click(cx.listener(|this, _, _, cx| {
                                                                this.install_blender_addon_action(cx);
                                                            })),
                                                    )
                                                })
                                                .when(b.id == "scarlet", |r| {
                                                    let tip = if bridges::find_scarlet_app_exe().is_some()
                                                        || bridges::find_scarlet_mcp_exe().is_some()
                                                    {
                                                        crate::i18n::tr(lang, "Open Scarlet", "Abrir Scarlet")
                                                    } else {
                                                        crate::i18n::tr(lang, "Download Scarlet", "Descargar Scarlet")
                                                    };
                                                    r.child(
                                                        Button::new(("m-bridge-scarlet-open", ix))
                                                            .xsmall()
                                                            .ghost()
                                                            .rounded_full()
                                                            .icon(LucideIconName::ExternalLink)
                                                            .accessibility_label(tip)
                                                            .tooltip(tip)
                                                            .on_click(cx.listener(|this, _, _, cx| {
                                                                this.launch_scarlet_action(cx);
                                                            })),
                                                    )
                                                })
                                                .when_some(missing.clone(), |r, why| {
                                                    r.child(
                                                        div()
                                                            .id(("m-bridge-req-tip", ix))
                                                            .size(ui_px(24.))
                                                            .rounded_full()
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .tooltip(move |w, cx| {
                                                                make_wrapped_tooltip(why.clone(), w, cx)
                                                            })
                                                            .child(
                                                                Icon::new(LucideIconName::TriangleAlert)
                                                                    .size(ui_px(13.))
                                                                    .text_color(theme_pal.warn),
                                                            ),
                                                    )
                                                }),
                                        )
                                        .child(
                                            settings_switch(("m-bridge-toggle", ix), on, toggle_label, is_dark)
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.toggle_bridge(&bridges::CATALOG[ix], window, cx);
                                                })),
                                        ),
                                )
                        }))
                        .into_any_element()
                })
            })
    }
}
