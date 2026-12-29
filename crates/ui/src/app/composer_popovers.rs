//! Popovers de permisos de ejecución y optimización estructurada de prompts.
// cockpit-size: Composer popovers group chat context actions, permissions selector, and prompt optimizer menus sharing theme helpers.

use crate::readability::ui_px;
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ChatContextAction {
    Attach,
    Mention,
    Skills,
    Rules,
    DiveIn,
    Colab,
}

pub(super) const CHAT_CONTEXT_ACTIONS: [ChatContextAction; 6] = [
    ChatContextAction::Attach,
    ChatContextAction::Mention,
    ChatContextAction::Skills,
    ChatContextAction::Rules,
    ChatContextAction::DiveIn,
    ChatContextAction::Colab,
];

pub(super) const SUBAGENT_CONTEXT_ACTIONS: [ChatContextAction; 4] = [
    ChatContextAction::Attach,
    ChatContextAction::Mention,
    ChatContextAction::Skills,
    ChatContextAction::Rules,
];

fn chat_context_action_spec(
    action: ChatContextAction,
    lang: crate::i18n::UiLanguage,
) -> (Option<LucideIconName>, &'static str) {
    match action {
        ChatContextAction::Attach => (
            Some(LucideIconName::Paperclip),
            crate::i18n::tr(lang, "Attach files or images", "Adjuntar archivos o imágenes"),
        ),
        ChatContextAction::Mention => (None, crate::i18n::tr(lang, "Mention", "Mencionar")),
        ChatContextAction::Skills => (Some(LucideIconName::Sparkles), "Skills"),
        ChatContextAction::Rules => (
            Some(LucideIconName::Pin),
            crate::i18n::tr(lang, "Chat rules", "Reglas del chat"),
        ),
        ChatContextAction::DiveIn => (
            Some(LucideIconName::Monitor),
            crate::i18n::tr(lang, "Dive In Mode", "Modo Dive In"),
        ),
        ChatContextAction::Colab => (
            None,
            crate::i18n::tr(lang, "Google Colab GPU", "Google Colab GPU"),
        ),
    }
}

