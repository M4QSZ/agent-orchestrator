//! Selector avanzado de modelos con búsqueda, esfuerzo, cuotas y secciones por plan.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_model_popover(
        &self,
        current: &ActiveModel,
        _dot: gpui::Rgba,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark_trig = cx.theme().is_dark();
        let auto_mode = self.automatic_model();
        let cur_effort = self.current_effort();
        let effort_tag = (!current.efforts.is_empty()).then(|| effort_label(cur_effort));
        let models_syncing = self.models_syncing;
        let discovered_count = self.discovered_models.len();
        let auto_dec = if auto_mode {
            let draft_txt = self.prompt_input.read(cx).value().to_string();
            let has_imgs = self.attachments.iter().any(|a| a.is_image);
            self.live_routing_preview(&draft_txt, has_imgs)
        } else {
            None
        };
        let current_hover = if auto_mode {
            if let Some(d) = &auto_dec {
                format!(
                    "Modo Automático ON (Ahorro + Más Capaz)\n• Usará: {} · {}\n• Razón: {}\n• Cambia al instante según lo que escribas y los tokens libres de cada IA.",
                    kind_short(d.kind),
                    d.label,
                    d.reason
                )
            } else {
                "Modo Automático ON: elige la IA más capaz y económica según cuotas reales.".into()
            }
        } else {
            self.exact_model_usage_hover(current)
        };
        let trigger_kind = if auto_mode {
            auto_dec.as_ref().map(|d| d.kind).unwrap_or(current.kind)
        } else {
            current.kind
        };
        let trigger_model_hint = if auto_mode {
            auto_dec
                .as_ref()
                .map(|d| format!("{} {}", d.model_id, d.label))
                .unwrap_or_else(|| format!("{} {}", current.id, current.label))
        } else {
            format!("{} {}", current.id, current.label)
        };
        let trigger_dot = crate::usage_ring::brand_accent_for_model(
            trigger_kind,
            &trigger_model_hint,
            is_dark_trig,
        );
        let trigger_label = if auto_mode {
            match &auto_dec {
                Some(d) => format!("Auto · {}", d.label),
                None => "Auto".into(),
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
            Popover::new("model-switcher-popover")
                .anchor(Anchor::BottomLeft),
            is_dark_trig,
        )
            .trigger(
                Button::new("model-switcher-trigger")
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
                            .child(div().max_w(px(155.)).font_weight(gpui::FontWeight::MEDIUM).truncate().child(trigger_label))
                            .when_some(effort_tag, |row, tag| {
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
                let (models_list, selected_ix, model_tips, telemetry_snap, active_provider, active_filter, auto_mode, pop_effort, cur_m, browse_models): (
                    Vec<ActiveModel>,
                    Option<usize>,
                    Vec<String>,
                    [Option<accounts::AccountTelemetry>; 4],
                    Option<&'static str>,
                    Option<&'static str>,
                    bool,
                    Option<&'static str>,
                    ActiveModel,
                    bool,
                ) = {
                    let app = view.read(pop_cx);
                    let list = app.available_models();
                    let cur_m = app.current_model();
                    let sel = list.iter().position(|m| m.kind == cur_m.kind && m.id == cur_m.id);
                    let tips = list
                        .iter()
                        .map(|m| app.exact_model_usage_hover(m))
                        .collect();
                    (
                        list,
                        sel,
                        tips,
                        app.account_telemetry.clone(),
                        app.model_provider_tab,
                        app.model_specialty_filter,
                        app.automatic_model(),
                        app.current_effort(),
                        cur_m,
                        app.model_picker_browse,
                    )
                };
                let search_q = search_input.read(pop_cx).value().trim().to_ascii_lowercase();
                let is_dark = pop_cx.theme().is_dark();
                let muted = pop_cx.theme().muted_foreground;
                let fg = pop_cx.theme().foreground;

                // Clean minimal tokens + subtle brand tint helper
                let hairline = if is_dark { rgba(0xffffff14) } else { rgba(0x00000012) };
                let hairline_strong = if is_dark { rgba(0xffffff24) } else { rgba(0x0000001e) };
                let surface_subtle = if is_dark { rgba(0xffffff07) } else { rgba(0x00000005) };
                let surface_elevated = if is_dark { rgba(0xffffff13) } else { rgba(0x0000000d) };
                let hover_bg = if is_dark { rgba(0xffffff0d) } else { rgba(0x00000008) };
                let rail_bg = if is_dark { rgba(0xffffff14) } else { rgba(0x00000010) };
                let cc_track_bg = if is_dark { rgba(0xffffff0b) } else { rgba(0x00000009) };
                let tint = |c: gpui::Rgba, a: f32| gpui::Rgba { alpha: a, ..c };

                let view_add = view.clone();
                let view_cmp = view.clone();
                let view_sync = view.clone();
                let view_browse = view.clone();
                let view_back = view.clone();

                // Stage 1: macOS Control Center style — clean model hero + tactile liquid effort bar
                let _ = &tint;
                if !browse_models {
                    return render_model_picker_stage1(
                        view.clone(),
                        view_browse,
                        cur_m,
                        auto_mode,
                        pop_effort,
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
                        pop_cx,
                    );
                }

                render_model_picker_stage2(
                    view.clone(),
                    view_add,
                    view_cmp,
                    view_sync,
                    view_back,
                    search_input.clone(),
                    search_q,
                    models_list,
                    selected_ix,
                    model_tips,
                    telemetry_snap,
                    active_provider,
                    active_filter,
                    auto_mode,
                    models_syncing,
                    discovered_count,
                    is_dark,
                    muted,
                    fg,
                    hairline,
                    hairline_strong,
                    surface_subtle,
                    surface_elevated,
                    hover_bg,
                    rail_bg,
                    |pop, w, cx| pop.dismiss(w, cx),
                    pop_cx,
                )
            })
    }


}
