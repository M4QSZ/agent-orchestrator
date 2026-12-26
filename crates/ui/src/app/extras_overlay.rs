//! Contenedor de superposición para modales flotantes de Cockpit.

use crate::readability::ui_px;
use super::*;

// Reserve enough space for a settings page alongside the 268px rail.
pub(super) const HUB_INLINE_WIDTH: f32 = 720.;
const HUB_RAIL_WIDTH: f32 = 268.;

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
            .when(!is_narrow_drawer, |col| col.w(ui_px(HUB_RAIL_WIDTH - 8.)))
            .flex_shrink_0()
            .my_2()
            .ml_2()
            .min_h_0()
            .rounded(crate::theme::controls::concentric_radius(
                crate::theme::radius::PANEL,
                8.0,
            ))
            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .overflow_hidden()
            .bg(theme.glass_sidebar_bg())
            .border_1()
            .border_color(theme.glass_panel_border())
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
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(pal.hairline)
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

    // =========================================================================
    // Rendering: Floating Card Views (Bridges, Skills, Accounts, Usage, Equipos, etc.)
    // =========================================================================
    pub(in crate::app) fn render_floating_modal_overlay(
        &self,
        modal: ActiveModal,
        is_fullscreen: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let modal_glass = theme_pal.glass && !theme_pal.high_contrast;
        let modal_bg = theme_pal.glass_hub_modal_bg();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let scrim = if is_dark { rgba(0x00000084) } else { rgba(0x00000038) };
        let row_hover = pal.row_hover;

        let (icon, title): (LucideIconName, String) = match modal {
            ActiveModal::Bridges => (
                LucideIconName::Plug,
                bridges_header_title(lang).into(),
            ),
            ActiveModal::Skills => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "Skills", "Skills").into(),
            ),
            ActiveModal::Models => (
                LucideIconName::SlidersHorizontal,
                crate::i18n::tr(lang, "Custom Models", "Modelos personalizados").into(),
            ),
            ActiveModal::Changes => (
                LucideIconName::FileText,
                crate::i18n::tr(lang, "Code Changes (Diff)", "Cambios en el Código (Diff)").into(),
            ),
            ActiveModal::Accounts => (
                LucideIconName::LogIn,
                crate::i18n::tr(lang, "Accounts & Sign-In", "Cuentas e Inicio de Sesión").into(),
            ),
            ActiveModal::Quotas => (
                LucideIconName::Zap,
                crate::i18n::tr(lang, "Live Quotas", "Cuotas en vivo").into(),
            ),
            ActiveModal::Usage => (
                LucideIconName::Flame,
                crate::i18n::tr(lang, "Usage & Stats", "Uso y estadísticas").into(),
            ),
            ActiveModal::Colab => (
                LucideIconName::Sparkles,
                "Google Colab GPU".into(),
            ),
            ActiveModal::Benchmarks => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "Benchmarks & Comparison", "Benchmarks y Comparativa Real").into(),
            ),
            ActiveModal::Commands => (
                LucideIconName::SquareTerminal,
                crate::i18n::tr(lang, "Command Queue", "Cola de comandos").into(),
            ),
            ActiveModal::RemotePairing => (
                LucideIconName::Monitor,
                crate::i18n::tr(lang, "Devices & Phone QR", "Equipos y QR para teléfono").into(),
            ),
            ActiveModal::ImportHistory => (
                LucideIconName::Clock,
                crate::i18n::tr(lang, "Import Existing Chats", "Traer conversaciones existentes").into(),
            ),
            ActiveModal::BugReport => (
                LucideIconName::Bug,
                crate::i18n::tr(lang, "Bug Detector (0 tokens)", "Detector de bugs (sin tokens)").into(),
            ),
            ActiveModal::QuickSearch => (
                LucideIconName::Search,
                crate::i18n::tr(lang, "Global Chat Search", "Búsqueda global en chats").into(),
            ),
            ActiveModal::CommandPalette => (
                LucideIconName::Search,
                crate::i18n::tr(lang, "Command Palette", "Paleta de comandos").into(),
            ),
            ActiveModal::Onboarding => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "Getting Started", "Asistente inicial").into(),
            ),
            ActiveModal::Accessibility => (
                LucideIconName::Eye,
                crate::i18n::tr(lang, "Accessibility", "Accesibilidad").into(),
            ),
            ActiveModal::ComputerControl => (
                LucideIconName::Monitor,
                crate::i18n::tr(
                    lang,
                    "Dive In Mode · Cursor, Voice & Browser",
                    "Modo Dive In · Cursor, Voz y Navegador",
                )
                .into(),
            ),
            ActiveModal::Vpn => (
                if self.vpn_info.state.is_protected() {
                    LucideIconName::ShieldCheck
                } else {
                    LucideIconName::ShieldOff
                },
                crate::i18n::tr(
                    lang,
                    "Proton VPN · Per-CLI Routing",
                    "Proton VPN · Enrutado por CLI",
                )
                .into(),
            ),
            ActiveModal::Appearance => (
                LucideIconName::Palette,
                crate::i18n::tr(lang, "Personalization & Themes (23 presets)", "Personalización y temas (23 paletas)").into(),
            ),
            ActiveModal::Profile => (
                LucideIconName::User,
                crate::i18n::tr(lang, "Your Profile & Account", "Tu perfil y cuenta").into(),
            ),
            ActiveModal::GitPublish => (
                LucideIconName::FileText,
                crate::i18n::tr(lang, "Git Publish · Commit, Push & PR", "Git Publish · Commit, Push y PR").into(),
            ),
            ActiveModal::TriageInbox => (
                LucideIconName::List,
                crate::i18n::tr(lang, "Triage Inbox (Active Chats)", "Bandeja Triage (Chats activos)").into(),
            ),
            ActiveModal::Presets => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "1-Click Presets (Pro & Simple)", "Presets 1-clic (Pro y Modo Simple)").into(),
            ),
            ActiveModal::BlindCompare => (
                LucideIconName::Zap,
                crate::i18n::tr(lang, "Blind A/B Compare + Synthesis", "Comparativa A/B ciega + Síntesis").into(),
            ),
            ActiveModal::LiveVoice => (
                LucideIconName::Mic,
                crate::i18n::tr(lang, "Live Voice (Gemini Live · BYOK)", "Voz en Vivo (Gemini Live · BYOK)").into(),
            ),
            ActiveModal::Projects => (
                LucideIconName::FolderOpen,
                crate::i18n::tr(lang, "Projects & Rules", "Proyectos y reglas").into(),
            ),
            ActiveModal::Spaces => (
                LucideIconName::SlidersHorizontal,
                crate::i18n::tr(lang, "Modes & Spaces", "Modos y espacios").into(),
            ),
            ActiveModal::ProjectSettings => {
                let dir = self.current_modal_project_dir();
                let pname = dir
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| dir.display().to_string());
                (
                    LucideIconName::SlidersHorizontal,
                    format!(
                        "{pname} · {}",
                        crate::i18n::tr(lang, "Project Settings", "Ajustes del proyecto")
                    ),
                )
            }
            ActiveModal::AssistantBot => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "Personal assistant", "Asistente personal").into(),
            ),
            ActiveModal::WhatsNew => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "Updates & what's new", "Actualizaciones y novedades").into(),
            ),
            ActiveModal::ChatRules => (
                LucideIconName::Pin,
                crate::i18n::tr(lang, "Chat rules", "Reglas del chat").into(),
            ),
            ActiveModal::Drafts => (
                LucideIconName::Pencil,
                format!("{} ({})", crate::i18n::tr(lang, "Drafts", "Borradores"), self.draft_count()),
            ),
            ActiveModal::StarredOutputs => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "Starred outputs", "Outputs favoritos").into(),
            ),
            ActiveModal::TodoList => (
                LucideIconName::Check,
                crate::i18n::tr(lang, "To-Do List", "Lista de Tareas").into(),
            ),
            ActiveModal::Trash => (
                LucideIconName::Close,
                crate::i18n::tr(lang, "Trash", "Papelera").into(),
            ),
        };

        let modal_seq = self.modal_anim_seq;
        let show_hub_sidebar = should_show_hub_sidebar(modal, self.modal_standalone);
        let compact_hub = show_hub_sidebar && self.last_viewport_w < HUB_INLINE_WIDTH;
        let menu_visible = compact_hub && self.compact_modal_menu_open;
        let rail = inline_rail_width(show_hub_sidebar, self.last_viewport_w, self.modal_rail_collapsed);
        let (modal_max_w, modal_max_h) = if modal == ActiveModal::Skills && !show_hub_sidebar {
            (620.0, 510.0)
        } else if modal == ActiveModal::Quotas && !show_hub_sidebar {
            (560.0, 580.0)
        } else if modal == ActiveModal::Colab {
            (660.0, 620.0)
        } else if modal == ActiveModal::ChatRules && !show_hub_sidebar {
            let rows = self.active_chat_pinned_rules().len().clamp(1, 5) as f32;
            (540.0, 218.0 + rows * 52.0)
        } else if modal == ActiveModal::Drafts && !show_hub_sidebar {
            let rows = self.draft_count().clamp(1, 6) as f32;
            (620.0, 152.0 + 70.0 * rows)
        } else if show_hub_sidebar {
            (MODAL_HUB_MAX_W, MODAL_MAX_H)
        } else {
            (MODAL_MAX_W, MODAL_MAX_H)
        };
        let reserve_top_win_bar =
            !is_fullscreen && !cfg!(target_os = "macos") && !prefers_left_window_controls();
        let narrow_vp = self.last_viewport_w > 0.0 && self.last_viewport_w < 460.0;
        let pad_x = if narrow_vp { ui_px(8.) } else { ui_px(16.) };
        let pad_y = if reserve_top_win_bar {
            px(46.).max(ui_px(46.))
        } else if narrow_vp {
            ui_px(8.)
        } else {
            ui_px(16.)
        };
        div()
            .id("floating-modal-backdrop")
            .occlude()
            .absolute()
            .inset_0()
            .bg(scrim)
            .flex()
            .items_center()
            .justify_center()
            .px(pad_x)
            .py(pad_y)
            .when(reserve_top_win_bar, |bg| {
                // Keep the top window drag bar interactive above modals on Windows/Linux
                // so `— □ ×` controls never collide with or clip behind modal cards.
                bg.child(
                    div()
                        .id("modal-top-drag-strip")
                        .absolute()
                        .top_0()
                        .left_0()
                        .right(px(108.).max(ui_px(108.)))
                        .h(px(44.).max(ui_px(44.)))
                        .window_control_area(gpui::WindowControlArea::Drag)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|_, ev: &gpui::MouseDownEvent, window, cx| {
                                cx.stop_propagation();
                                if ev.click_count >= 2 {
                                    window.zoom_window();
                                } else {
                                    window.start_window_move();
                                }
                            }),
                        ),
                )
            })
            .on_click(cx.listener(|this, _, _, cx| {
                if this.active_modal == Some(ActiveModal::WhatsNew) {
                    orchestrator_runtime::updater::mark_current_version_seen();
                }
                this.active_modal = None;
                cx.notify();
            }))
            .child(
                h_flex()
                    .relative()
                    .items_stretch()
                    .id("floating-modal-card")
                    .role(gpui::Role::Dialog)
                    .aria_modal(true)
                    .aria_label(if menu_visible {
                        crate::i18n::tr(lang, "Settings", "Ajustes").to_owned()
                    } else {
                        title.clone()
                    })
                    .occlude()
                    .w_full()
                    .max_w(ui_px(modal_max_w))
                    .h_full()
                    .max_h(ui_px(modal_max_h))
                    .min_w_0()
                    .min_h_0()
                    .rounded(crate::theme::radius::panel())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .when(modal_glass, |d| d.backdrop_blur(px(18.)))
                    .bg(modal_bg)
                    .border_1()
                    .border_color(pal.border)
                    .shadow(floating_card_shadow(is_dark, true))
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .when(rail > 0., |card| {
                        card.child(self.render_modal_hub_sidebar(modal, is_fullscreen, cx))
                    })
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .overflow_hidden()
                            .child(
                                h_flex()
                                    .w_full()
                                    .flex_shrink_0()
                                    .occlude()
                                    .pt(if narrow_vp { ui_px(10.) } else { ui_px(12.) })
                                    .pb(ui_px(6.))
                                    .pl(if narrow_vp { ui_px(12.) } else { ui_px(16.) })
                                    .pr(if narrow_vp { ui_px(10.) } else { ui_px(12.) })
                                    .items_center()
                                    .justify_between()
                                    .gap(if narrow_vp { ui_px(8.) } else { ui_px(12.) })
                                    .child(
                                        h_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .items_center()
                                            .gap_2p5()
                                            .when(show_hub_sidebar, |row| {
                                                let label = if rail > 0. {
                                                    crate::i18n::tr(lang, "Hide settings menu", "Ocultar menú de ajustes")
                                                } else if menu_visible {
                                                    crate::i18n::tr(lang, "Back", "Volver")
                                                } else {
                                                    crate::i18n::tr(lang, "Settings menu", "Menú de ajustes")
                                                };
                                                row.child(
                                                    div().id("compact-menu-control").flex_shrink_0().child(
                                                        Button::new("toggle-compact-menu")
                                                            .small()
                                                            .rounded_full()
                                                            .ghost()
                                                            .icon(if menu_visible || rail > 0. {
                                                                LucideIconName::ChevronLeft
                                                            } else {
                                                                LucideIconName::List
                                                            })
                                                            .tooltip(label)
                                                            .tab_stop(true)
                                                            .accessibility_label(label)
                                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                                if compact_hub {
                                                                    this.compact_modal_menu_open = !this.compact_modal_menu_open;
                                                                } else {
                                                                    this.modal_rail_collapsed = !this.modal_rail_collapsed;
                                                                }
                                                                cx.notify();
                                                            })),
                                                    ),
                                                )
                                            })
                                            .when(!show_hub_sidebar, |row| row.child(
                                                div()
                                                    .size(ui_px(26.))
                                                    .rounded_full()
                                                    .bg(pal.pill_bg)
                                                    .border_1()
                                                    .border_color(pal.hairline)
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .flex_shrink_0()
                                                    .child({
                                                        let theme_pal = crate::theme::current_palette();
                                                        if modal == ActiveModal::AssistantBot {
                                                            desktop_pet::icon(
                                                                self.bot_draft.pet_id.as_deref(),
                                                                self.bot_draft.accent_rgb_u32(),
                                                                crate::theme::controls::NAV_ICON,
                                                            )
                                                        } else if modal == ActiveModal::StarredOutputs {
                                                            let star_col = crate::duotone_icons::theme_icon_color(
                                                                &theme_pal,
                                                                crate::duotone_icons::IconRole::Star,
                                                                true,
                                                                fg,
                                                                muted,
                                                            );
                                                            Icon::empty()
                                                                .data(sidebar_rows::STAR_FILLED_ICON_SVG)
                                                                .size(ui_px(13.))
                                                                .text_color(star_col)
                                                                .into_any_element()
                                                        } else if modal == ActiveModal::TodoList {
                                                            let todo_col = crate::duotone_icons::theme_icon_color(
                                                                &theme_pal,
                                                                crate::duotone_icons::IconRole::Todo,
                                                                true,
                                                                fg,
                                                                muted,
                                                            );
                                                            Icon::empty()
                                                                .data(todo_trash_modals::TODO_CHECK_FILLED_ICON_SVG)
                                                                .size(ui_px(13.))
                                                                .text_color(todo_col)
                                                                .into_any_element()
                                                        } else if modal == ActiveModal::Trash {
                                                            let trash_col = crate::duotone_icons::theme_icon_color(
                                                                &theme_pal,
                                                                crate::duotone_icons::IconRole::Trash,
                                                                true,
                                                                fg,
                                                                muted,
                                                            );
                                                            Icon::empty()
                                                                .data(todo_trash_modals::TRASH_FILLED_ICON_SVG)
                                                                .size(ui_px(13.))
                                                                .text_color(trash_col)
                                                                .into_any_element()
                                                        } else {
                                                            Icon::new(icon)
                                                                .size(ui_px(13.))
                                                                .text_color(muted)
                                                                .into_any_element()
                                                        }
                                                    }),
                                            ))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_sm()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(fg)
                                                    .child(title),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("close-modal-btn")
                                            .map(|b| cockpit_button::keyboard_button(b, crate::i18n::tr(lang, "Close", "Cerrar")))
                                            .size(ui_px(32.))
                                            .flex_shrink_0()
                                            .bg(pal.pill_bg)
                                            .rounded_full()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(move |s| s.bg(row_hover))
                                            .tooltip(move |w, cx| {
                                                make_wrapped_tooltip(
                                                    crate::i18n::tr(lang, "Close", "Cerrar").into(),
                                                    w,
                                                    cx,
                                                )
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if this.active_modal == Some(ActiveModal::WhatsNew) {
                                                    orchestrator_runtime::updater::mark_current_version_seen();
                                                }
                                                this.active_modal = None;
                                                cx.notify();
                                            }))
                                            .child(Icon::new(LucideIconName::Close).size(ui_px(13.5)).text_color(muted)),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .flex_1()
                                    .w_full()
                                    .min_w_0()
                                    .min_h_0()
                                    .items_stretch()
                                    .overflow_hidden()
                                    .child(if modal == ActiveModal::AssistantBot {
                                        self.render_assistant_bot_modal(cx).into_any_element()
                                    } else if modal == ActiveModal::Drafts {
                                        self.render_drafts(cx).into_any_element()
                                    } else if modal == ActiveModal::Profile {
                                        div()
                                            .flex_1()
                                            .h_full()
                                            .min_w_0()
                                            .min_h_0()
                                            .overflow_hidden()
                                            .child(self.render_profile_modal(cx))
                                            .into_any_element()
                                    } else {
                                        div()
                                            .id(("modal-scroll-body", modal as usize))
                                            .when(modal == ActiveModal::Accessibility, |body| {
                                                crate::readability::scroll_panel(
                                                    body.focusable().tab_stop(true),
                                                    &self.accessibility_scroll,
                                                    lang == crate::i18n::UiLanguage::En,
                                                )
                                            })
                                            .flex_1()
                                            .h_full()
                                            .min_w_0()
                                            .min_h_0()
                                            .overflow_y_scroll()
                                            .overflow_x_hidden()
                                            .px(if narrow_vp { ui_px(12.) } else { ui_px(20.) })
                                            .pt(if narrow_vp { ui_px(10.) } else { ui_px(14.) })
                                            .pb(ui_px(28.))
                                            .child(match modal {
                                                ActiveModal::Bridges => self.render_bridges_modal(cx).into_any_element(),
                                                ActiveModal::Skills => self.render_skills_modal((self.last_viewport_w - 32.).min(modal_max_w) - rail - 42., cx).into_any_element(),
                                                ActiveModal::Models => self.render_models_modal(cx).into_any_element(),
                                                ActiveModal::Changes => self.render_changes_modal(cx).into_any_element(),
                                                ActiveModal::Accounts => self.render_accounts_modal(cx).into_any_element(),
                                                ActiveModal::Quotas => self.render_quotas_modal(cx).into_any_element(),
                                                ActiveModal::Usage => self.render_usage_modal(cx).into_any_element(),
                                                ActiveModal::Colab => self.render_colab_modal(cx).into_any_element(),
                                                ActiveModal::Benchmarks => self.render_benchmarks_modal(cx).into_any_element(),
                                                ActiveModal::Commands => self.render_commands(cx).into_any_element(),
                                                ActiveModal::RemotePairing => self.render_equipos(cx).into_any_element(),
                                                ActiveModal::ImportHistory => {
                                                    self.render_import_modal(cx).into_any_element()
                                                }
                                                ActiveModal::BugReport => {
                                                    self.render_bug_modal(cx).into_any_element()
                                                }
                                                ActiveModal::QuickSearch => {
                                                    self.render_quick_search_modal(cx).into_any_element()
                                                }
                                                ActiveModal::CommandPalette => {
                                                    self.render_command_palette_modal(cx).into_any_element()
                                                }
                                                ActiveModal::Onboarding => {
                                                    self.render_onboarding_modal(cx).into_any_element()
                                                }
                                                ActiveModal::Accessibility => {
                                                    crate::readability::panel(
                                                        lang == crate::i18n::UiLanguage::En,
                                                        &self.accessibility_scroll,
                                                        cx,
                                                    )
                                                }
                                                ActiveModal::ComputerControl => {
                                                    self.render_computer_control_modal(cx).into_any_element()
                                                }
                                                ActiveModal::Vpn => {
                                                    self.render_vpn_modal(cx).into_any_element()
                                                }
                                                ActiveModal::Appearance => {
                                                    let width = ((self.last_viewport_w - 32.).min(modal_max_w) - rail - 42.).max(200.0);
                                                    self.render_appearance_modal(width, cx).into_any_element()
                                                }
                                                ActiveModal::Profile | ActiveModal::AssistantBot => unreachable!(),
                                                ActiveModal::GitPublish => {
                                                    self.render_git_publish_modal(cx).into_any_element()
                                                }
                                                ActiveModal::TriageInbox => {
                                                    self.render_triage_inbox_modal(cx).into_any_element()
                                                }
                                                ActiveModal::Presets => {
                                                    self.render_presets_modal(cx).into_any_element()
                                                }
                                                ActiveModal::BlindCompare => {
                                                    self.render_blind_compare_modal(cx).into_any_element()
                                                }
                                                ActiveModal::LiveVoice => {
                                                    self.render_live_voice_settings_body(cx).into_any_element()
                                                }
                                                ActiveModal::Projects => {
                                                    self.render_projects_modal(true, cx).into_any_element()
                                                }
                                                ActiveModal::Spaces => {
                                                    self.render_spaces_modal(cx).into_any_element()
                                                }
                                                ActiveModal::ChatRules => self.render_chat_rules(cx).into_any_element(),
                                                ActiveModal::ProjectSettings => {
                                                    self.render_projects_modal(false, cx).into_any_element()
                                                }
                                                ActiveModal::WhatsNew => {
                                                    self.render_whats_new_modal(cx).into_any_element()
                                                }
                                                ActiveModal::Drafts => unreachable!("dedicated draft list"),
                                                ActiveModal::StarredOutputs => {
                                                    self.render_starred_outputs_modal(cx).into_any_element()
                                                }
                                                ActiveModal::TodoList => {
                                                    self.render_todo_list_modal(cx).into_any_element()
                                                }
                                                ActiveModal::Trash => {
                                                    self.render_trash_modal(cx).into_any_element()
                                                }
                                            })
                                            .into_any_element()
                                    }),
                            )
                    )
                    // Full-height slide-over overlay drawer inside the modal on narrow windows (<720px)
                    // so no top bar ever cuts over the hub sidebar.
                    .when(menu_visible, |card| {
                        let drawer_scrim = if crate::theme::current_palette().glass {
                            rgba(0x00000000)
                        } else if is_dark {
                            rgba(0x00000066)
                        } else {
                            rgba(0x00000028)
                        };
                        card.child(
                            h_flex()
                                .id("narrow-hub-drawer-overlay")
                                .occlude()
                                .absolute()
                                .inset_0()
                                .items_stretch()
                                .bg(drawer_scrim)
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.compact_modal_menu_open = false;
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .id("narrow-hub-drawer-panel")
                                        .h_full()
                                        .max_w(gpui::relative(0.88))
                                        .min_w_0()
                                        .pb_4()
                                        .flex()
                                        .items_stretch()
                                        .on_click(|_, _, cx| cx.stop_propagation())
                                        .child(self.render_modal_hub_sidebar(modal, is_fullscreen, cx)),
                                ),
                        )
                    })
                    // Translate without changing the card's measured height. The
                    // backdrop fades its entire subtree, including the card, once.
                    .with_animation(
                        ("floating-modal-card-in", modal_seq),
                        crate::theme::motion::entrance(),
                        |card, t| card.relative().top(ui_px(crate::theme::motion::card_offset(t))),
                    ),
            )
            .with_animation(
                ("floating-modal-backdrop-in", modal_seq),
                crate::theme::motion::entrance(),
                |bg, t| bg.opacity(t),
            )
    }

    pub(in crate::app) fn render_starred_outputs_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let pal = crate::theme::current_palette();
        let star_gold = gpui::rgb_to_hsla(if is_dark {
            rgb(0xfbbf24)
        } else {
            rgb(0xd97706)
        });
        let card_bg = pal.pill_bg;
        let hover_bg = pal.row_hover;

        struct StarredItem {
            thread_id: ThreadId,
            thread_title: String,
            archived: bool,
            turn_ix: usize,
            turn_id: usize,
            model_label: String,
            preview: String,
            full_markdown: String,
        }

        let mut items: Vec<StarredItem> = Vec::new();
        for th in &self.threads {
            if th.is_trashed() {
                continue;
            }
            let clean_title = sidebar_rows::clean_sidebar_thread_title(&th.title, &th.working_dir);
            for (turn_ix, tu) in th.turns.iter().enumerate() {
                if !tu.is_user && tu.starred {
                    let full = tu.markdown_text.trim().to_string();
                    let collapsed: String = full.split_whitespace().collect::<Vec<_>>().join(" ");
                    let mut preview: String = collapsed.chars().take(240).collect();
                    if collapsed.chars().count() > 240 {
                        preview.push('…');
                    }
                    items.push(StarredItem {
                        thread_id: th.id,
                        thread_title: clean_title.clone(),
                        archived: th.archived,
                        turn_ix,
                        turn_id: tu.id,
                        model_label: tu.model_label.clone(),
                        preview,
                        full_markdown: full,
                    });
                }
            }
        }
        items.sort_by(|a, b| b.turn_id.cmp(&a.turn_id));

        let fav_images: Vec<PathBuf> = self
            .favorite_images
            .iter()
            .map(PathBuf::from)
            .filter(|p| p.exists())
            .collect();

        if items.is_empty() && fav_images.is_empty() {
            return v_flex()
                .w_full()
                .py_10()
                .items_center()
                .justify_center()
                .gap_2p5()
                .child(
                    div()
                        .size(ui_px(40.))
                        .rounded_full()
                        .bg(pal.pill_bg)
                        .border_1()
                        .border_color(pal.hairline)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Icon::empty()
                                .data(sidebar_rows::STAR_OUTLINE_ICON_SVG)
                                .size(ui_px(18.))
                                .text_color(muted),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(fg)
                        .child(crate::i18n::tr(
                            lang,
                            "No starred outputs yet",
                            "Aún no tienes outputs favoritos",
                        )),
                )
                .child(
                    div()
                        .max_w(ui_px(380.))
                        .text_center()
                        .text_xs()
                        .text_color(muted)
                        .child(crate::i18n::tr(
                            lang,
                            "Click the star icon on any assistant response or image to save it here for quick access.",
                            "Haz clic en la estrella de cualquier respuesta o imagen para guardarla aquí y volver rápido.",
                        )),
                );
        }

        v_flex()
            .w_full()
            .gap_3()
            .when(!fav_images.is_empty(), |col| {
                col.child(
                    v_flex()
                        .w_full()
                        .gap_1p5()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(muted)
                                .child(format!(
                                    "★ {} ({})",
                                    crate::i18n::tr(lang, "Starred images", "Imágenes favoritas"),
                                    fav_images.len()
                                )),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .flex_wrap()
                                .gap_2()
                                .children(fav_images.into_iter().enumerate().map(|(ix, img_path)| {
                                    let open_p = img_path.clone();
                                    let unfav_p = img_path.clone();
                                    let fname = img_path
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("image")
                                        .to_string();
                                    v_flex()
                                        .id(("starred-fav-img", ix))
                                        .w(ui_px(148.))
                                        .max_w_full()
                                        .p(ui_px(4.))
                                        .gap(ui_px(4.))
                                        .rounded(crate::theme::radius::control())
                                        .border_1()
                                        .border_color(pal.hairline)
                                        .bg(card_bg)
                                        .child(
                                            div()
                                                .id(("starred-fav-img-open", ix))
                                                .w_full()
                                                .h(ui_px(84.))
                                                .rounded(crate::theme::controls::concentric_radius(
                                                    crate::theme::radius::CONTROL,
                                                    4.0,
                                                ))
                                                .overflow_hidden()
                                                .cursor_pointer()
                                                .on_click(move |_, _, _| {
                                                    open_path_in_system(&open_p);
                                                })
                                                .child(
                                                    crate::thumb_cache::thumbnail_img(img_path, 148.0)
                                                        .w_full()
                                                        .h_full()
                                                        .object_fit(gpui::ObjectFit::Cover),
                                                ),
                                        )
                                        .child(
                                            h_flex()
                                                .w_full()
                                                .items_center()
                                                .justify_between()
                                                .gap_1()
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_size(ui_px(10.5))
                                                        .text_color(fg)
                                                        .child(fname),
                                                )
                                                .child(
                                                    Button::new(("starred-fav-img-unstar", ix))
                                                        .xsmall()
                                                        .rounded_full()
                                                        .ghost()
                                                        .child(
                                                            div()
                                                                .text_size(ui_px(11.))
                                                                .text_color(star_gold)
                                                                .child("★"),
                                                        )
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.toggle_favorite_image(&unfav_p, cx);
                                                        })),
                                                ),
                                        )
                                })),
                        ),
                )
            })
            .when(!items.is_empty(), |col| {
                col.child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(muted)
                        .child(format!(
                            "★ {} ({})",
                            crate::i18n::tr(lang, "Starred responses", "Respuestas favoritas"),
                            items.len()
                        )),
                )
            })
            .children(items.into_iter().map(|item| {
                let tid = item.thread_id;
                let turn_ix = item.turn_ix;
                let turn_id = item.turn_id;
                let full_md = item.full_markdown;
                let copied = self
                    .copied_turn
                    .is_some_and(|(id, at)| id == turn_id && at.elapsed() < std::time::Duration::from_secs(2));
                v_flex()
                    .id(("starred-output-card", turn_id))
                    .w_full()
                    .p_3()
                    .gap_2()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .bg(card_bg)
                    .border_1()
                    .border_color(pal.hairline)
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Icon::empty()
                                            .data(sidebar_rows::STAR_FILLED_ICON_SVG)
                                            .size(ui_px(12.))
                                            .flex_shrink_0()
                                            .text_color(star_gold),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(item.thread_title),
                                    )
                                    .when(item.archived, |row| {
                                        row.child(
                                            div()
                                                .flex_shrink_0()
                                                .px(ui_px(6.))
                                                .py(ui_px(1.))
                                                .rounded_full()
                                                .bg(hover_bg)
                                                .text_size(ui_px(9.5))
                                                .text_color(muted)
                                                .child(crate::i18n::tr(lang, "Archived", "Archivado")),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(ui_px(10.5))
                                    .text_color(muted)
                                    .child(item.model_label),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .text_xs()
                            .line_height(ui_px(17.))
                            .text_color(gpui::Hsla { alpha: 0.86, ..fg })
                            .child(item.preview),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_end()
                            .gap_1()
                            .child(
                                Button::new(("starred-open-btn", turn_id))
                                    .xsmall()
                                    .rounded_full()
                                    .ghost()
                                    .icon(LucideIconName::ArrowUpRight)
                                    .label(crate::i18n::tr(lang, "Open", "Abrir"))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.switch_to_thread(tid, window, cx);
                                        this.jump_to_turn(turn_ix, cx);
                                        this.active_modal = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new(("starred-copy-btn", turn_id))
                                    .xsmall()
                                    .rounded_full()
                                    .ghost()
                                    .icon(if copied {
                                        LucideIconName::Check
                                    } else {
                                        LucideIconName::Copy
                                    })
                                    .label(if copied {
                                        crate::i18n::tr(lang, "Copied", "Copiado")
                                    } else {
                                        crate::i18n::tr(lang, "Copy", "Copiar")
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                            full_md.clone(),
                                        ));
                                        this.copied_turn =
                                            Some((turn_id, std::time::Instant::now()));
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new(("starred-unstar-btn", turn_id))
                                    .xsmall()
                                    .rounded_full()
                                    .ghost()
                                    .label(crate::i18n::tr(lang, "Unstar", "Quitar"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.toggle_star_turn(tid, turn_id, cx);
                                    })),
                            ),
                    )
            }))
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
        assert!(is_menu_hub_modal(ActiveModal::GitPublish));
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