impl AgentCockpitApp {
    pub(super) fn render_chat_actions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::i18n::t;
        let lang = self.ui_language;
        let view = cx.entity().clone();
        let dive_in_on = self.live_voice.is_active() && self.live_voice.dive_in_active;
        let tip = t("AI tools", "Herramientas de IA");
        style_menu_popover(
            Popover::new("chat-actions").anchor(Anchor::BottomLeft),
            cx.theme().is_dark(),
        )
        .trigger(
            Button::new("chat-actions-trigger")
                .xsmall()
                .ghost()
                .rounded_full()
                .size(ui_px(28.))
                .px_0()
                .accessibility_label(tip)
                .tooltip(tip)
                .child(Icon::new(LucideIconName::Plus).size(ui_px(17.))),
        )
        .content(move |_, window, pop_cx| {
            let hover = crate::theme::current_palette().row_hover;
            let muted = pop_cx.theme().muted_foreground;
            let primary = pop_cx.theme().primary;
            v_flex()
                .w(clamped_popover_w(240., window))
                .gap(ui_px(2.))
                .children(CHAT_CONTEXT_ACTIONS.into_iter().enumerate().map(|(ix, action)| {
                    let (icon, label) = chat_context_action_spec(action, lang);
                    let owner = view.clone();
                    let is_dive_active = action == ChatContextAction::DiveIn && dive_in_on;
                    let glyph = match (action, icon) {
                        (ChatContextAction::Colab, _) => {
                            colab_ui::colab_brand_icon(15., pop_cx.theme().is_dark())
                                .into_any_element()
                        }
                        (_, Some(icon)) => Icon::new(icon)
                            .size(ui_px(15.))
                            .text_color(if is_dive_active { primary } else { muted })
                            .into_any_element(),
                        (_, None) => div().text_color(muted).child("@").into_any_element(),
                    };
                    cockpit_button::keyboard_button(h_flex().id(("chat-action", ix)), label)
                        .w_full().px_2().h(ui_px(32.)).gap_2().items_center()
                        .rounded(crate::theme::radius::control())
                        .cursor_pointer().hover(move |s| s.bg(hover))
                        .child(h_flex().w(ui_px(18.)).justify_center().child(glyph))
                        .child(div().flex_1().text_xs().child(label))
                        .when(is_dive_active, |row| {
                            row.child(
                                div()
                                    .px_1p5()
                                    .py(ui_px(1.))
                                    .rounded_full()
                                    .bg(primary.opacity(0.18))
                                    .text_size(ui_px(9.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(primary)
                                    .child("ON"),
                            )
                        })
                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                            pop.dismiss(window, cx);
                            owner.update(cx, |this, cx| {
                                match action {
                                    ChatContextAction::Attach => this.attach_files_dialog(cx),
                                    ChatContextAction::Mention => this.trigger_mention(window, cx),
                                    ChatContextAction::Rules => this.open_chat_rules_modal(true, window, cx),
                                    ChatContextAction::Skills => this.open_skill_picker(window, cx),
                                    ChatContextAction::DiveIn => {
                                        let _ = this.toggle_dive_in_for_thread(None, cx);
                                    }
                                    ChatContextAction::Colab => {
                                        this.modal_standalone = true;
                                        this.active_modal = Some(ActiveModal::Colab);
                                        this.refresh_colab_status_async(cx);
                                    }
                                }
                                cx.notify();
                            });
                        }))
                }))
        })
    }

    pub(in crate::app) fn render_subagent_chat_actions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::i18n::t;
        let lang = self.ui_language;
        let view = cx.entity().clone();
        let tip = t("Add context", "Agregar contexto");
        style_menu_popover(
            Popover::new("subagent-chat-actions").anchor(Anchor::BottomLeft),
            cx.theme().is_dark(),
        )
        .trigger(
            Button::new("subagent-chat-actions-trigger")
                .xsmall()
                .ghost()
                .rounded_full()
                .size(ui_px(26.))
                .px_0()
                .accessibility_label(tip)
                .tooltip(tip)
                .child(Icon::new(LucideIconName::Plus).size(ui_px(15.))),
        )
        .content(move |_, window, pop_cx| {
            let hover = crate::theme::current_palette().row_hover;
            let muted = pop_cx.theme().muted_foreground;
            v_flex()
                .w(clamped_popover_w(220., window))
                .gap(ui_px(2.))
                .children(SUBAGENT_CONTEXT_ACTIONS.into_iter().enumerate().map(|(ix, action)| {
                    let (icon, label) = chat_context_action_spec(action, lang);
                    let owner = view.clone();
                    let glyph = match icon {
                        Some(icon) => Icon::new(icon)
                            .size(ui_px(15.))
                            .text_color(muted)
                            .into_any_element(),
                        None => div().text_color(muted).child("@").into_any_element(),
                    };
                    cockpit_button::keyboard_button(h_flex().id(("subagent-chat-action", ix)), label)
                        .w_full()
                        .px_2()
                        .h(ui_px(30.))
                        .gap_2()
                        .items_center()
                        .rounded(crate::theme::radius::control())
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover))
                        .child(h_flex().w(ui_px(18.)).justify_center().child(glyph))
                        .child(div().text_xs().child(label))
                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                            pop.dismiss(window, cx);
                            owner.update(cx, |this, cx| {
                                match action {
                                    ChatContextAction::Attach => this.attach_files_dialog(cx),
                                    ChatContextAction::Mention => {
                                        let cur = this.subagent_steer_input.read(cx).value().to_string();
                                        let sep = if cur.is_empty() || cur.ends_with(char::is_whitespace) {
                                            ""
                                        } else {
                                            " "
                                        };
                                        let next = format!("{cur}{sep}@");
                                        this.subagent_steer_input.update(cx, |inp, cx| {
                                            inp.set_value(next, window, cx);
                                            inp.focus(window, cx);
                                        });
                                    }
                                    ChatContextAction::Rules => this.open_chat_rules_modal(true, window, cx),
                                    ChatContextAction::Skills => this.open_skill_picker(window, cx),
                                    ChatContextAction::DiveIn | ChatContextAction::Colab => {}
                                }
                                cx.notify();
                            });
                        }))
                }))
        })
    }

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

    pub(in crate::app) fn toggle_pin_skill_in_active_thread(
        &mut self,
        raw_name: &str,
        pin: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let clean = raw_name.trim().trim_start_matches('/').to_string();
        if clean.is_empty() {
            return false;
        }
        let Some(tid) = self.active_thread else {
            return false;
        };
        let Some(th) = self.threads.iter_mut().find(|t| t.id == tid) else {
            return false;
        };
        if pin {
            if !th.pinned_skills.iter().any(|s| s.eq_ignore_ascii_case(&clean)) {
                th.pinned_skills.push(clean.clone());
            }
            th.muted_skills.retain(|s| !s.eq_ignore_ascii_case(&clean));
        } else {
            th.pinned_skills.retain(|s| !s.eq_ignore_ascii_case(&clean));
        }
        self.save_workspace_snapshot();
        cx.notify();
        true
    }

    pub(in crate::app) fn set_skill_muted_in_active_thread(
        &mut self,
        raw_name: &str,
        mute: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let clean = raw_name.trim().trim_start_matches('/').to_string();
        if clean.is_empty() {
            return false;
        }
        let Some(tid) = self.active_thread else {
            return false;
        };
        let Some(th) = self.threads.iter_mut().find(|t| t.id == tid) else {
            return false;
        };
        if mute {
            if !th.muted_skills.iter().any(|s| s.eq_ignore_ascii_case(&clean)) {
                th.muted_skills.push(clean.clone());
            }
            th.pinned_skills.retain(|s| !s.eq_ignore_ascii_case(&clean));
            th.last_active_skills.retain(|s| !s.eq_ignore_ascii_case(&clean));
        } else {
            th.muted_skills.retain(|s| !s.eq_ignore_ascii_case(&clean));
        }
        self.save_workspace_snapshot();
        cx.notify();
        true
    }

    fn open_skill_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.modal_standalone = true;
        self.active_modal = Some(ActiveModal::Skills);
        self.skill_filter_category = None;
        self.show_new_skill_form = false;
        self.skill_search_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

}

