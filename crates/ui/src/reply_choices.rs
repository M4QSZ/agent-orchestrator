//! Render a closing choice list in place. The original answer remains the source for copy,
//! persistence and model history. A choice can only edit the existing composer.
use crate::app::CockpitButton as Button;
use gpui::{Entity, IntoElement, ParentElement as _, Styled as _, div};
use gpui_kit::component::{Sizable as _, h_flex, input::TextareaState, v_flex};
use std::sync::Arc;

pub(crate) struct Menu {
    pub start: usize,
    after: String,
    options: Vec<(String, String)>,
    spanish: bool,
}

fn item(line: &str) -> Option<&str> {
    let (marker, text) = line.trim().split_once(char::is_whitespace)?;
    let key = marker.trim_matches('*');
    let numbered = key
        .strip_suffix(['.', ')'])
        .is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9' | b'a'..=b'h' | b'A'..=b'H']));
    (numbered || matches!(marker, "-" | "*" | "+" | "•" | "▪" | "◦")).then(|| text.trim())
}

pub(crate) fn parse(text: &str) -> Option<Arc<Menu>> {
    // Inspect only the closing exchange, never turn arbitrary steps or examples into actions.
    let mut end = text.len();
    let mut lines = text
        .split_inclusive('\n')
        .rev()
        .map(|line| {
            end -= line.len();
            (end, line)
        })
        .filter(|(_, s)| !s.trim().is_empty())
        .peekable();
    let mut after = Vec::new();
    while item(lines.peek()?.1).is_none() {
        let line = lines.next()?.1.trim();
        if after.len() == 2
            || line.len() > 320
            || line.starts_with("```")
            || line.starts_with("~~~")
        {
            return None;
        }
        after.push(line);
    }
    after.reverse();
    let mut labels = Vec::new();
    let mut start = text.len();
    let mut indent = None;
    while let Some((offset, line)) = lines.peek().copied() {
        let Some(raw) = item(line) else { break };
        let spaces = line.len() - line.trim_start().len();
        if indent.replace(spaces).is_some_and(|n| n != spaces)
            || line.starts_with("    ")
            || line.starts_with('\t')
            || labels.len() == 8
            || raw.contains(['[', ']', '`', '|', '<', '>'])
            || raw.contains("://")
        {
            return None;
        }
        let label = raw.replace("**", "").replace("__", "");
        let label = label.trim_matches('*').trim();
        if label.is_empty() || label.chars().count() > 100 || labels.iter().any(|s| s == label) {
            return None;
        }
        labels.push(label.to_owned());
        start = offset;
        lines.next();
    }
    if labels.len() < 2 {
        return None;
    }
    let before = &text[..start];
    if before
        .lines()
        .map(str::trim_start)
        .filter(|l| l.starts_with("```") || l.starts_with("~~~"))
        .count()
        % 2
        != 0
    {
        return None;
    }
    let intro = lines.next().map_or("", |(_, line)| line.trim());
    let after = after.join("\n");
    let context = format!("{intro}\n{after}").to_lowercase();
    let spanish = [
        "elige",
        "escoge",
        "selecciona",
        "prefieres",
        "cuál",
        "cual quieres",
        "qué quieres",
        "qué te gustaría",
        "por dónde",
        "puedo ayudarte",
        "opciones:",
        "responde con",
    ]
    .iter()
    .any(|cue| context.contains(cue));
    if !spanish
        && ![
            "choose",
            "pick one",
            "pick a",
            "select one",
            "select an",
            "which ",
            "would you like",
            "do you prefer",
            "what do you want",
            "where should we",
            "i can help",
            "reply with",
            "options:",
        ]
        .iter()
        .any(|cue| context.contains(cue))
    {
        return None;
    }
    let options = labels
        .into_iter()
        .rev()
        .map(|label| {
            let clean = label
                .split_once(char::is_whitespace)
                .filter(|(icon, _)| icon.chars().all(|c| !c.is_alphanumeric()))
                .map_or(label.as_str(), |(_, rest)| rest.trim_start());
            let prompt = if spanish {
                format!("Elijo «{clean}».")
            } else {
                format!("I choose “{clean}”.")
            };
            (label, prompt)
        })
        .collect();
    Some(Arc::new(Menu {
        start: before.trim_end().len(),
        after,
        options,
        spanish,
    }))
}

