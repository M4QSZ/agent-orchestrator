use super::*;

fn mention_at_cursor(mut text: String, cursor: usize) -> (String, usize) {
    let mut at = cursor.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    if extract_trigger_at_cursor(&text, at, '@').is_some() {
        return (text, at);
    }
    let token = if at == 0 || text[..at].ends_with(char::is_whitespace) { "@" } else { " @" };
    text.insert_str(at, token);
    (text, at + token.len())
}

#[test]
fn mention_keeps_the_draft_and_opens_at_the_caret() {
    for (draft, offset, expected) in [
        ("", 0, "@"),
        ("hola mundo", 4, "hola @ mundo"),
        ("sí ", 4, "sí @"),
        ("a @src", 6, "a @src"),
    ] {
        let (next, caret) = mention_at_cursor(draft.into(), offset);
        assert_eq!(next, expected);
        assert!(extract_trigger_at_cursor(&next, caret, '@').is_some());
    }
}

impl AgentCockpitApp {
    pub(in crate::app) fn refresh_autocomplete(&mut self, cx: &mut Context<Self>) -> bool {
        let had_ac = self.autocomplete.is_some();
        let (text, cursor) = {
            let input = self.prompt_input.read(cx);
            (input.value().to_string(), input.cursor())
        };

        if let Some((start, end, query)) = extract_trigger_at_cursor(&text, cursor, '@') {
            if self.workspace_entries.is_empty() {
                self.refresh_workspace_entries(cx);
            }
            if self.workspace_entity_index.entities.is_empty() {
                self.rebuild_workspace_entity_index();
            }
            let recent_files: HashSet<String> = self
                .active_thread_ref()
                .map(|th| {
                    th.turns
                        .iter()
                        .rev()
                        .take(8)
                        .flat_map(|tu| {
                            tu.modified_files
                                .iter()
                                .map(|m| m.path.replace('\\', "/").to_ascii_lowercase())
                                .chain(
                                    tu.analyzed_files
                                        .iter()
                                        .map(|p| p.replace('\\', "/").to_ascii_lowercase()),
                                )
                        })
                        .collect()
                })
                .unwrap_or_default();

            let lang = self.ui_language;
            let now_secs = orchestrator_runtime::autocomplete_usage::now_unix_secs();
            let in_general = is_general_chat_dir(&self.working_dir);
            let mut scored: Vec<(i32, AtAutocompleteItem)> = Vec::new();
            let entity_to_at_item = |ent: orchestrator_runtime::predictive::MentionEntity| {
                let token = ent.kind.at_insert_token(&ent.id);
                let detail = if !ent.label.is_empty() && !ent.label.eq_ignore_ascii_case(&ent.id) {
                    if ent.detail.is_empty() {
                        ent.label.clone()
                    } else {
                        format!("{} · {}", ent.label, ent.detail)
                    }
                } else {
                    ent.detail.clone()
                };
                AtAutocompleteItem {
                    display: token.clone(),
                    insert_token: token,
                    detail,
                    badge: ent.kind.prefix_tag().to_string(),
                    kind: AtItemKind::Entity(ent.kind),
                }
            };

            // `@path/file.rs#symbol` precision symbol completion powered by `code_intel::symbol_ranges_for_file`.
            if let Some((file_part, sym_query)) = query.split_once('#')
                && !file_part.trim().is_empty()
                && !in_general
            {
                let rel_norm = file_part.trim().trim_start_matches(['/', '\\']);
                let full_path = self.working_dir.join(rel_norm);
                if full_path.is_file()
                    && orchestrator_runtime::code_intel::is_skeleton_supported(&full_path)
                    && let Ok(src) = std::fs::read_to_string(&full_path)
                {
                    let spans = orchestrator_runtime::code_intel::symbol_ranges_for_file(&full_path, &src);
                    let mut seen_syms = std::collections::HashSet::<String>::new();
                    for sp in spans {
                        // Extract primary identifier from signature (e.g. `pub fn foo(...)` -> `foo`).
                        let ident = sp
                            .signature
                            .split(['(', '<', '{', ':', '='])
                            .next()
                            .unwrap_or(&sp.signature)
                            .split_whitespace()
                            .last()
                            .unwrap_or("")
                            .trim();
                        if ident.len() < 2 || !seen_syms.insert(ident.to_string()) {
                            continue;
                        }
                        if let Some(sc) = fuzzy_match_score(sym_query, ident) {
                            let tok = format!("@{rel_norm}#{ident}");
                            scored.push((
                                sc + 120,
                                AtAutocompleteItem {
                                    display: tok.clone(),
                                    insert_token: tok,
                                    detail: rel_norm.to_string(),
                                    badge: "sym".to_string(),
                                    kind: AtItemKind::Entity(
                                        orchestrator_runtime::predictive::EntityKind::Symbol,
                                    ),
                                },
                            ));
                        }
                    }
                }
            }

            if scored.is_empty() && is_prefixed_at_entity_query(&query) {
                for (sc, ent) in self.workspace_entity_index.search_at_entities(&query, 12) {
                    scored.push((sc + 140, entity_to_at_item(ent)));
                }
            } else if scored.is_empty() && !query.contains('#') {
                let virtuals: &[(&str, AtItemKind, &str)] = if in_general {
                    &[
                        ("errors", AtItemKind::VirtualErrors, crate::i18n::tr(lang, "errors", "errores")),
                        ("last", AtItemKind::VirtualLast, crate::i18n::tr(lang, "last turn", "último turno")),
                    ]
                } else {
                    &[
                        ("diff", AtItemKind::VirtualDiff, "git diff"),
                        ("errors", AtItemKind::VirtualErrors, crate::i18n::tr(lang, "errors", "errores")),
                        ("last", AtItemKind::VirtualLast, crate::i18n::tr(lang, "last turn", "último turno")),
                    ]
                };
                for &(virt, kind, badge) in virtuals {
                    if let Some(sc) = fuzzy_match_score(&query, virt) {
                        let bonus = self.autocomplete_usage.file_bonus(virt, now_secs);
                        let tok = format!("@{virt}");
                        scored.push((
                            sc + bonus + if query.is_empty() { 45 } else { 55 },
                            AtAutocompleteItem {
                                display: tok.clone(),
                                insert_token: tok,
                                detail: String::new(),
                                badge: badge.to_string(),
                                kind,
                            },
                        ));
                    }
                }
                let ent_limit = if query.is_empty() { 5 } else { 12 };
                for (sc, ent) in self.workspace_entity_index.search_at_entities(&query, ent_limit) {
                    let adj = if query.is_empty() { sc.min(90) } else { sc };
                    scored.push((adj, entity_to_at_item(ent)));
                }
                if query.chars().count() >= 2 {
                    for (sc, ent) in self
                        .workspace_entity_index
                        .search_at_entities(&format!("#{query}"), 4)
                    {
                        scored.push((sc - 8, entity_to_at_item(ent)));
                    }
                }
                for e in &self.workspace_entries {
                    if let Some(mut sc) = fuzzy_match_score(&query, &e.rel_path) {
                        let norm = e.rel_path.replace('\\', "/").to_ascii_lowercase();
                        if recent_files.contains(&norm) {
                            sc += 65;
                        }
                        sc += self.autocomplete_usage.file_bonus(&norm, now_secs);
                        let tok = format!("@{}", e.rel_path);
                        let (kind, badge) = if e.is_dir {
                            (AtItemKind::Dir, crate::i18n::tr(lang, "folder", "carpeta"))
                        } else {
                            (AtItemKind::File, crate::i18n::tr(lang, "file", "archivo"))
                        };
                        scored.push((
                            sc,
                            AtAutocompleteItem {
                                display: tok.clone(),
                                insert_token: tok,
                                detail: String::new(),
                                badge: badge.to_string(),
                                kind,
                            },
                        ));
                    }
                }
            }
            scored.sort_by(|a, b| {
                b.0.cmp(&a.0)
                    .then_with(|| a.1.display.len().cmp(&b.1.display.len()))
                    .then_with(|| a.1.display.cmp(&b.1.display))
            });
            let mut seen_toks = HashSet::<String>::new();
            let items: Vec<AtAutocompleteItem> = scored
                .into_iter()
                .filter(|(_, item)| seen_toks.insert(item.insert_token.to_ascii_lowercase()))
                .take(12)
                .map(|(_, item)| item)
                .collect();
            if !in_general && items.iter().any(|e| e.kind == AtItemKind::VirtualDiff) {
                let dir = self.working_dir.clone();
                let stale = self
                    .cached_git_diff_stat
                    .get(&dir)
                    .is_none_or(|(ts, _)| ts.elapsed() >= std::time::Duration::from_secs(20));
                if stale {
                    cx.spawn(async move |weak, cx| {
                        let stat_out = cx
                            .background_executor()
                            .spawn(async move {
                                let mut cmd = std::process::Command::new("git");
                                cmd.args(["diff", "--stat"]).current_dir(&dir);
                                #[cfg(target_os = "windows")]
                                {
                                    use std::os::windows::process::CommandExt as _;
                                    cmd.creation_flags(0x0800_0000);
                                }
                                cmd.output()
                                    .ok()
                                    .filter(|o| o.status.success())
                                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                                    .unwrap_or_default()
                            })
                            .await;
                        let _ = weak.update(cx, |this, _| {
                            let d = this.working_dir.clone();
                            if this.cached_git_diff_stat.len() >= 32
                                && !this.cached_git_diff_stat.contains_key(&d)
                                && let Some(oldest) = this
                                    .cached_git_diff_stat
                                    .iter()
                                    .min_by_key(|(_, (ts, _))| *ts)
                                    .map(|(k, _)| k.clone())
                            {
                                this.cached_git_diff_stat.remove(&oldest);
                            }
                            this.cached_git_diff_stat
                                .insert(d, (std::time::Instant::now(), stat_out));
                        });
                    })
                    .detach();
                }
            }
            let ac = AutocompleteKind::AtFiles {
                start,
                end,
                selected_ix: 0,
                items,
            };
            self.inline_ghost_suggestion = inline_ghost_for_autocomplete(&ac, &text, cursor);
            self.autocomplete = Some(ac);
        } else if let Some((start, end, query)) = extract_trigger_at_cursor(&text, cursor, '/') {
            let now_secs = orchestrator_runtime::autocomplete_usage::now_unix_secs();
            let native_commands = orchestrator_runtime::slash::autocomplete();
            let mut seen_names = std::collections::HashSet::<String>::new();
            let mut scored: Vec<(i32, SkillInfo)> = native_commands
                .iter()
                .chain(self.skills.iter())
                .filter(|s| seen_names.insert(s.name.to_ascii_lowercase()))
                .filter_map(|s| {
                    let name_sc = fuzzy_match_score(&query, &s.name).map(|v| v + 40);
                    let trigger_sc = s
                        .triggers
                        .iter()
                        .filter_map(|t| fuzzy_match_score(&query, t).map(|v| v + 32))
                        .max();
                    let desc_sc = fuzzy_match_score(&query, &s.description);
                    let cat_sc = fuzzy_match_score(&query, s.category).map(|v| v.saturating_sub(5));
                    let best = [name_sc, trigger_sc, desc_sc, cat_sc]
                        .into_iter()
                        .flatten()
                        .max()?;
                    let freq_bonus = self.autocomplete_usage.slash_bonus(&s.name, now_secs);
                    Some((best + freq_bonus, s.clone()))
                })
                .collect();
            scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
            let items: Vec<SkillInfo> = scored.into_iter().take(12).map(|(_, s)| s).collect();
            if items.is_empty() && !query.is_empty() {
                self.autocomplete = None;
            } else {
                let ac = AutocompleteKind::SlashSkills {
                    start,
                    end,
                    selected_ix: 0,
                    items,
                };
                self.inline_ghost_suggestion = inline_ghost_for_autocomplete(&ac, &text, cursor);
                self.autocomplete = Some(ac);
            }
        } else {
            self.autocomplete = None;
        }
        if had_ac || self.autocomplete.is_some() {
            cx.notify();
            true
        } else {
            false
        }
    }

