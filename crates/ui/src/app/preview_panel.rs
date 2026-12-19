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

    /// DirectComposition draws GPUI above child HWNDs. Leave a GPU-antialiased rounded
    /// cutout around the WebView2 viewport in every ancestor background (`body` and the right
    /// panel card) so the embedded browser's corners integrate seamlessly like macOS `WKWebView`.
    pub(in crate::app) fn with_browser_backdrop(
        &self,
        surface: gpui::Div,
        background: gpui::Background,
        outer_radius: f32,
    ) -> gpui::Div {
        self.with_glass_cutout_backdrop(surface, background, outer_radius, Vec::new())
    }

    /// Paints a top or bottom fade scrim across a sidebar/right-panel gutter while punching
    /// exact per-corner rounded cutouts strictly inside `panel_holes` (so zero dark scrim ever
    /// bleeds behind translucent floating glass panels or over Windows WebView2).
    pub(in crate::app) fn with_panel_cutout_scrim(
        &self,
        surface: gpui::Div,
        background: gpui::Background,
        panel_holes: Vec<(f32, f32, f32, f32, f32)>,
    ) -> gpui::Div {
        if panel_holes.is_empty() {
            return surface.bg(background);
        }
        surface.child(
            gpui::canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let mut holes: Vec<(gpui::Bounds<gpui::Pixels>, [f32; 4])> =
                        Vec::with_capacity(panel_holes.len());
                    let zoom = crate::readability::zoom_factor();
                    for &(x, y, w, h, radius) in &panel_holes {
                        let (hx, hy, hw, hh, hr) = (x * zoom, y * zoom, w * zoom, h * zoom, radius * zoom);
                        if hw >= 2.0 && hh >= 2.0 {
                            let raw = gpui::Bounds::new(
                                gpui::point(px(hx.round()), px(hy.round())),
                                gpui::size(px(hw.round()), px(hh.round())),
                            );
                            let clipped = bounds.intersect(&raw);
                            if !clipped.is_empty() {
                                let same_left = (f32::from(clipped.origin.x) - f32::from(raw.origin.x)).abs() <= 1.0;
                                let same_top = (f32::from(clipped.origin.y) - f32::from(raw.origin.y)).abs() <= 1.0;
                                let same_right = (f32::from(clipped.bottom_right().x) - f32::from(raw.bottom_right().x)).abs() <= 1.0;
                                let same_bottom = (f32::from(clipped.bottom_right().y) - f32::from(raw.bottom_right().y)).abs() <= 1.0;
                                let corners = [
                                    if same_top && same_left { hr } else { 0.0 },
                                    if same_top && same_right { hr } else { 0.0 },
                                    if same_bottom && same_right { hr } else { 0.0 },
                                    if same_bottom && same_left { hr } else { 0.0 },
                                ];
                                holes.push((clipped, corners));
                            }
                        }
                    }
                    if holes.is_empty() {
                        window.paint_quad(gpui::PaintQuad::new(bounds).background(background));
                        return;
                    }
                    if let Some(path) = build_multi_rounded_cutout_path_corners(bounds, 0.0, &holes) {
                        window.paint_path(path, background);
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
    }
}

pub(in crate::app) type LiveGlassBounds =
    std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>>;

pub(in crate::app) struct LiveGlassHole {
    pub(in crate::app) card: LiveGlassBounds,
    pub(in crate::app) clip: Option<LiveGlassBounds>,
    pub(in crate::app) radius_logical: f32,
}

/// Zero-cost prepaint bounds tracker placed inside floating Liquid Glass cards and their
/// animated slide slots so the root backdrop cutout aligns pixel-for-pixel every frame.
pub(in crate::app) fn track_glass_bounds(slot: LiveGlassBounds) -> gpui::AnyElement {
    gpui::canvas(
        move |bounds, _, _| {
            slot.set(Some(bounds));
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

impl AgentCockpitApp {
    /// Paints `background` across `surface` while punching GPU-antialiased rounded cutouts for
    /// floating Frosted Glass panels (1:1 parity with macOS's `CAShapeLayer` mask) AND for
    /// the native WebView2 viewport on Windows when visible. Automatically deduplicates any inner
    /// hole already enclosed by an outer panel cutout so opposite-winding fill never inverts.
    pub(in crate::app) fn with_glass_cutout_backdrop(
        &self,
        surface: gpui::Div,
        background: gpui::Background,
        outer_radius: f32,
        panel_holes: Vec<(f32, f32, f32, f32, f32)>,
    ) -> gpui::Div {
        self.with_glass_cutout_backdrop_live(
            surface,
            background,
            outer_radius,
            panel_holes,
            Vec::new(),
        )
    }

    /// Frame-exact variant of [`Self::with_glass_cutout_backdrop`] that reads live GPUI prepaint
    /// bounds from floating Liquid Glass cards (intersected with their animated slide slots),
    /// eliminating zoom rounding drift, 1px border seams, and slide open/close flashes on
    /// Windows 10, Windows 11, and Linux.
    pub(in crate::app) fn with_glass_cutout_backdrop_live(
        &self,
        surface: gpui::Div,
        background: gpui::Background,
        outer_radius: f32,
        panel_holes: Vec<(f32, f32, f32, f32, f32)>,
        live_holes: Vec<LiveGlassHole>,
    ) -> gpui::Div {
        let needs_browser_hole = cfg!(target_os = "windows")
            && self.native_browser_should_be_visible()
            && self.native_browser.active.host.has_tabs();
        if panel_holes.is_empty() && live_holes.is_empty() && !needs_browser_hole {
            return surface.bg(background);
        }
        let viewport = Arc::clone(&self.native_browser_bounds);
        surface.child(
            gpui::canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let zoom = crate::readability::zoom_factor();
                    let outer_r = (outer_radius * zoom).max(0.0);
                    let mut holes: Vec<(gpui::Bounds<gpui::Pixels>, [f32; 4])> =
                        Vec::with_capacity(live_holes.len() + panel_holes.len() + 1);
                    for live in &live_holes {
                        let Some(raw) = live.card.get() else {
                            continue;
                        };
                        // Inset 0.5px inside the card's 1px border so the backdrop meets the
                        // border's center with zero bright gap and zero double-darkening overlap.
                        let rw = f32::from(raw.size.width) - 1.0;
                        let rh = f32::from(raw.size.height) - 1.0;
                        if rw < 2.0 || rh < 2.0 {
                            continue;
                        }
                        let inset_raw = gpui::Bounds::new(
                            gpui::point(
                                px(f32::from(raw.origin.x) + 0.5),
                                px(f32::from(raw.origin.y) + 0.5),
                            ),
                            gpui::size(px(rw), px(rh)),
                        );
                        let mut clipped = bounds.intersect(&inset_raw);
                        if let Some(clip_bounds) = live.clip.as_ref().and_then(|c| c.get()) {
                            clipped = clipped.intersect(&clip_bounds);
                        }
                        if !clipped.is_empty()
                            && f32::from(clipped.size.width) >= 1.5
                            && f32::from(clipped.size.height) >= 1.5
                        {
                            let hr = (live.radius_logical * zoom - 0.5).max(0.0);
                            let same_left =
                                (f32::from(clipped.origin.x) - f32::from(inset_raw.origin.x)).abs()
                                    <= 1.0;
                            let same_top =
                                (f32::from(clipped.origin.y) - f32::from(inset_raw.origin.y)).abs()
                                    <= 1.0;
                            let same_right = (f32::from(clipped.bottom_right().x)
                                - f32::from(inset_raw.bottom_right().x))
                            .abs()
                                <= 1.0;
                            let same_bottom = (f32::from(clipped.bottom_right().y)
                                - f32::from(inset_raw.bottom_right().y))
                            .abs()
                                <= 1.0;
                            let corners = [
                                if same_top && same_left { hr } else { 0.0 },
                                if same_top && same_right { hr } else { 0.0 },
                                if same_bottom && same_right { hr } else { 0.0 },
                                if same_bottom && same_left { hr } else { 0.0 },
                            ];
                            holes.push((clipped, corners));
                        }
                    }
                    for &(x, y, w, h, radius) in &panel_holes {
                        let (hx, hy, hw, hh, hr) = (
                            x * zoom + 0.5,
                            y * zoom + 0.5,
                            w * zoom - 1.0,
                            h * zoom - 1.0,
                            (radius * zoom - 0.5).max(0.0),
                        );
                        if hw >= 2.0 && hh >= 2.0 {
                            let clipped = bounds.intersect(&gpui::Bounds::new(
                                gpui::point(px(hx), px(hy)),
                                gpui::size(px(hw), px(hh)),
                            ));
                            if !clipped.is_empty() {
                                holes.push((clipped, [hr; 4]));
                            }
                        }
                    }
                    if needs_browser_hole
                        && let Some((bx, by, bw, bh)) = viewport.lock().ok().and_then(|g| *g)
                    {
                        let clipped = bounds.intersect(&gpui::Bounds::new(
                            gpui::point(px(bx.round()), px(by.round())),
                            gpui::size(px(bw.round()), px(bh.round())),
                        ));
                        if !clipped.is_empty()
                            && !holes.iter().any(|(outer_h, _)| bounds_contains(*outer_h, clipped))
                        {
                            holes.push((clipped, [crate::theme::radius::SURFACE_INNER * zoom; 4]));
                        }
                    }
                    if holes.is_empty() {
                        let quad = gpui::PaintQuad::new(bounds)
                            .corner_radii(px(outer_r))
                            .background(background);
                        window.paint_quad(quad);
                        return;
                    }
                    if let Some(path) =
                        build_multi_rounded_cutout_path_corners(bounds, outer_r, &holes)
                    {
                        window.paint_path(path, background);
                    } else if holes.len() == 1 {
                        let hole = holes[0].0;
                        let end = bounds.bottom_right();
                        let inner_end = hole.bottom_right();
                        let widths = gpui::Edges {
                            left: hole.origin.x - bounds.origin.x,
                            right: end.x - inner_end.x,
                            top: hole.origin.y - bounds.origin.y,
                            bottom: end.y - inner_end.y,
                        };
                        window.paint_quad(
                            gpui::PaintQuad::new(bounds)
                                .corner_radii(px(outer_r))
                                .border_widths(widths)
                                .border_color(background),
                        );
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
    }

    pub(in crate::app) fn sync_native_browser(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.right_panel_open || !self.right_panel_preview_open {
            if self.native_browser.open {
                self.deactivate_browser();
            }
            return;
        }
        self.activate_browser(cx);
        if !self.can_share_browser() {
            self.native_browser.reader = None;
        }
        self.start_native_browser_poll(cx);
        if std::mem::take(&mut self.native_browser.reset_inputs) {
            // set_value also clears undo history. Do not keep drafts, an old URL
            // or text typed into the CDP field when changing profile.
            let session = &self.native_browser.active;
            #[cfg(target_os = "linux")]
            let url = self.cdp_pending_navigation.clone().unwrap_or_else(|| session.initial_url.clone());
            #[cfg(not(target_os = "linux"))]
            let url = session.host.active_url().unwrap_or_else(|| session.initial_url.clone());
            self.browser_url_input.update(cx, |input, cx| input.set_value(url, window, cx));
            self.browser_type_input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        #[cfg(target_os = "linux")]
        if let Some(session) = &self.cdp_session {
            let snap = session.metadata();
            if snap.connected && !snap.current_url.is_empty()
                && snap.current_url != self.native_browser.active.current_url
            {
                self.native_browser.active.current_url = snap.current_url.clone();
                self.native_browser.active.remember_site(&snap.current_url);
                self.update_native_browser_address(snap.current_url, window, cx);
            }
        }
        if !NativeBrowserHost::is_supported() {
            return;
        }
        let visible = self.native_browser_should_be_visible();
        let bounds = self.native_browser_bounds.lock().ok().and_then(|g| *g);
        let session = &mut self.native_browser.active;
        let sync = session.host.sync(bounds, visible, &session.initial_url);
        if let Some(next_url) = sync.active_url_changed {
            self.native_browser.active.remember_site(&next_url);
            self.update_native_browser_address(next_url, window, cx);
        }
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        if let Some(tab) = sync.tab_to_build {
            let profile = self.native_browser.active.profile;
            let weak = cx.weak_entity();
            window
                .spawn(cx, async move |cx| {
                    let Some(completed) = tab.build(profile, cx) else {
                        return;
                    };
                    let _ = cx.update(|window, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            let owner = this.native_browser.for_profile(profile);
                            let result = owner.host.finish_tab_build(completed, &owner.initial_url);
                            if this.browser_scope_is_current(this.native_browser.epoch)
                                && this.native_browser.active.profile == profile
                                && this.preview_tab == PreviewTab::NativeBrowser
                            {
                                match result {
                                    Ok(url) => {
                                        this.preview_notice = None;
                                        this.update_native_browser_address(url, window, cx);
                                    }
                                    Err(error) => this.preview_notice = Some(error),
                                }
                                cx.notify();
                            }
                        });
                    });
                })
                .detach();
        }
    }

    fn update_native_browser_address(
        &self,
        url: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.browser_url_input.update(cx, |input, cx| {
            if !input.focus_handle(cx).is_focused(window) {
                input.set_value(url, window, cx);
            }
        });
    }

    fn can_share_browser(&self) -> bool {
        self.pc_control
            && self.project_hub_dir.is_none()
            && self.browser_scope_is_current(self.native_browser.epoch)
            && self.active_thread_ref().is_some_and(|thread| {
                thread.permission_profile != PermissionProfile::SafeReadOnly
            })
    }

    pub(in crate::app) fn browser_reader_thread(&self) -> Option<ThreadId> {
        let thread = *self.native_browser.reader.as_deref()?;
        (self.can_share_browser() && Some(thread) == self.active_thread).then_some(thread)
    }

    fn browser_profile_bar(&self, cx: &Context<Self>) -> impl IntoElement {
        let active = self.browser_reader_thread().is_some();
        let epoch = self.native_browser.epoch;
        let pal = crate::theme::current_palette();
        let sec = orchestrator_runtime::browser_snapshot::load_security_config();
        let boxes_on = sec.show_bounding_boxes;
        let tab_now = self.preview_tab;
        let native_ok = NativeBrowserHost::is_supported();
        let name = match self.native_browser.active.profile {
            BrowserProfile::Cockpit => "Cockpit",
            BrowserProfile::Assistant => self.active_bot().display_name(),
        };
        let label = format!("{} · {name}", crate::i18n::t("Profile", "Perfil"));
        let help = if !self.pc_control {
            crate::i18n::t(
                "Enable Dive In Mode to allow DOM Vision & AI browser actions.",
                "Activa Modo Dive In para habilitar Visión DOM y acciones de IA.",
            )
        } else if !self.can_share_browser() {
            crate::i18n::t(
                "Open a local chat with editing permissions to enable AI browser control.",
                "Abre un chat local con permiso de edición para habilitar el control IA.",
            )
        } else if active {
            crate::i18n::t(
                "AI Control is active (DOM Vision [1][2][3]). Click 'Take Over' anytime to pause AI and browse/sign in manually.",
                "Control IA activo (Visión DOM [1][2][3]). Pulsa 'Tomar control' cuando quieras pausar a la IA y navegar o iniciar sesión manualmente.",
            )
        } else {
            crate::i18n::t(
                "Manual mode: AI cannot read or click this tab. Click 'AI Control' to let this chat use DOM Vision tools.",
                "Modo manual: la IA no puede leer ni hacer clic aquí. Pulsa 'Control IA' para autorizar Visión DOM a este chat.",
            )
        };
        let profile_info = format!("{label}\n{}\n{help}", crate::i18n::t(
            "WebView keeps isolated persistent sessions; switch to Chrome CDP anytime to reuse your logged-in Chrome sessions.",
            "WebView guarda sesiones persistentes aisladas; cambia a Chrome CDP cuando quieras reutilizar tus sesiones ya abiertas en Chrome.",
        ));
        h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap_1()
            .items_center()
            .justify_between()
            .child(
                h_flex()
                    .items_center()
                    .gap_1()
                    .when(native_ok, |row| {
                        row.child(
                            Button::new("browser-eng-webview")
                                .xsmall()
                                .rounded_full()
                                .when(tab_now == PreviewTab::NativeBrowser, |b| b.primary())
                                .when(tab_now != PreviewTab::NativeBrowser, |b| b.ghost())
                                .label("WebView")
                                .tooltip(crate::i18n::t(
                                    "Embedded native WebView (60fps, isolated persistent profile)",
                                    "WebView nativo embebido (60fps, perfil persistente aislado)",
                                ))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.switch_browser_engine(PreviewTab::NativeBrowser, false, cx);
                                })),
                        )
                    })
                    .child(
                        Button::new("browser-eng-cdp")
                            .xsmall()
                            .rounded_full()
                            .when(tab_now == PreviewTab::ChromeCdp, |b| b.primary())
                            .when(tab_now != PreviewTab::ChromeCdp, |b| b.ghost())
                            .label("Chrome CDP")
                            .tooltip(crate::i18n::t(
                                "Attach to live Chrome (:9222 / Work Chrome :9223) with your real signed-in sessions (zero auth issues)",
                                "Conecta con Chrome real (:9222 / Chrome Trabajo :9223) con tus sesiones ya iniciadas (cero problemas de auth)",
                            ))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.switch_browser_engine(PreviewTab::ChromeCdp, true, cx);
                            })),
                    )
                    .child(
                        Button::new("browser-eng-local")
                            .xsmall()
                            .rounded_full()
                            .when(tab_now == PreviewTab::LocalApps, |b| b.primary())
                            .when(tab_now != PreviewTab::LocalApps, |b| b.ghost())
                            .label(crate::i18n::t("Local", "Local"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.switch_browser_engine(PreviewTab::LocalApps, false, cx);
                            })),
                    )
                    .child(
                        div()
                            .id("browser-profile")
                            .px_1()
                            .truncate()
                            .text_size(ui_px(10.5))
                            .text_color(cx.theme().muted_foreground)
                            .tooltip(move |w, cx| make_wrapped_tooltip(profile_info.clone(), w, cx))
                            .child(name.to_string()),
                    ),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("browser-boxes-toggle")
                            .xsmall()
                            .rounded_full()
                            .when(boxes_on, |b| b.outline())
                            .when(!boxes_on, |b| b.ghost())
                            .label("[1]")
                            .tooltip(crate::i18n::t(
                                "Toggle numbered DOM Vision bounding boxes ([1], [2], [3]) on interactive elements",
                                "Mostrar u ocultar cajas numeradas de Visión DOM ([1], [2], [3]) sobre elementos interactivos",
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut cfg = orchestrator_runtime::browser_snapshot::load_security_config();
                                cfg.show_bounding_boxes = !cfg.show_bounding_boxes;
                                let next = cfg.show_bounding_boxes;
                                let _ = orchestrator_runtime::browser_snapshot::save_security_config(&cfg);
                                let accent = crate::theme::current_palette().primary_hex;
                                match this.preview_tab {
                                    PreviewTab::NativeBrowser => {
                                        this.native_browser.active.host.set_boxes_visible(next, accent);
                                    }
                                    PreviewTab::ChromeCdp => {
                                        if let Some(ref sess) = this.cdp_session {
                                            let js = if next {
                                                orchestrator_runtime::browser_snapshot::build_inspect_script(true, accent)
                                            } else {
                                                orchestrator_runtime::browser_snapshot::CLEAR_OVERLAYS_JS.to_string()
                                            };
                                            sess.send(CdpCommand::EvalJs(js));
                                        }
                                    }
                                    PreviewTab::LocalApps => {}
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("browser-reader")
                            .xsmall()
                            .rounded_full()
                            .when(active, |b| b.primary())
                            .when(!active, |b| b.outline())
                            .label(if active {
                                crate::i18n::t("Take Over", "Tomar control")
                            } else {
                                crate::i18n::t("AI Control", "Control IA")
                            })
                            .disabled(!self.can_share_browser())
                            .tooltip(help)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.browser_scope_is_current(epoch) {
                                    let revoking = active || !this.can_share_browser();
                                    this.native_browser.reader = if revoking {
                                        None
                                    } else {
                                        this.active_thread.map(Arc::new)
                                    };
                                    if revoking {
                                        this.native_browser.active.host.set_boxes_visible(false, pal.primary_hex);
                                        if let Some(ref sess) = this.cdp_session {
                                            sess.send(CdpCommand::EvalJs(
                                                orchestrator_runtime::browser_snapshot::CLEAR_OVERLAYS_JS.to_string(),
                                            ));
                                        }
                                    }
                                    cx.notify();
                                }
                            })),
                    ),
            )
    }

    fn auth_handoff_bar(&self, gate: &'static str, cx: &Context<Self>) -> impl IntoElement + use<> {
        let pal = crate::theme::current_palette();
        let active = self.browser_reader_thread().is_some();
        let on_cdp = self.preview_tab == PreviewTab::ChromeCdp;
        let msg = match gate {
            "payment" => crate::i18n::t(
                "Payment page detected — complete checkout manually.",
                "Página de pago detectada — completa el pago manualmente.",
            ),
            "captcha" => crate::i18n::t(
                "Verification challenge detected — complete it manually.",
                "Verificación humana detectada — complétala manualmente.",
            ),
            _ => crate::i18n::t(
                "Sign-in page — sign in here or switch to Chrome CDP (your logged-in sessions).",
                "Inicio de sesión — inicia aquí o cambia a Chrome CDP (tus sesiones ya abiertas).",
            ),
        };
        h_flex()
            .w_full()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_1p5()
            .px_2()
            .py_1()
            .rounded(crate::theme::radius::control())
            .bg(crate::theme::rgba_with_alpha(pal.warn_hex, 0.12))
            .border_1()
            .border_color(crate::theme::rgba_with_alpha(pal.warn_hex, 0.35))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(ui_px(10.5))
                    .text_color(cx.theme().foreground)
                    .child(msg),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_1()
                    .when(!on_cdp, |r| {
                        r.child(
                            Button::new("browser-auth-cdp")
                                .xsmall()
                                .outline()
                                .rounded_full()
                                .label(crate::i18n::t("Use Chrome CDP", "Usar Chrome CDP"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.switch_browser_engine(PreviewTab::ChromeCdp, true, cx);
                                })),
                        )
                    })
                    .when(active, |r| {
                        r.child(
                            Button::new("browser-auth-pause")
                                .xsmall()
                                .primary()
                                .rounded_full()
                                .label(crate::i18n::t("Take Over", "Tomar control"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.native_browser.reader = None;
                                    this.native_browser.active.host.set_boxes_visible(
                                        false,
                                        crate::theme::current_palette().primary_hex,
                                    );
                                    cx.notify();
                                })),
                        )
                    }),
            )
    }

    fn start_native_browser_poll(&mut self, cx: &mut Context<Self>) {
        if self.native_browser_poll_task.is_some() {
            return;
        }
        let task = cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(160))
                    .await;
                let grant = weak.read_with(cx, |this, _| {
                    this.native_browser.reader.as_ref().map(Arc::downgrade)
                }).ok().flatten();
                let request = if let Some(grant) = grant {
                    cx.background_spawn(async move {
                        orchestrator_runtime::browser_snapshot::Request::pending(grant)
                    }).await
                } else { None };
                let keep_going = weak
                    .update(cx, |this, cx| {
                        if !this.right_panel_open || !this.right_panel_preview_open {
                            this.native_browser_poll_task = None;
                            return false;
                        }
                        if this.browser_reader_thread().is_some()
                            && this.active_modal.is_none() && this.subagent_view.is_none()
                            && !this.right_panel_menu_open
                            && let Some(request) = request
                            && request.is_active()
                        {
                            match this.preview_tab {
                                #[cfg(any(target_os = "macos", target_os = "windows"))]
                                PreviewTab::NativeBrowser if this.native_browser_should_be_visible()
                                    && this.native_browser.active.host.has_visible_tab() => this.native_browser.active.host.inspect(request),
                                PreviewTab::ChromeCdp => {
                                    if let Some(ref session) = this.cdp_session {
                                        session.send(CdpCommand::Inspect(request));
                                    }
                                }
                                _ => {}
                            }
                        }
                        if this.preview_tab == PreviewTab::NativeBrowser && this.native_browser.active.host.has_pending_updates() {
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        });
        self.native_browser_poll_task = Some(task);
    }

    pub(in crate::app) fn open_url_in_native_browser(
        &mut self,
        raw_url: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let normalized = match normalize_omnibox_input(&raw_url) {
            Ok(u) => u,
            Err(e) => {
                self.preview_notice = Some(e);
                cx.notify();
                return;
            }
        };
        #[cfg(target_os = "linux")]
        let was_open = self.browser_scope_is_current(self.native_browser.epoch);
        self.show_browser(cx);
        self.preview_notice = None;
        self.browser_url_input.update(cx, |input, cx| {
            input.set_value(normalized.clone(), window, cx);
        });
        #[cfg(target_os = "linux")]
        {
            if let Some(ref sess) = self.cdp_session && sess.is_alive() {
                sess.send(CdpCommand::Navigate(normalized));
            } else if self.cdp_pending_navigation.replace(normalized).is_none() && was_open {
                self.refresh_cdp_pages(true, cx);
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let session = &mut self.native_browser.active;
            session.host.retry_initial_tab();
            if session.host.has_tabs() {
                if let Err(e) = session.host.navigate_active(&normalized) {
                    self.preview_notice = Some(e);
                }
            } else {
                session.initial_url = normalized;
            }
        }
        cx.notify();
    }

    pub(in crate::app) fn browser_navigate_from_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let raw = self.browser_url_input.read(cx).value().trim().to_string();
        if raw.is_empty() || !self.browser_scope_is_current(self.native_browser.epoch) {
            return;
        }
        match self.preview_tab {
            PreviewTab::NativeBrowser => {
                self.open_url_in_native_browser(raw, window, cx);
            }
            PreviewTab::ChromeCdp => {
                #[cfg(target_os = "linux")]
                self.open_url_in_native_browser(raw, window, cx);
                #[cfg(not(target_os = "linux"))]
                self.cdp_navigate_from_input(cx);
            }
            PreviewTab::LocalApps => {
                if NativeBrowserHost::is_supported() {
                    self.open_url_in_native_browser(raw, window, cx);
                } else {
                    self.preview_tab = PreviewTab::ChromeCdp;
                    self.cdp_navigate_from_input(cx);
                }
            }
        }
    }

    pub(crate) fn stop_cdp_session(&mut self) {
        if let Some(sess) = self.cdp_session.take() {
            sess.stop();
        }
        self.cdp_poll_task = None;
        if let Some(prev) = self.cdp_frame_image.take() {
            crate::thumb_cache::queue_gpu_drop(prev);
        }
        self.cdp_last_seq = 0;
    }

    pub(crate) fn release_runtime_resources_on_exit(&mut self) {
        self.deactivate_browser();
        self.embedded_terminal = None;
        orchestrator_runtime::pc_overlay::hide_native_overlay_on_main_thread();
    }

    pub(in crate::app) fn refresh_cdp_pages(&mut self, auto_launch: bool, cx: &mut Context<Self>) {
        self.preview_busy = true;
        self.preview_notice = None;
        #[cfg(target_os = "linux")]
        let (profile, initial_url) = (
            self.native_browser.active.profile,
            self.native_browser.active.initial_url.clone(),
        );
        let epoch = self.native_browser.epoch;
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    #[cfg(target_os = "linux")]
                    {
                        if auto_launch {
                            orchestrator_runtime::linux_headless_browser::ensure_linux_embedded_pages(
                                profile, &initial_url,
                            )
                        } else {
                            orchestrator_runtime::linux_headless_browser::list_linux_embedded_pages(profile)
                        }
                    }
                    #[cfg(not(target_os = "linux"))]
                    {
                        if auto_launch {
                            orchestrator_runtime::cdp_browser::ensure_work_chrome_pages()
                        } else {
                            orchestrator_runtime::cdp_browser::list_cdp_pages()
                        }
                    }
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if !this.browser_scope_is_current(epoch) {
                    return;
                }
                this.preview_busy = false;
                match res {
                    Ok(pages) => {
                        #[cfg(target_os = "linux")]
                        let first = pages.iter()
                            .find(|page| Some(&page.id) == this.native_browser.active.active_page.as_ref())
                            .or_else(|| pages.first()).cloned();
                        #[cfg(not(target_os = "linux"))]
                        let first = pages.first().cloned();
                        this.cdp_pages = pages;
                        this.preview_notice = None;
                        let needs_connect = this
                            .cdp_session
                            .as_ref()
                            .is_none_or(|s| !s.is_alive());
                        if needs_connect && let Some(p) = first {
                            this.connect_cdp_page(p, cx);
                        }
                        #[cfg(target_os = "linux")]
                        if let Some(url) = this.cdp_pending_navigation.take()
                            && this.right_panel_open
                            && this.right_panel_preview_open
                            && this.preview_tab == PreviewTab::ChromeCdp
                        {
                            if let Some(ref session) = this.cdp_session {
                                session.send(CdpCommand::Navigate(url));
                            } else if this.preview_notice.is_none() {
                                this.preview_notice = Some(
                                    crate::i18n::t(
                                        "No browser tab is connected.",
                                        "No hay una pestaña del navegador conectada.",
                                    )
                                    .into(),
                                );
                            }
                        }
                    }
                    Err(e) => {
                        #[cfg(target_os = "linux")]
                        {
                            this.cdp_pending_navigation = None;
                        }
                        this.cdp_pages.clear();
                        this.preview_notice = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    #[cfg(target_os = "linux")]
    fn linux_open_new_tab(&mut self, cx: &mut Context<Self>) {
        let profile = self.native_browser.active.profile;
        self.preview_busy = true;
        self.preview_notice = None;
        let epoch = self.native_browser.epoch;
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let page =
                        orchestrator_runtime::linux_headless_browser::open_linux_embedded_tab(
                            profile, DEFAULT_HOME_URL,
                        )?;
                    let pages =
                        orchestrator_runtime::linux_headless_browser::list_linux_embedded_pages(profile)
                            .unwrap_or_else(|_| vec![page.clone()]);
                    Ok::<(CdpPageInfo, Vec<CdpPageInfo>), String>((page, pages))
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if !this.browser_scope_is_current(epoch) {
                    return;
                }
                this.preview_busy = false;
                match res {
                    Ok((page, pages)) => {
                        this.cdp_pages = pages;
                        this.connect_cdp_page(page, cx);
                    }
                    Err(e) => {
                        this.preview_notice = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    #[cfg(target_os = "linux")]
    fn linux_close_tab(&mut self, page_id: String, cx: &mut Context<Self>) {
        let profile = self.native_browser.active.profile;
        self.preview_busy = true;
        self.preview_notice = None;
        let epoch = self.native_browser.epoch;
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    orchestrator_runtime::linux_headless_browser::close_linux_embedded_tab(profile, &page_id)?;
                    let pages =
                        orchestrator_runtime::linux_headless_browser::list_linux_embedded_pages(profile)
                            .unwrap_or_default();
                    Ok::<(String, Vec<CdpPageInfo>), String>((page_id, pages))
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if !this.browser_scope_is_current(epoch) {
                    return;
                }
                this.preview_busy = false;
                match res {
                    Ok((closed_id, pages)) => {
                        let was_active = this
                            .cdp_session
                            .as_ref()
                            .is_some_and(|s| s.page().id == closed_id);
                        this.cdp_pages = pages;
                        if was_active {
                            if let Some(next_page) = this.cdp_pages.first().cloned() {
                                this.connect_cdp_page(next_page, cx);
                            } else {
                                this.stop_cdp_session();
                            }
                        }
                    }
                    Err(e) => {
                        this.preview_notice = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn connect_cdp_page(&mut self, page: CdpPageInfo, cx: &mut Context<Self>) {
        if !self.browser_scope_is_current(self.native_browser.epoch)
            || !self.cdp_pages.iter().any(|p| p.ws_url == page.ws_url)
        {
            return;
        }
        self.stop_cdp_session();
        #[cfg(target_os = "linux")]
        {
            self.native_browser.active.active_page = Some(page.id.clone());
            self.native_browser.active.current_url.clear();
        }
        match CdpScreencastSession::connect(page) {
            Ok(session) => {
                self.cdp_session = Some(Arc::new(session));
                self.preview_notice = None;
                self.start_cdp_poll(cx);
            }
            Err(e) => {
                self.preview_notice = Some(e);
            }
        }
        cx.notify();
    }

    fn start_cdp_poll(&mut self, cx: &mut Context<Self>) {
        if self.cdp_poll_task.is_some() {
            return;
        }
        let Some(session) = &self.cdp_session else { return };
        let frames = session.frames();
        let source = Arc::downgrade(session);
        let epoch = self.native_browser.epoch;
        let task = cx.spawn(async move |weak, cx| {
            loop {
                let done = frames.recv_async().await.is_err();
                let Some(session) = source.upgrade() else { break };
                let snap = session.snapshot();
                let image = if done || snap.jpeg_bytes.is_empty() {
                    None
                } else {
                    cx.background_spawn(async move {
                        crate::thumb_cache::decode_bytes_downscaled_bgra(&snap.jpeg_bytes, 1024)
                    }).await
                };
                let keep = weak.update(cx, |this, cx| {
                    if !this.cdp_session.as_ref().is_some_and(|s| Arc::ptr_eq(s, &session)) {
                        return false;
                    }
                    if !this.browser_scope_is_current(epoch) || this.preview_tab != PreviewTab::ChromeCdp
                    {
                        this.stop_cdp_session();
                        return false;
                    }
                    if let Some(decoded) = image {
                        if let Some(prev) = this.cdp_frame_image.replace(decoded) {
                            // This async entity update holds no Window. Release the old
                            // frame now, even if a minimized panel never repaints.
                            cx.drop_image(prev, None);
                        }
                        this.cdp_last_seq = snap.frame_seq;
                    }
                    if let Some(err) = snap.error {
                        this.preview_notice = Some(err);
                    }
                    if done {
                        this.cdp_poll_task = None;
                    }
                    cx.notify();
                    !done
                }).unwrap_or(false);
                if !keep { break; }
            }
        });
        self.cdp_poll_task = Some(task);
    }

    pub(in crate::app) fn cdp_navigate_from_input(&mut self, cx: &mut Context<Self>) {
        let raw = self.browser_url_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        if let Some(ref sess) = self.cdp_session {
            sess.send(CdpCommand::Navigate(raw));
        } else {
            self.preview_notice = Some(
                crate::i18n::t(
                    "Connect or open Work Chrome first.",
                    "Conecta o abre Chrome Trabajo primero.",
                )
                .into(),
            );
            cx.notify();
        }
    }

    pub(in crate::app) fn cdp_type_from_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.browser_type_input.read(cx).value().to_string();
        if let Some(ref sess) = self.cdp_session {
            if !text.is_empty() {
                sess.send(CdpCommand::InsertText(text));
            }
            sess.send(CdpCommand::KeyEnter);
            self.browser_type_input.update(cx, |input, cx| {
                input.set_value("", window, cx);
            });
        }
    }

    fn cdp_dispatch_key_down(&self, ev: &gpui::KeyDownEvent, cx: &mut Context<Self>) {
        let Some(ref sess) = self.cdp_session else {
            return;
        };
        let mods = ev.keystroke.modifiers;
        let key = ev.keystroke.key.as_str();
        let is_paste = (cfg!(target_os = "macos") && mods.platform && key.eq_ignore_ascii_case("v"))
            || (!cfg!(target_os = "macos") && mods.control && key.eq_ignore_ascii_case("v"));
        if is_paste {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text())
                && !text.is_empty()
            {
                sess.send(CdpCommand::InsertText(text));
            }
            return;
        }
        if mods.control || mods.platform || mods.alt {
            return;
        }
        match key {
            "enter" => sess.send(CdpCommand::KeyEnter),
            "backspace" => sess.send(CdpCommand::KeyBackspace),
            _ => {
                if let Some(ref ch) = ev.keystroke.key_char
                    && !ch.is_empty()
                    && ch.chars().all(|c| !c.is_control())
                {
                    sess.send(CdpCommand::InsertText(ch.clone()));
                }
            }
        }
    }

    fn cdp_dispatch_click(&self, ev: &gpui::MouseDownEvent, button: &'static str) {
        let Some(ref sess) = self.cdp_session else {
            return;
        };
        let Ok(guard) = self.cdp_canvas_bounds.lock() else {
            return;
        };
        let Some((ox, oy, bw, bh)) = *guard else {
            return;
        };
        if bw <= 1.0 || bh <= 1.0 {
            return;
        }
        let nx = f64::from((f32::from(ev.position.x) - ox) / bw);
        let ny = f64::from((f32::from(ev.position.y) - oy) / bh);
        let snap = sess.metadata();
        let (x, y) = map_canvas_to_viewport(nx, ny, snap.device_width, snap.device_height);
        sess.send(CdpCommand::MouseClick { x, y, button });
    }

    fn cdp_dispatch_scroll(&self, ev: &gpui::ScrollWheelEvent) {
        let Some(ref sess) = self.cdp_session else {
            return;
        };
        let Ok(guard) = self.cdp_canvas_bounds.lock() else {
            return;
        };
        let Some((ox, oy, bw, bh)) = *guard else {
            return;
        };
        if bw <= 1.0 || bh <= 1.0 {
            return;
        }
        let nx = f64::from((f32::from(ev.position.x) - ox) / bw);
        let ny = f64::from((f32::from(ev.position.y) - oy) / bh);
        let snap = sess.metadata();
        let (x, y) = map_canvas_to_viewport(nx, ny, snap.device_width, snap.device_height);
        let delta = ev.delta.pixel_delta(px(24.));
        let dx = f64::from(-f32::from(delta.x)) * 2.5;
        let dy = f64::from(-f32::from(delta.y)) * 2.5;
        sess.send(CdpCommand::Scroll {
            x,
            y,
            delta_x: dx,
            delta_y: dy,
        });
    }

    fn attach_current_cdp_frame_to_chat(&mut self, cx: &mut Context<Self>) {
        let Some(ref sess) = self.cdp_session else {
            return;
        };
        let snap = sess.snapshot();
        if snap.jpeg_bytes.is_empty() {
            self.preview_notice = Some(
                crate::i18n::t(
                    "No browser frame captured yet.",
                    "Aún no hay frame capturado del navegador.",
                )
                .into(),
            );
            cx.notify();
            return;
        }
        let dir = orchestrator_runtime::skills::app_data_dir().join("preview_snaps");
        let _ = std::fs::create_dir_all(&dir);
        let out = dir.join(format!("cdp_frame_{}.jpg", chrono::Utc::now().timestamp_millis()));
        match std::fs::write(&out, &snap.jpeg_bytes) {
            Ok(()) => {
                self.stage_attachments(vec![AttachmentSource::Path(out)], cx);
            }
            Err(e) => {
                self.preview_notice = Some(format!(
                    "{}: {e}",
                    crate::i18n::t("Could not attach frame", "No se pudo adjuntar frame")
                ));
                cx.notify();
            }
        }
    }

    pub(in crate::app) fn refresh_preview_targets(&mut self, cx: &mut Context<Self>) {
        let root = self
            .active_thread_ref()
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.working_dir.clone());
        let term_urls = self
            .embedded_terminal
            .as_ref()
            .map(|t| t.snapshot(10).detected_urls)
            .unwrap_or_default();
        self.preview_busy = true;
        let epoch = self.native_browser.epoch;
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let targets = cx
                .background_executor()
                .spawn(async move {
                    orchestrator_runtime::live_preview::scan_local_preview_targets(&root, &term_urls)
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if !this.browser_scope_is_current(epoch) {
                    return;
                }
                this.preview_busy = false;
                this.preview_targets = targets;
                cx.notify();
            });
        })
        .detach();
    }

    fn capture_preview_for_window(&mut self, title: String, cx: &mut Context<Self>) {
        self.preview_busy = true;
        self.preview_selected_label = Some(title.clone());
        self.preview_notice = None;
        let epoch = self.native_browser.epoch;
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { orchestrator_runtime::live_preview::capture_window_preview(&title) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if !this.browser_scope_is_current(epoch) {
                    return;
                }
                this.preview_busy = false;
                match res {
                    Ok(path) => {
                        this.preview_snapshot_path = Some(path);
                        this.preview_notice = None;
                    }
                    Err(e) => {
                        this.preview_notice = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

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

    fn render_native_browser_body(
        &self,
        border: gpui::Rgba,
        hairline: gpui::Rgba,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let tabs = self.native_browser.active.host.tab_summaries();
        let can_close_tab = tabs.len() > 1;
        let bounds_ref = Arc::clone(&self.native_browser_bounds);
        let weak_view = cx.entity().downgrade();
        let is_visible_now = self.native_browser_should_be_visible();
        let active_url = self
            .native_browser.active.host
            .active_url()
            .unwrap_or_else(|| self.native_browser.active.initial_url.clone());

        let pal = crate::theme::current_palette();
        let tab_pills: Vec<gpui::AnyElement> = tabs
            .into_iter()
            .enumerate()
            .map(|(ix, t)| {
                let short: String = t.title.chars().take(18).collect();
                let is_active = t.active;
                let hover_bg = pal.row_hover;
                h_flex()
                    .flex_shrink_0()
                    .max_w(ui_px(148.))
                    .h(ui_px(24.))
                    .items_center()
                    .gap_1()
                    .px_2p5()
                    .rounded_full()
                    .bg(if is_active {
                        pal.pill_active_bg
                    } else {
                        rgba(0x00000000)
                    })
                    .when(!is_active, |d| d.hover(move |s| s.bg(hover_bg)))
                    .child(
                        div()
                            .id(("nb-tab-pick", t.id as usize))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .cursor_pointer()
                            .text_size(ui_px(11.))
                            .font_weight(if is_active {
                                gpui::FontWeight::MEDIUM
                            } else {
                                gpui::FontWeight::NORMAL
                            })
                            .text_color(if is_active { fg } else { muted })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let b = this.native_browser_bounds.lock().ok().and_then(|g| *g);
                                let vis = this.native_browser_should_be_visible();
                                this.native_browser.active.host.select_tab(ix, b, vis);
                                if let Some(u) = this.native_browser.active.host.active_url() {
                                    this.browser_url_input.update(cx, |input, cx| {
                                        input.set_value(u, window, cx);
                                    });
                                }
                                cx.notify();
                            }))
                            .child(short),
                    )
                    .when(can_close_tab, |row| {
                        row.child(
                            div()
                                .id(("nb-tab-close", t.id as usize))
                                .flex_shrink_0()
                                .cursor_pointer()
                                .text_size(ui_px(10.5))
                                .text_color(muted)
                                .hover(|s| s.text_color(fg))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let b = this.native_browser_bounds.lock().ok().and_then(|g| *g);
                                    let vis = this.native_browser_should_be_visible();
                                    this.native_browser.active.host.close_tab(ix, b, vis);
                                    if let Some(u) = this.native_browser.active.host.active_url() {
                                        this.browser_url_input.update(cx, |input, cx| {
                                            input.set_value(u, window, cx);
                                        });
                                    }
                                    cx.notify();
                                }))
                                .child("×"),
                        )
                    })
                    .into_any_element()
            })
            .collect();

        // Only surface detected localhost/static dev servers (zero static bookmark clutter).
        let local_chips: Vec<(String, String)> = self
            .preview_targets
            .iter()
            .filter(|t| matches!(t.kind, PreviewKind::LocalServer | PreviewKind::StaticHtml))
            .take(4)
            .map(|t| (t.label.clone(), t.url.clone()))
            .collect();

        let local_buttons: Vec<gpui::AnyElement> = local_chips
            .into_iter()
            .enumerate()
            .map(|(ix, (label, url))| {
                Button::new(("nb-quick-chip", ix))
                    .xsmall()
                    .ghost()
                    .label(label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_url_in_native_browser(url.clone(), window, cx);
                    }))
                    .into_any_element()
            })
            .collect();

        let canva = native_browser::canva_browser_target(&active_url);
        let auth_gate = orchestrator_runtime::browser_snapshot::detect_auth_or_payment_url(&active_url);
        let win_ctrl_pad = self.right_panel_win_ctrl_pad();
        let close_btn = || {
            Button::new("preview-close-btn")
                .xsmall()
                .ghost()
                .icon(LucideIconName::Close)
                .tooltip(crate::i18n::t(
                    "Back to panels menu",
                    "Volver a paneles y herramientas",
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.back_from_preview_panel(cx);
                }))
        };

        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .px_2p5()
            .pt_1p5()
            .pb_2p5()
            .gap_1p5()
            // Single-row minimalist tab strip + panels switcher + close button.
            .child(
                h_flex()
                    .w_full()
                    .h(ui_px(28.))
                    .when(win_ctrl_pad > 0.0, |row| row.pr(ui_px(win_ctrl_pad)))
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_1()
                            .id("native-browser-tabs")
                            .overflow_x_scroll()
                            .children(tab_pills)
                            .child(
                                Button::new("nb-new-tab-btn")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Plus)
                                    .tooltip(crate::i18n::t("New tab", "Nueva pestaña"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.native_browser.active.host
                                            .queue_new_tab(DEFAULT_HOME_URL.to_owned());
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_0p5()
                            .child(self.right_panel_menu_button("preview-panel-menu", cx))
                            .child(close_btn()),
                    ),
            )
            .child(
                // Minimalist Cockpit omnibox bar (← → ↻ pill URL bar · DevTools · External)
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("nb-back-btn")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::ChevronLeft)
                            .tooltip(crate::i18n::t("Back", "Atrás"))
                            .on_click(cx.listener(|this, _, _, _| {
                                this.native_browser.active.host.go_back();
                            })),
                    )
                    .child(
                        Button::new("nb-fwd-btn")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::ChevronRight)
                            .tooltip(crate::i18n::t("Forward", "Adelante"))
                            .on_click(cx.listener(|this, _, _, _| {
                                this.native_browser.active.host.go_forward();
                            })),
                    )
                    .child(
                        Button::new("nb-reload-btn")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::RefreshCw)
                            .tooltip(crate::i18n::t("Reload page", "Recargar página"))
                            .on_click(cx.listener(|this, _, _, _| {
                                this.native_browser.active.host.reload();
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .rounded_full()
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(hairline)
                            .px_1()
                            .child(Input::new(&self.browser_url_input).xsmall().appearance(false)),
                    )
                    .child(
                        Button::new("nb-devtools-btn")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::Wrench)
                            .tooltip(crate::i18n::t("Inspect (DevTools)", "Inspeccionar (DevTools)"))
                            .on_click(cx.listener(|this, _, _, _| {
                                this.native_browser.active.host.toggle_devtools();
                            })),
                    )
                    .when(canva.is_none(), |row| {
                        row.child(
                            Button::new("nb-open-external-btn")
                                .xsmall()
                                .ghost()
                                .icon(LucideIconName::ExternalLink)
                                .tooltip(crate::i18n::t(
                                    "Open in external browser",
                                    "Abrir en navegador externo",
                                ))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_browser_destination(&active_url, cx);
                                })),
                        )
                    }),
            )
            .child(self.browser_profile_bar(cx))
            .when_some(auth_gate, |col, gate| col.child(self.auth_handoff_bar(gate, cx)))
            .when_some(canva, |col, target| col.child(self.canva_browser_action(target, cx)))
            .when(self.native_browser.show_sign_in_hint, |col| {
                col.child(
                    div()
                        .px_1()
                        .text_size(ui_px(11.))
                        .text_color(muted)
                        .child(crate::i18n::t(
                            "Sign in once in this new Cockpit profile. Your previous WebKit data is untouched.",
                            "Inicia sesión una vez en este nuevo perfil de Cockpit. Tus datos anteriores de WebKit se conservan.",
                        )),
                )
            })
            .when(!local_buttons.is_empty(), |col| {
                col.child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .gap_1()
                        .overflow_hidden()
                        .children(local_buttons),
                )
            })
            .child({
                // Contenedor nativo del WebView embebido (WebView2 en Windows / WKWebView en macOS).
                // Cuando el WebView ya está creado y visible, el viewport debe ser 100% transparente
                // y sin overlay de carga para que DirectComposition (Windows) no lo tape ni oscurezca.
                let browser_ready = is_visible_now && self.native_browser.active.host.has_tabs();
                div()
                    .id("native-browser-viewport")
                    .relative()
                    .flex_1()
                    .min_h(ui_px(240.))
                    .w_full()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |vp| vp.rounded_smoothing_ios())
                    .overflow_hidden()
                    .border_1()
                    .border_color(border)
                    .bg(if browser_ready {
                        gpui::transparent_black()
                    } else {
                        cx.theme().background
                    })
                    .when(!browser_ready, |vp| {
                        vp.child(
                            v_flex()
                                .size_full()
                                .items_center()
                                .justify_center()
                                .p_4()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .child(if is_visible_now {
                                            crate::i18n::t("Loading built-in browser…", "Cargando navegador interno…")
                                        } else {
                                            crate::i18n::t("Built-in browser paused", "Navegador interno en pausa")
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(ui_px(10.5))
                                        .text_color(muted)
                                        .child(if is_visible_now {
                                            crate::i18n::t(
                                                "Native WebView with persistent profile inside Cockpit.",
                                                "WebView nativo con perfil persistente dentro de Cockpit.",
                                            )
                                        } else {
                                            crate::i18n::t(
                                                "Shown again when you close the menu or modal.",
                                                "Se muestra de nuevo al cerrar el menú o modal.",
                                            )
                                        }),
                                ),
                        )
                    })
                    .child(
                        gpui::canvas(
                            move |bounds, window, _cx| {
                                let next = (
                                    f32::from(bounds.origin.x) + 1.0,
                                    f32::from(bounds.origin.y) + 1.0,
                                    (f32::from(bounds.size.width) - 2.0).max(1.0),
                                    (f32::from(bounds.size.height) - 2.0).max(1.0),
                                );
                                let changed = if let Ok(mut g) = bounds_ref.lock() {
                                    let diff = g.is_none_or(|p| {
                                        (p.0 - next.0).abs() > 0.5
                                            || (p.1 - next.1).abs() > 0.5
                                            || (p.2 - next.2).abs() > 0.5
                                            || (p.3 - next.3).abs() > 0.5
                                    });
                                    if diff {
                                        *g = Some(next);
                                    }
                                    diff
                                } else {
                                    false
                                };
                                if changed {
                                    let weak = weak_view.clone();
                                    window.on_next_frame(move |_, cx| {
                                        let _ = weak.update(cx, |_, cx| cx.notify());
                                    });
                                }
                            },
                            |_, _, _, _| (),
                        )
                        .absolute()
                        .inset_0(),
                    )
            })
    }

    fn render_cdp_browser_body(
        &self,
        border: gpui::Rgba,
        hairline: gpui::Rgba,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let snap = self.cdp_session.as_ref().map(|s| s.metadata());
        let active_id = self.cdp_session.as_ref().map(|s| s.page().id.clone());
        let status_label = snap.as_ref().map(|s| s.status.clone()).unwrap_or_else(|| {
            if cfg!(target_os = "linux") {
                crate::i18n::t(
                    "Built-in browser (Chromium)",
                    "Navegador interno (Chromium)",
                )
                .into()
            } else {
                crate::i18n::t(
                    "Work Chrome (:9223) · 0 airspace · real auth",
                    "Chrome Trabajo (:9223) · 0 airspace · auth real",
                )
                .into()
            }
        });
        let current_url = snap
            .as_ref()
            .map(|s| s.current_url.clone())
            .unwrap_or_default();
        #[cfg(target_os = "linux")]
        let detach_url_linux = if current_url.is_empty() {
            self.native_browser.active.initial_url.clone()
        } else {
            current_url.clone()
        };
        let canva = native_browser::canva_browser_target(&current_url);
        let bounds_ref = Arc::clone(&self.cdp_canvas_bounds);
        #[cfg(target_os = "linux")]
        let can_close_linux_tab = self.cdp_pages.len() > 1;

        let page_pills: Vec<gpui::AnyElement> = self
            .cdp_pages
            .iter()
            .take(6)
            .enumerate()
            .map(|(ix, page)| {
                let is_cur = active_id.as_deref() == Some(page.id.as_str());
                let page_cl = page.clone();
                let title: String = page.title.chars().take(22).collect();
                #[cfg(target_os = "linux")]
                {
                    let close_id = page.id.clone();
                    h_flex()
                        .items_center()
                        .gap_0p5()
                        .child(
                            Button::new(("cdp-tab-btn", ix))
                                .xsmall()
                                .map(|b| if is_cur { b.primary() } else { b.outline() })
                                .label(title)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.connect_cdp_page(page_cl.clone(), cx);
                                })),
                        )
                        .when(can_close_linux_tab, |row| {
                            row.child(
                                Button::new(("cdp-tab-close", ix))
                                    .xsmall()
                                    .ghost()
                                    .label("×")
                                    .tooltip(crate::i18n::t("Close tab", "Cerrar pestaña"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.linux_close_tab(close_id.clone(), cx);
                                    })),
                            )
                        })
                        .into_any_element()
                }
                #[cfg(not(target_os = "linux"))]
                {
                    Button::new(("cdp-tab-btn", ix))
                        .xsmall()
                        .map(|b| if is_cur { b.primary() } else { b.outline() })
                        .label(title)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.connect_cdp_page(page_cl.clone(), cx);
                        }))
                        .into_any_element()
                }
            })
            .collect();

        let panel_close = || {
            Button::new("cdp-close-preview-btn")
                .xsmall()
                .ghost()
                .icon(LucideIconName::Close)
                .tooltip(crate::i18n::t(
                    "Back to panels menu",
                    "Volver a paneles y herramientas",
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.back_from_preview_panel(cx);
                }))
        };
        let pal = crate::theme::current_palette();
        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .px_2p5()
            .pt_1p5()
            .pb_2p5()
            .gap_1p5()
            .child(
                // Minimalist Cockpit omnibox bar for Chromium CDP / Linux headless browser
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("cdp-back-btn")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::ChevronLeft)
                            .tooltip(crate::i18n::t("Back", "Atrás"))
                            .on_click(cx.listener(|this, _, _, _| {
                                if let Some(ref s) = this.cdp_session {
                                    s.send(CdpCommand::Back);
                                }
                            })),
                    )
                    .child(
                        Button::new("cdp-fwd-btn")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::ChevronRight)
                            .tooltip(crate::i18n::t("Forward", "Adelante"))
                            .on_click(cx.listener(|this, _, _, _| {
                                if let Some(ref s) = this.cdp_session {
                                    s.send(CdpCommand::Forward);
                                }
                            })),
                    )
                    .child(
                        Button::new("cdp-reload-btn")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::RefreshCw)
                            .tooltip(crate::i18n::t("Reload page", "Recargar página"))
                            .on_click(cx.listener(|this, _, _, _| {
                                if let Some(ref s) = this.cdp_session {
                                    s.send(CdpCommand::Reload);
                                }
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .rounded_full()
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(hairline)
                            .px_1()
                            .child(Input::new(&self.browser_url_input).xsmall().appearance(false)),
                    ),
            )
            .child(self.browser_profile_bar(cx))
            .when_some(
                orchestrator_runtime::browser_snapshot::detect_auth_or_payment_url(&current_url),
                |col, gate| col.child(self.auth_handoff_bar(gate, cx)),
            )
            .when_some(canva.clone(), |col, target| col.child(self.canva_browser_action(target, cx)))
            .child(
                // Fila de estado + acciones rápidas (Abrir Chrome, Al chat, Desacoplar)
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(ui_px(10.5))
                            .text_color(muted)
                            .child(if current_url.is_empty() {
                                status_label
                            } else {
                                format!("{status_label} · {current_url}")
                            }),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .gap_1()
                            .child(
                                Button::new("cdp-launch-chrome")
                                    .xsmall()
                                    .primary()
                                    .label(if self.cdp_session.is_some() {
                                        crate::i18n::t("Reconnect", "Reconectar")
                                    } else if cfg!(target_os = "linux") {
                                        crate::i18n::t("Start browser", "Iniciar navegador")
                                    } else {
                                        crate::i18n::t("Open Chrome", "Abrir Chrome")
                                    })
                                    .tooltip(if cfg!(target_os = "linux") {
                                        crate::i18n::t(
                                            "Starts Chromium in the background (--headless=new) inside this panel without opening an external window",
                                            "Inicia Chromium en segundo plano (--headless=new) dentro de este panel sin abrir ventana externa",
                                        )
                                    } else {
                                        crate::i18n::t(
                                            "Opens or connects Work Chrome (:9223) with your real Google/Canva/GitHub sessions",
                                            "Abre o conecta Chrome Trabajo (:9223) con tus sesiones reales Google/Canva/GitHub",
                                        )
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_cdp_pages(true, cx);
                                    })),
                            )
                            .when(self.cdp_frame_image.is_some(), |r| {
                                r.child(
                                    Button::new("cdp-attach-chat")
                                        .xsmall()
                                        .outline()
                                        .label(crate::i18n::t("To chat", "Al chat"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.attach_current_cdp_frame_to_chat(cx);
                                        })),
                                )
                            })
                            .when(!cfg!(target_os = "linux") || canva.is_none(), |row| row.child(
                                Button::new("cdp-detach")
                                    .xsmall()
                                    .ghost()
                                    .label(if cfg!(target_os = "linux") {
                                        crate::i18n::t("External", "Externo")
                                    } else {
                                        crate::i18n::t("Detach", "Desacoplar")
                                    })
                                    .tooltip(if cfg!(target_os = "linux") {
                                        crate::i18n::t(
                                            "Open this URL in your system browser",
                                            "Abrir esta URL fuera en tu navegador del sistema",
                                        )
                                    } else {
                                        crate::i18n::t(
                                            "Focus real Chrome window and close screencast",
                                            "Enfocar ventana Chrome real y cerrar screencast",
                                        )
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        #[cfg(target_os = "linux")]
                                        {
                                            this.open_browser_destination(&detach_url_linux, cx);
                                            if this.preview_notice.is_none() {
                                                this.close_preview_panel(cx);
                                            }
                                        }
                                        #[cfg(not(target_os = "linux"))]
                                        {
                                            let _ = orchestrator_runtime::live_preview::focus_desktop_window("Chrome");
                                            this.close_preview_panel(cx);
                                        }
                                    })),
                            ))
                            .child(self.right_panel_menu_button("cdp-panel-menu", cx))
                            .child(panel_close()),
                    ),
            )
            .when(!page_pills.is_empty() || cfg!(target_os = "linux"), |col| {
                let row = h_flex()
                    .w_full()
                    .items_center()
                    .flex_wrap()
                    .gap_1()
                    .children(page_pills);
                #[cfg(target_os = "linux")]
                let row = row.child(
                    Button::new("cdp-linux-new-tab")
                        .xsmall()
                        .ghost()
                        .icon(LucideIconName::Plus)
                        .tooltip(crate::i18n::t("New tab (headless)", "Nueva pestaña (headless)"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.linux_open_new_tab(cx);
                        })),
                );
                col.child(row)
            })
            .child(
                // Viewport interactivo CDP (0 airspace: pintado como textura GPUI + reenvío click/scroll/teclado/pegar)
                div()
                    .id("cdp-browser-viewport")
                    .track_focus(&self.cdp_viewport_focus)
                    .relative()
                    .flex_1()
                    .min_h(ui_px(260.))
                    .w_full()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |vp| vp.rounded_smoothing_ios())
                    .overflow_hidden()
                    .border_1()
                    .border_color(border)
                    .bg(cx.theme().background)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &gpui::MouseDownEvent, window, cx| {
                            window.focus(&this.cdp_viewport_focus, cx);
                            this.cdp_dispatch_click(ev, "left");
                        }),
                    )
                    .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, _, cx| {
                        this.cdp_dispatch_key_down(ev, cx);
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, ev: &gpui::MouseDownEvent, _, _| {
                            this.cdp_dispatch_click(ev, "right");
                        }),
                    )
                    .on_scroll_wheel(cx.listener(|this, ev: &gpui::ScrollWheelEvent, _, _| {
                        this.cdp_dispatch_scroll(ev);
                    }))
                    .child(if let Some(ref img) = self.cdp_frame_image {
                        gpui::img(Arc::clone(img))
                            .size_full()
                            .object_fit(gpui::ObjectFit::Fill)
                            .into_any_element()
                    } else {
                        v_flex()
                            .size_full()
                            .items_center()
                            .justify_center()
                            .p_4()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(if cfg!(target_os = "linux") {
                                        crate::i18n::t(
                                            "Cockpit Built-in Browser (Linux)",
                                            "Navegador interno de Cockpit (Linux)",
                                        )
                                    } else {
                                        crate::i18n::t(
                                            "Embedded CDP Browser (Work Chrome)",
                                            "Navegador Embebido CDP (Chrome Trabajo)",
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(ui_px(11.))
                                    .text_color(muted)
                                    .child(if cfg!(target_os = "linux") {
                                        crate::i18n::t(
                                            "Runs Chromium in the background (--headless=new) inside this panel with a persistent profile and no external window. Click \"Start browser\" if it hasn't connected yet.",
                                            "Ejecuta Chromium en segundo plano (--headless=new) dentro de este panel con perfil persistente y sin abrir ventana externa. Pulsa «Iniciar navegador» si aún no conectó.",
                                        )
                                    } else {
                                        crate::i18n::t(
                                            "Click \"Open Chrome\" to view and control your Work Chrome (:9223) right here with real Google, Canva, and GitHub sessions, zero airspace, and Playwright/DevTools MCP support.",
                                            "Pulsa «Abrir Chrome» para ver y controlar tu Chrome Trabajo (:9223) aquí dentro con sesiones reales de Google, Canva y GitHub, sin airspace y compatible con Playwright/DevTools MCP.",
                                        )
                                    }),
                            )
                            .into_any_element()
                    })
                    .child(
                        gpui::canvas(
                            move |bounds, _, _| {
                                if let Ok(mut g) = bounds_ref.lock() {
                                    *g = Some((
                                        f32::from(bounds.origin.x),
                                        f32::from(bounds.origin.y),
                                        f32::from(bounds.size.width),
                                        f32::from(bounds.size.height),
                                    ));
                                }
                            },
                            |_, _, _, _| (),
                        )
                        .absolute()
                        .inset_0(),
                    ),
            )
            .child(
                // Barra rápida de escritura en el elemento enfocado de Chrome
                h_flex()
                    .w_full()
                    .pt_1()
                    .border_t_1()
                    .border_color(hairline)
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.browser_type_input).xsmall()),
                    )
                    .child(
                        Button::new("cdp-send-text")
                            .xsmall()
                            .outline()
                            .label(crate::i18n::t("Send", "Enviar"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.cdp_type_from_input(window, cx);
                            })),
                    )
                    .child(
                        Button::new("cdp-bksp-btn")
                            .xsmall()
                            .ghost()
                            .label("⌫")
                            .tooltip(crate::i18n::t("Send Backspace", "Enviar Backspace"))
                            .on_click(cx.listener(|this, _, _, _| {
                                if let Some(ref s) = this.cdp_session {
                                    s.send(CdpCommand::KeyBackspace);
                                }
                            })),
                    ),
            )
    }

    fn render_local_preview_body(
        &self,
        border: gpui::Rgba,
        hairline: gpui::Rgba,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let target_rows: Vec<gpui::AnyElement> = self
            .preview_targets
            .iter()
            .enumerate()
            .map(|(ix, target)| {
                self.render_preview_target_row(ix, target, border, fg, muted, cx)
                    .into_any_element()
            })
            .collect();

        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .px_2p5()
            .pt_1p5()
            .pb_2p5()
            .gap_1p5()
            .child(self.browser_profile_bar(cx))
            .child(
                div()
                    .id("preview-panel-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_1()
                    .child(
                        v_flex()
                            .w_full()
                            .gap_3()
                    .when_some(self.preview_snapshot_path.clone(), |col, snap_path| {
                        let attach_path = snap_path.clone();
                        let win_label = self
                            .preview_selected_label
                            .clone()
                            .unwrap_or_else(|| crate::i18n::t("Window", "Ventana").into());
                        let focus_label = win_label.clone();
                        col.child(
                            v_flex()
                                .w_full()
                                .gap_2()
                                .p_2()
                                .rounded(crate::theme::radius::control())
                                .border_1()
                                .border_color(border)
                                .bg(cx.theme().background)
                                .child(
                                    h_flex()
                                        .justify_between()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(fg)
                                                .child(win_label),
                                        )
                                        .child(
                                            h_flex()
                                                .gap_1()
                                                .child(
                                                    Button::new("preview-attach-shot")
                                                        .xsmall()
                                                        .outline()
                                                        .label(crate::i18n::t("To chat", "Al chat"))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.stage_attachments(
                                                                vec![AttachmentSource::Path(
                                                                    attach_path.clone(),
                                                                )],
                                                                cx,
                                                            );
                                                        })),
                                                )
                                                .child(
                                                    Button::new("preview-detach-win")
                                                        .xsmall()
                                                        .primary()
                                                        .label(crate::i18n::t("Detach", "Desacoplar"))
                                                        .tooltip(crate::i18n::t(
                                                            "Focus native window and close preview",
                                                            "Enfocar ventana propia y cerrar preview",
                                                        ))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            let _ = orchestrator_runtime::live_preview::focus_desktop_window(&focus_label);
                                                            this.close_preview_panel(cx);
                                                        })),
                                                ),
                                        ),
                                )
                                .child(
                                    crate::thumb_cache::thumbnail_img(snap_path, 360.0)
                                        .w_full()
                                        .max_h(ui_px(360.))
                                        .object_fit(gpui::ObjectFit::Contain)
                                        .rounded(crate::theme::radius::compact()),
                                ),
                        )
                    })
                    .child(
                        v_flex()
                            .w_full()
                            .gap_1p5()
                            .child(
                                div()
                                    .text_size(ui_px(10.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(muted)
                                    .child(crate::i18n::t(
                                        "WEB SERVERS, HTML & LOCAL WINDOWS",
                                        "SERVIDORES WEB, HTML Y VENTANAS LOCALES",
                                    )),
                            )
                            .when(self.preview_targets.is_empty() && !self.preview_busy, |list| {
                                list.child(
                                    div()
                                        .p_3()
                                        .rounded(crate::theme::radius::control())
                                        .border_1()
                                        .border_color(hairline)
                                        .text_xs()
                                        .text_color(muted)
                                        .child(crate::i18n::t(
                                            "No localhost servers or windows detected. Start your app/game in the Terminal and click Refresh.",
                                            "No hay servidores localhost ni ventanas detectadas. Inicia tu app/juego en la Terminal y pulsa Refrescar.",
                                        )),
                                )
                            })
                            .children(target_rows),
                    ),
                ),
            )
    }

    fn render_preview_target_row(
        &self,
        ix: usize,
        target: &PreviewTarget,
        border: gpui::Rgba,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let kind_tag = match target.kind {
            PreviewKind::LocalServer => "WEB",
            PreviewKind::StaticHtml => "HTML",
            PreviewKind::DesktopWindow => "APP",
        };
        let url_detach = target.url.clone();
        let url_capture = target.url.clone();
        let kind = target.kind;

        let inline_browser_ok = NativeBrowserHost::is_supported() || cfg!(target_os = "linux");

        h_flex()
            .w_full()
            .px_2p5()
            .py_2()
            .rounded(crate::theme::radius::control())
            .border_1()
            .border_color(border)
            .bg(cx.theme().secondary)
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .child(menu_pill_badge(
                        kind_tag,
                        kind == PreviewKind::LocalServer,
                        false,
                        cx.theme().is_dark(),
                        fg,
                        muted,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(fg)
                            .child(target.label.clone()),
                    ),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .gap_1()
                    .when(kind != PreviewKind::DesktopWindow && inline_browser_ok, |r| {
                        let open_url = url_capture.clone();
                        r.child(
                            Button::new(("prev-open-inside-btn", ix))
                                .xsmall()
                                .primary()
                                .label(crate::i18n::t("Open here", "Abrir aquí"))
                                .tooltip(crate::i18n::t(
                                    "Open inside Cockpit's built-in browser",
                                    "Abrir dentro del navegador interno de Cockpit",
                                ))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_url_in_native_browser(open_url.clone(), window, cx);
                                })),
                        )
                    })
                    .when(kind == PreviewKind::DesktopWindow, |r| {
                        r.child(
                            Button::new(("prev-cap-btn", ix))
                                .xsmall()
                                .outline()
                                .label(crate::i18n::t("View here", "Ver aquí"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.capture_preview_for_window(url_capture.clone(), cx);
                                })),
                        )
                    })
                    .child(
                        Button::new(("prev-detach-btn", ix))
                            .xsmall()
                            .map(|b| {
                                if kind != PreviewKind::DesktopWindow && inline_browser_ok {
                                    b.ghost()
                                } else {
                                    b.primary()
                                }
                            })
                            .label(if kind == PreviewKind::DesktopWindow {
                                crate::i18n::t("Focus", "Enfocar")
                            } else {
                                crate::i18n::t("External", "Externo")
                            })
                            .tooltip(crate::i18n::t(
                                "Open externally in its own window",
                                "Abrir fuera en su propia ventana",
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let res = if kind == PreviewKind::DesktopWindow {
                                    orchestrator_runtime::live_preview::focus_desktop_window(
                                        &url_detach,
                                    )
                                    .map(|_| ())
                                } else {
                                    orchestrator_runtime::live_preview::detach_preview_url(
                                        &url_detach,
                                    )
                                };
                                match res {
                                    Ok(()) => this.close_preview_panel(cx),
                                    Err(e) => {
                                        this.preview_notice = Some(e);
                                        cx.notify();
                                    }
                                }
                            })),
                    ),
            )
    }
}

