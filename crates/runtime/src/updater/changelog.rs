//! Parser de `CHANGELOG.md` embebido y notas remotas de GitHub Releases para el modal Novedades.

use std::collections::HashMap;

use super::CURRENT_VERSION;
use super::changelog_badges::{infer_badge_from_text, map_scope_badge, section_heading_badge};
use super::whats_new::{ReleaseHighlight, ReleaseNotesEntry};

const EMBEDDED_CHANGELOG: &str = include_str!("../../../../CHANGELOG.md");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteReleaseHighlight {
    pub badge_es: &'static str,
    pub badge_en: &'static str,
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub(super) struct ParsedRelease {
    pub(super) version: String,
    pub(super) date: String,
    pub(super) items: Vec<RemoteReleaseHighlight>,
}

fn leak_str(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

pub(super) fn parse_semver_tuple(raw: &str) -> (u64, u64, u64) {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let mut parts = clean.split('.').map(|p| {
        p.chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse::<u64>()
            .unwrap_or(0)
    });
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn parse_version_heading(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("## ")?.trim();
    let (ver_token, tail) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let version = ver_token
        .trim_matches(|c| matches!(c, '[' | ']' | 'v' | 'V'))
        .to_string();
    let valid = version.split('.').count() == 3
        && version
            .split('.')
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    if !valid {
        return None;
    }
    let date = tail
        .trim()
        .trim_start_matches(['-', '('])
        .trim_end_matches(')')
        .trim();
    let date = if date.len() == 10 && date.as_bytes()[4] == b'-' && date.as_bytes()[7] == b'-' {
        date.to_string()
    } else {
        String::new()
    };
    Some((version, date))
}

fn clean_markdown_inline(raw: &str) -> String {
    raw.replace("**", "").replace('`', "").trim().to_string()
}

fn split_colon_outside_url(text: &str) -> Option<(&str, &str)> {
    for (idx, _) in text.match_indices(": ") {
        if (12..=96).contains(&idx) {
            let before = &text[..idx];
            if !before.ends_with("http") && !before.ends_with("https") {
                return Some((before.trim(), text[idx + 2..].trim()));
            }
        }
    }
    None
}

fn parse_bullet_line(
    raw: &str,
    section_badge: Option<(&'static str, &'static str)>,
) -> Option<RemoteReleaseHighlight> {
    let trimmed = raw.trim();
    let content = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))?
        .trim();
    if content.is_empty() || content.to_ascii_lowercase().starts_with("**full changelog**") {
        return None;
    }

    if let Some(rest) = content.strip_prefix("**")
        && let Some((bold, after_bold)) = rest.split_once("**")
    {
        let label = bold.trim().trim_end_matches(':').trim();
        let after = after_bold.trim().trim_start_matches(':').trim();
        if !label.is_empty() && !after.is_empty() {
            if label.len() <= 28
                && let Some(badge) = map_scope_badge(label)
            {
                let cleaned = clean_markdown_inline(after);
                let (title, detail) = split_colon_outside_url(&cleaned)
                    .map(|(t, d)| (t.to_string(), d.to_string()))
                    .unwrap_or((cleaned, String::new()));
                return Some(RemoteReleaseHighlight {
                    badge_es: badge.0,
                    badge_en: badge.1,
                    title,
                    detail,
                });
            }
            let badge = section_badge.unwrap_or_else(|| infer_badge_from_text(label));
            return Some(RemoteReleaseHighlight {
                badge_es: badge.0,
                badge_en: badge.1,
                title: clean_markdown_inline(label),
                detail: clean_markdown_inline(after),
            });
        }
    }

    let cleaned = clean_markdown_inline(content);
    let badge = section_badge.unwrap_or_else(|| infer_badge_from_text(&cleaned));
    let (title, detail) = split_colon_outside_url(&cleaned)
        .map(|(t, d)| (t.to_string(), d.to_string()))
        .unwrap_or((cleaned, String::new()));
    Some(RemoteReleaseHighlight {
        badge_es: badge.0,
        badge_en: badge.1,
        title,
        detail,
    })
}

/// Parsea el cuerpo Markdown de una release de GitHub en viñetas estructuradas.
pub fn parse_remote_release_highlights(body: &str) -> Vec<RemoteReleaseHighlight> {
    let mut section_badge = None;
    let mut out = Vec::new();
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("### ") {
            section_badge = section_heading_badge(trimmed);
            continue;
        }
        if let Some(item) = parse_bullet_line(trimmed, section_badge) {
            out.push(item);
            if out.len() >= 12 {
                break;
            }
        }
    }
    out
}

