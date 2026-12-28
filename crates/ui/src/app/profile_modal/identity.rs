use super::*;

impl AgentCockpitApp {
    pub(super) fn render_profile_identity(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let (name, _) = &self.profile_initial_values;
        let dirty = self.profile_name_input.read(cx).value().trim() != name.trim();
        v_flex()
            .w_full()
            .gap_4()
            .child(self.render_profile_avatar(cx))
            .child(
                v_flex()
                    .w_full()
                    .max_w(ui_px(380.))
                    .mt_2()
                    .gap_2()
                    .child(
                        div()
                            .text_size(ui_px(13.))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(fg)
                            .child(crate::i18n::t("Display name", "Nombre visible")),
                    )
                    .child(Input::new(&self.profile_name_input)),
            )
            .when(dirty || self.profile_notice.is_some(), |form| {
                form.child(h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child({
                        let notice = self.profile_notice.clone().unwrap_or_default();
                        let is_err = notice.starts_with("Error:")
                            || notice.starts_with("Could not")
                            || notice.starts_with("No se pudo");
                        div()
                            .id("profile-notice-status")
                            .role(if is_err {
                                gpui::accesskit::Role::Alert
                            } else {
                                gpui::accesskit::Role::Status
                            })
                            .aria_live(if is_err {
                                gpui::accesskit::Live::Assertive
                            } else {
                                gpui::accesskit::Live::Polite
                            })
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(if is_err {
                                cx.theme().danger
                            } else {
                                gpui::rgb_to_hsla(pal.ok)
                            })
                            .child(notice)
                    })
                    .when(dirty, |row| row.child(
                        Button::new("profile-save-btn")
                            .tab_stop(true)
                            .small()
                            .ghost()
                            .label(crate::i18n::t("Save changes", "Guardar cambios"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.save_user_profile_from_inputs(cx);
                            })),
                    )))
            })
            .child(div().py_3().child(profile_divider()))
            .child(self.render_cloud_session_card(false, cx))
    }
}
