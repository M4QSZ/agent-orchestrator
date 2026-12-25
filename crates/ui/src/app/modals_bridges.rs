//! Modal visual en cuadrícula de 3 columnas con íconos oficiales HiDPI, barra superior sobria,
//! búsqueda instantánea y filtros segmentados por categoría para administrar puentes MCP.

use crate::readability::ui_px;
use gpui::ColorExt;

use super::*;
use crate::bridge_icons::{bridge_visual_meta, render_bridge_icon};

const BRIDGE_CATEGORIES: &[(&str, &str, &str)] = &[
    ("Ofimática", "Office", "Ofimática"),
    ("Diseño", "Design", "Diseño"),
    ("Navegador", "Browser", "Navegador"),
    ("Juegos y 3D", "Games & 3D", "Juegos y 3D"),
    ("Desarrollo", "Development", "Desarrollo"),
    ("Media y Ciencia", "Media & Science", "Media y Ciencia"),
];

fn bridge_category_label(cat_key: &'static str) -> &'static str {
    for &(k, en, es) in BRIDGE_CATEGORIES {
        if k == cat_key {
            return crate::i18n::t(en, es);
        }
    }
    cat_key
}

fn brand_rgba(hex: u32, alpha: f32) -> gpui::Rgba {
    gpui::rgba((hex << 8) | ((alpha.clamp(0.0, 1.0) * 255.0).round() as u32))
}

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
        let row_hover = pal.row_hover;
        let editing = self.bridge_edit;
        let blender_addon_ok = bridges::blender_addon_installed();
        let chrome_mode = bridges::detect_chrome_attach_mode_cached();
        let chrome_live = !matches!(chrome_mode, bridges::ChromeAttachMode::IsolatedProfile);

        let skills_count = self.skills.len();
        let active_catalog_bridges = self.bridge_state.values().filter(|b| b.enabled).count();
        let active_custom_bridges = self.custom_bridges.iter().filter(|b| b.enabled).count();
        let active_bridges = active_catalog_bridges + active_custom_bridges;
        let total_bridges = bridges::CATALOG.len();
        let lean_on = self.lean_mcp;
        let codemode_on = self.is_codemode_enabled();
        let mcp_profile_label: String = if let Some(ref p) = self.mcp_profile
            && !p.trim().is_empty()
        {
            p.trim().to_string()
        } else if codemode_on && lean_on {
            crate::i18n::tr(lang, "Code Mode + Lean", "Code Mode + Ligero").to_string()
        } else if codemode_on {
            "Code Mode".to_string()
        } else if lean_on {
            crate::i18n::tr(lang, "Lean MCP", "MCP Ligero").to_string()
        } else {
            crate::i18n::tr(lang, "Full MCP", "MCP Completo").to_string()
        };
        let active_group = self.bridges_category_filter;
        let active_only = self.bridge_category_filter == Some("__active__");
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
                    if active_only && !cb.enabled {
                        return false;
                    }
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
                let on = self.bridge_state.get(b.id).is_some_and(|s| s.enabled);
                if active_only && !on {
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

        let visible_count = filtered_indices.len() + filtered_custom_indices.len();
        let total_all = total_bridges + self.custom_bridges.len();

        let editing_name = editing
            .and_then(|id| bridges::CATALOG.iter().find(|b| b.id == id))
            .map(|b| b.name)
            .unwrap_or_else(|| crate::i18n::t("Configure bridge", "Configurar puente"));

        let seg_tab = |id: gpui::ElementId, label: String, count: usize, selected: bool| {
            let count_col = if selected {
                fg.opacity(0.75)
            } else {
                muted.opacity(0.72)
            };
            div()
                .id(id)
                .px_2p5()
                .py(ui_px(4.5))
                .rounded(crate::theme::radius::control())
                .cursor_pointer()
                .border_1()
                .border_color(if selected { pal.row_active_border } else { rgba(0x00000000) })
                .when(selected, |d| d.bg(pal.pill_active_bg).text_color(fg).font_weight(gpui::FontWeight::SEMIBOLD))
                .when(!selected, |d| d.text_color(muted).hover(move |s| s.bg(row_hover).text_color(fg)))
                .child(
                    h_flex()
                        .items_center()
                        .gap_1p5()
                        .text_size(ui_px(11.5))
                        .child(label)
                        .child(div().text_size(ui_px(10.5)).text_color(count_col).child(format!("{count}"))),
                )
        };

        v_flex()
            .gap_3()
            // ── Barra superior compacta y sobria (1 sola fila de estado + acciones ordenadas) ──
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .min_w_0()
                            .child(status_dot(theme_pal.ok))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(if lang == crate::i18n::UiLanguage::En {
                                        format!("{active_bridges} active")
                                    } else {
                                        format!("{active_bridges} activos")
                                    }),
                            )
                            .child(div().text_xs().text_color(muted).child("·"))
                            .child(menu_pill_badge(
                                mcp_profile_label,
                                codemode_on || lean_on,
                                false,
                                is_dark,
                                fg,
                                muted,
                            )),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .flex_wrap()
                            .child(
                                div()
                                    .id("switchboard-chrome-work")
                                    .px_2p5()
                                    .py(ui_px(4.))
                                    .rounded(crate::theme::radius::control())
                                    .cursor_pointer()
                                    .bg(if chrome_live { pal.pill_active_bg } else { pal.pill_bg })
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .hover(move |s| s.bg(row_hover))
                                    .tooltip(|w, cx| {
                                        make_wrapped_tooltip(
                                            crate::i18n::t(
                                                "Dedicated Work Chrome with persistent profile (no permission popups, 4G-ready)",
                                                "Chrome Trabajo dedicado con perfil persistente (sin popups de permiso, apto 4G)",
                                            )
                                            .into(),
                                            w,
                                            cx,
                                        )
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.launch_chrome_work_action(cx);
                                    }))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .text_size(ui_px(11.))
                                            .child(status_dot(if chrome_live {
                                                theme_pal.ok
                                            } else {
                                                rgba(0x71717aff)
                                            }))
                                            .child(
                                                div()
                                                    .text_color(if chrome_live { fg } else { muted })
                                                    .font_weight(if chrome_live {
                                                        gpui::FontWeight::MEDIUM
                                                    } else {
                                                        gpui::FontWeight::NORMAL
                                                    })
                                                    .child(match chrome_mode {
                                                        bridges::ChromeAttachMode::WorkCdp => {
                                                            crate::i18n::t("Work Chrome", "Chrome Trabajo").to_string()
                                                        }
                                                        bridges::ChromeAttachMode::PersonalCdp(port) | bridges::ChromeAttachMode::PersonalAutoConnect(port) => {
                                                            if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                                format!("Your Chrome :{port}")
                                                            } else {
                                                                format!("Tu Chrome :{port}")
                                                            }
                                                        }
                                                        bridges::ChromeAttachMode::IsolatedProfile => {
                                                            crate::i18n::t("Open Chrome", "Abrir Chrome").to_string()
                                                        }
                                                    }),
                                            ),
                                    ),
                            )
                            .child(
                                Button::new("switchboard-lean-mcp")
                                    .xsmall()
                                    .when(lean_on, |b| b.secondary())
                                    .when(!lean_on, |b| b.ghost())
                                    .label(if lean_on { "Lean: ON" } else { "Lean" })
                                    .tooltip(crate::i18n::t(
                                        "Lean mode: injects only Cockpit MCP and skips optional bridges to save tokens",
                                        "Modo ligero: inyecta solo el MCP de Cockpit y omite puentes opcionales para ahorrar tokens",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.lean_mcp = !this.lean_mcp;
                                        this.save_workspace_snapshot();
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("switchboard-codemode")
                                    .xsmall()
                                    .when(codemode_on, |b| b.secondary())
                                    .when(!codemode_on, |b| b.ghost())
                                    .label(if codemode_on { "Code Mode: ON" } else { "Code Mode" })
                                    .tooltip(crate::i18n::t(
                                        "Code Mode: compresses Cockpit MCP into 2 tools (cockpit_search + cockpit_execute) to cut ~90% of schema tokens (next chat)",
                                        "Code Mode: comprime el MCP de Cockpit en 2 tools (cockpit_search + cockpit_execute) para ahorrar ~90% de tokens de esquema (próximo chat)",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_codemode(cx);
                                    })),
                            )
                            .child(
                                Button::new("modal-import-mcp-json")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Copy)
                                    .label("JSON")
                                    .tooltip(crate::i18n::t(
                                        "Paste {\"mcpServers\": {...}} block from clipboard",
                                        "Pegar bloque {\"mcpServers\": {...}} del portapapeles",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let clip = cx
                                            .read_from_clipboard()
                                            .and_then(|item| item.text())
                                            .unwrap_or_default();
                                        match bridges::import_mcp_servers_json(&clip) {
                                            Ok(names) => {
                                                this.custom_bridges = bridges::load_custom_bridges();
                                                this.bridge_notice = Some(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                    format!("✓ Imported {} MCP(s): {}", names.len(), names.join(", "))
                                                } else {
                                                    format!("✓ Importados {} MCP(s): {}", names.len(), names.join(", "))
                                                });
                                            }
                                            Err(err) => {
                                                this.bridge_notice = Some(err);
                                            }
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("modal-sync-agy")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::RefreshCw)
                                    .label(crate::i18n::t("Sync", "Sincronizar"))
                                    .tooltip(crate::i18n::t(
                                        "Sync active bridges to Antigravity (AGY)",
                                        "Sincronizar puentes activos con Antigravity (AGY)",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.sync_bridges_to_antigravity(cx);
                                    })),
                            )
                            .child(div().mx_0p5().w(px(1.)).h(ui_px(14.)).bg(pal.hairline))
                            .child(
                                Button::new("switchboard-accounts-btn")
                                    .xsmall()
                                    .ghost()
                                    .label(crate::i18n::t("Accounts", "Cuentas"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_modal = Some(ActiveModal::Accounts);
                                        this.refresh_all_accounts_telemetry(cx);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("switchboard-skills-btn")
                                    .xsmall()
                                    .ghost()
                                    .label(format!("Skills · {skills_count}"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_modal = Some(ActiveModal::Skills);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("modal-new-custom-bridge")
                                    .xsmall()
                                    .primary()
                                    .icon(LucideIconName::Plus)
                                    .label(if self.show_new_bridge_form {
                                        crate::i18n::t("Hide", "Ocultar")
                                    } else {
                                        crate::i18n::t("New", "Nueva")
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_new_bridge_form = !this.show_new_bridge_form;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            // ── Buscador ancho + barra segmentada de categorías ──
            .child(
                v_flex()
                    .gap_2()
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
                                    .child(Icon::new(LucideIconName::Search).size(ui_px(13.5)).text_color(muted))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .child(Input::new(&self.bridge_search_input).appearance(false)),
                                    ),
                            )
                            .child(
                                Button::new("bridge-active-only-toggle")
                                    .xsmall()
                                    .when(active_only, |b| b.secondary())
                                    .when(!active_only, |b| b.ghost())
                                    .label(if lang == crate::i18n::UiLanguage::En {
                                        format!("Active ({active_bridges})")
                                    } else {
                                        format!("Activos ({active_bridges})")
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.bridge_category_filter =
                                            if this.bridge_category_filter == Some("__active__") {
                                                None
                                            } else {
                                                Some("__active__")
                                            };
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(ui_px(11.))
                                    .text_color(muted)
                                    .child(if visible_count == total_all {
                                        if lang == crate::i18n::UiLanguage::En {
                                            format!("{total_all} total")
                                        } else {
                                            format!("{total_all} en total")
                                        }
                                    } else if lang == crate::i18n::UiLanguage::En {
                                        format!("{visible_count} of {total_all}")
                                    } else {
                                        format!("{visible_count} de {total_all}")
                                    }),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .p(ui_px(3.))
                            .gap(ui_px(2.))
                            .flex_wrap()
                            .items_center()
                            .rounded(crate::theme::radius::control())
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(pal.hairline)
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
                                seg_tab(
                                    ("bridge-cat-group", cix).into(),
                                    group.label(lang).to_string(),
                                    count,
                                    selected,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.bridges_category_filter = group;
                                    cx.notify();
                                }))
                            })),
                    ),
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
                        .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .border_1()
                        .border_color(pal.border)
                        .bg(surface)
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
                                    Button::new("test-custom-bridge-btn")
                                        .xsmall()
                                        .outline()
                                        .label(crate::i18n::t("Test command", "Probar comando"))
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
                            .border_1()
                            .border_color(pal.border)
                            .bg(surface)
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
                                            .xsmall()
                                            .label(crate::i18n::t("Save & enable", "Guardar y activar"))
                                            .on_click(cx.listener(|this, _, _, cx| this.save_bridge_edit(cx))),
                                    )
                                    .child(
                                        Button::new("modal-bridge-cancel")
                                            .xsmall()
                                            .ghost()
                                            .label(crate::i18n::t("Cancel", "Cancelar"))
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
            .when(!filtered_custom_indices.is_empty(), |col| {
                col.child(modal_section_label(
                    crate::i18n::tr(
                        lang,
                        "CUSTOM / AI-CREATED CONNECTIONS",
                        "CONEXIONES PERSONALIZADAS / CREADAS POR LA IA",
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
                                v_flex()
                                    .p_3()
                                    .gap_2()
                                    .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                    .border_1()
                                    .border_color(if cb.enabled { pal.row_active_border } else { pal.hairline })
                                    .bg(surface)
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
                                                        h_flex()
                                                            .items_center()
                                                            .gap_1p5()
                                                            .min_w_0()
                                                            .when(cb.enabled, |r| r.child(status_dot(theme_pal.ok)))
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                    .text_color(fg)
                                                                    .truncate()
                                                                    .child(cb.name.clone()),
                                                            ),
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
                                            .justify_end()
                                            .gap_1()
                                            .child(
                                                Button::new(("cb-toggle", ix))
                                                    .xsmall()
                                                    .when(cb.enabled, |b| b.primary())
                                                    .when(!cb.enabled, |b| b.outline())
                                                    .label(if cb.enabled {
                                                        crate::i18n::t("Active", "Activo")
                                                    } else {
                                                        crate::i18n::t("Enable", "Activar")
                                                    })
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.toggle_custom_bridge(&id_toggle, cx);
                                                    })),
                                            )
                                            .child(
                                                Button::new(("cb-del", ix))
                                                    .xsmall()
                                                    .ghost()
                                                    .icon(LucideIconName::Close)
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
                                            ),
                                    )
                            })),
                    )
            })
            .when(active_group == BridgesCategoryFilter::Custom && filtered_custom_indices.is_empty(), |col| {
                col.child(
                    h_flex()
                        .p_6()
                        .rounded(crate::theme::radius::surface())
                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .border_1()
                        .border_color(pal.hairline)
                        .bg(surface)
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(muted)
                                .whitespace_normal()
                                .child(if self.custom_bridges.is_empty() {
                                    crate::i18n::tr(
                                        lang,
                                        "No custom MCP connections yet. Create one manually or paste a JSON config from clipboard.",
                                        "Aún no tienes conexiones MCP personalizadas. Crea una manualmente o pega un bloque JSON del portapapeles.",
                                    )
                                } else {
                                    crate::i18n::tr(
                                        lang,
                                        "No custom connections match the current search or filter.",
                                        "Ninguna conexión personalizada coincide con la búsqueda o filtro actual.",
                                    )
                                }),
                        )
                        .when(self.custom_bridges.is_empty(), |row| {
                            row.child(
                                Button::new("bridge-empty-add-custom")
                                    .xsmall()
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
            })
            .when(active_group != BridgesCategoryFilter::Custom, |col| col.child(if filtered_indices.is_empty() {
                div()
                    .p_6()
                    .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .border_1()
                    .border_color(pal.hairline)
                    .bg(surface)
                    .text_xs()
                    .text_color(muted)
                    .child(crate::i18n::tr(
                        lang,
                        "No apps match the current filter. Try clearing the search or choosing All.",
                        "Ningún programa coincide con el filtro actual. Prueba limpiando la búsqueda o eligiendo Todos.",
                    ))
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
                        let check_google = on && matches!(b.id, "google-workspace" | "google-cli" | "gmail-autoauth");
                        let vis = bridge_visual_meta(b.id);
                        let card_border = if on {
                            brand_rgba(vis.accent_hex, if is_dark { 0.48 } else { 0.38 })
                        } else {
                            pal.hairline
                        };

                        v_flex()
                            .p_3()
                            .gap_2()
                            .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .border_1()
                            .border_color(card_border)
                            .bg(surface)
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
                                                    .w(ui_px(40.))
                                                    .h(ui_px(40.))
                                                    .flex_shrink_0()
                                                    .rounded(crate::theme::radius::control())
                                                    .border_1()
                                                    .border_color(pal.hairline)
                                                    .bg(icon_well_bg)
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .child(render_bridge_icon(vis, 24.0, is_dark)),
                                            )
                                            .child(
                                                v_flex()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .gap_0p5()
                                                    .child(
                                                        h_flex()
                                                            .items_center()
                                                            .gap_1p5()
                                                            .min_w_0()
                                                            .when(on, |r| {
                                                                r.child(status_dot(if check_google || (oauth_remote && !oauth_connected) {
                                                                    theme_pal.warn
                                                                } else {
                                                                    theme_pal.ok
                                                                }))
                                                            })
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                    .text_color(fg)
                                                                    .truncate()
                                                                    .child(b.name),
                                                            ),
                                                    )
                                                    .child(
                                                        h_flex()
                                                            .items_center()
                                                            .gap_1()
                                                            .child(menu_pill_badge(
                                                                bridge_category_label(b.category),
                                                                false,
                                                                false,
                                                                is_dark,
                                                                fg,
                                                                muted,
                                                            ))
                                                            .child(menu_pill_badge(
                                                                if check_google {
                                                                    crate::i18n::t("Check OAuth", "Revisar OAuth")
                                                                } else if oauth_remote {
                                                                    if oauth_connected {
                                                                        crate::i18n::t("Connected", "Conectado")
                                                                    } else if on {
                                                                        crate::i18n::t("Sign in", "Falta login")
                                                                    } else {
                                                                        vis.tag
                                                                    }
                                                                } else {
                                                                    vis.tag
                                                                },
                                                                on && !check_google && (!oauth_remote || oauth_connected),
                                                                false,
                                                                is_dark,
                                                                fg,
                                                                muted,
                                                            )),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(ui_px(11.))
                                            .line_height(ui_px(15.5))
                                            .text_color(fg.opacity(0.86))
                                            .whitespace_normal()
                                            .child(clean_ui_copy(b.description)),
                                    )
                                    .child(match &missing {
                                        Some(why) => div()
                                            .text_size(ui_px(10.))
                                            .line_height(ui_px(14.))
                                            .text_color(theme_pal.warn)
                                            .whitespace_normal()
                                            .child(why.clone()),
                                        None => div()
                                            .text_size(ui_px(10.))
                                            .line_height(ui_px(14.))
                                            .text_color(muted)
                                            .whitespace_normal()
                                            .child(clean_ui_copy(b.note)),
                                    }),
                            )
                            .child(
                                h_flex()
                                    .pt_2()
                                    .border_t_1()
                                    .border_color(pal.hairline)
                                    .items_center()
                                    .justify_between()
                                    .gap_1p5()
                                    .child(
                                        h_flex()
                                            .gap_1()
                                            .when(b.id == "chrome-devtools", |r| {
                                                r.child(
                                                    Button::new(("m-bridge-chrome-open", ix))
                                                        .xsmall()
                                                        .ghost()
                                                        .label(match chrome_mode {
                                                            bridges::ChromeAttachMode::WorkCdp => {
                                                                if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                                    format!("Live :{}", bridges::CHROME_WORK_CDP_PORT)
                                                                } else {
                                                                    format!("En vivo :{}", bridges::CHROME_WORK_CDP_PORT)
                                                                }
                                                            }
                                                            bridges::ChromeAttachMode::PersonalCdp(port) | bridges::ChromeAttachMode::PersonalAutoConnect(port) => {
                                                                if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                                    format!("Your Chrome :{port}")
                                                                } else {
                                                                    format!("Tu Chrome :{port}")
                                                                }
                                                            }
                                                            bridges::ChromeAttachMode::IsolatedProfile => {
                                                                crate::i18n::t("Open Chrome", "Abrir Chrome").to_string()
                                                            }
                                                        })
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.launch_chrome_work_action(cx);
                                                        })),
                                                )
                                            })
                                            .when(b.id == "blender" && !blender_addon_ok, |r| {
                                                r.child(
                                                    Button::new("install-blender-addon")
                                                        .xsmall()
                                                        .outline()
                                                        .label(crate::i18n::t("Install add-on", "Instalar add-on"))
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.install_blender_addon_action(cx);
                                                        })),
                                                )
                                            })
                                            .when(b.id == "scarlet", |r| {
                                                let scarlet_label = if bridges::find_scarlet_app_exe().is_some()
                                                    || bridges::find_scarlet_mcp_exe().is_some()
                                                {
                                                    crate::i18n::t("Open Scarlet", "Abrir Scarlet")
                                                } else {
                                                    crate::i18n::t("Download", "Descargar")
                                                };
                                                r.child(
                                                    Button::new(("m-bridge-scarlet-open", ix))
                                                        .xsmall()
                                                        .outline()
                                                        .label(scarlet_label)
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.launch_scarlet_action(cx);
                                                        })),
                                                )
                                            })
                                            .when(oauth_remote && oauth_url.is_some(), |r| {
                                                let url = oauth_url.unwrap_or("");
                                                r.child(
                                                    Button::new(("m-bridge-oauth", ix))
                                                        .xsmall()
                                                        .map(|btn| {
                                                            if oauth_connected {
                                                                btn.ghost()
                                                            } else {
                                                                btn.outline()
                                                            }
                                                        })
                                                        .label(if oauth_connected {
                                                            crate::i18n::t("Reconnect", "Reconectar")
                                                        } else {
                                                            crate::i18n::t("Connect", "Conectar")
                                                        })
                                                        .tooltip(crate::i18n::t(
                                                            "Authorize official OAuth 2.1 in your browser and sync token to all engines",
                                                            "Autorizar OAuth 2.1 oficial en tu navegador y sincronizar token en todos los motores",
                                                        ))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.connect_bridge_oauth_action(
                                                                b.id, b.name, url, cx,
                                                            );
                                                        })),
                                                )
                                            })
                                            .when(configurable, |r| {
                                                r.child(
                                                    Button::new(("m-bridge-set", ix))
                                                        .xsmall()
                                                        .ghost()
                                                        .label(if configured {
                                                            crate::i18n::t("Edit", "Editar")
                                                        } else {
                                                            crate::i18n::t("Configure", "Configurar")
                                                        })
                                                        .on_click(cx.listener(move |this, _, window, cx| {
                                                            this.open_bridge_edit(&bridges::CATALOG[ix], window, cx);
                                                        })),
                                                )
                                            }),
                                    )
                                    .child(
                                        Button::new(("m-bridge-toggle", ix))
                                            .xsmall()
                                            .when(on, |b| b.primary())
                                            .when(!on, |b| b.outline())
                                            .label(if on {
                                                crate::i18n::t("Active", "Activo")
                                            } else {
                                                crate::i18n::t("Enable", "Activar")
                                            })
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.toggle_bridge(&bridges::CATALOG[ix], window, cx);
                                            })),
                                    ),
                            )
                    }))
                    .into_any_element()
            }))
    }
}
