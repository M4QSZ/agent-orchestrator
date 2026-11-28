//! Operaciones RPC sobre la API `/v1/*` de otro equipo Cockpit (emparejar, estado, sync y prompts).

use orchestrator_core::{AgentId, PermissionProfile};
use serde_json::{Value, json};

use super::http::{explain, http, http_peer, http_peer_tracked};
use super::lan::this_device_label;
use super::storage::{normalize_origin, normalize_otp};
use super::types::{Hello, Peer, PeerTransport, RemoteState};

/// Empareja con un host que muestre un código OTP de 8 dígitos en **Equipos**.
pub fn pair(origin: &str, otp: &str, label: &str) -> Result<Peer, String> {
    let origin = normalize_origin(origin).ok_or(
        "La dirección debe ser IP Wi-Fi local (ej. http://192.168.1.50:47823) o Relay HTTPS (ej. https://cockpit-relay.workers.dev/n/...)",
    )?;
    let otp = normalize_otp(otp).ok_or("El código debe tener 8 dígitos.")?;
    let label = label.trim();
    let (code, body) = http(
        &origin,
        "/v1/pair",
        None,
        Some(&json!({
            "otp": otp,
            "label": this_device_label(),
            "client": crate::remote_server::DESKTOP_CLIENT
        })),
    )?;
    if code != 200 {
        return Err(explain(code, &body));
    }
    let value: Value =
        serde_json::from_str(&body).map_err(|_| "Respuesta no válida del equipo.".to_string())?;
    let token = value
        .get("token")
        .and_then(Value::as_str)
        .ok_or("Respuesta sin token.")?
        .to_string();
    let host = value
        .get("host")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if let Some(rest) = origin.strip_prefix("https://") {
                rest.split('.').next().unwrap_or("PC").to_string()
            } else if let Some(rest) = origin.strip_prefix("http://") {
                rest.split(':').next().unwrap_or("PC").to_string()
            } else {
                "PC".to_string()
            }
        });
    let relay_origin = value
        .get("relay_url")
        .and_then(Value::as_str)
        .and_then(normalize_origin)
        .or_else(|| origin.starts_with("https://").then(|| origin.clone()));
    let transport = if origin.starts_with("https://") {
        PeerTransport::RelayOnly
    } else {
        PeerTransport::Auto
    };
    Ok(Peer {
        id: AgentId::new().to_string(),
        label: if label.is_empty() {
            host
        } else {
            label.chars().take(40).collect()
        },
        origin,
        relay_origin,
        token,
        trusted: value.get("trusted").and_then(Value::as_bool).unwrap_or(false),
        expires_at: value.get("expires_at").and_then(Value::as_i64).unwrap_or(0),
        transport,
    })
}

/// Completa un enlace mutuo PC-a-PC iniciado desde el teléfono del usuario.
/// Devuelve `Ok(None)` cuando el otro equipo aún no aceptó (`202`), o `Ok(Some(...))` al aceptar (`200`).
pub fn exchange_peer_link(
    peer_url: &str,
    secret: &str,
    my_origin: &str,
    my_host: &str,
    my_token_for_them: &str,
) -> Result<Option<(String, String, bool, i64, Option<String>)>, String> {
    let origin = normalize_origin(peer_url).ok_or("Dirección de equipo no válida.")?;
    let my_relay = crate::relay_bridge::public_relay_origin();
    let (code, body) = http(
        &origin,
        "/v1/peer-link/exchange",
        None,
        Some(&json!({
            "secret": secret,
            "origin": my_origin,
            "relay_url": my_relay,
            "host": my_host,
            "peer_token": my_token_for_them,
        })),
    )?;
    if code == 202 {
        return Ok(None);
    }
    if code != 200 {
        return Err(explain(code, &body));
    }
    let value: Value =
        serde_json::from_str(&body).map_err(|_| "Respuesta no válida del equipo.".to_string())?;
    let token = value
        .get("token")
        .and_then(Value::as_str)
        .ok_or("Respuesta sin token.")?
        .to_string();
    let host = value
        .get("host")
        .and_then(Value::as_str)
        .unwrap_or("PC")
        .to_string();
    let trusted = value.get("trusted").and_then(Value::as_bool).unwrap_or(true);
    let expires_at = value.get("expires_at").and_then(Value::as_i64).unwrap_or(0);
    let relay_origin = value
        .get("relay_url")
        .and_then(Value::as_str)
        .and_then(normalize_origin);
    Ok(Some((token, host, trusted, expires_at, relay_origin)))
}

/// Comprueba disponibilidad y confianza del peer; recurre a `/v1/state` si no existe `/v1/hello`.
pub fn hello(peer: &Peer) -> Result<Hello, String> {
    hello_tracked(peer).map(|(h, _)| h)
}

