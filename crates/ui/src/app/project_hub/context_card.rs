//! Tarjeta de contexto del Project Hub: recursos cloud vinculados y acceso a archivos locales.

use super::*;

impl AgentCockpitApp {
    pub(super) fn render_hub_context_card(
        &self,
        dir: &Path,
        cfg: &ProjectConfig,
        hp: HubPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let dir_for_open_folder = dir.to_path_buf();
        let dir_for_refresh = dir.to_path_buf();

        // Cached local files for this project.
        let cached_files: &[ProjectFileItem] =
            if self.project_hub_cached_files.0.as_deref() == Some(dir) {
                &self.project_hub_cached_files.1
            } else {
                &[]
            };
        let ctx_query = self
            .project_hub_context_search
            .read(cx)
            .value()
            .trim()
            .to_ascii_lowercase();
        let filtered_files: Vec<&ProjectFileItem> = cached_files
            .iter()
            .filter(|f| ctx_query.is_empty() || f.name.to_ascii_lowercase().contains(&ctx_query))
            .collect();
        let filtered_links: Vec<(usize, &ProjectCloudLink)> = cfg
            .cloud_links
            .iter()
            .enumerate()
            .filter(|(_, l)| {
                ctx_query.is_empty()
                    || l.label.to_ascii_lowercase().contains(&ctx_query)
                    || l.provider.to_ascii_lowercase().contains(&ctx_query)
                    || l.url.to_ascii_lowercase().contains(&ctx_query)
            })
            .collect();

        let total_local_bytes: u64 = cached_files.iter().map(|f| f.size_bytes).sum();
        let capacity_pct = (((cached_files.len() + cfg.cloud_links.len()) as f32 / 60.0) * 100.0)
            .clamp(
                if cached_files.is_empty() && cfg.cloud_links.is_empty() {
                    0.0
                } else {
                    6.0
                },
                100.0,
            );

        let source_tab = self.project_hub_context_source;
        let show_local = source_tab == 0 || source_tab == 1;
        let show_cloud = source_tab == 0 || source_tab == 2;

        let tab_pill = |id: &'static str,
                        label: &'static str,
                        active: bool,
                        target: u8,
                        cx: &mut Context<Self>| {
            div()
                .id(id)
                .h(ui_px(26.))
                .px_2p5()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .text_size(ui_px(11.))
                .font_weight(if active {
                    gpui::FontWeight::SEMIBOLD
                } else {
                    gpui::FontWeight::MEDIUM
                })
                .bg(if active { hp.pill_bg } else { rgba(0x00000000) })
                .border_1()
                .border_color(if active {
                    hp.card_border
                } else {
                    rgba(0x00000000)
                })
                .text_color(if active { hp.fg } else { hp.muted })
                .hover(move |s| s.bg(hp.row_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.project_hub_context_source = target;
                    cx.notify();
                }))
                .child(label)
        };

