use super::{SMALL, Stage, inside};
use gpui::{Bounds, point, px, size};

#[test]
fn reduced_motion_stops_a_walk_and_allows_manual_dragging() {
    let mut stage = Stage::new();
    stage.play.motion = super::Motion::Walk(36.);
    assert!(stage.stop_autonomous_motion());
    assert_eq!(stage.play.motion, super::Motion::Rest);
    assert!(!stage.stop_autonomous_motion());
    let anchor = point(px(8.), px(10.));
    stage.begin_drag(anchor);
    stage.stop_autonomous_motion();
    assert!(stage.dragging);
    assert_eq!(stage.anchor, anchor);
}

#[test]
fn pinned_pets_pack_mixed_sizes_and_close_gaps_after_unpinning() {
    let screen = Bounds::new(point(px(-1200.), px(30.)), size(px(1200.), px(800.)));
    let main = Bounds::new(point(px(-990.), px(300.)), size(px(800.), px(440.)));
    let at = |sides: &[f32], index| {
        super::pinned_bounds(main, screen, sides.iter().enumerate()
            .map(|(i, side)| (i == index, px(*side)))).unwrap()
    };
    let sides = [96., 144., 96.];
    let [right, middle, left] = [0, 1, 2].map(|i| at(&sides, i));
    assert_eq!(right.right(), main.right() - px(24.));
    assert_eq!(right.bottom(), main.top() + px(6.));
    assert_eq!(left.bottom(), middle.bottom());
    assert_eq!(middle.bottom(), right.bottom());
    assert_eq!(middle.right() + px(4.), right.left());
    assert_eq!(left.right() + px(4.), middle.left());
    assert_eq!(at(&[96., 96.], 1).right() + px(4.), right.left());
}

#[test]
fn pinned_rows_wrap_inside_the_display_even_at_a_clipped_window_edge() {
    let screen = Bounds::new(point(px(0.), px(30.)), size(px(800.), px(650.)));
    let main = Bounds::new(point(px(-200.), px(30.)), size(px(310.), px(600.)));
    let sides = [96., 144., 96., 96., 144.];
    let rects: Vec<_> = (0..sides.len()).map(|index| {
        super::pinned_bounds(main, screen, sides.iter().enumerate()
            .map(|(i, side)| (i == index, px(*side)))).unwrap()
    }).collect();
    assert_eq!(rects[0].bottom(), main.bottom());
    assert!(rects[2].bottom() < rects[1].top());
    for (index, rect) in rects.iter().enumerate() {
        assert_eq!(*rect, inside(*rect, screen));
        assert!(rects[..index].iter().all(|other| !other.intersects(rect)));
    }
}

#[test]
fn shake_requires_recent_backtracking_not_a_long_drag() {
    use std::time::{Instant, Duration};
    let mut shake = super::Shake::default();
    let now = Instant::now();
    for _ in 0..30 { assert!(!shake.sample(now, 40., 1.)); }
    let later = now + Duration::from_secs(2);
    assert!(!shake.sample(later, -160., 0.));
    assert!(shake.sample(later + Duration::from_millis(100), 145., 0.));
    assert!(!shake.sample(later + Duration::from_secs(3), 1., -1.));
}
#[test]
fn shake_uses_a_sliding_window_and_ignores_corners() {
    let mut shake = super::Shake::default();
    let now = std::time::Instant::now();
    assert!(!shake.sample(now, 800., 0.));
    assert!(!shake.sample(now, 0., 800.));
    let later = now + std::time::Duration::from_millis(830);
    assert!(!shake.sample(later, 150., 0.));
    assert!(shake.sample(later + std::time::Duration::from_millis(80), -150., 0.));
}
#[test]
fn dizzy_release_recovers_once_and_respects_reduced_motion() {
    let now = std::time::Instant::now();
    for reduced in [true, false] {
        let mut s = Stage::new();
        s.dragging = true;
        s.dizzy = true;
        assert_eq!(s.pose("idle"), "dizzy");
        s.release_drag(now, reduced);
        assert!(!s.dizzy && !s.dragging);
        if reduced {
            assert!(s.reaction.is_none());
            assert_eq!(s.energy, 85);
        } else {
            assert_eq!(s.pose("permission"), "permission");
            assert_eq!(s.reaction, Some(("dizzy", now + std::time::Duration::from_millis(2050))));
            assert_eq!(s.energy, 82);
        }
    }
}
#[test]
fn idle_sampling_backs_off_without_slowing_walk_or_drag() {
    let mut stage = Stage::new();
    assert_eq!(stage.tick_delay(true, false, false), 16);
    assert_eq!(stage.tick_delay(false, false, false), 60);
    assert_eq!(stage.tick_delay(false, false, true), 120);
    assert_eq!(stage.tick_delay(false, true, false), 32);
    stage.react("eat");
    assert_eq!(stage.tick_delay(false, false, false), 32);
    stage.dragging = true;
    assert_eq!(stage.tick_delay(false, false, false), 16);
    stage.awaiting_permission = true;
    assert_eq!(stage.pose("thinking"), "permission");
}
#[test]
fn reactions_preserve_real_permission_requests() {
    let mut stage = Stage::new();
    stage.react("eat");
    assert_eq!(stage.energy, 100);
    assert_eq!(stage.pose("idle"), "eat");
    stage.paused = true;
    stage.react("drag");
    assert!(stage.paused);
    assert_eq!(stage.pose("permission"), "permission");
    assert_eq!(stage.pose("idle"), "drag");
}

