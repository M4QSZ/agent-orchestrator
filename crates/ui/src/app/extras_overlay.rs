//! Contenedor de superposición para modales flotantes de Cockpit.

use crate::readability::ui_px;
use super::*;

mod heading;
mod overlay;
mod starred;

// Reserve enough space for a settings page alongside the 258px rail.
pub(super) const HUB_INLINE_WIDTH: f32 = 720.;
const HUB_RAIL_WIDTH: f32 = 258.;

pub(super) fn inline_rail_width(enabled: bool, viewport: f32, collapsed: bool) -> f32 {
    if enabled && viewport >= HUB_INLINE_WIDTH && !collapsed {
        HUB_RAIL_WIDTH
    } else {
        0.
    }
}

/// Returns `true` for all submenu/settings/workspace windows that display the persistent
/// left profile menu sidebar so users can jump between any menu option in one click
/// without closing the window and re-opening the profile dropdown.
/// Only ephemeral spotlight overlays (`QuickSearch`, `CommandPalette`) and dedicated
/// single-project settings (`ProjectSettings`) omit the general settings sidebar.
pub(in crate::app) fn is_menu_hub_modal(modal: ActiveModal) -> bool {
    !matches!(
        modal,
        ActiveModal::QuickSearch
            | ActiveModal::CommandPalette
            | ActiveModal::ProjectSettings
            | ActiveModal::Colab
            | ActiveModal::GitPublish
    )
}

/// Returns `true` when the modal overlay should display the persistent left settings sidebar.
/// Standalone invocations (e.g., sidebar To-Do, Personal Assistant edit button, Starred, Trash)
/// keep the modal focused without the full settings navigation column.
pub(in crate::app) fn should_show_hub_sidebar(modal: ActiveModal, standalone: bool) -> bool {
    !standalone && is_menu_hub_modal(modal)
}

/// Returns `true` when switching via the hub rail should force standalone mode off
/// so the persistent left navigation rail stays mounted across modal switches.
pub(in crate::app) fn hub_rail_resets_standalone(modal: ActiveModal) -> bool {
    is_menu_hub_modal(modal)
}

/// Returns the rail-matched header title for modals whose title must mirror the sidebar rail.
pub(super) fn bridges_header_title(lang: crate::i18n::UiLanguage) -> &'static str {
    crate::i18n::tr(lang, "Connections & MCP", "Conexiones y MCP")
}

/// Maps a modal belonging to a collapsible dropdown section in the settings sidebar.
/// Core navigation items are always visible under clear headers (`ACCOUNT`, `AI & TOOLS`,
/// `WORKSPACE`, `PREFERENCES`), so no submenu requires auto-expanding a hidden folder.
pub(in crate::app) fn menu_group_for_modal(_modal: ActiveModal) -> Option<&'static str> {
    None
}

