use super::super::Stage;
use super::*;

fn pos(x: f32, y: f32) -> Pos {
    point(px(x), px(y))
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(pos(x, y), size(px(w), px(h)))
}

// Model the exact GPUI CE conventions. Quartz coordinates have a separate
// display origin. Win32 divides even negative virtual origins by the DPI.
fn mac(id: u64, x: f32, y: f32, w: f32, h: f32) -> Monitor {
    Monitor::new(
        id.into(),
        rect(0., 0., w, h),
        rect(0., 24., w, h - 64.),
        pos(x, y),
        1.,
    )
    .unwrap()
}
fn win(id: u64, physical: Rect, scale: f32) -> Monitor {
    let logical = physical.map(|v| v / scale);
    Monitor::new(id.into(), logical, logical, Pos::default(), scale).unwrap()
}
fn sprite(m: Monitor, side: f32) -> Rect {
    let width = px(side * m.scale);
    Rect::new(
        point(m.work.center().x - width / 2., m.work.bottom() - width),
        size(width, width),
    )
}

#[test]
fn negative_quartz_origins_do_not_double_apply_retina_scale() {
    let screen = mac(2, -1440., -340., 1440., 900.);
    assert_eq!(screen.area(), rect(0., 24., 1440., 836.));
    assert_eq!(screen.work, rect(-1440., -316., 1440., 836.));
    let local = rect(40., 92., 96., 96.);
    assert_eq!(screen.global(local), rect(-1400., -248., 96., 96.));
    assert_eq!(screen.local(screen.global(local)), local);
}

#[test]
fn cursor_chooses_destination_before_window_changes_dpi() {
    let mut desk = Desktop::default();
    let left = win(1, rect(-1920., -480., 1920., 1440.), 1.5);
    let right = win(2, rect(0., 0., 1600., 1000.), 1.);
    desk.replace(vec![right, left]);
    let anchor = pos(12., 30.);
    let side = size(px(96.), px(96.));
    for at in [
        pos(-1., 200.),
        pos(-1200., -200.),
        pos(0., 180.),
        pos(101., 80.),
    ] {
        let screen = desk.nearest(at).unwrap();
        assert_eq!(screen, if at.x < px(0.) { left } else { right });
        let raw = screen.dragged(at, anchor, side);
        assert_eq!(raw.origin + anchor * screen.scale, at);
        let dropped = screen.fit(raw, side);
        assert_eq!(dropped.size.width, px(96. * screen.scale));
        assert_eq!(inside(dropped, screen.work), dropped);
    }
    assert_eq!(desk.nearest(pos(30., -450.)), Some(left));
}

#[test]
fn dragging_open_chat_uses_sprite_anchor_and_closes_inside_target() {
    let mut stage = Stage::new();
    let a = mac(1, 0., 0., 1280., 800.);
    let b = win(2, rect(-1440., -260., 1440., 1200.), 1.5);
    let mut start = sprite(a, 96.);
    start.origin.x = px(0.);
    stage.layout(start, a.area(), true, false);
    assert!(!stage.below);
    stage.begin_drag(point(
        stage.offset + px(30.),
        px(super::super::HEIGHT + 40.),
    ));
    let at = pos(-450., 300.);
    let target = stage.drop_on(b, at);
    assert!(!stage.open);
    assert_eq!(target.origin + pos(30., 40.) * b.scale, at);
    assert_eq!(target.size.width, px(144.));
    stage.anchor = pos(60., 50.);
    assert_eq!(
        stage.drop_on(b, pos(-1., -259.)),
        rect(-144., -260., 144., 144.)
    );
}

