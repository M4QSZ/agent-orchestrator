//! Panel derecho **Navegador Interno Nativo** + Live Preview + Chrome CDP.
//!
//! Tres pestañas en el panel derecho:
//! 1. **Navegador (nativo):** WebView2 (Windows) / WKWebView (macOS) real embebido dentro del panel
//!    con 60 fps, teclado/video/audio nativos, perfil persistente, múltiples pestañas y DevTools.
//!    En **Linux** usa Chromium `--headless=new` + CDP en segundo plano (módulo aislado solo-Linux,
//!    `0` bytes en Windows/macOS y sin ventana externa).
//! 2. **Local / Apps:** servidores localhost, HTML estáticos y ventanas nativas (abrir aquí o fuera).
//! 3. **Chrome CDP:** conexión opcional a Chrome Trabajo (`:9223`) / remoto (`:9222`) vía screencast.

use crate::readability::ui_px;
use std::sync::Arc;

use super::*;
use crate::app::native_browser::{BrowserProfile, DEFAULT_HOME_URL, NativeBrowserHost, normalize_omnibox_input};
use orchestrator_runtime::cdp_browser::{
    CdpCommand, CdpPageInfo, CdpScreencastSession, map_canvas_to_viewport,
};
use orchestrator_runtime::live_preview::{PreviewKind, PreviewTarget};

mod backdrop;
mod cdp;
mod cdp_input;
mod cdp_view;
mod geometry;
mod local;
mod native;
mod native_view;

pub(in crate::app) use backdrop::{LiveGlassBounds, LiveGlassHole, track_glass_bounds};
use geometry::{bounds_contains, build_multi_rounded_cutout_path_corners};

impl AgentCockpitApp {
    pub(in crate::app) fn chat_markdown_view(
        state: &Entity<TextViewState>,
        cx: &Context<Self>,
    ) -> TextView {
        let open = Self::chat_link_opener(cx);
        let open_for_emoji: Arc<dyn Fn(&str, &mut Window, &mut gpui::App) + Send + Sync> =
            Arc::new(open.clone());
        TextView::new(state)
            .markdown_block_parser(crate::flat_emoji::parse_emoji_markdown_block)
            .markdown_block_renderer(
                crate::flat_emoji::EMOJI_MARKDOWN_BLOCK_NAME,
                move |node, window, cx| {
                    crate::flat_emoji::render_emoji_markdown_block(
                        node,
                        window,
                        cx,
                        open_for_emoji.clone(),
                    )
                },
            )
            .on_link_click(move |url, event, window, cx| {
                let activate = match event {
                    gpui::ClickEvent::Mouse(click) => {
                        matches!(click.up.button, gpui::MouseButton::Left | gpui::MouseButton::Middle)
                    }
                    gpui::ClickEvent::Keyboard(_) => true,
                    gpui::ClickEvent::Touch(click) => !click.long_press,
                };
                if activate {
                    open(url, window, cx);
                }
            })
    }

