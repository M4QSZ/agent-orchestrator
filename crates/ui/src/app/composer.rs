//! Tarjeta flotante del compositor con entrada de texto, adjuntos y barra inferior.
// cockpit-size: Composer card layout coordinates textarea, ghost overlay, popovers and action bars in one render tree.

use crate::readability::ui_px;
use super::*;

/// Keep the accessible name in sync with the current action, without reading
/// the hover instructions. Disabled actions have no keyboard focus or listener.
fn composer_action(id: &'static str, tip: &str, disabled: bool) -> gpui::Stateful<gpui::Div> {
    let name = tip.lines().next().unwrap_or(tip).to_owned();
    let button = div().id(id);
    if disabled {
        button.role(gpui::Role::Button).aria_label(name).aria_disabled(true)
    } else {
        cockpit_button::keyboard_button(button, name)
    }
}

#[cfg(test)]
#[test]
fn composer_actions_announce_their_current_name_and_availability() {
    use gpui::{Element, accesskit::{Action, Node}};

    for name in ["Enviar por chat", "Send to chat", "Encolar mensaje", "Queue message"] {
        for disabled in [false, true] {
            let button = composer_action("comp-action-send", &format!("{name}\nDetails"), disabled)
                .when(!disabled, |b| b.on_click(|_, _, _| {}));
            let mut node = Node::new(button.a11y_role().unwrap());
            button.write_a11y_info(&mut node);
            assert_eq!(node.role(), gpui::Role::Button);
            assert_eq!(node.label(), Some(name));
            assert_eq!(node.is_disabled(), disabled);
            assert_eq!(node.supports_action(Action::Focus), !disabled);
            assert_eq!(node.supports_action(Action::Click), !disabled);
        }
    }
}

