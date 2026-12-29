//! A small transparent surface while idle. Only grow it while the user is chatting.
// cockpit-size: Floating desktop pet stage coordinates physics, layout anchoring, social greetings, and portal flight state together.
use super::{Button, DesktopPet, art, native, portal, t};
use gpui::{prelude::FluentBuilder as _, *};
use gpui_kit::{
    assets::IconName as I,
    component::{
        ActiveTheme as _, Sizable as _, button::ButtonVariants as _, h_flex, v_flex,
    },
};
use std::time::{Duration, Instant};

const SMALL: f32 = 96.;
const WIDTH: f32 = 356.;
const HEIGHT: f32 = 248.;
const MAX_HEIGHT: f32 = 432.;
const LOOK: [&str; 9] = [
    "look-0", "look-1", "look-2", "look-3", "idle", "look-5", "look-6", "look-7", "look-8",
];

/// Estimates a comfortable floating-card height for the single latest response,
/// smoothly expanding for longer replies while capping at `MAX_HEIGHT` (scrolled internally).
pub(super) fn desired_bubble_height(message: &str, thinking: bool, has_notice: bool) -> f32 {
    let mut visual_lines = 0.0_f32;
    for line in message.lines() {
        let chars = line.chars().count() as f32;
        visual_lines += (chars / 40.0).ceil().max(1.0);
    }
    if visual_lines < 1.0 {
        visual_lines = 1.0;
    }
    // Header + status/mood row + 3 preset toggles + grouped toolbar + pill composer + padding.
    let chrome = 192.0;
    let body = visual_lines * 18.5 + if thinking { 14.0 } else { 0.0 };
    let min_h = if has_notice { HEIGHT + 14.0 } else { HEIGHT };
    (chrome + body).clamp(min_h, MAX_HEIGHT)
}

fn sprite_bounds(layout: Bounds<Pixels>, side: Pixels) -> Bounds<Pixels> {
    Bounds::new(layout.origin, size(side, side))
}

fn work_area(w: &Window, cx: &App) -> Bounds<Pixels> {
    w.display(cx)
        // A disconnected panel can temporarily have no display. Enumerating
        // also handles sleep, when AppKit may have no primary NSScreen.
        .or_else(|| cx.displays().into_iter().next())
        .map(|d| d.visible_bounds())
        .unwrap_or_else(|| w.bounds())
}
#[path = "ledges.rs"]
mod ledges;
#[path = "monitors.rs"]
mod monitors;
#[path = "motion.rs"]
mod motion;
#[path = "windows.rs"]
mod windows;
use motion::{Motion, Play, inside};

pub(super) fn clamp_inside(rect: Bounds<Pixels>, screen: Bounds<Pixels>) -> Bounds<Pixels> {
    inside(rect, screen)
}

pub(super) fn options(w: &Window, cx: &App, slot: usize) -> WindowOptions {
    options_at(w, cx, slot, None)
}

pub(super) fn options_at(
    w: &Window,
    cx: &App,
    slot: usize,
    spawn: Option<Bounds<Pixels>>,
) -> WindowOptions {
    let area = work_area(w, cx);
    let columns = ((area.size.width.as_f32() - 24.) / (SMALL + 8.)).max(1.) as usize;
    let bounds = spawn.unwrap_or_else(|| {
        Bounds::new(
            point(
                area.right() - px(SMALL + 32. + (slot % columns) as f32 * (SMALL + 8.)),
                area.bottom() - px(SMALL + (slot / columns) as f32 * SMALL),
            ),
            size(px(SMALL), px(SMALL)),
        )
    });
    WindowOptions {
        display_id: w.display(cx).map(|d| d.id()),
        window_bounds: Some(WindowBounds::Windowed(inside(bounds, area))),
        kind: WindowKind::Floating,
        titlebar: None,
        focus: false,
        is_resizable: false,
        is_minimizable: false,
        app_owns_titlebar_drag: true,
        window_decorations: Some(WindowDecorations::Client),
        #[cfg(target_os = "macos")]
        macos_window_background: MacosWindowBackground::Transparent,
        #[cfg(target_os = "windows")]
        windows_window_background: WindowsWindowBackground::Transparent,
        #[cfg(target_os = "linux")]
        linux_window_background: LinuxWindowBackground::Transparent,
        ..Default::default()
    }
}

