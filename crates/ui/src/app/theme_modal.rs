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
        self.applied_glass_fullscreen = None;
        self.applied_glass_layout = None;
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

    pub(in crate::app) fn toggle_ui_language(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ui_language = self.ui_language.toggle();
        crate::i18n::set_current(self.ui_language);
        let mod_key = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl+" };
        let quick_ph = match self.ui_language {
            crate::i18n::UiLanguage::En => {
                format!("Search all chats, prompts, and replies ({mod_key}F)…")
            }
            crate::i18n::UiLanguage::Es => {
                format!("Buscar en todos los chats, prompts y respuestas ({mod_key}F)…")
            }
        };
        let palette_ph = match self.ui_language {
            crate::i18n::UiLanguage::En => {
                format!("Type a command or chat name ({mod_key}K)…")
            }
            crate::i18n::UiLanguage::Es => {
                format!("Escribe un comando o nombre de chat ({mod_key}K)…")
            }
        };
        let prompt_ph = crate::i18n::tr(self.ui_language, "Write a message…", "Escribe un mensaje…");
        let pin_ph = crate::i18n::tr(
            self.ui_language,
            "E.g. Use realistic materials, never low poly",
            "Ej. Usar materiales realistas, nunca low poly",
        );
        self.quick_search_input.update(cx, |s, cx| {
            s.set_placeholder(quick_ph, window, cx);
        });
        self.palette_input.update(cx, |s, cx| {
            s.set_placeholder(palette_ph, window, cx);
        });
        self.prompt_input.update(cx, |s, cx| {
            s.set_placeholder(prompt_ph, window, cx);
        });
        self.pin_rule_input.update(cx, |s, cx| {
            s.set_placeholder(pin_ph, window, cx);
        });
        self.save_workspace_snapshot();
        cx.notify();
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
                    .rounded(crate::theme::radius::surface()).rounded_smoothing_ios()
                    .bg(modal_surface_bg(pal.is_dark))
                    .border_1()
                    .border_color(pal.hairline)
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
                                        if active_spec.is_dark {
                                            crate::i18n::tr(lang, "DARK", "OSCURO")
                                        } else {
                                            crate::i18n::tr(lang, "LIGHT", "CLARO")
                                        },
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
                                    .child(crate::i18n::tr(
                                        lang,
                                        "Changes apply instantly across the entire interface and save automatically.",
                                        "El cambio se aplica al instante en toda la interfaz y se guarda automáticamente.",
                                    )),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(
                                h_flex()
                                    .id("theme-mono-toggle")
                                    .px_3()
                                    .py_1p5()
                                    .rounded_full()
                                    .bg(if mono_now { pal.pill_active_bg } else { pal.pill_bg })
                                    .border_1()
                                    .border_color(if mono_now { cx.theme().primary } else { gpui::rgb_to_hsla(pal.hairline) })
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
                                    .px_3()
                                    .py_1p5()
                                    .rounded_full()
                                    .bg(if hc_now { pal.pill_active_bg } else { pal.pill_bg })
                                    .border_1()
                                    .border_color(if hc_now { cx.theme().primary } else { gpui::rgb_to_hsla(pal.hairline) })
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
                                    .px_3()
                                    .py_1p5()
                                    .rounded_full()
                                    .bg(if glass_now { pal.pill_active_bg } else { pal.pill_bg })
                                    .border_1()
                                    .border_color(if glass_now { cx.theme().primary } else { gpui::rgb_to_hsla(pal.hairline) })
                                    .items_center()
                                    .gap_2()
                                    .cursor_pointer()
                                    .tooltip(move |w, cx| {
                                        make_wrapped_tooltip(
                                            crate::i18n::tr(
                                                lang,
                                                "Native blur on the sidebar and chat, with subtle translucency in the composer, menus, and response activity. Pauses in Game Mode.",
                                                "Desenfoque nativo en la barra lateral y el chat, con transparencia suave en el cuadro de texto, los menús y la actividad de la respuesta. Se pausa en Modo Juego.",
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
                                            crate::i18n::tr(lang, "GAME", "JUEGO")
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
                                    .px_3()
                                    .py_1p5()
                                    .rounded_full()
                                    .bg(if is_en { pal.pill_active_bg } else { pal.pill_bg })
                                    .border_1()
                                    .border_color(if is_en { cx.theme().primary } else { gpui::rgb_to_hsla(pal.hairline) })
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
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_ui_language(window, cx);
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
                                        .tooltip(crate::i18n::tr(
                                            lang,
                                            "Reset to Cockpit Graphite (Original)",
                                            "Volver a Cockpit Graphite (Original)",
                                        ))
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
                let snapped_pct = (((glass_pct as u16 + 5) / 10) * 10).clamp(20, 90) as u8;
                let frac = ((f32::from(snapped_pct) - 20.0) / 70.0).clamp(0.0, 1.0);
                let stage_label = if snapped_pct <= 30 {
                    crate::i18n::tr(lang, "Clear", "Claro")
                } else if snapped_pct >= 70 {
                    crate::i18n::tr(lang, "Tinted", "Tintado")
                } else {
                    crate::i18n::tr(lang, "Balanced", "Equilibrado")
                };
                let has_tahoe_glass = crate::macos_glass::has_native_liquid_glass();
                let track_inactive = gpui::Hsla { alpha: 0.24, ..muted };
                let tick_col = gpui::Hsla { alpha: 0.42, ..muted };
                let thumb_bg = if pal.is_dark {
                    gpui::hsla(0.0, 0.0, 0.96, 0.95)
                } else {
                    gpui::hsla(0.0, 0.0, 1.0, 0.98)
                };
                let thumb_border = if pal.is_dark {
                    gpui::hsla(0.0, 0.0, 1.0, 0.35)
                } else {
                    gpui::hsla(0.0, 0.0, 0.0, 0.16)
                };
                let icon_outline = gpui::Hsla { alpha: 0.78, ..fg };
                let icon_tinted_fill = gpui::Hsla { alpha: 0.72, ..fg };
                let icon_clear_fill = gpui::Hsla { alpha: 0.14, ..fg };

                col.child(
                    v_flex()
                        .w_full()
                        .gap_2()
                        .px_3p5()
                        .py_2p5()
                        .rounded(crate::theme::radius::surface()).rounded_smoothing_ios()
                        .bg(modal_surface_bg(pal.is_dark))
                        .border_1()
                        .border_color(pal.hairline)
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .child("Liquid Glass"),
                                        )
                                        .when(has_tahoe_glass, |row| {
                                            row.child(
                                                div()
                                                    .px_1p5()
                                                    .py(px(1.))
                                                    .rounded_full()
                                                    .bg(pal.pill_active_bg)
                                                    .border_1()
                                                    .border_color(pal.glass_border())
                                                    .text_size(px(9.5))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(cx.theme().primary)
                                                    .child(crate::i18n::tr(
                                                        lang,
                                                        "Tahoe Native",
                                                        "Nativo Tahoe",
                                                    )),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py(px(2.))
                                        .rounded_full()
                                        .bg(pal.pill_bg)
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .text_size(px(10.5))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .child(format!("{stage_label} · {snapped_pct}%")),
                                ),
                        )
                        // Apple-style Liquid Glass slider pill: Clear <-> Tinted
                        .child(
                            h_flex()
                                .w_full()
                                .h(px(38.))
                                .px_3()
                                .gap_3()
                                .items_center()
                                .rounded_full()
                                .bg(pal.pill_bg)
                                .border_1()
                                .border_color(pal.hairline)
                                // Left button: Clear (20%)
                                .child(
                                    h_flex()
                                        .id("theme-glass-clear-btn")
                                        .flex_shrink_0()
                                        .items_center()
                                        .gap_1p5()
                                        .cursor_pointer()
                                        .tooltip(move |w, cx| {
                                            make_wrapped_tooltip(
                                                crate::i18n::tr(lang, "Clear (20%)", "Claro (20%)").into(),
                                                w,
                                                cx,
                                            )
                                        })
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.set_theme_full(
                                                this.theme_preset,
                                                this.theme_monochrome_accent,
                                                this.theme_high_contrast,
                                                true,
                                                20,
                                                window,
                                                cx,
                                            );
                                        }))
                                        .child(
                                            div()
                                                .relative()
                                                .w(px(17.))
                                                .h(px(15.))
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .left(px(0.))
                                                        .top(px(0.))
                                                        .w(px(11.))
                                                        .h(px(10.))
                                                        .rounded(crate::theme::radius::micro())
                                                        .border_1()
                                                        .border_color(icon_outline),
                                                )
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .left(px(5.))
                                                        .top(px(4.))
                                                        .w(px(11.))
                                                        .h(px(10.))
                                                        .rounded(crate::theme::radius::micro())
                                                        .bg(icon_clear_fill)
                                                        .border_1()
                                                        .border_color(icon_outline),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(if snapped_pct <= 30 { fg } else { muted })
                                                .child(crate::i18n::tr(lang, "Clear", "Claro")),
                                        ),
                                )
                                // Center interactive track (click or drag smoothly 20%..=90%)
                                .child(
                                    div()
                                        .id("theme-glass-slider-track")
                                        .relative()
                                        .flex_1()
                                        .h(px(28.))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        // Track rail + active fill + tick marks
                                        .child(
                                            div()
                                                .relative()
                                                .w_full()
                                                .h(px(5.))
                                                .mx(px(14.))
                                                .rounded_full()
                                                .bg(track_inactive)
                                                .overflow_hidden()
                                                .child(
                                                    div()
                                                        .h_full()
                                                        .w(gpui::relative(frac))
                                                        .rounded_full()
                                                        .bg(cx.theme().primary),
                                                ),
                                        )
                                        // Subtle tick dots below the rail (10% increments: 20%..=90%)
                                        .child(
                                            h_flex()
                                                .absolute()
                                                .left(px(14.))
                                                .right(px(14.))
                                                .bottom(px(2.))
                                                .justify_between()
                                                .items_center()
                                                .children((20u8..=90u8).step_by(10).map(|pct| {
                                                    div()
                                                        .size(px(3.))
                                                        .rounded_full()
                                                        .bg(if snapped_pct == pct {
                                                            cx.theme().primary
                                                        } else {
                                                            tick_col
                                                        })
                                                })),
                                        )
                                        // Glossy pill thumb positioned along the padded rail
                                        .child(
                                            div()
                                                .absolute()
                                                .left(px(14.))
                                                .right(px(14.))
                                                .top_0()
                                                .bottom_0()
                                                .flex()
                                                .items_center()
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .top(px(5.))
                                                        .left(gpui::relative(frac))
                                                        .ml(px(-15.))
                                                        .w(px(30.))
                                                        .h(px(18.))
                                                        .rounded_full()
                                                        .bg(thumb_bg)
                                                        .border_1()
                                                        .border_color(thumb_border),
                                                ),
                                        )
                                        // 8 crisp 10% hit-segments (20..=90 step 10) aligned with the padded rail
                                        .child(
                                            h_flex()
                                                .absolute()
                                                .top_0()
                                                .bottom_0()
                                                .left(px(14.))
                                                .right(px(14.))
                                                .children((20u8..=90u8).step_by(10).map(|pct| {
                                                    div()
                                                        .id(("theme-glass-seg", pct as usize))
                                                        .flex_1()
                                                        .h_full()
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(move |this, _, window, cx| {
                                                                if this.theme_glass_opacity_pct != pct {
                                                                    this.set_theme_full(
                                                                        this.theme_preset,
                                                                        this.theme_monochrome_accent,
                                                                        this.theme_high_contrast,
                                                                        true,
                                                                        pct,
                                                                        window,
                                                                        cx,
                                                                    );
                                                                }
                                                            }),
                                                        )
                                                        .on_mouse_move(cx.listener(
                                                            move |this, ev: &gpui::MouseMoveEvent, window, cx| {
                                                                if ev.pressed_button == Some(MouseButton::Left)
                                                                    && this.theme_glass_opacity_pct != pct
                                                                {
                                                                    this.set_theme_full(
                                                                        this.theme_preset,
                                                                        this.theme_monochrome_accent,
                                                                        this.theme_high_contrast,
                                                                        true,
                                                                        pct,
                                                                        window,
                                                                        cx,
                                                                    );
                                                                }
                                                            },
                                                        ))
                                                })),
                                        ),
                                )
                                // Right button: Tinted (90%)
                                .child(
                                    h_flex()
                                        .id("theme-glass-tinted-btn")
                                        .flex_shrink_0()
                                        .items_center()
                                        .gap_1p5()
                                        .cursor_pointer()
                                        .tooltip(move |w, cx| {
                                            make_wrapped_tooltip(
                                                crate::i18n::tr(lang, "Tinted (90%)", "Tintado (90%)").into(),
                                                w,
                                                cx,
                                            )
                                        })
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.set_theme_full(
                                                this.theme_preset,
                                                this.theme_monochrome_accent,
                                                this.theme_high_contrast,
                                                true,
                                                90,
                                                window,
                                                cx,
                                            );
                                        }))
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(if snapped_pct >= 70 { fg } else { muted })
                                                .child(crate::i18n::tr(lang, "Tinted", "Tintado")),
                                        )
                                        .child(
                                            div()
                                                .relative()
                                                .w(px(17.))
                                                .h(px(15.))
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .left(px(0.))
                                                        .top(px(0.))
                                                        .w(px(11.))
                                                        .h(px(10.))
                                                        .rounded(crate::theme::radius::micro())
                                                        .border_1()
                                                        .border_color(icon_outline),
                                                )
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .left(px(5.))
                                                        .top(px(4.))
                                                        .w(px(11.))
                                                        .h(px(10.))
                                                        .rounded(crate::theme::radius::micro())
                                                        .bg(icon_tinted_fill)
                                                        .border_1()
                                                        .border_color(icon_outline),
                                                ),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(muted)
                                .child(crate::i18n::tr(
                                    lang,
                                    "Clear is more transparent and tinted increases opacity, adding contrast to content and controls.",
                                    "Claro es más transparente y tintado aumenta la opacidad, añadiendo contraste al contenido y controles.",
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
        let lang = self.ui_language;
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
            .rounded(crate::theme::radius::control())
            .overflow_hidden()
            .bg(modal_surface_bg(pal.is_dark))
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
                                if selected {
                                    crate::i18n::tr(lang, "Active", "Activo")
                                } else {
                                    s.localized_tag(lang)
                                },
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
                                                .rounded(crate::theme::radius::micro())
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
                        .child(div().size(px(6.)).rounded(crate::theme::radius::micro()).bg(prim))
                        .child(div().h(px(4.)).w(px(28.)).rounded_full().bg(fg)),
                )
                .child(div().h(px(8.)).w_full().rounded(crate::theme::radius::micro()).bg(sb_acc))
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
                        .rounded(crate::theme::radius::compact())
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
                        .rounded(crate::theme::radius::compact())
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