    pub(in crate::app) fn move_autocomplete_selection(&mut self, delta: isize, cx: &mut Context<Self>) -> bool {
        let Some(ac) = self.autocomplete.as_mut() else {
            return false;
        };
        let (sel, len) = match ac {
            AutocompleteKind::AtFiles { selected_ix, items, .. } => (selected_ix, items.len()),
            AutocompleteKind::SlashSkills { selected_ix, items, .. } => (selected_ix, items.len()),
        };
        if len == 0 {
            return false;
        }
        let next = (*sel as isize + delta).rem_euclid(len as isize) as usize;
        if *sel != next {
            *sel = next;
            let (text, cursor) = {
                let input = self.prompt_input.read(cx);
                (input.value().to_string(), input.cursor())
            };
            self.inline_ghost_suggestion = self
                .autocomplete
                .as_ref()
                .and_then(|ac| inline_ghost_for_autocomplete(ac, &text, cursor));
            cx.notify();
        }
        true
    }

    pub(in crate::app) fn accept_selected_autocomplete(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let token = match self.autocomplete.as_ref() {
            Some(AutocompleteKind::AtFiles { selected_ix, items, .. }) => items
                .get((*selected_ix).min(items.len().saturating_sub(1)))
                .map(|e| e.insert_token.clone()),
            Some(AutocompleteKind::SlashSkills { selected_ix, items, .. }) => items
                .get((*selected_ix).min(items.len().saturating_sub(1)))
                .map(|s| format!("/{}", s.name)),
            None => None,
        };
        if let Some(tok) = token {
            self.apply_autocomplete_token(tok, window, cx);
            true
        } else {
            false
        }
    }
}

