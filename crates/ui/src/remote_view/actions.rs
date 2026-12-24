//! Acciones asíncronas del panel «Equipos» (sondeo LAN, emparejamiento, sync y prompts remotos).

use orchestrator_runtime::remote_client;

use super::super::*;
use super::{EquiposTab, HELLO_EVERY};

impl AgentCockpitApp {
    /// Ejecuta trabajo de red bloqueante en el ejecutor de fondo y aplica el resultado en UI.
    /// Solo llama `cx.notify()` cuando `done` devuelve `true` (cambio real visible).
    fn peer_job<T: Send + 'static>(
        &mut self,
        job: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) -> bool + 'static,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |weak, cx| {
            let result = cx.background_executor().spawn(async move { job() }).await;
            let _ = weak.update(cx, |this, cx| {
                if done(this, result, cx) {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Abre la pestaña solicitada en el modal «Equipos» disparando escaneo LAN o refresco remoto.
    pub(in crate::app) fn open_equipos(&mut self, tab: EquiposTab, cx: &mut Context<Self>) {
        let local = tab == EquiposTab::Local;
        if let EquiposTab::Peer(id) = &tab
            && self.peers.tab != tab
        {
            self.peers.thread = None;
            self.peers.new_chat = false;
            self.peers.project = None;
            self.peers.profile = PermissionProfile::SafeReadOnly;
            self.peers.notice = None;
            let id = id.clone();
            self.peers.tab = tab;
            self.refresh_peer_state(&id, cx);
        } else {
            self.peers.tab = tab;
        }
        if local {
            self.manage_remote("", cx);
        } else {
            self.active_modal = Some(ActiveModal::RemotePairing);
            if self.peers.tab == EquiposTab::Add {
                self.scan_lan_peers(cx);
            }
        }
        cx.notify();
    }

    pub(super) fn scan_lan_peers(&mut self, cx: &mut Context<Self>) {
        if self.peers.lan_scanning {
            return;
        }
        self.peers.lan_scanning = true;
        cx.notify();
        self.peer_job(
            || remote_client::discover_lan_peers(750),
            |this, found, _cx| {
                this.peers.lan_scanning = false;
                this.peers.lan_found = found;
                this.active_modal == Some(ActiveModal::RemotePairing)
            },
            cx,
        );
    }

    /// Invocado cada 2 s: refresca el estado del equipo en pantalla y sondea los demás cada 20 s.
    pub(in crate::app) fn tick_peers(&mut self, cx: &mut Context<Self>) {
        if self.peers.peers.is_empty() {
            return;
        }
        let viewing = match (&self.active_modal, &self.peers.tab) {
            (Some(ActiveModal::RemotePairing), EquiposTab::Peer(id)) => Some(id.clone()),
            _ => None,
        };
        if let Some(id) = &viewing {
            self.refresh_peer_state(id, cx);
        }
        if self.peers.last_hello.is_none_or(|at| at.elapsed() >= HELLO_EVERY) {
            self.peers.last_hello = Some(std::time::Instant::now());
            let ids = self
                .peers
                .peers
                .iter()
                .map(|p| p.id.clone())
                .filter(|id| Some(id) != viewing.as_ref())
                .collect::<Vec<_>>();
            for id in ids {
                self.probe_peer(&id, cx);
            }
        }
    }

    pub(super) fn probe_peer(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(peer) = self.peers.peer(id).cloned() else {
            return;
        };
        if !self.peers.inflight.insert(format!("hello:{id}")) {
            return;
        }
        let id = id.to_string();
        self.peer_job(
            move || remote_client::hello_tracked(&peer),
            move |this, result, _cx| {
                this.peers.inflight.remove(&format!("hello:{id}"));
                let modal_open = this.active_modal == Some(ActiveModal::RemotePairing);
                let live = this.peers.live.entry(id.clone()).or_default();
                let prev_online = live.online;
                let prev_transport = live.active_transport;
                let prev_error = live.error.clone();
                let mut peer_meta_changed = false;
                match result {
                    Ok((hello, via)) => {
                        live.online = Some(true);
                        live.error = None;
                        live.active_transport = Some(via);
                        if let Some(peer) = this.peers.peers.iter_mut().find(|p| p.id == id)
                            && (peer.trusted != hello.trusted || peer.expires_at != hello.expires_at)
                        {
                            peer.trusted = hello.trusted;
                            peer.expires_at = hello.expires_at;
                            peer_meta_changed = true;
                            let _ = remote_client::save_peers(&this.peers.peers);
                        }
                    }
                    Err(error) => {
                        live.online = Some(false);
                        live.error = Some(error);
                    }
                }
                let live = this.peers.live.get(&id);
                let status_changed = live.is_some_and(|l| {
                    l.online != prev_online || l.active_transport != prev_transport
                });
                let error_changed = live.is_some_and(|l| l.error != prev_error);
                status_changed || (modal_open && (error_changed || peer_meta_changed))
            },
            cx,
        );
    }

    pub(super) fn set_peer_transport(
        &mut self,
        id: &str,
        mode: remote_client::PeerTransport,
        cx: &mut Context<Self>,
    ) {
        let Some(peer) = self.peers.peers.iter_mut().find(|p| p.id == id) else {
            return;
        };
        peer.transport = mode;
        let _ = remote_client::save_peers(&self.peers.peers);
        if let Some(live) = self.peers.live.get_mut(id) {
            live.online = None;
            live.error = None;
            live.active_transport = None;
        }
        self.peers.notice = Some(match mode {
            remote_client::PeerTransport::Auto => "Transporte: Auto (Wi-Fi con respaldo 4G).".into(),
            remote_client::PeerTransport::RelayOnly => "Transporte fijado en Solo 4G Relay. Probando conexión…".into(),
            remote_client::PeerTransport::LanOnly => "Transporte fijado en Solo Wi-Fi local.".into(),
        });
        let id = id.to_string();
        self.probe_peer(&id, cx);
        self.refresh_peer_state(&id, cx);
        cx.notify();
    }

    pub(super) fn refresh_peer_state(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(peer) = self.peers.peer(id).cloned() else {
            return;
        };
        if !self.peers.inflight.insert(format!("state:{id}")) {
            return;
        }
        let last_rev = self
            .peers
            .live
            .get(id)
            .and_then(|l| l.state.as_ref())
            .map(|s| s.rev);
        let id = id.to_string();
        self.peer_job(
            move || remote_client::state_if_changed_tracked(&peer, last_rev),
            move |this, result, _cx| {
                this.peers.inflight.remove(&format!("state:{id}"));
                let modal_open = this.active_modal == Some(ActiveModal::RemotePairing);
                let live = this.peers.live.entry(id.clone()).or_default();
                let prev_online = live.online;
                let prev_transport = live.active_transport;
                let prev_error = live.error.clone();
                let mut state_updated = false;
                match result {
                    Ok((None, via)) => {
                        live.online = Some(true);
                        live.error = None;
                        live.active_transport = Some(via);
                    }
                    Ok((Some(state), via)) => {
                        live.online = Some(true);
                        live.error = None;
                        live.active_transport = Some(via);
                        let viewing = this.peers.tab == EquiposTab::Peer(id.clone());
                        if viewing && this.peers.thread.is_none() && !this.peers.new_chat {
                            this.peers.thread = state
                                .active
                                .clone()
                                .filter(|a| state.threads.iter().any(|t| &t.id == a))
                                .or_else(|| state.threads.first().map(|t| t.id.clone()));
                            this.peers.transcript_scroll.scroll_to_bottom();
                        }
                        if viewing && this.peers.project.is_none() {
                            this.peers.project = state.project_list().first().map(|p| {
                                if p.path.is_empty() {
                                    p.name.clone()
                                } else {
                                    p.path.clone()
                                }
                            });
                        }
                        live.state = Some(state);
                        state_updated = true;
                    }
                    Err(error) => {
                        live.online = Some(false);
                        live.error = Some(error);
                    }
                }
                let live = this.peers.live.get(&id);
                let status_changed = live.is_some_and(|l| {
                    l.online != prev_online || l.active_transport != prev_transport
                });
                let error_changed = live.is_some_and(|l| l.error != prev_error);
                status_changed || (modal_open && (state_updated || error_changed))
            },
            cx,
        );
    }

    pub(super) fn pair_peer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let origin = self.peers.origin_input.read(cx).value().to_string();
        let otp = self.peers.otp_input.read(cx).value().to_string();
        let label = self.peers.label_input.read(cx).value().to_string();
        let Some(origin) = remote_client::normalize_origin(&origin) else {
            self.peers.notice = Some(
                crate::i18n::t("Use a local Wi-Fi IP address (http://192.168.1.50:47823) or an HTTPS relay (https://...workers.dev/n/...).", "La dirección debe ser IP Wi-Fi local (http://192.168.1.50:47823) o Relay HTTPS (https://...workers.dev/n/...).").into(),
            );
            cx.notify();
            return;
        };
        if remote_client::normalize_otp(&otp).is_none() {
            self.peers.notice = Some(crate::i18n::t("The code must contain 8 digits.", "El código debe tener 8 dígitos.").into());
            cx.notify();
            return;
        }
        self.peers.busy = true;
        self.peers.notice = Some(crate::i18n::t("Pairing…", "Emparejando…").into());
        self.peers
            .otp_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.peer_job(
            move || remote_client::pair(&origin, &otp, &label),
            |this, result, cx| {
                this.peers.busy = false;
                match result {
                    Ok(peer) => {
                        let id = peer.id.clone();
                        let trusted = peer.trusted;
                        this.peers.peers.retain(|p| p.origin != peer.origin);
                        this.peers.peers.push(peer);
                        this.peers.notice = Some(match remote_client::save_peers(&this.peers.peers) {
                            Ok(()) if trusted => crate::i18n::t("Paired as a trusted device. You can choose permissions.", "Emparejado como equipo de confianza: puedes elegir permisos.").into(),
                            Ok(()) => crate::i18n::t("Paired with read-only access. To choose permissions, enable Trusted device on the other computer and pair again.", "Emparejado (solo lectura). Para elegir permisos, empareja con «Equipo de confianza: Sí» en el otro equipo.").into(),
                            Err(error) => crate::i18n::format_text!("Paired, but could not save the device. {error}", "Emparejado, pero no se pudo guardar: {error}"),
                        });
                        this.open_equipos(EquiposTab::Peer(id), cx);
                    }
                    Err(error) => this.peers.notice = Some(error),
                }
                true
            },
            cx,
        );
    }

    pub(super) fn forget_peer(&mut self, id: &str, cx: &mut Context<Self>) {
        self.peers.peers.retain(|p| p.id != id);
        self.peers.live.remove(id);
        self.peers.notice = Some(match remote_client::save_peers(&self.peers.peers) {
            Ok(()) => crate::i18n::t("Device removed from the list. Use Revoke devices on that computer to invalidate its token.", "Equipo quitado de la lista. Para invalidar su token, usa «Revocar dispositivos» en ese equipo.").into(),
            Err(error) => error,
        });
        self.peers.tab = EquiposTab::Local;
        cx.notify();
    }

    pub(super) fn send_peer_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let EquiposTab::Peer(id) = self.peers.tab.clone() else {
            return;
        };
        let Some(peer) = self.peers.peer(&id).cloned() else {
            return;
        };
        let text = self.peers.prompt_input.read(cx).value().trim().to_string();
        if text.is_empty() {
            return;
        }
        let (thread, project) = match (&self.peers.thread, self.peers.new_chat) {
            (Some(thread), false) => match AgentId::from_uuid_str(thread) {
                Some(id) => (id, None),
                None => return,
            },
            _ => {
                let Some(project) = self.peers.project.clone() else {
                    self.peers.notice = Some(crate::i18n::t("Choose a project on the remote computer for the new chat.", "Elige el proyecto del equipo remoto para el chat nuevo.").into());
                    cx.notify();
                    return;
                };
                (AgentId::new(), Some(project))
            }
        };
        let profile = peer.trusted.then_some(self.peers.profile);
        self.peers.busy = true;
        self.peers.notice = Some(crate::i18n::t("Sending…", "Enviando…").into());
        self.peers
            .prompt_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        let restore = text.clone();
        self.peer_job(
            move || remote_client::send_prompt(&peer, thread, &text, project.as_deref(), profile),
            move |this, result, cx| {
                this.peers.busy = false;
                match result {
                    Ok(_) => {
                        this.peers.thread = Some(thread.to_string());
                        this.peers.new_chat = false;
                        this.peers.notice = Some(
                            crate::i18n::t("Sent. The remote computer will run it when the chat is free.", "Enviado. El equipo remoto lo ejecutará en cuanto el chat esté libre.").into(),
                        );
                        this.refresh_peer_state(&id, cx);
                    }
                    Err(error) => {
                        // Conserva el texto en el portapapeles al haberse limpiado el campo optimistamente.
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(restore));
                        this.peers.notice = Some(crate::i18n::format_text!("{error} (your text was copied to the clipboard)", "{error} (tu texto quedó copiado en el portapapeles)"));
                    }
                }
                true
            },
            cx,
        );
    }

    pub(super) fn sync_peer_chats(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(peer) = self.peers.peer(id).cloned() else {
            return;
        };
        let local_threads = self.build_workspace_snapshot().threads;
        self.peers.notice = Some(crate::i18n::format_text!("Syncing chats with {}…", "Sincronizando chats con {}…", peer.label));
        cx.notify();
        self.peer_job(
            move || {
                let pushed = remote_client::push_sync(&peer, &local_threads);
                let pulled = remote_client::pull_sync(&peer);
                (peer.label, pushed, pulled)
            },
            |this, (label, pushed, pulled), cx| {
                match pulled {
                    Ok(incoming) => {
                        let report = this.merge_saved_threads_into_ui(incoming, cx);
                        let push_note = match pushed {
                            Ok(n) => crate::i18n::format_text!("copied {n} chats to {label}", "espejados {n} chats hacia {label}"),
                            Err(_) => crate::i18n::format_text!("received chats from {label}", "pull OK desde {label}"),
                        };
                        this.peers.notice = Some(crate::i18n::format_text!(
                            "Sync complete ({push_note}) · {} new chats, {} updated (+{} turns).",
                            "Sync listo ({push_note}): +{} chat(s) nuevos, {} actualizados (+{} turnos).",
                            report.added_threads, report.updated_threads, report.added_turns
                        ));
                    }
                    Err(err) => {
                        this.peers.notice = Some(crate::i18n::format_text!("Could not sync with {label}. {err}", "Error sincronizando con {label}: {err}"));
                    }
                }
                true
            },
            cx,
        );
    }

    pub(super) fn stop_peer_thread(&mut self, cx: &mut Context<Self>) {
        let EquiposTab::Peer(id) = self.peers.tab.clone() else {
            return;
        };
        let (Some(peer), Some(thread)) = (self.peers.peer(&id).cloned(), self.peers.thread.clone())
        else {
            return;
        };
        self.peers.notice = Some(crate::i18n::t("Stopping…", "Deteniendo…").into());
        self.peer_job(
            move || remote_client::stop(&peer, &thread),
            move |this, result, cx| {
                this.peers.notice = Some(match result {
                    Ok(()) => crate::i18n::t("Stop request sent.", "Parada enviada.").into(),
                    Err(error) => error,
                });
                this.refresh_peer_state(&id, cx);
                true
            },
            cx,
        );
    }
}
