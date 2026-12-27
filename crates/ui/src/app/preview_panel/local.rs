use super::*;

impl AgentCockpitApp {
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
        let epoch = self.native_browser.epoch;
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let targets = cx
                .background_executor()
                .spawn(async move {
                    orchestrator_runtime::live_preview::scan_local_preview_targets(&root, &term_urls)
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if !this.browser_scope_is_current(epoch) {
                    return;
                }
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
        let epoch = self.native_browser.epoch;
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { orchestrator_runtime::live_preview::capture_window_preview(&title) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if !this.browser_scope_is_current(epoch) {
                    return;
                }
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
}

impl AgentCockpitApp {
    pub(super) fn render_local_preview_body(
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

        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .px_2p5()
            .pt_1p5()
            .pb_2p5()
            .gap_1p5()
            .child(
                div()
                    .id("preview-panel-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_1()
                    .child(
                        v_flex()
                            .w_full()
                            .gap_3()
                    .when_some(self.preview_snapshot_path.clone(), |col, snap_path| {
                        let attach_path = snap_path.clone();
                        let win_label = self
                            .preview_selected_label
                            .clone()
                            .unwrap_or_else(|| crate::i18n::t("Window", "Ventana").into());
                        let focus_label = win_label.clone();
                        col.child(
                            v_flex()
                                .w_full()
                                .gap_2()
                                .p_2()
                                .rounded(crate::theme::radius::control())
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
                                                        .label(crate::i18n::t("To chat", "Al chat"))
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
                                                        .label(crate::i18n::t("Detach", "Desacoplar"))
                                                        .tooltip(crate::i18n::t(
                                                            "Focus native window and close preview",
                                                            "Enfocar ventana propia y cerrar preview",
                                                        ))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            let _ = orchestrator_runtime::live_preview::focus_desktop_window(&focus_label);
                                                            this.close_preview_panel(cx);
                                                        })),
                                                ),
                                        ),
                                )
                                .child(
                                    crate::thumb_cache::thumbnail_img(snap_path, 360.0)
                                        .w_full()
                                        .max_h(ui_px(360.))
                                        .object_fit(gpui::ObjectFit::Contain)
                                        .rounded(crate::theme::radius::compact()),
                                ),
                        )
                    })
                    .child(
                        v_flex()
                            .w_full()
                            .gap_1p5()
                            .child(
                                div()
                                    .text_size(ui_px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(muted)
                                    .child(crate::i18n::t(
                                        "WEB SERVERS, HTML & LOCAL WINDOWS",
                                        "SERVIDORES WEB, HTML Y VENTANAS LOCALES",
                                    )),
                            )
                            .when(self.preview_targets.is_empty() && !self.preview_busy, |list| {
                                list.child(
                                    div()
                                        .p_3()
                                        .rounded(crate::theme::radius::control())
                                        .border_1()
                                        .border_color(hairline)
                                        .text_xs()
                                        .text_color(muted)
                                        .child(crate::i18n::t(
                                            "No localhost servers or windows detected. Start your app/game in the Terminal and click Refresh.",
                                            "No hay servidores localhost ni ventanas detectadas. Inicia tu app/juego en la Terminal y pulsa Refrescar.",
                                        )),
                                )
                            })
                            .children(target_rows),
                    ),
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

        let inline_browser_ok = NativeBrowserHost::is_supported() || cfg!(target_os = "linux");

        h_flex()
            .w_full()
            .px_2p5()
            .py_2()
            .rounded(crate::theme::radius::control())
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
                    .when(kind != PreviewKind::DesktopWindow && inline_browser_ok, |r| {
                        let open_url = url_capture.clone();
                        r.child(
                            Button::new(("prev-open-inside-btn", ix))
                                .xsmall()
                                .primary()
                                .label(crate::i18n::t("Open here", "Abrir aquí"))
                                .tooltip(crate::i18n::t(
                                    "Open inside Cockpit's built-in browser",
                                    "Abrir dentro del navegador interno de Cockpit",
                                ))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_url_in_native_browser(open_url.clone(), window, cx);
                                })),
                        )
                    })
                    .when(kind == PreviewKind::DesktopWindow, |r| {
                        r.child(
                            Button::new(("prev-cap-btn", ix))
                                .xsmall()
                                .outline()
                                .label(crate::i18n::t("View here", "Ver aquí"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.capture_preview_for_window(url_capture.clone(), cx);
                                })),
                        )
                    })
                    .child(
                        Button::new(("prev-detach-btn", ix))
                            .xsmall()
                            .map(|b| {
                                if kind != PreviewKind::DesktopWindow && inline_browser_ok {
                                    b.ghost()
                                } else {
                                    b.primary()
                                }
                            })
                            .label(if kind == PreviewKind::DesktopWindow {
                                crate::i18n::t("Focus", "Enfocar")
                            } else {
                                crate::i18n::t("External", "Externo")
                            })
                            .tooltip(crate::i18n::t(
                                "Open externally in its own window",
                                "Abrir fuera en su propia ventana",
                            ))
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