// Only copy geometry across clocks. Reading or updating another GPUI entity
// here can attempt a second lease while a native move dispatches callbacks.
#[derive(Default)]
struct Companions {
    pets: Vec<Member>,
    samples: std::sync::Arc<windows::Samples>,
}
impl Global for Companions {}

struct Member {
    id: EntityId,
    panel: Option<u64>,
    main: AnyWindowHandle,
    pinned: Option<Pixels>,
    social: Social,
}

#[derive(Clone, Copy)]
struct Spot {
    display: DisplayId,
    rect: Bounds<Pixels>,
    roof: Option<u64>,
    at: Instant,
}

#[derive(Default)]
struct Social {
    spot: Option<Spot>,
    incoming: Option<motion::Hello>,
}

impl Social {
    fn offer(&mut self, here: Spot, hello: &mut motion::Hello) -> bool {
        let Some(there) = self.spot else { return false };
        if self.incoming.is_some() || here.display != there.display || here.roof != there.roof
            || here.at.saturating_duration_since(there.at) > Duration::from_millis(300)
        {
            return false;
        }
        let mut incoming = motion::Hello::default();
        if !hello.meet(here.rect, &mut incoming, there.rect) { return false }
        self.spot = None;
        self.incoming = Some(incoming);
        true
    }
}

// Pack right to left in registration order. Reserve a sprite's space while its
// chat is open, and align mixed sizes by their feet. Clamp the group as a unit
// so two pets never get pushed onto the same spot at a screen edge.
fn pinned_bounds(
    main: Bounds<Pixels>,
    area: Bounds<Pixels>,
    pets: impl IntoIterator<Item = (bool, Pixels)>,
) -> Option<Bounds<Pixels>> {
    let gap = px(4.);
    let width = (main.size.width - px(48.)).max(px(144.)).min(area.size.width);
    let mut row = px(0.);
    let mut height = px(0.);
    let mut widest = px(0.);
    let mut rise = px(0.);
    let mut target = None;
    for (current, side) in pets {
        if row > px(0.) && row + gap + side > width {
            rise += height + gap;
            height = px(0.);
            row = px(0.);
        }
        if row > px(0.) {
            row += gap;
        }
        row += side;
        height = height.max(side);
        widest = widest.max(row);
        if current {
            target = Some((row, rise, side));
        }
    }
    let (offset, up, side) = target?;
    let right = (main.right() - px(24.)).max(area.left() + widest).min(area.right());
    let min_bottom = area.top() + rise + height;
    let bottom = if main.top() >= min_bottom {
        main.top() + px(6.)
    } else {
        main.bottom().max(min_bottom)
    }.min(area.bottom());
    Some(Bounds::new(point(right - offset, bottom - up - side), size(side, side)))
}

// A single long move is not a shake. Accumulate backtracking over a short
// window, including quick successive drags, ignoring small pointer tremors.
#[derive(Default)]
struct Shake {
    samples: std::collections::VecDeque<(Instant, f32, f32)>,
}
impl Shake {
    fn sample(&mut self, now: Instant, dx: f32, dy: f32) -> bool {
        if !dx.is_finite() || !dy.is_finite() || dx.hypot(dy) < 3. {
            return false;
        }
        while self.samples.front().is_some_and(|(at, _, _)| {
            now.duration_since(*at) > Duration::from_millis(850)
        }) || self.samples.len() >= 128 {
            self.samples.pop_front();
        }
        self.samples.push_back((now, dx, dy));
        // Count only distance retraced on each axis. Turning a corner during
        // a long drag is not a reversal.
        let (mut x, mut y, mut ax, mut ay) = (0_f32, 0_f32, 0_f32, 0_f32);
        for &(_, dx, dy) in &self.samples {
            x += dx;
            y += dy;
            ax += dx.abs();
            ay += dy.abs();
        }
        (ax - x.abs()).hypot(ay - y.abs()) >= 245.
    }
}

