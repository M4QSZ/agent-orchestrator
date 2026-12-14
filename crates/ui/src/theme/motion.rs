//! Motion for floating surfaces and lists. GPUI renders the last frame immediately
//! with reduced motion, so keep that frame identical to the resting layout.
use gpui::{Animation, AnimationExt, ElementId, IntoElement, Styled, px};
use std::time::Duration;

pub(crate) fn configure(cx: &mut gpui::App) {
    if std::env::var("COCKPIT_REDUCE_MOTION").as_deref() == Ok("1") {
        cx.set_reduce_motion(true);
        return;
    }
    #[cfg(target_os = "macos")]
    cx.set_reduce_motion(
        objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion(),
    );

    #[cfg(target_os = "ios")]
    {
        #[link(name = "UIKit", kind = "framework")]
        unsafe extern "C" {
            fn UIAccessibilityIsReduceMotionEnabled() -> bool;
        }
        // UIKit reads a process-wide setting on the main thread.
        cx.set_reduce_motion(unsafe { UIAccessibilityIsReduceMotionEnabled() });
    }
    #[cfg(target_os = "windows")]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SystemParametersInfoW(action: u32, param: u32, value: *mut i32, flags: u32) -> i32;
        }
        const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
        let mut animate = 1;
        // SPI_GETCLIENTAREAANIMATION writes a single BOOL to a caller-owned buffer.
        if unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut animate, 0) } != 0 {
            cx.set_reduce_motion(animate == 0);
        }
    }
}

// All three pane implementations animate in logical pixels. Critical damping
// and an analytic step keep them in sync at 30, 60 and 120 Hz.
pub(crate) fn panel_spring() -> gpui::SpringConfig {
    gpui::spring(22. * 22., 44., 1.)
}

pub(crate) fn quick_spring() -> gpui::SpringConfig {
    gpui::spring(28. * 28., 56., 1.)
}

// A smooth vertical settle on an infrequent dialog. At rest no offset remains.
// Do not scale the text or change the measured height of a scrolling surface.
pub(crate) fn card_offset(progress: f32) -> f32 {
    12. * (1. - progress) * (1. - 1.6 * progress)
}

pub(crate) fn pressed(button: gpui::Stateful<gpui::Div>) -> gpui::Stateful<gpui::Div> {
    use gpui::StatefulInteractiveElement as _;
    let p = super::current_palette();
    // Feedback on pointer down, never displace the pointer target or keyboard ring.
    button.active(move |s| s.bg(p.row_active).border_color(p.row_active_border))
}

fn ease_out(t: f32) -> f32 {
    1. - (1. - t).powi(4)
}

pub(crate) fn entrance() -> Animation {
    Animation::new(Duration::from_millis(340)).with_easing(ease_out)
}

// A relative offset leaves the final height and the scroll anchor intact.
pub(crate) fn reveal<E: IntoElement + Styled + 'static>(
    element: E,
    id: impl Into<ElementId>,
) -> impl IntoElement {
    element.with_animation(
        id,
        Animation::new(Duration::from_millis(290)).with_easing(ease_out),
        |el, t| el.opacity(t).relative().top(crate::readability::ui_px(-8. * (1. - t))),
    )
}

#[allow(dead_code)]
pub(crate) fn popover<E: IntoElement + Styled + 'static>(
    element: E,
    id: impl Into<ElementId>,
) -> impl IntoElement {
    element.with_animation(
        id,
        Animation::new(Duration::from_millis(280)).with_easing(ease_out),
        |el, t| el.opacity(t).relative().top(crate::readability::ui_px(-6. * (1. - t))),
    )
}

#[allow(dead_code)]
pub(crate) fn tab_switch<E: IntoElement + Styled + 'static>(
    element: E,
    id: impl Into<ElementId>,
) -> impl IntoElement {
    element.with_animation(
        id,
        Animation::new(Duration::from_millis(300)).with_easing(ease_out),
        |el, t| el.opacity(t).relative().top(crate::readability::ui_px(-4. * (1. - t))),
    )
}

pub(crate) fn dialog<E: IntoElement + Styled + 'static>(
    element: E,
    id: impl Into<ElementId>,
) -> impl IntoElement {
    element.with_animation(id, entrance(), |card, t| {
        card.opacity(t).relative().top(crate::readability::ui_px(card_offset(t)))
    })
}

pub(crate) fn selection<E: IntoElement + Styled + 'static>(
    element: E,
    id: impl Into<ElementId>,
) -> impl IntoElement {
    element.with_animation(id, Animation::new(Duration::from_millis(320)), |el, t| {
        let (x, y) = selection_offset(t);
        el.relative().left(px(x)).top(px(y))
    })
}

// The portrait travels in a small arc inside the fixed selection button.
fn selection_offset(t: f32) -> (f32, f32) {
    let lift = (4. * t * (1. - t)).powi(2);
    (3. * lift * (2. * t - 1.), -3. * lift)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panes_and_feedback_rest_smoothly_without_overshooting() {
        for (spring, limit) in [(panel_spring(), 460), (quick_spring(), 380)] {
            for tick in [8, 16, 33, 40] {
                let mut state = gpui::SpringState::default();
                let mut elapsed = 0;
                while elapsed < limit && !spring.is_settled(state, 1., 0.001) {
                    let next = spring.step(state, 1., tick as f32 / 1000.);
                    assert!((state.position..=1.).contains(&next.position));
                    state = next;
                    elapsed += tick;
                }
                assert!(
                    elapsed <= limit && spring.is_settled(state, 1., 0.001),
                    "spring failed to settle within {limit}ms at tick={tick}ms (elapsed={elapsed}ms, pos={})",
                    state.position
                );
            }
        }
    }

    #[test]
    fn surfaces_and_portraits_settle_in_their_original_slot() {
        assert_eq!((ease_out(0.), ease_out(1.)), (0., 1.));
        assert_eq!(selection_offset(0.), (0., 0.));
        assert_eq!(selection_offset(1.), (0., 0.));
        assert_eq!(selection_offset(0.5), (0., -3.));
        assert_eq!((card_offset(0.), card_offset(1.)), (12., 0.));
        let mut last = 0.;
        for i in 0..=100 {
            let t = i as f32 / 100.;
            assert!((last..=1.).contains(&ease_out(t)));
            let (x, y) = selection_offset(t);
            assert!((-1.0..=1.).contains(&x));
            assert!((-3.01..=0.).contains(&y));
            assert!((-0.70..=12.).contains(&card_offset(ease_out(t))));
            last = ease_out(t);
        }
    }
}
