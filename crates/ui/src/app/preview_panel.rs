//! Panel derecho Live Preview + **Navegador Embebido CDP (0 airspace, 0 MB Chromium extra)**.
//!
//! Dos pestañas en el mismo panel desacoplable:
//! 1. **Navegador CDP:** conecta a Chrome Trabajo (`127.0.0.1:9223`, sesiones reales Google/Canva/GitHub)
//!    o Chrome remoto (`:9222`), transmite frames JPEG vía `Page.startScreencast` en un canvas GPUI
//!    (sin airspace sobre popovers) y reenvía navegación, clicks, scroll y texto en tiempo real.
//! 2. **Local / Ventanas:** servidores localhost, HTML estáticos y ventanas nativas con 1-clic Desacoplar.

use std::sync::Arc;

use super::*;
use orchestrator_runtime::cdp_browser::{
    CdpCommand, CdpPageInfo, CdpScreencastSession, map_canvas_to_viewport,
};
use orchestrator_runtime::live_preview::{PreviewKind, PreviewTarget};

impl AgentCockpitApp {
    pub(in crate::app) fn open_preview_panel(&mut self, cx: &mut Context<Self>) {
        if self.right_panel_open && self.right_panel_preview_open {
            self.close_preview_panel(cx);
            return;
        }
        self.subagent_view = None;
        self.right_panel_changes_open = false;
        self.right_panel_media_open = false;
        self.right_panel_roblox_open = false;
        self.right_panel_terminal_open = false;
        self.right_panel_preview_open = true;
        self.right_panel_open = true;
        self.refresh_preview_targets(cx);
        if self.preview_browser_tab {
            self.refresh_cdp_pages(false, cx);
        }
    }

    pub(in crate::app) fn close_preview_panel(&mut self, cx: &mut Context<Self>) {
        self.right_panel_preview_open = false;
        self.right_panel_open = false;
        self.preview_snapshot_path = None;
        self.preview_notice = None;
        self.stop_cdp_session();
        cx.notify();
    }

    pub(in crate::app) fn stop_cdp_session(&mut self) {
        if let Some(sess) = self.cdp_session.take() {
            sess.stop();
        }
        self.cdp_poll_task = None;
        self.cdp_frame_image = None;
        self.cdp_last_seq = 0;
    }

