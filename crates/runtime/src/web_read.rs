//! Token-saving Web Reader (`cockpit_web_read`, $0 / 0-GPU).
//!
//! Fetches clean Markdown for any HTTP(S) URL via Jina Reader (`https://r.jina.ai/<url>`)
//! with `X-Token-Budget` header, falling back to a pure-Rust HTML-to-text stripper when
//! Jina is unreachable or rate-limited. Saves 70%–90% tokens vs raw DOM / screenshots.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct WebReadResult {
    pub url: String,
    pub source: &'static str,
    pub char_count: usize,
    pub truncated: bool,
    pub content: String,
}

fn fetch_url_text(url: &str, headers: &[(&str, &str)], max_bytes: usize) -> Result<String, String> {
    let mut all_headers: Vec<(&str, &str)> = Vec::with_capacity(headers.len() + 1);
    all_headers.push(("User-Agent", "Cockpit-WebRead/1.0"));
    all_headers.extend_from_slice(headers);
    crate::http_client::get_text(url, &all_headers, 18, max_bytes, true, None)
}

pub fn read_url_markdown(url: &str, token_budget: usize, max_chars: usize) -> Result<WebReadResult, String> {
    let trimmed = url.trim();
    crate::http_client::is_safe_public_url(trimmed)?;
    let budget = token_budget.clamp(500, 30_000);
    let char_cap = max_chars.clamp(1_000, 60_000);
    let byte_cap = (char_cap.saturating_mul(4)).clamp(64 * 1024, 512 * 1024);

    // 1. Primary: Jina Reader (clean Markdown, strips nav/ads/JS)
    let jina_url = format!("https://r.jina.ai/{trimmed}");
    let budget_str = budget.to_string();
    if let Ok(text) = fetch_url_text(
        &jina_url,
        &[
            ("Accept", "text/markdown"),
            ("X-Token-Budget", budget_str.as_str()),
        ],
        byte_cap,
    ) && !text.trim().is_empty()
        && !text.trim_start().starts_with("{\"code\":429")
    {
        let (content, truncated) = clamp_chars(&text, char_cap);
        return Ok(WebReadResult {
            url: trimmed.to_string(),
            source: "jina_reader",
            char_count: content.chars().count(),
            truncated,
            content,
        });
    }

    // 2. Fallback: direct HTTP fetch + pure-Rust HTML strip
    let body = fetch_url_text(trimmed, &[], byte_cap.saturating_mul(2))?;
    let cleaned = strip_html_to_text(&body);
    let (content, truncated) = clamp_chars(&cleaned, char_cap);
    Ok(WebReadResult {
        url: trimmed.to_string(),
        source: "rust_html_strip",
        char_count: content.chars().count(),
        truncated,
        content,
    })
}

pub fn encode_query_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    out
}

pub fn search_web_markdown(
    query: &str,
    token_budget: usize,
    max_chars: usize,
) -> Result<WebReadResult, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Err("Empty `query` for web search.".into());
    }
    let budget = token_budget.clamp(500, 30_000);
    let char_cap = max_chars.clamp(1_000, 60_000);
    let byte_cap = (char_cap.saturating_mul(4)).clamp(64 * 1024, 512 * 1024);
    let encoded = encode_query_component(trimmed);

    // 1. Primary: DuckDuckGo lightweight HTML search (no API key, $0)
    let ddg_url = format!("https://html.duckduckgo.com/html/?q={encoded}");
    if let Ok(body) = fetch_url_text(&ddg_url, &[("Accept", "text/html")], byte_cap.saturating_mul(2))
        && !body.trim().is_empty()
    {
        let cleaned = strip_html_to_text(&body);
        if !cleaned.trim().is_empty() {
            let (content, truncated) = clamp_chars(&cleaned, char_cap);
            return Ok(WebReadResult {
                url: ddg_url,
                source: "duckduckgo_html",
                char_count: content.chars().count(),
                truncated,
                content,
            });
        }
    }

    // 2. Fallback: Jina Search
    let jina_search_url = format!("https://s.jina.ai/{encoded}");
    let budget_str = budget.to_string();
    let text = fetch_url_text(
        &jina_search_url,
        &[
            ("Accept", "text/markdown"),
            ("X-Token-Budget", budget_str.as_str()),
        ],
        byte_cap,
    )?;
    let (content, truncated) = clamp_chars(&text, char_cap);
    Ok(WebReadResult {
        url: jina_search_url,
        source: "jina_search",
        char_count: content.chars().count(),
        truncated,
        content,
    })
}

