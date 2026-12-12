//! Window contacts use local offsets so the pet rides a moving or resized frame.
use super::{
    motion::{Motion, Play, inside},
    windows::Surface,
};
use gpui::{Bounds, Pixels, px};

#[derive(Clone, Copy, Debug)]
enum Path {
    Side { right: bool, y: Pixels },
    Roof { x: Pixels, vx: f32 },
}
#[derive(Default)]
pub(super) struct Ledges {
    pub frames: Vec<Surface>,
    contact: Option<(u64, Path)>,
}
impl Ledges {
    pub fn detach(&mut self) {
        self.contact = None;
    }
    pub fn attached(&self) -> bool {
        self.contact.is_some()
    }

    pub fn support(&self) -> Option<u64> {
        self.contact.map(|(id, _)| id)
    }

    // A stationary greeting or dizzy pose still rides its supporting window.
    pub fn follow_roof(&self, mut r: Bounds<Pixels>, area: Bounds<Pixels>) -> Option<Bounds<Pixels>> {
        let (id, Path::Roof { x, .. }) = self.contact? else { return None };
        let i = self.frames.iter().position(|frame| frame.0 == id)?;
        let w = self.frames[i].1;
        if w.size.width < r.size.width || x > w.size.width || x < -r.size.width {
            return None;
        }
        r.origin.x = w.left() + x;
        r.origin.y = w.top() - r.size.height;
        self.clear(i, r, area).then_some(r)
    }

