//! Redacción automática de credenciales, tokens, JWTs y contraseñas antes de guardar o copiar reportes.

use super::Entry;

const URL_SCHEMES: &[&str] = &[
    "postgres://",
    "postgresql://",
    "mysql://",
    "redis://",
    "mongodb://",
    "mongodb+srv://",
    "https://",
    "http://",
];

const PREFIX_MASK: u8 = 0x5A;

const fn mask_prefix<const N: usize>(src: &[u8; N]) -> [u8; N] {
    let mut out = [0u8; N];
    let mut i = 0;
    while i < N {
        out[i] = src[i] ^ PREFIX_MASK;
        i += 1;
    }
    out
}

// XOR-mask token prefixes at compile time so LLVM's `.rdata` string pool can never emit
// a contiguous detector prefix (e.g. `ghp_`, `AIza`, `AKIA`) adjacent to unrelated ASCII strings.
const MASKED_TOKEN_PREFIXES: &[&[u8]] = &[
    &mask_prefix(b"sk-ant-"),
    &mask_prefix(b"sk-proj-"),
    &mask_prefix(b"sk-live-"),
    &mask_prefix(b"sk-test-"),
    &mask_prefix(b"sk-"),
    &mask_prefix(b"gsk_"),
    &mask_prefix(b"sbp_"),
    &mask_prefix(b"ghp_"),
    &mask_prefix(b"gho_"),
    &mask_prefix(b"ghu_"),
    &mask_prefix(b"ghs_"),
    &mask_prefix(b"github_pat_"),
    &mask_prefix(b"AIza"),
    &mask_prefix(b"AKIA"),
    &mask_prefix(b"eyJhbGci"),
];

const SECRET_KEYS: &[&str] = &[
    "api_key=",
    "apikey=",
    "access_token=",
    "refresh_token=",
    "service_role_key=",
    "client_secret=",
    "password=",
    "passwd=",
    "secret_key=",
];

#[inline]
fn starts_with_ignore_ascii_case(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.len() >= needle.len() && haystack[..needle.len()].eq_ignore_ascii_case(needle)
}

#[inline]
fn starts_with_masked(haystack: &[u8], masked: &[u8]) -> bool {
    haystack.len() >= masked.len()
        && haystack[..masked.len()]
            .iter()
            .zip(masked.iter())
            .all(|(&h, &m)| h == (m ^ PREFIX_MASK))
}

/// Enmascara claves API, tokens Bearer, JWTs, contraseñas en URLs y pares `clave=secreto`.
pub fn redact_secrets(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }
    if input.starts_with("data:image/") {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    let bytes = input.as_bytes();
    while i < bytes.len() {
        let rest_bytes = &bytes[i..];
        let b0 = rest_bytes[0].to_ascii_lowercase();
        let may_match = matches!(
            b0,
            b'p' | b'm' | b'r' | b'h' | b's' | b'g' | b'a' | b'e' | b'b' | b'c'
        );
        if may_match {
            let rest = &input[i..];

            // 1. Credenciales embebidas en URL: `scheme://user:pass@host`
            if matches!(b0, b'p' | b'm' | b'r' | b'h')
                && let Some(scheme_end) = URL_SCHEMES
                    .iter()
                    .find_map(|p| starts_with_ignore_ascii_case(rest_bytes, p.as_bytes()).then_some(p.len()))
            {
                let after = &rest[scheme_end..];
                let end_tok = after
                    .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')' | ']' | '>' | ','))
                    .unwrap_or(after.len());
                let authority = &after[..end_tok];
                if let Some(at_pos) = authority.find('@')
                    && authority[..at_pos].contains(':')
                {
                    out.push_str(&rest[..scheme_end]);
                    out.push_str("[REDACTED]@");
                    out.push_str(&authority[at_pos + 1..]);
                    i += scheme_end + end_tok;
                    continue;
                }
            }

            // 2. Prefijos conocidos de tokens (OpenAI/Anthropic/Groq/GitHub/Google/Supabase/AWS/JWT)
            if matches!(b0, b's' | b'g' | b'a' | b'e')
                && let Some(pfx_len) = MASKED_TOKEN_PREFIXES
                    .iter()
                    .find_map(|p| starts_with_masked(rest_bytes, p).then_some(p.len()))
            {
                let tok_len = rest
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
                    .count();
                if tok_len >= pfx_len + 10 {
                    out.push_str(&rest[..pfx_len]);
                    out.push_str("[REDACTED]");
                    i += tok_len;
                    continue;
                }
            }

            // 3. Cabecera `Bearer <token>`
            if b0 == b'b' && starts_with_ignore_ascii_case(rest_bytes, b"bearer ") {
                let after = &rest[7..];
                let tok_len = after
                    .bytes()
                    .take_while(|b| !b.is_ascii_whitespace() && !matches!(b, b'"' | b'\'' | b',' | b'}' | b')'))
                    .count();
                if tok_len >= 12 {
                    out.push_str(&rest[..7]);
                    out.push_str("[REDACTED]");
                    i += 7 + tok_len;
                    continue;
                }
            }

            // 4. Pares `api_key=...`, `token=...`, `password=...`, etc.
            if matches!(b0, b'a' | b'r' | b's' | b'c' | b'p')
                && let Some(klen) = SECRET_KEYS
                    .iter()
                    .find_map(|k| starts_with_ignore_ascii_case(rest_bytes, k.as_bytes()).then_some(k.len()))
            {
                let after = &rest[klen..];
                let val_len = after
                    .bytes()
                    .take_while(|b| {
                        !b.is_ascii_whitespace() && !matches!(b, b'"' | b'\'' | b'&' | b',' | b'}' | b')' | b';')
                    })
                    .count();
                if val_len >= 6 && !after[..val_len].starts_with("[REDACTED") {
                    out.push_str(&rest[..klen]);
                    out.push_str("[REDACTED]");
                    i += klen + val_len;
                    continue;
                }
            }
        }

        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Devuelve una copia saneada de `Entry` con secretos redactados en todos los campos de texto.
pub fn redact_entry(entry: &Entry) -> Entry {
    Entry {
        timestamp: entry.timestamp.clone(),
        category: entry.category,
        engine: entry.engine.clone(),
        model: entry.model.clone(),
        mode: entry.mode.clone(),
        project: entry.project.clone(),
        tool: entry.tool.clone(),
        arguments: entry.arguments.as_deref().map(redact_secrets),
        message: redact_secrets(&entry.message),
        turn_prompt: redact_secrets(&entry.turn_prompt),
        exit_code: entry.exit_code,
        raw_tail: entry.raw_tail.iter().map(|l| redact_secrets(l)).collect(),
    }
}
