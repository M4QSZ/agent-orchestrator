use super::*;

struct AvatarPathCache {
    avatar_file: Option<String>,
    revision: u64,
    checked_at: std::time::Instant,
    resolved: Option<PathBuf>,
}

thread_local! {
    static AVATAR_PATH_CACHE: std::cell::RefCell<Option<AvatarPathCache>> =
        const { std::cell::RefCell::new(None) };
}

fn cached_avatar_full_path(profile: &user_profile::UserProfile, revision: u64) -> Option<PathBuf> {
    let now = std::time::Instant::now();
    AVATAR_PATH_CACHE.with(|cell| {
        if let Some(entry) = cell.borrow().as_ref()
            && entry.revision == revision
            && entry.avatar_file == profile.avatar_file
            && now.saturating_duration_since(entry.checked_at) < Duration::from_secs(10)
        {
            return entry.resolved.clone();
        }
        let resolved = user_profile::avatar_full_path(profile);
        *cell.borrow_mut() = Some(AvatarPathCache {
            avatar_file: profile.avatar_file.clone(),
            revision,
            checked_at: now,
            resolved: resolved.clone(),
        });
        resolved
    })
}

impl AgentCockpitApp {
    /// Resuelve identidad visible, subtítulo limpio, inicial y ruta de avatar del usuario.
    pub(in crate::app) fn resolved_user_identity(
        &self,
    ) -> (String, String, String, Option<PathBuf>) {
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
        let avatar_path = cached_avatar_full_path(&self.user_profile, self.avatar_revision);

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
            crate::i18n::t(
                "Connect Google, ChatGPT, or Claude",
                "Conectar Google, ChatGPT o Claude",
            )
            .to_string()
        };

        let initial = primary_label
            .chars()
            .find(|c| c.is_alphanumeric())
            .unwrap_or('U')
            .to_uppercase()
            .to_string();

        (primary_label, subtitle, initial, avatar_path)
    }

    pub(in crate::app) fn open_profile_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
        self.profile_initial_values = (name, email);
        self.profile_login_expanded = false;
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
                self.profile_initial_values = (next.display_name.clone(), next.account_email.clone());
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
        cx.spawn(async move |weak, cx| match rx.await {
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
        })
        .detach();
    }
}
