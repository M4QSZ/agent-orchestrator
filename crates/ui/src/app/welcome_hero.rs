//! Pantalla inicial de bienvenida con accesos rápidos y sugerencias.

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
                    .child(self.welcome_project_switcher(project, chat_area_w, cx))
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
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.set_simple_mode(false, cx);
                            })),
                    ),
            )
    }

}
