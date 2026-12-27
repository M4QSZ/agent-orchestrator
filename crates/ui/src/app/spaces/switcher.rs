use super::*;

impl AgentCockpitApp {
    /// Brand-integrated space & mode dropdown (`[logo] Cockpit Chat ⌄`, ChatGPT / Codex style).
    /// Opens a clear menu to switch between Chat, Trabajo, Código, or any custom space,
    /// plus a button to add/manage spaces.
    pub(in crate::app) fn render_brand_space_switcher(
        &self,
        slot: usize,
        large_brand: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        use crate::theme::controls::{HEADER_CTRL_SIZE, ICON_GAP, NAV_ICON};

        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let current = self.spaces.current().clone();
        let current_label = space_display_name(&current, lang);
        let view = cx.entity().clone();
        let logo_size = if large_brand { 21. } else { NAV_ICON };
        let brand_font = if large_brand { 17. } else { 13.5 };
        let space_font = if large_brand { 14.5 } else { 12.5 };
        let trigger_h = if large_brand { 32. } else { HEADER_CTRL_SIZE };
        let trigger_tip = format!(
            "Cockpit · {current_label}\n{}",
            crate::i18n::tr(
                lang,
                "Switch between Chat, Work, Creative, Code, or add a space",
                "Cambiar entre Chat, Trabajo, Creativo, Código o agregar un espacio",
            ),
        );

        let trigger = Button::new(("brand-space-switcher", slot))
            .ghost()
            .rounded_full()
            .h(ui_px(trigger_h))
            .px_1p5()
            .accessibility_label(format!("Cockpit {current_label}"))
            .tooltip(trigger_tip)
            .child(
                h_flex()
                    .min_w_0()
                    .items_center()
                    .gap(ui_px(if large_brand { 8. } else { ICON_GAP }))
                    .child(
                        div()
                            .flex_shrink_0()
                            .size(ui_px(logo_size))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Icon::empty()
                                    .data(COCKPIT_LOGO_SVG)
                                    .size(ui_px(logo_size))
                                    .flex_shrink_0()
                                    .text_color(fg),
                            ),
                    )
                    .child(
                        h_flex()
                            .min_w_0()
                            .items_center()
                            .gap(ui_px(4.5))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(ui_px(brand_font))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(fg)
                                    .child("Cockpit"),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(ui_px(space_font))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(muted)
                                    .child(current_label),
                            ),
                    )
                    .child(
                        Icon::new(LucideIconName::ChevronDown)
                            .size(ui_px(if large_brand { 14. } else { 12.5 }))
                            .flex_shrink_0()
                            .text_color(muted),
                    ),
            );

        style_menu_popover(
            Popover::new(("brand-space-popover", slot)).anchor(Anchor::TopLeft),
            is_dark,
        )
        .trigger_style(gpui::StyleRefinement::default().min_w_0())
        .trigger(trigger)
        .content(move |_, window, pop_cx| {
            let (items, active_id, lang) = {
                let app = view.read(pop_cx);
                (app.spaces.items.clone(), app.spaces.active, app.ui_language)
            };
            let pal = crate::theme::current_palette();
            let fg = pop_cx.theme().foreground;
            let muted = pop_cx.theme().muted_foreground;
            let primary = pop_cx.theme().primary;
            let hover = pal.row_hover;
            let pop_w = clamped_popover_w(268.0, window);
            let pop_max_h = (crate::readability::logical(window.viewport_size().height.as_f32()) * 0.55)
                .clamp(120., 360.);
            let mode_sub = |m: SpaceMode| -> &'static str {
                match m {
                    SpaceMode::SimpleChat => crate::i18n::tr(
                        lang,
                        "Clean chat without projects",
                        "Chat limpio sin proyectos",
                    ),
                    SpaceMode::Work => crate::i18n::tr(
                        lang,
                        "Projects, docs & daily work",
                        "Proyectos, documentos y tareas",
                    ),
                    SpaceMode::Creative => crate::i18n::tr(
                        lang,
                        "Design, 3D, media & visual studio",
                        "Diseño, 3D, media y estudio creativo",
                    ),
                    SpaceMode::Programming => crate::i18n::tr(
                        lang,
                        "Code, terminal & coordinator",
                        "Código, terminal y coordinador",
                    ),
                }
            };
            let view_add = view.clone();
            v_flex()
                .w(pop_w)
                .gap_1()
                .child(
                    div()
                        .px_2()
                        .pt_0p5()
                        .child(menu_section_header(
                            crate::i18n::tr(lang, "MODE / SPACE", "MODO / ESPACIO"),
                            muted,
                        )),
                )
                .child(
                    v_flex()
                        .id(("space-switcher-list", slot))
                        .max_h(ui_px(pop_max_h))
                        .overflow_y_scroll()
                        .gap(ui_px(2.))
                        .children(items.into_iter().enumerate().map(|(ix, item)| {
                            let id = item.id;
                            let is_active = id == active_id;
                            let label = space_display_name(&item, lang);
                            let sub = mode_sub(item.mode);
                            let shortcut = space_shortcut_label(ix);
                            let icon_col = if is_active { primary } else { muted };
                            let target = view.clone();
                            h_flex()
                                .id(("space-dropdown-item", ix))
                                .w_full()
                                .px_2()
                                .py_1p5()
                                .gap_2()
                                .items_center()
                                .rounded(crate::theme::radius::control())
                                .cursor_pointer()
                                .when(is_active, |r| {
                                    r.bg(pal.row_active)
                                        .border_1()
                                        .border_color(pal.row_active_border)
                                })
                                .when(!is_active, |r| {
                                    r.border_1().border_color(rgba(0x00000000))
                                })
                                .hover(move |s| s.bg(hover))
                                .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                    pop.dismiss(window, cx);
                                    target.update(cx, |this, cx| {
                                        this.change_space(id, false, window, cx);
                                    });
                                }))
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .size(ui_px(26.))
                                        .rounded(ui_px(7.))
                                        .bg(if is_active {
                                            gpui::Background::from(primary.opacity(0.16))
                                        } else {
                                            gpui::Background::from(pal.pill_bg)
                                        })
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(space_mark(
                                            &item.icon,
                                            &item.name,
                                            Some(item.mode),
                                            14.,
                                            icon_col,
                                        )),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .min_w_0()
                                                .truncate()
                                                .text_xs()
                                                .font_weight(if is_active {
                                                    gpui::FontWeight::SEMIBOLD
                                                } else {
                                                    gpui::FontWeight::MEDIUM
                                                })
                                                .text_color(fg)
                                                .child(label),
                                        )
                                        .child(
                                            div()
                                                .min_w_0()
                                                .truncate()
                                                .text_size(ui_px(10.))
                                                .text_color(muted)
                                                .child(sub),
                                        ),
                                )
                                .when_some(shortcut, |r, key| {
                                    r.child(
                                        div()
                                            .flex_shrink_0()
                                            .font_family(crate::theme::SHORTCUT_FONT)
                                            .text_size(ui_px(10.))
                                            .text_color(if is_active {
                                                primary
                                            } else {
                                                muted
                                            })
                                            .child(key),
                                    )
                                })
                                .when(is_active, |r| {
                                    r.child(
                                        Icon::new(LucideIconName::Check)
                                            .size(ui_px(13.))
                                            .flex_shrink_0()
                                            .text_color(primary),
                                    )
                                })
                        })),
                )
                .child(div().w_full().h(ui_px(1.)).my_0p5().bg(pal.hairline))
                .child(
                    h_flex()
                        .id(("space-dropdown-add", slot))
                        .w_full()
                        .h(ui_px(30.))
                        .px_2p5()
                        .gap_2()
                        .items_center()
                        .rounded(crate::theme::radius::control())
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover))
                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                            pop.dismiss(window, cx);
                            view_add.update(cx, |this, cx| {
                                this.open_spaces_modal(window, cx);
                            });
                        }))
                        .child(
                            Icon::new(LucideIconName::Plus)
                                .size(ui_px(13.))
                                .flex_shrink_0()
                                .text_color(muted),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(fg)
                                .child(crate::i18n::tr(
                                    lang,
                                    "Add or manage spaces…",
                                    "Agregar o gestionar espacios…",
                                )),
                        ),
                )
        })
    }
}
