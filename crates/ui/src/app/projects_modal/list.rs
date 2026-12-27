//! Left master column listing open projects in the Projects settings modal.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(super) fn render_projects_list(
        &self,
        projects: &[PathBuf],
        selected_dir: &Path,
        is_dark: bool,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let pal = floating_palette(is_dark);
        let ok_dot = if is_dark { rgb(0x4ade80) } else { rgb(0x16a34a) };

        v_flex()
            .w(ui_px(210.))
            .flex_shrink_0()
            .gap_2()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_size(ui_px(11.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(muted)
                            .child(crate::i18n::tr(lang, "PROJECTS", "PROYECTOS")),
                    )
                    .child(
                        settings_soft_button(
                            "proj-modal-add-folder",
                            crate::i18n::tr(lang, "+ Folder", "+ Carpeta"),
                            is_dark,
                            fg,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.add_project_folder_dialog(window, cx);
                        })),
                    ),
            )
            .child(
                v_flex()
                    .id("proj-modal-list")
                    .w_full()
                    .max_h(ui_px(420.))
                    .overflow_y_scroll()
                    .gap_1p5()
                    .children(projects.iter().enumerate().map(|(ix, proj)| {
                        let p_click = proj.clone();
                        let is_sel = proj.as_path() == selected_dir;
                        let is_cur = *proj == self.working_dir;
                        let pname = proj
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| proj.display().to_string());
                        let tip = proj.display().to_string();

                        settings_select_card(("proj-modal-item", ix), is_sel, is_dark)
                            .w_full()
                            .px_2p5()
                            .py(ui_px(8.))
                            .cursor_pointer()
                            .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.select_project_in_modal(p_click.clone(), window, cx);
                            }))
                            .child(
                                h_flex()
                                    .w_full()
                                    .min_w_0()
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
                                                Icon::new(LucideIconName::FolderOpen)
                                                    .size(ui_px(13.))
                                                    .flex_shrink_0()
                                                    .text_color(if is_sel { fg } else { muted }),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_xs()
                                                    .font_weight(if is_sel {
                                                        gpui::FontWeight::SEMIBOLD
                                                    } else {
                                                        gpui::FontWeight::NORMAL
                                                    })
                                                    .text_color(if is_sel {
                                                        fg
                                                    } else {
                                                        gpui::Hsla { alpha: 0.86, ..fg }
                                                    })
                                                    .child(pname),
                                            ),
                                    )
                                    .when(is_cur, |r| r.child(status_dot(ok_dot))),
                            )
                    })),
            )
            .when(projects.is_empty(), |col| {
                col.child(
                    div()
                        .p_2p5()
                        .rounded(crate::theme::radius::surface())
                        .bg(modal_surface_bg(is_dark))
                        .border_1()
                        .border_color(pal.hairline)
                        .text_size(ui_px(11.5))
                        .text_color(muted)
                        .child(crate::i18n::tr(
                            lang,
                            "Add a folder to configure project rules and defaults.",
                            "Añade una carpeta para configurar reglas y defaults.",
                        )),
                )
            })
    }
}
