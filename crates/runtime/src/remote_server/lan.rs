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

/// Aplica las reglas de firewall TCP `PORT` + UDP `DISCOVERY_PORT` directamente (modo elevado `--open-lan-firewall`).
pub fn run_open_lan_firewall_cli() -> i32 {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let run_netsh = |args: &[&str]| {
            std::process::Command::new("netsh")
                .args(args)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .creation_flags(0x0800_0000)
                .status()
                .ok()
                .is_some_and(|s| s.success())
        };
        let tcp_port = format!("localport={PORT}");
        let udp_port = format!("localport={DISCOVERY_PORT}");
        let tcp_ok = run_netsh(&["advfirewall", "firewall", "show", "rule", "name=Cockpit Remote LAN"])
            || run_netsh(&[
                "advfirewall", "firewall", "add", "rule",
                "name=Cockpit Remote LAN", "dir=in", "action=allow",
                "protocol=TCP", &tcp_port, "profile=private",
            ]);
        let udp_ok = run_netsh(&["advfirewall", "firewall", "show", "rule", "name=Cockpit Remote Discovery"])
            || run_netsh(&[
                "advfirewall", "firewall", "add", "rule",
                "name=Cockpit Remote Discovery", "dir=in", "action=allow",
                "protocol=UDP", &udp_port, "profile=private",
            ]);
        if tcp_ok && udp_ok { 0 } else { 1 }
    }
    #[cfg(not(target_os = "windows"))]
    {
        0
    }
}

/// Abre los puertos TCP `PORT` + UDP `DISCOVERY_PORT` usando elevación nativa (`ShellExecuteW("runas")` en Windows sin PowerShell, `pkexec` en Linux).
pub fn open_lan_firewall_elevated() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "shell32")]
        unsafe extern "system" {
            fn ShellExecuteW(
                hwnd: isize,
                lp_operation: *const u16,
                lp_file: *const u16,
                lp_parameters: *const u16,
                lp_directory: *const u16,
                n_show_cmd: i32,
            ) -> isize;
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let op: Vec<u16> = "runas\0".encode_utf16().collect();
        let file: Vec<u16> = exe
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let params: Vec<u16> = "--open-lan-firewall\0".encode_utf16().collect();
        let rc = unsafe {
            ShellExecuteW(
                0,
                op.as_ptr(),
                file.as_ptr(),
                params.as_ptr(),
                std::ptr::null(),
                0, // SW_HIDE
            )
        };
        if rc > 32 {
            Ok(())
        } else {
            Err(format!("No se pudo abrir la elevación del firewall (ShellExecuteW={rc})."))
        }
    }
    #[cfg(target_os = "linux")]
    {
        let cmd = format!(
            "if command -v ufw >/dev/null 2>&1; then \
               for net in 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16; do \
                 ufw allow from \"$net\" to any port {PORT} proto tcp && \
                 ufw allow from \"$net\" to any port {DISCOVERY_PORT} proto udp || exit 1; \
               done; \
             elif command -v firewall-cmd >/dev/null 2>&1; then \
               for net in 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16; do \
                 firewall-cmd --permanent --add-rich-rule=\"rule family=ipv4 source address=$net port port={PORT} protocol=tcp accept\" && \
                 firewall-cmd --permanent --add-rich-rule=\"rule family=ipv4 source address=$net port port={DISCOVERY_PORT} protocol=udp accept\" || exit 1; \
               done && firewall-cmd --reload; \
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

/// Intenta crear silenciosamente las reglas de firewall en Windows en segundo plano (una vez por proceso)
/// para no bloquear el hilo UI al arrancar (`Remote::start`) ni repetir fallos `netsh` sin permisos admin.
pub(super) fn ensure_lan_firewall_best_effort() {
    #[cfg(target_os = "windows")]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let _ = std::thread::Builder::new()
                .name("cockpit-lan-fw".into())
                .spawn(|| {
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
                    if !run_hidden(&[
                        "advfirewall",
                        "firewall",
                        "show",
                        "rule",
                        "name=Cockpit Remote LAN",
                    ]) {
                        let tcp_port = format!("localport={PORT}");
                        let udp_port = format!("localport={DISCOVERY_PORT}");
                        let _ = run_hidden(&[
                            "advfirewall",
                            "firewall",
                            "add",
                            "rule",
                            "name=Cockpit Remote LAN",
                            "dir=in",
                            "action=allow",
                            "protocol=TCP",
                            &tcp_port,
                            "profile=private",
                        ]);
                        let _ = run_hidden(&[
                            "advfirewall",
                            "firewall",
                            "add",
                            "rule",
                            "name=Cockpit Remote Discovery",
                            "dir=in",
                            "action=allow",
                            "protocol=UDP",
                            &udp_port,
                            "profile=private",
                        ]);
                    }
                });
        });
    }
}

/// Lanza un hilo UDP en `0.0.0.0:47824` que responde a `COCKPIT_DISCOVER` en la red local.
pub(super) fn spawn_lan_discovery_responder() {
    let _ = std::thread::Builder::new()
        .name("cockpit-lan-discover".into())
        .spawn(|| {
            use std::collections::HashMap;
            use std::net::IpAddr;
            use std::time::{Duration, Instant};

            let Ok(sock) = std::net::UdpSocket::bind((std::net::Ipv4Addr::UNSPECIFIED, DISCOVERY_PORT)) else {
                return;
            };
            let mut last_seen_by_ip: HashMap<IpAddr, Instant> = HashMap::new();
            let mut buf = [0u8; 256];
            while let Ok((len, peer)) = sock.recv_from(&mut buf) {
                let ip = peer.ip();
                if !super::security::is_allowed_remote_ip(ip) {
                    continue;
                }
                let now = Instant::now();
                if let Some(&prev) = last_seen_by_ip.get(&ip)
                    && now.duration_since(prev) < Duration::from_millis(500)
                {
                    continue;
                }
                if last_seen_by_ip.len() >= 256 {
                    last_seen_by_ip.retain(|_, t| now.duration_since(*t) < Duration::from_secs(60));
                }
                last_seen_by_ip.insert(ip, now);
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