fn append_rounded_rect_subpath(
    builder: &mut gpui::PathBuilder,
    rect: gpui::Bounds<gpui::Pixels>,
    radius: f32,
    clockwise: bool,
) {
    append_rounded_rect_subpath_corners(builder, rect, [radius; 4], clockwise);
}

/// Appends a rounded rectangle subpath with independent `[tl, tr, br, bl]` corner radii.
fn append_rounded_rect_subpath_corners(
    builder: &mut gpui::PathBuilder,
    rect: gpui::Bounds<gpui::Pixels>,
    radii: [f32; 4],
    clockwise: bool,
) {
    let x0 = f32::from(rect.origin.x);
    let y0 = f32::from(rect.origin.y);
    let w = f32::from(rect.size.width);
    let h = f32::from(rect.size.height);
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let x1 = x0 + w;
    let y1 = y0 + h;
    let max_r = (w * 0.5).min(h * 0.5);
    let r_tl = radii[0].max(0.0).min(max_r);
    let r_tr = radii[1].max(0.0).min(max_r);
    let r_br = radii[2].max(0.0).min(max_r);
    let r_bl = radii[3].max(0.0).min(max_r);
    let pt = |x: f32, y: f32| gpui::point(px(x), px(y));
    if r_tl <= 0.25 && r_tr <= 0.25 && r_br <= 0.25 && r_bl <= 0.25 {
        builder.move_to(pt(x0, y0));
        if clockwise {
            builder.line_to(pt(x1, y0));
            builder.line_to(pt(x1, y1));
            builder.line_to(pt(x0, y1));
        } else {
            builder.line_to(pt(x0, y1));
            builder.line_to(pt(x1, y1));
            builder.line_to(pt(x1, y0));
        }
        builder.close();
        return;
    }
    // Exact cubic Bézier quarter-circle constant: (4/3) * tan(pi/8).
    const K: f32 = 0.552_284_75_f32;
    if clockwise {
        builder.move_to(pt(x0 + r_tl, y0));
        builder.line_to(pt(x1 - r_tr, y0));
        if r_tr > 0.25 {
            let k = K * r_tr;
            builder.cubic_bezier_to(pt(x1, y0 + r_tr), pt(x1 - r_tr + k, y0), pt(x1, y0 + r_tr - k));
        }
        builder.line_to(pt(x1, y1 - r_br));
        if r_br > 0.25 {
            let k = K * r_br;
            builder.cubic_bezier_to(pt(x1 - r_br, y1), pt(x1, y1 - r_br + k), pt(x1 - r_br + k, y1));
        }
        builder.line_to(pt(x0 + r_bl, y1));
        if r_bl > 0.25 {
            let k = K * r_bl;
            builder.cubic_bezier_to(pt(x0, y1 - r_bl), pt(x0 + r_bl - k, y1), pt(x0, y1 - r_bl + k));
        }
        builder.line_to(pt(x0, y0 + r_tl));
        if r_tl > 0.25 {
            let k = K * r_tl;
            builder.cubic_bezier_to(pt(x0 + r_tl, y0), pt(x0, y0 + r_tl - k), pt(x0 + r_tl - k, y0));
        }
    } else {
        builder.move_to(pt(x0 + r_tl, y0));
        if r_tl > 0.25 {
            let k = K * r_tl;
            builder.cubic_bezier_to(pt(x0, y0 + r_tl), pt(x0 + r_tl - k, y0), pt(x0, y0 + r_tl - k));
        }
        builder.line_to(pt(x0, y1 - r_bl));
        if r_bl > 0.25 {
            let k = K * r_bl;
            builder.cubic_bezier_to(pt(x0 + r_bl, y1), pt(x0, y1 - r_bl + k), pt(x0 + r_bl - k, y1));
        }
        builder.line_to(pt(x1 - r_br, y1));
        if r_br > 0.25 {
            let k = K * r_br;
            builder.cubic_bezier_to(pt(x1, y1 - r_br), pt(x1 - r_br + k, y1), pt(x1, y1 - r_br + k));
        }
        builder.line_to(pt(x1, y0 + r_tr));
        if r_tr > 0.25 {
            let k = K * r_tr;
            builder.cubic_bezier_to(pt(x1 - r_tr, y0), pt(x1, y0 + r_tr - k), pt(x1 - r_tr + k, y0));
        }
        builder.line_to(pt(x0 + r_tl, y0));
    }
    builder.close();
}

