//! Soporte multi-compositor para ghost-text + `Tab` (Main, Project Hub, Peer remoto)
//! y refresco inmediato al mover el cursor sin editar texto.

use super::*;
use super::suggestions::{apply_inline_ghost_full, apply_inline_ghost_word};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum GhostTarget {
    Main,
    ProjectHub,
    Peer,
}

impl AgentCockpitApp {
    fn read_target_text_and_cursor(&self, target: GhostTarget, cx: &Context<Self>) -> (String, usize) {
        match target {
            GhostTarget::Main => {
                let inp = self.prompt_input.read(cx);
                (inp.value().to_string(), inp.cursor())
            }
            GhostTarget::ProjectHub => {
                let inp = self.project_hub_prompt_input.read(cx);
                (inp.value().to_string(), inp.cursor())
            }
            GhostTarget::Peer => {
                let inp = self.peers.prompt_input.read(cx);
                (inp.value().to_string(), inp.cursor())
            }
        }
    }

    fn write_target_text_and_cursor(
        &mut self,
        target: GhostTarget,
        next: String,
        cursor_byte: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let clamped = clamp_char_boundary(&next, cursor_byte);
        match target {
            GhostTarget::Main => {
                self.set_composer_text_and_cursor(next, clamped, window, cx);
            }
            GhostTarget::ProjectHub => {
                self.project_hub_prompt_input.update(cx, |input, cx| {
                    input.replace_all(next, window, cx);
                    input.set_selected_range(clamped..clamped, cx);
                    input.focus(window, cx);
                });
            }
            GhostTarget::Peer => {
                self.peers.prompt_input.update(cx, |input, cx| {
                    input.replace_all(next, window, cx);
                    input.set_selected_range(clamped..clamped, cx);
                    input.focus(window, cx);
                });
            }
        }
    }

    /// Recomputa la sugerencia inline al escribir en Project Hub o en el compositor de Peer remoto.
    pub(in crate::app) fn on_secondary_composer_changed(
        &mut self,
        target: GhostTarget,
        cx: &mut Context<Self>,
    ) {
        let (text_snap, cursor_snap) = self.read_target_text_and_cursor(target, cx);
        let is_empty = text_snap.trim().is_empty();
        if is_empty || text_snap.len() > 2_048 {
            self.inline_ghost_suggestion = None;
            self.inline_ghost_tier = None;
            self.inline_ghost_from_curated = false;
            self.last_ghost_text.clear();
            self.last_ghost_cursor = 0;
            self.ghost_reject_recorded_for_word = false;
            cx.notify();
            return;
        }
        let added_tail = text_snap.strip_prefix(&self.last_ghost_text);
        if added_tail.is_some_and(|a| a.chars().any(char::is_whitespace))
            || text_snap.len() < self.last_ghost_text.len()
        {
            self.ghost_reject_recorded_for_word = false;
        }
        let (next_g, next_tier) =
            self.compute_inline_ghost_suggestion_detailed(&text_snap, cursor_snap);
        self.last_ghost_text = text_snap;
        self.last_ghost_cursor = cursor_snap;
        self.inline_ghost_tier = next_tier;
        self.inline_ghost_from_curated =
            next_tier.is_some_and(orchestrator_runtime::predictive::SuggestionTier::is_curated);
        if self.inline_ghost_suggestion != next_g {
            self.inline_ghost_suggestion = next_g;
            cx.notify();
        }
    }

    /// Evita sugerencias obsoletas de otra línea cuando el usuario mueve el cursor con clic o flechas.
    pub(in crate::app) fn refresh_ghost_on_cursor_move(&mut self, cx: &mut Context<Self>) {
        if self.autocomplete.is_some() {
            return;
        }
        let (text, cursor) = self.read_target_text_and_cursor(GhostTarget::Main, cx);
        if cursor == self.last_ghost_cursor {
            return;
        }
        self.last_ghost_cursor = cursor;
        self.ghost_reject_recorded_for_word = false;
        let (next_g, next_tier) = if text.trim().is_empty() || text.len() > 2_048 {
            (None, None)
        } else {
            self.compute_inline_ghost_suggestion_detailed(&text, cursor)
        };
        self.inline_ghost_tier = next_tier;
        self.inline_ghost_from_curated =
            next_tier.is_some_and(orchestrator_runtime::predictive::SuggestionTier::is_curated);
        if self.inline_ghost_suggestion != next_g {
            self.inline_ghost_suggestion = next_g;
            cx.notify();
        }
    }

    pub(in crate::app) fn accept_inline_ghost_for(
        &mut self,
        target: GhostTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if target == GhostTarget::Main {
            return self.accept_inline_ghost_suggestion(window, cx);
        }
        let Some(suffix) = self.inline_ghost_suggestion.take() else {
            return false;
        };
        let tier = self.inline_ghost_tier.take();
        let (current, cursor) = self.read_target_text_and_cursor(target, cx);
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
        self.write_target_text_and_cursor(target, next.clone(), next_cursor, window, cx);
        let (next_g, next_tier) =
            self.compute_inline_ghost_suggestion_detailed(&next, next_cursor);
        self.inline_ghost_suggestion = next_g;
        self.inline_ghost_tier = next_tier;
        self.inline_ghost_from_curated =
            next_tier.is_some_and(orchestrator_runtime::predictive::SuggestionTier::is_curated);
        cx.notify();
        true
    }

    pub(in crate::app) fn accept_inline_ghost_word_for(
        &mut self,
        target: GhostTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if target == GhostTarget::Main {
            return self.accept_inline_ghost_word(window, cx);
        }
        let Some(suffix) = self.inline_ghost_suggestion.take() else {
            return false;
        };
        let tier = self.inline_ghost_tier;
        let (current, cursor) = self.read_target_text_and_cursor(target, cx);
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
        self.write_target_text_and_cursor(target, next.clone(), next_cursor, window, cx);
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
