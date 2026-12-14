//! Modal selector de apariencia y paletas (23 presets en 5 grupos + acento monocromo + alto contraste).

use crate::readability::ui_px;
use super::*;
use crate::theme::{
    ThemePreset, resolve_theme_spec,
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
        self.theme_glass && !self.game_mode && !self.theme_high_contrast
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
            ThemePreset::default()
        };
        self.set_theme_preset(next, self.theme_monochrome_accent, window, cx);
    }

    pub(in crate::app) fn task_placeholders(lang: crate::i18n::UiLanguage) -> [&'static str; 3] {
        use crate::i18n::tr;
        [
            tr(lang, "Add a task…", "Añade una tarea…"),
            tr(lang, "Add a task or subtask…", "Añadir tarea o subtarea…"),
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
            "Write a rule…",
            "Escribe una regla…",
        );
        let memory_hint = project_hub::memory_hint(self.ui_language);
        self.project_hub_memory_input.update(cx, |field, cx| {
            field.set_placeholder(memory_hint, window, cx);
        });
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

    pub(in crate::app) fn open_accessibility(&mut self) {
        self.modal_standalone = false;
        self.compact_modal_menu_open = false;
        self.accessibility_scroll = ScrollHandle::new();
        self.active_modal = Some(ActiveModal::Accessibility);
    }

    pub(in crate::app) fn render_appearance_modal(&self, width: f32, cx: &mut Context<Self>) -> impl IntoElement {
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
        let state_label = |on| if on {
            crate::i18n::tr(lang, "ON", "SÍ")
        } else {
            crate::i18n::tr(lang, "OFF", "NO")
        };
        let active_spec_owned = resolve_theme_spec(active_preset.spec(), mono_now, hc_now);
        let active_spec = &active_spec_owned;
        let is_default = active_preset == ThemePreset::default()
            && !mono_now
            && !hc_now
            && !glass_now;

        let picker = crate::theme::selector::picker::<Self>(
            active_preset, self.theme_group, (mono_now, hc_now), width,
            |this, group| this.theme_group = Some(group),
            |this, preset, window, cx| {
                this.theme_group = None;
                this.set_theme_preset(preset, this.theme_monochrome_accent, window, cx);
            },
            cx,
        );

        v_flex()
            .w_full()
            .gap_4()
            .child(picker)
            .child(
                // Barra superior: resumen de tema activo + toggle "Acento monocromo" + restaurar base.
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .map(crate::theme::controls::settings_surface)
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
                                    )),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(crate::i18n::tr(
                                        lang,
                                        "Your selection saves automatically.",
                                        "La selección se guarda automáticamente.",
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
                                    .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(lang, "Monochrome", "Monocromático")))
                                    .aria_toggled(mono_now.into())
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
                                        state_label(mono_now),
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
                                    .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(lang, "High contrast", "Alto contraste")))
                                    .aria_toggled(hc_now.into())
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
                                                "WCAG AAA high contrast adapted to each of the 23 themes' own color hue (dark and light).",
                                                "Alto contraste (WCAG AAA) adaptado al color propio de cada uno de los 23 temas (oscuros y claros).",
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
                                        state_label(hc_now),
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
                                    .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(lang, "Glass", "Vidrio")))
                                    .aria_toggled(glass_now.into())
                                    .when(glass_now && hc_now, |el| el.aria_description(crate::i18n::tr(
                                        lang,
                                        "High contrast has paused the glass effect.",
                                        "El vidrio está en pausa por el alto contraste.",
                                    )))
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
                                        if glass_now && hc_now {
                                            crate::i18n::tr(lang, "PAUSED", "EN PAUSA")
                                        } else if glass_paused_by_game {
                                            crate::i18n::tr(lang, "GAME", "JUEGO")
                                        } else {
                                            state_label(glass_now)
                                        },
                                        self.effective_glass_active(),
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
                                    .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(lang, "Switch to Spanish", "Cambiar a inglés")))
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
                                    Button::new("theme-reset-default")
                                        .small()
                                        .ghost()
                                        .label("Original")
                                        .tooltip(crate::i18n::tr(
                                            lang,
                                            "Reset to Cockpit",
                                            "Volver a Cockpit",
                                        ))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.set_theme_full(
                                                ThemePreset::default(),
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
            .when(glass_now && !hc_now, |col| {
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
                        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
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
                                                .text_size(ui_px(10.5))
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
                                        .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(lang, "Balanced (75%)", "Equilibrado (75%)")))
                                        .aria_toggled((current_pct > 65 && current_pct < 85).into())
                                        .items_center()
                                        .gap_1p5()
                                        .px_2p5()
                                        .py(ui_px(3.))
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
                                                .size(ui_px(6.))
                                                .rounded_full()
                                                .bg(accent),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(10.5))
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
                                .h(ui_px(42.))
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
                                        .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(lang, "Soft frost (55%)", "Suave (55%)")))
                                        .aria_toggled((current_pct <= 65).into())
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
                                                .size(ui_px(9.))
                                                .rounded_full()
                                                .bg(gpui::Hsla { alpha: 0.25, ..accent })
                                                .border_1()
                                                .border_color(gpui::Hsla { alpha: 0.72, ..accent }),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(11.))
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
                                        .h(ui_px(34.))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        // Track rail + active fill (padded by 12px = half thumb width)
                                        .child(
                                            div()
                                                .relative()
                                                .w_full()
                                                .h(ui_px(6.))
                                                .mx(ui_px(12.))
                                                .mb(ui_px(4.))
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
                                                .left(ui_px(12.))
                                                .right(ui_px(12.))
                                                .bottom(ui_px(2.))
                                                .justify_between()
                                                .items_center()
                                                .children(STOPS.into_iter().map(|pct| {
                                                    let is_mid = pct == crate::theme::DEFAULT_GLASS_OPACITY_PCT;
                                                    let is_active = pct <= current_pct;
                                                    div()
                                                        .size(if is_mid { ui_px(4.) } else { ui_px(2.5) })
                                                        .rounded_full()
                                                        .bg(if is_active { accent } else { tick_inactive })
                                                })),
                                        )
                                        // Refined pill thumb centered cleanly over the rail
                                        .child(
                                            div()
                                                .absolute()
                                                .left(ui_px(12.))
                                                .right(ui_px(12.))
                                                .top_0()
                                                .bottom(ui_px(4.))
                                                .flex()
                                                .items_center()
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .top(ui_px(7.))
                                                        .left(gpui::relative(frac))
                                                        .ml(ui_px(-12.))
                                                        .w(ui_px(24.))
                                                        .h(ui_px(16.))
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
                                                                .w(ui_px(6.))
                                                                .h(ui_px(6.))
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
                                                let rail_left = left + 12.0 * crate::readability::zoom_factor();
                                                let rail_w = (width - 24.0 * crate::readability::zoom_factor()).max(1.0);
                                                let norm = ((x - rail_left) / rail_w).clamp(0.0, 1.0);
                                                let span = f32::from(max_pct - min_pct);
                                                Some((f32::from(min_pct) + norm * span).round().clamp(f32::from(min_pct), f32::from(max_pct)) as u8)
                                            };
                                            div()
                                                .id("theme-glass-slider-hit")
                                                .role(gpui::Role::Slider)
                                                .focusable()
                                                .tab_stop(true)
                                                .aria_label(crate::i18n::t("Glass opacity", "Opacidad del vidrio"))
                                                .aria_value(format!("{current_pct}%"))
                                                .aria_min_numeric_value(f64::from(min_pct))
                                                .aria_max_numeric_value(f64::from(max_pct))
                                                .aria_numeric_value(f64::from(current_pct))
                                                .aria_numeric_value_step(1.)
                                                .map(|slider| crate::readability::opacity_actions(
                                                    slider, cx, |this| this.theme_glass_opacity_pct,
                                                    |this, next, window, cx| {
                                                        if this.theme_glass && !this.theme_high_contrast {
                                                            this.set_theme_full(
                                                                this.theme_preset, this.theme_monochrome_accent, this.theme_high_contrast,
                                                                true, next, window, cx,
                                                            );
                                                        }
                                                    },
                                                ))
                                                .rounded_full()
                                                .focus_visible(move |s| s.border_1().border_color(accent))
                                                .on_key_down(cx.listener(|this, e: &gpui::KeyDownEvent, window, cx| {
                                                    if e.keystroke.modifiers.modified() { return; }
                                                    if let Some(next) = crate::theme::controls::opacity_key(
                                                        this.theme_glass_opacity_pct, &e.keystroke.key,
                                                    ) {
                                                        cx.stop_propagation();
                                                        window.prevent_default();
                                                        if next != this.theme_glass_opacity_pct {
                                                            this.set_theme_full(
                                                                this.theme_preset, this.theme_monochrome_accent, this.theme_high_contrast,
                                                                true, next, window, cx,
                                                            );
                                                        }
                                                    }
                                                }))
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
                                        .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(lang, "Dense frosted (95%)", "Esmerilado (95%)")))
                                        .aria_toggled((current_pct >= 85).into())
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
                                                .text_size(ui_px(11.))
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
                                                .size(ui_px(9.))
                                                .rounded_full()
                                                .bg(gpui::Hsla { alpha: 0.92, ..accent })
                                                .border_1()
                                                .border_color(accent),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .text_size(ui_px(10.5))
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
                                    .text_size(ui_px(10.5))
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
    }
}
