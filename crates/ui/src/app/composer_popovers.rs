//! Popovers de permisos de ejecución y optimización estructurada de prompts.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_permissions_popover(
        &self,
        icon_only: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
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
                            .when(!icon_only, |row| {
                                row.child(
                                    div()
                                        .text_size(px(11.))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .child(access_name),
                                )
                                .child(Icon::new(LucideIconName::ChevronDown).xsmall())
                            }),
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
                let hairline = pal.hairline;
                let (allow_all_forever, saved_prefixes) =
                    orchestrator_runtime::approvals::permanent_approvals_summary();
                let has_saved_approvals = allow_all_forever || saved_prefixes > 0;
                let v_reset = view.clone();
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
                        crate::i18n::tr(lang, "Edits project files directly · asks for PC & risky cmds", "Edita archivos del proyecto · pide permiso para PC y riesgos"),
                    ),
                    (
                        PermissionProfile::FullAutoBypass,
                        LucideIconName::Zap,
                        "Turbo",
                        crate::i18n::tr(lang, "Full control without asking: terminal, apps & PC", "Control total sin pedir permiso: terminal, apps y PC"),
                    ),
                ];

                v_flex()
                    .w(px(POPOVER_MENU_W))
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
                            .rounded(crate::theme::radius::control())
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
                    .when(has_saved_approvals, |col| {
                        let summary = if allow_all_forever {
                            crate::i18n::tr(
                                lang,
                                "Auto-approve all is ON",
                                "Permitir todo siempre: ON",
                            )
                            .to_string()
                        } else if lang == crate::i18n::UiLanguage::En {
                            format!("{saved_prefixes} saved command approval(s)")
                        } else {
                            format!("{saved_prefixes} aprobación(es) guardada(s)")
                        };
                        col.child(
                            div()
                                .w_full()
                                .pt_1p5()
                                .mt_1()
                                .border_t_1()
                                .border_color(hairline)
                                .child(
                                    h_flex()
                                        .id("reset-saved-approvals-btn")
                                        .w_full()
                                        .px_2()
                                        .py(px(5.5))
                                        .rounded(crate::theme::radius::control())
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(row_hover))
                                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                            let _ = orchestrator_runtime::approvals::clear_all_approvals();
                                            v_reset.update(cx, |_this, cx| {
                                                cx.notify();
                                            });
                                            pop.dismiss(window, cx);
                                        }))
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(muted)
                                                .truncate()
                                                .child(summary),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(primary)
                                                .child(crate::i18n::tr(lang, "Reset", "Restablecer")),
                                        ),
                                ),
                        )
                    })
                    .with_spring(
                        "permissions-popover-in",
                        gpui::SpringAnimation::new(snappy_ui_spring()).to(1.0_f32).from(0.0_f32),
                        |el, t| {
                            let k = t.clamp(0.0, 1.0);
                            el.opacity(k).mt(px(9.0 * (1.0 - k)))
                        },
                    )
            })
    }

    /// Botón accesible de skills creadas/importadas por el usuario junto a Permisos (`Edit`).
    pub(in crate::app) fn render_skills_popover(
        &self,
        icon_only: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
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
                        .when(!icon_only, |row| {
                            row.child(
                                div()
                                    .text_size(px(11.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .child("Skills"),
                            )
                        })
                        .when(skill_count > 0, |row| {
                            row.child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(muted_trigger)
                                    .child(skill_count.to_string()),
                            )
                        })
                        .when(!icon_only, |row| {
                            row.child(Icon::new(LucideIconName::ChevronDown).xsmall())
                        }),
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
                .w(px(POPOVER_MENU_W))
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
                                    .rounded(crate::theme::radius::control())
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
                                .rounded(crate::theme::radius::control())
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
                .with_spring(
                    "skills-popover-in",
                    gpui::SpringAnimation::new(snappy_ui_spring()).to(1.0_f32).from(0.0_f32),
                    |el, t| {
                        let k = t.clamp(0.0, 1.0);
                        el.opacity(k).mt(px(9.0 * (1.0 - k)))
                    },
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
                preview.push(format!(
                    "… +{} {}",
                    total_rules - 4,
                    crate::i18n::tr(lang, "more", "más")
                ));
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
                .w(px(POPOVER_MENU_W))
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
                        .rounded(crate::theme::radius::control())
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
                                .tooltip(move |w, cx| {
                                    make_wrapped_tooltip(
                                        crate::i18n::tr(
                                            lang,
                                            "Add pinned rule (Enter)",
                                            "Agregar regla fija (Enter)",
                                        )
                                        .into(),
                                        w,
                                        cx,
                                    )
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
                                    .rounded(crate::theme::radius::control())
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
                                                        .rounded(crate::theme::radius::compact())
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .cursor_pointer()
                                                        .text_color(muted)
                                                        .hover(move |s| s.text_color(fg))
                                                        .tooltip(move |w, cx| {
                                                            make_wrapped_tooltip(
                                                                crate::i18n::tr(
                                                                    lang,
                                                                    "Move to whole project (.cockpit/rules/learned.md)",
                                                                    "Mover a todo el proyecto (.cockpit/rules/learned.md)",
                                                                )
                                                                .into(),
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
                                                    .rounded(crate::theme::radius::compact())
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
                                    .rounded(crate::theme::radius::control())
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
                                            .rounded(crate::theme::radius::compact())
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

}
