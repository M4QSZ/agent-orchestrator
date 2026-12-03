//! Modal de perfil de usuario (foto de avatar, nombre visible, sesión y reconocimiento multi-dispositivo).

use super::*;
use orchestrator_runtime::user_profile;

/// Avatar circular reutilizable (foto 1:1 del usuario o monograma inicial).
pub(in crate::app) fn render_user_avatar_circle(
    id_prefix: &'static str,
    rev: usize,
    size_px: f32,
    avatar_path: Option<PathBuf>,
    initial: String,
    fg: gpui::Hsla,
) -> impl IntoElement {
    let pal = crate::theme::current_palette();
    let has_avatar = avatar_path.is_some();
    div()
        .flex_shrink_0()
        .size(px(size_px))
        .rounded_full()
        .overflow_hidden()
        .bg(pal.pill_active_bg)
        .border_1()
        .border_color(pal.border)
        .flex()
        .items_center()
        .justify_center()
        .when_some(avatar_path, |box_d, img_path| {
            box_d.child(
                gpui::img(img_path)
                    .id((id_prefix, rev))
                    .size(px(size_px))
                    .rounded_full()
                    .object_fit(gpui::ObjectFit::Cover),
            )
        })
        .when(!has_avatar, |box_d| {
            box_d.child(
                div()
                    .text_size(px((size_px * 0.42).clamp(11., 24.)))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(fg)
                    .child(initial),
            )
        })
}

impl AgentCockpitApp {
    /// Resuelve identidad visible, subtítulo limpio, inicial y ruta de avatar del usuario.
    pub(in crate::app) fn resolved_user_identity(&self) -> (String, String, String, Option<PathBuf>) {
        let detected_email = self
            .account_telemetry
            .iter()
            .flatten()
            .find_map(|t| t.email.clone().filter(|s| !s.trim().is_empty()));
        let connected_count = self
            .account_telemetry
            .iter()
            .flatten()
            .filter(|t| t.logged_in)
            .count();

        let custom_name = self.user_profile.display_name.trim();
        let custom_email = if !self.user_profile.account_email.trim().is_empty() {
            self.user_profile.account_email.trim()
        } else {
            self.cloud_session
                .as_ref()
                .map(|s| s.email.trim())
                .unwrap_or("")
        };
        let avatar_path = user_profile::avatar_full_path(&self.user_profile);

        let primary_label = if !custom_name.is_empty() {
            custom_name.to_string()
        } else if !custom_email.is_empty() {
            custom_email.to_string()
        } else if let Some(ref email) = detected_email {
            email.clone()
        } else if connected_count > 0 {
            "Mi sesión".to_string()
        } else {
            "Iniciar sesión".to_string()
        };

        let subtitle = if !custom_email.is_empty() && custom_email != primary_label {
            custom_email.to_string()
        } else if let Some(ref email) = detected_email
            && email != &primary_label
        {
            email.clone()
        } else if connected_count > 0 {
            if connected_count == 1 {
                "1 cuenta conectada".to_string()
            } else {
                format!("{connected_count} cuentas conectadas")
            }
        } else {
            "Conectar Google, ChatGPT o Claude".to_string()
        };

        let initial = primary_label
            .chars()
            .find(|c| c.is_alphanumeric())
            .unwrap_or('U')
            .to_uppercase()
            .to_string();

        (primary_label, subtitle, initial, avatar_path)
    }