impl Menu {
    // Replace only an untouched suggestion from this menu. Keep any text the user typed.
    fn edit(&self, draft: &str, index: usize) -> (usize, String) {
        let last = draft.rsplit('\n').next().unwrap_or("");
        let prompt = self.options[index].1.clone();
        if self.options.iter().any(|(_, p)| p == last) {
            (draft.len() - last.len(), prompt)
        } else if last.is_empty() {
            (draft.len(), prompt)
        } else {
            (draft.len(), format!("\n{prompt}"))
        }
    }

    pub fn buttons(self: &Arc<Self>, id: usize, input: &Entity<TextareaState>) -> impl IntoElement {
        let hint = if self.spanish {
            "Añadir al mensaje"
        } else {
            "Add to draft"
        };
        let row =
            h_flex()
                .w_full()
                .flex_wrap()
                .gap_1p5()
                .children(self.options.iter().enumerate().map(|(ix, (label, _))| {
                    let input = input.clone();
                    let menu = self.clone();
                    Button::new(("reply-choice", id.wrapping_mul(8).wrapping_add(ix)))
                        .outline()
                        .small()
                        .max_w_full()
                        .tab_stop(true)
                        .label(label.clone())
                        .tooltip(format!("{hint} · {}", self.options[ix].1))
                        .on_click(move |_, window, cx| {
                            input.update(cx, |field, cx| {
                                let draft = field.value();
                                let (start, prompt) = menu.edit(&draft, ix);
                                field.set_selected_range(start..draft.len(), cx);
                                field.replace(prompt, window, cx);
                                field.focus(window, cx);
                            });
                        })
                }));
        v_flex().w_full().gap_2().child(row).children(
            (!self.after.is_empty()).then(|| div().whitespace_normal().child(self.after.clone())),
        )
    }
}

pub(crate) fn plain_reply(
    text: &str,
    id: usize,
    input: &Entity<TextareaState>,
) -> gpui::AnyElement {
    let Some(menu) = parse(text) else {
        return div().child(text.to_owned()).into_any_element();
    };
    let prefix = text[..menu.start].trim_end();
    v_flex()
        .w_full()
        .gap_2()
        .children((!prefix.is_empty()).then(|| div().child(prefix.to_owned())))
        .child(menu.buttons(id, input))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spanish_menu_edits_only_an_untouched_suggestion() {
        let text = "¡Hola!\n\n• 📅 Plan de contenido del mes\n• 🎨 Diseños en Canva\n• 🎬 Video o anuncio UGC\n• ✉️ Campaña de email\n\n¡Elige una y empezamos, croac!";
        let m = parse(text).unwrap();
        assert_eq!(&text[..m.start], "¡Hola!");
        assert_eq!(m.after, "¡Elige una y empezamos, croac!");
        assert_eq!(m.options.len(), 4);
        assert_eq!(m.options[1].0, "🎨 Diseños en Canva");
        let mut draft = "Cliente A".to_string();
        for ix in [0, 1, 1] {
            let (start, value) = m.edit(&draft, ix);
            draft.replace_range(start.., &value);
        }
        assert_eq!(draft, "Cliente A\nElijo «Diseños en Canva».");
        draft.push_str(" Para enero.");
        assert_eq!(m.edit(&draft, 2).0, draft.len());
    }

    #[test]
    fn numbered_and_markdown_choices() {
        for raw in [
            "1. **First**\n\n2. Second",
            "A) First\nB) Second",
            "- First\n- Second",
            "* First\r\n* Second",
        ] {
            let m = parse(&format!("Which would you like?\n{raw}")).unwrap();
            assert_eq!(m.edit("", 0), (0, "I choose “First”.".into()));
            assert_eq!(m.options[1].0, "Second");
        }
    }

    #[test]
    fn ordinary_lists_links_tasks_and_examples_stay_readable() {
        for raw in [
            "Done:\n- One\n- Two",
            "Pick one:\n- First",
            "Choose:\n- [a](url)\n- B",
            "Choose:\n- [ ] A\n- [ ] B",
            "Choose:\n```md\n- A\n- B\n```",
            "Choose:\n- A\n- A",
            "Choose:\n- A\n  - B",
            "Choose:\n    - A\n    - B",
            "Choose:\n- A\n- B\n- C\n- D\n- E\n- F\n- G\n- H\n- I",
        ] {
            assert!(parse(raw).is_none(), "{raw}");
        }
    }
}
