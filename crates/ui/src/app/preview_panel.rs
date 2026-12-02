//! Panel derecho Live Preview desacoplable (0 MB WebView/Chromium embebido).
//!
//! Muestra servidores locales detectados, HTML estáticos y ventanas de apps/juegos locales,
//! con captura instantánea en el panel y botón 1-clic "Desacoplar" que abre ventana propia
//! y libera 100% los recursos del panel.

use super::*;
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
    }

    pub(in crate::app) fn close_preview_panel(&mut self, cx: &mut Context<Self>) {
        self.right_panel_preview_open = false;
        self.right_panel_open = false;
        self.preview_snapshot_path = None;
        self.preview_notice = None;
        cx.notify();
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
        let target_rows: Vec<gpui::AnyElement> = self
            .preview_targets
            .iter()
            .enumerate()
            .map(|(ix, target)| {
                self.render_preview_target_row(ix, target, pal.border, fg, muted, cx)
                    .into_any_element()
            })
            .collect();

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
                            .gap_1p5()
                            .child(Icon::new(LucideIconName::Eye).size(px(13.)).text_color(cx.theme().primary))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child("Live Preview (0 MB · Desacoplable)"),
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
                                    .label(if self.preview_busy { "Buscando…" } else { "Refrescar" })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_preview_targets(cx);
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
            .child(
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
                                        .border_color(pal.border)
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
                                                                        vec![AttachmentSource::Path(attach_path.clone())],
                                                                        cx,
                                                                    );
                                                                })),
                                                        )
                                                        .child(
                                                            Button::new("preview-detach-win")
                                                                .xsmall()
                                                                .primary()
                                                                .label("Desacoplar")
                                                                .tooltip("Enfocar ventana propia y cerrar preview")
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
                                                .border_color(pal.hairline)
                                                .text_xs()
                                                .text_color(muted)
                                                .child("No hay servidores localhost ni ventanas detectadas. Inicia tu app/juego en la Terminal y pulsa Refrescar."),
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
                    .child(menu_pill_badge(kind_tag, kind == PreviewKind::LocalServer, false, cx.theme().is_dark(), fg, muted))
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
                                    orchestrator_runtime::live_preview::focus_desktop_window(&url_detach)
                                        .map(|_| ())
                                } else {
                                    orchestrator_runtime::live_preview::detach_preview_url(&url_detach)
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