fn clamp_chars(s: &str, max_chars: usize) -> (String, bool) {
    let mut out = String::new();
    let mut count = 0usize;
    for ch in s.chars() {
        if count >= max_chars {
            out.push_str("\n\n...[truncated by max_chars]");
            return (out, true);
        }
        out.push(ch);
        count += 1;
    }
    (out, false)
}

/// Pure-Rust HTML stripper removing `<script>`, `<style>`, `<noscript>`, and tags,
/// collapsing blank lines for token-efficient reading.
pub fn strip_html_to_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 3);
    let bytes = html.as_bytes();
    let mut i = 0;
    let mut in_tag = false;
    let mut skip_until: Option<&'static [u8]> = None;

    while i < bytes.len() {
        if let Some(end_tag) = skip_until {
            if bytes[i..].len() >= end_tag.len()
                && bytes[i..i + end_tag.len()].eq_ignore_ascii_case(end_tag)
            {
                i += end_tag.len();
                skip_until = None;
            } else {
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'<' {
            let rest = &bytes[i..];
            if rest.len() >= 7 && rest[..7].eq_ignore_ascii_case(b"<script") {
                skip_until = Some(b"</script>");
                i += 7;
                continue;
            }
            if rest.len() >= 6 && rest[..6].eq_ignore_ascii_case(b"<style") {
                skip_until = Some(b"</style>");
                i += 6;
                continue;
            }
            if rest.len() >= 9 && rest[..9].eq_ignore_ascii_case(b"<noscript") {
                skip_until = Some(b"</noscript>");
                i += 9;
                continue;
            }
            in_tag = true;
            if rest.len() >= 2
                && matches!(
                    rest[1].to_ascii_lowercase(),
                    b'p' | b'd' | b'h' | b'l' | b't' | b'b' | b'/'
                )
            {
                out.push('\n');
            }
            i += 1;
            continue;
        }
        if bytes[i] == b'>' && in_tag {
            in_tag = false;
            i += 1;
            continue;
        }
        if !in_tag {
            let next_lt = bytes[i..]
                .iter()
                .position(|&b| b == b'<')
                .map(|rel| i + rel)
                .unwrap_or(bytes.len());
            out.push_str(&html[i..next_lt]);
            i = next_lt;
            continue;
        }
        i += 1;
    }

    let decoded = out
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");

    let mut lines = Vec::new();
    let mut prev_empty = false;
    for raw in decoded.lines() {
        let t = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        if t.is_empty() {
            if !prev_empty {
                lines.push(String::new());
            }
            prev_empty = true;
        } else {
            lines.push(t);
            prev_empty = false;
        }
    }
    lines.join("\n").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_scripts_styles_and_tags_cleanly() {
        let html = "<html><head><style>body{color:red}</style><script>alert(1)</script></head><body><h1>Hola</h1><p>Tabla &amp; datos</p></body></html>";
        let text = strip_html_to_text(html);
        assert!(text.contains("Hola"));
        assert!(text.contains("Tabla & datos"));
        assert!(!text.contains("alert(1)"));
        assert!(!text.contains("color:red"));
    }

    #[test]
    fn preserves_multibyte_utf8_and_blocks_ssrf_urls() {
        let html = "<html><body><h1>Clínica Diseño ñ € 🚀</h1><p>Español &amp; 日本語</p></body></html>";
        let text = strip_html_to_text(html);
        assert!(text.contains("Clínica Diseño ñ € 🚀"), "got={text}");
        assert!(text.contains("Español & 日本語"), "got={text}");

        assert!(read_url_markdown("http://127.0.0.1:8080/secret", 1000, 2000).is_err());
        assert!(read_url_markdown("http://169.254.169.254/latest/meta-data/", 1000, 2000).is_err());
        assert!(read_url_markdown("http://localhost/admin", 1000, 2000).is_err());
    }

    #[test]
    fn encodes_web_search_queries_safely() {
        assert_eq!(
            encode_query_component("alma tienda site:vercel.app café"),
            "alma+tienda+site%3Avercel.app+caf%C3%A9"
        );
        assert!(search_web_markdown("   ", 1000, 2000).is_err());
    }
}
