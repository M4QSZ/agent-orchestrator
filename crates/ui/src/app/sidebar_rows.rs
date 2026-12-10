//! Banner de estado VPN y renderizado de filas individuales de hilos en la barra lateral.

use super::*;

pub(in crate::app) const ARCHIVE_ICON_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><rect x="1.75" y="2.25" width="12.5" height="3.25" rx="1" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round"/><path d="M2.75 5.5v7.25c0 .55.45 1 1 1h8.5c.55 0 1-.45 1-1V5.5" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"/><path d="M6.25 8.75h3.5" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"/></svg>"#;
pub(in crate::app) const ARCHIVE_RESTORE_ICON_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><rect x="1.75" y="2.25" width="12.5" height="3.25" rx="1" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round"/><path d="M2.75 5.5v7.25c0 .55.45 1 1 1h8.5c.55 0 1-.45 1-1V5.5" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"/><path d="M8 11.75V7.75M6.25 9.5L8 7.75 9.75 9.5" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
pub(in crate::app) const STAR_OUTLINE_ICON_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><path d="M8 1.9l1.82 3.69 4.08.59-2.95 2.88.7 4.06L8 11.2l-3.65 1.92.7-4.06-2.95-2.88 4.08-.59L8 1.9z" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round"/></svg>"#;
pub(in crate::app) const STAR_FILLED_ICON_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><path d="M8 1.9l1.82 3.69 4.08.59-2.95 2.88.7 4.06L8 11.2l-3.65 1.92.7-4.06-2.95-2.88 4.08-.59L8 1.9z" fill="currentColor" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round"/></svg>"#;

