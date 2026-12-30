//! Banner de estado VPN y renderizado de filas individuales de hilos en la barra lateral.
// cockpit-size: Sidebar thread row rendering shares hover, drag-drop, rename, badge, and action state tightly across one row builder.

use crate::readability::ui_px;
use super::*;
use super::sidebar::{ACTION_PAD, ACTION_SIZE, sidebar_action};
use crate::theme::controls::{BODY_INSET, HEADER_CTRL_SIZE, ICON_GAP, ICON_PAD, LABEL_X, ROW_H};

pub(in crate::app) const ARCHIVE_ICON_SVG: &[u8] = crate::duotone_icons::INBOX_DUOTONE_SVG;
pub(in crate::app) const ARCHIVE_FILLED_ICON_SVG: &[u8] = crate::duotone_icons::INBOX_SOLID_SVG;
pub(in crate::app) const ARCHIVE_RESTORE_ICON_SVG: &[u8] = crate::duotone_icons::INBOX_RESTORE_DUOTONE_SVG;
pub(in crate::app) const STAR_OUTLINE_ICON_SVG: &[u8] = crate::duotone_icons::STAR_DUOTONE_SVG;
pub(in crate::app) const STAR_FILLED_ICON_SVG: &[u8] = crate::duotone_icons::STAR_SOLID_SVG;

// Only the title participates in the tab order. The rename input replaces it
// and the pointer actions are siblings, so their keys never reach this listener.
fn sidebar_chat_title(
    row_key: usize,
    tid: ThreadId,
    title: String,
    lang: crate::i18n::UiLanguage,
    cx: &mut Context<AgentCockpitApp>,
) -> gpui::Stateful<gpui::Div> {
    let action = crate::i18n::tr(lang, "Open chat", "Abrir chat");
    cockpit_button::keyboard_button(
        div().id(("sidebar-chat-title", row_key)),
        format!("{action} · {title}"),
    )
    .aria_description(crate::i18n::tr(
        lang,
        "Press Delete or Backspace to move this chat to Trash after confirmation.",
        "Pulsa Supr o Retroceso para mover este chat a la papelera tras confirmar.",
    ))
    .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
        if event.is_held || event.keystroke.modifiers.modified()
            || !matches!(event.keystroke.key.as_str(), "delete" | "backspace")
        {
            return;
        }
        window.prevent_default();
        cx.stop_propagation();
        this.confirm_sidebar_trash(tid, window, cx);
    }))
    .on_click(cx.listener(move |this, _, window, cx| {
        cx.stop_propagation();
        this.switch_to_thread(tid, window, cx);
    }))
    .child(title)
}

#[derive(PartialEq)]
struct SidebarTrashTarget {
    title: String,
    folder: PathBuf,
    archived: bool,
    assistant: bool,
    run: Option<AgentId>,
    turns: Vec<usize>,
}

impl AgentCockpitApp {
    fn sidebar_trash_target(&self, tid: ThreadId) -> Option<SidebarTrashTarget> {
        if self.active_modal.is_some() || self.renaming_thread.is_some_and(|(id, _)| id == tid) {
            return None;
        }
        let mut matches = self.threads.iter().filter(|t| t.id == tid);
        let chat = matches.next()?;
        if chat.is_trashed() || matches.next().is_some() {
            return None;
        }
        Some(SidebarTrashTarget {
            title: chat.title.clone(),
            folder: chat.working_dir.clone(),
            archived: chat.archived,
            assistant: chat.is_assistant_bot,
            run: chat.active_run_id,
            turns: chat.turns.iter().map(|turn| turn.id).collect(),
        })
    }

    fn confirm_sidebar_trash(&self, tid: ThreadId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.sidebar_trash_target(tid) else { return };
        let title = clean_sidebar_thread_title(&target.title, &target.folder);
        let info = crate::i18n::t(
            "Move this conversation to Trash? Any active run will stop.",
            "¿Mover esta conversación a la papelera? Se detendrá la ejecución activa.",
        );
        let owner = cx.weak_entity();
        super::confirm_removal::ask(format!("{title}\n{info}"), true, false, window, cx, move |_, window, cx| {
            let _ = owner.update(cx, |this, cx| {
                if this.sidebar_trash_target(tid).as_ref() == Some(&target) {
                    this.delete_thread(tid, cx);
                    // The dialog restored focus to a row that is about to disappear.
                    let focus = if this.project_hub_dir.is_some() {
                        this.project_hub_prompt_input.read(cx).focus_handle(cx)
                    } else {
                        this.prompt_input.read(cx).focus_handle(cx)
                    };
                    window.focus(&focus, cx);
                }
            });
        });
    }

