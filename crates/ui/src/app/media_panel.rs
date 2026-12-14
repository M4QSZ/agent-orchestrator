//! Panel lateral de galería multimedia, carga asíncrona, favoritos (★) y limpieza automática 48h.

use crate::readability::ui_px;
use super::*;

pub(in crate::app) const MEDIA_PAGE_SIZE: usize = 24;

// Only files directly staged by Cockpit can be unlinked. A fork, a draft,
// a queued message or a chat in Trash may still refer to the same file.
fn unreferenced_media<'a>(
    root: &Path,
    candidates: impl IntoIterator<Item = PathBuf>,
    favorites: &HashSet<String>,
    threads: &[ChatThread],
    pending: impl Iterator<Item = &'a AttachmentItem>,
) -> HashSet<PathBuf> {
    let mut paths: HashSet<_> = candidates.into_iter()
        .filter(|p| p.parent() == Some(root) && !attachments::is_favorite_image(favorites, p))
        .collect();
    if paths.is_empty() { return paths; }
    for file in pending { paths.remove(&file.path); }
    for chat in threads {
        if paths.is_empty() { break; }
        for file in chat.draft_attachments.iter()
            .chain(chat.queued_prompts.iter().flat_map(|q| &q.attachments)) {
            paths.remove(&file.path);
        }
        for image in &chat.cached_images { paths.remove(&image.path); }
        for turn in &chat.turns {
            for file in &turn.attachments { paths.remove(&file.path); }
            for path in &turn.cached_image_paths { paths.remove(path); }
            for path in &turn.analyzed_files { paths.remove(Path::new(path)); }
            for file in &turn.modified_files { paths.remove(Path::new(&file.path)); }
        }
    }
    paths
}

#[test]
fn gallery_removal_keeps_favorites_shared_drafts_and_external_files() {
    let root = Path::new("staged");
    let mut chat = ChatThread::blank(ThreadId::new(), "Test".into(), "test".into(), AgentKind::CodexCli, String::new());
    chat.trashed_at = Some(1);
    let fake = |name: &str| AttachmentItem {
        path: root.join(name), name: name.into(), is_image: true, size_bytes: 1, compressed: false,
    };
    chat.draft_attachments.push(fake("draft.png"));
    let live = [fake("composer.png")];
    let favorites = HashSet::from([attachments::normalize_media_key(&root.join("star.png"))]);
    let paths = unreferenced_media(root,
        ["star.png", "composer.png", "draft.png", "remove.png", "../outside.png"].map(|s| root.join(s)),
        &favorites, &[chat], live.iter());
    assert_eq!(paths, HashSet::from([root.join("remove.png")]));
}

