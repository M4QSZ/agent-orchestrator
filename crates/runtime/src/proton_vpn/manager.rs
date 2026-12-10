//! Orquestador principal de estado, perfiles `.conf` y monitor periódico de Proton VPN.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use flume::Sender;
use orchestrator_core::{
    RuntimeEvent, VpnConnectionState, VpnEvent, VpnIsolationMode, VpnTunnelInfo,
};
use tokio::sync::{Mutex, RwLock};
use tracing::{debug, info, warn};
use wgproxyrs::config::Config as WgConfig;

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
        }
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
    pub async fn refresh_status(&self) -> VpnTunnelInfo {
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
                probe_http_proxy_latency_ms(ISOLATED_HTTP_BIND).await
            } else {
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
            probe_direct_tcp_latency_ms().await
        } else {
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
        let picked = pick_profile_path(&self.profiles_dir, server_or_country.as_deref());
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

        match start_embedded_wg_tunnel(&profile_name, tunnel_ip, &cleaned_conf).await {
            Ok(embedded) => {
                let engine = embedded.engine.clone();
                let proxy_url = embedded.proxy_url.clone();
                *self.active_tunnel.lock().await = Some(embedded);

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
        if self.stop_active_tunnel().await {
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

    /// Lanza un monitor periódico que emite `RuntimeEvent::Vpn` solo cuando cambia el estado.
    pub fn spawn_monitor(&self, poll_interval: Duration, event_tx: Sender<RuntimeEvent>) {
        let manager = self.clone();
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(poll_interval);
            let mut last_snapshot: Option<VpnTunnelInfo> = None;

            loop {
                ticker.tick().await;
                let current = manager.refresh_status().await;

                let changed = match &last_snapshot {
                    None => true,
                    Some(prev) => {
                        prev.state != current.state
                            || prev.isolation_mode != current.isolation_mode
                            || prev.active_profile != current.active_profile
                            || prev.tunnel_ip != current.tunnel_ip
                            || prev.latency_ms != current.latency_ms
                            || prev.service_status.available_profiles
                                != current.service_status.available_profiles
                    }
                };

                if changed {
                    debug!(
                        state = ?current.state,
                        isolation = ?current.isolation_mode,
                        "Emitting VPN status update"
                    );
                    let _ = event_tx.send(RuntimeEvent::Vpn(VpnEvent::StatusUpdated(current.clone())));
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
}
