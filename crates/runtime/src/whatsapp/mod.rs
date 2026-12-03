//! Cockpit WhatsApp Suite 2026 (`cockpit_whatsapp`, `$0`, Rust nativo multiplataforma Win/Mac/Linux).
//!
//! Arquitectura dual limpia y segura:
//! - **WhatsApp Business (Oficial):** Cliente directo **Meta Cloud API v23.0** (`ureq`), receptor webhook 24/7
//!   en `scripts/relay-worker/worker.js` (Cloudflare Durable Object + HMAC-SHA256 `X-Hub-Signature-256`),
//!   soporte **Coexistence** (`smb_message_echoes` + `history`), **WhatsApp Flows v3**, botones, listas,
//!   catálogos, templates, envío directo de archivos (p. ej. PDFs/mockups de `cockpit_canva_studio`) y
//!   auto-transcripción Whisper de notas de voz `.ogg/opus`.
//! - **Memoria local privada:** SQLite + FTS5 (`cockpit_brain.db`) con búsqueda BM25 instantánea sin SaaS.
//! - **Seguridad 2026:** Escáner anti-prompt-injection (`tainted` + `<UNTRUSTED_WHATSAPP_DATA>`),
//!   confirmación Human-in-the-Loop obligatoria (borrador previo), guardia de ventana 24h Meta y rate-limit anti-ban.
//! - **WhatsApp Personal:** Separado como puente externo opt-in en `bridges/catalog.rs` (`whatsmeow-mcp` o `Chrome Trabajo`).

pub mod cloud_api;
pub mod store;
pub mod types;

#[cfg(test)]
mod tests;

pub use cloud_api::{
    DownloadedMedia, IngestReport, RelayWebhookSetup, SendOutcome, approve_and_send_draft,
    build_buttons_payload, build_catalog_payload, build_flow_payload, build_list_payload,
    build_media_payload, build_template_payload, build_text_payload, configure_relay_webhook,
    derive_relay_webhook_url, download_media_by_id, ingest_meta_webhook_payload, local_media_dir,
    mark_message_read, mime_for_upload_path, queue_or_send_message, sync_from_relay,
    upload_media_file,
};
pub use store::{
    NewMessageRecord, attach_media_and_transcript, check_24h_window, check_rate_limit, db_counts,
    default_wa_db_path, get_draft, init_wa_schema, list_contacts, list_drafts, list_inbox,
    open_wa_db, read_thread, record_outbound_send, save_draft, search_messages, set_draft_status,
    update_message_status, upsert_contact_crm, upsert_message,
};
pub use types::{
    DEFAULT_GRAPH_API_VERSION, InboxSummaryItem, RateLimitStatus, WINDOW_24H_SECS, WaContact,
    WaDraft, WaMessage, WhatsAppConfig, Window24hStatus, config_path, load_config, media_dir,
    normalize_phone, now_utc_secs, save_config, scan_whatsapp_untrusted, wrap_untrusted_text,
};
