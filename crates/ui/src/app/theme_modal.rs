//! Modal selector de apariencia y paletas (18 presets en 4 grupos + acento monocromo + alto contraste).

use super::*;
use crate::theme::{
    ThemeCategory, ThemePreset, ThemeSpec, hex_rgba, resolve_theme_spec, rgba_with_alpha,
};

impl AgentCockpitApp {
    pub(in crate::app) fn set_theme_preset(
        &mut self,
        preset: ThemePreset,
        monochrome_accent: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_theme_options(preset, monochrome_accent, self.theme_high_contrast, window, cx);
    }

    pub(in crate::app) fn effective_glass_active(&self) -> bool {
        self.theme_glass && !self.game_mode
    }

    pub(in crate::app) fn set_theme_options(
        &mut self,
        preset: ThemePreset,
        monochrome_accent: bool,
        high_contrast: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_theme_full(
            preset,
            monochrome_accent,
            high_contrast,
            self.theme_glass,
            self.theme_glass_opacity_pct,
            window,
            cx,
        );
    }

    pub(in crate::app) fn set_theme_full(
        &mut self,
        preset: ThemePreset,
        monochrome_accent: bool,
        high_contrast: bool,
        glass: bool,
        glass_opacity_pct: u8,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let glass_opacity_pct = crate::theme::clamp_glass_opacity_pct(glass_opacity_pct);
        self.theme_preset = preset;
        self.theme_monochrome_accent = monochrome_accent;
        self.theme_high_contrast = high_contrast;
        self.theme_glass = glass;
        self.theme_glass_opacity_pct = glass_opacity_pct;
        let eff_glass = self.effective_glass_active();
        self.applied_window_glass = Some((eff_glass, glass_opacity_pct));
        crate::theme::apply_theme_preset_full(
            preset,
            monochrome_accent,
            high_contrast,
            eff_glass,
            glass_opacity_pct,
            Some(window),
            cx,
        );
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn toggle_quick_light_dark(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next = if self.theme_preset.is_dark() {
            ThemePreset::PaperLight
        } else {
            ThemePreset::CockpitGraphite
        };
        self.set_theme_preset(next, self.theme_monochrome_accent, window, cx);
    }

    pub(in crate::app) fn render_appearance_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let active_preset = self.theme_preset;
        let mono_now = self.theme_monochrome_accent;
        let hc_now = self.theme_high_contrast;
        let glass_now = self.theme_glass;
        let glass_pct = crate::theme::clamp_glass_opacity_pct(self.theme_glass_opacity_pct);
        let glass_paused_by_game = glass_now && self.game_mode;
        let lang = self.ui_language;
        let active_spec_owned = resolve_theme_spec(active_preset.spec(), mono_now, hc_now);
        let active_spec = &active_spec_owned;
        let is_default = active_preset == ThemePreset::CockpitGraphite
            && !mono_now
            && !hc_now
            && !glass_now;

        let mut section_els: Vec<gpui::AnyElement> = Vec::with_capacity(ThemeCategory::ALL.len());
        for cat in ThemeCategory::ALL {
            let presets = ThemePreset::by_category(cat);
            let mut card_els: Vec<gpui::AnyElement> = Vec::with_capacity(presets.len());
            for preset in presets {
                card_els.push(
                    self.render_palette_card(preset, preset == active_preset, mono_now, hc_now, cx)
                        .into_any_element(),
                );
            }
            section_els.push(
                v_flex()
                    .w_full()
                    .gap_2()
                    .child(
                        h_flex()
                            .items_baseline()
                            .justify_between()
                            .gap_2()
                            .px_0p5()
                            .child(
                                h_flex()
                                    .items_baseline()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(format!("{} ({})", cat.title(), card_els.len())),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(muted)
                                            .child(cat.subtitle()),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .grid()
                            .grid_cols(3)
                            .gap_2p5()
                            .children(card_els),
                    )
                    .into_any_element(),
            );
        }

        v_flex()
            .w_full()
            .gap_4()
            .child(
                // Barra superior: resumen de tema activo + toggle "Acento monocromo" + restaurar base.
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .p_3()
                    .rounded(px(12.))
                    .bg(cx.theme().secondary)
                    .border_1()
                    .border_color(pal.border)
                    .child(
                        v_flex()
                            .gap_0p5()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(active_spec.name),
                                    )
                                    .child(menu_pill_badge(
                                        if active_spec.is_dark { "DARK" } else { "LIGHT" },
                                        false,
                                        false,
                                        pal.is_dark,
                                        fg,
                                        muted,
                                    ))
                                    .child(
                                        div()
                                            .font_family(crate::theme::MONO_FONT)
                                            .text_size(px(10.5))
                                            .text_color(muted)
                                            .child(format!(
                                                "#{:06x} · #{:06x}",
                                                active_spec.bg, active_spec.primary
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child("El cambio se aplica al instante en toda la interfaz y se guarda automáticamente."),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                h_flex()
                                    .id("theme-mono-toggle")
                                    .px_2p5()
                                    .py_1p5()
                                    .rounded(px(9.))
                                    .bg(if mono_now { pal.pill_active_bg } else { pal.pill_bg })
                                    .border_1()
                                    .border_color(if mono_now { cx.theme().primary } else { gpui::rgb_to_hsla(pal.border) })
                                    .items_center()
                                    .gap_2()
                                    .cursor_pointer()
                                    .tooltip(move |w, cx| {
                                        make_wrapped_tooltip(
                                            crate::i18n::tr(
                                                lang,
                                                "Adapts accents, selection, and status colors to a monochrome scale in the active theme's own hue.",
                                                "Adapta acentos, selección y semánticos a una escala monocromática en el matiz propio del tema activo.",
                                            )
                                            .into(),
                                            w,
                                            cx,
                                        )
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.set_theme_preset(
                                            this.theme_preset,
                                            !this.theme_monochrome_accent,
                                            window,
                                            cx,
                                        );
                                    }))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(fg)
                                            .child(crate::i18n::tr(lang, "Monochrome", "Monocromático")),
                                    )
                                    .child(menu_pill_badge(
                                        if mono_now { "ON" } else { "OFF" },
                                        mono_now,
                                        true,
                                        pal.is_dark,
                                        fg,
                                        muted,
                                    )),
                            )
                            .child(
                                h_flex()
                                    .id("theme-hc-toggle")
                                    .px_2p5()
                                    .py_1p5()
                                    .rounded(px(9.))
                                    .bg(if hc_now { pal.pill_active_bg } else { pal.pill_bg })
                                    .border_1()
                                    .border_color(if hc_now { cx.theme().primary } else { gpui::rgb_to_hsla(pal.border) })
                                    .items_center()
                                    .gap_2()
                                    .cursor_pointer()
                                    .tooltip(move |w, cx| {
                                        make_wrapped_tooltip(
                                            crate::i18n::tr(
                                                lang,
                                                "WCAG AAA high contrast adapted to each of the 18 themes' own color hue (dark and light).",
                                                "Alto contraste (WCAG AAA) adaptado al color propio de cada uno de los 18 temas (oscuros y claros).",
                                            )
                                            .into(),
                                            w,
                                            cx,
                                        )
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.set_theme_options(
                                            this.theme_preset,
                                            this.theme_monochrome_accent,
                                            !this.theme_high_contrast,
                                            window,
                                            cx,
                                        );
                                    }))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(fg)
                                            .child(crate::i18n::tr(lang, "High contrast", "Alto contraste")),
                                    )
                                    .child(menu_pill_badge(
                                        if hc_now { "AAA" } else { "OFF" },
                                        hc_now,
                                        true,
                                        pal.is_dark,
                                        fg,
                                        muted,
                                    )),
                            )
                            .child(
                                h_flex()
                                    .id("theme-glass-toggle")
                                    .px_2p5()
                                    .py_1p5()
                                    .rounded(px(9.))
                                    .bg(if glass_now { pal.pill_active_bg } else { pal.pill_bg })
                                    .border_1()
                                    .border_color(if glass_now { cx.theme().primary } else { gpui::rgb_to_hsla(pal.border) })
                                    .items_center()
                                    .gap_2()
                                    .cursor_pointer()
                                    .tooltip(move |w, cx| {
                                        make_wrapped_tooltip(
                                            crate::i18n::tr(
                                                lang,
                                                "Native blurred glass backdrop (Windows Acrylic / macOS Vibrancy) on sidebar and chat while keeping code, diffs, and modals 100% opaque. Auto-paused in Game Mode.",
                                                "Transparencia nativa con blur (Acrylic en Windows / Vibrancy en macOS) en barra lateral y chat, manteniendo código, diffs y modales 100% opacos. Se pausa en Modo Juego.",
                                            )
                                            .into(),
                                            w,
                                            cx,
                                        )
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.set_theme_full(
                                            this.theme_preset,
                                            this.theme_monochrome_accent,
                                            this.theme_high_contrast,
                                            !this.theme_glass,
                                            this.theme_glass_opacity_pct,
                                            window,
                                            cx,
                                        );
                                    }))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(fg)
                                            .child(crate::i18n::tr(lang, "Glass", "Vidrio")),
                                    )
                                    .child(menu_pill_badge(
                                        if glass_paused_by_game {
                                            "JUEGO"
                                        } else if glass_now {
                                            "BLUR"
                                        } else {
                                            "OFF"
                                        },
                                        glass_now && !glass_paused_by_game,
                                        true,
                                        pal.is_dark,
                                        fg,
                                        muted,
                                    )),
                            )
                            .child({
                                let lang_now = self.ui_language;
                                let is_en = lang_now == crate::i18n::UiLanguage::En;
                                h_flex()
                                    .id("theme-lang-toggle")
                                    .px_2p5()
                                    .py_1p5()
                                    .rounded(px(9.))
                                    .bg(if is_en { pal.pill_active_bg } else { pal.pill_bg })
                                    .border_1()
                                    .border_color(if is_en { cx.theme().primary } else { gpui::rgb_to_hsla(pal.border) })
                                    .items_center()
                                    .gap_2()
                                    .cursor_pointer()
                                    .tooltip(move |w, cx| {
                                        make_wrapped_tooltip(
                                            crate::i18n::tr(
                                                lang_now,
                                                "Switch interface language between English (EN) and Spanish (ES).",
                                                "Cambiar idioma de la interfaz entre Español (ES) e Inglés (EN).",
                                            )
                                            .into(),
                                            w,
                                            cx,
                                        )
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.ui_language = this.ui_language.toggle();
                                        this.save_workspace_snapshot();
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(fg)
                                            .child(crate::i18n::tr(lang_now, "Language", "Idioma")),
                                    )
                                    .child(menu_pill_badge(
                                        if is_en { "EN" } else { "ES" },
                                        is_en,
                                        true,
                                        pal.is_dark,
                                        fg,
                                        muted,
                                    ))
                            })
                            .when(!is_default, |row| {
                                row.child(
                                    Button::new("theme-reset-graphite")
                                        .small()
                                        .ghost()
                                        .label("Original")
                                        .tooltip("Volver a Cockpit Graphite (Original)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.set_theme_full(
                                                ThemePreset::CockpitGraphite,
                                                false,
                                                false,
                                                false,
                                                crate::theme::DEFAULT_GLASS_OPACITY_PCT,
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                            }),
                    ),
            )
            .when(glass_now, |col| {
                col.child(
                    h_flex()
                        .w_full()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .px_3()
                        .py_2()
                        .rounded(px(10.))
                        .bg(cx.theme().secondary)
                        .border_1()
                        .border_color(pal.hairline)
                        .child(
                            v_flex()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .child(crate::i18n::tr(
                                            lang,
                                            "Glass opacity (code, diffs & modals stay solid)",
                                            "Opacidad del vidrio (código, diffs y modales quedan sólidos)",
                                        )),
                                )
                                .when(glass_paused_by_game, |v| {
                                    v.child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(pal.warn)
                                            .child(crate::i18n::tr(
                                                lang,
                                                "Paused automatically while Game Mode is ON to save GPU/DWM.",
                                                "Pausado automáticamente mientras Modo Juego está activo para ahorrar GPU/DWM.",
                                            )),
                                    )
                                }),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1p5()
                                .children(
                                    [
                                        (68u8, "68%"),
                                        (75u8, "75%"),
                                        (82u8, "82%"),
                                        (90u8, "90%"),
                                    ]
                                    .into_iter()
                                    .map(|(pct, label)| {
                                        let active = glass_pct == pct;
                                        h_flex()
                                            .id(("theme-glass-pct", pct as usize))
                                            .px_2p5()
                                            .py_1()
                                            .rounded(px(8.))
                                            .cursor_pointer()
                                            .bg(if active { pal.pill_active_bg } else { pal.pill_bg })
                                            .border_1()
                                            .border_color(if active {
                                                cx.theme().primary
                                            } else {
                                                gpui::rgb_to_hsla(pal.hairline)
                                            })
                                            .text_size(px(11.))
                                            .font_weight(if active {
                                                gpui::FontWeight::SEMIBOLD
                                            } else {
                                                gpui::FontWeight::NORMAL
                                            })
                                            .text_color(if active { fg } else { muted })
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.set_theme_full(
                                                    this.theme_preset,
                                                    this.theme_monochrome_accent,
                                                    this.theme_high_contrast,
                                                    true,
                                                    pct,
                                                    window,
                                                    cx,
                                                );
                                            }))
                                            .child(label)
                                    }),
                                ),
                        ),
                )
            })
            .children(section_els)
    }

    fn render_palette_card(
        &self,
        preset: ThemePreset,
        selected: bool,
        mono_now: bool,
        hc_now: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let spec_owned = resolve_theme_spec(preset.spec(), mono_now, hc_now);
        let s = &spec_owned;
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let eff_primary = s.primary;
        let card_border: gpui::Hsla = if selected {
            cx.theme().primary
        } else {
            gpui::rgb_to_hsla(pal.border)
        };

        v_flex()
            .id(("palette-card", preset as usize))
            .w_full()
            .min_w_0()
            .rounded(px(11.))
            .overflow_hidden()
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(card_border)
            .cursor_pointer()
            .hover(|st| st.border_color(cx.theme().primary))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.set_theme_preset(preset, this.theme_monochrome_accent, window, cx);
            }))
            .child(render_mini_cockpit_preview(s, eff_primary))
            .child(
                v_flex()
                    .w_full()
                    .px_2p5()
                    .py_2()
                    .gap_1p5()
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(s.name),
                            )
                            .child(menu_pill_badge(
                                if selected { "Activo" } else { s.tag },
                                selected,
                                selected,
                                pal.is_dark,
                                fg,
                                muted,
                            )),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .children([s.sidebar, s.bg, s.card, eff_primary, s.ok, s.err].into_iter().map(
                                        move |hex| {
                                            div()
                                                .size(px(11.))
                                                .rounded(px(3.))
                                                .bg(hex_rgba(hex))
                                                .border_1()
                                                .border_color(rgba_with_alpha(
                                                    if s.is_dark { 0xffffff } else { 0x000000 },
                                                    0.18,
                                                ))
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .font_family(crate::theme::MONO_FONT)
                                    .text_size(px(9.5))
                                    .text_color(muted)
                                    .child(format!("#{:06x}", s.bg)),
                            ),
                    ),
            )
    }
}

