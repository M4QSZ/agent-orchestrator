use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn clear_composer_ephemeral_overlays(&mut self) {
        self.autocomplete = None;
        self.inline_ghost_suggestion = None;
        self.inline_ghost_from_curated = false;
        self.inline_ghost_tier = None;
        self.dismissed_ghost_prefix = None;
        self.last_autocorrect = None;
        self.last_ghost_text.clear();
        self.last_ghost_cursor = 0;
        self.ghost_reject_recorded_for_word = false;
    }

    pub(in crate::app) fn dismiss_inline_ghost_suggestion(&mut self, cx: &mut Context<Self>) {
        let Some(dismissed) = self.inline_ghost_suggestion.take() else {
            return;
        };
        let tier = self.inline_ghost_tier.take();
        let draft = self.prompt_input.read(cx).value().to_string();
        let current_line = draft.rsplit('\n').next().unwrap_or(&draft);
        let trimmed_line = current_line.trim_start().to_string();
        let trimmed_draft = draft.trim_start().to_string();
        self.autocomplete_usage.record_dismiss_with_tier(
            &trimmed_line,
            &dismissed,
            tier,
            orchestrator_runtime::autocomplete_usage::now_unix_secs(),
        );
        self.autocomplete_usage.save_async();
        self.inline_ghost_from_curated = false;
        self.dismissed_ghost_prefix = Some(trimmed_draft);
        cx.notify();
    }
}

impl AgentCockpitApp {
    pub(super) fn set_composer_text_and_cursor(
        &mut self,
        next: String,
        cursor_byte: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut clamped = cursor_byte.min(next.len());
        while clamped > 0 && !next.is_char_boundary(clamped) {
            clamped -= 1;
        }
        self.draft_was_empty = next.trim().is_empty();
        self.prompt_input.update(cx, |input, cx| {
            input.replace_all(next, window, cx);
            input.set_selected_range(clamped..clamped, cx);
            input.focus(window, cx);
        });
    }

    pub(in crate::app) fn accept_inline_ghost_suggestion(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(suffix) = self.inline_ghost_suggestion.take() else {
            return false;
        };
        let tier = self.inline_ghost_tier.take();
        let (current, cursor) = {
            let input = self.prompt_input.read(cx);
            (input.value().to_string(), input.cursor())
        };
        let cur_line = current
            .get(..clamp_char_boundary(&current, cursor))
            .unwrap_or(&current)
            .rsplit('\n')
            .next()
            .unwrap_or(&current)
            .trim_start();
        self.autocomplete_usage
            .record_accept_with_tier(cur_line, &suffix, false, tier);
        self.autocomplete_usage.save_async();
        let (next, next_cursor) = apply_inline_ghost_full(&current, cursor, &suffix);
        self.last_ghost_text = next.clone();
        self.last_ghost_cursor = next_cursor;
        self.ghost_reject_recorded_for_word = false;
        self.dismissed_ghost_prefix = None;
        self.set_composer_text_and_cursor(next.clone(), next_cursor, window, cx);
        let (next_g, next_tier) =
            self.compute_inline_ghost_suggestion_detailed(&next, next_cursor);
        self.inline_ghost_suggestion = next_g;
        self.inline_ghost_tier = next_tier;
        self.inline_ghost_from_curated =
            next_tier.is_some_and(orchestrator_runtime::predictive::SuggestionTier::is_curated);
        cx.notify();
        true
    }

    /// Acepta una sola palabra del ghost suggestion (`Ctrl+→` / `Option+→` macOS) para completar por partes.
    pub(in crate::app) fn accept_inline_ghost_word(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(suffix) = self.inline_ghost_suggestion.take() else {
            return false;
        };
        let tier = self.inline_ghost_tier;
        let (current, cursor) = {
            let input = self.prompt_input.read(cx);
            (input.value().to_string(), input.cursor())
        };
        let cur_line = current
            .get(..clamp_char_boundary(&current, cursor))
            .unwrap_or(&current)
            .rsplit('\n')
            .next()
            .unwrap_or(&current)
            .trim_start();
        let (next, next_cursor, rest) = apply_inline_ghost_word(&current, cursor, &suffix);
        let accepted_len = suffix.len().saturating_sub(rest.len());
        let accepted_chunk = &suffix[..accepted_len];
        self.autocomplete_usage
            .record_accept_with_tier(cur_line, accepted_chunk, true, tier);
        self.autocomplete_usage.save_async();
        self.last_ghost_text = next.clone();
        self.last_ghost_cursor = next_cursor;
        self.ghost_reject_recorded_for_word = false;
        self.dismissed_ghost_prefix = None;
        self.set_composer_text_and_cursor(next.clone(), next_cursor, window, cx);
        if rest.is_empty() {
            let (next_g, next_tier) =
                self.compute_inline_ghost_suggestion_detailed(&next, next_cursor);
            self.inline_ghost_suggestion = next_g;
            self.inline_ghost_tier = next_tier;
            self.inline_ghost_from_curated =
                next_tier.is_some_and(orchestrator_runtime::predictive::SuggestionTier::is_curated);
        } else {
            self.inline_ghost_suggestion = Some(rest);
        }
        cx.notify();
        true
    }
}

