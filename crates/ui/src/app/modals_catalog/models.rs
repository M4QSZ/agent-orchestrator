use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_models_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let surface = modal_surface_bg(is_dark);
        let active_tab = self.models_modal_tab;

        let detected_status = if self.models_syncing {
            crate::i18n::tr(lang, "Syncing models…", "Sincronizando modelos…").to_string()
        } else if lang == crate::i18n::UiLanguage::En {
            format!("{} models detected", self.discovered_models.len())
        } else {
            format!("{} modelos detectados", self.discovered_models.len())
        };

        v_flex()
            .gap_3()
            // ── Segmented tab bar: Discovered catalog | My models ──
            .child(
                settings_segmented_shell(is_dark)
                    .w_full()
                    .children(ModelsModalTab::ALL.into_iter().enumerate().map(|(tix, tab)| {
                        let selected = active_tab == tab;
                        let count = match tab {
                            ModelsModalTab::Discovered => self.discovered_models.len(),
                            ModelsModalTab::MyModels => self.custom_models.len(),
                        };
                        let label = tab.label(lang);
                        let count_col = if selected {
                            fg.opacity(0.70)
                        } else {
                            muted.opacity(0.70)
                        };
                        settings_segment(("models-modal-tab", tix), selected, label, is_dark, fg, muted)
                            .flex_1()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.models_modal_tab = tab;
                                cx.notify();
                            }))
                            .child(label)
                            .child(
                                div()
                                    .text_size(ui_px(10.5))
                                    .text_color(count_col)
                                    .child(format!("{count}")),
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
                    .gap_2p5()
                    // ── Single compact status + ghost sync icon row ──
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(settings_status_text(
                                detected_status,
                                if self.discovered_models.is_empty() {
                                    rgba(0x71717aff)
                                } else {
                                    theme_pal.ok
                                },
                                muted,
                            ))
                            .child({
                                let sync_tip = if self.models_syncing {
                                    crate::i18n::tr(lang, "Syncing…", "Sincronizando…")
                                } else {
                                    crate::i18n::tr(lang, "Sync live models", "Sincronizar modelos live")
                                };
                                Button::new("modal-sync-live-models-btn")
                                    .xsmall()
                                    .ghost()
                                    .rounded_full()
                                    .icon(LucideIconName::RefreshCw)
                                    .accessibility_label(sync_tip)
                                    .tooltip(sync_tip)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.sync_discovered_models_async(cx);
                                    }))
                            }),
                    )
                    // ── Clean centered empty state ──
                    .when(self.discovered_models.is_empty(), |col| {
                        col.child(
                            v_flex()
                                .py_10()
                                .px_6()
                                .items_center()
                                .justify_center()
                                .gap_2p5()
                                .rounded(crate::theme::radius::surface())
                                .border_1()
                                .border_color(pal.hairline)
                                .bg(surface)
                                .child(
                                    Icon::new(LucideIconName::Bot)
                                        .size(ui_px(24.))
                                        .text_color(muted),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(muted)
                                        .child(crate::i18n::tr(
                                            lang,
                                            "No live models cached yet.",
                                            "Aún no hay modelos live detectados.",
                                        )),
                                )
                                .child(
                                    settings_soft_button(
                                        "modal-empty-sync-models",
                                        crate::i18n::tr(lang, "Sync now", "Sincronizar ahora"),
                                        is_dark,
                                        fg,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.sync_discovered_models_async(cx);
                                    })),
                                ),
                        )
                    })
                    .when(!self.discovered_models.is_empty(), |col| {
                        col.child(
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
                                        .map(|group| settings_section(group, surface, pal.hairline))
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
                            .map(|group| settings_section(group, surface, pal.border))
                            .child(modal_section_label(
                                crate::i18n::tr(
                                    lang,
                                    "ADD OR EDIT CUSTOM MODEL",
                                    "AÑADIR O EDITAR MODELO PERSONALIZADO",
                                ),
                                muted,
                            ))
                            .child(
                                settings_segmented_shell(is_dark)
                                    .flex_wrap()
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
                                            let name = k.display_name();
                                            settings_segment(
                                                ("nm-eng", ix),
                                                active,
                                                name,
                                                is_dark,
                                                fg,
                                                muted,
                                            )
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.new_model_engine = k;
                                                cx.notify();
                                            }))
                                            .child(name)
                                        }),
                                    ),
                            )
                            .child(Input::new(&self.new_model_id))
                            .child(Input::new(&self.new_model_label))
                            .child(Input::new(&self.new_model_hint))
                            .child(
                                h_flex().justify_end().child(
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
                    // ── Clean centered empty state ──
                    .when(self.custom_models.is_empty(), |col| {
                        col.child(
                            v_flex()
                                .py_8()
                                .px_6()
                                .items_center()
                                .justify_center()
                                .gap_2()
                                .rounded(crate::theme::radius::surface())
                                .border_1()
                                .border_color(pal.hairline)
                                .bg(surface)
                                .child(
                                    Icon::new(LucideIconName::Bot)
                                        .size(ui_px(22.))
                                        .text_color(muted),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(muted)
                                        .child(crate::i18n::tr(
                                            lang,
                                            "No custom models added yet.",
                                            "Aún no has añadido modelos personalizados.",
                                        )),
                                ),
                        )
                    })
                    .when(!self.custom_models.is_empty(), |col| {
                        col.child(modal_section_label(
                            crate::i18n::tr(
                                lang,
                                "MY CUSTOM MODELS",
                                "MIS MODELOS PERSONALIZADOS",
                            ),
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
                                .map(|group| settings_section(group, surface, pal.hairline))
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
                                            settings_soft_button(
                                                ("edit-cm", ix),
                                                crate::i18n::tr(lang, "Edit", "Editar"),
                                                is_dark,
                                                fg,
                                            )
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
                                                .icon(LucideIconName::Trash)
                                                .tooltip(crate::i18n::tr(lang, "Remove", "Eliminar"))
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
