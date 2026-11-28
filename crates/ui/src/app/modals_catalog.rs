//! Modales de cambios rápidos, modelos personalizados, habilidades `/skills` y cuentas.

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
                            .child(format!("Carpeta: {}", self.working_dir.display())),
                    )
                    .child(
                        Button::new("refresh-diff-btn")
                            .xsmall()
                            .outline()
                            .icon(LucideIconName::RefreshCw)
                            .label("Actualizar")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_changes_diff(cx);
                            })),
                    ),
            )
            .when(self.diff_loading, |col| {
                col.child(div().p_3().text_xs().text_color(muted).child("Leyendo cambios con git…"))
            })
            .when(!self.diff_loading, |col| {
                col.child(
                    v_flex()
                        .p_3()
                        .gap_0p5()
                        .rounded(px(12.))
                        .border_1()
                        .border_color(pal.hairline)
                        .bg(surface)
                        .font_family(crate::theme::MONO_FONT)
                        .when(self.diff_selected_lines.is_empty(), |box_v| {
                            box_v.child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(self.diff_status_note.clone().unwrap_or_else(|| "Sin cambios pendientes.".into())),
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
                                .py(px(1.))
                                .rounded(px(4.))
                                .text_size(px(11.))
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
                    .rounded(px(12.))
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
                            .child(modal_section_label("DESCUBRIMIENTO LIVE", muted))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(format!(
                                        "Auto-descubrimiento activo ({} modelos detectados)",
                                        self.discovered_models.len()
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(muted)
                                    .child("Detecta automáticamente modelos nuevos (Antigravity/Google, Codex cache, OpenCode gratis y alias Opus/Sonnet/Haiku) sin actualizar Cockpit."),
                            ),
                    )
                    .child(
                        Button::new("modal-sync-live-models-btn")
                            .xsmall()
                            .primary()
                            .icon(LucideIconName::RefreshCw)
                            .label(if self.models_syncing {
                                "Sincronizando…"
                            } else {
                                "Sincronizar live"
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.sync_discovered_models_async(cx);
                            })),
                    ),
            )
            .child(
                div().text_xs().text_color(muted).child(
                    self.model_notice.clone().unwrap_or_else(|| {
                        "También puedes añadir manualmente cualquier modelo futuro o alias personalizado abajo."
                            .into()
                    }),
                ),
            )
            .child(
                v_flex()
                    .p_3p5()
                    .gap_2p5()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(pal.border)
                    .bg(surface)
                    .child(modal_section_label("AÑADIR MODELO PERSONALIZADO", muted))
                    .child(
                        h_flex()
                            .p(px(2.))
                            .gap(px(2.))
                            .flex_wrap()
                            .rounded(px(9.))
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
                                        .py(px(3.5))
                                        .rounded(px(7.))
                                        .cursor_pointer()
                                        .text_size(px(11.))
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
                                    .primary()
                                    .label("Guardar y usar modelo")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.save_new_custom_model(window, cx);
                                    })),
                            ),
                    ),
            )
            .when(!self.custom_models.is_empty(), |col| {
                col.child(modal_section_label("MODELOS AÑADIDOS", muted))
                    .children(self.custom_models.iter().enumerate().map(|(ix, cm)| {
                        let kind = cm.kind;
                        let id = cm.id.clone();
                        h_flex()
                            .px_3()
                            .py_2()
                            .justify_between()
                            .items_center()
                            .rounded(px(10.))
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
                                            .child(format!("{} · {}", kind_short(cm.kind), cm.label)),
                                    )
                                    .child(div().text_size(px(10.5)).text_color(muted).child(cm.id.clone())),
                            )
                            .child(
                                Button::new(("rm-cm", ix))
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Close)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.remove_custom_model_action(kind, id.clone(), cx);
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
                    .child(div().flex_1().min_w(px(220.)).text_xs().text_color(muted).child(
                        self.skill_notice.clone().unwrap_or_else(|| {
                            "Incluye `/caveman` listo para ahorrar ~70% de tokens. Haz clic para insertar o crea skills nuevas."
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
                                    .primary()
                                    .icon(LucideIconName::Plus)
                                    .label(if self.show_new_skill_form {
                                        "Ocultar form"
                                    } else {
                                        "Crear skill"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_new_skill_form = !this.show_new_skill_form;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("m-skill-paste-md")
                                    .xsmall()
                                    .outline()
                                    .icon(LucideIconName::Copy)
                                    .label("Pegar .md")
                                    .tooltip("Importa un SKILL.md copiado al portapapeles en 1 clic")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let clip = cx
                                            .read_from_clipboard()
                                            .and_then(|item| item.text())
                                            .unwrap_or_default();
                                        match skills::import_skill_markdown(&clip, "skill-importada") {
                                            Ok(slug) => {
                                                this.skills = skills::discover_skills(&this.working_dir);
                                                this.skill_notice = Some(format!("✓ Skill `/{slug}` importada y lista."));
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
                                    .outline()
                                    .icon(LucideIconName::FolderOpen)
                                    .label("Importar carpeta")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.import_skill_dialog(cx);
                                    })),
                            )
                            .child(
                                Button::new("m-skill-folder")
                                    .xsmall()
                                    .outline()
                                    .label("Abrir carpeta")
                                    .on_click(cx.listener(|_, _, _, _| skills::open_skills_folder())),
                            ),
                    ),
            )
            .when(self.show_new_skill_form, |col| {
                col.child(
                    v_flex()
                        .p_3()
                        .gap_2()
                        .rounded(px(12.))
                        .border_1()
                        .border_color(pal.border)
                        .bg(surface)
                        .child(modal_section_label("CREAR NUEVA SKILL REUTILIZABLE (/COMANDO)", muted))
                        .child(Input::new(&self.new_skill_name))
                        .child(Input::new(&self.new_skill_desc))
                        .child(Textarea::new(&self.new_skill_body))
                        .child(
                            h_flex().justify_end().child(
                                Button::new("save-new-skill-btn")
                                    .xsmall()
                                    .primary()
                                    .label("Guardar skill")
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
                        .rounded(px(12.))
                        .border_1()
                        .border_color(pal.hairline)
                        .bg(surface)
                        .text_xs()
                        .text_color(muted)
                        .child("No hay skills aún. Añade una carpeta con SKILL.md o una carpeta que contenga varias."),
                )
            })
            .children(self.skills.iter().enumerate().map(|(ix, s)| {
                let name = s.name.clone();
                div()
                    .id(("m-skill-row", ix))
                    .px_3()
                    .py_2p5()
                    .rounded(px(10.))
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
                                    .child(div().text_size(px(11.)).text_color(muted).child(s.description.clone())),
                            )
                            .child(menu_pill_badge(s.source, false, false, is_dark, fg, muted)),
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
                    .rounded(px(10.))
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
                            .text_size(px(11.))
                            .text_color(muted)
                            .whitespace_normal()
                            .child(if supports {
                                "Cada perfil guarda una sesión independiente para alternar cuentas en 1 clic."
                            } else if kind == AgentKind::OpenCode {
                                "OpenCode unifica modelos gratis con tus proveedores conectados (Copilot, OpenRouter, Google…)."
                            } else {
                                "Antigravity y Google Gemini registran sus límites automáticamente en Usos."
                            }),
                    )
                    .child(
                        Button::new("modal-acc-open-usage")
                            .xsmall()
                            .ghost()
                            .label("Ver cuotas")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_modal = Some(ActiveModal::Usage);
                                cx.notify();
                            })),
                    ),
            )
    }

}
