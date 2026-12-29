// cockpit-size: User message bubble couples attachment previews, collapsible selectable text, steer controls, and copy actions.
//! Renderizado de burbuja de mensaje del usuario con adjuntos, vista previa y acciones.

use crate::readability::ui_px;
use super::*;

fn cached_attachment_image_exists(path: &Path) -> bool {
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    const TTL: Duration = Duration::from_secs(30);
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (Instant, bool)>>> = OnceLock::new();
    let now = Instant::now();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut should_probe = false;
    let mut cached_val = None;
    if let Ok(mut map) = cache.lock() {
        if let Some(&(ts, exists)) = map.get(path) {
            cached_val = Some(exists);
            if now.saturating_duration_since(ts) >= TTL {
                should_probe = true;
                // Refresh timestamp immediately so concurrent frames don't spawn duplicate probes.
                map.insert(path.to_path_buf(), (now, exists));
            }
        } else {
            should_probe = true;
            if map.len() >= 256 {
                map.clear();
            }
            // Optimistic default while background thread probes without stalling the UI frame
            // (protects against OneDrive/iCloud/SMB stat latency on Windows/macOS/Linux).
            map.insert(path.to_path_buf(), (now, true));
        }
    }
    if should_probe {
        let probe_path = path.to_path_buf();
        let _ = std::thread::Builder::new()
            .name("cockpit-att-probe".into())
            .spawn(move || {
                let exists = probe_path.is_file();
                if let Some(c) = CACHE.get()
                    && let Ok(mut map) = c.lock()
                {
                    map.insert(probe_path, (Instant::now(), exists));
                }
            });
    }
    cached_val.unwrap_or(true)
}