    fn clear(&self, index: usize, rect: Bounds<Pixels>, area: Bounds<Pixels>) -> bool {
        // A foreground window can cover the foothold even if the head is visible.
        let frame = self.frames[index].1;
        let center = rect.center();
        let foothold = gpui::point(
            center.x.clamp(frame.left(), frame.right()),
            center.y.clamp(frame.top(), frame.bottom()),
        );
        inside(rect, area) == rect
            && !self.frames[..index].iter().any(|(_, w)| {
                [center, foothold].iter().any(|p| {
                    p.x > w.left() && p.x < w.right() && p.y > w.top() && p.y < w.bottom()
                })
            })
    }
    fn side_rect(
        mut r: Bounds<Pixels>,
        w: Bounds<Pixels>,
        right: bool,
        y: Pixels,
    ) -> Bounds<Pixels> {
        r.origin.x = if right {
            w.right()
        } else {
            w.left() - r.size.width
        };
        r.origin.y = w.top() + y;
        r
    }
    // The climb command prefers the closest reachable side. If a maximized
    // window leaves no space, the existing screen-wall climb remains available.
    pub fn climb(
        &mut self,
        play: &mut Play,
        r: Bounds<Pixels>,
        a: Bounds<Pixels>,
    ) -> Option<Bounds<Pixels>> {
        let mut best = None;
        let mut score = f32::INFINITY;
        for (i, &(id, w)) in self.frames.iter().enumerate() {
            if w.top() < a.top() + r.size.height
                || w.top() >= a.bottom()
                || w.size.width < r.size.width
            {
                continue;
            }
            for right in [false, true] {
                let y = (r
                    .top()
                    .min(w.bottom() - r.size.height / 2.)
                    .min(a.bottom() - r.size.height)
                    - w.top())
                .max(-r.size.height / 2.);
                let edge = Self::side_rect(r, w, right, y);
                let distance = (edge.left() - r.left()).abs() + (edge.top() - r.top()).abs();
                if distance.as_f32() < score && self.clear(i, edge, a) {
                    best = Some((id, Path::Side { right, y }, edge, right));
                    score = distance.as_f32();
                }
            }
        }
        let (id, path, edge, right) = best?;
        self.contact = Some((id, path));
        play.motion = Motion::Wall {
            left: right,
            release: 0.,
        };
        Some(edge)
    }
    pub fn step(
        &mut self,
        play: &mut Play,
        r: Bounds<Pixels>,
        a: Bounds<Pixels>,
        dt: f32,
    ) -> Bounds<Pixels> {
        if !dt.is_finite() || dt <= 0. {
            return inside(r, a);
        }
        let dt = dt.min(0.15);
        if let Some((id, path)) = self.contact.take() {
            if let Some((i, &(_, w))) = self.frames.iter().enumerate().find(|(_, f)| f.0 == id)
                && w.top() >= a.top() + r.size.height
                && w.size.width >= r.size.width
            {
                let mut next = r;
                let next_path = match path {
                    Path::Side { right, y } => {
                        let y = (y - px(155. * dt))
                            .min(w.size.height - r.size.height / 2.)
                            .max(-r.size.height);
                        next = Self::side_rect(r, w, right, y);
                        if y <= -r.size.height {
                            Path::Roof {
                                x: next.left() - w.left(),
                                vx: if right { -133. } else { 133. },
                            }
                        } else {
                            Path::Side { right, y }
                        }
                    }
                    Path::Roof { x, vx } => {
                        // A greeting can turn either walker around on this roof.
                        let vx = match play.motion {
                            Motion::Walk(speed) => speed,
                            _ => vx,
                        };
                        let x = x + px(vx * dt);
                        next.origin.x = w.left() + x;
                        next.origin.y = w.top() - r.size.height;
                        Path::Roof { x, vx }
                    }
                };
                if self.clear(i, next, a) {
                    match next_path {
                        Path::Side { right, .. } => {
                            play.motion = Motion::Wall {
                                left: right,
                                release: 0.,
                            }
                        }
                        Path::Roof { x, vx } => {
                            if x > w.size.width || x < -r.size.width
                                || (vx > 0. && x == w.size.width)
                                || (vx < 0. && x == -r.size.width)
                            {
                                play.motion = Motion::Air {
                                    vx: vx * 0.55,
                                    vy: 0.,
                                };
                                return next;
                            }
                            play.motion = Motion::Walk(vx);
                        }
                    }
                    self.contact = Some((id, next_path));
                    return next;
                }
            }
            // Minimized, covered, closed, or moved to another display.
            play.motion = Motion::Air { vx: 0., vy: 0. };
            return play.step(r, a, dt);
        }

        let before = play.motion;
        let mut next = play.step(r, a, dt);
        if next.top() >= r.top()
            && matches!(before, Motion::Air { .. } | Motion::Rest | Motion::Walk(_))
        {
            let mut landing: Option<(u64, Bounds<Pixels>, Bounds<Pixels>)> = None;
            for (i, &(id, w)) in self.frames.iter().enumerate() {
                if r.bottom() > w.top()
                    || next.bottom() < w.top()
                    || next.center().x < w.left()
                    || next.center().x > w.right()
                    || w.size.width < r.size.width
                {
                    continue;
                }
                let mut top = next;
                top.origin.y = w.top() - r.size.height;
                if self.clear(i, top, a)
                    && landing.is_none_or(|(_, prev, _)| prev.top() > top.top())
                {
                    landing = Some((id, top, w));
                }
            }
            if let Some((id, top, w)) = landing {
                let vx = if top.center().x < w.center().x {
                    133.
                } else {
                    -133.
                };
                self.contact = Some((
                    id,
                    Path::Roof {
                        x: top.left() - w.left(),
                        vx,
                    },
                ));
                play.motion = Motion::Walk(vx);
                return top;
            }
        }
        if let Motion::Walk(vx) = before
            && next.top() == r.top()
        {
            let right = vx < 0.;
            for (i, &(id, w)) in self.frames.iter().enumerate() {
                if w.top() < a.top() + r.size.height
                    || w.size.width < r.size.width
                    || w.bottom() < next.center().y
                    || w.top() > r.bottom()
                {
                    continue;
                }
                let hit = if right {
                    r.left() >= w.right() && next.left() <= w.right()
                } else {
                    r.right() <= w.left() && next.right() >= w.left()
                };
                if hit {
                    let y = next.top() - w.top();
                    let side = Self::side_rect(next, w, right, y);
                    if self.clear(i, side, a) {
                        play.motion = Motion::Wall {
                            left: right,
                            release: 0.,
                        };
                        self.contact = Some((id, Path::Side { right, y }));
                        next = side;
                        break;
                    }
                }
            }
        }
        next
    }
}

