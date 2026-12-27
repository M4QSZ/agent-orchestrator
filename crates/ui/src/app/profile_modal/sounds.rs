use super::*;

impl AgentCockpitApp {
    pub(super) fn render_profile_sounds(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let english_now = matches!(self.ui_language, crate::i18n::UiLanguage::En);
        let sound_on = self.sound_enabled;
        let sound_pack_now = self.sound_pack;
        let sound_vol_now =
            orchestrator_runtime::ui_sounds::clamp_volume_pct(self.sound_volume_pct);
        let sound_micro_now = self.sound_micro_ui;
        let sound_unfocused_now = self.sound_only_unfocused;
        let sound_title = crate::i18n::t("Sounds", "Sonidos");
        v_flex().w_full().gap_3()
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(ui_px(148.))
                            .gap_0p5()
                            .child(
                                div()
                                    .text_size(ui_px(13.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(sound_title),
                            )
                            .child(
                                div()
                                    .text_size(ui_px(13.))
                                    .text_color(muted)
                                    .child(crate::i18n::t(
                                        "Subtle procedural cues for turn complete, approvals, errors, and micro-interactions. Auto-mutes during Live Voice.",
                                        "Señales procedurales sutiles al terminar turnos, pedir aprobación, errores y micro-interacciones. Se silencia en Voz en Vivo.",
                                    )),
                            ),
                    )
                    .child(
                        Button::new("sound-master-toggle")
                            .small()
                            .tab_stop(true)
                            .accessibility_label(sound_title)
                            .toggled(sound_on)
                            .label(if sound_on {
                                crate::i18n::t("On", "Activado")
                            } else {
                                crate::i18n::t("Off", "Desactivado")
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.sound_enabled = !this.sound_enabled;
                                this.sync_ui_sound_config();
                                if this.sound_enabled {
                                    orchestrator_runtime::ui_sounds::preview(
                                        this.sound_pack,
                                        orchestrator_runtime::ui_sounds::SoundCue::TurnComplete,
                                    )
                                }
                                this.save_workspace_snapshot();
                                cx.notify();
                            })),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .text_size(ui_px(13.))
                            .text_color(muted)
                            .mr_1()
                            .child(crate::i18n::t("Style", "Estilo")),
                    )
                    .children(orchestrator_runtime::ui_sounds::SoundPack::ALL.into_iter().map(|pack| {
                        let active = pack == sound_pack_now;
                        Button::new(("sound-pack", pack as usize))
                            .xsmall()
                            .toggled(active)
                            .label(pack.label(english_now))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.sound_pack = pack;
                                this.sync_ui_sound_config();
                                orchestrator_runtime::ui_sounds::preview(
                                    pack,
                                    orchestrator_runtime::ui_sounds::SoundCue::TurnComplete,
                                );
                                this.save_workspace_snapshot();
                                cx.notify();
                            }))
                    }))
                    .child(
                        Button::new("sound-test-btn")
                            .xsmall()
                            .ghost()
                            .label(crate::i18n::t("Test", "Probar"))
                            .on_click(cx.listener(|this, _, _, _| {
                                orchestrator_runtime::ui_sounds::preview(
                                    this.sound_pack,
                                    orchestrator_runtime::ui_sounds::SoundCue::TurnComplete,
                                );
                            })),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .text_size(ui_px(13.))
                            .text_color(muted)
                            .mr_1()
                            .child(crate::i18n::t("Volume", "Volumen")),
                    )
                    .children([25u8, 55, 80, 100].into_iter().map(|pct| {
                        let active = sound_vol_now.abs_diff(pct) <= 10;
                        Button::new(("sound-vol", pct as usize))
                            .xsmall()
                            .toggled(active)
                            .label(format!("{pct}%"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.sound_volume_pct = pct;
                                this.sync_ui_sound_config();
                                orchestrator_runtime::ui_sounds::preview(
                                    this.sound_pack,
                                    orchestrator_runtime::ui_sounds::SoundCue::MessageSent,
                                );
                                this.save_workspace_snapshot();
                                cx.notify();
                            }))
                    })),
            )
            .child(
                v_flex()
                    .w_full()
                    .gap_1()
                    .child(
                        gpui_kit::component::checkbox::Checkbox::new("sound-micro-ui")
                            .label(crate::i18n::t(
                                "Micro-interaction sounds (send, queue, voice)",
                                "Micro-interacciones (enviar, cola, voz)",
                            ))
                            .checked(sound_micro_now)
                            .on_change(cx.listener(|this, enabled: &bool, _, cx| {
                                this.sound_micro_ui = *enabled;
                                this.sync_ui_sound_config();
                                this.save_workspace_snapshot();
                                cx.notify();
                            })),
                    )
                    .child(
                        gpui_kit::component::checkbox::Checkbox::new("sound-only-unfocused")
                            .label(crate::i18n::t(
                                "Alert sounds only when window is unfocused",
                                "Alertas solo cuando la ventana está sin foco",
                            ))
                            .checked(sound_unfocused_now)
                            .on_change(cx.listener(|this, enabled: &bool, _, cx| {
                                this.sound_only_unfocused = *enabled;
                                this.sync_ui_sound_config();
                                this.save_workspace_snapshot();
                                cx.notify();
                            })),
                    ),
            )
    }
}