#[test]
fn right_click_hold_stops_movement_but_keeps_animations_and_gaze() {
    let mut stage = Stage::new();
    stage.paused = true;
    stage.play.motion = super::Motion::Walk(120.);
    assert!(!stage.free());
    // Gaze tracking, presets, live statuses, reactions, and drag/dizzy all animate while held.
    stage.gaze = 4;
    assert_eq!(stage.pose("idle"), "idle");
    assert_eq!(stage.pose_with_preset("idle", Some("coding")), "coding");
    stage.gaze = 5;
    assert_eq!(stage.pose_with_preset("idle", Some("coding")), "look-5");
    assert_eq!(stage.pose("thinking"), "thinking");
    assert_eq!(stage.pose("done"), "done");
    stage.react("pet");
    assert!(stage.paused);
    assert_eq!(stage.pose("idle"), "pet");
    stage.dragging = true;
    stage.dizzy = true;
    assert_eq!(stage.pose("idle"), "dizzy");
    stage.release_drag(std::time::Instant::now(), false);
    assert!(stage.paused && !stage.dragging);
    assert_eq!(stage.pose("idle"), "dizzy");
}

#[test]
fn stationary_hint_animates_held_pet_and_only_parks_reduced_motion() {
    use std::time::Duration;
    assert_eq!(Stage::stationary_hint(60, true, false, false, Some(Duration::from_millis(95))), 96);
    assert_eq!(Stage::stationary_hint(60, true, false, false, Some(Duration::from_millis(1750))), 160);
    assert_eq!(Stage::stationary_hint(60, true, false, false, Some(Duration::ZERO)), 32);
    assert_eq!(Stage::stationary_hint(60, true, false, false, None), 160);
    assert_eq!(Stage::stationary_hint(120, true, true, false, Some(Duration::from_millis(95))), 2000);
    assert_eq!(Stage::stationary_hint(16, false, false, false, Some(Duration::from_millis(95))), 16);
}
#[test]
fn chat_preserves_anchor_at_screen_edges() {
    let area = Bounds::new(point(px(-1200.), px(30.)), size(px(1200.), px(800.)));
    for x in [-1200., -770., -96.] {
        for y in [30., 350., 734.] {
            let mut s = Stage::default();
            let r = Bounds::new(point(px(x), px(y)), size(px(SMALL), px(SMALL)));
            let open = s.layout(r, area, true, false);
            assert_eq!(open, inside(open, area));
            assert_eq!(s.layout(open, area, false, false), r);
        }
    }
}
#[test]
fn play_yields_to_user_interaction_and_permissions() {
    assert!(Stage::new().free());
    for field in 0..7 {
        let mut s = Stage::new();
        match field {
            0 => s.open = true,
            1 => s.paused = true,
            2 => s.perched = true,
            3 => s.pressed = Some(point(px(2.), px(2.))),
            4 => s.dragging = true,
            5 => s.awaiting_permission = true,
            _ => s.blocked = true,
        }
        assert!(!s.free());
    }
}

#[test]
fn tracks_high_refresh_only_while_moving() {
    use super::clock::cadence;
    use std::time::Duration;
    let fast = Some(Duration::from_micros(8333));
    assert_eq!(cadence(16, || fast), fast.unwrap());
    assert_eq!(cadence(16, || None), Duration::from_millis(16));
    for hint in [32, 60, 120] {
        let delay = cadence(hint, || panic!("stationary pets must not query display refresh"));
        assert_eq!(delay, Duration::from_millis(hint));
    }
}

