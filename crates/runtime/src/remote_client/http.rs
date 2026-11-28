//! Transporte HTTP nativo en Rust (`http_client`) con respaldo automático LAN → Relay HTTPS.

use serde_json::Value;

use super::types::{Peer, PeerTransport};

#[cfg(test)]
fn quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Genera configuración `curl -K -` (conservada para tests de regresión).
#[cfg(test)]
pub(super) fn curl_config(
    url: &str,
    token: Option<&str>,
    body: Option<&Value>,
    timeout_secs: u32,
) -> String {
    curl_config_with_etag(url, token, body, None, timeout_secs)
}

#[cfg(test)]
pub(super) fn curl_config_with_etag(
    url: &str,
    token: Option<&str>,
    body: Option<&Value>,
    if_none_match: Option<&str>,
    timeout_secs: u32,
) -> String {
    let proto = if url.starts_with("http://") {
        "=http"
    } else {
        "=https"
    };
    let mut cfg = format!(
        "url = {}\nproto = \"{proto}\"\nsilent\nshow-error\nmax-time = {timeout_secs}\nconnect-timeout = 5\nwrite-out = \"\\n%{{http_code}}\"\n",
        quote(url)
    );
    cfg.push_str("header = \"Accept: application/json\"\n");
    if let Some(etag) = if_none_match {
        cfg.push_str(&format!(
            "header = {}\n",
            quote(&format!("If-None-Match: {etag}"))
        ));
    }
    if let Some(token) = token {
        cfg.push_str(&format!(
            "header = {}\n",
            quote(&format!("Authorization: Bearer {token}"))
        ));
    }
    if let Some(body) = body {
        cfg.push_str("header = \"Content-Type: application/json\"\n");
        cfg.push_str(&format!("data-binary = {}\n", quote(&body.to_string())));
    }
    cfg
}

#[cfg(test)]
pub(super) fn split_status(stdout: &str) -> Option<(u16, &str)> {
    let (body, code) = stdout.rsplit_once('\n')?;
    Some((code.trim().parse().ok()?, body))
}

pub(super) fn http(
    origin: &str,
    path: &str,
    token: Option<&str>,
    body: Option<&Value>,
) -> Result<(u16, String), String> {
    http_with_etag_timeout(origin, path, token, body, None, 10)
}

pub(super) fn http_with_etag_timeout(
    origin: &str,
    path: &str,
    token: Option<&str>,
    body: Option<&Value>,
    if_none_match: Option<&str>,
    timeout_secs: u32,
) -> Result<(u16, String), String> {
    let full_url = format!("{origin}{path}");
    let allow_http = full_url.starts_with("http://");
    let bearer_owned = token.map(|t| format!("Bearer {t}"));
    let mut headers: Vec<(&str, &str)> = vec![("Accept", "application/json")];
    if let Some(etag) = if_none_match {
        headers.push(("If-None-Match", etag));
    }
    if let Some(ref b) = bearer_owned {
        headers.push(("Authorization", b.as_str()));
    }
    let body_str = body.map(|b| b.to_string());
    let req = crate::http_client::HttpRequest {
        method: if body_str.is_some() { "POST" } else { "GET" },
        url: &full_url,
        headers: &headers,
        body: body_str.as_deref().map(str::as_bytes),
        content_type: body_str.as_ref().map(|_| "application/json"),
        timeout_secs: u64::from(timeout_secs.max(1)),
        connect_timeout_secs: 5,
        max_bytes: 4 * 1024 * 1024,
        allow_http,
        proxy: None,
    };
    match crate::http_client::send(&req) {
        Ok(resp) => Ok((resp.status, resp.text_lossy())),
        Err(err) => Err(format!("Sin conexión: {err}")),
    }
}

fn transport_tag_for(endpoint: &str) -> &'static str {
    if endpoint.starts_with("https://") {
        "4G"
    } else {
        "Wi-Fi"
    }
}

/// Llama a un equipo emparejado respetando `peer.transport` y devolviendo la etiqueta real (`"Wi-Fi"` o `"4G"`).
pub(super) fn http_peer_tracked(
    peer: &Peer,
    path: &str,
    body: Option<&Value>,
    if_none_match: Option<&str>,
    timeout_secs: u32,
) -> Result<(u16, String, &'static str), String> {
    match peer.transport {
        PeerTransport::RelayOnly => {
            let Some(relay) = peer.relay_endpoint() else {
                return Err("Este equipo no tiene enlace 4G Relay configurado.".into());
            };
            http_with_etag_timeout(relay, path, Some(&peer.token), body, if_none_match, timeout_secs)
                .map(|(code, text)| (code, text, "4G"))
                .map_err(|err| format!("Relay 4G: {err}"))
        }
        PeerTransport::LanOnly => http_with_etag_timeout(
            &peer.origin,
            path,
            Some(&peer.token),
            body,
            if_none_match,
            timeout_secs,
        )
        .map(|(code, text)| (code, text, transport_tag_for(&peer.origin))),
        PeerTransport::Auto => {
            let primary_timeout = if peer.relay_origin.is_some() && peer.origin.starts_with("http://") {
                timeout_secs.min(4)
            } else {
                timeout_secs
            };
            match http_with_etag_timeout(
                &peer.origin,
                path,
                Some(&peer.token),
                body,
                if_none_match,
                primary_timeout,
            ) {
                Ok((code, text)) => Ok((code, text, transport_tag_for(&peer.origin))),
                Err(lan_err) => {
                    if let Some(relay) = peer
                        .relay_origin
                        .as_deref()
                        .filter(|r| !r.is_empty() && !r.eq_ignore_ascii_case(&peer.origin))
                    {
                        http_with_etag_timeout(
                            relay,
                            path,
                            Some(&peer.token),
                            body,
                            if_none_match,
                            timeout_secs,
                        )
                        .map(|(code, text)| (code, text, "4G"))
                        .map_err(|relay_err| format!("{lan_err} · relay: {relay_err}"))
                    } else {
                        Err(lan_err)
                    }
                }
            }
        }
    }
}

/// Llama a un equipo emparejado con conmutación automática LAN → Relay cuando `peer.relay_origin` existe.
pub(super) fn http_peer(
    peer: &Peer,
    path: &str,
    body: Option<&Value>,
    if_none_match: Option<&str>,
    timeout_secs: u32,
) -> Result<(u16, String), String> {
    http_peer_tracked(peer, path, body, if_none_match, timeout_secs)
        .map(|(code, text, _)| (code, text))
}

pub(super) fn explain(code: u16, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v.get("error").and_then(Value::as_str).map(str::to_string));
    match code {
        401 => "El token ya no es válido (caducó o lo revocaron). Vuelve a emparejar.".into(),
        403 => "Código incorrecto o no hay un código activo en ese equipo.".into(),
        404 => "Ese equipo tiene una versión de Cockpit sin esta función. Actualízalo.".into(),
        413 => "El texto es demasiado largo.".into(),
        429 => detail.unwrap_or_else(|| "Código caducado, demasiados intentos o cola llena.".into()),
        _ => detail
            .map(|d| format!("Error {code}: {d}"))
            .unwrap_or_else(|| format!("Error HTTP {code}")),
    }
}
