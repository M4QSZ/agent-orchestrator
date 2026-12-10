//! Cliente nativo Rust para **Meta WhatsApp Business Cloud API (v23.0)** + Relay Webhook Sync + Coexistence.
//!
//! 100% multiplataforma (Windows/macOS/Linux) sobre `crate::http_client` (`ureq` + `rustls`),
//! sin procesos secundarios ni dependencias externas.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::http_client::{self, HttpRequest};

use super::store::{
    self, NewMessageRecord, attach_media_and_transcript, check_24h_window, check_rate_limit,
    get_draft, record_outbound_send, save_draft, set_draft_status, update_message_status,
    upsert_message,
};
use super::types::{
    WaDraft, WhatsAppConfig, media_dir, normalize_phone, now_utc_secs,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngestReport {
    pub inserted_messages: usize,
    pub updated_statuses: usize,
    pub tainted_messages: usize,
    pub security_alerts: Vec<String>,
    pub audio_media_ids: Vec<String>,
    pub downloaded_media: Vec<String>,
    pub transcriptions: Vec<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelayWebhookSetup {
    pub webhook_url: String,
    pub hmac_enabled: bool,
    pub verify_token_configured: bool,
    pub next_steps: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SendOutcome {
    pub sent: bool,
    pub awaiting_confirmation: bool,
    pub draft: Option<WaDraft>,
    pub wa_msg_id: Option<String>,
    pub to_phone: String,
    pub kind: String,
    pub window_24h_open: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadedMedia {
    pub media_id: String,
    pub local_path: String,
    pub mime_type: String,
    pub size_bytes: usize,
    pub transcript: Option<String>,
    pub security_flags: Vec<String>,
}

fn require_cloud_creds(cfg: &WhatsAppConfig) -> Result<(String, String, String), String> {
    let phone_id = cfg.effective_phone_id();
    let token = cfg.effective_token();
    if phone_id.is_empty() || token.is_empty() {
        return Err(
            "Faltan credenciales de Meta Cloud API (`phone_number_id` y `access_token`). Configúralas con `cockpit_whatsapp(action:'setup', phone_number_id, access_token)` o variables `WHATSAPP_PHONE_NUMBER_ID` / `WHATSAPP_ACCESS_TOKEN`."
                .into(),
        );
    }
    Ok((cfg.graph_base(), phone_id, token))
}

fn ext_for_mime(mime: &str) -> &'static str {
    let low = mime.to_ascii_lowercase();
    if low.contains("ogg") || low.contains("opus") {
        "ogg"
    } else if low.contains("mpeg") || low.contains("mp3") {
        "mp3"
    } else if low.contains("mp4") && low.contains("audio") {
        "m4a"
    } else if low.contains("wav") {
        "wav"
    } else if low.contains("png") {
        "png"
    } else if low.contains("jpeg") || low.contains("jpg") {
        "jpg"
    } else if low.contains("webp") {
        "webp"
    } else if low.contains("pdf") {
        "pdf"
    } else if low.contains("mp4") {
        "mp4"
    } else if low.contains("presentation") || low.contains("pptx") {
        "pptx"
    } else {
        "bin"
    }
}

pub fn mime_for_upload_path(path: &Path) -> (&'static str, &'static str) {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => ("image", "image/png"),
        Some("jpg" | "jpeg") => ("image", "image/jpeg"),
        Some("webp") => ("image", "image/webp"),
        Some("ogg" | "opus") => ("audio", "audio/ogg"),
        Some("mp3") => ("audio", "audio/mpeg"),
        Some("m4a") => ("audio", "audio/mp4"),
        Some("mp4") => ("video", "video/mp4"),
        Some("pdf") => ("document", "application/pdf"),
        Some("pptx") => (
            "document",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        ),
        Some("docx") => (
            "document",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        ),
        Some("xlsx") => (
            "document",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
        _ => ("document", "application/octet-stream"),
    }
}

// ---------------------------------------------------------------------------
// 1. Constructores puros de payloads oficiales Meta Cloud API v23.0
// ---------------------------------------------------------------------------

pub fn build_text_payload(to: &str, body: &str, preview_url: bool) -> Value {
    json!({
        "messaging_product": "whatsapp",
        "recipient_type": "individual",
        "to": to,
        "type": "text",
        "text": {
            "preview_url": preview_url,
            "body": body
        }
    })
}

pub fn build_template_payload(
    to: &str,
    template_name: &str,
    language_code: &str,
    body_params: &[String],
    header_image_url: Option<&str>,
) -> Value {
    let mut components: Vec<Value> = Vec::new();
    if let Some(img) = header_image_url.filter(|s| !s.trim().is_empty()) {
        components.push(json!({
            "type": "header",
            "parameters": [{ "type": "image", "image": { "link": img.trim() } }]
        }));
    }
    if !body_params.is_empty() {
        let params: Vec<Value> = body_params
            .iter()
            .map(|p| json!({ "type": "text", "text": p }))
            .collect();
        components.push(json!({
            "type": "body",
            "parameters": params
        }));
    }
    let mut tmpl = json!({
        "name": template_name.trim(),
        "language": { "code": if language_code.trim().is_empty() { "es" } else { language_code.trim() } }
    });
    if !components.is_empty()
        && let Some(obj) = tmpl.as_object_mut()
    {
        obj.insert("components".into(), Value::Array(components));
    }
    json!({
        "messaging_product": "whatsapp",
        "recipient_type": "individual",
        "to": to,
        "type": "template",
        "template": tmpl
    })
}

pub fn build_buttons_payload(
    to: &str,
    body: &str,
    buttons: &[(String, String)],
    header_text: Option<&str>,
    footer_text: Option<&str>,
) -> Result<Value, String> {
    if buttons.is_empty() || buttons.len() > 3 {
        return Err("WhatsApp permite entre 1 y 3 botones interactivos por mensaje.".into());
    }
    let btn_arr: Vec<Value> = buttons
        .iter()
        .enumerate()
        .map(|(i, (id, title))| {
            let clean_id = if id.trim().is_empty() {
                format!("btn_{}", i + 1)
            } else {
                id.trim().chars().take(256).collect()
            };
            let clean_title: String = title.trim().chars().take(20).collect();
            json!({
                "type": "reply",
                "reply": { "id": clean_id, "title": clean_title }
            })
        })
        .collect();

    let mut interactive = json!({
        "type": "button",
        "body": { "text": body },
        "action": { "buttons": btn_arr }
    });
    if let Some(obj) = interactive.as_object_mut() {
        if let Some(h) = header_text.filter(|s| !s.trim().is_empty()) {
            obj.insert("header".into(), json!({ "type": "text", "text": h.trim() }));
        }
        if let Some(f) = footer_text.filter(|s| !s.trim().is_empty()) {
            obj.insert("footer".into(), json!({ "text": f.trim() }));
        }
    }
    Ok(json!({
        "messaging_product": "whatsapp",
        "recipient_type": "individual",
        "to": to,
        "type": "interactive",
        "interactive": interactive
    }))
}

pub fn build_list_payload(
    to: &str,
    body: &str,
    button_label: &str,
    sections: Value,
    header_text: Option<&str>,
    footer_text: Option<&str>,
) -> Result<Value, String> {
    if !sections.is_array() || sections.as_array().is_none_or(|a| a.is_empty()) {
        return Err("`sections` debe ser un array no vacío de secciones `{ title, rows: [{ id, title, description? }] }`.".into());
    }
    let btn: String = if button_label.trim().is_empty() {
        "Ver opciones".into()
    } else {
        button_label.trim().chars().take(20).collect()
    };
    let mut interactive = json!({
        "type": "list",
        "body": { "text": body },
        "action": {
            "button": btn,
            "sections": sections
        }
    });
    if let Some(obj) = interactive.as_object_mut() {
        if let Some(h) = header_text.filter(|s| !s.trim().is_empty()) {
            obj.insert("header".into(), json!({ "type": "text", "text": h.trim() }));
        }
        if let Some(f) = footer_text.filter(|s| !s.trim().is_empty()) {
            obj.insert("footer".into(), json!({ "text": f.trim() }));
        }
    }
    Ok(json!({
        "messaging_product": "whatsapp",
        "recipient_type": "individual",
        "to": to,
        "type": "interactive",
        "interactive": interactive
    }))
}

#[allow(clippy::too_many_arguments)]
pub fn build_flow_payload(
    to: &str,
    body: &str,
    flow_id: &str,
    flow_cta: &str,
    flow_token: &str,
    screen: Option<&str>,
    mode: &str,
    data: Option<Value>,
    header_text: Option<&str>,
    footer_text: Option<&str>,
) -> Result<Value, String> {
    if flow_id.trim().is_empty() {
        return Err("Falta `flow_id` para enviar un WhatsApp Flow.".into());
    }
    let cta: String = if flow_cta.trim().is_empty() {
        "Abrir formulario".into()
    } else {
        flow_cta.trim().chars().take(20).collect()
    };
    let token = if flow_token.trim().is_empty() {
        format!("cockpit-flow-{}", now_utc_secs())
    } else {
        flow_token.trim().to_string()
    };
    let mut params = json!({
        "flow_message_version": "3",
        "flow_token": token,
        "flow_id": flow_id.trim(),
        "flow_cta": cta,
        "flow_action": "navigate",
    });
    if mode.eq_ignore_ascii_case("draft")
        && let Some(obj) = params.as_object_mut()
    {
        obj.insert("mode".into(), json!("draft"));
    }
    if screen.is_some() || data.is_some() {
        let mut action_payload = serde_json::Map::new();
        if let Some(sc) = screen.filter(|s| !s.trim().is_empty()) {
            action_payload.insert("screen".into(), json!(sc.trim()));
        }
        if let Some(d) = data
            && d.is_object()
        {
            action_payload.insert("data".into(), d);
        }
        if !action_payload.is_empty()
            && let Some(obj) = params.as_object_mut()
        {
            obj.insert("flow_action_payload".into(), Value::Object(action_payload));
        }
    }
    let mut interactive = json!({
        "type": "flow",
        "body": { "text": body },
        "action": {
            "name": "flow",
            "parameters": params
        }
    });
    if let Some(obj) = interactive.as_object_mut() {
        if let Some(h) = header_text.filter(|s| !s.trim().is_empty()) {
            obj.insert("header".into(), json!({ "type": "text", "text": h.trim() }));
        }
        if let Some(f) = footer_text.filter(|s| !s.trim().is_empty()) {
            obj.insert("footer".into(), json!({ "text": f.trim() }));
        }
    }
    Ok(json!({
        "messaging_product": "whatsapp",
        "recipient_type": "individual",
        "to": to,
        "type": "interactive",
        "interactive": interactive
    }))
}

pub fn build_catalog_payload(
    to: &str,
    body: &str,
    catalog_id: &str,
    product_retailer_id: Option<&str>,
    footer_text: Option<&str>,
) -> Result<Value, String> {
    if catalog_id.trim().is_empty() {
        return Err("Falta `catalog_id` para mensaje de catálogo WhatsApp Business.".into());
    }
    let mut interactive = if let Some(pid) = product_retailer_id.filter(|s| !s.trim().is_empty()) {
        json!({
            "type": "product",
            "body": { "text": body },
            "action": {
                "catalog_id": catalog_id.trim(),
                "product_retailer_id": pid.trim()
            }
        })
    } else {
        json!({
            "type": "catalog_message",
            "body": { "text": body },
            "action": { "name": "catalog_message" }
        })
    };
    if let Some(f) = footer_text.filter(|s| !s.trim().is_empty())
        && let Some(obj) = interactive.as_object_mut()
    {
        obj.insert("footer".into(), json!({ "text": f.trim() }));
    }
    Ok(json!({
        "messaging_product": "whatsapp",
        "recipient_type": "individual",
        "to": to,
        "type": "interactive",
        "interactive": interactive
    }))
}

pub fn build_media_payload(
    to: &str,
    media_kind: &str,
    media_id_or_url: &str,
    is_media_id: bool,
    caption: Option<&str>,
    filename: Option<&str>,
) -> Value {
    let kind = match media_kind.trim().to_ascii_lowercase().as_str() {
        "image" | "audio" | "video" | "document" => media_kind.trim().to_ascii_lowercase(),
        _ => "document".into(),
    };
    let mut media_obj = serde_json::Map::new();
    if is_media_id {
        media_obj.insert("id".into(), json!(media_id_or_url));
    } else {
        media_obj.insert("link".into(), json!(media_id_or_url));
    }
    if matches!(kind.as_str(), "image" | "video" | "document")
        && let Some(cap) = caption.filter(|s| !s.trim().is_empty())
    {
        media_obj.insert("caption".into(), json!(cap.trim()));
    }
    if kind == "document"
        && let Some(fname) = filename.filter(|s| !s.trim().is_empty())
    {
        media_obj.insert("filename".into(), json!(fname.trim()));
    }
    let mut root = serde_json::Map::new();
    root.insert("messaging_product".into(), json!("whatsapp"));
    root.insert("recipient_type".into(), json!("individual"));
    root.insert("to".into(), json!(to));
    root.insert("type".into(), json!(kind));
    root.insert(kind, Value::Object(media_obj));
    Value::Object(root)
}

// ---------------------------------------------------------------------------
// 2. Parser de webhooks oficiales Meta Cloud API + Coexistence (`smb_message_echoes` / `history`)
// ---------------------------------------------------------------------------

fn extract_msg_fields(m: &Value) -> (String, String, String, String) {
    let mtype = m
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("text")
        .to_ascii_lowercase();
    match mtype.as_str() {
        "text" => (
            "text".into(),
            m.pointer("/text/body")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            String::new(),
            String::new(),
        ),
        "audio" => (
            "audio".into(),
            "[Nota de voz]".into(),
            m.pointer("/audio/id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            m.pointer("/audio/mime_type")
                .and_then(Value::as_str)
                .unwrap_or("audio/ogg")
                .to_string(),
        ),
        "image" => (
            "image".into(),
            m.pointer("/image/caption")
                .and_then(Value::as_str)
                .unwrap_or("[Imagen]")
                .to_string(),
            m.pointer("/image/id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            m.pointer("/image/mime_type")
                .and_then(Value::as_str)
                .unwrap_or("image/jpeg")
                .to_string(),
        ),
        "document" => {
            let fname = m
                .pointer("/document/filename")
                .and_then(Value::as_str)
                .unwrap_or("documento");
            let cap = m
                .pointer("/document/caption")
                .and_then(Value::as_str)
                .unwrap_or("");
            let body = if cap.is_empty() {
                format!("[Documento: {fname}]")
            } else {
                format!("[Documento: {fname}] {cap}")
            };
            (
                "document".into(),
                body,
                m.pointer("/document/id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                m.pointer("/document/mime_type")
                    .and_then(Value::as_str)
                    .unwrap_or("application/pdf")
                    .to_string(),
            )
        }
        "video" => (
            "video".into(),
            m.pointer("/video/caption")
                .and_then(Value::as_str)
                .unwrap_or("[Video]")
                .to_string(),
            m.pointer("/video/id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            m.pointer("/video/mime_type")
                .and_then(Value::as_str)
                .unwrap_or("video/mp4")
                .to_string(),
        ),
        "interactive" => {
            if let Some(nfm) = m.pointer("/interactive/nfm_reply/response_json").and_then(Value::as_str) {
                (
                    "flow_reply".into(),
                    format!("[WhatsApp Flow respuesta] {nfm}"),
                    String::new(),
                    String::new(),
                )
            } else if let Some(bt) = m.pointer("/interactive/button_reply/title").and_then(Value::as_str) {
                let bid = m
                    .pointer("/interactive/button_reply/id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                (
                    "interactive".into(),
                    format!("[Botón: {bt} ({bid})]"),
                    String::new(),
                    String::new(),
                )
            } else if let Some(lt) = m.pointer("/interactive/list_reply/title").and_then(Value::as_str) {
                let lid = m
                    .pointer("/interactive/list_reply/id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                (
                    "interactive".into(),
                    format!("[Lista: {lt} ({lid})]"),
                    String::new(),
                    String::new(),
                )
            } else {
                ("interactive".into(), "[Respuesta interactiva]".into(), String::new(), String::new())
            }
        }
        "button" => (
            "interactive".into(),
            m.pointer("/button/text")
                .and_then(Value::as_str)
                .unwrap_or("[Botón]")
                .to_string(),
            String::new(),
            String::new(),
        ),
        "location" => {
            let lat = m.pointer("/location/latitude").and_then(Value::as_f64).unwrap_or(0.0);
            let lon = m.pointer("/location/longitude").and_then(Value::as_f64).unwrap_or(0.0);
            let nm = m.pointer("/location/name").and_then(Value::as_str).unwrap_or("");
            (
                "other".into(),
                format!("[Ubicación: {lat:.5}, {lon:.5} {nm}]").trim().to_string(),
                String::new(),
                String::new(),
            )
        }
        _ => (
            "other".into(),
            format!("[Mensaje tipo: {mtype}]"),
            String::new(),
            String::new(),
        ),
    }
}

/// Ingesta un payload JSON de Webhook Meta Cloud API (mensajes, estados, Coexistence echoes e historial) en SQLite.
pub fn ingest_meta_webhook_payload(db_path: &Path, payload: &Value) -> Result<IngestReport, String> {
    let mut rep = IngestReport {
        inserted_messages: 0,
        updated_statuses: 0,
        tainted_messages: 0,
        security_alerts: Vec::new(),
        audio_media_ids: Vec::new(),
        downloaded_media: Vec::new(),
        transcriptions: Vec::new(),
    };

    let Some(entries) = payload.get("entry").and_then(Value::as_array) else {
        return Ok(rep);
    };

    for entry in entries {
        let Some(changes) = entry.get("changes").and_then(Value::as_array) else {
            continue;
        };
        for ch in changes {
            let field = ch.get("field").and_then(Value::as_str).unwrap_or("messages");
            let Some(val) = ch.get("value") else {
                continue;
            };

            // Mapa de nombres de contacto desde `contacts[]`
            let mut names: HashMap<String, String> = HashMap::new();
            if let Some(contacts) = val.get("contacts").and_then(Value::as_array) {
                for c in contacts {
                    if let Some(wa_id) = c.get("wa_id").and_then(Value::as_str) {
                        let name = c
                            .pointer("/profile/name")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        if !name.is_empty() {
                            names.insert(wa_id.to_string(), name);
                        }
                    }
                }
            }

            // A. Mensajes entrantes estándar (`messages[]`)
            if let Some(msgs) = val.get("messages").and_then(Value::as_array) {
                for m in msgs {
                    let from = m.get("from").and_then(Value::as_str).unwrap_or("");
                    let Ok(phone) = normalize_phone(from) else {
                        continue;
                    };
                    let wa_id = m
                        .get("id")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .unwrap_or_else(|| format!("in_{}_{}", phone, now_utc_secs()));
                    let ts = m
                        .get("timestamp")
                        .and_then(Value::as_str)
                        .and_then(|s| s.parse::<i64>().ok())
                        .or_else(|| m.get("timestamp").and_then(Value::as_i64))
                        .unwrap_or_else(now_utc_secs);
                    let (msg_type, body, media_id, mime_type) = extract_msg_fields(m);
                    let contact_name = names.get(&phone).cloned().unwrap_or_default();

                    let (inserted, flags) = upsert_message(
                        db_path,
                        &NewMessageRecord {
                            wa_msg_id: wa_id,
                            phone: phone.clone(),
                            contact_name,
                            direction: "in".into(),
                            msg_type: msg_type.clone(),
                            body,
                            transcript: String::new(),
                            media_id: media_id.clone(),
                            media_path: String::new(),
                            mime_type,
                            timestamp_utc: ts,
                            status: "received".into(),
                        },
                    )?;
                    if inserted {
                        rep.inserted_messages += 1;
                        if msg_type == "audio" && !media_id.is_empty() {
                            rep.audio_media_ids.push(media_id);
                        }
                    }
                    if !flags.is_empty() {
                        rep.tainted_messages += 1;
                        rep.security_alerts.push(format!("+{phone}: {}", flags.join(", ")));
                    }
                }
            }

            // B. Coexistence: ecos de mensajes escritos por el dueño en su app móvil (`message_echoes[]`)
            if let Some(echoes) = val.get("message_echoes").and_then(Value::as_array) {
                for m in echoes {
                    let to = m.get("to").and_then(Value::as_str).unwrap_or("");
                    let Ok(phone) = normalize_phone(to) else {
                        continue;
                    };
                    let wa_id = m
                        .get("id")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .unwrap_or_else(|| format!("echo_{}_{}", phone, now_utc_secs()));
                    let ts = m
                        .get("timestamp")
                        .and_then(Value::as_str)
                        .and_then(|s| s.parse::<i64>().ok())
                        .unwrap_or_else(now_utc_secs);
                    let (msg_type, body, media_id, mime_type) = extract_msg_fields(m);
                    let (inserted, _) = upsert_message(
                        db_path,
                        &NewMessageRecord {
                            wa_msg_id: wa_id,
                            phone,
                            contact_name: String::new(),
                            direction: "echo_mobile".into(),
                            msg_type,
                            body,
                            transcript: String::new(),
                            media_id,
                            media_path: String::new(),
                            mime_type,
                            timestamp_utc: ts,
                            status: "sent_mobile".into(),
                        },
                    )?;
                    if inserted {
                        rep.inserted_messages += 1;
                    }
                }
            }

            // C. Coexistence: sincronización de historial 6 meses (`field == "history"`)
            if field == "history"
                && let Some(histories) = val.get("history").and_then(Value::as_array)
            {
                for h in histories {
                    if let Some(threads) = h.get("threads").and_then(Value::as_array) {
                        for th in threads {
                            let peer_raw = th.get("id").and_then(Value::as_str).unwrap_or("");
                            let Ok(phone) = normalize_phone(peer_raw) else {
                                continue;
                            };
                            if let Some(tmsgs) = th.get("messages").and_then(Value::as_array) {
                                for m in tmsgs {
                                    let from = m.get("from").and_then(Value::as_str).unwrap_or("");
                                    let is_in = normalize_phone(from).ok().as_deref() == Some(phone.as_str());
                                    let wa_id = m
                                        .get("id")
                                        .and_then(Value::as_str)
                                        .map(str::to_string)
                                        .unwrap_or_else(|| format!("hist_{}_{}", phone, now_utc_secs()));
                                    let ts = m
                                        .get("timestamp")
                                        .and_then(Value::as_str)
                                        .and_then(|s| s.parse::<i64>().ok())
                                        .unwrap_or_else(now_utc_secs);
                                    let (msg_type, body, media_id, mime_type) = extract_msg_fields(m);
                                    let (inserted, flags) = upsert_message(
                                        db_path,
                                        &NewMessageRecord {
                                            wa_msg_id: wa_id,
                                            phone: phone.clone(),
                                            contact_name: String::new(),
                                            direction: if is_in { "in".into() } else { "echo_mobile".into() },
                                            msg_type,
                                            body,
                                            transcript: String::new(),
                                            media_id,
                                            media_path: String::new(),
                                            mime_type,
                                            timestamp_utc: ts,
                                            status: "history".into(),
                                        },
                                    )?;
                                    if inserted {
                                        rep.inserted_messages += 1;
                                    }
                                    if !flags.is_empty() {
                                        rep.tainted_messages += 1;
                                        rep.security_alerts.push(format!("+{phone} (hist): {}", flags.join(", ")));
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // D. Actualizaciones de estado (`statuses[]`: sent, delivered, read, failed)
            if let Some(statuses) = val.get("statuses").and_then(Value::as_array) {
                for st in statuses {
                    if let (Some(mid), Some(status)) = (
                        st.get("id").and_then(Value::as_str),
                        st.get("status").and_then(Value::as_str),
                    ) {
                        let _ = update_message_status(db_path, mid, status);
                        rep.updated_statuses += 1;
                    }
                }
            }
        }
    }

    Ok(rep)
}

// ---------------------------------------------------------------------------
// 3. Relay Worker Webhook Setup + Pull Sync (Cloudflare Durable Object 24/7)
// ---------------------------------------------------------------------------

pub fn derive_relay_webhook_url() -> Option<String> {
    let active = crate::relay_bridge::resolve_active_relay()?;
    Some(format!("{}/wa-webhook/{}", active.base_url, active.node_id))
}

pub fn configure_relay_webhook(verify_token: &str, app_secret: &str) -> Result<RelayWebhookSetup, String> {
    let Some(active) = crate::relay_bridge::resolve_active_relay() else {
        return Err(
            "Relay 4G no activo. Activa una licencia Cockpit Cloud/Pro (`ckpt2`) para webhook 24/7 automático o despliega tu propio `scripts/relay-worker`."
                .into(),
        );
    };
    let url = format!("{}/wa-config/{}", active.base_url, active.node_id);
    let body = serde_json::to_vec(&json!({
        "verify_token": verify_token.trim(),
        "app_secret": app_secret.trim(),
    }))
    .map_err(|e| e.to_string())?;

    let hdrs = active.auth_headers();
    let mut req = HttpRequest::post(&url, &body, "application/json");
    req.headers = &hdrs;
    req.timeout_secs = 15;
    let resp = http_client::send(&req)?;
    let txt = resp.text_lossy();
    if !(200..300).contains(&resp.status) {
        return Err(format!("Relay `/wa-config` respondió HTTP {}: {txt}", resp.status));
    }
    let v: Value = serde_json::from_str(&txt).unwrap_or_default();
    let webhook_url = v
        .get("webhook_url")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| format!("{}/wa-webhook/{}", active.base_url, active.node_id));
    let hmac_enabled = v.get("hmac_enabled").and_then(Value::as_bool).unwrap_or(!app_secret.trim().is_empty());

    Ok(RelayWebhookSetup {
        webhook_url: webhook_url.clone(),
        hmac_enabled,
        verify_token_configured: !verify_token.trim().is_empty(),
        next_steps: vec![
            format!("Configura en Meta Developers (o con el puente MCP oficial `whatsapp-business` -> `whatsapp_biz_configure_webhooks`) Callback URL: `{webhook_url}`"),
            "Suscribe los campos `messages` (y `smb_message_echoes` + `history` si usas Coexistence).".into(),
            "Llama `cockpit_whatsapp(action:'sync_webhook')` en cualquier momento para descargar mensajes recibidos aunque el PC haya estado apagado.".into(),
        ],
    })
}

pub fn sync_from_relay(
    db_path: &Path,
    cfg: &WhatsAppConfig,
    auto_transcribe: bool,
) -> Result<IngestReport, String> {
    let Some(active) = crate::relay_bridge::resolve_active_relay() else {
        return Err("Relay 4G no está activo. Activa Cockpit Cloud/Pro (`ckpt2`), usa `ingest_webhook` manualmente o activa tu Cloudflare Relay.".into());
    };
    let pull_url = format!("{}/wa-pull/{}", active.base_url, active.node_id);

    let hdrs = active.auth_headers();
    let mut req = HttpRequest::get(&pull_url);
    req.headers = &hdrs;
    req.timeout_secs = 20;
    let resp = http_client::send(&req)?;
    let txt = resp.text_lossy();
    if !(200..300).contains(&resp.status) {
        return Err(format!("Relay `/wa-pull` respondió HTTP {}: {txt}", resp.status));
    }
    let v: Value = serde_json::from_str(&txt)
        .map_err(|e| format!("JSON inválido desde Relay `/wa-pull`: {e}"))?;
    let events = v.get("events").and_then(Value::as_array).cloned().unwrap_or_default();

    let mut combined = IngestReport {
        inserted_messages: 0,
        updated_statuses: 0,
        tainted_messages: 0,
        security_alerts: Vec::new(),
        audio_media_ids: Vec::new(),
        downloaded_media: Vec::new(),
        transcriptions: Vec::new(),
    };
    let mut ack_ids: Vec<String> = Vec::new();

    for ev in &events {
        if let Some(ev_id) = ev.get("id").and_then(Value::as_str) {
            ack_ids.push(ev_id.to_string());
        }
        if let Some(payload) = ev.get("payload") {
            let sub = ingest_meta_webhook_payload(db_path, payload)?;
            combined.inserted_messages += sub.inserted_messages;
            combined.updated_statuses += sub.updated_statuses;
            combined.tainted_messages += sub.tainted_messages;
            combined.security_alerts.extend(sub.security_alerts);
            combined.audio_media_ids.extend(sub.audio_media_ids);
        }
    }

    // Confirmar ACK al Worker solo después de persistir en SQLite local
    if !ack_ids.is_empty() {
        let ack_url = format!("{}/wa-ack/{}", active.base_url, active.node_id);
        let body = serde_json::to_vec(&json!({ "ids": ack_ids })).unwrap_or_default();
        let ack_hdrs = active.auth_headers();
        let mut ack_req = HttpRequest::post(&ack_url, &body, "application/json");
        ack_req.headers = &ack_hdrs;
        ack_req.timeout_secs = 10;
        let _ = http_client::send(&ack_req);
    }

    // Auto-descarga y transcripción Whisper de notas de voz `.ogg/opus`
    if auto_transcribe && cfg.is_cloud_api_ready() {
        for media_id in combined.audio_media_ids.clone() {
            if let Ok(dl) = download_media_by_id(db_path, cfg, &media_id, true) {
                combined.downloaded_media.push(dl.local_path.clone());
                if let Some(tr) = dl.transcript {
                    combined.transcriptions.push(json!({
                        "media_id": media_id,
                        "local_path": dl.local_path,
                        "transcript": tr,
                        "security_flags": dl.security_flags,
                    }));
                }
            }
        }
    }

    Ok(combined)
}

// ---------------------------------------------------------------------------
// 4. Descarga / Subida de Medios + Transcripción Automática Whisper
// ---------------------------------------------------------------------------

pub(crate) fn is_valid_meta_media_id(media_id: &str) -> bool {
    !media_id.is_empty()
        && media_id.len() <= 128
        && media_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub(crate) fn is_allowed_meta_media_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return false;
    }
    let Some(rest) = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("HTTPS://"))
    else {
        return false;
    };
    let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..auth_end];
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host_raw = match authority.rsplit_once(':') {
        Some((h, p)) => {
            if p != "443" {
                return false;
            }
            h
        }
        None => authority,
    };
    let host = host_raw.trim_end_matches('.').to_ascii_lowercase();
    const ALLOWED: &[&str] = &["fbcdn.net", "facebook.com", "whatsapp.net", "fbsbx.com"];
    ALLOWED
        .iter()
        .any(|dom| host == *dom || host.ends_with(&format!(".{dom}")))
}

pub fn download_media_by_id(
    db_path: &Path,
    cfg: &WhatsAppConfig,
    media_id: &str,
    auto_transcribe: bool,
) -> Result<DownloadedMedia, String> {
    if !is_valid_meta_media_id(media_id) {
        return Err(
            "`media_id` inválido: solo se permiten caracteres ASCII alfanuméricos, `_` y `-`."
                .into(),
        );
    }
    let (base, _, token) = require_cloud_creds(cfg)?;
    let bearer = format!("Bearer {token}");
    let meta_url = format!("{base}/{media_id}");
    let auth_hdrs = [("Authorization", bearer.as_str())];
    let mut meta_req = HttpRequest::get(&meta_url);
    meta_req.headers = &auth_hdrs;
    meta_req.timeout_secs = 15;
    let meta_resp = http_client::send(&meta_req)?;
    let meta_txt = meta_resp.text_lossy();
    if !(200..300).contains(&meta_resp.status) {
        return Err(format!("Meta media lookup falló HTTP {}: {meta_txt}", meta_resp.status));
    }
    let meta_json: Value = serde_json::from_str(&meta_txt).map_err(|e| e.to_string())?;
    let dl_url = meta_json
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| "Meta no devolvió `url` para este media_id.".to_string())?;
    if !is_allowed_meta_media_url(dl_url) {
        return Err(
            "URL de descarga de media rechazada por seguridad: debe usar HTTPS en un dominio oficial de Meta CDN."
                .into(),
        );
    }
    let mime = meta_json
        .get("mime_type")
        .and_then(Value::as_str)
        .unwrap_or("application/octet-stream")
        .to_string();

    let mut dl_req = HttpRequest::get(dl_url);
    dl_req.headers = &auth_hdrs;
    dl_req.timeout_secs = 30;
    dl_req.max_bytes = 25 * 1024 * 1024;
    let bin_resp = http_client::send(&dl_req)?;
    if !(200..300).contains(&bin_resp.status) {
        return Err(format!("Descarga de media falló HTTP {}", bin_resp.status));
    }

    let out_dir = media_dir();
    fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let safe_id: String = media_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(48)
        .collect();
    let ext = ext_for_mime(&mime);
    let local_path = out_dir.join(format!("wa_{safe_id}.{ext}"));
    fs::write(&local_path, &bin_resp.body)
        .map_err(|e| format!("No se pudo guardar media `{}`: {e}", local_path.display()))?;

    let is_audio = mime.to_ascii_lowercase().starts_with("audio/");
    let transcript = if auto_transcribe && is_audio {
        crate::voice::transcribe_audio_file(&local_path, None).ok()
    } else {
        None
    };

    let flags = attach_media_and_transcript(
        db_path,
        media_id,
        &local_path.display().to_string(),
        transcript.as_deref(),
    )
    .unwrap_or_default();

    Ok(DownloadedMedia {
        media_id: media_id.to_string(),
        local_path: local_path.display().to_string(),
        mime_type: mime,
        size_bytes: bin_resp.body.len(),
        transcript,
        security_flags: flags,
    })
}

pub fn upload_media_file(cfg: &WhatsAppConfig, file_path: &Path) -> Result<(String, String), String> {
    let canon = crate::hooks::canonicalize_for_security(file_path);
    if crate::hooks::is_sensitive_path(file_path) || crate::hooks::is_sensitive_path(&canon) {
        return Err(format!(
            "Subida bloqueada por seguridad: `{}` puede contener secretos o credenciales.",
            file_path.display()
        ));
    }
    if !canon.is_file() {
        return Err(format!("No existe el archivo a enviar: `{}`", file_path.display()));
    }
    let (base, phone_id, token) = require_cloud_creds(cfg)?;
    let (media_kind, mime) = mime_for_upload_path(&canon);
    let url = format!("{base}/{phone_id}/media");
    let bearer = format!("Bearer {token}");
    let resp = http_client::post_multipart_file(
        &url,
        &[("Authorization", bearer.as_str())],
        &[("messaging_product", "whatsapp"), ("type", mime)],
        "file",
        &canon,
        mime,
        40,
        None,
    )?;
    let txt = resp.text_lossy();
    if !(200..300).contains(&resp.status) {
        return Err(format!("Subida de media a Meta falló HTTP {}: {txt}", resp.status));
    }
    let v: Value = serde_json::from_str(&txt).map_err(|e| e.to_string())?;
    let media_id = v
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Meta no devolvió `id` tras subir archivo: {txt}"))?
        .to_string();
    Ok((media_id, media_kind.to_string()))
}

// ---------------------------------------------------------------------------
// 5. Envío seguro con Human-in-the-Loop, Guardia 24h y Rate-Limit anti-ban
// ---------------------------------------------------------------------------

fn dispatch_graph_message(cfg: &WhatsAppConfig, payload: &Value) -> Result<String, String> {
    let (base, phone_id, token) = require_cloud_creds(cfg)?;
    let url = format!("{base}/{phone_id}/messages");
    let bearer = format!("Bearer {token}");
    let bytes = serde_json::to_vec(payload).map_err(|e| e.to_string())?;
    let auth_hdrs = [("Authorization", bearer.as_str())];
    let mut req = HttpRequest::post(&url, &bytes, "application/json");
    req.headers = &auth_hdrs;
    req.timeout_secs = 20;
    let resp = http_client::send(&req)?;
    let txt = resp.text_lossy();
    if !(200..300).contains(&resp.status) {
        return Err(format!("Meta Cloud API rechazó el envío (HTTP {}): {txt}", resp.status));
    }
    let v: Value = serde_json::from_str(&txt).unwrap_or_default();
    let wa_id = v
        .pointer("/messages/0/id")
        .and_then(Value::as_str)
        .unwrap_or("sent_ok")
        .to_string();
    Ok(wa_id)
}

/// Prepara un borrador seguro (o envía si `approved_by_user && !cfg.require_confirm`), validando ventana 24h y rate-limit.
pub fn queue_or_send_message(
    db_path: &Path,
    cfg: &WhatsAppConfig,
    to_raw: &str,
    kind: &str,
    preview: &str,
    payload: Value,
    is_template: bool,
    approved_by_user: bool,
) -> Result<SendOutcome, String> {
    let phone = normalize_phone(to_raw)?;
    let now = now_utc_secs();
    let win = check_24h_window(db_path, &phone, now)?;
    let rl = check_rate_limit(db_path, cfg.max_outbound_per_hour, now)?;

    if !rl.allowed {
        return Err(format!(
            "Rate-limit anti-ban alcanzado ({}/{} mensajes en la última hora). Espera antes de enviar más para proteger tu número.",
            rl.sent_last_hour, rl.max_per_hour
        ));
    }
    if !is_template && !win.open {
        return Err(format!(
            "Bloqueado por guardia de ventana 24h Meta: {} Usa `cockpit_whatsapp(action:'send_template', to:'{phone}', template_name:'...')`.",
            win.note
        ));
    }

    let draft_id = format!("wa_draft_{}_{}", phone.chars().rev().take(4).collect::<String>(), now);
    let draft = WaDraft {
        draft_id: draft_id.clone(),
        to_phone: phone.clone(),
        kind: kind.to_string(),
        preview: preview.to_string(),
        payload_json: serde_json::to_string(&payload).unwrap_or_default(),
        requires_template: !win.open,
        window_24h_open: win.open,
        created_at_utc: now,
        status: "pending".into(),
    };

    if cfg.require_confirm && !approved_by_user {
        save_draft(db_path, &draft)?;
        return Ok(SendOutcome {
            sent: false,
            awaiting_confirmation: true,
            draft: Some(draft),
            wa_msg_id: None,
            to_phone: phone.clone(),
            kind: kind.to_string(),
            window_24h_open: win.open,
            message: format!(
                "Borrador creado (`{draft_id}`) para +{phone}. Muestra el borrador al usuario y espera su confirmación explícita antes de llamar `cockpit_whatsapp(action:'approve_draft', draft_id:'{draft_id}')`."
            ),
        });
    }

    let wa_id = dispatch_graph_message(cfg, &payload)?;
    record_outbound_send(db_path, &phone, now)?;
    let _ = upsert_message(
        db_path,
        &NewMessageRecord {
            wa_msg_id: wa_id.clone(),
            phone: phone.clone(),
            contact_name: String::new(),
            direction: "out".into(),
            msg_type: kind.to_string(),
            body: preview.to_string(),
            transcript: String::new(),
            media_id: String::new(),
            media_path: String::new(),
            mime_type: String::new(),
            timestamp_utc: now,
            status: "sent".into(),
        },
    );

    Ok(SendOutcome {
        sent: true,
        awaiting_confirmation: false,
        draft: None,
        wa_msg_id: Some(wa_id),
        to_phone: phone.clone(),
        kind: kind.to_string(),
        window_24h_open: win.open,
        message: format!("Mensaje enviado por WhatsApp Business a +{phone}."),
    })
}

pub fn approve_and_send_draft(
    db_path: &Path,
    cfg: &WhatsAppConfig,
    draft_id: &str,
) -> Result<SendOutcome, String> {
    let Some(draft) = get_draft(db_path, draft_id)? else {
        return Err(format!("No existe el borrador `{draft_id}`."));
    };
    if draft.status != "pending" {
        return Err(format!(
            "El borrador `{draft_id}` ya tiene estado `{}` (no está pendiente).",
            draft.status
        ));
    }
    let now = now_utc_secs();
    let rl = check_rate_limit(db_path, cfg.max_outbound_per_hour, now)?;
    if !rl.allowed {
        return Err(format!(
            "Rate-limit anti-ban alcanzado ({}/{} mensajes/hora).",
            rl.sent_last_hour, rl.max_per_hour
        ));
    }
    let is_template = draft.kind == "template";
    let win = check_24h_window(db_path, &draft.to_phone, now)?;
    if !is_template && !win.open {
        return Err(format!(
            "La ventana de 24h cerró antes de aprobar el borrador `{draft_id}`. Usa una plantilla aprobada (`send_template`)."
        ));
    }
    let raw_payload: Value = serde_json::from_str(&draft.payload_json)
        .map_err(|e| format!("Payload corrupto en borrador `{draft_id}`: {e}"))?;
    let payload = if let Some(def) = raw_payload.get("_cockpit_deferred_media") {
        let fp = def
            .get("file_path")
            .and_then(Value::as_str)
            .ok_or_else(|| "Falta `file_path` en borrador multimedia diferido.".to_string())?;
        let to = def
            .get("to")
            .and_then(Value::as_str)
            .unwrap_or(&draft.to_phone);
        let caption = def.get("caption").and_then(Value::as_str);
        let filename = def.get("filename").and_then(Value::as_str);
        let (mid, mkind) = upload_media_file(cfg, Path::new(fp))?;
        build_media_payload(to, &mkind, &mid, true, caption, filename)
    } else {
        raw_payload
    };

    let wa_id = dispatch_graph_message(cfg, &payload)?;
    set_draft_status(db_path, draft_id, "sent")?;
    record_outbound_send(db_path, &draft.to_phone, now)?;
    let _ = upsert_message(
        db_path,
        &NewMessageRecord {
            wa_msg_id: wa_id.clone(),
            phone: draft.to_phone.clone(),
            contact_name: String::new(),
            direction: "out".into(),
            msg_type: draft.kind.clone(),
            body: draft.preview.clone(),
            transcript: String::new(),
            media_id: String::new(),
            media_path: String::new(),
            mime_type: String::new(),
            timestamp_utc: now,
            status: "sent".into(),
        },
    );

    Ok(SendOutcome {
        sent: true,
        awaiting_confirmation: false,
        draft: Some(WaDraft {
            status: "sent".into(),
            ..draft.clone()
        }),
        wa_msg_id: Some(wa_id),
        to_phone: draft.to_phone.clone(),
        kind: draft.kind,
        window_24h_open: win.open,
        message: format!("Borrador `{draft_id}` confirmado y enviado a +{}.", draft.to_phone),
    })
}

pub fn mark_message_read(cfg: &WhatsAppConfig, wa_msg_id: &str) -> Result<(), String> {
    let payload = json!({
        "messaging_product": "whatsapp",
        "status": "read",
        "message_id": wa_msg_id.trim(),
    });
    let _ = dispatch_graph_message(cfg, &payload)?;
    let _ = store::update_message_status(&store::default_wa_db_path(), wa_msg_id.trim(), "read");
    Ok(())
}

/// helper: devuelve la carpeta media para diagnóstico
pub fn local_media_dir() -> PathBuf {
    media_dir()
}