impl AgentCockpitApp {
    pub(in crate::app) fn render_composer_card(
        &self,
        has_content_behind: bool,
        chat_area_w: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let compact = chat_area_w < 560.0;
        let tight = chat_area_w < 520.0;
        let model = self.current_model();
        let dot = kind_accent(model.kind, is_dark);
        let active_th = self.active_thread_ref();
        let is_running = active_th.is_some_and(|t| t.is_running());
        let interrupting = active_th.is_some_and(|t| t.interrupting);
        let preparing_attachments = self.pending_attachments != 0;
        let should_enqueue = active_th.is_some_and(ChatThread::should_enqueue_message);
        let active_queue: Vec<QueuedPrompt> = active_th
            .map(|t| t.queued_prompts.clone())
            .unwrap_or_default();
        let queue_tid = active_th.map(|t| t.id);
        let active_auto_resume = active_th.and_then(|t| t.auto_resume_at.map(|ts| (t.id, ts)));
        let recording = self.voice_recorder.is_some();

        let pal = floating_palette(is_dark);
        let active_palette = crate::theme::current_palette();
        let muted = cx.theme().muted_foreground;
        let hairline = pal.hairline;
        let card_bg_normal = active_palette.glass_composer_bg();
        let card_bg_scrolled = active_palette.glass_composer_scrolled_bg();
        let scroll_backdrop_target = if has_content_behind { 1.0_f32 } else { 0.0_f32 };
        let card_border: gpui::Hsla = if recording {
            cx.theme().danger
        } else {
            gpui::rgb_to_hsla(active_palette.glass_composer_border())
        };

        v_flex()
            .id("composer-drop-zone")
            .child(crate::pet_surfaces::edge("composer-drop-zone"))
            .relative()
            .occlude()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .px(ui_px(if compact { 12. } else { 18. }))
            .pt(ui_px(if compact { 9. } else { 12. }))
            .pb(ui_px(if compact { 8. } else { 10. }))
            .gap(ui_px(if compact { 7. } else { 10. }))
            .rounded(crate::theme::radius::panel())
            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .border_1()
            .border_color(card_border)
            .drag_over::<ExternalPaths>(|style, _, _, cx| style.border_color(cx.theme().primary))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.drop_external_paths(paths, cx);
            }))
            .on_drag_over::<roblox_explorer_view::DraggedRobloxNode>(|style, _, _, cx| {
                style.border_color(cx.theme().primary)
            })
            .on_drop(cx.listener(|this, dragged: &roblox_explorer_view::DraggedRobloxNode, window, cx| {
                this.insert_roblox_ref_into_composer(&dragged.composer_ref, window, cx);
            }))
            .when(self.active_preset_id.as_deref() == Some("canva-studio"), |col| {
                let pill_bg = pal.pill_bg;
                let pill_hover = pal.row_hover;
                let fg = cx.theme().foreground;
                let canva_connected = self
                    .bridge_state
                    .get("canva")
                    .is_some_and(|s| s.enabled);
                col.child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .pb_1p5()
                        .child(
                            h_flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1()
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_1()
                                        .px_2()
                                        .py_0p5()
                                        .rounded_full()
                                        .bg(pill_bg)
                                        .text_size(ui_px(10.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(fg)
                                        .child(Icon::new(LucideIconName::Image).size(ui_px(11.)).text_color(fg))
                                        .child(if canva_connected { "Canva Studio · ✓" } else { "Canva Studio" }),
                                )
                                .child(
                                    Button::new("canva-bar-new").rounded_full().tab_stop(true)
                                        .xsmall()
                                        .ghost()
                                        .label(crate::i18n::t("Create pack", "Crear pack"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.quick_send(
                                                crate::i18n::tr(
                                                    this.ui_language,
                                                    "I want to create a new pack of editable Canva templates. Ask me in 1 line the topic, format, how many templates, and whether it's for personal use or to sell.",
                                                    "Quiero crear un pack nuevo de plantillas editables para Canva. Pregúntame en 1 línea el tema, formato, cuántas plantillas y si es para usar o vender.",
                                                ),
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("canva-bar-improve").rounded_full().tab_stop(true)
                                        .xsmall()
                                        .ghost()
                                        .label(crate::i18n::t("Improve design", "Mejorar diseño"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.attach_notice = Some(
                                                crate::i18n::t(
                                                    "Upload your Canva `.pptx` or screenshot (or type your Canva design name/link) and tell me what to improve.",
                                                    "Sube tu `.pptx` de Canva o captura (o escribe el nombre/link de tu diseño en Canva) y dime qué quieres mejorar.",
                                                )
                                                .into(),
                                            );
                                            this.attach_files_dialog(cx);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("canva-bar-clone").rounded_full().tab_stop(true)
                                        .xsmall()
                                        .ghost()
                                        .label(crate::i18n::t("Clone style", "Clonar estilo"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.attach_notice = Some(
                                                crate::i18n::t(
                                                    "Pick 1–3 inspiration images and describe which brand the pack is for.",
                                                    "Elige 1–3 imágenes de inspiración y escribe para qué marca quieres el pack.",
                                                )
                                                .into(),
                                            );
                                            this.attach_files_dialog(cx);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("canva-bar-fx").rounded_full().tab_stop(true)
                                        .xsmall()
                                        .ghost()
                                        .label(crate::i18n::t("Cutout / SVG", "Recortar / SVG"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.attach_notice = Some(
                                                crate::i18n::t(
                                                    "Pick a photo or logo and say whether to remove the background (transparent PNG) or convert to recolorable SVG for Canva.",
                                                    "Elige una foto o logo y dime si quieres quitar el fondo (PNG transparente) o convertirlo en vector SVG recoloreable para Canva.",
                                                )
                                                .into(),
                                            );
                                            this.attach_files_dialog(cx);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("canva-bar-resize").rounded_full().tab_stop(true)
                                        .xsmall()
                                        .ghost()
                                        .label(crate::i18n::t("Size / Brand", "Tamaño / Marca"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.quick_send(
                                                crate::i18n::tr(
                                                    this.ui_language,
                                                    "I want to resize (free Magic Resize) or change the brand/colors of my latest Canva pack. Ask me which format or new brand to apply.",
                                                    "Quiero cambiar el tamaño (Magic Resize gratis) o los colores/marca de mi último pack de Canva. Pregúntame qué formato o nueva marca quiero aplicar.",
                                                ),
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("canva-bar-open").rounded_full().tab_stop(true)
                                        .xsmall()
                                        .ghost()
                                        .label(crate::i18n::t("Open in Canva", "Abrir en Canva"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.quick_send(
                                                crate::i18n::tr(
                                                    this.ui_language,
                                                    "Bring my latest `.pptx` pack into Canva using Canva MCP with an ephemeral link if available, or run `open_for_drag` to open Canva and the selected file.",
                                                    "Lleva mi último pack `.pptx` a Canva usando Canva MCP con enlace efímero si está disponible, o ejecuta `open_for_drag` para abrir Canva y el archivo seleccionado.",
                                                ),
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .when(!canva_connected, |row| {
                                    row.child(
                                        Button::new("canva-bar-connect").rounded_full().tab_stop(true)
                                            .xsmall()
                                            .ghost()
                                            .label(crate::i18n::t("Connect Canva", "Conectar Canva"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                if let Some(b) = bridges::CATALOG.iter().find(|b| b.id == "canva") {
                                                    this.toggle_bridge(b, window, cx);
                                                    this.attach_notice = Some(
                                                        crate::i18n::t(
                                                            "Canva (Official) connected. You can now edit your designs live from your account.",
                                                            "Canva (Oficial) conectado. Ya puedes pedir editar tus diseños en vivo desde tu cuenta.",
                                                        )
                                                        .into(),
                                                    );
                                                    cx.notify();
                                                }
                                            })),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .id("canva-bar-exit")
                                .role(gpui::Role::Button)
                                .aria_label(crate::i18n::t("Exit Canva Studio mode", "Salir del modo Canva Studio"))
                                .focusable().tab_stop(true)
                                .px_1p5()
                                .py_0p5()
                                .rounded_full()
                                .cursor_pointer()
                                .text_size(ui_px(10.5))
                                .text_color(muted)
                                .hover(move |s| s.bg(pill_hover))
                                .tooltip(|w, cx| {
                                    make_wrapped_tooltip(
                                        crate::i18n::t(
                                            "Exit Canva Studio mode",
                                            "Salir del modo Canva Studio",
                                        )
                                        .into(),
                                        w,
                                        cx,
                                    )
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.active_preset_id = None;
                                    this.active_preset_instructions = None;
                                    cx.notify();
                                }))
                                .child("×"),
                        ),
                )
            })
            .when(self.active_preset_id.as_deref() == Some("whatsapp-studio"), |col| {
                let pill_bg = pal.pill_bg;
                let pill_hover = pal.row_hover;
                let fg = cx.theme().foreground;
                let wa_meta_connected = self
                    .bridge_state
                    .get("whatsapp-business")
                    .is_some_and(|s| s.enabled);
                col.child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .pb_1p5()
                        .child(
                            h_flex()
                                .flex_wrap()
                                .items_center()
                                .gap_1()
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_1()
                                        .px_2()
                                        .py_0p5()
                                        .rounded_full()
                                        .bg(pill_bg)
                                        .text_size(ui_px(10.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(fg)
                                        .child(Icon::new(LucideIconName::MessageSquare).size(ui_px(11.)).text_color(fg))
                                        .child(if wa_meta_connected { "WhatsApp · ✓" } else { "WhatsApp Studio" }),
                                )
                                .child(
                                    Button::new("wa-bar-sync").rounded_full().tab_stop(true)
                                        .xsmall()
                                        .ghost()
                                        .label(crate::i18n::t("Sync inbox", "Sincronizar bandeja"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.quick_send(
                                                crate::i18n::tr(
                                                    this.ui_language,
                                                    "Sync my WhatsApp webhook (`cockpit_whatsapp(action:'sync_webhook')`), transcribe pending voice notes, and show me the summarized inbox (`inbox`).",
                                                    "Sincroniza mi webhook de WhatsApp (`cockpit_whatsapp(action:'sync_webhook')`), transcribe notas de voz pendientes y muéstrame la bandeja resumida (`inbox`).",
                                                ),
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("wa-bar-search").rounded_full().tab_stop(true)
                                        .xsmall()
                                        .ghost()
                                        .label(crate::i18n::t("Search chats", "Buscar chats"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.quick_send(
                                                crate::i18n::tr(
                                                    this.ui_language,
                                                    "I want to search my local WhatsApp history. Ask me which keyword, client, or order I'm looking for.",
                                                    "Quiero buscar algo en mi historial local de WhatsApp. Pregúntame qué palabra, cliente o pedido busco.",
                                                ),
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("wa-bar-drafts").rounded_full().tab_stop(true)
                                        .xsmall()
                                        .ghost()
                                        .label(crate::i18n::t("Drafts", "Borradores"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.quick_send(
                                                crate::i18n::tr(
                                                    this.ui_language,
                                                    "Show me the WhatsApp drafts pending confirmation (`cockpit_whatsapp(action:'list_drafts')`) so I can approve or cancel them.",
                                                    "Muéstrame los borradores de WhatsApp pendientes de confirmación (`cockpit_whatsapp(action:'list_drafts')`) para aprobar o cancelar.",
                                                ),
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("wa-bar-setup").rounded_full().tab_stop(true)
                                        .xsmall()
                                        .ghost()
                                        .label(crate::i18n::t("Setup", "Configurar"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.quick_send(
                                                crate::i18n::tr(
                                                    this.ui_language,
                                                    "Check `cockpit_whatsapp(action:'status')` and guide me step by step to connect WhatsApp Business (Cloud API + 24/7 Relay) or Personal WhatsApp (Work Chrome).",
                                                    "Revisa `cockpit_whatsapp(action:'status')` y guíame paso a paso para conectar WhatsApp Business (Cloud API + Relay 24/7) o WhatsApp Personal (Chrome Trabajo).",
                                                ),
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .when(!wa_meta_connected, |row| {
                                    row.child(
                                        Button::new("wa-bar-connect").rounded_full().tab_stop(true)
                                            .xsmall()
                                            .ghost()
                                            .label(crate::i18n::t("Connect Meta MCP", "Conectar Meta MCP"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                if let Some(b) = bridges::CATALOG.iter().find(|b| b.id == "whatsapp-business") {
                                                    this.toggle_bridge(b, window, cx);
                                                    this.attach_notice = Some(
                                                        crate::i18n::t(
                                                            "WhatsApp Business (Official Meta MCP) enabled to configure numbers, templates, and webhooks.",
                                                            "WhatsApp Business (Oficial Meta MCP) activado para configurar números, templates y webhooks.",
                                                        )
                                                        .into(),
                                                    );
                                                    cx.notify();
                                                }
                                            })),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .id("wa-bar-exit")
                                .role(gpui::Role::Button)
                                .aria_label(crate::i18n::t("Exit WhatsApp Studio mode", "Salir del modo WhatsApp Studio"))
                                .focusable().tab_stop(true)
                                .px_1p5()
                                .py_0p5()
                                .rounded_full()
                                .cursor_pointer()
                                .text_size(ui_px(10.5))
                                .text_color(muted)
                                .hover(move |s| s.bg(pill_hover))
                                .tooltip(|w, cx| {
                                    make_wrapped_tooltip(
                                        crate::i18n::t(
                                            "Exit WhatsApp Studio mode",
                                            "Salir del modo WhatsApp Studio",
                                        )
                                        .into(),
                                        w,
                                        cx,
                                    )
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.active_preset_id = None;
                                    this.active_preset_instructions = None;
                                    cx.notify();
                                }))
                                .child("×"),
                        ),
                )
            })
            .when_some(
                self.active_thread_ref().and_then(|th| {
                    if th.pinned_skills.is_empty() && th.last_active_skills.is_empty() {
                        None
                    } else {
                        Some((th.pinned_skills.clone(), th.last_active_skills.clone()))
                    }
                }),
                |col, (pinned_sk, auto_sk)| {
                    let extra_auto: Vec<String> = auto_sk
                        .into_iter()
                        .filter(|s| !pinned_sk.iter().any(|p| p.eq_ignore_ascii_case(s)))
                        .collect();
                    let pill_bg = active_palette.pill_bg;
                    let pin_bg = active_palette.accent_tint;
                    col.child(
                        h_flex()
                            .w_full()
                            .px_1()
                            .pb_0p5()
                            .gap_1()
                            .flex_wrap()
                            .items_center()
                            .children(pinned_sk.into_iter().enumerate().map(|(ix, name)| {
                                let name_unpin = name.clone();
                                h_flex()
                                    .id(("chip-pin-skill", ix))
                                    .px_2()
                                    .py(ui_px(2.))
                                    .gap_1()
                                    .rounded_full()
                                    .bg(pin_bg)
                                    .border_1()
                                    .border_color(hairline)
                                    .items_center()
                                    .child(
                                        Icon::new(LucideIconName::Sparkles)
                                            .size(ui_px(10.5))
                                            .text_color(cx.theme().primary),
                                    )
                                    .child(
                                        div()
                                            .text_size(ui_px(10.5))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(cx.theme().foreground)
                                            .child(format!("/{name}")),
                                    )
                                    .child(
                                        div()
                                            .id(("chip-unpin-x", ix))
                                            .cursor_pointer()
                                            .text_size(ui_px(11.))
                                            .text_color(muted)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.toggle_pin_skill_in_active_thread(
                                                    &name_unpin, false, cx,
                                                );
                                            }))
                                            .child("×"),
                                    )
                            }))
                            .children(extra_auto.into_iter().enumerate().map(|(ix, name)| {
                                let name_pin = name.clone();
                                let name_mute = name.clone();
                                h_flex()
                                    .id(("chip-auto-skill", ix))
                                    .px_2()
                                    .py(ui_px(2.))
                                    .gap_1()
                                    .rounded_full()
                                    .bg(pill_bg)
                                    .border_1()
                                    .border_color(hairline)
                                    .items_center()
                                    .child(
                                        div()
                                            .id(("chip-auto-pin", ix))
                                            .cursor_pointer()
                                            .text_size(ui_px(10.5))
                                            .text_color(muted)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.toggle_pin_skill_in_active_thread(
                                                    &name_pin, true, cx,
                                                );
                                            }))
                                            .child(format!("auto: /{name}")),
                                    )
                                    .child(
                                        div()
                                            .id(("chip-auto-mute", ix))
                                            .cursor_pointer()
                                            .text_size(ui_px(11.))
                                            .text_color(muted)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.set_skill_muted_in_active_thread(
                                                    &name_mute, true, cx,
                                                );
                                            }))
                                            .child("×"),
                                    )
                            })),
                    )
                },
            )
            .when(
                preparing_attachments
                    || self.voice_error.is_some()
                    || self.attach_notice.is_some()
                    || !self.attachments.is_empty()
                    || !self.code_quotes.is_empty()
                    || active_auto_resume.is_some()
                    || self.prompt_opt_notice.is_some()
                    || self.active_thread_ref().is_some_and(|th| {
                        th.turns.iter().any(turn_steer_fork::pending_steer)
                    })
                    || orchestrator_runtime::hooks::check_workspace_trust_cached(
                        self.active_thread_ref()
                            .map(|t| t.working_dir.as_path())
                            .unwrap_or(self.working_dir.as_path()),
                    )
                    .needs_user_approval(),
                |col| {
                    col.child(self.render_composer_banners(
                        preparing_attachments,
                        active_auto_resume,
                        is_dark,
                        hairline,
                        muted,
                        cx,
                    ))
                },
            )
            .when(
                self.autocomplete.is_none() && self.last_autocorrect.is_some(),
                |col| col.child(self.render_gboard_strip(is_dark, hairline, muted, cx)),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .min_w_0()
                    .px_0p5()
                    .pb_0p5()
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                        if this.native_browser.has_visible_tab() {
                            this.native_browser.focus_parent();
                        }
                        if !this.prompt_input.read(cx).focus_handle(cx).is_focused(window) {
                            this.prompt_input.update(cx, |inp, cx| inp.focus(window, cx));
                        }
                    }))
                    .child(
                        Textarea::new(&self.prompt_input).appearance(false).on_paste({
                            let view = cx.weak_entity();
                            move |item, _, cx| {
                                // Inspect clipboard without mutating GPUI entities synchronously inside `on_paste`
                                // (re-entrant `update` + `notify` during InputState::paste can panic and close the app).
                                const LONG_PASTE_BYTES: usize = 4_000;
                                const LONG_PASTE_LINES: usize = 80;
                                let mut should_intercept = false;
                                for entry in item.entries() {
                                    match entry {
                                        ClipboardEntry::Image(_) | ClipboardEntry::ExternalPaths(_) => {
                                            should_intercept = true;
                                            break;
                                        }
                                        ClipboardEntry::String(s) => {
                                            let txt = s.text();
                                            if txt.len() >= LONG_PASTE_BYTES
                                                || txt.as_bytes().iter().filter(|&&b| b == b'\n').count()
                                                    >= LONG_PASTE_LINES
                                            {
                                                should_intercept = true;
                                                break;
                                            }
                                        }
                                    }
                                }
                                if !should_intercept {
                                    return false;
                                }
                                let item_clone = item.clone();
                                let view_clone = view.clone();
                                cx.defer(move |cx| {
                                    let _ = view_clone.update(cx, |this, cx| {
                                        this.stage_clipboard_attachments(&item_clone, cx);
                                    });
                                });
                                true
                            }
                        }),
                    )
                    .when_some(
                        (!self.draft_was_empty && self.autocomplete.is_none())
                            .then(|| self.inline_ghost_suggestion.clone())
                            .flatten(),
                        |box_div, ghost| {
                            let input_entity = self.prompt_input.clone();
                            let ghost_color: gpui::Hsla = if is_dark {
                                gpui::Hsla { alpha: 0.56, ..muted }
                            } else {
                                gpui::Hsla { alpha: 0.60, ..muted }
                            };
                            let tab_bg: gpui::Hsla = if is_dark {
                                gpui::Hsla { alpha: 0.14, ..muted }
                            } else {
                                gpui::Hsla { alpha: 0.12, ..muted }
                            };
                            let tab_fg: gpui::Hsla = if is_dark {
                                gpui::Hsla { alpha: 0.72, ..muted }
                            } else {
                                gpui::Hsla { alpha: 0.76, ..muted }
                            };
                            box_div.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .text_sm()
                                    .line_height(gpui::rems(1.25))
                                    .child(
                                        gpui::canvas(
                                            |_, _, _| (),
                                            move |canvas_bounds, _, window, cx| {
                                                let first_line = ghost.lines().next().unwrap_or("");
                                                if first_line.is_empty() {
                                                    return;
                                                }
                                                let (
                                                    focused,
                                                    sel_empty,
                                                    at_eof,
                                                    at_line_end,
                                                    cursor_layout,
                                                    input_bounds,
                                                    text_bounds,
                                                    scroll_offset,
                                                ) = {
                                                    let st = input_entity.read(cx);
                                                    let val = st.value();
                                                    let mut cur = st.cursor().min(val.len());
                                                    while cur > 0 && !val.is_char_boundary(cur) {
                                                        cur -= 1;
                                                    }
                                                    let tail = &val[cur..];
                                                    let eof = tail.is_empty();
                                                    let line_end = eof || tail.starts_with('\n');
                                                    (
                                                        st.presentation().focus_handle().is_focused(window),
                                                        st.selected_range().is_empty(),
                                                        eof,
                                                        line_end,
                                                        st.cursor_layout(),
                                                        st.input_bounds(),
                                                        st.text_bounds(),
                                                        st.scroll_offset(),
                                                    )
                                                };
                                                if !focused || !sel_empty || !at_line_end {
                                                    return;
                                                }
                                                let Some((cursor_bounds, line_height)) = cursor_layout else {
                                                    return;
                                                };
                                                let viewport = if input_bounds.size.width > px(0.)
                                                    && input_bounds.size.height > px(0.)
                                                {
                                                    input_bounds
                                                } else if let Some(tb) = text_bounds
                                                    && tb.size.width > px(0.)
                                                    && tb.size.height > px(0.)
                                                {
                                                    gpui::Bounds::new(canvas_bounds.origin, tb.size)
                                                } else {
                                                    canvas_bounds
                                                };
                                                let inner_left = viewport.left().max(canvas_bounds.left());
                                                let inner_right =
                                                    viewport.right().min(canvas_bounds.right()) - ui_px(4.);
                                                let inner_top = viewport.top().max(canvas_bounds.top());
                                                let inner_bottom =
                                                    viewport.bottom().min(canvas_bounds.bottom());
                                                if inner_right <= inner_left || inner_bottom <= inner_top {
                                                    return;
                                                }
                                                let cursor_height = if cursor_bounds.size.height > px(0.) {
                                                    cursor_bounds.size.height
                                                } else {
                                                    line_height * 0.85
                                                };
                                                // `cursor_bounds.origin.x` already includes horizontal scroll;
                                                // `cursor_bounds.origin.y` is in content coordinates and needs `scroll_offset.y`.
                                                let line_y = cursor_bounds.origin.y + scroll_offset.y
                                                    - (line_height - cursor_height) * 0.5;
                                                let ghost_x = cursor_bounds.origin.x + cursor_bounds.size.width;
                                                if line_y + line_height <= inner_top
                                                    || line_y >= inner_bottom
                                                    || ghost_x < inner_left - ui_px(2.)
                                                {
                                                    return;
                                                }
                                                let mut paint_x = ghost_x.max(inner_left);
                                                let mut paint_y = line_y;
                                                let mut available_w = (inner_right - paint_x).max(px(0.));
                                                let mut display_text = first_line;
                                                // On long wrapped lines near the right inner edge, drop to the
                                                // next visual line when at EOF and vertical space allows so the
                                                // ghost suggestion stays readable instead of clipping or vanishing.
                                                if available_w < ui_px(24.)
                                                    && at_eof
                                                    && line_y + line_height * 1.85 <= inner_bottom
                                                {
                                                    paint_x = inner_left;
                                                    paint_y = line_y + line_height;
                                                    available_w = (inner_right - inner_left).max(px(0.));
                                                    display_text = first_line.trim_start_matches([' ', '\t']);
                                                    if display_text.is_empty() {
                                                        return;
                                                    }
                                                }
                                                if available_w <= ui_px(10.) {
                                                    return;
                                                }
                                                let text_style = window.text_style();
                                                let font = text_style.font();
                                                let font_size =
                                                    text_style.font_size.to_pixels(window.rem_size());
                                                let shape_ghost = |s: &str, window: &mut gpui::Window| {
                                                    let run = gpui::TextRun {
                                                        len: s.len(),
                                                        font: font.clone(),
                                                        color: ghost_color,
                                                        background_color: None,
                                                        underline: None,
                                                        strikethrough: None,
                                                        letter_spacing: None,
                                                    };
                                                    window.text_system().shape_line(
                                                        gpui::SharedString::from(s.to_string()),
                                                        font_size,
                                                        &[run],
                                                    )
                                                };
                                                let mut shaped = shape_ghost(display_text, window);
                                                let tab_reserve = if display_text.chars().count() >= 2
                                                    && available_w > ui_px(96.)
                                                {
                                                    ui_px(36.)
                                                } else {
                                                    px(0.)
                                                };
                                                let max_text_w = (available_w - tab_reserve).max(ui_px(10.));
                                                if shaped.width > max_text_w {
                                                    let char_ends: Vec<usize> = display_text
                                                        .char_indices()
                                                        .map(|(i, c)| i + c.len_utf8())
                                                        .collect();
                                                    let mut lo = 0usize;
                                                    let mut hi = char_ends.len();
                                                    let mut best: Option<gpui::ShapedLine> = None;
                                                    while lo < hi {
                                                        let mid = (lo + hi + 1) / 2;
                                                        let cand = format!(
                                                            "{}…",
                                                            &display_text[..char_ends[mid - 1]]
                                                        );
                                                        let line = shape_ghost(&cand, window);
                                                        if line.width <= max_text_w {
                                                            best = Some(line);
                                                            lo = mid;
                                                        } else {
                                                            hi = mid - 1;
                                                        }
                                                    }
                                                    if let Some(fit) = best {
                                                        shaped = fit;
                                                    } else if let Some(&first_end) = char_ends.first() {
                                                        let single =
                                                            shape_ghost(&display_text[..first_end], window);
                                                        if single.width <= available_w {
                                                            shaped = single;
                                                        } else {
                                                            return;
                                                        }
                                                    } else {
                                                        return;
                                                    }
                                                }
                                                let clip = gpui::Bounds::new(
                                                    gpui::point(paint_x, inner_top),
                                                    gpui::size(
                                                        available_w.max(px(0.)),
                                                        (inner_bottom - inner_top).max(px(0.)),
                                                    ),
                                                );
                                                window.with_content_mask(
                                                    Some(gpui::ContentMask {
                                                        bounds: clip,
                                                        fade_out: gpui::Edges::default(),
                                                    }),
                                                    |window| {
                                                        let _ = shaped.paint(
                                                            gpui::point(paint_x, paint_y),
                                                            line_height,
                                                            gpui::TextAlign::Left,
                                                            None,
                                                            window,
                                                            cx,
                                                        );
                                                        // Subtle inline `Tab` badge when horizontal space allows.
                                                        let badge_x = paint_x + shaped.width + ui_px(7.);
                                                        let badge_w = ui_px(28.);
                                                        if display_text.chars().count() >= 2
                                                            && badge_x + badge_w <= inner_right
                                                        {
                                                            let badge_h = (line_height * 0.76).max(ui_px(14.));
                                                            let badge_y = paint_y + (line_height - badge_h) * 0.5;
                                                            let badge_rect = gpui::Bounds::new(
                                                                gpui::point(badge_x, badge_y),
                                                                gpui::size(badge_w, badge_h),
                                                            );
                                                            window.paint_quad(
                                                                gpui::PaintQuad::new(badge_rect)
                                                                    .background(tab_bg)
                                                                    .corner_radii(ui_px(4.)),
                                                            );
                                                            let tab_font_size = font_size * 0.76;
                                                            let tab_run = gpui::TextRun {
                                                                len: 3,
                                                                font: font.clone(),
                                                                color: tab_fg,
                                                                background_color: None,
                                                                underline: None,
                                                                strikethrough: None,
                                                                letter_spacing: None,
                                                            };
                                                            let tab_line = window.text_system().shape_line(
                                                                gpui::SharedString::from("Tab"),
                                                                tab_font_size,
                                                                &[tab_run],
                                                            );
                                                            let tab_tx = badge_x
                                                                + ((badge_w - tab_line.width).max(px(0.)) * 0.5);
                                                            let _ = tab_line.paint(
                                                                gpui::point(tab_tx, badge_y),
                                                                badge_h,
                                                                gpui::TextAlign::Left,
                                                                None,
                                                                window,
                                                                cx,
                                                            );
                                                        }
                                                    },
                                                );
                                            },
                                        )
                                        .size_full(),
                                    ),
                            )
                        },
                    ),
            )
            // #4: Pinned AIs now live exclusively inside the Model Picker below CURRENT (not cluttering the composer bar).
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .when(!compact, |r| r.flex_wrap())
                    .pt_1()
                    .items_center()
                    .justify_between()
                    .gap_x(if compact { ui_px(4.) } else { ui_px(8.) })
                    .gap_y_1p5()
                    .child({
                        let disp = self.space_display();
                        // Keep the actions menu first in both model picker modes.
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .flex_wrap()
                            .items_center()
                            .gap(if compact { ui_px(2.) } else { ui_px(6.) })
                            .child(
                                h_flex()
                                    .min_w_0()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(ui_px(2.))
                                    .child(self.render_chat_actions(cx))
                                    .child(if disp.advanced_model_picker {
                                        self.render_model_popover(&model, dot, compact, tight, cx)
                                    } else {
                                        self.render_simple_model_popover(&model, dot, compact, tight, cx)
                                            .into_any_element()
                                    }),
                            )
                            .when(disp.permissions_and_skills, |row| {
                                row.child(self.render_permissions_popover(tight, cx))
                            })
                            .into_any_element()
                    })
                    .child(
                        // Right: Uniform 26x26 circular actions (Dictate · Adaptive Send/Steer/Stop/Voice)
                        h_flex()
                            .flex_shrink_0()
                            .ml_auto()
                            .items_center()
                            .gap_1p5()
                            .child({
                                let row_hover = pal.row_hover;
                                let fg = cx.theme().foreground;
                                let voice_tip: String = if self.voice_busy {
                                    crate::i18n::t("Transcribing voice note", "Transcribiendo nota de voz").into()
                                } else if recording {
                                    crate::i18n::t(
                                        "Stop dictation\nClick to transcribe your voice note with Whisper",
                                        "Detener dictado\nClic para transcribir tu nota de voz con Whisper",
                                    )
                                    .into()
                                } else {
                                    crate::i18n::t(
                                        "Dictate voice note\nClick to record and transcribe into the text box",
                                        "Dictar nota de voz\nClic para grabar y transcribir al campo de texto",
                                    )
                                    .into()
                                };
                                if recording || self.voice_busy {
                                    Button::new("comp-voice-btn").rounded_full().tab_stop(true)
                                        .xsmall()
                                        .rounded_full()
                                        .when(recording, |b| b.danger())
                                        .when(!recording, |b| b.ghost())
                                        .icon(if recording {
                                            LucideIconName::MicOff
                                        } else {
                                            LucideIconName::Mic
                                        })
                                        .label(if self.voice_busy {
                                            "…"
                                        } else {
                                            crate::i18n::t("Stop", "Parar")
                                        })
                                        .accessibility_label(voice_tip.lines().next().unwrap_or(&voice_tip).to_owned())
                                        .disabled(self.voice_busy)
                                        .tooltip(voice_tip)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.toggle_voice_recording(window, cx);
                                        }))
                                        .into_any_element()
                                } else {
                                    composer_action("comp-voice-btn", &voice_tip, false)
                                        .flex_shrink_0()
                                        .size(ui_px(26.))
                                        .rounded_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .text_color(muted)
                                        .hover(move |s| s.bg(row_hover).text_color(fg))
                                        .tooltip(move |w, cx| make_wrapped_tooltip(voice_tip.clone(), w, cx))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.toggle_voice_recording(window, cx);
                                        }))
                                        .child(Icon::new(LucideIconName::Mic).size(ui_px(14.)))
                                        .into_any_element()
                                }
                            })
                            .child({
                                let lang = self.ui_language;
                                let has_draft = !self.draft_was_empty
                                    || !self.attachments.is_empty();
                                let can_run_next_queued = !is_running
                                    && !has_draft
                                    && !active_queue.is_empty()
                                    && active_auto_resume.is_none();
                                let next_q_tid = queue_tid;
                                let primary_bg = cx.theme().button_primary;
                                let primary_hover = cx.theme().button_primary_hover;
                                let primary_fg = cx.theme().button_primary_foreground;
                                let fg = cx.theme().foreground;
                                let row_hover = pal.row_hover;
                                let steer_bg = pal.pill_bg;
                                let steer_border = pal.border;
                                let send_key_label = if self.enter_starts_new_line {
                                    if cfg!(target_os = "macos") {
                                        "⌘+Enter"
                                    } else {
                                        "Ctrl+Enter"
                                    }
                                } else {
                                    "Enter"
                                };
                                // Single adaptive action button: Save queued edit | Stop (running & empty) | Run next queued | Steer(compass) + Enqueue | Send (chat) | Live Voice (when input empty)
                                if self.editing_queue_item().is_some() {
                                    Button::new("comp-action-save-edit").rounded_full().tab_stop(true)
                                        .xsmall()
                                        .rounded_full()
                                        .primary()
                                        .icon(LucideIconName::Check)
                                        .label(crate::i18n::tr(lang, "Save", "Guardar"))
                                        .disabled(preparing_attachments)
                                        .tooltip(format!(
                                            "{} ({send_key_label})",
                                            crate::i18n::tr(
                                                lang,
                                                "Save changes to queued message",
                                                "Guardar cambios en este mensaje en fila",
                                            )
                                        ))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.submit_prompt(false, window, cx);
                                        }))
                                        .into_any_element()
                                } else if is_running && !has_draft {
                                    let stop_tip: String = crate::i18n::tr(
                                        lang,
                                        "Stop current response\nCancels the active turn cleanly",
                                        "Detener respuesta actual\nCancela el turno activo de forma segura",
                                    )
                                    .into();
                                    composer_action("comp-action-stop", &stop_tip, interrupting)
                                        .flex_shrink_0()
                                        .size(ui_px(26.))
                                        .rounded_full()
                                        .bg(primary_bg)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .when(interrupting, |d| d.opacity(0.45))
                                        .when(!interrupting, |d| {
                                            d.cursor_pointer()
                                                .hover(move |s| s.bg(primary_hover))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.stop_active_thread(cx);
                                                }))
                                        })
                                        .tooltip(move |w, cx| {
                                            make_wrapped_tooltip(stop_tip.clone(), w, cx)
                                        })
                                        .child(
                                            gpui::canvas(
                                                |_, _, _| (),
                                                move |bounds, _, window, _| {
                                                    let sq = ui_px(8.5);
                                                    let rect = gpui::Bounds::centered_at(
                                                        bounds.center(),
                                                        gpui::size(sq, sq),
                                                    );
                                                    window.paint_quad(
                                                        gpui::PaintQuad::new(rect)
                                                            .background(primary_fg)
                                                            .corner_radii(ui_px(2.)),
                                                    );
                                                },
                                            )
                                            .size_full(),
                                        )
                                        .into_any_element()
                                } else if can_run_next_queued {
                                    let run_q_tip: String = crate::i18n::tr(
                                        lang,
                                        "Run next queued message\nSends the top item from the queue now",
                                        "Ejecutar siguiente en fila\nEnvía ahora el primer mensaje pendiente",
                                    )
                                    .into();
                                    composer_action("comp-action-run-queue", &run_q_tip, interrupting)
                                        .flex_shrink_0()
                                        .size(ui_px(26.))
                                        .rounded_full()
                                        .bg(primary_bg)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .when(interrupting, |d| d.opacity(0.45))
                                        .when(!interrupting, |d| {
                                            d.cursor_pointer()
                                                .hover(move |s| s.bg(primary_hover))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if let Some(tid) = next_q_tid {
                                                        this.pop_and_run_next_queued(tid, cx);
                                                    }
                                                }))
                                        })
                                        .tooltip(move |w, cx| make_wrapped_tooltip(run_q_tip.clone(), w, cx))
                                        .child(Icon::new(LucideIconName::ArrowUp).size(ui_px(14.)).text_color(primary_fg))
                                        .into_any_element()
                                } else if is_running && has_draft {
                                    let steer_tip: String = crate::i18n::tr(
                                        lang,
                                        "Steer active run\nInjects your guidance/images into the next step without stopping",
                                        "Guiar turno en curso\nInyecta texto o imágenes en vivo al siguiente paso sin detener la IA",
                                    )
                                    .into();
                                    let queue_tip: String = format!(
                                        "{} ({send_key_label})\n{}",
                                        crate::i18n::tr(
                                            lang,
                                            "Queue for next turn",
                                            "Encolar para el siguiente turno",
                                        ),
                                        crate::i18n::tr(
                                            lang,
                                            "Runs automatically right after this turn finishes",
                                            "Se envía al terminar la respuesta actual",
                                        ),
                                    );
                                    h_flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            composer_action("comp-action-steer", &steer_tip, preparing_attachments)
                                                .flex_shrink_0()
                                                .size(ui_px(26.))
                                                .rounded_full()
                                                .bg(steer_bg)
                                                .border_1()
                                                .border_color(steer_border)
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .when(preparing_attachments, |d| d.opacity(0.45))
                                                .when(!preparing_attachments, |d| {
                                                    d.cursor_pointer()
                                                        .hover(move |s| s.bg(row_hover))
                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                            this.steer_active_thread(window, cx);
                                                        }))
                                                })
                                                .tooltip(move |w, cx| make_wrapped_tooltip(steer_tip.clone(), w, cx))
                                                .child(
                                                    Icon::empty()
                                                        .data(live_voice_ui::COMPASS_STEER_SVG)
                                                        .size(ui_px(14.))
                                                        .text_color(fg),
                                                ),
                                        )
                                        .child(
                                            composer_action("comp-action-send", &queue_tip, preparing_attachments)
                                                .flex_shrink_0()
                                                .size(ui_px(26.))
                                                .rounded_full()
                                                .bg(primary_bg)
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .when(preparing_attachments, |d| d.opacity(0.45))
                                                .when(!preparing_attachments, |d| {
                                                    d.cursor_pointer()
                                                        .hover(move |s| s.bg(primary_hover))
                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                            this.submit_prompt(false, window, cx);
                                                        }))
                                                })
                                                .tooltip(move |w, cx| make_wrapped_tooltip(queue_tip.clone(), w, cx))
                                                .child(Icon::new(LucideIconName::ArrowUp).size(ui_px(14.)).text_color(primary_fg)),
                                        )
                                        .into_any_element()
                                } else if has_draft {
                                    let send_tip: String = if should_enqueue {
                                        format!(
                                            "{} ({send_key_label})\n{}",
                                            crate::i18n::tr(lang, "Queue message", "Encolar mensaje"),
                                            crate::i18n::tr(
                                                lang,
                                                "Adds to this chat's pending queue",
                                                "Añade a la cola pendiente de este chat",
                                            ),
                                        )
                                    } else {
                                        format!(
                                            "{} ({send_key_label})\n{}",
                                            crate::i18n::tr(lang, "Send to chat", "Enviar por chat"),
                                            crate::i18n::tr(
                                                lang,
                                                "Sends directly as a chat message",
                                                "Envía esta conversación directamente por chat",
                                            ),
                                        )
                                    };
                                    composer_action("comp-action-send", &send_tip, preparing_attachments)
                                        .flex_shrink_0()
                                        .size(ui_px(26.))
                                        .rounded_full()
                                        .bg(primary_bg)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .when(preparing_attachments, |d| d.opacity(0.45))
                                        .when(!preparing_attachments, |d| {
                                            d.cursor_pointer()
                                                .hover(move |s| s.bg(primary_hover))
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.submit_prompt(false, window, cx);
                                                }))
                                        })
                                        .tooltip(move |w, cx| make_wrapped_tooltip(send_tip.clone(), w, cx))
                                        .child(Icon::new(LucideIconName::ArrowUp).size(ui_px(14.)).text_color(primary_fg))
                                        .into_any_element()
                                } else {
                                    self.render_unified_voice_action_button(cx).into_any_element()
                                }
                            }),
                    ),
            )
            .with_spring(
                "composer-scroll-backdrop",
                gpui::SpringAnimation::new(snappy_ui_spring()).to(scroll_backdrop_target),
                move |card, t| {
                    let k = t.clamp(0.0, 1.0);
                    let bg = gpui::Rgba::new(
                        card_bg_normal.red + (card_bg_scrolled.red - card_bg_normal.red) * k,
                        card_bg_normal.green + (card_bg_scrolled.green - card_bg_normal.green) * k,
                        card_bg_normal.blue + (card_bg_scrolled.blue - card_bg_normal.blue) * k,
                        card_bg_normal.alpha + (card_bg_scrolled.alpha - card_bg_normal.alpha) * k,
                    );
                    card.bg(bg)
                },
            )
    }

}
