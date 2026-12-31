//! Fast `<35ms` loopback TCP probe with a short negative cache for Chrome CDP ports (`:9222`, `:9223`).
//!
//! Prevents voice reflexes and Dive In desktop perception from stalling ~1.8s on Windows TCP
//! loopback timeouts whenever Chrome is running without remote debugging enabled.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const NEGATIVE_CACHE_TTL: Duration = Duration::from_secs(8);
const PROBE_TIMEOUT: Duration = Duration::from_millis(35);

fn neg_cache() -> &'static Mutex<HashMap<u16, Instant>> {
    static CACHE: OnceLock<Mutex<HashMap<u16, Instant>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn cdp_port_is_listening(port: u16) -> bool {
    let cache = neg_cache();
    if let Ok(g) = cache.lock()
        && let Some(dead_at) = g.get(&port)
        && dead_at.elapsed() < NEGATIVE_CACHE_TTL
    {
        return false;
    }
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let ok = TcpStream::connect_timeout(&addr, PROBE_TIMEOUT).is_ok();
    if let Ok(mut g) = cache.lock() {
        if ok {
            g.remove(&port);
        } else {
            g.insert(port, Instant::now());
        }
    }
    ok
}

pub(crate) fn any_cdp_port_listening() -> bool {
    cdp_port_is_listening(crate::bridges::CHROME_WORK_CDP_PORT) || cdp_port_is_listening(9222)
}