impl AgentCockpitApp {
    fn release_gallery_files(&self, files: impl IntoIterator<Item = PathBuf>) {
        let pending = self.attachments.iter()
            .chain(self.composers.files.values().flatten())
            .chain(self.composers.edits.originals())
            .chain(self.pending_steer_attachments.values().flatten());
        for path in unreferenced_media(&attachments::attachments_dir(), files, &self.favorite_images, &self.threads, pending) {
            if path.is_file() {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    pub(in crate::app) fn is_image_favorited(&self, path: &Path) -> bool {
        attachments::is_favorite_image(&self.favorite_images, path)
    }

    pub(in crate::app) fn toggle_favorite_image(&mut self, path: &Path, cx: &mut Context<Self>) {
        let now_fav = attachments::toggle_favorite_image(&mut self.favorite_images, path);
        let fname = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| crate::i18n::t("image", "imagen").to_string());
        self.attach_notice = Some(if now_fav {
            if crate::i18n::current() == crate::i18n::UiLanguage::En {
                format!("★ Saved to favorites ({fname} · kept past 48h)")
            } else {
                format!("★ Guardada en favoritas ({fname} · no se borra a las 48h)")
            }
        } else if crate::i18n::current() == crate::i18n::UiLanguage::En {
            format!("☆ Removed from favorites ({fname})")
        } else {
            format!("☆ Quitada de favoritas ({fname})")
        });
        cx.notify();
    }

    /// Indexa imágenes de un hilo solo si aún no fue indexado (100% asíncrono fuera del hilo UI).
    pub(in crate::app) fn ensure_thread_images_indexed_async(
        &mut self,
        tid: ThreadId,
        cx: &mut Context<Self>,
    ) {
        if self.media_indexed_threads.contains(&tid) || self.media_indexing_threads.contains(&tid) {
            return;
        }
        self.refresh_thread_images_async(tid, cx);
    }

    /// Recalcula `cached_image_paths` y `cached_images` de un hilo en `background_executor()`
    /// para que chats largos (p. ej. 2,000 fotos) abran al instante sin congelar la app.
    pub(in crate::app) fn refresh_thread_images_async(
        &mut self,
        tid: ThreadId,
        cx: &mut Context<Self>,
    ) {
        if self.media_indexing_threads.contains(&tid) {
            return;
        }
        let Some(th) = self.threads.iter().find(|t| t.id == tid) else {
            return;
        };
        let snapshot: Vec<BgTurnImageInput> = th
            .turns
            .iter()
            .map(|tu| BgTurnImageInput {
                id: tu.id,
                is_user: tu.is_user,
                user_text: tu.user_text.clone(),
                attachments: tu.attachments.clone(),
                analyzed_files: tu.analyzed_files.clone(),
                modified_paths: tu.modified_files.iter().map(|m| m.path.clone()).collect(),
                tools: tu.tools.clone(),
                markdown_text: tu.markdown_text.clone(),
                model_label: tu.model_label.clone(),
            })
            .collect();
        self.media_indexing_threads.insert(tid);
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { compute_thread_images_bg(snapshot) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.media_indexing_threads.remove(&tid);
                this.media_indexed_threads.insert(tid);
                if let Some(th) = this.threads.iter_mut().find(|t| t.id == tid) {
                    for tu in &mut th.turns {
                        if !tu.is_user {
                            tu.cached_image_paths =
                                res.per_turn_paths.get(&tu.id).cloned().unwrap_or_default();
                        }
                    }
                    th.cached_images = res.cached_images;
                }
                cx.notify();
            });
        })
        .detach();
    }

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
                self.attach_notice = Some(format!(
                    "✓ {}: {fname}",
                    crate::i18n::t("Saved to Downloads", "Guardada en Descargas")
                ));
            }
            Err(e) => {
                self.attach_notice = Some(format!(
                    "{}: {e}",
                    crate::i18n::t("Could not download image", "No se pudo descargar imagen")
                ));
            }
        }
        cx.notify();
    }

    pub(in crate::app) fn delete_thread_image(&mut self, target: &Path, cx: &mut Context<Self>) {
        if self.is_image_favorited(target)
            || !self.active_thread_ref().is_some_and(|t| t.cached_images.iter().any(|i| i.path == target))
        {
            return;
        }
        if let Some(th) = self.active_thread_mut() {
            for turn in &mut th.turns {
                turn.attachments.retain(|a| a.path != target);
                turn.cached_image_paths.retain(|p| p != target);
                turn.analyzed_files.retain(|s| Path::new(s) != target);
                turn.modified_files.retain(|m| Path::new(&m.path) != target);
            }
            th.cached_images.retain(|it| it.path != target);
        }
        self.release_gallery_files([target.to_owned()]);
        if self.media_view.as_deref() == Some(target) {
            self.media_view = None;
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

    /// Vacía las imágenes del chat activo respetando siempre las marcadas como ★ Favoritas.
    pub(in crate::app) fn clear_thread_images(&mut self, cx: &mut Context<Self>) {
        let att_root = attachments::attachments_dir();
        let favs = self.favorite_images.clone();
        let mut to_remove: Vec<PathBuf> = Vec::new();
        let mut kept_favs = 0usize;
        let mut removed_count = 0usize;
        if let Some(th) = self.active_thread_mut() {
            for it in &th.cached_images {
                if attachments::is_favorite_image(&favs, &it.path) {
                    kept_favs += 1;
                } else {
                    removed_count += 1;
                    if it.path.starts_with(&att_root) {
                        to_remove.push(it.path.clone());
                    }
                }
            }
            for turn in &mut th.turns {
                turn.attachments
                    .retain(|a| !a.is_image || attachments::is_favorite_image(&favs, &a.path));
                turn.cached_image_paths
                    .retain(|p| attachments::is_favorite_image(&favs, p));
                turn.analyzed_files.retain(|s| {
                    let p = Path::new(s);
                    !attachments::is_image_path(p) || attachments::is_favorite_image(&favs, p)
                });
                turn.modified_files.retain(|m| {
                    let p = Path::new(&m.path);
                    !attachments::is_image_path(p) || attachments::is_favorite_image(&favs, p)
                });
            }
            th.cached_images
                .retain(|it| attachments::is_favorite_image(&favs, &it.path));
        }
        self.release_gallery_files(to_remove);
        if self
            .media_view
            .as_ref()
            .is_some_and(|p| !attachments::is_favorite_image(&favs, p))
        {
            self.media_view = None;
        }
        self.attach_notice = Some(if kept_favs > 0 {
            if crate::i18n::current() == crate::i18n::UiLanguage::En {
                format!("Cleared {removed_count} images · ★ {kept_favs} favorites kept")
            } else {
                format!("Vaciadas {removed_count} imágenes · ★ {kept_favs} favoritas conservadas")
            }
        } else if crate::i18n::current() == crate::i18n::UiLanguage::En {
            format!("Cleared {removed_count} images from this chat")
        } else {
            format!("Vaciadas {removed_count} imágenes de este chat")
        });
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn render_media_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let muted = cx.theme().muted_foreground;
        let border = cx.theme().border;
        let card_bg = if is_dark { rgba(0xffffff07) } else { rgba(0x00000004) };
        let badge_bg = if is_dark { rgba(0xffffff10) } else { rgba(0x0000000a) };
        let star_gold = crate::hex_hsla(0xf59e0b, 1.0);
        let star_gold_border = crate::hex_hsla(0xf59e0b, 0.55);
        let active_thread = self.active_thread_ref();
        let active_tid = active_thread.map(|t| t.id);
        let is_indexing = active_tid
            .is_some_and(|tid| self.media_indexing_threads.contains(&tid));
        let chat_title = active_thread
            .map(|t| t.title.clone())
            .unwrap_or_else(|| crate::i18n::t("New chat", "Nuevo chat").to_string());
        let all_items: Vec<ThreadImageItem> = active_thread
            .map(|t| t.cached_images.clone())
            .unwrap_or_default();
        let total_count = all_items.len();
        let fav_count = all_items
            .iter()
            .filter(|it| self.is_image_favorited(&it.path))
            .count();
        let filtered: Vec<ThreadImageItem> = if self.media_favorites_only {
            all_items
                .into_iter()
                .filter(|it| self.is_image_favorited(&it.path))
                .collect()
        } else {
            all_items
        };
        let filtered_count = filtered.len();
        let selected = self
            .media_view
            .as_ref()
            .filter(|p| filtered.iter().any(|it| &it.path == *p))
            .cloned()
            .or_else(|| filtered.last().map(|it| it.path.clone()));
        let selected_meta = selected
            .as_ref()
            .and_then(|sel| filtered.iter().find(|it| &it.path == sel).cloned());

        // Mostrar primero las más recientes y paginar para nunca decodificar 2,000 fotos de golpe.
        let visible_cap = self.media_visible_limit.max(MEDIA_PAGE_SIZE);
        let visible_thumbs: Vec<ThreadImageItem> = filtered
            .iter()
            .rev()
            .take(visible_cap)
            .cloned()
            .collect();
        let remaining_thumbs = filtered_count.saturating_sub(visible_thumbs.len());

        let _pal = floating_palette(is_dark);
        let panel_close = || {
            Button::new("media-close-panel")
                .xsmall()
                .ghost()
                .icon(LucideIconName::Close)
                .tooltip(crate::i18n::t("Close right panel", "Cerrar panel derecho"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.right_panel_media_open = false;
                    this.right_panel_open = false;
                    cx.notify();
                }))
        };
        let win_ctrl_pad = self.right_panel_win_ctrl_pad();

        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(
                v_flex()
                    .w_full()
                    .px_3()
                    .pt_2p5()
                    .pb_1p5()
                    .gap_1p5()
                    .child(
                        h_flex()
                            .w_full()
                            .when(win_ctrl_pad > 0.0, |row| row.pr(ui_px(win_ctrl_pad)))
                    .when(cfg!(target_os = "windows"), |row| row.child(panel_close()))
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                h_flex()
                                    .when(cfg!(target_os = "windows"), |title| title.min_w_0().overflow_hidden())
                                    .items_center()
                                    .gap_1p5()
                                    .child(Icon::new(LucideIconName::Image).size(ui_px(13.5)).text_color(muted))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .child(format!("{} ({total_count})", crate::i18n::t("Images", "Imágenes"))),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1()
                                    .when(total_count > 0, |r| {
                                        r.child(
                                            Button::new("media-clear-all")
                                                .xsmall()
                                                .ghost()
                                                .icon(LucideIconName::Delete)
                                                .label(crate::i18n::t("Clear", "Vaciar"))
                                                .tooltip(crate::i18n::t(
                                                    "Delete non-favorite images from this chat (keeps ★ favorites)",
                                                    "Borrar imágenes no favoritas de este chat (conserva ★ favoritas)",
                                                ))
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.confirm_gallery_clear(window, cx);
                                                })),
                                        )
                                    })
                                    .child(
                                        Button::new("media-to-account")
                                            .xsmall()
                                            .ghost()
                                            .label(crate::i18n::t("Account", "Cuenta"))
                                            .tooltip(crate::i18n::t(
                                                "Back to Account & Quotas panel",
                                                "Volver al panel de Cuenta y Cuotas",
                                            ))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.right_panel_media_open = false;
                                                cx.notify();
                                            })),
                                    )
                                    .when(!cfg!(target_os = "windows"), |row| row.child(panel_close()))
                                    .map(Self::drawer_actions),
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
                                    .py(ui_px(1.))
                                    .rounded(crate::theme::radius::compact())
                                    .bg(badge_bg)
                                    .text_size(ui_px(10.))
                                    .text_color(muted)
                                    .flex_shrink_0()
                                    .child("Chat"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(ui_px(11.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(cx.theme().foreground)
                                    .truncate()
                                    .child(chat_title),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_1p5()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Button::new("media-filter-all")
                                            .xsmall()
                                            .when(!self.media_favorites_only, |b| b.secondary())
                                            .when(self.media_favorites_only, |b| b.ghost())
                                            .label(format!("{} ({total_count})", crate::i18n::t("All", "Todas")))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.media_favorites_only = false;
                                                this.media_visible_limit = MEDIA_PAGE_SIZE;
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("media-filter-favs")
                                            .xsmall()
                                            .when(self.media_favorites_only, |b| b.secondary())
                                            .when(!self.media_favorites_only, |b| b.ghost())
                                            .label(format!("★ {} ({fav_count})", crate::i18n::t("Favorites", "Favoritas")))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.media_favorites_only = true;
                                                this.media_visible_limit = MEDIA_PAGE_SIZE;
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(ui_px(9.5))
                                    .text_color(muted)
                                    .child(crate::i18n::t("48h auto-cleanup · ★ protected", "Auto-limpieza 48h · ★ protegidas")),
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
                    .when(is_indexing && total_count == 0, |col| {
                        col.child(
                            v_flex()
                                .p_4()
                                .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                .border_1()
                                .border_color(border)
                                .bg(card_bg)
                                .items_center()
                                .gap_1p5()
                                .child(Icon::new(LucideIconName::Image).text_color(muted))
                                .child(div().text_xs().font_weight(gpui::FontWeight::SEMIBOLD).child(crate::i18n::t(
                                    "Loading gallery in background…",
                                    "Cargando galería en segundo plano…",
                                )))
                                .child(
                                    div()
                                        .text_size(ui_px(11.))
                                        .text_color(muted)
                                        .whitespace_normal()
                                        .child(crate::i18n::t(
                                            "Indexing images without blocking chat.",
                                            "Indexando imágenes sin bloquear el chat.",
                                        )),
                                ),
                        )
                    })
                    .when(!is_indexing && filtered_count == 0, |col| {
                        col.child(
                            v_flex()
                                .p_4()
                                .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                .border_1()
                                .border_color(border)
                                .bg(card_bg)
                                .items_center()
                                .gap_1p5()
                                .child(Icon::new(LucideIconName::Image).text_color(muted))
                                .child(div().text_xs().font_weight(gpui::FontWeight::SEMIBOLD).child(
                                    if self.media_favorites_only {
                                        crate::i18n::t(
                                            "No favorite images in this chat",
                                            "Sin imágenes favoritas en este chat",
                                        )
                                    } else {
                                        crate::i18n::t(
                                            "No images in this conversation",
                                            "Sin imágenes en esta conversación",
                                        )
                                    }
                                ))
                                .child(
                                    div()
                                        .text_size(ui_px(11.))
                                        .text_color(muted)
                                        .whitespace_normal()
                                        .child(if self.media_favorites_only {
                                            crate::i18n::t(
                                                "Star ★ any image to keep it beyond 48 hours.",
                                                "Marca ★ en cualquier imagen para conservarla más allá de 48 horas.",
                                            )
                                        } else {
                                            crate::i18n::t(
                                                "Images are auto-cleaned after 48h except those marked ★ Favorite.",
                                                "Las imágenes se limpian automáticamente a las 48h salvo las marcadas con ★ Favorita.",
                                            )
                                        }),
                                ),
                        )
                    })
                    .when_some(selected_meta, |col, meta| {
                        let open_path = meta.path.clone();
                        let open_btn_path = meta.path.clone();
                        let dl_btn_path = meta.path.clone();
                        let fav_btn_path = meta.path.clone();
                        let del_btn_path = meta.path.clone();
                        let is_fav = self.is_image_favorited(&meta.path);
                        let jump_ix = meta.turn_index;
                        col.child(
                            v_flex()
                                .w_full()
                                .p_2()
                                .gap_2()
                                .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                .border_1()
                                .border_color(if is_fav { star_gold_border } else { border })
                                .bg(card_bg)
                                .child(
                                    div()
                                        .id("media-preview-main")
                                        .w_full()
                                        .rounded(crate::theme::radius::control())
                                        .overflow_hidden()
                                        .cursor_pointer()
                                        .tooltip(|window, cx| {
                                            make_wrapped_tooltip(
                                                crate::i18n::t(
                                                    "Click to open with the system image viewer",
                                                    "Clic para abrir con el visor de imágenes del sistema",
                                                )
                                                .into(),
                                                window,
                                                cx,
                                            )
                                        })
                                        .on_click(move |_, _, _| {
                                            open_path_in_system(&open_path);
                                        })
                                        .child(
                                            crate::thumb_cache::thumbnail_img(meta.path.clone(), 360.0)
                                                .w_full()
                                                .max_h(ui_px(320.))
                                                .object_fit(gpui::ObjectFit::Contain)
                                                .rounded(crate::theme::radius::control()),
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
                                                        .py(ui_px(1.))
                                                        .rounded(crate::theme::radius::compact())
                                                        .bg(badge_bg)
                                                        .text_size(ui_px(10.))
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(cx.theme().foreground)
                                                        .child(format!("{} #{}", crate::i18n::t("Turn", "Turno"), meta.turn_number)),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(10.))
                                                .text_color(muted)
                                                .child(format!(
                                                    "{}{}{}",
                                                    if meta.from_user {
                                                        crate::i18n::t("Sent by you", "Enviada por ti")
                                                    } else {
                                                        crate::i18n::t("Model capture", "Captura del modelo")
                                                    },
                                                    if meta.size_label.is_empty() { String::new() } else { format!(" · {}", meta.size_label) },
                                                    if is_fav {
                                                        crate::i18n::t(" · ★ Protected", " · ★ Protegida")
                                                    } else {
                                                        crate::i18n::t(" · expires in 48h", " · expira en 48h")
                                                    }
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(10.))
                                                .text_color(muted)
                                                .truncate()
                                                .child(meta.turn_preview),
                                        )
                                        .child(
                                            h_flex()
                                                .w_full()
                                                .flex_wrap()
                                                .pt_1()
                                                .items_center()
                                                .gap_1p5()
                                                .child(
                                                    Button::new("media-favorite-selected")
                                                        .xsmall()
                                                        .when(is_fav, |b| b.secondary())
                                                        .when(!is_fav, |b| b.ghost())
                                                        .label(if is_fav {
                                                            crate::i18n::t("★ Favorite", "★ Favorita")
                                                        } else {
                                                            crate::i18n::t("☆ Favorite", "☆ Favorita")
                                                        })
                                                        .tooltip(if is_fav {
                                                            crate::i18n::t(
                                                                "Protected from 48h auto-cleanup (click to remove)",
                                                                "Protegida contra borrado automático de 48h (clic para quitar)",
                                                            )
                                                        } else {
                                                            crate::i18n::t(
                                                                "Mark as favorite to keep it (won't be deleted after 48h)",
                                                                "Marcar como favorita para conservarla (no se borra a las 48h)",
                                                            )
                                                        })
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.toggle_favorite_image(&fav_btn_path, cx);
                                                        })),
                                                )
                                                .child(
                                                    Button::new("media-jump-turn")
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(LucideIconName::Eye)
                                                        .label(crate::i18n::t("Go to turn", "Ir al turno"))
                                                        .tooltip(crate::i18n::t(
                                                            "Scroll chat to this image's message",
                                                            "Desplazar el chat hasta el mensaje de esta imagen",
                                                        ))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.jump_to_turn(jump_ix, cx);
                                                        })),
                                                )
                                                .child(
                                                    Button::new("media-download-selected")
                                                        .xsmall()
                                                        .secondary()
                                                        .icon(LucideIconName::Download)
                                                        .label(crate::i18n::t("Download", "Descargar"))
                                                        .tooltip(crate::i18n::t(
                                                            "Save a copy to your Downloads folder",
                                                            "Guardar copia en tu carpeta Descargas",
                                                        ))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.download_image_to_downloads(&dl_btn_path, cx);
                                                        })),
                                                )
                                                .child(
                                                    Button::new("media-open-external")
                                                        .xsmall()
                                                        .secondary()
                                                        .icon(LucideIconName::ExternalLink)
                                                        .label(crate::i18n::t("Open", "Abrir"))
                                                        .tooltip(crate::i18n::t(
                                                            "Open with native system viewer",
                                                            "Abrir con el visor nativo del sistema",
                                                        ))
                                                        .on_click(move |_, _, _| {
                                                            open_path_in_system(&open_btn_path);
                                                        }),
                                                )
                                                .child(
                                                    Button::new("media-delete-selected")
                                                        .disabled(is_fav)
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(LucideIconName::Delete)
                                                        .tooltip(if is_fav {
                                                            crate::i18n::t("Unstar to remove", "Quita la estrella para eliminar")
                                                        } else {
                                                            crate::i18n::t("Delete image", "Borrar imagen")
                                                        })
                                                        .on_click(cx.listener(move |this, _, window, cx| {
                                                            this.confirm_image_removal(&del_btn_path, window, cx);
                                                        })),
                                                ),
                                        ),
                                ),
                        )
                    })
                    .when(!visible_thumbs.is_empty(), |col| {
                        col.child(
                            v_flex()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_size(ui_px(10.))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(muted)
                                        .child(format!(
                                            "{} ({}/{})",
                                            crate::i18n::t("RECENT", "RECIENTES"),
                                            visible_thumbs.len(),
                                            filtered_count
                                        )),
                                )
                                .child(
                                    h_flex()
                                        .flex_wrap()
                                        .gap_2()
                                        .children(visible_thumbs.into_iter().enumerate().map(|(ix, item)| {
                                            let is_sel = selected.as_ref() == Some(&item.path);
                                            let is_fav = self.is_image_favorited(&item.path);
                                            let pick_path = item.path.clone();
                                            let fav_thumb_path = item.path.clone();
                                            let del_thumb_path = item.path.clone();
                                            let tip = format!(
                                                "{} #{} · {}{}\n{}\n{}",
                                                crate::i18n::t("Turn", "Turno"),
                                                item.turn_number,
                                                if item.from_user {
                                                    crate::i18n::t("You", "Tú")
                                                } else {
                                                    crate::i18n::t("Model", "Modelo")
                                                },
                                                if is_fav {
                                                    crate::i18n::t(" · ★ Favorite", " · ★ Favorita")
                                                } else {
                                                    ""
                                                },
                                                item.label,
                                                item.turn_preview
                                            );
                                            v_flex()
                                                .id(("media-thumb", ix))
                                                .w(ui_px(124.))
                                                .p_1()
                                                .gap_1()
                                                .rounded(crate::theme::radius::control())
                                                .border_1()
                                                .border_color(if is_sel {
                                                    cx.theme().primary
                                                } else if is_fav {
                                                    star_gold_border
                                                } else {
                                                    border
                                                })
                                                .when(is_sel, |d| d.bg(crate::theme::current_palette().row_active))
                                                .when(!is_sel, |d| d.bg(card_bg))
                                                .cursor_pointer()
                                                .tooltip(move |window, cx| make_wrapped_tooltip(tip.clone(), window, cx))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.media_view = Some(pick_path.clone());
                                                    cx.notify();
                                                }))
                                                .child(
                                                    crate::thumb_cache::thumbnail_img(item.path, 124.0)
                                                        .w_full()
                                                        .h(ui_px(74.))
                                                        .object_fit(gpui::ObjectFit::Cover)
                                                        .rounded(crate::theme::radius::compact()),
                                                )
                                                .child(
                                                    h_flex()
                                                        .w_full()
                                                        .items_center()
                                                        .justify_between()
                                                        .gap_0p5()
                                                        .child(
                                                            div()
                                                                .text_size(ui_px(9.))
                                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                .text_color(cx.theme().foreground)
                                                                .child(format!("#{}", item.turn_number)),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .text_size(ui_px(10.))
                                                                .text_color(muted)
                                                                .truncate()
                                                                .child(item.label),
                                                        )
                                                        .child(
                                                            Button::new(("media-thumb-fav", ix))
                                                                .xsmall()
                                                                .ghost()
                                                                .tooltip(if is_fav {
                                                                    crate::i18n::t("Remove from favorites", "Quitar de favoritas")
                                                                } else {
                                                                    crate::i18n::t(
                                                                        "Save to favorites (kept past 48h)",
                                                                        "Guardar en favoritas (no se borra en 48h)",
                                                                    )
                                                                })
                                                                .child(
                                                                    div()
                                                                        .text_size(ui_px(11.))
                                                                        .text_color(if is_fav { star_gold } else { muted })
                                                                        .child(if is_fav { "★" } else { "☆" }),
                                                                )
                                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                                    cx.stop_propagation();
                                                                    this.toggle_favorite_image(&fav_thumb_path, cx);
                                                                })),
                                                        )
                                                        .child(
                                                            Button::new(("media-thumb-del", ix))
                                                                .disabled(is_fav)
                                                                .xsmall()
                                                                .ghost()
                                                                .tooltip(if is_fav {
                                                                    crate::i18n::t("Unstar to remove", "Quita la estrella para eliminar")
                                                                } else {
                                                                    crate::i18n::t("Delete image", "Borrar imagen")
                                                                })
                                                                .child(Icon::new(LucideIconName::Close).size(ui_px(10.)).text_color(muted))
                                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                                    cx.stop_propagation();
                                                                    this.confirm_image_removal(&del_thumb_path, window, cx);
                                                                })),
                                                        ),
                                                )
                                        })),
                                )
                                .when(remaining_thumbs > 0, |v| {
                                    v.child(
                                        h_flex()
                                            .w_full()
                                            .justify_center()
                                            .pt_1()
                                            .child(
                                                Button::new("media-load-more")
                                                    .xsmall()
                                                    .outline()
                                                    .label(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                        format!(
                                                            "Show {} more ({remaining_thumbs} remaining)",
                                                            remaining_thumbs.min(MEDIA_PAGE_SIZE)
                                                        )
                                                    } else {
                                                        format!(
                                                            "Mostrar {} más ({remaining_thumbs} restantes)",
                                                            remaining_thumbs.min(MEDIA_PAGE_SIZE)
                                                        )
                                                    })
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.media_visible_limit = this
                                                            .media_visible_limit
                                                            .max(MEDIA_PAGE_SIZE)
                                                            + MEDIA_PAGE_SIZE;
                                                        cx.notify();
                                                    })),
                                            ),
                                    )
                                }),
                        )
                    }),
            )
    }
}
