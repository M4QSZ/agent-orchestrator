//! Detail header for the selected project: title, path, Active/Activate control, and overflow menu.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_project_header(
        &self,
        selected_dir: &Path,
        selected_name: &str,
        is_real_project: bool,
        cfg: &ProjectConfig,
        is_dark: bool,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let pal = floating_palette(is_dark);
        let ok_dot = if is_dark { rgb(0x4ade80) } else { rgb(0x16a34a) };
        let is_active = selected_dir == self.working_dir;
        let can_reset = !cfg.is_empty();
        let view = cx.entity().clone();
        let title: SharedString = if is_real_project {
            selected_name.to_string().into()
        } else {
            crate::i18n::tr(
                lang,
                "General chats (no folder)",
                "Chats generales (sin carpeta)",
            )
            .into()
        };

        h_flex()
            .w_full()
            .min_w_0()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(ui_px(15.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(ui_px(11.5))
                            .text_color(muted)
                            .truncate()
                            .child(selected_dir.display().to_string()),
                    ),
            )
            .when(is_real_project, |row| {
                let dir_act = selected_dir.to_path_buf();
                row.child(
                    h_flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap_2()
                        .when(is_active, |r| {
                            r.child(settings_status_text(
                                crate::i18n::tr(lang, "Active", "Activo"),
                                ok_dot,
                                muted,
                            ))
                        })
                        .when(!is_active, |r| {
                            r.child(
                                settings_soft_button(
                                    "proj-modal-activate",
                                    crate::i18n::tr(lang, "Set active", "Activar"),
                                    is_dark,
                                    fg,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.ensure_project_open(&dir_act);
                                    this.working_dir = dir_act.clone();
                                    this.reveal_project_in_sidebar(&dir_act);
                                    this.refresh_workspace_entries(cx);
                                    this.save_workspace_snapshot();
                                    cx.notify();
                                })),
                            )
                        })
                        .child(
                            style_menu_popover(
                                Popover::new("proj-modal-overflow").anchor(Anchor::TopRight),
                                is_dark,
                            )
                            .trigger(
                                Button::new("proj-modal-overflow-btn")
                                    .ghost()
                                    .rounded_full()
                                    .size(ui_px(28.))
                                    .px_0()
                                    .bg(pal.pill_bg)
                                    .text_color(fg)
                                    .label("⋯")
                                    .accessibility_label(crate::i18n::tr(
                                        lang,
                                        "More options",
                                        "Más opciones",
                                    )),
                            )
                            .content(move |_, window, pop_cx| {
                                let dark_now = pop_cx.theme().is_dark();
                                let pal_now = floating_palette(dark_now);
                                let fg_now = pop_cx.theme().foreground;
                                let muted_now = pop_cx.theme().muted_foreground;
                                let owner = view.clone();
                                let reset_lbl = crate::i18n::tr(lang, "Reset", "Restablecer");

                                v_flex()
                                    .w(clamped_popover_w(168., window))
                                    .gap(ui_px(2.))
                                    .child(
                                        cockpit_button::keyboard_button(
                                            h_flex().id("proj-modal-reset-cfg"),
                                            reset_lbl,
                                        )
                                        .w_full()
                                        .h(ui_px(30.))
                                        .px_2()
                                        .items_center()
                                        .rounded(crate::theme::radius::control())
                                        .when(can_reset, |d| {
                                            d.cursor_pointer()
                                                .text_color(fg_now)
                                                .hover(move |s| s.bg(pal_now.row_hover))
                                        })
                                        .when(!can_reset, |d| d.text_color(muted_now))
                                        .child(div().text_xs().child(reset_lbl))
                                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                            if !can_reset {
                                                return;
                                            }
                                            pop.dismiss(window, cx);
                                            owner.update(cx, |this, cx| {
                                                let dir = this.current_modal_project_dir();
                                                let _ = save_project_config(
                                                    &dir,
                                                    &ProjectConfig::default(),
                                                );
                                                invalidate_project_config_cache(&dir);
                                                this.select_project_in_modal(dir, window, cx);
                                            });
                                        })),
                                    )
                            }),
                        ),
                )
            })
    }
}