    pub(in crate::app) fn refresh_cdp_pages(&mut self, auto_launch: bool, cx: &mut Context<Self>) {
        self.preview_busy = true;
        self.preview_notice = None;
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    if auto_launch {
                        orchestrator_runtime::cdp_browser::ensure_work_chrome_pages()
                    } else {
                        orchestrator_runtime::cdp_browser::list_cdp_pages()
                    }
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.preview_busy = false;
                match res {
                    Ok(pages) => {
                        let first = pages.first().cloned();
                        this.cdp_pages = pages;
                        this.preview_notice = None;
                        let needs_connect = this
                            .cdp_session
                            .as_ref()
                            .is_none_or(|s| !s.is_alive());
                        if needs_connect && let Some(p) = first {
                            this.connect_cdp_page(p, cx);
                        }
                    }
                    Err(e) => {
                        this.cdp_pages.clear();
                        this.preview_notice = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn connect_cdp_page(&mut self, page: CdpPageInfo, cx: &mut Context<Self>) {
        self.stop_cdp_session();
        match CdpScreencastSession::connect(page) {
            Ok(session) => {
                self.cdp_session = Some(Arc::new(session));
                self.preview_notice = None;
                self.start_cdp_poll(cx);
            }
            Err(e) => {
                self.preview_notice = Some(e);
            }
        }
        cx.notify();
    }

    fn start_cdp_poll(&mut self, cx: &mut Context<Self>) {
        if self.cdp_poll_task.is_some() {
            return;
        }
        let task = cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(75))
                    .await;
                let keep_going = weak
                    .update(cx, |this, cx| {
                        if !this.right_panel_open
                            || !this.right_panel_preview_open
                            || !this.preview_browser_tab
                        {
                            this.stop_cdp_session();
                            return false;
                        }
                        let Some(ref sess) = this.cdp_session else {
                            this.cdp_poll_task = None;
                            return false;
                        };
                        let seq = sess.frame_seq();
                        if seq != this.cdp_last_seq {
                            let snap = sess.snapshot();
                            if !snap.jpeg_bytes.is_empty() {
                                this.cdp_frame_image = Some(Arc::new(gpui::Image::from_bytes(
                                    gpui::ImageFormat::Jpeg,
                                    snap.jpeg_bytes,
                                )));
                                this.cdp_last_seq = snap.frame_seq;
                            }
                            if let Some(err) = snap.error {
                                this.preview_notice = Some(err);
                            }
                            cx.notify();
                        } else if !sess.is_alive() {
                            let snap = sess.snapshot();
                            if let Some(err) = snap.error {
                                this.preview_notice = Some(err);
                            }
                            this.cdp_poll_task = None;
                            cx.notify();
                            return false;
                        }
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        });
        self.cdp_poll_task = Some(task);
    }

    pub(in crate::app) fn cdp_navigate_from_input(&mut self, cx: &mut Context<Self>) {
        let raw = self.browser_url_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        if let Some(ref sess) = self.cdp_session {
            sess.send(CdpCommand::Navigate(raw));
        } else {
            self.preview_notice = Some("Conecta o abre Chrome Trabajo primero.".into());
            cx.notify();
        }
    }

    pub(in crate::app) fn cdp_type_from_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.browser_type_input.read(cx).value().to_string();
        if let Some(ref sess) = self.cdp_session {
            if !text.is_empty() {
                sess.send(CdpCommand::InsertText(text));
            }
            sess.send(CdpCommand::KeyEnter);
            self.browser_type_input.update(cx, |input, cx| {
                input.set_value("", window, cx);
            });
        }
    }

    fn cdp_dispatch_click(&self, ev: &gpui::MouseDownEvent, button: &'static str) {
        let Some(ref sess) = self.cdp_session else {
            return;
        };
        let Ok(guard) = self.cdp_canvas_bounds.lock() else {
            return;
        };
        let Some((ox, oy, bw, bh)) = *guard else {
            return;
        };
        if bw <= 1.0 || bh <= 1.0 {
            return;
        }
        let nx = f64::from((f32::from(ev.position.x) - ox) / bw);
        let ny = f64::from((f32::from(ev.position.y) - oy) / bh);
        let snap = sess.snapshot();
        let (x, y) = map_canvas_to_viewport(nx, ny, snap.device_width, snap.device_height);
        sess.send(CdpCommand::MouseClick { x, y, button });
    }

    fn cdp_dispatch_scroll(&self, ev: &gpui::ScrollWheelEvent) {
        let Some(ref sess) = self.cdp_session else {
            return;
        };
        let Ok(guard) = self.cdp_canvas_bounds.lock() else {
            return;
        };
        let Some((ox, oy, bw, bh)) = *guard else {
            return;
        };
        if bw <= 1.0 || bh <= 1.0 {
            return;
        }
        let nx = f64::from((f32::from(ev.position.x) - ox) / bw);
        let ny = f64::from((f32::from(ev.position.y) - oy) / bh);
        let snap = sess.snapshot();
        let (x, y) = map_canvas_to_viewport(nx, ny, snap.device_width, snap.device_height);
        let delta = ev.delta.pixel_delta(px(24.));
        let dx = f64::from(-f32::from(delta.x)) * 2.5;
        let dy = f64::from(-f32::from(delta.y)) * 2.5;
        sess.send(CdpCommand::Scroll {
            x,
            y,
            delta_x: dx,
            delta_y: dy,
        });
    }

    fn attach_current_cdp_frame_to_chat(&mut self, cx: &mut Context<Self>) {
        let Some(ref sess) = self.cdp_session else {
            return;
        };
        let snap = sess.snapshot();
        if snap.jpeg_bytes.is_empty() {
            self.preview_notice = Some("Aún no hay frame capturado del navegador.".into());
            cx.notify();
            return;
        }
        let dir = orchestrator_runtime::skills::app_data_dir().join("preview_snaps");
        let _ = std::fs::create_dir_all(&dir);
        let out = dir.join(format!("cdp_frame_{}.jpg", chrono::Utc::now().timestamp_millis()));
        match std::fs::write(&out, &snap.jpeg_bytes) {
            Ok(()) => {
                self.stage_attachments(vec![AttachmentSource::Path(out)], cx);
            }
            Err(e) => {
                self.preview_notice = Some(format!("No se pudo adjuntar frame: {e}"));
                cx.notify();
            }
        }
    }

    pub(in crate::app) fn refresh_preview_targets(&mut self, cx: &mut Context<Self>) {
        let root = self
            .active_thread_ref()
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.working_dir.clone());
        let term_urls = self
            .embedded_terminal
            .as_ref()
            .map(|t| t.snapshot(10).detected_urls)
            .unwrap_or_default();
        self.preview_busy = true;
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let targets = cx
                .background_executor()
                .spawn(async move {
                    orchestrator_runtime::live_preview::scan_local_preview_targets(&root, &term_urls)
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.preview_busy = false;
                this.preview_targets = targets;
                cx.notify();
            });
        })
        .detach();
    }

    fn capture_preview_for_window(&mut self, title: String, cx: &mut Context<Self>) {
        self.preview_busy = true;
        self.preview_selected_label = Some(title.clone());
        self.preview_notice = None;
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { orchestrator_runtime::live_preview::capture_window_preview(&title) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.preview_busy = false;
                match res {
                    Ok(path) => {
                        this.preview_snapshot_path = Some(path);
                        this.preview_notice = None;
                    }
                    Err(e) => {
                        this.preview_notice = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn render_preview_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let browser_tab = self.preview_browser_tab;

        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(
                h_flex()
                    .w_full()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(pal.hairline)
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("preview-tab-browser")
                                    .xsmall()
                                    .map(|b| if browser_tab { b.primary() } else { b.ghost() })
                                    .label("Navegador CDP")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.preview_browser_tab = true;
                                        this.refresh_cdp_pages(false, cx);
                                    })),
                            )
                            .child(
                                Button::new("preview-tab-local")
                                    .xsmall()
                                    .map(|b| if !browser_tab { b.primary() } else { b.ghost() })
                                    .label("Local / Apps")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.preview_browser_tab = false;
                                        this.stop_cdp_session();
                                        this.refresh_preview_targets(cx);
                                    })),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("preview-refresh-btn")
                                    .xsmall()
                                    .ghost()
                                    .label(if self.preview_busy { "…" } else { "Refrescar" })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.preview_browser_tab {
                                            this.refresh_cdp_pages(false, cx);
                                        } else {
                                            this.refresh_preview_targets(cx);
                                        }
                                    })),
                            )
                            .child(
                                Button::new("preview-close-btn")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Close)
                                    .tooltip("Cerrar preview y liberar recursos")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.close_preview_panel(cx);
                                    })),
                            ),
                    ),
            )
            .when_some(self.preview_notice.clone(), |col, note| {
                col.child(
                    div()
                        .px_3()
                        .py_1p5()
                        .text_size(px(10.5))
                        .text_color(pal.warn)
                        .child(note),
                )
            })
            .child(if browser_tab {
                self.render_cdp_browser_body(pal.border, pal.hairline, fg, muted, cx)
                    .into_any_element()
            } else {
                self.render_local_preview_body(pal.border, pal.hairline, fg, muted, cx)
                    .into_any_element()
            })
    }

    fn render_cdp_browser_body(
        &self,
        border: gpui::Rgba,
        hairline: gpui::Rgba,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let snap = self.cdp_session.as_ref().map(|s| s.snapshot());
        let active_id = self.cdp_session.as_ref().map(|s| s.page().id.clone());
        let status_label = snap
            .as_ref()
            .map(|s| s.status.clone())
            .unwrap_or_else(|| "Chrome Trabajo (:9223) · 0 airspace · auth real".into());
        let current_url = snap
            .as_ref()
            .map(|s| s.current_url.clone())
            .unwrap_or_default();
        let bounds_ref = Arc::clone(&self.cdp_canvas_bounds);

        let page_pills: Vec<gpui::AnyElement> = self
            .cdp_pages
            .iter()
            .take(6)
            .enumerate()
            .map(|(ix, page)| {
                let is_cur = active_id.as_deref() == Some(page.id.as_str());
                let page_cl = page.clone();
                let title: String = page.title.chars().take(22).collect();
                Button::new(("cdp-tab-btn", ix))
                    .xsmall()
                    .map(|b| if is_cur { b.primary() } else { b.outline() })
                    .label(title)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.connect_cdp_page(page_cl.clone(), cx);
                    }))
                    .into_any_element()
            })
            .collect();

        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .p_2p5()
            .gap_2()
            .child(
                // Barra de navegación CDP (← → ↻ URL Ir Abrir Chrome)
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("cdp-back-btn")
                            .xsmall()
                            .ghost()
                            .label("←")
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
                            .label("→")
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
                            .label("↻")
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
                            .child(Input::new(&self.browser_url_input).xsmall()),
                    )
                    .child(
                        Button::new("cdp-go-btn")
                            .xsmall()
                            .outline()
                            .label("Ir")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cdp_navigate_from_input(cx);
                            })),
                    ),
            )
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
                            .text_size(px(10.5))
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
                                        "Reconectar"
                                    } else {
                                        "Abrir Chrome"
                                    })
                                    .tooltip("Abre o conecta Chrome Trabajo (:9223) con tus sesiones reales Google/Canva/GitHub")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_cdp_pages(true, cx);
                                    })),
                            )
                            .when(self.cdp_frame_image.is_some(), |r| {
                                r.child(
                                    Button::new("cdp-attach-chat")
                                        .xsmall()
                                        .outline()
                                        .label("Al chat")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.attach_current_cdp_frame_to_chat(cx);
                                        })),
                                )
                            })
                            .child(
                                Button::new("cdp-detach")
                                    .xsmall()
                                    .ghost()
                                    .label("Desacoplar")
                                    .tooltip("Enfocar ventana Chrome real y cerrar screencast")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let _ = orchestrator_runtime::live_preview::focus_desktop_window("Chrome");
                                        this.close_preview_panel(cx);
                                    })),
                            ),
                    ),
            )
            .when(!page_pills.is_empty(), |col| {
                col.child(
                    h_flex()
                        .w_full()
                        .flex_wrap()
                        .gap_1()
                        .children(page_pills),
                )
            })
            .child(
                // Viewport interactivo CDP (0 airspace: pintado como textura GPUI + reenvío click/scroll)
                div()
                    .id("cdp-browser-viewport")
                    .relative()
                    .flex_1()
                    .min_h(px(260.))
                    .w_full()
                    .rounded_lg()
                    .overflow_hidden()
                    .border_1()
                    .border_color(border)
                    .bg(cx.theme().background)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &gpui::MouseDownEvent, _, _| {
                            this.cdp_dispatch_click(ev, "left");
                        }),
                    )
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
                                    .child("Navegador Embebido CDP (Chrome Trabajo)"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(muted)
                                    .child("Pulsa «Abrir Chrome» para ver y controlar tu Chrome Trabajo (:9223) aquí dentro con sesiones reales de Google, Canva y GitHub, sin airspace y compatible con Playwright/DevTools MCP."),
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
                            .label("Enviar")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.cdp_type_from_input(window, cx);
                            })),
                    )
                    .child(
                        Button::new("cdp-bksp-btn")
                            .xsmall()
                            .ghost()
                            .label("⌫")
                            .tooltip("Enviar Backspace")
                            .on_click(cx.listener(|this, _, _, _| {
                                if let Some(ref s) = this.cdp_session {
                                    s.send(CdpCommand::KeyBackspace);
                                }
                            })),
                    ),
            )
    }

    fn render_local_preview_body(
        &self,
        border: gpui::Rgba,
        hairline: gpui::Rgba,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let target_rows: Vec<gpui::AnyElement> = self
            .preview_targets
            .iter()
            .enumerate()
            .map(|(ix, target)| {
                self.render_preview_target_row(ix, target, border, fg, muted, cx)
                    .into_any_element()
            })
            .collect();

        div()
            .id("preview-panel-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_3()
            .child(
                v_flex()
                    .w_full()
                    .gap_3()
                    .when_some(self.preview_snapshot_path.clone(), |col, snap_path| {
                        let attach_path = snap_path.clone();
                        let win_label = self
                            .preview_selected_label
                            .clone()
                            .unwrap_or_else(|| "Ventana".into());
                        let focus_label = win_label.clone();
                        col.child(
                            v_flex()
                                .w_full()
                                .gap_2()
                                .p_2()
                                .rounded_lg()
                                .border_1()
                                .border_color(border)
                                .bg(cx.theme().background)
                                .child(
                                    h_flex()
                                        .justify_between()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(fg)
                                                .child(win_label),
                                        )
                                        .child(
                                            h_flex()
                                                .gap_1()
                                                .child(
                                                    Button::new("preview-attach-shot")
                                                        .xsmall()
                                                        .outline()
                                                        .label("Al chat")
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.stage_attachments(
                                                                vec![AttachmentSource::Path(
                                                                    attach_path.clone(),
                                                                )],
                                                                cx,
                                                            );
                                                        })),
                                                )
                                                .child(
                                                    Button::new("preview-detach-win")
                                                        .xsmall()
                                                        .primary()
                                                        .label("Desacoplar")
                                                        .tooltip(
                                                            "Enfocar ventana propia y cerrar preview",
                                                        )
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            let _ = orchestrator_runtime::live_preview::focus_desktop_window(&focus_label);
                                                            this.close_preview_panel(cx);
                                                        })),
                                                ),
                                        ),
                                )
                                .child(
                                    gpui::img(snap_path)
                                        .w_full()
                                        .max_h(px(360.))
                                        .object_fit(gpui::ObjectFit::Contain)
                                        .rounded_md(),
                                ),
                        )
                    })
                    .child(
                        v_flex()
                            .w_full()
                            .gap_1p5()
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(muted)
                                    .child("SERVIDORES WEB, HTML Y VENTANAS LOCALES"),
                            )
                            .when(self.preview_targets.is_empty() && !self.preview_busy, |list| {
                                list.child(
                                    div()
                                        .p_3()
                                        .rounded_lg()
                                        .border_1()
                                        .border_color(hairline)
                                        .text_xs()
                                        .text_color(muted)
                                        .child("No hay servidores localhost ni ventanas detectadas. Inicia tu app/juego en la Terminal y pulsa Refrescar."),
                                )
                            })
                            .children(target_rows),
                    ),
            )
    }

    fn render_preview_target_row(
        &self,
        ix: usize,
        target: &PreviewTarget,
        border: gpui::Rgba,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let kind_tag = match target.kind {
            PreviewKind::LocalServer => "WEB",
            PreviewKind::StaticHtml => "HTML",
            PreviewKind::DesktopWindow => "APP",
        };
        let url_detach = target.url.clone();
        let url_capture = target.url.clone();
        let kind = target.kind;

        h_flex()
            .w_full()
            .px_2p5()
            .py_2()
            .rounded_lg()
            .border_1()
            .border_color(border)
            .bg(cx.theme().secondary)
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .child(menu_pill_badge(
                        kind_tag,
                        kind == PreviewKind::LocalServer,
                        false,
                        cx.theme().is_dark(),
                        fg,
                        muted,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(fg)
                            .child(target.label.clone()),
                    ),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .gap_1()
                    .when(kind == PreviewKind::DesktopWindow, |r| {
                        r.child(
                            Button::new(("prev-cap-btn", ix))
                                .xsmall()
                                .outline()
                                .label("Ver aquí")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.capture_preview_for_window(url_capture.clone(), cx);
                                })),
                        )
                    })
                    .child(
                        Button::new(("prev-detach-btn", ix))
                            .xsmall()
                            .primary()
                            .label("Desacoplar")
                            .tooltip("Abrir en su propia ventana (0 peso en Cockpit)")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let res = if kind == PreviewKind::DesktopWindow {
                                    orchestrator_runtime::live_preview::focus_desktop_window(
                                        &url_detach,
                                    )
                                    .map(|_| ())
                                } else {
                                    orchestrator_runtime::live_preview::detach_preview_url(
                                        &url_detach,
                                    )
                                };
                                match res {
                                    Ok(()) => this.close_preview_panel(cx),
                                    Err(e) => {
                                        this.preview_notice = Some(e);
                                        cx.notify();
                                    }
                                }
                            })),
                    ),
            )
    }
}