        v_flex()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .p_3p5()
            .gap_2p5()
            .rounded(crate::theme::radius::surface())
            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .bg(hp.card_bg)
            .border_1()
            .border_color(hp.card_border)
            // Header row
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(ui_px(13.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(hp.fg)
                            .child(crate::i18n::tr(lang, "Context", "Contexto")),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_0p5()
                            .child(
                                Button::new("hub-ctx-search-toggle")
                                    .xsmall()
                                    .rounded_full()
                                    .ghost()
                                    .icon(LucideIconName::Search)
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "Search local & cloud files",
                                        "Buscar archivos locales o cloud",
                                    ))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.project_hub_context_search_open =
                                            !this.project_hub_context_search_open;
                                        if this.project_hub_context_search_open {
                                            this.project_hub_context_search
                                                .update(cx, |i, cx| i.focus(window, cx));
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("hub-ctx-refresh")
                                    .xsmall()
                                    .rounded_full()
                                    .ghost()
                                    .icon(LucideIconName::RefreshCw)
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "Refresh files",
                                        "Actualizar archivos",
                                    ))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.refresh_project_hub_files(&dir_for_refresh, cx);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("hub-ctx-open-local")
                                    .xsmall()
                                    .rounded_full()
                                    .ghost()
                                    .icon(LucideIconName::FolderOpen)
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "Open local folder",
                                        "Abrir carpeta local",
                                    ))
                                    .on_click(cx.listener(move |_, _, _, _| {
                                        open_path_in_system(&dir_for_open_folder);
                                    })),
                            )
                            .child(
                                Button::new("hub-ctx-add-cloud")
                                    .xsmall()
                                    .rounded_full()
                                    .ghost()
                                    .icon(LucideIconName::Plus)
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "Link cloud resource (Drive, iCloud, Notion, GitHub…)",
                                        "Vincular recurso cloud (Drive, iCloud, Notion, GitHub…)",
                                    ))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.project_hub_adding_cloud_link =
                                            !this.project_hub_adding_cloud_link;
                                        if this.project_hub_adding_cloud_link {
                                            this.project_hub_cloud_url_input
                                                .update(cx, |i, cx| i.focus(window, cx));
                                        }
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            // Filter pills: All / Local / Cloud
            .child(
                h_flex()
                    .items_center()
                    .gap_1()
                    .child(tab_pill(
                        "hub-src-all",
                        crate::i18n::tr(lang, "All", "Todo"),
                        source_tab == 0,
                        0,
                        cx,
                    ))
                    .child(tab_pill("hub-src-local", "Local", source_tab == 1, 1, cx))
                    .child(tab_pill("hub-src-cloud", "Cloud", source_tab == 2, 2, cx)),
            )
            // Capacity progress bar
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .w_full()
                            .h(ui_px(4.))
                            .rounded_full()
                            .bg(hp.card_border)
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui::relative(capacity_pct / 100.0))
                                    .rounded_full()
                                    .bg(hp.accent_blue),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .text_size(ui_px(11.))
                            .text_color(hp.muted)
                            .child(format!(
                                "{} local ({}) · {} cloud",
                                cached_files.len(),
                                format_human_bytes(total_local_bytes),
                                cfg.cloud_links.len()
                            )),
                    ),
            )
            // Optional search bar
            .when(self.project_hub_context_search_open, |col| {
                col.child(
                    Input::new(&self.project_hub_context_search)
                        .small()
                        .bg(gpui::transparent_black()),
                )
            })
            // Optional Add Cloud Link form
            .when(self.project_hub_adding_cloud_link, |col| {
                col.child(
                    v_flex()
                        .p_2p5()
                        .gap_2()
                        .rounded(crate::theme::radius::control())
                        .border_1()
                        .border_color(hp.primary.opacity(0.45))
                        .child(
                            Input::new(&self.project_hub_cloud_label_input)
                                .small()
                                .bg(gpui::transparent_black()),
                        )
                        .child(
                            Input::new(&self.project_hub_cloud_url_input)
                                .small()
                                .bg(gpui::transparent_black()),
                        )
                        .child(
                            h_flex()
                                .justify_end()
                                .gap_1p5()
                                .child(
                                    Button::new("hub-cloud-cancel")
                                        .xsmall()
                                        .rounded_full()
                                        .ghost()
                                        .label(crate::i18n::tr(lang, "Cancel", "Cancelar"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.project_hub_adding_cloud_link = false;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("hub-cloud-save")
                                        .xsmall()
                                        .rounded_full()
                                        .primary()
                                        .label(crate::i18n::tr(lang, "Add", "Añadir"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.submit_project_hub_cloud_link(window, cx);
                                        })),
                                ),
                        ),
                )
            })
            // User-linked cloud/Drive/local resources (Open Source BYOK, zero commercial upsells)
            .when(show_cloud && (!filtered_links.is_empty() || source_tab == 2), |col| {
                let dir_for_rm = dir.to_path_buf();
                col.child(
                    v_flex()
                        .gap_1p5()
                        .when(
                            filtered_links.is_empty()
                                && source_tab == 2
                                && !self.project_hub_adding_cloud_link,
                            |box_v| {
                                box_v.child(
                                    div()
                                        .py_2()
                                        .whitespace_normal()
                                        .text_size(ui_px(11.5))
                                        .text_color(hp.muted)
                                        .child(crate::i18n::tr(
                                            lang,
                                            "No linked cloud resources yet. Click + to link Google Drive, iCloud, GitHub, or Notion.",
                                            "Sin recursos vinculados aún. Haz clic en + para enlazar Google Drive, iCloud, GitHub o Notion.",
                                        )),
                                )
                            },
                        )
                        .children(filtered_links.into_iter().map(|(link_ix, link)| {
                            let url_open = link.url.clone();
                            let url_rm = link.url.clone();
                            let d_rm = dir_for_rm.clone();
                            h_flex()
                                .id(("hub-cloud-link", link_ix))
                                .px_2p5()
                                .py_1p5()
                                .rounded(crate::theme::radius::control())
                                .bg(hp.row_hover)
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    h_flex()
                                        .id(("hub-cloud-open", link_ix))
                                        .flex_1()
                                        .min_w_0()
                                        .items_center()
                                        .gap_2()
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            if url_open.starts_with("http://")
                                                || url_open.starts_with("https://")
                                            {
                                                this.open_url_in_native_browser(
                                                    url_open.clone(),
                                                    window,
                                                    cx,
                                                );
                                            } else {
                                                let resolved = orchestrator_runtime::project_config::resolve_linked_resource_path(&url_open);
                                                open_path_in_system(&resolved);
                                            }
                                        }))
                                        .child(
                                            div()
                                                .px_1p5()
                                                .py(ui_px(1.))
                                                .rounded(crate::theme::radius::compact())
                                                .bg(hp.accent_blue.opacity(0.15))
                                                .text_size(ui_px(9.5))
                                                .text_color(hp.accent_blue)
                                                .child(link.provider.clone()),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_size(ui_px(11.5))
                                                .text_color(hp.fg)
                                                .truncate()
                                                .child(link.label.clone()),
                                        ),
                                )
                                .child(
                                    Button::new(("hub-cloud-del", link_ix))
                                        .xsmall()
                                        .rounded_full()
                                        .ghost()
                                        .icon(LucideIconName::Close)
                                        .tooltip(crate::i18n::tr(lang, "Remove", "Quitar"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let d = d_rm.clone();
                                            let target = url_rm.clone();
                                            this.update_hub_project_config(&d, cx, |c| {
                                                c.cloud_links.retain(|l| l.url != target);
                                            });
                                        })),
                                )
                        })),
                )
            })
            // Local files 2-column thumbnail/folder grid
            .when(show_local, |col| {
                col.child(self.render_hub_local_files_grid(&filtered_files, hp, cx))
            })
    }
}
