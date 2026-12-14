//! Popovers de permisos de ejecución y optimización estructurada de prompts.

use crate::readability::ui_px;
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
                    .when(icon_only, |b| b.size(ui_px(26.)).px_0())
                    .accessibility_label(tip)
                    .tooltip(tip)
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(Icon::new(access_icon).xsmall().text_color(access_color))
                            .when(!icon_only, |row| {
                                row.child(
                                    div()
                                        .text_size(ui_px(11.))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .child(access_name),
                                )
                                .child(Icon::new(LucideIconName::ChevronDown).xsmall())
                            }),
                    ),
            )
            .content(move |_, window, pop_cx| {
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
                    .id("permissions-popover-scroll")
                    .w(clamped_popover_w(POPOVER_MENU_W, window))
                    .max_h(clamped_popover_max_h(POPOVER_MENU_MAX_H, window))
                    .overflow_y_scroll()
                    .gap(ui_px(2.))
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
                            .py(ui_px(7.))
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
                                        .w(ui_px(3.))
                                        .h(ui_px(22.))
                                        .rounded_full()
                                        .bg(primary),
                                )
                            })
                            .child(
                                Icon::new(ic).size(ui_px(13.5)).text_color(if is_sel {
                                    primary
                                } else {
                                    muted
                                }),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(ui_px(1.5))
                                    .child(
                                        div()
                                            .text_xs()
                                            .line_height(ui_px(16.))
                                            .font_weight(if is_sel { gpui::FontWeight::SEMIBOLD } else { gpui::FontWeight::MEDIUM })
                                            .text_color(if is_sel { fg } else { gpui::Hsla { alpha: 0.9, ..fg } })
                                            .child(title),
                                    )
                                    .child(
                                        div()
                                            .text_size(ui_px(10.5))
                                            .line_height(ui_px(14.5))
                                            .text_color(if theme_pal.high_contrast { muted } else { gpui::Hsla { alpha: 0.78, ..muted } })
                                            .whitespace_normal()
                                            .child(desc),
                                    ),
                            )
                            .when(is_sel, |row| {
                                row.child(
                                    Icon::new(LucideIconName::Check)
                                        .size(ui_px(13.))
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
                                        .py(ui_px(5.5))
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
                                                .text_size(ui_px(10.5))
                                                .text_color(muted)
                                                .truncate()
                                                .child(summary),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(10.5))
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
                            el.opacity(k).mt(ui_px(9.0 * (1.0 - k)))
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
                .when(icon_only, |b| b.size(ui_px(26.)).px_0())
                .accessibility_label(tip)
                .tooltip(tip)
                .child(
                    h_flex()
                        .items_center()
                        .gap_1()
                        .child(Icon::new(LucideIconName::Sparkles).xsmall().text_color(muted_trigger))
                        .when(!icon_only, |row| {
                            row.child(
                                div()
                                    .text_size(ui_px(11.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .child(crate::i18n::t("Skills", "Habilidades")),
                            )
                        })
                        .when(!icon_only && skill_count > 0, |row| {
                            row.child(
                                div()
                                    .text_size(ui_px(10.))
                                    .text_color(muted_trigger)
                                    .child(skill_count.to_string()),
                            )
                        })
                        .when(!icon_only, |row| {
                            row.child(Icon::new(LucideIconName::ChevronDown).xsmall())
                        }),
                ),
        )
        .content(move |_, window, pop_cx| {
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
                .w(clamped_popover_w(POPOVER_MENU_W, window))
                .max_h(clamped_popover_max_h(POPOVER_MENU_MAX_H, window))
                .gap(ui_px(4.))
                .child(menu_section_header(
                    crate::i18n::tr(lang, "YOUR SKILLS", "TUS SKILLS"),
                    muted,
                ))
                .when(!has_skills, |col| {
                    col.child(
                        div()
                            .px_2()
                            .py_2()
                            .text_size(ui_px(11.))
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
                            .max_h(clamped_popover_max_h(260., window))
                            .overflow_y_scroll()
                            .gap(ui_px(2.))
                            .children(user_skills.iter().enumerate().map(|(ix, (name, desc, source))| {
                                let name_click = name.clone();
                                let v = view.clone();
                                h_flex()
                                    .id(("pick-user-skill", ix))
                                    .w_full()
                                    .px_2()
                                    .py(ui_px(6.))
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
                                            .size(ui_px(12.5))
                                            .text_color(primary),
                                    )
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .gap(ui_px(1.))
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
                                                        .text_size(ui_px(10.5))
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
                                .py(ui_px(6.))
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
                                        .size(ui_px(12.5))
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
                        el.opacity(k).mt(ui_px(9.0 * (1.0 - k)))
                    },
                )
        })
    }
}
