//! Orquestador principal de estado, perfiles `.conf` y monitor periódico de Proton VPN.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use flume::Sender;
use orchestrator_core::{
    RuntimeEvent, VpnConnectionState, VpnEvent, VpnIsolationMode, VpnTunnelInfo,
};
use tokio::sync::{Mutex, Notify, RwLock};
use tracing::{debug, info, warn};
use wgproxyrs::config::Config as WgConfig;

/// Adaptive VPN polling interval when disconnected, unconfigured, or idle.
pub const VPN_POLL_IDLE_INTERVAL: Duration = Duration::from_secs(45);
/// Adaptive VPN polling interval when connected or transitioning state.
pub const VPN_POLL_ACTIVE_INTERVAL: Duration = Duration::from_secs(12);
/// Minimum interval between background TCP latency probes while connected.
pub const VPN_LATENCY_PROBE_INTERVAL: Duration = Duration::from_secs(60);
/// Bucket size (and hysteresis delta) for suppressing minor `latency_ms` UI jitter.
pub const VPN_LATENCY_BUCKET_MS: u32 = 25;

pub(crate) fn adaptive_poll_interval(info: &VpnTunnelInfo) -> Duration {
    match info.state {
        VpnConnectionState::Connected
        | VpnConnectionState::Connecting
        | VpnConnectionState::Disconnecting => VPN_POLL_ACTIVE_INTERVAL,
        VpnConnectionState::Unknown
        | VpnConnectionState::NotInstalled
        | VpnConnectionState::Disconnected
        | VpnConnectionState::Error => VPN_POLL_IDLE_INTERVAL,
    }
}

pub(crate) fn should_probe_latency(
    last_probe_at: Option<Instant>,
    now: Instant,
    force: bool,
) -> bool {
    if force {
        return true;
    }
    match last_probe_at {
        None => true,
        Some(prev) => now.saturating_duration_since(prev) >= VPN_LATENCY_PROBE_INTERVAL,
    }
}

pub(crate) fn latency_changed_significantly(prev: Option<u32>, curr: Option<u32>) -> bool {
    match (prev, curr) {
        (None, None) => false,
        (Some(_), None) | (None, Some(_)) => true,
        (Some(a), Some(b)) => {
            let bucket_a = a / VPN_LATENCY_BUCKET_MS;
            let bucket_b = b / VPN_LATENCY_BUCKET_MS;
            bucket_a != bucket_b && a.abs_diff(b) >= VPN_LATENCY_BUCKET_MS
        }
    }
}

pub(crate) fn vpn_status_changed(prev: &VpnTunnelInfo, current: &VpnTunnelInfo) -> bool {
    prev.state != current.state
        || prev.isolation_mode != current.isolation_mode
        || prev.proxy_url != current.proxy_url
        || prev.active_profile != current.active_profile
        || prev.adapter_name != current.adapter_name
        || prev.tunnel_ip != current.tunnel_ip
        || prev.service_status.available_profiles != current.service_status.available_profiles
        || prev.service_status.proton_app_installed != current.service_status.proton_app_installed
        || latency_changed_significantly(prev.latency_ms, current.latency_ms)
}

use super::embedded::{
    EmbeddedWgTunnel, ISOLATED_HTTP_BIND, extract_interface_address, sanitize_wg_conf_for_embedded,
    start_embedded_wg_tunnel,
};
use super::system::{
    build_status_hint, default_app_data_dir, detect_installation, ensure_dirs, pick_profile_path,
    probe_direct_tcp_latency_ms, probe_http_proxy_latency_ms, query_system_services,
    query_system_vpn_adapter,
};

/// Gestiona el túnel Proton VPN embebido (solo para agentes) y la detección del cliente de escritorio.
#[derive(Clone)]
pub struct ProtonVpnManager {
    profiles_dir: PathBuf,
    cached_state: Arc<RwLock<VpnTunnelInfo>>,
    active_tunnel: Arc<Mutex<Option<EmbeddedWgTunnel>>>,
    monitor_wakeup: Arc<Notify>,
    last_latency_probe: Arc<Mutex<Option<(Instant, Option<u32>)>>>,
    last_refresh_at: Arc<Mutex<Option<Instant>>>,
}

