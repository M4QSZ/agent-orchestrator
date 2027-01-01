//! Contenedor principal del chat, vista dividida y navegación de turnos visibles.
// cockpit-size: Main chat feed, hero, assistant header, and timeline layout share GPUI state and scroll coordination.

use crate::readability::ui_px;
use super::*;

// Assistant chats render their pet header above the message feed over the full-window pet aura,
// so no opaque top scroll scrim should be painted over the feed (avoids dark bands across the glow).
pub(super) fn assistant_feed_top_scrim_alpha(
    _is_assistant: bool,
    _scrolled_px: f32,
    _translucent_or_wallpaper: bool,
) -> f32 {
    0.0
}

// Taper the scrim in the gutters so scrolling leaves no line beside the glass.
pub(super) fn chat_scrim(
    background: gpui::Hsla,
    alpha: f32,
    height: f32,
    top: bool,
) -> gpui::AnyElement {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let width = f32::from(bounds.size.width);
            let edge = f32::from(ui_px(24.)).min(width * 0.5).floor();
            let mut paint = |x: f32, w: f32, strength: f32| {
                let mut strip = bounds;
                strip.origin.x += px(x);
                strip.size.width = px(w);
                let tint = gpui::Hsla { alpha: alpha * strength, ..background };
                let clear = gpui::Hsla { alpha: 0., ..background };
                let (start, end) = if top { (tint, clear) } else { (clear, tint) };
                window.paint_quad(gpui::PaintQuad::new(strip).background(gpui::linear_gradient(
                    180.,
                    gpui::linear_color_stop(start, 0.),
                    gpui::linear_color_stop(end, 1.),
                )));
            };
            if width > 2. * edge {
                paint(edge, width - 2. * edge, 1.);
            }
            // 4-step smoothstep approximation (9 quads total vs 49–97 1px strips per scrim).
            if edge >= 1. {
                const STEPS: usize = 4;
                let step_w = edge / STEPS as f32;
                for i in 0..STEPS {
                    let x = i as f32 * step_w;
                    let t = (i as f32 + 0.5) / STEPS as f32;
                    let strength = t * t * (3. - 2. * t);
                    paint(x, step_w, strength);
                    paint(width - x - step_w, step_w, strength);
                }
            }
        },
    )
    .absolute()
    .left_0()
    .right_0()
    .h(ui_px(height))
    .map(|el| if top { el.top_0() } else { el.bottom_0() })
    .into_any_element()
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct ScrollArrowSurface {
    bg: gpui::Rgba,
    hover_bg: gpui::Rgba,
    border: gpui::Rgba,
    hover_border: gpui::Rgba,
    blur_px: Option<f32>,
    show_sheen: bool,
    show_shadow: bool,
}

fn scroll_arrow_surface(
    pal: &crate::theme::ActivePalette,
    has_wallpaper: bool,
) -> ScrollArrowSurface {
    let use_frosted_glass = !pal.high_contrast && (pal.glass || has_wallpaper);
    let bg = if pal.high_contrast {
        pal.card
    } else if pal.glass {
        // Follow the chat composer's Liquid Glass hue, slightly more translucent so live
        // GPU backdrop blur over scrolled messages and desktop glass reads cleanly.
        let base = pal.glass_composer_bg();
        let alpha = if pal.is_dark {
            (base.alpha - 0.10).clamp(0.56, 0.80)
        } else {
            (base.alpha - 0.08).clamp(0.66, 0.86)
        };
        gpui::Rgba { alpha, ..base }
    } else {
        let base = pal.glass_composer_bg();
        let alpha = if has_wallpaper {
            if pal.is_dark { 0.68 } else { 0.78 }
        } else if pal.is_dark {
            0.78
        } else {
            0.86
        };
        gpui::Rgba { alpha, ..base }
    };
    let p = pal.primary;
    let hover_bg = gpui::Rgba::new(
        (bg.red * 0.84 + p.red * 0.16).clamp(0.0, 1.0),
        (bg.green * 0.84 + p.green * 0.16).clamp(0.0, 1.0),
        (bg.blue * 0.84 + p.blue * 0.16).clamp(0.0, 1.0),
        (bg.alpha + 0.08).min(if pal.high_contrast { 1.0 } else { 0.94 }),
    );
    ScrollArrowSurface {
        bg,
        hover_bg,
        border: pal.glass_composer_border(),
        hover_border: pal.row_active_border,
        blur_px: (!pal.high_contrast).then_some(if use_frosted_glass { 18.0 } else { 14.0 }),
        show_sheen: !pal.high_contrast,
        show_shadow: !pal.high_contrast,
    }
}

