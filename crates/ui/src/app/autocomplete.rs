//! Popup flotante de autocompletado de archivos, contexto (`@diff`/`@errors`/`@last`) y comandos `/slash`
//! con navegación completa por teclado (`↑`/`↓`, `Tab`/`Enter`, `Esc`).

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_autocomplete_popup(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let ac = self.autocomplete.as_ref()?;
        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let row_hover = pal.row_hover;
        let row_selected = pal.row_active;
        let kbd_pill_bg = pal.pill_active_bg;
        let kbd_hint = "↑↓ · Tab/Enter · Esc";

        match ac {
            AutocompleteKind::AtFiles { selected_ix, items, .. } => {
                let list = items.clone();
                let sel = *selected_ix;
                Some(
                    v_flex()
                        .w_full()
                        .occlude()
                        .p(ui_px(6.))
                        .gap(ui_px(2.))
                        .rounded(crate::theme::radius::surface())
                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .border_1()
                        .border_color(pal.border)
                        .bg(pal.menu_bg)
                        .shadow(floating_card_shadow(is_dark, false))
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .pr_2()
                                .child(menu_section_header(
                                    if list.is_empty() {
                                        format!(
                                            "{} {}",
                                            crate::i18n::tr(lang, "NO MATCHES IN", "SIN COINCIDENCIAS EN"),
                                            self.working_dir.display()
                                        )
                                    } else {
                                        crate::i18n::tr(
                                            lang,
                                            "ATTACH FILE, ENTITY OR CONTEXT",
                                            "ADJUNTAR ARCHIVO, ENTIDAD O CONTEXTO",
                                        )
                                        .to_string()
                                    },
                                    muted,
                                ))
                                .when(!list.is_empty(), |h| {
                                    h.child(
                                        div()
                                            .text_size(ui_px(9.5))
                                            .font_family(crate::theme::MONO_FONT)
                                            .text_color(gpui::Hsla { alpha: 0.55, ..muted })
                                            .child(kbd_hint),
                                    )
                                }),
                        )
                        .children(list.into_iter().enumerate().map(|(ix, entry)| {
                            use orchestrator_runtime::predictive::EntityKind;
                            let token_for_click = entry.insert_token.clone();
                            let display = entry.display.clone();
                            let detail_text = if entry.detail.is_empty() {
                                None
                            } else {
                                Some(entry.detail.chars().take(56).collect::<String>())
                            };
                            let badge = entry.badge.clone();
                            let is_sel = ix == sel;
                            let icon = match entry.kind {
                                AtItemKind::VirtualDiff => LucideIconName::GitCompare,
                                AtItemKind::VirtualErrors => LucideIconName::Bug,
                                AtItemKind::VirtualLast => LucideIconName::Sparkles,
                                AtItemKind::Dir => LucideIconName::Folder,
                                AtItemKind::File => LucideIconName::FileText,
                                AtItemKind::Entity(ek) => match ek {
                                    EntityKind::Repo => LucideIconName::FolderOpen,
                                    EntityKind::Project => LucideIconName::Folder,
                                    EntityKind::Skill => LucideIconName::Sparkles,
                                    EntityKind::Branch => LucideIconName::GitCompare,
                                    EntityKind::Bridge => LucideIconName::Plug,
                                    EntityKind::Model => LucideIconName::Bot,
                                    EntityKind::Preset => LucideIconName::SlidersHorizontal,
                                    EntityKind::Thread => LucideIconName::MessageSquare,
                                    EntityKind::Peer => LucideIconName::Monitor,
                                    EntityKind::Symbol => LucideIconName::Hash,
                                    EntityKind::Directory => LucideIconName::Folder,
                                    EntityKind::Command => LucideIconName::Terminal,
                                },
                            };
                            div()
                                .id(("ac-at", ix))
                                .w_full()
                                .px_2p5()
                                .py(ui_px(6.))
                                .rounded(crate::theme::radius::control())
                                .cursor_pointer()
                                .when(is_sel, |d| d.bg(row_selected))
                                .when(!is_sel, |d| d.hover(move |s| s.bg(row_hover)))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.apply_autocomplete_token(
                                        token_for_click.clone(),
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
                                                        .size(ui_px(13.))
                                                        .text_color(if is_sel { fg } else { muted }),
                                                )
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .max_w(ui_px(260.))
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
                                                        .child(display),
                                                )
                                                .when_some(detail_text, |row, det| {
                                                    row.child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .truncate()
                                                            .text_size(ui_px(10.5))
                                                            .text_color(muted)
                                                            .child(det),
                                                    )
                                                }),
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
                                                            .py(ui_px(1.))
                                                            .rounded(crate::theme::radius::compact())
                                                            .bg(kbd_pill_bg)
                                                            .font_family(crate::theme::MONO_FONT)
                                                            .text_size(ui_px(9.5))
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
                        .p(ui_px(6.))
                        .gap(ui_px(2.))
                        .rounded(crate::theme::radius::surface())
                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .border_1()
                        .border_color(pal.border)
                        .bg(pal.menu_bg)
                        .shadow(floating_card_shadow(is_dark, false))
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .pr_2()
                                .child(menu_section_header(
                                    if list.is_empty() {
                                        crate::i18n::tr(
                                            lang,
                                            "NO MATCHING COMMANDS OR SKILLS",
                                            "SIN COMANDOS NI SKILLS CON ESE NOMBRE",
                                        )
                                    } else {
                                        crate::i18n::tr(lang, "COMMANDS & SKILLS", "COMANDOS Y SKILLS")
                                    },
                                    muted,
                                ))
                                .when(!list.is_empty(), |h| {
                                    h.child(
                                        div()
                                            .text_size(ui_px(9.5))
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
                                .py(ui_px(6.))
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
                                                        .size(ui_px(13.))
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
                                                        .text_size(ui_px(10.5))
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
                                                            .py(ui_px(1.))
                                                            .rounded(crate::theme::radius::compact())
                                                            .bg(kbd_pill_bg)
                                                            .font_family(crate::theme::MONO_FONT)
                                                            .text_size(ui_px(9.5))
                                                            .text_color(fg)
                                                            .child("Tab"),
                                                    )
                                                })
                                                .child(menu_pill_badge(
                                                    if s.category == "Comando" {
                                                        "Comando"
                                                    } else if s.source == "Cockpit" {
                                                        s.category
                                                    } else {
                                                        s.source
                                                    },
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
        }
    }
}
