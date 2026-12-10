//! Descubrimiento UDP en red local (LAN/Wi-Fi) e identificación multiplataforma del dispositivo.

use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::storage::normalize_origin;

/// Otro equipo Cockpit descubierto en el mismo Wi-Fi/LAN mediante UDP `COCKPIT_DISCOVER`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanPeer {
    pub host: String,
    pub url: String,
    pub port: u16,
}

impl LanPeer {
    /// Nombre visible sin el prefijo redundante `"Cockpit · "`.
    pub fn display_label(&self) -> String {
        let trimmed = self
            .host
            .trim()
            .strip_prefix("Cockpit · ")
            .or_else(|| self.host.trim().strip_prefix("Cockpit - "))
            .unwrap_or(self.host.trim());
        if trimmed.is_empty() {
            self.url.clone()
        } else {
            trimmed.chars().take(40).collect()
        }
    }
}

/// Valida una respuesta UDP de descubrimiento exigiendo que el host anunciado coincida
/// exactamente con la IP fuente UDP RFC1918 y el puerto `47823`.
pub(super) fn validate_discovered_peer(
    val: &Value,
    src_ip: IpAddr,
    self_origin: Option<&str>,
) -> Option<LanPeer> {
    if val.get("app").and_then(Value::as_str) != Some("cockpit") {
        return None;
    }
    let IpAddr::V4(src_v4) = src_ip else {
        return None;
    };
    if !src_v4.is_private() {
        return None;
    }
    let raw_url = val.get("url").and_then(Value::as_str)?;
    let url = normalize_origin(raw_url)?;
    let expected_port = crate::remote_server::PORT;
    let expected_url = format!("http://{src_v4}:{expected_port}");
    if !url.eq_ignore_ascii_case(&expected_url) {
        return None;
    }
    let port = val
        .get("port")
        .and_then(Value::as_u64)
        .and_then(|p| u16::try_from(p).ok())
        .unwrap_or(expected_port);
    if port != expected_port {
        return None;
    }
    if self_origin.is_some_and(|me| me.eq_ignore_ascii_case(&url)) {
        return None;
    }
    let host = val
        .get("host")
        .and_then(Value::as_str)
        .unwrap_or("Cockpit PC")
        .chars()
        .take(60)
        .collect();
    Some(LanPeer { host, url, port })
}

/// Emite `COCKPIT_DISCOVER` por UDP `47824` y recopila otros equipos Cockpit en la misma LAN.
/// Excluye el origen propio de esta máquina, verifica que la URL coincida con el remitente UDP RFC1918
/// y el puerto `47823`, y deduplica por URL.
pub fn discover_lan_peers(timeout_ms: u64) -> Vec<LanPeer> {
    let Ok(sock) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) else {
        return Vec::new();
    };
    let _ = sock.set_broadcast(true);
    let _ = sock.set_read_timeout(Some(Duration::from_millis(180)));
    let _ = sock.send_to(
        b"COCKPIT_DISCOVER",
        (Ipv4Addr::BROADCAST, crate::remote_server::DISCOVERY_PORT),
    );
    let self_origin = crate::remote_server::local_lan_origin();
    let deadline = Instant::now() + Duration::from_millis(timeout_ms.clamp(200, 3000));
    let mut found: Vec<LanPeer> = Vec::new();
    let mut buf = [0u8; 512];
    while Instant::now() < deadline {
        let Ok((len, addr)) = sock.recv_from(&mut buf) else {
            continue;
        };
        let Ok(val) = serde_json::from_slice::<Value>(&buf[..len]) else {
            continue;
        };
        let Some(peer) = validate_discovered_peer(&val, addr.ip(), self_origin.as_deref()) else {
            continue;
        };
        if found.iter().any(|p| p.url.eq_ignore_ascii_case(&peer.url)) {
            continue;
        }
        found.push(peer);
    }
    found.sort_by(|a, b| a.host.cmp(&b.host));
    found
}

/// Nombre mostrado en la lista de dispositivos emparejados del host (Windows, Linux y macOS).
/// Se cachea en proceso para no invocar `scutil` repetidamente en el hilo UI de macOS.
pub fn this_device_label() -> String {
    static CACHED: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    CACHED
        .get_or_init(|| {
            let name = std::env::var("COMPUTERNAME")
                .or_else(|_| std::env::var("HOSTNAME"))
                .ok()
                .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
                .or_else(macos_computer_name)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "PC".into());
            format!("Cockpit · {name}").chars().take(60).collect()
        })
        .clone()
}

#[cfg(target_os = "macos")]
fn macos_computer_name() -> Option<String> {
    std::process::Command::new("scutil")
        .args(["--get", "ComputerName"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
}

#[cfg(not(target_os = "macos"))]
fn macos_computer_name() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn lan_discovery_rejects_spoofed_ip_non_rfc1918_and_wrong_port() {
        let src: IpAddr = "192.168.1.44".parse().unwrap();
        let valid = json!({
            "app": "cockpit",
            "host": "Cockpit · Studio",
            "url": "http://192.168.1.44:47823",
            "port": 47823
        });
        let p = validate_discovered_peer(&valid, src, None).unwrap();
        assert_eq!(p.url, "http://192.168.1.44:47823");
        assert_eq!(p.port, 47823);

        // Spoofed URL pointing to a different host MUST be rejected.
        let spoofed = json!({
            "app": "cockpit",
            "host": "Evil",
            "url": "http://192.168.1.1:47823",
            "port": 47823
        });
        assert!(validate_discovered_peer(&spoofed, src, None).is_none());

        // Non-47823 port MUST be rejected.
        let wrong_port = json!({
            "app": "cockpit",
            "host": "Evil",
            "url": "http://192.168.1.44:8080",
            "port": 8080
        });
        assert!(validate_discovered_peer(&wrong_port, src, None).is_none());

        // Non-RFC1918 UDP sender MUST be rejected.
        let public_src: IpAddr = "8.8.8.8".parse().unwrap();
        assert!(validate_discovered_peer(&valid, public_src, None).is_none());
    }
}
