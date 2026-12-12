//! Native Wayland gives window placement to the compositor. Paint inside the app without a hitbox.
use super::art;
use gpui::*;
use std::{cell::RefCell, rc::Rc, time::Instant};

#[path = "motion.rs"]
mod motion;

#[derive(Default)]
pub(crate) struct Player {
    play: motion::Play,
    rect: Option<Bounds<Pixels>>,
    last: Option<Instant>,
    elapsed: f32,
}

pub(super) fn overlay(player: Rc<RefCell<Player>>, id: String, mono: bool) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |area, _, window, cx| {
            if cx.reduce_motion() || area.size.width < px(52.) || area.size.height < px(52.) {
                return;
            }
            let mut p = player.borrow_mut();
            let dt = p
                .last
                .replace(Instant::now())
                .map_or(0., |last| last.elapsed().as_secs_f32());
            p.elapsed += dt;
            let rect = p.rect.unwrap_or_else(|| {
                Bounds::new(
                    point(area.right() - px(60.), area.top()),
                    size(px(48.), px(48.)),
                )
            });
            let next = p.play.step(rect, area, dt);
            p.rect = Some(next);
            let pose = p.play.pose().unwrap_or("idle");
            if let Some(image) = art::desktop_clip(&id, pose, mono) {
                let frame = (p.elapsed * 6.) as usize % image.frame_count();
                let _ = window.paint_image(next, next, Default::default(), 0., image, frame, false);
                window.request_animation_frame();
            }
        },
    )
    .absolute()
    .left_0()
    .right_0()
    .top_0()
    .bottom_0()
}