impl AgentCockpitApp {
    pub(in crate::app) fn render_feed_user_turn(
        &self,
        thread_id: ThreadId,
        thread_interrupting: bool,
        _turn_ix: usize,
        is_last_user_turn: bool,
        turn: &ChatTurn,
        md_state: Option<&Entity<TextViewState>>,
        is_dark: bool,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
                            let raw_user_text = attachments::split_attachment_summary(&turn.user_text)
                                .filter(|(_, summary)| {
                                    !turn.attachments.is_empty()
                                        && *summary == turn.attachments.iter().map(|att| {
                                            format!("{} ({})", att.name, attachments::fmt_bytes(att.size_bytes))
                                        }).collect::<Vec<_>>().join(", ")
                                })
                                .map_or(turn.user_text.as_str(), |(message, _)| message);
                            let shown_text = strip_remote_source_prefix(raw_user_text).1.to_owned();
                            let preview = user_message_preview(&shown_text);
                            let expanded = self.expanded_user_turns.contains(&turn.id);
                            let displayed_text = if expanded { shown_text.as_str() } else { preview.unwrap_or(&shown_text) };
                            let user_parts = if preview.is_some() && !expanded {
                                std::sync::Arc::new(Vec::new())
                            } else {
                                self.cached_copy_parts(turn.id, &shown_text)
                            };
                            let turn_id = turn.id;
                            let has_user_parts = user_parts.len() >= 2
                                || (user_parts.len() == 1 && user_parts[0].content.trim() != shown_text.trim());
                            let steer_status = turn
                                .status_reason
                                .as_deref()
                                .filter(|s| s.starts_with("Guiar"))
                                .map(str::to_string);
                            let steer_seen = steer_status
                                .as_deref()
                                .is_some_and(|s| s.contains("Visto por la IA") || s.contains('✓'));
                            let pal = crate::theme::current_palette();
                            let bubble_border = if steer_status.is_some() {
                                pal.row_active_border
                            } else {
                                pal.glass_border()
                            };
                            let bubble_bg_opaque: gpui::Hsla = if pal.preset == crate::theme::ThemePreset::CockpitGraphite {
                                crate::hex_hsla(if steer_status.is_some() { 0x202028 } else { 0x1c1c22 }, 1.0)
                            } else if steer_status.is_some() {
                                cx.theme().accent
                            } else {
                                cx.theme().secondary
                            };
                            let bubble_bg = pal.glass_user_bubble(bubble_bg_opaque, steer_status.is_some());
                            let uturn_id = turn.id;
                            let is_user_hovered = self.hovered_user_turn == Some(uturn_id);
                            v_flex()
                                .id(("user-turn", uturn_id))
                                .w_full()
                                .min_w_0()
                                .pb_1()
                                .items_end()
                                .gap_1()
                                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                    let next = if *hovered {
                                        Some(uturn_id)
                                    } else if this.hovered_user_turn == Some(uturn_id) {
                                        None
                                    } else {
                                        this.hovered_user_turn
                                    };
                                    if this.hovered_user_turn != next {
                                        this.hovered_user_turn = next;
                                        cx.notify();
                                    }
                                }))
                                .child(
                                    v_flex()
                                        .max_w(ui_px(640.))
                                        .min_w_0()
                                        .items_end()
                                        .gap_1()
                                        .child(
                                            v_flex()
                                                .w_full()
                                                .min_w_0()
                                                .overflow_x_hidden()
                                                .px_4()
                                                .py(ui_px(if crate::readability::compact() { 4. } else { 10. }))
                                                .gap_2()
                                                .rounded(crate::theme::radius::surface())
                                                .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                                .border_1()
                                                .border_color(bubble_border)
                                                .bg(bubble_bg)
                                                .text_size(px(crate::readability::text(14.)))
                                                .when(!turn.attachments.is_empty(), |bubble| {
                                                    let total_atts = turn.attachments.len();
                                                    let max_inline = 6usize;
                                                    let hidden_atts = total_atts.saturating_sub(max_inline);
                                                    let star_gold = crate::hex_hsla(0xf59e0b, 1.0);
                                                    let star_gold_border = crate::hex_hsla(0xf59e0b, 0.55);
                                                    bubble.child(
                                                        h_flex()
                                                            .flex_wrap()
                                                            .gap_2()
                                                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                                crate::chat_clipboard::suppress_text_selection(cx);
                                                            })
                                                            .children(turn.attachments.iter().take(max_inline).enumerate().map(|(index, att)| {
                                                            let attachment = att.clone();
                                                            let open_path = att.path.clone();
                                                            let panel_path = att.path.clone();
                                                            let dl_path = att.path.clone();
                                                            let fav_path = att.path.clone();
                                                            let is_fav = att.is_image && self.is_image_favorited(&att.path);
                                                            let img_exists = !att.is_image || cached_attachment_image_exists(&att.path);
                                                            let caption = composer_banners::compact_attachment_label(&att.name, index);
                                                            v_flex()
                                                                .id(("sent-attachment", turn.id * 100 + index))
                                                                .gap_1()
                                                                .w(ui_px(220.))
                                                                .max_w_full()
                                                                .p_1p5()
                                                                .rounded(crate::theme::radius::control())
                                                                .border_1()
                                                                .border_color(if is_fav {
                                                                    star_gold_border
                                                                } else {
                                                                    gpui::rgb_to_hsla(pal.hairline)
                                                                })
                                                                .when(att.is_image && img_exists, |card| card.child(
                                                                    div()
                                                                        .id(("sent-att-img", turn.id * 100 + index))
                                                                        .w_full()
                                                                        .cursor_pointer()
                                                                        .rounded(crate::theme::radius::control())
                                                                        .overflow_hidden()
                                                                        .tooltip(|window, cx| {
                                                                            make_wrapped_tooltip(
                                                                                crate::i18n::t(
                                                                                    "Click to open in system viewer",
                                                                                    "Clic para abrir en el visor del sistema",
                                                                                )
                                                                                .into(),
                                                                                window,
                                                                                cx,
                                                                            )
                                                                        })
                                                                        .on_click(move |_, _, _| {
                                                                            if open_path.is_file() {
                                                                                open_path_in_system(&open_path);
                                                                            }
                                                                        })
                                                                        .child(
                                                                            crate::thumb_cache::thumbnail_img(att.path.clone(), 160.0)
                                                                                .w_full()
                                                                                .h(ui_px(124.))
                                                                                .rounded(crate::theme::radius::control()),
                                                                        ),
                                                                ))
                                                                .when(att.is_image && !img_exists, |card| card.child(
                                                                    h_flex()
                                                                        .w_full()
                                                                        .h(ui_px(44.))
                                                                        .px_2()
                                                                        .gap_1p5()
                                                                        .items_center()
                                                                        .rounded(crate::theme::radius::compact())
                                                                        .bg(pal.pill_bg)
                                                                        .child(Icon::new(LucideIconName::Image).size(ui_px(12.)).text_color(muted))
                                                                        .child(
                                                                            div()
                                                                                .flex_1()
                                                                                .min_w_0()
                                                                                .text_size(ui_px(10.))
                                                                                .text_color(muted)
                                                                                .truncate()
                                                                                .child(crate::i18n::t(
                                                                                    "Image cleaned up (>48h)",
                                                                                    "Imagen limpiada (>48h)",
                                                                                )),
                                                                        ),
                                                                ))
                                                                .child(
                                                                    h_flex()
                                                                        .w_full()
                                                                        .items_center()
                                                                        .justify_between()
                                                                        .gap_0p5()
                                                                        .child(div().flex_1().min_w_0().truncate().text_xs().text_color(muted).child(caption))
                                                                        .when(att.is_image && img_exists, |row| {
                                                                            row.child(
                                                                                Button::new(("sent-att-fav", turn.id * 100 + index))
                                                                                    .xsmall()
                                                                                    .ghost()
                                                                                    .tooltip(if is_fav {
                                                                                        crate::i18n::t(
                                                                                            "★ Favorite (protected from 48h cleanup)",
                                                                                            "★ Favorita (protegida de limpieza 48h)",
                                                                                        )
                                                                                    } else {
                                                                                        crate::i18n::t(
                                                                                            "Save to favorites (not deleted after 48h)",
                                                                                            "Guardar en favoritas (no se borra a las 48h)",
                                                                                        )
                                                                                    })
                                                                                    .child(
                                                                                        div()
                                                                                            .text_size(ui_px(11.5))
                                                                                            .text_color(if is_fav { star_gold } else { muted })
                                                                                            .child(if is_fav { "★" } else { "☆" }),
                                                                                    )
                                                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                                                        this.toggle_favorite_image(&fav_path, cx);
                                                                                    })),
                                                                            )
                                                                            .child(
                                                                                Button::new(("sent-att-dl", turn.id * 100 + index))
                                                                                    .xsmall()
                                                                                    .ghost()
                                                                                    .icon(LucideIconName::Download)
                                                                                    .tooltip(crate::i18n::t(
                                                                                        "Download image to Downloads",
                                                                                        "Descargar imagen a Descargas",
                                                                                    ))
                                                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                                                        this.download_image_to_downloads(&dl_path, cx);
                                                                                    })),
                                                                            )
                                                                            .child(
                                                                                Button::new(("sent-att-panel", turn.id * 100 + index))
                                                                                    .xsmall()
                                                                                    .ghost()
                                                                                    .icon(LucideIconName::Eye)
                                                                                    .tooltip(crate::i18n::t(
                                                                                        "View in right panel",
                                                                                        "Ver en el panel derecho",
                                                                                    ))
                                                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                                                        this.open_image_in_right_panel(panel_path.clone(), cx);
                                                                                    })),
                                                                            )
                                                                        })
                                                                        .when(img_exists, |row| {
                                                                            row.child(
                                                                                Button::new(("sent-att-reattach", turn.id * 100 + index))
                                                                                    .xsmall()
                                                                                    .ghost()
                                                                                    .icon(LucideIconName::Paperclip)
                                                                                    .tooltip(crate::i18n::t(
                                                                                        "Re-attach to draft",
                                                                                        "Volver a adjuntar al borrador",
                                                                                    ))
                                                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                                                        if !attachment.path.is_file() {
                                                                                            this.attach_notice = Some(format!(
                                                                                                "{}: {}",
                                                                                                crate::i18n::t("File unavailable", "Archivo no disponible"),
                                                                                                attachment.name
                                                                                            ));
                                                                                        } else {
                                                                                            if !this.attachments.iter().any(|item| item.path == attachment.path) {
                                                                                                this.attachments.push(attachment.clone());
                                                                                                this.schedule_draft_write(false, cx);
                                                                                            }
                                                                                            this.attach_notice = None;
                                                                                            this.prompt_input.update(cx, |input, cx| input.focus(window, cx));
                                                                                        }
                                                                                        cx.notify();
                                                                                    })),
                                                                            )
                                                                        }),
                                                                )
                                                        }))
                                                        .when(hidden_atts > 0, |row| {
                                                            row.child(
                                                                Button::new(("sent-att-more", turn.id))
                                                                    .xsmall()
                                                                    .ghost()
                                                                    .icon(LucideIconName::Image)
                                                                    .label(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                                        format!("+{hidden_atts} more in Gallery")
                                                                    } else {
                                                                        format!("+{hidden_atts} más en Galería")
                                                                    })
                                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                                        this.right_panel_menu_open = false;
                                                                        this.right_panel_media_open = true;
                                                                        this.right_panel_open = true;
                                                                        if let Some(tid) = this.active_thread {
                                                                            this.ensure_thread_images_indexed_async(tid, cx);
                                                                        }
                                                                        cx.notify();
                                                                    })),
                                                            )
                                                        }))
                                                })
                                                .when(!displayed_text.is_empty(), |bubble| {
                                                    if expanded && displayed_text.len() > 8_000 {
                                                        let capped = clip_chars(displayed_text, 8_000);
                                                        let wrapped = soft_wrap_long_tokens(&capped);
                                                        let user_fg = cx.theme().foreground;
                                                        let body_el: gpui::AnyElement =
                                                            if crate::flat_emoji::contains_emoji(&wrapped) {
                                                                crate::flat_emoji::render_selectable_text_with_flat_emojis(
                                                                    ("user-msg-exp-emoji", turn_id),
                                                                    &wrapped,
                                                                    crate::readability::text(14.),
                                                                    user_fg,
                                                                )
                                                            } else {
                                                                div()
                                                                    .w_full()
                                                                    .min_w_0()
                                                                    .whitespace_normal()
                                                                    .child(
                                                                        gpui_kit::base::SelectableText::new(
                                                                            ("user-msg-exp-sel", turn_id),
                                                                            wrapped,
                                                                        )
                                                                        .document_order(
                                                                            crate::chat_clipboard::current_selection_order(),
                                                                        ),
                                                                    )
                                                                    .into_any_element()
                                                            };
                                                        bubble.child(
                                                            v_flex()
                                                                .w_full()
                                                                .min_w_0()
                                                                .gap_1()
                                                                .child(
                                                                    div()
                                                                        .id(("user-msg-exp-scroll", turn_id))
                                                                        .w_full()
                                                                        .min_w_0()
                                                                        .max_h(ui_px(360.))
                                                                        .overflow_y_scroll()
                                                                        .child(body_el),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .text_size(ui_px(10.))
                                                                        .text_color(muted)
                                                                        .child(crate::i18n::t(
                                                                            "Preview capped at 8k chars for performance · use Copy for the full text.",
                                                                            "Vista acotada a 8k caracteres para fluidez · usa Copiar para el texto completo.",
                                                                        )),
                                                                ),
                                                        )
                                                    } else if (preview.is_none() || expanded)
                                                        && let Some(md_state) = md_state
                                                    {
                                                        bubble.child(
                                                            div()
                                                                .w_full()
                                                                .min_w_0()
                                                                .overflow_x_hidden()
                                                                .child(
                                                                    Self::chat_markdown_view(md_state, cx)
                                                                        .w_full()
                                                                        .min_w_0()
                                                                        .overflow_x_hidden()
                                                                        .style(Self::markdown_view_style(is_dark))
                                                                        .selectable(true),
                                                                )
                                                                .child(crate::chat_clipboard::after_text_view_order_marker()),
                                                        )
                                                    } else {
                                                        let wrapped = soft_wrap_long_tokens(displayed_text);
                                                        if crate::flat_emoji::contains_emoji(&wrapped) {
                                                            bubble.child(
                                                                crate::flat_emoji::render_selectable_text_with_flat_emojis(
                                                                    ("user-msg-prev-emoji", turn_id),
                                                                    &wrapped,
                                                                    crate::readability::text(14.),
                                                                    cx.theme().foreground,
                                                                ),
                                                            )
                                                        } else {
                                                            bubble.child(
                                                                div()
                                                                    .w_full()
                                                                    .min_w_0()
                                                                    .whitespace_normal()
                                                                    .child(
                                                                        gpui_kit::base::SelectableText::new(
                                                                            ("user-msg-prev-sel", turn_id),
                                                                            wrapped,
                                                                        )
                                                                        .document_order(
                                                                            crate::chat_clipboard::current_selection_order(),
                                                                        ),
                                                                    ),
                                                            )
                                                        }
                                                    }
                                                })
                                                .when(preview.is_some(), |bubble| bubble.child(
                                                    h_flex()
                                                        .w_full()
                                                        .items_center()
                                                        .justify_start()
                                                        .gap_2()
                                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                            crate::chat_clipboard::suppress_text_selection(cx);
                                                        })
                                                        .child(
                                                            Button::new(("toggle-user-message", turn_id))
                                                                .xsmall()
                                                                .ghost()
                                                                .label(if expanded {
                                                                    crate::i18n::t("Show less", "Ver menos")
                                                                } else {
                                                                    crate::i18n::t("Show full message", "Ver mensaje completo")
                                                                })
                                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                                    if !this.expanded_user_turns.remove(&turn_id) {
                                                                        this.expanded_user_turns.insert(turn_id);
                                                                    }
                                                                    cx.notify();
                                                                })),
                                                        ),
                                                )),
                                        )
                                        .when_some(steer_status, |col, status_txt| {
                                            let display_status = if steer_seen {
                                                status_txt
                                                    .replace("✓✓ ", "")
                                                    .replace("✓ ", "")
                                                    .replace("✓✓", "")
                                                    .replace('✓', "")
                                            } else {
                                                status_txt.replace("⏳ ", "")
                                            };
                                            let can_send_steer_now = !steer_seen && !thread_interrupting;
                                            let send_bg = pal.pill_bg;
                                            let send_border = pal.border;
                                            let send_hover_bg = pal.primary;
                                            let send_hover_fg = pal.primary_fg;
                                            let fg_col = cx.theme().foreground;
                                            col.child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                        crate::chat_clipboard::suppress_text_selection(cx);
                                                    })
                                                    .child(
                                                        h_flex()
                                                            .items_center()
                                                            .gap_1p5()
                                                            .px_2()
                                                            .py_0p5()
                                                            .rounded_full()
                                                            .border_1()
                                                            .border_color(pal.border)
                                                            .bg(pal.pill_bg)
                                                            .child(if steer_seen {
                                                                Icon::new(LucideIconName::Check)
                                                                    .size(ui_px(10.5))
                                                                    .text_color(muted)
                                                                    .into_any_element()
                                                            } else {
                                                                crate::usage_ring::orbital_arc(
                                                                    ("steer-user-arc", uturn_id),
                                                                    10.5,
                                                                    muted,
                                                                    is_dark,
                                                                )
                                                            })
                                                            .child(
                                                                div()
                                                                    .text_size(ui_px(10.))
                                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                                    .text_color(muted)
                                                                    .child(display_status),
                                                            ),
                                                    )
                                                    .when(!steer_seen, |row| {
                                                        let err_bg = crate::theme::rgba_with_alpha(pal.err_hex, 0.14);
                                                        let err_col = pal.err;
                                                        row.child(
                                                            h_flex()
                                                                .id(("steer-cancel-bubble", uturn_id))
                                                                .h(ui_px(20.))
                                                                .px(ui_px(8.))
                                                                .gap(ui_px(4.))
                                                                .rounded_full()
                                                                .border_1()
                                                                .border_color(crate::theme::rgba_with_alpha(pal.err_hex, 0.32))
                                                                .bg(err_bg)
                                                                .items_center()
                                                                .cursor_pointer()
                                                                .text_color(err_col)
                                                                .hover(move |s| {
                                                                    s.bg(pal.err).text_color(pal.primary_fg)
                                                                })
                                                                .tooltip(|w, cx| {
                                                                    make_wrapped_tooltip(
                                                                        crate::i18n::t(
                                                                            "Cancel this Guide message and return it to the composer (0 tokens spent)",
                                                                            "Cancelar este mensaje de Guía y devolverlo al compositor (0 tokens gastados)",
                                                                        )
                                                                        .into(),
                                                                        w,
                                                                        cx,
                                                                    )
                                                                })
                                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                                    this.cancel_pending_steer(uturn_id, true, window, cx);
                                                                }))
                                                                .child(Icon::new(LucideIconName::Close).size(ui_px(10.)))
                                                                .child(
                                                                    div()
                                                                        .text_size(ui_px(10.))
                                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                                        .child(crate::i18n::t("Cancel", "Cancelar")),
                                                                ),
                                                        )
                                                    })
                                                    .when(can_send_steer_now && is_user_hovered, |row| {
                                                        row.child(
                                                            h_flex()
                                                                .id(("steer-send-now", uturn_id))
                                                                .h(ui_px(20.))
                                                                .px(ui_px(8.))
                                                                .gap(ui_px(4.))
                                                                .rounded_full()
                                                                .border_1()
                                                                .border_color(send_border)
                                                                .bg(send_bg)
                                                                .items_center()
                                                                .cursor_pointer()
                                                                .text_color(gpui::Hsla { alpha: 0.92, ..fg_col })
                                                                .hover(move |s| {
                                                                    s.bg(send_hover_bg)
                                                                        .text_color(send_hover_fg)
                                                                        .border_color(gpui::transparent_black())
                                                                })
                                                                .tooltip(|w, cx| {
                                                                    make_wrapped_tooltip(
                                                                        crate::i18n::t(
                                                                            "Interrupt current turn and send this message right away",
                                                                            "Interrumpir el turno actual y enviar este mensaje de una vez",
                                                                        )
                                                                        .into(),
                                                                        w,
                                                                        cx,
                                                                    )
                                                                })
                                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                                    this.send_pending_steer_now(thread_id, uturn_id, cx);
                                                                }))
                                                                .child(Icon::new(LucideIconName::ArrowUp).size(ui_px(10.5)))
                                                                .child(
                                                                    div()
                                                                        .text_size(ui_px(10.))
                                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                                        .child(crate::i18n::t("Send now", "Enviar de una vez")),
                                                                ),
                                                        )
                                                    }),
                                            )
                                        })
                                        .when(has_user_parts, |col| {
                                            if user_parts.len() == 1 {
                                                let part = &user_parts[0];
                                                col.child(
                                                    h_flex()
                                                        .gap_1()
                                                        .items_center()
                                                        .pl_2()
                                                        .pr_0p5()
                                                        .rounded(crate::theme::radius::control())
                                                        .border_1()
                                                        .border_color(pal.hairline)
                                                        .bg(pal.pill_bg)
                                                        .child(div().text_size(ui_px(11.)).font_weight(gpui::FontWeight::MEDIUM).text_color(muted).child(part.label.clone()))
                                                        .child(
                                                            Clipboard::new(("user-part-single", turn.id))
                                                                .xsmall()
                                                                .tooltip(crate::i18n::t("Copy this section", "Copiar este apartado"))
                                                                .value(part.content.clone()),
                                                        ),
                                                )
                                            } else {
                                                col.child(render_copy_parts_popover(
                                                    ("user-parts-pop", turn.id),
                                                    ("user-parts-btn", turn.id),
                                                    ("user-parts-scroll", turn.id),
                                                    "user-part-pop",
                                                    turn.id,
                                                    Anchor::BottomRight,
                                                    format!(
                                                        "{} ({})",
                                                        crate::i18n::t("Copy section", "Copiar apartado"),
                                                        user_parts.len()
                                                    ),
                                                    crate::i18n::t(
                                                        "Copy a specific section of your message",
                                                        "Copiar un apartado específico de tu mensaje",
                                                    ),
                                                    user_parts.clone(),
                                                    is_dark,
                                                ))
                                            }
                                        }),
                                )
                                .child({
                                    let user_copied = self.copied_turn.is_some_and(|(id, at)| {
                                        id == uturn_id && at.elapsed() < std::time::Duration::from_secs(2)
                                    });
                                    let copy_payload = if shown_text.trim().is_empty() {
                                        turn.user_text.trim().to_owned()
                                    } else {
                                        shown_text.trim().to_owned()
                                    };
                                    let copy_hover = pal.row_hover;
                                    let copy_fg = cx.theme().foreground;
                                    h_flex()
                                        .w_full()
                                        .min_w_0()
                                        .justify_end()
                                        .items_center()
                                        .gap_1()
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            crate::chat_clipboard::suppress_text_selection(cx);
                                        })
                                        .opacity(if is_user_hovered || user_copied { 0.95 } else { 0.42 })
                                        .hover(|s| s.opacity(1.0))
                                        .when(is_last_user_turn, |row| {
                                            row.child(
                                                Button::new(("user-turn-rollback-edit", turn.id))
                                                    .xsmall()
                                                    .ghost()
                                                    .label(crate::i18n::t("Undo & edit", "Deshacer y editar"))
                                                    .tooltip(crate::i18n::t(
                                                        "Restore Git checkpoint and return this prompt + attachments to the composer",
                                                        "Restaurar checkpoint Git y devolver este prompt + adjuntos al composer",
                                                    ))
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        this.rollback_and_edit_last_turn(window, cx);
                                                    })),
                                            )
                                        })
                                        .child(
                                            h_flex()
                                                .id(gpui::SharedString::from(format!(
                                                    "user-turn-copy-{thread_id:?}-{uturn_id}"
                                                )))
                                                .px_1p5()
                                                .py(ui_px(2.))
                                                .rounded(crate::theme::radius::compact())
                                                .items_center()
                                                .gap_1()
                                                .cursor_pointer()
                                                .text_size(ui_px(11.))
                                                .text_color(if user_copied { copy_fg } else { muted })
                                                .hover(move |s| s.bg(copy_hover).text_color(copy_fg))
                                                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                                    window.prevent_default();
                                                    crate::chat_clipboard::suppress_text_selection(cx);
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    if !copy_payload.is_empty() {
                                                        crate::chat_clipboard::copy_text_reliable(&copy_payload, cx);
                                                        orchestrator_runtime::ui_sounds::play(
                                                            orchestrator_runtime::ui_sounds::SoundCue::CopyTick,
                                                        );
                                                        this.copied_turn = Some((uturn_id, std::time::Instant::now()));
                                                        cx.notify();
                                                    }
                                                }))
                                                .child(
                                                    Icon::new(if user_copied {
                                                        LucideIconName::Check
                                                    } else {
                                                        LucideIconName::Copy
                                                    })
                                                    .size(ui_px(11.5)),
                                                )
                                                .child(if user_copied {
                                                    crate::i18n::t("Copied", "Copiado")
                                                } else {
                                                    crate::i18n::t("Copy", "Copiar")
                                                }),
                                        )
                                })
                                .into_any_element()
    }
}
