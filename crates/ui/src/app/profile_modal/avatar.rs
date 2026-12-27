use super::*;

impl AgentCockpitApp {
    pub(super) fn render_profile_avatar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let (display, subtitle, initial, avatar_path) = self.resolved_user_identity();
        let has_avatar = avatar_path.is_some();
        h_flex()
            .id("profile-avatar-drop-row")
            .w_full()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_4()
            .drag_over::<ExternalPaths>(|style, _, _, cx| style.border_color(cx.theme().primary))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                if let Some(src) = paths.0.first().cloned() {
                    this.import_profile_avatar_path(src, cx);
                }
            }))
            .child(
                h_flex()
                    .flex_1()
                    .min_w(ui_px(180.))
                    .items_center()
                    .gap_3p5()
                    .child(
                        div()
                            .id("profile-avatar-lg-click")
                            .cursor_pointer()
                            .rounded_full()
                            .hover(|s| s.opacity(0.86))
                            .tooltip(|w, cx| {
                                make_wrapped_tooltip(
                                    crate::i18n::t(
                                        "Click or drop an image to change your photo",
                                        "Haz clic o arrastra una imagen para cambiar tu foto",
                                    )
                                    .into(),
                                    w,
                                    cx,
                                )
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pick_profile_avatar(cx);
                            }))
                            .child(render_user_avatar_circle(
                                "profile-avatar-lg",
                                self.avatar_revision as usize,
                                66.,
                                avatar_path,
                                initial,
                                fg,
                            )),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1p5()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(ui_px(15.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(display),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(ui_px(13.))
                                    .text_color(muted)
                                    .child(subtitle),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_1p5()
                    .child(
                        Button::new("profile-pick-avatar")
                            .small()
                            .outline()
                            .label(if has_avatar {
                                crate::i18n::t("Change photo", "Cambiar foto")
                            } else {
                                crate::i18n::t("Choose photo", "Elegir foto")
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pick_profile_avatar(cx);
                            })),
                    )
                    .when(has_avatar, |row| {
                        row.child(
                            Button::new("profile-remove-avatar")
                                .small()
                                .ghost()
                                .label(crate::i18n::t("Remove", "Quitar"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Err(error) =
                                        user_profile::remove_avatar_image(&mut this.user_profile)
                                    {
                                        let label = crate::i18n::t(
                                            "Could not remove photo.",
                                            "No se pudo quitar la foto.",
                                        );
                                        this.profile_notice = Some(format!("{label} {error}"));
                                        cx.notify();
                                        return;
                                    }
                                    this.avatar_revision = this.avatar_revision.wrapping_add(1);
                                    this.profile_notice = Some(
                                        crate::i18n::t("Photo removed.", "Foto eliminada.").into(),
                                    );
                                    cx.notify();
                                })),
                        )
                    }),
            )
    }
}