impl AgentCockpitApp {
    /// Persistent left navigation sidebar rendered inside all hub modals — organized into
    /// clear, user-friendly groups (`Account`, `AI & Tools`, `Workspace`, `Preferences`) with
    /// quick theme/light-dark/EN-ES/fullscreen controls and a clean footer `Quit` button.
    fn render_modal_hub_sidebar(
        &self,
        active_modal: ActiveModal,
        is_fullscreen: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let row_hover = pal.row_hover;

        let is_narrow_drawer = self.last_viewport_w < HUB_INLINE_WIDTH;
        v_flex()
            .when(is_narrow_drawer, |col| {
                col.w(ui_px(HUB_RAIL_WIDTH))
                    .max_w_full()
                    .min_w_0()
                    .h_full()
                    .shadow(floating_card_shadow(is_dark, true))
            })
            .when(!is_narrow_drawer, |col| col.w(ui_px(HUB_RAIL_WIDTH)))
            .flex_shrink_0()
            .min_h_0()
            .overflow_hidden()
            // GPUI clips children to a rectangle. Paint both outside corners on the rail itself.
            .rounded_tl(crate::theme::radius::panel())
            .rounded_bl(crate::theme::radius::panel())
            .when(is_narrow_drawer, |rail| rail.rounded(crate::theme::radius::panel()))
            .bg(theme.glass_sidebar_bg())
            .when(theme.high_contrast, |col| {
                col.border_r_1().border_color(theme.glass_panel_border())
            })
            .when(!is_narrow_drawer, |col| {
                col.child(
                    h_flex()
                        .flex_shrink_0()
                        .items_center()
                        .justify_between()
                        .pl(ui_px(24.))
                        .pr(ui_px(14.))
                        .pt(ui_px(24.))
                        .pb(ui_px(14.))
                        .text_size(ui_px(18.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(fg)
                        .child(crate::i18n::tr(lang, "Settings", "Configuración")),
                )
            })
            .when(is_narrow_drawer, |col| {
                col.child(
                    h_flex()
                        .w_full()
                        .flex_shrink_0()
                        .px_3()
                        .pt_2p5()
                        .pb_0p5()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(fg)
                                .child(crate::i18n::tr(lang, "Settings", "Ajustes")),
                        )
                        .child(
                            Button::new("close-narrow-hub-drawer")
                                .xsmall()
                                .ghost()
                                .rounded_full()
                                .icon(LucideIconName::Close)
                                .tooltip(crate::i18n::tr(lang, "Close menu", "Cerrar menú"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.compact_modal_menu_open = false;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .child({
                let has_query = !self.settings_search_input.read(cx).value().trim().is_empty();
                h_flex()
                    .w_full()
                    .flex_shrink_0()
                    .px(ui_px(14.))
                    .pt(ui_px(4.))
                    .pb(ui_px(12.))
                    .items_center()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .h(ui_px(34.))
                            .px(ui_px(10.))
                            .gap_2()
                            .items_center()
                            .rounded(crate::theme::radius::control())
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .child(
                                Icon::new(LucideIconName::Search)
                                    .size(ui_px(13.5))
                                    .flex_shrink_0()
                                    .text_color(muted),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&self.settings_search_input).appearance(false)),
                            )
                            .when(has_query, |row| {
                                row.child(
                                    Button::new("clear-settings-search")
                                        .xsmall()
                                        .ghost()
                                        .rounded_full()
                                        .icon(LucideIconName::Close)
                                        .tooltip(crate::i18n::tr(lang, "Clear search", "Limpiar búsqueda"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.settings_search_input.update(cx, |input, cx| {
                                                input.set_value(String::new(), window, cx);
                                            });
                                            cx.notify();
                                        })),
                                )
                            }),
                    )
            })
            .child(self.render_account_menu_contents(is_fullscreen, Some(active_modal), cx))
            .child(
                h_flex()
                    .w_full()
                    .px_3()
                    .py_2()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_size(ui_px(10.))
                            .text_color(gpui::Hsla { alpha: 0.62, ..muted })
                            .child(format!("Cockpit v{}", env!("CARGO_PKG_VERSION"))),
                    )
                    .child(
                        h_flex()
                            .id("modal-hub-quit-btn")
                            .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(lang, "Quit Cockpit completely", "Salir completamente de Cockpit")))
                            .min_h(ui_px(32.))
                            .px(ui_px(10.))
                            .py(ui_px(4.))
                            .rounded_full()
                            .when(theme.high_contrast, |button| {
                                button.border_1().border_color(pal.hairline)
                            })
                            .items_center()
                            .gap_1()
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .tooltip(move |w, cx| {
                                make_wrapped_tooltip(
                                    crate::i18n::tr(
                                        lang,
                                        "Quit Cockpit completely",
                                        "Salir completamente de Cockpit",
                                    )
                                    .into(),
                                    w,
                                    cx,
                                )
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.save_workspace_snapshot();
                                #[cfg(target_os = "windows")]
                                {
                                    crate::tray::remove_tray_icon();
                                    crate::tray::exit_completely();
                                }
                                cx.quit();
                            }))
                            .child(Icon::new(LucideIconName::Close).size(ui_px(10.5)).text_color(muted))
                            .child(
                                div()
                                    .text_size(ui_px(10.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(fg)
                                    .child(crate::i18n::tr(lang, "Quit", "Salir")),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod modal_hub_tests {
    use super::*;

    #[test]
    fn rail_respects_the_drawer_breakpoint_and_explicit_collapse() {
        for w in [320., 600., HUB_INLINE_WIDTH - 0.5, HUB_INLINE_WIDTH, 1080.] {
            assert_eq!(inline_rail_width(false, w, false), 0.);
            assert_eq!(inline_rail_width(true, w, true), 0.);
            let width = inline_rail_width(true, w, false);
            assert_eq!(width > 0., w >= HUB_INLINE_WIDTH);
            if width > 0. {
                assert!(w - 32. - width >= 420.);
            }
        }
    }

    #[test]
    fn menu_hub_sidebar_applies_to_all_submenu_windows_and_skips_spotlight_popups() {
        assert!(is_menu_hub_modal(ActiveModal::Profile));
        assert!(is_menu_hub_modal(ActiveModal::Appearance));
        assert!(is_menu_hub_modal(ActiveModal::Accessibility));
        assert!(is_menu_hub_modal(ActiveModal::Vpn));
        assert!(is_menu_hub_modal(ActiveModal::Accounts));
        assert!(is_menu_hub_modal(ActiveModal::Bridges));
        assert!(is_menu_hub_modal(ActiveModal::TodoList));
        assert!(is_menu_hub_modal(ActiveModal::Trash));
        assert!(is_menu_hub_modal(ActiveModal::StarredOutputs));
        assert!(is_menu_hub_modal(ActiveModal::AssistantBot));
        assert!(is_menu_hub_modal(ActiveModal::Changes));
        assert!(!is_menu_hub_modal(ActiveModal::GitPublish));
        assert!(!should_show_hub_sidebar(ActiveModal::GitPublish, false));
        assert!(is_menu_hub_modal(ActiveModal::BlindCompare));
        assert!(is_menu_hub_modal(ActiveModal::Presets));
        assert!(is_menu_hub_modal(ActiveModal::Projects));
        assert!(is_menu_hub_modal(ActiveModal::Spaces));
        assert!(is_menu_hub_modal(ActiveModal::TriageInbox));
        assert!(!is_menu_hub_modal(ActiveModal::ProjectSettings));
        assert!(is_menu_hub_modal(ActiveModal::ChatRules));
        assert!(should_show_hub_sidebar(ActiveModal::ChatRules, false));
        assert!(!should_show_hub_sidebar(ActiveModal::ChatRules, true));
        assert!(is_menu_hub_modal(ActiveModal::BugReport));
        assert!(is_menu_hub_modal(ActiveModal::Drafts));
        assert!(!is_menu_hub_modal(ActiveModal::QuickSearch));
        assert!(should_show_hub_sidebar(ActiveModal::Drafts, false));
        assert!(!should_show_hub_sidebar(ActiveModal::Drafts, true));
        assert!(!is_menu_hub_modal(ActiveModal::CommandPalette));
        assert!(!should_show_hub_sidebar(ActiveModal::TodoList, true));
        assert!(!should_show_hub_sidebar(ActiveModal::AssistantBot, true));
        assert!(!should_show_hub_sidebar(ActiveModal::StarredOutputs, true));
        assert!(!should_show_hub_sidebar(ActiveModal::Trash, true));
        assert!(!should_show_hub_sidebar(ActiveModal::Usage, true));
        assert!(should_show_hub_sidebar(ActiveModal::Quotas, false));
        assert!(!should_show_hub_sidebar(ActiveModal::Quotas, true));
        assert!(!is_menu_hub_modal(ActiveModal::Colab));
        assert!(!should_show_hub_sidebar(ActiveModal::Colab, false));
        assert!(!should_show_hub_sidebar(ActiveModal::Colab, true));
        assert!(should_show_hub_sidebar(ActiveModal::BugReport, false));
        assert!(!should_show_hub_sidebar(ActiveModal::BugReport, true));
        assert!(should_show_hub_sidebar(ActiveModal::TodoList, false));
        assert!(should_show_hub_sidebar(ActiveModal::AssistantBot, false));
        assert!(should_show_hub_sidebar(ActiveModal::Usage, false));
        assert!(should_show_hub_sidebar(ActiveModal::Profile, false));
        assert!(!should_show_hub_sidebar(ActiveModal::ProjectSettings, false));
        assert_eq!(menu_group_for_modal(ActiveModal::Skills), None);
        assert_eq!(menu_group_for_modal(ActiveModal::Accounts), None);
        assert_eq!(
            bridges_header_title(crate::i18n::UiLanguage::En),
            "Connections & MCP"
        );
        assert_eq!(
            bridges_header_title(crate::i18n::UiLanguage::Es),
            "Conexiones y MCP"
        );
        assert!(hub_rail_resets_standalone(ActiveModal::Bridges));
        assert!(hub_rail_resets_standalone(ActiveModal::BugReport));
        assert!(hub_rail_resets_standalone(ActiveModal::Accounts));
        assert!(!hub_rail_resets_standalone(ActiveModal::QuickSearch));
    }
}
