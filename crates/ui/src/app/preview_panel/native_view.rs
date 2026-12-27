use super::*;

impl AgentCockpitApp {
    pub(super) fn render_native_browser_body(
        &self,
        border: gpui::Rgba,
        hairline: gpui::Rgba,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let tabs = self.native_browser.active.host.tab_summaries();
        let can_close_tab = tabs.len() > 1;
        let bounds_ref = Arc::clone(&self.native_browser_bounds);
        let weak_view = cx.entity().downgrade();
        let is_visible_now = self.native_browser_should_be_visible();
        let active_url = self
            .native_browser.active.host
            .active_url()
            .unwrap_or_else(|| self.native_browser.active.initial_url.clone());

        let pal = crate::theme::current_palette();
        let tab_pills: Vec<gpui::AnyElement> = tabs
            .into_iter()
            .enumerate()
            .map(|(ix, t)| {
                let short: String = t.title.chars().take(18).collect();
                let is_active = t.active;
                let hover_bg = pal.row_hover;
                h_flex()
                    .flex_shrink_0()
                    .max_w(ui_px(148.))
                    .h(ui_px(24.))
                    .items_center()
                    .gap_1()
                    .px_2p5()
                    .rounded_full()
                    .bg(if is_active {
                        pal.pill_active_bg
                    } else {
                        rgba(0x00000000)
                    })
                    .when(!is_active, |d| d.hover(move |s| s.bg(hover_bg)))
                    .child(
                        div()
                            .id(("nb-tab-pick", t.id as usize))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .cursor_pointer()
                            .text_size(ui_px(11.))
                            .font_weight(if is_active {
                                gpui::FontWeight::MEDIUM
                            } else {
                                gpui::FontWeight::NORMAL
                            })
                            .text_color(if is_active { fg } else { muted })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let b = this.native_browser_bounds.lock().ok().and_then(|g| *g);
                                let vis = this.native_browser_should_be_visible();
                                this.native_browser.active.host.select_tab(ix, b, vis);
                                if let Some(u) = this.native_browser.active.host.active_url() {
                                    this.browser_url_input.update(cx, |input, cx| {
                                        input.set_value(u, window, cx);
                                    });
                                }
                                cx.notify();
                            }))
                            .child(short),
                    )
                    .when(can_close_tab, |row| {
                        row.child(
                            div()
                                .id(("nb-tab-close", t.id as usize))
                                .flex_shrink_0()
                                .cursor_pointer()
                                .text_size(ui_px(10.5))
                                .text_color(muted)
                                .hover(|s| s.text_color(fg))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let b = this.native_browser_bounds.lock().ok().and_then(|g| *g);
                                    let vis = this.native_browser_should_be_visible();
                                    this.native_browser.active.host.close_tab(ix, b, vis);
                                    if let Some(u) = this.native_browser.active.host.active_url() {
                                        this.browser_url_input.update(cx, |input, cx| {
                                            input.set_value(u, window, cx);
                                        });
                                    }
                                    cx.notify();
                                }))
                                .child("×"),
                        )
                    })
                    .into_any_element()
            })
            .collect();

        let canva = native_browser::canva_browser_target(&active_url);
        let auth_gate = orchestrator_runtime::browser_snapshot::detect_auth_or_payment_url(&active_url);
        let win_ctrl_pad = self.right_panel_win_ctrl_pad();
        let close_btn = || {
            Button::new("preview-close-btn")
                .xsmall()
                .ghost()
                .icon(LucideIconName::Close)
                .tooltip(crate::i18n::t(
                    "Back to panels menu",
                    "Volver a paneles y herramientas",
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.back_from_preview_panel(cx);
                }))
        };

        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .px_2p5()
            .pt_1p5()
            .pb_2p5()
            .gap_1p5()
            // Single-row minimalist tab strip + panels switcher + close button.
            .child(
                h_flex()
                    .w_full()
                    .h(ui_px(28.))
                    .when(win_ctrl_pad > 0.0, |row| row.pr(ui_px(win_ctrl_pad)))
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_1()
                            .id("native-browser-tabs")
                            .overflow_x_scroll()
                            .children(tab_pills)
                            .child(
                                Button::new("nb-new-tab-btn")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Plus)
                                    .tooltip(crate::i18n::t("New tab", "Nueva pestaña"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.native_browser.active.host
                                            .queue_new_tab(DEFAULT_HOME_URL.to_owned());
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_0p5()
                            .child(close_btn()),
                    ),
            )
            .child(
                // Minimalist Cockpit omnibox bar (← → ↻ pill URL bar · DevTools · External)
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("nb-back-btn")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::ChevronLeft)
                            .tooltip(crate::i18n::t("Back", "Atrás"))
                            .on_click(cx.listener(|this, _, _, _| {
                                this.native_browser.active.host.go_back();
                            })),
                    )
                    .child(
                        Button::new("nb-fwd-btn")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::ChevronRight)
                            .tooltip(crate::i18n::t("Forward", "Adelante"))
                            .on_click(cx.listener(|this, _, _, _| {
                                this.native_browser.active.host.go_forward();
                            })),
                    )
                    .child(
                        Button::new("nb-reload-btn")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::RefreshCw)
                            .tooltip(crate::i18n::t("Reload page", "Recargar página"))
                            .on_click(cx.listener(|this, _, _, _| {
                                this.native_browser.active.host.reload();
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .rounded_full()
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(hairline)
                            .px_1()
                            .child(Input::new(&self.browser_url_input).xsmall().appearance(false)),
                    )
                    .child(
                        Button::new("nb-devtools-btn")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::Wrench)
                            .tooltip(crate::i18n::t("Inspect (DevTools)", "Inspeccionar (DevTools)"))
                            .on_click(cx.listener(|this, _, _, _| {
                                this.native_browser.active.host.toggle_devtools();
                            })),
                    )
                    .when(canva.is_none(), |row| {
                        row.child(
                            Button::new("nb-open-external-btn")
                                .xsmall()
                                .ghost()
                                .icon(LucideIconName::ExternalLink)
                                .tooltip(crate::i18n::t(
                                    "Open in external browser",
                                    "Abrir en navegador externo",
                                ))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_browser_destination(&active_url, cx);
                                })),
                        )
                    }),
            )
            .when_some(auth_gate, |col, gate| col.child(self.auth_handoff_bar(gate, cx)))
            .when_some(canva, |col, target| col.child(self.canva_browser_action(target, cx)))
            .when(self.native_browser.show_sign_in_hint, |col| {
                col.child(
                    div()
                        .px_1()
                        .text_size(ui_px(11.))
                        .text_color(muted)
                        .child(crate::i18n::t(
                            "Sign in once in this new Cockpit profile. Your previous WebKit data is untouched.",
                            "Inicia sesión una vez en este nuevo perfil de Cockpit. Tus datos anteriores de WebKit se conservan.",
                        )),
                )
            })
            .child({
                // Contenedor nativo del WebView embebido (WebView2 en Windows / WKWebView en macOS).
                // Cuando el WebView ya está creado y visible, el viewport debe ser 100% transparente
                // y sin overlay de carga para que DirectComposition (Windows) no lo tape ni oscurezca.
                let browser_ready = is_visible_now && self.native_browser.active.host.has_tabs();
                div()
                    .id("native-browser-viewport")
                    .relative()
                    .flex_1()
                    .min_h(ui_px(240.))
                    .w_full()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |vp| vp.rounded_smoothing_ios())
                    .overflow_hidden()
                    .border_1()
                    .border_color(border)
                    .bg(if browser_ready {
                        gpui::transparent_black()
                    } else {
                        cx.theme().background
                    })
                    .when(!browser_ready, |vp| {
                        vp.child(
                            v_flex()
                                .size_full()
                                .items_center()
                                .justify_center()
                                .p_4()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .child(if is_visible_now {
                                            crate::i18n::t("Loading built-in browser…", "Cargando navegador interno…")
                                        } else {
                                            crate::i18n::t("Built-in browser paused", "Navegador interno en pausa")
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(ui_px(10.5))
                                        .text_color(muted)
                                        .child(if is_visible_now {
                                            crate::i18n::t(
                                                "Native WebView with persistent profile inside Cockpit.",
                                                "WebView nativo con perfil persistente dentro de Cockpit.",
                                            )
                                        } else {
                                            crate::i18n::t(
                                                "Shown again when you close the menu or modal.",
                                                "Se muestra de nuevo al cerrar el menú o modal.",
                                            )
                                        }),
                                ),
                        )
                    })
                    .child(
                        gpui::canvas(
                            move |bounds, window, _cx| {
                                let next = (
                                    f32::from(bounds.origin.x) + 1.0,
                                    f32::from(bounds.origin.y) + 1.0,
                                    (f32::from(bounds.size.width) - 2.0).max(1.0),
                                    (f32::from(bounds.size.height) - 2.0).max(1.0),
                                );
                                let changed = if let Ok(mut g) = bounds_ref.lock() {
                                    let diff = g.is_none_or(|p| {
                                        (p.0 - next.0).abs() > 0.5
                                            || (p.1 - next.1).abs() > 0.5
                                            || (p.2 - next.2).abs() > 0.5
                                            || (p.3 - next.3).abs() > 0.5
                                    });
                                    if diff {
                                        *g = Some(next);
                                    }
                                    diff
                                } else {
                                    false
                                };
                                if changed {
                                    let weak = weak_view.clone();
                                    window.on_next_frame(move |_, cx| {
                                        let _ = weak.update(cx, |_, cx| cx.notify());
                                    });
                                }
                            },
                            |_, _, _, _| (),
                        )
                        .absolute()
                        .inset_0(),
                    )
            })
    }
}
