//! HUD flotante superior-centro exclusivo de **Modo Dive In** (estilo Cockpit pulido):
//! mascota principal animada arriba con halo reactivo al audio y pills traslúcidas ascendentes abajo.

use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AppContext as _, ColorExt as _, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity,
    Window, canvas, div, px,
};
use gpui_kit::assets::IconName as LucideIconName;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use orchestrator_runtime::live_voice::LiveVoiceState;

use super::AgentCockpitApp;
use super::desktop_pet::{self, PetPlayback};
use super::dive_in_hud_window::hud_icon_btn;
use super::dive_in_ui::{DiveFeedEntry, DiveFeedKind};
use super::ui_primitives::floating_palette;
use crate::readability::ui_px;

pub(super) const HUD_WIDTH: f32 = 420.0;
pub(super) const HUD_HEIGHT: f32 = 304.0;
const PET_SIZE: f32 = 70.0;

pub(super) struct DiveInHudView {
    owner: WeakEntity<AgentCockpitApp>,
    playback: PetPlayback,
    hovered: bool,
    _tick_task: Task<()>,
}

impl DiveInHudView {
    pub(super) fn new(
        owner: WeakEntity<AgentCockpitApp>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let _tick_task = cx.spawn_in(window, async move |weak, cx| {
            loop {
                let delay = weak
                    .update(cx, |this, cx| {
                        this.playback.tick();
                        cx.notify();
                        this.playback
                            .frame_delay()
                            .map(|d| d.clamp(Duration::from_millis(33), Duration::from_millis(180)))
                            .unwrap_or(Duration::from_millis(140))
                    })
                    .unwrap_or(Duration::from_millis(200));
                cx.background_executor().timer(delay).await;
                let alive = weak
                    .read_with(cx, |this, cx| {
                        this.owner
                            .upgrade()
                            .is_some_and(|app| app.read(cx).dive_in.is_hud_alive())
                    })
                    .unwrap_or(false);
                if !alive {
                    let _ = cx.update(|window, _| window.remove_window());
                    break;
                }
                let _ = cx.update(|window, _| desktop_pet::native::maintain(window));
            }
        });
        Self { owner, playback: PetPlayback::default(), hovered: false, _tick_task }
    }

    pub(super) fn look_action_for_cursor(
        cursor_x: i32,
        cursor_y: i32,
        hud_center_x: f32,
        hud_center_y: f32,
    ) -> &'static str {
        const LOOKS: [&str; 16] = [
            "look-0", "look-1", "look-2", "look-3", "look-4", "look-5", "look-6", "look-7",
            "look-8", "look-9", "look-10", "look-11", "look-12", "look-13", "look-14", "look-15",
        ];
        let dx = cursor_x as f32 - hud_center_x;
        let dy = cursor_y as f32 - hud_center_y;
        if dx.hypot(dy) < 24.0 {
            return "look-7";
        }
        // Map screen-space angle (0 = east, +PI/2 = south) onto 16 compass slices.
        let mut deg = dy.atan2(dx).to_degrees();
        if deg < 0.0 {
            deg += 360.0;
        }
        let idx = (((deg + 11.25) / 22.5).floor() as usize) % 16;
        LOOKS[idx]
    }

    pub(super) fn choose_pet_action(
        state: LiveVoiceState,
        mic_active: bool,
        audio_level: f32,
        has_partial: bool,
        paused_or_confirm: bool,
        ov_state: &orchestrator_runtime::pc_overlay::PcControlState,
        hud_center: (f32, f32),
    ) -> &'static str {
        if paused_or_confirm || state == LiveVoiceState::Error {
            "permission"
        } else if state == LiveVoiceState::ExecutingTool
            || state == LiveVoiceState::Connecting
            || ov_state.cursor_action == "thinking"
        {
            "thinking"
        } else if !mic_active {
            "paused"
        } else if ov_state.active
            && ov_state.cursor_visible
            && (ov_state.cursor_x != 0 || ov_state.cursor_y != 0)
            && !matches!(ov_state.cursor_action.as_str(), "" | "listening")
        {
            Self::look_action_for_cursor(ov_state.cursor_x, ov_state.cursor_y, hud_center.0, hud_center.1)
        } else if has_partial || audio_level > 0.10 {
            "look-7"
        } else {
            "idle"
        }
    }

    fn render_pet_canvas(&mut self, pet_id: &str, action: &'static str, mono: bool, reduced: bool) -> gpui::AnyElement {
        if let Some(img) = desktop_pet::pet_clip(pet_id, action, mono, true) {
            let frame = self.playback.show(&img, reduced);
            canvas(
                move |_, _, _| (),
                move |bounds, (), w, _| {
                    let _ = w.paint_image(bounds, bounds, Default::default(), 0., img.clone(), frame, false);
                },
            )
            .size(ui_px(PET_SIZE))
            .into_any_element()
        } else {
            div().size(ui_px(PET_SIZE)).into_any_element()
        }
    }
}

