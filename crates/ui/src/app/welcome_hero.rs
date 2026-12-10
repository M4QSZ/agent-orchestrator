//! Pantalla inicial de bienvenida con accesos rápidos y sugerencias.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_welcome_hero(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let project = if is_general_chat_dir(&self.working_dir) {
            crate::i18n::t("No project", "Sin proyecto").to_string()
        } else {
            short_file_label(&self.working_dir.to_string_lossy())
        };

        let pal = crate::theme::current_palette();
        let all_avail = self.available_models();
        let tile_bg = pal.card;
        let tile_border = pal.border;
        let tile_fg = pal.fg;
        let pill_bg = pal.pill_bg;
        let pill_border = pal.border;
        let card_bg = pal.row_hover;
        let card_selected_bg = pal.pill_active_bg;
        let card_hover_bg = pal.row_active;
        let card_border = pal.border;
        let card_selected_border = pal.row_active_border;
        let kbd_bg = pal.pill_bg;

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
            .min_w_0()
            .min_h(px(440.))
            .overflow_x_hidden()
            .items_center()
            .justify_center()
            .px_6()
            .py_10()
            .gap_7()
            .child(
                // Hero brand mark + headline + quiet workspace context
                v_flex()
                    .w_full()
                    .max_w(px(720.))
                    .min_w_0()
                    .items_center()
                    .gap_3p5()
                    .child(
                        div()
                            .w(px(58.))
                            .h(px(58.))
                            .rounded_2xl()
                            .bg(tile_bg)
                            .border_1()
                            .border_color(tile_border)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Icon::empty()
                                    .data(COCKPIT_LOGO_SVG)
                                    .size(px(30.))
                                    .text_color(tile_fg),
                            ),
                    )
                    .child(
                        v_flex()
                            .w_full()
                            .min_w_0()
                            .gap_1()
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .text_size(px(28.))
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
                    }),
            )
            .when(!simple, |root| {
                root.child(
                    // Quick 1-click engine cards with real brand SVGs + role subtitle
                    h_flex()
                        .w_full()
                        .max_w(px(720.))
                        .gap_2()
                        .flex_wrap()
                        .justify_center()
                        .children(
                            [
                                ("Opus 5.5", crate::i18n::t("Architecture", "Arquitectura"), &["claude-opus-5-5", "claude-sonnet-5-5"][..], AgentKind::ClaudeCode),
                                ("GPT-6.2 Sol", crate::i18n::t("Daily coding", "Código diario"), &["gpt-6.2-sol", "gpt-6.1-sol"][..], AgentKind::CodexCli),
                                ("Gemini 4 Neon", crate::i18n::t("Multimodal", "Multimodal"), &["gemini-4-neon", "gemini-4-carbon", "gemini-4-hydrogen"][..], AgentKind::Antigravity),
                                ("DeepSeek V4.1", crate::i18n::t("Free $0", "Gratis $0"), &["opencode/deepseek-v4.1-flash-free", "opencode/big-pickle"][..], AgentKind::OpenCode),
                            ]
                            .into_iter()
                            .enumerate()
                            .map(|(ix, (title, role, preferred_ids, kind))| {
                                let target_ix = preferred_ids
                                    .iter()
                                    .find_map(|pid| all_avail.iter().position(|m| m.kind == kind && m.id == *pid))
                                    .or_else(|| all_avail.iter().position(|m| m.kind == kind && !m.id.is_empty()))
                                    .or_else(|| all_avail.iter().position(|m| m.kind == kind))
                                    .unwrap_or(0);
                                let model_hint = all_avail
                                    .get(target_ix)
                                    .map(|m| format!("{} {}", m.id, m.label))
                                    .unwrap_or_else(|| title.to_string());
                                let hero_model = all_avail.get(target_ix).cloned();
                                let display_title = hero_model
                                    .as_ref()
                                    .map(|m| compact_model_label(m.kind, &m.label))
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or_else(|| title.to_string());
                                let hero_tel = self.account_telemetry[kind_slot(kind)]
                                    .clone()
                                    .unwrap_or_default();
                                let selected = !self.automatic_model() && self.selected_model_ix == target_ix;
                                let brand_color = crate::usage_ring::brand_accent_for_model(kind, &model_hint, is_dark);

                                div()
                                    .id(("hero-model", ix))
                                    .when_some(hero_model, |d, m| {
                                        d.tooltip(move |w, cx| {
                                            make_model_hover_card(m.clone(), hero_tel.clone(), w, cx)
                                        })
                                    })
                                    .min_w(px(160.))
                                    .px_3()
                                    .py_2p5()
                                    .rounded_xl()
                                    .cursor_pointer()
                                    .border_1()
                                    .border_color(if selected {
                                        card_selected_border
                                    } else {
                                        card_border
                                    })
                                    .bg(if selected {
                                        card_selected_bg
                                    } else {
                                        card_bg
                                    })
                                    .hover(move |s| s.bg(card_hover_bg))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.set_model_selection(Some(target_ix), false, None);
                                        this.prompt_input.update(cx, |i, cx| i.focus(window, cx));
                                        cx.notify();
                                    }))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_2p5()
                                            .child(crate::usage_ring::provider_mark_for_model(
                                                kind,
                                                &model_hint,
                                                brand_color,
                                                16.0,
                                            ))
                                            .child(
                                                v_flex()
                                                    .gap_0p5()
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(if selected {
                                                                gpui::FontWeight::SEMIBOLD
                                                            } else {
                                                                gpui::FontWeight::MEDIUM
                                                            })
                                                            .text_color(fg)
                                                            .child(display_title),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(10.5))
                                                            .text_color(muted)
                                                            .child(role),
                                                    ),
                                            ),
                                    )
                            }),
                        ),
                )
            })
            .child(
                // Clean starter action cards (2x2 in Simple Mode incl. Canva Studio, 3 in Pro Mode)
                h_flex()
                    .w_full()
                    .max_w(px(720.))
                    .gap_2p5()
                    .flex_wrap()
                    .justify_center()
                    .children(
                        (if simple {
                            vec![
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
                                    "Ayúdame a redactar o mejorar un texto. Pregúntame para quién es y qué necesito decir.",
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
                                    "Ayúdame con una tarea en mi computadora. Mira lo que tengo abierto y dime cómo seguimos.",
                                ),
                            ]
                        } else {
                            vec![
                                (
                                    LucideIconName::Search,
                                    crate::i18n::t("Explore project", "Explorar proyecto"),
                                    crate::i18n::t(
                                        "Summarize architecture and key files",
                                        "Resume arquitectura y archivos clave",
                                    ),
                                    "Analiza el proyecto en @./ y explícame la estructura principal.",
                                ),
                                (
                                    LucideIconName::Bug,
                                    crate::i18n::t("Find & fix bugs", "Buscar y corregir bugs"),
                                    crate::i18n::t(
                                        "Audit errors and risks in the codebase",
                                        "Audita errores y riesgos en el código",
                                    ),
                                    "Revisa el código de @./ en busca de errores o problemas potenciales.",
                                ),
                                (
                                    LucideIconName::MessageSquarePlus,
                                    crate::i18n::t("Import conversation", "Traer conversación"),
                                    crate::i18n::t(
                                        "Import history from Claude, Codex, or AGY",
                                        "Importa historial de Claude, Codex o AGY",
                                    ),
                                    "__IMPORT__",
                                ),
                            ]
                        })
                        .into_iter()
                        .enumerate()
                        .map(|(ix, (icon, label, subtitle, prompt))| {
                            div()
                                .id(("hero-starter", ix))
                                .flex_1()
                                .min_w(if simple { px(290.) } else { px(210.) })
                                .px_3p5()
                                .py_3()
                                .rounded_xl()
                                .cursor_pointer()
                                .border_1()
                                .border_color(card_border)
                                .bg(card_bg)
                                .hover(move |s| s.bg(card_hover_bg).border_color(card_selected_border))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if prompt == "__IMPORT__" {
                                        this.open_import_history(cx);
                                    } else if prompt == "__ATTACH__" {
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
            .when(simple, |root| {
                let any_ready = self
                    .account_telemetry
                    .iter()
                    .any(|t| t.as_ref().is_some_and(|acc| acc.logged_in));
                root.child(
                    h_flex()
                        .w_full()
                        .max_w(px(720.))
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
            })
            .when(!simple, |root| {
                root.child(
                    // Quiet keyboard shortcuts strip
                    h_flex()
                        .w_full()
                        .max_w(px(720.))
                        .min_w_0()
                        .gap_3()
                        .flex_wrap()
                        .justify_center()
                        .items_center()
                        .text_size(px(11.))
                        .text_color(muted)
                        .children(
                            [
                                ("Enter", crate::i18n::t("send", "enviar")),
                                ("/", crate::i18n::t("commands", "comandos")),
                                ("@", crate::i18n::t("files", "archivos")),
                                ("Ctrl+K", crate::i18n::t("palette", "paleta")),
                            ]
                            .into_iter()
                            .map(|(key, action)| {
                                h_flex()
                                    .gap_1()
                                    .items_center()
                                    .child(
                                        div()
                                            .px_1p5()
                                            .py_0p5()
                                            .rounded_md()
                                            .bg(kbd_bg)
                                            .border_1()
                                            .border_color(pill_border)
                                            .text_size(px(10.))
                                            .font_family(crate::theme::MONO_FONT)
                                            .text_color(fg)
                                            .child(key),
                                    )
                                    .child(action)
                            }),
                        ),
                )
            })
    }

}