fn bounds_contains(outer: gpui::Bounds<gpui::Pixels>, inner: gpui::Bounds<gpui::Pixels>) -> bool {
    let ox0 = f32::from(outer.origin.x);
    let oy0 = f32::from(outer.origin.y);
    let ox1 = ox0 + f32::from(outer.size.width);
    let oy1 = oy0 + f32::from(outer.size.height);
    let ix0 = f32::from(inner.origin.x);
    let iy0 = f32::from(inner.origin.y);
    let ix1 = ix0 + f32::from(inner.size.width);
    let iy1 = iy0 + f32::from(inner.size.height);
    ix0 >= ox0 - 1.0 && iy0 >= oy0 - 1.0 && ix1 <= ox1 + 1.0 && iy1 <= oy1 + 1.0
}

/// Builds a filled vector path covering `outer` (rounded by `outer_radius`) with smoothly
/// anti-aliased per-corner rounded cutouts at every non-empty `holes` entry via opposite winding.
fn build_multi_rounded_cutout_path_corners(
    outer: gpui::Bounds<gpui::Pixels>,
    outer_radius: f32,
    holes: &[(gpui::Bounds<gpui::Pixels>, [f32; 4])],
) -> Option<gpui::Path<gpui::Pixels>> {
    if outer.is_empty() || holes.iter().all(|(h, _)| h.is_empty()) {
        return None;
    }
    let mut builder = gpui::PathBuilder::fill();
    append_rounded_rect_subpath(&mut builder, outer, outer_radius, true);
    for &(hole, hole_radii) in holes {
        if !hole.is_empty() {
            append_rounded_rect_subpath_corners(&mut builder, hole, hole_radii, false);
        }
    }
    builder.build().ok()
}

