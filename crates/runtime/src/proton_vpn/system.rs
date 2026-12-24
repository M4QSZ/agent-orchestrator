//! Detección multiplataforma de Proton VPN, adaptadores de red y medición de latencia.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use orchestrator_core::{VpnBackendKind, VpnConnectionState, VpnServiceStatus};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const OS_PROBE_TIMEOUT: Duration = Duration::from_secs(5);

pub(super) fn default_app_data_dir() -> PathBuf {
    crate::skills::app_data_dir()
}

pub(super) fn ensure_dirs(profiles_dir: &Path) {
    let _ = std::fs::create_dir_all(profiles_dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(profiles_dir, std::fs::Permissions::from_mode(0o700));
    }
    let readme = profiles_dir.join("README.txt");
    if !readme.exists() {
        let _ = std::fs::write(
            readme,
            "Drop Proton VPN WireGuard .conf files here (e.g. nl-free.conf) or import one from inside Agent Cockpit.\n\
             The app runs an embedded pure-Rust WireGuard engine (wgproxyrs) isolated solely to this app.\n",
        );
    }
}

pub(super) fn build_status_hint(
    state: VpnConnectionState,
    status: &VpnServiceStatus,
) -> Option<String> {
    if state == VpnConnectionState::Connected {
        return Some(
            "Proton VPN activo en tu equipo — tus agentes usan esa conexión automáticamente."
                .into(),
        );
    }
    if !status.available_profiles.is_empty() {
        return Some(format!(
            "{} perfil(es) .conf listos (WireGuard integrado SOLO en Cockpit, sin afectar al resto del sistema).",
            status.available_profiles.len()
        ));
    }
    if status.proton_app_installed {
        return Some(
            "Para VPN solo en Cockpit (sin afectar el navegador ni otras apps): descarga un .conf gratis de Proton e impórtalo aquí."
                .into(),
        );
    }
    Some("Descarga o importa un .conf gratis de Proton para activar VPN SOLO en Cockpit.".into())
}

#[allow(dead_code)]
fn hidden_std_command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    let mut cmd = std::process::Command::new(program);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Detecta si el cliente oficial de Proton VPN está instalado (Windows, macOS o Linux) y lista `.conf`.
pub(super) async fn detect_installation(profiles_dir: &Path) -> VpnServiceStatus {
    let profiles_dir = profiles_dir.to_path_buf();
    let fallback_dir = profiles_dir.clone();
    tokio::task::spawn_blocking(move || detect_installation_sync(&profiles_dir))
        .await
        .unwrap_or_else(|_| VpnServiceStatus {
            profiles_dir: fallback_dir,
            backend: VpnBackendKind::EmbeddedRustWireGuard,
            ..Default::default()
        })
}

fn detect_installation_sync(profiles_dir: &Path) -> VpnServiceStatus {
    let mut status = VpnServiceStatus {
        profiles_dir: profiles_dir.to_path_buf(),
        backend: VpnBackendKind::EmbeddedRustWireGuard,
        ..Default::default()
    };

    if let Some(client) = find_proton_desktop_client() {
        status.proton_app_installed = true;
        status.proton_client_path = Some(client);
    }

    if let Ok(entries) = std::fs::read_dir(profiles_dir) {
        let mut profiles: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                (p.extension().and_then(|s| s.to_str()) == Some("conf"))
                    .then(|| p.file_stem().and_then(|s| s.to_str()).map(str::to_string))
                    .flatten()
            })
            .collect();
        profiles.sort();
        status.available_profiles = profiles;
    }

    status
}

fn find_proton_desktop_client() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let launcher = PathBuf::from(r"C:\Program Files\Proton\VPN\ProtonVPN.Launcher.exe");
        if launcher.is_file() {
            return Some(launcher);
        }
        let root = Path::new(r"C:\Program Files\Proton\VPN");
        let entries = std::fs::read_dir(root).ok()?;
        let mut candidates: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path().join("ProtonVPN.Client.exe"))
            .filter(|p| p.is_file())
            .collect();
        candidates.sort();
        candidates.pop()
    }
    #[cfg(target_os = "macos")]
    {
        let app = PathBuf::from("/Applications/ProtonVPN.app");
        app.exists().then_some(app)
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        for candidate in [
            "/usr/bin/protonvpn-app",
            "/usr/local/bin/protonvpn-app",
            "/usr/bin/protonvpn",
            "/usr/bin/protonvpn-cli",
        ] {
            let p = PathBuf::from(candidate);
            if p.is_file() {
                return Some(p);
            }
        }
        None
    }
}

pub(super) fn pick_profile_path(profiles_dir: &Path, filter: Option<&str>) -> Option<PathBuf> {
    let entries = std::fs::read_dir(profiles_dir).ok()?;
    let mut confs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("conf"))
        .collect();
    confs.sort();

    if let Some(query) = filter.map(|s| s.trim().to_ascii_lowercase())
        && !query.is_empty()
        && let Some(matched) = confs.iter().find(|p| {
            p.file_stem()
                .and_then(|s| s.to_str())
                .map(|name| name.to_ascii_lowercase().contains(&query))
                .unwrap_or(false)
        })
    {
        return Some(matched.clone());
    }

    confs.into_iter().next()
}

/// Consulta si existen servicios de sistema Proton VPN / WireGuard activos.
pub(super) async fn query_system_services() -> (bool, bool) {
    tokio::time::timeout(
        OS_PROBE_TIMEOUT,
        tokio::task::spawn_blocking(query_system_services_sync),
    )
    .await
    .ok()
    .and_then(Result::ok)
    .unwrap_or((false, false))
}

