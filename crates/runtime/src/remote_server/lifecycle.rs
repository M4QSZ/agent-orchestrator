//! Ciclo de vida del servidor `Remote`, gestión de dispositivos emparejados, enlaces PC-a-PC y cola de acciones.

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{IpAddr, TcpListener};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::Mac;
use hyper::body::Bytes;
use hyper_util::rt::{TokioIo, TokioTimer};
use orchestrator_core::AgentId;
use serde_json::Value;

use super::lan::{
    ensure_lan_firewall_best_effort, lan_bind_enabled, spawn_lan_discovery_responder,
};
use super::security::{audit, ct_eq, fnv1a_bytes, is_allowed_remote_ip, mac, redact_json_secrets};
use super::types::{
    Action, DESKTOP_CLIENT, Device, PORT, PairedDevice, Pairing, PendingPeerLink, Prompt, Remote,
    RemoteEventEnvelope, State, load, store,
};

struct CachedAttachmentRoots {
    snapshot: Weak<Bytes>,
    rev: u64,
    snapshot_hash: u64,
    roots: Arc<Vec<PathBuf>>,
    files: Arc<Vec<PathBuf>>,
}

static ATTACHMENT_ROOTS_CACHE: OnceLock<Mutex<Vec<CachedAttachmentRoots>>> = OnceLock::new();

