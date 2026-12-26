//! Flujos de emparejamiento OTP (`/v1/pair`), intercambio mutuo PC-a-PC y saneamiento de prompts.

use std::net::{IpAddr, Ipv6Addr};
use std::time::{Duration, Instant};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::Mac;
use http_body_util::Full;
use hyper::body::Bytes;
use hyper::{Response, StatusCode};
use orchestrator_core::AgentId;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::security::{audit, ct_eq, mac, normalize_otp, reply};
use super::types::{DESKTOP_CLIENT, Device, Prompt, State, store};

fn record_rate_fail(state: &mut State, key: IpAddr, now_instant: Instant) {
    if state.failed_pairs_by_ip.len() >= 512 {
        state.failed_pairs_by_ip.retain(|_, (_, until)| *until > now_instant);
    }
    let entry = state
        .failed_pairs_by_ip
        .entry(key)
        .or_insert((0, now_instant + Duration::from_secs(900)));
    entry.0 = entry.0.saturating_add(1);
    entry.1 = now_instant + Duration::from_secs(900);
}

fn peer_link_rate_key(base: IpAddr) -> IpAddr {
    let mut h = Sha256::new();
    h.update(b"cockpit-peer-link-rl-v1:");
    h.update(base.to_string().as_bytes());
    let digest = h.finalize();
    let mut octets = [0u8; 16];
    octets[0] = 0x20;
    octets[1] = 0x01;
    octets[2] = 0x0d;
    octets[3] = 0xb8;
    octets[4] = 0x00;
    octets[5] = 0x01;
    octets[6..16].copy_from_slice(&digest[..10]);
    IpAddr::V6(Ipv6Addr::from(octets))
}

/// Procesa `POST /v1/pair` con protección contra fuerza bruta por IP y ventana de gracia de 30s.
pub(super) fn pair(state: &mut State, value: &Value, peer_ip: IpAddr) -> Response<Full<Bytes>> {
    let now_instant = Instant::now();
    if let Some(&(fails, until)) = state.failed_pairs_by_ip.get(&peer_ip) {
        if until > now_instant && fails >= 5 {
            audit(None, "pair_ip_locked", None);
            return reply(
                StatusCode::TOO_MANY_REQUESTS,
                json!({"error":"IP bloqueada temporalmente (15 min) por demasiados intentos fallidos."}),
            );
        }
        if until <= now_instant {
            state.failed_pairs_by_ip.remove(&peer_ip);
        }
    }
    let record_ip_fail = |state: &mut State| {
        record_rate_fail(state, peer_ip, now_instant);
    };
    let Some(raw_otp) = value.get("otp").and_then(Value::as_str) else {
        record_ip_fail(state);
        audit(None, "pair_failed", None);
        return reply(
            StatusCode::FORBIDDEN,
            json!({"error":"Falta el código de 8 dígitos."}),
        );
    };
    let Some(candidate) = normalize_otp(raw_otp) else {
        record_ip_fail(state);
        audit(None, "pair_failed", None);
        return reply(
            StatusCode::FORBIDDEN,
            json!({"error":"El código debe tener exactamente 8 dígitos."}),
        );
    };
    if state.pairing.is_none() && state.previous_pairing.is_none() {
        record_ip_fail(state);
        return reply(
            StatusCode::FORBIDDEN,
            json!({"error":"No hay un código QR activo. Genera uno nuevo en Cockpit."}),
        );
    }

    let mut matched_trusted: Option<bool> = None;
    let mut saw_expired = false;
    let mut saw_too_many = false;

    if let Some(pairing) = state.pairing.as_mut() {
        if pairing.until <= now_instant {
            saw_expired = true;
        } else if pairing.attempts >= 5 {
            saw_too_many = true;
        } else {
            pairing.attempts += 1;
            if ct_eq(&candidate, &pairing.otp) {
                matched_trusted = Some(pairing.trusted);
            }
        }
    }

    if matched_trusted.is_none()
        && let Some(prev) = state.previous_pairing.as_mut()
        && prev.until > now_instant
        && prev.attempts < 5
    {
        prev.attempts += 1;
        if ct_eq(&candidate, &prev.otp) {
            matched_trusted = Some(prev.trusted);
        }
    }

    let Some(trusted_code) = matched_trusted else {
        record_ip_fail(state);
        if saw_too_many {
            return reply(
                StatusCode::TOO_MANY_REQUESTS,
                json!({"error":"Demasiados intentos. Genera un nuevo código QR en tu PC."}),
            );
        }
        if saw_expired {
            return reply(
                StatusCode::TOO_MANY_REQUESTS,
                json!({"error":"El código QR caducó (120 s). Genera uno nuevo en tu PC."}),
            );
        }
        audit(None, "pair_failed", None);
        return reply(
            StatusCode::FORBIDDEN,
            json!({"error":"El código de 8 dígitos no coincide con el de tu PC."}),
        );
    };
    let desktop = value.get("client").and_then(Value::as_str) == Some(DESKTOP_CLIENT);
    let id = AgentId::new();
    let token = URL_SAFE_NO_PAD
        .encode([AgentId::new().0.into_bytes(), AgentId::new().0.into_bytes()].concat());
    let now = chrono::Utc::now().timestamp();
    let mut devices = state
        .devices
        .iter()
        .filter(|d| d.expires_at > now)
        .cloned()
        .collect::<Vec<_>>();
    if devices.len() >= 20 {
        return reply(
            StatusCode::TOO_MANY_REQUESTS,
            json!({"error":"Límite de dispositivos emparejados alcanzado."}),
        );
    }
    let label = value
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or(if desktop { "Cockpit" } else { "Móvil" })
        .chars()
        .take(60)
        .collect();
    let trusted = trusted_code;
    let expires_at = now + 30 * 86_400;
    let (mesh_key_raw, mesh_key_b64) = crate::mesh_crypto::generate_mesh_key();
    let mesh_key_enc =
        crate::mesh_crypto::wrap_key_at_rest(&state.secret, &id.to_string(), &mesh_key_raw)
            .unwrap_or_default();
    devices.push(Device {
        id,
        label,
        signature: URL_SAFE_NO_PAD.encode(mac(&state.secret, &token).finalize().into_bytes()),
        expires_at,
        client: if desktop { DESKTOP_CLIENT.into() } else { String::new() },
        trusted,
        mesh_key_enc,
    });
    if store("remote_devices.json", &devices).is_err() {
        return reply(
            StatusCode::SERVICE_UNAVAILABLE,
            json!({"error":"No se pudo guardar el dispositivo emparejado."}),
        );
    }
    state.devices = devices;
    state.pairing = None;
    state.previous_pairing = None;
    state.failed_pairs_by_ip.remove(&peer_ip);
    audit(Some(id), "pair", None);
    let host = crate::remote_client::this_device_label();
    let relay_url = crate::relay_bridge::public_relay_origin();
    let node_id = crate::p2p_iroh::load_or_create_identity().node_id;
    reply(
        StatusCode::OK,
        json!({
            "device_id": id.to_string(),
            "token": token,
            "mesh_key": mesh_key_b64,
            "mesh_version": crate::mesh_crypto::MESH_VERSION,
            "trusted": trusted,
            "expires_at": expires_at,
            "host": host,
            "relay_url": relay_url,
            "node_id": node_id,
        }),
    )
}

