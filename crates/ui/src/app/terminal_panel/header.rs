use super::*;
use crate::i18n::t;

impl AgentCockpitApp {
    pub(super) fn terminal_header(
        &self,
        running: bool,
        dir: String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected = self.process_log.as_ref().map(|(key, _)| key.clone());
        let viewing = selected.is_some();
        let owner = self.active_thread.map(|id| id.to_string());
        let can_stop = match &selected {
            Some(key) => {
                owner.is_some()
                    && self
                        .active_processes
                        .iter()
                        .any(|p| &p.key == key && p.thread_id.as_deref() == owner.as_deref())
            }
            None => running,
        };
        let pad = self.right_panel_win_ctrl_pad();
        h_flex()
            .w_full()
            .h(ui_px(36.))
            .flex_shrink_0()
            .px_3()
            .when(pad > 0., |row| row.pr(ui_px(pad)))
            .items_center()
            .gap_1()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child("Terminal"),
            )
            .child(
                Button::new(if viewing {
                    "term-stop-active-proc"
                } else {
                    "term-ctrl-c"
                })
                .xsmall()
                .rounded_full()
                .ghost()
                .tab_stop(true)
                .label(t("Stop", "Detener"))
                .disabled(!can_stop)
                .tooltip(if viewing {
                    t("Stop selected process", "Detener proceso seleccionado")
                } else {
                    t("Send Ctrl+C to shell", "Enviar Ctrl+C a la shell")
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.process_log.as_ref().map(|(key, _)| key) == selected.as_ref() {
                        this.stop_terminal_selection(cx);
                    }
                })),
            )
            .child(self.terminal_menu(running, dir, cx))
            .child(
                Button::new("term-close")
                    .rounded_full()
                    .tab_stop(true)
                    .xsmall()
                    .ghost()
                    .icon(LucideIconName::Close)
                    .tooltip(crate::i18n::t(
                        "Release PTY and back to panels menu",
                        "Liberar PTY y volver a paneles y herramientas",
                    ))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.embedded_terminal = None;
                        this.cli_active = None;
                        this.terminal_poll_task = None;
                        this.process_log_task = None;
                        this.process_log = None;
                        this.right_panel_terminal_open = false;
                        this.right_panel_menu_open = true;
                        cx.notify();
                    })),
            )
    }

    fn stop_terminal_selection(&mut self, cx: &mut Context<Self>) {
        let Some((key, _)) = &self.process_log else {
            if let Some(term) = &self.embedded_terminal {
                self.terminal_notice = term.send_ctrl_c().err();
                cx.notify();
            }
            return;
        };
        let Some(owner) = self.active_thread.map(|id| id.to_string()) else {
            return;
        };
        let Some(process) = self
            .active_processes
            .iter()
            .find(|p| &p.key == key && p.thread_id.as_deref() == Some(owner.as_str()))
        else {
            return;
        };
        let source = process.source.clone();
        self.active_processes.retain(|p| &p.key != key);
        self.process_log = None;
        self.process_log_task = None;
        cx.background_executor()
            .spawn(async move {
                let _ = orchestrator_runtime::resource_guard::stop_terminal_process(
                    &source,
                    Some(owner.as_str()),
                );
            })
            .detach();
        cx.notify();
    }
}