impl ProtonVpnManager {
    /// Crea el gestor inicializando la carpeta local `vpn-profiles/`.
    pub fn new() -> Self {
        let base_dir = default_app_data_dir();
        let profiles_dir = base_dir.join("vpn-profiles");
        ensure_dirs(&profiles_dir);

        Self {
            profiles_dir,
            cached_state: Arc::new(RwLock::new(VpnTunnelInfo::default())),
            active_tunnel: Arc::new(Mutex::new(None)),
            monitor_wakeup: Arc::new(Notify::new()),
            last_latency_probe: Arc::new(Mutex::new(None)),
            last_refresh_at: Arc::new(Mutex::new(None)),
        }
    }

    /// Wakes the adaptive VPN monitor immediately (e.g. after connect, disconnect, or manual refresh).
    pub fn notify_monitor(&self) {
        self.monitor_wakeup.notify_one();
    }

    pub fn profiles_dir(&self) -> &Path {
        &self.profiles_dir
    }

    pub fn shared_state(&self) -> Arc<RwLock<VpnTunnelInfo>> {
        self.cached_state.clone()
    }

    pub async fn cached_snapshot(&self) -> VpnTunnelInfo {
        self.cached_state.read().await.clone()
    }

    /// Valida e importa un archivo WireGuard `.conf` dentro de `vpn-profiles/`.
    pub async fn import_profile(&self, source_path: &Path) -> Result<String, String> {
        let raw = tokio::fs::read_to_string(source_path)
            .await
            .map_err(|e| format!("Failed reading `{}`: {e}", source_path.display()))?;
        let cleaned = sanitize_wg_conf_for_embedded(&raw);
        WgConfig::parse(&cleaned)
            .map_err(|e| format!("Invalid WireGuard .conf file: {e}"))?;

        let file_name = source_path
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| n.ends_with(".conf"))
            .map(|n| {
                let clean: String = n
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
                    .collect();
                if clean.ends_with(".conf") && clean.len() > ".conf".len() && !clean.starts_with('.')
                {
                    clean
                } else {
                    "proton-imported.conf".to_string()
                }
            })
            .unwrap_or_else(|| "proton-imported.conf".to_string());
        ensure_dirs(&self.profiles_dir);
        let dest = self.profiles_dir.join(&file_name);
        let dest_for_write = dest.clone();
        let raw_bytes = raw.into_bytes();
        tokio::task::spawn_blocking(move || {
            crate::workspace_state::atomic_write_bytes(&dest_for_write, &raw_bytes)
        })
        .await
        .map_err(|e| format!("Failed saving profile to `{}`: {e}", dest.display()))?
        .map_err(|e| format!("Failed saving profile to `{}`: {e}", dest.display()))?;

