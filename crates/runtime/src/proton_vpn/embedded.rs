//! Motor WireGuard embebido en Rust (`wgproxyrs`) y saneamiento de archivos `.conf`.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use tokio::task::JoinHandle;
use wgproxyrs::config::{Config as WgConfig, resolve_mtu};
use wgproxyrs::proxy::{ProxyCtx, run_http_listener, run_socks5_listener};
use wgproxyrs::stack::{EngineConfig, EngineHandle, PeerTunnel, spawn_engine};
use wgproxyrs::tunnel::{Transport, UdpTransport, WgTunnel, shared_udp_transports};

pub(super) const ISOLATED_HTTP_BIND: &str = "127.0.0.1:18080";
pub(super) const ISOLATED_SOCKS_BIND: &str = "127.0.0.1:18081";

/// Túnel WireGuard embebido activo junto con sus listeners HTTP y SOCKS5 locales.
pub(super) struct EmbeddedWgTunnel {
    pub(super) profile_name: String,
    pub(super) tunnel_ip: Option<String>,
    pub(super) proxy_url: String,
    pub(super) engine: EngineHandle,
    http_task: JoinHandle<()>,
    socks_task: JoinHandle<()>,
    engine_thread: Option<std::thread::JoinHandle<()>>,
}

impl EmbeddedWgTunnel {
    pub(super) fn shutdown(mut self) {
        self.engine.stop();
        self.http_task.abort();
        self.socks_task.abort();
        if let Some(handle) = self.engine_thread.take() {
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(300);
            while !handle.is_finished() && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            if handle.is_finished() {
                let _ = handle.join();
            }
        }
    }
}

/// Inicia el motor WireGuard embebido y levanta los proxies locales HTTP y SOCKS5.
pub(super) async fn start_embedded_wg_tunnel(
    profile_name: &str,
    tunnel_ip: Option<String>,
    cleaned_conf: &str,
) -> Result<EmbeddedWgTunnel, String> {
    let config =
        WgConfig::parse(cleaned_conf).map_err(|e| format!("Invalid WireGuard config: {e}"))?;
    if config.peers.is_empty() {
        return Err("WireGuard config has no [Peer] section".into());
    }

    let mut endpoints = Vec::with_capacity(config.peers.len());
    for peer in &config.peers {
        let resolved = tokio::net::lookup_host(&peer.endpoint)
            .await
            .map_err(|e| format!("Cannot resolve endpoint `{}`: {e}", peer.endpoint))?
            .next()
            .ok_or_else(|| format!("Endpoint `{}` resolved to no address", peer.endpoint))?;
        endpoints.push(resolved);
    }

    let listen_port = config.interface.listen_port.unwrap_or(0);
    let transports: Vec<Box<dyn Transport>> = if endpoints.len() == 1 {
        let udp_bind = match endpoints[0] {
            SocketAddr::V4(_) => SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), listen_port),
            SocketAddr::V6(_) => SocketAddr::new(IpAddr::V6(Ipv6Addr::UNSPECIFIED), listen_port),
        };
        let transport = UdpTransport::new(udp_bind, endpoints[0])
            .map_err(|e| format!("Cannot bind UDP {udp_bind}: {e}"))?;
        vec![Box::new(transport) as Box<dyn Transport>]
    } else {
        let udp_bind = SocketAddr::new(
            if endpoints.iter().all(|e| e.is_ipv6()) {
                IpAddr::V6(Ipv6Addr::UNSPECIFIED)
            } else {
                IpAddr::V4(Ipv4Addr::UNSPECIFIED)
            },
            listen_port,
        );
        shared_udp_transports(udp_bind, &endpoints)
            .map_err(|e| format!("Cannot bind shared UDP {udp_bind}: {e}"))?
            .into_iter()
            .map(|t| Box::new(t) as Box<dyn Transport>)
            .collect()
    };

    let peer_tunnels: Vec<PeerTunnel> = config
        .peers
        .iter()
        .zip(transports)
        .map(|(peer, transport)| PeerTunnel {
            tunnel: WgTunnel::new(
                config.interface.private_key,
                peer.public_key,
                peer.preshared_key,
                peer.persistent_keepalive.or(Some(25)),
                transport,
            ),
            allowed_ips: peer.allowed_ips.clone(),
            endpoint: peer.endpoint.clone(),
        })
        .collect();

    let mtu = resolve_mtu(None, config.interface.mtu);
    let dns_servers = if config.interface.dns.is_empty() {
        vec![
            IpAddr::V4(Ipv4Addr::new(10, 2, 0, 1)),
            IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)),
        ]
    } else {
        config.interface.dns.clone()
    };

    let (engine, engine_thread) = spawn_engine(
        peer_tunnels,
        EngineConfig {
            addresses: config.interface.addresses.clone(),
            dns_servers,
            mtu: usize::from(mtu),
        },
    );

    let cleanup_engine = |engine: EngineHandle,
                          engine_thread: std::thread::JoinHandle<()>,
                          http_task: Option<JoinHandle<()>>| async move {
        if let Some(task) = http_task {
            task.abort();
        }
        let _ = tokio::task::spawn_blocking(move || {
            engine.stop();
            let _ = engine_thread.join();
        })
        .await;
    };

    let ctx = ProxyCtx::new(engine.clone());

    let http_addr: SocketAddr = match ISOLATED_HTTP_BIND.parse() {
        Ok(addr) => addr,
        Err(e) => {
            cleanup_engine(engine, engine_thread, None).await;
            return Err(format!("Invalid HTTP bind address: {e}"));
        }
    };
    let http_listener = match tokio::net::TcpListener::bind(http_addr).await {
        Ok(listener) => listener,
        Err(e) => {
            cleanup_engine(engine, engine_thread, None).await;
            return Err(format!("Cannot bind local HTTP proxy {http_addr}: {e}"));
        }
    };
    let http_ctx = ctx.clone();
    let http_task = tokio::spawn(async move {
        let _ = run_http_listener(http_listener, http_ctx).await;
    });

    let socks_addr: SocketAddr = match ISOLATED_SOCKS_BIND.parse() {
        Ok(addr) => addr,
        Err(e) => {
            cleanup_engine(engine, engine_thread, Some(http_task)).await;
            return Err(format!("Invalid SOCKS5 bind address: {e}"));
        }
    };
    let socks_listener = match tokio::net::TcpListener::bind(socks_addr).await {
        Ok(listener) => listener,
        Err(e) => {
            cleanup_engine(engine, engine_thread, Some(http_task)).await;
            return Err(format!("Cannot bind local SOCKS5 proxy {socks_addr}: {e}"));
        }
    };
    let socks_task = tokio::spawn(async move {
        let _ = run_socks5_listener(socks_listener, ctx).await;
    });

    Ok(EmbeddedWgTunnel {
        profile_name: profile_name.to_string(),
        tunnel_ip,
        proxy_url: format!("http://{ISOLATED_HTTP_BIND}"),
        engine,
        http_task,
        socks_task,
        engine_thread: Some(engine_thread),
    })
}

