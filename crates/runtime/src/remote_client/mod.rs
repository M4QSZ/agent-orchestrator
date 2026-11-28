//! Cliente escritorio-a-escritorio de Cockpit sobre Wi-Fi/LAN local (sin apps externas)
//! o mediante relay HTTPS opcional.
//!
//! Usa la misma API `/v1/*` que los clientes móviles (Android / iPhone PWA, ver `remote_server`),
//! autenticándose con `"client": "desktop"`. Todas las peticiones pasan por `curl` del sistema
//! (Windows 10+, Linux y macOS) con el token Bearer enviado por `stdin`, nunca en argumentos CLI.
//!
//! Los equipos guardados se persisten en `app_data_dir()/remote_peers.json`.

mod api;
mod http;
mod lan;
mod storage;
mod types;

#[cfg(test)]
mod tests;

pub use api::{
    exchange_peer_link, fetch_peer_stats, hello, hello_tracked, pair, pull_sync, push_sync,
    send_prompt, state, state_if_changed, state_if_changed_tracked, stop,
};
pub use lan::{LanPeer, discover_lan_peers, this_device_label};
pub use storage::{load_peers, normalize_origin, normalize_otp, save_peers, upsert_peer};
pub use types::{Hello, Peer, PeerTransport, RemoteProject, RemoteState, RemoteThread, RemoteTurn};