#[cfg(test)]
mod tests {
    use super::{Ledges, Motion, Play};
    use gpui::{Bounds, point, px, size};
    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<gpui::Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }
    #[test]
    fn climbs_either_side_walks_across_then_falls() {
        let a = rect(-1200., 25., 1200., 800.);
        for right in [true, false] {
            let w = rect(-900., 185., 500., 630.);
            let mut scene = Ledges {
                frames: vec![(9, w)],
                ..Default::default()
            };
            let mut p = Play::default();
            let mut r = rect(if right { -395. } else { -1001. }, 729., 96., 96.);
            p.motion = Motion::Walk(if right { -150. } else { 150. });
            r = scene.step(&mut p, r, a, 0.06);
            assert_eq!(
                p.pose(),
                Some(if right { "wall-left" } else { "wall-right" })
            );
            let mut walked = false;
            for _ in 0..620 {
                r = scene.step(&mut p, r, a, 0.02);
                if r.bottom() == w.top() && (r.center().x - w.center().x).abs() < px(4.) {
                    walked = true;
                }
                if !scene.attached() {
                    break;
                }
            }
            assert!(walked && matches!(p.motion, Motion::Air { .. }));
        }
    }
    #[test]
    fn catches_top_tracks_window_and_releases_on_close() {
        let a = rect(0., 0., 1200., 800.);
        let mut scene = Ledges {
            frames: vec![(9, rect(200., 300., 700., 430.))],
            ..Default::default()
        };
        let mut play = Play::default();
        play.motion = Motion::Air { vx: 0., vy: 960. };
        let r = scene.step(&mut play, rect(410., 110., 144., 144.), a, 0.06);
        assert_eq!(r.bottom(), px(300.));
        scene.frames[0].1 = rect(230., 210., 600., 410.);
        let greeting = scene.follow_roof(r, a).unwrap();
        assert_eq!(greeting.bottom(), px(210.));
        assert_eq!(greeting.left(), r.left() + px(30.));
        let moved = scene.step(&mut play, r, a, 0.04);
        assert_eq!(moved.bottom(), px(210.));
        assert!(moved.left() > r.left() + px(30.));
        scene.frames.clear();
        assert!(scene.follow_roof(moved, a).is_none());
        let released = scene.step(&mut play, moved, a, 0.04);
        assert!(!scene.attached() && released.top() > moved.top());
    }
    #[test]
    fn roof_respects_a_turn_and_keeps_elapsed_time() {
        let area = rect(0., 0., 1200., 800.);
        let mut scene = Ledges {
            frames: vec![(7, rect(100., 300., 800., 410.))],
            ..Default::default()
        };
        let mut play = Play::default();
        play.motion = Motion::Air { vx: 0., vy: 480. };
        let r = scene.step(&mut play, rect(310., 190., 96., 96.), area, 0.05);
        assert_eq!(scene.support(), Some(7));
        assert_eq!(scene.step(&mut play, r, area, f32::NAN), r);
        play.motion = Motion::Walk(-135.);
        let next = scene.step(&mut play, r, area, 0.12);
        assert!((next.left() - r.left() + px(16.2)).abs() < px(0.001));
        assert_eq!(play.pose(), Some("walk-left"));
    }

    #[test]
    fn falling_catches_the_first_exposed_roof_independent_of_z_order() {
        let a = rect(0., 0., 1200., 800.);
        let mut scene = Ledges {
            frames: vec![
                (13, rect(110., 290., 600., 430.)),
                (16, rect(200., 238., 600., 400.)),
            ],
            ..Default::default()
        };
        let mut p = Play::default();
        p.motion = Motion::Air { vx: 0., vy: 980. };
        let landed = scene.step(&mut p, rect(450., 120., 96., 96.), a, 0.1);
        assert_eq!(landed.bottom(), px(238.));
        // Only the bottom eight pixels of the sprite are covered.
        scene.frames.insert(0, (18, rect(350., 230., 450., 410.)));
        let dropped = scene.step(&mut p, landed, a, 0.04);
        assert!(!scene.attached() && dropped.top() > landed.top());
    }

    #[test]
    fn covered_or_maximized_windows_do_not_trap_the_pet() {
        let a = rect(0., 0., 1200., 800.);
        let mut scene = Ledges {
            frames: vec![(7, a), (8, rect(200., 240., 700., 500.))],
            ..Default::default()
        };
        let mut p = Play::default();
        let r = rect(420., 704., 96., 96.);
        assert!(scene.climb(&mut p, r, a).is_none());
        scene.frames.remove(0);
        assert!(scene.climb(&mut p, r, a).is_some());
    }
}
