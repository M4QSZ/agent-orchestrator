//! Pantalla inicial de bienvenida con accesos rápidos y sugerencias.

use super::*;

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

        let pal = crate::theme::current_palette();
        let pill_bg = pal.pill_bg;
        let pill_border = pal.hairline;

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
            .max_w(px(780.))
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
                            .text_size(px(title_px))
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
            .when(!simple, |hero| {
                hero.child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .gap_2()
                        .flex_wrap()
                        .justify_center()
                        .items_center()
                        .child(
                            h_flex()
                                .gap_1p5()
                                .px_2p5()
                                .py_1()
                                .rounded_full()
                                .bg(pill_bg)
                                .border_1()
                                .border_color(pill_border)
                                .items_center()
                                .text_xs()
                                .text_color(muted)
                                .child(Icon::new(LucideIconName::FolderOpen).xsmall().text_color(muted))
                                .child(project),
                        )
                        .child(
                            h_flex()
                                .gap_1p5()
                                .px_2p5()
                                .py_1()
                                .rounded_full()
                                .bg(pill_bg)
                                .border_1()
                                .border_color(pill_border)
                                .items_center()
                                .text_xs()
                                .text_color(muted)
                                .child(Icon::new(LucideIconName::Sparkles).xsmall().text_color(muted))
                                .child(mode_badge),
                        ),
                )
            })
    }

    /// Tarjetas de accesos rápidos debajo de la barra de chat en Modo Simple.
    pub(in crate::app) fn render_welcome_hero_cards(&self, chat_area_w: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let card_min_w = if chat_area_w < 540.0 { px(180.) } else { px(260.) };

        let pal = crate::theme::current_palette();
        let card_bg = pal.glass_card_bg();
        let card_hover_bg = pal.row_active;
        let card_border = pal.glass_border();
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
                    .max_w(px(780.))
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
                                .px_3p5()
                                .py_3()
                                .rounded(crate::theme::radius::surface()).rounded_smoothing_ios()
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
                                    v_flex()
                                        .gap_1()
                                        .child(
                                            h_flex()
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
                                                .text_size(px(11.))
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
                    .max_w(px(780.))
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