pub(super) fn parse_changelog_markdown(markdown: &str) -> Vec<ParsedRelease> {
    let mut releases: Vec<ParsedRelease> = Vec::new();
    let mut current: Option<ParsedRelease> = None;
    let mut section_badge = None;

    for line in markdown.lines() {
        let trimmed = line.trim();
        if let Some((version, date)) = parse_version_heading(trimmed) {
            if let Some(prev) = current.take()
                && !prev.items.is_empty()
            {
                releases.push(prev);
            }
            section_badge = None;
            current = Some(ParsedRelease {
                version,
                date,
                items: Vec::new(),
            });
            continue;
        }
        let Some(entry) = current.as_mut() else {
            continue;
        };
        if trimmed.starts_with("### ") {
            section_badge = section_heading_badge(trimmed);
            continue;
        }
        if let Some(item) = parse_bullet_line(trimmed, section_badge) {
            entry.items.push(item);
        }
    }
    if let Some(prev) = current
        && !prev.items.is_empty()
    {
        releases.push(prev);
    }
    releases
}

fn synthesize_headlines(items: &[RemoteReleaseHighlight]) -> (String, String) {
    let mut es_scopes: Vec<&str> = Vec::new();
    let mut en_scopes: Vec<&str> = Vec::new();
    for item in items {
        if !es_scopes.contains(&item.badge_es) && es_scopes.len() < 3 {
            es_scopes.push(item.badge_es);
        }
        if !en_scopes.contains(&item.badge_en) && en_scopes.len() < 3 {
            en_scopes.push(item.badge_en);
        }
    }
    let join_list = |parts: &[&str], conj: &str| match parts.len() {
        0 => String::new(),
        1 => parts[0].to_string(),
        2 => format!("{} {conj} {}", parts[0], parts[1]),
        _ => format!("{}, {} {conj} {}", parts[0], parts[1], parts[2]),
    };
    let es_area = join_list(&es_scopes, "y");
    let en_area = join_list(&en_scopes, "&");
    if items.len() == 1 {
        (format!("Novedades en {es_area}"), format!("Updates in {en_area}"))
    } else {
        (
            format!("{} novedades en {es_area}", items.len()),
            format!("{} updates in {en_area}", items.len()),
        )
    }
}

fn to_static_entry(parsed: ParsedRelease) -> ReleaseNotesEntry {
    let (headline_es, headline_en) = synthesize_headlines(&parsed.items);
    let items: Vec<ReleaseHighlight> = parsed
        .items
        .into_iter()
        .map(|item| {
            let title = leak_str(item.title);
            let detail = leak_str(item.detail);
            ReleaseHighlight {
                badge_es: item.badge_es,
                badge_en: item.badge_en,
                title_es: title,
                title_en: title,
                detail_es: detail,
                detail_en: detail,
            }
        })
        .collect();
    ReleaseNotesEntry {
        version: leak_str(parsed.version),
        date: leak_str(parsed.date),
        headline_es: leak_str(headline_es),
        headline_en: leak_str(headline_en),
        items: Box::leak(items.into_boxed_slice()),
    }
}

pub(super) fn merge_release_history(
    curated: &[ReleaseNotesEntry],
    manifest: &serde_json::Value,
) -> Vec<ReleaseNotesEntry> {
    let mut by_version: HashMap<&'static str, ReleaseNotesEntry> = HashMap::new();
    for parsed in parse_changelog_markdown(EMBEDDED_CHANGELOG) {
        let entry = to_static_entry(parsed);
        by_version.insert(entry.version, entry);
    }
    for &entry in curated {
        by_version.insert(entry.version, entry);
    }
    if !by_version.contains_key(CURRENT_VERSION) {
        by_version.insert(
            CURRENT_VERSION,
            ReleaseNotesEntry {
                version: CURRENT_VERSION,
                date: "",
                headline_es: "Actualización de Cockpit",
                headline_en: "Cockpit update",
                items: &[],
            },
        );
    }

    let mut entries: Vec<ReleaseNotesEntry> = by_version.into_values().collect();
    entries.sort_by(|a, b| parse_semver_tuple(b.version).cmp(&parse_semver_tuple(a.version)));
    for entry in &mut entries {
        if let Some(ts) = manifest["releaseTimes"][entry.version]
            .as_i64()
            .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
        {
            entry.date = leak_str(ts.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string());
        }
    }
    entries
}
