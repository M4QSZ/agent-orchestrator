use super::*;

impl AgentCockpitApp {
    pub(super) fn render_cdp_browser_body(
        &self,
        border: gpui::Rgba,
        hairline: gpui::Rgba,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let snap = self.cdp_session.as_ref().map(|s| s.metadata());
        let active_id = self.cdp_session.as_ref().map(|s| s.page().id.clone());
        let status_label = snap.as_ref().map(|s| s.status.clone()).unwrap_or_else(|| {
            if cfg!(target_os = "linux") {
                crate::i18n::t(
                    "Built-in browser (Chromium)",
                    "Navegador interno (Chromium)",
                )
                .into()
            } else {
                crate::i18n::t(
                    "Work Chrome (:9223) · 0 airspace · real auth",
                    "Chrome Trabajo (:9223) · 0 airspace · auth real",
                )
                .into()
            }
        });
        let current_url = snap
            .as_ref()
            .map(|s| s.current_url.clone())
            .unwrap_or_default();
        #[cfg(target_os = "linux")]
        let detach_url_linux = if current_url.is_empty() {
            self.native_browser.active.initial_url.clone()
        } else {
            current_url.clone()
        };
        let canva = native_browser::canva_browser_target(&current_url);
        let bounds_ref = Arc::clone(&self.cdp_canvas_bounds);
        #[cfg(target_os = "linux")]
        let can_close_linux_tab = self.cdp_pages.len() > 1;

        let page_pills: Vec<gpui::AnyElement> = self
            .cdp_pages
            .iter()
            .take(6)
            .enumerate()
            .map(|(ix, page)| {
                let is_cur = active_id.as_deref() == Some(page.id.as_str());
                let page_cl = page.clone();
                let title: String = page.title.chars().take(22).collect();
                #[cfg(target_os = "linux")]
                {
                    let close_id = page.id.clone();
                    h_flex()
                        .items_center()
                        .gap_0p5()
                        .child(
                            Button::new(("cdp-tab-btn", ix))
                                .xsmall()
                                .map(|b| if is_cur { b.primary() } else { b.outline() })
                                .label(title)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.connect_cdp_page(page_cl.clone(), cx);
                                })),
                        )
                        .when(can_close_linux_tab, |row| {
                            row.child(
                                Button::new(("cdp-tab-close", ix))
                                    .xsmall()
                                    .ghost()
                                    .label("×")
                                    .tooltip(crate::i18n::t("Close tab", "Cerrar pestaña"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.linux_close_tab(close_id.clone(), cx);
                                    })),
                            )
                        })
                        .into_any_element()
                }
                #[cfg(not(target_os = "linux"))]
                {
                    Button::new(("cdp-tab-btn", ix))
                        .xsmall()
                        .map(|b| if is_cur { b.primary() } else { b.outline() })
                        .label(title)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.connect_cdp_page(page_cl.clone(), cx);
                        }))
                        .into_any_element()
                }
            })
            .collect();

        let panel_close = || {
            Button::new("cdp-close-preview-btn")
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
        let pal = crate::theme::current_palette();
        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .px_2p5()
            .pt_1p5()
            .pb_2p5()
            .gap_1p5()
            .child(
                // Minimalist Cockpit omnibox bar for Chromium CDP / Linux headless browser
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("cdp-back-btn")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::ChevronLeft)
                            .tooltip(crate::i18n::t("Back", "Atrás"))
                            .on_click(cx.listener(|this, _, _, _| {
                                if let Some(ref s) = this.cdp_session {
                                    s.send(CdpCommand::Back);
                                }
                            })),
                    )
                    .child(
                        Button::new("cdp-fwd-btn")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::ChevronRight)
                            .tooltip(crate::i18n::t("Forward", "Adelante"))
                            .on_click(cx.listener(|this, _, _, _| {
                                if let Some(ref s) = this.cdp_session {
                                    s.send(CdpCommand::Forward);
                                }
                            })),
                    )
                    .child(
                        Button::new("cdp-reload-btn")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::RefreshCw)
                            .tooltip(crate::i18n::t("Reload page", "Recargar página"))
                            .on_click(cx.listener(|this, _, _, _| {
                                if let Some(ref s) = this.cdp_session {
                                    s.send(CdpCommand::Reload);
                                }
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
                    ),
            )
            .when_some(
                orchestrator_runtime::browser_snapshot::detect_auth_or_payment_url(&current_url),
                |col, gate| col.child(self.auth_handoff_bar(gate, cx)),
            )
            .when_some(canva.clone(), |col, target| col.child(self.canva_browser_action(target, cx)))
            .child(
                // Fila de estado + acciones rápidas (Abrir Chrome, Al chat, Desacoplar)
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(ui_px(10.5))
                            .text_color(muted)
                            .child(if current_url.is_empty() {
                                status_label
                            } else {
                                format!("{status_label} · {current_url}")
                            }),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .gap_1()
                            .child(
                                Button::new("cdp-launch-chrome")
                                    .xsmall()
                                    .primary()
                                    .label(if self.cdp_session.is_some() {
                                        crate::i18n::t("Reconnect", "Reconectar")
                                    } else if cfg!(target_os = "linux") {
                                        crate::i18n::t("Start browser", "Iniciar navegador")
                                    } else {
                                        crate::i18n::t("Open Chrome", "Abrir Chrome")
                                    })
                                    .tooltip(if cfg!(target_os = "linux") {
                                        crate::i18n::t(
                                            "Starts Chromium in the background (--headless=new) inside this panel without opening an external window",
                                            "Inicia Chromium en segundo plano (--headless=new) dentro de este panel sin abrir ventana externa",
                                        )
                                    } else {
                                        crate::i18n::t(
                                            "Opens or connects Work Chrome (:9223) with your real Google/Canva/GitHub sessions",
                                            "Abre o conecta Chrome Trabajo (:9223) con tus sesiones reales Google/Canva/GitHub",
                                        )
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_cdp_pages(true, cx);
                                    })),
                            )
                            .when(self.cdp_frame_image.is_some(), |r| {
                                r.child(
                                    Button::new("cdp-attach-chat")
                                        .xsmall()
                                        .outline()
                                        .label(crate::i18n::t("To chat", "Al chat"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.attach_current_cdp_frame_to_chat(cx);
                                        })),
                                )
                            })
                            .when(!cfg!(target_os = "linux") || canva.is_none(), |row| row.child(
                                Button::new("cdp-detach")
                                    .xsmall()
                                    .ghost()
                                    .label(if cfg!(target_os = "linux") {
                                        crate::i18n::t("External", "Externo")
                                    } else {
                                        crate::i18n::t("Detach", "Desacoplar")
                                    })
                                    .tooltip(if cfg!(target_os = "linux") {
                                        crate::i18n::t(
                                            "Open this URL in your system browser",
                                            "Abrir esta URL fuera en tu navegador del sistema",
                                        )
                                    } else {
                                        crate::i18n::t(
                                            "Focus real Chrome window and close screencast",
                                            "Enfocar ventana Chrome real y cerrar screencast",
                                        )
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        #[cfg(target_os = "linux")]
                                        {
                                            this.open_browser_destination(&detach_url_linux, cx);
                                            if this.preview_notice.is_none() {
                                                this.close_preview_panel(cx);
                                            }
                                        }
                                        #[cfg(not(target_os = "linux"))]
                                        {
                                            let _ = orchestrator_runtime::live_preview::focus_desktop_window("Chrome");
                                            this.close_preview_panel(cx);
                                        }
                                    })),
                            ))
                            .child(panel_close()),
                    ),
            )
            .when(!page_pills.is_empty() || cfg!(target_os = "linux"), |col| {
                let row = h_flex()
                    .w_full()
                    .items_center()
                    .flex_wrap()
                    .gap_1()
                    .children(page_pills);
                #[cfg(target_os = "linux")]
                let row = row.child(
                    Button::new("cdp-linux-new-tab")
                        .xsmall()
                        .ghost()
                        .icon(LucideIconName::Plus)
                        .tooltip(crate::i18n::t("New tab (headless)", "Nueva pestaña (headless)"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.linux_open_new_tab(cx);
                        })),
                );
                col.child(row)
            })
            .child(
                // Viewport interactivo CDP (0 airspace: pintado como textura GPUI + reenvío click/scroll/teclado/pegar)
                div()
                    .id("cdp-browser-viewport")
                    .track_focus(&self.cdp_viewport_focus)
                    .relative()
                    .flex_1()
                    .min_h(ui_px(260.))
                    .w_full()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |vp| vp.rounded_smoothing_ios())
                    .overflow_hidden()
                    .border_1()
                    .border_color(border)
                    .bg(cx.theme().background)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &gpui::MouseDownEvent, window, cx| {
                            window.focus(&this.cdp_viewport_focus, cx);
                            this.cdp_dispatch_click(ev, "left");
                        }),
                    )
                    .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, _, cx| {
                        this.cdp_dispatch_key_down(ev, cx);
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, ev: &gpui::MouseDownEvent, _, _| {
                            this.cdp_dispatch_click(ev, "right");
                        }),
                    )
                    .on_scroll_wheel(cx.listener(|this, ev: &gpui::ScrollWheelEvent, _, _| {
                        this.cdp_dispatch_scroll(ev);
                    }))
                    .child(if let Some(ref img) = self.cdp_frame_image {
                        gpui::img(Arc::clone(img))
                            .size_full()
                            .object_fit(gpui::ObjectFit::Fill)
                            .into_any_element()
                    } else {
                        v_flex()
                            .size_full()
                            .items_center()
                            .justify_center()
                            .p_4()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(if cfg!(target_os = "linux") {
                                        crate::i18n::t(
                                            "Cockpit Built-in Browser (Linux)",
                                            "Navegador interno de Cockpit (Linux)",
                                        )
                                    } else {
                                        crate::i18n::t(
                                            "Embedded CDP Browser (Work Chrome)",
                                            "Navegador Embebido CDP (Chrome Trabajo)",
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(ui_px(11.))
                                    .text_color(muted)
                                    .child(if cfg!(target_os = "linux") {
                                        crate::i18n::t(
                                            "Runs Chromium in the background (--headless=new) inside this panel with a persistent profile and no external window. Click \"Start browser\" if it hasn't connected yet.",
                                            "Ejecuta Chromium en segundo plano (--headless=new) dentro de este panel con perfil persistente y sin abrir ventana externa. Pulsa «Iniciar navegador» si aún no conectó.",
                                        )
                                    } else {
                                        crate::i18n::t(
                                            "Click \"Open Chrome\" to view and control your Work Chrome (:9223) right here with real Google, Canva, and GitHub sessions, zero airspace, and Playwright/DevTools MCP support.",
                                            "Pulsa «Abrir Chrome» para ver y controlar tu Chrome Trabajo (:9223) aquí dentro con sesiones reales de Google, Canva y GitHub, sin airspace y compatible con Playwright/DevTools MCP.",
                                        )
                                    }),
                            )
                            .into_any_element()
                    })
                    .child(
                        gpui::canvas(
                            move |bounds, _, _| {
                                if let Ok(mut g) = bounds_ref.lock() {
                                    *g = Some((
                                        f32::from(bounds.origin.x),
                                        f32::from(bounds.origin.y),
                                        f32::from(bounds.size.width),
                                        f32::from(bounds.size.height),
                                    ));
                                }
                            },
                            |_, _, _, _| (),
                        )
                        .absolute()
                        .inset_0(),
                    ),
            )
            .child(
                // Barra rápida de escritura en el elemento enfocado de Chrome
                h_flex()
                    .w_full()
                    .pt_1()
                    .border_t_1()
                    .border_color(hairline)
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.browser_type_input).xsmall()),
                    )
                    .child(
                        Button::new("cdp-send-text")
                            .xsmall()
                            .outline()
                            .label(crate::i18n::t("Send", "Enviar"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.cdp_type_from_input(window, cx);
                            })),
                    )
                    .child(
                        Button::new("cdp-bksp-btn")
                            .xsmall()
                            .ghost()
                            .label("⌫")
                            .tooltip(crate::i18n::t("Send Backspace", "Enviar Backspace"))
                            .on_click(cx.listener(|this, _, _, _| {
                                if let Some(ref s) = this.cdp_session {
                                    s.send(CdpCommand::KeyBackspace);
                                }
                            })),
                    ),
            )
    }
}
