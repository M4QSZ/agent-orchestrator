//! Pantalla inicial de bienvenida con accesos rápidos y sugerencias.
// cockpit-size: Welcome hero and assistant pet hero share GPUI layout helpers, aura palette computation, and starter pill styling.

use crate::readability::ui_px;
use super::*;
use crate::theme::controls::{MENU_GAP, MENU_ICON, MENU_ROW, PICKER_H};

impl AgentCockpitApp {
    /// Cabecera centrada de bienvenida (titular y contexto de proyecto/modelo)
    /// pensada para mostrarse encima de la barra de chat en New Chat.
    pub(in crate::app) fn render_welcome_hero_header(&self, chat_area_w: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let title_px = if chat_area_w < 480.0 {
            21.0
        } else if chat_area_w < 640.0 {
            24.0
        } else {
            28.0
        };
        let project = if is_general_chat_dir(&self.working_dir) {
            crate::i18n::t("No project", "Sin proyecto").to_string()
        } else {
            short_file_label(&self.working_dir.to_string_lossy())
        };


        let disp = self.space_display();
        let is_code = self.spaces.current().mode.is_programming();
        let simple = self.simple_mode;
        let mode_badge = if self.game_mode {
            crate::i18n::t("Game Mode · Remote", "Modo Juego · Remoto").to_string()
        } else if self.automatic_model() {
            crate::i18n::t("Automatic Mode", "Modo Automático").to_string()
        } else {
            self.current_model().label.to_string()
        };

        v_flex()
            .w_full()
            .max_w(ui_px(780.))
            .min_w_0()
            .items_center()
            .gap_3p5()
            .child(
                v_flex()
                    .w_full()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .text_size(ui_px(title_px))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .text_center()
                            .whitespace_normal()
                            .child(if simple {
                                crate::i18n::t("How can I help today?", "¿En qué te ayudo hoy?")
                            } else {
                                crate::i18n::t("What are we working on?", "¿En qué trabajamos?")
                            }),
                    )
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .text_xs()
                            .text_color(muted)
                            .text_center()
                            .whitespace_normal()
                            .child(if simple {
                                crate::i18n::t(
                                    "Type, attach a file, or speak with your mic. I can also help directly on your PC.",
                                    "Escribe, adjunta un archivo o habla por micrófono. También puedo ayudarte en tu PC.",
                                )
                            } else if !is_code {
                                crate::i18n::t(
                                    "Organize projects, study, documents, and daily work in one place.",
                                    "Organiza proyectos, estudio, documentos y tareas diarias en un solo lugar.",
                                )
                            } else {
                                crate::i18n::t(
                                    "One place to coordinate Claude, Codex, Antigravity, and OpenCode.",
                                    "Un solo lugar para coordinar Claude, Codex, Antigravity y OpenCode.",
                                )
                            }),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .gap_2()
                    .flex_wrap()
                    .justify_center()
                    .items_center()
                    .when(disp.timeline_and_projects, |row| {
                        row.child(self.welcome_project_switcher(project, chat_area_w, cx))
                    })
                    .child(
                        h_flex()
                            .gap_1p5()
                            .px_2p5()
                            .py_1()
                            .rounded_full()
                            .min_w_0().max_w(ui_px((chat_area_w - 36.).max(100.)))
                            .items_center()
                            .text_xs()
                            .text_color(muted)
                            .child(Icon::new(LucideIconName::Sparkles).xsmall().text_color(muted))
                            .child(div().min_w_0().truncate().child(mode_badge)),
                    ),
            )
    }

    // Same project and settings controls as the Cluster launcher, sized for the composer.
    fn welcome_project_switcher(
        &self,
        name: String,
        width: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pal = crate::theme::current_palette();
        let muted = cx.theme().muted_foreground;
        let view = cx.entity();
        let current = self.working_dir.clone();
        let max_w = (width - 116.).clamp(126., 290.);
        let picker = style_menu_popover(
            Popover::new("welcome-project-menu").anchor(Anchor::TopCenter),
            cx.theme().is_dark(),
        )
        .trigger(
            Button::new("welcome-project")
                .ghost().rounded_full().h(ui_px(PICKER_H)).px_2p5()
                .bg(pal.pill_bg).border_1().border_color(pal.hairline)
                .accessibility_label(crate::i18n::t("Switch project", "Cambiar proyecto"))
                .child(
                    h_flex().max_w(ui_px(max_w)).min_w_0().items_center().gap_2()
                        .child(Icon::new(LucideIconName::FolderOpen).size(ui_px(MENU_ICON)).flex_shrink_0().text_color(muted))
                        .child(div().min_w_0().truncate().text_xs().font_weight(gpui::FontWeight::SEMIBOLD).child(name))
                        .child(Icon::new(LucideIconName::ChevronDown).size(ui_px(14.)).flex_shrink_0().text_color(muted)),
                ),
        )
        .content(move |_, window, pop_cx| {
            let room = (crate::readability::logical(window.viewport_size().height.as_f32()) * 0.42).clamp(72., 300.);
            let folders = view.read(pop_cx).open_projects.clone();
            let add = view.clone();
            v_flex().w(ui_px(max_w.max(190.))).gap_1()
                .child(
                    v_flex().id("welcome-project-options").max_h(ui_px(room)).overflow_y_scroll()
                        .children(folders.into_iter().filter(|dir| !is_general_chat_dir(dir)).enumerate()
                            .map(|(i, dir)| {
                                let target = view.clone();
                                let label = short_file_label(&dir.to_string_lossy());
                                Button::new(("welcome-project-item", i))
                                    .ghost().w_full().h(ui_px(MENU_ROW)).rounded_full().px_2().flex_shrink_0()
                                    .when(dir == current, |b| b.bg(pal.row_active))
                                    .tooltip(dir.display().to_string())
                                    .accessibility_label(label.clone())
                                    .child(h_flex().items_center().w_full().min_w_0().gap(ui_px(MENU_GAP))
                                        .child(Icon::new(LucideIconName::FolderOpen).size(ui_px(MENU_ICON)).flex_shrink_0())
                                        .child(div().min_w_0().flex_1().truncate().text_xs().child(label))
                                        .when(dir == current, |r| r.child(Icon::new(LucideIconName::Check).size(ui_px(14.)).flex_shrink_0())))
                                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                        pop.dismiss(window, cx);
                                        target.update(cx, |this, cx| {
                                            if this.working_dir != dir {
                                                this.new_chat_in_folder(dir.clone(), window, cx);
                                            }
                                        });
                                    }))
                            })),
                )
                .child(Button::new("welcome-project-add").ghost().w_full().h(ui_px(MENU_ROW)).rounded_full().px_2()
                    .accessibility_label(crate::i18n::t("Add project", "Añadir proyecto"))
                    .child(h_flex().items_center().w_full().min_w_0().gap(ui_px(MENU_GAP))
                        .child(Icon::new(LucideIconName::FolderPlus).size(ui_px(MENU_ICON)).flex_shrink_0())
                        .child(div().min_w_0().truncate().text_xs().child(crate::i18n::t("Add project", "Añadir proyecto"))))
                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                        pop.dismiss(window, cx);
                        add.update(cx, |this, cx| this.add_project_folder_dialog(window, cx));
                    })))
        });
        h_flex().items_center().justify_center().gap_1p5().child(picker)
            .child(Button::new("welcome-project-settings").ghost().rounded_full().size(ui_px(PICKER_H)).px_0()
                .bg(pal.pill_bg).border_1().border_color(pal.hairline)
                .icon(LucideIconName::SlidersHorizontal)
                .tooltip(crate::i18n::t("Project settings", "Ajustes del proyecto"))
                .on_click(cx.listener(|this, _, window, cx| {
                    if is_general_chat_dir(&this.working_dir) {
                        this.open_projects_modal(None, window, cx);
                    } else {
                        this.open_project_settings_modal(this.working_dir.clone(), window, cx);
                    }
                })))
    }

    /// Tarjetas de accesos rápidos debajo de la barra de chat en Modo Simple.
    pub(in crate::app) fn render_welcome_hero_cards(&self, chat_area_w: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let card_min_w = if chat_area_w < 540.0 { ui_px(180.) } else { ui_px(260.) };

        let pal = crate::theme::current_palette();
        let card_bg = pal.pill_bg;
        let card_hover_bg = pal.pill_active_bg;
        let card_border = pal.hairline;
        let card_selected_border = pal.row_active_border;

        let any_ready = self
            .account_telemetry
            .iter()
            .any(|t| t.as_ref().is_some_and(|acc| acc.logged_in));

        v_flex()
            .w_full()
            .min_w_0()
            .overflow_x_hidden()
            .items_center()
            .gap_5()
            .child(
                // Clean starter action cards (2x2 in Simple Mode incl. Canva Studio)
                h_flex()
                    .w_full()
                    .max_w(ui_px(780.))
                    .gap_2p5()
                    .flex_wrap()
                    .justify_center()
                    .children(
                        [
                            (
                                LucideIconName::Image,
                                crate::i18n::t("Canva templates", "Plantillas para Canva"),
                                crate::i18n::t(
                                    "Create or improve designs, remove backgrounds, and upload to Canva",
                                    "Crea, mejora diseños, recorta fondos y súbelos a Canva",
                                ),
                                "__CANVA__",
                            ),
                            (
                                LucideIconName::Sparkles,
                                crate::i18n::t("Write or polish text", "Redactar o mejorar texto"),
                                crate::i18n::t(
                                    "Clear emails, letters, messages, or reports",
                                    "Correos, cartas, mensajes o informes claros",
                                ),
                                crate::i18n::tr(
                                    self.ui_language,
                                    "Help me write or polish a text. Ask me who it is for and what I need to say.",
                                    "Ayúdame a redactar o mejorar un texto. Pregúntame para quién es y qué necesito decir.",
                                ),
                            ),
                            (
                                LucideIconName::FileText,
                                crate::i18n::t("Summarize file or PDF", "Resumir archivo o PDF"),
                                crate::i18n::t(
                                    "Attach a document or image and I'll explain it",
                                    "Adjunta un documento o imagen y te lo explico",
                                ),
                                "__ATTACH__",
                            ),
                            (
                                LucideIconName::Monitor,
                                crate::i18n::t("Help on my PC", "Ayudarme en mi PC"),
                                crate::i18n::t(
                                    "See my screen and help me with my work",
                                    "Ve mi pantalla y me ayuda con mi trabajo",
                                ),
                                crate::i18n::tr(
                                    self.ui_language,
                                    "Help me with a task on my computer. Look at what I have open and tell me how to proceed.",
                                    "Ayúdame con una tarea en mi computadora. Mira lo que tengo abierto y dime cómo seguimos.",
                                ),
                            ),
                        ]
                        .into_iter()
                        .enumerate()
                        .map(|(ix, (icon, label, subtitle, prompt))| {
                            div()
                                .id(("hero-starter", ix))
                                .flex_1()
                                .min_w(card_min_w)
                                .max_w_full()
                                .flex().flex_col().items_center().justify_center()
                                .px_3p5()
                                .py_3()
                                .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                .cursor_pointer()
                                .border_1()
                                .border_color(card_border)
                                .bg(card_bg)
                                .hover(move |s| s.bg(card_hover_bg).border_color(card_selected_border))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if prompt == "__ATTACH__" {
                                        this.attach_files_dialog(cx);
                                    } else if prompt == "__CANVA__" {
                                        if let Some(preset) = orchestrator_runtime::presets::resolve_preset(
                                            "canva-studio",
                                            Some(&this.working_dir),
                                        ) {
                                            this.active_preset_id = Some(preset.id);
                                            this.active_preset_instructions =
                                                (!preset.system_instructions.trim().is_empty())
                                                    .then_some(preset.system_instructions);
                                        }
                                        let p = orchestrator_runtime::slash::build_canva_template_prompt("");
                                        this.quick_send(&p, window, cx);
                                    } else {
                                        this.quick_send(prompt, window, cx);
                                    }
                                }))
                                .child(
                                    v_flex().w_full().items_center().text_center()
                                        .gap_1()
                                        .child(
                                            h_flex().justify_center()
                                                .items_center()
                                                .gap_1p5()
                                                .child(Icon::new(icon).xsmall().text_color(fg))
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(fg)
                                                        .child(label),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(11.))
                                                .text_color(muted)
                                                .child(subtitle),
                                        ),
                                )
                        }),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .max_w(ui_px(780.))
                    .gap_2()
                    .flex_wrap()
                    .justify_center()
                    .items_center()
                    .when(!any_ready, |row| {
                        row.child(
                            Button::new("hero-simple-setup-ai")
                                .xsmall()
                                .outline()
                                .icon(LucideIconName::Sparkles)
                                .label(crate::i18n::t(
                                    "Connect your AI in 1 click",
                                    "Conectar tu IA en 1 clic",
                                ))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.active_modal = Some(ActiveModal::Onboarding);
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        Button::new("hero-switch-dev-mode")
                            .xsmall()
                            .ghost()
                            .label(crate::i18n::t(
                                "Switch to Developer mode",
                                "Cambiar a modo Programador",
                            ))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.change_space(0, false, window, cx);
                            })),
                    ),
            )
    }

    /// Derives a harmonious 3-stop luminous aura palette from the active pet's accent hue,
    /// cleanly tuned for both Light and Dark themes (and Monochrome mode).
    pub(in crate::app) fn assistant_aura_colors(
        accent_rgb: u32,
        is_dark: bool,
        mono: bool,
        muted: gpui::Hsla,
    ) -> (gpui::Hsla, gpui::Hsla, gpui::Hsla) {
        if mono {
            let h = muted.hue.into_positive_degrees() / 360.0;
            let base = if is_dark {
                gpui::hsla(h, 0.04, 0.72, 1.0)
            } else {
                gpui::hsla(h, 0.04, 0.42, 1.0)
            };
            return (base, base, base);
        }
        let raw = gpui::rgb_to_hsla(rgb(accent_rgb));
        let h = raw.hue.into_positive_degrees() / 360.0;
        let sat = if raw.saturation < 0.14 {
            // Soft Ice/Pearl accents get a gentle ethereal cool-lavender sheen.
            0.38
        } else {
            raw.saturation.clamp(0.45, 0.88)
        };
        let l_main = if is_dark {
            raw.lightness.clamp(0.52, 0.68)
        } else {
            raw.lightness.clamp(0.48, 0.64)
        };
        let primary = gpui::hsla(h, sat, l_main, 1.0);
        let secondary = gpui::hsla((h + 0.075).rem_euclid(1.0), (sat * 0.92).min(0.86), l_main, 1.0);
        let tertiary = gpui::hsla((h - 0.065).rem_euclid(1.0), (sat * 0.85).min(0.82), l_main, 1.0);
        (primary, secondary, tertiary)
    }

    /// Full-window per-pet ambient aura & mesh glow painted behind the entire Cockpit workspace
    /// (sidebar, header, chat, and right panel) so it never clips as a center-column block.
    /// Uses soft multi-band radial falloff + full-bleed linear washes with zero hard edges.
    pub(in crate::app) fn render_assistant_aura_backdrop(
        &self,
        is_empty: bool,
        outer_r: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let bot = self.active_bot();
        let is_dark = cx.theme().is_dark();
        let mono = self.theme_monochrome_accent;
        let (primary, secondary, tertiary) = Self::assistant_aura_colors(
            bot.accent_rgb_u32(),
            is_dark,
            mono,
            cx.theme().muted_foreground,
        );

        let wash_top = if is_empty {
            if is_dark { 0.16 } else { 0.15 }
        } else if is_dark {
            0.10
        } else {
            0.09
        };
        let glow_strength = if is_empty {
            if is_dark { 0.18 } else { 0.17 }
        } else if is_dark {
            0.10
        } else {
            0.09
        };

        let vertical_wash = gpui::linear_gradient(
            180.,
            gpui::linear_color_stop(primary.opacity(wash_top), 0.0),
            gpui::linear_color_stop(secondary.opacity(0.0), if is_empty { 0.78 } else { 0.48 }),
        );
        let diagonal_mesh = gpui::linear_gradient(
            135.,
            gpui::linear_color_stop(tertiary.opacity(wash_top * 0.65), 0.0),
            gpui::linear_color_stop(primary.opacity(0.0), 0.64),
        );
        let counter_mesh = gpui::linear_gradient(
            225.,
            gpui::linear_color_stop(secondary.opacity(wash_top * 0.48), 0.0),
            gpui::linear_color_stop(tertiary.opacity(0.0), 0.56),
        );

        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .when(outer_r > 0.0, |d| d.rounded(ui_px(outer_r)))
            .child(div().absolute().inset_0().bg(vertical_wash))
            .child(div().absolute().inset_0().bg(diagonal_mesh))
            .child(div().absolute().inset_0().bg(counter_mesh))
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let w = f32::from(bounds.size.width);
                        let h = f32::from(bounds.size.height);
                        if w <= 1.0 || h <= 1.0 {
                            return;
                        }
                        // Paint smooth concentric radial bands so the glow feathers seamlessly
                        // across the entire window without any hard ellipse outlines.
                        let paint_soft_glow = |window: &mut Window,
                                               cx_frac: f32,
                                               cy_frac: f32,
                                               rx: f32,
                                               ry: f32,
                                               color: gpui::Hsla,
                                               total_alpha: f32| {
                            const STEPS: usize = 12;
                            let step_alpha = total_alpha / STEPS as f32;
                            let center_x = f32::from(bounds.origin.x) + w * cx_frac;
                            let center_y = f32::from(bounds.origin.y) + h * cy_frac;
                            for i in 0..STEPS {
                                // Largest outer ring first, stepping smoothly inward.
                                let frac = 1.0 - (i as f32 / STEPS as f32);
                                let cur_rx = rx * frac;
                                let cur_ry = ry * frac;
                                let rect = gpui::Bounds::new(
                                    gpui::point(px(center_x - cur_rx), px(center_y - cur_ry)),
                                    gpui::size(px(cur_rx * 2.0), px(cur_ry * 2.0)),
                                );
                                // Smoothstep weighting keeps outer edge nearly imperceptible.
                                let weight = 0.45 + 0.55 * (1.0 - frac);
                                window.paint_quad(
                                    gpui::PaintQuad::new(rect)
                                        .background(color.opacity((step_alpha * weight).min(0.08)))
                                        .corner_radii(px(cur_rx.max(cur_ry))),
                                );
                            }
                        };

                        let base_rx = (w * 0.46).max(320.0);
                        let base_ry = if is_empty {
                            (h * 0.42).max(240.0)
                        } else {
                            (h * 0.28).max(170.0)
                        };
                        let main_cy = if is_empty { 0.34 } else { 0.08 };
                        paint_soft_glow(window, 0.50, main_cy, base_rx, base_ry, primary, glow_strength);
                        paint_soft_glow(
                            window,
                            0.28,
                            if is_empty { 0.26 } else { 0.04 },
                            base_rx * 0.72,
                            base_ry * 0.78,
                            tertiary,
                            glow_strength * 0.55,
                        );
                        paint_soft_glow(
                            window,
                            0.74,
                            if is_empty { 0.30 } else { 0.06 },
                            base_rx * 0.68,
                            base_ry * 0.74,
                            secondary,
                            glow_strength * 0.55,
                        );
                    },
                )
                .absolute()
                .inset_0(),
            )
    }

    /// Differentiated Assistant Chat centered empty-state hero:
    /// Live animated pet with concentric aura rings, Plus Jakarta Sans greeting with
    /// accent highlight word, 3 independent preset toggles, and contextual starter pills.
    pub(in crate::app) fn render_assistant_welcome_hero(
        &self,
        chat_area_w: f32,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let bot = self.active_bot();
        let profile_id = bot.profile_id;
        let pet_id = desktop_pet::effective_pet_id(bot);
        let name = bot.display_name().to_owned();
        let tagline = if bot.enabled {
            bot.role_tagline.clone()
        } else {
            crate::i18n::t("Companion paused", "Mascota en pausa").to_string()
        };
        let memory_count = bot.memory_notes.len();
        let compact = chat_area_w < 500.;
        let english = self.ui_language.code() == "en";
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let pal = crate::theme::current_palette();
        let (primary, secondary, _) = Self::assistant_aura_colors(
            bot.accent_rgb_u32(),
            is_dark,
            pal.monochrome,
            muted,
        );
        let preset_state = desktop_pet::presets::current_presets(cx);

        let pet_side = if compact { 78. } else { 96. };
        let halo_outer = pet_side + 36.;
        let halo_inner = pet_side + 16.;
        let title_px = if compact { 22. } else { 27. };

        let is_out = self.is_companion_visible(profile_id, self.active_thread);
        let pet_tip = if is_out {
            crate::i18n::t(
                "On screen — click to tuck back in",
                "En pantalla — haz clic para guardarla",
            )
        } else {
            crate::i18n::t(
                "Click to pop out companion onto screen",
                "Haz clic para sacar la mascota a la pantalla",
            )
        };
        let memory_label = if english {
            format!("Memory ({memory_count})")
        } else {
            format!("Memoria ({memory_count})")
        };

        // Contextual quick-action pills tailored to whichever independent preset(s) are active!
        let starters: [(&'static str, &'static str); 3] = if preset_state.coding {
            [
                (
                    crate::i18n::t("Debug an issue", "Depurar un error"),
                    crate::i18n::t(
                        "Help me debug an issue. Ask me for the error message and relevant code.",
                        "Ayúdame a depurar un error. Pídeme el mensaje de error y el código relevante.",
                    ),
                ),
                (
                    crate::i18n::t("Review code", "Revisar código"),
                    crate::i18n::t(
                        "Review my code for bugs, edge cases, and clarity.",
                        "Revisa mi código para detectar bugs, casos borde y mejoras de claridad.",
                    ),
                ),
                (
                    crate::i18n::t("Design architecture", "Diseñar arquitectura"),
                    crate::i18n::t(
                        "Help me plan a clean technical architecture for a new feature.",
                        "Ayúdame a planear una arquitectura técnica limpia para una nueva función.",
                    ),
                ),
            ]
        } else if preset_state.creative_designer {
            [
                (
                    crate::i18n::t("Design concept", "Concepto visual"),
                    crate::i18n::t(
                        "Help me brainstorm a bold visual direction and layout concept.",
                        "Ayúdame a idear una dirección visual y un concepto de diseño.",
                    ),
                ),
                (
                    crate::i18n::t("Polish copy", "Pulir textos"),
                    crate::i18n::t(
                        "Help me write and refine crisp, engaging copy.",
                        "Ayúdame a redactar y pulir textos claros y atractivos.",
                    ),
                ),
                (
                    crate::i18n::t("Color & typography", "Color y tipografía"),
                    crate::i18n::t(
                        "Suggest a cohesive color palette and typography pairing for my project.",
                        "Sugiéreme una paleta de color y tipografía coherentes para mi proyecto.",
                    ),
                ),
            ]
        } else {
            [
                (
                    crate::i18n::t("Plan my day", "Plan del día"),
                    crate::i18n::t(
                        "Help me prioritize these tasks for today.",
                        "Ayúdame a ordenar mis tareas de hoy por prioridad.",
                    ),
                ),
                (
                    crate::i18n::t("Draft a message", "Redactar un mensaje"),
                    crate::i18n::t(
                        "Help me draft a clear, friendly message.",
                        "Ayúdame a redactar un mensaje claro y cercano.",
                    ),
                ),
                (
                    crate::i18n::t("Brainstorm ideas", "Explorar ideas"),
                    crate::i18n::t(
                        "Help me explore fresh ideas for my project.",
                        "Ayúdame a explorar ideas nuevas para mi proyecto.",
                    ),
                ),
            ]
        };

        let greeting_prefix = if english { "Hi, I’m " } else { "Hola, soy " };
        let hero_card = v_flex()
            .w_full()
            .max_w(ui_px(760.))
            .min_w_0()
            .items_center()
            .gap_3p5()
            // Centered animated Pet hero with layered concentric per-pet aura halo!
            .child(
                div()
                    .id("assistant-hero-pet")
                    .cursor_pointer()
                    .aria_label(pet_tip)
                    .tooltip(move |window, cx| make_wrapped_tooltip(pet_tip.into(), window, cx))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.toggle_companion(profile_id, this.active_thread, w, cx);
                    }))
                    .size(ui_px(halo_outer))
                    .rounded_full()
                    .bg(primary.opacity(if is_dark { 0.12 } else { 0.11 }))
                    .border_1()
                    .border_color(primary.opacity(if is_dark { 0.24 } else { 0.20 }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .size(ui_px(halo_inner))
                            .rounded_full()
                            .bg(secondary.opacity(if is_dark { 0.14 } else { 0.13 }))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(desktop_pet::tracking_with_pose(
                                &pet_id,
                                preset_state.visual_pose(),
                                pal.monochrome,
                                pet_side,
                            )),
                    ),
            )
            // Plus Jakarta Sans greeting headline with accent-colored pet name + role tagline.
            .child(
                v_flex()
                    .w_full()
                    .min_w_0()
                    .items_center()
                    .gap_1()
                    .child(
                        h_flex()
                            .max_w_full()
                            .justify_center()
                            .items_baseline()
                            .flex_wrap()
                            .text_size(ui_px(title_px))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(div().text_color(fg).child(greeting_prefix))
                            .child(div().text_color(primary).child(name)),
                    )
                    .child(
                        div()
                            .max_w(ui_px(540.))
                            .text_xs()
                            .text_center()
                            .text_color(muted)
                            .whitespace_normal()
                            .child(tagline),
                    ),
            )
            // 3 Independent Toggleable Presets (Basic Tasks · Creative / Designer · Coding).
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .justify_center()
                    .items_center()
                    .gap_2()
                    .children(
                        desktop_pet::presets::PetPreset::ALL
                            .into_iter()
                            .enumerate()
                            .map(|(ix, preset)| {
                                let on = preset_state.is_active(preset);
                                let lbl = preset.label(english);
                                Button::new(("assistant-hero-preset", ix))
                                    .small()
                                    .ghost()
                                    .h(ui_px(31.))
                                    .px_3()
                                    .rounded_full()
                                    .border_1()
                                    .when(on, |b| {
                                        b.border_color(primary.opacity(0.68)).bg(primary.opacity(
                                            if is_dark { 0.24 } else { 0.16 },
                                        ))
                                    })
                                    .when(!on, |b| b.border_color(pal.hairline).bg(pal.pill_bg))
                            .toggled(on)
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Icon::new(preset.icon())
                                            .size(ui_px(13.))
                                            .flex_shrink_0()
                                            .text_color(if on { primary } else { muted }),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(if on {
                                                gpui::FontWeight::SEMIBOLD
                                            } else {
                                                gpui::FontWeight::MEDIUM
                                            })
                                            .text_color(if on { fg } else { muted })
                                            .child(lbl),
                                    ),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_pet_preset(preset, this.active_thread, cx);
                            }))
                    })),
            )
            // Quick action suggestion pills with subtle pet-tinted glow + Memory & Customize pills.
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .justify_center()
                    .items_center()
                    .gap_2()
                    .children(starters.into_iter().enumerate().map(|(i, (label, prompt))| {
                        let pill_bg = primary.opacity(if is_dark { 0.08 } else { 0.07 });
                        let pill_hover = primary.opacity(if is_dark { 0.16 } else { 0.13 });
                        let pill_border = primary.opacity(if is_dark { 0.26 } else { 0.22 });
                        Button::new(("assistant-starter", i))
                            .small()
                            .ghost()
                            .h(ui_px(30.))
                            .px_3()
                            .rounded_full()
                            .bg(pill_bg)
                            .border_1()
                            .border_color(pill_border)
                            .hover(move |s| s.bg(pill_hover))
                            .label(label)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.prompt_input.update(cx, |input, cx| {
                                    let draft = input.value();
                                    let text = if draft.is_empty() {
                                        prompt.to_string()
                                    } else {
                                        format!("{prompt}\n{draft}")
                                    };
                                    input.set_value(text, window, cx);
                                    input.focus(window, cx);
                                });
                            }))
                    }))
                    .child(
                        Button::new("assistant-hero-memory")
                            .xsmall()
                            .ghost()
                            .h(ui_px(28.))
                            .px_2p5()
                            .rounded_full()
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Icon::empty()
                                            .data(desktop_pet::controls_memory_svg())
                                            .size(ui_px(12.))
                                            .text_color(muted),
                                    )
                                    .child(div().text_size(ui_px(11.)).text_color(muted).child(memory_label)),
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_bot_memory_modal(profile_id, window, cx);
                            })),
                    )
                    .child(
                        Button::new("assistant-hero-customize")
                            .xsmall()
                            .ghost()
                            .h(ui_px(28.))
                            .px_2p5()
                            .rounded_full()
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .icon(LucideIconName::Pencil)
                            .label(crate::i18n::t("Customize", "Personalizar"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_assistant_bot_modal(window, cx);
                            })),
                    ),
            );

        crate::theme::motion::reveal(hero_card, "assistant-welcome-hero-in").into_any_element()
    }

}