/// Extracts deduplicated project/thread root directories AND exact snapshot-referenced
/// attachment file paths allowed for `/v1/attachment` directly from a snapshot JSON value.
pub(super) fn extract_attachment_allowlist_from_value(snap_val: &Value) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut seen_roots = HashSet::new();
    let mut roots = Vec::new();
    let mut seen_files = HashSet::new();
    let mut files = Vec::new();
    for key in ["projects", "threads"] {
        if let Some(arr) = snap_val.get(key).and_then(Value::as_array) {
            for item in arr {
                if let Some(pp) = item
                    .get("path")
                    .or_else(|| item.get("project_path"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    && seen_roots.insert(pp.to_string())
                {
                    roots.push(PathBuf::from(pp));
                }
                if key == "threads"
                    && let Some(turns) = item.get("turns").and_then(Value::as_array)
                {
                    for turn in turns {
                        if let Some(atts) = turn.get("attachments").and_then(Value::as_array) {
                            for att in atts {
                                if let Some(raw) = att.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                                    let clean = crate::attachments::strip_file_uri(raw);
                                    if !clean.is_empty() && seen_files.insert(clean.clone()) {
                                        files.push(PathBuf::from(clean));
                                    }
                                }
                            }
                        }
                        if let Some(att_files) = turn.get("attachment_files").and_then(Value::as_array) {
                            for af in att_files {
                                if let Some(raw) = af.get("path").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                                    let clean = crate::attachments::strip_file_uri(raw);
                                    if !clean.is_empty() && seen_files.insert(clean.clone()) {
                                        files.push(PathBuf::from(clean));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    (roots, files)
}

pub(super) fn cache_attachment_allowlist(
    snapshot: &Arc<Bytes>,
    rev: u64,
    snapshot_hash: u64,
    roots: Vec<PathBuf>,
    files: Vec<PathBuf>,
) -> (Arc<Vec<PathBuf>>, Arc<Vec<PathBuf>>) {
    let arc_roots = Arc::new(roots);
    let arc_files = Arc::new(files);
    let cache = ATTACHMENT_ROOTS_CACHE.get_or_init(|| Mutex::new(Vec::new()));
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    let weak = Arc::downgrade(snapshot);
    guard.retain(|entry| entry.snapshot.strong_count() > 0 && !Weak::ptr_eq(&entry.snapshot, &weak));
    if guard.len() >= 16 {
        guard.remove(0);
    }
    guard.push(CachedAttachmentRoots {
        snapshot: weak,
        rev,
        snapshot_hash,
        roots: Arc::clone(&arc_roots),
        files: Arc::clone(&arc_files),
    });
    (arc_roots, arc_files)
}

pub(super) fn lookup_cached_attachment_allowlist(
    snapshot: &Arc<Bytes>,
    rev: u64,
    snapshot_hash: u64,
) -> Option<(Arc<Vec<PathBuf>>, Arc<Vec<PathBuf>>)> {
    let cache = ATTACHMENT_ROOTS_CACHE.get_or_init(|| Mutex::new(Vec::new()));
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    let weak = Arc::downgrade(snapshot);
    guard.retain(|entry| entry.snapshot.strong_count() > 0);
    guard
        .iter()
        .find(|entry| {
            entry.rev == rev
                && entry.snapshot_hash == snapshot_hash
                && Weak::ptr_eq(&entry.snapshot, &weak)
        })
        .map(|entry| (Arc::clone(&entry.roots), Arc::clone(&entry.files)))
}

/// Configures HTTP/1.1 connection policy per peer:
/// - Loopback peers (local relay tunnel `ureq` pool & local clients): keep-alive enabled
///   with a bounded 30s connection window + graceful shutdown to eliminate `TIME_WAIT` socket churn.
/// - Non-loopback LAN peers: keep-alive disabled with a 12s cap so idle devices cannot pin slots.
pub(super) fn http1_builder_for_peer(
    peer_ip: IpAddr,
) -> (hyper::server::conn::http1::Builder, Duration) {
    let mut builder = hyper::server::conn::http1::Builder::new();
    builder
        .timer(TokioTimer::new())
        .header_read_timeout(Duration::from_secs(5));
    if peer_ip.is_loopback() {
        builder.keep_alive(true);
        (builder, Duration::from_secs(30))
    } else {
        builder.keep_alive(false);
        (builder, Duration::from_secs(18))
    }
}

impl Remote {
    /// Arranca el servidor HTTP remoto (LAN o loopback), el responder UDP y los puentes de relay.
    pub fn start() -> Result<Self, String> {
        let lan = lan_bind_enabled();
        crate::p2p_iroh::start_embedded_relay(PORT);
        crate::relay_bridge::start_tunnel_if_configured(PORT);
        let listener = if lan {
            ensure_lan_firewall_best_effort();
            spawn_lan_discovery_responder();
            TcpListener::bind((std::net::Ipv4Addr::UNSPECIFIED, PORT))
                .or_else(|_| TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, PORT)))
                .map_err(|e| e.to_string())?
        } else {
            TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, PORT))
                .map_err(|e| e.to_string())?
        };
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let secret = match load::<Vec<u8>>("remote_key.json").filter(|key| key.len() == 32) {
            Some(key) => key,
            None => {
                let key = [AgentId::new().0.into_bytes(), AgentId::new().0.into_bytes()].concat();
                store("remote_key.json", &key)?;
                key
            }
        };
        let (action_wake_tx, action_wake_rx) = flume::bounded(1);
        let initial_actions: VecDeque<Action> = load::<VecDeque<Prompt>>("remote_inbox.json")
            .unwrap_or_default()
            .into_iter()
            .map(Action::Prompt)
            .collect();
        if !initial_actions.is_empty() {
            let _ = action_wake_tx.try_send(());
        }
        let remote = Self(Arc::new(Mutex::new(State {
            secret,
            pairing: None,
            previous_pairing: None,
            failed_pairs_by_ip: HashMap::new(),
            devices: load("remote_devices.json").unwrap_or_default(),
            peer_links: Vec::new(),
            actions: initial_actions,
            device_requests: VecDeque::new(),
            device_responses: VecDeque::new(),
            snapshot: Arc::new(Bytes::from_static(b"{\"rev\":0}")),
            snapshot_hash: 0,
            rev: 0,
            event_seq: 0,
            event_log: VecDeque::new(),
            event_notify: Arc::new(tokio::sync::Notify::new()),
            action_wake_tx,
            action_wake_rx,
            recent: load("remote_receipts.json").unwrap_or_default(),
            mesh_replay: crate::mesh_crypto::ReplayCache::default(),
            wallpaper_path: None,
        })));
        let server = remote.clone();
        std::thread::Builder::new()
            .name("cockpit-remote".into())
            .spawn(move || {
                if let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    runtime.block_on(server.serve(listener));
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(remote)
    }

    async fn serve(self, listener: TcpListener) {
        const MAX_CONNS_PER_LAN_IP: usize = 6;
        struct PerIpConnGuard {
            ip: IpAddr,
            counts: Arc<Mutex<HashMap<IpAddr, usize>>>,
        }
        impl Drop for PerIpConnGuard {
            fn drop(&mut self) {
                let mut map = self
                    .counts
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if let Some(c) = map.get_mut(&self.ip) {
                    if *c <= 1 {
                        map.remove(&self.ip);
                    } else {
                        *c -= 1;
                    }
                }
            }
        }

        let Ok(listener) = tokio::net::TcpListener::from_std(listener) else {
            return;
        };
        let limit = Arc::new(tokio::sync::Semaphore::new(16));
        let per_ip_conns: Arc<Mutex<HashMap<IpAddr, usize>>> =
            Arc::new(Mutex::new(HashMap::new()));
        while let Ok((stream, peer_addr)) = listener.accept().await {
            let peer_ip = peer_addr.ip();
            if !is_allowed_remote_ip(peer_ip) {
                audit(None, "blocked_public_ip", None);
                continue;
            }
            let ip_guard = if !peer_ip.is_loopback() {
                let mut map = per_ip_conns
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let count = map.entry(peer_ip).or_insert(0);
                if *count >= MAX_CONNS_PER_LAN_IP {
                    audit(None, "per_ip_conn_limit", None);
                    continue;
                }
                *count += 1;
                Some(PerIpConnGuard {
                    ip: peer_ip,
                    counts: Arc::clone(&per_ip_conns),
                })
            } else {
                None
            };
            let Ok(permit) = limit.clone().try_acquire_owned() else {
                drop(ip_guard);
                continue;
            };
            let remote = self.clone();
            tokio::spawn(async move {
                let _permit = permit;
                let _ip_guard = ip_guard;
                let service = hyper::service::service_fn(move |request| {
                    let remote = remote.clone();
                    async move { Ok::<_, std::convert::Infallible>(remote.route(request, peer_ip).await) }
                });
                let (builder, conn_timeout) = http1_builder_for_peer(peer_ip);
                let conn = builder.serve_connection(TokioIo::new(stream), service);
                tokio::pin!(conn);
                if tokio::time::timeout(conn_timeout, conn.as_mut()).await.is_err() {
                    conn.as_mut().graceful_shutdown();
                    let _ = tokio::time::timeout(Duration::from_secs(2), conn).await;
                }
            });
        }
    }

    /// Genera un código OTP de 8 dígitos en modo seguro (`SafeReadOnly`).
    pub fn pairing_code(&self) -> String {
        self.pairing_code_with(false)
    }

    /// Genera un código OTP de 8 dígitos permitiendo marcar el dispositivo como confiable (`trusted`).
    pub fn pairing_code_with(&self, trusted: bool) -> String {
        let otp = format!("{:08}", (AgentId::new().0.as_u128() % 100_000_000) as u32);
        let now = Instant::now();
        let mut state = self.lock_state();
        if let Some(mut prev) = state.pairing.take()
            && prev.until > now
            && prev.attempts < 5
        {
            let grace = now + Duration::from_secs(30);
            if prev.until > grace {
                prev.until = grace;
            }
            state.previous_pairing = Some(prev);
        }
        state.pairing = Some(Pairing {
            otp: otp.clone(),
            until: now + Duration::from_secs(120),
            attempts: 0,
            trusted,
        });
        otp
    }

    /// Lista los dispositivos emparejados cuya sesión aún no caduca.
    pub fn devices(&self) -> Vec<PairedDevice> {
        let now = chrono::Utc::now().timestamp();
        self.lock_state()
            .devices
            .iter()
            .filter(|d| d.expires_at > now)
            .map(|d| PairedDevice {
                id: d.id,
                label: d.label.clone(),
                desktop: d.client == DESKTOP_CLIENT,
                trusted: d.trusted,
                expires_at: d.expires_at,
            })
            .collect()
    }

    /// Concede o revoca confianza a un dispositivo emparejado.
    pub fn set_device_trusted(&self, id: AgentId, trusted: bool) -> Result<(), String> {
        let mut state = self.lock_state();
        let Some(dev) = state.devices.iter_mut().find(|d| d.id == id) else {
            return Err("Dispositivo no encontrado.".into());
        };
        dev.trusted = trusted;
        let snapshot = state.devices.clone();
        store("remote_devices.json", &snapshot)?;
        audit(Some(id), if trusted { "trust_granted" } else { "trust_revoked" }, None);
        Ok(())
    }

    /// Elimina un único dispositivo emparejado; su token deja de valer al instante.
    pub fn remove_device(&self, id: AgentId) -> Result<(), String> {
        let mut state = self.lock_state();
        let mut remaining = state.devices.clone();
        remaining.retain(|d| d.id != id);
        if remaining.len() == state.devices.len() {
            return Err("Dispositivo no encontrado.".into());
        }
        store("remote_devices.json", &remaining)?;
        state.devices = remaining;
        let dev_str = id.to_string();
        let mut regs: Vec<serde_json::Value> =
            super::types::load("remote_push_tokens.json").unwrap_or_default();
        let before = regs.len();
        regs.retain(|r| r.get("device_id").and_then(serde_json::Value::as_str) != Some(dev_str.as_str()));
        if regs.len() != before {
            store("remote_push_tokens.json", &regs)?;
        }
        audit(Some(id), "device_removed", None);
        Ok(())
    }

    /// Devuelve las solicitudes pendientes de enlace PC-a-PC no expiradas.
    pub fn pending_peer_links(&self) -> Vec<PendingPeerLink> {
        let now = Instant::now();
        let mut state = self.lock_state();
        state.peer_links.retain(|l| l.until > now);
        state.peer_links.clone()
    }

    /// Rechaza y descarta una solicitud pendiente de enlace PC-a-PC.
    pub fn reject_peer_link(&self, secret: &str) {
        let mut state = self.lock_state();
        state.peer_links.retain(|l| !ct_eq(&l.secret, secret));
    }

    /// Acepta localmente un enlace PC-a-PC y contacta `/v1/peer-link/exchange` del equipo remoto.
    pub fn accept_peer_link(
        &self,
        secret: &str,
        my_origin: String,
        my_host: String,
    ) -> Result<String, String> {
        let (peer_url, peer_host, trusted, my_token, dev_id, expires_at) = {
            let now = Instant::now();
            let mut state = self.lock_state();
            state.peer_links.retain(|l| l.until > now);
            let Some(link) = state.peer_links.iter_mut().find(|l| ct_eq(&l.secret, secret)) else {
                return Err("La solicitud caducó o ya fue procesada.".into());
            };
            link.accepted = true;
            let token = URL_SAFE_NO_PAD
                .encode([AgentId::new().0.into_bytes(), AgentId::new().0.into_bytes()].concat());
            let dev_id = AgentId::new();
            let expires_at = chrono::Utc::now().timestamp() + 30 * 86_400;
            (
                link.peer_url.clone(),
                link.peer_host.clone(),
                link.trusted,
                token,
                dev_id,
                expires_at,
            )
        };

        match crate::remote_client::exchange_peer_link(
            &peer_url,
            secret,
            &my_origin,
            &my_host,
            &my_token,
        ) {
            Ok(Some((remote_token, remote_host, remote_trusted, remote_exp, remote_relay))) => {
                {
                    let mut state = self.lock_state();
                    let sig = URL_SAFE_NO_PAD
                        .encode(mac(&state.secret, &my_token).finalize().into_bytes());
                    state.devices.push(Device {
                        id: dev_id,
                        label: remote_host.clone(),
                        signature: sig,
                        expires_at,
                        client: DESKTOP_CLIENT.into(),
                        trusted,
                        mesh_key_enc: String::new(),
                    });
                    let _ = store("remote_devices.json", &state.devices);
                    state.peer_links.retain(|l| !ct_eq(&l.secret, secret));
                }
                let peer = crate::remote_client::Peer {
                    id: AgentId::new().to_string(),
                    label: remote_host.clone(),
                    origin: peer_url,
                    relay_origin: remote_relay,
                    token: remote_token,
                    trusted: remote_trusted,
                    expires_at: remote_exp,
                    transport: crate::remote_client::PeerTransport::Auto,
                };
                crate::remote_client::upsert_peer(peer)?;
                audit(Some(dev_id), "peer_link_completed", None);
                Ok(format!("Conectado con {remote_host}."))
            }
            Ok(None) => Ok(format!(
                "Aceptado · esperando que {peer_host} también pulse Aceptar…"
            )),
            Err(e) => Err(e),
        }
    }

    /// Revoca todos los dispositivos emparejados y descarta cualquier OTP activo.
    pub fn revoke_all(&self) -> Result<(), String> {
        let mut state = self.lock_state();
        store("remote_devices.json", &Vec::<Device>::new())?;
        let _ = store("remote_push_tokens.json", &Vec::<Value>::new());
        state.devices.clear();
        state.pairing = None;
        state.previous_pairing = None;
        audit(None, "revoke_all", None);
        Ok(())
    }

    /// Indica si hay dispositivos activos o un emparejamiento abierto que requiera publicar estado.
    pub fn should_publish_snapshot(&self) -> bool {
        let now = chrono::Utc::now().timestamp();
        let state = self.lock_state();
        state.devices.iter().any(|d| d.expires_at > now) || state.pairing.is_some()
    }

    /// Actualiza la ruta del fondo de pantalla activo en Desktop para sincronizarlo vía `/v1/wallpaper`.
    pub fn set_wallpaper_path(&self, path: Option<std::path::PathBuf>) {
        self.lock_state().wallpaper_path = path;
    }

    /// Publica un nuevo snapshot JSON (redactando secretos) solo si su contenido cambió.
    pub fn publish(&self, mut data: Value) {
        redact_json_secrets(&mut data);
        let Ok(raw_bytes) = serde_json::to_vec(&data) else {
            return;
        };
        let hash = fnv1a_bytes(&raw_bytes);
        let mut state = self.lock_state();
        if state.snapshot_hash == hash && state.rev > 0 {
            return;
        }
        state.rev = state.rev.saturating_add(1);
        state.snapshot_hash = hash;
        let rev = state.rev;
        let serialized = if raw_bytes == b"{}" {
            format!("{{\"rev\":{rev}}}").into_bytes()
        } else if raw_bytes.ends_with(b"}") && raw_bytes.len() >= 2 {
            let mut out = Vec::with_capacity(raw_bytes.len() + 24);
            out.extend_from_slice(&raw_bytes[..raw_bytes.len() - 1]);
            out.extend_from_slice(format!(",\"rev\":{rev}}}").as_bytes());
            out
        } else {
            raw_bytes
        };
        let snapshot = Arc::new(Bytes::from(serialized));
        state.snapshot = Arc::clone(&snapshot);
        const MAX_EVENTS: usize = 512;
        state.event_seq = state.event_seq.saturating_add(1);
        let seq = state.event_seq;
        state.event_log.push_back(RemoteEventEnvelope {
            seq,
            ts: chrono::Utc::now().timestamp(),
            kind: "state_rev".into(),
            thread_id: None,
            payload: serde_json::json!({ "rev": rev }),
        });
        while state.event_log.len() > MAX_EVENTS {
            state.event_log.pop_front();
        }
        let notify = Arc::clone(&state.event_notify);
        drop(state);
        notify.notify_waiters();
        // Pre-index allowed attachment roots and exact snapshot image paths from the
        // already-parsed JSON Value so `/v1/attachment` never re-parses on every request.
        let (roots, files) = extract_attachment_allowlist_from_value(&data);
        let _ = cache_attachment_allowlist(&snapshot, rev, hash, roots, files);
    }

    /// Registra un evento incremental con `seq` monotónico en el bus remoto.
    pub fn push_event(&self, kind: &str, thread_id: Option<&str>, payload: Value) -> u64 {
        const MAX_EVENTS: usize = 512;
        let mut state = self.lock_state();
        state.event_seq = state.event_seq.saturating_add(1);
        let seq = state.event_seq;
        state.event_log.push_back(RemoteEventEnvelope {
            seq,
            ts: chrono::Utc::now().timestamp(),
            kind: kind.to_string(),
            thread_id: thread_id.map(str::to_owned),
            payload,
        });
        while state.event_log.len() > MAX_EVENTS {
            state.event_log.pop_front();
        }
        let notify = Arc::clone(&state.event_notify);
        drop(state);
        notify.notify_waiters();
        seq
    }

    /// Devuelve `(latest_seq, rev, resync_required, events)` posteriores a `since_seq`.
    pub fn events_since(
        &self,
        since_seq: u64,
        limit: usize,
    ) -> (u64, u64, bool, Vec<RemoteEventEnvelope>) {
        let state = self.lock_state();
        let latest_seq = state.event_seq;
        let rev = state.rev;
        let resync_required = since_seq > 0
            && state
                .event_log
                .front()
                .is_some_and(|first| first.seq > since_seq.saturating_add(1));
        let cap = limit.clamp(1, 256);
        let events = state
            .event_log
            .iter()
            .filter(|ev| ev.seq > since_seq)
            .take(cap)
            .cloned()
            .collect();
        (latest_seq, rev, resync_required, events)
    }

    /// Devuelve un receptor clonable que despierta al hilo UI al llegar cualquier acción remota.
    pub fn action_wakeup_rx(&self) -> flume::Receiver<()> {
        self.lock_state().action_wake_rx.clone()
    }

    /// Devuelve el número de revisión actual del snapshot publicado.
    pub fn current_rev(&self) -> u64 {
        self.lock_state().rev
    }

    /// Extrae la siguiente acción elegible sin bloquear por hilos ocupados en `deferred`.
    pub fn next(&self, deferred: &HashSet<AgentId>) -> Option<Action> {
        let mut state = self.lock_state();
        loop {
            let action = next_action(&mut state.actions, deferred)?;
            if let Action::Assistant { device, respond, .. } = &action {
                // The device may have been unpaired while the host was busy.
                if respond.is_closed() || !state.devices.iter().any(|d| d.id == *device
                    && d.trusted && d.expires_at > chrono::Utc::now().timestamp()) { continue; }
            }
            return Some(action);
        }
    }

    /// Cuenta cuántos prompts remotos esperan por cada hilo.
    pub fn pending_counts(&self) -> HashMap<AgentId, usize> {
        let state = self.lock_state();
        let mut counts = HashMap::new();
        for action in &state.actions {
            if let Action::Prompt(prompt) = action {
                *counts.entry(prompt.thread).or_default() += 1;
            }
        }
        counts
    }

    /// Confirma la recepción de un prompt remoto para deduplicarlo y retirarlo de la bandeja.
    pub fn acknowledge(&self, id: AgentId) -> Result<(), String> {
        let mut state = self.lock_state();
        if !state.recent.contains(&id) {
            state.recent.push_back(id);
        }
        if state.recent.len() > 4096 {
            state.recent.pop_front();
        }
        store("remote_receipts.json", &state.recent)?;
        let pending = state
            .actions
            .iter()
            .filter_map(|action| match action {
                Action::Prompt(p) if p.id != id => Some(p),
                _ => None,
            })
            .collect::<Vec<_>>();
        store("remote_inbox.json", &pending)?;
        state
            .actions
            .retain(|action| !matches!(action, Action::Prompt(p) if p.id == id));
        Ok(())
    }
}

pub(super) fn next_action(actions: &mut VecDeque<Action>, deferred: &HashSet<AgentId>) -> Option<Action> {
    if matches!(
        actions.front(),
        Some(
            Action::Stop(_)
                | Action::Steer { .. }
                | Action::Assistant { .. }
                | Action::ThreadConfig { .. }
        )
    ) {
        return actions.pop_front();
    }
    actions
        .iter()
        .find_map(|action| match action {
            Action::Prompt(p) if !deferred.contains(&p.thread) => Some(Action::Prompt(p.clone())),
            _ => None,
        })
}