fn query_system_services_sync() -> (bool, bool) {
    #[cfg(target_os = "windows")]
    {
        let proton = is_sc_service_running_sync("ProtonVPN Service");
        let wg = is_sc_service_running_sync("ProtonVPN WireGuard");
        (proton, wg)
    }
    #[cfg(target_os = "linux")]
    {
        let out = hidden_std_command("nmcli")
            .args(["-t", "-f", "NAME,TYPE", "connection", "show", "--active"])
            .output()
            .ok();
        if let Some(o) = out
            && o.status.success()
        {
            let txt = String::from_utf8_lossy(&o.stdout).to_ascii_lowercase();
            let proton = txt.contains("proton");
            let wg = txt.contains("wireguard") || txt.contains("pvpn");
            return (proton, wg);
        }
        (false, false)
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "linux")))]
    {
        (false, false)
    }
}

#[cfg(target_os = "windows")]
fn is_sc_service_running_sync(service_name: &str) -> bool {
    let Ok(out) = hidden_std_command("sc.exe")
        .args(["query", service_name])
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    String::from_utf8_lossy(&out.stdout).contains("RUNNING")
}

#[cfg(any(windows, test))]
pub(super) fn parse_netsh_connected_vpn_adapter(iface_txt: &str) -> Option<String> {
    for line in iface_txt.lines() {
        let lower = line.to_ascii_lowercase();
        let is_connected = lower.contains("conectado")
            || (lower.contains("connected") && !lower.contains("disconnected"));
        let is_vpn = lower.contains("protun")
            || lower.contains("proton")
            || lower.contains("wireguard");
        if is_connected && is_vpn {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() >= 4 {
                return Some(cols[3..].join(" "));
            }
        }
    }
    None
}

#[cfg(any(windows, test))]
pub(super) fn parse_netsh_ipv4(txt: &str) -> Option<String> {
    txt.lines()
        .find(|l| {
            let lc = l.to_ascii_lowercase();
            lc.contains("ip address") || (lc.contains("direcci") && lc.contains("ip"))
        })
        .and_then(|l| l.split(':').nth(1))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Detecta adaptadores Proton VPN o WireGuard activos en Windows, Linux o macOS.
pub(super) async fn query_system_vpn_adapter() -> Option<(String, Option<String>)> {
    tokio::time::timeout(
        OS_PROBE_TIMEOUT,
        tokio::task::spawn_blocking(query_system_vpn_adapter_sync),
    )
    .await
    .ok()
    .and_then(Result::ok)
    .flatten()
}

fn query_system_vpn_adapter_sync() -> Option<(String, Option<String>)> {
    #[cfg(target_os = "windows")]
    {
        let iface_out = hidden_std_command("netsh")
            .args(["interface", "show", "interface"])
            .output()
            .ok()?;
        let iface_txt = String::from_utf8_lossy(&iface_out.stdout);
        let name = parse_netsh_connected_vpn_adapter(&iface_txt)?;

        let ip_out = hidden_std_command("netsh")
            .args(["interface", "ip", "show", "addresses", &name])
            .output()
            .ok();
        let ip = ip_out.and_then(|o| parse_netsh_ipv4(&String::from_utf8_lossy(&o.stdout)));

        Some((name, ip))
    }
    #[cfg(target_os = "linux")]
    {
        let out = hidden_std_command("ip")
            .args(["-o", "-4", "addr", "show"])
            .output()
            .ok()?;
        let txt = String::from_utf8_lossy(&out.stdout);
        for line in txt.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 4 {
                let iface = parts[1];
                let lc = iface.to_ascii_lowercase();
                if lc.starts_with("proton") || lc.starts_with("pvpn") || lc.starts_with("wg") {
                    let ip = parts[3].split('/').next().map(str::to_string);
                    return Some((iface.to_string(), ip));
                }
            }
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        let out = hidden_std_command("scutil").args(["--nc", "list"]).output().ok()?;
        let txt = String::from_utf8_lossy(&out.stdout);
        for line in txt.lines() {
            let lc = line.to_ascii_lowercase();
            if lc.contains("(connected)") && (lc.contains("proton") || lc.contains("wireguard")) {
                return Some(("ProtonVPN".to_string(), None));
            }
        }
        None
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

/// Mide la latencia de establecimiento HTTP CONNECT a través del proxy WireGuard aislado.
pub(super) async fn probe_http_proxy_latency_ms(proxy_addr: &str) -> Option<u32> {
    let start = Instant::now();
    let res = tokio::time::timeout(Duration::from_millis(1200), async {
        let mut stream = TcpStream::connect(proxy_addr).await?;
        stream
            .write_all(b"CONNECT 1.1.1.1:443 HTTP/1.1\r\nHost: 1.1.1.1:443\r\n\r\n")
            .await?;
        let mut buf = [0u8; 64];
        let n = stream.read(&mut buf).await?;
        let resp = std::str::from_utf8(&buf[..n]).unwrap_or("");
        if resp.contains("200") {
            Ok::<_, std::io::Error>(())
        } else {
            Err(std::io::Error::other("Proxy CONNECT rejected"))
        }
    })
    .await;

    match res {
        Ok(Ok(())) => Some(start.elapsed().as_millis() as u32),
        _ => None,
    }
}

/// Mide latencia TCP directa hacia `1.1.1.1:443` cuando la VPN corre a nivel de sistema.
pub(super) async fn probe_direct_tcp_latency_ms() -> Option<u32> {
    let start = Instant::now();
    let res = tokio::time::timeout(
        Duration::from_millis(800),
        TcpStream::connect("1.1.1.1:443"),
    )
    .await;
    match res {
        Ok(Ok(_)) => Some(start.elapsed().as_millis() as u32),
        _ => None,
    }
}