/// Builds a filled vector path covering `outer` (rounded by `outer_radius`) with smoothly
/// anti-aliased rounded cutouts at every non-empty `holes` entry via opposite winding.
fn build_multi_rounded_cutout_path(
    outer: gpui::Bounds<gpui::Pixels>,
    outer_radius: f32,
    holes: &[(gpui::Bounds<gpui::Pixels>, f32)],
) -> Option<gpui::Path<gpui::Pixels>> {
    let converted: Vec<(gpui::Bounds<gpui::Pixels>, [f32; 4])> = holes
        .iter()
        .map(|&(h, r)| (h, [r; 4]))
        .collect();
    build_multi_rounded_cutout_path_corners(outer, outer_radius, &converted)
}

/// Builds a filled vector path covering `outer` (rounded by `outer_radius`) with a smoothly
/// anti-aliased rounded cutout at `hole` (rounded by `hole_radius`) via opposite winding.
#[cfg(test)]
fn build_rounded_cutout_path(
    outer: gpui::Bounds<gpui::Pixels>,
    outer_radius: f32,
    hole: gpui::Bounds<gpui::Pixels>,
    hole_radius: f32,
) -> Option<gpui::Path<gpui::Pixels>> {
    build_multi_rounded_cutout_path(outer, outer_radius, &[(hole, hole_radius)])
}

