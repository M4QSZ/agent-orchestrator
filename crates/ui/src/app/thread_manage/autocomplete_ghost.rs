use super::*;

/// Computes an inline right-side ghost suffix for the currently selected `/` or `@`
/// autocomplete entry when the cursor sits at the end of the line/draft.
pub(super) fn inline_ghost_for_autocomplete(
    ac: &AutocompleteKind,
    text: &str,
    cursor: usize,
) -> Option<String> {
    let cursor_byte = clamp_char_boundary(text, cursor);
    let tail = &text[cursor_byte..];
    if !tail.is_empty() && !tail.starts_with('\n') {
        return None;
    }

    let (start, end, candidate): (usize, usize, String) = match ac {
        AutocompleteKind::AtFiles {
            start,
            end,
            selected_ix,
            items,
        } => {
            let item = items.get((*selected_ix).min(items.len().saturating_sub(1)))?;
            (*start, *end, item.insert_token.clone())
        }
        AutocompleteKind::SlashSkills {
            start,
            end,
            selected_ix,
            items,
        } => {
            let item = items.get((*selected_ix).min(items.len().saturating_sub(1)))?;
            (*start, *end, format!("/{}", item.name))
        }
    };

    if end != cursor_byte
        || start >= end
        || end > text.len()
        || !text.is_char_boundary(start)
        || !text.is_char_boundary(end)
    {
        return None;
    }
    let typed = &text[start..end];
    // Require at least 1 character after `/` or `@` before painting inline right-side ghost text.
    if typed.chars().count() < 2 {
        return None;
    }

    if let Some(sfx) = strip_prefix_case_insensitive_suffix(&candidate, typed) {
        return Some(sfx);
    }

    // For `@` mentions, also complete basename or entity-after-colon prefixes (e.g. `@comp` -> `oser.rs`),
    // and for fuzzy non-prefix hits (`@cmpr` -> `@crates/ui/src/app/composer.rs`) show a compact right hint.
    if let Some(typed_body) = typed.strip_prefix('@')
        && !typed_body.is_empty()
        && !typed_body.contains('/')
        && let Some(cand_body) = candidate.strip_prefix('@')
    {
        let tail_seg = cand_body
            .rsplit('/')
            .next()
            .and_then(|s| s.rsplit(':').next())
            .unwrap_or(cand_body);
        if let Some(sfx) = strip_prefix_case_insensitive_suffix(tail_seg, typed_body) {
            return Some(sfx);
        }
        if !tail_seg.is_empty() && !tail_seg.eq_ignore_ascii_case(typed_body) {
            return Some(format!(" → {tail_seg}"));
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slash_autocomplete_computes_inline_suffix_for_selected_command() {
        let items = vec![
            SkillInfo {
                name: "compact".into(),
                description: "Compact context".into(),
                source: "Cockpit".into(),
                category: "Comando".into(),
                triggers: vec![],
                path: std::path::PathBuf::new(),
            },
            SkillInfo {
                name: "citar".into(),
                description: "Quote file".into(),
                source: "Cockpit".into(),
                category: "Comando".into(),
                triggers: vec![],
                path: std::path::PathBuf::new(),
            },
        ];
        let ac = AutocompleteKind::SlashSkills {
            start: 0,
            end: 4,
            selected_ix: 0,
            items: items.clone(),
        };
        assert_eq!(
            inline_ghost_for_autocomplete(&ac, "/com", 4).as_deref(),
            Some("pact")
        );
        // Bare `/` stays popup-only without noisy inline suffix.
        let bare = AutocompleteKind::SlashSkills {
            start: 0,
            end: 1,
            selected_ix: 0,
            items,
        };
        assert_eq!(inline_ghost_for_autocomplete(&bare, "/", 1), None);
    }

    #[test]
    fn at_autocomplete_computes_inline_suffix_for_paths_virtuals_and_basenames() {
        let items = vec![
            AtAutocompleteItem {
                display: "@crates/ui/src/app/composer.rs".into(),
                insert_token: "@crates/ui/src/app/composer.rs".into(),
                detail: String::new(),
                badge: "archivo".into(),
                kind: AtItemKind::File,
            },
            AtAutocompleteItem {
                display: "@diff".into(),
                insert_token: "@diff".into(),
                detail: String::new(),
                badge: "git diff".into(),
                kind: AtItemKind::VirtualDiff,
            },
        ];
        let ac_base = AutocompleteKind::AtFiles {
            start: 7,
            end: 12,
            selected_ix: 0,
            items: items.clone(),
        };
        assert_eq!(
            inline_ghost_for_autocomplete(&ac_base, "revisa @comp", 12).as_deref(),
            Some("oser.rs")
        );
        let ac_virt = AutocompleteKind::AtFiles {
            start: 0,
            end: 3,
            selected_ix: 1,
            items: items.clone(),
        };
        assert_eq!(
            inline_ghost_for_autocomplete(&ac_virt, "@di", 3).as_deref(),
            Some("ff")
        );
        let ac_fuzzy = AutocompleteKind::AtFiles {
            start: 0,
            end: 5,
            selected_ix: 0,
            items,
        };
        assert_eq!(
            inline_ghost_for_autocomplete(&ac_fuzzy, "@cmpr", 5).as_deref(),
            Some(" → composer.rs")
        );
    }
}