impl Render for DiveInHudView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(owner) = self.owner.upgrade() else {
            return div().into_any_element();
        };
        let app = owner.read(cx);
        let lang = app.ui_language;
        let is_dark = cx.theme().is_dark();
        let fpal = floating_palette(is_dark);
        let pal = crate::theme::current_palette();
        let primary = cx.theme().primary;
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let err_hsla = gpui::rgb_to_hsla(pal.err);
        let warn_hsla = gpui::rgb_to_hsla(pal.warn);

        let pet_id = desktop_pet::effective_pet_id(&app.assistant_bots.primary);
        let state = app.dive_in.state;
        let mic_active = app.dive_in.mic_active;
        let audio_level = app.dive_in.audio_level;
        let partial = app.dive_in.input_partial.trim().to_string();
        let has_partial = !partial.is_empty();
        let feed: Vec<DiveFeedEntry> = app.dive_in.feed.iter().cloned().collect();
        let pending_gate = orchestrator_runtime::pc_overlay::pending_confirmation();
        let ov_state = orchestrator_runtime::pc_overlay::load_state();
        let paused_or_confirm = pending_gate.is_some() || ov_state.paused_by_user || ov_state.aborted;

        let (sx, sy, sw, _sh) = orchestrator_runtime::pc_control::screen_bounds();
        let hud_center = (sx as f32 + sw as f32 * 0.5, sy as f32 + 48.0);
        let action = Self::choose_pet_action(
            state,
            mic_active,
            audio_level,
            has_partial,
            paused_or_confirm,
            &ov_state,
            hud_center,
        );
        let live_action_label = if ov_state.active
            && !ov_state.aborted
            && !ov_state.action_label.trim().is_empty()
            && !ov_state.action_label.starts_with("Dive In ·")
        {
            Some(ov_state.action_label.trim().to_string())
        } else {
            None
        };
        let pet_el = self.render_pet_canvas(&pet_id, action, pal.monochrome, cx.reduce_motion());

        let halo_alpha = if !mic_active || paused_or_confirm {
            0.10
        } else if has_partial || audio_level > 0.08 {
            (0.20 + audio_level * 0.42).clamp(0.20, 0.62)
        } else {
            0.14
        };
        let halo_color = if paused_or_confirm {
            warn_hsla
        } else if state == LiveVoiceState::Error {
            err_hsla
        } else {
            primary
        };
        let halo_expand = if mic_active && !paused_or_confirm {
            (audio_level * 10.0).clamp(0.0, 10.0)
        } else {
            0.0
        };

        let glass_bg = gpui::rgb_to_hsla(pal.glass_composer_bg());
        let glass_border = gpui::rgb_to_hsla(pal.glass_composer_border());
        let hover_bg = gpui::rgb_to_hsla(fpal.row_hover);
        let muted_bg = gpui::Hsla {
            alpha: if is_dark { 0.22 } else { 0.14 },
            ..err_hsla
        };
        let show_ctrls = self.hovered || !mic_active || state == LiveVoiceState::Error;

        let max_feed = if has_partial || live_action_label.is_some() || paused_or_confirm { 2 } else { 3 };
        let visible_feed: Vec<&DiveFeedEntry> =
            feed.iter().rev().take(max_feed).collect::<Vec<_>>().into_iter().rev().collect();
        let feed_len = visible_feed.len();
        let (owner_mic, owner_stop, owner_resume) = (self.owner.clone(), self.owner.clone(), self.owner.clone());

        v_flex()
            .id("dive-in-pet-hud-root")
            .w_full()
            .h_full()
            .items_center()
            .justify_start()
            .pt(px(4.))
            .gap(px(5.))
            .on_hover(cx.listener(|this, over, _, cx| {
                if this.hovered != *over {
                    this.hovered = *over;
                    cx.notify();
                }
            }))
            .child(
                h_flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .child(
                        hud_icon_btn(
                            "dive-hud-mic",
                            if mic_active { glass_bg } else { muted_bg },
                            if mic_active { glass_border } else { err_hsla.opacity(0.45) },
                            hover_bg,
                            if show_ctrls { 0.96 } else { 0.0 },
                            if mic_active { fg } else { err_hsla },
                            if mic_active { LucideIconName::Mic } else { LucideIconName::MicOff },
                        )
                        .on_click(move |_, _, cx| {
                            if let Some(app) = owner_mic.upgrade() {
                                app.update(cx, |this, cx| this.toggle_dive_in_mic(cx));
                            }
                        }),
                    )
                    .child(
                        div()
                            .relative()
                            .size(ui_px(PET_SIZE + 8.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .absolute()
                                    .size(ui_px(PET_SIZE - 6.0 + halo_expand))
                                    .rounded_full()
                                    .bg(halo_color.opacity(halo_alpha * 0.40))
                                    .border_1()
                                    .border_color(halo_color.opacity(halo_alpha)),
                            )
                            .child(pet_el),
                    )
                    .child(
                        hud_icon_btn(
                            "dive-hud-close",
                            glass_bg,
                            glass_border,
                            hover_bg,
                            if show_ctrls { 0.96 } else { 0.0 },
                            muted,
                            LucideIconName::Close,
                        )
                        .on_click(move |_, _, cx| {
                            if let Some(app) = owner_stop.upgrade() {
                                app.update(cx, |this, cx| this.stop_dive_in(cx));
                            }
                        }),
                    ),
            )
            .child(
                v_flex()
                    .w(ui_px(HUD_WIDTH - 20.0))
                    .pb(ui_px(8.))
                    .overflow_hidden()
                    .items_center()
                    .gap(px(4.))
                    .children(visible_feed.into_iter().enumerate().map(|(ix, entry)| {
                        let depth = feed_len.saturating_sub(1).saturating_sub(ix);
                        let is_latest = depth == 0;
                        let op = match depth {
                            0 if !has_partial => 0.96,
                            0 => 0.78,
                            1 => 0.56,
                            _ => 0.36,
                        };
                        let (prefix, col, bdr) = match entry.kind {
                            DiveFeedKind::UserSpeech => ("", fg, glass_border),
                            DiveFeedKind::Dispatched => ("→ ", primary, primary.opacity(0.32)),
                            DiveFeedKind::Status => ("· ", muted, glass_border),
                            DiveFeedKind::Error => ("", err_hsla, err_hsla.opacity(0.45)),
                        };
                        let limit = if is_latest { 210 } else { 64 };
                        let label = if entry.text.chars().count() > limit {
                            format!("{prefix}{}…", entry.text.chars().take(limit - 1).collect::<String>())
                        } else {
                            format!("{prefix}{}", entry.text)
                        };
                        let pill = div()
                            .max_w_full()
                            .px(ui_px(12.))
                            .py(ui_px(if is_latest { 5. } else { 3.5 }))
                            .bg(glass_bg)
                            .border_1()
                            .border_color(bdr)
                            .opacity(op)
                            .text_size(ui_px(11.5))
                            .line_height(ui_px(15.5))
                            .text_color(col)
                            .child(label);
                        if is_latest { pill.rounded(px(14.)).text_center().whitespace_normal() } else { pill.rounded_full().truncate() }
                    }))
                    .when_some(live_action_label, |col, act_lbl| {
                        col.child(
                            h_flex()
                                .max_w_full()
                                .px(ui_px(11.))
                                .py(ui_px(3.5))
                                .gap(ui_px(5.))
                                .items_center()
                                .rounded_full()
                                .bg(primary.opacity(if is_dark { 0.22 } else { 0.14 }))
                                .border_1()
                                .border_color(primary.opacity(0.45))
                                .child(div().size(ui_px(5.5)).rounded_full().bg(primary))
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(ui_px(11.))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(fg)
                                        .child(act_lbl),
                                ),
                        )
                    })
                    .when(has_partial, |col| {
                        col.child(
                            h_flex()
                                .max_w_full()
                                .px(ui_px(12.))
                                .py(ui_px(4.5))
                                .gap(ui_px(6.))
                                .items_center()
                                .rounded_full()
                                .bg(glass_bg)
                                .border_1()
                                .border_color(primary.opacity(0.48))
                                .child(div().size(ui_px(6.)).rounded_full().bg(primary))
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(ui_px(12.))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .child(partial.clone()),
                                ),
                        )
                    })
                    .when(feed_len == 0 && !has_partial && !paused_or_confirm, |col| {
                        let hint = if state == LiveVoiceState::Connecting {
                            crate::i18n::tr(lang, "Starting TinyASR…", "Iniciando TinyASR…")
                        } else if !mic_active {
                            crate::i18n::tr(lang, "Mic muted", "Mic silenciado")
                        } else {
                            crate::i18n::tr(lang, "Listening…", "Escuchando…")
                        };
                        col.child(
                            div()
                                .px(ui_px(11.))
                                .py(ui_px(3.5))
                                .rounded_full()
                                .bg(glass_bg)
                                .border_1()
                                .border_color(glass_border)
                                .opacity(0.84)
                                .text_size(ui_px(11.))
                                .text_color(muted)
                                .child(hint),
                        )
                    }),
            )
            .when_some(pending_gate, |col, gate| {
                col.child(
                    h_flex()
                        .mt(px(2.))
                        .px(ui_px(10.))
                        .py(ui_px(4.))
                        .gap(ui_px(6.))
                        .items_center()
                        .rounded_full()
                        .bg(glass_bg)
                        .border_1()
                        .border_color(warn_hsla.opacity(0.55))
                        .child(div().max_w(ui_px(170.)).truncate().text_size(ui_px(11.)).text_color(fg).child(gate.summary))
                        .child(
                            Button::new("dive-hud-approve")
                                .xsmall()
                                .primary()
                                .label(crate::i18n::tr(lang, "Approve", "Aprobar"))
                                .on_click(|_, _, _| {
                                    orchestrator_runtime::pc_overlay::approve_pending_confirmation();
                                }),
                        )
                        .child(
                            Button::new("dive-hud-deny")
                                .xsmall()
                                .ghost()
                                .label(crate::i18n::tr(lang, "Deny", "No"))
                                .on_click(|_, _, _| {
                                    orchestrator_runtime::pc_overlay::deny_pending_confirmation();
                                }),
                        ),
                )
            })
            .when(
                orchestrator_runtime::pc_overlay::pending_confirmation().is_none()
                    && (ov_state.paused_by_user || ov_state.aborted),
                |col| {
                    col.child(
                        h_flex()
                            .mt(px(2.))
                            .px(ui_px(10.))
                            .py(ui_px(3.5))
                            .gap(ui_px(6.))
                            .items_center()
                            .rounded_full()
                            .bg(glass_bg)
                            .border_1()
                            .border_color(warn_hsla.opacity(0.5))
                            .child(div().text_size(ui_px(11.)).text_color(fg).child(crate::i18n::tr(lang, "Paused", "Pausado")))
                            .child(
                                Button::new("dive-hud-resume")
                                    .xsmall()
                                    .primary()
                                    .label(crate::i18n::tr(lang, "Resume", "Reanudar"))
                                    .on_click(move |_, _, cx| {
                                        if let Some(app) = owner_resume.upgrade() {
                                            app.update(cx, |this, cx| this.resume_dive_in_after_pause(cx));
                                        }
                                    }),
                            ),
                    )
                },
            )
            .into_any_element()
    }
}
