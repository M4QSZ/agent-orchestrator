//! Cross-display motion lives in a single top-left desktop space. Only the
//! existing ledge and play simulation uses the current display's GPUI units.
use super::{Motion, inside, native};
use gpui::{App, Bounds, DisplayId, Pixels, Point, Size, Window, point, px, size};
use std::time::{Duration, Instant};

type Rect = Bounds<Pixels>;
type Pos = Point<Pixels>;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Monitor {
    pub id: DisplayId,
    frame: Rect,
    work: Rect,
    pub scale: f32,
    offset: Pos,
}

impl Monitor {
    fn new(id: DisplayId, frame: Rect, work: Rect, offset: Pos, scale: f32) -> Option<Self> {
        if !scale.is_finite() || scale <= 0. {
            return None;
        }
        let absolute = |r: Rect| {
            let mut r = r.map(|p| p * scale);
            r.origin += offset;
            r
        };
        let frame = absolute(frame);
        let work = absolute(work);
        for r in [frame, work] {
            if r.is_empty()
                || ![r.left(), r.right(), r.top(), r.bottom()]
                    .iter()
                    .all(|v| v.as_f32().is_finite())
            {
                return None;
            }
        }
        Some(Self {
            id,
            frame,
            work,
            scale,
            offset,
        })
    }

    pub fn global(self, mut r: Rect) -> Rect {
        r = r.map(|p| p * self.scale);
        r.origin += self.offset;
        r
    }

    pub fn local(self, mut r: Rect) -> Rect {
        r.origin -= self.offset;
        r.map(|p| p / self.scale)
    }

    pub fn area(self) -> Rect {
        self.local(self.work)
    }

    // Keep the exact grab point in logical sprite/bubble units. In particular,
    // the cursor can be on the new display before the window's center is.
    pub fn dragged(self, at: Pos, anchor: Pos, logical_size: Size<Pixels>) -> Rect {
        Rect::new(
            at - anchor * self.scale,
            logical_size.map(|p| p * self.scale),
        )
    }

    pub fn fit(self, mut r: Rect, logical_size: Size<Pixels>) -> Rect {
        r.size = logical_size.map(|p| p * self.scale);
        inside(r, self.work)
    }

    fn inner(self, side: Pixels) -> Rect {
        let inset = |extent: Pixels| (side * self.scale).min(extent) / 2.;
        let x = inset(self.work.size.width);
        let y = inset(self.work.size.height);
        Rect::new(
            self.work.origin + point(x, y),
            size(
                self.work.size.width - x * 2.,
                self.work.size.height - y * 2.,
            ),
        )
    }
}

// A pair of closest points on two rectangles. When edges overlap, keep the
// current coordinate in that overlap instead of centering on the next screen.
fn gates(a: Rect, b: Rect, at: Pos) -> (Pos, Pos) {
    let axis = |lo: Pixels, hi: Pixels, next_lo: Pixels, next_hi: Pixels, p: Pixels| {
        let start = p.clamp(next_lo, next_hi).clamp(lo, hi);
        (start, start.clamp(next_lo, next_hi))
    };
    let (x, u) = axis(a.left(), a.right(), b.left(), b.right(), at.x);
    let (y, v) = axis(a.top(), a.bottom(), b.top(), b.bottom(), at.y);
    (point(x, y), point(u, v))
}

// Native frames are rounded. Don't keep repositioning a stationary
// pinned panel for a fractional remainder.
pub(super) fn needs_move(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    (a.left() - b.left()).abs() > px(0.5)
        || (a.top() - b.top()).abs() > px(0.5)
        || (a.size.width - b.size.width).abs() > px(0.5)
        || (a.size.height - b.size.height).abs() > px(0.5)
}

fn length(p: Pos) -> f32 {
    p.x.as_f32().hypot(p.y.as_f32())
}

fn gap(a: Rect, b: Rect) -> f32 {
    let (p, q) = gates(a, b, a.center());
    length(p - q)
}

// Connect even islands separated by real gaps. Prim's tree provides a path
// to every display. Prefer long shared edges to corner-only connections.
fn links(screens: &[Monitor]) -> Vec<(DisplayId, DisplayId)> {
    let Some(first) = screens.first() else {
        return Vec::new();
    };
    let mut joined = vec![*first];
    let mut rest = screens[1..].to_vec();
    let mut edges = Vec::new();
    while !rest.is_empty() {
        let mut best = (f32::INFINITY, f32::INFINITY);
        let mut chosen = (0, 0);
        for (i, a) in joined.iter().enumerate() {
            for (j, b) in rest.iter().enumerate() {
                let x = a.frame.right().min(b.frame.right()) - a.frame.left().max(b.frame.left());
                let y = a.frame.bottom().min(b.frame.bottom()) - a.frame.top().max(b.frame.top());
                let cost = (gap(a.frame, b.frame), -x.max(y).as_f32());
                if cost < best {
                    best = cost;
                    chosen = (i, j);
                }
            }
        }
        let next = rest.remove(chosen.1);
        edges.push((joined[chosen.0].id, next.id));
        joined.push(next);
    }
    edges
}

