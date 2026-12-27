use super::*;

/// Detecta prompts sintéticos/automáticos de Cockpit que nunca deben contaminar la memoria predictiva.
pub fn is_synthetic_internal_prompt(raw: &str) -> bool {
    let trimmed = raw.trim_start();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.contains("Cockpit · Bugs") || trimmed.contains("Cockpit · Statistics") {
        return true;
    }
    let prefixes = [
        "[Stop-Gate",
        "[Cockpit",
        "[Auto-Failover",
        "[Playtest-Driven",
        "[Make-Tool",
        "[Canva Template",
        "[WhatsApp Studio",
        "[Corrección en vivo",
        "[Correccion en vivo",
        "[Maratón",
        "[Maraton",
        "[Android",
        "[iOS",
        "[Remote",
        "[Timer",
        "[Auto-resume",
        "### Cockpit · Bugs",
        "Reintento automático",
        "Reintento automatico",
        "Revisa las citas de código adjuntas",
        "Revisa las citas de codigo adjuntas",
        "Continúa exactamente la tarea pendiente",
        "Continua exactamente la tarea pendiente",
        "Recuperación automática tras hang silencioso",
        "Recuperacion automatica tras hang silencioso",
        "Continúa el turno interrumpido",
        "Continua el turno interrumpido",
        "Continue silently from the last verified step",
        "Continue from the last verified step",
        "Analiza las imágenes o archivos adjuntos.",
        "Analiza las imagenes o archivos adjuntos.",
        "Analyze the attached images",
        "Corte/interrupción previa",
        "Corte/interrupcion previa",
        "Actúa como un **",
        "Actua como un **",
    ];
    prefixes.iter().any(|p| {
        trimmed.len() >= p.len()
            && trimmed.is_char_boundary(p.len())
            && trimmed[..p.len()].eq_ignore_ascii_case(p)
    })
}

/// Evita persistir secretos, claves API, datos de pago o hashes largos en `autocomplete_usage.json`.
pub fn contains_secret_or_pii(text: &str) -> bool {
    let low = fold_spanish(text);
    // Split detector token prefixes into `(head, tail)` pairs so LLVM `.rodata` pooling
    // never places a contiguous credential prefix adjacent to unrelated ASCII literals.
    const SPLIT_PREFIXES: &[(&str, &str)] = &[
        ("gh", "p_"),
        ("gh", "o_"),
        ("gh", "u_"),
        ("gh", "s_"),
        ("gh", "r_"),
        ("sk", "-ant-"),
        ("sk", "-proj-"),
        ("sb_", "secret_"),
        ("ai", "za"),
        ("ak", "ia"),
    ];
    if SPLIT_PREFIXES.iter().any(|&(a, b)| {
        let mut cursor = low.as_str();
        while let Some(pos) = cursor.find(a) {
            let after = &cursor[pos + a.len()..];
            if after.starts_with(b) {
                return true;
            }
            cursor = after;
        }
        false
    }) {
        return true;
    }
    if [
        "-----begin ",
        "bearer ",
        "xoxb-",
        "xoxp-",
        "visa pre pagada",
        "visa prepagada",
        "tarjeta de credito",
        "tarjeta de debito",
        "mastercard",
        "cvv",
        "contrasena",
        "password",
    ]
    .iter()
    .any(|needle| low.contains(needle))
    {
        return true;
    }
    for tok in text.split_whitespace() {
        let clean = tok.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_' && c != '.');
        if clean.starts_with("sk") && clean.as_bytes().get(2) == Some(&b'-') && clean.len() >= 20 {
            return true;
        }
        if clean.starts_with("eyJ") && clean.matches('.').count() >= 2 && clean.len() >= 30 {
            return true;
        }
        if clean.len() >= 32 && clean.bytes().all(|b| b.is_ascii_hexdigit()) {
            return true;
        }
    }
    false
}

pub(super) fn is_synthetic_ngram_fragment(text: &str) -> bool {
    let f = fold_spanish(text);
    f.contains("interrumpido")
        || f.contains("silencioso")
        || f.contains("adjuntos")
        || f.contains("stop-gate")
        || f.contains("[correccion")
        || f.contains("[cockpit")
        || f.contains("[maraton")
}

pub(super) fn is_known_short_acronym(folded: &str) -> bool {
    matches!(
        folded,
        "ui" | "ux" | "pr" | "ci" | "cd" | "qa" | "os" | "ai" | "ia" | "db" | "ip" | "id" | "ok"
            | "gpu" | "cpu" | "ram" | "api" | "sql" | "ssh" | "mcp" | "cli" | "ios" | "apk"
            | "ipa" | "ota" | "fps" | "lcp" | "tts" | "eof" | "wal" | "lru" | "dns" | "vpn"
            | "lan" | "url" | "uri" | "sdk" | "lsp" | "dom" | "css" | "svg" | "pdf" | "csv"
            | "tsv" | "png" | "jpg" | "mp4" | "wav" | "aaa"
    )
}

fn project_folder_name(project_dir: &str) -> Option<String> {
    let trimmed = project_dir.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return None;
    }
    let last = trimmed.rsplit(['/', '\\']).next()?;
    let folded = fold_spanish(last);
    (folded.chars().count() >= 3).then_some(folded)
}

pub(super) fn phrase_allowed_for_project(
    folded_phrase: &str,
    entry_project: &str,
    entry_count: u32,
    active_project_dir: &str,
) -> bool {
    if active_project_dir.is_empty() || entry_project.is_empty() || entry_project == active_project_dir
    {
        return true;
    }
    // Never leak one-off prompts (`count < 2`) from another project into the active workspace.
    if entry_count < 2 {
        return false;
    }
    // Even repeated prompts that explicitly mention another project's folder name or a project-specific
    // file path/extension stay scoped to their origin project so unrelated repos never bleed.
    if let Some(other_name) = project_folder_name(entry_project)
        && project_folder_name(active_project_dir).as_deref() != Some(other_name.as_str())
        && folded_phrase.contains(&other_name)
    {
        return false;
    }
    if [".rs", ".kt", ".swift", ".md", ".blend", ".lua", ".luau", ".tsx", ".py", "docs/", "crates/"]
        .iter()
        .any(|ext| folded_phrase.contains(ext))
    {
        return false;
    }
    true
}

/// Extrae la primera línea limpia de un prompt de usuario apta para sugerencia ghost-text.
pub fn extract_clean_phrase(raw: &str) -> Option<String> {
    if is_synthetic_internal_prompt(raw) {
        return None;
    }
    let first_line = raw
        .split("\n\n[Adjuntos:")
        .next()
        .unwrap_or(raw)
        .lines()
        .next()
        .unwrap_or("")
        .trim();
    if first_line.is_empty()
        || first_line.starts_with('/')
        || is_synthetic_internal_prompt(first_line)
        || contains_secret_or_pii(first_line)
    {
        return None;
    }
    let len = first_line.chars().count();
    if !(MIN_PHRASE_CHARS..=MAX_PHRASE_CHARS).contains(&len) {
        return None;
    }
    Some(first_line.to_string())
}