/// Procesa `POST /v1/peer-link/exchange` para completar el intercambio mutuo entre dos PCs.
pub(super) fn exchange_peer_link_inbound(
    state: &mut State,
    value: &Value,
    rate_key: IpAddr,
) -> Response<Full<Bytes>> {
    let now_inst = Instant::now();
    let rl_key = peer_link_rate_key(rate_key);
    if let Some(&(fails, until)) = state.failed_pairs_by_ip.get(&rl_key) {
        if until > now_inst && fails >= 5 {
            audit(None, "peer_link_rate_limited", None);
            return reply(
                StatusCode::TOO_MANY_REQUESTS,
                json!({"error":"Demasiados intentos fallidos de enlace. Espera 15 minutos."}),
            );
        }
        if until <= now_inst {
            state.failed_pairs_by_ip.remove(&rl_key);
        }
    }
    let secret = value.get("secret").and_then(Value::as_str).map(str::trim).unwrap_or_default();
    let raw_origin = value.get("origin").and_then(Value::as_str).unwrap_or_default();
    let peer_token = value.get("peer_token").and_then(Value::as_str).map(str::trim).unwrap_or_default();
    let peer_host = value
        .get("host")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Cockpit")
        .chars()
        .take(60)
        .collect::<String>();
    if secret.len() < 24 || peer_token.len() != 43 {
        record_rate_fail(state, rl_key, now_inst);
        return reply(StatusCode::BAD_REQUEST, json!({"error":"Parámetros de enlace no válidos."}));
    }
    let Some(origin) = crate::remote_client::normalize_origin(raw_origin) else {
        record_rate_fail(state, rl_key, now_inst);
        return reply(StatusCode::BAD_REQUEST, json!({"error":"Dirección de origen no válida."}));
    };
    state.peer_links.retain(|l| l.until > now_inst);
    let Some(pos) = state.peer_links.iter().position(|l| ct_eq(&l.secret, secret)) else {
        record_rate_fail(state, rl_key, now_inst);
        audit(None, "peer_link_secret_failed", None);
        return reply(StatusCode::FORBIDDEN, json!({"error":"Solicitud de enlace no encontrada o caducada."}));
    };
    if !origin.eq_ignore_ascii_case(&state.peer_links[pos].peer_url) {
        record_rate_fail(state, rl_key, now_inst);
        audit(None, "peer_link_origin_mismatch", None);
        return reply(
            StatusCode::FORBIDDEN,
            json!({"error":"El origen del equipo no coincide con el enlace propuesto."}),
        );
    }
    if !state.peer_links[pos].accepted {
        return reply(StatusCode::ACCEPTED, json!({"waiting":true}));
    }
    let now = chrono::Utc::now().timestamp();
    let mut devices = state
        .devices
        .iter()
        .filter(|d| d.expires_at > now)
        .cloned()
        .collect::<Vec<_>>();
    if devices.len() >= 20 {
        return reply(
            StatusCode::TOO_MANY_REQUESTS,
            json!({"error":"Límite de dispositivos emparejados alcanzado."}),
        );
    }
    let link = state.peer_links.remove(pos);
    let dev_id = AgentId::new();
    let token_for_them = URL_SAFE_NO_PAD
        .encode([AgentId::new().0.into_bytes(), AgentId::new().0.into_bytes()].concat());
    let expires_at = now + 30 * 86_400;
    let sig = URL_SAFE_NO_PAD.encode(mac(&state.secret, &token_for_them).finalize().into_bytes());
    let (mesh_key_raw, mesh_key_b64) = crate::mesh_crypto::generate_mesh_key();
    let mesh_key_enc =
        crate::mesh_crypto::wrap_key_at_rest(&state.secret, &dev_id.to_string(), &mesh_key_raw)
            .unwrap_or_default();
    devices.push(Device {
        id: dev_id,
        label: peer_host.clone(),
        signature: sig,
        expires_at,
        client: DESKTOP_CLIENT.into(),
        trusted: link.trusted,
        mesh_key_enc,
    });
    if store("remote_devices.json", &devices).is_err() {
        return reply(
            StatusCode::SERVICE_UNAVAILABLE,
            json!({"error":"No se pudo guardar el dispositivo emparejado."}),
        );
    }
    state.devices = devices;
    state.failed_pairs_by_ip.remove(&rl_key);
    let peer_relay = value
        .get("relay_url")
        .and_then(Value::as_str)
        .and_then(crate::remote_client::normalize_origin);
    let peer = crate::remote_client::Peer {
        id: AgentId::new().to_string(),
        label: peer_host,
        origin,
        relay_origin: peer_relay,
        token: peer_token.to_string(),
        trusted: link.trusted,
        expires_at,
        transport: crate::remote_client::PeerTransport::Auto,
    };
    let _ = crate::remote_client::upsert_peer(peer);
    audit(Some(dev_id), "peer_link_exchanged", None);
    let my_host = crate::remote_client::this_device_label();
    let my_relay = crate::relay_bridge::public_relay_origin();
    reply(
        StatusCode::OK,
        json!({
            "ok": true,
            "device_id": dev_id.to_string(),
            "token": token_for_them,
            "mesh_key": mesh_key_b64,
            "mesh_version": crate::mesh_crypto::MESH_VERSION,
            "host": my_host,
            "relay_url": my_relay,
            "trusted": link.trusted,
            "expires_at": expires_at,
        }),
    )
}

