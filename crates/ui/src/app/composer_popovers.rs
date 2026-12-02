//! Popovers de permisos de ejecución y optimización estructurada de prompts.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_permissions_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let access = self.current_access();
        let lang = self.ui_language;
        let view = cx.entity().clone();

        let access_color = cx.theme().muted_foreground;
        let (access_name, access_icon, tip) = match access {
            PermissionProfile::SafeReadOnly => (
                crate::i18n::tr(lang, "Read", "Lectura"),
                LucideIconName::Eye,
                crate::i18n::tr(
                    lang,
                    "Chat permissions: Read · Reads and plans without touching files",
                    "Permisos de este chat: Lectura · Solo lee y planea, sin tocar archivos",
                ),
            ),
            PermissionProfile::AcceptEdits => (
                crate::i18n::tr(lang, "Edit", "Editar"),
                LucideIconName::ShieldCheck,
                crate::i18n::tr(
                    lang,
                    "Chat permissions: Edit · Modifies project files",
                    "Permisos de este chat: Editar · Modifica archivos del proyecto",
                ),
            ),
            PermissionProfile::FullAutoBypass => (
                "Turbo",
                LucideIconName::Zap,
                crate::i18n::tr(
                    lang,
                    "Chat permissions: Turbo · Full control without asking (terminal, apps & files)",
                    "Permisos de este chat: Turbo · Control total sin pedir permiso (terminal, apps y archivos)",
                ),
            ),
        };

        style_menu_popover(
            Popover::new("composer-permissions-popover")
                .anchor(Anchor::BottomLeft),
            cx.theme().is_dark(),
        )
            .trigger(
                Button::new("composer-permissions-trigger")
                    .xsmall()
                    .ghost()
                    .rounded_full()
                    .tooltip(tip)
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(Icon::new(access_icon).xsmall().text_color(access_color))
                            .child(div().text_size(px(11.)).font_weight(gpui::FontWeight::MEDIUM).child(access_name))
                            .child(Icon::new(LucideIconName::ChevronDown).xsmall()),
                    ),
            )
            .content(move |_, _, pop_cx| {
                let dark_now = pop_cx.theme().is_dark();
                let pal = floating_palette(dark_now);
                let theme_pal = crate::theme::current_palette();
                let fg = pop_cx.theme().foreground;
                let muted = pop_cx.theme().muted_foreground;
                let primary = pop_cx.theme().primary;
                let row_hover = pal.row_hover;
                let sel_bg = gpui::Hsla {
                    alpha: if theme_pal.high_contrast { 0.22 } else if dark_now { 0.13 } else { 0.10 },
                    ..primary
                };
                let sel_border = gpui::Hsla {
                    alpha: if theme_pal.high_contrast { 0.85 } else { 0.0 },
                    ..primary
                };
                let transparent = gpui::Hsla { alpha: 0.0, ..primary };
                let profiles = [
                    (
                        PermissionProfile::SafeReadOnly,
                        LucideIconName::Eye,
                        crate::i18n::tr(lang, "Read", "Lectura"),
                        crate::i18n::tr(lang, "Read & plan only · never edits files or terminal", "Solo lee y planea · no toca archivos ni terminal"),
                    ),
                    (
                        PermissionProfile::AcceptEdits,
                        LucideIconName::ShieldCheck,
                        crate::i18n::tr(lang, "Edit", "Editar"),
                        crate::i18n::tr(lang, "Edits project files directly", "Edita archivos del proyecto directamente"),
                    ),
                    (
                        PermissionProfile::FullAutoBypass,
                        LucideIconName::Zap,
                        "Turbo",
                        crate::i18n::tr(lang, "Full control without asking: terminal, apps & PC", "Control total sin pedir permiso: terminal, apps y PC"),
                    ),
                ];

                v_flex()
                    .w(px(286.))
                    .gap(px(2.))
                    .child(menu_section_header(
                        crate::i18n::tr(lang, "CHAT PERMISSIONS", "PERMISOS DE ESTE CHAT"),
                        muted,
                    ))
                    .children(profiles.into_iter().enumerate().map(|(ix, (prof, ic, title, desc))| {
                        let is_sel = access == prof;
                        let v = view.clone();
                        h_flex()
                            .id(("pick-access", ix))
                            .w_full()
                            .px_2()
                            .py(px(7.))
                            .gap_2()
                            .rounded(px(9.5))
                            .border_1()
                            .border_color(if is_sel { sel_border } else { transparent })
                            .bg(if is_sel { sel_bg } else { transparent })
                            .items_center()
                            .cursor_pointer()
                            .when(!is_sel, |d| d.hover(move |s| s.bg(row_hover)))
                            .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                v.update(cx, |this, cx| {
                                    this.set_access(prof);
                                    cx.notify();
                                });
                                pop.dismiss(window, cx);
                            }))
                            .when(is_sel, |row| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .w(px(3.))
                                        .h(px(22.))
                                        .rounded_full()
                                        .bg(primary),
                                )
                            })
                            .child(
                                Icon::new(ic).size(px(13.5)).text_color(if is_sel {
                                    primary
                                } else {
                                    muted
                                }),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(1.5))
                                    .child(
                                        div()
                                            .text_xs()
                                            .line_height(px(16.))
                                            .font_weight(if is_sel { gpui::FontWeight::SEMIBOLD } else { gpui::FontWeight::MEDIUM })
                                            .text_color(if is_sel { fg } else { gpui::Hsla { alpha: 0.9, ..fg } })
                                            .child(title),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .line_height(px(14.5))
                                            .text_color(if theme_pal.high_contrast { muted } else { gpui::Hsla { alpha: 0.78, ..muted } })
                                            .whitespace_normal()
                                            .child(desc),
                                    ),
                            )
                            .when(is_sel, |row| {
                                row.child(
                                    Icon::new(LucideIconName::Check)
                                        .size(px(13.))
                                        .text_color(primary),
                                )
                            })
                    }))
            })
    }

    pub(in crate::app) fn trigger_prompt_optimize_ai(
        &mut self,
        lang: router::PromptOptimizeLanguage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.structuring_prompt_ai {
            return;
        }
        let cur = self.prompt_input.read(cx).value().to_string();
        if cur.trim().is_empty() {
            return;
        }
        self.structuring_prompt_ai = true;
        self.prompt_opt_seq = self.prompt_opt_seq.wrapping_add(1);
        let seq = self.prompt_opt_seq;
        self.prompt_opt_notice = Some(match lang {
            router::PromptOptimizeLanguage::KeepOriginal => "Optimizando prompt con IA...".to_string(),
            router::PromptOptimizeLanguage::English => "Optimizando y traduciendo a inglés...".to_string(),
        });
        cx.notify();

        let cwd = self.working_dir.clone();
        let original = cur.clone();
        let task = cx.background_executor().spawn(async move {
            router::optimize_prompt_with_ai(&original, lang, cwd, None)
        });
        cx.spawn_in(window, async move |weak_self, cx| {
            let res = task.await;
            let _ = weak_self.update_in(cx, |this, window, cx| {
                if this.prompt_opt_seq != seq {
                    return;
                }
                this.structuring_prompt_ai = false;
                match res {
                    Ok(out) => {
                        let live = this.prompt_input.read(cx).value().to_string();
                        if live == cur {
                            workspace_state::save_composer_draft_async(out.optimized.clone());
                            this.prompt_input.update(cx, |i, cx| {
                                i.set_value(&out.optimized, window, cx);
                            });
                            let delta = if out.original_est_tokens > 0 {
                                let pct = ((out.original_est_tokens as isize - out.optimized_est_tokens as isize) * 100)
                                    / out.original_est_tokens as isize;
                                if pct > 0 {
                                    format!(" (-{pct}%)")
                                } else {
                                    String::new()
                                }
                            } else {
                                String::new()
                            };
                            this.prompt_opt_notice = Some(format!(
                                "{} · ~{}→{} tok{}",
                                out.model_label,
                                out.original_est_tokens,
                                out.optimized_est_tokens,
                                delta
                            ));
                        } else {
                            this.prompt_opt_notice = Some("Borrador modificado mientras optimizaba (no sobreescrito)".into());
                        }
                    }
                    Err(err) => {
                        this.prompt_opt_notice = Some(format!("IA no disponible: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn render_prompt_structure_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let primary = cx.theme().primary;
        let busy = self.structuring_prompt_ai;
        let notice = self.prompt_opt_notice.clone();
        let btn_bg: gpui::Hsla = if busy {
            gpui::Hsla { alpha: if is_dark { 0.18 } else { 0.14 }, ..primary }
        } else {
            gpui::rgb_to_hsla(pal.pill_bg)
        };
        let btn_border: gpui::Hsla = if busy {
            gpui::Hsla { alpha: 0.45, ..primary }
        } else {
            gpui::rgb_to_hsla(pal.border)
        };
        let view = cx.entity().clone();
        let tip = notice
            .clone()
            .unwrap_or_else(|| "Limpiar y estructurar prompt (Local $0 · IA ES · IA → Inglés -25% tok)".into());

        style_menu_popover(
            Popover::new("comp-structure-popover")
                .anchor(Anchor::BottomRight),
            is_dark,
        )
            .trigger(
                Button::new("comp-structure-btn")
                    .xsmall()
                    .ghost()
                    .w(px(24.))
                    .h(px(24.))
                    .p_0()
                    .rounded_full()
                    .bg(btn_bg)
                    .border_1()
                    .border_color(btn_border)
                    .tooltip(tip)
                    .child(if busy {
                        crate::usage_ring::orbital_arc(
                            "comp-structure-arc",
                            12.5,
                            cx.theme().primary,
                            is_dark,
                        )
                    } else {
                        Icon::new(LucideIconName::Sparkles)
                            .size(px(12.5))
                            .text_color(cx.theme().muted_foreground)
                            .into_any_element()
                    }),
            )
                    .content(move |_, _, pop_cx| {
                        let dark_now = pop_cx.theme().is_dark();
                        let pal = floating_palette(dark_now);
                        let fg = pop_cx.theme().foreground;
                        let muted = pop_cx.theme().muted_foreground;
                        let row_hover = pal.row_hover;
                        let v_local = view.clone();
                        let v_ai_es = view.clone();
                        let v_ai_en = view.clone();

                        v_flex()
                            .w(px(294.))
                            .gap(px(2.))
                            .child(menu_section_header("ESTRUCTURAR PROMPT", muted))
                            .child(
                                div()
                                    .id("opt-prompt-local")
                                    .px_2p5()
                                    .py(px(7.))
                                    .rounded(px(9.))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(row_hover))
                                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                        v_local.update(cx, |this, cx| {
                                            let cur = this.prompt_input.read(cx).value().to_string();
                                            let proj_dir = this.current_project();
                                            let out = router::structure_prompt_zero_cost_in_dir(
                                                &cur,
                                                Some(proj_dir.as_path()),
                                            );
                                            if out.changed {
                                                workspace_state::save_composer_draft_async(out.structured.clone());
                                                this.prompt_input.update(cx, |i, cx| {
                                                    i.set_value(&out.structured, window, cx);
                                                });
                                                let mut parts = vec!["Local ($0)".to_string()];
                                                if out.task_count > 1 {
                                                    parts.push(format!("{} tareas", out.task_count));
                                                }
                                                if out.resolved_file_count > 0 {
                                                    parts.push(format!("{} ruta(s) resuelta(s)", out.resolved_file_count));
                                                } else if out.file_count > 0 {
                                                    parts.push(format!("{} archivo(s)", out.file_count));
                                                }
                                                if out.original_est_tokens > out.structured_est_tokens
                                                    && out.original_est_tokens > 0
                                                {
                                                    let pct = ((out.original_est_tokens - out.structured_est_tokens) * 100)
                                                        / out.original_est_tokens;
                                                    if pct > 0 {
                                                        parts.push(format!(
                                                            "~{}→{} tok (-{pct}%)",
                                                            out.original_est_tokens,
                                                            out.structured_est_tokens
                                                        ));
                                                    }
                                                }
                                                this.prompt_opt_notice = Some(parts.join(" · "));
                                            } else {
                                                this.prompt_opt_notice = Some("Prompt ya limpio y estructurado".into());
                                            }
                                            cx.notify();
                                        });
                                        pop.dismiss(window, cx);
                                    }))
                                    .child(
                                        v_flex()
                                            .gap(px(2.))
                                            .child(
                                                h_flex()
                                                    .justify_between()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        h_flex()
                                                            .gap_2()
                                                            .items_center()
                                                            .child(Icon::new(LucideIconName::Zap).size(px(13.)).text_color(muted))
                                                            .child(div().text_xs().font_weight(gpui::FontWeight::MEDIUM).text_color(gpui::Hsla { alpha: 0.92, ..fg }).child("Limpiar y estructurar ($0)")),
                                                    )
                                                    .child(menu_pill_badge("Instantáneo", false, false, dark_now, fg, muted)),
                                            )
                                            .child(
                                                div()
                                                    .pl(px(21.))
                                                    .text_size(px(10.5))
                                                    .text_color(gpui::Hsla { alpha: 0.78, ..muted })
                                                    .whitespace_normal()
                                                    .child("Quita relleno, divide tareas sin duplicar y resuelve rutas reales del proyecto."),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .id("opt-prompt-ai-es")
                                    .px_2p5()
                                    .py(px(7.))
                                    .rounded(px(9.))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(row_hover))
                                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                        v_ai_es.update(cx, |this, cx| {
                                            this.trigger_prompt_optimize_ai(
                                                router::PromptOptimizeLanguage::KeepOriginal,
                                                window,
                                                cx,
                                            );
                                        });
                                        pop.dismiss(window, cx);
                                    }))
                                    .child(
                                        v_flex()
                                            .gap(px(2.))
                                            .child(
                                                h_flex()
                                                    .justify_between()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        h_flex()
                                                            .gap_2()
                                                            .items_center()
                                                            .child(Icon::new(LucideIconName::Sparkles).size(px(13.)).text_color(muted))
                                                            .child(div().text_xs().font_weight(gpui::FontWeight::MEDIUM).text_color(gpui::Hsla { alpha: 0.92, ..fg }).child("Optimizar con IA (Español)")),
                                                    )
                                                    .child(menu_pill_badge("IA gratis", false, false, dark_now, fg, muted)),
                                            )
                                            .child(
                                                div()
                                                    .pl(px(21.))
                                                    .text_size(px(10.5))
                                                    .text_color(gpui::Hsla { alpha: 0.78, ..muted })
                                                    .whitespace_normal()
                                                    .child("Compacta y estructura mejor preservando código, rutas y errores verbatim."),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .id("opt-prompt-ai-en")
                                    .px_2p5()
                                    .py(px(7.))
                                    .rounded(px(9.))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(row_hover))
                                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                        v_ai_en.update(cx, |this, cx| {
                                            this.trigger_prompt_optimize_ai(
                                                router::PromptOptimizeLanguage::English,
                                                window,
                                                cx,
                                            );
                                        });
                                        pop.dismiss(window, cx);
                                    }))
                                    .child(
                                        v_flex()
                                            .gap(px(2.))
                                            .child(
                                                h_flex()
                                                    .justify_between()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        h_flex()
                                                            .gap_2()
                                                            .items_center()
                                                            .child(Icon::new(LucideIconName::Bot).size(px(13.)).text_color(muted))
                                                            .child(div().text_xs().font_weight(gpui::FontWeight::MEDIUM).text_color(gpui::Hsla { alpha: 0.92, ..fg }).child("Optimizar con IA → Inglés")),
                                                    )
                                                    .child(menu_pill_badge("-25% tok", true, false, dark_now, fg, muted)),
                                            )
                                            .child(
                                                div()
                                                    .pl(px(21.))
                                                    .text_size(px(10.5))
                                                    .text_color(gpui::Hsla { alpha: 0.78, ..muted })
                                                    .whitespace_normal()
                                                    .child("Traduce instrucciones a inglés técnico (menos tokens BPE) sin tocar código ni textos de UI."),
                                            ),
                                    ),
                            )
                    })
    }

}