    pub(in crate::app) fn chat_link_opener(
        cx: &Context<Self>,
    ) -> impl Fn(&str, &mut Window, &mut gpui::App) + Clone + Send + Sync + 'static {
        let view = cx.weak_entity();
        move |target, window, cx| {
            let _ = view.update(cx, |this, cx| this.open_chat_link(target, window, cx));
        }
    }

    fn open_chat_link(
        &mut self,
        target: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let trimmed = target.trim();
        if let Ok(url) = url::Url::parse(trimmed)
            && matches!(url.scheme(), "http" | "https")
        {
            self.open_url_in_native_browser(url.into(), window, cx);
            return;
        }
        let cwd = self
            .active_thread_ref()
            .map(|t| t.working_dir.as_path())
            .unwrap_or(self.working_dir.as_path());
        if let Some((path, line)) = resolve_local_link_path(trimmed, cwd) {
            if path.exists() {
                if let Some(line_num) = line
                    && path.is_file()
                {
                    open_path_in_editor_at_line(&path, line_num);
                } else if path.is_file() && is_archive_or_package_path(&path) {
                    reveal_path_in_file_manager(&path);
                } else {
                    open_path_in_system(&path);
                }
            } else if let Some(parent) = path.parent().filter(|p| p.exists()) {
                open_path_in_system(parent);
            } else {
                self.attach_notice = Some(format!(
                    "{}: {}",
                    crate::i18n::t("File not found", "Archivo no encontrado"),
                    path.display()
                ));
                cx.notify();
            }
            return;
        }
        if url::Url::parse(trimmed).is_ok() {
            cx.open_url(trimmed);
        }
    }

    pub(in crate::app) fn open_preview_panel(&mut self, cx: &mut Context<Self>) {
        if self.right_panel_open && !self.right_panel_menu_open && self.right_panel_preview_open {
            self.close_preview_panel(cx);
            return;
        }
        self.show_browser(cx);
    }

    fn show_browser(&mut self, cx: &mut Context<Self>) {
        self.subagent_view = None;
        self.right_panel_menu_open = false;
        self.right_panel_changes_open = false;
        self.right_panel_media_open = false;
        self.right_panel_roblox_open = false;
        self.right_panel_terminal_open = false;
        self.right_panel_preview_open = true;
        self.right_panel_open = true;
        self.right_panel_tab_seq = self.right_panel_tab_seq.wrapping_add(1);
        if self.right_panel_width < 460.0 {
            self.right_panel_width = 520.0;
        }
        self.activate_browser(cx);
        cx.notify();
    }

    fn current_browser_profile(&self) -> BrowserProfile {
        if self.project_hub_dir.is_none() && self.active_thread_ref().is_some_and(|t| t.is_assistant_bot) {
            BrowserProfile::Assistant
        } else {
            BrowserProfile::Cockpit
        }
    }

    fn browser_scope_is_current(&self, epoch: u64) -> bool {
        self.right_panel_open
            && self.right_panel_preview_open
            && self.native_browser.open
            && self.native_browser.epoch == epoch
            && self.native_browser.thread == self.active_thread
            && self.native_browser.active.profile == self.current_browser_profile()
    }

    fn clear_browser_panel_state(&mut self) {
        self.stop_cdp_session();
        self.cdp_pages.clear();
        #[cfg(target_os = "linux")]
        {
            self.cdp_pending_navigation = None;
        }
        self.preview_targets.clear();
        self.preview_snapshot_path = None;
        self.preview_selected_label = None;
        self.preview_busy = false;
        self.preview_notice = None;
    }

    fn activate_browser(&mut self, cx: &mut Context<Self>) {
        let profile = self.current_browser_profile();
        if !self.native_browser.activate(profile, self.active_thread) {
            return;
        }
        self.clear_browser_panel_state();
        let sec = orchestrator_runtime::browser_snapshot::load_security_config();
        self.preview_tab = if NativeBrowserHost::is_supported() && !sec.prefer_chrome_cdp {
            PreviewTab::NativeBrowser
        } else {
            PreviewTab::ChromeCdp
        };
        self.refresh_preview_targets(cx);
        if self.preview_tab == PreviewTab::ChromeCdp {
            self.refresh_cdp_pages(cfg!(target_os = "linux"), cx);
        }
    }

    pub(in crate::app) fn switch_browser_engine(
        &mut self,
        next: PreviewTab,
        auto_launch_cdp: bool,
        cx: &mut Context<Self>,
    ) {
        if self.preview_tab == next {
            if next == PreviewTab::ChromeCdp && auto_launch_cdp {
                self.refresh_cdp_pages(true, cx);
            }
            return;
        }
        if next != PreviewTab::NativeBrowser {
            self.native_browser.hide_all();
        }
        self.preview_tab = next;
        match next {
            PreviewTab::ChromeCdp => {
                self.refresh_cdp_pages(auto_launch_cdp, cx);
            }
            PreviewTab::LocalApps => {
                self.refresh_preview_targets(cx);
            }
            PreviewTab::NativeBrowser => {
                self.native_browser.active.host.retry_initial_tab();
            }
        }
        cx.notify();
    }

    fn deactivate_browser(&mut self) {
        self.native_browser.close();
        self.native_browser_poll_task = None;
        self.clear_browser_panel_state();
    }

    pub(in crate::app) fn close_preview_panel(&mut self, cx: &mut Context<Self>) {
        self.right_panel_preview_open = false;
        self.right_panel_open = false;
        self.deactivate_browser();
        self.native_browser.focus_parent();
        cx.notify();
    }

    pub(in crate::app) fn back_from_preview_panel(&mut self, cx: &mut Context<Self>) {
        self.right_panel_preview_open = false;
        self.right_panel_menu_open = true;
        self.deactivate_browser();
        self.native_browser.focus_parent();
        cx.notify();
    }

    pub(in crate::app) fn native_browser_should_be_visible(&self) -> bool {
        NativeBrowserHost::is_supported()
            && self.right_panel_open
            && self.right_panel_preview_open
            && self.preview_tab == PreviewTab::NativeBrowser
            && self.subagent_view.is_none()
            && !self.right_panel_changes_open
            && !self.right_panel_media_open
            && !self.right_panel_roblox_open
            && !self.right_panel_terminal_open
            && self.active_modal.is_none()
            && !self.right_panel_menu_open
            && self.right_panel_drag_preview.is_none()
            && self.sidebar_drag_preview.is_none()
    }
}

