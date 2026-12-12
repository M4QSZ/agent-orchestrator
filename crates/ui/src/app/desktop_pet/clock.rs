//! Independent movement clock for inactive floating windows.
use super::*;

// Use the actual display for motion, including when the window crosses screens.
// A stalled compositor must not turn background idle time into a busy loop.
pub(super) fn cadence(hint_ms: u64, refresh: impl FnOnce() -> Option<Duration>) -> Duration {
    let hint = Duration::from_millis(hint_ms);
    if hint_ms != 16 {
        return hint;
    }
    refresh().filter(|interval| !interval.is_zero()).unwrap_or(hint)
        .clamp(Duration::from_millis(1), Duration::from_millis(50))
}

impl DesktopPet {
    pub(in super::super) fn start(w: &Window, cx: &mut Context<Self>) {
        let view = cx.weak_entity();
        let id = view.entity_id();
        let panel = windows::Screen::for_window(w, cx).map(|screen| screen.pet);
        let group = cx.default_global::<Companions>();
        group.pets.push((view, panel));
        let samples = group.samples.clone();
        cx.on_release(move |_, cx| {
            if cx.has_global::<Companions>() {
                let group = cx.global_mut::<Companions>();
                group.pets.retain(|(other, _)| other.entity_id() != id);
                if group.pets.is_empty() {
                    group.samples = Default::default();
                }
            }
        }).detach();
        // Keep climb targets current while the menu is open. Sample off the UI thread.
        cx.spawn_in(w, async move |weak, cx| {
            loop {
                let Ok(state) = weak.update_in(cx, |this, w, cx| {
                    let s = &this.stage;
                    let choosing_action = s.open && !s.paused && !s.perched && !s.awaiting_permission;
                    if !(s.free() || s.dragging || choosing_action) || (cx.reduce_motion() && !s.ledges.attached()) {
                        return None;
                    }
                    let idle = !s.dragging && (choosing_action || s.play.motion == Motion::Rest || s.hello.pose().is_some());
                    Some((windows::Screen::for_window(w, cx), s.app_only, idle))
                }) else {
                    break;
                };
                if let Some((screen, app_only, _)) = state {
                    let mut frames = if let Some(screen) = screen.filter(|_| !app_only) {
                        let samples = samples.clone();
                        cx.background_executor()
                            .spawn(async move { samples.read(screen) })
                            .await
                    } else {
                        Vec::new()
                    };
                    if weak
                        .update_in(cx, |this, w, cx| {
                            if windows::Screen::for_window(w, cx) != screen
                                || this.stage.app_only != app_only
                            {
                                return;
                            }
                            let area = work_area(w, cx);
                            let pets = &cx.global::<Companions>().pets;
                            frames.retain(|(id, r)| {
                                r.intersects(&area) && !pets.iter().any(|(_, panel)| *panel == Some(*id))
                            });
                            let display = w.display(cx).map(|d| d.id());
                            if let Ok(Some((host, edges))) = cx.update_window(this.main, |_, main, cx| {
                                (main.is_visible() && main.display(cx).map(|d| d.id()) == display).then(|| {
                                    let id = windows::Screen::for_window(main, cx).map_or(0, |s| s.pet);
                                    ((id, main.bounds()), crate::pet_surfaces::edges(main, cx).to_vec())
                                })
                            }) {
                                crate::pet_surfaces::merge(&mut frames, host, edges);
                            }
                            this.stage.ledges.frames = frames;
                        })
                        .is_err()
                    {
                        break;
                    }
                }
                cx.background_executor()
                    .timer(Duration::from_millis(match state {
                        Some((_, _, false)) => 160,
                        Some((_, _, true)) => 550,
                        None => 360,
                    }))
                    .await;
            }
        })
        .detach();
        cx.spawn_in(w, async move |weak, cx| {
            let mut delay = Duration::from_millis(120);
            let mut previous = None;
            let mut was_greeting = false;
            let mut drag_sample = None;
            let mut next_meeting = Instant::now();
            let mut next_stack_check = Instant::now();
            let mut blocked_steps = 0;
            let mut resize_ticks = 0;
            let mut last = Instant::now();
            loop {
                cx.background_executor()
                    .timer(delay)
                    .await;
                let dt = last.elapsed().as_secs_f32();
                last = Instant::now();
                let Ok(next_delay) = weak.update_in(cx, |this, w, cx| {
                    let s = &mut this.stage;
                    if last >= next_stack_check {
                        native::maintain(w);
                        next_stack_check = last + Duration::from_millis(1250);
                    }
                    // AppKit can report the old chat window for one event-loop turn.
                    // Never move or feed a 332px bubble back into sprite physics.
                    let resizing = !s.open && w.bounds().size.width > s.side() + px(1.);
                    if !resizing {
                        resize_ticks = 0;
                    } else if resize_ticks < 6 {
                        resize_ticks += 1;
                        if resize_ticks == 4 {
                            native::place(w, super::sprite_bounds(w.bounds(), s.side()), cx);
                        }
                        return cadence(16, || w.refresh_interval(cx));
                    }
                    let reduced = cx.reduce_motion();
                    let walking = matches!(s.play.motion, Motion::Walk(_))
                        && s.reaction.is_none() && s.hello.pose().is_none();
                    let mut changed = !reduced && !walking && s.clock.tick();
                    if s.reaction.is_some_and(|(_, until)| Instant::now() >= until) {
                        s.reaction = None;
                        changed = true;
                    }
                    if s.dragging {
                        // A native drag can consume the mouse-up event. On compositors
                        // without button state, wait for placement to settle.
                        let pos = w.bounds().origin;
                        let pointer = native::drag_pointer(w);
                        let at = pointer.map_or(pos + s.anchor, |(_, x, y)| pos + point(px(x), px(y)));
                        let delta = at - s.drag_pos;
                        s.drag_pos = at;
                        if !reduced && !s.paused && !s.dizzy
                            && s.shake.sample(last, delta.x.as_f32(), delta.y.as_f32()) {
                            s.dizzy = true;
                            changed = true;
                        }
                        let (prev, since) = drag_sample.get_or_insert((pos, Instant::now()));
                        if *prev != pos {
                            *prev = pos;
                            *since = Instant::now();
                        }
                        if pointer.map_or_else(|| since.elapsed() < Duration::from_millis(220), |p| p.0) {
                            // Native modal move loops can swallow all intermediate events.
                            // Follow the pointer from our own timer where button state is available.
                            if pointer.is_some() {
                                let mut r = w.bounds();
                                r.origin = at - s.anchor;
                                if r.origin != pos { native::place(w, r, cx); }
                            }
                            if changed { cx.notify(); }
                            return cadence(16, || w.refresh_interval(cx));
                        }
                        drag_sample = None;
                        s.release_drag(last, reduced);
                        s.travel = motion::Travel::default();
                        let mut released = w.bounds();
                        if pointer.is_some() {
                            released.origin = at - s.anchor;
                        }
                        if s.open {
                            let rect = s.layout(released, work_area(w, cx), false, s.large);
                            native::place(w, rect, cx);
                            w.blur(cx);
                            cx.notify();
                            return cadence(16, || w.refresh_interval(cx));
                        }
                        if released.origin != pos {
                            let rect = inside(released, work_area(w, cx));
                            native::place(w, rect, cx);
                            cx.notify();
                            return cadence(16, || w.refresh_interval(cx));
                        }
                        changed = true;
                    }
                    // Pin mode follows the owning window alone.
                    if s.perched && !s.open && !s.paused && s.pressed.is_none() {
                        let display = w.display(cx).map(|d| d.id());
                        if let Ok(Some((_, main))) = cx.update_window(this.main, |_, main, cx| {
                            (main.is_visible() && main.display(cx).map(|d| d.id()) == display).then(
                                || {
                                    (
                                        windows::Screen::for_window(main, cx).map_or(0, |s| s.pet),
                                        main.bounds(),
                                    )
                                },
                            )
                        }) {
                            let area = work_area(w, cx);
                            let mut r = w.bounds();
                            r.origin.x = main.right() - r.size.width - px(24.);
                            r.origin.y = if main.top() - area.top() >= s.side() {
                                main.top() - s.side() + px(6.)
                            } else {
                                main.bottom() - s.side()
                            };
                            r = inside(r, area);
                            if r != w.bounds() {
                                native::place(w, r, cx)
                            }
                        }
                    }
                    let mut moving = false;
                    // Some window managers enforce a minimum panel width.
                    // Keep the physics square even if the OS retains extra padding.
                    let current = if resizing {
                        super::sprite_bounds(w.bounds(), s.side())
                    } else {
                        w.bounds()
                    };
                    let area = work_area(w, cx);
                    let above_floor = current.bottom() + px(0.75) < area.bottom();
                    if reduced || !s.free() {
                        s.position = None;
                        s.hello.clear();
                    } else if last >= next_meeting {
                        next_meeting = last + Duration::from_millis(120);
                        s.position = None;
                        if s.sociable() && cx.global::<Companions>().pets.len() > 1
                            && (!above_floor || s.ledges.attached())
                        {
                            s.position = w.display(cx).map(|d| (d.id(), current));
                            changed |= s.greet(this.main, cx);
                        }
                    }
                    let mut greeting = s.hello.hold(&mut s.play);
                    let recovering = matches!(s.reaction, Some(("dizzy", _)));
                    if s.free() && (greeting || recovering) && s.ledges.attached() {
                        if let Some(next) = s.ledges.follow_roof(current, area) {
                            if next != current {
                                native::place(w, next, cx);
                            }
                        } else {
                            s.ledges.detach();
                            s.hello.clear();
                            greeting = false;
                            s.play.motion = Motion::Air { vx: 0., vy: 0. };
                        }
                    }
                    changed |= greeting != was_greeting;
                    was_greeting = greeting;
                    let falling = matches!(s.play.motion, Motion::Air { .. })
                        || (above_floor && !s.ledges.attached());
                    if s.free() && !greeting && (!recovering || falling)
                        && (!reduced || s.play.motion != Motion::Rest || above_floor)
                    {
                        // Stop retrying if a compositor forbids programmatic placement.
                        if previous == Some(current.origin) {
                            blocked_steps += 1;
                        } else {
                            blocked_steps = 0;
                        }
                        if blocked_steps >= 24 {
                            s.ledges.detach();
                            s.play.rest();
                            s.blocked = true;
                            changed = true;
                        } else {
                            let before = s.play.pose();
                            let origin = s.travel.origin(current);
                            let motion = s.play.motion;
                            let next = s.ledges.step(&mut s.play, origin, area, dt);
                            s.travel.record(current, next);
                            moving = s.play.motion != Motion::Rest;
                            if !reduced && let Motion::Walk(vx) = motion {
                                let side = s.side().as_f32();
                                changed |= s.stride.advance(vx * dt.min(0.15), side);
                            }
                            changed |= before != s.play.pose();
                            if next != current {
                                native::place(w, next, cx);
                            }
                            previous = moving.then_some(current.origin);
                        }
                    }
                    if !moving {
                        s.travel = motion::Travel::default();
                        previous = None;
                        blocked_steps = 0;
                    }
                    if !moving && !s.paused && !reduced && !greeting
                        && !s.awaiting_permission && s.reaction.is_none()
                    {
                        let (x, y) = native::cursor(w);
                        let axis = |p: f32| {
                            if p < -20. {
                                0
                            } else if p > 20. {
                                2
                            } else {
                                1
                            }
                        };
                        let gaze = axis(x - s.offset.as_f32() - s.side().as_f32() / 2.)
                            + 3 * axis(
                                y - if s.open && !s.below { HEIGHT } else { 0. }
                                    - s.side().as_f32() * 0.42,
                            );
                        changed |= gaze != s.gaze;
                        s.gaze = gaze;
                    }
                    if changed {
                        cx.notify()
                    }
                    // Stationary reactions still tick Playback. Only physical
                    // movement or a pointer gesture needs the fast timer.
                    cadence(s.tick_delay(moving, greeting, reduced), || w.refresh_interval(cx))
                }) else {
                    break;
                };
                delay = next_delay.saturating_sub(last.elapsed()).max(Duration::from_millis(1));
            }
        })
        .detach();
    }
}
