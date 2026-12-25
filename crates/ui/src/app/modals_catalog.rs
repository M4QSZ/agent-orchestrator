//! Modales de cambios rápidos, modelos personalizados, habilidades `/skills` y cuentas.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_changes_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let surface = modal_surface_bg(is_dark);
        let muted = cx.theme().muted_foreground;
        let add_fg = if is_dark { rgb(0x4ade80) } else { rgb(0x15803d) };
        let del_fg = if is_dark { rgb(0xf87171) } else { rgb(0xb91c1c) };
        let hdr_fg = if is_dark { rgb(0xa78bfa) } else { rgb(0x6d28d9) };

        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                format!("Folder: {}", self.working_dir.display())
                            } else {
                                format!("Carpeta: {}", self.working_dir.display())
                            }),
                    )
                    .child(
                        Button::new("refresh-diff-btn")
                            .xsmall()
                            .rounded_full()
                            .outline()
                            .icon(LucideIconName::RefreshCw)
                            .label(crate::i18n::t("Refresh", "Actualizar"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_changes_diff(cx);
                            })),
                    ),
            )
            .when(self.diff_loading, |col| {
                col.child(
                    div()
                        .p_3()
                        .text_xs()
                        .text_color(muted)
                        .child(crate::i18n::t("Reading git changes…", "Leyendo cambios con git…")),
                )
            })
            .when(!self.diff_loading, |col| {
                col.child(
                    v_flex()
                        .p_3()
                        .gap_0p5()
                        .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .border_1()
                        .border_color(pal.hairline)
                        .bg(surface)
                        .font_family(crate::theme::MONO_FONT)
                        .when(self.diff_selected_lines.is_empty(), |box_v| {
                            box_v.child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(self.diff_status_note.clone().unwrap_or_else(|| {
                                        crate::i18n::t("No pending changes.", "Sin cambios pendientes.").into()
                                    })),
                            )
                        })
                        .children(self.diff_selected_lines.iter().map(|pl| {
                            let color = match pl.kind {
                                1 => Some((add_fg, Some(rgba(0x22c55e14)))),
                                2 => Some((del_fg, Some(rgba(0xef444414)))),
                                3 | 4 => Some((hdr_fg, None)),
                                _ => None,
                            };
                            div()
                                .px_1p5()
                                .py(ui_px(1.))
                                .rounded(crate::theme::radius::micro())
                                .text_size(ui_px(11.))
                                .when_some(color, |d, (fg, bg_opt)| {
                                    d.text_color(fg).when_some(bg_opt, |dd, bg| dd.bg(bg))
                                })
                                .when(color.is_none(), |d| d.text_color(muted))
                                .child(pl.text.clone())
                        })),
                )
            })
    }

    pub(in crate::app) fn render_models_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let surface = modal_surface_bg(is_dark);
        let row_hover = pal.row_hover;
        let active_tab = self.models_modal_tab;

        v_flex()
            .gap_3()
            // Segmented tab bar: Discovered catalog | My models
            .child(
                h_flex()
                    .w_full()
                    .p(ui_px(3.))
                    .gap(ui_px(2.))
                    .items_center()
                    .rounded(crate::theme::radius::control())
                    .bg(pal.pill_bg)
                    .border_1()
                    .border_color(pal.hairline)
                    .children(ModelsModalTab::ALL.into_iter().enumerate().map(|(tix, tab)| {
                        let selected = active_tab == tab;
                        let count = match tab {
                            ModelsModalTab::Discovered => self.discovered_models.len(),
                            ModelsModalTab::MyModels => self.custom_models.len(),
                        };
                        let count_col = if selected {
                            fg.opacity(0.75)
                        } else {
                            muted.opacity(0.72)
                        };
                        div()
                            .id(("models-modal-tab", tix))
                            .flex_1()
                            .px_2p5()
                            .py(ui_px(5.))
                            .rounded(crate::theme::radius::control())
                            .cursor_pointer()
                            .border_1()
                            .border_color(if selected {
                                pal.row_active_border
                            } else {
                                rgba(0x00000000)
                            })
                            .when(selected, |d| {
                                d.bg(pal.pill_active_bg)
                                    .text_color(fg)
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                            })
                            .when(!selected, |d| {
                                d.text_color(muted)
                                    .hover(move |s| s.bg(row_hover).text_color(fg))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.models_modal_tab = tab;
                                cx.notify();
                            }))
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_center()
                                    .gap_1p5()
                                    .text_size(ui_px(11.5))
                                    .child(tab.label(lang))
                                    .child(
                                        div()
                                            .text_size(ui_px(10.5))
                                            .text_color(count_col)
                                            .child(format!("{count}")),
                                    ),
                            )
                    })),
            )
            .when_some(self.model_notice.clone(), |col, note| {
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
            .child(match active_tab {
                ModelsModalTab::Discovered => v_flex()
                    .gap_3()
                    .child(
                        h_flex()
                            .p_3()
                            .rounded(crate::theme::radius::surface())
                            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .border_1()
                            .border_color(pal.hairline)
                            .bg(surface)
                            .justify_between()
                            .items_center()
                            .gap_3()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_0p5()
                                    .child(modal_section_label(
                                        crate::i18n::tr(lang, "LIVE DISCOVERY", "DESCUBRIMIENTO LIVE"),
                                        muted,
                                    ))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(if lang == crate::i18n::UiLanguage::En {
                                                format!(
                                                    "Auto-discovery active ({} models detected)",
                                                    self.discovered_models.len()
                                                )
                                            } else {
                                                format!(
                                                    "Auto-descubrimiento activo ({} modelos detectados)",
                                                    self.discovered_models.len()
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(ui_px(11.))
                                            .text_color(muted)
                                            .whitespace_normal()
                                            .child(crate::i18n::tr(
                                                lang,
                                                "Automatically detects new models (Antigravity/Google, Codex cache, free OpenCode, and Opus/Sonnet/Haiku aliases) without updating Cockpit.",
                                                "Detecta automáticamente modelos nuevos (Antigravity/Google, Codex cache, OpenCode gratis y alias Opus/Sonnet/Haiku) sin actualizar Cockpit.",
                                            )),
                                    ),
                            )
                            .child(
                                Button::new("modal-sync-live-models-btn")
                                    .xsmall()
                                    .rounded_full()
                                    .primary()
                                    .icon(LucideIconName::RefreshCw)
                                    .label(if self.models_syncing {
                                        crate::i18n::tr(lang, "Syncing…", "Sincronizando…")
                                    } else {
                                        crate::i18n::tr(lang, "Sync live", "Sincronizar live")
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.sync_discovered_models_async(cx);
                                    })),
                            ),
                    )
                    .when(self.discovered_models.is_empty(), |col| {
                        col.child(
                            div()
                                .p_4()
                                .rounded(crate::theme::radius::surface())
                                .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                .border_1()
                                .border_color(pal.hairline)
                                .bg(surface)
                                .text_xs()
                                .text_color(muted)
                                .child(crate::i18n::tr(
                                    lang,
                                    "No live models cached yet. Click Sync live to scan your connected CLIs.",
                                    "Aún no hay modelos live en caché. Pulsa Sincronizar live para escanear tus CLIs conectados.",
                                )),
                        )
                    })
                    .when(!self.discovered_models.is_empty(), |col| {
                        col.child(modal_section_label(
                            crate::i18n::tr(lang, "DETECTED MODELS", "MODELOS DETECTADOS"),
                            muted,
                        ))
                        .child(
                            v_flex()
                                .gap_1p5()
                                .children(self.discovered_models.iter().map(|dm| {
                                    let ctx_tag = dm.context_window.map(|cw| {
                                        if cw >= 1_000_000 {
                                            format!("{}M ctx", cw / 1_000_000)
                                        } else {
                                            format!("{}k ctx", cw / 1_000)
                                        }
                                    });
                                    h_flex()
                                        .px_3()
                                        .py_2()
                                        .justify_between()
                                        .items_center()
                                        .gap_2()
                                        .rounded(crate::theme::radius::control())
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .bg(surface)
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
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                .text_color(fg)
                                                                .truncate()
                                                                .child(dm.label.clone()),
                                                        )
                                                        .when(dm.is_free, |r| {
                                                            r.child(menu_pill_badge(
                                                                crate::i18n::tr(lang, "FREE", "GRATIS"),
                                                                true,
                                                                false,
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
                                                        .child(dm.id.clone()),
                                                ),
                                        )
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .gap_1()
                                                .flex_shrink_0()
                                                .when_some(ctx_tag, |r, tag| {
                                                    r.child(menu_pill_badge(
                                                        tag, false, false, is_dark, fg, muted,
                                                    ))
                                                })
                                                .child(menu_pill_badge(
                                                    kind_short(dm.kind),
                                                    false,
                                                    false,
                                                    is_dark,
                                                    fg,
                                                    muted,
                                                )),
                                        )
                                })),
                        )
                    })
                    .into_any_element(),
                ModelsModalTab::MyModels => v_flex()
                    .gap_3()
                    .child(
                        v_flex()
                            .p_3p5()
                            .gap_2p5()
                            .rounded(crate::theme::radius::surface())
                            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .border_1()
                            .border_color(pal.border)
                            .bg(surface)
                            .child(modal_section_label(
                                crate::i18n::tr(lang, "ADD OR EDIT CUSTOM MODEL", "AÑADIR O EDITAR MODELO PERSONALIZADO"),
                                muted,
                            ))
                            .child(
                                h_flex()
                                    .p(ui_px(2.))
                                    .gap(ui_px(2.))
                                    .flex_wrap()
                                    .rounded_full()
                                    .bg(pal.pill_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .children(
                                        [
                                            AgentKind::OpenCode,
                                            AgentKind::ClaudeCode,
                                            AgentKind::CodexCli,
                                            AgentKind::Antigravity,
                                        ]
                                        .into_iter()
                                        .enumerate()
                                        .map(|(ix, k)| {
                                            let active = self.new_model_engine == k;
                                            div()
                                                .id(("nm-eng", ix))
                                                .px_2p5()
                                                .py(ui_px(3.5))
                                                .rounded_full()
                                                .cursor_pointer()
                                                .text_size(ui_px(11.))
                                                .when(active, |d| {
                                                    d.bg(pal.pill_active_bg)
                                                        .text_color(fg)
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                })
                                                .when(!active, |d| {
                                                    d.text_color(muted)
                                                        .hover(move |s| s.bg(row_hover).text_color(fg))
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.new_model_engine = k;
                                                    cx.notify();
                                                }))
                                                .child(k.display_name())
                                        }),
                                    ),
                            )
                            .child(Input::new(&self.new_model_id))
                            .child(Input::new(&self.new_model_label))
                            .child(Input::new(&self.new_model_hint))
                            .child(
                                h_flex()
                                    .justify_end()
                                    .child(
                                        Button::new("save-new-model-btn")
                                            .xsmall()
                                            .rounded_full()
                                            .primary()
                                            .label(crate::i18n::tr(
                                                lang,
                                                "Save & use model",
                                                "Guardar y usar modelo",
                                            ))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.save_new_custom_model(window, cx);
                                            })),
                                    ),
                            ),
                    )
                    .when(self.custom_models.is_empty(), |col| {
                        col.child(
                            div()
                                .p_4()
                                .rounded(crate::theme::radius::surface())
                                .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                .border_1()
                                .border_color(pal.hairline)
                                .bg(surface)
                                .text_xs()
                                .text_color(muted)
                                .child(crate::i18n::tr(
                                    lang,
                                    "No custom models added yet. Use the form above to register any model ID or alias.",
                                    "Aún no has añadido modelos personalizados. Usa el formulario de arriba para registrar cualquier ID o alias.",
                                )),
                        )
                    })
                    .when(!self.custom_models.is_empty(), |col| {
                        col.child(modal_section_label(
                            crate::i18n::tr(lang, "MY CUSTOM MODELS", "MIS MODELOS PERSONALIZADOS"),
                            muted,
                        ))
                        .children(self.custom_models.iter().enumerate().map(|(ix, cm)| {
                            let kind = cm.kind;
                            let id = cm.id.clone();
                            let edit_id = cm.id.clone();
                            let edit_label = cm.label.clone();
                            let edit_hint = cm.hint.clone();
                            let label_del = format!("{} · {}", kind_short(cm.kind), cm.label);
                            h_flex()
                                .px_3()
                                .py_2()
                                .justify_between()
                                .items_center()
                                .gap_2()
                                .rounded(crate::theme::radius::control())
                                .border_1()
                                .border_color(pal.hairline)
                                .bg(surface)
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
                                                .child(label_del.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(10.5))
                                                .text_color(muted)
                                                .truncate()
                                                .child(if cm.hint.trim().is_empty() {
                                                    cm.id.clone()
                                                } else {
                                                    format!("{} · {}", cm.id, cm.hint)
                                                }),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_1()
                                        .flex_shrink_0()
                                        .child(
                                            Button::new(("edit-cm", ix))
                                                .xsmall()
                                                .rounded_full()
                                                .ghost()
                                                .label(crate::i18n::tr(lang, "Edit", "Editar"))
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.new_model_engine = kind;
                                                    let id_v = edit_id.clone();
                                                    let lbl_v = edit_label.clone();
                                                    let hint_v = edit_hint.clone();
                                                    this.new_model_id.update(cx, |s, cx| {
                                                        s.set_value(id_v, window, cx);
                                                    });
                                                    this.new_model_label.update(cx, |s, cx| {
                                                        s.set_value(lbl_v, window, cx);
                                                    });
                                                    this.new_model_hint.update(cx, |s, cx| {
                                                        s.set_value(hint_v, window, cx);
                                                    });
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            Button::new(("rm-cm", ix))
                                                .xsmall()
                                                .rounded_full()
                                                .ghost()
                                                .icon(LucideIconName::Close)
                                                .on_click(cx.listener(move |_, _, window, cx| {
                                                    let view = cx.entity().downgrade();
                                                    let id_del = id.clone();
                                                    let desc = format!(
                                                        "{label_del}\n{}",
                                                        crate::i18n::t(
                                                            "This custom model will be removed from your local catalog.",
                                                            "Este modelo personalizado se eliminará de tu catálogo local.",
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
                                                                this.remove_custom_model_action(
                                                                    kind, id_del, cx,
                                                                );
                                                            });
                                                        },
                                                    );
                                                })),
                                        ),
                                )
                        }))
                    })
                    .into_any_element(),
            })
    }

    pub(in crate::app) fn render_skills_modal(&self, available: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let primary = cx.theme().primary;
        let surface = modal_surface_bg(is_dark);
        let row_hover = pal.row_hover;
        let lang = self.ui_language;
        let active_filter = self.skill_filter_category;
        let query_raw = self.skill_search_input.read(cx).value().to_string();
        let query = query_raw.trim().to_string();
        let has_query = !query.is_empty();

        let pinned_in_chat: Vec<String> = self
            .active_thread_ref()
            .map(|t| t.pinned_skills.clone())
            .unwrap_or_default();
        let can_pin = self.active_thread.is_some() && self.project_hub_dir.is_none();

        let custom_cat = "Propias";
        let is_custom = |s: &SkillInfo| s.source != "Cockpit";
        let has_custom_skills = self.skills.iter().any(is_custom);

        // First filter by search query so category counts reflect current search.
        let search_matched: Vec<&SkillInfo> = self
            .skills
            .iter()
            .filter(|s| skill_matches_need_query(s, &query))
            .collect();

        let filtered: Vec<&SkillInfo> = search_matched
            .iter()
            .copied()
            .filter(|s| match active_filter {
                None => true,
                Some(f) if f == custom_cat => is_custom(s),
                Some(f) => s.category == f,
            })
            .collect();

        // Build ordered category pills matching the compact popover aesthetic.
        let mut categories: Vec<(Option<&'static str>, String, usize)> = vec![(
            None,
            crate::i18n::tr(lang, "All", "Todas").to_string(),
            search_matched.len(),
        )];
        for &cat in skills::SKILL_CATEGORIES {
            let count = search_matched.iter().filter(|s| s.category == cat).count();
            categories.push((Some(cat), skill_category_label(cat, lang).to_string(), count));
        }
        if has_custom_skills {
            let count = search_matched.iter().filter(|s| is_custom(s)).count();
            categories.push((
                Some(custom_cat),
                crate::i18n::tr(lang, "Custom", "Propias").to_string(),
                count,
            ));
        }

        // Group filtered skills by section (preserving canonical category order).
        let mut sections: Vec<(&'static str, Vec<&SkillInfo>)> = Vec::new();
        if let Some(cat) = active_filter {
            if !filtered.is_empty() {
                sections.push((cat, filtered.clone()));
            }
        } else {
            for &cat in skills::SKILL_CATEGORIES {
                let items: Vec<&SkillInfo> = filtered
                    .iter()
                    .copied()
                    .filter(|s| s.category == cat && !is_custom(s))
                    .collect();
                if !items.is_empty() {
                    sections.push((cat, items));
                }
            }
            let custom_items: Vec<&SkillInfo> = filtered
                .iter()
                .copied()
                .filter(|s| is_custom(s))
                .collect();
            if !custom_items.is_empty() {
                sections.push((custom_cat, custom_items));
            }
            let other_items: Vec<&SkillInfo> = filtered
                .iter()
                .copied()
                .filter(|s| !is_custom(s) && !skills::SKILL_CATEGORIES.contains(&s.category))
                .collect();
            if !other_items.is_empty() {
                sections.push(("Otros", other_items));
            }
        }

        let picker = self.modal_standalone;
        let mut row_idx: usize = 0;

        v_flex()
            .gap_3()
            .when_some(self.skill_notice.clone(), |col, notice| {
                col.child(div().text_xs().text_color(muted).child(notice))
            })
            .when(!picker, |col| col.child(
                h_flex()
                    .child(
                        h_flex()
                            .gap_1p5()
                            .flex_wrap()
                            .child(
                                Button::new("m-skill-create-toggle")
                                    .xsmall()
                                    .rounded_full()
                                    .primary()
                                    .icon(LucideIconName::Plus)
                                    .label(if self.show_new_skill_form {
                                        crate::i18n::tr(lang, "Hide form", "Ocultar form")
                                    } else {
                                        crate::i18n::tr(lang, "Create skill", "Crear skill")
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_new_skill_form = !this.show_new_skill_form;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("m-skill-paste-md")
                                    .xsmall()
                                    .rounded_full()
                                    .outline()
                                    .icon(LucideIconName::Copy)
                                    .label(crate::i18n::tr(lang, "Paste .md", "Pegar .md"))
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "Import a SKILL.md copied to clipboard in 1 click",
                                        "Importa un SKILL.md copiado al portapapeles en 1 clic",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let clip = cx
                                            .read_from_clipboard()
                                            .and_then(|item| item.text())
                                            .unwrap_or_default();
                                        match skills::import_skill_markdown(&clip, "skill-importada") {
                                            Ok(slug) => {
                                                this.skills = skills::discover_skills(&this.working_dir);
                                                this.skill_notice = Some(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                    format!("✓ Skill `/{slug}` imported and ready.")
                                                } else {
                                                    format!("✓ Skill `/{slug}` importada y lista.")
                                                });
                                            }
                                            Err(err) => {
                                                this.skill_notice = Some(err);
                                            }
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("m-skill-import")
                                    .xsmall()
                                    .rounded_full()
                                    .outline()
                                    .icon(LucideIconName::FolderOpen)
                                    .label(crate::i18n::tr(lang, "Import folder", "Importar carpeta"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.import_skill_dialog(cx);
                                    })),
                            )
                            .child(
                                Button::new("m-skill-folder")
                                    .xsmall()
                                    .rounded_full()
                                    .outline()
                                    .label(crate::i18n::tr(lang, "Open folder", "Abrir carpeta"))
                                    .on_click(cx.listener(|_, _, _, _| skills::open_skills_folder())),
                            ),
                    ),
            ))
            // Search box by need + quick-need pills
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&self.skill_search_input).cleanable(true)),
                            )
                            .when(picker, |row| row.child(
                                Button::new("skill-manage")
                                    .small().ghost().icon(LucideIconName::SlidersHorizontal)
                                    .tooltip(crate::i18n::tr(lang, "Manage skills", "Gestionar skills"))
                                    .accessibility_label(crate::i18n::tr(lang, "Manage skills", "Gestionar skills"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.modal_standalone = false;
                                        cx.notify();
                                    }))
                            ))
                            .when(has_query && available >= 440., |row| {
                                row.child(
                                    div()
                                        .text_size(ui_px(10.5))
                                        .text_color(muted)
                                        .flex_shrink_0()
                                        .child(format!(
                                            "{} {}",
                                            filtered.len(),
                                            crate::i18n::tr(lang, "found", "encontradas")
                                        )),
                                )
                            }),
                    )
            )
            // Category counts follow the current search.
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .gap(ui_px(4.))
                    .children(categories.into_iter().enumerate().map(|(cix, (cat_opt, label, count))| {
                        let is_active = active_filter == cat_opt;
                        h_flex()
                            .id(("m-skill-cat-pill", cix))
                            .items_center()
                            .gap_1()
                            .px_2()
                            .py(ui_px(4.))
                            .rounded_full()
                            .cursor_pointer()
                            .border_1()
                            .border_color(if is_active { pal.row_active_border } else { pal.hairline })
                            .bg(if is_active { pal.pill_active_bg } else { pal.pill_bg })
                            .text_size(ui_px(11.))
                            .font_weight(if is_active {
                                gpui::FontWeight::SEMIBOLD
                            } else {
                                gpui::FontWeight::MEDIUM
                            })
                            .text_color(if is_active { fg } else { muted })
                            .hover(move |s| s.bg(row_hover).text_color(fg))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.skill_filter_category = cat_opt;
                                cx.notify();
                            }))
                            .child(label)
                            .child(
                                div()
                                    .text_size(ui_px(10.))
                                    .text_color(if is_active { primary } else { muted })
                                    .child(count.to_string()),
                            )
                    })),
            )
            // Create new skill collapsible form
            .when(!picker && self.show_new_skill_form, |col| {
                col.child(
                    v_flex()
                        .p_3()
                        .gap_2()
                        .rounded(crate::theme::radius::surface())
                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .border_1()
                        .border_color(pal.border)
                        .bg(surface)
                        .child(modal_section_label(
                            crate::i18n::tr(
                                lang,
                                "CREATE NEW REUSABLE SKILL (/COMMAND)",
                                "CREAR NUEVA SKILL REUTILIZABLE (/COMANDO)",
                            ),
                            muted,
                        ))
                        .child(Input::new(&self.new_skill_name))
                        .child(Input::new(&self.new_skill_desc))
                        .child(Textarea::new(&self.new_skill_body))
                        .child(
                            h_flex().justify_end().child(
                                Button::new("save-new-skill-btn")
                                    .xsmall()
                                    .rounded_full()
                                    .primary()
                                    .label(crate::i18n::tr(lang, "Save skill", "Guardar skill"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.save_new_custom_skill(window, cx);
                                    })),
                            ),
                        ),
                )
            })
            // Empty state
            .when(sections.is_empty(), |col| {
                col.child(
                    div()
                        .p_4()
                        .rounded(crate::theme::radius::surface())
                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .border_1()
                        .border_color(pal.hairline)
                        .bg(surface)
                        .text_xs()
                        .text_color(muted)
                        .child(if has_query {
                            crate::i18n::tr(
                                lang,
                                "No skills match that search. Try another need (e.g. save tokens, git, design, QA) or create a custom skill.",
                                "Ninguna skill coincide con esa búsqueda. Prueba otra necesidad (ej. reducir tokens, git, diseño, QA) o crea una skill propia.",
                            )
                        } else {
                            crate::i18n::tr(
                                lang,
                                "No skills here yet. Open Manage skills to add one.",
                                "No hay skills aquí. Puedes añadirlas desde Gestionar skills.",
                            )
                        }),
                )
            })
            // Sectioned skill groups
            .children(sections.into_iter().map(|(section_key, items)| {
                let sec_title = format!(
                    "{} · {}",
                    skill_category_label(section_key, lang).to_uppercase(),
                    items.len()
                );
                let sec_sub = skill_category_subtitle(section_key, lang);
                v_flex()
                    .w_full()
                    .gap_1p5()
                    .child(
                        h_flex()
                            .w_full()
                            .items_baseline()
                            .justify_between()
                            .gap_2()
                            .pt_1()
                            .child(modal_section_label(sec_title, muted))
                            .when(!picker && !sec_sub.is_empty(), |row| {
                                row.child(
                                    div()
                                        .text_size(ui_px(10.5))
                                        .text_color(muted)
                                        .child(sec_sub),
                                )
                            }),
                    )
                    .child(div().w_full().grid().grid_cols(skill_columns(available)).gap_2()
                        .children(items.into_iter().map(|s| {
                        let ix = row_idx;
                        row_idx += 1;
                        let name = s.name.clone();
                        let pin_name = name.clone();
                        let pinned = pinned_in_chat
                            .iter()
                            .any(|n| n.eq_ignore_ascii_case(&name));
                        let desc = if s.description.trim().is_empty() {
                            crate::i18n::tr(lang, "Reusable instruction", "Instrucción reutilizable").to_owned()
                        } else {
                            s.description.split_whitespace().collect::<Vec<_>>().join(" ")
                        };
                        let detail = format!("/{} · {}\n{}", name, s.source, desc);
                        let icon = match s.category {
                            "Equipo" => LucideIconName::Users,
                            "Creativo" => LucideIconName::Palette,
                            "Código" => LucideIconName::Terminal,
                            "Personal" => LucideIconName::User,
                            "Negocio" => LucideIconName::FileText,
                            _ => LucideIconName::Sparkles,
                        };
                        let pin_tip = if pinned {
                            crate::i18n::tr(lang, "Unpin from chat", "Desfijar del chat")
                        } else {
                            crate::i18n::tr(lang, "Pin to this chat", "Fijar en este chat")
                        };
                        cockpit_button::keyboard_button(
                            v_flex().id(("m-skill-row", ix)), format!("/{name}"))
                            .min_w_0().overflow_hidden()
                            .px_2p5().py_2().gap_1()
                            .rounded(crate::theme::radius::control())
                            .cursor_pointer().border_1()
                            .border_color(if pinned { primary } else { gpui::rgb_to_hsla(pal.hairline) })
                            .bg(if pinned { pal.row_active } else { surface })
                            .hover(move |st| st.bg(row_hover).border_color(primary))
                            .tooltip(move |w, cx| make_wrapped_tooltip(detail.clone(), w, cx))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.active_modal = None;
                                this.apply_autocomplete_token(format!("/{name}"), window, cx);
                            }))
                            .child(h_flex().w_full().min_w_0().items_center().gap_1p5()
                                .child(Icon::new(icon).size(ui_px(14.)).flex_shrink_0().text_color(muted))
                                .child(div().flex_1().min_w_0().truncate().text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD).text_color(fg)
                                    .child(format!("/{}", s.name)))
                                .when(can_pin, |row| row.child(
                                    Button::new(("modal-pin-skill", ix))
                                        .xsmall().ghost().rounded_full()
                                        .accessibility_label(pin_tip).tooltip(pin_tip)
                                        .child(Icon::new(LucideIconName::Pin).size(ui_px(13.))
                                            .text_color(if pinned { primary } else { muted }))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.toggle_pin_skill_in_active_thread(&pin_name, !pinned, cx);
                                        }))
                                )))
                            .child(div().text_size(ui_px(11.)).line_height(ui_px(15.))
                                .text_color(muted).truncate().child(desc))
                    })))
            }))
    }

    pub(in crate::app) fn render_accounts_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let surface = modal_surface_bg(is_dark);
        let kind = self.account_tab;
        let muted = cx.theme().muted_foreground;
        let supports = accounts::supports_profiles(kind);

        v_flex()
            .gap_3()
            .child(self.render_account_switcher_body("modal-acc", false, cx))
            .child(
                h_flex()
                    .px_3()
                    .py_2()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .border_1()
                    .border_color(pal.hairline)
                    .bg(surface)
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(ui_px(11.))
                            .text_color(muted)
                            .whitespace_normal()
                            .child(if supports {
                                crate::i18n::t(
                                    "Each profile stores an independent session so you can switch accounts in 1 click.",
                                    "Cada perfil guarda una sesión independiente para alternar cuentas en 1 clic.",
                                )
                            } else if kind == AgentKind::OpenCode {
                                crate::i18n::t(
                                    "OpenCode unifies free models with your connected providers (Copilot, OpenRouter, Google…).",
                                    "OpenCode unifica modelos gratis con tus proveedores conectados (Copilot, OpenRouter, Google…).",
                                )
                            } else {
                                crate::i18n::t(
                                    "Antigravity and Google Gemini automatically record their limits in Quotas.",
                                    "Antigravity y Google Gemini registran sus límites automáticamente en Cuotas.",
                                )
                            }),
                    )
                    .child(
                        Button::new("modal-acc-open-usage")
                            .xsmall()
                            .ghost()
                            .label(crate::i18n::t("View quotas", "Ver cuotas"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_modal = Some(ActiveModal::Quotas);
                                this.refresh_all_accounts_telemetry(cx);
                                cx.notify();
                            })),
                    ),
            )
    }

}