impl AgentCockpitApp {
    pub(in crate::app) fn trigger_mention(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.prompt_input.read(cx);
        let (text, caret) = mention_at_cursor(input.value().to_string(), input.cursor());
        self.set_composer_text_and_cursor(text, caret, window, cx);
        self.refresh_autocomplete(cx);
    }

    pub(in crate::app) fn apply_autocomplete_token(
        &mut self,
        replacement: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.project_hub_dir.is_some() {
            let current = self.project_hub_prompt_input.read(cx).value().to_string();
            let sep = if current.is_empty() || current.ends_with(char::is_whitespace) {
                ""
            } else {
                " "
            };
            let next = format!("{current}{sep}{replacement} ");
            if let Some(cmd) = replacement.strip_prefix('/') {
                self.autocomplete_usage.record_slash(cmd);
                self.autocomplete_usage.save_async();
            }
            self.project_hub_prompt_input.update(cx, |i, cx| {
                i.set_value(next, window, cx);
                i.focus(window, cx);
            });
            cx.notify();
            return;
        }
        let current = self.prompt_input.read(cx).value().to_string();
        let bounds = match &self.autocomplete {
            Some(AutocompleteKind::AtFiles { start, end, .. })
            | Some(AutocompleteKind::SlashSkills { start, end, .. }) => Some((*start, *end)),
            None => None,
        };
        let (next, next_cursor) = if let Some((start, end)) = bounds
            && start <= end
            && end <= current.len()
            && current.is_char_boundary(start)
            && current.is_char_boundary(end)
        {
            let head = &current[..start];
            let tail = current[end..].trim_start();
            let inserted_end = start + replacement.len() + 1;
            if tail.is_empty() {
                (format!("{head}{replacement} "), inserted_end)
            } else {
                (format!("{head}{replacement} {tail}"), inserted_end)
            }
        } else {
            let sep = if current.is_empty() || current.ends_with(char::is_whitespace) {
                ""
            } else {
                " "
            };
            let out = format!("{current}{sep}{replacement} ");
            let pos = out.len();
            (out, pos)
        };
        if let Some(cmd) = replacement.strip_prefix('/') {
            self.autocomplete_usage.record_slash(cmd);
            self.autocomplete_usage.save_async();
        } else if let Some(file) = replacement.strip_prefix('@') {
            self.autocomplete_usage.record_file(file);
            self.autocomplete_usage.save_async();
            // Proactively warm PASTE skeleton cache while the user finishes composing their prompt.
            if !matches!(file, "diff" | "errors" | "last") {
                let candidate = self.working_dir.join(file);
                if candidate.is_file() {
                    orchestrator_runtime::speculative_cache::prefetch_skeletons(vec![candidate]);
                }
            }
        }
        self.autocomplete = None;
        self.dismissed_ghost_prefix = None;
        self.set_composer_text_and_cursor(next.clone(), next_cursor, window, cx);
        let (next_g, next_tier) =
            self.compute_inline_ghost_suggestion_detailed(&next, next_cursor);
        self.inline_ghost_suggestion = next_g;
        self.inline_ghost_tier = next_tier;
        self.inline_ghost_from_curated =
            next_tier.is_some_and(orchestrator_runtime::predictive::SuggestionTier::is_curated);
        cx.notify();
    }
}
