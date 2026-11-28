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

const TOKEN_PREFIXES: &[&str] = &[
    "sk-ant-",
    "sk-proj-",
    "sk-live-",
    "sk-test-",
    "sk-",
    "gsk_",
    "sbp_",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "github_pat_",
    "AIza",
    "AKIA",
    "eyJhbGci",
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

/// Enmascara claves API, tokens Bearer, JWTs, contraseñas en URLs y pares `clave=secreto`.
pub fn redact_secrets(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    let bytes = input.as_bytes();
    while i < bytes.len() {
        let rest = &input[i..];
        let rest_low = rest.to_ascii_lowercase();

        // 1. Credenciales embebidas en URL: `scheme://user:pass@host`
        if let Some(scheme_end) = URL_SCHEMES
            .iter()
            .find_map(|p| rest_low.starts_with(p).then_some(p.len()))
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
        if let Some(pfx) = TOKEN_PREFIXES.iter().find(|p| rest.starts_with(**p)) {
            let tok_len = rest
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
                .count();
            if tok_len >= pfx.len() + 10 {
                out.push_str(pfx);
                out.push_str("[REDACTED]");
                i += tok_len;
                continue;
            }
        }

        // 3. Cabecera `Bearer <token>`
        if rest_low.starts_with("bearer ") {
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
        if let Some(klen) = SECRET_KEYS
            .iter()
            .find_map(|k| rest_low.starts_with(k).then_some(k.len()))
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

        let ch = rest.chars().next().unwrap();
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
