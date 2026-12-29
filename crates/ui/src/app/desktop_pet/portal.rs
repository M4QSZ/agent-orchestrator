//! Registry and parabolic flight physics for animated transitions between a
//! pet's circular chat nest and its floating desktop window.

use super::native;
use crate::app::ThreadId;
use gpui::{AnyWindowHandle, App, AppContext as _, Bounds, DisplayId, Global, Pixels, Window, point, px, size};
use std::collections::HashMap;
use std::f32::consts::PI;
use std::time::{Duration, Instant};

pub(super) const NEST_LAUNCH_MS: u64 = 290;
pub(super) const NEST_ARRIVE_MS: u64 = 430;
pub(super) const NEST_RETURN_MAX_MS: u64 = 2000;
const FLIGHT_LAUNCH_MS: u64 = 420;
const FLIGHT_VANISH_MS: u64 = 240;

#[derive(Clone, Copy)]
struct NestSpot {
    window: AnyWindowHandle,
    local: Bounds<Pixels>,
    updated_at: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NestAnim {
    Launching { started: Instant, seq: u64 },
    Returning { started: Instant, seq: u64 },
    Arriving { started: Instant, seq: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NestPhase {
    Docked,
    Launching(u64),
    Out,
    Returning(u64),
    Arriving(u64),
}

#[derive(Default)]
struct PortalRegistry {
    nests: HashMap<u64, NestSpot>,
    anims: HashMap<u64, NestAnim>,
    seq: u64,
}

impl Global for PortalRegistry {}

impl PortalRegistry {
    fn next_seq(&mut self) -> u64 {
        self.seq = self.seq.wrapping_add(1).max(1);
        self.seq
    }
}

pub(super) fn record_nest(profile: u64, window: AnyWindowHandle, local: Bounds<Pixels>, cx: &mut App) {
    let reg = cx.default_global::<PortalRegistry>();
    reg.nests.insert(profile, NestSpot { window, local, updated_at: Instant::now() });
}

/// Resolves the pet's visible chat nest in display-local coordinates while holding `&Window`.
pub(super) fn nest_rect_in_window(
    profile: u64,
    main_window: &Window,
    cx: &App,
) -> Option<(DisplayId, Bounds<Pixels>)> {
    let spot = cx.try_global::<PortalRegistry>()?.nests.get(&profile).copied()?;
    if spot.window != main_window.window_handle()
        || spot.updated_at.elapsed() > Duration::from_secs(3)
        || !main_window.is_visible()
    {
        return None;
    }
    let display = main_window.display(cx)?.id();
    let origin = main_window.bounds().origin + spot.local.origin;
    Some((display, Bounds::new(origin, spot.local.size)))
}

/// Resolves the pet's visible chat nest from the desktop pet's separate window.
pub(super) fn nest_rect_from_pet(
    profile: u64,
    main: AnyWindowHandle,
    cx: &mut App,
) -> Option<(DisplayId, Bounds<Pixels>)> {
    let spot = cx.try_global::<PortalRegistry>()?.nests.get(&profile).copied()?;
    if spot.window != main || spot.updated_at.elapsed() > Duration::from_secs(3) {
        return None;
    }
    cx.update_window(main, |_, main_w, cx| {
        if !main_w.is_visible() {
            return None;
        }
        let display = main_w.display(cx)?.id();
        let origin = main_w.bounds().origin + spot.local.origin;
        Some((display, Bounds::new(origin, spot.local.size)))
    })
    .ok()
    .flatten()
}

pub(super) fn begin_launch(profile: u64, cx: &mut App) {
    let reg = cx.default_global::<PortalRegistry>();
    let seq = reg.next_seq();
    reg.anims.insert(profile, NestAnim::Launching { started: Instant::now(), seq });
    schedule_anim_clear(cx, profile, seq, Duration::from_millis(NEST_LAUNCH_MS + 30));
    cx.refresh_windows();
}

pub(super) fn begin_return(profile: u64, cx: &mut App) {
    let reg = cx.default_global::<PortalRegistry>();
    let seq = reg.next_seq();
    reg.anims.insert(profile, NestAnim::Returning { started: Instant::now(), seq });
    schedule_anim_clear(cx, profile, seq, Duration::from_millis(NEST_RETURN_MAX_MS));
    cx.refresh_windows();
}

pub(super) fn mark_arrived(profile: u64, cx: &mut App) {
    let reg = cx.default_global::<PortalRegistry>();
    let seq = reg.next_seq();
    reg.anims.insert(profile, NestAnim::Arriving { started: Instant::now(), seq });
    schedule_anim_clear(cx, profile, seq, Duration::from_millis(NEST_ARRIVE_MS + 30));
    cx.refresh_windows();
}

pub(super) fn clear_anim(profile: u64, cx: &mut App) {
    if cx.has_global::<PortalRegistry>() {
        cx.global_mut::<PortalRegistry>().anims.remove(&profile);
    }
}

fn schedule_anim_clear(cx: &mut App, profile: u64, seq: u64, delay: Duration) {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(delay).await;
        let _ = cx.update(|cx| {
            if cx.has_global::<PortalRegistry>() {
                let reg = cx.global_mut::<PortalRegistry>();
                let matches_seq = matches!(
                    reg.anims.get(&profile).copied(),
                    Some(
                        NestAnim::Launching { seq: s, .. }
                            | NestAnim::Returning { seq: s, .. }
                            | NestAnim::Arriving { seq: s, .. }
                    ) if s == seq
                );
                if matches_seq {
                    reg.anims.remove(&profile);
                }
            }
            cx.refresh_windows();
        });
    })
    .detach();
}

pub(super) fn nest_phase(profile: u64, is_out: bool, reduced: bool, cx: &App) -> NestPhase {
    if reduced {
        return if is_out { NestPhase::Out } else { NestPhase::Docked };
    }
    if let Some(anim) = cx.try_global::<PortalRegistry>().and_then(|r| r.anims.get(&profile).copied()) {
        match anim {
            NestAnim::Launching { started, seq } if started.elapsed() < Duration::from_millis(NEST_LAUNCH_MS) => {
                return NestPhase::Launching(seq);
            }
            NestAnim::Returning { started, seq } if is_out && started.elapsed() < Duration::from_millis(NEST_RETURN_MAX_MS) => {
                return NestPhase::Returning(seq);
            }
            NestAnim::Arriving { started, seq } if !is_out && started.elapsed() < Duration::from_millis(NEST_ARRIVE_MS) => {
                return NestPhase::Arriving(seq);
            }
            _ => {}
        }
    }
    if is_out { NestPhase::Out } else { NestPhase::Docked }
}

/// Computes the desktop landing spot when hopping out of a chat nest.
pub(super) fn launch_target(nest: Bounds<Pixels>, area: Bounds<Pixels>, side: Pixels) -> Bounds<Pixels> {
    let center = nest.center();
    let room_right = (area.right() - center.x).as_f32();
    let room_left = (center.x - area.left()).as_f32();
    let dir = if room_right >= 190. || room_right >= room_left { 1.0 } else { -1.0 };
    let target_center = point(center.x + px(dir * 168.), center.y + px(68.));
    let raw = Bounds::centered_at(target_center, size(side, side));
    super::stage::clamp_inside(raw, area)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FlightKind {
    Launch,
    Return { profile: u64, thread: ThreadId },
}

#[derive(Clone, Copy, Debug)]
pub(super) struct FlightSample {
    pub rect: Bounds<Pixels>,
    pub scale: f32,
    pub opacity: f32,
    pub pose: &'static str,
    pub done: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct StageFlight {
    pub kind: FlightKind,
    pub global: bool,
    from: Bounds<Pixels>,
    to: Bounds<Pixels>,
    arc_h: f32,
    started: Instant,
    duration: Duration,
    in_place_vanish: bool,
}

impl StageFlight {
    pub(super) fn launch(from: Bounds<Pixels>, to: Bounds<Pixels>, global: bool, scale_factor: f32) -> Self {
        let dist = ((to.center().x - from.center().x).as_f32()).hypot((to.center().y - from.center().y).as_f32());
        let arc_h = (dist * 0.34).clamp(48. * scale_factor, 110. * scale_factor);
        Self {
            kind: FlightKind::Launch,
            global,
            from,
            to,
            arc_h,
            started: Instant::now(),
            duration: Duration::from_millis(FLIGHT_LAUNCH_MS),
            in_place_vanish: false,
        }
    }

    pub(super) fn return_to(
        profile: u64,
        thread: ThreadId,
        from: Bounds<Pixels>,
        to: Bounds<Pixels>,
        global: bool,
        scale_factor: f32,
    ) -> Self {
        let dist = ((to.center().x - from.center().x).as_f32()).hypot((to.center().y - from.center().y).as_f32());
        let logical_dist = dist / scale_factor.max(0.5);
        let ms = (310. + logical_dist * 0.16).clamp(320., 460.) as u64;
        let arc_h = (logical_dist * 0.28).clamp(46., 128.) * scale_factor;
        Self {
            kind: FlightKind::Return { profile, thread },
            global,
            from,
            to,
            arc_h,
            started: Instant::now(),
            duration: Duration::from_millis(ms),
            in_place_vanish: false,
        }
    }

    pub(super) fn return_vanish(profile: u64, thread: ThreadId, from: Bounds<Pixels>, global: bool, scale_factor: f32) -> Self {
        Self {
            kind: FlightKind::Return { profile, thread },
            global,
            from,
            to: from,
            arc_h: 42. * scale_factor,
            started: Instant::now(),
            duration: Duration::from_millis(FLIGHT_VANISH_MS),
            in_place_vanish: true,
        }
    }

    pub(super) fn is_returning(&self) -> bool {
        matches!(self.kind, FlightKind::Return { .. })
    }

    pub(super) fn going_right(&self) -> bool {
        self.to.center().x >= self.from.center().x
    }

    pub(super) fn sample_at(&self, now: Instant) -> FlightSample {
        let t = (now.saturating_duration_since(self.started).as_secs_f32()
            / self.duration.as_secs_f32().max(0.001))
        .clamp(0.0, 1.0);
        let pose = if self.going_right() { "hop-sync" } else { "hop-sync-left" };
        match self.kind {
            FlightKind::Launch => {
                let e = 1.0 - (1.0 - t).powi(3);
                let x = self.from.origin.x + (self.to.origin.x - self.from.origin.x) * e;
                let y = self.from.origin.y + (self.to.origin.y - self.from.origin.y) * e
                    - px(4.0 * t * (1.0 - t) * self.arc_h);
                let scale = (0.56 + 0.44 * e + 0.08 * (PI * t).sin()).clamp(0.45, 1.08);
                let opacity = (0.30 + (t / 0.22).min(1.0) * 0.70).clamp(0.0, 1.0);
                FlightSample { rect: Bounds::new(point(x, y), self.to.size), scale, opacity, pose, done: t >= 1.0 }
            }
            FlightKind::Return { .. } if self.in_place_vanish => {
                let e = t * t * (3.0 - 2.0 * t);
                let y = self.from.origin.y - px(4.0 * t * (1.0 - t) * self.arc_h);
                FlightSample {
                    rect: Bounds::new(point(self.from.origin.x, y), self.from.size),
                    scale: (1.0 - 0.68 * e).clamp(0.28, 1.0),
                    opacity: (1.0 - e).clamp(0.0, 1.0),
                    pose,
                    done: t >= 1.0,
                }
            }
            FlightKind::Return { .. } => {
                let e = if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 };
                let x = self.from.origin.x + (self.to.origin.x - self.from.origin.x) * e;
                let y = self.from.origin.y + (self.to.origin.y - self.from.origin.y) * e
                    - px(4.0 * t * (1.0 - t) * self.arc_h);
                let scale = (1.0 - 0.46 * e).clamp(0.50, 1.0);
                let fade = if t > 0.78 { ((t - 0.78) / 0.22).clamp(0.0, 1.0) } else { 0.0 };
                FlightSample {
                    rect: Bounds::new(point(x, y), self.from.size),
                    scale,
                    opacity: (1.0 - 0.72 * fade).clamp(0.25, 1.0),
                    pose,
                    done: t >= 1.0,
                }
            }
        }
    }
}

pub(super) fn place_flight(w: &mut Window, sample: &FlightSample, global: bool, cx: &App) {
    if global {
        native::place_global(w, sample.rect, cx);
    } else {
        native::place(w, sample.rect, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_flight_arcs_above_straight_line_and_lands_at_target() {
        let from = Bounds::new(point(px(300.), px(120.)), size(px(96.), px(96.)));
        let to = Bounds::new(point(px(480.), px(190.)), size(px(96.), px(96.)));
        let flight = StageFlight::launch(from, to, false, 1.0);
        let start = flight.sample_at(flight.started);
        let mid = flight.sample_at(flight.started + flight.duration / 2);
        let end = flight.sample_at(flight.started + flight.duration);
        assert!(!start.done && !mid.done && end.done);
        assert_eq!(start.rect.origin, from.origin);
        assert_eq!(end.rect.origin, to.origin);
        let linear_mid_y = (from.origin.y + to.origin.y) * 0.5;
        assert!(mid.rect.origin.y < linear_mid_y, "arc should rise upward");
        assert!(start.scale < 0.7 && end.scale >= 0.99);
        assert_eq!(mid.pose, "hop-sync");
    }

    #[test]
    fn return_flight_arcs_back_into_nest_and_shrinks_smoothly() {
        let from = Bounds::new(point(px(900.), px(620.)), size(px(96.), px(96.)));
        let to = Bounds::new(point(px(380.), px(110.)), size(px(96.), px(96.)));
        let flight = StageFlight::return_to(1, orchestrator_core::AgentId::new(), from, to, true, 1.0);
        let start = flight.sample_at(flight.started);
        let mid = flight.sample_at(flight.started + flight.duration / 2);
        let end = flight.sample_at(flight.started + flight.duration);
        assert!(flight.is_returning());
        assert_eq!(mid.pose, "hop-sync-left");
        assert!(start.scale > end.scale);
        assert!(end.opacity < 0.4);
        assert_eq!(end.rect.origin, to.origin);
        assert!(end.done);
    }

    #[test]
    fn vanish_return_hops_in_place_and_fades_to_zero() {
        let from = Bounds::new(point(px(500.), px(500.)), size(px(96.), px(96.)));
        let flight = StageFlight::return_vanish(1, orchestrator_core::AgentId::new(), from, false, 1.0);
        let mid = flight.sample_at(flight.started + flight.duration / 2);
        let end = flight.sample_at(flight.started + flight.duration);
        assert!(mid.rect.origin.y < from.origin.y);
        assert_eq!(end.opacity, 0.0);
        assert!(end.done);
    }

    #[test]
    fn launch_target_stays_inside_work_area_and_picks_open_side() {
        let area = Bounds::new(point(px(0.), px(0.)), size(px(1200.), px(800.)));
        let left_nest = Bounds::new(point(px(120.), px(80.)), size(px(80.), px(80.)));
        let target_r = launch_target(left_nest, area, px(96.));
        assert!(target_r.center().x > left_nest.center().x);

        let right_nest = Bounds::new(point(px(1080.), px(80.)), size(px(80.), px(80.)));
        let target_l = launch_target(right_nest, area, px(96.));
        assert!(target_l.center().x < right_nest.center().x);
    }
}