#[derive(Default)]
pub(super) struct Stage {
    pub(super) open: bool,
    panel_zoom: f32,
    bubble_height: f32,
    target_bubble_height: f32,
    paused: bool,
    perched: bool,
    joy: u8,
    energy: u8,
    large: bool,
    below: bool,
    offset: Pixels,
    gaze: usize,
    pressed: Option<Point<Pixels>>,
    reaction: Option<(&'static str, Instant)>,
    play: Play,
    ledges: ledges::Ledges,
    frames_display: Option<DisplayId>,
    app_only: bool,
    awaiting_permission: bool,
    blocked: bool,
    dragging: bool,
    anchor: Point<Pixels>,
    drag_pos: Point<Pixels>,
    shake: Shake,
    dizzy: bool,
    clock: art::Playback,
    stride: motion::Stride,
    travel: motion::Travel,
    desktop: monitors::Desktop,
    hello: motion::Hello,
    position: Option<(DisplayId, Bounds<Pixels>)>,
    pub(super) flight: Option<portal::StageFlight>,
    pub(super) flight_visuals: Option<(f32, f32)>,
}
impl Stage {
    pub(super) fn restored(perched: bool) -> Self {
        Self { perched, ..Self::new() }
    }
    pub(super) fn with_launch(perched: bool, flight: Option<portal::StageFlight>) -> Self {
        let flight_visuals = flight.map(|f| {
            let s = f.sample_at(Instant::now());
            (s.scale, s.opacity)
        });
        Self { perched, flight, flight_visuals, ..Self::new() }
    }
    pub(super) fn is_returning(&self) -> bool {
        self.flight.is_some_and(|f| f.is_returning())
    }
    pub(super) fn on_flight_tick(&mut self) {
        self.clock.tick();
    }
    pub(super) fn finish_launch_hop(
        &mut self,
        going_right: bool,
        w: &Window,
        cx: &App,
        now: Instant,
    ) {
        self.desktop.refresh(w, cx, now, true);
        self.clear_surface();
        if !self.perched {
            let dir = if going_right { 1. } else { -1. };
            self.play.motion = Motion::Air { vx: dir * 58., vy: -135. };
        }
        self.react("done");
    }
    pub(super) fn begin_return_flight(
        &mut self,
        profile: u64,
        thread: super::super::ThreadId,
        w: &mut Window,
        main: AnyWindowHandle,
        cx: &mut App,
    ) {
        self.open = false;
        self.bubble_height = HEIGHT;
        self.target_bubble_height = HEIGHT;
        self.dragging = false;
        self.pressed = None;
        self.perched = false;
        self.desktop.cancel();
        self.clear_surface();
        self.play.rest();
        let side = self.side();
        let actual = native::global_bounds(w);
        let scale = self
            .desktop
            .nearest(actual.center())
            .map_or_else(|| w.scale_factor().max(1.0), |m| m.scale);
        let from = Bounds::centered_at(actual.center(), size(side * scale, side * scale));
        let flight = if let Some((disp, local_nest)) = portal::nest_rect_from_pet(profile, main, cx) {
            let nest_sq = Bounds::centered_at(local_nest.center(), size(side, side));
            let to = self
                .desktop
                .screen(disp)
                .map(|m| m.global(nest_sq))
                .or_else(|| {
                    native::mapping(disp).map(|(offset, s)| {
                        let mut r = nest_sq.map(|p| p * s);
                        r.origin += offset;
                        r
                    })
                });
            if let Some(to) = to {
                portal::StageFlight::return_to(profile, thread, from, to, true, scale)
            } else {
                portal::StageFlight::return_vanish(profile, thread, from, true, scale)
            }
        } else {
            portal::StageFlight::return_vanish(profile, thread, from, true, scale)
        };
        let s = flight.sample_at(Instant::now());
        self.flight = Some(flight);
        self.flight_visuals = Some((s.scale, s.opacity));
        portal::place_flight(w, &s, flight.global, cx);
    }
    pub(super) fn new() -> Self {
        Self {
            joy: 70,
            energy: 85,
            gaze: 4,
            bubble_height: HEIGHT,
            target_bubble_height: HEIGHT,
            ..Default::default()
        }
    }
    fn side(&self) -> Pixels {
        px(if self.large { 144. } else { SMALL })
    }
    pub(super) fn current_bubble_height(&self) -> f32 {
        if self.bubble_height >= HEIGHT - 1.0 {
            self.bubble_height.clamp(HEIGHT, MAX_HEIGHT)
        } else {
            HEIGHT
        }
    }
    pub(super) fn set_target_bubble_height(&mut self, desired: f32, available_area_h: f32) {
        let zoom = crate::readability::zoom_factor().max(0.5);
        let max_by_screen = ((available_area_h - self.side().as_f32() - 28.0) / zoom)
            .clamp(HEIGHT, MAX_HEIGHT);
        let clamped = desired.clamp(HEIGHT, max_by_screen);
        if self.bubble_height < HEIGHT - 1.0 {
            self.bubble_height = HEIGHT;
        }
        self.target_bubble_height = clamped;
    }
    pub(super) fn is_expanding(&self) -> bool {
        self.open
            && self.target_bubble_height >= HEIGHT - 1.0
            && (self.target_bubble_height - self.current_bubble_height()).abs() >= 0.75
    }
    pub(super) fn step_bubble_height(&mut self, dt: f32, reduced: bool) -> bool {
        if !self.open {
            self.bubble_height = HEIGHT;
            self.target_bubble_height = HEIGHT;
            return false;
        }
        let target = if self.target_bubble_height >= HEIGHT - 1.0 {
            self.target_bubble_height.clamp(HEIGHT, MAX_HEIGHT)
        } else {
            HEIGHT
        };
        let cur = self.current_bubble_height();
        let diff = target - cur;
        if diff.abs() < 0.75 {
            if (self.bubble_height - target).abs() > f32::EPSILON {
                self.bubble_height = target;
                return true;
            }
            return false;
        }
        if reduced {
            self.bubble_height = target;
            return true;
        }
        let step = 1.0 - (-13.5 * dt.clamp(0.004, 0.08)).exp();
        self.bubble_height = (cur + diff * step).clamp(HEIGHT, MAX_HEIGHT);
        true
    }
    fn panel_size(&self) -> Size<Pixels> {
        let side = self.side();
        if self.open {
            size(
                crate::readability::ui_px(WIDTH),
                side + crate::readability::ui_px(self.current_bubble_height()),
            )
        } else {
            size(side, side)
        }
    }

