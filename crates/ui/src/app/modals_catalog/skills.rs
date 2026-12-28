// cockpit-size: La vista de skills comparte búsqueda, filtros de categoría, popover de acciones y grilla en un solo render GPUI.
use super::*;
use orchestrator_runtime::skills;

impl AgentCockpitApp {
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

        // Always keep "All" ("Todas"); hide categories with 0 matching skills.
        let mut categories: Vec<(Option<&'static str>, String, usize)> = vec![(
            None,
            crate::i18n::tr(lang, "All", "Todas").to_string(),
            search_matched.len(),
        )];
        for &cat in skills::SKILL_CATEGORIES {
            let count = search_matched.iter().filter(|s| s.category == cat).count();
            if count > 0 || active_filter == Some(cat) {
                categories.push((Some(cat), skill_category_label(cat, lang).to_string(), count));
            }
        }
        let custom_count = search_matched.iter().filter(|s| is_custom(s)).count();
        if custom_count > 0 || active_filter == Some(custom_cat) {
            categories.push((
                Some(custom_cat),
                crate::i18n::tr(lang, "Custom", "Propias").to_string(),
                custom_count,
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

        let overflow_menu = {
            let view = cx.entity().clone();
            let tip = crate::i18n::tr(lang, "More actions", "Más acciones");
            style_menu_popover(
                Popover::new("skills-overflow-popover").anchor(Anchor::BottomRight),
                is_dark,
            )
            .trigger(
                Button::new("skills-overflow-trigger")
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
                let pop_fg = pop_cx.theme().foreground;
                let pop_muted = pop_cx.theme().muted_foreground;
                let hover = pop_pal.row_hover;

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

                let v_paste = view.clone();
                let v_import = view.clone();

                v_flex()
                    .w(clamped_popover_w(210., window))
                    .gap(ui_px(2.))
                    .child(
                        menu_row(
                            "m-skill-paste-md",
                            LucideIconName::Copy,
                            crate::i18n::tr(lang, "Paste .md", "Pegar .md").into(),
                        )
                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                            pop.dismiss(window, cx);
                            v_paste.update(cx, |this, cx| {
                                let clip = cx
                                    .read_from_clipboard()
                                    .and_then(|item| item.text())
                                    .unwrap_or_default();
                                match skills::import_skill_markdown(&clip, "skill-importada") {
                                    Ok(slug) => {
                                        this.skills = skills::discover_skills(&this.working_dir);
                                        this.skill_notice = Some(
                                            if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                format!("✓ Skill `/{slug}` imported and ready.")
                                            } else {
                                                format!("✓ Skill `/{slug}` importada y lista.")
                                            },
                                        );
                                    }
                                    Err(err) => {
                                        this.skill_notice = Some(err);
                                    }
                                }
                                cx.notify();
                            });
                        })),
                    )
                    .child(
                        menu_row(
                            "m-skill-import",
                            LucideIconName::FolderOpen,
                            crate::i18n::tr(lang, "Import folder", "Importar carpeta").into(),
                        )
                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                            pop.dismiss(window, cx);
                            v_import.update(cx, |this, cx| {
                                this.import_skill_dialog(cx);
                            });
                        })),
                    )
                    .child(
                        menu_row(
                            "m-skill-folder",
                            LucideIconName::Folder,
                            crate::i18n::tr(lang, "Open folder", "Abrir carpeta").into(),
                        )
                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                            pop.dismiss(window, cx);
                            skills::open_skills_folder();
                        })),
                    )
            })
        };

        v_flex()
            .gap_3()
            .when_some(self.skill_notice.clone(), |col, notice| {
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
                        .child(notice),
                )
            })
            // ── Minimal top toolbar: Search + quiet Create + overflow ⋯ ──
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .h(ui_px(36.))
                            .px(ui_px(10.))
                            .gap_2()
                            .items_center()
                            .rounded(crate::theme::radius::control())
                            .bg(surface)
                            .border_1()
                            .border_color(pal.hairline)
                            .child(
                                Icon::new(LucideIconName::Search)
                                    .size(ui_px(13.5))
                                    .flex_shrink_0()
                                    .text_color(muted),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&self.skill_search_input).appearance(false).cleanable(true)),
                            ),
                    )
                    .when(picker, |row| {
                        row.child(
                            Button::new("skill-manage")
                                .small()
                                .ghost()
                                .icon(LucideIconName::SlidersHorizontal)
                                .tooltip(crate::i18n::tr(lang, "Manage skills", "Gestionar skills"))
                                .accessibility_label(crate::i18n::tr(
                                    lang,
                                    "Manage skills",
                                    "Gestionar skills",
                                ))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal_standalone = false;
                                    cx.notify();
                                })),
                        )
                    })
                    .when(!picker, |row| {
                        row.child(
                            settings_soft_button(
                                "m-skill-create-toggle",
                                if self.show_new_skill_form {
                                    crate::i18n::tr(lang, "Close", "Cerrar")
                                } else {
                                    crate::i18n::tr(lang, "+ New", "+ Nueva")
                                },
                                is_dark,
                                fg,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_new_skill_form = !this.show_new_skill_form;
                                cx.notify();
                            })),
                        )
                        .child(overflow_menu)
                    }),
            )
            // ── Clean category filter pills (no noisy counts) ──
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_1()
                    .flex_wrap()
                    .children(categories.into_iter().enumerate().map(|(cix, (cat_opt, label, _count))| {
                        let is_active = active_filter == cat_opt;
                        settings_segment(
                            ("m-skill-cat-pill", cix),
                            is_active,
                            label.clone(),
                            is_dark,
                            fg,
                            muted,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.skill_filter_category = cat_opt;
                            cx.notify();
                        }))
                        .child(label)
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
                        .map(|group| settings_section(group, surface, pal.border))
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
            // ── Clean centered empty state ──
            .when(sections.is_empty(), |col| {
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
                            Icon::new(LucideIconName::Sparkles)
                                .size(ui_px(24.))
                                .text_color(muted),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(if has_query {
                                    crate::i18n::tr(
                                        lang,
                                        "No skills match that search.",
                                        "Ninguna skill coincide con esa búsqueda.",
                                    )
                                } else {
                                    crate::i18n::tr(
                                        lang,
                                        "No skills here yet.",
                                        "Aún no hay skills aquí.",
                                    )
                                }),
                        )
                        .child(if has_query {
                            settings_soft_button(
                                "m-skill-empty-clear",
                                crate::i18n::tr(lang, "Clear search", "Limpiar búsqueda"),
                                is_dark,
                                fg,
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.skill_search_input.update(cx, |s, cx| {
                                    s.set_value(String::new(), window, cx);
                                });
                                this.skill_filter_category = None;
                                cx.notify();
                            }))
                            .into_any_element()
                        } else if picker {
                            settings_soft_button(
                                "m-skill-empty-manage",
                                crate::i18n::tr(lang, "Manage skills", "Gestionar skills"),
                                is_dark,
                                fg,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.modal_standalone = false;
                                cx.notify();
                            }))
                            .into_any_element()
                        } else {
                            Button::new("m-skill-empty-create")
                                .xsmall()
                                .rounded_full()
                                .primary()
                                .icon(LucideIconName::Plus)
                                .label(crate::i18n::tr(lang, "Create skill", "Crear skill"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.show_new_skill_form = true;
                                    cx.notify();
                                }))
                                .into_any_element()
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
                    .child(
                        div()
                            .w_full()
                            .grid()
                            .grid_cols(skill_columns(available))
                            .gap_2()
                            .children(items.into_iter().map(|s| {
                                let ix = row_idx;
                                row_idx += 1;
                                let name = s.name.clone();
                                let pin_name = name.clone();
                                let pinned = pinned_in_chat
                                    .iter()
                                    .any(|n| n.eq_ignore_ascii_case(&name));
                                let desc = if s.description.trim().is_empty() {
                                    crate::i18n::tr(
                                        lang,
                                        "Reusable instruction",
                                        "Instrucción reutilizable",
                                    )
                                    .to_owned()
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
                                    v_flex().id(("m-skill-row", ix)),
                                    format!("/{name}"),
                                )
                                .min_w_0()
                                .overflow_hidden()
                                .px_2p5()
                                .py_2()
                                .gap_1()
                                .rounded(crate::theme::radius::control())
                                .cursor_pointer()
                                .map(|row| settings_section(row, surface, pal.hairline))
                                .when(pinned, |row| row.bg(pal.row_active).border_color(primary))
                                .hover(move |st| st.bg(row_hover).border_color(primary))
                                .tooltip(move |w, cx| make_wrapped_tooltip(detail.clone(), w, cx))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.active_modal = None;
                                    this.apply_autocomplete_token(format!("/{name}"), window, cx);
                                }))
                                .child(
                                    h_flex()
                                        .w_full()
                                        .min_w_0()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            Icon::new(icon)
                                                .size(ui_px(14.))
                                                .flex_shrink_0()
                                                .text_color(muted),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .child(format!("/{}", s.name)),
                                        )
                                        .when(can_pin, |row| {
                                            row.child(
                                                Button::new(("modal-pin-skill", ix))
                                                    .xsmall()
                                                    .ghost()
                                                    .rounded_full()
                                                    .accessibility_label(pin_tip)
                                                    .tooltip(pin_tip)
                                                    .child(
                                                        Icon::new(LucideIconName::Pin)
                                                            .size(ui_px(13.))
                                                            .text_color(if pinned {
                                                                primary
                                                            } else {
                                                                muted
                                                            }),
                                                    )
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        this.toggle_pin_skill_in_active_thread(
                                                            &pin_name, !pinned, cx,
                                                        );
                                                    })),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(ui_px(11.))
                                        .line_height(ui_px(15.))
                                        .text_color(muted)
                                        .truncate()
                                        .child(desc),
                                )
                            })),
                    )
            }))
    }
}
