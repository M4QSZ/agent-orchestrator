//! Popup flotante de autocompletado de archivos, contexto (`@diff`/`@errors`/`@last`) y comandos `/slash`
//! con navegación completa por teclado (`↑`/`↓`, `Tab`/`Enter`, `Esc`).

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_autocomplete_popup(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let ac = self.autocomplete.as_ref()?;
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let row_hover = pal.row_hover;
        let row_selected = if is_dark { rgba(0xffffff16) } else { rgba(0x0000000f) };
        let kbd_hint = "↑↓ · Tab/Enter · Esc";

        match ac {
            AutocompleteKind::AtFiles { selected_ix, items, .. } => {
                let list = items.clone();
                let sel = *selected_ix;
                Some(
                    v_flex()
                        .w_full()
                        .occlude()
                        .p(px(5.))
                        .gap(px(2.))
                        .rounded(crate::theme::radius::surface())
                        .rounded_smoothing_ios()
                        .border_1()
                        .border_color(pal.border)
                        .bg(pal.card_bg)
                        .shadow(floating_card_shadow(is_dark, false))
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .pr_2()
                                .child(menu_section_header(
                                    if list.is_empty() {
                                        format!("SIN COINCIDENCIAS EN {}", self.working_dir.display())
                                    } else {
                                        "ADJUNTAR ARCHIVO O CONTEXTO".to_string()
                                    },
                                    muted,
                                ))
                                .when(!list.is_empty(), |h| {
                                    h.child(
                                        div()
                                            .text_size(px(9.5))
                                            .font_family(crate::theme::MONO_FONT)
                                            .text_color(gpui::Hsla { alpha: 0.55, ..muted })
                                            .child(kbd_hint),
                                    )
                                }),
                        )
                        .children(list.into_iter().enumerate().map(|(ix, entry)| {
                            let rel = entry.rel_path.clone();
                            let rel_for_click = rel.clone();
                            let is_sel = ix == sel;
                            let (icon, badge) = match rel.as_str() {
                                "diff" => (LucideIconName::GitCompare, "git diff"),
                                "errors" => (LucideIconName::Bug, "errores"),
                                "last" => (LucideIconName::Sparkles, "último turno"),
                                _ if entry.is_dir => (LucideIconName::Folder, "carpeta"),
                                _ => (LucideIconName::FileText, "archivo"),
                            };
                            div()
                                .id(("ac-at", ix))
                                .w_full()
                                .px_2p5()
                                .py(px(6.))
                                .rounded(crate::theme::radius::control())
                                .cursor_pointer()
                                .when(is_sel, |d| d.bg(row_selected))
                                .when(!is_sel, |d| d.hover(move |s| s.bg(row_hover)))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.apply_autocomplete_token(
                                        format!("@{rel_for_click}"),
                                        window,
                                        cx,
                                    );
                                }))
                                .child(
                                    h_flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .child(
                                            h_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    Icon::new(icon)
                                                        .size(px(13.))
                                                        .text_color(if is_sel { fg } else { muted }),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_xs()
                                                        .font_weight(if is_sel {
                                                            gpui::FontWeight::MEDIUM
                                                        } else {
                                                            gpui::FontWeight::NORMAL
                                                        })
                                                        .text_color(if is_sel {
                                                            fg
                                                        } else {
                                                            gpui::Hsla { alpha: 0.88, ..fg }
                                                        })
                                                        .child(format!("@{rel}")),
                                                ),
                                        )
                                        .child(
                                            h_flex()
                                                .flex_shrink_0()
                                                .items_center()
                                                .gap_1p5()
                                                .when(is_sel, |r| {
                                                    r.child(
                                                        div()
                                                            .px_1p5()
                                                            .py(px(1.))
                                                            .rounded(crate::theme::radius::compact())
                                                            .bg(if is_dark { rgba(0xffffff16) } else { rgba(0x00000010) })
                                                            .font_family(crate::theme::MONO_FONT)
                                                            .text_size(px(9.5))
                                                            .text_color(fg)
                                                            .child("Tab"),
                                                    )
                                                })
                                                .child(menu_pill_badge(
                                                    badge,
                                                    is_sel,
                                                    false,
                                                    is_dark,
                                                    fg,
                                                    muted,
                                                )),
                                        ),
                                )
                        }))
                        .into_any_element(),
                )
            }
            AutocompleteKind::SlashSkills { selected_ix, items, .. } => {
                let list = items.clone();
                let sel = *selected_ix;
                Some(
                    v_flex()
                        .w_full()
                        .occlude()
                        .p(px(5.))
                        .gap(px(2.))
                        .rounded(crate::theme::radius::surface())
                        .rounded_smoothing_ios()
                        .border_1()
                        .border_color(pal.border)
                        .bg(pal.card_bg)
                        .shadow(floating_card_shadow(is_dark, false))
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .pr_2()
                                .child(menu_section_header(
                                    if list.is_empty() {
                                        "SIN COMANDOS NI SKILLS CON ESE NOMBRE"
                                    } else {
                                        "COMANDOS Y SKILLS"
                                    },
                                    muted,
                                ))
                                .when(!list.is_empty(), |h| {
                                    h.child(
                                        div()
                                            .text_size(px(9.5))
                                            .font_family(crate::theme::MONO_FONT)
                                            .text_color(gpui::Hsla { alpha: 0.55, ..muted })
                                            .child(kbd_hint),
                                    )
                                }),
                        )
                        .children(list.into_iter().enumerate().map(|(ix, s)| {
                            let name = s.name.clone();
                            let is_sel = ix == sel;
                            div()
                                .id(("ac-skill", ix))
                                .w_full()
                                .px_2p5()
                                .py(px(6.))
                                .rounded(crate::theme::radius::control())
                                .cursor_pointer()
                                .when(is_sel, |d| d.bg(row_selected))
                                .when(!is_sel, |d| d.hover(move |st| st.bg(row_hover)))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.apply_autocomplete_token(format!("/{name}"), window, cx);
                                }))
                                .child(
                                    h_flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .child(
                                            h_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    Icon::new(LucideIconName::Sparkles)
                                                        .size(px(13.))
                                                        .text_color(if is_sel { fg } else { muted }),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(if is_sel {
                                                            fg
                                                        } else {
                                                            gpui::Hsla { alpha: 0.9, ..fg }
                                                        })
                                                        .child(format!("/{}", s.name)),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_size(px(10.5))
                                                        .text_color(muted)
                                                        .child(
                                                            s.description
                                                                .chars()
                                                                .take(64)
                                                                .collect::<String>(),
                                                        ),
                                                ),
                                        )
                                        .child(
                                            h_flex()
                                                .flex_shrink_0()
                                                .items_center()
                                                .gap_1p5()
                                                .when(is_sel, |r| {
                                                    r.child(
                                                        div()
                                                            .px_1p5()
                                                            .py(px(1.))
                                                            .rounded(crate::theme::radius::compact())
                                                            .bg(if is_dark { rgba(0xffffff16) } else { rgba(0x00000010) })
                                                            .font_family(crate::theme::MONO_FONT)
                                                            .text_size(px(9.5))
                                                            .text_color(fg)
                                                            .child("Tab"),
                                                    )
                                                })
                                                .child(menu_pill_badge(s.source, is_sel, false, is_dark, fg, muted)),
                                        ),
                                )
                        }))
                        .into_any_element(),
                )
            }
        }
    }
}
