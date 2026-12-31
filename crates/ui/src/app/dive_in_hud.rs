//! HUD flotante superior-centro exclusivo de Modo Dive In:
//! muestra arriba tu **mascota principal animada** (reactiva a voz/estado) y abajito un
//! **feed ascendente ultra limpio** donde sube lo que dices y lo que se despacha (sin caja de texto).

use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AppContext as _, ColorExt as _, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity,
    Window, canvas, div, px,
};
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use orchestrator_runtime::live_voice::LiveVoiceState;

use super::AgentCockpitApp;
use super::desktop_pet::{self, PetPlayback};
use super::live_voice_ui::{DiveFeedEntry, DiveFeedKind};
use crate::readability::ui_px;

pub(super) const HUD_WIDTH: f32 = 368.0;
pub(super) const HUD_HEIGHT: f32 = 212.0;
const PET_SIZE: f32 = 72.0;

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
                let keep = weak
                    .update_in(cx, |this, window, cx| {
                        desktop_pet::native::maintain(window);
                        let alive = this
                            .owner
                            .upgrade()
                            .is_some_and(|app| app.read(cx).live_voice.dive_in_active);
                        if !alive {
                            window.remove_window();
                        }
                        alive
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        });
        Self { owner, playback: PetPlayback::default(), hovered: false, _tick_task }
    }

    pub(super) fn choose_pet_action(
        state: LiveVoiceState,
        mic_active: bool,
        audio_level: f32,
        has_partial: bool,
        paused_or_confirm: bool,
    ) -> &'static str {
        if paused_or_confirm || state == LiveVoiceState::Error {
            "permission"
        } else if state == LiveVoiceState::ExecutingTool || state == LiveVoiceState::Connecting {
            "thinking"
        } else if !mic_active {
            "paused"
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
        let pal = crate::theme::current_palette();
        let primary = cx.theme().primary;
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;

        let pet_id = desktop_pet::effective_pet_id(&app.assistant_bots.primary);
        let state = app.live_voice.state;
        let mic_active = app.live_voice.mic_active;
        let audio_level = app.live_voice.audio_level;
        let partial = app.live_voice.input_partial.trim().to_string();
        let has_partial = !partial.is_empty();
        let feed: Vec<DiveFeedEntry> = app.live_voice.dive_feed.iter().cloned().collect();
        let pending_gate = orchestrator_runtime::pc_overlay::pending_confirmation();
        let ov_state = orchestrator_runtime::pc_overlay::load_state();
        let paused_or_confirm = pending_gate.is_some() || ov_state.paused_by_user || ov_state.aborted;

        let action = Self::choose_pet_action(state, mic_active, audio_level, !partial.is_empty(), paused_or_confirm);
        let pet_el = self.render_pet_canvas(&pet_id, action, pal.monochrome, cx.reduce_motion());

        let halo_alpha = if !mic_active || paused_or_confirm {
            0.08
        } else if !partial.is_empty() || audio_level > 0.08 {
            (0.18 + audio_level * 0.42).clamp(0.18, 0.62)
        } else {
            0.12
        };
        let halo_color = if paused_or_confirm {
            gpui::rgb_to_hsla(pal.warn)
        } else if state == LiveVoiceState::Error {
            gpui::rgb_to_hsla(pal.err)
        } else {
            primary
        };
        let halo_expand = if mic_active && !paused_or_confirm { (audio_level * 10.0).clamp(0.0, 10.0) } else { 0.0 };

        let pill_bg = if is_dark { gpui::rgba(0x111217d8) } else { gpui::rgba(0xfafafce6) };
        let pill_border = if is_dark { gpui::rgba(0xffffff22) } else { gpui::rgba(0x1112171e) };
        let ctrl_bg = if is_dark { gpui::rgba(0x181a21e6) } else { gpui::rgba(0xffffffeb) };

        let visible_feed: Vec<&DiveFeedEntry> = feed.iter().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect();
        let feed_len = visible_feed.len();
        let hovered = self.hovered;
        let (owner_mic, owner_stop, owner_resume) = (self.owner.clone(), self.owner.clone(), self.owner.clone());

        v_flex()
            .id("dive-in-pet-hud-root")
            .w_full()
            .h_full()
            .items_center()
            .justify_start()
            .pt(px(2.))
            .gap(px(4.))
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
                    .child(hud_circle_btn("dive-hud-mic", ctrl_bg, pill_border, if hovered || !mic_active { 0.94 } else { 0.0 }, if mic_active { primary } else { muted }, if mic_active { "🎙" } else { "🔇" })
                        .on_click(move |_, _, cx| {
                            if let Some(app) = owner_mic.upgrade() {
                                app.update(cx, |this, cx| this.toggle_live_voice_mic(cx));
                            }
                        }))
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
                                    .bg(halo_color.opacity(halo_alpha * 0.45))
                                    .border_1()
                                    .border_color(halo_color.opacity(halo_alpha)),
                            )
                            .child(pet_el),
                    )
                    .child(hud_circle_btn("dive-hud-close", ctrl_bg, pill_border, if hovered { 0.94 } else { 0.0 }, muted, "✕")
                        .on_click(move |_, _, cx| {
                            if let Some(app) = owner_stop.upgrade() {
                                app.update(cx, |this, cx| this.stop_live_voice(cx));
                            }
                        })),
            )
            .child(
                v_flex()
                    .w(ui_px(HUD_WIDTH - 20.0))
                    .items_center()
                    .gap(px(3.))
                    .children(visible_feed.into_iter().enumerate().map(|(ix, entry)| {
                        let depth = feed_len.saturating_sub(1).saturating_sub(ix);
                        let op = match depth {
                            0 if !has_partial => 0.96,
                            0 => 0.78,
                            1 => 0.56,
                            _ => 0.36,
                        };
                        let (prefix, col) = match entry.kind {
                            DiveFeedKind::UserSpeech => ("", fg),
                            DiveFeedKind::Dispatched => ("→ ", primary),
                            DiveFeedKind::Status => ("· ", muted),
                            DiveFeedKind::Error => ("! ", gpui::rgb_to_hsla(pal.err)),
                        };
                        div()
                            .max_w_full()
                            .px(ui_px(10.))
                            .py(ui_px(3.5))
                            .rounded_full()
                            .bg(pill_bg)
                            .border_1()
                            .border_color(pill_border)
                            .opacity(op)
                            .truncate()
                            .text_size(ui_px(11.5))
                            .line_height(ui_px(15.5))
                            .text_color(col)
                            .child(format!("{prefix}{}", entry.text))
                    }))
                    .when(has_partial, |col| {
                        col.child(
                            h_flex()
                                .max_w_full()
                                .px(ui_px(11.))
                                .py(ui_px(4.))
                                .gap(ui_px(6.))
                                .items_center()
                                .rounded_full()
                                .bg(pill_bg)
                                .border_1()
                                .border_color(primary.opacity(0.45))
                                .child(div().size(ui_px(6.)).rounded_full().bg(primary))
                                .child(div().min_w_0().truncate().text_size(ui_px(12.)).font_weight(gpui::FontWeight::MEDIUM).text_color(fg).child(partial.clone())),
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
                        col.child(div().px(ui_px(10.)).py(ui_px(3.)).rounded_full().bg(pill_bg).border_1().border_color(pill_border).opacity(0.76).text_size(ui_px(11.)).text_color(muted).child(hint))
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
                        .bg(pill_bg)
                        .border_1()
                        .border_color(gpui::rgb_to_hsla(pal.warn).opacity(0.55))
                        .child(div().max_w(ui_px(170.)).truncate().text_size(ui_px(11.)).text_color(fg).child(gate.summary))
                        .child(Button::new("dive-hud-approve").xsmall().primary().label(crate::i18n::tr(lang, "Approve", "Aprobar")).on_click(|_, _, _| { orchestrator_runtime::pc_overlay::approve_pending_confirmation(); }))
                        .child(Button::new("dive-hud-deny").xsmall().ghost().label(crate::i18n::tr(lang, "Deny", "No")).on_click(|_, _, _| { orchestrator_runtime::pc_overlay::deny_pending_confirmation(); })),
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
                            .bg(pill_bg)
                            .border_1()
                            .border_color(gpui::rgb_to_hsla(pal.warn).opacity(0.5))
                            .child(div().text_size(ui_px(11.)).text_color(fg).child(crate::i18n::tr(lang, "Paused", "Pausado")))
                            .child(Button::new("dive-hud-resume").xsmall().primary().label(crate::i18n::tr(lang, "Resume", "Reanudar")).on_click(move |_, _, cx| {
                                if let Some(app) = owner_resume.upgrade() {
                                    app.update(cx, |this, cx| this.resume_dive_in_after_pause(cx));
                                }
                            })),
                    )
                },
            )
            .into_any_element()
    }
}

fn hud_circle_btn(
    id: &'static str,
    bg: gpui::Rgba,
    border: gpui::Rgba,
    opacity: f32,
    fg: gpui::Hsla,
    glyph: &'static str,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .size(ui_px(24.))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .opacity(opacity)
        .text_size(ui_px(11.))
        .text_color(fg)
        .child(glyph)
}
