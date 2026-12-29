use super::*;

impl AgentCockpitApp {
    pub(super) fn render_profile_sounds(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = crate::theme::current_palette().is_dark;
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let english_now = matches!(self.ui_language, crate::i18n::UiLanguage::En);
        let sound_on = self.sound_enabled;
        let sound_pack_now = self.sound_pack;
        let sound_vol_now =
            orchestrator_runtime::ui_sounds::clamp_volume_pct(self.sound_volume_pct);
        let sound_micro_now = self.sound_micro_ui;
        let sound_nav_now = self.sound_nav_ui;
        let sound_pet_now = self.sound_pet_sfx;
        let sound_unfocused_now = self.sound_only_unfocused;
        let sound_title = crate::i18n::t("Sounds", "Sonidos");
        let micro_title = crate::i18n::t("Micro-interactions", "Micro-interacciones");
        let nav_title = crate::i18n::t("Navigation & folders", "Navegación y carpetas");
        let pet_title = crate::i18n::t("Desktop pets", "Mascotas de escritorio");
        let unfocused_title = crate::i18n::t("Unfocused alerts only", "Alertas sin foco");

        v_flex()
            .w_full()
            .gap_1()
            .child(settings_row(
                sound_title,
                Some(
                    crate::i18n::t(
                        "Subtle cues for turns, approvals, and errors",
                        "Señales sutiles para turnos, aprobaciones y errores",
                    )
                    .into(),
                ),
                settings_switch("sound-master-toggle", sound_on, sound_title, is_dark)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sound_enabled = !this.sound_enabled;
                        this.sync_ui_sound_config();
                        if this.sound_enabled {
                            orchestrator_runtime::ui_sounds::preview(
                                this.sound_pack,
                                orchestrator_runtime::ui_sounds::SoundCue::TurnComplete,
                            );
                        }
                        this.save_workspace_snapshot();
                        cx.notify();
                    }))
                    .into_any_element(),
                fg,
                muted,
            ))
            .when(sound_on, |col| {
                col.child(settings_row(
                    crate::i18n::t("Style", "Estilo"),
                    None,
                    h_flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            settings_segmented_shell(is_dark).children(
                                orchestrator_runtime::ui_sounds::SoundPack::ALL
                                    .into_iter()
                                    .map(|pack| {
                                        let label = pack.label(english_now);
                                        settings_segment(
                                            ("sound-pack", pack as usize),
                                            pack == sound_pack_now,
                                            label,
                                            is_dark,
                                            fg,
                                            muted,
                                        )
                                        .child(label)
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
                                    }),
                            ),
                        )
                        .child(
                            Button::new("sound-test-btn")
                                .small()
                                .ghost()
                                .icon(LucideIconName::Play)
                                .tooltip(crate::i18n::t("Test sound", "Probar sonido"))
                                .on_click(cx.listener(|this, _, _, _| {
                                    orchestrator_runtime::ui_sounds::preview(
                                        this.sound_pack,
                                        orchestrator_runtime::ui_sounds::SoundCue::TurnComplete,
                                    );
                                })),
                        )
                        .into_any_element(),
                    fg,
                    muted,
                ))
                .child(settings_row(
                    crate::i18n::t("Volume", "Volumen"),
                    None,
                    settings_segmented_shell(is_dark)
                        .children([25u8, 55, 80, 100].into_iter().map(|pct| {
                            let label: SharedString = format!("{pct}%").into();
                            settings_segment(
                                ("sound-vol", pct as usize),
                                sound_vol_now.abs_diff(pct) <= 10,
                                label.clone(),
                                is_dark,
                                fg,
                                muted,
                            )
                            .child(label)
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
                        }))
                        .into_any_element(),
                    fg,
                    muted,
                ))
                .child(settings_row(
                    micro_title,
                    Some(
                        crate::i18n::t(
                            "Send, queue, and voice cues",
                            "Señales al enviar, encolar y usar voz",
                        )
                        .into(),
                    ),
                    settings_switch("sound-micro-ui", sound_micro_now, micro_title, is_dark)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.sound_micro_ui = !this.sound_micro_ui;
                            this.sync_ui_sound_config();
                            this.save_workspace_snapshot();
                            cx.notify();
                        }))
                        .into_any_element(),
                    fg,
                    muted,
                ))
                .child(settings_row(
                    nav_title,
                    Some(
                        crate::i18n::t(
                            "Chats, folders, panels, spaces, and tasks",
                            "Chats, carpetas, paneles, espacios y tareas",
                        )
                        .into(),
                    ),
                    h_flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            Button::new("sound-test-nav-btn")
                                .small()
                                .ghost()
                                .icon(LucideIconName::Play)
                                .tooltip(crate::i18n::t("Test navigation cue", "Probar sonido de navegación"))
                                .on_click(cx.listener(|this, _, _, _| {
                                    orchestrator_runtime::ui_sounds::preview(
                                        this.sound_pack,
                                        orchestrator_runtime::ui_sounds::SoundCue::FolderExpand,
                                    );
                                })),
                        )
                        .child(
                            settings_switch("sound-nav-ui", sound_nav_now, nav_title, is_dark)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.sound_nav_ui = !this.sound_nav_ui;
                                    this.sync_ui_sound_config();
                                    if this.sound_nav_ui {
                                        orchestrator_runtime::ui_sounds::preview(
                                            this.sound_pack,
                                            orchestrator_runtime::ui_sounds::SoundCue::FolderExpand,
                                        );
                                    }
                                    this.save_workspace_snapshot();
                                    cx.notify();
                                })),
                        )
                        .into_any_element(),
                    fg,
                    muted,
                ))
                .child(settings_row(
                    pet_title,
                    Some(
                        crate::i18n::t(
                            "Purrs, snacks, grabs, greetings, and alerts",
                            "Caricias, comida, arrastres, saludos y avisos",
                        )
                        .into(),
                    ),
                    h_flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            Button::new("sound-test-pet-btn")
                                .small()
                                .ghost()
                                .icon(LucideIconName::Play)
                                .tooltip(crate::i18n::t("Test pet cue", "Probar sonido de mascota"))
                                .on_click(cx.listener(|this, _, _, _| {
                                    orchestrator_runtime::ui_sounds::preview(
                                        this.sound_pack,
                                        orchestrator_runtime::ui_sounds::SoundCue::PetPurr,
                                    );
                                })),
                        )
                        .child(
                            settings_switch("sound-pet-sfx", sound_pet_now, pet_title, is_dark)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.sound_pet_sfx = !this.sound_pet_sfx;
                                    this.sync_ui_sound_config();
                                    if this.sound_pet_sfx {
                                        orchestrator_runtime::ui_sounds::preview(
                                            this.sound_pack,
                                            orchestrator_runtime::ui_sounds::SoundCue::PetPurr,
                                        );
                                    }
                                    this.save_workspace_snapshot();
                                    cx.notify();
                                })),
                        )
                        .into_any_element(),
                    fg,
                    muted,
                ))
                .child(settings_row(
                    unfocused_title,
                    Some(
                        crate::i18n::t(
                            "Play alerts only when window is in background",
                            "Reproducir alertas solo en segundo plano",
                        )
                        .into(),
                    ),
                    settings_switch(
                        "sound-only-unfocused",
                        sound_unfocused_now,
                        unfocused_title,
                        is_dark,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sound_only_unfocused = !this.sound_only_unfocused;
                        this.sync_ui_sound_config();
                        this.save_workspace_snapshot();
                        cx.notify();
                    }))
                    .into_any_element(),
                    fg,
                    muted,
                ))
            })
    }
}