/// Limpia un `.conf` de WireGuard para el motor embebido (IPv4 prioritario y DNS por defecto).
pub(super) fn sanitize_wg_conf_for_embedded(raw_wg_conf: &str) -> String {
    let mut out = String::new();
    let mut in_interface = false;
    let mut has_dns = false;

    for line in raw_wg_conf.lines() {
        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case("[Interface]") {
            in_interface = true;
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if trimmed.starts_with('[') {
            if in_interface && !has_dns {
                out.push_str("DNS = 1.1.1.1\n");
                has_dns = true;
            }
            in_interface = false;
        }
        if trimmed.starts_with('#')
            || trimmed.is_empty()
            || trimmed.to_ascii_lowercase().starts_with("allowedapps")
            || trimmed.to_ascii_lowercase().starts_with("disallowedapps")
        {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim();
            if key.eq_ignore_ascii_case("DNS") {
                has_dns = true;
            }
            if key.eq_ignore_ascii_case("Address")
                || key.eq_ignore_ascii_case("DNS")
                || key.eq_ignore_ascii_case("AllowedIPs")
            {
                let v4: Vec<&str> = v
                    .split(',')
                    .map(str::trim)
                    .filter(|item| !item.is_empty() && !item.contains(':'))
                    .collect();
                if !v4.is_empty() {
                    out.push_str(&format!("{key} = {}\n", v4.join(", ")));
                    continue;
                }
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Extrae la dirección IP principal declarada en `Address = ...` dentro de un `.conf`.
pub(super) fn extract_interface_address(raw_wg_conf: &str) -> Option<String> {
    raw_wg_conf.lines().find_map(|line| {
        let trimmed = line.trim();
        let (k, v) = trimmed.split_once('=')?;
        if k.trim().eq_ignore_ascii_case("Address") {
            let ip = v.split(',').next()?.trim().split('/').next()?.trim();
            (!ip.is_empty()).then(|| ip.to_string())
        } else {
            None
        }
    })
}
