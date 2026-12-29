//! Paint inside the host surface on native Wayland and mobile without stealing taps.
use super::art;
use gpui::*;
use std::{cell::RefCell, rc::Rc, time::{Duration, Instant}};

#[path = "motion.rs"]
mod motion;
#[path = "ledges.rs"]
mod ledges;

#[derive(Default)]
pub(crate) struct Player {
    pets: Vec<Walker>,
    last: Option<Instant>,
    wake: Option<(Instant, Task<()>)>,
}
#[derive(Default)]
struct Walker {
    profile: u64,
    play: motion::Play,
    ledges: ledges::Ledges,
    rect: Bounds<Pixels>,
    clock: art::Playback,
    hello: motion::Hello,
}
impl Walker {
    fn sociable(&self) -> bool {
        self.hello.ready() && matches!(self.play.motion, motion::Motion::Rest | motion::Motion::Walk(_))
    }

    fn resting(&self, area: Bounds<Pixels>) -> bool {
        self.play.motion == motion::Motion::Rest && self.rect.bottom() == area.bottom()
    }

    fn redraw_delay(&self, area: Bounds<Pixels>) -> Duration {
        let hold = if let Some(delay) = self.hello.remaining() {
            delay
        } else if self.resting(area) {
            Duration::from_secs_f32(self.play.wait.max(0.))
        } else {
            // Includes the first frame, before a newly spawned pet starts falling.
            return Duration::ZERO;
        };
        self.clock.frame_delay().map_or(hold, |frame| frame.min(hold))
    }
}

impl Player {
    pub(super) fn suspend(&mut self) {
        self.wake = None;
        self.last = None;
    }

    fn schedule(&mut self, delay: Duration, window: &Window, cx: &mut App) {
        if delay.is_zero() {
            self.wake = None;
            window.request_animation_frame();
            return;
        }
        let now = Instant::now();
        let due = now + delay;
        // Incidental host repaints must not extend a rest or stack timers.
        if self.wake.as_ref().is_some_and(|(at, _)| *at > now && *at <= due + Duration::from_millis(1)) {
            return;
        }
        let view = window.current_view();
        self.wake = Some((due, cx.spawn(async move |cx| {
            cx.background_executor().timer(delay).await;
            let _ = cx.update(|cx| cx.notify(view));
        })));
    }

