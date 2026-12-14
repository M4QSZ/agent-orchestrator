//! Screen coordinates are logical pixels, velocities are pixels per second.
use gpui::{Bounds, Pixels, px};
use std::hash::{BuildHasher, RandomState};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Motion {
    Rest,
    Walk(f32),
    Wall { left: bool, release: f32 },
    Ceiling { vx: f32, remaining: f32 },
    Air { vx: f32, vy: f32 },
}

pub(super) struct Play {
    pub motion: Motion,
    pub(super) wait: f32,
    seed: u64,
}

impl Default for Play {
    fn default() -> Self {
        Self {
            motion: Motion::Rest,
            wait: 1.2,
            seed: RandomState::new().hash_one("pet"),
        }
    }
}

pub(super) fn inside(mut rect: Bounds<Pixels>, screen: Bounds<Pixels>) -> Bounds<Pixels> {
    rect.origin.x = rect.origin.x.clamp(
        screen.left(),
        (screen.right() - rect.size.width).max(screen.left()),
    );
    rect.origin.y = rect.origin.y.clamp(
        screen.top(),
        (screen.bottom() - rect.size.height).max(screen.top()),
    );
    rect
}

// The compositor may report the same origin for several ticks, or round each
// move to a device pixel. Only rebase for a real external move or resize.
#[derive(Default)]
pub(super) struct Travel {
    observed: Option<Bounds<Pixels>>,
    targets: [Option<Bounds<Pixels>>; 3],
}

impl Travel {
    pub fn origin(&self, actual: Bounds<Pixels>) -> Bounds<Pixels> {
        if let Some(target) = self.targets[0]
            && actual.size == target.size
            && (Some(actual) == self.observed
                || self.targets.iter().flatten().any(|sent| {
                    (actual.left() - sent.left()).abs() <= px(1.)
                        && (actual.top() - sent.top()).abs() <= px(1.)
                }))
        {
            return target;
        }
        actual
    }

    pub fn record(&mut self, actual: Bounds<Pixels>, target: Bounds<Pixels>) {
        self.observed = Some(actual);
        self.targets.rotate_right(1);
        self.targets[0] = Some(target);
    }
}

// Keep the walk cycle across repaints, turns and changes of clip. Travel is
// relative to the supporting surface, so carrying a window adds no steps.
#[derive(Default)]
pub(super) struct Stride {
    phase: f32,
    frames: usize,
}

impl Stride {
    fn index(&self) -> usize {
        ((self.phase * self.frames as f32) as usize).min(self.frames.saturating_sub(1))
    }

    pub fn frame(&mut self, count: usize) -> usize {
        self.frames = count;
        self.index()
    }

    pub fn advance(&mut self, distance: f32, side: f32) -> bool {
        let previous = self.index();
        self.phase = (self.phase + distance.abs() / side.max(1.)).fract();
        previous != self.index()
    }
}

impl Play {
    fn between(&mut self, low: f32, high: f32) -> f32 {
        // Separate streams for each companion, reproducible in simulation tests.
        self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        low + (high - low) * (self.seed >> 40) as f32 / 16777216.
    }

    pub fn rest(&mut self) {
        self.motion = Motion::Rest;
        self.wait = self.between(0.8, 2.8);
    }

    pub fn climb(&mut self, left: bool, height: f32) {
        // Sometimes lose grip partway up. Most climbs turn the corner.
        let release = if self.between(0., 1.) < 0.25 {
            height * self.between(0.18, 0.72)
        } else {
            0.
        };
        self.motion = Motion::Wall { left, release };
    }

