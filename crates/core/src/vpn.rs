use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::AgentKind;

/// Live connection state of the Proton VPN tunnel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum VpnConnectionState {
    #[default]
    Unknown,
    NotInstalled,
    Disconnected,
    Connecting,
    Connected,
    Disconnecting,
    Error,
}

impl VpnConnectionState {
    pub fn is_protected(self) -> bool {
        matches!(self, Self::Connected)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "Checking VPN…",
            Self::NotInstalled => "Setup VPN Profile",
            Self::Disconnected => "App VPN Off",
            Self::Connecting => "Connecting…",
            Self::Connected => "VPN Connected",
            Self::Disconnecting => "Disconnecting…",
            Self::Error => "VPN Error",
        }
    }
}

/// How traffic isolation is enforced so ONLY this app & its agents use Proton VPN.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum VpnIsolationMode {
    #[default]
    None,
    /// Userspace WireGuard (`wireproxy`) exposing a local HTTP CONNECT proxy (`127.0.0.1:port`)
    /// injected strictly into spawned agent PTYs. Rest of Windows PC remains on direct ISP.
    AppScopedProxy,
    /// Per-process Windows Filtering Platform (`WireSock`) with `AllowedApps`.
    /// Rest of Windows PC remains on direct ISP.
    AppScopedKernel,
    /// Global Windows VPN adapter (e.g., official Proton VPN desktop app without inverse split-tunnel).
    SystemWideOrManual,
}

impl VpnIsolationMode {
    pub fn is_app_isolated(self) -> bool {
        matches!(self, Self::AppScopedProxy | Self::AppScopedKernel)
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::None => "No Tunnel",
            Self::AppScopedProxy => "App-Only Proxy",
            Self::AppScopedKernel => "App-Only WFP",
            Self::SystemWideOrManual => "System-Wide",
        }
    }
}

/// Available Proton VPN control/detection backend on Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum VpnBackendKind {
    #[default]
    None,
    /// Built-in pure-Rust userspace WireGuard engine (`wgproxyrs`: `boringtun` + `smoltcp`)
    /// compiled directly inside the app — zero external tools, zero admin rights, app-only!
    EmbeddedRustWireGuard,
    /// External `wireproxy.exe` + Proton WireGuard `.conf` (app-isolated, no admin needed).
    WireProxyIsolated,
    /// `wiresock-client.exe` + Proton WireGuard `.conf` (`AllowedApps`, kernel WFP per-app).
    WireSockPerApp,
    /// Official Proton VPN Windows desktop app (`ProtonVPN.Launcher.exe`).
    OfficialDesktopApp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct VpnServiceStatus {
    pub proton_app_installed: bool,
    pub proton_client_path: Option<PathBuf>,
    pub wireproxy_path: Option<PathBuf>,
    pub wiresock_path: Option<PathBuf>,
    pub proton_service_running: bool,
    pub wireguard_service_running: bool,
    pub backend: VpnBackendKind,
    pub available_profiles: Vec<String>,
    pub profiles_dir: PathBuf,
}

/// Complete telemetry snapshot of the Proton VPN tunnel emitted to the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VpnTunnelInfo {
    pub state: VpnConnectionState,
    pub isolation_mode: VpnIsolationMode,
    pub proxy_url: Option<String>,
    pub active_profile: Option<String>,
    pub adapter_name: Option<String>,
    pub tunnel_ip: Option<String>,
    pub server_label: Option<String>,
    pub latency_ms: Option<u32>,
    pub service_status: VpnServiceStatus,
    pub checked_at: DateTime<Utc>,
    pub note: Option<String>,
}

impl Default for VpnTunnelInfo {
    fn default() -> Self {
        Self {
            state: VpnConnectionState::Unknown,
            isolation_mode: VpnIsolationMode::None,
            proxy_url: None,
            active_profile: None,
            adapter_name: None,
            tunnel_ip: None,
            server_label: None,
            latency_ms: None,
            service_status: VpnServiceStatus::default(),
            checked_at: Utc::now(),
            note: None,
        }
    }
}

/// Policy governing agent execution with respect to the isolated Proton VPN tunnel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum VpnGuardPolicy {
    /// Allow agent launch whenever either your installed Proton VPN (`ProTUN`) or an app-isolated tunnel is active.
    AllowAnyProtonTunnel,
    /// Strict: allow agent launch ONLY when an app-isolated Proton tunnel (`AppScopedProxy` / `AppScopedKernel`) is active.
    StrictAppOnly,
    /// Emit a visible warning banner in the UI, but allow the agent to start.
    WarnOnly,
    /// No VPN enforcement (uses VPN automatically if active, allows direct connection if off).
    #[default]
    Disabled,
}

impl VpnGuardPolicy {
    pub fn label(self) -> &'static str {
        match self {
            Self::AllowAnyProtonTunnel => "Bloquear si no hay VPN",
            Self::StrictAppOnly => "Solo esta App (.conf)",
            Self::WarnOnly => "Solo avisar",
            Self::Disabled => "Opcional (no bloquea)",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::AllowAnyProtonTunnel => Self::StrictAppOnly,
            Self::StrictAppOnly => Self::WarnOnly,
            Self::WarnOnly => Self::Disabled,
            Self::Disabled => Self::AllowAnyProtonTunnel,
        }
    }
}

/// Result of checking whether an agent launch is permitted under the active `VpnGuardPolicy`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum VpnGuardDecision {
    Allowed,
    Warn { reason: String },
    Blocked { reason: String },
}

pub fn evaluate_vpn_guard(
    policy: VpnGuardPolicy,
    tunnel: &VpnTunnelInfo,
    requires_network: bool,
) -> VpnGuardDecision {
    if !requires_network {
        return VpnGuardDecision::Allowed;
    }

    match policy {
        VpnGuardPolicy::StrictAppOnly => {
            if tunnel.state.is_protected() && tunnel.isolation_mode.is_app_isolated() {
                VpnGuardDecision::Allowed
            } else if tunnel.state.is_protected() {
                VpnGuardDecision::Blocked {
                    reason: "Detected system-wide VPN, but policy requires an App-Only isolated tunnel (`wireproxy` or `WireSock` with a Proton .conf).".into(),
                }
            } else {
                VpnGuardDecision::Blocked {
                    reason: format!(
                        "App-Only Proton VPN tunnel is not active (state: {}).",
                        tunnel.state.label()
                    ),
                }
            }
        }
        VpnGuardPolicy::AllowAnyProtonTunnel => {
            if tunnel.state.is_protected() {
                VpnGuardDecision::Allowed
            } else {
                VpnGuardDecision::Blocked {
                    reason: format!(
                        "Proton VPN tunnel is not active (state: {}).",
                        tunnel.state.label()
                    ),
                }
            }
        }
        VpnGuardPolicy::WarnOnly => {
            if tunnel.state.is_protected() {
                VpnGuardDecision::Allowed
            } else {
                VpnGuardDecision::Warn {
                    reason: format!(
                        "Running without Proton VPN tunnel (state: {}).",
                        tunnel.state.label()
                    ),
                }
            }
        }
        VpnGuardPolicy::Disabled => VpnGuardDecision::Allowed,
    }
}

/// Events emitted by the VPN monitor and control tasks to the GPUI UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum VpnEvent {
    StatusUpdated(VpnTunnelInfo),
    ControlFeedback {
        success: bool,
        message: String,
        timestamp: DateTime<Utc>,
    },
    AgentGuardTriggered {
        agent_name: String,
        agent_kind: AgentKind,
        blocked: bool,
        reason: String,
        timestamp: DateTime<Utc>,
    },
}
