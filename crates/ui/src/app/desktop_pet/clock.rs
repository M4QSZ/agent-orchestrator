//! Independent movement clock for inactive floating windows.
use super::monitors::needs_move;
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

// Leave headroom for the main window on high refresh displays. The movement
// integrator uses elapsed time, so speed is independent of the paint budget.
pub(super) fn budget(count: usize, dragging: bool, delay: Duration) -> Duration {
    if dragging || count < 2 { return delay; }
    delay.max(Duration::from_millis(match count {
        2..=3 => 16,
        4..=7 => 25,
        _ => 33,
    }))
}

impl DesktopPet {
    pub(in super::super) fn start(w: &Window, main: AnyWindowHandle, cx: &mut Context<Self>) {
        let id = cx.entity_id();
        let panel = windows::Screen::for_window(w, cx).map(|screen| screen.pet);
        let group = cx.default_global::<Companions>();
        group.pets.push(Member { id, panel, main, pinned: None, social: Social::default() });
        let samples = group.samples.clone();
        cx.on_release(move |_, cx| {
            if cx.has_global::<Companions>() {
                let group = cx.global_mut::<Companions>();
                group.pets.retain(|m| m.id != id);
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
                    if s.desktop.empty() || s.desktop.crossing() || s.desktop.settling()
                        || !(s.free() || s.dragging || choosing_action)
                        || cx.reduce_motion()
                    {
                        return None;
                    }
                    let idle = !s.dragging && (choosing_action || s.play.motion == Motion::Rest || s.hello.pose().is_some());
                    Some((windows::Screen::for_window(w, cx), s.app_only, idle, s.desktop.revision))
                }) else {
                    break;
                };
                if let Some((screen, app_only, _, revision)) = state {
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
                            if cx.reduce_motion() || windows::Screen::for_window(w, cx) != screen
                                || this.stage.app_only != app_only
                                || this.stage.desktop.revision != revision
                                || this.stage.desktop.crossing() || this.stage.desktop.settling()
                            {
                                return;
                            }
                            let area = work_area(w, cx);
                            let pets = &cx.global::<Companions>().pets;
                            frames.retain(|(id, r)| {
                                r.intersects(&area) && !pets.iter().any(|m| m.panel == Some(*id))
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
                            this.stage.frames_display = display;
                            this.stage.ledges.frames = frames;
                        })
                        .is_err()
                    {
                        break;
                    }
                }
                cx.background_executor()
                    .timer(Duration::from_millis(match state {
                        Some((_, _, false, _)) => 160,
                        Some((_, _, true, _)) => 550,
                        None => 2000,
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
            let mut group_size = 1;
            let mut dragging = false;
            loop {
                cx.background_executor()
                    .timer(delay)
                    .await;
                let dt = last.elapsed().as_secs_f32();
                last = Instant::now();
                let Ok(next_delay) = weak.update_in(cx, |this, w, cx| {
                    if let Some(flight_delay) = this.step_portal_flight(last, w, cx) {
                        return cadence(flight_delay, || w.refresh_interval(cx));
                    }
                    let s = &mut this.stage;
                    let reduced = cx.reduce_motion();
                    // Keep the pet's physical position and size. Only the open
                    // controls resize smoothly (zoom changes or latest-reply expansion).
                    let zoom_changed = s.open && !s.dragging && s.panel_zoom != crate::readability::zoom_factor();
                    let expanding = s.open && !s.dragging && s.step_bubble_height(dt, reduced);
                    if zoom_changed || expanding {
                        let bounds = s.layout(w.bounds(), work_area(w, cx), true, s.large);
                        native::place(w, bounds, cx);
                        cx.notify();
                    }
                    let group = cx.global_mut::<Companions>();
                    group_size = group.pets.len();
                    dragging = s.dragging || s.pressed.is_some();
                    if let Some(me) = group.pets.iter_mut().find(|m| m.id == id) {
                        me.pinned = s.perched.then(|| s.side());
                        if reduced || !s.sociable() || s.desktop.crossing() || s.desktop.settling() {
                            me.social = Social::default();
                        }
                    }
                    if last >= next_stack_check {
                        native::maintain(w);
                        next_stack_check = last + Duration::from_millis(1250);
                    }
                    let stopped = reduced && s.stop_autonomous_motion();
                    if !s.free() && s.desktop.crossing() {
                        s.play.rest();
                        s.desktop.cancel();
                    }
                    // Refit even a paused pet, an open bubble or a stalled
                    // panel after monitor removal or work area / DPI changes.
                    let revision = s.desktop.revision;
                    let crossing = s.desktop.crossing();
                    if s.desktop.refresh(w, cx, last, false) {
                        if crossing || s.ledges.attached() { s.play.rest(); }
                        s.clear_surface();
                        if s.desktop.revision != revision { s.blocked = false; }
                        blocked_steps = 0;
                        previous = None;
                        if !s.dragging && s.pressed.is_none() {
                            let actual = native::global_bounds(w);
                            if let Some(screen) = s.desktop.nearest(actual.center()) {
                                let fit = screen.fit(actual, s.panel_size());
                                if needs_move(actual, fit) {
                                    s.desktop.land(screen.id, fit);
                                    native::place_global(w, fit, cx);
                                    return cadence(16, || w.refresh_interval(cx));
                                }
                            }
                        }
                    }
                    // No active displays during sleep. Don't invent a primary
                    // screen or integrate a long step on wake.
                    if s.desktop.empty() {
                        return Duration::from_millis(2000);
                    }
                    if s.desktop.settling() {
                        let actual = native::global_bounds(w);
                        let display = w.display(cx).map(|d| d.id());
                        if let Some(target) = s.desktop.settle(display, actual) {
                            if needs_move(actual, target) {
                                native::place_global(w, target, cx);
                            }
                            return cadence(16, || w.refresh_interval(cx));
                        }
                    }
                    // AppKit can report the old chat window for one event-loop turn.
                    // Never move or feed a 332px bubble back into sprite physics.
                    let resizing = !s.open && !s.dragging && !s.desktop.crossing()
                        && w.bounds().size.width > s.side() + px(1.);
                    if !resizing {
                        resize_ticks = 0;
                    } else if resize_ticks < 6 {
                        resize_ticks += 1;
                        if resize_ticks == 4 {
                            native::place(w, super::sprite_bounds(w.bounds(), s.side()), cx);
                        }
                        return cadence(16, || w.refresh_interval(cx));
                    }
                    let walking = matches!(s.play.motion, Motion::Walk(_))
                        && s.reaction.is_none() && s.hello.pose().is_none();
                    let mut changed = stopped || (!reduced && !walking && s.clock.tick());
                    if s.reaction.is_some_and(|(_, until)| Instant::now() >= until) {
                        s.reaction = None;
                        changed = true;
                    }
                    // A fast movement can leave the tiny panel before GPUI's
                    // first mouse-move. Poll the same global point.
                    if let Some(anchor) = s.pressed
                        && let Some((true, x, y)) = native::drag_pointer(w)
                    {
                        let delta = point(px(x), px(y)) - s.drag_pos;
                        let scale = s.desktop.nearest(s.drag_pos).map_or(1., |d| d.scale);
                        if delta.x.abs() + delta.y.abs() > px(4. * scale) {
                            s.drag_from_desktop(anchor, &this.preference);
                            super::super::play_sound_for_pet(&this.owner, this.thread, &this.pet, orchestrator_runtime::ui_sounds::SoundCue::PetGrab, cx);
                            changed = true;
                        }
                    }
                    if s.dragging {
                        let actual = native::global_bounds(w);
                        let pointer = native::drag_pointer(w);
                        let at = pointer.map_or_else(
                            || {
                                let scale = s.desktop.nearest(actual.center()).map_or(1., |d| d.scale);
                                actual.origin + s.anchor * scale
                            },
                            |(_, x, y)| point(px(x), px(y)),
                        );
                        let delta = at - s.drag_pos;
                        s.drag_pos = at;
                        let (prev, since) = drag_sample.get_or_insert((actual.origin, last));
                        if *prev != actual.origin {
                            *prev = actual.origin;
                            *since = last;
                        }
                        let held = pointer.map_or_else(|| since.elapsed() < Duration::from_millis(220), |p| p.0);
                        if !held {
                            // The last pointer sample decides the release monitor,
                            // even if GPUI hasn't delivered the screen change yet.
                            s.desktop.refresh(w, cx, last, true);
                        }
                        let Some(screen) = s.desktop.nearest(at) else {
                            return Duration::from_millis(200);
                        };
                        let delta = delta / screen.scale;
                        if !reduced && !s.paused && !s.dizzy
                            && s.shake.sample(last, delta.x.as_f32(), delta.y.as_f32()) {
                            s.dizzy = true;
                            super::super::play_sound_for_pet(&this.owner, this.thread, &this.pet, orchestrator_runtime::ui_sounds::SoundCue::PetDizzy, cx);
                            changed = true;
                        }
                        if held {
                            if pointer.is_some() {
                                let r = screen.dragged(at, s.anchor, s.panel_size());
                                if needs_move(actual, r) { native::place_global(w, r, cx); }
                            }
                            if changed { cx.notify(); }
                            return cadence(16, || w.refresh_interval(cx));
                        }
                        drag_sample = None;
                        previous = None;
                        blocked_steps = 0;
                        let was_dizzy = s.dizzy;
                        s.release_drag(last, reduced);
                        if !was_dizzy {
                            super::super::play_sound_for_pet(&this.owner, this.thread, &this.pet, orchestrator_runtime::ui_sounds::SoundCue::PetLand, cx);
                        }
                        s.travel = motion::Travel::default();
                        if s.frames_display != Some(screen.id) {
                            s.clear_surface();
                        }
                        let was_open = s.open;
                        let rect = s.drop_on(screen, at);
                        s.desktop.land(screen.id, rect);
                        if needs_move(actual, rect) {
                            native::place_global(w, rect, cx);
                        }
                        if was_open { w.blur(cx); }
                        cx.notify();
                        return cadence(16, || w.refresh_interval(cx));
                    }
                    // Pausing animation does not release a pinned slot.
                    if s.perched && !s.open && s.pressed.is_none() {
                        if let Ok(Some((main, display))) = cx.update_window(this.main, |_, main, cx| {
                            if !main.is_visible() { return None; }
                            Some((main.bounds(), main.display(cx)?.id()))
                        }) && let Some(screen) = s.desktop.screen(display) {
                            let pets = cx.global::<Companions>().pets.iter()
                                .filter(|m| m.main == this.main)
                                .filter_map(|m| m.pinned.map(|side| (m.id == id, side)));
                            if let Some(rect) = pinned_bounds(main, screen.area(), pets) {
                                let rect = screen.global(inside(rect, screen.area()));
                                if needs_move(native::global_bounds(w), rect) {
                                    native::place_global(w, rect, cx);
                                }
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
                    // During a crossing, never feed a half-visible frame to
                    // the single-screen collision solver or stale window ledges.
                    if !reduced && s.free() && s.desktop.multiple()
                        && s.reaction.is_none() && s.hello.pose().is_none()
                        && (s.desktop.crossing() || (matches!(s.play.motion, Motion::Rest | Motion::Walk(_))
                            && !above_floor && !s.ledges.attached()))
                    {
                        let actual = native::global_bounds(w);
                        let side = s.side();
                        let continuing = s.desktop.crossing();
                        // Detect the edge on the same fractional step as Play.
                        // The native frame can lag the last requested position.
                        let predicted = s.travel.origin(current);
                        let origin = if !continuing && predicted != current {
                            s.desktop.nearest(actual.center()).map_or(actual, |m| m.global(predicted))
                        } else {
                            actual
                        };
                        if let Some(step) = s.desktop.advance(origin, side, s.play.motion, dt) {
                            if !continuing {
                                s.clear_surface();
                                previous = None;
                            }
                            blocked_steps = if previous == Some(actual.origin) { blocked_steps + 1 } else { 0 };
                            if blocked_steps >= 24 {
                                s.desktop.cancel();
                                s.play.rest();
                                s.blocked = true;
                                cx.notify();
                                return Duration::from_millis(120);
                            }
                            let before = s.play.pose();
                            s.play.motion = step.motion;
                            changed |= s.stride.advance(step.stride, side.as_f32());
                            changed |= before != s.play.pose();
                            if needs_move(actual, step.rect) {
                                native::place_global(w, step.rect, cx);
                            }
                            previous = (!step.arrived).then_some(actual.origin);
                            if step.arrived {
                                s.clear_surface();
                                blocked_steps = 0;
                            }
                            if changed { cx.notify(); }
                            return cadence(16, || w.refresh_interval(cx));
                        }
                    }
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
                        }
                        if group_size > 1 && s.greet(this.main, cx) {
                            super::super::play_sound_for_pet(&this.owner, this.thread, &this.pet, orchestrator_runtime::ui_sounds::SoundCue::PetGreet, cx);
                            changed = true;
                        }
                    }
                    let mut greeting = s.hello.hold(&mut s.play);
                    let recovering = matches!(s.reaction, Some(("dizzy", _)));
                    if !reduced && s.free() && (greeting || recovering) && s.ledges.attached() {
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
                    if !reduced && s.free() && !greeting && (!recovering || falling) {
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
                                y - if s.open && !s.below {
                                    s.current_bubble_height() * s.panel_zoom
                                } else {
                                    0.
                                }
                                    - s.side().as_f32() * 0.42,
                            );
                        changed |= gaze != s.gaze;
                        s.gaze = gaze;
                    }
                    if changed {
                        cx.notify()
                    }
                    // Stationary reactions still tick Playback. Only physical
                    // movement, smooth card expansion, or a pointer gesture needs the fast timer.
                    // Park (>=2s) when paused or reduce_motion is active with no interaction;
                    // otherwise back off to 250ms when resting/stationary to cut idle CPU wakeups.
                    let animating_card = expanding || s.is_expanding();
                    let base_ms = s.tick_delay(moving || animating_card, greeting, reduced);
                    let fully_stationary = !moving
                        && !animating_card
                        && !greeting
                        && !s.dragging
                        && s.pressed.is_none()
                        && s.reaction.is_none()
                        && matches!(s.play.motion, Motion::Rest);
                    let hint_ms = if fully_stationary
                        && (s.paused || reduced)
                        && !s.desktop.crossing()
                        && !s.desktop.settling()
                    {
                        base_ms.max(2000)
                    } else if fully_stationary && base_ms < 250 {
                        250
                    } else {
                        base_ms
                    };
                    cadence(hint_ms, || w.refresh_interval(cx))
                }) else {
                    break;
                };
                let budget = budget(group_size, dragging, next_delay);
                // Under load never spin trying to make up missed frames.
                delay = budget.saturating_sub(last.elapsed()).max(budget / 4);
            }
        })
        .detach();
    }
}