fn skill_columns(available: f32) -> u16 {
    if available >= 720. { 3 } else if available >= 470. { 2 } else { 1 }
}

fn skill_category_label(cat: &'static str, lang: crate::i18n::UiLanguage) -> &'static str {
    match (cat, lang) {
        ("Equipo", crate::i18n::UiLanguage::En) => "Team",
        ("Negocio", crate::i18n::UiLanguage::En) => "Business",
        ("Creativo", crate::i18n::UiLanguage::En) => "Creative",
        ("Código", crate::i18n::UiLanguage::En) => "Code",
        ("Personal", crate::i18n::UiLanguage::En) => "Personal",
        ("Propias", crate::i18n::UiLanguage::En) => "Custom",
        ("Otros", crate::i18n::UiLanguage::En) => "Other",
        _ => cat,
    }
}

fn skill_category_subtitle(cat: &'static str, lang: crate::i18n::UiLanguage) -> &'static str {
    match cat {
        "Equipo" => crate::i18n::tr(
            lang,
            "Git, PRs, releases, branches & team workflows",
            "Git, PRs, entregas, ramas y flujos de equipo",
        ),
        "Negocio" => crate::i18n::tr(
            lang,
            "Sales, finance, contracts, Office & WhatsApp",
            "Ventas, finanzas, contratos, Office y WhatsApp",
        ),
        "Creativo" => crate::i18n::tr(
            lang,
            "UI/web design, Canva, video, 3D & Roblox",
            "Diseño UI/web, Canva, video, 3D y Roblox",
        ),
        "Código" => crate::i18n::tr(
            lang,
            "Token saving, planning, QA, debugging & MCP",
            "Ahorro de tokens, planes, QA, debug y MCP",
        ),
        "Personal" => crate::i18n::tr(
            lang,
            "Concise writing, notes, study & daily brief",
            "Escritura concisa, notas, estudio y resumen diario",
        ),
        "Propias" => crate::i18n::tr(
            lang,
            "Custom skills from your workspace or folders",
            "Skills propias de tu proyecto o carpetas locales",
        ),
        _ => "",
    }
}

fn normalize_skill_search(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars().flat_map(|c| c.to_lowercase()) {
        let mapped = match ch {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            '/' | '-' | '_' | ',' | '.' | ';' | ':' => ' ',
            other => other,
        };
        out.push(mapped);
    }
    out
}

/// Intent/synonym table so searching by need (e.g. "reducir tokens", "revisar bug", "hacer video")
/// surfaces the right skills even when the exact word isn't in the skill name.
const SKILL_INTENT_ALIASES: &[(&[&str], &[&str])] = &[
    (
        &[
            "token", "tokens", "ahorrar", "ahorro", "reducir", "barato", "gratis", "free",
            "corto", "breve", "resumen", "economico", "gastar", "cuota", "save", "cheap",
            "short", "terse", "concise", "compact",
        ],
        &["caveman", "token-saver", "free-scout", "quiet-verify", "handoff"],
    ),
    (
        &[
            "revisar", "review", "bug", "error", "errores", "qa", "probar", "test", "tests",
            "verificar", "auditar", "seguridad", "security", "cuidado",
        ],
        &[
            "qa",
            "verification-before-completion",
            "careful",
            "security-audit",
            "leaving-pr-comments",
            "council",
        ],
    ),
    (
        &[
            "plan", "planear", "planificar", "entrevista", "preguntas", "arquitectura",
            "investigar", "research", "decidir",
        ],
        &["plan-first", "grill-me", "council", "research", "decision-matrix"],
    ),
    (
        &[
            "git", "pr", "push", "deploy", "publicar", "rama", "branch", "worktree", "merge",
            "subir", "ship", "release", "commit",
        ],
        &[
            "ship",
            "file-pr",
            "babysit-pr",
            "using-git-worktrees",
            "leaving-pr-comments",
            "catch-up",
            "full-send",
        ],
    ),
    (
        &[
            "video", "editar", "clip", "youtube", "contenido", "guion", "redes", "post",
            "reels", "tiktok",
        ],
        &["video-studio", "content-studio", "canva-template", "nano-banana"],
    ),
    (
        &[
            "diseno", "ui", "ux", "web", "frontend", "pagina", "css", "interfaz", "imagen",
            "foto", "logo", "plantilla", "canva", "design",
        ],
        &[
            "gemini-frontend-design",
            "modern-web-guidance",
            "frontend-design",
            "canva-template",
            "nano-banana",
            "asset-art-director",
        ],
    ),
    (
        &["3d", "blender", "modelo", "textura", "pbr", "roblox", "juego", "game", "luau"],
        &["blender-pbr-export", "roblox-studio", "roblox-backend", "asset-art-director"],
    ),
    (
        &[
            "negocio", "ventas", "clientes", "excel", "finanzas", "contrato", "presentacion",
            "pitch", "whatsapp", "office", "word", "pdf", "business", "sales",
        ],
        &[
            "sales-crm-outreach",
            "finance-sheets",
            "contract-review",
            "pitch-deck",
            "decision-matrix",
            "whatsapp-studio",
            "office-docs",
            "last30days",
        ],
    ),
    (
        &[
            "personal", "notas", "reunion", "estudiar", "aprender", "diario", "humanizar",
            "escribir", "mascota", "pet", "notes", "study",
        ],
        &["daily-brief", "meeting-notes", "study-tutor", "humanizer", "caveman", "hatch-pet"],
    ),
    (
        &["crear", "nueva", "mcp", "cli", "automatizar", "matematicas", "musica", "math", "music"],
        &["skill-creator", "find-skills", "mcp-builder", "cli-anything", "evolve-lab"],
    ),
];

fn is_search_stopword(w: &str) -> bool {
    matches!(
        w,
        "para" | "por" | "con" | "sin" | "de" | "del" | "la" | "el" | "los" | "las" | "un"
            | "una" | "unos" | "unas" | "que" | "como" | "algo" | "mi" | "mis" | "en" | "y"
            | "o" | "a" | "al" | "for" | "to" | "the" | "an" | "with" | "my" | "how"
            | "of" | "in" | "on" | "and" | "or"
    )
}

pub(in crate::app) fn skill_matches_need_query(skill: &SkillInfo, raw_query: &str) -> bool {
    let norm_q = normalize_skill_search(raw_query);
    let words: Vec<&str> = norm_q
        .split_whitespace()
        .filter(|w| w.len() >= 2 && !is_search_stopword(w))
        .collect();
    if words.is_empty() {
        return true;
    }

    let mut haystack = String::with_capacity(
        skill.name.len() + skill.description.len() + skill.category.len() + 32,
    );
    haystack.push_str(&normalize_skill_search(&skill.name));
    haystack.push(' ');
    haystack.push_str(&normalize_skill_search(&skill.description));
    haystack.push(' ');
    haystack.push_str(&normalize_skill_search(skill.category));
    haystack.push(' ');
    haystack.push_str(&normalize_skill_search(skill.source));
    for tr in &skill.triggers {
        haystack.push(' ');
        haystack.push_str(&normalize_skill_search(tr));
    }

    let skill_name_lc = skill.name.to_ascii_lowercase();
    words.iter().all(|w| {
        if haystack.contains(w) {
            return true;
        }
        SKILL_INTENT_ALIASES.iter().any(|(keywords, skill_names)| {
            keywords.iter().any(|kw| kw.starts_with(w) || w.starts_with(kw))
                && skill_names.iter().any(|&sn| sn == skill_name_lc)
        })
    })
}

#[cfg(test)]
mod skill_search_tests {
    use super::*;

    #[test]
    fn skill_grid_adapts_to_content_width() {
        assert_eq!(skill_columns(360.), 1);
        assert_eq!(skill_columns(578.), 2);
        assert_eq!(skill_columns(750.), 3);
    }

    fn mk_skill(name: &str, desc: &str, cat: &'static str) -> SkillInfo {
        SkillInfo {
            name: name.to_string(),
            description: desc.to_string(),
            path: std::path::PathBuf::new(),
            source: "Cockpit",
            category: cat,
            triggers: Vec::new(),
        }
    }

    #[test]
    fn need_search_finds_token_saving_skills_in_spanish_and_english() {
        let caveman = mk_skill("caveman", "Respuestas ultra-concisas", "Personal");
        let saver = mk_skill("token-saver", "Optimiza contexto", "Código");
        let blender = mk_skill("blender-pbr-export", "Exportar 3D", "Creativo");

        assert!(skill_matches_need_query(&caveman, "algo para reducir tokens"));
        assert!(skill_matches_need_query(&saver, "algo para reducir tokens"));
        assert!(!skill_matches_need_query(&blender, "algo para reducir tokens"));
        assert!(skill_matches_need_query(&caveman, "save tokens"));
    }

    #[test]
    fn need_search_handles_accents_and_stopwords() {
        let web = mk_skill("gemini-frontend-design", "UI moderna", "Creativo");
        assert!(skill_matches_need_query(&web, "diseño de una página web"));
    }
}