#[cfg(test)]
mod preview_backdrop_tests {
    use super::*;

    #[test]
    fn rounded_cutout_path_builds_for_window_and_panel_geometries() {
        let panel = gpui::Bounds::new(gpui::point(px(800.), px(8.)), gpui::size(px(460.), px(804.)));
        let hole = gpui::Bounds::new(gpui::point(px(811.), px(90.)), gpui::size(px(438.), px(710.)));
        let p = build_rounded_cutout_path(
            panel,
            crate::theme::radius::PANEL,
            hole,
            crate::theme::radius::SURFACE_INNER,
        );
        assert!(p.is_some(), "expected rounded cutout path for right panel");

        let full = gpui::Bounds::new(gpui::point(px(0.), px(0.)), gpui::size(px(1280.), px(820.)));
        let sidebar = gpui::Bounds::new(gpui::point(px(8.), px(8.)), gpui::size(px(268.), px(804.)));
        let p_multi = build_multi_rounded_cutout_path(
            full,
            8.0,
            &[(sidebar, 16.0), (panel, 16.0)],
        );
        assert!(p_multi.is_some(), "expected multi-hole cutout path for Frosted Glass sidebars");
        assert!(bounds_contains(panel, hole), "browser viewport should be contained inside right panel");
        assert!(!bounds_contains(sidebar, hole), "browser viewport must not be contained inside sidebar");

        let empty = gpui::Bounds::new(gpui::point(px(0.), px(0.)), gpui::size(px(0.), px(0.)));
        assert!(build_rounded_cutout_path(panel, 18.0, empty, 13.0).is_none());

        // Per-corner top scrim cutout: top corners rounded (18px), clipped bottom corners square (0px).
        let top_band = gpui::Bounds::new(gpui::point(px(0.), px(0.)), gpui::size(px(280.), px(36.)));
        let top_hole = gpui::Bounds::new(gpui::point(px(8.), px(8.)), gpui::size(px(268.), px(28.)));
        let p_scrim = build_multi_rounded_cutout_path_corners(
            top_band,
            0.0,
            &[(top_hole, [18.0, 18.0, 0.0, 0.0])],
        );
        assert!(p_scrim.is_some(), "expected per-corner cutout path for gutter top scrim");
    }
}
