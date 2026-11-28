//! Selector simplificado de IA (Modo Simple) con deslizador de ritmo en 3 niveles.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_simple_model_popover(
        &self,
        current: &ActiveModel,
        _dot: gpui::Rgba,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark_trig = cx.theme().is_dark();
        let auto_mode = self.automatic_model();
        let pace_now = self.simple_pace_index();
        let pace_tag = match pace_now {
            0 => Some("Rápido"),
            2 => Some("Profundo"),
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
                format!(
                    "Modo Automático · usará {lbl}\nElige la mejor IA que tienes conectada y llama subagentes si conviene."
                )
            } else {
                "Modo Automático: elige la mejor IA que tienes conectada y llama subagentes si conviene.".into()
            }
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
                Some((_, _, lbl)) => format!("Auto · {lbl}"),
                None => "Automático".into(),
            }
        } else {
            current.label.clone()
        };
        let pill_bg = if auto_mode {
            if is_dark_trig { rgba(0x10b9811e) } else { rgba(0x10b98114) }
        } else if is_dark_trig {
            rgba(0xffffff09)
        } else {
            rgba(0x00000005)
        };
        let pill_border = if auto_mode {
            if is_dark_trig { rgba(0x10b98148) } else { rgba(0x10b98138) }
        } else if is_dark_trig {
            rgba(0xffffff16)
        } else {
            rgba(0x00000012)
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
                .bg(pill_bg)
                .border_1()
                .border_color(pill_border)
                .tooltip(current_hover)
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                    if this.model_picker_browse {
                        this.model_picker_browse = false;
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
                                .max_w(px(160.))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .truncate()
                                .child(trigger_label),
                        )
                        .when_some(pace_tag, |row, tag| {
                            row.child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(muted_trig)
                                    .child(tag),
                            )
                        })
                        .child(Icon::new(LucideIconName::ChevronDown).xsmall()),
                ),
        )
        .content(move |_, _, pop_cx| {
            let (connected_models, selected_ix, telemetry_snap, auto_mode, pace_ix, cur_m, browse_models, auto_preview_lbl) = {
                let app = view.read(pop_cx);
                let all = app.available_models();
                let cur_m = app.current_model();
                let sel = all.iter().position(|m| m.kind == cur_m.kind && m.id == cur_m.id);
                let connected: Vec<(usize, ActiveModel)> = all
                    .into_iter()
                    .enumerate()
                    .filter(|(_, m)| app.is_model_connected_for_picker(m, true))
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
            let muted = pop_cx.theme().muted_foreground;
            let fg = pop_cx.theme().foreground;
            let hairline = if is_dark { rgba(0xffffff14) } else { rgba(0x00000012) };
            let hairline_strong = if is_dark { rgba(0xffffff24) } else { rgba(0x0000001e) };
            let surface_subtle = if is_dark { rgba(0xffffff07) } else { rgba(0x00000005) };
            let surface_elevated = if is_dark { rgba(0xffffff13) } else { rgba(0x0000000d) };
            let hover_bg = if is_dark { rgba(0xffffff0d) } else { rgba(0x00000008) };
            let cc_track_bg = if is_dark { rgba(0xffffff0b) } else { rgba(0x00000009) };
            let free_col = if is_dark { rgb(0x4ade80) } else { rgb(0x15803d) };
            let tint = |c: gpui::Rgba, a: f32| gpui::Rgba { alpha: a, ..c };

            let friendly_provider = |m: &ActiveModel| -> &'static str {
                match m.kind {
                    AgentKind::ClaudeCode => "Claude",
                    AgentKind::CodexCli => "ChatGPT",
                    AgentKind::Antigravity => "Gemini",
                    AgentKind::OpenCode if m.id.starts_with("github-copilot/") => "Copilot",
                    AgentKind::OpenCode if m.id.starts_with("openrouter/") => "OpenRouter",
                    AgentKind::OpenCode => "Gratis",
                }
            };

            let view_browse = view.clone();
            let view_back = view.clone();

            // Stage 1: Clean current AI hero + simplified 3-stop Control Center slider
            let _ = (&tint, &friendly_provider);
            if !browse_models {
                return render_simple_picker_stage1(
                    view.clone(),
                    view_browse,
                    cur_m,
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
                |pop, w, cx| pop.dismiss(w, cx),
                pop_cx,
            )
        })
    }

}