#[test]
fn a_walk_crosses_the_seam_without_a_sprite_width_jump_or_stale_rebase() {
    let a = mac(1, -1280., 0., 1280., 800.);
    let b = mac(2, 0., 0., 1280., 800.);
    let mut desk = Desktop::default();
    desk.replace(vec![a, b]);
    let start = rect(-96., 664., 96., 96.);
    let mut prev = start;
    let mut straddled = false;
    for _ in 0..60 {
        // Even a delayed compositor must not pull the path back to screen A.
        let step = desk
            .advance(start, px(96.), Motion::Walk(150.), 0.016)
            .unwrap();
        let dx = (step.rect.left() - prev.left()).as_f32();
        assert!(dx > 0. && dx <= 2.401);
        assert_eq!(step.rect.bottom(), a.work.bottom());
        assert_eq!(step.motion, Motion::Walk(150.));
        straddled |= step.rect.left() < px(0.) && step.rect.right() > px(0.);
        if step.arrived {
            assert!(straddled && !desk.crossing());
            assert_eq!(step.rect.left(), px(0.));
            return;
        }
        prev = step.rect;
    }
    panic!("blocked at a shared edge");
}

#[test]
fn staggered_floors_climb_then_fall_in_reverse_without_crossing_a_hole() {
    let a = mac(1, -1000., 300., 1000., 900.);
    let b = mac(2, 0., -300., 1280., 920.);
    let mut climbed = false;
    for (from, to) in [(a, b), (b, a)] {
        let mut trip = Crossing::new(
            from,
            to,
            sprite(from, 144.).center(),
            px(144.),
            Motion::Rest,
        );
        for i in 0..600 {
            let old = trip.center;
            let step = trip.step([0.016, 0.03, 0.05][i % 3], px(144.));
            assert!(length(step.rect.center() - old) < 9.);
            assert!(step.rect.intersects(&a.frame) || step.rect.intersects(&b.frame));
            climbed |= matches!(step.motion, Motion::Wall { .. });
            if step.arrived {
                assert_eq!(inside(step.rect, to.work), step.rect);
                if to == a {
                    assert!(matches!(step.motion, Motion::Air { .. }));
                }
                break;
            }
        }
        assert_eq!(trip.leg, trip.path.len());
    }
    assert!(climbed);
}

#[test]
fn automatic_tour_reaches_every_branch_including_vertical_and_separated_displays() {
    let screens = [
        win(1, rect(0., 0., 1200., 900.), 1.25),
        win(2, rect(-960., 100., 960., 720.), 1.5),
        win(3, rect(1200., 0., 1400., 900.), 2.),
        win(4, rect(200., -768., 960., 768.), 1.),
        win(5, rect(100., 1080., 900., 720.), 1.5),
    ];
    let mut desk = Desktop::default();
    desk.replace(screens.to_vec());
    let mut r = sprite(screens[0], 96.);
    let mut arrivals = [0; 5];
    for _ in 0..6000 {
        if let Some(step) = desk.advance(r, px(96.), Motion::Rest, 0.1) {
            r = step.rect;
            assert!(screens.iter().any(|m| r.intersects(&m.frame)));
            if step.arrived {
                let target = desk.nearest(r.center()).unwrap();
                assert!(desk.settle(Some(target.id), r).is_none());
                arrivals[u64::from(target.id) as usize - 1] += 1;
                assert_eq!(inside(r, target.work), r);
                assert_eq!(r.size.width, px(96. * target.scale));
                // Simulate settling before the next interval of free play.
                r = sprite(target, 96.);
            }
        }
    }
    assert!(arrivals.iter().all(|&n| n >= 2), "{arrivals:?}");
}

