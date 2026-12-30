//! Renderizado virtualizado de carpetas, secciones, `Recientes` y `Más` de la barra lateral.

use crate::readability::ui_px;
use crate::theme::controls::HEADER_CTRL_SIZE as HEADER_SIZE;

use super::super::sidebar::{ACTION_CENTER, BODY_INSET, ICON_GAP, ICON_PAD, NAV_ICON, ROW_H};
use super::super::*;
use super::SidebarRowItem;

impl AgentCockpitApp {
    pub(super) fn render_sidebar_virtual_item_tail(
        &self,
        item: &SidebarRowItem,
        row_hover_bg: gpui::Rgba,
        muted: gpui::Hsla,
        fg_col: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let lang = self.ui_language;
        let pal = crate::theme::current_palette();
        let row_fg = gpui::Hsla { alpha: 0.84, ..fg_col };
        let count_col = gpui::Hsla { alpha: 0.62, ..muted };

        match item {
            SidebarRowItem::ProjectSectionHeader {
                s_ix,
                section_id,
                name,
                proj_count,
                collapsed,
            } => self.render_sidebar_project_section_header(
                *s_ix,
                section_id.clone(),
                name.clone(),
                *proj_count,
                *collapsed,
                row_hover_bg,
                muted,
                cx,
            ),
            SidebarRowItem::ProjectSectionEmpty { s_ix, section_id } => {
                let drop_id = section_id.clone();
                div()
                    .id(("proj-sec-empty", *s_ix))
                    .ml(ui_px(12.))
                    .px_3()
                    .py(ui_px(4.))
                    .rounded_full()
                    .border_1()
                    .border_color(pal.hairline)
                    .text_size(ui_px(10.))
                    .text_color(gpui::Hsla { alpha: 0.55, ..muted })
                    .drag_over::<DraggedProjectFolder>(|style, _, _, cx| {
                        style
                            .bg(cx.theme().primary.opacity(0.16))
                            .border_color(cx.theme().primary)
                    })
                    .on_drop(cx.listener(move |this, dragged: &DraggedProjectFolder, _, cx| {
                        this.assign_project_to_section(&dragged.path, Some(&drop_id), cx);
                    }))
                    .child(crate::i18n::tr(
                        lang,
                        "Drop a project here",
                        "Arrastra un proyecto aquí",
                    ))
                    .into_any_element()
            }
            SidebarRowItem::ProjectFolderHeader {
                f_ix,
                folder,
                total_in_folder,
                unread_ready,
                any_error,
                any_running,
                count,
                can_close_project,
            } => self.render_sidebar_project_folder_header(
                *f_ix,
                folder.clone(),
                *total_in_folder,
                *unread_ready,
                *any_error,
                *any_running,
                *count,
                *can_close_project,
                row_hover_bg,
                muted,
                cx,
            ),
            SidebarRowItem::FolderToggleAll {
                f_ix,
                folder,
                count,
                hidden_count,
            } => {
                let f_more = folder.clone();
                div()
                    .pl(ui_px(14.))
                    .child(
                        div()
                            .id(("folder-toggle-all", *f_ix))
                            .px_3()
                            .py(ui_px(3.5))
                            .rounded_full()
                            .cursor_pointer()
                            .text_size(ui_px(10.))
                            .text_color(gpui::Hsla { alpha: 0.65, ..muted })
                            .hover(move |s| s.bg(row_hover_bg))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.expanded_folder_all.remove(&f_more) {
                                    this.expanded_folder_all.insert(f_more.clone());
                                }
                                cx.notify();
                            }))
                            .child(if *hidden_count > 0 {
                                if lang == crate::i18n::UiLanguage::En {
                                    format!("Show all ({count})")
                                } else {
                                    format!("Ver todos ({count})")
                                }
                            } else {
                                crate::i18n::tr(lang, "Show less", "Mostrar menos").to_string()
                            }),
                    )
                    .into_any_element()
            }
            SidebarRowItem::RecentsHeader {
                show_projects,
                collapsed,
            } => h_flex()
                .id("recents-section-toggle")
                .h(ui_px(HEADER_SIZE))
                .px(ui_px(ICON_PAD))
                .rounded_full()
                .items_center()
                .gap(ui_px(ICON_GAP))
                .cursor_pointer()
                .hover(move |s| s.bg(row_hover_bg))
                .drag_over::<DraggedThread>(|style, _, _, cx| {
                    style
                        .bg(cx.theme().primary.opacity(0.14))
                        .border_1()
                        .border_color(cx.theme().primary)
                })
                .on_drop(cx.listener(|this, dragged: &DraggedThread, _, cx| {
                    let dir = this.space_chat_dir();
                    this.move_thread_to_dir(dragged.thread_id, dir, cx);
                }))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.recents_collapsed = !this.recents_collapsed;
                    orchestrator_runtime::ui_sounds::play(if this.recents_collapsed {
                        orchestrator_runtime::ui_sounds::SoundCue::FolderCollapse
                    } else {
                        orchestrator_runtime::ui_sounds::SoundCue::FolderExpand
                    });
                    this.save_workspace_snapshot();
                    cx.notify();
                }))
                .child(
                    Icon::new(if *collapsed {
                        LucideIconName::ChevronRight
                    } else {
                        LucideIconName::ChevronDown
                    })
                    .size(ui_px(NAV_ICON))
                    .flex_shrink_0()
                    .text_color(muted),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(ui_px(10.5))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(muted)
                        .child(if *show_projects {
                            crate::i18n::tr(
                                lang,
                                "Recent · Drop here to detach",
                                "Recientes · Suelta aquí para sacar de proyecto",
                            )
                        } else {
                            crate::i18n::tr(lang, "Chats", "Chats")
                        }),
                )
                .into_any_element(),
            SidebarRowItem::RecentsToggleAll {
                total_recents,
                hidden_recents,
            } => div()
                .id("recents-show-more")
                .h(ui_px(HEADER_SIZE))
                .flex()
                .items_center()
                .px_3()
                .rounded_full()
                .cursor_pointer()
                .text_size(ui_px(10.5))
                .text_color(gpui::Hsla { alpha: 0.65, ..muted })
                .hover(move |s| s.bg(row_hover_bg))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.show_all_recents = !this.show_all_recents;
                    cx.notify();
                }))
                .child(if *hidden_recents > 0 {
                    format!(
                        "{} ({total_recents})",
                        crate::i18n::tr(lang, "Show all", "Ver todos")
                    )
                } else {
                    crate::i18n::tr(lang, "Show less", "Mostrar menos").to_string()
                })
                .into_any_element(),
            SidebarRowItem::MoreHeader { open } => h_flex()
                .id("sidebar-more-toggle")
                .h(ui_px(HEADER_SIZE))
                .px(ui_px(ICON_PAD))
                .rounded_full()
                .items_center()
                .gap(ui_px(ICON_GAP))
                .cursor_pointer()
                .hover(move |s| s.bg(row_hover_bg))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sidebar_more_open = !this.sidebar_more_open;
                    orchestrator_runtime::ui_sounds::play(if this.sidebar_more_open {
                        orchestrator_runtime::ui_sounds::SoundCue::FolderExpand
                    } else {
                        orchestrator_runtime::ui_sounds::SoundCue::FolderCollapse
                    });
                    this.save_workspace_snapshot();
                    cx.notify();
                }))
                .child(
                    Icon::new(if *open {
                        LucideIconName::ChevronDown
                    } else {
                        LucideIconName::ChevronRight
                    })
                    .size(ui_px(NAV_ICON))
                    .flex_shrink_0()
                    .text_color(muted),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(ui_px(10.5))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(muted)
                        .child(crate::i18n::tr(lang, "More", "Más")),
                )
                .into_any_element(),
            SidebarRowItem::MoreArchivedHeader {
                open,
                archived_count,
            } => {
                let inbox_accent = crate::duotone_icons::theme_icon_color(
                    &pal,
                    crate::duotone_icons::IconRole::Inbox,
                    *open,
                    fg_col,
                    muted,
                );
                h_flex()
                    .id("sidebar-more-archived-row")
                    .h(ui_px(ROW_H))
                    .pl(ui_px(ICON_PAD))
                    .pr(ui_px(ACTION_CENTER - BODY_INSET - 5.))
                    .rounded_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover_bg))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sidebar_archived_open = !this.sidebar_archived_open;
                        orchestrator_runtime::ui_sounds::play(if this.sidebar_archived_open {
                            orchestrator_runtime::ui_sounds::SoundCue::FolderExpand
                        } else {
                            orchestrator_runtime::ui_sounds::SoundCue::FolderCollapse
                        });
                        this.save_workspace_snapshot();
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(ui_px(ICON_GAP))
                            .child(
                                Icon::empty()
                                    .data(if *open {
                                        sidebar_rows::ARCHIVE_FILLED_ICON_SVG
                                    } else {
                                        sidebar_rows::ARCHIVE_ICON_SVG
                                    })
                                    .size(ui_px(14.))
                                    .flex_shrink_0()
                                    .text_color(inbox_accent),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(ui_px(12.))
                                    .text_color(row_fg)
                                    .child(crate::i18n::tr(lang, "Archived", "Archivados")),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1()
                            .when(*archived_count > 0, |r| {
                                r.child(
                                    div()
                                        .text_size(ui_px(10.))
                                        .text_color(count_col)
                                        .child(format!("{archived_count}")),
                                )
                            })
                            .child(
                                Icon::new(if *open {
                                    LucideIconName::ChevronDown
                                } else {
                                    LucideIconName::ChevronRight
                                })
                                .size(ui_px(10.))
                                .text_color(count_col),
                            ),
                    )
                    .into_any_element()
            }
            SidebarRowItem::ArchivedEmpty => div()
                .pl(ui_px(28.))
                .pr_3()
                .py(ui_px(4.))
                .text_size(ui_px(11.))
                .text_color(gpui::Hsla { alpha: 0.58, ..muted })
                .child(crate::i18n::tr(lang, "No archived chats", "Sin chats archivados"))
                .into_any_element(),
            SidebarRowItem::MoreStarredRow { starred_count } => {
                let star_active =
                    *starred_count > 0 || self.active_modal == Some(ActiveModal::StarredOutputs);
                let star_accent = crate::duotone_icons::theme_icon_color(
                    &pal,
                    crate::duotone_icons::IconRole::Star,
                    star_active,
                    fg_col,
                    muted,
                );
                h_flex()
                    .id("sidebar-more-starred-row")
                    .h(ui_px(ROW_H))
                    .px(ui_px(ICON_PAD))
                    .rounded_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover_bg))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.modal_standalone = true;
                        this.active_modal = Some(ActiveModal::StarredOutputs);
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(ui_px(ICON_GAP))
                            .child(
                                Icon::empty()
                                    .data(if star_active {
                                        sidebar_rows::STAR_FILLED_ICON_SVG
                                    } else {
                                        sidebar_rows::STAR_OUTLINE_ICON_SVG
                                    })
                                    .size(ui_px(14.))
                                    .flex_shrink_0()
                                    .text_color(star_accent),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(ui_px(12.))
                                    .text_color(row_fg)
                                    .child(crate::i18n::tr(lang, "Starred", "Favoritos")),
                            ),
                    )
                    .when(*starred_count > 0, |row| {
                        row.child(
                            div()
                                .flex_shrink_0()
                                .text_size(ui_px(10.))
                                .text_color(count_col)
                                .child(format!("{starred_count}")),
                        )
                    })
                    .into_any_element()
            }
            SidebarRowItem::MoreTrashRow { trash_count } => {
                let trash_active =
                    *trash_count > 0 || self.active_modal == Some(ActiveModal::Trash);
                let trash_accent = crate::duotone_icons::theme_icon_color(
                    &pal,
                    crate::duotone_icons::IconRole::Trash,
                    trash_active,
                    fg_col,
                    muted,
                );
                h_flex()
                    .id("sidebar-more-trash-row")
                    .h(ui_px(ROW_H))
                    .px(ui_px(ICON_PAD))
                    .rounded_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover_bg))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.modal_standalone = true;
                        this.active_modal = Some(ActiveModal::Trash);
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(ui_px(ICON_GAP))
                            .child(
                                Icon::empty()
                                    .data(if trash_active {
                                        todo_trash_modals::TRASH_FILLED_ICON_SVG
                                    } else {
                                        todo_trash_modals::TRASH_ICON_SVG
                                    })
                                    .size(ui_px(14.))
                                    .flex_shrink_0()
                                    .text_color(trash_accent),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(ui_px(12.))
                                    .text_color(row_fg)
                                    .child(crate::i18n::tr(lang, "Trash", "Papelera")),
                            ),
                    )
                    .when(*trash_count > 0, |row| {
                        row.child(
                            div()
                                .flex_shrink_0()
                                .text_size(ui_px(10.))
                                .text_color(count_col)
                                .child(format!("{trash_count}")),
                        )
                    })
                    .into_any_element()
            }
            _ => div().into_any_element(),
        }
    }
}