struct Crossing {
    from: Monitor,
    to: Monitor,
    center: Pos,
    path: [Pos; 4],
    entrance: Pos,
    leg: usize,
    speed: f32,
}

pub(super) struct Step {
    pub rect: Rect,
    pub motion: Motion,
    pub stride: f32,
    pub arrived: bool,
}

impl Crossing {
    fn new(from: Monitor, to: Monitor, center: Pos, side: Pixels, motion: Motion) -> Self {
        // First walk to the edge, then climb as far as needed. The last two
        // legs straddle the bezel, so a whole sprite never jumps one width.
        let mut aim = center;
        // On the way up, approach a side of the common span before climbing.
        if to.frame.bottom() <= from.frame.top() + px(0.5) {
            aim.x = if center.x < from.work.center().x {
                from.work.left()
            } else {
                from.work.right()
            };
        }
        let (exit, entry) = gates(from.inner(side), to.inner(side), aim);
        let (edge, entrance) = gates(from.frame, to.frame, exit);
        let speed = match motion {
            Motion::Walk(vx) => vx.abs().clamp(100., 240.),
            _ => 175.,
        };
        Self {
            from,
            to,
            center,
            speed,
            entrance,
            leg: 0,
            path: [point(exit.x, center.y), exit, edge, entry],
        }
    }

    fn step(&mut self, dt: f32, side: Pixels) -> Step {
        let mut budget = if dt.is_finite() {
            dt.clamp(0., 0.15) * self.speed
        } else {
            0.
        };
        let mut stride = 0.;
        let mut motion = Motion::Rest;
        while let Some(&goal) = self.path.get(self.leg) {
            let scale = if self.leg < 3 {
                self.from.scale
            } else {
                self.to.scale
            };
            let d = goal - self.center;
            let distance = length(d) / scale;
            if distance > 0.001 {
                let advance = d * (budget / distance).min(1.);
                self.center += advance;
                stride += advance.x.as_f32().abs() / scale;
                motion = if d.x.abs() >= d.y.abs() {
                    Motion::Walk(d.x.as_f32().signum() * self.speed)
                } else if d.y < px(0.) {
                    Motion::Wall {
                        left: self.center.x <= self.from.work.center().x,
                        release: 0.,
                    }
                } else {
                    Motion::Air {
                        vx: 0.,
                        vy: self.speed,
                    }
                };
                if distance > budget + 0.001 {
                    break;
                }
                budget = (budget - distance).max(0.);
            }
            self.center = goal;
            self.leg += 1;
            if self.leg == 3 {
                // Identical on touching monitors. Skip only the portion with
                // no pixels, including gaps and corner-only configurations.
                self.center = self.entrance;
            }
        }
        let arrived = self.leg == self.path.len();
        let screen = if self.leg < 3 { self.from } else { self.to };
        let width = side * screen.scale;
        let mut rect = Rect::centered_at(self.center, size(width, width));
        if arrived {
            rect = inside(rect, screen.work);
            let dir = if self.center.x < screen.work.center().x {
                1.
            } else {
                -1.
            };
            motion = if rect.bottom() + px(0.75) < screen.work.bottom() {
                Motion::Air {
                    vx: dir * self.speed * 0.5,
                    vy: 0.,
                }
            } else {
                Motion::Walk(dir * self.speed)
            };
        }
        Step {
            rect,
            motion,
            stride,
            arrived,
        }
    }
}

#[derive(Default)]
pub(super) struct Desktop {
    screens: Vec<Monitor>,
    links: Vec<(DisplayId, DisplayId)>,
    visited: Vec<DisplayId>,
    refreshed: Option<Instant>,
    pub revision: u64,
    crossing: Option<Crossing>,
    landing: Option<(DisplayId, Rect, u8)>,
    elapsed: f32,
}

