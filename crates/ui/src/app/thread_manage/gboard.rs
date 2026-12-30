//! Autocorrección reversible (`$0`, local).
//! Se integra con `prompt_input`: autocorrige al cerrar palabra con espacio/puntuación
//! y revierte con `Backspace` inmediato sin mostrar barras ni chips arriba del input.

use super::*;
use orchestrator_runtime::predictive::autocorrect::{
    autocorrect_committed_word, needs_extra_vocab_for_committed_word,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::app) struct LastAutocorrect {
    pub(in crate::app) start_byte: usize,
    pub(in crate::app) trigger_end_byte: usize,
    pub(in crate::app) original: String,
    pub(in crate::app) replacement: String,
    pub(in crate::app) trigger: String,
}

impl AgentCockpitApp {
    fn gboard_prefer_spanish(&self) -> bool {
        self.ui_language != crate::i18n::UiLanguage::En
    }

    fn collect_gboard_extra_vocab(&self, prefer_es: bool) -> Vec<String> {
        let mut out: Vec<String> = Vec::with_capacity(240);
        for e in self.workspace_entity_index.entities.iter().take(48) {
            if !e.label.is_empty() {
                out.push(e.label.clone());
            }
        }
        if let Ok(guard) = self.prediction_index_cache.lock()
            && let Some((_, tidx)) = guard.as_ref()
        {
            for (_, disp, _) in tidx.domain_words.iter().take(48) {
                out.push(disp.clone());
            }
            for sym in tidx.backtick_symbols.iter().take(24) {
                out.push(sym.clone());
            }
        }
        out.extend(self.autocomplete_usage.top_personal_lm_words(prefer_es, 120));
        out
    }

    /// Intenta autocorregir la palabra recién cerrada con espacio o puntuación.
    /// Devuelve `Some((nuevo_texto, nuevo_cursor))` si aplicó una corrección.
    pub(in crate::app) fn try_apply_gboard_autocorrect(
        &mut self,
        prev_text: &str,
        new_text: &str,
        cursor: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(String, usize)> {
        if self.autocomplete.is_some() || new_text.len() > 2_048 {
            self.last_autocorrect = None;
            return None;
        }
        let cursor = clamp_char_boundary(new_text, cursor);
        // Solo disparar cuando el usuario acaba de insertar 1 delimitador en el cursor.
        if new_text.len() <= prev_text.len() || new_text.len() - prev_text.len() > 4 {
            if let Some(last) = &self.last_autocorrect
                && cursor != last.trigger_end_byte
            {
                self.last_autocorrect = None;
            }
            return None;
        }
        let tail = &new_text[cursor..];
        let prev_before = prev_text.strip_suffix(tail)?;
        let added = new_text[..cursor].strip_prefix(prev_before)?;
        if added.chars().count() != 1 {
            self.last_autocorrect = None;
            return None;
        }
        let trigger_ch = added.chars().next()?;
        if !matches!(trigger_ch, ' ' | ',' | '.' | '?' | '!' | ';' | ':') {
            self.last_autocorrect = None;
            return None;
        }
        let ui_es = self.gboard_prefer_spanish();
        let cur_line = new_text[..cursor].rsplit('\n').next().unwrap_or(&new_text[..cursor]);
        let prefer_es = orchestrator_runtime::autocomplete_usage::detect_draft_prefer_spanish(
            cur_line, "", ui_es,
        );
        let extra_owned = if needs_extra_vocab_for_committed_word(
            new_text,
            cursor,
            prefer_es,
            &self.ignored_autocorrects,
        ) {
            self.collect_gboard_extra_vocab(prefer_es)
        } else {
            Vec::new()
        };
        let extra: Vec<&str> = extra_owned.iter().map(String::as_str).collect();
        let matched = autocorrect_committed_word(
            new_text,
            cursor,
            prefer_es,
            &extra,
            &self.ignored_autocorrects,
        )?;
        let updated = format!(
            "{}{}{}",
            &new_text[..matched.start_byte],
            matched.replacement,
            &new_text[matched.end_byte..]
        );
        let delta = matched.replacement.len() as isize - (matched.end_byte - matched.start_byte) as isize;
        let next_cursor = clamp_char_boundary(&updated, (cursor as isize + delta).max(0) as usize);
        self.last_autocorrect = Some(LastAutocorrect {
            start_byte: matched.start_byte,
            trigger_end_byte: next_cursor,
            original: matched.original,
            replacement: matched.replacement,
            trigger: added.to_string(),
        });
        self.last_ghost_text = updated.clone();
        self.set_composer_text_and_cursor(updated.clone(), next_cursor, window, cx);
        Some((updated, next_cursor))
    }

    /// Revierte la última autocorrección (`Backspace` inmediato o clic en `↩`) y la ignora en esta sesión.
    pub(in crate::app) fn revert_last_autocorrect(
        &mut self,
        from_backspace: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(last) = self.last_autocorrect.clone() else {
            return false;
        };
        let (current, cursor) = {
            let inp = self.prompt_input.read(cx);
            (inp.value().to_string(), inp.cursor())
        };
        if from_backspace && cursor != last.trigger_end_byte {
            return false;
        }
        let expected_end = last.start_byte + last.replacement.len();
        if current.get(last.start_byte..expected_end) != Some(last.replacement.as_str()) {
            self.last_autocorrect = None;
            return false;
        }
        let replace_end = if from_backspace
            && current.get(expected_end..last.trigger_end_byte) == Some(last.trigger.as_str())
        {
            last.trigger_end_byte
        } else {
            expected_end
        };
        let next = format!(
            "{}{}{}",
            &current[..last.start_byte],
            last.original,
            &current[replace_end..]
        );
        let next_cursor = if from_backspace {
            last.start_byte + last.original.len()
        } else {
            let delta = last.original.len() as isize - last.replacement.len() as isize;
            clamp_char_boundary(&next, (cursor as isize + delta).max(0) as usize)
        };
        self.ignored_autocorrects
            .insert(orchestrator_runtime::autocomplete_usage::fold_spanish(&last.original));
        self.last_autocorrect = None;
        self.last_ghost_text = next.clone();
        self.set_composer_text_and_cursor(next.clone(), next_cursor, window, cx);
        cx.notify();
        true
    }
}