    fn advance(&mut self, profiles: impl IntoIterator<Item = u64>, area: Bounds<Pixels>, reduced: bool, edges: &[crate::pet_surfaces::Surface]) {
        let dt = if reduced {
            self.suspend();
            0.
        } else {
            let now = Instant::now();
            self.last.replace(now).map_or(0., |last| now.duration_since(last).as_secs_f32())
        };
        let columns = (area.size.width.as_f32() / 52.).max(1.) as usize;
        // A hidden, removed or newly visible assistant must not inherit another
        // pet's playback clock or its position, even with identical artwork.
        let mut count = 0;
        for (i, profile) in profiles.into_iter().enumerate() {
            count += 1;
            if let Some(offset) = self.pets[i..].iter().position(|pet| pet.profile == profile) {
                if offset != 0 {
                    self.pets.swap(i, i + offset);
                }
                if !reduced {
                    continue;
                }
            } else {
                self.pets.insert(i, Walker { profile, ..Default::default() });
            }
            let x = area.right() - px(52. * (1 + i % columns) as f32);
            let y = if reduced { area.bottom() - px(48. * (1 + i / columns) as f32) } else { area.top() };
            self.pets[i].rect = Bounds::new(point(x, y), size(px(48.), px(48.)));
        }
        self.pets.truncate(count);
        for i in 0..count {
            let (prev, next) = self.pets.split_at_mut(i);
            let pet = &mut next[0];
            if reduced {
                pet.hello.clear();
                pet.rect = motion::inside(pet.rect, area);
                continue;
            }
            if pet.ledges.frames != edges {
                pet.ledges.frames.clear();
                pet.ledges.frames.extend_from_slice(edges);
            }
            if pet.sociable() {
                for friend in prev {
                    if friend.sociable() && pet.ledges.support() == friend.ledges.support() && pet.hello.meet(pet.rect, &mut friend.hello, friend.rect) {
                        orchestrator_runtime::ui_sounds::play_pet(
                            orchestrator_runtime::ui_sounds::SoundCue::PetGreet,
                            pet.profile,
                        );
                        break;
                    }
                }
            }
            if !pet.hello.hold(&mut pet.play) {
                // Physics caps integration at 150 ms. Count the rest of a long
                // sleep against the idle countdown only, never against travel.
                if pet.resting(area) && dt > 0.15 {
                    pet.play.wait -= dt - 0.15;
                }
                pet.rect = pet.ledges.step(&mut pet.play, pet.rect, area, dt);
            }
        }
    }
}
pub(super) fn activity_badge_color(
    status: Option<orchestrator_core::AgentStatus>,
    mono: bool,
) -> Option<Hsla> {
    use orchestrator_core::AgentStatus;
    match status? {
        AgentStatus::Thinking => Some(if mono {
            hsla(0., 0., 0.78, 1.)
        } else {
            rgb_to_hsla(rgb(0x3b82f6))
        }),
        AgentStatus::Waiting => Some(if mono {
            hsla(0., 0., 0.65, 1.)
        } else {
            rgb_to_hsla(rgb(0xf59e0b))
        }),
        AgentStatus::Error => Some(if mono {
            hsla(0., 0., 0.50, 1.)
        } else {
            rgb_to_hsla(rgb(0xef4444))
        }),
        AgentStatus::Completed => Some(if mono {
            hsla(0., 0., 0.85, 1.)
        } else {
            rgb_to_hsla(rgb(0x22c55e))
        }),
        _ => None,
    }
}

pub(super) fn overlay(
    player: Rc<RefCell<Player>>,
    ids: Vec<(u64, String, Option<(crate::app::ThreadId, Option<orchestrator_core::AgentStatus>, bool)>)>,
    mono: bool,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |area, _, window, cx| {
            let mut player = player.borrow_mut();
            if area.size.width < px(52.) || area.size.height < px(52.) || ids.is_empty() || !window.is_visible() {
                player.suspend();
                return;
            }
            let reduced = cx.reduce_motion() || !window.is_window_active();
            let edges = if reduced { &[][..] } else { crate::pet_surfaces::edges(window, cx) };
            player.advance(ids.iter().map(|(profile, _, _)| *profile), area, reduced, edges);
            let mut delay: Option<Duration> = None;
            let ring_col = if crate::theme::current_palette().is_dark {
                hsla(0., 0., 0.08, 0.92)
            } else {
                hsla(0., 0., 0.98, 0.95)
            };
            for (pet, (_, id, thread_info)) in player.pets.iter_mut().zip(&ids) {
                let status = thread_info.and_then(|(tid, raw, running)| {
                    super::status::resolve_status_for_thread(cx, tid, raw, running)
                });
                let pose = if reduced {
                    "paused"
                } else {
                    pet.hello.pose().or_else(|| pet.play.pose()).unwrap_or("idle")
                };
                if let Some(image) = art::desktop_clip(id, pose, mono) {
                    let frame = pet.clock.show(&image, reduced);
                    let _ = window.paint_image(pet.rect, pet.rect, Default::default(), 0., image, frame, false);
                    if let Some(badge_color) = activity_badge_color(status, mono) {
                        let dot = px(10.);
                        let badge_rect = Bounds::new(
                            point(pet.rect.right() - dot - px(2.), pet.rect.top() + px(2.)),
                            size(dot, dot),
                        );
                        window.paint_quad(
                            PaintQuad::new(badge_rect)
                                .background(badge_color)
                                .border_color(ring_col)
                                .border_widths(px(1.5))
                                .corner_radii(px(999.)),
                        );
                    }
                    if !reduced && delay != Some(Duration::ZERO) {
                        let next = pet.redraw_delay(area);
                        delay = Some(delay.map_or(next, |old| old.min(next)));
                    }
                }
            }
            if let Some(delay) = delay {
                player.schedule(delay, window, cx);
            } else {
                player.suspend();
            }
        },
    )
    .absolute()
    .left_0()
    .right_0()
    .top_0()
    .bottom_0()
}

