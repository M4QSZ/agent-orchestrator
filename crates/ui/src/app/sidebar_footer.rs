//! Pie de barra lateral con perfil activo, menú de ajustes y controles rápidos.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_sidebar_footer(&self, is_fullscreen: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let muted = cx.theme().muted_foreground;
        let (identity, subtitle, initial, avatar_path) = self.resolved_user_identity();
        let has_avatar = avatar_path.is_some();

        let bridges_on = self.bridge_state.values().filter(|s| s.enabled).count()
            + self.custom_bridges.iter().filter(|c| c.enabled).count();
        let skills_count = self.skills.len();
        let bug_count = self.bug_logs.len();
        let has_threads = !self.threads.is_empty();
        let vpn_app_on = self.vpn_info.state.is_protected();
        let simple_mode_now = self.simple_mode;
        let pc_ctrl_now = self.pc_control;
        let self_repo = self.cockpit_repo_root.clone();
        let in_self_repo = self_repo
            .as_ref()
            .is_some_and(|r| r == &self.working_dir);
        let view = cx.entity().clone();
        let pal = crate::theme::current_palette();
        let avatar_bg = pal.pill_active_bg;
        let avatar_border = pal.border;
        let avatar_rev = self.avatar_revision as usize;

        let mut full_trigger_style = gpui::StyleRefinement::default();
        full_trigger_style.size.width = Some(gpui::relative(1.).into());

        div()
            .w_full()
            .flex_shrink_0()
            .px_2()
            .py_2()
            .child(
                attach_sidebar_footer_menu(
                    style_menu_popover(
                        Popover::new("sidebar-options-popover")
                            .anchor(Anchor::BottomLeft)
                            .trigger_style(full_trigger_style),
                        is_dark,
                    )
                    .trigger(
                        Button::new("sidebar-account-options-btn")
                            .ghost()
                            .w_full()
                            .h(px(44.))
                            .px_2()
                            .py_1()
                            .rounded_lg()
                            .tooltip(format!("{identity} · {subtitle}\nCuentas, Usos, Equipos, MCP, Skills y VPN"))
                            .child(
                                h_flex()
                                    .w_full()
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
                                                div()
                                                    .flex_shrink_0()
                                                    .size(px(28.))
                                                    .rounded_full()
                                                    .overflow_hidden()
                                                    .bg(avatar_bg)
                                                    .border_1()
                                                    .border_color(avatar_border)
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .when_some(avatar_path.clone(), |box_d, img_path| {
                                                        box_d.child(
                                                            gpui::img(img_path)
                                                                .id(("sb-footer-avatar", avatar_rev))
                                                                .size(px(28.))
                                                                .rounded_full()
                                                                .object_fit(gpui::ObjectFit::Cover),
                                                        )
                                                    })
                                                    .when(!has_avatar, |box_d| {
                                                        box_d.child(
                                                            div()
                                                                .text_xs()
                                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                                .text_color(cx.theme().foreground)
                                                                .child(initial.clone()),
                                                        )
                                                    }),
                                            )
                                            .child(
                                                v_flex()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .child(
                                                        div()
                                                            .truncate()
                                                            .text_xs()
                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                            .text_color(cx.theme().foreground)
                                                            .child(identity.clone()),
                                                    )
                                                    .child(
                                                        div()
                                                            .truncate()
                                                            .text_size(px(10.5))
                                                            .text_color(muted)
                                                            .child(if simple_mode_now {
                                                                "Modo sencillo".to_string()
                                                            } else {
                                                                subtitle.clone()
                                                            }),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        Icon::new(LucideIconName::ChevronUp)
                                            .size(px(12.))
                                            .text_color(gpui::Hsla { alpha: 0.65, ..muted }),
                                    ),
                            ),
                    )
,
                    SidebarFooterMenuCtx {
                        view,
                        menu_scroll: self.sidebar_menu_scroll.clone(),
                        profile_name: identity,
                        profile_subtitle: subtitle,
                        profile_initial: initial,
                        profile_avatar_path: avatar_path,
                        avatar_rev,
                        simple_mode_now,
                        pc_ctrl_now,
                        bridges_on,
                        skills_count,
                        bug_count,
                        has_threads,
                        vpn_app_on,
                        theme_short_name: self.theme_preset.spec().short_name,
                        is_fullscreen,
                        self_repo,
                        in_self_repo,
                    },
                ),
            )
    }
}

/// Tarjeta compacta de perfil e indicador inferior de desplazamiento para el menú del pie lateral.
pub(in crate::app) fn render_footer_menu_chrome_top(
    avatar_rev: usize,
    avatar_path: Option<PathBuf>,
    initial: String,
    name: String,
    subtitle: String,
    dark_now: bool,
    pfg: gpui::Hsla,
    pm: gpui::Hsla,
) -> impl IntoElement {
    let pal = floating_palette(dark_now);
    h_flex()
        .w_full()
        .px_2p5()
        .py_2()
        .rounded(px(10.))
        .bg(pal.pill_bg)
        .border_1()
        .border_color(pal.hairline)
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap_2()
                .child(profile_modal::render_user_avatar_circle(
                    "sb-menu-avatar",
                    avatar_rev,
                    30.,
                    avatar_path,
                    initial,
                    pfg,
                ))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(pfg)
                                .child(name),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(10.))
                                .text_color(pm)
                                .child(subtitle),
                        ),
                ),
        )
        .child(menu_pill_badge("Perfil", false, false, dark_now, pfg, pm))
}

pub(in crate::app) fn render_footer_menu_scroll_hint(
    sep_col: gpui::Rgba,
    pm: gpui::Hsla,
) -> impl IntoElement {
    h_flex()
        .w_full()
        .pt_1()
        .border_t_1()
        .border_color(sep_col)
        .items_center()
        .justify_center()
        .gap_1()
        .child(
            Icon::new(LucideIconName::ChevronDown)
                .size(px(10.5))
                .text_color(gpui::Hsla { alpha: 0.62, ..pm }),
        )
        .child(
            div()
                .text_size(px(10.))
                .text_color(gpui::Hsla { alpha: 0.68, ..pm })
                .child("Desliza para ver más opciones"),
        )
}