    fn clear_surface(&mut self) {
        self.ledges.detach();
        self.ledges.frames.clear();
        self.frames_display = None;
        self.travel = motion::Travel::default();
        self.hello.clear();
        self.position = None;
    }

    fn drag_from_desktop(&mut self, anchor: Point<Pixels>, preference: &super::placement::Preference) {
        if self.perched {
            let _ = preference.remember(false);
        }
        self.begin_drag(anchor);
    }

    fn stop_autonomous_motion(&mut self) -> bool {
        let moving = self.play.motion != Motion::Rest || self.desktop.crossing();
        if moving {
            self.desktop.cancel();
            self.play.rest();
        }
        let greeting = self.hello.pose().is_some();
        self.clear_surface();
        moving || greeting
    }

    fn begin_drag(&mut self, anchor: Point<Pixels>) {
        self.pressed = None;
        self.perched = false;
        self.blocked = false;
        self.dragging = true;
        self.anchor = anchor;
        self.desktop.cancel();
        self.react("drag");
    }

    fn drop_on(&mut self, screen: monitors::Monitor, at: Point<Pixels>) -> Bounds<Pixels> {
        let r = screen.dragged(at, self.anchor, self.panel_size());
        if self.open {
            let closed = self.layout(screen.local(r), screen.area(), false, self.large);
            screen.global(closed)
        } else {
            screen.fit(r, self.panel_size())
        }
    }

