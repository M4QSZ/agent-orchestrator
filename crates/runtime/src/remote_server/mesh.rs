//! Procesamiento de sobres cifrados de extremo a extremo Cockpit Mesh (`POST /v1/mesh`).

use std::net::IpAddr;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::Mac;
use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper::{Method, Response, StatusCode};
use serde_json::{Value, json};

use super::security::{mac, reply};
use super::types::Remote;

#[derive(serde::Deserialize)]
struct MeshEnvelopeInnerRequest {
    method: String,
    path: String,
    token: String,
    #[serde(default)]
    body: Option<Value>,
    #[serde(default)]
    if_none_match: Option<String>,
}

#[derive(serde::Serialize)]
struct MeshEnvelopeInnerResponse {
    status: u16,
    content_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    body: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    body_b64: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    etag: Option<String>,
}

impl Remote {
    /// Abre un sobre E2EE AES-GCM, valida el HMAC Bearer interno y la caché anti-replay,
    /// despacha la ruta interna `/v1/*` y sella la respuesta cifrada ligada al nonce de entrada.
    pub(super) async fn handle_mesh_envelope(
        &self,
        raw_body: &[u8],
        peer_ip: IpAddr,
    ) -> Response<Full<Bytes>> {
        use crate::mesh_crypto::{
            MESH_VERSION, MeshRequestEnvelope, MeshResponseEnvelope, open_json, req_aad, req_aad_mobile_legacy, res_aad,
            seal_json, unwrap_key_at_rest,
        };
        let Ok(env) = serde_json::from_slice::<MeshRequestEnvelope>(raw_body) else {
            return reply(StatusCode::BAD_REQUEST, json!({"error":"sobre E2EE inválido"}));
        };
        if env.v != MESH_VERSION {
            return reply(StatusCode::BAD_REQUEST, json!({"error":"versión Cockpit Mesh no soportada"}));
        }
        let now = chrono::Utc::now().timestamp();
        let node_id = crate::p2p_iroh::load_or_create_identity().node_id;
        let (mesh_key, expected_sig, host_secret) = {
            let state = self.lock_state();
            if let Err(reason) = state.mesh_replay.peek(&env.dev, &env.nonce, env.ts, now) {
                return reply(StatusCode::UNAUTHORIZED, json!({"error": reason}));
            }
            let Some(dev) = state.devices.iter().find(|d| {
                d.id.to_string() == env.dev && d.expires_at > now && !d.mesh_key_enc.is_empty()
            }) else {
                return reply(
                    StatusCode::UNAUTHORIZED,
                    json!({"error":"dispositivo revocado o sin clave Cockpit Mesh"}),
                );
            };
            let Ok(key) = unwrap_key_at_rest(&state.secret, &env.dev, &dev.mesh_key_enc) else {
                return reply(StatusCode::UNAUTHORIZED, json!({"error":"clave E2EE inválida"}));
            };
            (key, dev.signature.clone(), state.secret.clone())
        };

        let aad = req_aad(&node_id, &env.dev, env.ts, &env.nonce);
        let legacy_aad = req_aad_mobile_legacy(&node_id, &env.dev, env.ts);
        let open = |aad: &str| {
            open_json::<MeshEnvelopeInnerRequest>(&mesh_key, aad.as_bytes(), &env.nonce, &env.ct)
        };
        let Ok(inner) = open(&aad).or_else(|_| open(&legacy_aad)) else {
            return reply(StatusCode::UNAUTHORIZED, json!({"error":"autenticación E2EE falló"}));
        };

        let sig_ok = inner.token.len() == 43
            && URL_SAFE_NO_PAD
                .decode(&expected_sig)
                .ok()
                .is_some_and(|sig| mac(&host_secret, &inner.token).verify_slice(&sig).is_ok());
        if !sig_ok {
            return reply(StatusCode::UNAUTHORIZED, json!({"error":"token de dispositivo inválido"}));
        }
        {
            let mut state = self.lock_state();
            if let Err(reason) = state.mesh_replay.check_and_record(&env.dev, &env.nonce, env.ts, now) {
                return reply(StatusCode::UNAUTHORIZED, json!({"error": reason}));
            }
        }

        let (inner_path, inner_query) = match inner.path.split_once('?') {
            Some((p, q)) => (p, q),
            None => (inner.path.as_str(), ""),
        };
        if !inner_path.starts_with("/v1/") || inner_path == "/v1/mesh" || inner_path == "/v1/pair" {
            return reply(StatusCode::BAD_REQUEST, json!({"error":"ruta interna no permitida"}));
        }
        let method = match inner.method.to_ascii_uppercase().as_str() {
            "GET" => Method::GET,
            "POST" => Method::POST,
            _ => return reply(StatusCode::METHOD_NOT_ALLOWED, json!({"error":"método no permitido"})),
        };
        let inner_body = if method == Method::POST {
            Some(inner.body.unwrap_or(Value::Null))
        } else {
            None
        };

        let resp = self
            .dispatch_api(
                method,
                inner_path,
                inner_query,
                Some(inner.token.as_str()),
                inner_body,
                inner.if_none_match.as_deref(),
                peer_ip,
            )
            .await;

        let status = resp.status().as_u16();
        let etag = resp
            .headers()
            .get("etag")
            .and_then(|h| h.to_str().ok())
            .map(str::to_string);
        let content_type = resp
            .headers()
            .get("content-type")
            .and_then(|h| h.to_str().ok())
            .unwrap_or("application/json; charset=utf-8")
            .to_string();
        let resp_bytes = resp
            .into_body()
            .collect()
            .await
            .map(|c| c.to_bytes())
            .unwrap_or_default();
        let is_binary = content_type.starts_with("image/")
            || content_type == "application/octet-stream"
            || content_type == "application/pdf"
            || content_type.starts_with("application/vnd.")
            || content_type == "application/rtf"
            || content_type == "application/zip";
        let inner_resp = if is_binary {
            MeshEnvelopeInnerResponse {
                status,
                content_type,
                body: None,
                body_b64: Some(URL_SAFE_NO_PAD.encode(&resp_bytes)),
                etag,
            }
        } else {
            MeshEnvelopeInnerResponse {
                status,
                content_type,
                body: Some(String::from_utf8_lossy(&resp_bytes).into_owned()),
                body_b64: None,
                etag,
            }
        };
        let resp_ts = chrono::Utc::now().timestamp();
        let r_aad = res_aad(&node_id, &env.dev, resp_ts, &env.nonce);
        let Ok((resp_nonce, resp_ct)) = seal_json(&mesh_key, r_aad.as_bytes(), &inner_resp) else {
            return reply(StatusCode::INTERNAL_SERVER_ERROR, json!({"error":"error cifrando respuesta"}));
        };
        let out = MeshResponseEnvelope {
            v: MESH_VERSION,
            ts: resp_ts,
            nonce: resp_nonce,
            ct: resp_ct,
        };
        reply(StatusCode::OK, serde_json::to_value(out).unwrap_or(Value::Null))
    }
}
