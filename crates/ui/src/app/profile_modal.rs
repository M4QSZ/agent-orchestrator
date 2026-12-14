//! Modal de perfil de usuario (foto de avatar, nombre visible, sesión y reconocimiento multi-dispositivo).

use crate::readability::ui_px;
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
        .size(ui_px(size_px))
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
                crate::thumb_cache::thumbnail_img(img_path, size_px.max(48.0))
                    .id((id_prefix, rev))
                    .size(ui_px(size_px))
                    .rounded_full()
                    .object_fit(gpui::ObjectFit::Cover),
            )
        })
        .when(!has_avatar, |box_d| {
            box_d.child(
                div()
                    .text_size(ui_px((size_px * 0.42).clamp(11., 24.)))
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
            crate::i18n::t("My session", "Mi sesión").to_string()
        } else {
            crate::i18n::t("Sign in", "Iniciar sesión").to_string()
        };

        let subtitle = if !custom_email.is_empty() && custom_email != primary_label {
            custom_email.to_string()
        } else if let Some(ref email) = detected_email
            && email != &primary_label
        {
            email.clone()
        } else if connected_count > 0 {
            if connected_count == 1 {
                crate::i18n::t("1 connected account", "1 cuenta conectada").to_string()
            } else if crate::i18n::current() == crate::i18n::UiLanguage::En {
                format!("{connected_count} connected accounts")
            } else {
                format!("{connected_count} cuentas conectadas")
            }
        } else {
            crate::i18n::t("Connect Google, ChatGPT, or Claude", "Conectar Google, ChatGPT o Claude").to_string()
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
        self.modal_standalone = false;
        self.active_modal = Some(ActiveModal::Profile);
        cx.notify();
    }

    pub(in crate::app) fn save_user_profile_from_inputs(&mut self, cx: &mut Context<Self>) {
        let mut next = self.user_profile.clone();
        next.display_name = self.profile_name_input.read(cx).value().trim().to_string();
        next.account_email = self.profile_email_input.read(cx).value().trim().to_string();
        self.profile_notice = match user_profile::save_user_profile(&next) {
            Ok(()) => {
                self.user_profile = next;
                Some(crate::i18n::t("Profile saved.", "Perfil guardado.").into())
            }
            Err(e) => Some(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                format!("Could not save profile: {e}")
            } else {
                format!("No se pudo guardar el perfil: {e}")
            }),
        };
        cx.notify();
    }

    pub(in crate::app) fn import_profile_avatar_path(
        &mut self,
        src: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let mut next_prof = self.user_profile.clone();
        cx.spawn(async move |weak, cx| {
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
                        this.user_profile.avatar_file = updated.avatar_file;
                        this.user_profile.avatar_b64 = updated.avatar_b64;
                        this.avatar_revision = this.avatar_revision.wrapping_add(1);
                        this.profile_notice = Some(
                            crate::i18n::t(
                                "Photo updated (1:1 crop ready for all your devices).",
                                "Foto actualizada (recorte 1:1 listo para todos tus equipos).",
                            )
                            .into(),
                        );
                    }
                    Err(e) => {
                        this.profile_notice = Some(format!("Error: {e}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn pick_profile_avatar(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                crate::i18n::t(
                    "Select your profile photo (PNG, JPG, WEBP, or HEIC)",
                    "Selecciona tu foto de perfil (PNG, JPG, WEBP o HEIC)",
                )
                .into(),
            ),
        });
        cx.spawn(async move |weak, cx| {
            match rx.await {
                Ok(Ok(Some(paths))) => {
                    if let Some(src) = paths.into_iter().next() {
                        let _ = weak.update(cx, |this, cx| {
                            this.import_profile_avatar_path(src, cx);
                        });
                    }
                }
                Ok(Err(e)) => {
                    let _ = weak.update(cx, |this, cx| {
                        this.profile_notice = Some(format!("Error: {e}"));
                        cx.notify();
                    });
                }
                _ => {}
            }
        })
        .detach();
    }

    pub(in crate::app) fn render_profile_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rail = super::extras_overlay::inline_rail_width(
            true, self.last_viewport_w, self.modal_rail_collapsed,
        );
        let columns = if self.last_viewport_w - 32. - rail >= 500. { 2 } else { 1 };
        let pal = crate::theme::current_palette();
        let is_dark = pal.is_dark;
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let (display, subtitle, initial, avatar_path) = self.resolved_user_identity();
        let has_avatar = avatar_path.is_some();
        let section = self.profile_section;
        let cloud_active = self.cloud_session.is_some();
        let connected_ai_count = self
            .account_telemetry
            .iter()
            .flatten()
            .filter(|t| t.logged_in)
            .count();
        let tier = self.license_state.effective_tier();
        let plan_name = (tier != orchestrator_runtime::license::LicenseTier::Free)
            .then(|| tier.display_name());

        let nav_items: [(ProfileSection, LucideIconName, &'static str, Option<String>); 5] = [
            (ProfileSection::Identity, LucideIconName::User, crate::i18n::t("Profile", "Perfil"), None),
            (
                ProfileSection::SessionDevices,
                LucideIconName::Monitor,
                crate::i18n::t("Session & Devices", "Sesión y Equipos"),
                cloud_active.then(|| "ON".to_string()),
            ),
            (
                ProfileSection::AiAccounts,
                LucideIconName::Bot,
                crate::i18n::t("AI Accounts", "Cuentas IA"),
                (connected_ai_count > 0).then(|| format!("{connected_ai_count}/4")),
            ),
            (
                ProfileSection::PlanLicense,
                LucideIconName::Zap,
                crate::i18n::t("Plan & License", "Plan y Licencia"),
                plan_name.map(str::to_string),
            ),
            (ProfileSection::PrivacyApp, LucideIconName::ShieldCheck, crate::i18n::t("Privacy & App", "Privacidad y App"), None),
        ];

        let (sec_title, sec_desc) = match section {
            ProfileSection::Identity => (
                crate::i18n::t("Profile", "Perfil"),
                crate::i18n::t(
                    "Your display name, email, and avatar shown in the sidebar and paired devices.",
                    "Tu nombre, correo y avatar visibles en la barra lateral y dispositivos emparejados.",
                ),
            ),
            ProfileSection::SessionDevices => (
                crate::i18n::t("Session & Devices", "Sesión y Equipos"),
                crate::i18n::t(
                    "Connect your PC and phone with the same email over Wi-Fi or 4G without scanning a QR.",
                    "Conecta tu PC y teléfono con el mismo correo por Wi-Fi o 4G sin escanear QR.",
                ),
            ),
            ProfileSection::AiAccounts => (
                crate::i18n::t("AI Accounts", "Cuentas de IA"),
                crate::i18n::t(
                    "Status of local sessions detected on this machine.",
                    "Estado de las sesiones locales detectadas en este equipo.",
                ),
            ),
            ProfileSection::PlanLicense => (
                crate::i18n::t("Plan & License", "Plan y Licencia"),
                crate::i18n::t(
                    "Activate or sync your Cockpit license and review your active benefits.",
                    "Activa o sincroniza tu licencia de Cockpit y revisa tus beneficios activos.",
                ),
            ),
            ProfileSection::PrivacyApp => (
                crate::i18n::t("Privacy & App", "Privacidad y Aplicación"),
                crate::i18n::t(
                    "Transparent telemetry controls and automatic Cockpit updates.",
                    "Control de telemetría transparente y actualizaciones automáticas de Cockpit.",
                ),
            ),
        };

        let section_body: gpui::AnyElement = match section {
            ProfileSection::Identity => {
                let avatar_lg = avatar_path.clone();
                let initial_lg = initial.clone();
                v_flex()
                    .w_full()
                    .gap_5()
                    // Avatar row — clean horizontal strip, clickable & drag-and-drop capable
                    .child(
                        h_flex()
                            .id("profile-avatar-drop-row")
                            .w_full()
                            .pb_4()
                            .items_center()
                            .justify_between()
                            .gap_4()
                            .drag_over::<ExternalPaths>(|style, _, _, cx| {
                                style.border_color(cx.theme().primary)
                            })
                            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                                if let Some(src) = paths.0.first().cloned() {
                                    this.import_profile_avatar_path(src, cx);
                                }
                            }))
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_3p5()
                                    .child(
                                        div()
                                            .id("profile-avatar-lg-click")
                                            .cursor_pointer()
                                            .rounded_full()
                                            .hover(|s| s.opacity(0.86))
                                            .tooltip(|w, cx| {
                                                make_wrapped_tooltip(
                                                    crate::i18n::t(
                                                        "Click or drop an image to change your photo",
                                                        "Haz clic o arrastra una imagen para cambiar tu foto",
                                                    )
                                                    .into(),
                                                    w,
                                                    cx,
                                                )
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.pick_profile_avatar(cx);
                                            }))
                                            .child(render_user_avatar_circle(
                                                "profile-avatar-lg",
                                                self.avatar_revision as usize,
                                                60.,
                                                avatar_lg,
                                                initial_lg,
                                                fg,
                                            )),
                                    )
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .gap_0p5()
                                            .child(
                                                h_flex()
                                                    .min_w_0()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .child(
                                                        div()
                                                            .min_w_0()
                                                            .truncate()
                                                            .text_sm()
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(fg)
                                                            .child(display.clone()),
                                                    )
                                                    .child(
                                                        sidebar_footer::render_cockpit_plan_badge(
                                                            tier,
                                                            is_dark,
                                                            muted,
                                                        ),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .truncate()
                                                    .text_xs()
                                                    .text_color(muted)
                                                    .child(subtitle.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_size(ui_px(10.5))
                                                    .text_color(gpui::Hsla { alpha: 0.72, ..muted })
                                                    .child(crate::i18n::t(
                                                        "PNG, JPG, WEBP, or HEIC · automatic 1:1 crop",
                                                        "PNG, JPG, WEBP o HEIC · recorte 1:1 automático",
                                                    )),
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
                                            .outline()
                                            .icon(LucideIconName::Image)
                                            .label(if has_avatar {
                                                crate::i18n::t("Change photo", "Cambiar foto")
                                            } else {
                                                crate::i18n::t("Choose photo", "Elegir foto")
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.pick_profile_avatar(cx);
                                            })),
                                    )
                                    .when(has_avatar, |row| {
                                        row.child(
                                            Button::new("profile-remove-avatar")
                                                .small()
                                                .ghost()
                                                .label(crate::i18n::t("Remove", "Quitar"))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    if let Err(error) = user_profile::remove_avatar_image(
                                                        &mut this.user_profile,
                                                    ) {
                                                        let label = crate::i18n::t(
                                                            "Could not remove photo.",
                                                            "No se pudo quitar la foto.",
                                                        );
                                                        this.profile_notice = Some(format!("{label} {error}"));
                                                        cx.notify();
                                                        return;
                                                    }
                                                    this.avatar_revision =
                                                        this.avatar_revision.wrapping_add(1);
                                                    this.profile_notice =
                                                        Some(crate::i18n::t("Photo removed.", "Foto eliminada.").into());
                                                    cx.notify();
                                                })),
                                        )
                                    }),
                            ),
                    )
                    // 2-column inputs
                    .child(
                        div()
                            .w_full()
                            .grid()
                            .grid_cols(columns)
                            .gap_3p5()
                            .child(
                                v_flex()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(fg)
                                            .child(crate::i18n::t("Display name", "Nombre visible")),
                                    )
                                    .child(Input::new(&self.profile_name_input)),
                            )
                            .child(
                                v_flex()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(fg)
                                            .child(crate::i18n::t("Email or account (optional)", "Correo o cuenta (opcional)")),
                                    )
                                    .child(Input::new(&self.profile_email_input)),
                            ),
                    )
                        // Footer save action
                    .child(
                        h_flex()
                            .w_full()
                            .pt_2()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child({
                                let notice = self.profile_notice.clone().unwrap_or_default();
                                let is_err = notice.starts_with("Error:")
                                    || notice.starts_with("Could not")
                                    || notice.starts_with("No se pudo");
                                    div()
                                        .id("profile-notice-status")
                                        .role(if is_err { gpui::accesskit::Role::Alert } else { gpui::accesskit::Role::Status })
                                        .aria_live(if is_err { gpui::accesskit::Live::Assertive } else { gpui::accesskit::Live::Polite })
                                        .flex_1()
                                        .min_w_0()
                                        .text_xs()
                                        .text_color(if is_err {
                                        cx.theme().danger
                                    } else {
                                        gpui::rgb_to_hsla(pal.ok)
                                    })
                                    .child(notice)
                            })
                            .child(
                                Button::new("profile-save-btn")
                                    .tab_stop(true)
                                    .small()
                                    .primary()
                                    .label(crate::i18n::t("Save profile", "Guardar perfil"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_user_profile_from_inputs(cx);
                                    })),
                            ),
                    )
                    .into_any_element()
            }
            ProfileSection::SessionDevices => v_flex()
                .w_full()
                .gap_3()
                .child(self.render_cloud_session_card(false, cx))
                .into_any_element(),
            ProfileSection::AiAccounts => {
                let engines = [
                    (AgentKind::ClaudeCode, "Claude"),
                    (AgentKind::CodexCli, "ChatGPT / Codex"),
                    (AgentKind::Antigravity, "Google / Antigravity"),
                    (AgentKind::OpenCode, "OpenCode / Copilot"),
                ];
                v_flex()
                    .w_full()
                    .gap_3p5()
                    .child(
                        div()
                            .w_full()
                            .grid()
                            .grid_cols(columns)
                            .gap_2p5()
                            .children(engines.into_iter().map(|(kind, label)| {
                                let tel = self.account_telemetry[kind_slot(kind)].as_ref();
                                let logged = tel.is_some_and(|t| t.logged_in);
                                let detail = tel
                                    .and_then(|t| t.email.clone().or_else(|| t.plan_label.clone()))
                                    .unwrap_or_else(|| {
                                        if logged {
                                            crate::i18n::t("Connected", "Conectada").into()
                                        } else {
                                            crate::i18n::t("Signed out", "Sin sesión").into()
                                        }
                                    });
                                let accent = kind_accent(kind, is_dark);
                                h_flex()
                                    .p_3()
                                    .rounded(crate::theme::radius::control())
                                    .bg(modal_surface_bg(is_dark))
                                    .border_1()
                                    .border_color(if logged {
                                        pal.row_active_border
                                    } else {
                                        pal.hairline
                                    })
                                    .items_center()
                                    .justify_between()
                                    .gap_2p5()
                                    .child(
                                        h_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .items_center()
                                            .gap_2p5()
                                            .child(
                                                div()
                                                    .size(ui_px(30.))
                                                    .rounded(crate::theme::radius::control())
                                                    .bg(pal.pill_bg)
                                                    .border_1()
                                                    .border_color(pal.hairline)
                                                    .flex_shrink_0()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .child(crate::usage_ring::provider_mark(
                                                        kind, accent, 15.,
                                                    )),
                                            )
                                            .child(
                                                v_flex()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .gap_0p5()
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(fg)
                                                            .truncate()
                                                            .child(label),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(ui_px(10.5))
                                                            .text_color(muted)
                                                            .truncate()
                                                            .child(detail),
                                                    ),
                                            ),
                                    )
                                    .child(menu_pill_badge(
                                        if logged { crate::i18n::t("Active", "Activa") } else { "Off" },
                                        logged,
                                        true,
                                        is_dark,
                                        fg,
                                        muted,
                                    ))
                            })),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .justify_end()
                            .pt_1()
                            .child(
                                Button::new("profile-open-accounts")
                                    .small()
                                    .primary()
                                    .icon(LucideIconName::LogIn)
                                    .label(crate::i18n::t("Manage sessions & quotas", "Gestionar sesiones y cuotas"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_modal = Some(ActiveModal::Accounts);
                                        this.refresh_all_accounts_telemetry(cx);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .into_any_element()
            }
            ProfileSection::PlanLicense => v_flex()
                .w_full()
                .gap_3()
                .child(self.render_license_card(cx))
                .into_any_element(),
            ProfileSection::PrivacyApp => {
                let newline_on_enter = self.enter_starts_new_line;
                let primary = cx.theme().primary;
                let row_hover = pal.row_hover;
                let kbd_pill = |label: &'static str| {
                    div()
                        .px(ui_px(6.))
                        .py(ui_px(1.5))
                        .rounded(crate::theme::radius::compact())
                        .bg(pal.pill_bg)
                        .border_1()
                        .border_color(pal.hairline)
                        .text_size(ui_px(11.))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(fg)
                        .child(label)
                };
                let radio_dot = |selected: bool| {
                    div()
                        .size(ui_px(16.))
                        .flex_shrink_0()
                        .rounded_full()
                        .border_2()
                        .border_color(if selected { primary } else { muted })
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(selected, |d| {
                            d.child(div().size(ui_px(8.)).rounded_full().bg(primary))
                        })
                };
                let mod_key = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" };
                let enter_card = v_flex()
                    .w_full()
                    .p_3p5()
                    .gap_2p5()
                    .rounded(crate::theme::radius::surface())
                    .rounded_smoothing_ios()
                    .bg(modal_surface_bg(is_dark))
                    .border_1()
                    .border_color(pal.hairline)
                    .child(
                        h_flex()
                            .items_center()
                            .flex_wrap()
                            .gap_1p5()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .child(crate::i18n::t(
                                "When writing a message, press",
                                "Al escribir un mensaje, pulsa",
                            ))
                            .child(kbd_pill("Enter"))
                            .child(crate::i18n::t("to…", "para…")),
                    )
                    .child(
                        h_flex()
                            .id("pref-enter-send")
                            .w_full()
                            .px_2p5()
                            .py_2()
                            .gap_2p5()
                            .rounded(crate::theme::radius::control())
                            .items_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.set_enter_starts_new_line(false, cx);
                            }))
                            .child(radio_dot(!newline_on_enter))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(fg)
                                    .child(crate::i18n::t(
                                        "Send the message",
                                        "Enviar el mensaje",
                                    )),
                            ),
                    )
                    .child(
                        h_flex()
                            .id("pref-enter-newline")
                            .w_full()
                            .px_2p5()
                            .py_2()
                            .gap_2p5()
                            .rounded(crate::theme::radius::control())
                            .items_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.set_enter_starts_new_line(true, cx);
                            }))
                            .child(radio_dot(newline_on_enter))
                            .child(
                                h_flex()
                                    .items_center()
                                    .flex_wrap()
                                    .gap_1()
                                    .text_xs()
                                    .text_color(fg)
                                    .child(crate::i18n::t(
                                        "Start a new line (use",
                                        "Añadir nueva línea (usa",
                                    ))
                                    .child(kbd_pill(mod_key))
                                    .child(kbd_pill("Enter"))
                                    .child(crate::i18n::t("to send)", "para enviar)")),
                            ),
                    );
                v_flex()
                    .w_full()
                    .gap_3p5()
                    .child(enter_card)
                    .child(v_flex().gap_1().p_3().rounded(crate::theme::radius::surface()).bg(pal.pill_bg)
                        .child(gpui_kit::component::checkbox::Checkbox::new("confirm-section-delete")
                            .label(crate::i18n::t("Confirm before deleting tasks and sections", "Confirmar al eliminar tareas y secciones"))
                            .checked(!self.skip_list_delete_prompt)
                            .on_change(cx.listener(|this, enabled: &bool, _, cx| {
                                this.skip_list_delete_prompt = !*enabled;
                                this.save_workspace_snapshot();
                                cx.notify();
                            })))
                        .child(div().text_xs().text_color(muted).child(crate::i18n::t(
                            "Projects, chats and individual exchanges always ask for confirmation.",
                            "Los proyectos, chats e intercambios siempre requieren confirmación.",
                        ))))
                    .child(self.render_privacy_transparency_card(false, cx))
                    .child(self.render_update_settings(cx))
                    .into_any_element()
            }
        };

        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            // Top horizontal segmented tabs (the global hub sidebar sits on the modal left)
            .child(
                h_flex()
                    .w_full()
                    .flex_shrink_0()
                    .px_5()
                    .pt_3p5()
                    .pb_2p5()
                    .child(
                        h_flex()
                            .w_full()
                            .p(ui_px(3.))
                            .gap(ui_px(2.))
                            .flex_wrap()
                            .rounded(crate::theme::radius::surface())
                            .rounded_smoothing_ios()
                            .bg(pal.pill_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .children(nav_items.into_iter().enumerate().map(
                                |(ix, (tab, icon, label, badge))| {
                                    let active = tab == section;
                                    let row_hover = pal.row_hover;
                                    h_flex()
                                        .id(("profile-nav-tab", ix))
                                        .flex_1()
                                        .min_w(ui_px(110.))
                                        .px_2p5()
                                        .py(ui_px(6.))
                                        .rounded(crate::theme::radius::control())
                                        .items_center()
                                        .justify_center()
                                        .gap_1p5()
                                        .cursor_pointer()
                                        .when(active, |r| {
                                            r.bg(pal.pill_active_bg)
                                                .border_1()
                                                .border_color(pal.row_active_border)
                                        })
                                        .when(!active, |r| {
                                            r.border_1()
                                                .border_color(rgba(0x00000000))
                                                .hover(move |s| s.bg(row_hover))
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.profile_section = tab;
                                            cx.notify();
                                        }))
                                        .child(
                                            Icon::new(icon)
                                                .size(ui_px(12.5))
                                                .flex_shrink_0()
                                                .text_color(if active { fg } else { muted }),
                                        )
                                        .child(
                                            div()
                                                .truncate()
                                                .text_xs()
                                                .font_weight(if active {
                                                    gpui::FontWeight::SEMIBOLD
                                                } else {
                                                    gpui::FontWeight::MEDIUM
                                                })
                                                .text_color(if active { fg } else { muted })
                                                .child(label),
                                        )
                                        .when_some(badge, |r, b| {
                                            r.child(
                                                div()
                                                    .flex_shrink_0()
                                                    .px_1p5()
                                                    .py(ui_px(0.5))
                                                    .rounded_full()
                                                    .bg(modal_surface_bg(is_dark))
                                                    .text_size(ui_px(9.5))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(
                                                        if tab == ProfileSection::SessionDevices
                                                            || tab == ProfileSection::PlanLicense
                                                        {
                                                            gpui::rgb_to_hsla(pal.ok)
                                                        } else {
                                                            muted
                                                        },
                                                    )
                                                    .child(b),
                                            )
                                        })
                                },
                            )),
                    ),
            )
            // Scrollable section content pane
            .child(
                div()
                    .id("profile-section-scroll")
                    .flex_1()
                    .w_full()
                    .min_w_0()
                    .min_h_0()
                    .overflow_y_scroll()
                    .overflow_x_hidden()
                    .px_6()
                    .py_5()
                    .child(
                        v_flex()
                            .w_full()
                            .min_w_0()
                            .gap_4()
                            .child(
                                v_flex()
                                    .w_full()
                                    .pb_3()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_size(ui_px(15.))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(sec_title),
                                    )
                                    .child(
                                        div()
                                            .text_size(ui_px(11.5))
                                            .text_color(muted)
                                            .child(sec_desc),
                                    ),
                            )
                            .child(section_body),
                    ),
            )
    }
}
