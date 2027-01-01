//! Ciclo de vida y posicionamiento superior-centro de la ventana flotante del HUD de Dive In.
//!
//! Todas las llamadas Win32/GPUI que crean, actualizan o cierran la ventana (`open_window`,
//! `update_window`, `remove_window`) se ejecutan en una tarea diferida **fuera** del préstamo
//! mutable de `AgentCockpitApp` para evitar panics reentrantes en `WM_PAINT` / `SetWindowPos`.

use gpui::{
    AppContext as _, Bounds, Context, InteractiveElement as _, ParentElement as _, Styled as _,
    WindowBounds, WindowDecorations, WindowKind, WindowOptions, div, point, px, size,
};
use gpui_kit::assets::IconName as LucideIconName;
use gpui_kit::component::Icon;

use super::AgentCockpitApp;
use super::desktop_pet;
use super::dive_in_hud::{DiveInHudView, HUD_HEIGHT, HUD_WIDTH};
use crate::readability::ui_px;

pub(super) fn hud_icon_btn(
    id: &'static str,
    bg: gpui::Hsla,
    border: gpui::Hsla,
    hover_bg: gpui::Hsla,
    opacity: f32,
    fg: gpui::Hsla,
    icon: LucideIconName,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .size(ui_px(26.))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .opacity(opacity)
        .hover(move |s| s.bg(hover_bg))
        .child(Icon::new(icon).size(ui_px(12.5)).text_color(fg))
}

/// Calcula los límites top-center centrados en la pantalla primaria/activa.
pub(super) fn top_center_bounds(area: Bounds<gpui::Pixels>) -> Bounds<gpui::Pixels> {
    let w = px(HUD_WIDTH).min(area.size.width);
    let h = px(HUD_HEIGHT).min(area.size.height);
    let x = area.left() + (area.size.width - w) * 0.5;
    let y = area.top() + px(8.0);
    Bounds::new(point(x, y), size(w, h))
}

impl AgentCockpitApp {
    /// Abre (o mantiene) el HUD flotante superior-centro de Mascota para Modo Dive In.
    pub(in crate::app) fn open_dive_in_hud(&mut self, cx: &mut Context<Self>) {
        let owner = cx.entity();
        cx.spawn(async move |weak, cx| {
            let Ok((active, existing)) = weak.read_with(cx, |app, _| {
                (app.dive_in.is_hud_alive(), app.dive_in.hud_window)
            }) else {
                return;
            };
            if !active {
                return;
            }
            if let Some(handle) = existing {
                if cx.update_window(handle, |_, _, cx| cx.refresh_windows()).is_ok() {
                    return;
                }
                let _ = weak.update(cx, |app, _| {
                    if app.dive_in.hud_window == Some(handle) {
                        app.dive_in.hud_window = None;
                    }
                });
            }

            let opened = cx.update(|cx| {
                let display = cx.displays().into_iter().next();
                let area = display
                    .as_ref()
                    .map(|d| d.visible_bounds())
                    .unwrap_or_else(|| Bounds::new(point(px(0.), px(0.)), size(px(1440.), px(900.))));
                let bounds = top_center_bounds(area);
                let options = WindowOptions {
                    display_id: display.map(|d| d.id()),
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    kind: WindowKind::Floating,
                    titlebar: None,
                    focus: false,
                    is_resizable: false,
                    is_minimizable: false,
                    app_owns_titlebar_drag: false,
                    window_decorations: Some(WindowDecorations::Client),
                    #[cfg(target_os = "macos")]
                    macos_window_background: gpui::MacosWindowBackground::Transparent,
                    #[cfg(target_os = "windows")]
                    windows_window_background: gpui::WindowsWindowBackground::Transparent,
                    #[cfg(target_os = "linux")]
                    linux_window_background: gpui::LinuxWindowBackground::Transparent,
                    ..Default::default()
                };
                cx.open_window(options, |window, cx| {
                    desktop_pet::native::setup_hud(window);
                    let view = cx.new(|cx| {
                        cx.observe(&owner, |_, _, cx| cx.notify()).detach();
                        DiveInHudView::new(owner.downgrade(), window, cx)
                    });
                    cx.new(|cx| gpui_kit::base::Root::new(view, window, cx).bg(gpui::transparent_black()))
                })
                .ok()
                .map(gpui::AnyWindowHandle::from)
            });

            if let Some(handle) = opened {
                let still_active = weak
                    .update(cx, |app, _| {
                        if app.dive_in.is_hud_alive() {
                            app.dive_in.hud_window = Some(handle);
                            true
                        } else {
                            false
                        }
                    })
                    .unwrap_or(false);
                if !still_active {
                    let _ = cx.update_window(handle, |_, window, _| window.remove_window());
                }
            }
        })
        .detach();
    }

    /// Cierra inmediatamente el HUD flotante de Mascota al salir de Modo Dive In.
    pub(in crate::app) fn close_dive_in_hud(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.dive_in.hud_window.take() {
            cx.spawn(async move |_, cx| {
                let _ = cx.update_window(handle, |_, window, _| {
                    window.remove_window();
                });
            })
            .detach();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orchestrator_runtime::live_voice::LiveVoiceState;

    #[test]
    fn hud_places_centered_at_top_of_screen() {
        let screen = Bounds::new(point(px(0.), px(0.)), size(px(1920.), px(1080.)));
        let r = top_center_bounds(screen);
        assert!((r.center().x.as_f32() - 960.0).abs() < 0.5);
        assert_eq!(r.top(), px(8.0));
        assert_eq!(r.size.width, px(HUD_WIDTH));
    }

    #[test]
    fn pet_action_reacts_to_voice_activity_and_pause() {
        let ov_idle = orchestrator_runtime::pc_overlay::PcControlState::default();
        let center = (720.0, 48.0);
        assert_eq!(DiveInHudView::choose_pet_action(LiveVoiceState::Listening, true, 0.01, false, false, &ov_idle, center), "idle");
        assert_eq!(DiveInHudView::choose_pet_action(LiveVoiceState::Listening, true, 0.25, false, false, &ov_idle, center), "look-7");
        assert_eq!(DiveInHudView::choose_pet_action(LiveVoiceState::Listening, true, 0.0, true, false, &ov_idle, center), "look-7");
        assert_eq!(DiveInHudView::choose_pet_action(LiveVoiceState::ExecutingTool, true, 0.0, false, false, &ov_idle, center), "thinking");
        assert_eq!(DiveInHudView::choose_pet_action(LiveVoiceState::Listening, false, 0.0, false, false, &ov_idle, center), "paused");
        assert_eq!(DiveInHudView::choose_pet_action(LiveVoiceState::Listening, true, 0.3, false, true, &ov_idle, center), "permission");
        let mut ov_act = ov_idle;
        ov_act.active = true;
        ov_act.cursor_visible = true;
        ov_act.cursor_x = 1200;
        ov_act.cursor_y = 48;
        ov_act.cursor_action = "click".into();
        assert_eq!(DiveInHudView::choose_pet_action(LiveVoiceState::Listening, true, 0.0, false, false, &ov_act, center), "look-0");
    }
}