#[test]
fn unplug_while_crossing_rehomes_a_large_panel_and_forgets_the_old_route() {
    let a = mac(1, 0., 0., 1280., 900.);
    let b = win(2, rect(-1600., -800., 1600., 1000.), 2.);
    let mut desk = Desktop::default();
    desk.replace(vec![a, b]);
    let old = rect(-1500., -780., 288., 288.);
    desk.elapsed = 9.;
    assert!(desk.advance(old, px(144.), Motion::Rest, 0.016).is_some());
    assert!(desk.crossing());
    assert!(!desk.replace(vec![b, a]));
    assert!(desk.crossing());
    assert!(desk.replace(vec![a]));
    assert!(!desk.crossing());
    let survivor = desk.nearest(old.center()).unwrap();
    assert_eq!(survivor, a);
    assert_eq!(
        survivor.fit(old, size(px(144.), px(144.))),
        rect(0., 24., 144., 144.)
    );
    assert!(desk.advance(old, px(144.), Motion::Rest, 0.1).is_none());
    assert!(desk.replace(vec![]));
    assert!(desk.nearest(old.center()).is_none());
    assert!(desk.replace(vec![a, b]));
    assert_eq!(desk.nearest(old.center()), Some(b));
}

#[test]
fn dpi_change_without_new_id_invalidates_the_route_and_mirrors_are_one_screen() {
    let a = win(1, rect(0., 0., 1600., 900.), 1.);
    let b = win(2, rect(1600., 0., 1600., 900.), 1.);
    let mut desk = Desktop::default();
    desk.replace(vec![
        a,
        Monitor {
            id: DisplayId::new(3),
            ..a
        },
    ]);
    assert!(!desk.multiple());
    desk.replace(vec![a, b]);
    let at_edge = rect(1504., 804., 96., 96.);
    assert!(
        desk.advance(at_edge, px(96.), Motion::Walk(126.), 0.016)
            .is_some()
    );
    assert!(desk.crossing());
    let updated = win(2, b.frame, 1.25);
    assert!(desk.replace(vec![a, updated]));
    assert!(!desk.crossing());
    assert_eq!(desk.screen(b.id).unwrap().scale, 1.25);
    assert!(
        desk.advance(at_edge, px(96.), Motion::Rest, f32::NAN)
            .is_none()
    );
    assert!(Monitor::new(a.id, a.frame, a.work, Pos::default(), 0.).is_none());
}

#[test]
fn delayed_display_and_dpi_notifications_do_not_rebase_a_drop() {
    let a = win(1, rect(0., 0., 1920., 1080.), 1.);
    let b = win(2, rect(1920., -200., 2560., 1440.), 2.);
    let mut desk = Desktop::default();
    desk.replace(vec![a, b]);
    let target = b.dragged(pos(2600., 300.), pos(35., 57.), size(px(96.), px(96.)));
    desk.land(b.id, target);
    assert_eq!(desk.settle(Some(a.id), sprite(a, 96.)), Some(target));
    assert_eq!(desk.settle(Some(a.id), target), Some(target));
    let mut stale = target;
    stale.size = size(px(96.), px(96.));
    assert_eq!(desk.settle(Some(b.id), stale), Some(target));
    assert!(
        desk.advance(stale, px(96.), Motion::Walk(150.), 0.016)
            .is_none()
    );
    assert_eq!(desk.settle(Some(b.id), target), None);
    assert!(!desk.settling());
    desk.land(b.id, target);
    for _ in 0..8 {
        desk.settle(None, stale);
    }
    assert!(!desk.settling());
}

#[test]
fn manual_interruption_cancels_a_route_and_the_old_landing() {
    let a = mac(1, 0., 0., 1200., 800.);
    let b = mac(2, -900., -100., 900., 700.);
    let mut stage = Stage::new();
    stage.desktop.replace(vec![a, b]);
    let r = rect(0., 664., 96., 96.);
    assert!(
        stage
            .desktop
            .advance(r, px(96.), Motion::Walk(-140.), 0.016)
            .is_some()
    );
    stage.paused = true;
    stage.begin_drag(pos(20., 50.));
    assert!(!stage.desktop.crossing());
    assert!(stage.dragging && stage.paused);
    let target = stage.drop_on(b, pos(-70., 100.));
    stage.desktop.land(b.id, target);
    stage.desktop.cancel();
    assert!(!stage.desktop.settling());
    assert_eq!(target.right(), b.work.right());
}