    fn react(&mut self, action: &'static str) {
        self.hello.clear();
        match action {
            "eat" => self.energy = (self.energy + 15).min(100),
            "pet" => self.joy = (self.joy + 8).min(100),
            _ => {}
        }
        self.reaction = Some((action, Instant::now() + Duration::from_millis(1550)));
    }
    fn release_drag(&mut self, now: Instant, reduced: bool) {
        self.dragging = false;
        self.reaction = None;
        if std::mem::take(&mut self.dizzy) {
            self.shake = Shake::default();
            if !reduced && !self.awaiting_permission {
                self.reaction = Some(("dizzy", now + Duration::from_millis(2050)));
                self.energy = self.energy.saturating_sub(3);
            }
        }
    }
    #[cfg(test)]
    fn pose(&self, action: &'static str) -> &'static str {
        self.pose_with_preset(action, None)
    }

    fn pose_with_preset(
        &self,
        action: &'static str,
        preset_pose: Option<&'static str>,
    ) -> &'static str {
        if let Some(flight) = self.flight {
            return if flight.going_right() { "hop-sync" } else { "hop-sync-left" };
        }
        if self.awaiting_permission || action == "permission" {
            return "permission";
        }
        if self.dragging {
            return if self.dizzy { "dizzy" } else { "drag" };
        }
        if let Some((pose, _)) = self.reaction {
            return pose;
        }
        if !self.paused
            && let Some(p) = self.hello.pose().or_else(|| self.play.pose())
        {
            return p;
        }
        if action == "idle" {
            // When idle & centered gaze, reflect the active independent preset visually!
            if let Some(preset) = preset_pose
                && self.gaze == 4
            {
                return preset;
            }
            LOOK[self.gaze]
        } else {
            action
        }
    }
    fn free(&self) -> bool {
        self.flight.is_none()
            && !self.open
            && !self.paused
            && !self.perched
            && !self.awaiting_permission
            && !self.blocked
            && self.pressed.is_none()
            && !self.dragging
    }
    fn tick_delay(&self, moving: bool, greeting: bool, reduced: bool) -> u64 {
        if moving || self.dragging || self.pressed.is_some() {
            16
        } else if reduced && !self.perched {
            120
        } else if greeting || self.reaction.is_some() {
            32
        } else {
            60
        }
    }
    // Park only for OS reduce_motion. A movement-held pet keeps animating and tracking gaze.
    fn stationary_hint(
        base_ms: u64,
        fully_stationary: bool,
        reduced: bool,
        transitioning: bool,
        frame_delay: Option<Duration>,
    ) -> u64 {
        if fully_stationary && reduced && !transitioning {
            base_ms.max(2000)
        } else if fully_stationary {
            let cap = base_ms.max(160);
            frame_delay
                .map(|d| (d.as_millis() as u64).saturating_add(1).clamp(32, cap))
                .unwrap_or(cap)
        } else {
            base_ms
        }
    }
    fn sociable(&self) -> bool {
        self.free() && self.hello.ready() && self.reaction.is_none()
            && matches!(self.play.motion, Motion::Rest | Motion::Walk(_))
    }

    fn greet(&mut self, main: AnyWindowHandle, cx: &mut Context<DesktopPet>) -> bool {
        let id = cx.entity_id();
        let pets = &mut cx.global_mut::<Companions>().pets;
        let Some(me) = pets.iter_mut().find(|m| m.id == id) else { return false };
        let incoming = me.social.incoming.take();
        me.social.spot = None;
        let Some((display, rect)) = self.position.filter(|_| self.sociable()) else { return false };
        if let Some(hello) = incoming.filter(|g| g.pose().is_some()) {
            self.hello = hello;
        } else {
            let spot = Spot { display, rect, roof: self.ledges.support(), at: Instant::now() };
            me.social.spot = Some(spot);
            if !pets.iter_mut().any(|m| m.id != id && m.main == main
                && m.social.offer(spot, &mut self.hello)) {
                return false;
            }
            if let Some(me) = pets.iter_mut().find(|m| m.id == id) { me.social.spot = None; }
        }
        self.joy = (self.joy + 4).min(100);
        true
    }

    // Keep the pet under the pointer even when the bubble opens or expands against a screen edge.
    fn layout(
        &mut self,
        old: Bounds<Pixels>,
        area: Bounds<Pixels>,
        open: bool,
        large: bool,
    ) -> Bounds<Pixels> {
        let center = old.left() + self.offset + self.side() / 2.;
        let previous = if self.panel_zoom > 0. { self.panel_zoom } else { 1. };
        let prev_h = if self.open {
            // Derive actual prior bubble height from the previous window bounds so
            // incremental smooth height animation steps never drift the pet anchor.
            (old.size.height - self.side()).max(px(0.))
        } else {
            px(0.)
        };
        let bottom = old.bottom() - if self.open && self.below { prev_h } else { px(0.) };
        let _ = previous;
        self.panel_zoom = crate::readability::zoom_factor();
        self.large = large;
        self.open = open;
        if !open {
            self.bubble_height = HEIGHT;
            self.target_bubble_height = HEIGHT;
        }
        let side = self.side();
        let cur_h_px = crate::readability::ui_px(self.current_bubble_height());
        self.below = open && bottom - side - area.top() < cur_h_px;
        let panel = self.panel_size();
        let (width, height) = (panel.width, panel.height);
        let y = if self.below {
            bottom - side
        } else {
            bottom - height
        };
        let rect = inside(
            Bounds::new(point(center - width / 2., y), size(width, height)),
            area,
        );
        self.offset = (center - rect.left() - side / 2.).clamp(px(0.), width - side);
        rect
    }
}

#[path = "card_composer.rs"]
mod card_composer;
#[path = "clock.rs"]
mod clock;
#[path = "controls.rs"]
mod controls;

#[cfg(test)]
#[path = "stage_tests.rs"]
mod tests;
