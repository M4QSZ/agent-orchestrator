use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_models_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let surface = modal_surface_bg(is_dark);
        let row_hover = pal.row_hover;
        let active_tab = self.models_modal_tab;

        v_flex()
            .gap_3()
            // Segmented tab bar: Discovered catalog | My models
            .child(
                h_flex()
                    .w_full()
                    .p(ui_px(3.))
                    .gap(ui_px(2.))
                    .items_center()
                    .rounded(crate::theme::radius::control())
                    .bg(pal.pill_bg)
                    .border_1()
                    .border_color(pal.hairline)
                    .children(ModelsModalTab::ALL.into_iter().enumerate().map(|(tix, tab)| {
                        let selected = active_tab == tab;
                        let count = match tab {
                            ModelsModalTab::Discovered => self.discovered_models.len(),
                            ModelsModalTab::MyModels => self.custom_models.len(),
                        };
                        let count_col = if selected {
                            fg.opacity(0.75)
                        } else {
                            muted.opacity(0.72)
                        };
                        div()
                            .id(("models-modal-tab", tix))
                            .flex_1()
                            .px_2p5()
                            .py(ui_px(5.))
                            .rounded(crate::theme::radius::control())
                            .cursor_pointer()
                            .border_1()
                            .border_color(if selected {
                                pal.row_active_border
                            } else {
                                rgba(0x00000000)
                            })
                            .when(selected, |d| {
                                d.bg(pal.pill_active_bg)
                                    .text_color(fg)
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                            })
                            .when(!selected, |d| {
                                d.text_color(muted)
                                    .hover(move |s| s.bg(row_hover).text_color(fg))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.models_modal_tab = tab;
                                cx.notify();
                            }))
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_center()
                                    .gap_1p5()
                                    .text_size(ui_px(11.5))
                                    .child(tab.label(lang))
                                    .child(
                                        div()
                                            .text_size(ui_px(10.5))
                                            .text_color(count_col)
                                            .child(format!("{count}")),
                                    ),
                            )
                    })),
            )
            .when_some(self.model_notice.clone(), |col, note| {
                col.child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded(crate::theme::radius::control())
                        .bg(pal.pill_bg)
                        .border_1()
                        .border_color(pal.hairline)
                        .text_xs()
                        .text_color(fg)
                        .child(note),
                )
            })
            .child(match active_tab {
                ModelsModalTab::Discovered => v_flex()
                    .gap_3()
                    .child(
                        h_flex()
                            .p_3()
                            .rounded(crate::theme::radius::surface())
                            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .border_1()
                            .border_color(pal.hairline)
                            .bg(surface)
                            .justify_between()
                            .items_center()
                            .gap_3()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_0p5()
                                    .child(modal_section_label(
                                        crate::i18n::tr(lang, "LIVE DISCOVERY", "DESCUBRIMIENTO LIVE"),
                                        muted,
                                    ))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(if lang == crate::i18n::UiLanguage::En {
                                                format!(
                                                    "Auto-discovery active ({} models detected)",
                                                    self.discovered_models.len()
                                                )
                                            } else {
                                                format!(
                                                    "Auto-descubrimiento activo ({} modelos detectados)",
                                                    self.discovered_models.len()
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(ui_px(11.))
                                            .text_color(muted)
                                            .whitespace_normal()
                                            .child(crate::i18n::tr(
                                                lang,
                                                "Automatically detects new models (Antigravity/Google, Codex cache, free OpenCode, and Opus/Sonnet/Haiku aliases) without updating Cockpit.",
                                                "Detecta automáticamente modelos nuevos (Antigravity/Google, Codex cache, OpenCode gratis y alias Opus/Sonnet/Haiku) sin actualizar Cockpit.",
                                            )),
                                    ),
                            )
                            .child(
                                Button::new("modal-sync-live-models-btn")
                                    .xsmall()
                                    .rounded_full()
                                    .primary()
                                    .icon(LucideIconName::RefreshCw)
                                    .label(if self.models_syncing {
                                        crate::i18n::tr(lang, "Syncing…", "Sincronizando…")
                                    } else {
                                        crate::i18n::tr(lang, "Sync live", "Sincronizar live")
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.sync_discovered_models_async(cx);
                                    })),
                            ),
                    )
                    .when(self.discovered_models.is_empty(), |col| {
                        col.child(
                            div()
                                .p_4()
                                .rounded(crate::theme::radius::surface())
                                .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                .border_1()
                                .border_color(pal.hairline)
                                .bg(surface)
                                .text_xs()
                                .text_color(muted)
                                .child(crate::i18n::tr(
                                    lang,
                                    "No live models cached yet. Click Sync live to scan your connected CLIs.",
                                    "Aún no hay modelos live en caché. Pulsa Sincronizar live para escanear tus CLIs conectados.",
                                )),
                        )
                    })
                    .when(!self.discovered_models.is_empty(), |col| {
                        col.child(modal_section_label(
                            crate::i18n::tr(lang, "DETECTED MODELS", "MODELOS DETECTADOS"),
                            muted,
                        ))
                        .child(
                            v_flex()
                                .gap_1p5()
                                .children(self.discovered_models.iter().map(|dm| {
                                    let ctx_tag = dm.context_window.map(|cw| {
                                        if cw >= 1_000_000 {
                                            format!("{}M ctx", cw / 1_000_000)
                                        } else {
                                            format!("{}k ctx", cw / 1_000)
                                        }
                                    });
                                    h_flex()
                                        .px_3()
                                        .py_2()
                                        .justify_between()
                                        .items_center()
                                        .gap_2()
                                        .rounded(crate::theme::radius::control())
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .bg(surface)
                                        .child(
                                            v_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .gap_0p5()
                                                .child(
                                                    h_flex()
                                                        .items_center()
                                                        .gap_1p5()
                                                        .min_w_0()
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                .text_color(fg)
                                                                .truncate()
                                                                .child(dm.label.clone()),
                                                        )
                                                        .when(dm.is_free, |r| {
                                                            r.child(menu_pill_badge(
                                                                crate::i18n::tr(lang, "FREE", "GRATIS"),
                                                                true,
                                                                false,
                                                                is_dark,
                                                                fg,
                                                                muted,
                                                            ))
                                                        }),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(ui_px(10.5))
                                                        .text_color(muted)
                                                        .truncate()
                                                        .child(dm.id.clone()),
                                                ),
                                        )
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .gap_1()
                                                .flex_shrink_0()
                                                .when_some(ctx_tag, |r, tag| {
                                                    r.child(menu_pill_badge(
                                                        tag, false, false, is_dark, fg, muted,
                                                    ))
                                                })
                                                .child(menu_pill_badge(
                                                    kind_short(dm.kind),
                                                    false,
                                                    false,
                                                    is_dark,
                                                    fg,
                                                    muted,
                                                )),
                                        )
                                })),
                        )
                    })
                    .into_any_element(),
                ModelsModalTab::MyModels => v_flex()
                    .gap_3()
                    .child(
                        v_flex()
                            .p_3p5()
                            .gap_2p5()
                            .rounded(crate::theme::radius::surface())
                            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .border_1()
                            .border_color(pal.border)
                            .bg(surface)
                            .child(modal_section_label(
                                crate::i18n::tr(lang, "ADD OR EDIT CUSTOM MODEL", "AÑADIR O EDITAR MODELO PERSONALIZADO"),
                                muted,
                            ))
                            .child(
                                h_flex()
                                    .p(ui_px(2.))
                                    .gap(ui_px(2.))
                                    .flex_wrap()
                                    .rounded_full()
                                    .bg(pal.pill_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .children(
                                        [
                                            AgentKind::OpenCode,
                                            AgentKind::ClaudeCode,
                                            AgentKind::CodexCli,
                                            AgentKind::Antigravity,
                                        ]
                                        .into_iter()
                                        .enumerate()
                                        .map(|(ix, k)| {
                                            let active = self.new_model_engine == k;
                                            div()
                                                .id(("nm-eng", ix))
                                                .px_2p5()
                                                .py(ui_px(3.5))
                                                .rounded_full()
                                                .cursor_pointer()
                                                .text_size(ui_px(11.))
                                                .when(active, |d| {
                                                    d.bg(pal.pill_active_bg)
                                                        .text_color(fg)
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                })
                                                .when(!active, |d| {
                                                    d.text_color(muted)
                                                        .hover(move |s| s.bg(row_hover).text_color(fg))
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.new_model_engine = k;
                                                    cx.notify();
                                                }))
                                                .child(k.display_name())
                                        }),
                                    ),
                            )
                            .child(Input::new(&self.new_model_id))
                            .child(Input::new(&self.new_model_label))
                            .child(Input::new(&self.new_model_hint))
                            .child(
                                h_flex()
                                    .justify_end()
                                    .child(
                                        Button::new("save-new-model-btn")
                                            .xsmall()
                                            .rounded_full()
                                            .primary()
                                            .label(crate::i18n::tr(
                                                lang,
                                                "Save & use model",
                                                "Guardar y usar modelo",
                                            ))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.save_new_custom_model(window, cx);
                                            })),
                                    ),
                            ),
                    )
                    .when(self.custom_models.is_empty(), |col| {
                        col.child(
                            div()
                                .p_4()
                                .rounded(crate::theme::radius::surface())
                                .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                .border_1()
                                .border_color(pal.hairline)
                                .bg(surface)
                                .text_xs()
                                .text_color(muted)
                                .child(crate::i18n::tr(
                                    lang,
                                    "No custom models added yet. Use the form above to register any model ID or alias.",
                                    "Aún no has añadido modelos personalizados. Usa el formulario de arriba para registrar cualquier ID o alias.",
                                )),
                        )
                    })
                    .when(!self.custom_models.is_empty(), |col| {
                        col.child(modal_section_label(
                            crate::i18n::tr(lang, "MY CUSTOM MODELS", "MIS MODELOS PERSONALIZADOS"),
                            muted,
                        ))
                        .children(self.custom_models.iter().enumerate().map(|(ix, cm)| {
                            let kind = cm.kind;
                            let id = cm.id.clone();
                            let edit_id = cm.id.clone();
                            let edit_label = cm.label.clone();
                            let edit_hint = cm.hint.clone();
                            let label_del = format!("{} · {}", kind_short(cm.kind), cm.label);
                            h_flex()
                                .px_3()
                                .py_2()
                                .justify_between()
                                .items_center()
                                .gap_2()
                                .rounded(crate::theme::radius::control())
                                .border_1()
                                .border_color(pal.hairline)
                                .bg(surface)
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap_0p5()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .truncate()
                                                .child(label_del.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(10.5))
                                                .text_color(muted)
                                                .truncate()
                                                .child(if cm.hint.trim().is_empty() {
                                                    cm.id.clone()
                                                } else {
                                                    format!("{} · {}", cm.id, cm.hint)
                                                }),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_1()
                                        .flex_shrink_0()
                                        .child(
                                            Button::new(("edit-cm", ix))
                                                .xsmall()
                                                .rounded_full()
                                                .ghost()
                                                .label(crate::i18n::tr(lang, "Edit", "Editar"))
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.new_model_engine = kind;
                                                    let id_v = edit_id.clone();
                                                    let lbl_v = edit_label.clone();
                                                    let hint_v = edit_hint.clone();
                                                    this.new_model_id.update(cx, |s, cx| {
                                                        s.set_value(id_v, window, cx);
                                                    });
                                                    this.new_model_label.update(cx, |s, cx| {
                                                        s.set_value(lbl_v, window, cx);
                                                    });
                                                    this.new_model_hint.update(cx, |s, cx| {
                                                        s.set_value(hint_v, window, cx);
                                                    });
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            Button::new(("rm-cm", ix))
                                                .xsmall()
                                                .rounded_full()
                                                .ghost()
                                                .icon(LucideIconName::Close)
                                                .on_click(cx.listener(move |_, _, window, cx| {
                                                    let view = cx.entity().downgrade();
                                                    let id_del = id.clone();
                                                    let desc = format!(
                                                        "{label_del}\n{}",
                                                        crate::i18n::t(
                                                            "This custom model will be removed from your local catalog.",
                                                            "Este modelo personalizado se eliminará de tu catálogo local.",
                                                        )
                                                    );
                                                    crate::app::confirm_removal::ask(
                                                        desc,
                                                        true,
                                                        false,
                                                        window,
                                                        cx,
                                                        move |_, _, cx| {
                                                            let _ = view.update(cx, |this, cx| {
                                                                this.remove_custom_model_action(
                                                                    kind, id_del, cx,
                                                                );
                                                            });
                                                        },
                                                    );
                                                })),
                                        ),
                                )
                        }))
                    })
                    .into_any_element(),
            })
    }
}
