//! Modal de perfil de usuario (foto de avatar, nombre visible, sesión y reconocimiento multi-dispositivo).

use super::*;
use crate::readability::ui_px;
use orchestrator_runtime::user_profile;

mod actions;
mod avatar;
mod identity;
mod preferences;
mod sounds;

/// Avatar circular reutilizable (foto 1:1 del usuario o monograma inicial).
pub(in crate::app) fn render_user_avatar_circle(
    id_prefix: &'static str,
    rev: usize,
    size_px: f32,
    avatar_path: Option<PathBuf>,
    initial: String,
    fg: gpui::Hsla,
) -> impl IntoElement {
    let pal = crate::theme::current_palette();
    let has_avatar = avatar_path.is_some();
    div()
        .flex_shrink_0()
        .size(ui_px(size_px))
        .rounded_full()
        .overflow_hidden()
        .bg(pal.pill_active_bg)
        .border_1()
        .border_color(pal.border)
        .flex()
        .items_center()
        .justify_center()
        .when_some(avatar_path, |box_d, img_path| {
            box_d.child(
                crate::thumb_cache::thumbnail_img(img_path, size_px.max(48.0))
                    .id((id_prefix, rev))
                    .size(ui_px(size_px))
                    .rounded_full()
                    .object_fit(gpui::ObjectFit::Cover),
            )
        })
        .when(!has_avatar, |box_d| {
            box_d.child(
                div()
                    .text_size(ui_px((size_px * 0.42).clamp(11., 24.)))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(fg)
                    .child(initial),
            )
        })
}

fn normalize_profile_section(section: ProfileSection) -> ProfileSection {
    match section {
        ProfileSection::PrivacyApp => ProfileSection::PrivacyApp,
        ProfileSection::Identity
        | ProfileSection::SessionDevices
        | ProfileSection::AiAccounts
        | ProfileSection::PlanLicense => ProfileSection::Identity,
    }
}

fn profile_divider() -> impl IntoElement {
    div()
        .w_full()
        .flex_shrink_0()
        .h(ui_px(1.))
        .bg(crate::theme::current_palette().hairline)
}

impl AgentCockpitApp {
    pub(in crate::app) fn render_profile_modal(&self, inset: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let (scroll_id, body) = match normalize_profile_section(self.profile_section) {
            ProfileSection::PrivacyApp => (
                "preferences-section-scroll",
                self.render_profile_preferences(cx).into_any_element(),
            ),
            _ => (
                "profile-section-scroll",
                self.render_profile_identity(cx).into_any_element(),
            ),
        };

        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(
                div()
                    .id(scroll_id)
                    .flex_1()
                    .w_full()
                    .min_w_0()
                    .min_h_0()
                    .overflow_y_scroll()
                    .overflow_x_hidden()
                    .px(ui_px(inset))
                    .pt_3()
                    .pb_6()
                    .child(body),
            )
    }
}

#[cfg(test)]
mod profile_modal_tests {
    use super::*;

    #[test]
    fn profile_modal_collapses_legacy_variants_into_two_sections() {
        assert_eq!(
            normalize_profile_section(ProfileSection::Identity),
            ProfileSection::Identity
        );
        assert_eq!(
            normalize_profile_section(ProfileSection::SessionDevices),
            ProfileSection::Identity
        );
        assert_eq!(
            normalize_profile_section(ProfileSection::AiAccounts),
            ProfileSection::Identity
        );
        assert_eq!(
            normalize_profile_section(ProfileSection::PlanLicense),
            ProfileSection::Identity
        );
        assert_eq!(
            normalize_profile_section(ProfileSection::PrivacyApp),
            ProfileSection::PrivacyApp
        );
    }
}
