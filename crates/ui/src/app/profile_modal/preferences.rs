use super::*;

impl AgentCockpitApp {
    pub(super) fn render_profile_preferences(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let newline_on_enter = self.enter_starts_new_line;
        let primary = cx.theme().primary;
        let row_hover = pal.row_hover;
        let radio_dot = |selected: bool| {
            div()
                .size(ui_px(16.))
                .flex_shrink_0()
                .rounded_full()
                .border_2()
                .border_color(if selected { primary } else { muted })
                .flex()
                .items_center()
                .justify_center()
                .when(selected, |d| {
                    d.child(div().size(ui_px(8.)).rounded_full().bg(primary))
                })
        };
        let mod_key = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl"
        };
        let enter_options = v_flex()
            .w_full()
            .gap_2()
            .child(
                div()
                    .text_size(ui_px(15.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(crate::i18n::t("Enter key", "Tecla Enter")),
            )
            .child(
                h_flex()
                    .id("pref-enter-send")
                    .w_full()
                    .px_2p5()
                    .py_2()
                    .gap_2p5()
                    .rounded(crate::theme::radius::control())
                    .items_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_enter_starts_new_line(false, cx);
                    }))
                    .child(radio_dot(!newline_on_enter))
                    .child(
                        div()
                            .text_size(ui_px(13.))
                            .text_color(fg)
                            .child(crate::i18n::t("Send the message", "Enviar el mensaje")),
                    ),
            )
            .child(
                h_flex()
                    .id("pref-enter-newline")
                    .w_full()
                    .px_2p5()
                    .py_2()
                    .gap_2p5()
                    .rounded(crate::theme::radius::control())
                    .items_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_enter_starts_new_line(true, cx);
                    }))
                    .child(radio_dot(newline_on_enter))
                    .child(
                        h_flex()
                            .items_center()
                            .flex_wrap()
                            .gap_1()
                            .text_size(ui_px(13.))
                            .text_color(fg)
                            .child(crate::i18n::t(
                                "Start a new line (use",
                                "Añadir nueva línea (usa",
                            ))
                            .child(format!("{mod_key} + Enter"))
                            .child(crate::i18n::t("to send)", "para enviar)")),
                    ),
            );
        let parallel = orchestrator_runtime::resource_guard::parallel_chats();
        let parallel_title =
            crate::i18n::t("Parallel chat processes", "Procesos paralelos entre chats");
        let parallel_row = h_flex().w_full().flex_wrap().items_center().gap_2()
            .child(v_flex().flex_1().min_w(ui_px(148.)).gap_1()
                .child(div().text_size(ui_px(13.)).font_weight(gpui::FontWeight::SEMIBOLD).text_color(fg).child(parallel_title))
                .child(div().text_size(ui_px(13.)).text_color(muted).child(crate::i18n::t(
                    "Run queued commands from two chats at once when resources allow. Each chat keeps its order. Turning this off lets active jobs finish.",
                    "Ejecuta comandos de dos chats a la vez si hay recursos. Cada chat mantiene su orden. Al desactivar la opción, los procesos activos siguen hasta terminar.",
                ))))
            .child(Button::new("parallel-chat-queue").small().tab_stop(true)
                .accessibility_label(parallel_title).toggled(parallel)
                .label(if parallel {
                    crate::i18n::t("On", "Activado")
                } else {
                    crate::i18n::t("Off", "Desactivado")
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if orchestrator_runtime::resource_guard::set_parallel_chats(!parallel).is_err() {
                        this.prompt_opt_notice = Some(crate::i18n::t(
                            "Could not save. Try again.",
                            "No se pudo guardar. Inténtalo de nuevo.",
                        ).into());
                    }
                    cx.notify();
                })));
        let confirmation = v_flex()
            .w_full()
            .gap_1p5()
            .child(
                gpui_kit::component::checkbox::Checkbox::new("confirm-section-delete")
                    .label(crate::i18n::t(
                        "Confirm before deleting tasks and sections",
                        "Confirmar al eliminar tareas y secciones",
                    ))
                    .checked(!self.skip_list_delete_prompt)
                    .on_change(cx.listener(|this, enabled: &bool, _, cx| {
                        this.skip_list_delete_prompt = !*enabled;
                        this.save_workspace_snapshot();
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .text_size(ui_px(13.))
                    .text_color(muted)
                    .child(crate::i18n::t(
                        "Projects, chats and individual exchanges always ask for confirmation.",
                        "Los proyectos, chats e intercambios siempre requieren confirmación.",
                    )),
            );

        v_flex()
            .w_full()
            .gap_6()
            .child(enter_options)
            .child(profile_divider())
            .child(self.render_profile_sounds(cx))
            .child(profile_divider())
            .child(parallel_row)
            .child(profile_divider())
            .child(confirmation)
            .child(profile_divider())
            .child(self.render_privacy_transparency_card(false, cx))
    }
}
