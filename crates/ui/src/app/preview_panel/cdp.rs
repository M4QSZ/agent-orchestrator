use super::*;

impl AgentCockpitApp {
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
    pub(super) fn linux_open_new_tab(&mut self, cx: &mut Context<Self>) {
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
    pub(super) fn linux_close_tab(&mut self, page_id: String, cx: &mut Context<Self>) {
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
}
