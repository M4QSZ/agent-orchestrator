use super::*;
use crate::i18n::t;

impl AgentCockpitApp {
    pub(super) fn terminal_menu(
        &self,
        running: bool,
        dir: String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let view = cx.entity().clone();
        let more = t("More options", "Más opciones");
        style_menu_popover(
            Popover::new("term-menu").anchor(Anchor::TopRight),
            cx.theme().is_dark(),
        )
        .trigger(
            Button::new("term-more")
                .xsmall()
                .ghost()
                .tab_stop(true)
                .accessibility_label(more)
                .tooltip(more)
                .label("⋯"),
        )
        .content(move |_, window, pop_cx| {
            let shell = view.read(pop_cx).process_log.is_none();
            let item =
                |id: &'static str,
                 icon: LucideIconName,
                 label: &'static str,
                 action: fn(&mut Self, &mut Window, &mut Context<Self>)| {
                    let owner = view.clone();
                    Button::new(id)
                        .small()
                        .ghost()
                        .tab_stop(true)
                        .icon(icon)
                        .label(label)
                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                            pop.dismiss(window, cx);
                            owner.update(cx, |this, cx| action(this, window, cx));
                        }))
                };

            v_flex()
                .w(clamped_popover_w(222., window))
                .gap_1()
                .child(
                    div()
                        .px_2()
                        .truncate()
                        .text_xs()
                        .text_color(pop_cx.theme().muted_foreground)
                        .child(dir.clone()),
                )
                .when(shell && !running, |menu| {
                    menu.child(item(
                        "term-restart",
                        LucideIconName::RefreshCw,
                        t("Restart shell", "Reiniciar shell"),
                        |this, _, cx| {
                            this.ensure_embedded_terminal_started(this.terminal_dir());
                            this.start_terminal_poll(cx);
                            cx.notify();
                        },
                    ))
                })
                .child(item(
                    "term-open-native",
                    LucideIconName::ExternalLink,
                    t("Open native terminal", "Abrir terminal nativa"),
                    |this, _, cx| this.open_native_terminal(cx),
                ))
                .child(item(
                    "term-copy-buf",
                    LucideIconName::Copy,
                    t("Copy output", "Copiar salida"),
                    |this, _, cx| {
                        let text = if let Some((_, out)) = &this.process_log {
                            out.clone()
                        } else if let Some(term) = &this.embedded_terminal {
                            term.snapshot(220).lines.join("\n")
                        } else {
                            return;
                        };
                        if !text.trim().is_empty() {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                        }
                    },
                ))
                .when(shell, |menu| {
                    menu.child(item(
                        "term-to-chat",
                        LucideIconName::Send,
                        t("Paste filtered output", "Pegar salida filtrada"),
                        |this, window, cx| {
                            if let Some(term) = &this.embedded_terminal {
                                let tail = term.filtered_tail_for_chat(80);
                                if !tail.trim().is_empty() {
                                    let snippet = format!("```text\n{tail}\n```\n");
                                    this.prompt_input.update(cx, |inp, cx| {
                                        let cur = inp.value().to_string();
                                        let next = if cur.is_empty() {
                                            snippet
                                        } else {
                                            format!("{cur}\n{snippet}")
                                        };
                                        inp.set_value(&next, window, cx);
                                    });
                                }
                            }
                            cx.notify();
                        },
                    ))
                    .child(item(
                        "term-clear",
                        LucideIconName::Delete,
                        t("Clear terminal", "Limpiar terminal"),
                        |this, _, cx| {
                            if let Some(term) = &this.embedded_terminal {
                                term.clear_buffer();
                            }
                            cx.notify();
                        },
                    ))
                })
        })
    }
}
