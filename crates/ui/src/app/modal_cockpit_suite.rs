//! Modal "Cockpit Suite" en "IA y herramientas" con el diseño limpio en tarjetas de MCP.

use orchestrator_runtime::{
    mcp_server::{
        suite_launcher::{SuiteAppStatus, detect_app_status, launch_suite_app},
        suite_live::discover_live_app_names_fast,
    },
    suite_prefs::{SuiteAppLivePrefs, read_suite_live_config, save_suite_live_config},
};

use super::*;
use crate::readability::ui_px;

const SUITE_CARDS: [(&str, &str, LucideIconName, &str, &str); 4] = [
    ("inertia", "Inertia", LucideIconName::Zap, "3D Engine & DSL", "Motor 3D y DSL"),
    ("orbit", "Orbit", LucideIconName::Monitor, "Video & Timeline", "Video y Línea de tiempo"),
    ("tess", "Tess", LucideIconName::SlidersHorizontal, "CAD & Vector Studio", "CAD y Estudio Vectorial"),
    ("kepler", "Kepler", LucideIconName::Gauge, "Data & Analytics", "Datos y Analítica"),
];

fn toggle_suite_pref(app_id: &str, update: impl FnOnce(&mut SuiteAppLivePrefs)) {
    let mut cfg = read_suite_live_config();
    let mut prefs = cfg.prefs_for(app_id);
    update(&mut prefs);
    cfg.set_for(app_id, prefs);
    let _ = save_suite_live_config(&cfg);
}

impl AgentCockpitApp {
    pub(in crate::app) fn open_cockpit_suite_modal(&mut self, cx: &mut Context<Self>) {
        self.cockpit_suite_notice = None;
        self.modal_standalone = false;
        self.active_modal = Some(ActiveModal::CockpitSuite);
        cx.notify();
    }

    pub(in crate::app) fn render_cockpit_suite_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let surface = modal_surface_bg(is_dark);
        let icon_well_bg = if is_dark { rgba(0xffffff0a) } else { rgba(0x00000005) };
        let cfg = read_suite_live_config();
        let live_apps = discover_live_app_names_fast();

        let cards = SUITE_CARDS.into_iter().enumerate().map(|(ix, (id, name, icon, desc_en, desc_es))| {
            let prefs = cfg.prefs_for(id);
            let (badge_lbl, is_live) = match detect_app_status(id, &live_apps) {
                SuiteAppStatus::Live => (crate::i18n::tr(lang, "Live", "En vivo"), true),
                SuiteAppStatus::Installed(_) => (crate::i18n::tr(lang, "Installed", "Instalada"), false),
                SuiteAppStatus::NotDetected => (crate::i18n::tr(lang, "Not detected", "No detectada"), false),
            };
            let switch_row = |key: &'static str, lbl_en: &'static str, lbl_es: &'static str, on: bool, f: fn(&mut SuiteAppLivePrefs)| {
                h_flex()
                    .w_full().items_center().justify_between().gap_2()
                    .child(div().text_size(ui_px(11.5)).text_color(muted).child(crate::i18n::tr(lang, lbl_en, lbl_es)))
                    .child(
                        settings_switch((key, ix), on, name, is_dark)
                            .on_click(cx.listener(move |_, _, _, cx| {
                                toggle_suite_pref(id, f);
                                cx.notify();
                            })),
                    )
            };

            settings_select_card(("suite-card", ix), prefs.show_live_window, is_dark)
                .flex().flex_col().p_3().gap_2p5().justify_between()
                .child(
                    h_flex()
                        .w_full().items_center().justify_between().gap_2()
                        .child(
                            h_flex().items_center().gap_2()
                                .child(
                                    div().size(ui_px(28.)).rounded(crate::theme::radius::control())
                                        .bg(icon_well_bg).flex().items_center().justify_center()
                                        .child(Icon::new(icon).size(ui_px(14.)).text_color(fg)),
                                )
                                .child(
                                    v_flex().gap(ui_px(1.))
                                        .child(div().text_xs().font_weight(gpui::FontWeight::SEMIBOLD).text_color(fg).child(name))
                                        .child(div().text_size(ui_px(10.5)).text_color(muted).child(crate::i18n::tr(lang, desc_en, desc_es))),
                                ),
                        )
                        .child(menu_pill_badge(badge_lbl, is_live, false, is_dark, fg, muted)),
                )
                .child(
                    v_flex().w_full().gap_1p5().pt_1p5().border_t_1().border_color(pal.hairline)
                        .child(switch_row("suite-live", "Show live window (WOW Effect)", "Mostrar ventana en vivo (Efecto WOW)", prefs.show_live_window, |p| p.show_live_window = !p.show_live_window))
                        .child(switch_row("suite-wow", "Step-by-step animation", "Animación paso a paso", prefs.wow_step_animation, |p| p.wow_step_animation = !p.wow_step_animation))
                        .child(switch_row("suite-idle", "Idle GPU power saving", "Ahorro GPU en reposo", prefs.idle_low_power, |p| p.idle_low_power = !p.idle_low_power)),
                )
                .child(
                    h_flex().w_full().justify_end().pt_1()
                        .child(
                            settings_soft_button(("suite-open", ix), crate::i18n::tr(lang, "Test / Open", "Probar / Abrir"), is_dark, fg)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.cockpit_suite_notice = Some(match launch_suite_app(id) {
                                        Ok(bin) => format!("{} ({})", crate::i18n::tr(lang, "Launched", "Iniciada"), bin.display()),
                                        Err(e) => e,
                                    });
                                    cx.notify();
                                })),
                        ),
                )
        });

        v_flex()
            .w_full().gap_3()
            .child(
                h_flex()
                    .w_full().items_center().gap_2().px_3().py_2()
                    .rounded(crate::theme::radius::control())
                    .bg(surface).border_1().border_color(pal.hairline)
                    .child(Icon::new(LucideIconName::Sparkles).size(ui_px(13.)).text_color(muted))
                    .child(div().flex_1().text_size(ui_px(11.5)).text_color(muted).child(crate::i18n::tr(
                        lang,
                        "0 extra tokens (local execution): the AI sends the same DSL once; step-by-step animation runs locally in Rust.",
                        "0 tokens extra (ejecución local): la IA envía el mismo DSL en 1 llamada; la animación ocurre localmente en Rust.",
                    ))),
            )
            .child(modal_section_label(crate::i18n::tr(lang, "NATIVE SUITE APPS", "APPS NATIVAS DE LA SUITE"), muted))
            .child(div().grid().grid_cols(2).gap_2p5().children(cards))
            .when_some(self.cockpit_suite_notice.clone(), |col, note| {
                col.child(div().text_size(ui_px(11.)).text_color(muted).child(note))
            })
    }
}
