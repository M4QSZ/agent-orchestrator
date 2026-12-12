//! Motion for floating surfaces and lists. GPUI renders the last frame immediately
//! with reduced motion, so keep that frame identical to the resting layout.
use gpui::{Animation, AnimationExt, ElementId, IntoElement, Styled, px};
use std::time::Duration;

pub(crate) fn configure(cx: &mut gpui::App) {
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
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows")))]
    if std::env::var("COCKPIT_REDUCE_MOTION").as_deref() == Ok("1") {
        cx.set_reduce_motion(true);
    }
}

fn ease_out(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

pub(crate) fn entrance() -> Animation {
    Animation::new(Duration::from_millis(180)).with_easing(ease_out)
}

// A relative offset leaves the final height and the scroll anchor intact.
pub(crate) fn reveal<E: IntoElement + Styled + 'static>(
    element: E,
    id: impl Into<ElementId>,
) -> impl IntoElement {
    element.with_animation(
        id,
        Animation::new(Duration::from_millis(150)).with_easing(ease_out),
        |el, t| el.opacity(t).relative().top(px(-4. * (1. - t))),
    )
}

pub(crate) fn selection<E: IntoElement + Styled + 'static>(
    element: E,
    id: impl Into<ElementId>,
) -> impl IntoElement {
    element.with_animation(id, Animation::new(Duration::from_millis(210)), |el, t| {
        el.relative().top(px(lift(t)))
    })
}

fn lift(t: f32) -> f32 {
    -3. * (4. * t * (1. - t)).powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surfaces_settle_without_overshoot_and_selections_return_to_their_slot() {
        assert_eq!((ease_out(0.), ease_out(1.)), (0., 1.));
        assert_eq!((lift(0.), lift(1.)), (0., 0.));
        let mut last = 0.;
        for i in 0..=100 {
            let t = i as f32 / 100.;
            assert!((last..=1.).contains(&ease_out(t)));
            assert!((-3.01..=0.).contains(&lift(t)));
            last = ease_out(t);
        }
    }
}
