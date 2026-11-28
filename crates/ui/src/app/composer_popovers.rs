//! Popovers de permisos de ejecución y optimización estructurada de prompts.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_permissions_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let access = self.current_access();
        let is_dark = cx.theme().is_dark();
        let view = cx.entity().clone();

        let pill_bg = if is_dark { rgba(0xffffff09) } else { rgba(0x00000005) };
        let pill_border = if is_dark { rgba(0xffffff16) } else { rgba(0x00000012) };
        let access_color = cx.theme().muted_foreground;
        let (access_name, access_icon, tip) = match access {
            PermissionProfile::SafeReadOnly => (
                "Lectura",
                LucideIconName::Eye,
                "Permisos de este chat: Lectura · Solo lee y planea, sin tocar archivos",
            ),
            PermissionProfile::AcceptEdits => (
                "Editar",
                LucideIconName::ShieldCheck,
                "Permisos de este chat: Editar · Modifica archivos del proyecto",
            ),
            PermissionProfile::FullAutoBypass => (
                "Turbo",
                LucideIconName::Zap,
                "Permisos de este chat: Turbo · Control total sin pedir permiso (terminal, apps y archivos)",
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
                    .bg(pill_bg)
                    .border_1()
                    .border_color(pill_border)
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
                let fg = pop_cx.theme().foreground;
                let muted = pop_cx.theme().muted_foreground;
                let row_hover = pal.row_hover;
                let profiles = [
                    (
                        PermissionProfile::SafeReadOnly,
                        LucideIconName::Eye,
                        "Lectura",
                        "Solo lee y planea · no toca archivos ni terminal",
                    ),
                    (
                        PermissionProfile::AcceptEdits,
                        LucideIconName::ShieldCheck,
                        "Editar",
                        "Edita archivos del proyecto directamente",
                    ),
                    (
                        PermissionProfile::FullAutoBypass,
                        LucideIconName::Zap,
                        "Turbo",
                        "Control total sin pedir permiso: terminal, apps y PC",
                    ),
                ];

                v_flex()
                    .w(px(286.))
                    .gap(px(2.))
                    .child(menu_section_header("PERMISOS DE ESTE CHAT", muted))
                    .children(profiles.into_iter().enumerate().map(|(ix, (prof, ic, title, desc))| {
                        let is_sel = access == prof;
                        let v = view.clone();
                        h_flex()
                            .id(("pick-access", ix))
                            .w_full()
                            .px_2p5()
                            .py(px(7.))
                            .gap_2p5()
                            .rounded(px(9.))
                            .border_1()
                            .border_color(if is_sel { pal.row_active_border } else { rgba(0x00000000) })
                            .when(is_sel, |d| d.bg(pal.row_active))
                            .items_start()
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                v.update(cx, |this, cx| {
                                    this.set_access(prof);
                                    cx.notify();
                                });
                                pop.dismiss(window, cx);
                            }))
                            .child(
                                div()
                                    .pt(px(2.))
                                    .child(Icon::new(ic).size(px(13.)).text_color(if is_sel { fg } else { muted })),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(2.))
                                    .child(
                                        h_flex()
                                            .justify_between()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(if is_sel { gpui::FontWeight::SEMIBOLD } else { gpui::FontWeight::MEDIUM })
                                                    .text_color(if is_sel { fg } else { gpui::Hsla { alpha: 0.9, ..fg } })
                                                    .child(title),
                                            )
                                            .when(is_sel, |r| {
                                                r.child(menu_pill_badge("Activo", true, false, dark_now, fg, muted))
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(gpui::Hsla { alpha: 0.78, ..muted })
                                            .whitespace_normal()
                                            .child(desc),
                                    ),
                            )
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
        let busy = self.structuring_prompt_ai;
        let notice = self.prompt_opt_notice.clone();
        let btn_bg = if busy {
            if is_dark { rgba(0x3b82f626) } else { rgba(0x3b82f618) }
        } else if is_dark {
            rgba(0xffffff0c)
        } else {
            rgba(0x00000008)
        };
        let btn_border = if busy {
            if is_dark { rgba(0x60a5fa66) } else { rgba(0x2563eb44) }
        } else if is_dark {
            rgba(0xffffff1a)
        } else {
            rgba(0x00000014)
        };
        let view = cx.entity().clone();
        let tip = notice
            .clone()
            .unwrap_or_else(|| "Estructurar u optimizar prompt (Local $0 · IA ES · IA → Inglés -25% tok)".into());

        style_menu_popover(
            Popover::new("comp-structure-popover")
                .anchor(Anchor::BottomRight),
            cx.theme().is_dark(),
        )
            .trigger(
                Button::new("comp-structure-btn")
                    .xsmall()
                    .ghost()
                    .rounded_full()
                    .bg(btn_bg)
                    .border_1()
                    .border_color(btn_border)
                    .tooltip(tip)
                    .child(if busy {
                        Spinner::new().xsmall().into_any_element()
                    } else {
                        Icon::new(LucideIconName::Sparkles)
                            .xsmall()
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
                                            let next = router::structure_prompt_zero_cost(&cur);
                                            if next != cur {
                                                workspace_state::save_composer_draft_async(next.clone());
                                                this.prompt_input.update(cx, |i, cx| {
                                                    i.set_value(&next, window, cx);
                                                });
                                            }
                                            this.prompt_opt_notice = Some("Estructurado local ($0)".into());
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
                                                            .child(div().text_xs().font_weight(gpui::FontWeight::MEDIUM).text_color(gpui::Hsla { alpha: 0.92, ..fg }).child("Estructurar local ($0)")),
                                                    )
                                                    .child(menu_pill_badge("Instantáneo", false, false, dark_now, fg, muted)),
                                            )
                                            .child(
                                                div()
                                                    .pl(px(21.))
                                                    .text_size(px(10.5))
                                                    .text_color(gpui::Hsla { alpha: 0.78, ..muted })
                                                    .whitespace_normal()
                                                    .child("Ordena en GOAL / FILES / CONSTRAINTS / VERIFY sin gastar tokens."),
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
