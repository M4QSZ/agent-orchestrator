use super::*;

impl AgentCockpitApp {
    pub(super) fn render_profile_preferences(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = crate::theme::current_palette().is_dark;
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let newline_on_enter = self.enter_starts_new_line;
        let mod_key = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" };
        let send_label = crate::i18n::t("Send", "Enviar");
        let newline_label = crate::i18n::t("New line", "Nueva línea");
        let enter_sub: SharedString = if crate::i18n::current() == crate::i18n::UiLanguage::En {
            format!("{mod_key}+Enter sends").into()
        } else {
            format!("{mod_key}+Enter envía").into()
        };
        let enter_row = settings_row(
            crate::i18n::t("Enter key", "Tecla Enter"),
            Some(enter_sub),
            settings_segmented_shell(is_dark)
                .child(
                    settings_segment(
                        "pref-enter-send",
                        !newline_on_enter,
                        send_label,
                        is_dark,
                        fg,
                        muted,
                    )
                    .child(send_label)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_enter_starts_new_line(false, cx);
                    })),
                )
                .child(
                    settings_segment(
                        "pref-enter-newline",
                        newline_on_enter,
                        newline_label,
                        is_dark,
                        fg,
                        muted,
                    )
                    .child(newline_label)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_enter_starts_new_line(true, cx);
                    })),
                )
                .into_any_element(),
            fg,
            muted,
        );

        let parallel = orchestrator_runtime::resource_guard::parallel_chats();
        let parallel_title =
            crate::i18n::t("Parallel chat processes", "Procesos paralelos entre chats");
        let parallel_row = settings_row(
            parallel_title,
            Some(
                crate::i18n::t(
                    "Run queued commands from two chats at once",
                    "Ejecuta comandos en cola de dos chats a la vez",
                )
                .into(),
            ),
            settings_switch("parallel-chat-queue", parallel, parallel_title, is_dark)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if orchestrator_runtime::resource_guard::set_parallel_chats(!parallel).is_err() {
                        this.prompt_opt_notice = Some(
                            crate::i18n::t(
                                "Could not save. Try again.",
                                "No se pudo guardar. Inténtalo de nuevo.",
                            )
                            .into(),
                        );
                    }
                    cx.notify();
                }))
                .into_any_element(),
            fg,
            muted,
        );

        let confirm_title = crate::i18n::t("Confirm before deleting", "Confirmar al eliminar");
        let confirm_row = settings_row(
            confirm_title,
            Some(
                crate::i18n::t(
                    "Ask before deleting tasks and sections",
                    "Preguntar antes de eliminar tareas y secciones",
                )
                .into(),
            ),
            settings_switch(
                "confirm-section-delete",
                !self.skip_list_delete_prompt,
                confirm_title,
                is_dark,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.skip_list_delete_prompt = !this.skip_list_delete_prompt;
                this.save_workspace_snapshot();
                cx.notify();
            }))
            .into_any_element(),
            fg,
            muted,
        );

        v_flex()
            .w_full()
            .gap_3()
            .child(enter_row)
            .child(profile_divider())
            .child(self.render_profile_sounds(cx))
            .child(profile_divider())
            .child(parallel_row)
            .child(profile_divider())
            .child(confirm_row)
            .child(profile_divider())
            .child(self.render_privacy_transparency_card(false, cx))
    }
}
