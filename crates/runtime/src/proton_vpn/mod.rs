//! Gestor multiplataforma de Proton VPN con aislamiento solo para Cockpit.
//!
//! Combina dos capas:
//! 1. **WireGuard embebido en Rust puro (`wgproxyrs`: `boringtun` + `smoltcp`)**:
//!    abre un proxy local HTTP `CONNECT` (`127.0.0.1:18080`) y SOCKS5 (`127.0.0.1:18081`)
//!    inyectado solo a los agentes, sin requerir permisos de administrador ni afectar al resto del SO.
//! 2. **Detección del cliente oficial de Proton VPN** en Windows, Linux y macOS.

mod embedded;
mod manager;
mod routing;
mod system;

#[cfg(test)]
mod tests;

pub use manager::ProtonVpnManager;
pub use routing::{VpnRoutingConfig, save_vpn_routing_config, vpn_routing_config};
