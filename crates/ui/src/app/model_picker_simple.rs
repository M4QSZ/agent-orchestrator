//! Selector simplificado de IA (Modo Simple) con deslizador de ritmo en 3 niveles.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_simple_model_popover(
        &self,
        current: &ActiveModel,
        _dot: gpui::Rgba,
        compact: bool,
        tight: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark_trig = cx.theme().is_dark();
        let auto_mode = self.automatic_model();
        let pace_now = self.simple_pace_index();
        let pace_tag = match pace_now {
            0 => Some(crate::i18n::t("Fast", "Rápido")),
            2 => Some(crate::i18n::t("Deep", "Profundo")),
            _ => None,
        };
        let auto_dec = if auto_mode {
            let draft_txt = self.prompt_input.read(cx).value().to_string();
            let has_imgs = self.attachments.iter().any(|a| a.is_image);
            if pace_now == 0 {
                self.pick_fast_healthy_model()
                    .map(|(m, _)| (m.kind, m.id, m.label))
                    .or_else(|| {
                        self.live_routing_preview(&draft_txt, has_imgs)
                            .map(|d| (d.kind, d.model_id, d.label))
                    })
            } else {
                self.live_routing_preview(&draft_txt, has_imgs)
                    .map(|d| (d.kind, d.model_id, d.label))
            }
        } else {
            None
        };
        let current_hover = if auto_mode {
            if let Some((_, _, lbl)) = &auto_dec {
                if crate::i18n::current() == crate::i18n::UiLanguage::En {
                    format!(
                        "Auto Mode · will use {lbl}\nPicks the best AI you have connected and calls subagents when helpful."
                    )
                } else {
                    format!(
                        "Modo Automático · usará {lbl}\nElige la mejor IA que tienes conectada y llama subagentes si conviene."
                    )
                }
            } else {
                crate::i18n::t(
                    "Auto Mode: picks the best AI you have connected and calls subagents when helpful.",
                    "Modo Automático: elige la mejor IA que tienes conectada y llama subagentes si conviene.",
                )
                .into()
            }
        } else if crate::i18n::current() == crate::i18n::UiLanguage::En {
            format!(
                "{} · click to adjust pace or switch between your connected AIs",
                current.label
            )
        } else {
            format!(
                "{} · clic para ajustar el ritmo o cambiar entre tus IAs conectadas",
                current.label
            )
        };
        let trigger_kind = auto_dec.as_ref().map(|(k, _, _)| *k).unwrap_or(current.kind);
        let trigger_model_hint = match &auto_dec {
            Some((_, id, lbl)) => format!("{id} {lbl}"),
            None => format!("{} {}", current.id, current.label),
        };
        let trigger_dot = crate::usage_ring::brand_accent_for_model(
            trigger_kind,
            &trigger_model_hint,
            is_dark_trig,
        );
        let trigger_label = if auto_mode {
            match &auto_dec {
                Some((k, _, lbl)) => format!("Auto · {}", compact_model_label(*k, lbl)),
                None => crate::i18n::t("Automatic", "Automático").into(),
            }
        } else {
            compact_model_label(current.kind, &current.label)
        };
        let view = cx.entity().clone();
        let search_input = self.model_search_input.clone();
        let muted_trig = cx.theme().muted_foreground;

        style_menu_popover(
            Popover::new("simple-model-switcher-popover").anchor(Anchor::BottomLeft),
            is_dark_trig,
        )
        .trigger(
            Button::new("simple-model-switcher-trigger")
                .xsmall()
                .ghost()
                .rounded_full()
                .tooltip(current_hover)
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                    if this.model_picker_browse || this.model_picker_options {
                        this.model_picker_browse = false;
                        this.model_picker_options = false;
                        cx.notify();
                    }
                }))
                .child(
                    h_flex()
                        .items_center()
                        .gap_1p5()
                        .child(crate::usage_ring::provider_mark_for_model(
                            trigger_kind,
                            &trigger_model_hint,
                            trigger_dot,
                            13.,
                        ))
                        .child(
                            div()
                                .max_w(crate::readability::ui_px(if tight { 90. } else if compact { 118. } else { 160. }))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .truncate()
                                .child(trigger_label),
                        )
                        .when(!compact, |row| {
                            row.when_some(pace_tag, |row, tag| {
                                row.child(
                                    div()
                                        .text_size(crate::readability::ui_px(11.))
                                        .text_color(muted_trig)
                                        .child(tag),
                                )
                            })
                        })
                        .when(!tight, |row| row.child(Icon::new(LucideIconName::ChevronDown).xsmall())),
                ),
        )
        .content(move |_, window, pop_cx| {
            let (connected_models, selected_ix, telemetry_snap, auto_mode, pace_ix, cur_m, browse_models, auto_preview_lbl) = {
                let app = view.read(pop_cx);
                let all = app.available_models();
                let cur_m = app.current_model();
                let sel = all.iter().position(|m| m.kind == cur_m.kind && m.id == cur_m.id);
                let connected: Vec<(usize, ActiveModel)> = all
                    .into_iter()
                    .enumerate()
                    .filter(|(_, m)| (app.coordinating() || routing::single_model(m))
                        && app.is_model_connected_for_picker(m, true))
                    .collect();
                let pace = app.simple_pace_index();
                let preview = if app.automatic_model() {
                    if pace == 0 {
                        app.pick_fast_healthy_model()
                            .map(|(m, _)| (m.kind, m.id, m.label))
                    } else {
                        let draft = app.prompt_input.read(pop_cx).value().to_string();
                        let imgs = app.attachments.iter().any(|a| a.is_image);
                        app.live_routing_preview(&draft, imgs)
                            .map(|d| (d.kind, d.model_id, d.label))
                    }
                } else {
                    None
                };
                (
                    connected,
                    sel,
                    app.account_telemetry.clone(),
                    app.automatic_model(),
                    pace,
                    cur_m,
                    app.model_picker_browse,
                    preview,
                )
            };
            let is_dark = pop_cx.theme().is_dark();
            let pal = crate::theme::current_palette();
            let muted = pop_cx.theme().muted_foreground;
            let fg = pop_cx.theme().foreground;
            let hairline = pal.hairline;
            let hairline_strong = pal.border;
            let surface_subtle = pal.pill_bg;
            let surface_elevated = pal.row_active;
            let hover_bg = pal.row_hover;
            let cc_track_bg = pal.pill_bg;
            let free_col = pal.ok;
            let tint = |c: gpui::Rgba, a: f32| gpui::Rgba { alpha: a, ..c };

            let friendly_provider = |m: &ActiveModel| -> &'static str {
                match m.kind {
                    AgentKind::ClaudeCode => "Claude",
                    AgentKind::CodexCli => "ChatGPT",
                    AgentKind::Antigravity => "Gemini",
                    AgentKind::OpenCode if m.id.starts_with("github-copilot/") => "Copilot",
                    AgentKind::OpenCode if m.id.starts_with("openrouter/") => "OpenRouter",
                    AgentKind::OpenCode => crate::i18n::t("Free", "Gratis"),
                }
            };

            let view_browse = view.clone();
            let view_back = view.clone();

            let pop_w = clamped_popover_w(POPOVER_MENU_W, window);
            let pop_max_h = clamped_popover_max_h(POPOVER_MENU_MAX_H, window);
            // Stage 1: Clean current AI hero + simplified 3-stop Control Center slider
            let _ = (&tint, &friendly_provider);
            if !browse_models {
                return render_simple_picker_stage1(
                    view.clone(),
                    view_browse,
                    cur_m,
                    selected_ix,
                    auto_mode,
                    auto_preview_lbl,
                    pace_ix,
                    &telemetry_snap,
                    is_dark,
                    muted,
                    fg,
                    hairline,
                    hairline_strong,
                    surface_subtle,
                    surface_elevated,
                    hover_bg,
                    cc_track_bg,
                    free_col,
                    pop_w,
                    pop_max_h,
                    |pop, w, cx| pop.dismiss(w, cx),
                    pop_cx,
                );
            }

            render_simple_picker_stage2(
                view.clone(),
                view_back,
                search_input.clone(),
                connected_models,
                selected_ix,
                &telemetry_snap,
                auto_mode,
                is_dark,
                muted,
                fg,
                hairline,
                hairline_strong,
                surface_subtle,
                surface_elevated,
                hover_bg,
                free_col,
                pop_w,
                pop_max_h,
                |pop, w, cx| pop.dismiss(w, cx),
                pop_cx,
            )
        })
    }

}
