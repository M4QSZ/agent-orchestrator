//! Pie de barra lateral con perfil activo, menú de ajustes y controles rápidos.

use crate::readability::ui_px;
use super::*;
use crate::theme::controls::{ACTION_SIZE, BODY_INSET, CAPTION, label_gap};

impl AgentCockpitApp {
    pub(in crate::app) fn render_sidebar_footer(&self, _is_fullscreen: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let is_dark = cx.theme().is_dark();
        let (identity, subtitle, initial, avatar_path) = self.resolved_user_identity();
        let has_avatar = avatar_path.is_some();
        let simple_mode_now = self.simple_mode;
        let pal = crate::theme::current_palette();
        let avatar_bg = pal.pill_active_bg;
        let avatar_border = pal.border;
        let avatar_rev = self.avatar_revision as usize;

        let row_hover_bg = pal.row_hover;
        let tip_text = format!(
            "{identity} · {subtitle}\n{}",
            crate::i18n::t(
                "Accounts, Usage, Devices, MCP, Skills & VPN",
                "Cuentas, Usos, Equipos, MCP, Skills y VPN",
            )
        );
        let lang_now = self.ui_language;
        let lang_code = if lang_now == crate::i18n::UiLanguage::En { "EN" } else { "ES" };
        let lang_tip = crate::i18n::tr(
            lang_now,
            "Switch language (EN / ES)",
            "Cambiar idioma (ES / EN)",
        );
        h_flex()
            .w_full()
            .flex_shrink_0()
            .px(ui_px(BODY_INSET))
            .py_2()
            .items_center()
            .gap_1p5()
            .child(
                h_flex()
                    .id("sidebar-account-options-btn")
                    .map(|b| cockpit_button::keyboard_button(b, crate::i18n::t("Profile and account", "Perfil y cuenta")))
                    .child(crate::pet_surfaces::edge("sidebar-account-options-btn"))
                    .flex_1()
                    .min_w_0()
                    .h(ui_px(46.))
                    .pl(ui_px(crate::theme::controls::PILL_ACTION_PAD))
                    .pr_2p5()
                    .py_1()
                    .rounded_full()
                    .bg(pal.pill_bg)
                    .border_1()
                    .border_color(pal.hairline)
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover_bg))
                    .tooltip(move |w, cx| make_wrapped_tooltip(tip_text.clone(), w, cx))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.sidebar_menu_open = false;
                        this.open_profile_modal(window, cx);
                    }))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(ui_px(label_gap(28.)))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .size(ui_px(28.))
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
                                            crate::thumb_cache::thumbnail_img(img_path, 48.0)
                                                .id(("sb-footer-avatar", avatar_rev))
                                                .size(ui_px(28.))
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
                                        h_flex()
                                            .min_w_0()
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(cx.theme().foreground)
                                                    .child(identity.clone()),
                                            )
                                            .child(render_byok_badge(true, is_dark, muted)),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(ui_px(10.5))
                                            .text_color(muted)
                                            .child(if simple_mode_now {
                                                crate::i18n::t("Simple mode", "Modo sencillo").to_string()
                                            } else {
                                                subtitle.clone()
                                            }),
                                    ),
                            ),
                    )
                    .child(
                        Icon::new(LucideIconName::ChevronRight)
                            .size(ui_px(12.))
                            .text_color(gpui::Hsla { alpha: 0.65, ..muted }),
                    ),
            )
            .child(
                cockpit_button::keyboard_button(
                    h_flex().id("sidebar-footer-lang-btn"),
                    lang_tip,
                )
                .flex_shrink_0()
                .h(ui_px(32.))
                .px_2p5()
                .rounded_full()
                .bg(pal.pill_bg)
                .border_1()
                .border_color(pal.hairline)
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(row_hover_bg))
                .tooltip(move |w, cx| make_wrapped_tooltip(lang_tip.to_string(), w, cx))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.toggle_ui_language(window, cx);
                }))
                .child(
                    div()
                        .text_size(ui_px(11.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(cx.theme().foreground)
                        .child(lang_code),
                ),
            )
    }
}

/// Etiqueta limpia Open Source BYOK mostrada junto al nombre (sin niveles comerciales SaaS).
pub(in crate::app) fn render_byok_badge(
    compact: bool,
    dark_now: bool,
    muted: gpui::Hsla,
) -> impl IntoElement {
    let pal = floating_palette(dark_now);
    let label = if compact { "BYOK" } else { "Open Source · BYOK" };
    div()
        .flex_shrink_0()
        .px_1p5()
        .min_h(ui_px(ACTION_SIZE))
        .line_height(ui_px(14.))
        .flex().items_center().justify_center()
        .rounded_full()
        .bg(gpui::rgb_to_hsla(pal.pill_bg))
        .border_1()
        .border_color(gpui::rgb_to_hsla(pal.hairline))
        .text_size(ui_px(CAPTION))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(muted)
        .child(label)
}

/// Tarjeta compacta de perfil e indicador inferior de desplazamiento para el menú del pie lateral.
pub(in crate::app) fn render_footer_menu_chrome_top(
    avatar_id: &'static str,
    avatar_rev: usize,
    avatar_path: Option<PathBuf>,
    initial: String,
    name: String,
    subtitle: String,
    active: bool,
    dark_now: bool,
    pfg: gpui::Hsla,
    pm: gpui::Hsla,
) -> impl IntoElement {
    let pal = floating_palette(dark_now);
    h_flex()
        .w_full()
        .px_3()
        .py_2()
        .rounded_full()
        .bg(if active { pal.row_active } else { pal.pill_bg })
        .border_1()
        .border_color(if active {
            pal.row_active_border
        } else {
            pal.hairline
        })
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
                    avatar_id,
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
                            h_flex()
                                .min_w_0()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(pfg)
                                        .child(name),
                                )
                                .child(render_byok_badge(true, dark_now, pm)),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(ui_px(10.))
                                .text_color(pm)
                                .child(subtitle),
                        ),
                ),
        )
        .child(menu_pill_badge(
            crate::i18n::t("Profile", "Perfil"),
            false,
            false,
            dark_now,
            pfg,
            pm,
        ))
}
