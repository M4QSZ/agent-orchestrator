//! Descubrimiento UDP en red local Wi-Fi/LAN, origen IPv4 y reglas de firewall por sistema operativo.

use serde_json::json;

use super::types::{DISCOVERY_PORT, PORT, load, store};

/// Detecta la IP IPv4 local en Wi-Fi/LAN y devuelve `http://<lan-ip>:<PORT>`.
pub fn local_lan_origin() -> Option<String> {
    let sock = std::net::UdpSocket::bind((std::net::Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    let _ = sock.connect(("8.8.8.8", 80));
    let ip = sock.local_addr().ok()?.ip();
    match ip {
        std::net::IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_link_local() && !v4.is_unspecified() => {
            Some(format!("http://{v4}:{PORT}"))
        }
        _ => None,
    }
}

/// Indica si el servidor remoto debe escuchar en `0.0.0.0:47823` (LAN) o solo en `127.0.0.1`.
pub fn lan_bind_enabled() -> bool {
    match std::env::var("COCKPIT_REMOTE_LAN").ok().as_deref() {
        Some("0") | Some("false") => return false,
        Some("1") | Some("true") => return true,
        _ => {}
    }
    load::<bool>("remote_lan.json").unwrap_or(true)
}

/// Guarda la preferencia de escucha en red local (`remote_lan.json`).
pub fn set_lan_bind_enabled(enabled: bool) -> Result<(), String> {
    store("remote_lan.json", &enabled)
}

/// Comprueba si ya existe la regla de firewall entrante para TCP `PORT`.
pub fn lan_firewall_rule_exists() -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("netsh")
            .args(["advfirewall", "firewall", "show", "rule", "name=Cockpit Remote LAN"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(0x0800_0000)
            .status()
            .ok()
            .is_some_and(|s| s.success())
    }
    #[cfg(not(target_os = "windows"))]
    {
        true
    }
}

/// Abre los puertos TCP `PORT` + UDP `DISCOVERY_PORT` usando elevación nativa (UAC en Windows, `pkexec` en Linux).
pub fn open_lan_firewall_elevated() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let ps_cmd = format!(
            "Start-Process powershell.exe -Verb RunAs -WindowStyle Hidden -ArgumentList '-NoProfile -WindowStyle Hidden -Command & {{ netsh advfirewall firewall add rule name=''Cockpit Remote LAN'' dir=in action=allow protocol=TCP localport={PORT} profile=private; netsh advfirewall firewall add rule name=''Cockpit Remote Discovery'' dir=in action=allow protocol=UDP localport={DISCOVERY_PORT} profile=private }}'"
        );
        std::process::Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_cmd])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(0x0800_0000)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(target_os = "linux")]
    {
        let cmd = format!(
            "if command -v ufw >/dev/null 2>&1; then \
               ufw allow {PORT}/tcp && ufw allow {DISCOVERY_PORT}/udp; \
             elif command -v firewall-cmd >/dev/null 2>&1; then \
               firewall-cmd --permanent --add-port={PORT}/tcp && firewall-cmd --permanent --add-port={DISCOVERY_PORT}/udp && firewall-cmd --reload; \
             else exit 1; fi"
        );
        std::process::Command::new("pkexec")
            .args(["sh", "-c", &cmd])
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        Ok(())
    }
}

/// Intenta crear silenciosamente las reglas de firewall en Windows (no-op si ya existen o sin permisos).
pub(super) fn ensure_lan_firewall_best_effort() {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let run_hidden = |args: &[&str]| {
            std::process::Command::new("netsh")
                .args(args)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .creation_flags(0x0800_0000)
                .status()
                .ok()
                .is_some_and(|s| s.success())
        };
        if !run_hidden(&["advfirewall", "firewall", "show", "rule", "name=Cockpit Remote LAN"]) {
            let tcp_port = format!("localport={PORT}");
            let udp_port = format!("localport={DISCOVERY_PORT}");
            let _ = run_hidden(&[
                "advfirewall", "firewall", "add", "rule",
                "name=Cockpit Remote LAN", "dir=in", "action=allow",
                "protocol=TCP", &tcp_port, "profile=private",
            ]);
            let _ = run_hidden(&[
                "advfirewall", "firewall", "add", "rule",
                "name=Cockpit Remote Discovery", "dir=in", "action=allow",
                "protocol=UDP", &udp_port, "profile=private",
            ]);
        }
    }
}

/// Lanza un hilo UDP en `0.0.0.0:47824` que responde a `COCKPIT_DISCOVER` en la red local.
pub(super) fn spawn_lan_discovery_responder() {
    let _ = std::thread::Builder::new()
        .name("cockpit-lan-discover".into())
        .spawn(|| {
            let Ok(sock) = std::net::UdpSocket::bind((std::net::Ipv4Addr::UNSPECIFIED, DISCOVERY_PORT)) else {
                return;
            };
            let mut buf = [0u8; 256];
            while let Ok((len, peer)) = sock.recv_from(&mut buf) {
                let msg = std::str::from_utf8(&buf[..len]).unwrap_or("").trim();
                if msg != "COCKPIT_DISCOVER" {
                    continue;
                }
                let Some(url) = local_lan_origin() else { continue };
                let host = crate::remote_client::this_device_label();
                let payload = json!({
                    "app": "cockpit",
                    "host": host,
                    "url": url,
                    "port": PORT,
                })
                .to_string();
                let _ = sock.send_to(payload.as_bytes(), peer);
            }
        });
}
