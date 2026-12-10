//! Popovers de permisos de ejecución y optimización estructurada de prompts.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_permissions_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let access = self.current_access();
        let lang = self.ui_language;
        let view = cx.entity().clone();

        let access_color = cx.theme().muted_foreground;
        let (access_name, access_icon, tip) = match access {
            PermissionProfile::SafeReadOnly => (
                crate::i18n::tr(lang, "Read", "Lectura"),
                LucideIconName::Eye,
                crate::i18n::tr(
                    lang,
                    "Chat permissions: Read · Reads and plans without touching files",
                    "Permisos de este chat: Lectura · Solo lee y planea, sin tocar archivos",
                ),
            ),
            PermissionProfile::AcceptEdits => (
                crate::i18n::tr(lang, "Edit", "Editar"),
                LucideIconName::ShieldCheck,
                crate::i18n::tr(
                    lang,
                    "Chat permissions: Edit · Modifies project files",
                    "Permisos de este chat: Editar · Modifica archivos del proyecto",
                ),
            ),
            PermissionProfile::FullAutoBypass => (
                "Turbo",
                LucideIconName::Zap,
                crate::i18n::tr(
                    lang,
                    "Chat permissions: Turbo · Full control without asking (terminal, apps & files)",
                    "Permisos de este chat: Turbo · Control total sin pedir permiso (terminal, apps y archivos)",
                ),
            ),
        };

        style_menu_popover(
            Popover::new("composer-permissions-popover")
                .anchor(Anchor::BottomLeft),
            cx.theme().is_dark(),
        )
            .trigger(
                Button::new("composer-permissions-trigger")
                    .xsmall()
                    .ghost()
                    .rounded_full()
                    .tooltip(tip)
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(Icon::new(access_icon).xsmall().text_color(access_color))
                            .child(div().text_size(px(11.)).font_weight(gpui::FontWeight::MEDIUM).child(access_name))
                            .child(Icon::new(LucideIconName::ChevronDown).xsmall()),
                    ),
            )
            .content(move |_, _, pop_cx| {
                let dark_now = pop_cx.theme().is_dark();
                let pal = floating_palette(dark_now);
                let theme_pal = crate::theme::current_palette();
                let fg = pop_cx.theme().foreground;
                let muted = pop_cx.theme().muted_foreground;
                let primary = pop_cx.theme().primary;
                let row_hover = pal.row_hover;
                let sel_bg = gpui::Hsla {
                    alpha: if theme_pal.high_contrast { 0.22 } else if dark_now { 0.13 } else { 0.10 },
                    ..primary
                };
                let sel_border = gpui::Hsla {
                    alpha: if theme_pal.high_contrast { 0.85 } else { 0.0 },
                    ..primary
                };
                let transparent = gpui::Hsla { alpha: 0.0, ..primary };
                let profiles = [
                    (
                        PermissionProfile::SafeReadOnly,
                        LucideIconName::Eye,
                        crate::i18n::tr(lang, "Read", "Lectura"),
                        crate::i18n::tr(lang, "Read & plan only · never edits files or terminal", "Solo lee y planea · no toca archivos ni terminal"),
                    ),
                    (
                        PermissionProfile::AcceptEdits,
                        LucideIconName::ShieldCheck,
                        crate::i18n::tr(lang, "Edit", "Editar"),
                        crate::i18n::tr(lang, "Edits project files directly", "Edita archivos del proyecto directamente"),
                    ),
                    (
                        PermissionProfile::FullAutoBypass,
                        LucideIconName::Zap,
                        "Turbo",
                        crate::i18n::tr(lang, "Full control without asking: terminal, apps & PC", "Control total sin pedir permiso: terminal, apps y PC"),
                    ),
                ];

                v_flex()
                    .w(px(286.))
                    .gap(px(2.))
                    .child(menu_section_header(
                        crate::i18n::tr(lang, "CHAT PERMISSIONS", "PERMISOS DE ESTE CHAT"),
                        muted,
                    ))
                    .children(profiles.into_iter().enumerate().map(|(ix, (prof, ic, title, desc))| {
                        let is_sel = access == prof;
                        let v = view.clone();
                        h_flex()
                            .id(("pick-access", ix))
                            .w_full()
                            .px_2()
                            .py(px(7.))
                            .gap_2()
                            .rounded(px(9.5))
                            .border_1()
                            .border_color(if is_sel { sel_border } else { transparent })
                            .bg(if is_sel { sel_bg } else { transparent })
                            .items_center()
                            .cursor_pointer()
                            .when(!is_sel, |d| d.hover(move |s| s.bg(row_hover)))
                            .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                v.update(cx, |this, cx| {
                                    this.set_access(prof);
                                    cx.notify();
                                });
                                pop.dismiss(window, cx);
                            }))
                            .when(is_sel, |row| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .w(px(3.))
                                        .h(px(22.))
                                        .rounded_full()
                                        .bg(primary),
                                )
                            })
                            .child(
                                Icon::new(ic).size(px(13.5)).text_color(if is_sel {
                                    primary
                                } else {
                                    muted
                                }),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(1.5))
                                    .child(
                                        div()
                                            .text_xs()
                                            .line_height(px(16.))
                                            .font_weight(if is_sel { gpui::FontWeight::SEMIBOLD } else { gpui::FontWeight::MEDIUM })
                                            .text_color(if is_sel { fg } else { gpui::Hsla { alpha: 0.9, ..fg } })
                                            .child(title),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .line_height(px(14.5))
                                            .text_color(if theme_pal.high_contrast { muted } else { gpui::Hsla { alpha: 0.78, ..muted } })
                                            .whitespace_normal()
                                            .child(desc),
                                    ),
                            )
                            .when(is_sel, |row| {
                                row.child(
                                    Icon::new(LucideIconName::Check)
                                        .size(px(13.))
                                        .text_color(primary),
                                )
                            })
                    }))
            })
    }

    /// Botón accesible de skills creadas/importadas por el usuario junto a Permisos (`Edit`).
    pub(in crate::app) fn render_skills_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.ui_language;
        let view = cx.entity().clone();
        let muted_trigger = cx.theme().muted_foreground;
        let user_skills: Vec<(String, String, &'static str)> = self
            .skills
            .iter()
            .filter(|s| s.source != "Cockpit")
            .map(|s| (s.name.clone(), s.description.clone(), s.source))
            .collect();
        let skill_count = user_skills.len();
        let tip = crate::i18n::tr(
            lang,
            "Your skills · Insert or manage custom /skills",
            "Tus skills · Inserta o gestiona tus /skills creadas",
        );

        style_menu_popover(
            Popover::new("composer-skills-popover")
                .anchor(Anchor::BottomLeft),
            cx.theme().is_dark(),
        )
        .trigger(
            Button::new("composer-skills-trigger")
                .xsmall()
                .ghost()
                .rounded_full()
                .tooltip(tip)
                .child(
                    h_flex()
                        .items_center()
                        .gap_1()
                        .child(Icon::new(LucideIconName::Sparkles).xsmall().text_color(muted_trigger))
                        .child(
                            div()
                                .text_size(px(11.))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .child("Skills"),
                        )
                        .when(skill_count > 0, |row| {
                            row.child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(muted_trigger)
                                    .child(skill_count.to_string()),
                            )
                        })
                        .child(Icon::new(LucideIconName::ChevronDown).xsmall()),
                ),
        )
        .content(move |_, _, pop_cx| {
            let dark_now = pop_cx.theme().is_dark();
            let pal = floating_palette(dark_now);
            let fg = pop_cx.theme().foreground;
            let muted = pop_cx.theme().muted_foreground;
            let primary = pop_cx.theme().primary;
            let row_hover = pal.row_hover;
            let hairline = pal.hairline;
            let has_skills = !user_skills.is_empty();
            let v_manage = view.clone();

            v_flex()
                .w(px(300.))
                .gap(px(4.))
                .child(menu_section_header(
                    crate::i18n::tr(lang, "YOUR SKILLS", "TUS SKILLS"),
                    muted,
                ))
                .when(!has_skills, |col| {
                    col.child(
                        div()
                            .px_2()
                            .py_2()
                            .text_size(px(11.))
                            .text_color(muted)
                            .whitespace_normal()
                            .child(crate::i18n::tr(
                                lang,
                                "No custom skills yet. Create or import one to invoke it with /skill.",
                                "Aún no has creado skills. Crea o importa una para usarla con /skill.",
                            )),
                    )
                })
                .when(has_skills, |col| {
                    col.child(
                        v_flex()
                            .id("composer-skills-list")
                            .max_h(px(260.))
                            .overflow_y_scroll()
                            .gap(px(2.))
                            .children(user_skills.iter().enumerate().map(|(ix, (name, desc, source))| {
                                let name_click = name.clone();
                                let v = view.clone();
                                h_flex()
                                    .id(("pick-user-skill", ix))
                                    .w_full()
                                    .px_2()
                                    .py(px(6.))
                                    .gap_2()
                                    .rounded(px(8.5))
                                    .items_center()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(row_hover))
                                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                        let token = format!("/{name_click}");
                                        v.update(cx, |this, cx| {
                                            this.apply_autocomplete_token(token, window, cx);
                                        });
                                        pop.dismiss(window, cx);
                                    }))
                                    .child(
                                        Icon::new(LucideIconName::Sparkles)
                                            .size(px(12.5))
                                            .text_color(primary),
                                    )
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .gap(px(1.))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(fg)
                                                    .truncate()
                                                    .child(format!("/{name}")),
                                            )
                                            .when(!desc.is_empty(), |info| {
                                                info.child(
                                                    div()
                                                        .text_size(px(10.5))
                                                        .text_color(muted)
                                                        .truncate()
                                                        .child(desc.clone()),
                                                )
                                            }),
                                    )
                                    .child(menu_pill_badge(*source, false, false, dark_now, fg, muted))
                            })),
                    )
                })
                .child(
                    div()
                        .w_full()
                        .pt_1p5()
                        .mt_0p5()
                        .border_t_1()
                        .border_color(hairline)
                        .child(
                            h_flex()
                                .id("composer-skills-manage-btn")
                                .w_full()
                                .px_2()
                                .py(px(6.))
                                .gap_1p5()
                                .rounded(px(8.))
                                .items_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(row_hover))
                                .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                    v_manage.update(cx, |this, cx| {
                                        this.active_modal = Some(ActiveModal::Skills);
                                        if !has_skills {
                                            this.show_new_skill_form = true;
                                        }
                                        cx.notify();
                                    });
                                    pop.dismiss(window, cx);
                                }))
                                .child(
                                    Icon::new(LucideIconName::Plus)
                                        .size(px(12.5))
                                        .text_color(primary),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .child(crate::i18n::tr(
                                            lang,
                                            "Create or manage skills",
                                            "Crear o gestionar skills",
                                        )),
                                ),
                        ),
                )
        })
    }

    /// Control discreto monocromo de reglas fijas (`/pin` chat + `/learn` proyecto) junto a Permisos.
    #[allow(dead_code)]
    pub(in crate::app) fn render_pinned_rules_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let lang = self.ui_language;
        let view = cx.entity().clone();

        let chat_rules = self.active_chat_pinned_rules();
        let proj_rules = self.active_project_learned_rules();
        let total_rules = chat_rules.len() + proj_rules.len();
        let has_rules = total_rules > 0;

        let tip = if has_rules {
            let mut preview: Vec<String> = chat_rules
                .iter()
                .chain(proj_rules.iter())
                .take(4)
                .map(|r| format!("• {}", clip_chars(r, 72)))
                .collect();
            if total_rules > 4 {
                preview.push(format!("… +{} más", total_rules - 4));
            }
            format!(
                "{} ({total_rules})\n{}\n{}",
                crate::i18n::tr(lang, "Active pinned rules", "Reglas fijas activas"),
                preview.join("\n"),
                crate::i18n::tr(
                    lang,
                    "Click to edit or remove (/pin · /learn)",
                    "Clic para editar o quitar (/pin · /learn)",
                )
            )
        } else {
            crate::i18n::tr(
                lang,
                "Pinned rules for this chat\nInstructions the AI keeps on every turn & subagent (/pin)",
                "Reglas fijas de este chat\nInstrucciones que la IA recuerda en cada turno y subagentes (/pin)",
            )
            .to_string()
        };

        style_menu_popover(
            Popover::new("composer-pinned-rules-popover")
                .anchor(Anchor::BottomLeft),
            is_dark,
        )
        .trigger(
            Button::new("composer-pinned-rules-trigger")
                .xsmall()
                .ghost()
                .rounded_full()
                .when(has_rules, |b| b.bg(pal.pill_bg))
                .tooltip(tip)
                .child(
                    h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Icon::new(LucideIconName::Pin)
                                .size(px(12.))
                                .text_color(if has_rules {
                                    gpui::Hsla { alpha: 0.88, ..fg }
                                } else {
                                    muted
                                }),
                        )
                        .when(has_rules, |row| {
                            row.child(
                                div()
                                    .text_size(px(11.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(fg)
                                    .child(format!("{total_rules}")),
                            )
                        }),
                ),
        )
        .content(move |_, _, pop_cx| {
            let dark_now = pop_cx.theme().is_dark();
            let pal = floating_palette(dark_now);
            let fg = pop_cx.theme().foreground;
            let muted = pop_cx.theme().muted_foreground;
            let danger = pop_cx.theme().danger;
            let row_hover = pal.row_hover;
            let hairline = pal.hairline;

            let (live_chat_rules, live_proj_rules, has_project, scope_project, input_entity) = {
                let app = view.read(pop_cx);
                let dir = app
                    .active_thread_ref()
                    .map(|t| t.working_dir.clone())
                    .unwrap_or_else(|| app.working_dir.clone());
                let has_proj = !is_general_chat_dir(&dir);
                (
                    app.active_chat_pinned_rules(),
                    app.active_project_learned_rules(),
                    has_proj,
                    app.pin_rule_scope_project && has_proj,
                    app.pin_rule_input.clone(),
                )
            };

            let v_scope_chat = view.clone();
            let v_scope_proj = view.clone();
            let v_add = view.clone();
            let v_clear = view.clone();
            let v_rows = view.clone();
            let v_proj_rows = view.clone();

            v_flex()
                .w(px(332.))
                .gap_1p5()
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(menu_section_header(
                            crate::i18n::tr(lang, "PINNED RULES", "REGLAS FIJAS"),
                            muted,
                        ))
                        .when(has_project, |row| {
                            row.child(
                                h_flex()
                                    .items_center()
                                    .gap(px(2.))
                                    .p(px(2.))
                                    .rounded_full()
                                    .bg(pal.pill_bg)
                                    .child(
                                        div()
                                            .id("pin-scope-chat")
                                            .px_2()
                                            .py(px(1.5))
                                            .rounded_full()
                                            .cursor_pointer()
                                            .text_size(px(10.))
                                            .font_weight(if !scope_project {
                                                gpui::FontWeight::MEDIUM
                                            } else {
                                                gpui::FontWeight::NORMAL
                                            })
                                            .text_color(if !scope_project { fg } else { muted })
                                            .when(!scope_project, |d| d.bg(pal.row_active))
                                            .on_click(pop_cx.listener(move |_, _, _, cx| {
                                                v_scope_chat.update(cx, |this, cx| {
                                                    this.pin_rule_scope_project = false;
                                                    cx.notify();
                                                });
                                            }))
                                            .child(crate::i18n::tr(lang, "This chat", "Este chat")),
                                    )
                                    .child(
                                        div()
                                            .id("pin-scope-project")
                                            .px_2()
                                            .py(px(1.5))
                                            .rounded_full()
                                            .cursor_pointer()
                                            .text_size(px(10.))
                                            .font_weight(if scope_project {
                                                gpui::FontWeight::MEDIUM
                                            } else {
                                                gpui::FontWeight::NORMAL
                                            })
                                            .text_color(if scope_project { fg } else { muted })
                                            .when(scope_project, |d| d.bg(pal.row_active))
                                            .on_click(pop_cx.listener(move |_, _, _, cx| {
                                                v_scope_proj.update(cx, |this, cx| {
                                                    this.pin_rule_scope_project = true;
                                                    cx.notify();
                                                });
                                            }))
                                            .child(crate::i18n::tr(lang, "Project", "Proyecto")),
                                    ),
                            )
                        }),
                )
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap_1()
                        .px_2()
                        .py(px(2.))
                        .rounded(px(9.))
                        .bg(pal.pill_bg)
                        .border_1()
                        .border_color(hairline)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&input_entity).xsmall().appearance(false)),
                        )
                        .child(
                            div()
                                .id("pin-rule-add-btn")
                                .flex_shrink_0()
                                .size(px(22.))
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .text_color(muted)
                                .hover(move |s| s.bg(row_hover).text_color(fg))
                                .tooltip(|w, cx| {
                                    make_wrapped_tooltip("Agregar regla fija (Enter)".into(), w, cx)
                                })
                                .on_click(pop_cx.listener(move |_, _, window, cx| {
                                    v_add.update(cx, |this, cx| {
                                        this.submit_pin_rule_input(window, cx);
                                    });
                                }))
                                .child(Icon::new(LucideIconName::Plus).size(px(13.))),
                        ),
                )
                .when(live_chat_rules.is_empty() && live_proj_rules.is_empty(), |col| {
                    col.child(
                        div()
                            .px_1p5()
                            .py_1()
                            .text_size(px(10.5))
                            .line_height(px(15.))
                            .text_color(gpui::Hsla { alpha: 0.78, ..muted })
                            .whitespace_normal()
                            .child(crate::i18n::tr(
                                lang,
                                "Pin style, material, or workflow rules. Kept active on every turn, after compaction, and in subagents.",
                                "Fija estilo, materiales o límites. Se mantienen activos en cada turno, tras compactar y en subagentes.",
                            )),
                    )
                })
                .when(!live_chat_rules.is_empty(), |col| {
                    col.child(
                        v_flex()
                            .w_full()
                            .gap(px(2.))
                            .children(live_chat_rules.iter().enumerate().map(|(ix, rule)| {
                                let v_rm = v_rows.clone();
                                let v_prom = v_rows.clone();
                                h_flex()
                                    .id(("chat-pinned-rule-row", ix))
                                    .w_full()
                                    .px_2()
                                    .py(px(5.5))
                                    .gap_2()
                                    .rounded(px(8.))
                                    .items_start()
                                    .hover(move |s| s.bg(row_hover))
                                    .child(
                                        div()
                                            .mt(px(5.))
                                            .flex_shrink_0()
                                            .size(px(4.))
                                            .rounded_full()
                                            .bg(gpui::Hsla { alpha: 0.55, ..fg }),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_size(px(11.5))
                                            .line_height(px(15.5))
                                            .text_color(gpui::Hsla { alpha: 0.92, ..fg })
                                            .whitespace_normal()
                                            .child(rule.clone()),
                                    )
                                    .child(
                                        h_flex()
                                            .flex_shrink_0()
                                            .items_center()
                                            .gap(px(2.))
                                            .when(has_project, |acts| {
                                                acts.child(
                                                    div()
                                                        .id(("promote-pin-rule", ix))
                                                        .size(px(18.))
                                                        .rounded_md()
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .cursor_pointer()
                                                        .text_color(muted)
                                                        .hover(move |s| s.text_color(fg))
                                                        .tooltip(|w, cx| {
                                                            make_wrapped_tooltip(
                                                                "Mover a todo el proyecto (.cockpit/rules/learned.md)".into(),
                                                                w,
                                                                cx,
                                                            )
                                                        })
                                                        .on_click(pop_cx.listener(move |_, _, _, cx| {
                                                            v_prom.update(cx, |this, cx| {
                                                                this.promote_pinned_rule_to_project(ix, cx);
                                                            });
                                                        }))
                                                        .child(
                                                            Icon::new(LucideIconName::ArrowUpRight)
                                                                .size(px(11.)),
                                                        ),
                                                )
                                            })
                                            .child(
                                                div()
                                                    .id(("rm-pin-rule", ix))
                                                    .size(px(18.))
                                                    .rounded_md()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .text_size(px(12.))
                                                    .text_color(muted)
                                                    .hover(move |s| s.text_color(danger))
                                                    .on_click(pop_cx.listener(move |_, _, _, cx| {
                                                        v_rm.update(cx, |this, cx| {
                                                            let _ = this.remove_pinned_rule_at(ix, cx);
                                                        });
                                                    }))
                                                    .child("×"),
                                            ),
                                    )
                            })),
                    )
                })
                .when(!live_proj_rules.is_empty(), |col| {
                    col.when(!live_chat_rules.is_empty(), |c| {
                        c.child(div().w_full().h(px(1.)).bg(hairline))
                    })
                    .child(menu_section_header(
                        crate::i18n::tr(lang, "PROJECT (.cockpit/rules)", "PROYECTO (.cockpit/rules)"),
                        muted,
                    ))
                    .child(
                        v_flex()
                            .w_full()
                            .gap(px(2.))
                            .children(live_proj_rules.iter().enumerate().map(|(ix, rule)| {
                                let v_rm = v_proj_rows.clone();
                                h_flex()
                                    .id(("proj-learned-rule-row", ix))
                                    .w_full()
                                    .px_2()
                                    .py(px(5.))
                                    .gap_2()
                                    .rounded(px(8.))
                                    .items_start()
                                    .hover(move |s| s.bg(row_hover))
                                    .child(
                                        Icon::new(LucideIconName::FolderOpen)
                                            .size(px(10.5))
                                            .text_color(muted),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_size(px(11.))
                                            .line_height(px(15.))
                                            .text_color(gpui::Hsla { alpha: 0.85, ..fg })
                                            .whitespace_normal()
                                            .child(rule.clone()),
                                    )
                                    .child(
                                        div()
                                            .id(("rm-proj-rule", ix))
                                            .flex_shrink_0()
                                            .size(px(18.))
                                            .rounded_md()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .text_size(px(12.))
                                            .text_color(muted)
                                            .hover(move |s| s.text_color(danger))
                                            .on_click(pop_cx.listener(move |_, _, _, cx| {
                                                v_rm.update(cx, |this, cx| {
                                                    this.remove_project_learned_rule_at(ix, cx);
                                                });
                                            }))
                                            .child("×"),
                                    )
                            })),
                    )
                })
                .when(!live_chat_rules.is_empty(), |col| {
                    col.child(
                        h_flex()
                            .w_full()
                            .pt_1()
                            .border_t_1()
                            .border_color(hairline)
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(gpui::Hsla { alpha: 0.72, ..muted })
                                    .child("/pin · /unpin · /learn"),
                            )
                            .child(
                                div()
                                    .id("clear-all-pin-rules")
                                    .cursor_pointer()
                                    .text_size(px(10.5))
                                    .text_color(muted)
                                    .hover(move |s| s.text_color(fg))
                                    .on_click(pop_cx.listener(move |_, _, _, cx| {
                                        v_clear.update(cx, |this, cx| {
                                            let _ = this.clear_pinned_rules(cx);
                                        });
                                    }))
                                    .child(crate::i18n::tr(lang, "Clear chat rules", "Limpiar chat")),
                            ),
                    )
                })
        })
    }

    pub(in crate::app) fn trigger_prompt_optimize_ai(
        &mut self,
        lang: router::PromptOptimizeLanguage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.structuring_prompt_ai {
            return;
        }
        let cur = self.prompt_input.read(cx).value().to_string();
        if cur.trim().is_empty() {
            return;
        }
        self.structuring_prompt_ai = true;
        self.prompt_opt_seq = self.prompt_opt_seq.wrapping_add(1);
        let seq = self.prompt_opt_seq;
        self.prompt_opt_notice = Some(match lang {
            router::PromptOptimizeLanguage::KeepOriginal => "Optimizando prompt con IA...".to_string(),
            router::PromptOptimizeLanguage::English => "Optimizando y traduciendo a inglés...".to_string(),
        });
        cx.notify();

        let cwd = self.working_dir.clone();
        let original = cur.clone();
        let task = cx.background_executor().spawn(async move {
            router::optimize_prompt_with_ai(&original, lang, cwd, None)
        });
        cx.spawn_in(window, async move |weak_self, cx| {
            let res = task.await;
            let _ = weak_self.update_in(cx, |this, window, cx| {
                if this.prompt_opt_seq != seq {
                    return;
                }
                this.structuring_prompt_ai = false;
                match res {
                    Ok(out) => {
                        let live = this.prompt_input.read(cx).value().to_string();
                        if live == cur {
                            workspace_state::save_composer_draft_async(out.optimized.clone());
                            this.prompt_input.update(cx, |i, cx| {
                                i.set_value(&out.optimized, window, cx);
                            });
                            let delta = if out.original_est_tokens > 0 {
                                let pct = ((out.original_est_tokens as isize - out.optimized_est_tokens as isize) * 100)
                                    / out.original_est_tokens as isize;
                                if pct > 0 {
                                    format!(" (-{pct}%)")
                                } else {
                                    String::new()
                                }
                            } else {
                                String::new()
                            };
                            this.prompt_opt_notice = Some(format!(
                                "{} · ~{}→{} tok{}",
                                out.model_label,
                                out.original_est_tokens,
                                out.optimized_est_tokens,
                                delta
                            ));
                        } else {
                            this.prompt_opt_notice = Some("Borrador modificado mientras optimizaba (no sobreescrito)".into());
                        }
                    }
                    Err(err) => {
                        this.prompt_opt_notice = Some(format!("IA no disponible: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn render_prompt_structure_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let primary = cx.theme().primary;
        let busy = self.structuring_prompt_ai;
        let notice = self.prompt_opt_notice.clone();
        let btn_bg: gpui::Hsla = if busy {
            gpui::Hsla { alpha: if is_dark { 0.18 } else { 0.14 }, ..primary }
        } else {
            gpui::rgb_to_hsla(pal.pill_bg)
        };
        let btn_border: gpui::Hsla = if busy {
            gpui::Hsla { alpha: 0.45, ..primary }
        } else {
            gpui::rgb_to_hsla(pal.border)
        };
        let view = cx.entity().clone();
        let tip = notice
            .clone()
            .unwrap_or_else(|| "Limpiar y estructurar prompt (Local $0 · IA ES · IA → Inglés -25% tok)".into());

        style_menu_popover(
            Popover::new("comp-structure-popover")
                .anchor(Anchor::BottomRight),
            is_dark,
        )
            .trigger(
                Button::new("comp-structure-btn")
                    .xsmall()
                    .ghost()
                    .w(px(24.))
                    .h(px(24.))
                    .p_0()
                    .rounded_full()
                    .bg(btn_bg)
                    .border_1()
                    .border_color(btn_border)
                    .tooltip(tip)
                    .child(if busy {
                        crate::usage_ring::orbital_arc(
                            "comp-structure-arc",
                            12.5,
                            cx.theme().primary,
                            is_dark,
                        )
                    } else {
                        Icon::new(LucideIconName::Sparkles)
                            .size(px(12.5))
                            .text_color(cx.theme().muted_foreground)
                            .into_any_element()
                    }),
            )
                    .content(move |_, _, pop_cx| {
                        let dark_now = pop_cx.theme().is_dark();
                        let pal = floating_palette(dark_now);
                        let fg = pop_cx.theme().foreground;
                        let muted = pop_cx.theme().muted_foreground;
                        let row_hover = pal.row_hover;
                        let v_local = view.clone();
                        let v_ai_es = view.clone();
                        let v_ai_en = view.clone();

                        v_flex()
                            .w(px(294.))
                            .gap(px(2.))
                            .child(menu_section_header("ESTRUCTURAR PROMPT", muted))
                            .child(
                                div()
                                    .id("opt-prompt-local")
                                    .px_2p5()
                                    .py(px(7.))
                                    .rounded(px(9.))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(row_hover))
                                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                        v_local.update(cx, |this, cx| {
                                            let cur = this.prompt_input.read(cx).value().to_string();
                                            let proj_dir = this.current_project();
                                            let out = router::structure_prompt_zero_cost_in_dir(
                                                &cur,
                                                Some(proj_dir.as_path()),
                                            );
                                            if out.changed {
                                                workspace_state::save_composer_draft_async(out.structured.clone());
                                                this.prompt_input.update(cx, |i, cx| {
                                                    i.set_value(&out.structured, window, cx);
                                                });
                                                let mut parts = vec!["Local ($0)".to_string()];
                                                if out.task_count > 1 {
                                                    parts.push(format!("{} tareas", out.task_count));
                                                }
                                                if out.resolved_file_count > 0 {
                                                    parts.push(format!("{} ruta(s) resuelta(s)", out.resolved_file_count));
                                                } else if out.file_count > 0 {
                                                    parts.push(format!("{} archivo(s)", out.file_count));
                                                }
                                                if out.original_est_tokens > out.structured_est_tokens
                                                    && out.original_est_tokens > 0
                                                {
                                                    let pct = ((out.original_est_tokens - out.structured_est_tokens) * 100)
                                                        / out.original_est_tokens;
                                                    if pct > 0 {
                                                        parts.push(format!(
                                                            "~{}→{} tok (-{pct}%)",
                                                            out.original_est_tokens,
                                                            out.structured_est_tokens
                                                        ));
                                                    }
                                                }
                                                this.prompt_opt_notice = Some(parts.join(" · "));
                                            } else {
                                                this.prompt_opt_notice = Some("Prompt ya limpio y estructurado".into());
                                            }
                                            cx.notify();
                                        });
                                        pop.dismiss(window, cx);
                                    }))
                                    .child(
                                        v_flex()
                                            .gap(px(2.))
                                            .child(
                                                h_flex()
                                                    .justify_between()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        h_flex()
                                                            .gap_2()
                                                            .items_center()
                                                            .child(Icon::new(LucideIconName::Zap).size(px(13.)).text_color(muted))
                                                            .child(div().text_xs().font_weight(gpui::FontWeight::MEDIUM).text_color(gpui::Hsla { alpha: 0.92, ..fg }).child("Limpiar y estructurar ($0)")),
                                                    )
                                                    .child(menu_pill_badge("Instantáneo", false, false, dark_now, fg, muted)),
                                            )
                                            .child(
                                                div()
                                                    .pl(px(21.))
                                                    .text_size(px(10.5))
                                                    .text_color(gpui::Hsla { alpha: 0.78, ..muted })
                                                    .whitespace_normal()
                                                    .child("Quita relleno, divide tareas sin duplicar y resuelve rutas reales del proyecto."),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .id("opt-prompt-ai-es")
                                    .px_2p5()
                                    .py(px(7.))
                                    .rounded(px(9.))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(row_hover))
                                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                        v_ai_es.update(cx, |this, cx| {
                                            this.trigger_prompt_optimize_ai(
                                                router::PromptOptimizeLanguage::KeepOriginal,
                                                window,
                                                cx,
                                            );
                                        });
                                        pop.dismiss(window, cx);
                                    }))
                                    .child(
                                        v_flex()
                                            .gap(px(2.))
                                            .child(
                                                h_flex()
                                                    .justify_between()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        h_flex()
                                                            .gap_2()
                                                            .items_center()
                                                            .child(Icon::new(LucideIconName::Sparkles).size(px(13.)).text_color(muted))
                                                            .child(div().text_xs().font_weight(gpui::FontWeight::MEDIUM).text_color(gpui::Hsla { alpha: 0.92, ..fg }).child("Optimizar con IA (Español)")),
                                                    )
                                                    .child(menu_pill_badge("IA gratis", false, false, dark_now, fg, muted)),
                                            )
                                            .child(
                                                div()
                                                    .pl(px(21.))
                                                    .text_size(px(10.5))
                                                    .text_color(gpui::Hsla { alpha: 0.78, ..muted })
                                                    .whitespace_normal()
                                                    .child("Compacta y estructura mejor preservando código, rutas y errores verbatim."),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .id("opt-prompt-ai-en")
                                    .px_2p5()
                                    .py(px(7.))
                                    .rounded(px(9.))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(row_hover))
                                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                        v_ai_en.update(cx, |this, cx| {
                                            this.trigger_prompt_optimize_ai(
                                                router::PromptOptimizeLanguage::English,
                                                window,
                                                cx,
                                            );
                                        });
                                        pop.dismiss(window, cx);
                                    }))
                                    .child(
                                        v_flex()
                                            .gap(px(2.))
                                            .child(
                                                h_flex()
                                                    .justify_between()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        h_flex()
                                                            .gap_2()
                                                            .items_center()
                                                            .child(Icon::new(LucideIconName::Bot).size(px(13.)).text_color(muted))
                                                            .child(div().text_xs().font_weight(gpui::FontWeight::MEDIUM).text_color(gpui::Hsla { alpha: 0.92, ..fg }).child("Optimizar con IA → Inglés")),
                                                    )
                                                    .child(menu_pill_badge("-25% tok", true, false, dark_now, fg, muted)),
                                            )
                                            .child(
                                                div()
                                                    .pl(px(21.))
                                                    .text_size(px(10.5))
                                                    .text_color(gpui::Hsla { alpha: 0.78, ..muted })
                                                    .whitespace_normal()
                                                    .child("Traduce instrucciones a inglés técnico (menos tokens BPE) sin tocar código ni textos de UI."),
                                            ),
                                    ),
                            )
                    })
    }

}
