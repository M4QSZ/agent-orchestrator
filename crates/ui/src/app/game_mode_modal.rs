//! Sección dedicada de Modo Juego · IA remota: selección de tareas (lectura, edición, ejecución),
//! máquina destino emparejada y modelo preferido.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_game_mode_modal(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let tile_bg = modal_tile_bg(is_dark);

        let routing = self.game_mode_routing.clone();
        let peers = self.peers.peers.clone();
        let has_peers = !peers.is_empty();
        let active_peer_label = routing
            .target_peer_id
            .as_deref()
            .and_then(|id| peers.iter().find(|p| p.id == id))
            .or_else(|| peers.iter().find(|p| p.trusted))
            .or_else(|| peers.first())
            .map(|p| p.label.clone());

        let models = all_models_with_discovered(&self.custom_models, &self.discovered_models);
        let selected_model = routing.target_model.clone();

        v_flex()
            .w_full()
            .gap_3p5()
            // 1. Master Game Mode toggle
            .child(
                v_flex()
                    .w_full()
                    .p_3()
                    .gap_1()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|g| settings_section(g, tile_bg, pal.hairline))
                    .child(modal_section_label(
                        crate::i18n::tr(lang, "REMOTE AI · GAME MODE", "MODO JUEGO · IA REMOTA"),
                        muted,
                    ))
                    .child(settings_row(
                        crate::i18n::tr(lang, "Enable Remote AI Offload", "Activar Modo Juego · IA remota"),
                        Some(
                            crate::i18n::tr(
                                lang,
                                "Pauses heavy glass effects and delegates selected AI work to another paired PC.",
                                "Pausa efectos pesados de GPU y delega el trabajo seleccionado a otro equipo emparejado.",
                            )
                            .into(),
                        ),
                        settings_switch(
                            "gm-master-toggle",
                            self.game_mode,
                            crate::i18n::tr(lang, "Game Mode", "Modo Juego"),
                            is_dark,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let next = !this.game_mode;
                            this.game_mode = next;
                            let _ = orchestrator_runtime::offload::set_game_mode(next);
                            cx.notify();
                        }))
                        .into_any_element(),
                        fg,
                        muted,
                    ))
                    .child(settings_status_text(
                        if self.game_mode {
                            match &active_peer_label {
                                Some(name) => format!(
                                    "{} · {name}",
                                    crate::i18n::tr(lang, "Active · Routing to", "Activo · Enviando a")
                                ),
                                None => crate::i18n::tr(
                                    lang,
                                    "Active · Pair a device below to route tasks",
                                    "Activo · Empareja un equipo abajo para enviar tareas",
                                )
                                .to_string(),
                            }
                        } else {
                            crate::i18n::tr(
                                lang,
                                "Off · Tasks run locally on this machine",
                                "Desactivado · Las tareas corren en este equipo",
                            )
                            .to_string()
                        },
                        if self.game_mode && active_peer_label.is_some() {
                            theme_pal.ok
                        } else if self.game_mode {
                            theme_pal.warn
                        } else {
                            rgba(0x94a3b8aa)
                        },
                        muted,
                    )),
            )
            // 2. What to send (Read / Edit / Execute)
            .child(
                v_flex()
                    .w_full()
                    .p_3()
                    .gap_1()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|g| settings_section(g, tile_bg, pal.hairline))
                    .child(modal_section_label(
                        crate::i18n::tr(lang, "WHAT TO DELEGATE", "QUÉ ENVIAR A LA MÁQUINA REMOTA"),
                        muted,
                    ))
                    .child(settings_row(
                        crate::i18n::tr(lang, "Read & analysis", "Lectura y análisis"),
                        Some(
                            crate::i18n::tr(
                                lang,
                                "File reading, codebase search, and research.",
                                "Lectura de archivos, búsqueda en código e investigación.",
                            )
                            .into(),
                        ),
                        settings_switch(
                            "gm-scope-read",
                            routing.delegate_read,
                            crate::i18n::tr(lang, "Read & analysis", "Lectura y análisis"),
                            is_dark,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.game_mode_routing.delegate_read = !this.game_mode_routing.delegate_read;
                            let _ = orchestrator_runtime::offload::save_game_mode_routing(
                                &this.game_mode_routing,
                            );
                            cx.notify();
                        }))
                        .into_any_element(),
                        fg,
                        muted,
                    ))
                    .child(
                        div()
                            .w_full()
                            .border_t_1()
                            .border_color(pal.hairline)
                            .child(settings_row(
                                crate::i18n::tr(lang, "Code editing", "Edición de código"),
                                Some(
                                    crate::i18n::tr(
                                        lang,
                                        "File patches, refactors, and multi-file edits.",
                                        "Parches de archivos, refactors y edición multi-archivo.",
                                    )
                                    .into(),
                                ),
                                settings_switch(
                                    "gm-scope-edit",
                                    routing.delegate_edit,
                                    crate::i18n::tr(lang, "Code editing", "Edición de código"),
                                    is_dark,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.game_mode_routing.delegate_edit =
                                        !this.game_mode_routing.delegate_edit;
                                    let _ = orchestrator_runtime::offload::save_game_mode_routing(
                                        &this.game_mode_routing,
                                    );
                                    cx.notify();
                                }))
                                .into_any_element(),
                                fg,
                                muted,
                            )),
                    )
                    .child(
                        div()
                            .w_full()
                            .border_t_1()
                            .border_color(pal.hairline)
                            .child(settings_row(
                                crate::i18n::tr(lang, "Execution & builds", "Ejecución y compilación"),
                                Some(
                                    crate::i18n::tr(
                                        lang,
                                        "Terminal commands, tests, and heavy builds.",
                                        "Comandos de terminal, tests y compilaciones pesadas.",
                                    )
                                    .into(),
                                ),
                                settings_switch(
                                    "gm-scope-exec",
                                    routing.delegate_execute,
                                    crate::i18n::tr(lang, "Execution & builds", "Ejecución y compilación"),
                                    is_dark,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.game_mode_routing.delegate_execute =
                                        !this.game_mode_routing.delegate_execute;
                                    let _ = orchestrator_runtime::offload::save_game_mode_routing(
                                        &this.game_mode_routing,
                                    );
                                    cx.notify();
                                }))
                                .into_any_element(),
                                fg,
                                muted,
                            )),
                    ),
            )
            // 3. Target machine
            .child(
                v_flex()
                    .w_full()
                    .p_3()
                    .gap_2()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|g| settings_section(g, tile_bg, pal.hairline))
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(modal_section_label(
                                crate::i18n::tr(lang, "TARGET MACHINE", "MÁQUINA DESTINO"),
                                muted,
                            ))
                            .child(
                                settings_soft_button(
                                    "gm-open-devices",
                                    crate::i18n::tr(lang, "Manage devices", "Gestionar equipos"),
                                    is_dark,
                                    fg,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.open_equipos(remote_view::EquiposTab::Local, cx);
                                })),
                            ),
                    )
                    .when(!has_peers, |sec| {
                        sec.child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .whitespace_normal()
                                .child(crate::i18n::tr(
                                    lang,
                                    "No paired devices yet. Pair another PC in Devices & QR to send remote AI tasks.",
                                    "Aún no hay equipos emparejados. Empareja otra PC en Equipos y QR para enviar tareas.",
                                )),
                        )
                    })
                    .when(has_peers, |sec| {
                        let selected_peer = routing.target_peer_id.clone();
                        sec.child(
                            h_flex()
                                .w_full()
                                .flex_wrap()
                                .gap_1p5()
                                .child({
                                    let is_auto = selected_peer.is_none();
                                    settings_select_card("gm-peer-auto", is_auto, is_dark)
                                        .px_3()
                                        .py_1p5()
                                        .cursor_pointer()
                                        .child(
                                            div()
                                                .text_size(ui_px(12.))
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(fg)
                                                .child(crate::i18n::tr(
                                                    lang,
                                                    "Auto (best peer)",
                                                    "Automático (mejor equipo)",
                                                )),
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.game_mode_routing.target_peer_id = None;
                                            let _ = orchestrator_runtime::offload::save_game_mode_routing(
                                                &this.game_mode_routing,
                                            );
                                            cx.notify();
                                        }))
                                })
                                .children(peers.into_iter().enumerate().map(|(ix, peer)| {
                                    let pid = peer.id.clone();
                                    let is_sel = selected_peer.as_deref() == Some(pid.as_str());
                                    let online = self
                                        .peers
                                        .live
                                        .get(&peer.id)
                                        .is_some_and(|l| l.state.is_some());
                                    settings_select_card(("gm-peer", ix), is_sel, is_dark)
                                        .px_3()
                                        .py_1p5()
                                        .cursor_pointer()
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .gap_1p5()
                                                .child(status_dot(if online {
                                                    theme_pal.ok
                                                } else {
                                                    rgba(0x94a3b8aa)
                                                }))
                                                .child(
                                                    div()
                                                        .text_size(ui_px(12.))
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(fg)
                                                        .child(peer.label),
                                                ),
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.game_mode_routing.target_peer_id = Some(pid.clone());
                                            let _ = orchestrator_runtime::offload::save_game_mode_routing(
                                                &this.game_mode_routing,
                                            );
                                            cx.notify();
                                        }))
                                })),
                        )
                    }),
            )
            // 4. Preferred remote model
            .child(
                v_flex()
                    .w_full()
                    .p_3()
                    .gap_2()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|g| settings_section(g, tile_bg, pal.hairline))
                    .child(modal_section_label(
                        crate::i18n::tr(lang, "TARGET MODEL", "MODELO DESTINO"),
                        muted,
                    ))
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(crate::i18n::tr(
                                lang,
                                "Choose which model the remote machine should prefer for delegated tasks.",
                                "Elige qué modelo debe usar la máquina remota para las tareas delegadas.",
                            )),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .flex_wrap()
                            .gap_1p5()
                            .child({
                                let is_auto = selected_model.is_none();
                                settings_select_card("gm-model-auto", is_auto, is_dark)
                                    .px_2p5()
                                    .py_1p5()
                                    .cursor_pointer()
                                    .child(
                                        div()
                                            .text_size(ui_px(11.5))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(fg)
                                            .child(crate::i18n::tr(lang, "Auto (current)", "Automático (actual)")),
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.game_mode_routing.target_model = None;
                                        let _ = orchestrator_runtime::offload::save_game_mode_routing(
                                            &this.game_mode_routing,
                                        );
                                        cx.notify();
                                    }))
                            })
                            .children(models.into_iter().take(12).enumerate().map(|(ix, m)| {
                                let mid = m.id.clone();
                                let is_sel = selected_model.as_deref() == Some(mid.as_str());
                                let lbl = format!("{} · {}", kind_short(m.kind), m.label);
                                settings_select_card(("gm-model", ix), is_sel, is_dark)
                                    .px_2p5()
                                    .py_1p5()
                                    .cursor_pointer()
                                    .child(
                                        div()
                                            .text_size(ui_px(11.5))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(fg)
                                            .child(lbl),
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.game_mode_routing.target_model = Some(mid.clone());
                                        let _ = orchestrator_runtime::offload::save_game_mode_routing(
                                            &this.game_mode_routing,
                                        );
                                        cx.notify();
                                    }))
                            })),
                    ),
            )
    }
}