impl Desktop {
    pub fn refresh(&mut self, _w: &Window, cx: &App, now: Instant, force: bool) -> bool {
        if !force
            && self
                .refreshed
                .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(750))
        {
            return false;
        }
        let needs_refit = self.refreshed.is_none();
        self.refreshed = Some(now);
        // GPUI's X11 display is an entire root, not an individual output.
        #[cfg(target_os = "linux")]
        let displays = _w.display(cx).into_iter().collect::<Vec<_>>();
        #[cfg(not(target_os = "linux"))]
        let displays = cx.displays();
        let screens = displays
            .into_iter()
            .filter_map(|d| {
                let (offset, scale) = native::mapping(d.id())?;
                Monitor::new(d.id(), d.bounds(), d.visible_bounds(), offset, scale)
            })
            .collect();
        self.replace(screens) || needs_refit
    }

    fn replace(&mut self, mut screens: Vec<Monitor>) -> bool {
        // Mirrored outputs occupy a single piece of desktop.
        screens.sort_by_key(|s| u64::from(s.id));
        let mut unique = Vec::with_capacity(screens.len());
        for screen in screens {
            if !unique.iter().any(|s: &Monitor| s.frame == screen.frame) {
                unique.push(screen);
            }
        }
        if self.screens == unique {
            return false;
        }
        self.revision = self.revision.wrapping_add(1);
        self.links = links(&unique);
        self.screens = unique;
        self.visited
            .retain(|id| self.screens.iter().any(|s| s.id == *id));
        self.crossing = None;
        self.landing = None;
        self.elapsed = 0.;
        true
    }

    pub fn cancel(&mut self) {
        self.elapsed = 0.;
        self.landing = None;
        if self.crossing.take().is_some() {
            // Refit an interrupted panel, even when paused or awaiting input.
            self.refreshed = None;
        }
    }

    pub fn land(&mut self, id: DisplayId, rect: Rect) {
        self.visit(id);
        self.landing = Some((id, rect, 6));
    }

    // AppKit can defer placement. WM_DPICHANGED can also replace the requested
    // frame with its own suggested size. Wait for both observations, bounded
    // so a compositor refusing a move cannot leave the pet frozen.
    pub fn settling(&self) -> bool {
        self.landing.is_some()
    }

    pub fn settle(&mut self, display: Option<DisplayId>, actual: Rect) -> Option<Rect> {
        let (id, target, attempts) = self.landing.take()?;
        if attempts == 0 || (display == Some(id) && !needs_move(actual, target)) {
            return None;
        }
        self.landing = Some((id, target, attempts - 1));
        Some(target)
    }

    pub fn multiple(&self) -> bool {
        self.screens.len() > 1
    }

    pub fn empty(&self) -> bool {
        self.screens.is_empty()
    }

    pub fn crossing(&self) -> bool {
        self.crossing.is_some()
    }

    pub fn screen(&self, id: DisplayId) -> Option<Monitor> {
        self.screens.iter().copied().find(|s| s.id == id)
    }

    pub fn nearest(&self, at: Pos) -> Option<Monitor> {
        self.screens
            .iter()
            .copied()
            .find(|s| s.frame.contains(&at))
            .or_else(|| {
                let distance = |s: &Monitor| {
                    let (p, _) = gates(s.frame, s.frame, at);
                    length(p - at)
                };
                self.screens
                    .iter()
                    .copied()
                    .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            })
    }

    fn visit(&mut self, id: DisplayId) {
        if self.visited.last() != Some(&id) {
            self.visited.retain(|&i| i != id);
            self.visited.push(id);
        }
    }

    // With least-recently visited neighbors, a hub cannot starve a side branch.
    fn neighbor(&self, here: Monitor, heading: Option<f32>) -> Option<Monitor> {
        self.screens
            .iter()
            .copied()
            .filter(|s| {
                s.id != here.id
                    && heading.is_none_or(|vx| toward(here, *s, vx))
                    && (gap(here.frame, s.frame) < 0.5
                        || self
                            .links
                            .iter()
                            .any(|&edge| edge == (here.id, s.id) || edge == (s.id, here.id)))
            })
            .min_by_key(|s| {
                self.visited
                    .iter()
                    .position(|&id| id == s.id)
                    .map_or(0, |i| i + 1)
            })
    }

    pub fn advance(&mut self, actual: Rect, side: Pixels, motion: Motion, dt: f32) -> Option<Step> {
        if !self.multiple() || self.settling() || !dt.is_finite() || dt <= 0. {
            return None;
        }
        if self.crossing.is_none() {
            self.elapsed += dt.min(0.15);
            let here = self.nearest(actual.center())?;
            self.visit(here.id);
            // A walker at an internal edge can continue immediately in either
            // direction. Periodic directed trips also reach vertical branches.
            let heading = if let Motion::Walk(vx) = motion {
                let remaining = if vx > 0. {
                    here.work.right() - actual.right()
                } else {
                    actual.left() - here.work.left()
                };
                (remaining.as_f32() <= (vx.abs() * dt.min(0.15) + 1.) * here.scale).then_some(vx)
            } else {
                None
            };
            let next = if self.elapsed >= 8. {
                self.elapsed = 0.;
                self.neighbor(here, None)?
            } else {
                self.neighbor(here, Some(heading?))?
            };
            self.crossing = Some(Crossing::new(here, next, actual.center(), side, motion));
        }
        let crossing = self.crossing.as_mut()?;
        let step = crossing.step(dt, side);
        if step.arrived {
            let id = crossing.to.id;
            self.crossing = None;
            self.land(id, step.rect);
        }
        Some(step)
    }
}

fn toward(from: Monitor, to: Monitor, vx: f32) -> bool {
    (vx > 0. && to.frame.left() >= from.frame.right() - px(0.5))
        || (vx < 0. && to.frame.right() <= from.frame.left() + px(0.5))
}

#[cfg(test)]
#[path = "monitor_tests.rs"]
mod tests;
