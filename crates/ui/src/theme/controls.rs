//! Shared Cockpit and Cluster dimensions in logical pixels.
//! The body begins inside the panel border. Only nested rows add indentation.

pub(crate) const HEADER_INSET: f32 = 14.;
pub(crate) const HEADER_CTRL_SIZE: f32 = 26.;
pub(crate) const HEADER_ICON_SIZE: f32 = 14.;
pub(crate) const HEADER_HEIGHT: f32 = 36.;
pub(crate) const BODY_INSET: f32 = 10.;
pub(crate) const ACTION_CENTER: f32 = HEADER_INSET + HEADER_CTRL_SIZE / 2.;
pub(crate) const ACTION_SIZE: f32 = 20.;
pub(crate) const ACTION_PAD: f32 = inset(ACTION_SIZE);
pub(crate) const NAV_ICON: f32 = HEADER_ICON_SIZE;
pub(crate) const ICON_PAD: f32 = inset(NAV_ICON);
pub(crate) const ICON_GAP: f32 = 10.;
pub(crate) const LABEL_X: f32 = ACTION_CENTER + NAV_ICON / 2. + ICON_GAP;
pub(crate) const ROW_H: f32 = 30.;
pub(crate) const PILL_H: f32 = 34.;
pub(crate) const ROW_GAP: f32 = 2.;
pub(crate) const CAPTION: f32 = 11.;
pub(crate) const MENU_ROW: f32 = 36.;
pub(crate) const MENU_ICON: f32 = 16.;
pub(crate) const MENU_GAP: f32 = 10.;
pub(crate) const PICKER_H: f32 = 44.;

/// The assistant is a quiet navigation link below the primary action.
pub(crate) fn assistant_link(active: bool) -> gpui::Div {
    use gpui::{InteractiveElement as _, Styled as _, px};
    let pal = super::current_palette();
    gpui_kit::component::h_flex()
        .w_full().min_w_0().h(px(ROW_H + 2.)).items_center()
        .rounded(super::radius::control())
        .border_1().border_color(gpui::transparent_black())
        .bg(if active { pal.row_active } else { gpui::rgba(0) })
        .hover(move |s| s.bg(pal.row_hover))
}

/// Primary action and drafts shortcut share one line.
/// Its one-pixel border counts towards the icon and action column insets.
pub(crate) fn sidebar_pill(active: bool) -> gpui::Div {
    use gpui::{InteractiveElement as _, Styled as _, px};
    let pal = super::current_palette();
    gpui_kit::component::h_flex()
        .w_full()
        .min_w_0()
        .h(px(PILL_H))
        .items_center()
        .rounded_full()
        .border_1()
        .border_color(if active { pal.row_active_border } else { pal.hairline })
        .bg(if active { pal.row_active } else { pal.pill_bg })
        .hover(move |s| s.bg(pal.pill_active_bg))
}

pub(crate) const fn inset(size: f32) -> f32 {
    ACTION_CENTER - BODY_INSET - size / 2.
}

pub(crate) const fn label_gap(size: f32) -> f32 {
    LABEL_X - ACTION_CENTER - size / 2.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_columns_stay_symmetric() {
        for width in [244., 260., 280., 420.] {
            for size in [NAV_ICON, ACTION_SIZE, 22., HEADER_CTRL_SIZE, 28.] {
                for border in [0., 1.] {
                    let padding = inset(size) - border;
                    let edge = BODY_INSET + border + padding;
                    assert!(padding >= 0.);
                    assert_eq!(edge + size / 2., ACTION_CENTER);
                    assert_eq!(edge + size + label_gap(size), LABEL_X);
                    assert_eq!(width - edge - size / 2., width - ACTION_CENTER);
                }
            }
        }
    }
}
