//! Servidor HTTP remoto para clientes móviles (Android / iOS Web PWA) y otros equipos
//! Cockpit Desktop. Acepta conexiones LAN/loopback protegidas con HMAC Bearer,
//! OTP de 8 dígitos y sobres cifrados E2EE Cockpit Mesh (`/v1/mesh`).

mod lan;
mod lifecycle;
mod mesh;
mod pairing;
mod routes_get;
mod routes_post;
mod security;
mod types;

#[cfg(test)]
mod tests;

pub use lan::{
    lan_bind_enabled, lan_firewall_rule_exists, local_lan_origin, open_lan_firewall_elevated,
    run_open_lan_firewall_cli, set_lan_bind_enabled,
};
pub use security::{
    format_otp, is_allowed_remote_ip, local_mcp_token, normalize_otp, pairing_uri,
};
pub use types::{
    Action, DESKTOP_CLIENT, DISCOVERY_PORT, DeviceRequest, DeviceResponse, PORT, PairedDevice,
    PendingPeerLink, Prompt, Remote, RemoteEventEnvelope,
};