        let stem = dest
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("proton-imported")
            .to_string();
        Ok(stem)
    }

    /// Refresca el estado del túnel embebido, cliente instalado, adaptadores del SO y latencia.
    /// Una llamada explícita siempre actualiza la sonda de latencia si la VPN está conectada.
    pub async fn refresh_status(&self) -> VpnTunnelInfo {
        self.refresh_status_inner(true).await
    }

    async fn refresh_status_background(&self) -> VpnTunnelInfo {
        self.refresh_status_inner(false).await
    }

    async fn refresh_status_inner(&self, force_latency_probe: bool) -> VpnTunnelInfo {
        let mut service_status = detect_installation(&self.profiles_dir).await;
        let (proton_svc, wg_svc) = query_system_services().await;
        service_status.proton_service_running = proton_svc;
        service_status.wireguard_service_running = wg_svc;

        if let Some((isolation_mode, profile_name, tunnel_ip, proxy_url, handshake_up)) =
            self.check_active_tunnel().await
        {
            let state = if handshake_up {
                VpnConnectionState::Connected
            } else {
                VpnConnectionState::Connecting
            };

            let latency_ms = if state == VpnConnectionState::Connected
                && isolation_mode == VpnIsolationMode::AppScopedProxy
            {
                let cached = *self.last_latency_probe.lock().await;
                let now = Instant::now();
                if should_probe_latency(cached.map(|(t, _)| t), now, force_latency_probe) {
                    let measured = probe_http_proxy_latency_ms(ISOLATED_HTTP_BIND).await;
                    *self.last_latency_probe.lock().await = Some((Instant::now(), measured));
                    measured
                } else {
                    cached.and_then(|(_, ms)| ms)
                }
            } else {
                *self.last_latency_probe.lock().await = None;
                None
            };

            let info = VpnTunnelInfo {
                state,
                isolation_mode,
                proxy_url,
                active_profile: Some(profile_name.clone()),
                adapter_name: Some(isolation_mode.short_label().into()),
                tunnel_ip,
                server_label: Some(format!("Isolated: {profile_name}")),
                latency_ms,
                service_status,
                checked_at: Utc::now(),
                note: Some(if handshake_up {
                    "Built-in Rust WireGuard active for agents only; rest of device direct.".into()
                } else {
                    "Completing WireGuard handshake with Proton peer…".into()
                }),
            };
            *self.cached_state.write().await = info.clone();
            *self.last_refresh_at.lock().await = Some(Instant::now());
            return info;
        }

        let adapter_snapshot = query_system_vpn_adapter().await;
        let state = if adapter_snapshot.is_some() || wg_svc {
            VpnConnectionState::Connected
        } else {
            VpnConnectionState::Disconnected
        };

        let isolation_mode = if state == VpnConnectionState::Connected {
            VpnIsolationMode::SystemWideOrManual
        } else {
            VpnIsolationMode::None
        };

        let latency_ms = if state == VpnConnectionState::Connected {
            let cached = *self.last_latency_probe.lock().await;
            let now = Instant::now();
            if should_probe_latency(cached.map(|(t, _)| t), now, force_latency_probe) {
                let measured = probe_direct_tcp_latency_ms().await;
                *self.last_latency_probe.lock().await = Some((Instant::now(), measured));
                measured
            } else {
                cached.and_then(|(_, ms)| ms)
            }
        } else {
            *self.last_latency_probe.lock().await = None;
            None
        };

        let (adapter_name, tunnel_ip) = match adapter_snapshot {
            Some((name, ip)) => (Some(name), ip),
            None => (None, None),
        };

        let server_label = if state == VpnConnectionState::Connected {
            Some(match &adapter_name {
                Some(n) => format!("Proton VPN ({n})"),
                None => "Proton VPN (System)".to_string(),
            })
        } else {
            None
        };

        let note = build_status_hint(state, &service_status);

        let info = VpnTunnelInfo {
            state,
            isolation_mode,
            proxy_url: None,
            active_profile: None,
            adapter_name,
            tunnel_ip,
            server_label,
            latency_ms,
            service_status,
            checked_at: Utc::now(),
            note,
        };

        *self.cached_state.write().await = info.clone();
        *self.last_refresh_at.lock().await = Some(Instant::now());
        info
    }

    async fn check_active_tunnel(
        &self,
    ) -> Option<(VpnIsolationMode, String, Option<String>, Option<String>, bool)> {
        let guard = self.active_tunnel.lock().await;
        let wg = guard.as_ref()?;
        Some((
            VpnIsolationMode::AppScopedProxy,
            wg.profile_name.clone(),
            wg.tunnel_ip.clone(),
            Some(wg.proxy_url.clone()),
            wg.engine.is_up(),
        ))
    }

    /// Escanea Descargas, Escritorio y Documentos (Windows/Linux/macOS) buscando un `.conf` válido.
    pub async fn scan_and_import_downloads(&self) -> Result<String, String> {
        let candidates = tokio::task::spawn_blocking(|| {
            let mut search_dirs = Vec::new();
            if let Some(home) = std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .map(PathBuf::from)
            {
                search_dirs.push(home.join("Downloads"));
                search_dirs.push(home.join("Desktop"));
                search_dirs.push(home.join("Documents"));
            }
            let mut candidates: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
            for dir in search_dirs {
                let Ok(rd) = std::fs::read_dir(&dir) else {
                    continue;
                };
                for entry in rd.flatten() {
                    let p = entry.path();
                    if p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| e.eq_ignore_ascii_case("conf"))
                    {
                        let mtime = p
                            .metadata()
                            .and_then(|m| m.modified())
                            .unwrap_or(std::time::UNIX_EPOCH);
                        candidates.push((mtime, p));
                    }
                }
            }
            candidates.sort_by(|a, b| b.0.cmp(&a.0));
            candidates
        })
        .await
        .unwrap_or_default();
        for (_, path) in candidates {
            if let Ok(name) = self.import_profile(&path).await {
                return Ok(name);
            }
        }
        Err("No se encontró ningún archivo .conf de WireGuard válido en Descargas, Escritorio o Documentos.".into())
    }

    /// Abre la aplicación de escritorio oficial de Proton VPN cuando el usuario lo solicita.
    pub async fn open_proton_desktop(&self) -> (bool, String) {
        let status = detect_installation(&self.profiles_dir).await;
        let Some(launcher) = status.proton_client_path else {
            return (
                false,
                "Proton VPN de escritorio no está instalado en este equipo.".into(),
            );
        };
        #[cfg(target_os = "macos")]
        let res = std::process::Command::new("open").arg(&launcher).spawn();
        #[cfg(not(target_os = "macos"))]
        let res = std::process::Command::new(&launcher).spawn();

        match res {
            Ok(_) => (
                true,
                "Abriendo Proton VPN de escritorio. Tip: para aislarlo solo a Cockpit usa un perfil .conf de WireGuard.".into(),
            ),
            Err(e) => (false, format!("No pude abrir Proton VPN: {e}")),
        }
    }

    /// Conecta el túnel WireGuard aislado únicamente para Cockpit y sus agentes.
    pub async fn connect(&self, server_or_country: Option<String>) -> (bool, String) {
        let profiles_dir = self.profiles_dir.clone();
        let filter = server_or_country.clone();
        let picked = tokio::task::spawn_blocking(move || {
            pick_profile_path(&profiles_dir, filter.as_deref())
        })
        .await
        .ok()
        .flatten();
        let Some(conf_path) = picked else {
            return (
                false,
                "Aún no tienes un perfil .conf de Proton. Descarga un .conf gratis de WireGuard en Descargas y pulsa 'Buscar .conf'.".into(),
            );
        };

        let profile_name = conf_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("proton")
            .to_string();

        let raw_conf = match tokio::fs::read_to_string(&conf_path).await {
            Ok(c) => c,
            Err(err) => return (false, format!("Failed reading `{}`: {err}", conf_path.display())),
        };
        let tunnel_ip = extract_interface_address(&raw_conf);
        let cleaned_conf = sanitize_wg_conf_for_embedded(&raw_conf);

        self.stop_active_tunnel().await;
        *self.last_latency_probe.lock().await = None;

        match start_embedded_wg_tunnel(&profile_name, tunnel_ip, &cleaned_conf).await {
            Ok(embedded) => {
                let engine = embedded.engine.clone();
                let proxy_url = embedded.proxy_url.clone();
                *self.active_tunnel.lock().await = Some(embedded);
                self.notify_monitor();

                let deadline = Instant::now() + Duration::from_secs(4);
                while Instant::now() < deadline {
                    if engine.is_up() {
                        info!(%profile_name, %proxy_url, "Embedded Rust WireGuard handshake UP");
                        return (
                            true,
                            format!(
                                "App-Only Proton VPN connected (`{profile_name}` -> {proxy_url}). Rest of device stays direct."
                            ),
                        );
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }

                (
                    true,
                    format!(
                        "Embedded WireGuard started for `{profile_name}` ({proxy_url}); completing handshake…"
                    ),
                )
            }
            Err(embedded_err) => {
                warn!(%embedded_err, "Embedded wgproxyrs startup failed");
                (
                    false,
                    format!("Failed starting embedded WireGuard tunnel `{profile_name}`: {embedded_err}"),
                )
            }
        }
    }

    /// Desconecta el túnel WireGuard embebido sin tocar la configuración de red del sistema.
    pub async fn disconnect(&self) -> (bool, String) {
        *self.last_latency_probe.lock().await = None;
        if self.stop_active_tunnel().await {
            self.notify_monitor();
            return (true, "Disconnected App-Only WireGuard tunnel.".into());
        }
        (false, "No app-managed VPN tunnel is currently running.".into())
    }

    async fn stop_active_tunnel(&self) -> bool {
        let mut guard = self.active_tunnel.lock().await;
        match guard.take() {
            Some(wg) => {
                tokio::task::spawn_blocking(move || wg.shutdown())
                    .await
                    .ok();
                true
            }
            None => false,
        }
    }

    /// Lanza un monitor adaptativo (45s en reposo/desconectado, 12s conectado, despertar
    /// inmediato ante comandos VPN) que emite `RuntimeEvent::Vpn` solo ante cambios reales.
    pub fn spawn_monitor(&self, event_tx: Sender<RuntimeEvent>) {
        let manager = self.clone();
        tokio::spawn(async move {
            let mut last_snapshot: Option<VpnTunnelInfo> =
                if manager.last_refresh_at.lock().await.is_some() {
                    Some(manager.cached_snapshot().await)
                } else {
                    let initial = manager.refresh_status_background().await;
                    let _ = event_tx.send(RuntimeEvent::Vpn(VpnEvent::StatusUpdated(
                        initial.clone(),
                    )));
                    Some(initial)
                };

            loop {
                let is_dormant = last_snapshot.as_ref().is_some_and(|info| {
                    matches!(
                        info.state,
                        VpnConnectionState::NotInstalled
                            | VpnConnectionState::Disconnected
                            | VpnConnectionState::Unknown
                    ) && !info.service_status.proton_app_installed
                        && info.service_status.available_profiles.is_empty()
                });
                let next_interval = if is_dormant {
                    Duration::from_secs(900)
                } else {
                    last_snapshot
                        .as_ref()
                        .map(adaptive_poll_interval)
                        .unwrap_or(VPN_POLL_IDLE_INTERVAL)
                };

                let woken = tokio::select! {
                    _ = tokio::time::sleep(next_interval) => false,
                    _ = manager.monitor_wakeup.notified() => true,
                };

                if woken {
                    // Explicit VpnConnect/VpnDisconnect/VpnRefresh commands refresh status first;
                    // resync our baseline and adaptive cadence without double-probing the OS.
                    let recently_refreshed = manager
                        .last_refresh_at
                        .lock()
                        .await
                        .is_some_and(|t| t.elapsed() < Duration::from_secs(1));
                    if recently_refreshed {
                        last_snapshot = Some(manager.cached_snapshot().await);
                        continue;
                    }
                }

                let current = manager.refresh_status_inner(woken).await;
                let changed = match &last_snapshot {
                    None => true,
                    Some(prev) => vpn_status_changed(prev, &current),
                };

                if changed {
                    debug!(
                        state = ?current.state,
                        isolation = ?current.isolation_mode,
                        "Emitting VPN status update"
                    );
                    let _ = event_tx.send(RuntimeEvent::Vpn(VpnEvent::StatusUpdated(
                        current.clone(),
                    )));
                    last_snapshot = Some(current);
                }
            }
        });
    }
}