#[test]
fn first_frame_after_walk_or_climb_has_sprite_size_even_before_resize() {
    for large in [false, true] {
        let mut stage = Stage::new();
        let area = Bounds::new(point(px(0.),px(0.)),size(px(1000.),px(800.)));
        let r = Bounds::new(point(px(390.),px(500.)),size(px(SMALL),px(SMALL)));
        let chat = stage.layout(r,area,true,large);
        let closed = stage.layout(chat,area,false,large);
        assert_eq!(stage.offset,px(0.));
        assert_eq!(super::sprite_bounds(chat,stage.side()).size,closed.size);
        assert_eq!(super::sprite_bounds(closed,stage.side()),closed);
    }
}

#[test]
fn several_pets_bound_refresh_work_but_keep_input_responsive() {
    use super::clock::budget;
    use std::time::Duration;
    let ms = Duration::from_millis;
    assert_eq!(budget(1, false, ms(8)), ms(8));
    assert_eq!(budget(3, false, ms(8)), ms(16));
    assert_eq!(budget(6, false, ms(8)), ms(25));
    assert_eq!(budget(40, false, ms(8)), ms(33));
    assert_eq!(budget(40, true, ms(8)), ms(8));
    assert_eq!(budget(40, false, ms(120)), ms(120));
}

#[test]
fn meetings_are_consumed_once_and_do_not_pair_stale_or_hidden_pets() {
    use super::{Social, Spot, motion::Hello};
    use std::time::{Instant, Duration};
    let here = Spot {
        display: 1u64.into(),
        rect: Bounds::new(point(px(20.), px(20.)), size(px(96.), px(96.))),
        roof: None,
        at: Instant::now(),
    };
    let mut bob = Social::default();
    let mut first = Hello::default();
    assert!(!bob.offer(here, &mut first));
    for there in [
        Spot { display: 2u64.into(), ..here },
        Spot { at: here.at - Duration::from_secs(1), ..here },
        Spot { roof: Some(5), ..here },
    ] {
        bob.spot = Some(there);
        assert!(!bob.offer(here, &mut first));
    }
    bob.spot = Some(here);
    assert!(bob.offer(here, &mut first));
    assert!(!bob.offer(here, &mut Hello::default()));
    assert_eq!(first.pose(), Some("greet"));
    assert_eq!(bob.incoming.take().unwrap().pose(), Some("greet-left"));
    assert!(bob.spot.is_none());
}

#[test]
fn floating_card_expands_smoothly_for_long_latest_reply_and_keeps_pet_anchored() {
    let area = Bounds::new(point(px(0.), px(0.)), size(px(1200.), px(900.)));
    let short_h = super::desired_bubble_height("Hi!", false, false);
    let long_reply = "Line of helpful response text for testing smooth expansion.\n".repeat(12);
    let long_h = super::desired_bubble_height(&long_reply, false, false);
    assert_eq!(short_h, super::HEIGHT);
    assert!(long_h > short_h);
    assert!(long_h <= super::MAX_HEIGHT);

    let mut stage = Stage::new();
    let closed = Bounds::new(point(px(500.), px(700.)), size(px(SMALL), px(SMALL)));
    let open = stage.layout(closed, area, true, false);
    stage.set_target_bubble_height(long_h, 900.0);
    assert!(stage.is_expanding());
    let before_h = stage.current_bubble_height();
    assert!(stage.step_bubble_height(0.016, false));
    assert!(stage.current_bubble_height() > before_h);
    assert!(stage.current_bubble_height() < long_h);
    let expanded = stage.layout(open, area, true, false);
    assert_eq!(expanded.bottom(), closed.bottom());

    // Reduced motion snaps directly to the target height.
    assert!(stage.step_bubble_height(0.016, true));
    assert!((stage.current_bubble_height() - long_h).abs() < 0.01);
    let settled = stage.layout(expanded, area, true, false);
    assert_eq!(stage.layout(settled, area, false, false), closed);
}

#[test]
fn idle_pet_reflects_active_preset_pose_without_overriding_reactions() {
    let mut stage = Stage::new();
    assert_eq!(stage.pose_with_preset("idle", Some("coding")), "coding");
    assert_eq!(stage.pose_with_preset("idle", Some("creative")), "creative");
    assert_eq!(stage.pose_with_preset("idle", Some("basic")), "basic");
    assert_eq!(stage.pose_with_preset("thinking", Some("coding")), "thinking");
    stage.react("pet");
    assert_eq!(stage.pose_with_preset("idle", Some("coding")), "pet");
}
