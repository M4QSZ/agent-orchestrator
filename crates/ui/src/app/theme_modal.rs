// cockpit-size: Los selectores de tema comparten la paleta resuelta y las previsualizaciones reactivas del mismo árbol GPUI.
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

    /// Con foto de fondo, ninguna superficie a pantalla completa puede pintarse opaca encima.
    pub(in crate::app) fn has_wallpaper(&self) -> bool {
        self.theme_wallpaper_path.as_ref().is_some_and(|p| p.is_file())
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

    pub(in crate::app) fn pick_theme_wallpaper(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                crate::i18n::t(
                    "Select a background photo (PNG, JPG, WEBP, or BMP)",
                    "Selecciona una foto de fondo (PNG, JPG, WEBP o BMP)",
                )
                .into(),
            ),
        });
        cx.spawn(async move |weak, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(src) = paths.into_iter().next()
                && src.is_file()
            {
                let _ = weak.update(cx, |this, cx| {
                    this.theme_wallpaper_path = Some(src);
                    this.theme_wallpaper_revision = this.theme_wallpaper_revision.wrapping_add(1);
                    this.save_workspace_snapshot();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(in crate::app) fn clear_theme_wallpaper(&mut self, cx: &mut Context<Self>) {
        if self.theme_wallpaper_path.take().is_some() {
            self.theme_wallpaper_revision = self.theme_wallpaper_revision.wrapping_add(1);
            self.save_workspace_snapshot();
            cx.notify();
        }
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
            && glass_now
            && glass_pct == crate::theme::DEFAULT_GLASS_OPACITY_PCT;

        let picker = crate::theme::selector::picker::<Self>(
            active_preset, self.theme_group, (mono_now, hc_now), width,
            |this, group| this.theme_group = Some(group),
            |this, preset, window, cx| {
                this.theme_group = None;
                this.set_theme_preset(preset, this.theme_monochrome_accent, window, cx);
            },
            cx,
        );

        let min_pct = crate::theme::MIN_GLASS_OPACITY_PCT;
        let default_pct = crate::theme::DEFAULT_GLASS_OPACITY_PCT;
        let max_pct = crate::theme::MAX_GLASS_OPACITY_PCT;
        let current_pct = glass_pct.clamp(min_pct, max_pct);
        let frac = crate::theme::glass_opacity_t(current_pct);
        let accent = cx.theme().primary;
        let track_inactive = if pal.is_dark {
            gpui::rgba(0xffffff24)
        } else {
            gpui::rgba(0x0000001c)
        };
        let tick_inactive = if pal.is_dark {
            gpui::hsla(0.0, 0.0, 1.0, 0.24)
        } else {
            gpui::hsla(0.0, 0.0, 0.0, 0.22)
        };
        let thumb_bg = if pal.is_dark { pal.popover } else { pal.card };
        let thumb_border = if pal.is_dark {
            gpui::rgba(0xffffff44)
        } else {
            gpui::rgba(0x00000028)
        };
        let pill_well_bg = if pal.is_dark {
            gpui::rgba(0xffffff0d)
        } else {
            gpui::rgba(0x00000008)
        };
        const STOPS: [u8; 5] = [20, 40, 55, 75, 95];

        let mut controls_card = v_flex()
            .w_full()
            .gap_3()
            .map(crate::theme::controls::settings_surface)
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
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
                    .when(!is_default, |row| {
                        row.child(
                            Button::new("theme-reset-default")
                                .small()
                                .ghost()
                                .rounded_full()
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
                                        true,
                                        crate::theme::DEFAULT_GLASS_OPACITY_PCT,
                                        window,
                                        cx,
                                    );
                                })),
                        )
                    }),
            )
            .child(
                v_flex()
                    .w_full()
                    .gap_2()
                    // Row 1: Light/Dark | Language | Fullscreen
                    .child(
                        div()
                            .w_full()
                            .grid()
                            .grid_cols(3)
                            .gap_2()
                            .child({
                                let is_dark_mode = pal.is_dark;
                                h_flex()
                                    .id("theme-light-dark-toggle")
                                    .map(|b| {
                                        cockpit_button::keyboard_button(
                                            b,
                                            if is_dark_mode {
                                                crate::i18n::tr(lang, "Switch to light mode", "Cambiar a modo claro")
                                            } else {
                                                crate::i18n::tr(lang, "Switch to dark mode", "Cambiar a modo oscuro")
                                            },
                                        )
                                    })
                                    .w_full()
                                    .min_w_0()
                                    .px_3()
                                    .py_1p5()
                                    .rounded_full()
                                    .when(hc_now, |row| {
                                        row.border_1().border_color(gpui::rgb_to_hsla(pal.hairline))
                                    })
                                    .items_center()
                                    .justify_between()
                                    .gap_1p5()
                                    .cursor_pointer()
                                    .tooltip(move |w, cx| {
                                        make_wrapped_tooltip(
                                            if is_dark_mode {
                                                crate::i18n::tr(lang, "Switch to light theme", "Cambiar a tema claro")
                                            } else {
                                                crate::i18n::tr(lang, "Switch to dark theme", "Cambiar a tema oscuro")
                                            }
                                            .into(),
                                            w,
                                            cx,
                                        )
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_quick_light_dark(window, cx);
                                    }))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .min_w_0()
                                            .child(
                                                Icon::new(if is_dark_mode {
                                                    LucideIconName::Sun
                                                } else {
                                                    LucideIconName::Moon
                                                })
                                                .size(ui_px(12.5))
                                                .flex_shrink_0()
                                                .text_color(fg),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(fg)
                                                    .truncate()
                                                    .child(if is_dark_mode {
                                                        crate::i18n::tr(lang, "Light mode", "Modo claro")
                                                    } else {
                                                        crate::i18n::tr(lang, "Dark mode", "Modo oscuro")
                                                    }),
                                            ),
                                    )
                            })
                            .child({
                                let lang_now = self.ui_language;
                                let is_en = lang_now == crate::i18n::UiLanguage::En;
                                h_flex()
                                    .id("theme-lang-toggle")
                                    .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(lang, "Switch to Spanish", "Cambiar a inglés")))
                                    .w_full()
                                    .min_w_0()
                                    .px_3()
                                    .py_1p5()
                                    .rounded_full()
                                    .when(is_en, |row| row.bg(pal.pill_active_bg))
                                    .when(hc_now, |row| {
                                        row.border_1().border_color(gpui::rgb_to_hsla(pal.hairline))
                                    })
                                    .items_center()
                                    .justify_between()
                                    .gap_1p5()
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
                                            .truncate()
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
                            .child(
                                h_flex()
                                    .id("theme-fullscreen-toggle")
                                    .map(|b| {
                                        cockpit_button::keyboard_button(
                                            b,
                                            crate::i18n::tr(lang, "Toggle fullscreen (F11)", "Pantalla completa (F11)"),
                                        )
                                    })
                                    .aria_keyshortcuts("F11")
                                    .w_full()
                                    .min_w_0()
                                    .px_3()
                                    .py_1p5()
                                    .rounded_full()
                                    .when(hc_now, |row| {
                                        row.border_1().border_color(gpui::rgb_to_hsla(pal.hairline))
                                    })
                                    .items_center()
                                    .justify_between()
                                    .gap_1p5()
                                    .cursor_pointer()
                                    .tooltip(move |w, cx| {
                                        make_wrapped_tooltip(
                                            crate::i18n::tr(
                                                lang,
                                                "Toggle fullscreen window (F11)",
                                                "Alternar pantalla completa (F11)",
                                            )
                                            .into(),
                                            w,
                                            cx,
                                        )
                                    })
                                    .on_click(cx.listener(|_this, _, window, _cx| {
                                        window.toggle_fullscreen();
                                    }))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .min_w_0()
                                            .child(
                                                Icon::new(LucideIconName::Maximize2)
                                                    .size(ui_px(12.5))
                                                    .flex_shrink_0()
                                                    .text_color(fg),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(fg)
                                                    .truncate()
                                                    .child(crate::i18n::tr(lang, "Fullscreen", "Pantalla completa")),
                                            ),
                                    )
                                    .child(menu_pill_badge("F11", false, true, pal.is_dark, fg, muted)),
                            ),
                    )
                    // Row 2: Glass | Monochrome | High contrast
                    .child(
                        div()
                            .w_full()
                            .grid()
                            .grid_cols(3)
                            .gap_2()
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
                                    .w_full()
                                    .min_w_0()
                                    .px_3()
                                    .py_1p5()
                                    .rounded_full()
                                    .when(glass_now, |row| row.bg(pal.pill_active_bg))
                                    .when(hc_now, |row| {
                                        row.border_1().border_color(gpui::rgb_to_hsla(pal.hairline))
                                    })
                                    .items_center()
                                    .justify_between()
                                    .gap_1p5()
                                    .cursor_pointer()
                                    .tooltip(move |w, cx| {
                                        make_wrapped_tooltip(
                                            crate::i18n::tr(
                                                lang,
                                                if cfg!(target_os = "macos") {
                                                    "Native Liquid Glass across every background, sidebar, modal, and card. Pauses in Game Mode."
                                                } else if cfg!(target_os = "windows") {
                                                    "Native Acrylic / Mica glass across every background, sidebar, modal, and card. Pauses in Game Mode."
                                                } else {
                                                    "Compositor translucency across every background, sidebar, modal, and card. Pauses in Game Mode."
                                                },
                                                if cfg!(target_os = "macos") {
                                                    "Vidrio líquido nativo en todos los fondos, barras, modales y tarjetas. Se pausa en Modo Juego."
                                                } else if cfg!(target_os = "windows") {
                                                    "Vidrio Acrylic / Mica nativo en todos los fondos, barras, modales y tarjetas. Se pausa en Modo Juego."
                                                } else {
                                                    "Translucidez del compositor en todos los fondos, barras, modales y tarjetas. Se pausa en Modo Juego."
                                                },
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
                                            .truncate()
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
                            .child(
                                h_flex()
                                    .id("theme-mono-toggle")
                                    .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(lang, "Monochrome", "Monocromático")))
                                    .aria_toggled(mono_now.into())
                                    .w_full()
                                    .min_w_0()
                                    .px_3()
                                    .py_1p5()
                                    .rounded_full()
                                    .when(mono_now, |row| row.bg(pal.pill_active_bg))
                                    .when(hc_now, |row| {
                                        row.border_1().border_color(gpui::rgb_to_hsla(pal.hairline))
                                    })
                                    .items_center()
                                    .justify_between()
                                    .gap_1p5()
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
                                            .truncate()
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
                                    .w_full()
                                    .min_w_0()
                                    .px_3()
                                    .py_1p5()
                                    .rounded_full()
                                    .when(hc_now, |row| row.bg(pal.pill_active_bg))
                                    .when(hc_now, |row| {
                                        row.border_1().border_color(gpui::rgb_to_hsla(pal.hairline))
                                    })
                                    .items_center()
                                    .justify_between()
                                    .gap_1p5()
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
                                            .truncate()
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
                            ),
                    ),
            );

        if glass_now && !hc_now {
            controls_card = controls_card.child(
                v_flex()
                    .w_full()
                    .gap_1p5()
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(crate::i18n::tr(
                                        lang,
                                        "Glass opacity",
                                        "Opacidad del vidrio",
                                    )),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .map(|row| {
                                        #[cfg(target_os = "windows")]
                                        if self.effective_glass_active() && crate::windows_shell::gpu_blur_supported() {
                                            let enabled = crate::windows_shell::gpu_blur_enabled();
                                            let label = crate::i18n::tr(
                                                lang,
                                                "Experimental GPU blur",
                                                "Desenfoque GPU experimental",
                                            );
                                            let warning = crate::i18n::tr(
                                                lang,
                                                "Windowed & maximized · hides Cockpit from screen captures",
                                                "Ventana y maximizada · oculta Cockpit de las capturas",
                                            );
                                            return row.flex_wrap().child(
                                                h_flex()
                                                    .id("theme-gpu-blur-toggle")
                                                    .map(|b| cockpit_button::keyboard_button(b, label))
                                                    .aria_toggled(enabled.into())
                                                    .aria_description(warning)
                                                    .items_center()
                                                    .gap_1p5()
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        let next = !enabled;
                                                        this.theme_gpu_blur = next;
                                                        crate::windows_shell::set_gpu_blur_enabled(next);
                                                        this.save_workspace_snapshot();
                                                        cx.notify();
                                                    }))
                                                    .child(
                                                        h_flex()
                                                            .flex_shrink_0()
                                                            .items_center()
                                                            .w(ui_px(26.))
                                                            .h(ui_px(14.))
                                                            .px(ui_px(2.))
                                                            .rounded_full()
                                                            .bg(if enabled { accent } else { gpui::rgb_to_hsla(pal.hairline) })
                                                            .when(enabled, |el| el.justify_end())
                                                            .child(div().size(ui_px(10.)).rounded_full().bg(thumb_bg)),
                                                    )
                                                    .child(
                                                        v_flex()
                                                            .text_xs()
                                                            .text_color(fg)
                                                            .child(label)
                                                            .child(div().text_color(muted).child(warning)),
                                                    ),
                                            );
                                        }
                                        row
                                    })
                                    .child(
                                        h_flex()
                                            .id("theme-glass-balanced-reset")
                                            .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(lang, "Balanced (55%)", "Equilibrado (55%)")))
                                            .aria_toggled((current_pct == default_pct).into())
                                            .flex_shrink_0()
                                            .items_center()
                                            .gap_1p5()
                                            .px_2p5()
                                            .py_0p5()
                                            .rounded_full()
                                            .bg(pal.accent_tint)
                                            .border_1()
                                            .border_color(pal.accent_border)
                                            .cursor_pointer()
                                            .tooltip(move |w, cx| {
                                                make_wrapped_tooltip(
                                                    crate::i18n::tr(
                                                        lang,
                                                        "Click to reset to Balanced (55%)",
                                                        "Clic para volver a Equilibrado (55%)",
                                                    )
                                                    .into(),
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
                                                    default_pct,
                                                    window,
                                                    cx,
                                                );
                                            }))
                                            .child(div().size(ui_px(6.)).rounded_full().bg(accent))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(fg)
                                                    .child(format!("{current_pct}%")),
                                            ),
                                    ),
                            ),
                    )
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
                            // Left preset button: Clear (20%)
                            .child(
                                h_flex()
                                    .id("theme-glass-soft-btn")
                                    .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(lang, "Clear (20%)", "Transparente (20%)")))
                                    .aria_toggled((current_pct <= 38).into())
                                    .flex_shrink_0()
                                    .items_center()
                                    .px_2p5()
                                    .py_1()
                                    .rounded_full()
                                    .bg(if current_pct <= 38 {
                                        pal.pill_active_bg
                                    } else {
                                        gpui::rgba(0x00000000)
                                    })
                                    .cursor_pointer()
                                    .hover(|s| s.bg(pal.row_hover))
                                    .tooltip(move |w, cx| {
                                        make_wrapped_tooltip(
                                            crate::i18n::tr(lang, "Clear (20%)", "Transparente (20%)").into(),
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
                                            .text_xs()
                                            .font_weight(if current_pct <= 38 {
                                                gpui::FontWeight::SEMIBOLD
                                            } else {
                                                gpui::FontWeight::MEDIUM
                                            })
                                            .text_color(if current_pct <= 38 { fg } else { muted })
                                            .child(crate::i18n::tr(lang, "Clear", "Claro")),
                                    ),
                            )
                            // Center interactive track (smooth 1%-granular 20%..=95%)
                            .child(
                                div()
                                    .id("theme-glass-slider-track")
                                    .relative()
                                    .flex_1()
                                    .h(ui_px(34.))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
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
                                    .child(
                                        h_flex()
                                            .absolute()
                                            .left(ui_px(12.))
                                            .right(ui_px(12.))
                                            .bottom(ui_px(2.))
                                            .justify_between()
                                            .items_center()
                                            .children(STOPS.into_iter().map(|pct| {
                                                let is_mid = pct == default_pct;
                                                let is_active = pct <= current_pct;
                                                div()
                                                    .size(if is_mid { ui_px(4.) } else { ui_px(2.5) })
                                                    .rounded_full()
                                                    .bg(if is_active { accent } else { tick_inactive })
                                            })),
                                    )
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
                                    }),
                            )
                            // Right preset button: Frosted (95%)
                            .child(
                                h_flex()
                                    .id("theme-glass-frosted-btn")
                                    .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(lang, "Frosted (95%)", "Esmerilado (95%)")))
                                    .aria_toggled((current_pct >= 78).into())
                                    .flex_shrink_0()
                                    .items_center()
                                    .px_2p5()
                                    .py_1()
                                    .rounded_full()
                                    .bg(if current_pct >= 78 {
                                        pal.pill_active_bg
                                    } else {
                                        gpui::rgba(0x00000000)
                                    })
                                    .cursor_pointer()
                                    .hover(|s| s.bg(pal.row_hover))
                                    .tooltip(move |w, cx| {
                                        make_wrapped_tooltip(
                                            crate::i18n::tr(lang, "Frosted (95%)", "Esmerilado (95%)").into(),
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
                                            .text_xs()
                                            .font_weight(if current_pct >= 78 {
                                                gpui::FontWeight::SEMIBOLD
                                            } else {
                                                gpui::FontWeight::MEDIUM
                                            })
                                            .text_color(if current_pct >= 78 { fg } else { muted })
                                            .child(crate::i18n::tr(lang, "Frosted", "Esmerilado")),
                                    ),
                            ),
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
            );
        }

        // Custom background photo selector (independent of OS Glass/Blur)
        let wp_path = self.theme_wallpaper_path.clone().filter(|p| p.is_file());
        let wp_name = wp_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned());
        let wp_rev = self.theme_wallpaper_revision as usize;
        controls_card = controls_card.child(
            h_flex()
                .w_full()
                .pt_2()
                .border_t_1()
                .border_color(pal.hairline)
                .items_center()
                .justify_between()
                .gap_2()
                .flex_wrap()
                .child(
                    h_flex()
                        .flex_1()
                        .min_w(ui_px(180.))
                        .items_center()
                        .gap_2p5()
                        .child(
                            div()
                                .id(("theme-wp-thumb", wp_rev))
                                .w(ui_px(44.))
                                .h(ui_px(28.))
                                .flex_shrink_0()
                                .rounded(crate::theme::radius::control())
                                .overflow_hidden()
                                .border_1()
                                .border_color(pal.hairline)
                                .bg(pill_well_bg)
                                .flex()
                                .items_center()
                                .justify_center()
                                .when_some(wp_path.clone(), |box_d, img_p| {
                                    box_d.child(
                                        crate::thumb_cache::thumbnail_img(img_p, 96.0)
                                            .size_full()
                                            .object_fit(gpui::ObjectFit::Cover),
                                    )
                                })
                                .when(wp_path.is_none(), |box_d| {
                                    box_d.child(
                                        Icon::new(LucideIconName::Image)
                                            .size(ui_px(13.))
                                            .text_color(muted),
                                    )
                                }),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(ui_px(1.))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .child(crate::i18n::tr(
                                            lang,
                                            "Background photo",
                                            "Foto de fondo",
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(ui_px(10.5))
                                        .text_color(muted)
                                        .truncate()
                                        .child(wp_name.unwrap_or_else(|| {
                                            crate::i18n::tr(
                                                lang,
                                                "Optional image behind Cockpit",
                                                "Imagen opcional detrás de Cockpit",
                                            )
                                            .to_string()
                                        })),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            Button::new("theme-wallpaper-pick")
                                .xsmall()
                                .rounded_full()
                                .outline()
                                .icon(LucideIconName::Image)
                                .label(if wp_path.is_some() {
                                    crate::i18n::tr(lang, "Change photo", "Cambiar foto")
                                } else {
                                    crate::i18n::tr(lang, "Choose photo", "Elegir foto")
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pick_theme_wallpaper(cx);
                                })),
                        )
                        .when(wp_path.is_some(), |row| {
                            row.child(
                                Button::new("theme-wallpaper-clear")
                                    .xsmall()
                                    .rounded_full()
                                    .ghost()
                                    .label(crate::i18n::tr(lang, "Remove", "Quitar"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.clear_theme_wallpaper(cx);
                                    })),
                            )
                        }),
                ),
        );

        v_flex()
            .w_full()
            .gap_4()
            .child(controls_card)
            .child(picker)
    }
}