    pub(in crate::app) fn open_profile_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.user_profile.display_name.clone();
        let email = if !self.user_profile.account_email.is_empty() {
            self.user_profile.account_email.clone()
        } else {
            self.account_telemetry
                .iter()
                .flatten()
                .find_map(|t| t.email.clone().filter(|s| !s.trim().is_empty()))
                .unwrap_or_default()
        };
        self.profile_name_input
            .update(cx, |i, cx| i.set_value(&name, window, cx));
        self.profile_email_input
            .update(cx, |i, cx| i.set_value(&email, window, cx));
        if self.cloud_email_input.read(cx).value().trim().is_empty() && !email.is_empty() {
            self.cloud_email_input
                .update(cx, |i, cx| i.set_value(&email, window, cx));
        }
        let sb_url = self.cloud_config.url.clone();
        let sb_key = self.cloud_config.publishable_key.clone();
        self.cloud_sb_url_input
            .update(cx, |i, cx| i.set_value(&sb_url, window, cx));
        self.cloud_sb_key_input
            .update(cx, |i, cx| i.set_value(&sb_key, window, cx));
        self.profile_notice = None;
        self.active_modal = Some(ActiveModal::Profile);
        cx.notify();
    }

    pub(in crate::app) fn save_user_profile_from_inputs(&mut self, cx: &mut Context<Self>) {
        self.user_profile.display_name = self.profile_name_input.read(cx).value().trim().to_string();
        self.user_profile.account_email = self.profile_email_input.read(cx).value().trim().to_string();
        self.profile_notice = match user_profile::save_user_profile(&self.user_profile) {
            Ok(()) => Some("Perfil guardado y listo para tus dispositivos emparejados.".into()),
            Err(e) => Some(format!("No se pudo guardar el perfil: {e}")),
        };
        cx.notify();
    }

    pub(in crate::app) fn pick_profile_avatar(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Selecciona tu foto de perfil (PNG, JPG o WEBP)".into()),
        });
        cx.spawn(async move |weak, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(src) = paths.into_iter().next()
            {
                let cur_profile = weak
                    .read_with(cx, |this, _| this.user_profile.clone())
                    .ok();
                if let Some(mut next_prof) = cur_profile {
                    let res = cx
                        .background_executor()
                        .spawn(async move {
                            let imported = user_profile::import_avatar_image(&src, &mut next_prof);
                            (next_prof, imported)
                        })
                        .await;
                    let _ = weak.update(cx, |this, cx| {
                        let (updated, imported) = res;
                        match imported {
                            Ok(_) => {
                                this.user_profile = updated;
                                this.avatar_revision = this.avatar_revision.wrapping_add(1);
                                this.profile_notice = Some("Foto actualizada (recorte 1:1 listo para todos tus equipos).".into());
                            }
                            Err(e) => {
                                this.profile_notice = Some(e);
                            }
                        }
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub(in crate::app) fn render_profile_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let (display, subtitle, initial, avatar_path) = self.resolved_user_identity();
        let has_avatar = avatar_path.is_some();

        let engines = [
            (AgentKind::ClaudeCode, "Claude"),
            (AgentKind::CodexCli, "ChatGPT / Codex"),
            (AgentKind::Antigravity, "Google / Antigravity"),
            (AgentKind::OpenCode, "OpenCode / Copilot"),
        ];

        v_flex()
            .w_full()
            .gap_4()
            .child(
                // Cabecera con avatar circular grande + botones foto.
                h_flex()
                    .w_full()
                    .p_3p5()
                    .rounded(px(12.))
                    .bg(cx.theme().secondary)
                    .border_1()
                    .border_color(pal.border)
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_3p5()
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .size(px(64.))
                                    .rounded_full()
                                    .overflow_hidden()
                                    .bg(pal.pill_active_bg)
                                    .border_1()
                                    .border_color(pal.row_active_border)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when_some(avatar_path, |box_d, img_path| {
                                        box_d.child(
                                            gpui::img(img_path)
                                                .id(("profile-avatar-lg", self.avatar_revision as usize))
                                                .size(px(64.))
                                                .rounded_full()
                                                .object_fit(gpui::ObjectFit::Cover),
                                        )
                                    })
                                    .when(!has_avatar, |box_d| {
                                        box_d.child(
                                            div()
                                                .text_xl()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(fg)
                                                .child(initial),
                                        )
                                    }),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .truncate()
                                            .text_base()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(display),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_xs()
                                            .text_color(muted)
                                            .child(subtitle),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(gpui::Hsla { alpha: 0.78, ..muted })
                                            .child("Visible abajo a la izquierda y en tus dispositivos emparejados."),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new("profile-pick-avatar")
                                    .small()
                                    .primary()
                                    .icon(LucideIconName::Image)
                                    .label(if has_avatar { "Cambiar foto" } else { "Elegir foto" })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.pick_profile_avatar(cx);
                                    })),
                            )
                            .when(has_avatar, |row| {
                                row.child(
                                    Button::new("profile-remove-avatar")
                                        .small()
                                        .ghost()
                                        .label("Quitar")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let _ = user_profile::remove_avatar_image(&mut this.user_profile);
                                            this.avatar_revision = this.avatar_revision.wrapping_add(1);
                                            this.profile_notice = Some("Foto eliminada.".into());
                                            cx.notify();
                                        })),
                                )
                            }),
                    ),
            )
            .child(
                // Formulario nombre + cuenta.
                v_flex()
                    .w_full()
                    .gap_2p5()
                    .child(
                        v_flex()
                            .gap_1()
                            .child(div().text_xs().font_weight(gpui::FontWeight::MEDIUM).text_color(fg).child("Nombre visible"))
                            .child(Input::new(&self.profile_name_input)),
                    )
                    .child(
                        v_flex()
                            .gap_1()
                            .child(div().text_xs().font_weight(gpui::FontWeight::MEDIUM).text_color(fg).child("Correo o cuenta (opcional)"))
                            .child(Input::new(&self.profile_email_input)),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .pt_1()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_xs()
                                    .text_color(gpui::rgb_to_hsla(pal.ok))
                                    .child(self.profile_notice.clone().unwrap_or_default()),
                            )
                            .child(
                                Button::new("profile-save-btn")
                                    .small()
                                    .primary()
                                    .label("Guardar perfil")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_user_profile_from_inputs(cx);
                                    })),
                            ),
                    ),
            )
            .child(self.render_update_settings(cx))
            .child(self.render_license_card(cx))
            .child(self.render_cloud_session_card(false, cx))
            .child(self.render_privacy_transparency_card(false, cx))
            .child(
                // Resumen limpio de sesiones conectadas.
                v_flex()
                    .w_full()
                    .gap_2()
                    .p_3()
                    .rounded(px(12.))
                    .bg(cx.theme().secondary)
                    .border_1()
                    .border_color(pal.border)
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child("Sesiones activas en este equipo"),
                            )
                            .child(
                                Button::new("profile-open-accounts")
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::LogIn)
                                    .label("Gestionar sesiones")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_modal = Some(ActiveModal::Accounts);
                                        this.refresh_all_accounts_telemetry(cx);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .grid()
                            .grid_cols(2)
                            .gap_2()
                            .children(engines.into_iter().map(|(kind, label)| {
                                let tel = self.account_telemetry[kind_slot(kind)].as_ref();
                                let logged = tel.is_some_and(|t| t.logged_in);
                                let detail = tel
                                    .and_then(|t| t.email.clone().or_else(|| t.plan_label.clone()))
                                    .unwrap_or_else(|| if logged { "Conectada".into() } else { "Sin sesión".into() });
                                h_flex()
                                    .px_2p5()
                                    .py_1p5()
                                    .rounded(px(8.))
                                    .bg(pal.pill_bg)
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .child(div().text_xs().font_weight(gpui::FontWeight::MEDIUM).text_color(fg).truncate().child(label))
                                            .child(div().text_size(px(10.)).text_color(muted).truncate().child(detail)),
                                    )
                                    .child(menu_pill_badge(
                                        if logged { "ON" } else { "OFF" },
                                        logged,
                                        true,
                                        pal.is_dark,
                                        fg,
                                        muted,
                                    ))
                            })),
                    ),
            )
    }
}