/// Comprueba disponibilidad y devuelve también la ruta usada (`"Wi-Fi"` o `"4G"`).
pub fn hello_tracked(peer: &Peer) -> Result<(Hello, &'static str), String> {
    let (code, body, via) = http_peer_tracked(peer, "/v1/hello", None, None, 10)?;
    match code {
        200 => {
            let value: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            Ok((
                Hello {
                    trusted: value.get("trusted").and_then(Value::as_bool).unwrap_or(false),
                    expires_at: value
                        .get("expires_at")
                        .and_then(Value::as_i64)
                        .unwrap_or(peer.expires_at),
                },
                via,
            ))
        }
        404 => state_if_changed_tracked(peer, None).map(|(_, s_via)| {
            (
                Hello {
                    trusted: false,
                    expires_at: peer.expires_at,
                },
                s_via,
            )
        }),
        _ => Err(explain(code, &body)),
    }
}

/// Descarga el estado remoto completo del equipo emparejado.
pub fn state(peer: &Peer) -> Result<RemoteState, String> {
    match state_if_changed(peer, None)? {
        Some(s) => Ok(s),
        None => Err("Estado remoto vacío (304 sin caché previa).".into()),
    }
}

/// `GET /v1/state` condicional con `If-None-Match: "rev-<last_rev>"`.
/// Devuelve `Ok(None)` ante `304 Not Modified` para evitar transferencias redundantes.
pub fn state_if_changed(peer: &Peer, last_rev: Option<u64>) -> Result<Option<RemoteState>, String> {
    state_if_changed_tracked(peer, last_rev).map(|(s, _)| s)
}

/// Variante de `state_if_changed` que informa además si respondió por `"Wi-Fi"` o `"4G"`.
pub fn state_if_changed_tracked(
    peer: &Peer,
    last_rev: Option<u64>,
) -> Result<(Option<RemoteState>, &'static str), String> {
    let etag = last_rev.filter(|&r| r > 0).map(|r| format!("\"rev-{r}\""));
    let (code, body, via) = http_peer_tracked(peer, "/v1/state", None, etag.as_deref(), 10)?;
    if code == 304 {
        return Ok((None, via));
    }
    if code != 200 {
        return Err(explain(code, &body));
    }
    serde_json::from_str(&body)
        .map(|s| (Some(s), via))
        .map_err(|e| format!("Estado remoto no válido: {e}"))
}

/// Envía un respaldo compacto de hilos locales al equipo par (`POST /v1/sync/push`).
pub fn push_sync(
    peer: &Peer,
    threads: &[crate::workspace_state::SavedThread],
) -> Result<usize, String> {
    let body = json!({
        "host": this_device_label(),
        "threads": threads,
    });
    let (code, response) = http_peer(peer, "/v1/sync/push", Some(&body), None, 15)?;
    if code == 200 || code == 202 {
        let v: Value = serde_json::from_str(&response).unwrap_or(Value::Null);
        Ok(v
            .get("stored_threads")
            .and_then(Value::as_u64)
            .unwrap_or(threads.len() as u64) as usize)
    } else {
        Err(explain(code, &response))
    }
}

/// Descarga hilos y espejo guardado en el equipo par (`GET /v1/sync/pull`) para fusión sin pérdida.
pub fn pull_sync(peer: &Peer) -> Result<Vec<crate::workspace_state::SavedThread>, String> {
    let (code, response) = http_peer(peer, "/v1/sync/pull", None, None, 15)?;
    if code != 200 {
        return Err(explain(code, &response));
    }
    let v: Value = serde_json::from_str(&response)
        .map_err(|e| format!("Respuesta sync no válida: {e}"))?;
    let threads = v
        .get("threads")
        .cloned()
        .and_then(|arr| serde_json::from_value::<Vec<crate::workspace_state::SavedThread>>(arr).ok())
        .unwrap_or_default();
    Ok(threads)
}

/// Obtiene métricas acumuladas de uso y ahorro real desde un equipo emparejado (`GET /v1/stats`).
pub fn fetch_peer_stats(peer: &Peer) -> Result<crate::accounts::PeerStatsSnapshot, String> {
    let (code, response) = http_peer(peer, "/v1/stats", None, None, 6)?;
    if code != 200 {
        return Err(explain(code, &response));
    }
    serde_json::from_str(&response).map_err(|e| format!("Stats remotas no válidas: {e}"))
}

/// Encola un prompt remoto. Si `thread` no existe y se envía `project`, crea un chat nuevo allí.
pub fn send_prompt(
    peer: &Peer,
    thread: AgentId,
    text: &str,
    project: Option<&str>,
    profile: Option<PermissionProfile>,
) -> Result<AgentId, String> {
    let id = AgentId::new();
    let mut body = json!({"id": id, "thread": thread, "text": text});
    if let Some(project) = project {
        body["project"] = json!(project);
    }
    if let Some(profile) = profile.filter(|_| peer.trusted) {
        body["profile"] = json!(profile);
    }
    let (code, response) = http_peer(peer, "/v1/prompt", Some(&body), None, 10)?;
    if code == 202 || code == 200 {
        Ok(id)
    } else {
        Err(explain(code, &response))
    }
}

/// Detiene el turno en ejecución dentro de un hilo remoto (`POST /v1/stop`).
pub fn stop(peer: &Peer, thread: &str) -> Result<(), String> {
    let (code, response) = http_peer(peer, "/v1/stop", Some(&json!({"thread": thread})), None, 10)?;
    if code == 202 || code == 200 {
        Ok(())
    } else {
        Err(explain(code, &response))
    }
}
