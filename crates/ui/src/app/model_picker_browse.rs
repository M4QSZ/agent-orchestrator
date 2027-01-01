// cockpit-size: Etapa 2 del selector de modelos unifica búsqueda, filtros por proveedor y secciones del catálogo en una sola vista.
//! Etapa 2 del selector avanzado de modelos: buscador, pestañas por proveedor y catálogo.

use crate::readability::ui_px;
use super::*;

pub(in crate::app) fn render_model_picker_stage2<V: 'static>(
    view: Entity<AgentCockpitApp>,
    view_add: Entity<AgentCockpitApp>,
    view_cmp: Entity<AgentCockpitApp>,
    view_sync: Entity<AgentCockpitApp>,
    view_back: Entity<AgentCockpitApp>,
    search_input: Entity<InputState>,
    search_q: String,
    models_list: Vec<ActiveModel>,
    selected_ix: Option<usize>,
    model_tips: Vec<String>,
    telemetry_snap: [Option<accounts::AccountTelemetry>; 4],
    active_provider: Option<&'static str>,
    active_filter: Option<&'static str>,
    auto_mode: bool,
    models_syncing: bool,
    discovered_count: usize,
    is_dark: bool,
    muted: gpui::Hsla,
    fg: gpui::Hsla,
    hairline: gpui::Rgba,
    hairline_strong: gpui::Rgba,
    surface_subtle: gpui::Rgba,
    surface_elevated: gpui::Rgba,
    hover_bg: gpui::Rgba,
    rail_bg: gpui::Rgba,
    pop_w: gpui::Pixels,
    pop_max_h: gpui::Pixels,
    dismiss: fn(&mut V, &mut Window, &mut Context<V>),
    pop_cx: &mut Context<V>,
) -> gpui::AnyElement {
    let _ = (models_syncing, discovered_count);
    let tint = |c: gpui::Rgba, a: f32| gpui::Rgba { alpha: a, ..c };
    let _ = &tint;
    let col_ctx = ModelColCtx {
        view: &view,
        selected_ix,
        auto_mode,
        model_tips: &model_tips,
        telemetry_snap: &telemetry_snap,
        is_dark,
        muted,
        fg,
        hairline,
        hairline_strong,
        surface_subtle,
        surface_elevated,
        hover_bg,
        rail_bg,
        dismiss,
    };
                let _ = active_filter;
                let (coordinating, pinned_ais_all, pinned_total, model_notice) = {
                    let app = view.read(pop_cx);
                    (
                        app.coordinating(),
                        app.pinned_models_resolved(),
                        app.pinned_ai_keys.len(),
                        app.model_notice.clone(),
                    )
                };
                let matches_query = |m: &ActiveModel| -> bool {
                    if !coordinating && !routing::single_model(m) {
                        return false;
                    }
                    if search_q.is_empty() {
                        return true;
                    }
                    let (tier, spec, keywords) =
                        model_specialty_profile(m.kind, &m.id, &m.label, m.is_free_hint);
                    let hay = format!(
                        "{} {} {} {} {} {} {}",
                        m.label,
                        m.id,
                        m.hint,
                        kind_short(m.kind),
                        tier,
                        spec,
                        keywords
                    )
                    .to_ascii_lowercase();
                    search_q.split_whitespace().all(|tok| hay.contains(tok))
                };

                let by_kind = |k: AgentKind| -> Vec<(usize, ActiveModel)> {
                    models_list
                        .iter()
                        .enumerate()
                        .filter(|(_, m)| m.kind == k && matches_query(m))
                        .map(|(ix, m)| (ix, m.clone()))
                        .collect()
                };

                let oc_zen_free: Vec<(usize, ActiveModel)> = models_list
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| m.kind == AgentKind::OpenCode && m.id.starts_with("opencode/") && matches_query(m))
                    .map(|(ix, m)| (ix, m.clone()))
                    .collect();
                let oc_openrouter: Vec<(usize, ActiveModel)> = models_list
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| m.kind == AgentKind::OpenCode && m.id.starts_with("openrouter/") && matches_query(m))
                    .map(|(ix, m)| (ix, m.clone()))
                    .collect();
                let oc_copilot: Vec<(usize, ActiveModel)> = models_list
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| m.kind == AgentKind::OpenCode && m.id.starts_with("github-copilot/") && matches_query(m))
                    .map(|(ix, m)| (ix, m.clone()))
                    .collect();
                let oc_groq: Vec<(usize, ActiveModel)> = models_list
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| m.kind == AgentKind::OpenCode && m.id.starts_with("groq/") && matches_query(m))
                    .map(|(ix, m)| (ix, m.clone()))
                    .collect();
                let oc_other_active: Vec<(usize, ActiveModel)> = models_list
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| {
                        m.kind == AgentKind::OpenCode
                            && !m.id.starts_with("opencode/")
                            && !m.id.starts_with("opencode-go/")
                            && !m.id.starts_with("openrouter/")
                            && !m.id.starts_with("github-copilot/")
                            && !m.id.starts_with("groq/")
                            && matches_query(m)
                    })
                    .map(|(ix, m)| (ix, m.clone()))
                    .collect();
                let oc_go_inactive: Vec<(usize, ActiveModel)> = models_list
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| m.kind == AgentKind::OpenCode && m.id.starts_with("opencode-go/") && matches_query(m))
                    .map(|(ix, m)| (ix, m.clone()))
                    .collect();
                let search_input_ui = search_input.clone();
                let search_input_clear = search_input.clone();
                let has_search = !search_q.is_empty();
                let pal = crate::theme::current_palette();
                let primary = pop_cx.theme().primary;
                let grok_accent = if is_dark { rgb(0xf4f4f5) } else { rgb(0x18181b) };
                let provider_tabs: [(Option<&'static str>, &'static str, Option<&'static str>, Option<gpui::Rgba>); 6] = [
                    (None, crate::i18n::t("All", "Todos"), None, None),
                    (Some("claude"), "Claude", Some("claude"), Some(kind_accent(AgentKind::ClaudeCode, is_dark))),
                    (Some("codex"), "Codex", Some("openai"), Some(kind_accent(AgentKind::CodexCli, is_dark))),
                    (Some("agy"), "AGY", Some("gemini"), Some(kind_accent(AgentKind::Antigravity, is_dark))),
                    (Some("grok"), "Grok", Some("xai"), Some(grok_accent)),
                    (Some("free"), crate::i18n::t("Free", "Gratis"), Some("free"), Some(pal.ok)),
                ];
                let show_claude = matches!(active_provider, None | Some("claude"));
                let show_codex = matches!(active_provider, None | Some("codex"));
                let show_agy = matches!(active_provider, None | Some("agy"));
                let show_grok = matches!(active_provider, None | Some("grok"));
                let show_free = matches!(active_provider, None | Some("free"));

                let claude_items = by_kind(AgentKind::ClaudeCode);
                let codex_items = by_kind(AgentKind::CodexCli);
                let agy_items = by_kind(AgentKind::Antigravity);
                let grok_items: Vec<(usize, ActiveModel)> = models_list
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| {
                        let hay = format!("{} {}", m.id, m.label).to_ascii_lowercase();
                        (hay.contains("grok") || hay.contains("xai") || hay.contains("x-ai"))
                            && matches_query(m)
                    })
                    .map(|(ix, m)| (ix, m.clone()))
                    .collect();
                let grok_empty = grok_items.is_empty();
                let has_any_visible = (show_claude && !claude_items.is_empty())
                    || (show_codex && !codex_items.is_empty())
                    || (show_agy && !agy_items.is_empty())
                    || show_grok
                    || (show_free
                        && (!oc_zen_free.is_empty()
                            || !oc_openrouter.is_empty()
                            || !oc_copilot.is_empty()
                            || !oc_groq.is_empty()
                            || !oc_other_active.is_empty()
                            || !oc_go_inactive.is_empty()));

                let pinned_ais: Vec<(usize, ActiveModel)> = pinned_ais_all
                    .into_iter()
                    .filter(|(_, m)| matches_query(m))
                    .collect();

                let pinned_active: Option<(usize, ActiveModel)> = if active_provider.is_none()
                    && !has_search
                    && !auto_mode
                {
                    selected_ix.and_then(|ix| {
                        if pinned_ais.iter().any(|(pix, _)| *pix == ix) {
                            return None;
                        }
                        models_list.get(ix).and_then(|m| {
                            if m.kind != AgentKind::ClaudeCode && matches_query(m) {
                                Some((ix, m.clone()))
                            } else {
                                None
                            }
                        })
                    })
                } else {
                    None
                };

                // Stage 2: Raycast/Linear-style borderless command search + flat filter pills + crisp rows
                v_flex()
                    .w(pop_w)
                    .max_h(pop_max_h)
                    .gap_1p5()
                    .child(
                        // Unified top search bar (back + borderless search input + clear + benchmark shortcut)
                        h_flex()
                            .w_full()
                            .h(ui_px(36.))
                            .px_2()
                            .rounded_full()
                            .bg(surface_subtle)
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .id("model-stage2-back")
                                    .flex_shrink_0()
                                    .size(ui_px(24.))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .text_color(muted)
                                    .hover(move |s| s.bg(hover_bg).text_color(fg))
                                    .tooltip(|w, cx| {
                                        make_wrapped_tooltip(
                                            crate::i18n::t("Back to model settings", "Volver a ajustes del modelo").into(),
                                            w,
                                            cx,
                                        )
                                    })
                                    .on_click(pop_cx.listener(move |_, _, _, cx| {
                                        view_back.update(cx, |this, cx| {
                                            this.model_picker_browse = false;
                                            cx.notify();
                                        });
                                    }))
                                    .child(Icon::new(LucideIconName::ChevronLeft).size(ui_px(14.))),
                            )
                            .child(Icon::new(LucideIconName::Search).size(ui_px(12.5)).text_color(muted))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&search_input_ui).xsmall().appearance(false)),
                            )
                            .when(has_search, |bar| {
                                bar.child(
                                    div()
                                        .id("clear-model-search")
                                        .flex_shrink_0()
                                        .size(ui_px(24.))
                                        .rounded_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .text_color(muted)
                                        .hover(move |s| s.bg(hover_bg).text_color(fg))
                                        .on_click(pop_cx.listener(move |_, _, window, cx| {
                                            search_input_clear.update(cx, |i, cx| i.set_value("", window, cx));
                                        }))
                                        .child(Icon::new(LucideIconName::Close).size(ui_px(11.))),
                                )
                            })
                            .child({
                                let view_ab = view_cmp.clone();
                                div()
                                    .id("pop-compare-ab-btn")
                                    .flex_shrink_0()
                                    .size(ui_px(24.))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .text_color(muted)
                                    .hover(move |s| s.bg(hover_bg).text_color(fg))
                                    .tooltip(|w, cx| {
                                        make_wrapped_tooltip(
                                            crate::i18n::t(
                                                "Compare A/B · Blind comparison between 2 models",
                                                "Comparar A/B · Comparativa ciega entre 2 modelos",
                                            )
                                            .into(),
                                            w,
                                            cx,
                                        )
                                    })
                                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                        view_ab.update(cx, |this, cx| {
                                            this.model_picker_browse = false;
                                            this.open_blind_compare_modal("", window, cx);
                                        });
                                        dismiss(pop, window, cx);
                                    }))
                                    .child(Icon::new(LucideIconName::GitCompare).size(ui_px(12.)))
                            })
                            .child(
                                div()
                                    .id("pop-usage-quotas-btn")
                                    .flex_shrink_0()
                                    .size(ui_px(24.))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .text_color(muted)
                                    .hover(move |s| s.bg(hover_bg).text_color(fg))
                                    .tooltip(|w, cx| {
                                        make_wrapped_tooltip(
                                            crate::i18n::t(
                                                "Quotas & Usage · View 5h/7d limits",
                                                "Cuotas y uso · Ver límites 5h/7d",
                                            )
                                            .into(),
                                            w,
                                            cx,
                                        )
                                    })
                                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                        view_cmp.update(cx, |this, cx| {
                                            this.model_picker_browse = false;
                                            this.modal_standalone = true;
                                            this.active_modal = Some(ActiveModal::Quotas);
                                            this.refresh_all_accounts_telemetry(cx);
                                            cx.notify();
                                        });
                                        dismiss(pop, window, cx);
                                    }))
                                    .child(Icon::new(LucideIconName::Zap).size(ui_px(12.))),
                            ),
                    )
                    .child(
                        // Flat borderless provider filter chips (Option A: icon-only inactive + active/All/$0 expanded)
                        h_flex()
                            .w_full()
                            .px_0p5()
                            .items_center()
                            .justify_between()
                            .gap(ui_px(3.))
                            .children(provider_tabs.into_iter().enumerate().map(|(pi, (pkey, plabel, pslug, pdot))| {
                                let is_on = active_provider == pkey;
                                let keep_text = pkey.is_none() || pkey == Some("free");
                                let show_label = is_on || keep_text;
                                let chip_label = if pkey == Some("free") && !is_on {
                                    "$0"
                                } else {
                                    plabel
                                };
                                let vp = view.clone();
                                let icon_col = pdot.unwrap_or(pal.fg);
                                let tab_bg: gpui::Hsla = if is_on {
                                    gpui::Hsla {
                                        alpha: if pal.high_contrast { 0.24 } else if is_dark { 0.15 } else { 0.12 },
                                        ..primary
                                    }
                                } else {
                                    gpui::Hsla { alpha: 0.0, ..primary }
                                };
                                let tab_border: gpui::Hsla = if is_on && pal.high_contrast {
                                    gpui::Hsla { alpha: 0.85, ..primary }
                                } else {
                                    gpui::Hsla { alpha: 0.0, ..primary }
                                };
                                h_flex()
                                    .id(("model-prov-tab", pi))
                                    .flex_shrink_0()
                                    .min_w(ui_px(30.))
                                    .px(if show_label { ui_px(10.) } else { ui_px(8.) })
                                    .py(ui_px(4.5))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(tab_border)
                                    .bg(tab_bg)
                                    .items_center()
                                    .justify_center()
                                    .gap_1()
                                    .cursor_pointer()
                                    .when(!is_on, |d| d.hover(move |s| s.bg(hover_bg)))
                                    .when(!show_label, |d| {
                                        d.tooltip(move |w, cx| make_wrapped_tooltip(plabel.into(), w, cx))
                                    })
                                    .on_click(pop_cx.listener(move |_, _, _, cx| {
                                        vp.update(cx, |this, cx| {
                                            this.model_provider_tab = pkey;
                                            cx.notify();
                                        });
                                    }))
                                    .when_some(pslug, |tab, slug| {
                                        let mark = if slug == "free" {
                                            Icon::new(LucideIconName::Sparkles)
                                                .size(ui_px(11.))
                                                .text_color(gpui::rgb_to_hsla(icon_col))
                                                .into_any_element()
                                        } else {
                                            crate::usage_ring::provider_mark_by_slug(slug, icon_col, 11.)
                                        };
                                        tab.child(mark)
                                    })
                                    .when(show_label, |tab| {
                                        tab.child(
                                            div()
                                                .text_size(ui_px(10.5))
                                                .line_height(ui_px(14.))
                                                .font_weight(if is_on {
                                                    gpui::FontWeight::SEMIBOLD
                                                } else {
                                                    gpui::FontWeight::MEDIUM
                                                })
                                                .text_color(if is_on { fg } else { muted })
                                                .child(chip_label),
                                        )
                                    })
                            })),
                    )
                    .when_some(model_notice, |col, notice| {
                        col.child(render_model_notice_pill(notice, is_dark, hairline, fg))
                    })
                    .child(
                        div()
                            .id("model-pop-scroll")
                            .w_full()
                            .max_h(ui_px(344.))
                            .overflow_y_scroll()
                            .pr_1()
                            .py(ui_px(2.))
                            .child(
                                v_flex()
                                    .w_full()
                                    .gap_1p5()
                                    .when_some(pinned_active, |col, (sel_ix, sel_m)| {
                                        col.child(
                                            v_flex()
                                                .w_full()
                                                .pb_1()
                                                .gap(ui_px(2.))
                                                .child(
                                                    div()
                                                        .px_2()
                                                        .pt_0p5()
                                                        .text_size(ui_px(9.5))
                                                        .line_height(ui_px(13.))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(muted)
                                                        .child(crate::i18n::t("CURRENT", "ACTUAL")),
                                                )
                                                .child(render_model_picker_row(
                                                    &col_ctx,
                                                    sel_ix,
                                                    sel_m,
                                                    None,
                                                    "pick-model-cur",
                                                    pop_cx,
                                                )),
                                        )
                                    })
                                    // #4: Pinned favorite AIs live inside the model selector directly below CURRENT.
                                    .when(!pinned_ais.is_empty(), |col| {
                                        col.child(render_pinned_ais_section(
                                            view.clone(),
                                            pinned_ais,
                                            pinned_total,
                                            selected_ix,
                                            auto_mode,
                                            "stage2-pinned-ai",
                                            "stage2-unpin-ai",
                                            is_dark,
                                            muted,
                                            fg,
                                            hairline,
                                            hover_bg,
                                            dismiss,
                                            pop_cx,
                                        ))
                                    })
                                    .when(!has_any_visible, |col| {
                                        col.child(
                                            div()
                                                .w_full()
                                                .py_6()
                                                .text_center()
                                                .text_xs()
                                                .text_color(muted)
                                                .child(crate::i18n::t("No matching models", "Sin modelos que coincidan")),
                                        )
                                    })
                                    .when(show_claude && !claude_items.is_empty(), |col| {
                                        col.child(render_model_picker_col(&col_ctx, "Claude Code", "Anthropic · CLI", "claude", kind_accent(AgentKind::ClaudeCode, is_dark), claude_items, pop_cx))
                                    })
                                    .when(show_codex && !codex_items.is_empty(), |col| {
                                        col.child(render_model_picker_col(&col_ctx, "Codex CLI", "OpenAI · CLI", "openai", kind_accent(AgentKind::CodexCli, is_dark), codex_items, pop_cx))
                                    })
                                    .when(show_agy && !agy_items.is_empty(), |col| {
                                        col.child(render_model_picker_col(&col_ctx, "Antigravity", crate::i18n::t("Google Account · Gemini", "Cuenta Google · Gemini"), "antigravity", kind_accent(AgentKind::Antigravity, is_dark), agy_items, pop_cx))
                                    })
                                    .when(show_grok && !grok_empty, |col| {
                                        col.child(render_model_picker_col(&col_ctx, "Grok", "xAI · Grok CLI / API", "xai", grok_accent, grok_items, pop_cx))
                                    })
                                    .when(active_provider == Some("grok") && grok_empty, |col| {
                                        let v_grok = view.clone();
                                        let cli_found = orchestrator_runtime::cli_catalog::resolve("grok").is_some();
                                        col.child(
                                            v_flex()
                                                .w_full()
                                                .p_3()
                                                .gap_2()
                                                .rounded(crate::theme::radius::control())
                                                .border_1()
                                                .border_color(hairline)
                                                .bg(surface_subtle)
                                                .child(
                                                    h_flex()
                                                        .items_center()
                                                        .gap_2()
                                                        .child(crate::usage_ring::provider_mark_by_slug("xai", grok_accent, 15.))
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                .text_color(fg)
                                                                .child("Grok · xAI"),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(ui_px(11.))
                                                        .text_color(muted)
                                                        .child(if cli_found {
                                                            crate::i18n::t(
                                                                "Grok CLI detected. Add your xAI API key in Accounts to select Grok models.",
                                                                "Grok CLI detectado. Configura tu xAI API key en Cuentas para seleccionar modelos Grok.",
                                                            )
                                                        } else {
                                                            crate::i18n::t(
                                                                "Connect Grok CLI or configure your xAI API key in Accounts.",
                                                                "Conecta Grok CLI o configura tu clave xAI API en Cuentas.",
                                                            )
                                                        }),
                                                )
                                                .child(
                                                    Button::new("picker-open-grok-accounts")
                                                        .xsmall()
                                                        .outline()
                                                        .label(crate::i18n::t("Configure Grok", "Configurar Grok"))
                                                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                                            v_grok.update(cx, |this, cx| {
                                                                this.model_picker_browse = false;
                                                                this.account_tab_grok = true;
                                                                this.active_modal = Some(ActiveModal::Accounts);
                                                                cx.notify();
                                                            });
                                                            dismiss(pop, window, cx);
                                                        })),
                                                ),
                                        )
                                    })
                                    .when(show_free && !oc_zen_free.is_empty(), |col| {
                                        col.child(render_model_picker_col(&col_ctx, "OpenCode Zen", crate::i18n::t("Free ($0 · opencode/*)", "Gratis ($0 · opencode/*)"), "opencode", if pal.monochrome { pal.primary } else if is_dark { rgb(0xb99bf2) } else { rgb(0x7c3aed) }, oc_zen_free, pop_cx))
                                    })
                                    .when(show_free && !oc_openrouter.is_empty(), |col| {
                                        col.child(render_model_picker_col(&col_ctx, "OpenRouter", crate::i18n::t("Free :free / API", "Gratis :free / API"), "openrouter", if pal.monochrome { pal.fg } else if is_dark { rgb(0xc084fc) } else { rgb(0x7e22ce) }, oc_openrouter, pop_cx))
                                    })
                                    .when(show_free && !oc_copilot.is_empty(), |col| {
                                        col.child(render_model_picker_col(&col_ctx, "GitHub Copilot", crate::i18n::t("Free 0x · github-copilot/*", "Gratis 0x · github-copilot/*"), "copilot", if pal.monochrome { pal.sel } else if is_dark { rgb(0x7dd3fc) } else { rgb(0x0369a1) }, oc_copilot, pop_cx))
                                    })
                                    .when(show_free && !oc_groq.is_empty(), |col| {
                                        col.child(render_model_picker_col(&col_ctx, "Groq", crate::i18n::t("Fast inference · groq/*", "Inferencia rápida · groq/*"), "groq", if pal.monochrome { pal.warn } else if is_dark { rgb(0xfb923c) } else { rgb(0xea580c) }, oc_groq, pop_cx))
                                    })
                                    .when(show_free && !oc_other_active.is_empty(), |col| {
                                        col.child(render_model_picker_col(&col_ctx, crate::i18n::t("Google API / Others", "Google API / Otros"), crate::i18n::t("google/* and custom routes", "google/* y rutas custom"), "gemini", if pal.monochrome { pal.fg } else if is_dark { rgb(0x77a7ff) } else { rgb(0x2563eb) }, oc_other_active, pop_cx))
                                    })
                                    .when(show_free && !oc_go_inactive.is_empty(), |col| {
                                        col.child(render_model_picker_col(&col_ctx, crate::i18n::t("OpenCode Go (optional)", "OpenCode Go (opcional)"), crate::i18n::t("Requires OpenCode Go plan", "Requiere plan OpenCode Go"), "opencode", pal.warn, oc_go_inactive, pop_cx))
                                    }),
                            ),
                    )
                    .child(
                        // Quiet minimal footer actions
                        h_flex()
                            .pt_1p5()
                            .justify_between()
                            .items_center()
                            .gap_1p5()
                            .child(
                                h_flex()
                                    .id("pop-sync-live-btn")
                                    .px_2p5()
                                    .py_1()
                                    .rounded_full()
                                    .items_center()
                                    .gap_1p5()
                                    .cursor_pointer()
                                    .text_size(ui_px(10.5))
                                    .line_height(ui_px(14.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(muted)
                                    .hover(move |s| s.bg(hover_bg).text_color(fg))
                                    .tooltip(|w, cx| {
                                        make_wrapped_tooltip(
                                            crate::i18n::t(
                                                "Automatically detects new models from agy models, Codex cache, OpenCode, and Claude",
                                                "Detecta modelos nuevos automáticamente desde agy models, Codex cache, OpenCode y Claude",
                                            )
                                            .into(),
                                            w,
                                            cx,
                                        )
                                    })
                                    .on_click(pop_cx.listener(move |_, _, _, cx| {
                                        view_sync.update(cx, |this, cx| {
                                            this.sync_discovered_models_async(cx);
                                        });
                                    }))
                                    .child(Icon::new(LucideIconName::RefreshCw).size(ui_px(11.5)))
                                    .child(if models_syncing {
                                        crate::i18n::t("Syncing…", "Sincronizando…").to_string()
                                    } else {
                                        format!("{} ({discovered_count})", crate::i18n::t("Sync", "Sincronizar"))
                                    }),
                            )
                            .child(
                                h_flex()
                                    .id("pop-add-model-btn")
                                    .px_2()
                                    .py_1()
                                    .rounded(crate::theme::radius::compact())
                                    .items_center()
                                    .gap_1()
                                    .cursor_pointer()
                                    .text_size(ui_px(10.5))
                                    .line_height(ui_px(14.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(muted)
                                    .hover(move |s| s.bg(hover_bg).text_color(fg))
                                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                        view_add.update(cx, |this, cx| {
                                            this.model_picker_browse = false;
                                            this.active_modal = Some(ActiveModal::Models);
                                            cx.notify();
                                        });
                                        dismiss(pop, window, cx);
                                    }))
                                    .child(Icon::new(LucideIconName::Plus).size(ui_px(11.5)))
                                    .child(crate::i18n::t("Add model", "Añadir modelo")),
                            ),
                    )
                    .into_any_element()
}
