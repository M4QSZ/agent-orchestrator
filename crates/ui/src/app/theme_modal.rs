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
        self.apply_theme_state(
            preset,
            monochrome_accent,
            high_contrast,
            glass,
            glass_opacity_pct,
            true,
            window,
            cx,
        );
    }

    pub(in crate::app) fn preview_glass_opacity(
        &mut self,
        glass_opacity_pct: u8,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.apply_theme_state(
            self.theme_preset,
            self.theme_monochrome_accent,
            self.theme_high_contrast,
            true,
            glass_opacity_pct,
            false,
            window,
            cx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_theme_state(
        &mut self,
        preset: ThemePreset,
        monochrome_accent: bool,
        high_contrast: bool,
        glass: bool,
        glass_opacity_pct: u8,
        persist: bool,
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
        if persist {
            self.save_workspace_snapshot();
        }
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

    pub(in crate::app) fn task_placeholders(lang: crate::i18n::UiLanguage) -> [&'static str; 3] {
        use crate::i18n::tr;
        [
            tr(lang, "Add a task…", "Añade una tarea…"),
            tr(lang, "Add a project task or chat subtask…", "Añade una tarea de proyecto o una subtarea del chat…"),
            tr(lang, "Add a subtask to this chat…", "Añade una subtarea a este chat…"),
        ]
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
                format!("Find a command, project, chat or assistant ({mod_key}K)…")
            }
            crate::i18n::UiLanguage::Es => {
                format!("Busca un comando, proyecto, chat o asistente ({mod_key}K)…")
            }
        };
        let prompt_ph = crate::i18n::tr(self.ui_language, "Write a message…", "Escribe un mensaje…");
        let pin_ph = crate::i18n::tr(
            self.ui_language,
            "E.g. Use realistic materials, never low poly",
            "Ej. Usar materiales realistas, nunca low poly",
        );
        let task_fields = [&self.todo_title_input, &self.project_hub_todo_input, &self.chat_todo_input];
        for (field, hint) in task_fields.into_iter().zip(Self::task_placeholders(self.ui_language)) {
            field.update(cx, |s, cx| s.set_placeholder(hint, window, cx));
        }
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
                const STOPS: [u8; 9] = [55, 60, 65, 70, 75, 80, 85, 90, 95];
                let min_pct = crate::theme::MIN_GLASS_OPACITY_PCT;
                let max_pct = crate::theme::MAX_GLASS_OPACITY_PCT;
                let current_pct = glass_pct.clamp(min_pct, max_pct);
                let frac = crate::theme::glass_opacity_t(current_pct);
                let stage_label = if current_pct <= 65 {
                    crate::i18n::tr(lang, "Soft", "Suave")
                } else if current_pct >= 85 {
                    crate::i18n::tr(lang, "Frosted", "Esmerilado")
                } else {
                    crate::i18n::tr(lang, "Balanced", "Equilibrado")
                };
                let track_inactive = if pal.is_dark {
                    gpui::hsla(0.0, 0.0, 1.0, 0.14)
                } else {
                    gpui::hsla(0.0, 0.0, 0.0, 0.12)
                };
                let tick_inactive = if pal.is_dark {
                    gpui::hsla(0.0, 0.0, 1.0, 0.24)
                } else {
                    gpui::hsla(0.0, 0.0, 0.0, 0.22)
                };
                let thumb_bg = if pal.is_dark {
                    gpui::hsla(0.0, 0.0, 0.98, 0.98)
                } else {
                    gpui::hsla(0.0, 0.0, 1.0, 1.0)
                };
                let thumb_border = if pal.is_dark {
                    gpui::hsla(0.0, 0.0, 1.0, 0.45)
                } else {
                    gpui::hsla(0.0, 0.0, 0.0, 0.20)
                };
                let pill_well_bg = if pal.is_dark {
                    gpui::hsla(0.0, 0.0, 0.0, 0.22)
                } else {
                    gpui::hsla(0.0, 0.0, 0.0, 0.05)
                };
                let accent = cx.theme().primary;

                col.child(
                    v_flex()
                        .w_full()
                        .gap_2p5()
                        .px_3p5()
                        .py_3()
                        .rounded(crate::theme::radius::surface())
                        .rounded_smoothing_ios()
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
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .child(crate::i18n::tr(
                                                    lang,
                                                    "Frosted Glass",
                                                    "Vidrio esmerilado",
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(muted)
                                                .child(crate::i18n::tr(
                                                    lang,
                                                    "Opacity & legibility",
                                                    "Opacidad y legibilidad",
                                                )),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .id("theme-glass-balanced-reset")
                                        .items_center()
                                        .gap_1p5()
                                        .px_2p5()
                                        .py(px(3.))
                                        .rounded_full()
                                        .bg(pal.pill_bg)
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .cursor_pointer()
                                        .hover(|s| s.border_color(accent))
                                        .tooltip(move |w, cx| {
                                            make_wrapped_tooltip(
                                                crate::i18n::tr(
                                                    lang,
                                                    "Click to reset to Balanced (75%)",
                                                    "Clic para volver a Equilibrado (75%)",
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
                                                true,
                                                crate::theme::DEFAULT_GLASS_OPACITY_PCT,
                                                window,
                                                cx,
                                            );
                                        }))
                                        .child(
                                            div()
                                                .size(px(6.))
                                                .rounded_full()
                                                .bg(accent),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(fg)
                                                .child(format!("{stage_label} · {current_pct}%")),
                                        ),
                                ),
                        )
                        // Unified Frosted Glass opacity slider: Soft (55%) <-> Frosted (95%)
                        .child(
                            h_flex()
                                .w_full()
                                .h(px(42.))
                                .px_3()
                                .gap_3()
                                .items_center()
                                .rounded_full()
                                .bg(pill_well_bg)
                                .border_1()
                                .border_color(pal.hairline)
                                // Left preset button: Soft (55%)
                                .child(
                                    h_flex()
                                        .id("theme-glass-soft-btn")
                                        .flex_shrink_0()
                                        .items_center()
                                        .gap_1p5()
                                        .px_2()
                                        .py_1()
                                        .rounded_full()
                                        .bg(if current_pct <= 65 {
                                            pal.pill_active_bg
                                        } else {
                                            gpui::rgba(0x00000000)
                                        })
                                        .cursor_pointer()
                                        .hover(|s| s.bg(pal.row_hover))
                                        .tooltip(move |w, cx| {
                                            make_wrapped_tooltip(
                                                crate::i18n::tr(lang, "Soft frost (55%)", "Suave (55%)").into(),
                                                w,
                                                cx,
                                            )
                                        })
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.set_theme_full(
                                                this.theme_preset,
                                                this.theme_monochrome_accent,
                                                this.theme_high_contrast,
                                                true,
                                                min_pct,
                                                window,
                                                cx,
                                            );
                                        }))
                                        .child(
                                            div()
                                                .size(px(9.))
                                                .rounded_full()
                                                .bg(gpui::Hsla { alpha: 0.25, ..accent })
                                                .border_1()
                                                .border_color(gpui::Hsla { alpha: 0.72, ..accent }),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .font_weight(if current_pct <= 65 {
                                                    gpui::FontWeight::SEMIBOLD
                                                } else {
                                                    gpui::FontWeight::MEDIUM
                                                })
                                                .text_color(if current_pct <= 65 { fg } else { muted })
                                                .child(crate::i18n::tr(lang, "Soft", "Suave")),
                                        ),
                                )
                                // Center interactive track (click or drag smoothly 55%..=95% in 5% steps)
                                .child(
                                    div()
                                        .id("theme-glass-slider-track")
                                        .relative()
                                        .flex_1()
                                        .h(px(34.))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        // Track rail + active fill (padded by 12px = half thumb width)
                                        .child(
                                            div()
                                                .relative()
                                                .w_full()
                                                .h(px(6.))
                                                .mx(px(12.))
                                                .mb(px(4.))
                                                .rounded_full()
                                                .bg(track_inactive)
                                                .overflow_hidden()
                                                .child(
                                                    div()
                                                        .h_full()
                                                        .w(gpui::relative(frac))
                                                        .rounded_full()
                                                        .bg(accent),
                                                ),
                                        )
                                        // Crisp tick marks below rail (9 stops: 55%..=95% step 5%)
                                        .child(
                                            h_flex()
                                                .absolute()
                                                .left(px(12.))
                                                .right(px(12.))
                                                .bottom(px(2.))
                                                .justify_between()
                                                .items_center()
                                                .children(STOPS.into_iter().map(|pct| {
                                                    let is_mid = pct == crate::theme::DEFAULT_GLASS_OPACITY_PCT;
                                                    let is_active = pct <= current_pct;
                                                    div()
                                                        .size(if is_mid { px(4.) } else { px(2.5) })
                                                        .rounded_full()
                                                        .bg(if is_active { accent } else { tick_inactive })
                                                })),
                                        )
                                        // Refined pill thumb centered cleanly over the rail
                                        .child(
                                            div()
                                                .absolute()
                                                .left(px(12.))
                                                .right(px(12.))
                                                .top_0()
                                                .bottom(px(4.))
                                                .flex()
                                                .items_center()
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .top(px(7.))
                                                        .left(gpui::relative(frac))
                                                        .ml(px(-12.))
                                                        .w(px(24.))
                                                        .h(px(16.))
                                                        .rounded_full()
                                                        .bg(thumb_bg)
                                                        .border_1()
                                                        .border_color(thumb_border)
                                                        .shadow(floating_card_shadow(pal.is_dark, false))
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .child(
                                                            div()
                                                                .w(px(6.))
                                                                .h(px(6.))
                                                                .rounded_full()
                                                                .bg(accent),
                                                        ),
                                                ),
                                        )
                                        // Smooth continuous 1%-granular pointer capture across 55%..=95%
                                        // (zero abrupt 5% jumps on click or drag).
                                        .child({
                                            let track_bounds_measure =
                                                std::sync::Arc::clone(&self.glass_slider_track_bounds);
                                            let track_bounds_down =
                                                std::sync::Arc::clone(&self.glass_slider_track_bounds);
                                            let track_bounds_move =
                                                std::sync::Arc::clone(&self.glass_slider_track_bounds);
                                            let track_bounds_up =
                                                std::sync::Arc::clone(&self.glass_slider_track_bounds);
                                            let pct_from_x = move |x: f32, bounds: &std::sync::Arc<std::sync::Mutex<Option<(f32, f32)>>>| -> Option<u8> {
                                                let (left, width) = (*bounds.lock().ok()?)?;
                                                let rail_left = left + 12.0;
                                                let rail_w = (width - 24.0).max(1.0);
                                                let norm = ((x - rail_left) / rail_w).clamp(0.0, 1.0);
                                                let span = f32::from(max_pct - min_pct);
                                                Some((f32::from(min_pct) + norm * span).round().clamp(f32::from(min_pct), f32::from(max_pct)) as u8)
                                            };
                                            div()
                                                .id("theme-glass-slider-hit")
                                                .absolute()
                                                .inset_0()
                                                .child(
                                                    gpui::canvas(
                                                        move |bounds, _, _| {
                                                            if let Ok(mut g) = track_bounds_measure.lock() {
                                                                *g = Some((
                                                                    bounds.origin.x.as_f32(),
                                                                    bounds.size.width.as_f32(),
                                                                ));
                                                            }
                                                        },
                                                        |_, _, _, _| {},
                                                    )
                                                    .size_full(),
                                                )
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, ev: &gpui::MouseDownEvent, window, cx| {
                                                        this.glass_slider_dragging = true;
                                                        if let Some(pct) = pct_from_x(ev.position.x.as_f32(), &track_bounds_down)
                                                            && this.theme_glass_opacity_pct != pct
                                                        {
                                                            this.preview_glass_opacity(pct, window, cx);
                                                        }
                                                    }),
                                                )
                                                .on_mouse_move(cx.listener(
                                                    move |this, ev: &gpui::MouseMoveEvent, window, cx| {
                                                        if ev.pressed_button == Some(MouseButton::Left)
                                                            && let Some(pct) = pct_from_x(ev.position.x.as_f32(), &track_bounds_move)
                                                            && this.theme_glass_opacity_pct != pct
                                                        {
                                                            this.glass_slider_dragging = true;
                                                            this.preview_glass_opacity(pct, window, cx);
                                                        }
                                                    },
                                                ))
                                                .on_mouse_up(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, ev: &gpui::MouseUpEvent, window, cx| {
                                                        this.glass_slider_dragging = false;
                                                        let pct = pct_from_x(ev.position.x.as_f32(), &track_bounds_up)
                                                            .unwrap_or(this.theme_glass_opacity_pct);
                                                        this.set_theme_full(
                                                            this.theme_preset,
                                                            this.theme_monochrome_accent,
                                                            this.theme_high_contrast,
                                                            true,
                                                            pct,
                                                            window,
                                                            cx,
                                                        );
                                                    }),
                                                )
                                        })
                                )
                                // Right preset button: Frosted (95%)
                                .child(
                                    h_flex()
                                        .id("theme-glass-frosted-btn")
                                        .flex_shrink_0()
                                        .items_center()
                                        .gap_1p5()
                                        .px_2()
                                        .py_1()
                                        .rounded_full()
                                        .bg(if current_pct >= 85 {
                                            pal.pill_active_bg
                                        } else {
                                            gpui::rgba(0x00000000)
                                        })
                                        .cursor_pointer()
                                        .hover(|s| s.bg(pal.row_hover))
                                        .tooltip(move |w, cx| {
                                            make_wrapped_tooltip(
                                                crate::i18n::tr(lang, "Dense frosted (95%)", "Esmerilado (95%)").into(),
                                                w,
                                                cx,
                                            )
                                        })
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.set_theme_full(
                                                this.theme_preset,
                                                this.theme_monochrome_accent,
                                                this.theme_high_contrast,
                                                true,
                                                max_pct,
                                                window,
                                                cx,
                                            );
                                        }))
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .font_weight(if current_pct >= 85 {
                                                    gpui::FontWeight::SEMIBOLD
                                                } else {
                                                    gpui::FontWeight::MEDIUM
                                                })
                                                .text_color(if current_pct >= 85 { fg } else { muted })
                                                .child(crate::i18n::tr(lang, "Frosted", "Esmerilado")),
                                        )
                                        .child(
                                            div()
                                                .size(px(9.))
                                                .rounded_full()
                                                .bg(gpui::Hsla { alpha: 0.92, ..accent })
                                                .border_1()
                                                .border_color(accent),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(muted)
                                .child(crate::i18n::tr(
                                    lang,
                                    "Adjust glass density from soft blur (55%) to dense frosted (95%) while keeping text and controls sharp.",
                                    "Ajusta la densidad del vidrio desde suave (55%) hasta esmerilado (95%) manteniendo siempre nítidos el texto y los controles.",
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
