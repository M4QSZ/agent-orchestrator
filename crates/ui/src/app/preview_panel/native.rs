use super::*;

impl AgentCockpitApp {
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
        if self.can_share_browser() {
            if !self.native_browser.manual_paused
                && self.native_browser.reader.as_deref().copied() != self.active_thread
            {
                self.native_browser.reader = self.active_thread.map(Arc::new);
            }
        } else {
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

    pub(super) fn auth_handoff_bar(&self, gate: &'static str, cx: &Context<Self>) -> impl IntoElement + use<> {
        let pal = crate::theme::current_palette();
        let active = self.browser_reader_thread().is_some();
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
                "Sign-in page — sign in manually here.",
                "Inicio de sesión — inicia sesión aquí manualmente.",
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
                    .when(active, |r| {
                        r.child(
                            Button::new("browser-auth-pause")
                                .xsmall()
                                .primary()
                                .rounded_full()
                                .label(crate::i18n::t("Take Over", "Tomar control"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.native_browser.manual_paused = true;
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
            let mut poll_ms = 160u64;
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(poll_ms))
                    .await;
                let grant = weak.read_with(cx, |this, _| {
                    this.native_browser.reader.as_ref().map(Arc::downgrade)
                }).ok().flatten();
                let request = if let Some(grant) = grant {
                    cx.background_spawn(async move {
                        orchestrator_runtime::browser_snapshot::Request::pending(grant)
                    }).await
                } else { None };
                let next_ms = weak
                    .update(cx, |this, cx| {
                        if !this.right_panel_open || !this.right_panel_preview_open {
                            this.native_browser_poll_task = None;
                            return None;
                        }
                        let active_reader = this.browser_reader_thread().is_some()
                            && this.active_modal.is_none()
                            && this.subagent_view.is_none()
                            && !this.right_panel_menu_open;
                        if active_reader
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
                        let has_updates = this.preview_tab == PreviewTab::NativeBrowser
                            && this.native_browser.active.host.has_pending_updates();
                        if has_updates {
                            cx.notify();
                        }
                        let next = if (!this.window_active && !active_reader)
                            || (!active_reader && !has_updates)
                        {
                            1000
                        } else {
                            160
                        };
                        Some(next)
                    })
                    .ok()
                    .flatten();
                let Some(next) = next_ms else {
                    break;
                };
                poll_ms = next;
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
}