    pub fn pose(&self) -> Option<&'static str> {
        match self.motion {
            Motion::Rest => None,
            Motion::Walk(vx) => Some(if vx < 0. {"walk-left"} else {"walk"}),
            Motion::Wall { left: true, .. } => Some("wall-left"),
            Motion::Wall { left: false, .. } => Some("wall-right"),
            Motion::Ceiling { vx, .. } => Some(if vx > 0. {"ceiling-right"} else {"ceiling"}),
            Motion::Air { .. } => Some("drag"),
        }
    }

    pub fn step(&mut self, mut r: Bounds<Pixels>, a: Bounds<Pixels>, dt: f32) -> Bounds<Pixels> {
        // Integrate short steps after a slow frame. Keep elapsed time without
        // tunnelling through corners or fast-forwarding after a long sleep.
        if !dt.is_finite() || dt <= 0. {
            return inside(r, a);
        }
        let dt = dt.min(0.15);
        let steps = (dt * 60.).ceil() as u32;
        for _ in 0..steps {
            r = self.integrate(r, a, dt / steps as f32);
        }
        r
    }

    fn integrate(&mut self, mut r: Bounds<Pixels>, a: Bounds<Pixels>, dt: f32) -> Bounds<Pixels> {
        let width = (a.size.width - r.size.width).as_f32().max(0.);
        let height = (a.size.height - r.size.height).as_f32().max(0.);
        let floor = a.top() + px(height);
        if height < 1. || width < 1. {
            self.motion = Motion::Rest;
            r.origin.y = floor;
            return inside(r, a);
        }
        if matches!(self.motion, Motion::Rest | Motion::Walk(_)) {
            if r.top() < floor - px(0.75) {
                // Released from a drag, unpinned, or the work area grew.
                self.motion = Motion::Air { vx: 0., vy: 0. };
            } else {
                r.origin.y = floor;
            }
        }
        match self.motion {
            Motion::Rest => {
                self.wait -= dt;
                if self.wait <= 0. {
                    let toward_center = if r.center().x < a.center().x { 1. } else { -1. };
                    let dir = if self.between(0., 1.) < 0.75 {
                        toward_center
                    } else {
                        -toward_center
                    };
                    self.motion = if self.between(0., 1.) < 0.35 {
                        Motion::Air {
                            vx: dir * self.between(100., 245.),
                            vy: -self.between(335., 620.),
                        }
                    } else {
                        Motion::Walk(dir * self.between(135., 220.))
                    };
                }
            }
            Motion::Walk(vx) => {
                r.origin.x += px(vx * dt);
                if (vx < 0. && r.left() <= a.left()) || (vx > 0. && r.right() >= a.right()) {
                    self.climb(vx < 0., height);
                }
            }
            Motion::Wall { left, release } => {
                r.origin.x = a.left() + px(if left { 0. } else { width });
                r.origin.y -= px(180. * dt);
                let dir = if left { 1. } else { -1. };
                if r.top() <= a.top() {
                    self.motion = Motion::Ceiling {
                        vx: dir * self.between(145., 205.),
                        remaining: width * self.between(0.12, 0.94),
                    };
                } else if r.top() <= a.top() + px(release) {
                    self.motion = Motion::Air {
                        vx: dir * self.between(75., 160.),
                        vy: 0.,
                    };
                }
            }
            Motion::Ceiling { vx, remaining } => {
                r.origin.y = a.top();
                r.origin.x += px(vx * dt);
                let remaining = remaining - vx.abs() * dt;
                self.motion = if remaining <= 0. || r.left() <= a.left() || r.right() >= a.right() {
                    Motion::Air {
                        vx: vx * 0.65,
                        vy: 0.,
                    }
                } else {
                    Motion::Ceiling { vx, remaining }
                };
            }
            Motion::Air { mut vx, mut vy } => {
                const GRAVITY: f32 = 1850.;
                r.origin.x += px(vx * dt);
                r.origin.y += px((vy + 0.5 * GRAVITY * dt) * dt);
                vy += GRAVITY * dt;
                if (r.left() <= a.left() && vx < 0.) || (r.right() >= a.right() && vx > 0.) {
                    vx *= -0.45;
                }
                if r.top() <= a.top() && vy < 0. {
                    vy = 0.;
                }
                if r.top() >= floor && vy >= 0. {
                    if vy < 235. {
                        self.rest();
                        return inside(r, a);
                    }
                    vy *= -0.26;
                    vx *= 0.58;
                }
                self.motion = Motion::Air { vx, vy };
            }
        }
        inside(r, a)
    }
}

// Local two-way interaction. Each pet must be free, nearby, and past its
// cooldown. Encounters cycle through wave hello + heart/spark pop, playful
// synchronized hop, and a curious neighbor glance, then both turn away.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum SocialKind {
    #[default]
    Greet,
    HopSync,
    Curious,
}

