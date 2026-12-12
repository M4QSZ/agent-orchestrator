//! Paint inside the host surface on native Wayland and mobile without stealing taps.
use super::art;
use gpui::*;
use std::{cell::RefCell, rc::Rc, time::Instant};

#[path = "motion.rs"]
mod motion;
#[path = "ledges.rs"]
mod ledges;

#[derive(Default)]
pub(crate) struct Player {
    pets: Vec<Walker>,
    last: Option<Instant>,
}
#[derive(Default)]
struct Walker {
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
}

impl Player {
    fn advance(&mut self, count: usize, area: Bounds<Pixels>, reduced: bool, edges: &[crate::pet_surfaces::Surface]) {
        let dt = self.last.replace(Instant::now()).map_or(0., |last| last.elapsed().as_secs_f32());
        let columns = (area.size.width.as_f32() / 52.).max(1.) as usize;
        self.pets.truncate(count);
        while self.pets.len() < count {
            let i = self.pets.len();
            let x = area.right() - px(52. * (1 + i % columns) as f32);
            let y = if reduced { area.bottom() - px(48. * (1 + i / columns) as f32) } else { area.top() };
            self.pets.push(Walker {
                rect: Bounds::new(point(x, y), size(px(48.), px(48.))),
                ..Default::default()
            });
        }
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
                        break;
                    }
                }
            }
            if !pet.hello.hold(&mut pet.play) {
                pet.rect = pet.ledges.step(&mut pet.play, pet.rect, area, dt);
            }
        }
    }
}
pub(super) fn overlay(player: Rc<RefCell<Player>>, ids: Vec<String>, mono: bool) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |area, _, window, cx| {
            if area.size.width < px(52.) || area.size.height < px(52.) || ids.is_empty() { return; }
            let mut player = player.borrow_mut();
            player.advance(ids.len(), area, cx.reduce_motion(), &crate::pet_surfaces::edges(window, cx));
            for (pet,id) in player.pets.iter_mut().zip(&ids) {
                let pose = pet.hello.pose().or_else(|| pet.play.pose()).unwrap_or("idle");
                if let Some(image) = art::desktop_clip(id, pose, mono) {
                    let frame = pet.clock.show(&image, cx.reduce_motion());
                    let _ = window.paint_image(pet.rect, pet.rect, Default::default(), 0., image, frame, false);
                }
            }
            if !cx.reduce_motion() { window.request_animation_frame(); }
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
use super::Player;
use gpui::{Bounds,point,px,size};
#[test]
fn keeps_separate_playback_for_identical_pets() {
    let mut group = Player::default();
    let area = Bounds::new(point(px(0.), px(0.)), size(px(380.), px(410.)));
    group.advance(3, area, true, &[]);
    assert_ne!(group.pets[0].rect, group.pets[1].rect);
    group.advance(3, area, false, &[]);
    assert_eq!(group.pets[0].hello.pose(), Some("greet-left"));
    assert_eq!(group.pets[1].hello.pose(), Some("greet"));
    group.advance(1, area, false, &[]);
    assert_eq!(group.pets.len(), 1);
}
}