/// Valida y limpia un prompt entrante evitando escalado de privilegios desde dispositivos no confiables.
pub(super) fn sanitize_prompt(mut prompt: Prompt, caller: &Device) -> Option<Prompt> {
    let att_root = crate::skills::app_data_dir().join("attachments");
    let att_root_canon = std::fs::canonicalize(&att_root).ok();
    if !prompt.attachments.is_empty() {
        prompt.attachments = prompt
            .attachments
            .into_iter()
            .take(6)
            .filter_map(|raw| {
                let root = att_root_canon.as_ref()?;
                let canon = std::fs::canonicalize(raw.trim()).ok()?;
                if canon.is_file() && canon.starts_with(root) {
                    Some(canon.to_string_lossy().into_owned())
                } else {
                    None
                }
            })
            .collect();
    }
    if (prompt.text.trim().is_empty() && prompt.attachments.is_empty()) || prompt.text.len() > 24_000 {
        return None;
    }
    if prompt.text.trim().is_empty() && !prompt.attachments.is_empty() {
        prompt.text = "Adjunto".to_string();
    }
    let is_desktop = caller.client == DESKTOP_CLIENT;
    prompt.via = is_desktop.then(|| DESKTOP_CLIENT.to_string());
    if !caller.trusted {
        prompt.profile = None;
    }
    if !is_desktop && !caller.trusted {
        prompt.project = None;
    }
    if let Some(proj) = prompt.project.as_mut() {
        *proj = proj.trim().to_string();
        if proj.is_empty() || proj.len() > 512 {
            prompt.project = None;
        }
    }
    if let Some(m) = prompt.model.as_mut() {
        *m = m.trim().chars().take(120).collect();
        if m.is_empty() {
            prompt.model = None;
        }
    }
    if let Some(e) = prompt.effort.as_mut() {
        *e = e.trim().to_ascii_lowercase();
        if !matches!(e.as_str(), "auto" | "low" | "medium" | "high" | "xhigh" | "max") {
            prompt.effort = None;
        }
    }
    Some(prompt)
}