#[cfg(test)]
mod tests {
    use super::{Duration, Instant, Player, motion};
    use gpui::{Bounds, Pixels, point, px, size};

    #[test]
    fn activity_badge_maps_active_agent_statuses_for_embedded_pets() {
        use orchestrator_core::AgentStatus;
        assert!(super::activity_badge_color(Some(AgentStatus::Thinking), false).is_some());
        assert!(super::activity_badge_color(Some(AgentStatus::Waiting), false).is_some());
        assert!(super::activity_badge_color(Some(AgentStatus::Error), false).is_some());
        assert!(super::activity_badge_color(Some(AgentStatus::Completed), false).is_some());
        assert!(super::activity_badge_color(Some(AgentStatus::Thinking), true).is_some());
        assert!(super::activity_badge_color(None, false).is_none());
    }

    fn area() -> Bounds<Pixels> {
        Bounds::new(point(px(0.), px(0.)), size(px(380.), px(410.)))
    }

    #[test]
    fn keeps_separate_playback_for_identical_pets() {
        let mut group = Player::default();
        let area = area();
        group.advance([0, 41, 82], area, true, &[]);
        assert_ne!(group.pets[0].rect, group.pets[1].rect);
        group.advance([0, 41, 82], area, false, &[]);
        assert_eq!(group.pets[0].hello.pose(), Some("greet-left"));
        assert_eq!(group.pets[1].hello.pose(), Some("greet"));
        for pet in &group.pets[..2] {
            assert!(pet.redraw_delay(area) > Duration::ZERO);
            assert!(pet.redraw_delay(area) <= Duration::from_millis(1250));
        }
        let last = group.pets[2].rect;
        group.advance([82], area, false, &[]);
        assert_eq!(group.pets.len(), 1);
        assert_eq!(group.pets[0].profile, 82);
        assert_eq!(group.pets[0].rect, last);
        group.advance([41, 82], area, true, &[]);
        assert_ne!(group.pets[0].rect, group.pets[1].rect);
    }

    #[test]
    fn rest_sleeps_until_motion_and_does_not_slow_the_countdown() {
        let mut group = Player::default();
        let area = area();
        group.advance([0], area, false, &[]);
        let pet = &mut group.pets[0];
        assert_eq!(pet.redraw_delay(area), Duration::ZERO);
        pet.rect.origin = point(px(100.), area.bottom() - pet.rect.size.height);
        assert_eq!(pet.redraw_delay(area), Duration::from_secs_f32(pet.play.wait));
        group.last = Some(Instant::now() - Duration::from_secs(2));
        group.advance([0], area, false, &[]);
        assert_ne!(group.pets[0].play.motion, motion::Motion::Rest);
        assert_eq!(group.pets[0].redraw_delay(area), Duration::ZERO);
    }

    #[test]
    fn reduced_motion_skips_surfaces_greetings_and_elapsed_time() {
        let mut group = Player::default();
        let area = area();
        group.advance([0, 1], area, true, &[(1, area)]);
        group.advance([0, 1], area, false, &[]);
        assert!(group.pets[0].hello.pose().is_some());
        group.advance([0, 1], area, true, &[(1, area)]);
        assert!(group.last.is_none() && group.wake.is_none());
        for pet in &group.pets {
            assert!(pet.hello.pose().is_none() && pet.ledges.frames.is_empty());
            assert_eq!(pet.rect.bottom(), area.bottom());
        }
    }
}