    pub(in crate::app) fn render_vpn_banner(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        // Never nag about `.conf` unless StrictAppOnly is explicitly selected and unprotected.
        let no_conf = self.vpn_info.service_status.available_profiles.is_empty();
        let banner = self.vpn_banner.as_ref()?;
        let (blocked, ok, text) = (banner.blocked, banner.ok, banner.text.clone());
        let is_dark = cx.theme().is_dark();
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
                .top(ui_px(46.))
                .right(ui_px(18.))
                .max_w(ui_px(300.))
                .px_3()
                .py_2()
                .rounded(crate::theme::radius::surface())
                .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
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
                                                .pt(ui_px(1.5))
                                                .flex_shrink_0()
                                                .child(Icon::new(icon_name).size(ui_px(13.)).text_color(icon_color)),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_size(ui_px(11.))
                                                .line_height(ui_px(15.))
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
        _is_dark: bool,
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
            gpui::rgb_to_hsla(pal.err)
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
        let action_hover_bg = pal.row_active;
        let del_hover_col = gpui::rgb_to_hsla(pal.err);
        let nested_in_folder = section == 1;
        let row_h = ui_px(crate::readability::density(if nested_in_folder { HEADER_CTRL_SIZE } else { ROW_H }).max(24.));
        let text_px = if nested_in_folder { ui_px(11.5) } else { ui_px(12.) };
        let is_hovered = self.hovered_sidebar_row == Some(row_id_key);

        div()
            .id(("thread-row", row_id_key))
            .child(crate::pet_surfaces::edge(("thread-row", row_id_key)))
            .relative()
            .h(row_h)
            .flex()
            .items_center()
            .pl(ui_px(if is_bot_thread && !is_renaming { ICON_PAD } else { LABEL_X - BODY_INSET }))
            .pr(ui_px(ACTION_PAD))
            .rounded_full()
            .cursor_pointer()
            .when(selected, |d| d.bg(row_active_bg))
            .when(!selected, |d| d.hover(move |s| s.bg(row_hover_bg)))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                let next = if *hovered {
                    if this.active_modal.is_some() || this.renaming_thread == Some((tid, section)) {
                        return;
                    }
                    Some(row_id_key)
                } else if this.hovered_sidebar_row == Some(row_id_key) {
                    None
                } else {
                    return;
                };
                let cleared_other = *hovered
                    && (this.hovered_folder_ix.is_some() || this.hovered_section_ix.is_some());
                if this.hovered_sidebar_row != next || cleared_other {
                    this.hovered_sidebar_row = next;
                    if *hovered {
                        this.hovered_folder_ix = None;
                        this.hovered_section_ix = None;
                    }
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
                            .gap(ui_px(ICON_GAP))
                            .when_some(self.bot_for_thread(tid).filter(|_| is_bot_thread && !is_renaming), |row, bot| {
                                row.child(desktop_pet::icon(bot.pet_id(), bot.accent_rgb_u32(), 14.))
                            })
                            .child(if is_renaming {
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                    .child(Input::new(&self.rename_thread_input).xsmall())
                                    .into_any_element()
                            } else {
                                sidebar_chat_title(row_id_key, tid, clean_title, lang, cx)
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
                                    .into_any_element()
                            })
                            .when(has_status_dot && !is_renaming && !is_hovered, |row| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .size(ui_px(5.5))
                                        .rounded_full()
                                        .bg(ready_dot_col),
                                )
                            })
                            .when(is_running && !is_renaming && !is_hovered, |row| {
                                let ripple_col = gpui::rgb_to_hsla(pal.primary);
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .child(crate::usage_ring::sidebar_thinking_ripple(
                                            ("sb-think-rip", row_id_key),
                                            ripple_col,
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
                                    sidebar_action(("save-rename-btn", row_id_key))
                                    .ghost()
                                    .tooltip(crate::i18n::tr(lang, "Save name (Enter)", "Guardar nombre (Enter)"))
                                    .child(
                                        Icon::new(LucideIconName::Check)
                                            .size(ui_px(11.))
                                            .text_color(cx.theme().foreground),
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.commit_rename_thread(cx);
                                    })),
                                )
                                .child(
                                    sidebar_action(("cancel-rename-btn", row_id_key))
                                    .ghost()
                                    .tooltip(crate::i18n::tr(lang, "Cancel", "Cancelar"))
                                    .child(
                                        Icon::new(LucideIconName::Close)
                                            .size(ui_px(11.))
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
                        row.child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap(ui_px(2.))
                                .child(
                                    div()
                                        .id(("rename-thread-btn", row_id_key))
                                        .size(ui_px(ACTION_SIZE))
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
                                                .size(ui_px(11.))
                                                .text_color(gpui::Hsla { alpha: 0.80, ..primary_col }),
                                        ),
                                )
                                .when(!is_archived, |acts| {
                                    acts.child(
                                        div()
                                            .id(("pin-thread-btn", row_id_key))
                                            .size(ui_px(ACTION_SIZE))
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
                                                    .size(ui_px(11.))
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
                                        .size(ui_px(ACTION_SIZE))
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
                                                .size(ui_px(11.5))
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
                                        .size(ui_px(ACTION_SIZE))
                                        .rounded_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .text_color(gpui::Hsla { alpha: 0.72, ..muted })
                                        .hover(move |s| s.bg(action_hover_bg).text_color(del_hover_col))
                                        .tooltip(move |w, cx| {
                                            make_wrapped_tooltip(
                                                crate::i18n::tr(lang, "Move conversation to Trash", "Mover conversación a la papelera").into(),
                                                w,
                                                cx,
                                            )
                                        })
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.confirm_sidebar_trash(tid, window, cx);
                                        }))
                                        .child(
                                            Icon::new(LucideIconName::Close)
                                                .size(ui_px(11.)),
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
    let (remote_src, without_remote) = strip_remote_source_prefix(raw);
    let base = if remote_src.is_some() {
        let stripped = strip_recovered_project_prefix(without_remote, working_dir);
        if stripped.trim().is_empty() {
            if remote_src == Some("Cockpit remoto") {
                "Chat remoto".to_owned()
            } else {
                "Chat móvil".to_owned()
            }
        } else {
            stripped
        }
    } else {
        strip_recovered_project_prefix(raw, working_dir)
    };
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
    if s.is_empty() {
        return base;
    }
    let bytes = s.as_bytes();
    let needs_collapse = bytes
        .windows(2)
        .any(|w| w[0].is_ascii_whitespace() && w[1].is_ascii_whitespace())
        || bytes.iter().any(|&b| matches!(b, b'\t' | b'\n' | b'\r'));
    if !needs_collapse {
        if s.len() == base.len() {
            return base;
        }
        return s.to_owned();
    }
    let collapsed: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        base
    } else {
        collapsed
    }
}
