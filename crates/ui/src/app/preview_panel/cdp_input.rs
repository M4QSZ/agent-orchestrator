use super::*;

impl AgentCockpitApp {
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

    pub(super) fn cdp_dispatch_key_down(&self, ev: &gpui::KeyDownEvent, cx: &mut Context<Self>) {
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

    pub(super) fn cdp_dispatch_click(&self, ev: &gpui::MouseDownEvent, button: &'static str) {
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

    pub(super) fn cdp_dispatch_scroll(&self, ev: &gpui::ScrollWheelEvent) {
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

    pub(super) fn attach_current_cdp_frame_to_chat(&mut self, cx: &mut Context<Self>) {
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
}