impl AgentCockpitApp {
    pub(in crate::app) fn fork_active_thread(&mut self, cx: &mut Context<Self>) {
        let Some(orig_id) = self.active_thread else {
            return;
        };
        let Some(orig_ix) = self.threads.iter().position(|t| t.id == orig_id) else {
            return;
        };
        let mut cloned_turns = Vec::with_capacity(self.threads[orig_ix].turns.len());
        for t in &self.threads[orig_ix].turns {
            let id = self.next_turn_uid;
            self.next_turn_uid += 1;
            cloned_turns.push(ChatTurn {
                id,
                is_user: t.is_user,
                user_text: t.user_text.clone(),
                attachments: t.attachments.clone(),
                kind: t.kind,
                model_label: t.model_label.clone(),
                working_dir: t.working_dir.clone(),
                status: if matches!(t.status, AgentStatus::Completed | AgentStatus::Error | AgentStatus::Idle) {
                    t.status
                } else {
                    AgentStatus::Completed
                },
                status_reason: t.status_reason.clone(),
                thinking_text: t.thinking_text.clone(),
                show_thinking: false,
                analyzed_files: t.analyzed_files.clone(),
                show_analyzed: false,
                modified_files: t.modified_files.clone(),
                show_diffs: false,
                markdown_text: t.markdown_text.clone(),
                frozen_markdown: t.frozen_markdown.clone(),
                markdown_state: None,
                ansi_parser: None,
                ansi_lines: Vec::new(),
                show_raw: false,
                tools: t.tools.clone(),
                process_logs: Vec::new(),
                show_tools: false,
                usage: t.usage.clone(),
                error_text: t.error_text.clone(),
                cached_image_paths: t.cached_image_paths.clone(),
                task_plan: t.task_plan.clone(),
                show_tasks: false,
                compacted_note: t.compacted_note.clone(),
                starred: false,
            });
        }
        let orig = &self.threads[orig_ix];
        let base_title = orig.title.trim_end_matches(" · Rama").trim();
        let fork_title = format!("{base_title} · Rama");
        let mut forked = orig.fork_with_turns(fork_title, cloned_turns);
        forked.cached_images = orig.cached_images.clone();
        let fork_id = forked.id;
        self.threads.insert(orig_ix + 1, forked);
        self.split_thread = Some(orig_id);
        self.active_thread = Some(fork_id);
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn render_split_companion_pane(&self, thread: &ChatThread, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = crate::theme::current_palette();
        let muted = cx.theme().muted_foreground;
        let border = pal.hairline;
        let peer_id = thread.id;
        let title = thread.title.clone();
        let model_lbl = format!("{} · {}", kind_short(thread.last_kind), thread.last_model_label);
        let turns_preview: Vec<(bool, String, String)> = thread
            .turns
            .iter()
            .rev()
            .take(18)
            .rev()
            .map(|t| {
                let text = if t.is_user {
                    clip_chars(&t.user_text, 1400)
                } else if !t.markdown_text.is_empty() {
                    clip_chars(&t.markdown_text, 1400)
                } else {
                    t.error_text
                        .as_deref()
                        .map(|e| clip_chars(e, 1400))
                        .unwrap_or_default()
                };
                let label = if t.is_user {
                    crate::i18n::t("You", "Tú").to_string()
                } else {
                    format!("{} · {}", kind_short(t.kind), t.model_label)
                };
                (t.is_user, label, text)
            })
            .collect();

        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .pr_1p5()
            .child(
                h_flex()
                    .mx_2p5()
                    .mt_2()
                    .px_3()
                    .py_1p5()
                    .rounded(crate::theme::radius::control())
                    .border_1()
                    .border_color(border)
                    .bg(pal.glass_card_bg())
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(format!(
                                        "{} · {title}",
                                        crate::i18n::t("Pane 1", "Ventana 1")
                                    )),
                            )
                            .child(div().text_size(ui_px(10.)).text_color(muted).truncate().child(model_lbl)),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .gap_1()
                            .child(
                                Button::new("split-focus-left-btn")
                                    .xsmall()
                                    .primary()
                                    .label(crate::i18n::t("Write here", "Escribir aquí"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let prev = this.active_thread;
                                        this.active_thread = Some(peer_id);
                                        this.split_thread = prev.filter(|&id| id != peer_id);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("split-close-btn")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Close)
                                    .tooltip(crate::i18n::t(
                                        "Close split view (both chats stay saved)",
                                        "Cerrar vista dividida (los 2 chats siguen guardados)",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.split_thread = None;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .id("split-companion-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_3()
                    .child(
                        v_flex()
                            .gap_2()
                            .children(turns_preview.into_iter().map(|(is_user, who, body)| {
                                v_flex()
                                    .p_2p5()
                                    .gap_1()
                                    .rounded(crate::theme::radius::surface())
                                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                                    .border_1()
                                    .border_color(pal.border)
                                    .bg(if is_user { pal.row_active } else { pal.glass_card_bg() })
                                    .child(
                                        div()
                                            .text_size(ui_px(10.))
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(muted)
                                            .child(who),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .whitespace_normal()
                                            .child(body),
                                    )
                            })),
                    ),
            )
    }

    // =========================================================================
    // Rendering: Main Chat Feed + Hero + Floating Composer + Full-Height Timeline
    // =========================================================================
    fn render_assistant_open_header(
        &self,
        thread: &ChatThread,
        compact: bool,
        top_pad: f32,
        animate_in: bool,
        anim_seq: u64,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let bot = self.active_bot();
        let profile_id = bot.profile_id;
        let thread_id = thread.id;
        let pet_id = desktop_pet::effective_pet_id(bot);
        let name = bot.display_name().to_owned();
        let english = self.ui_language.code() == "en";
        let is_dark = cx.theme().is_dark();
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let (primary, secondary, _) = Self::assistant_aura_colors(
            bot.accent_rgb_u32(),
            is_dark,
            pal.monochrome,
            muted,
        );
        let preset_state = desktop_pet::presets::current_presets(cx);
        let pending = !self.pending_approvals.is_empty();
        let live_state = desktop_pet::live_state(cx, Some(thread), pending);
        let pet_pose = if live_state == "idle" {
            preset_state.visual_pose()
        } else {
            Some(live_state)
        };
        let dive_in_out =
            self.dive_in.is_hud_alive() && profile_id == self.assistant_bots.primary.profile_id;
        let is_out = self.is_companion_visible(profile_id, Some(thread_id));

        let status_dot = match live_state {
            "thinking" => primary,
            "permission" => gpui::rgb_to_hsla(rgb(0xf59e0b)),
            "error" => gpui::rgb_to_hsla(rgb(0xef4444)),
            _ if !bot.enabled => muted,
            _ => gpui::rgb_to_hsla(rgb(0x22c55e)),
        };
        let status_text = match live_state {
            "thinking" => Some(crate::i18n::t("Thinking…", "Pensando…")),
            "permission" => Some(crate::i18n::t("Review needed", "Revisión")),
            "error" => Some(crate::i18n::t("Error", "Error")),
            _ if !bot.enabled => Some(crate::i18n::t("Paused", "En pausa")),
            _ if dive_in_out => Some(crate::i18n::t("Dive In active", "Dive In activo")),
            _ if is_out => Some(crate::i18n::t("On screen", "En pantalla")),
            _ => None,
        };

        let side = if compact { 44. } else { 54. };
        let halo_outer = side + 16.;
        let halo_inner = side + 8.;
        let pet_tip = if dive_in_out {
            crate::i18n::t(
                "In Dive In mode — click to stop Dive In and bring back",
                "En modo Dive In — haz clic para detener Dive In y volver",
            )
        } else if is_out {
            crate::i18n::t(
                "On screen — click to tuck back in",
                "En pantalla — haz clic para guardarla",
            )
        } else {
            crate::i18n::t(
                "Click to pop out companion onto screen",
                "Haz clic para sacar la mascota a la pantalla",
            )
        };
        let active_presets: Vec<&'static str> = desktop_pet::presets::PetPreset::ALL
            .into_iter()
            .filter(|p| preset_state.is_active(*p))
            .map(|p| p.short_label(english))
            .collect();

        // Keep the companion header transparent over the full-window pet aura backdrop so the
        // glow never clips vertically against the left sidebar or right panel.
        let accent_peak = primary.opacity(if is_dark { 0.28 } else { 0.22 });
        let accent_clear = primary.opacity(0.0);
        let centered_divider = h_flex()
            .w(ui_px(if compact { 180. } else { 320. }))
            .max_w_full()
            .h(px(1.))
            .child(div().flex_1().h_full().bg(gpui::linear_gradient(
                90.,
                gpui::linear_color_stop(accent_clear, 0.0),
                gpui::linear_color_stop(accent_peak, 1.0),
            )))
            .child(div().flex_1().h_full().bg(gpui::linear_gradient(
                90.,
                gpui::linear_color_stop(accent_peak, 0.0),
                gpui::linear_color_stop(accent_clear, 1.0),
            )));

        let banner = v_flex()
            .relative()
            .w_full()
            .max_w(ui_px(780.))
            .min_w_0()
            .items_center()
            .justify_center()
            .gap_1p5()
            .pb_2p5()
            .child(
                div()
                    .flex_shrink_0()
                    .child(desktop_pet::render_pet_nest(
                        desktop_pet::NestRenderConfig {
                            id: "chat-pet-toggle-desktop",
                            profile_id,
                            pet_id: &pet_id,
                            pet_pose,
                            monochrome: pal.monochrome,
                            side,
                            halo_outer,
                            halo_inner,
                            primary,
                            secondary,
                            is_dark,
                            is_out,
                            pet_tip,
                        },
                        cx.listener(move |this, _, w, cx| {
                            if this.dive_in.is_hud_alive()
                                && profile_id == this.assistant_bots.primary.profile_id
                            {
                                this.stop_dive_in(cx);
                            } else {
                                this.toggle_companion(profile_id, Some(thread_id), w, cx);
                            }
                        }),
                        cx,
                    )),
            )
            .child(
                h_flex()
                    .max_w_full()
                    .min_w_0()
                    .items_center()
                    .justify_center()
                    .gap_1p5()
                    .child(
                        div()
                            .size(ui_px(6.5))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(status_dot),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .max_w(ui_px(if compact { 160. } else { 240. }))
                            .truncate()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_size(ui_px(13.))
                            .text_color(fg)
                            .child(name),
                    )
                    .when_some(status_text, |row, tag| {
                        row.child(
                            div()
                                .flex_shrink_0()
                                .px_1p5()
                                .py_0p5()
                                .rounded_full()
                                .bg(primary.opacity(0.14))
                                .text_size(ui_px(10.))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(fg)
                                .child(tag),
                        )
                    })
                    .when(!compact && !active_presets.is_empty(), |row| {
                        row.child(
                            div()
                                .flex_shrink_0()
                                .text_size(ui_px(11.))
                                .text_color(muted)
                                .child(format!("· {}", active_presets.join(" · "))),
                        )
                    }),
            );

        let wrapped = v_flex()
            .relative()
            .w_full()
            .items_center()
            .pt(ui_px(top_pad))
            .px_4()
            .child(banner)
            .child(centered_divider);

        if animate_in {
            crate::theme::motion::tab_switch(wrapped, ("assistant-header-perch", anim_seq))
                .into_any_element()
        } else {
            wrapped.into_any_element()
        }
    }

    pub(in crate::app) fn render_chat_feed_island(
        &self,
        thread_id: ThreadId,
        left_gutter: f32,
        right_gutter: f32,
        has_top_tasks_bar: bool,
        scrim_alpha: f32,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let Some(thread) = self.threads.iter().find(|t| t.id == thread_id) else {
            return div().into_any_element();
        };
        let bg_opaque = gpui::Hsla {
            alpha: 1.0,
            ..cx.theme().background
        };
        let pet_top_scrim =
            (scrim_alpha > 0.001).then(|| chat_scrim(bg_opaque, scrim_alpha, 24., true));
        let feed = self.render_messages_feed(
            thread,
            left_gutter,
            right_gutter,
            has_top_tasks_bar,
            cx,
        );
        div()
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .child(feed)
            .when_some(pet_top_scrim, |el, scrim| el.child(scrim))
            .into_any_element()
    }

    pub(in crate::app) fn render_main_chat(
        &self,
        chat_area_width: f32,
        viewport_height: f32,
        use_sub_islands: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        if let Some(hub_dir) = self.project_hub_dir.clone() {
            return self
                .render_project_hub(hub_dir, chat_area_width, cx)
                .into_any_element();
        }
        let active = self.active_thread_ref();
        let split_peer = self
            .split_thread
            .filter(|&sid| Some(sid) != self.active_thread)
            .and_then(|sid| self.threads.iter().find(|t| t.id == sid));

        let personal = active.is_some_and(|thread| thread.is_assistant_bot);
        let disp = self.space_display();
        let show_timeline = if !disp.timeline_and_projects || split_peer.is_some()
            || chat_area_width < chat_timeline::MIN_CHAT_WIDTH
        {
            None
        } else {
            active.filter(|thread| {
                self.chat_timeline_open
                    && thread.turns.iter().any(|t| t.is_user)
            })
        };

        // Consistent outer window safe margins (Discord/Gemini style) so messages, cards,
        // and the floating composer never touch or clip against the window edges at any size.
        // Keep rail_width stable so opening/closing the sidebar never causes a sudden timeline snap.
        let rail_width = 36.0_f32;
        let gutter = if chat_area_width < 640. { 20.0_f32 } else { 24.0_f32 };
        let dock_px = ui_px(gutter);
        let stack_split = split_peer.is_some() && chat_area_width < 680.0;
        let left_gutter = if show_timeline.is_some()
            && (chat_area_width - 780.0) * 0.5 < rail_width + 20.0
        {
            rail_width + 20.0
        } else {
            gutter
        };

        div()
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .when(stack_split, |d| d.flex_col())
            .when(!stack_split, |d| d.flex_row())
            .when(cx.theme().background.alpha >= 0.999 && !self.has_wallpaper() && !personal, |d| {
                d.bg(cx.theme().background)
            })
            .items_stretch()
            .when(split_peer.is_some(), |row| row.pt(ui_px(45.)))
            .when_some(split_peer, |row, peer| {
                row.child(self.render_split_companion_pane(peer, cx))
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .h_full()
                    .when(split_peer.is_some(), |col| {
                        let pal = crate::theme::current_palette();
                        let active_title = active
                            .map(|t| t.title.clone())
                            .unwrap_or_else(|| crate::i18n::t("Active chat", "Chat activo").into());
                        col.child(
                            h_flex()
                                .mx_2p5()
                                .mt_2()
                                .px_3()
                                .py_1p5()
                                .rounded(crate::theme::radius::control())
                                .border_1()
                                .border_color(pal.hairline)
                                .bg(pal.glass_card_bg())
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .truncate()
                                        .child(format!(
                                            "{} · {active_title}",
                                            crate::i18n::t("Pane 2 (Active)", "Ventana 2 (Activa)")
                                        )),
                                ),
                        )
                    })
                    .child({
                        let pal = crate::theme::current_palette();
                        let chat_translucent = pal.glass
                            && !pal.high_contrast
                            && !self.applied_glass_fullscreen.unwrap_or(false);
                        let bg_opaque = gpui::Hsla { alpha: 1.0, ..cx.theme().background };
                        let has_turns = active.is_some_and(|thread| !thread.turns.is_empty());
                        let scrolled_up = has_turns && self.chat_is_scrolled_up();
                        let (bottom_fade_h, bottom_fade_alpha) =
                            self.chat_bottom_fade_params(chat_translucent, scrolled_up, cx);

                        let animate_dock_settle = !cx.reduce_motion() && self.window_active && has_turns
                            && active.is_some_and(|thread| thread.turns.len() <= 2)
                            && self
                                .composer_dock_anim_at
                                .is_some_and(|t| t.elapsed() < Duration::from_millis(270));
                        let anim_seq = self.composer_dock_anim_seq;
                        let active_tasks_tid = active
                            .filter(|t| !t.is_assistant_bot)
                            .map(|t| t.id)
                            .filter(|&tid| {
                                let (_, tot) = self.chat_todo_counts(tid);
                                (tot > 0 && !self.chat_tasks_collapsed.contains(&tid))
                                    || self.chat_tasks_force_open.contains(&tid)
                            });

                        div()
                            .relative()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .overflow_hidden()
                            .when_some(
                                active.filter(|th| personal && !th.turns.is_empty()),
                                |col, thread| {
                                    let top_pad = if split_peer.is_some() {
                                        6.
                                    } else if chat_area_width < 520. {
                                        44.
                                    } else {
                                        16.
                                    };
                                    col.child(
                                        div()
                                            .relative()
                                            .w_full()
                                            .flex_shrink_0()
                                            .child(self.render_assistant_open_header(
                                                thread,
                                                chat_area_width < 520.,
                                                top_pad,
                                                animate_dock_settle,
                                                anim_seq,
                                                cx,
                                            )),
                                    )
                                },
                            )
                            .when_some(active_tasks_tid, |col, tid| {
                                col.child(self.render_active_chat_tasks_bar(
                                    tid,
                                    left_gutter,
                                    gutter,
                                    split_peer.is_some(),
                                    cx,
                                ))
                            })
                            .child(if let Some(thread) = active.filter(|thread| !thread.turns.is_empty()) {
                                let scrolled_px = f32::from(
                                    self.chat_list_state.scroll_px_offset_for_scrollbar().y.abs(),
                                );
                                let scrim_alpha = assistant_feed_top_scrim_alpha(
                                    personal,
                                    scrolled_px,
                                    chat_translucent || self.has_wallpaper(),
                                );
                                let has_top_tasks_bar =
                                    active_tasks_tid.is_some() || thread.is_assistant_bot;
                                if animate_dock_settle {
                                    let pet_top_scrim = (scrim_alpha > 0.001)
                                        .then(|| chat_scrim(bg_opaque, scrim_alpha, 24., true));
                                    let feed = self.render_messages_feed(
                                        thread,
                                        left_gutter,
                                        gutter,
                                        has_top_tasks_bar,
                                        cx,
                                    );
                                    div()
                                        .relative()
                                        .size_full()
                                        .min_w_0()
                                        .min_h_0()
                                        .flex()
                                        .flex_col()
                                        .child(feed)
                                        .when_some(pet_top_scrim, |el, scrim| el.child(scrim))
                                        .with_spring(
                                            ("chat-first-feed-in", anim_seq),
                                            gpui::SpringAnimation::new(dock_settle_spring())
                                                .to(1.0_f32)
                                                .from(0.0_f32),
                                            |el, t| {
                                                let k = t.clamp(0.0, 1.0);
                                                el.opacity(k).relative().top(ui_px(6.0 * (1.0 - k)))
                                            },
                                        )
                                        .into_any_element()
                                } else if use_sub_islands {
                                    div()
                                        .relative()
                                        .flex_1()
                                        .w_full()
                                        .min_w_0()
                                        .min_h_0()
                                        .child(self.view_islands.chat_feed(
                                            view_islands::ChatFeedIslandProps {
                                                thread_id: Some(thread.id),
                                                left_gutter_bits: left_gutter.to_bits(),
                                                right_gutter_bits: gutter.to_bits(),
                                                has_top_tasks_bar,
                                                scrim_alpha_bits: scrim_alpha.to_bits(),
                                            },
                                            cx,
                                        ))
                                        .into_any_element()
                                } else {
                                    self.render_chat_feed_island(
                                        thread.id,
                                        left_gutter,
                                        gutter,
                                        has_top_tasks_bar,
                                        scrim_alpha,
                                        cx,
                                    )
                                }
                            } else {
                                // Empty Chat (regular AND Assistant Chat): cleanly centered both
                                // vertically & horizontally with scrollable overflow protection.
                                let composer_slot = self.render_composer_dock(true, false, chat_area_width, cx)
                                    .into_any_element();
                                div()
                                    .id("chat-welcome-scroll")
                                    .relative()
                                    .track_scroll(&self.welcome_scroll)
                                    .w_full()
                                    .flex_1()
                                    .min_w_0()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .overflow_x_hidden()
                                    .child(
                                        v_flex()
                                            .w_full()
                                            .min_w_0()
                                            .min_h_full()
                                            .items_center()
                                            .px(dock_px)
                                            .pt(ui_px(if chat_area_width < 520. { 48. } else { 56. }))
                                            .pb(ui_px(if chat_area_width < 520. { 24. } else { 40. }))
                                            .child(div().flex_1().min_h(ui_px(12.)))
                                            .child(
                                                v_flex()
                                                    .w_full()
                                                    .min_w_0()
                                                    .items_center()
                                                    .gap(if chat_area_width < 520. { ui_px(16.) } else { ui_px(22.) })
                                                    .child(if personal {
                                                        self.render_assistant_welcome_hero(chat_area_width, cx)
                                                    } else {
                                                        self.render_welcome_hero_header(chat_area_width, cx).into_any_element()
                                                    })
                                                    .child(composer_slot),
                                            )
                                            .child(div().flex_1().min_h(ui_px(20.))),
                                    )
                                    .into_any_element()
                            })
                            .when(!has_turns && self.split_thread.is_some(), |view| {
                                view.child(
                                    Scrollbar::vertical(&self.welcome_scroll)
                                        .id("welcome-scrollbar")
                                        .mode(ScrollbarMode::Hover),
                                )
                            })
                            .when(has_turns, |view| {
                                let dock_child: gpui::AnyElement =
                                    if use_sub_islands && !animate_dock_settle {
                                        div()
                                            .w_full()
                                            .min_w_0()
                                            .max_w(ui_px(780.))
                                            .child(self.view_islands.composer_dock(
                                                view_islands::ComposerDockIslandProps {
                                                    popup_below: false,
                                                    scrolled_up,
                                                    chat_area_w_bits: chat_area_width.to_bits(),
                                                },
                                                cx,
                                            ))
                                            .into_any_element()
                                    } else {
                                        self.render_composer_dock(
                                            false,
                                            scrolled_up,
                                            chat_area_width,
                                            cx,
                                        )
                                        .into_any_element()
                                    };
                                let dock = v_flex()
                                    .absolute()
                                    .left_0()
                                    .right_0()
                                    .bottom_0()
                                    .w_full()
                                    .min_w_0()
                                    .items_center()
                                    .px(dock_px)
                                    .pb(ui_px(8.))
                                    .pt_1p5()
                                    .child(dock_child);
                                let dock_el = if animate_dock_settle {
                                    dock.with_spring(
                                        ("composer-dock-settle", anim_seq),
                                        gpui::SpringAnimation::new(dock_settle_spring())
                                            .to(1.0_f32)
                                            .from(0.0_f32),
                                        |el, t| {
                                            let k = t.clamp(0.0, 1.0);
                                            let lift = (1.0 - k) * 18.0;
                                            el.bottom(ui_px(lift)).opacity(0.86 + 0.14 * k)
                                        },
                                    )
                                    .into_any_element()
                                } else {
                                    dock.into_any_element()
                                };
                                view.when(self.split_thread.is_some(), |view| {
                                    view.child(
                                        Scrollbar::vertical(&self.chat_list_state)
                                            .id("chat-scrollbar")
                                            .mode(ScrollbarMode::Hover),
                                    )
                                })
                                // Soft bottom scrim beneath the floating composer so scrolled chat
                                // content glides smoothly underneath instead of hard-clipping at the dock.
                                .when(bottom_fade_alpha > 0.001, |v| {
                                    v.child(
                                        chat_scrim(bg_opaque, bottom_fade_alpha, bottom_fade_h, false),
                                    )
                                })
                                .child(dock_el)
                            })
                    }),
            )
            .when_some(show_timeline, |row, thread| {
                self.timeline_ux.in_island.set(use_sub_islands);
                let timeline_el: gpui::AnyElement = if use_sub_islands {
                    self.view_islands.chat_timeline(
                        view_islands::ChatTimelineIslandProps {
                            thread_id: Some(thread.id),
                            rail_width_bits: rail_width.to_bits(),
                            viewport_height_bits: viewport_height.to_bits(),
                        },
                        cx,
                    )
                } else {
                    self.render_chat_timeline(thread, rail_width, viewport_height, cx)
                        .into_any_element()
                };
                row.child(
                    div()
                        .absolute()
                        .left(ui_px(8.))
                        .top(ui_px(56.))
                        .bottom(ui_px(56.))
                        .w(ui_px(rail_width))
                        .min_h_0()
                        .child(timeline_el),
                )
            })
            .into_any_element()
    }

    /// Shared bottom composer scrim height & max alpha so `main_chat` and the
    /// sidebar/right-panel outer gutters (`macos_glass` & fallback blur) stay 100% seamless.
    pub(in crate::app) fn chat_bottom_fade_params(
        &self,
        chat_translucent: bool,
        scrolled_up: bool,
        cx: &Context<Self>,
    ) -> (f32, f32) {
        let h = (self.bottom_dock_clearance_px(cx) * 0.72).clamp(96., 190.);
        let alpha = if chat_translucent || self.has_wallpaper() {
            if scrolled_up { 0.72 } else { 0.24 }
        } else {
            0.98
        };
        (h, alpha)
    }

    /// True only when the active conversation has scrollable overflow AND the user
    /// has scrolled up away from the bottom (so content passes underneath the composer).
    pub(in crate::app) fn chat_is_scrolled_up(&self) -> bool {
        let Some(thread) = self.active_thread_ref() else {
            return false;
        };
        if thread.turns.is_empty() {
            return false;
        }
        if self.chat_list_state.is_following_tail()
            || self.chat_list_state.is_scrolled_to_end().unwrap_or(false)
        {
            return false;
        }
        let max_y = self.chat_list_state.max_offset_for_scrollbar().y;
        if max_y <= px(8.) {
            return false;
        }
        let dist_from_bottom = max_y + self.chat_list_state.scroll_px_offset_for_scrollbar().y;
        dist_from_bottom > px(8.)
    }

    fn render_scroll_to_bottom_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active_palette = crate::theme::current_palette();
        let is_dark = active_palette.is_dark;
        let surface = scroll_arrow_surface(&active_palette, self.has_wallpaper());
        let icon_fg = crate::duotone_icons::glass_icon(&active_palette, cx.theme().foreground);

        h_flex()
            .w_full()
            .justify_center()
            .pb_2p5()
            .child(
                h_flex()
                    .id("chat-scroll-to-bottom-btn")
                    .relative()
                    .occlude()
                    .overflow_hidden()
                    .size(ui_px(34.))
                    .rounded_full()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .when_some(surface.blur_px, |d, radius| d.backdrop_blur(px(radius)))
                    .bg(surface.bg)
                    .border_1()
                    .border_color(surface.border)
                    .when(surface.show_shadow, |d| {
                        d.shadow(floating_card_shadow(is_dark, false))
                    })
                    .hover(move |s| s.bg(surface.hover_bg).border_color(surface.hover_border))
                    .tooltip(|window, cx| {
                        make_wrapped_tooltip(
                            crate::i18n::t(
                                "Scroll to bottom",
                                "Bajar al final de la conversación",
                            )
                            .into(),
                            window,
                            cx,
                        )
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.scroll_chat_to_bottom();
                        cx.notify();
                    }))
                    .when(surface.show_sheen, |btn| {
                        let top = if is_dark {
                            gpui::rgba(0xffffff14)
                        } else {
                            gpui::rgba(0xffffff38)
                        };
                        let clear = gpui::rgba(0x00000000);
                        btn.child(
                            div()
                                .absolute()
                                .inset(px(1.))
                                .rounded_full()
                                .bg(gpui::linear_gradient(
                                    180.,
                                    gpui::linear_color_stop(top, 0.0),
                                    gpui::linear_color_stop(clear, 0.58),
                                )),
                        )
                    })
                    .child(
                        Icon::new(LucideIconName::ArrowDown)
                            .size(ui_px(16.))
                            .text_color(icon_fg),
                    )
                    .with_spring(
                        "chat-scroll-to-bottom-in",
                        gpui::SpringAnimation::new(snappy_ui_spring())
                            .to(1.0_f32)
                            .from(0.0_f32),
                        |el, t| {
                            let k = t.clamp(0.0, 1.0);
                            el.opacity(k).mt(ui_px(10.0 * (1.0 - k)))
                        },
                    ),
            )
    }

    pub(in crate::app) fn render_composer_dock(
        &self,
        popup_below: bool,
        scrolled_up: bool,
        chat_area_w: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        v_flex()
            .w_full()
            .min_w_0()
            .max_w(ui_px(780.))
            .gap_0()
            .when(!popup_below && scrolled_up && self.autocomplete.is_none(), |dock| {
                dock.child(self.render_scroll_to_bottom_button(cx))
            })
            .when(!popup_below, |dock| {
                dock.when_some(self.render_autocomplete_popup(cx), |d, popup| {
                    d.child(div().w_full().pb_2().occlude().child(popup))
                })
            })
            .when_some(self.render_pending_approvals_banner(scrolled_up, cx), |dock, card| {
                dock.child(card)
            })
            .when_some(self.render_continuity(scrolled_up, cx), |dock, tray| {
                dock.child(tray)
            })
            .child(self.render_composer_card(scrolled_up, chat_area_w, cx))
            .when(popup_below, |dock| {
                dock.when_some(self.render_autocomplete_popup(cx), |d, popup| {
                    d.child(div().w_full().pt_2().occlude().child(popup))
                })
            })
    }

    pub(in crate::app) fn bottom_dock_clearance_px(&self, cx: &Context<Self>) -> f32 {
        let mut h = 144.0f32;
        if !self.draft_was_empty {
            let draft = self.prompt_input.read(cx).value();
            let extra_lines = draft.lines().count().saturating_sub(1).max(draft.len() / 96).min(5);
            h += (extra_lines as f32) * 20.0;
        }
        if self.live_voice.has_top_hud() {
            h += if self.live_voice.collapsed { 48.0 } else { 196.0 };
        }
        if !self.pinned_ai_keys.is_empty() {
            h += 32.0;
        }
        if !self.attachments.is_empty()
            || !self.code_quotes.is_empty()
            || self.voice_error.is_some()
            || self.attach_notice.is_some()
            || self.prompt_opt_notice.is_some()
        {
            h += 44.0;
        }
        let active_th = self.active_thread_ref();
        let active_tid_str = self.active_thread.map(|id| id.to_string());
        let live_procs = self
            .active_processes
            .iter()
            .filter(|p| p.thread_id == active_tid_str)
            .count();
        let live_timers = self
            .agent_timers
            .iter()
            .filter(|t| {
                active_tid_str.as_deref().is_some_and(|tid| t.thread_id == tid)
            })
            .count();
        h += ((live_procs + live_timers).min(4) as f32) * 34.0;
        if let Some(th) = active_th {
            if !th.queued_prompts.is_empty() {
                h += 48.0 + (th.queued_prompts.len().min(3) as f32) * 40.0;
            }
            if th.compact_pending
                || th.turns.last().is_some_and(|tu| tu.status_reason.as_deref() == Some("Interrumpido al apagarse"))
            {
                h += 38.0;
            }
        }
        if !self.pending_approvals.is_empty() {
            h += 124.0;
        }
        h.clamp(152.0, 520.0)
    }

    pub(in crate::app) fn sync_chat_list_state(&mut self) {
        let desired = self
            .active_thread
            .and_then(|tid| self.threads.iter().find(|t| t.id == tid))
            .map(|t| (t.id, t.turns.len()));
        let current_count = self.chat_list_state.item_count();
        match (self.chat_list_key, desired) {
            (Some((prev_tid, prev_len)), Some((tid, new_len)))
                if prev_tid == tid && prev_len == current_count =>
            {
                if new_len > prev_len {
                    self.chat_list_state
                        .splice(prev_len..prev_len, new_len - prev_len);
                    self.chat_list_key = Some((tid, new_len));
                } else if new_len < prev_len {
                    self.chat_list_state.splice(new_len..prev_len, 0);
                    self.chat_list_key = Some((tid, new_len));
                }
            }
            (_, Some((tid, new_len))) => {
                self.chat_list_state
                    .reset_with_uniform_height(new_len, ui_px(160.));
                self.chat_list_state.set_follow_mode(gpui::FollowMode::Tail);
                self.chat_list_key = Some((tid, new_len));
            }
            (Some(_), None) => {
                self.chat_list_state.reset(0);
                self.chat_list_key = None;
            }
            (None, None) => {
                if current_count != 0 {
                    self.chat_list_state.reset(0);
                }
            }
        }
    }

    pub(in crate::app) fn scroll_chat_to_bottom(&mut self) {
        self.sync_chat_list_state();
        self.chat_list_state.set_follow_mode(gpui::FollowMode::Tail);
        self.chat_list_state.scroll_to_end();
    }

    pub(in crate::app) fn jump_to_turn(&mut self, turn_ix: usize, cx: &mut Context<Self>) {
        let Some(thread_id) = self.active_thread else {
            return;
        };
        let Some(total_turns) = self
            .threads
            .iter()
            .find(|t| t.id == thread_id)
            .map(|t| t.turns.len())
        else {
            return;
        };
        if total_turns == 0 {
            return;
        }
        self.sync_chat_list_state();
        let target_ix = turn_ix.min(total_turns - 1);
        self.chat_list_state.scroll_to(gpui::ListOffset {
            item_ix: target_ix,
            offset_in_item: px(0.),
        });
        cx.notify();
    }

    /// Barra compacta de subtareas del chat activo (muestra varias tareas, progreso y
    /// desbloquea el botón «Completar chat» cuando todas las subtareas están completas).
    fn render_active_chat_tasks_bar(
        &self,
        tid: ThreadId,
        left_gutter: f32,
        right_gutter: f32,
        in_split: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let ok_col = cx.theme().primary;
        let row_hover = pal.row_hover;
        let tid_s = tid.to_string();
        let is_archived = self
            .threads
            .iter()
            .find(|t| t.id == tid)
            .is_some_and(|t| t.archived);

        let subtasks: Vec<orchestrator_runtime::workspace_state::TodoItem> = self
            .todos
            .iter()
            .filter(|i| i.thread_id.as_deref() == Some(tid_s.as_str()))
            .cloned()
            .collect();
        let total = subtasks.len();
        let done = subtasks.iter().filter(|i| i.completed).count();
        let all_done = total > 0 && done == total;
        let remaining = total.saturating_sub(done);

        h_flex()
            .w_full()
            .flex_shrink_0()
            .justify_center()
            .pl(ui_px(left_gutter))
            .pr(ui_px(right_gutter))
            .pt(ui_px(if in_split { 8. } else { 48. }))
            .pb(ui_px(6.))
            .child(
                v_flex()
                    .w_full()
                    .max_w(ui_px(780.))
                    .p_2p5()
                    .gap_2()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .border_1()
                    .border_color(if all_done && !is_archived {
                        ok_col.opacity(0.45)
                    } else {
                        gpui::rgb_to_hsla(pal.glass_border())
                    })
                    // Header row: title + progress + complete chat CTA + collapse
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Icon::empty()
                                            .data(todo_trash_modals::TODO_CHECK_ICON_SVG)
                                            .size(ui_px(13.))
                                            .text_color(if all_done { ok_col } else { muted }),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(crate::i18n::tr(
                                                lang,
                                                "Chat tasks",
                                                "Tareas del chat",
                                            )),
                                    )
                                    .when(total > 0, |row| {
                                        row.child(
                                            div()
                                                .px_1p5()
                                                .py(ui_px(0.5))
                                                .rounded_full()
                                                .bg(if all_done {
                                                    ok_col.opacity(0.16)
                                                } else {
                                                    gpui::rgb_to_hsla(pal.pill_active_bg)
                                                })
                                                .text_size(ui_px(10.))
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(if all_done { ok_col } else { muted })
                                                .child(format!("{done}/{total}")),
                                        )
                                    }),
                            )
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_1p5()
                                    .when(is_archived, |row| {
                                        row.child(
                                            div()
                                                .px_2()
                                                .py(ui_px(1.5))
                                                .rounded_full()
                                                .bg(ok_col.opacity(0.14))
                                                .text_size(ui_px(10.))
                                                .text_color(ok_col)
                                                .child(crate::i18n::tr(
                                                    lang,
                                                    "Completed",
                                                    "Completado",
                                                )),
                                        )
                                        .child(
                                            Button::new("chat-tasks-reopen-btn")
                                                .xsmall()
                                                .ghost()
                                                .label(crate::i18n::tr(
                                                    lang,
                                                    "Reopen chat",
                                                    "Reabrir chat",
                                                ))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.reopen_chat_from_todos(tid, cx);
                                                })),
                                        )
                                    })
                                    .when(!is_archived && all_done, |row| {
                                        row.child(
                                            div()
                                                .id("chat-tasks-complete-chat-btn")
                                                .px_2p5()
                                                .py(ui_px(3.))
                                                .rounded_full()
                                                .bg(ok_col.opacity(0.20))
                                                .border_1()
                                                .border_color(ok_col.opacity(0.5))
                                                .text_size(ui_px(10.5))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(ok_col)
                                                .cursor_pointer()
                                                .hover(move |s| s.bg(ok_col.opacity(0.30)))
                                                .tooltip(move |w, cx| {
                                                    make_wrapped_tooltip(
                                                        crate::i18n::tr(
                                                            lang,
                                                            "All subtasks are done — archive this chat and return to project",
                                                            "Todas las subtareas listas — archivar este chat y volver al proyecto",
                                                        )
                                                        .to_string(),
                                                        w,
                                                        cx,
                                                    )
                                                })
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.complete_chat_from_todos(tid, window, cx);
                                                }))
                                                .child(
                                                    h_flex()
                                                        .items_center()
                                                        .gap_1()
                                                        .child(
                                                            Icon::new(LucideIconName::Check)
                                                                .size(ui_px(10.5))
                                                                .text_color(ok_col),
                                                        )
                                                        .child(crate::i18n::tr(
                                                            lang,
                                                            "Complete chat",
                                                            "Completar chat",
                                                        )),
                                                ),
                                        )
                                    })
                                    .when(!is_archived && total > 0 && !all_done, |row| {
                                        row.child(
                                            div()
                                                .text_size(ui_px(10.))
                                                .text_color(muted)
                                                .child(if lang == crate::i18n::UiLanguage::En {
                                                    format!("{remaining} left to complete chat")
                                                } else {
                                                    format!(
                                                        "Faltan {remaining} para completar el chat"
                                                    )
                                                }),
                                        )
                                    })
                                    .child(
                                        Button::new("chat-tasks-collapse-btn")
                                            .xsmall()
                                            .ghost()
                                            .icon(LucideIconName::ChevronUp)
                                            .tooltip(crate::i18n::tr(
                                                lang,
                                                "Hide tasks bar",
                                                "Ocultar barra de tareas",
                                            ))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.chat_tasks_collapsed.insert(tid);
                                                this.chat_tasks_force_open.remove(&tid);
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    )
                    // Subtasks list
                    .when(!subtasks.is_empty(), |col| {
                        col.child(
                            v_flex()
                                .id("chat-tasks-list-scroll")
                                .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                                .w_full()
                                .max_h(ui_px(156.))
                                .overflow_y_scroll()
                                .gap(ui_px(2.))
                                .children(subtasks.into_iter().enumerate().map(|(ix, sub)| {
                                    let id_toggle = sub.id.clone();
                                    let id_del = sub.id.clone();
                                    let completed = sub.completed;
                                    h_flex()
                                        .id(("chat-subtask-row", ix))
                                        .child(crate::pet_surfaces::edge(("chat-subtask-row", ix)))
                                        .w_full()
                                        .px_1p5()
                                        .py(ui_px(3.))
                                        .rounded(crate::theme::radius::compact())
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .hover(move |s| s.bg(row_hover))
                                        .child(
                                            h_flex()
                                                .id(("chat-subtask-toggle", ix))
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap_2()
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.toggle_todo_completed(&id_toggle, cx);
                                                }))
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .size(ui_px(15.))
                                                        .rounded(crate::theme::radius::compact())
                                                        .border_1()
                                                        .border_color(if completed {
                                                            ok_col
                                                        } else {
                                                            muted
                                                        })
                                                        .bg(if completed {
                                                            ok_col.opacity(0.22)
                                                        } else {
                                                            gpui::hsla(0.0, 0.0, 0.0, 0.0)
                                                        })
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .when(completed, |b| {
                                                            b.child(
                                                                Icon::new(LucideIconName::Check)
                                                                    .size(ui_px(10.))
                                                                    .text_color(ok_col),
                                                            )
                                                        }),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_xs()
                                                        .text_color(if completed {
                                                            gpui::Hsla { alpha: 0.55, ..fg }
                                                        } else {
                                                            fg
                                                        })
                                                        .when(completed, |d| d.line_through())
                                                        .child(sub.title),
                                                ),
                                        )
                                        .child(
                                            Button::new(("chat-subtask-del", ix))
                                                .xsmall()
                                                .ghost()
                                                .icon(LucideIconName::Close)
                                                .tooltip(crate::i18n::tr(
                                                    lang,
                                                    "Delete subtask",
                                                    "Eliminar subtarea",
                                                ))
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.confirm_todo_delete(&id_del, window, cx);
                                                })),
                                        )
                                })),
                        )
                    })
                    // Inline add subtask bar
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        Input::new(&self.chat_todo_input)
                                            .small()
                                            .bg(gpui::transparent_black()),
                                    ),
                            )
                            .child(
                                Button::new("chat-subtask-add-btn")
                                    .xsmall()
                                    .outline()
                                    .icon(LucideIconName::Plus)
                                    .label(crate::i18n::tr(lang, "Add", "Añadir"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.add_todo_for_active_chat(window, cx);
                                    })),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod scrim_tests {
    use super::{assistant_feed_top_scrim_alpha, scroll_arrow_surface};
    use crate::app::AgentCockpitApp;
    use crate::theme::{ActivePalette, DEFAULT_GLASS_OPACITY_PCT, ThemePreset};

    #[test]
    fn assistant_feed_never_paints_opaque_top_scrim_over_pet_aura() {
        assert_eq!(assistant_feed_top_scrim_alpha(false, 80.0, false), 0.0);
        assert_eq!(assistant_feed_top_scrim_alpha(true, 0.0, false), 0.0);
        assert_eq!(assistant_feed_top_scrim_alpha(true, 80.0, true), 0.0);
        assert_eq!(assistant_feed_top_scrim_alpha(true, 80.0, false), 0.0);
    }

    #[test]
    fn assistant_aura_center_tracks_chat_column_between_docked_panels() {
        assert!((AgentCockpitApp::assistant_aura_center_x_frac(1600.0, 0.0, 0.0) - 0.50).abs() < 1e-4);
        assert!((AgentCockpitApp::assistant_aura_center_x_frac(1600.0, 280.0, 0.0) - 0.5875).abs() < 1e-4);
        assert!((AgentCockpitApp::assistant_aura_center_x_frac(1600.0, 280.0, 380.0) - 0.46875).abs() < 1e-4);
        assert!((AgentCockpitApp::assistant_aura_center_x_frac(1600.0, 0.0, 380.0) - 0.38125).abs() < 1e-4);
        assert!((AgentCockpitApp::assistant_aura_center_x_frac(0.0, 280.0, 0.0) - 0.50).abs() < 1e-4);
    }

    #[test]
    fn scroll_arrow_surface_uses_frosted_glass_blur_and_respects_high_contrast() {
        let glass_dark = ActivePalette::from_preset_full(
            ThemePreset::CockpitGraphite,
            false,
            false,
            true,
            DEFAULT_GLASS_OPACITY_PCT,
        );
        let s_glass = scroll_arrow_surface(&glass_dark, false);
        assert_eq!(s_glass.blur_px, Some(18.0));
        assert!(s_glass.show_sheen && s_glass.show_shadow);
        assert!(s_glass.bg.alpha < glass_dark.glass_composer_scrolled_bg().alpha);
        assert_eq!(s_glass.border, glass_dark.glass_composer_border());

        let solid_dark = ActivePalette::from_preset_full(
            ThemePreset::CockpitGraphite,
            false,
            false,
            false,
            DEFAULT_GLASS_OPACITY_PCT,
        );
        let s_solid = scroll_arrow_surface(&solid_dark, false);
        assert_eq!(s_solid.blur_px, Some(14.0));
        assert!(s_solid.bg.alpha < 0.90);

        let hc = ActivePalette::from_preset_opts(ThemePreset::CockpitGraphite, false, true);
        let s_hc = scroll_arrow_surface(&hc, true);
        assert_eq!(s_hc.blur_px, None);
        assert!(!s_hc.show_sheen && !s_hc.show_shadow);
        assert!((s_hc.bg.alpha - 1.0).abs() < 1e-4);
    }
}