pub(super) fn clamp_char_boundary(s: &str, byte_idx: usize) -> usize {
    let mut idx = byte_idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn is_horizontal_space(c: char) -> bool {
    c == ' ' || c == '\t'
}

fn chars_match_ghost_prefix(typed: char, ghost: char) -> bool {
    if typed == ghost || typed.to_lowercase().eq(ghost.to_lowercase()) {
        return true;
    }
    let ft = orchestrator_runtime::autocomplete_usage::fold_spanish(&typed.to_string());
    let fg = orchestrator_runtime::autocomplete_usage::fold_spanish(&ghost.to_string());
    ft == fg
}

/// Flicker-free prefix trimming on typing: if `new_text` extends `prev_text` at the cursor
/// (end of line or end of text) and the newly typed suffix matches the start of `current_ghost`
/// (exact, case-insensitive, or accent-folded char match), returns the remaining trimmed suffix.
/// Returns `Some("")` if the user typed the entire ghost suggestion (caller should recompute).
pub(in crate::app) fn advance_inline_ghost_on_typing(
    prev_text: &str,
    new_text: &str,
    cursor: usize,
    current_ghost: &str,
) -> Option<String> {
    if current_ghost.is_empty() || new_text.len() <= prev_text.len() {
        return None;
    }
    let cursor_byte = clamp_char_boundary(new_text, cursor);
    let tail_after_cursor = &new_text[cursor_byte..];
    if !tail_after_cursor.is_empty() && !tail_after_cursor.starts_with('\n') {
        return None;
    }
    let prev_before = prev_text.strip_suffix(tail_after_cursor)?;
    let new_before = &new_text[..cursor_byte];
    let typed = new_before.strip_prefix(prev_before)?;
    if typed.is_empty() || typed.contains('\n') {
        return None;
    }
    if let Some(rest) = current_ghost.strip_prefix(typed) {
        return Some(rest.to_string());
    }
    let mut g_chars = current_ghost.char_indices();
    for tc in typed.chars() {
        let (_, gc) = g_chars.next()?;
        if !chars_match_ghost_prefix(tc, gc) {
            return None;
        }
    }
    let next_byte = g_chars.next().map_or(current_ghost.len(), |(idx, _)| idx);
    Some(current_ghost[next_byte..].to_string())
}

fn sanitize_ghost_chunk<'a>(before: &str, chunk: &'a str, after: &str) -> &'a str {
    let mut out = chunk;
    if before.chars().last().is_some_and(is_horizontal_space) {
        out = out.trim_start_matches(is_horizontal_space);
    }
    if after.chars().next().is_some_and(is_horizontal_space) {
        out = out.trim_end_matches(is_horizontal_space);
    }
    out
}

/// Inserts the full ghost suggestion at `cursor`, avoiding double spaces and invalid UTF-8 cuts.
pub(super) fn apply_inline_ghost_full(current: &str, cursor: usize, suffix: &str) -> (String, usize) {
    let insert_at = clamp_char_boundary(current, cursor);
    let before = &current[..insert_at];
    let after = &current[insert_at..];
    let clean = sanitize_ghost_chunk(before, suffix, after);
    let next = format!("{before}{clean}{after}");
    let next_cursor = insert_at + clean.len();
    (next, next_cursor)
}

/// Inserts one word from `suffix` at `cursor` (`Ctrl+Right`), preventing double spaces and
/// UTF-8 / Spanish accent mid-word cuts. Returns `(next_text, next_cursor, remaining_ghost)`.
pub(super) fn apply_inline_ghost_word(current: &str, cursor: usize, suffix: &str) -> (String, usize, String) {
    let insert_at = clamp_char_boundary(current, cursor);
    let before = &current[..insert_at];
    let after = &current[insert_at..];

    let effective = if before.chars().last().is_some_and(is_horizontal_space) {
        suffix.trim_start_matches(is_horizontal_space)
    } else {
        suffix
    };

    // Consume optional leading spaces, then one full Unicode word (preserving accents/combining marks),
    // then the immediately following horizontal whitespace run so `rest` starts cleanly on the next word.
    let mut split_at = effective.len();
    let mut saw_non_ws = false;
    let mut in_trailing_ws = false;
    for (idx, ch) in effective.char_indices() {
        if is_horizontal_space(ch) {
            if saw_non_ws {
                in_trailing_ws = true;
                split_at = idx + ch.len_utf8();
            }
        } else if ch.is_whitespace() {
            if saw_non_ws {
                split_at = idx;
                break;
            }
        } else {
            if in_trailing_ws {
                split_at = idx;
                break;
            }
            saw_non_ws = true;
        }
    }

    let raw_chunk = &effective[..split_at];
    let rest = effective[split_at..].trim_start_matches(is_horizontal_space);
    let clean_chunk = sanitize_ghost_chunk(before, raw_chunk, after);
    let next = format!("{before}{clean_chunk}{after}");
    let next_cursor = insert_at + clean_chunk.len();
    (next, next_cursor, rest.to_string())
}