impl AgentCockpitApp {
    pub(in crate::app) fn render_preview_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let tab = if self.preview_tab == PreviewTab::NativeBrowser && !NativeBrowserHost::is_supported() {
            PreviewTab::ChromeCdp
        } else {
            self.preview_tab
        };

        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .when(native_browser::temporary_profile(self.native_browser.active.profile), |col| {
                col.child(div().px_3().py_1p5().text_size(ui_px(11.)).text_color(pal.warn)
                    .child(crate::i18n::t(
                        "Temporary assistant profile. Saving sign-ins separately requires macOS 14 or later.",
                        "Perfil temporal del asistente. Para guardar sesiones por separado se requiere macOS 14 o posterior.",
                    )))
            })
            .when_some(self.preview_notice.clone(), |col, note| {
                col.child(
                    div()
                        .px_3()
                        .py_1p5()
                        .text_size(ui_px(10.5))
                        .text_color(pal.warn)
                        .child(note),
                )
            })
            .child(match tab {
                PreviewTab::NativeBrowser => self
                    .render_native_browser_body(pal.border, pal.hairline, fg, muted, cx)
                    .into_any_element(),
                PreviewTab::LocalApps => self
                    .render_local_preview_body(pal.border, pal.hairline, fg, muted, cx)
                    .into_any_element(),
                PreviewTab::ChromeCdp => self
                    .render_cdp_browser_body(pal.border, pal.hairline, fg, muted, cx)
                    .into_any_element(),
            })
    }

    fn open_browser_destination(&mut self, url: &str, cx: &mut Context<Self>) {
        self.preview_notice = orchestrator_runtime::browser_open::open_url(url).err();
        cx.notify();
    }

    fn canva_browser_action(&self, destination: String, cx: &Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .w_full()
            .flex_wrap()
            .items_center()
            .gap_1p5()
            .px_1()
            .child(
                div().text_size(ui_px(11.)).text_color(cx.theme().muted_foreground)
                    .child(crate::i18n::t("Verification repeating?", "¿Se repite la verificación?")),
            )
            .child(
                Button::new("canva-system-browser")
                    .xsmall()
                    .outline()
                    .icon(LucideIconName::ExternalLink)
                    .label(crate::i18n::t("Open Canva in browser", "Abrir Canva en el navegador"))
                    .tooltip(crate::i18n::t(
                        "Continue in your default browser. Your Cockpit tab stays open.",
                        "Continúa en tu navegador habitual. Tu pestaña de Cockpit queda abierta.",
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_browser_destination(&destination, cx);
                    })),
            )
    }
}
