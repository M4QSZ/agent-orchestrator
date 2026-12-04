//! Despachador de rutas `POST /v1/*` para prompts, sincronización, enlaces PC-a-PC y control remoto.

use std::net::IpAddr;
use std::time::{Duration, Instant};

use http_body_util::Full;
use hyper::body::Bytes;
use hyper::{Method, Response, StatusCode};
use orchestrator_core::AgentId;
use serde_json::{Value, json};

use crate::skills::app_data_dir;

use super::pairing::{exchange_peer_link_inbound, pair, sanitize_prompt};
use super::security::{audit, ct_eq, device, reply};
use super::types::{
    Action, DeviceRequest, DeviceResponse, PendingPeerLink, Prompt, Remote, store,
};

impl Remote {
    /// Despacha una llamada a la API `/v1/*` (tanto directa como desencapsulada desde `/v1/mesh`).
    pub(super) async fn dispatch_api(
        &self,
        method: Method,
        path: &str,
        query: &str,
        token: Option<&str>,
        body_value: Option<Value>,
        client_etag: Option<&str>,
        peer_ip: IpAddr,
    ) -> Response<Full<Bytes>> {
        if method == Method::GET {
            if let Some(resp) = self.dispatch_get(path, query, token, client_etag).await {
                return resp;
            }
            return reply(StatusCode::NOT_FOUND, Value::Null);
        }
        if method != Method::POST {
            return reply(StatusCode::NOT_FOUND, Value::Null);
        }
        let Some(value) = body_value else {
            return reply(StatusCode::BAD_REQUEST, Value::Null);
        };
        if path == "/v1/sync/push" {
            return self.handle_sync_push(token, value).await;
        }
        if path == "/v1/peers/dispatch" {
            return self.handle_peers_dispatch(token, value).await;
        }
        let mut state = self.lock_state();
        if path == "/v1/pair" {
            return pair(&mut state, &value, peer_ip);
        }
        if path == "/v1/peer-link/exchange" {
            return exchange_peer_link_inbound(&mut state, &value);
        }
        let Some(caller) = device(&state, token).cloned() else {
            return reply(
                StatusCode::UNAUTHORIZED,
                json!({"error":"emparejamiento requerido"}),
            );
        };
        let device_id = caller.id;
        match path {
            "/v1/prompt" => {
                let Some(prompt) = serde_json::from_value::<Prompt>(value)
                    .ok()
                    .and_then(|prompt| sanitize_prompt(prompt, &caller))
                else {
                    return reply(StatusCode::BAD_REQUEST, Value::Null);
                };
                if state.recent.contains(&prompt.id)
                    || state
                        .actions
                        .iter()
                        .any(|a| matches!(a, Action::Prompt(existing) if existing.id == prompt.id))
                {
                    return reply(StatusCode::ACCEPTED, json!({"id":prompt.id}));
                }
                if state.actions.len() >= 48 {
                    return reply(StatusCode::TOO_MANY_REQUESTS, json!({"error":"cola llena"}));
                }
                let mut pending = state
                    .actions
                    .iter()
                    .filter_map(|action| match action {
                        Action::Prompt(p) => Some(p),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                pending.push(&prompt);
                if store("remote_inbox.json", &pending).is_err() {
                    return reply(
                        StatusCode::SERVICE_UNAVAILABLE,
                        json!({"error":"no se pudo guardar"}),
                    );
                }
                let id = prompt.id;
                state.actions.push_back(Action::Prompt(prompt));
                audit(Some(device_id), "prompt", Some(id));
                reply(StatusCode::ACCEPTED, json!({"id":id}))
            }
            "/v1/steer" => {
                let Some(thread) = value
                    .get("thread")
                    .and_then(Value::as_str)
                    .and_then(AgentId::from_uuid_str)
                else {
                    return reply(StatusCode::BAD_REQUEST, Value::Null);
                };
                let text = value
                    .get("text")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or_default()
                    .to_string();
                if text.is_empty() || text.len() > 4_000 {
                    return reply(StatusCode::BAD_REQUEST, Value::Null);
                }
                let _ = crate::coordination::send_peer_message(
                    "user",
                    &thread.to_string(),
                    "steer",
                    &text,
                );
                state.actions.push_front(Action::Steer { thread, text });
                audit(Some(device_id), "steer", Some(thread));
                reply(StatusCode::ACCEPTED, json!({"ok":true}))
            }
            "/v1/peer-link/propose" => {
                let secret = value.get("secret").and_then(Value::as_str).map(str::trim).unwrap_or_default();
                let raw_peer_url = value.get("peer_url").and_then(Value::as_str).unwrap_or_default();
                let Some(peer_url) = crate::remote_client::normalize_origin(raw_peer_url) else {
                    return reply(StatusCode::BAD_REQUEST, json!({"error":"Dirección de equipo remoto no válida."}));
                };
                if secret.len() < 24 || secret.len() > 160 {
                    return reply(StatusCode::BAD_REQUEST, json!({"error":"Secreto de enlace no válido."}));
                }
                let peer_host = value
                    .get("peer_host")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Otra PC")
                    .chars()
                    .take(60)
                    .collect::<String>();
                let trusted = caller.trusted
                    && value.get("trusted").and_then(Value::as_bool).unwrap_or(false);
                let now = Instant::now();
                state.peer_links.retain(|l| l.until > now && !ct_eq(&l.secret, secret));
                if state.peer_links.len() >= 8 {
                    state.peer_links.remove(0);
                }
                state.peer_links.push(PendingPeerLink {
                    secret: secret.to_string(),
                    peer_url,
                    peer_host,
                    requested_by: caller.label.clone(),
                    trusted,
                    accepted: false,
                    until: now + Duration::from_secs(300),
                });
                audit(Some(device_id), "peer_link_proposed", None);
                reply(StatusCode::ACCEPTED, json!({"ok":true}))
            }
            "/v1/stop" => {
                let Some(thread) = value
                    .get("thread")
                    .and_then(Value::as_str)
                    .and_then(AgentId::from_uuid_str)
                else {
                    return reply(StatusCode::BAD_REQUEST, Value::Null);
                };
                if state.actions.len() >= 48 {
                    return reply(StatusCode::TOO_MANY_REQUESTS, Value::Null);
                }
                state.actions.push_front(Action::Stop(thread));
                audit(Some(device_id), "stop", Some(thread));
                reply(StatusCode::ACCEPTED, Value::Null)
            }
            "/v1/device/request" => {
                let title = value
                    .get("title")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or_default()
                    .chars()
                    .take(120)
                    .collect::<String>();
                if title.is_empty() {
                    return reply(StatusCode::BAD_REQUEST, json!({"error":"title requerido"}));
                }
                let kind = value.get("kind").and_then(Value::as_str).unwrap_or("approve").chars().take(32).collect();
                let body_txt = value.get("body").and_then(Value::as_str).unwrap_or_default().chars().take(2_000).collect();
                let options = value
                    .get("options")
                    .and_then(Value::as_array)
                    .map(|arr| arr.iter().filter_map(Value::as_str).take(4).map(|s| s.chars().take(40).collect()).collect())
                    .unwrap_or_default();
                let req = DeviceRequest {
                    id: AgentId::new().to_string(),
                    kind,
                    title,
                    body: body_txt,
                    options,
                    created_at: chrono::Utc::now().timestamp(),
                };
                let req_id = req.id.clone();
                if state.device_requests.len() >= 24 {
                    state.device_requests.pop_front();
                }
                state.device_requests.push_back(req.clone());
                crate::relay_bridge::notify_mobile_push(&req.title, &req.body, &req.kind);
                audit(Some(device_id), "device_request", None);
                reply(StatusCode::ACCEPTED, json!({"ok":true,"id":req_id}))
            }
            "/v1/push/register" => {
                let platform = value
                    .get("platform")
                    .and_then(Value::as_str)
                    .unwrap_or("mobile")
                    .chars()
                    .take(24)
                    .collect::<String>();
                let push_token = value
                    .get("push_token")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .trim()
                    .chars()
                    .take(512)
                    .collect::<String>();
                let raw_webhook = value
                    .get("webhook_url")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .trim()
                    .chars()
                    .take(512)
                    .collect::<String>();
                let webhook_url = if raw_webhook.is_empty() {
                    String::new()
                } else {
                    let valid_hook = raw_webhook
                        .strip_prefix("https://")
                        .filter(|rest| !rest.contains('@') && !rest.contains('\\') && !rest.chars().any(char::is_whitespace))
                        .and_then(|rest| rest.split(['/', '?', '#']).next())
                        .map(|auth| auth.split(':').next().unwrap_or(auth).to_ascii_lowercase())
                        .is_some_and(|h| {
                            !h.is_empty()
                                && h.contains('.')
                                && h != "localhost"
                                && !h.ends_with(".local")
                                && !h.ends_with(".internal")
                                && !h.ends_with(".localhost")
                                && !h.starts_with('[')
                                && h.parse::<IpAddr>()
                                    .map(|ip| !super::security::is_allowed_remote_ip(ip))
                                    .unwrap_or(true)
                        });
                    if !valid_hook {
                        return reply(StatusCode::BAD_REQUEST, json!({"error":"webhook_url debe ser HTTPS público"}));
                    }
                    raw_webhook
                };
                let mut regs: Vec<Value> = super::types::load::<Vec<Value>>("remote_push_tokens.json")
                    .unwrap_or_default();
                let dev_str = device_id.to_string();
                regs.retain(|r| r.get("device_id").and_then(Value::as_str) != Some(dev_str.as_str()));
                regs.push(json!({
                    "device_id": dev_str,
                    "label": caller.label,
                    "platform": platform,
                    "push_token": push_token,
                    "webhook_url": webhook_url,
                    "updated_at_utc": chrono::Utc::now().timestamp(),
                }));
                let _ = store("remote_push_tokens.json", &regs);
                crate::relay_bridge::forward_push_registration(
                    &device_id.to_string(),
                    &platform,
                    &push_token,
                    &webhook_url,
                );
                audit(Some(device_id), "push_register", None);
                reply(StatusCode::OK, json!({"ok":true}))
            }
            "/v1/approvals/decide" => {
                let req_id = value
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or_default()
                    .to_string();
                let raw_dec = value
                    .get("decision")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let Some(decision) = crate::approvals::ApprovalDecision::parse(raw_dec) else {
                    return reply(
                        StatusCode::BAD_REQUEST,
                        json!({"error":"decision inválida (usa allow_once, allow_session o deny)"}),
                    );
                };
                if req_id.is_empty() {
                    return reply(StatusCode::BAD_REQUEST, json!({"error":"id requerido"}));
                }
                let by = format!("{} (remoto)", caller.label);
                drop(state);
                match crate::approvals::decide_approval(&req_id, decision, &by) {
                    Ok(updated) => {
                        audit(Some(device_id), "approval_decide", None);
                        reply(StatusCode::OK, json!({"ok":true,"approval":updated}))
                    }
                    Err(e) => reply(StatusCode::NOT_FOUND, json!({"error":e})),
                }
            }
            "/v1/device/respond" => {
                let req_id = value.get("request_id").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_string();
                if req_id.is_empty() {
                    return reply(StatusCode::BAD_REQUEST, json!({"error":"request_id requerido"}));
                }
                let approved = value.get("approved").and_then(Value::as_bool).unwrap_or(true);
                let text = value.get("text").and_then(Value::as_str).unwrap_or_default().chars().take(8_000).collect();
                state.device_requests.retain(|r| r.id != req_id);
                if state.device_responses.len() >= 32 {
                    state.device_responses.pop_front();
                }
                state.device_responses.push_back(DeviceResponse {
                    request_id: req_id.clone(),
                    device_label: caller.label.clone(),
                    approved,
                    text,
                    responded_at: chrono::Utc::now().timestamp(),
                });
                audit(Some(device_id), "device_respond", None);
                reply(StatusCode::OK, json!({"ok":true,"request_id":req_id}))
            }
            _ => reply(StatusCode::NOT_FOUND, Value::Null),
        }
    }

    async fn handle_sync_push(&self, token: Option<&str>, value: Value) -> Response<Full<Bytes>> {
        let caller_id = {
            let state = self.lock_state();
            match device(&state, token) {
                Some(d) => d.id.to_string(),
                None => return reply(StatusCode::UNAUTHORIZED, json!({"error":"emparejamiento requerido"})),
            }
        };
        let Some(threads) = value
            .get("threads")
            .cloned()
            .and_then(|v| serde_json::from_value::<Vec<crate::workspace_state::SavedThread>>(v).ok())
        else {
            return reply(StatusCode::BAD_REQUEST, json!({"error":"threads inválidos"}));
        };
        let res = tokio::task::spawn_blocking(move || {
            crate::workspace_state::save_peer_mirror_in(&app_data_dir(), &caller_id, &threads)
        })
        .await;
        match res {
            Ok(Ok(stored)) => reply(
                StatusCode::OK,
                json!({"ok":true,"stored_threads":stored,"ts":chrono::Utc::now().timestamp()}),
            ),
            Ok(Err(e)) => reply(StatusCode::INTERNAL_SERVER_ERROR, json!({"error":e})),
            Err(e) => reply(StatusCode::INTERNAL_SERVER_ERROR, json!({"error":e.to_string()})),
        }
    }

    async fn handle_peers_dispatch(&self, token: Option<&str>, value: Value) -> Response<Full<Bytes>> {
        {
            let state = self.lock_state();
            if device(&state, token).is_none() {
                return reply(StatusCode::UNAUTHORIZED, json!({"error":"emparejamiento requerido"}));
            }
        }
        let peer_id = value.get("peer_id").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let text = value.get("text").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let project = value.get("project").and_then(Value::as_str).map(str::to_string);
        if peer_id.is_empty() || text.is_empty() {
            return reply(StatusCode::BAD_REQUEST, json!({"error":"peer_id y text requeridos"}));
        }
        let peers = crate::remote_client::load_peers();
        let Some(peer) = peers.into_iter().find(|p| p.id == peer_id || p.label == peer_id) else {
            return reply(StatusCode::NOT_FOUND, json!({"error":"equipo no encontrado"}));
        };
        let thread = AgentId::new();
        match tokio::task::spawn_blocking(move || {
            crate::remote_client::send_prompt(&peer, thread, &text, project.as_deref(), None)
        })
        .await
        {
            Ok(Ok(id)) => reply(StatusCode::ACCEPTED, json!({"ok":true,"id":id})),
            Ok(Err(e)) => reply(StatusCode::BAD_GATEWAY, json!({"error":e})),
            Err(e) => reply(StatusCode::INTERNAL_SERVER_ERROR, json!({"error":e.to_string()})),
        }
    }
}