impl SocialKind {
    fn pose(self, right: bool) -> &'static str {
        match (self, right) {
            (Self::Greet, true) => "greet",
            (Self::Greet, false) => "greet-left",
            (Self::HopSync, true) => "hop-sync",
            (Self::HopSync, false) => "hop-sync-left",
            (Self::Curious, true) => "curious",
            (Self::Curious, false) => "curious-left",
        }
    }

    fn from_count(n: u8) -> Self {
        match n % 3 {
            0 => Self::Greet,
            1 => Self::HopSync,
            _ => Self::Curious,
        }
    }
}

#[derive(Default)]
pub(super) struct Hello {
    encounter: Option<(std::time::Instant, bool, SocialKind)>,
    meetings: u8,
}

impl Hello {
    pub fn remaining(&self) -> Option<std::time::Duration> {
        let (at, _, _) = self.encounter?;
        std::time::Duration::from_millis(1250)
            .checked_sub(at.elapsed())
            .filter(|delay| !delay.is_zero())
    }

    pub fn pose(&self) -> Option<&'static str> {
        let (_, right, kind) = self.encounter?;
        self.remaining().map(|_| kind.pose(right))
    }

    pub fn ready(&self) -> bool {
        self.encounter
            .is_none_or(|(at, _, _)| at.elapsed().as_secs() >= 9)
    }

    pub fn clear(&mut self) {
        self.encounter = None;
    }

    pub fn meet(&mut self, here: Bounds<Pixels>, other: &mut Self, there: Bounds<Pixels>) -> bool {
        let delta = there.center() - here.center();
        let span = (here.size.width + there.size.width) / 2.;
        if !self.ready() || !other.ready() || delta.x.abs() > span * 1.32 || delta.y.abs() > span * 0.45 {
            return false;
        }
        let now = std::time::Instant::now();
        let kind = SocialKind::from_count(self.meetings);
        self.meetings = self.meetings.wrapping_add(1);
        other.meetings = other.meetings.wrapping_add(1);
        self.encounter = Some((now, delta.x >= px(0.), kind));
        other.encounter = Some((now, delta.x < px(0.), kind));
        true
    }

    pub fn hold(&mut self, play: &mut Play) -> bool {
        let Some((at, right, kind)) = self.encounter else { return false; };
        if self.pose().is_some() {
            play.motion = if kind == SocialKind::HopSync {
                Motion::Walk(if right { -115. } else { 115. })
            } else {
                Motion::Walk(if right { -135. } else { 135. })
            };
            return true;
        }
        if at.elapsed().as_secs() >= 9 {
            self.clear();
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};
    fn area() -> Bounds<Pixels> {
        Bounds::new(point(px(-1200.), px(30.)), size(px(1200.), px(800.)))
    }
    fn pet() -> Bounds<Pixels> {
        Bounds::new(point(px(-300.), px(58.)), size(px(96.), px(96.)))
    }

    #[test]
    fn rounded_and_delayed_positions_preserve_walking_distance() {
        let mut travel = Travel::default();
        let mut actual = pet();
        actual.origin.x = px(-950.);
        actual.origin.y = area().bottom() - actual.size.height;
        let mut play = Play::default();
        play.motion = Motion::Walk(135.);
        let mut pending = actual;
        for _ in 0..100 {
            let next = play.step(travel.origin(actual), area(), 0.016);
            travel.record(actual, next);
            // Simulate an asynchronous compositor one frame behind.
            actual = pending;
            pending.origin.x = px(next.left().as_f32().round());
        }
        assert!((travel.origin(actual).left() - px(-734.)).abs() < px(0.02));
        actual.origin.x = px(-360.);
        assert_eq!(travel.origin(actual), actual);
    }

    #[test]
    fn stride_survives_repaint_turn_and_frame_jitter() {
        let mut stride = Stride::default();
        assert_eq!(stride.frame(8), 0);
        assert!(!stride.advance(3., 96.));
        assert!(stride.advance(9., 96.));
        for _ in 0..8 {
            assert_eq!(stride.frame(8), 1);
        }
        assert!(stride.advance(-36., 96.));
        assert_eq!(stride.frame(8), 4);
        assert_eq!(stride.frame(4), 2);
        assert!(stride.advance(48., 96.));
        assert_eq!(stride.frame(8), 0);
    }

    #[test]
    fn third_pet_cannot_interrupt_an_active_pair() {
        let (mut a, mut b, mut c) = (Hello::default(), Hello::default(), Hello::default());
        assert!(a.meet(pet(), &mut b, pet()));
        assert!(!c.meet(pet(), &mut b, pet()));
        assert!(c.ready());
        assert_ne!(a.pose(), b.pose());
    }

    #[test]
    fn friends_greet_each_other_then_walk_apart() {
        let (mut a, mut b) = (Hello::default(), Hello::default());
        let mut there = pet();
        there.origin.x += px(170.);
        assert!(!a.meet(pet(), &mut b, there));
        there.origin.x -= px(70.);
        assert!(a.meet(pet(), &mut b, there));
        assert_eq!(a.pose(), Some("greet"));
        assert_eq!(b.pose(), Some("greet-left"));
        let mut play = Play::default();
        assert!(a.hold(&mut play));
        assert_eq!(play.pose(), Some("walk-left"));
        assert!(b.hold(&mut play));
        assert_eq!(play.pose(), Some("walk"));
        a.encounter.as_mut().unwrap().0 -= std::time::Duration::from_secs(2);
        assert!(!a.hold(&mut play));
        assert!(!a.ready());
        assert!(!a.meet(pet(), &mut b, there));

        // After cooldown, subsequent meetings cycle through playful hop-sync and curious glance!
        a.encounter.as_mut().unwrap().0 -= std::time::Duration::from_secs(10);
        b.encounter.as_mut().unwrap().0 -= std::time::Duration::from_secs(10);
        assert!(a.meet(pet(), &mut b, there));
        assert_eq!(a.pose(), Some("hop-sync"));
        assert_eq!(b.pose(), Some("hop-sync-left"));

        a.encounter.as_mut().unwrap().0 -= std::time::Duration::from_secs(10);
        b.encounter.as_mut().unwrap().0 -= std::time::Duration::from_secs(10);
        assert!(a.meet(pet(), &mut b, there));
        assert_eq!(a.pose(), Some("curious"));
        assert_eq!(b.pose(), Some("curious-left"));
    }

    #[test]
    fn slow_frames_travel_as_far_as_short_frames() {
        let mut a = Play::default();
        let mut b = Play::default();
        let slow = a.step(pet(), area(), 0.12);
        let mut fast = pet();
        for _ in 0..12 {
            fast = b.step(fast, area(), 0.01);
        }
        assert!((slow.top() - fast.top()).abs() < px(0.01));
        assert_eq!(a.step(slow, area(), f32::NAN), slow);
    }

    #[test]
    fn released_pet_accelerates_bounces_and_settles() {
        let mut play = Play::default();
        let first = play.step(pet(), area(), 0.02);
        let mut r = play.step(first, area(), 0.02);
        assert!(r.top() - first.top() > first.top() - pet().top());
        let mut bounced = false;
        for _ in 0..100 {
            let next = play.step(r, area(), 0.02);
            bounced |= next.top() < r.top();
            r = next;
            if play.motion == Motion::Rest {
                break;
            }
        }
        assert!(bounced);
        assert_eq!(play.motion, Motion::Rest);
        assert_eq!(r.bottom(), area().bottom());
    }
    #[test]
    fn autonomous_play_reaches_both_walls_and_drops_at_different_points() {
        let mut play = Play {
            seed: 7,
            ..Play::default()
        };
        let mut r = pet();
        let mut walls = [false; 2];
        let mut drops = std::collections::HashSet::new();
        let mut slipped = false;
        let mut hopped = false;
        for i in 0..18000 {
            let before = play.motion;
            r = play.step(r, area(), [0.016, 0.033, 0.05][i % 3]);
            assert_eq!(r, inside(r, area()));
            match before {
                Motion::Wall { left, .. } => {
                    walls[left as usize] = true;
                    if matches!(play.motion, Motion::Wall { .. }) {
                        assert_eq!(if left { r.left() } else { r.right() },
                            if left { area().left() } else { area().right() });
                    }
                    slipped |= matches!(play.motion, Motion::Air { .. });
                }
                Motion::Ceiling { .. } => {
                    if matches!(play.motion, Motion::Ceiling { .. }) {
                        assert_eq!(r.top(), area().top());
                    }
                    if matches!(play.motion, Motion::Air { .. }) {
                        drops.insert(r.left().as_f32() as i32);
                    }
                }
                Motion::Rest => hopped |= matches!(play.motion, Motion::Air { vy, .. } if vy < 0.),
                _ => {}
            }
        }
        assert!(walls == [true; 2] && slipped && hopped && drops.len() > 4);
    }
}
