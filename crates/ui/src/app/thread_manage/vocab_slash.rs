//! Comando `/vocab` para gestionar el diccionario predictivo personal ES/EN e inspeccionar estadísticas.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn execute_vocab_slash(&mut self, args: &str, cx: &mut Context<Self>) {
        use orchestrator_runtime::predictive::{custom_vocab, en_lexicon, es_lexicon};

        let trimmed = args.trim();
        let (sub, rest) = trimmed
            .split_once(char::is_whitespace)
            .map(|(a, b)| (a.to_ascii_lowercase(), b.trim()))
            .unwrap_or_else(|| (trimmed.to_ascii_lowercase(), ""));

        let msg = match sub.as_str() {
            "add" | "agregar" | "añadir" | "anadir" if !rest.is_empty() => {
                match custom_vocab::add_custom_words(rest) {
                    Ok(added) if added.is_empty() => crate::i18n::t(
                        "No new valid words added (already present or invalid).",
                        "No se agregaron palabras nuevas válidas (ya existen o formato inválido).",
                    )
                    .to_string(),
                    Ok(added) => format!(
                        "{}: {}",
                        crate::i18n::t(
                            "Added to personal predictive dictionary (ES/EN + autocorrect)",
                            "Agregadas al diccionario predictivo personal (ES/EN + autocorrector)",
                        ),
                        added.join(", ")
                    ),
                    Err(e) => e,
                }
            }
            "rm" | "remove" | "del" | "delete" | "quitar" | "borrar" if !rest.is_empty() => {
                match custom_vocab::remove_custom_words(rest) {
                    Ok(removed) if removed.is_empty() => crate::i18n::t(
                        "None of those words were in your personal dictionary.",
                        "Ninguna de esas palabras estaba en tu diccionario personal.",
                    )
                    .to_string(),
                    Ok(removed) => format!(
                        "{}: {}",
                        crate::i18n::t("Removed from personal dictionary", "Quitadas del diccionario personal"),
                        removed.join(", ")
                    ),
                    Err(e) => e,
                }
            }
            "list" | "listar" => {
                let words = custom_vocab::list_custom_words();
                let path = custom_vocab::custom_vocab_path();
                if words.is_empty() {
                    format!(
                        "{}\n{}",
                        crate::i18n::t(
                            "Personal dictionary is empty. Use `/vocab add word1, word2`.",
                            "Tu diccionario personal está vacío. Usa `/vocab add palabra1, palabra2`.",
                        ),
                        path.display()
                    )
                } else {
                    let preview: Vec<&str> = words.iter().take(80).map(String::as_str).collect();
                    let extra = if words.len() > 80 {
                        format!(" (+{})", words.len() - 80)
                    } else {
                        String::new()
                    };
                    format!(
                        "{} ({}): {}{}\n{}",
                        crate::i18n::t("Personal dictionary", "Diccionario personal"),
                        words.len(),
                        preview.join(", "),
                        extra,
                        path.display()
                    )
                }
            }
            _ => {
                let es_w = es_lexicon::vocab_count();
                let en_w = en_lexicon::vocab_count();
                let (es_bi, es_tri) = es_lexicon::ngram_count();
                let (en_bi, en_tri) = en_lexicon::ngram_count();
                let custom = custom_vocab::list_custom_words().len();
                let (es_tok, es_v, en_tok, en_v) = self.autocomplete_usage.lm_stats();
                let tel = &self.autocomplete_usage.telemetry;
                format!(
                    "Predictivo ES/EN (Tab = aceptar · Ctrl+→ = 1 palabra · Esc = descartar)\n\
                     • Léxico ES: {es_w} palabras · n-gramas: {es_bi} bi / {es_tri} tri\n\
                     • Léxico EN: {en_w} words · n-grams: {en_bi} bi / {en_tri} tri\n\
                     • LM personal: ES {es_tok} tokens ({es_v} vocab) · EN {en_tok} tokens ({en_v} vocab)\n\
                     • Diccionario personal (`/vocab add <palabras>`): {custom} ({})\n\
                     • Telemetría: {} aceptaciones · {} chars ahorrados",
                    custom_vocab::custom_vocab_path().display(),
                    tel.accept_full + tel.accept_word,
                    tel.chars_saved,
                )
            }
        };
        self.command_result(msg, cx);
    }
}