fn render_mini_cockpit_preview(s: &ThemeSpec, eff_primary: u32) -> impl IntoElement {
    let sb = hex_rgba(s.sidebar);
    let sb_bdr = hex_rgba(s.sidebar_border);
    let sb_acc = hex_rgba(s.sidebar_accent);
    let bg = hex_rgba(s.bg);
    let card = hex_rgba(s.card);
    let bdr = hex_rgba(s.border);
    let fg = hex_rgba(s.fg);
    let mut_col = hex_rgba(s.muted);
    let prim = hex_rgba(eff_primary);
    let ok = hex_rgba(s.ok);
    let err = hex_rgba(s.err);

    h_flex()
        .w_full()
        .h(px(76.))
        .bg(bg)
        .border_b_1()
        .border_color(bdr)
        .overflow_hidden()
        .child(
            // Mini sidebar
            v_flex()
                .w(px(58.))
                .h_full()
                .flex_shrink_0()
                .bg(sb)
                .border_r_1()
                .border_color(sb_bdr)
                .p(px(6.))
                .gap(px(4.))
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(4.))
                        .child(div().size(px(6.)).rounded(px(2.)).bg(prim))
                        .child(div().h(px(4.)).w(px(28.)).rounded_full().bg(fg)),
                )
                .child(div().h(px(8.)).w_full().rounded(px(3.)).bg(sb_acc))
                .child(div().h(px(3.5)).w(px(34.)).rounded_full().bg(rgba_with_alpha(s.muted, 0.55)))
                .child(div().h(px(3.5)).w(px(26.)).rounded_full().bg(rgba_with_alpha(s.muted, 0.4))),
        )
        .child(
            // Mini chat canvas + card + composer
            v_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .p(px(6.))
                .justify_between()
                .gap(px(4.))
                .child(
                    // Mini diff card
                    v_flex()
                        .w_full()
                        .rounded(px(5.))
                        .bg(card)
                        .border_1()
                        .border_color(bdr)
                        .px(px(6.))
                        .py(px(4.))
                        .gap(px(3.))
                        .child(
                            h_flex()
                                .justify_between()
                                .items_center()
                                .child(div().h(px(3.5)).w(px(44.)).rounded_full().bg(fg))
                                .child(
                                    h_flex()
                                        .gap(px(3.))
                                        .child(div().text_size(px(7.5)).text_color(ok).child("+42"))
                                        .child(div().text_size(px(7.5)).text_color(err).child("-9")),
                                ),
                        )
                        .child(div().h(px(3.)).w(px(62.)).rounded_full().bg(rgba_with_alpha(s.muted, 0.5))),
                )
                .child(
                    // Mini composer bar
                    h_flex()
                        .w_full()
                        .h(px(18.))
                        .rounded(px(6.))
                        .bg(card)
                        .border_1()
                        .border_color(bdr)
                        .px(px(6.))
                        .items_center()
                        .justify_between()
                        .child(div().h(px(3.)).w(px(36.)).rounded_full().bg(mut_col))
                        .child(
                            h_flex()
                                .items_center()
                                .gap(px(4.))
                                .child(div().size(px(7.)).rounded_full().border_1().border_color(ok))
                                .child(div().size(px(10.)).rounded_full().bg(prim)),
                        ),
                ),
        )
}
