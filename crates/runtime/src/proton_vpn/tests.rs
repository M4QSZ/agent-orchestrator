//! Pruebas unitarias de saneamiento `.conf` y detección de adaptadores VPN.

use wgproxyrs::config::Config as WgConfig;

use super::embedded::{extract_interface_address, sanitize_wg_conf_for_embedded};
use super::system::{parse_netsh_connected_vpn_adapter, parse_netsh_ipv4};

#[test]
fn parses_proton_wireguard_conf_for_embedded_engine() {
    let sample = "# Proton VPN\n[Interface]\nPrivateKey = AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=\nAddress = 10.2.0.2/32, 2a07:b944::2:2/128\nDNS = 10.2.0.1, 2a07:b944::2:1\n\n[Peer]\nPublicKey = ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8=\nEndpoint = 149.102.242.89:51820\nAllowedIPs = 0.0.0.0/0, ::/0\n";
    let cleaned = sanitize_wg_conf_for_embedded(sample);
    assert!(!cleaned.contains("2a07:"));
    assert!(!cleaned.contains("::/0"));
    let parsed = WgConfig::parse(&cleaned).unwrap();
    assert_eq!(parsed.interface.dns.len(), 1);
    assert_eq!(
        extract_interface_address(sample).as_deref(),
        Some("10.2.0.2")
    );
}

#[test]
fn detects_spanish_and_english_protun_adapters() {
    let es = "Estado admin.    Estado          Tipo             Nombre interfaz\n\
              -------------------------------------------------------------------------\n\
              Habilitado     Conectado      Dedicado         Ethernet\n\
              Habilitado     Conectado      Dedicado         ProTUN\n";
    assert_eq!(
        parse_netsh_connected_vpn_adapter(es).as_deref(),
        Some("ProTUN")
    );

    let ip_es = "Configuración para la interfaz \"ProTUN\"\n    Direcci\u{fffd}n IP:                           10.2.0.2\n";
    assert_eq!(parse_netsh_ipv4(ip_es).as_deref(), Some("10.2.0.2"));

    let en = "Admin State    State          Type             Interface Name\n\
              Enabled        Connected      Dedicated        ProtonVPN\n";
    assert_eq!(
        parse_netsh_connected_vpn_adapter(en).as_deref(),
        Some("ProtonVPN")
    );
}
