//! Selector avanzado de modelos con búsqueda, esfuerzo, cuotas y secciones por plan.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_model_popover(
        &self,
        current: &ActiveModel,
        _dot: gpui::Rgba,
        compact: bool,
        tight: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        // #22: Keep the exact same model popover (Model + %, Effort, Coordinator) in Simple Mode.
        let is_dark_trig = cx.theme().is_dark();
        let auto_mode = self.automatic_model();
        let cur_effort = self.current_effort();
        let effort_tag = (cur_effort.is_some() || !current.efforts.is_empty()).then(|| effort_label(cur_effort));
        let models_syncing = self.models_syncing;
        let discovered_count = self.discovered_models.len();
        let auto_dec = if auto_mode {
            let draft_txt = self.prompt_input.read(cx).value().to_string();
            let has_imgs = self.attachments.iter().any(|a| a.is_image);
            self.live_routing_preview(&draft_txt, has_imgs)
        } else {
            None
        };
        let cur_for_card = current.clone();
        let tel_for_card = self.account_telemetry[kind_slot(current.kind)]
            .clone()
            .unwrap_or_default();
        let current_hover = if auto_mode {
            if let Some(d) = &auto_dec {
                if crate::i18n::current() == crate::i18n::UiLanguage::En {
                    format!(
                        "Auto Mode ON (Cost-saving + Most Capable)\n• Will use: {} · {}\n• Reason: {}\n• Switches instantly based on what you type and each AI's available tokens.",
                        kind_short(d.kind),
                        d.label,
                        d.reason
                    )
                } else {
                    format!(
                        "Modo Automático ON (Ahorro + Más Capaz)\n• Usará: {} · {}\n• Razón: {}\n• Cambia al instante según lo que escribas y los tokens libres de cada IA.",
                        kind_short(d.kind),
                        d.label,
                        d.reason
                    )
                }
            } else {
                crate::i18n::t(
                    "Auto Mode ON\nPicks the most capable and cost-effective AI based on real quotas.",
                    "Modo Automático ON\nElige la IA más capaz y económica según cuotas reales.",
                )
                .into()
            }
        } else {
            String::new()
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
                Some(d) => format!("Auto · {}", compact_model_label(d.kind, &d.label)),
                None => "Auto".into(),
            }
        } else {
            compact_model_label(current.kind, &current.label)
        };
        let view = cx.entity().clone();
        let search_input = self.model_search_input.clone();
        let muted_trig = cx.theme().muted_foreground;
        let speed_tag = match self.current_speed_tier() {
            Some("ultrafast") => Some("⚡⚡"),
            Some("fast") => Some("⚡"),
            _ => None,
        };
        let speed_color = cx.theme().primary;

        // An open picker must not carry its controls into another conversation.
        let picker_id = self.active_thread.map_or_else(
            || "model-switcher-popover".into(),
            |id| gpui::SharedString::from(format!("model-switcher-popover-{id}")),
        );
        style_menu_popover(
            Popover::new(picker_id)
                .anchor(Anchor::BottomLeft),
            is_dark_trig,
        )
            .trigger(
                Button::new("model-switcher-trigger")
                    .xsmall()
                    .ghost()
                    .rounded_full()
                    .when(auto_mode, |b| b.tooltip(current_hover))
                    .when(!auto_mode, |b| {
                        b.tooltip_view(move |w, cx| {
                            make_model_hover_card(cur_for_card.clone(), tel_for_card.clone(), w, cx)
                        })
                    })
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
                                    .max_w(ui_px(if tight { 56. } else if compact { 112. } else { 155. }))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .truncate()
                                    .child(trigger_label),
                            )
                            .when(!compact, |row| {
                                row.when_some(effort_tag, |row, tag| {
                                    row.child(
                                        div()
                                            .text_size(ui_px(11.))
                                            .text_color(muted_trig)
                                            .child(tag),
                                    )
                                })
                                .when_some(speed_tag, |row, tag| {
                                    row.child(
                                        div()
                                            .text_size(ui_px(10.5))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(speed_color)
                                            .child(tag),
                                    )
                                })
                            })
                            .when(!tight, |row| row.child(Icon::new(LucideIconName::ChevronDown).xsmall())),
                    ),
            )
            .content(move |_, window, pop_cx| {
                let (models_list, selected_ix, model_tips, telemetry_snap, active_provider, active_filter, auto_mode, pop_effort, cur_m, browse_models, show_options): (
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
                        app.model_picker_options && app.spaces.current().mode.is_programming(),
                    )
                };
                let search_q = search_input.read(pop_cx).value().trim().to_ascii_lowercase();
                let is_dark = pop_cx.theme().is_dark();
                let pal = crate::theme::current_palette();
                let muted = pop_cx.theme().muted_foreground;
                let fg = pop_cx.theme().foreground;

                // Theme-adaptive surface tokens (honors all 23 themes, High Contrast & Monochrome)
                let hairline = pal.hairline;
                let hairline_strong = pal.border;
                let surface_subtle = pal.pill_bg;
                let surface_elevated = pal.row_active;
                let hover_bg = pal.row_hover;
                let rail_bg = pal.pill_active_bg;
                let cc_track_bg = pal.pill_bg;
                let tint = |c: gpui::Rgba, a: f32| gpui::Rgba { alpha: a, ..c };

                let view_add = view.clone();
                let view_cmp = view.clone();
                let view_sync = view.clone();
                let view_browse = view.clone();
                let view_back = view.clone();

                let pop_w = clamped_popover_w(POPOVER_MENU_W, window);
                let pop_max_h = clamped_popover_max_h(POPOVER_MENU_MAX_H, window);
                // Stage 1: clean model hero + tactile effort bar
                let _ = &tint;
                let (anim_id, content) = if browse_models {
                    (
                        "model-picker-stage2-in",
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
                            pop_w,
                            pop_max_h,
                            |pop, w, cx| pop.dismiss(w, cx),
                            pop_cx,
                        ),
                    )
                } else if show_options {
                    (
                        "model-picker-options-in",
                        render_model_picker_options(
                            view.clone(),
                            cur_m.kind,
                            is_dark,
                            muted,
                            fg,
                            hairline,
                            hover_bg,
                            cc_track_bg,
                            pop_w,
                            pop_max_h,
                            pop_cx,
                        ),
                    )
                } else {
                    (
                        "model-picker-stage1-in",
                        render_model_picker_stage1(
                            view.clone(),
                            view_browse,
                            cur_m,
                            selected_ix,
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
                            pop_w,
                            pop_max_h,
                            |pop, w, cx| pop.dismiss(w, cx),
                            pop_cx,
                        ),
                    )
                };
                div()
                    .child(content)
                    .with_spring(
                        anim_id,
                        gpui::SpringAnimation::new(snappy_ui_spring()).to(1.0_f32).from(0.0_f32),
                        |el, t| {
                            let k = t.clamp(0.0, 1.0);
                            el.opacity(k).mt(ui_px(9.0 * (1.0 - k)))
                        },
                    )
                    .into_any_element()
            })
            .into_any_element()
    }


}
