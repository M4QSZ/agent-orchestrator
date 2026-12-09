//! Panel lateral de galería multimedia e inspección de imágenes del hilo.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn download_image_to_downloads(
        &mut self,
        src: &Path,
        cx: &mut Context<Self>,
    ) {
        match save_image_to_downloads(src) {
            Ok(dest) => {
                let fname = dest
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| dest.display().to_string());
                self.attach_notice = Some(format!("✓ Guardada en Descargas: {fname}"));
            }
            Err(e) => {
                self.attach_notice = Some(format!("No se pudo descargar imagen: {e}"));
            }
        }
        cx.notify();
    }

    pub(in crate::app) fn delete_thread_image(&mut self, target: &Path, cx: &mut Context<Self>) {
        let att_root = attachments::attachments_dir();
        if let Some(th) = self.active_thread_mut() {
            for turn in &mut th.turns {
                turn.attachments.retain(|a| a.path != target);
                turn.cached_image_paths.retain(|p| p != target);
                turn.analyzed_files.retain(|s| Path::new(s) != target);
                turn.modified_files.retain(|m| Path::new(&m.path) != target);
            }
            th.cached_images.retain(|it| it.path != target);
        }
        if target.starts_with(&att_root) && target.is_file() {
            let _ = std::fs::remove_file(target);
        }
        if self.media_view.as_deref() == Some(target) {
            self.media_view = None;
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn clear_thread_images(&mut self, cx: &mut Context<Self>) {
        let att_root = attachments::attachments_dir();
        let mut to_remove: Vec<PathBuf> = Vec::new();
        if let Some(th) = self.active_thread_mut() {
            for it in &th.cached_images {
                if it.path.starts_with(&att_root) {
                    to_remove.push(it.path.clone());
                }
            }
            for turn in &mut th.turns {
                turn.attachments.retain(|a| !a.is_image);
                turn.cached_image_paths.clear();
                turn.analyzed_files.retain(|s| !attachments::is_image_path(Path::new(s)));
                turn.modified_files.retain(|m| !attachments::is_image_path(Path::new(&m.path)));
            }
            th.cached_images.clear();
        }
        for p in to_remove {
            if p.is_file() {
                let _ = std::fs::remove_file(p);
            }
        }
        self.media_view = None;
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn render_media_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let muted = cx.theme().muted_foreground;
        let border = cx.theme().border;
        let card_bg = if is_dark { rgba(0xffffff07) } else { rgba(0x00000004) };
        let badge_bg = if is_dark { rgba(0xffffff10) } else { rgba(0x0000000a) };
        let active_thread = self.active_thread_ref();
        let chat_title = active_thread
            .map(|t| t.title.clone())
            .unwrap_or_else(|| "Nuevo chat".to_string());
        let items: Vec<ThreadImageItem> = active_thread
            .map(|t| t.cached_images.clone())
            .unwrap_or_default();
        let selected = self
            .media_view
            .as_ref()
            .filter(|p| items.iter().any(|it| &it.path == *p))
            .cloned()
            .or_else(|| items.last().map(|it| it.path.clone()));
        let selected_meta = selected
            .as_ref()
            .and_then(|sel| items.iter().find(|it| &it.path == sel).cloned());

        let pal = floating_palette(is_dark);

        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(
                v_flex()
                    .w_full()
                    .px_3()
                    .py_2p5()
                    .gap_1()
                    .border_b_1()
                    .border_color(pal.hairline)
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(Icon::new(LucideIconName::Image).size(px(13.5)).text_color(muted))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .child(format!("Imágenes ({})", items.len())),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1()
                                    .when(!items.is_empty(), |r| {
                                        r.child(
                                            Button::new("media-clear-all")
                                                .xsmall()
                                                .ghost()
                                                .icon(LucideIconName::Delete)
                                                .label("Vaciar")
                                                .tooltip("Borrar todas las imágenes de este chat")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.clear_thread_images(cx);
                                                })),
                                        )
                                    })
                                    .child(
                                        Button::new("media-to-account")
                                            .xsmall()
                                            .ghost()
                                            .label("Cuenta")
                                            .tooltip("Volver al panel de Cuenta y Cuotas")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.right_panel_media_open = false;
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("media-close-panel")
                                            .xsmall()
                                            .ghost()
                                            .icon(LucideIconName::Close)
                                            .tooltip("Cerrar panel derecho")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.right_panel_media_open = false;
                                                this.right_panel_open = false;
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .px_1p5()
                                    .py(px(1.))
                                    .rounded_md()
                                    .bg(badge_bg)
                                    .text_size(px(10.))
                                    .text_color(muted)
                                    .flex_shrink_0()
                                    .child("Chat"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(11.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(cx.theme().foreground)
                                    .truncate()
                                    .child(chat_title),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .id("media-panel-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_3()
                    .gap_3()
                    .when(items.is_empty(), |col| {
                        col.child(
                            v_flex()
                                .p_4()
                                .rounded_xl()
                                .border_1()
                                .border_color(border)
                                .bg(card_bg)
                                .items_center()
                                .gap_1p5()
                                .child(Icon::new(LucideIconName::Image).text_color(muted))
                                .child(div().text_xs().font_weight(gpui::FontWeight::SEMIBOLD).child("Sin imágenes en esta conversación"))
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(muted)
                                        .whitespace_normal()
                                        .child("Solo se muestran las capturas e imágenes de la conversación activa."),
                                ),
                        )
                    })
                    .when_some(selected_meta, |col, meta| {
                        let open_path = meta.path.clone();
                        let open_btn_path = meta.path.clone();
                        let dl_btn_path = meta.path.clone();
                        let del_btn_path = meta.path.clone();
                        let jump_ix = meta.turn_index;
                        col.child(
                            v_flex()
                                .w_full()
                                .p_2()
                                .gap_2()
                                .rounded_xl()
                                .border_1()
                                .border_color(border)
                                .bg(card_bg)
                                .child(
                                    div()
                                        .id("media-preview-main")
                                        .w_full()
                                        .rounded_lg()
                                        .overflow_hidden()
                                        .cursor_pointer()
                                        .tooltip(|window, cx| make_wrapped_tooltip("Clic para abrir con el visor de imágenes del sistema".into(), window, cx))
                                        .on_click(move |_, _, _| {
                                            open_path_in_system(&open_path);
                                        })
                                        .child(
                                            gpui::img(meta.path.clone())
                                                .w_full()
                                                .max_h(px(320.))
                                                .rounded_lg(),
                                        ),
                                )
                                .child(
                                    v_flex()
                                        .w_full()
                                        .gap_1()
                                        .child(
                                            h_flex()
                                                .w_full()
                                                .items_center()
                                                .justify_between()
                                                .gap_1p5()
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .truncate()
                                                        .child(meta.label),
                                                )
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .px_1p5()
                                                        .py(px(1.))
                                                        .rounded_md()
                                                        .bg(badge_bg)
                                                        .text_size(px(10.))
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(cx.theme().foreground)
                                                        .child(format!("Turno #{}", meta.turn_number)),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.))
                                                .text_color(muted)
                                                .child(format!(
                                                    "{}{}",
                                                    if meta.from_user { "Enviada por ti" } else { "Captura del modelo" },
                                                    if meta.size_label.is_empty() { String::new() } else { format!(" · {}", meta.size_label) }
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.))
                                                .text_color(muted)
                                                .truncate()
                                                .child(meta.turn_preview),
                                        )
                                        .child(
                                            h_flex()
                                                .w_full()
                                                .pt_1()
                                                .items_center()
                                                .gap_1p5()
                                                .child(
                                                    Button::new("media-jump-turn")
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(LucideIconName::Eye)
                                                        .label("Ir al turno")
                                                        .tooltip("Desplazar el chat hasta el mensaje de esta imagen")
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.jump_to_turn(jump_ix, cx);
                                                        })),
                                                )
                                                .child(
                                                    Button::new("media-download-selected")
                                                        .xsmall()
                                                        .secondary()
                                                        .icon(LucideIconName::Download)
                                                        .label("Descargar")
                                                        .tooltip("Guardar copia en tu carpeta Descargas")
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.download_image_to_downloads(&dl_btn_path, cx);
                                                        })),
                                                )
                                                .child(
                                                    Button::new("media-open-external")
                                                        .xsmall()
                                                        .secondary()
                                                        .icon(LucideIconName::ExternalLink)
                                                        .label("Abrir")
                                                        .tooltip("Abrir con el visor nativo del sistema")
                                                        .on_click(move |_, _, _| {
                                                            open_path_in_system(&open_btn_path);
                                                        }),
                                                )
                                                .child(
                                                    Button::new("media-delete-selected")
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(LucideIconName::Delete)
                                                        .tooltip("Borrar esta imagen de la lista")
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.delete_thread_image(&del_btn_path, cx);
                                                        })),
                                                ),
                                        ),
                                ),
                        )
                    })
                    .when(!items.is_empty(), |col| {
                        col.child(
                            v_flex()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_size(px(10.))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(muted)
                                        .child("IMÁGENES DE ESTA CONVERSACIÓN"),
                                )
                                .child(
                                    h_flex()
                                        .flex_wrap()
                                        .gap_2()
                                        .children(items.into_iter().enumerate().map(|(ix, item)| {
                                            let is_sel = selected.as_ref() == Some(&item.path);
                                            let pick_path = item.path.clone();
                                            let del_thumb_path = item.path.clone();
                                            let tip = format!(
                                                "Turno #{} · {}\n{}\n{}",
                                                item.turn_number,
                                                if item.from_user { "Tú" } else { "Modelo" },
                                                item.label,
                                                item.turn_preview
                                            );
                                            v_flex()
                                                .id(("media-thumb", ix))
                                                .w(px(124.))
                                                .p_1()
                                                .gap_1()
                                                .rounded_lg()
                                                .border_1()
                                                .border_color(if is_sel { cx.theme().primary } else { border })
                                                .when(is_sel, |d| d.bg(cx.theme().accent))
                                                .when(!is_sel, |d| d.bg(card_bg))
                                                .cursor_pointer()
                                                .tooltip(move |window, cx| make_wrapped_tooltip(tip.clone(), window, cx))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.media_view = Some(pick_path.clone());
                                                    cx.notify();
                                                }))
                                                .child(
                                                    gpui::img(item.path)
                                                        .w_full()
                                                        .h(px(74.))
                                                        .rounded_md(),
                                                )
                                                .child(
                                                    h_flex()
                                                        .w_full()
                                                        .items_center()
                                                        .justify_between()
                                                        .gap_1()
                                                        .child(
                                                            div()
                                                                .text_size(px(9.))
                                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                .text_color(cx.theme().foreground)
                                                                .child(format!("#{}", item.turn_number)),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .text_size(px(10.))
                                                                .text_color(muted)
                                                                .truncate()
                                                                .child(item.label),
                                                        )
                                                        .child(
                                                            Button::new(("media-thumb-del", ix))
                                                                .xsmall()
                                                                .ghost()
                                                                .tooltip("Borrar imagen")
                                                                .child(Icon::new(LucideIconName::Close).size(px(10.)).text_color(muted))
                                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                                    cx.stop_propagation();
                                                                    this.delete_thread_image(&del_thumb_path, cx);
                                                                })),
                                                        ),
                                                )
                                        })),
                                ),
                        )
                    }),
            )
    }

}
