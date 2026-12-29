//! Renderizado de la vista detallada de un equipo remoto (hilos, turnos y compositor).

use crate::readability::ui_px;
use super::super::*;
use super::{element_key, profile_label, status_dot};

impl AgentCockpitApp {
    pub(super) fn render_peer_view(&self, id: &str, cx: &mut Context<Self>) -> gpui::AnyElement {
        let muted = cx.theme().muted_foreground;
        let Some(peer) = self.peers.peer(id).cloned() else {
            return div()
                .text_sm()
                .child(crate::i18n::t("This device is no longer in the list.", "Este equipo ya no está en la lista."))
                .into_any_element();
        };
        let live = self.peers.live.get(id);
        let online = live.and_then(|l| l.online);
        let error = live.and_then(|l| l.error.clone());
        let active_via = live.and_then(|l| l.active_transport);
        let state = live.and_then(|l| l.state.clone()).unwrap_or_default();
        let selected = if self.peers.new_chat {
            None
        } else {
            self.peers.thread.clone()
        };
        let current = selected
            .as_ref()
            .and_then(|sel| state.threads.iter().find(|t| &t.id == sel))
            .cloned();
        let running = current.as_ref().is_some_and(|t| t.running);
        let queued = current.as_ref().map_or(0, |t| t.queued);
        let projects = state.project_list();
        let forget_id = peer.id.clone();
        let refresh_id = peer.id.clone();
        let sync_id = peer.id.clone();
        let has_relay = peer.has_relay();
        let cur_transport = peer.transport;
        let peer_id_auto = peer.id.clone();
        let peer_id_lan = peer.id.clone();
        let peer_id_4g = peer.id.clone();
        let shown_origin = if cur_transport == orchestrator_runtime::remote_client::PeerTransport::RelayOnly {
            peer.relay_endpoint().unwrap_or(&peer.origin)
        } else {
            &peer.origin
        };
        let status_text = match online {
            Some(true) => format!(
                "{}{}{}",
                crate::i18n::t("Online", "En línea"),
                active_via.map(|v| format!(" · {v}")).unwrap_or_default(),
                if state.resources.is_empty() {
                    String::new()
                } else {
                    format!(" · {}", state.resources)
                }
            ),
            Some(false) => error
                .clone()
                .unwrap_or_else(|| crate::i18n::t("Offline", "Sin conexión").into()),
            None => crate::i18n::t("Checking…", "Comprobando…").into(),
        };

        let mut groups: Vec<(String, Vec<orchestrator_runtime::remote_client::RemoteThread>)> =
            Vec::new();
        for thread in &state.threads {
            let key = thread
                .project
                .clone()
                .unwrap_or_else(|| crate::i18n::t("No project", "Sin proyecto").into());
            match groups.iter_mut().find(|(name, _)| *name == key) {
                Some((_, list)) => list.push(thread.clone()),
                None => groups.push((key, vec![thread.clone()])),
            }
        }

        let header = h_flex()
            .gap_2()
            .items_center()
            .justify_between()
            .p_2p5()
            .rounded(crate::theme::radius::control())
            .bg(cx.theme().sidebar)
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .min_w_0()
                    .child(div().w(ui_px(9.)).h(ui_px(9.)).rounded_full().bg(status_dot(online)))
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(format!(
                                        "{} · {}",
                                        peer.label,
                                        state.host.clone().unwrap_or_default()
                                    )),
                            )
                            .child(div().text_xs().text_color(muted).truncate().child(format!(
                                "{} · {} · {}",
                                shown_origin,
                                if peer.trusted {
                                    crate::i18n::t("trusted", "confianza")
                                } else {
                                    crate::i18n::t("read-only", "solo lectura")
                                },
                                status_text
                            ))),
                    ),
            )
            .child(
                h_flex()
                    .gap_1()
                    .flex_wrap()
                    .when(has_relay, |row| {
                        use orchestrator_runtime::remote_client::PeerTransport;
                        row.child(
                            Button::new("peer-tr-auto")
                                .xsmall()
                                .when(cur_transport == PeerTransport::Auto, |b| b.primary())
                                .when(cur_transport != PeerTransport::Auto, |b| b.outline())
                                .label("Auto")
                                .tooltip(crate::i18n::t(
                                    "Wi-Fi first with automatic 4G fallback",
                                    "Wi-Fi primero con respaldo automático 4G",
                                ))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_peer_transport(&peer_id_auto, PeerTransport::Auto, cx);
                                })),
                        )
                        .when(peer.origin.starts_with("http://"), |r| {
                            r.child(
                                Button::new("peer-tr-wifi")
                                    .xsmall()
                                    .when(cur_transport == PeerTransport::LanOnly, |b| b.primary())
                                    .when(cur_transport != PeerTransport::LanOnly, |b| b.outline())
                                    .label("Wi-Fi")
                                    .tooltip(crate::i18n::t(
                                        "Force Wi-Fi LAN-only connection",
                                        "Forzar conexión solo por Wi-Fi LAN",
                                    ))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_peer_transport(&peer_id_lan, PeerTransport::LanOnly, cx);
                                    })),
                            )
                        })
                        .child(
                            Button::new("peer-tr-4g")
                                .xsmall()
                                .when(cur_transport == PeerTransport::RelayOnly, |b| b.primary())
                                .when(cur_transport != PeerTransport::RelayOnly, |b| b.outline())
                                .label("4G")
                                .tooltip(crate::i18n::t(
                                    "Force 4G Relay connection to test/use outside Wi-Fi",
                                    "Forzar conexión por Relay 4G para probar/usar fuera de Wi-Fi",
                                ))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_peer_transport(&peer_id_4g, PeerTransport::RelayOnly, cx);
                                })),
                        )
                    })
                    .child(
                        Button::new("peer-sync-chats")
                            .xsmall()
                            .outline()
                            .icon(LucideIconName::RefreshCw)
                            .label(crate::i18n::t("Sync chats", "Sincronizar chats"))
                            .tooltip(crate::i18n::t(
                                "Merges chats per turn between this device and the remote one (outage backup)",
                                "Fusiona chats por turno entre este equipo y el remoto (respaldo anti-apagón)",
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| this.sync_peer_chats(&sync_id, cx))),
                    )
                    .child(
                        Button::new("peer-refresh")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::RefreshCw)
                            .tooltip(crate::i18n::t("Refresh", "Actualizar"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.refresh_peer_state(&refresh_id, cx);
                                this.probe_peer(&refresh_id, cx);
                            })),
                    )
                    .child(
                        Button::new("peer-forget")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::Delete)
                            .label(crate::i18n::t("Remove", "Quitar"))
                            .on_click(cx.listener(move |this, _, _, cx| this.forget_peer(&forget_id, cx))),
                    ),
            );

        let list = v_flex()
            .id("peer-thread-list")
            .w(ui_px(250.))
            .flex_shrink_0()
            .h(ui_px(470.))
            .overflow_y_scroll()
            .gap_1()
            .p_1p5()
            .rounded(crate::theme::radius::control())
            .border_1()
            .border_color(cx.theme().border)
            .child(
                Button::new("peer-new-chat")
                    .small()
                    .ghost()
                    .w_full()
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .items_center()
                            .child(Icon::new(LucideIconName::MessageSquarePlus).small())
                            .child(div().text_sm().child(crate::i18n::t("New remote chat", "Nuevo chat remoto"))),
                    )
                    .when(self.peers.new_chat, |b| b.primary())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.peers.new_chat = true;
                        this.peers.thread = None;
                        cx.notify();
                    })),
            )
            .when(state.threads.is_empty(), |col| {
                col.child(div().p_2().text_xs().text_color(muted).child(
                    if online == Some(true) {
                        crate::i18n::t("No chats on that device.", "Sin chats en ese equipo.")
                    } else {
                        crate::i18n::t("Waiting for device…", "Esperando al equipo…")
                    },
                ))
            })
            .children(groups.into_iter().map(|(project, threads)| {
                v_flex()
                    .gap_0p5()
                    .pt_1()
                    .child(
                        h_flex()
                            .gap_1()
                            .px_1()
                            .items_center()
                            .child(Icon::new(LucideIconName::Folder).xsmall().text_color(muted))
                            .child(
                                div()
                                    .text_size(ui_px(10.))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(muted)
                                    .truncate()
                                    .child(project.to_uppercase()),
                            ),
                    )
                    .children(threads.into_iter().map(|thread| {
                        let is_sel = selected.as_deref() == Some(thread.id.as_str());
                        let tid = thread.id.clone();
                        div()
                            .id(element_key("peer-thread", &thread.id))
                            .px_2()
                            .py_1p5()
                            .rounded(crate::theme::radius::compact())
                            .cursor_pointer()
                            .when(is_sel, |d| d.bg(cx.theme().accent))
                            .when(!is_sel, |d| d.hover(|s| s.bg(cx.theme().muted)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.peers.thread = Some(tid.clone());
                                this.peers.new_chat = false;
                                this.peers.transcript_scroll.scroll_to_bottom();
                                cx.notify();
                            }))
                            .child(
                                v_flex()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(if is_sel {
                                                gpui::FontWeight::SEMIBOLD
                                            } else {
                                                gpui::FontWeight::MEDIUM
                                            })
                                            .truncate()
                                            .child(thread.title.clone()),
                                    )
                                    .child(
                                        h_flex()
                                            .gap_1p5()
                                            .items_center()
                                            .child(
                                                div()
                                                    .w(ui_px(6.))
                                                    .h(ui_px(6.))
                                                    .rounded_full()
                                                    .bg(if thread.running {
                                                        rgb(0xf59e0b)
                                                    } else {
                                                        rgb(0x64748b)
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .text_size(ui_px(10.))
                                                    .text_color(muted)
                                                    .truncate()
                                                    .child(format!(
                                                        "{}{}",
                                                        thread.model.clone().unwrap_or_default(),
                                                        if thread.running {
                                                            crate::i18n::t(" · typing…", " · escribiendo…")
                                                        } else {
                                                            ""
                                                        }
                                                    )),
                                            ),
                                    ),
                            )
                    }))
            }));

        let turns = v_flex()
            .id("peer-turns")
            .flex_1()
            .min_h(ui_px(200.))
            .h(ui_px(300.))
            .track_scroll(&self.peers.transcript_scroll)
            .overflow_y_scroll()
            .gap_2()
            .p_2()
            .rounded(crate::theme::radius::control())
            .border_1()
            .border_color(cx.theme().border)
            .when(current.is_none(), |col| {
                col.child(div().text_xs().text_color(muted).child(
                    if self.peers.new_chat || selected.is_some() {
                        crate::i18n::t(
                            "Type below to start the chat on the remote device.",
                            "Escribe abajo para iniciar el chat en el equipo remoto.",
                        )
                    } else {
                        crate::i18n::t("Choose a chat on the left.", "Elige un chat de la izquierda.")
                    },
                ))
            })
            .children(
                current
                    .iter()
                    .flat_map(|thread| thread.turns.clone())
                    .enumerate()
                    .map(|(ix, turn)| {
                        let body = if turn.text.trim().is_empty() {
                            turn.error
                                .clone()
                                .or(turn.status.clone())
                                .unwrap_or_else(|| crate::i18n::t("Thinking…", "Pensando…").into())
                        } else {
                            turn.text.clone()
                        };
                        let copy_value = body.clone();
                        let bubble = v_flex()
                            .gap_1()
                            .max_w(ui_px(560.))
                            .px_3()
                            .py_2()
                            .rounded(crate::theme::radius::control())
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(if turn.user {
                                cx.theme().secondary
                            } else {
                                cx.theme().background
                            })
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .gap_2()
                                    .child(div().text_size(ui_px(10.)).text_color(muted).child(
                                        if turn.user {
                                            crate::i18n::t("You", "Tú")
                                        } else {
                                            crate::i18n::t("Response", "Respuesta")
                                        },
                                    ))
                                    .child(
                                        Clipboard::new(element_key(
                                            &format!("peer-copy-{ix}"),
                                            &copy_value,
                                        ))
                                        .xsmall()
                                        .tooltip(crate::i18n::t("Copy", "Copiar"))
                                        .value(copy_value),
                                    ),
                            )
                            .child(div().text_sm().whitespace_normal().child(
                                if !turn.user && turn.error.is_none() && !running && !turn.text.is_empty() {
                                    crate::reply_choices::plain_reply(&body, ix, &self.peers.prompt_input)
                                } else {
                                    div().child(body).into_any_element()
                                }
                            ))
                            .when_some(
                                turn.error.clone().filter(|_| !turn.text.trim().is_empty()),
                                |b, err| b.child(div().text_xs().text_color(rgb(0xef4444)).child(err)),
                            );
                        h_flex()
                            .w_full()
                            .when(turn.user, |row| row.justify_end())
                            .child(bubble)
                    }),
            );

        let can_send = online == Some(true)
            && !self.peers.busy
            && (current.is_some() || self.peers.new_chat || selected.is_some());
        let composer = v_flex()
            .gap_2()
            .when(self.peers.new_chat, |col| {
                col.child(
                    h_flex()
                        .gap_1()
                        .flex_wrap()
                        .items_center()
                        .child(div().text_xs().text_color(muted).child(crate::i18n::t("Project:", "Proyecto:")))
                        .children(projects.iter().map(|project| {
                            let value = if project.path.is_empty() {
                                project.name.clone()
                            } else {
                                project.path.clone()
                            };
                            let is_sel = self.peers.project.as_deref() == Some(value.as_str());
                            let button = Button::new(element_key("peer-project", &value))
                                .xsmall()
                                .label(project.name.clone())
                                .tooltip(value.clone());
                            (if is_sel {
                                button.primary()
                            } else {
                                button.outline()
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.peers.project = Some(value.clone());
                                cx.notify();
                            }))
                        })),
                )
            })
            .when(peer.trusted, |col| {
                col.child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(div().text_xs().text_color(muted).child(crate::i18n::t("Permissions:", "Permisos:")))
                        .children(
                            [
                                PermissionProfile::SafeReadOnly,
                                PermissionProfile::AcceptEdits,
                                PermissionProfile::FullAutoBypass,
                            ]
                            .into_iter()
                            .enumerate()
                            .map(|(ix, profile)| {
                                let button =
                                    Button::new(("peer-profile", ix)).xsmall().label(profile_label(profile));
                                (if self.peers.profile == profile {
                                    button.primary()
                                } else {
                                    button.outline()
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.peers.profile = profile;
                                    cx.notify();
                                }))
                            }),
                        ),
                )
            })
            .child(
                div()
                    .relative()
                    .p_1()
                    .rounded(crate::theme::radius::control())
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(Textarea::new(&self.peers.prompt_input).appearance(false))
                    .when_some(
                        (!self.peers.prompt_input.read(cx).value().trim().is_empty())
                            .then(|| self.inline_ghost_suggestion.clone())
                            .flatten(),
                        |box_div, ghost| {
                            let input_entity = self.peers.prompt_input.clone();
                            box_div.child(super::composer_ghost::render_inline_ghost_overlay(
                                ghost,
                                cx.theme().is_dark(),
                                muted,
                                move |window, cx| {
                                    super::composer_ghost::textarea_ghost_geometry(
                                        &input_entity,
                                        window,
                                        cx,
                                    )
                                },
                            ))
                        },
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        Button::new("peer-send")
                            .small()
                            .primary()
                            .icon(LucideIconName::ArrowUp)
                            .label(if running || queued > 0 {
                                crate::i18n::t("Add to queue", "Añadir a la fila")
                            } else {
                                crate::i18n::t("Send", "Enviar")
                            })
                            .loading(self.peers.busy)
                            .when(can_send, |b| {
                                b.on_click(cx.listener(|this, _, window, cx| {
                                    this.send_peer_prompt(window, cx)
                                }))
                            }),
                    )
                    .when(running, |row| {
                        row.child(
                            Button::new("peer-stop")
                                .small()
                                .outline()
                                .icon(LucideIconName::Square)
                                .label(crate::i18n::t("Stop", "Detener"))
                                .on_click(cx.listener(|this, _, _, cx| this.stop_peer_thread(cx))),
                        )
                    })
                    .when(queued > 0, |row| {
                        row.child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                    format!("{queued} queued")
                                } else {
                                    format!("{queued} en fila")
                                }),
                        )
                    })
                    .child(div().flex_1().text_xs().text_color(muted).whitespace_normal().child(
                        self.peers.notice.clone().unwrap_or_else(|| {
                            if peer.trusted {
                                crate::i18n::t(
                                    "Trusted device: choose permissions for each send.",
                                    "Equipo de confianza: elige permisos para cada envío.",
                                )
                                .into()
                            } else {
                                crate::i18n::t(
                                    "Read-only: the remote device will not edit files.",
                                    "Solo lectura: el equipo remoto no editará archivos.",
                                )
                                .into()
                            }
                        }),
                    )),
            );

        v_flex()
            .gap_2()
            .child(header)
            .child(
                h_flex()
                    .gap_2()
                    .items_start()
                    .child(list)
                    .child(v_flex().flex_1().min_w_0().gap_2().child(turns).child(composer)),
            )
            .into_any_element()
    }
}
