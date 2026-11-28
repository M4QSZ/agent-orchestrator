//! Búsqueda acotada de solo lectura sobre Gmail API usando `COCKPIT_GMAIL_ACCESS_TOKEN`.

use serde_json::{Value, json};

use super::http::{https, secret, url_component};

/// Busca hasta 5 mensajes en Gmail devolviendo únicamente metadatos (`From`, `Subject`, `Date`)
/// y un extracto truncado de 280 caracteres.
pub fn gmail_search(query: &str, limit: u64) -> Result<Value, String> {
    if query.trim().is_empty() || query.len() > 512 {
        return Err("Usa una búsqueda específica de hasta 512 bytes.".into());
    }
    let token = secret("COCKPIT_GMAIL_ACCESS_TOKEN")?;
    let auth = format!("Authorization: Bearer {token}");
    let base = "https://gmail.googleapis.com/gmail/v1/users/me/messages";
    let query = url_component(query);
    let messages = https(
        &format!(
            "{base}?q={query}&maxResults={}&fields=messages(id),nextPageToken",
            limit.clamp(1, 5)
        ),
        &auth,
        None,
        8,
    )?;

    let mut results = Vec::new();
    for id in messages["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|message| message["id"].as_str())
        .take(5)
    {
        let id = url_component(id);
        let message = https(
            &format!(
                "{base}/{id}?format=metadata&metadataHeaders=From&metadataHeaders=Subject&metadataHeaders=Date&fields=id,snippet,payload(headers)"
            ),
            &auth,
            None,
            8,
        )?;
        let snippet = message["snippet"]
            .as_str()
            .unwrap_or_default()
            .chars()
            .take(280)
            .collect::<String>();
        let checked = crate::hooks::sanitize_and_fence_untrusted("gmail_snippet", &snippet);
        results.push(json!({
            "id": message["id"],
            "headers": message["payload"]["headers"],
            "snippet": checked.fenced,
            "injection_flags": checked.findings,
        }));
    }
    Ok(json!({
        "messages": results,
        "more": messages.get("nextPageToken").is_some()
    }))
}
