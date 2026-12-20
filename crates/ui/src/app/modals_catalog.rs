//! Modales de cambios rápidos, modelos personalizados, habilidades `/skills` y cuentas.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_changes_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let surface = modal_surface_bg(is_dark);
        let muted = cx.theme().muted_foreground;
        let add_fg = if is_dark { rgb(0x4ade80) } else { rgb(0x15803d) };
        let del_fg = if is_dark { rgb(0xf87171) } else { rgb(0xb91c1c) };
        let hdr_fg = if is_dark { rgb(0xa78bfa) } else { rgb(0x6d28d9) };

        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                format!("Folder: {}", self.working_dir.display())
                            } else {
                                format!("Carpeta: {}", self.working_dir.display())
                            }),
                    )
                    .child(
                        Button::new("refresh-diff-btn")
                            .xsmall()
                            .rounded_full()
                            .outline()
                            .icon(LucideIconName::RefreshCw)
                            .label(crate::i18n::t("Refresh", "Actualizar"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_changes_diff(cx);
                            })),
                    ),
            )
            .when(self.diff_loading, |col| {
                col.child(
                    div()
                        .p_3()
                        .text_xs()
                        .text_color(muted)
                        .child(crate::i18n::t("Reading git changes…", "Leyendo cambios con git…")),
                )
            })
            .when(!self.diff_loading, |col| {
                col.child(
                    v_flex()
                        .p_3()
                        .gap_0p5()
                        .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .border_1()
                        .border_color(pal.hairline)
                        .bg(surface)
                        .font_family(crate::theme::MONO_FONT)
                        .when(self.diff_selected_lines.is_empty(), |box_v| {
                            box_v.child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(self.diff_status_note.clone().unwrap_or_else(|| {
                                        crate::i18n::t("No pending changes.", "Sin cambios pendientes.").into()
                                    })),
                            )
                        })
                        .children(self.diff_selected_lines.iter().map(|pl| {
                            let color = match pl.kind {
                                1 => Some((add_fg, Some(rgba(0x22c55e14)))),
                                2 => Some((del_fg, Some(rgba(0xef444414)))),
                                3 | 4 => Some((hdr_fg, None)),
                                _ => None,
                            };
                            div()
                                .px_1p5()
                                .py(ui_px(1.))
                                .rounded(crate::theme::radius::micro())
                                .text_size(ui_px(11.))
                                .when_some(color, |d, (fg, bg_opt)| {
                                    d.text_color(fg).when_some(bg_opt, |dd, bg| dd.bg(bg))
                                })
                                .when(color.is_none(), |d| d.text_color(muted))
                                .child(pl.text.clone())
                        })),
                )
            })
    }

    pub(in crate::app) fn render_models_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let surface = modal_surface_bg(is_dark);
        let row_hover = pal.row_hover;

        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .p_3()
                    .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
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
                            .child(modal_section_label(crate::i18n::t("LIVE DISCOVERY", "DESCUBRIMIENTO LIVE"), muted))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                        format!("Auto-discovery active ({} models detected)", self.discovered_models.len())
                                    } else {
                                        format!("Auto-descubrimiento activo ({} modelos detectados)", self.discovered_models.len())
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(ui_px(11.))
                                    .text_color(muted)
                                    .child(crate::i18n::t(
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
                                crate::i18n::t("Syncing…", "Sincronizando…")
                            } else {
                                crate::i18n::t("Sync live", "Sincronizar live")
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.sync_discovered_models_async(cx);
                            })),
                    ),
            )
            .child(
                div().text_xs().text_color(muted).child(
                    self.model_notice.clone().unwrap_or_else(|| {
                        crate::i18n::t(
                            "You can also manually add any future model or custom alias below.",
                            "También puedes añadir manualmente cualquier modelo futuro o alias personalizado abajo.",
                        )
                        .into()
                    }),
                ),
            )
            .child(
                v_flex()
                    .p_3p5()
                    .gap_2p5()
                    .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .border_1()
                    .border_color(pal.border)
                    .bg(surface)
                    .child(modal_section_label(crate::i18n::t("ADD CUSTOM MODEL", "AÑADIR MODELO PERSONALIZADO"), muted))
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
                                    .label(crate::i18n::t("Save & use model", "Guardar y usar modelo"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.save_new_custom_model(window, cx);
                                    })),
                            ),
                    ),
            )
            .when(!self.custom_models.is_empty(), |col| {
                col.child(modal_section_label(crate::i18n::t("ADDED MODELS", "MODELOS AÑADIDOS"), muted))
                    .children(self.custom_models.iter().enumerate().map(|(ix, cm)| {
                        let kind = cm.kind;
                        let id = cm.id.clone();
                        let label_del = format!("{} · {}", kind_short(cm.kind), cm.label);
                        h_flex()
                            .px_3()
                            .py_2()
                            .justify_between()
                            .items_center()
                            .rounded(crate::theme::radius::control())
                            .border_1()
                            .border_color(pal.hairline)
                            .bg(surface)
                            .child(
                                v_flex()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(label_del.clone()),
                                    )
                                    .child(div().text_size(ui_px(10.5)).text_color(muted).child(cm.id.clone())),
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
                                        super::confirm_removal::ask(
                                            desc,
                                            true,
                                            false,
                                            window,
                                            cx,
                                            move |_, _, cx| {
                                                let _ = view.update(cx, |this, cx| {
                                                    this.remove_custom_model_action(kind, id_del, cx);
                                                });
                                            },
                                        );
                                    })),
                            )
                    }))
            })
    }

    pub(in crate::app) fn render_skills_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let surface = modal_surface_bg(is_dark);
        let row_hover = pal.row_hover;

        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .flex_wrap()
                    .gap_2()
                    .child(div().flex_1().min_w(ui_px(220.)).text_xs().text_color(muted).child(
                        self.skill_notice.clone().unwrap_or_else(|| {
                            crate::i18n::t(
                                "Includes `/caveman` ready to save ~70% tokens. Click to insert or create new skills.",
                                "Incluye `/caveman` listo para ahorrar ~70% de tokens. Haz clic para insertar o crea skills nuevas.",
                            )
                            .into()
                        }),
                    ))
                    .child(
                        h_flex()
                            .gap_1p5()
                            .flex_wrap()
                            .child(
                                Button::new("m-skill-create-toggle")
                                    .xsmall()
                                    .rounded_full()
                                    .primary()
                                    .icon(LucideIconName::Plus)
                                    .label(if self.show_new_skill_form {
                                        crate::i18n::t("Hide form", "Ocultar form")
                                    } else {
                                        crate::i18n::t("Create skill", "Crear skill")
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_new_skill_form = !this.show_new_skill_form;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("m-skill-paste-md")
                                    .xsmall()
                                    .rounded_full()
                                    .outline()
                                    .icon(LucideIconName::Copy)
                                    .label(crate::i18n::t("Paste .md", "Pegar .md"))
                                    .tooltip(crate::i18n::t(
                                        "Import a SKILL.md copied to clipboard in 1 click",
                                        "Importa un SKILL.md copiado al portapapeles en 1 clic",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let clip = cx
                                            .read_from_clipboard()
                                            .and_then(|item| item.text())
                                            .unwrap_or_default();
                                        match skills::import_skill_markdown(&clip, "skill-importada") {
                                            Ok(slug) => {
                                                this.skills = skills::discover_skills(&this.working_dir);
                                                this.skill_notice = Some(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                    format!("✓ Skill `/{slug}` imported and ready.")
                                                } else {
                                                    format!("✓ Skill `/{slug}` importada y lista.")
                                                });
                                            }
                                            Err(err) => {
                                                this.skill_notice = Some(err);
                                            }
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("m-skill-import")
                                    .xsmall()
                                    .rounded_full()
                                    .outline()
                                    .icon(LucideIconName::FolderOpen)
                                    .label(crate::i18n::t("Import folder", "Importar carpeta"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.import_skill_dialog(cx);
                                    })),
                            )
                            .child(
                                Button::new("m-skill-folder")
                                    .xsmall()
                                    .rounded_full()
                                    .outline()
                                    .label(crate::i18n::t("Open folder", "Abrir carpeta"))
                                    .on_click(cx.listener(|_, _, _, _| skills::open_skills_folder())),
                            ),
                    ),
            )
            .when(self.show_new_skill_form, |col| {
                col.child(
                    v_flex()
                        .p_3()
                        .gap_2()
                        .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .border_1()
                        .border_color(pal.border)
                        .bg(surface)
                        .child(modal_section_label(
                            crate::i18n::t(
                                "CREATE NEW REUSABLE SKILL (/COMMAND)",
                                "CREAR NUEVA SKILL REUTILIZABLE (/COMANDO)",
                            ),
                            muted,
                        ))
                        .child(Input::new(&self.new_skill_name))
                        .child(Input::new(&self.new_skill_desc))
                        .child(Textarea::new(&self.new_skill_body))
                        .child(
                            h_flex().justify_end().child(
                                Button::new("save-new-skill-btn")
                                    .xsmall()
                                    .rounded_full()
                                    .primary()
                                    .label(crate::i18n::t("Save skill", "Guardar skill"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.save_new_custom_skill(window, cx);
                                    })),
                            ),
                        ),
                )
            })
            .when(self.skills.is_empty(), |col| {
                col.child(
                    div()
                        .p_3()
                        .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .border_1()
                        .border_color(pal.hairline)
                        .bg(surface)
                        .text_xs()
                        .text_color(muted)
                        .child(crate::i18n::t(
                            "No skills yet. Add a folder with SKILL.md or a folder containing multiple skills.",
                            "No hay skills aún. Añade una carpeta con SKILL.md o una carpeta que contenga varias.",
                        )),
                )
            })
            .children(self.skills.iter().enumerate().map(|(ix, s)| {
                let name = s.name.clone();
                let pin_name = name.clone();
                let pinned = self.active_thread_ref().is_some_and(|th| {
                    th.pinned_skills.iter().any(|n| n.eq_ignore_ascii_case(&name))
                });
                div()
                    .id(("m-skill-row", ix))
                    .px_3()
                    .py_2p5()
                    .rounded(crate::theme::radius::control())
                    .cursor_pointer()
                    .border_1()
                    .border_color(pal.hairline)
                    .bg(surface)
                    .hover(move |st| st.bg(row_hover))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.active_modal = None;
                        this.apply_autocomplete_token(format!("/{name}"), window, cx);
                    }))
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .gap_2()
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
                                            .child(format!("/{}", s.name)),
                                    )
                                    .child(div().text_size(ui_px(11.)).text_color(muted).child(s.description.clone())),
                            )
                            .child(menu_pill_badge(
                                if s.source == "Cockpit" { s.category } else { s.source },
                                pinned,
                                false,
                                is_dark,
                                fg,
                                muted,
                            ))
                            .when(self.active_thread.is_some() && self.project_hub_dir.is_none(), |row| {
                                row.child(Button::new(("modal-pin-skill", ix))
                                    .xsmall().ghost().icon(LucideIconName::Pin)
                                    .tooltip(if pinned {
                                        crate::i18n::t("Unpin from chat", "Desfijar del chat")
                                    } else {
                                        crate::i18n::t("Pin to chat", "Fijar al chat")
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.toggle_pin_skill_in_active_thread(&pin_name, !pinned, cx);
                                    })))
                            }),
                    )
            }))
    }

    pub(in crate::app) fn render_accounts_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let surface = modal_surface_bg(is_dark);
        let kind = self.account_tab;
        let muted = cx.theme().muted_foreground;
        let supports = accounts::supports_profiles(kind);

        v_flex()
            .gap_3()
            .child(self.render_account_switcher_body("modal-acc", false, cx))
            .child(
                h_flex()
                    .px_3()
                    .py_2()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .border_1()
                    .border_color(pal.hairline)
                    .bg(surface)
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(ui_px(11.))
                            .text_color(muted)
                            .whitespace_normal()
                            .child(if supports {
                                crate::i18n::t(
                                    "Each profile stores an independent session so you can switch accounts in 1 click.",
                                    "Cada perfil guarda una sesión independiente para alternar cuentas en 1 clic.",
                                )
                            } else if kind == AgentKind::OpenCode {
                                crate::i18n::t(
                                    "OpenCode unifies free models with your connected providers (Copilot, OpenRouter, Google…).",
                                    "OpenCode unifica modelos gratis con tus proveedores conectados (Copilot, OpenRouter, Google…).",
                                )
                            } else {
                                crate::i18n::t(
                                    "Antigravity and Google Gemini automatically record their limits in Usage.",
                                    "Antigravity y Google Gemini registran sus límites automáticamente en Usos.",
                                )
                            }),
                    )
                    .child(
                        Button::new("modal-acc-open-usage")
                            .xsmall()
                            .ghost()
                            .label(crate::i18n::t("View quotas", "Ver cuotas"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_modal = Some(ActiveModal::Usage);
                                cx.notify();
                            })),
                    ),
            )
    }

}