impl AgentCockpitApp {
    pub(in crate::app) fn render_vpn_banner(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        // Never nag about `.conf` unless StrictAppOnly is explicitly selected and unprotected.
        let no_conf = self.vpn_info.service_status.available_profiles.is_empty();
        let needs_conf_banner = self.vpn_policy == VpnGuardPolicy::StrictAppOnly
            && no_conf
            && !self.vpn_info.state.is_protected();
        if self.vpn_banner.is_none() && !needs_conf_banner {
            return None;
        }
        let is_dark = cx.theme().is_dark();
        let (blocked, ok, text) = match &self.vpn_banner {
            Some(b) => (b.blocked, b.ok, b.text.clone()),
            None => (
                false,
                false,
                crate::i18n::t(
                    "Strict mode requires the Cockpit tunnel for Claude and Codex. Other engines continue without the internal proxy.",
                    "El modo estricto requiere el túnel de Cockpit para Claude y Codex. Los demás motores siguen sin el proxy interno.",
                )
                .to_string(),
            ),
        };
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let bg = pal.menu_bg;
        let border = if blocked {
            crate::theme::rgba_with_alpha(theme_pal.err_hex, 0.45)
        } else {
            pal.border
        };
        let (icon_name, icon_color): (LucideIconName, gpui::Hsla) = if blocked {
            (LucideIconName::ShieldAlert, gpui::rgb_to_hsla(theme_pal.err))
        } else if ok {
            (LucideIconName::ShieldCheck, gpui::rgb_to_hsla(theme_pal.ok))
        } else {
            (LucideIconName::ShieldAlert, cx.theme().muted_foreground)
        };
        let text_color: gpui::Hsla = if blocked {
            gpui::rgb_to_hsla(theme_pal.err)
        } else {
            gpui::Hsla {
                alpha: 0.88,
                ..cx.theme().foreground
            }
        };

        Some(
            div()
                .id("vpn-top-right-toast")
                .occlude()
                .absolute()
                .top(px(46.))
                .right(px(18.))
                .max_w(px(300.))
                .px_3()
                .py_2()
                .rounded(crate::theme::radius::surface())
                .rounded_smoothing_ios()
                .border_1()
                .border_color(border)
                .bg(bg)
                .shadow(floating_card_shadow(is_dark, false))
                .child(
                    v_flex()
                        .gap_1p5()
                        .child(
                            h_flex()
                                .items_start()
                                .justify_between()
                                .gap_2()
                                .child(
                                    h_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .items_start()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .pt(px(1.5))
                                                .flex_shrink_0()
                                                .child(Icon::new(icon_name).size(px(13.)).text_color(icon_color)),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_size(px(11.))
                                                .line_height(px(15.))
                                                .text_color(text_color)
                                                .whitespace_normal()
                                                .child(text),
                                        ),
                                )
                                .when(self.vpn_banner.is_some(), |row| {
                                    row.child(
                                        Button::new("dismiss-vpn-banner")
                                            .xsmall()
                                            .ghost()
                                            .icon(LucideIconName::Close)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.vpn_banner = None;
                                                this.vpn_banner_task = None;
                                                cx.notify();
                                            })),
                                    )
                                }),
                        )
                        .when(no_conf, |col| {
                            col.child(
                                h_flex()
                                    .items_center()
                                    .justify_end()
                                    .gap_1p5()
                                    .child(
                                        Button::new("banner-get-conf")
                                            .xsmall()
                                            .outline()
                                            .label(crate::i18n::t("Get .conf", "Conseguir .conf"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.handle_vpn_action(
                                                    VpnBadgeAction::OpenProtonDownloads,
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new("banner-import-conf")
                                            .xsmall()
                                            .primary()
                                            .label(crate::i18n::t("Import .conf", "Importar .conf"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.handle_vpn_action(
                                                    VpnBadgeAction::ImportConf,
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    ),
                            )
                        }),
                ),
        )
    }

    // =========================================================================
    // Rendering: Left Sidebar (Grouped by Project Folder + Per-Folder New Chat)
    // =========================================================================
    pub(in crate::app) fn render_sidebar_thread_row(
        &self,
        t: &ChatThread,
        section: usize,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let muted = cx.theme().muted_foreground;
        let pal = crate::theme::current_palette();
        let row_active_bg = pal.row_active;
        let row_hover_bg = pal.row_hover;
        let primary_col = cx.theme().primary;

        let tid = t.id;
        // Distinct GPUI ElementId per sidebar section so threads shown in both
        // "Proyectos" and "Recientes" never collide on click hit-testing.
        let row_id_key = (tid.0.as_u128() as usize).wrapping_shl(2) | (section & 3);
        let selected = self.active_thread == Some(tid);
        let active_kind = t
            .model_selection
            .as_ref()
            .filter(|m| !m.automatic)
            .map_or(t.last_kind, |m| m.kind);
        let is_running = t.is_running();
        let status = t.status();
        let q_len = t.queued_prompts.len();
        let img_count = t.cached_images.len();
        let model_label = t
            .model_selection
            .as_ref()
            .filter(|model| !model.automatic)
            .map_or(t.last_model_label.as_str(), |model| model.label.as_str());
        let attention = t.needs_attention.clone();
        let attention_is_err = attention.as_deref() == Some("Error");
        let activity = if t.interrupting {
            Some(crate::i18n::t("Interrupting…", "Interrumpiendo…").to_string())
        } else if t.is_running() {
            Some(crate::i18n::t("Working", "Trabajando").to_string())
        } else if let Some(ref att) = attention {
            Some(format!("● {att}"))
        } else if q_len > 0 {
            Some(format!(
                "{q_len} {}",
                crate::i18n::t("queued", "en fila")
            ))
        } else if status == Some(AgentStatus::Error) {
            Some("Error".to_string())
        } else if t.worktree.is_some() {
            Some(crate::i18n::t("In review (wt)", "En revisión (wt)").to_string())
        } else {
            None
        };
        let is_pinned = t.pinned;
        let is_archived = t.archived;
        let is_renaming = self.renaming_thread == Some((tid, section));
        let ready_dot_col: gpui::Hsla = if attention_is_err {
            gpui::rgb_to_hsla(if is_dark { rgb(0xf87171) } else { rgb(0xdc2626) })
        } else {
            gpui::Hsla {
                alpha: 0.85,
                ..cx.theme().foreground
            }
        };

        let clean_title = clean_sidebar_thread_title(&t.title, &t.working_dir);
        let is_bot_thread = t.is_assistant_bot;
        let drag_title = clean_title.clone();
        let has_status_dot = !is_running && attention.is_some();

        let lang = self.ui_language;
        let _is_glass = pal.glass && !pal.high_contrast;
        let action_hover_bg = pal.row_active;
        let actions_mask_bg = cx.theme().sidebar_accent;
        let del_hover_col = gpui::rgb_to_hsla(pal.err);
        let nested_in_folder = section == 1;
        let row_h = if nested_in_folder { px(27.) } else { px(28.) };
        let text_px = if nested_in_folder { px(11.5) } else { px(12.) };
        let row_grp: gpui::SharedString = format!("sb-row-{row_id_key}").into();
        let is_hovered = self.hovered_sidebar_row == Some(row_id_key);

        div()
            .id(("thread-row", row_id_key))
            .group(row_grp.clone())
            .relative()
            .h(row_h)
            .flex()
            .items_center()
            .pl_3()
            .pr(if is_hovered && !is_renaming { px(6.) } else { px(12.) })
            .rounded_full()
            .cursor_pointer()
            .when(selected, |d| d.bg(row_active_bg))
            .when(!selected, |d| d.hover(move |s| s.bg(row_hover_bg)))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                let next = if *hovered {
                    Some(row_id_key)
                } else if this.hovered_sidebar_row == Some(row_id_key) {
                    None
                } else {
                    return;
                };
                if this.hovered_sidebar_row != next {
                    this.hovered_sidebar_row = next;
                    cx.notify();
                }
            }))
            .tooltip({
                let img_tip = if img_count > 0 {
                    format!(" · {img_count} img")
                } else {
                    String::new()
                };
                let tip = match &activity {
                    Some(activity) => format!("{}\n{} · {} · {activity}{img_tip}", clean_title, kind_short(active_kind), model_label),
                    None => format!("{}\n{} · {}{img_tip}", clean_title, kind_short(active_kind), model_label),
                };
                move |window, cx| make_wrapped_tooltip(tip.clone(), window, cx)
            })
            .when(!is_renaming, |d| {
                let drag_payload = DraggedThread {
                    thread_id: tid,
                    title: drag_title,
                };
                d.on_drag(drag_payload, move |drag, _pos, _window, cx| {
                    let title = drag.title.clone();
                    cx.new(move |_| sidebar_projects::DraggedThreadPreview { title })
                })
                .drag_over::<DraggedThread>(|style, _, _, cx| {
                    style
                        .bg(cx.theme().primary.opacity(0.14))
                        .border_t_2()
                        .border_color(cx.theme().primary)
                })
                .on_drop(cx.listener(move |this, dragged: &DraggedThread, _, cx| {
                    cx.stop_propagation();
                    this.drop_thread_onto_thread(dragged.thread_id, tid, section, cx);
                }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.switch_to_thread(tid, window, cx);
                }))
            })
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_1p5()
                            .when(is_bot_thread && !is_renaming, |row| {
                                let bot_col = gpui::rgb_to_hsla(rgb(self.assistant_bot.accent_rgb_u32()));
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .size(px(14.))
                                        .rounded_full()
                                        .bg(bot_col.opacity(0.20))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(8.5))
                                        .text_color(bot_col)
                                        .child(self.assistant_bot.display_emoji().to_string()),
                                )
                            })
                            .child(if is_renaming {
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                    .child(Input::new(&self.rename_thread_input).xsmall())
                                    .into_any_element()
                            } else {
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(text_px)
                                    .font_weight(if selected || attention.is_some() {
                                        gpui::FontWeight::MEDIUM
                                    } else {
                                        gpui::FontWeight::NORMAL
                                    })
                                    .text_color(if selected || attention.is_some() {
                                        cx.theme().foreground
                                    } else if nested_in_folder {
                                        gpui::Hsla { alpha: 0.72, ..cx.theme().foreground }
                                    } else {
                                        gpui::Hsla { alpha: 0.78, ..cx.theme().foreground }
                                    })
                                    .truncate()
                                    .child(clean_title)
                                    .into_any_element()
                            })
                            .when(has_status_dot && !is_renaming && !is_hovered, |row| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .size(px(5.5))
                                        .rounded_full()
                                        .bg(ready_dot_col),
                                )
                            })
                            .when(is_running && !is_renaming && !is_hovered, |row| {
                                let bar_col = gpui::rgb_to_hsla(pal.primary);
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .child(crate::usage_ring::sidebar_eq_bars(
                                            ("sb-eq", row_id_key),
                                            bar_col,
                                        )),
                                )
                            }),
                    )
                    .when(is_renaming, |row| {
                        row.child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_0p5()
                                .child(
                                    Button::new((
                                        "save-rename-btn",
                                        row_id_key,
                                    ))
                                    .xsmall()
                                    .ghost()
                                    .tooltip(crate::i18n::tr(lang, "Save name (Enter)", "Guardar nombre (Enter)"))
                                    .child(
                                        Icon::new(LucideIconName::Check)
                                            .size(px(11.))
                                            .text_color(cx.theme().foreground),
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.commit_rename_thread(cx);
                                    })),
                                )
                                .child(
                                    Button::new((
                                        "cancel-rename-btn",
                                        row_id_key,
                                    ))
                                    .xsmall()
                                    .ghost()
                                    .tooltip(crate::i18n::tr(lang, "Cancel (Esc)", "Cancelar (Esc)"))
                                    .child(
                                        Icon::new(LucideIconName::Close)
                                            .size(px(11.))
                                            .text_color(muted),
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.cancel_rename_thread(cx);
                                    })),
                                ),
                        )
                    })
                    .when(!is_renaming && is_hovered, |row| {
                        // In-flow hover actions so long chat titles cleanly truncate with `...`
                        // instead of sitting behind floating buttons.
                        let _ = (actions_mask_bg, row_grp);
                        row.child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .id(("rename-thread-btn", row_id_key))
                                        .size(px(20.))
                                        .rounded_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(action_hover_bg))
                                        .tooltip(move |w, cx| {
                                            make_wrapped_tooltip(
                                                crate::i18n::tr(lang, "Rename chat", "Renombrar chat").into(),
                                                w,
                                                cx,
                                            )
                                        })
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.start_rename_thread(tid, section, window, cx);
                                        }))
                                        .child(
                                            Icon::new(LucideIconName::Pencil)
                                                .size(px(11.))
                                                .text_color(gpui::Hsla { alpha: 0.80, ..primary_col }),
                                        ),
                                )
                                .when(!is_archived, |acts| {
                                    acts.child(
                                        div()
                                            .id(("pin-thread-btn", row_id_key))
                                            .size(px(20.))
                                            .rounded_full()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(move |s| s.bg(action_hover_bg))
                                            .tooltip(move |w, cx| {
                                                make_wrapped_tooltip(
                                                    if is_pinned {
                                                        crate::i18n::tr(lang, "Unpin", "Desfijar")
                                                    } else {
                                                        crate::i18n::tr(lang, "Pin to top", "Fijar arriba")
                                                    }
                                                    .into(),
                                                    w,
                                                    cx,
                                                )
                                            })
                                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.toggle_pin_thread(tid, cx);
                                            }))
                                            .child(
                                                Icon::new(LucideIconName::Pin)
                                                    .size(px(11.))
                                                    .text_color(if is_pinned {
                                                        primary_col
                                                    } else {
                                                        gpui::Hsla { alpha: 0.72, ..muted }
                                                    }),
                                            ),
                                    )
                                })
                                .child(
                                    div()
                                        .id(("archive-thread-btn", row_id_key))
                                        .size(px(20.))
                                        .rounded_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(action_hover_bg))
                                        .tooltip(move |w, cx| {
                                            make_wrapped_tooltip(
                                                if is_archived {
                                                    crate::i18n::tr(lang, "Unarchive chat", "Desarchivar chat")
                                                } else {
                                                    crate::i18n::tr(lang, "Archive chat", "Archivar chat")
                                                }
                                                .into(),
                                                w,
                                                cx,
                                            )
                                        })
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.toggle_archive_thread(tid, cx);
                                        }))
                                        .child(
                                            Icon::empty()
                                                .data(if is_archived {
                                                    ARCHIVE_RESTORE_ICON_SVG
                                                } else {
                                                    ARCHIVE_ICON_SVG
                                                })
                                                .size(px(11.5))
                                                .text_color(if is_archived {
                                                    primary_col
                                                } else {
                                                    gpui::Hsla { alpha: 0.72, ..muted }
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .id(("del-thread-btn", row_id_key))
                                        .size(px(20.))
                                        .rounded_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .text_color(gpui::Hsla { alpha: 0.72, ..muted })
                                        .hover(move |s| s.bg(action_hover_bg).text_color(del_hover_col))
                                        .tooltip(move |w, cx| {
                                            make_wrapped_tooltip(
                                                crate::i18n::tr(lang, "Close conversation", "Cerrar conversación").into(),
                                                w,
                                                cx,
                                            )
                                        })
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.delete_thread(tid, cx);
                                        }))
                                        .child(
                                            Icon::new(LucideIconName::Close)
                                                .size(px(11.)),
                                        ),
                                ),
                        )
                    }),
            )
    }

}

/// Limpia prefijos crudos frecuentes en títulos autogenerados de la barra lateral
/// (numeraciones iniciales como `(1. `, viñetas markdown `#`/`-`, espacios múltiples).
pub(in crate::app) fn clean_sidebar_thread_title(raw: &str, working_dir: &Path) -> String {
    let base = strip_recovered_project_prefix(raw, working_dir);
    let mut s = base.trim();
    loop {
        let next = s
            .trim_start_matches(['#', '-', '*', '>', '•', ' '])
            .trim_start();
        if next.len() == s.len() {
            break;
        }
        s = next;
    }
    if let Some(rest) = s.strip_prefix('(') {
        let bytes = rest.as_bytes();
        let mut digits = 0usize;
        while digits < bytes.len() && bytes[digits].is_ascii_digit() {
            digits += 1;
        }
        if digits > 0
            && digits < bytes.len()
            && matches!(bytes[digits], b'.' | b')')
        {
            let trimmed = rest[digits + 1..].trim_start();
            if !trimmed.is_empty() {
                s = trimmed;
            }
        }
    }
    let collapsed: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        base
    } else {
        collapsed
    }
}
