//! Autocorrección reversible y barra de sugerencias estilo Gboard (`$0`, local).
//! Se integra con `prompt_input`: autocorrige al cerrar palabra con espacio/puntuación,
//! revierte con `Backspace` inmediato o clic en `↩`, y ofrece hasta 3 chips contextuales.

use super::*;
use crate::readability::ui_px;
use orchestrator_runtime::predictive::{
    SuggestionChip, autocorrect_committed_word, suggest_word_corrections,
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

    fn collect_gboard_extra_vocab(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::with_capacity(64);
        for e in self.workspace_entity_index.entities.iter().take(48) {
            if !e.label.is_empty() {
                out.push(e.label.as_str());
            }
        }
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
        let prefer_es = self.gboard_prefer_spanish();
        let extra = self.collect_gboard_extra_vocab();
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
        self.refresh_gboard_chips(&next, next_cursor);
        cx.notify();
        true
    }

    pub(in crate::app) fn refresh_gboard_chips(&mut self, text: &str, cursor: usize) {
        if self.autocomplete.is_some() || text.trim().is_empty() || text.len() > 2_048 {
            self.gboard_chips.clear();
            return;
        }
        let cursor = clamp_char_boundary(text, cursor);
        let prefer_es = self.gboard_prefer_spanish();
        let extra = self.collect_gboard_extra_vocab();
        let mut chips = suggest_word_corrections(
            text,
            cursor,
            prefer_es,
            &extra,
            &self.ignored_autocorrects,
            2,
        );
        // Añadir chip contextual de la sugerencia ghost activa (1ª palabra o cláusula corta).
        if chips.len() < 3
            && let Some(ghost) = self.inline_ghost_suggestion.as_deref()
        {
            let trimmed_ghost = ghost.trim();
            if !trimmed_ghost.is_empty() {
                let first_word = trimmed_ghost.split_whitespace().next().unwrap_or(trimmed_ghost);
                let before = &text[..cursor];
                let partial_start = before
                    .char_indices()
                    .rev()
                    .take_while(|&(_, c)| !c.is_whitespace())
                    .last()
                    .map_or(cursor, |(i, _)| i);
                let partial = &before[partial_start..cursor];
                let (label, replacement, r_start, append_space) = if !partial.is_empty()
                    && !ghost.starts_with(char::is_whitespace)
                {
                    let full = format!("{partial}{first_word}");
                    (full.clone(), full, partial_start, true)
                } else {
                    let short = if trimmed_ghost.chars().count() <= 24 {
                        trimmed_ghost.to_string()
                    } else {
                        first_word.to_string()
                    };
                    let needs_lead_space = !before.is_empty()
                        && !before.chars().last().is_some_and(char::is_whitespace);
                    let rep = if needs_lead_space {
                        format!(" {short}")
                    } else {
                        short.clone()
                    };
                    (short, rep, cursor, true)
                };
                if !chips.iter().any(|c| c.label.eq_ignore_ascii_case(&label)) {
                    chips.push(SuggestionChip {
                        label,
                        replacement,
                        replace_start: r_start,
                        replace_end: cursor,
                        is_correction: false,
                        append_space,
                    });
                }
            }
        }
        chips.truncate(3);
        self.gboard_chips = chips;
    }

    pub(in crate::app) fn apply_gboard_chip(
        &mut self,
        chip: SuggestionChip,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.prompt_input.read(cx).value().to_string();
        let start = clamp_char_boundary(&current, chip.replace_start);
        let end = clamp_char_boundary(&current, chip.replace_end).max(start);
        let after = &current[end..];
        let add_space = chip.append_space
            && !chip.replacement.ends_with(char::is_whitespace)
            && !after.chars().next().is_some_and(char::is_whitespace);
        let space = if add_space { " " } else { "" };
        let next = format!("{}{}{}{}", &current[..start], chip.replacement, space, after);
        let next_cursor = start + chip.replacement.len() + space.len();
        self.last_autocorrect = None;
        self.last_ghost_text = next.clone();
        self.dismissed_ghost_prefix = None;
        self.set_composer_text_and_cursor(next.clone(), next_cursor, window, cx);
        let (next_g, next_tier) = self.compute_inline_ghost_suggestion_detailed(&next, next_cursor);
        self.inline_ghost_suggestion = next_g;
        self.inline_ghost_tier = next_tier;
        self.inline_ghost_from_curated =
            next_tier.is_some_and(orchestrator_runtime::predictive::SuggestionTier::is_curated);
        self.refresh_gboard_chips(&next, next_cursor);
        cx.notify();
    }

    pub(in crate::app) fn render_gboard_strip(
        &self,
        is_dark: bool,
        hairline: gpui::Rgba,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let pal = crate::theme::current_palette();
        let _ = hairline;
        let chip_bg = gpui::Hsla {
            alpha: if is_dark { 0.12 } else { 0.07 },
            ..muted
        };
        let chip_border = gpui::Hsla {
            alpha: if is_dark { 0.22 } else { 0.16 },
            ..muted
        };
        let fix_bg = cx.theme().primary.opacity(if is_dark { 0.16 } else { 0.11 });
        let fix_border = cx.theme().primary.opacity(0.35);
        let mut bar = h_flex()
            .w_full()
            .px_1()
            .pb(ui_px(3.))
            .gap_1()
            .flex_wrap()
            .items_center();

        if let Some(last) = &self.last_autocorrect {
            let undo_label = format!("↩ \"{}\"", last.original);
            bar = bar.child(
                div()
                    .id("gboard-undo-autocorrect")
                    .cursor_pointer()
                    .px_2()
                    .py(ui_px(1.5))
                    .rounded_full()
                    .bg(chip_bg)
                    .border_1()
                    .border_color(chip_border)
                    .text_size(ui_px(10.5))
                    .text_color(muted)
                    .hover(move |s| s.bg(pal.row_hover))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.revert_last_autocorrect(false, window, cx);
                    }))
                    .child(undo_label),
            );
        }

        for (ix, chip) in self.gboard_chips.iter().enumerate() {
            let chip_clone = chip.clone();
            let is_fix = chip.is_correction;
            bar = bar.child(
                div()
                    .id(("gboard-chip", ix))
                    .cursor_pointer()
                    .px_2()
                    .py(ui_px(1.5))
                    .rounded_full()
                    .bg(if is_fix { fix_bg } else { chip_bg })
                    .border_1()
                    .border_color(if is_fix { fix_border } else { chip_border })
                    .text_size(ui_px(10.5))
                    .font_weight(if is_fix {
                        gpui::FontWeight::MEDIUM
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .text_color(if is_fix {
                        cx.theme().foreground
                    } else {
                        muted
                    })
                    .hover(move |s| s.bg(pal.row_hover))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.apply_gboard_chip(chip_clone.clone(), window, cx);
                    }))
                    .child(chip.label.clone()),
            );
        }

        bar.into_any_element()
    }
}