#[cfg(test)]
mod tests {
    use super::{
        CHAT_CONTEXT_ACTIONS, ChatContextAction, SUBAGENT_CONTEXT_ACTIONS, chat_context_action_spec,
    };

    #[test]
    fn subagent_actions_popover_excludes_colab() {
        assert_eq!(
            SUBAGENT_CONTEXT_ACTIONS,
            [
                ChatContextAction::Attach,
                ChatContextAction::Mention,
                ChatContextAction::Skills,
                ChatContextAction::Rules,
            ]
        );
        assert!(!SUBAGENT_CONTEXT_ACTIONS.contains(&ChatContextAction::Colab));
    }

    #[test]
    fn chat_actions_popover_has_strictly_six_context_actions_including_dive_in_and_colab_without_compare() {
        assert_eq!(
            CHAT_CONTEXT_ACTIONS,
            [
                ChatContextAction::Attach,
                ChatContextAction::Mention,
                ChatContextAction::Skills,
                ChatContextAction::Rules,
                ChatContextAction::DiveIn,
                ChatContextAction::Colab,
            ]
        );
        for lang in [crate::i18n::UiLanguage::En, crate::i18n::UiLanguage::Es] {
            for action in CHAT_CONTEXT_ACTIONS {
                let (_, label) = chat_context_action_spec(action, lang);
                let lower = label.to_lowercase();
                assert!(!lower.contains("compare"), "unexpected Compare action in `+` popover: {label}");
                assert!(!lower.contains("comparativa"), "unexpected Comparativa action in `+` popover: {label}");
            }
        }
    }
}
