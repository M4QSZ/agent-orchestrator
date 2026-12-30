//! Renderizado virtualizado por ítem de la barra lateral (`Attention`, `Pinned`, `Projects`).

use crate::readability::ui_px;
use crate::theme::controls::{HEADER_CTRL_SIZE as HEADER_SIZE, ROW_GAP};

use super::super::sidebar::{ACTION_PAD, ACTION_SIZE, BODY_INSET, ICON_GAP, ICON_PAD, NAV_ICON, ROW_H, sidebar_action};
use super::super::*;
use super::{AttentionDotKind, SidebarRowItem};

impl AgentCockpitApp {
    pub(in crate::app) fn render_sidebar_virtual_item(
        &self,
        item: &SidebarRowItem,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let lang = self.ui_language;
        let muted = cx.theme().muted_foreground;
        let fg_col = cx.theme().foreground;
        let pal = crate::theme::current_palette();
        let row_hover_bg = pal.row_hover;
        let soft_pill = |c: gpui::Hsla| gpui::Hsla {
            alpha: if is_dark { 0.14 } else { 0.12 },
            ..c
        };

        let inner: gpui::AnyElement = match item {
            SidebarRowItem::SectionSpacer => div().h(ui_px(10.)).w_full().into_any_element(),
            SidebarRowItem::BottomSpacer => div().h(ui_px(24.)).w_full().into_any_element(),
            SidebarRowItem::AttentionHeader { total } => h_flex()
                .px_3()
                .pb(ui_px(1.))
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(ui_px(10.5))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(muted)
                        .child(format!(
                            "{} ({total})",
                            crate::i18n::tr(lang, "Attention", "Atención")
                        )),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("sidebar-dismiss-all-attn")
                                .xsmall()
                                .ghost()
                                .label(crate::i18n::tr(lang, "Clear", "Limpiar"))
                                .tooltip(crate::i18n::tr(
                                    lang,
                                    "Dismiss all attention items",
                                    "Descartar todos los avisos de atención",
                                ))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.dismiss_all_attention(cx);
                                })),
                        )
                        .child(
                            Button::new("sidebar-open-triage")
                                .xsmall()
                                .ghost()
                                .label(crate::i18n::tr(lang, "All", "Ver"))
                                .tooltip(crate::i18n::tr(
                                    lang,
                                    "Open Triage Inbox",
                                    "Abrir Bandeja Triage",
                                ))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.active_modal = Some(ActiveModal::TriageInbox);
                                    cx.notify();
                                })),
                        ),
                )
                .into_any_element(),
            SidebarRowItem::AttentionPendingApproval { count } => {
                let warn_col = gpui::rgb_to_hsla(pal.warn);
                h_flex()
                    .id("attn-pending-approval-row")
                    .h(ui_px(ROW_H))
                    .px_3()
                    .rounded_full()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover_bg))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.active_modal = None;
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_2()
                            .child(div().size(ui_px(6.)).rounded_full().flex_shrink_0().bg(warn_col))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(ui_px(12.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(fg_col)
                                    .child(format!(
                                        "{} ({count})",
                                        crate::i18n::tr(lang, "Pending approval", "Aprobación pendiente")
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .px(ui_px(6.))
                            .py(ui_px(1.))
                            .rounded_full()
                            .bg(soft_pill(warn_col))
                            .text_size(ui_px(9.5))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(warn_col)
                            .child(crate::i18n::tr(lang, "Approve", "Permiso")),
                    )
                    .into_any_element()
            }
            SidebarRowItem::AttentionRow {
                index,
                thread_id,
                title,
                tag,
                kind,
            } => {
                let tid = *thread_id;
                let a_ix = *index;
                let dot_col = match kind {
                    AttentionDotKind::Error => gpui::rgb_to_hsla(pal.err),
                    AttentionDotKind::Approve | AttentionDotKind::Paused => {
                        gpui::rgb_to_hsla(pal.warn)
                    }
                    AttentionDotKind::Ready => gpui::rgb_to_hsla(pal.ok),
                };
                let dismiss = format!(
                    "{} · {title}",
                    crate::i18n::tr(lang, "Dismiss alert", "Descartar aviso")
                );
                h_flex()
                    .id(("attn-inbox-row", a_ix))
                    .h(ui_px(ROW_H))
                    .pl_3()
                    .pr(ui_px(ACTION_PAD))
                    .rounded_full()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover_bg))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.switch_to_thread(tid, window, cx);
                    }))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_2()
                            .child(div().size(ui_px(6.)).rounded_full().flex_shrink_0().bg(dot_col))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(ui_px(12.))
                                    .text_color(gpui::Hsla { alpha: 0.90, ..fg_col })
                                    .child(title.clone()),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .px(ui_px(6.))
                                    .py(ui_px(1.))
                                    .rounded_full()
                                    .bg(soft_pill(dot_col))
                                    .text_size(ui_px(9.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(dot_col)
                                    .child(*tag),
                            )
                            .child(
                                super::super::cockpit_button::keyboard_button(
                                    div().id(("attn-dismiss-btn", a_ix)),
                                    dismiss,
                                )
                                .size(ui_px(ACTION_SIZE))
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(ui_px(11.))
                                .text_color(muted)
                                .hover(move |s| s.bg(row_hover_bg).text_color(fg_col))
                                .cursor_pointer()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.dismiss_attention_thread(tid, cx);
                                }))
                                .child("×"),
                            ),
                    )
                    .into_any_element()
            }
            SidebarRowItem::PinnedHeader => div()
                .id("pinned-section-header-drop")
                .px_3()
                .py(ui_px(2.))
                .rounded_full()
                .text_size(ui_px(10.5))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(muted)
                .drag_over::<DraggedThread>(|style, _, _, cx| {
                    style
                        .bg(cx.theme().primary.opacity(0.16))
                        .border_1()
                        .border_color(cx.theme().primary)
                })
                .on_drop(cx.listener(|this, dragged: &DraggedThread, _, cx| {
                    cx.stop_propagation();
                    if let Some(pos) = this.threads.iter().position(|t| t.id == dragged.thread_id)
                        && !this.threads[pos].is_assistant_bot
                        && !this.threads[pos].is_trashed()
                    {
                        this.threads[pos].pinned = true;
                        this.threads[pos].archived = false;
                        let th = this.threads.remove(pos);
                        this.threads.insert(0, th);
                        this.save_workspace_snapshot();
                        cx.notify();
                    }
                }))
                .child(crate::i18n::tr(lang, "Pinned", "Fijados"))
                .into_any_element(),
            SidebarRowItem::ThreadRow {
                thread_id,
                section,
                indent_px,
            } => {
                let Some(thread) = self.threads.iter().find(|t| t.id == *thread_id) else {
                    return div().into_any_element();
                };
                let row = self.render_sidebar_thread_row(thread, *section, is_dark, cx);
                if *indent_px > 0.0 {
                    div().pl(ui_px(*indent_px)).child(row).into_any_element()
                } else {
                    row.into_any_element()
                }
            }
            SidebarRowItem::ProjectsHeader => h_flex()
                .id("projects-section-header-drop")
                .pl(ui_px(ICON_PAD + NAV_ICON + ICON_GAP))
                .pr(ui_px(ACTION_PAD))
                .h(ui_px(HEADER_SIZE))
                .rounded_full()
                .items_center()
                .justify_between()
                .drag_over::<DraggedProjectFolder>(|style, _, _, cx| {
                    style
                        .bg(cx.theme().primary.opacity(0.16))
                        .border_1()
                        .border_color(cx.theme().primary)
                })
                .on_drop(cx.listener(|this, dragged: &DraggedProjectFolder, _, cx| {
                    this.assign_project_to_section(&dragged.path, None, cx);
                }))
                .child(
                    div()
                        .text_size(ui_px(10.5))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(muted)
                        .child(crate::i18n::tr(lang, "Projects", "Proyectos")),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap(ui_px(1.))
                        .child(
                            sidebar_action("projects-add-section")
                                .ghost()
                                .icon(LucideIconName::FolderPlus)
                                .tooltip(crate::i18n::tr(
                                    lang,
                                    "New project section",
                                    "Nueva sección de proyectos",
                                ))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.start_new_section(window, cx);
                                })),
                        )
                        .child(
                            sidebar_action("projects-add-inline")
                                .ghost()
                                .icon(LucideIconName::Plus)
                                .tooltip(crate::i18n::tr(
                                    lang,
                                    "Add project folder",
                                    "Agregar carpeta de proyecto",
                                ))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add_project_folder_dialog(window, cx);
                                })),
                        ),
                )
                .into_any_element(),
            SidebarRowItem::NewSectionForm => h_flex()
                .pl_1()
                .pr(ui_px(ACTION_PAD))
                .py(ui_px(2.))
                .gap_1()
                .items_center()
                .child(div().flex_1().min_w_0().child(Input::new(&self.new_section_input).xsmall()))
                .child(
                    sidebar_action("new-section-save")
                        .ghost()
                        .icon(LucideIconName::Check)
                        .on_click(cx.listener(|this, _, _, cx| this.commit_new_section(cx))),
                )
                .child(
                    sidebar_action("new-section-cancel")
                        .ghost()
                        .icon(LucideIconName::Close)
                        .on_click(cx.listener(|this, _, _, cx| this.cancel_new_section(cx))),
                )
                .into_any_element(),
            other => self.render_sidebar_virtual_item_tail(other, row_hover_bg, muted, fg_col, cx),
        };

        div()
            .w_full()
            .px(ui_px(BODY_INSET))
            .pb(ui_px(ROW_GAP))
            .child(inner)
            .into_any_element()
    }
}
