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
}