impl Default for ProtonVpnManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[tokio::test]
    async fn import_profile_writes_restricted_permissions_and_connect_does_not_auto_import() {
        let dir = tempfile::tempdir().unwrap();
        let profiles_dir = dir.path().join("vpn-profiles");
        ensure_dirs(&profiles_dir);
        let mgr = ProtonVpnManager {
            profiles_dir: profiles_dir.clone(),
            cached_state: Arc::new(RwLock::new(VpnTunnelInfo::default())),
            active_tunnel: Arc::new(Mutex::new(None)),
            monitor_wakeup: Arc::new(Notify::new()),
            last_latency_probe: Arc::new(Mutex::new(None)),
            last_refresh_at: Arc::new(Mutex::new(None)),
        };

        // Empty profiles dir must NOT silently auto-import from Downloads on connect().
        let (ok, _) = mgr.connect(None).await;
        assert!(!ok);

        let src_conf = dir.path().join("nl-free.conf");
        std::fs::write(
            &src_conf,
            "[Interface]\nPrivateKey = AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=\nAddress = 10.2.0.2/32\nDNS = 10.2.0.1\n\n[Peer]\nPublicKey = ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8=\nEndpoint = 149.102.242.89:51820\nAllowedIPs = 0.0.0.0/0\n",
        )
        .unwrap();
        let stem = mgr.import_profile(&src_conf).await.unwrap();
        assert_eq!(stem, "nl-free");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir_mode = std::fs::metadata(&profiles_dir).unwrap().permissions().mode() & 0o777;
            assert_eq!(dir_mode, 0o700);
            let file_mode = std::fs::metadata(profiles_dir.join("nl-free.conf"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(file_mode, 0o600);
        }
    }

    #[test]
    fn adaptive_poll_interval_scales_by_connection_state() {
        let mut info = VpnTunnelInfo::default();
        info.state = VpnConnectionState::Disconnected;
        assert_eq!(adaptive_poll_interval(&info), VPN_POLL_IDLE_INTERVAL);
        info.state = VpnConnectionState::Unknown;
        assert_eq!(adaptive_poll_interval(&info), VPN_POLL_IDLE_INTERVAL);
        info.state = VpnConnectionState::NotInstalled;
        assert_eq!(adaptive_poll_interval(&info), VPN_POLL_IDLE_INTERVAL);
        info.state = VpnConnectionState::Error;
        assert_eq!(adaptive_poll_interval(&info), VPN_POLL_IDLE_INTERVAL);

        info.state = VpnConnectionState::Connected;
        assert_eq!(adaptive_poll_interval(&info), VPN_POLL_ACTIVE_INTERVAL);
        info.state = VpnConnectionState::Connecting;
        assert_eq!(adaptive_poll_interval(&info), VPN_POLL_ACTIVE_INTERVAL);
        info.state = VpnConnectionState::Disconnecting;
        assert_eq!(adaptive_poll_interval(&info), VPN_POLL_ACTIVE_INTERVAL);
    }

    #[test]
    fn vpn_status_change_detection_suppresses_latency_jitter() {
        let base = VpnTunnelInfo {
            state: VpnConnectionState::Connected,
            isolation_mode: VpnIsolationMode::AppScopedProxy,
            proxy_url: Some("http://127.0.0.1:18080".into()),
            active_profile: Some("nl-free".into()),
            adapter_name: Some("App-Only".into()),
            tunnel_ip: Some("10.2.0.2".into()),
            latency_ms: Some(40),
            ..Default::default()
        };

        // Identical snapshot -> no emit.
        assert!(!vpn_status_changed(&base, &base));

        // Minor latency jitter within bucket -> suppressed.
        let mut jitter = base.clone();
        jitter.latency_ms = Some(48);
        assert!(!vpn_status_changed(&base, &jitter));

        // Boundary jitter around a 25ms multiple (49 <-> 51) -> still suppressed because delta < 25ms.
        let mut b49 = base.clone();
        b49.latency_ms = Some(49);
        let mut b51 = base.clone();
        b51.latency_ms = Some(51);
        assert!(!vpn_status_changed(&b49, &b51));

        // Significant latency jump across buckets (>= 25ms) -> emitted.
        let mut degraded = base.clone();
        degraded.latency_ms = Some(85);
        assert!(vpn_status_changed(&base, &degraded));

        // Latency appearing/disappearing -> emitted.
        let mut no_lat = base.clone();
        no_lat.latency_ms = None;
        assert!(vpn_status_changed(&base, &no_lat));
        assert!(vpn_status_changed(&no_lat, &base));

        // Connection state or profile change -> always emitted.
        let mut disconnected = base.clone();
        disconnected.state = VpnConnectionState::Disconnected;
        assert!(vpn_status_changed(&base, &disconnected));

        let mut profile_added = base.clone();
        profile_added.service_status.available_profiles.push("us-free".into());
        assert!(vpn_status_changed(&base, &profile_added));
    }

    #[test]
    fn latency_probe_respects_60s_cooldown_and_force_refresh() {
        let now = Instant::now();
        assert!(should_probe_latency(None, now, false));
        assert!(!should_probe_latency(Some(now), now + Duration::from_secs(12), false));
        assert!(should_probe_latency(Some(now), now + Duration::from_secs(12), true));
        assert!(should_probe_latency(
            Some(now),
            now + VPN_LATENCY_PROBE_INTERVAL,
            false
        ));
    }
}
