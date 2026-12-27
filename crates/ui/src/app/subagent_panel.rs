//! Panel lateral de inspección detallada de subagentes delegados.

use crate::readability::ui_px;
use super::*;

pub(in crate::app) fn normalize_subagent_rel_path(raw: &str, ws_root_norm: &str) -> String {
    let norm = raw
        .trim()
        .replace('\\', "/")
        .trim_start_matches("//?/")
        .to_string();
    if !ws_root_norm.is_empty()
        && let Some(rest) = strip_prefix_case_insensitive(&norm, ws_root_norm)
        && (rest.is_empty() || rest.starts_with('/'))
    {
        return rest.trim_start_matches('/').to_string();
    }
    norm.trim_start_matches("./").to_string()
}

pub(in crate::app) fn dedup_subagent_files(files: &[String], ws_root_norm: &str) -> Vec<String> {
    let mut seen = HashSet::<String>::new();
    let mut out = Vec::new();
    for raw in files.iter().rev() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let rel = normalize_subagent_rel_path(trimmed, ws_root_norm);
        if rel.is_empty() {
            continue;
        }
        if seen.insert(rel.to_lowercase()) {
            out.push(rel);
            if out.len() >= 40 {
                break;
            }
        }
    }
    out
}

pub(in crate::app) fn compact_subagent_model_label(kind: AgentKind, raw_model: &str) -> String {
    let base = raw_model
        .trim()
        .rsplit('/')
        .next()
        .unwrap_or(raw_model.trim())
        .trim_end_matches(":free")
        .replace("-a55b", "");
    if base.is_empty() {
        return String::new();
    }
    if base.contains(' ') {
        return compact_model_label(kind, &base);
    }
    let raw_parts: Vec<&str> = base.split('-').filter(|p| !p.is_empty()).collect();
    if raw_parts.is_empty() {
        return base;
    }
    let mut parts: Vec<&str> = raw_parts;
    if parts.first().is_some_and(|p| p.eq_ignore_ascii_case("gemini")) && parts.len() > 1 {
        parts.remove(0);
        if parts.first().is_some_and(|p| *p == "4") && parts.len() > 1 {
            let next_low = parts[1].to_ascii_lowercase();
            let is_generic = matches!(
                next_low.as_str(),
                "flash" | "pro" | "ultra" | "mini" | "nano" | "lite" | "image" | "preview"
            ) || next_low.chars().next().is_some_and(|c| c.is_ascii_digit());
            if !is_generic {
                parts.remove(0);
            }
        }
    } else if parts.first().is_some_and(|p| p.eq_ignore_ascii_case("claude")) && parts.len() > 1 {
        parts.remove(0);
    } else if kind == AgentKind::CodexCli
        && parts
            .first()
            .is_some_and(|p| p.eq_ignore_ascii_case("gpt") || p.eq_ignore_ascii_case("codex"))
        && parts.len() > 1
    {
        parts.remove(0);
    }
    let mut out: Vec<String> = Vec::with_capacity(parts.len());
    let mut i = 0;
    while i < parts.len() {
        let tok = parts[i];
        let low = tok.to_ascii_lowercase();
        if i + 1 < parts.len()
            && tok.len() == 1
            && tok.chars().all(|c| c.is_ascii_digit())
            && parts[i + 1].len() == 1
            && parts[i + 1].chars().all(|c| c.is_ascii_digit())
        {
            out.push(format!("{tok}.{}", parts[i + 1]));
            i += 2;
            continue;
        }
        let formatted = match low.as_str() {
            "medium" => "Med".to_string(),
            "xhigh" => "XHigh".to_string(),
            "high" => "High".to_string(),
            "low" => "Low".to_string(),
            "deepseek" => "DeepSeek".to_string(),
            "free" => {
                i += 1;
                continue;
            }
            _ if tok.chars().next().is_some_and(|c| c.is_ascii_digit()) => tok.to_string(),
            _ => {
                let mut chars = tok.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            }
        };
        if !formatted.is_empty() {
            out.push(formatted);
        }
        i += 1;
    }
    if out.is_empty() {
        base
    } else {
        out.join(" ")
    }
}

impl AgentCockpitApp {
    pub(in crate::app) fn render_subagent_panel(
        &self,
        session: &orchestrator_runtime::coordination::ActiveSession,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let muted = cx.theme().muted_foreground;
        let border = cx.theme().border;
        let running = !matches!(session.status.as_str(), "Listo" | "Interrumpido" | "Error");
        let is_error = matches!(session.status.as_str(), "Interrumpido" | "Error");
        let end = if running { chrono::Utc::now().timestamp() } else { session.heartbeat_at };
        let secs = (end - session.started_at).max(0);
        let sub_kind = Self::subagent_engine_kind(&session.engine, &session.model);
        let brand_rgb = crate::usage_ring::brand_accent_for_model(sub_kind, &session.model, is_dark);
        let badge_bg = if is_dark { rgba(0xffffff0b) } else { rgba(0x00000008) };
        let badge_border = if is_dark { rgba(0xffffff16) } else { rgba(0x00000014) };
        let (status_bg, status_fg) = if running {
            (
                if is_dark { rgba(0xffffff12) } else { rgba(0x0000000c) },
                if is_dark { rgb(0xe4e4e7) } else { rgb(0x27272a) },
            )
        } else if is_error {
            (rgba(0xef444420), rgb(0xef4444))
        } else {
            (
                if is_dark { rgba(0xffffff0a) } else { rgba(0x00000007) },
                if is_dark { rgb(0xa1a1aa) } else { rgb(0x52525b) },
            )
        };
        let is_en = crate::i18n::current() == crate::i18n::UiLanguage::En;
        let run_id = session.run_id.clone();
        let step_skip = session.activity.len().saturating_sub(60);
        let step_total = session.activity.len().saturating_sub(step_skip);
        let theme_bg = cx.theme().background;
        let theme_fg = cx.theme().foreground;
        let primary = cx.theme().primary;
        let mut peer_map: HashMap<String, orchestrator_runtime::coordination::ActiveSession> =
            HashMap::new();
        for s in self.delegated.iter().chain(self.subagent_cache.values()) {
            if s.thread_id == session.thread_id {
                peer_map
                    .entry(s.run_id.clone())
                    .and_modify(|cur| {
                        if s.heartbeat_at >= cur.heartbeat_at {
                            *cur = s.clone();
                        }
                    })
                    .or_insert_with(|| s.clone());
            }
        }
        let mut peer_sessions: Vec<_> = peer_map.into_values().collect();
        peer_sessions.sort_by(|a, b| {
            a.started_at
                .cmp(&b.started_at)
                .then_with(|| a.run_id.cmp(&b.run_id))
        });
        let theme_pal = crate::theme::current_palette();
        let ok_col: gpui::Hsla = gpui::rgb_to_hsla(theme_pal.ok);
        let err_col: gpui::Hsla = gpui::rgb_to_hsla(theme_pal.err);
        let row_hover = theme_pal.row_hover;
        let ws_root_norm = session
            .working_dir
            .to_string_lossy()
            .replace('\\', "/")
            .trim_start_matches("//?/")
            .trim_end_matches('/')
            .to_string();
        let render_file_card = |title: &'static str,
                                id_prefix: &'static str,
                                files: Vec<String>,
                                is_modified: bool,
                                cx: &mut Context<Self>| {
            let count = files.len();
            let copy_all = files.join("\n");
            let first_file = files.first().cloned();
            let card_border = theme_pal.border;
            let _row_divider = theme_pal.hairline;
            let row_hover = theme_pal.row_hover;
            let hdr_bg = theme_pal.pill_bg;
            let count_bg = theme_pal.pill_active_bg;
            let ok_col = theme_pal.ok;
            v_flex()
                .w_full()
                .min_w_0()
                .flex_shrink_0()
                .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                .border_1()
                .border_color(card_border)
                .bg(if is_dark { gpui::Hsla { alpha: 0.9, ..cx.theme().sidebar } } else { cx.theme().sidebar })
                .overflow_hidden()
                .child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .flex_shrink_0()
                        .px_3()
                        .py_1p5()
                        .rounded_tl(crate::theme::radius::surface_inner())
                        .rounded_tr(crate::theme::radius::surface_inner())
                        .bg(hdr_bg)
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Icon::new(LucideIconName::FileText)
                                        .size(ui_px(12.))
                                        .flex_shrink_0()
                                        .text_color(if is_modified { gpui::rgb_to_hsla(ok_col) } else { muted }),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme_fg)
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .px_1p5()
                                        .py(ui_px(0.5))
                                        .rounded_full()
                                        .bg(count_bg)
                                        .text_size(ui_px(10.))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(muted)
                                        .child(count.to_string()),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_1()
                                .when(is_modified, |r| {
                                    r.child(
                                        Button::new((id_prefix, 9998usize))
                                            .xsmall()
                                            .ghost()
                                            .icon(LucideIconName::PanelRightOpen)
                                            .label(crate::i18n::t("Review", "Revisar"))
                                            .tooltip(crate::i18n::t(
                                                "Open code review panel on the right",
                                                "Abrir panel de code review a la derecha",
                                            ))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.open_file_in_changes_panel(first_file.clone(), cx);
                                            })),
                                    )
                                })
                                .child(
                                    Clipboard::new((id_prefix, 9999usize))
                                        .xsmall()
                                        .tooltip(crate::i18n::t("Copy file list", "Copiar lista de archivos"))
                                        .value(copy_all),
                                ),
                        ),
                )
                .child(
                    div()
                        .id((id_prefix, 9996usize))
                        .w_full()
                        .max_h(ui_px(280.))
                        .overflow_y_scroll()
                        .child(
                            v_flex()
                                .w_full()
                                .min_w_0()
                                .flex_shrink_0()
                                .children(files.into_iter().enumerate().map(|(ix, raw_path)| {
                                let target_file = raw_path.clone();
                                let rel_path = normalize_subagent_rel_path(&raw_path, &ws_root_norm);
                                let file_name = Path::new(&rel_path)
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or_else(|| short_file_label(&raw_path));
                                let parent_dir = rel_path
                                    .rsplit_once('/')
                                    .map(|(dir, _)| compact_display_dir(dir))
                                    .filter(|s| !s.is_empty());
                                let tip_text = if is_modified {
                                    format!("{rel_path}\n{}", crate::i18n::t("Click to review diff", "Clic para revisar diff"))
                                } else {
                                    rel_path.clone()
                                };
                                let is_last = ix + 1 == count;
                                let rel_copy = rel_path.clone();
                                v_flex()
                                    .w_full()
                                    .when(ix > 0, |r| r.mt(ui_px(1.)))
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .px_3()
                                            .py_1p5()
                                            .when(is_last, |r| r.rounded_bl(crate::theme::radius::surface_inner()).rounded_br(crate::theme::radius::surface_inner()))
                                            .justify_between()
                                            .items_center()
                                            .gap_2()
                                            .hover(move |s| s.bg(row_hover))
                                            .child(
                                                h_flex()
                                                    .id((id_prefix, ix))
                                                    .flex_1()
                                                    .min_w_0()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .tooltip(move |w, cx| make_wrapped_tooltip(tip_text.clone(), w, cx))
                                                    .when(is_modified, |r| {
                                                        r.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                                                            this.open_file_in_changes_panel(Some(target_file.clone()), cx);
                                                        }))
                                                    })
                                                    .child(
                                                        Icon::new(LucideIconName::FileText)
                                                            .size(ui_px(12.))
                                                            .text_color(gpui::Hsla { alpha: 0.65, ..muted }),
                                                    )
                                                    .child(
                                                        div()
                                                            .min_w_0()
                                                            .flex_shrink_0()
                                                            .text_xs()
                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                            .text_color(theme_fg)
                                                            .child(file_name),
                                                    )
                                                    .when_some(parent_dir, |r, dir_s| {
                                                        r.child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .truncate()
                                                                .text_size(ui_px(11.))
                                                                .text_color(gpui::Hsla { alpha: 0.72, ..muted })
                                                                .child(dir_s),
                                                        )
                                                    }),
                                            )
                                            .child(
                                                Clipboard::new((id_prefix, ix + 1000))
                                                    .xsmall()
                                                    .tooltip(crate::i18n::t("Copy path", "Copiar ruta"))
                                                    .value(rel_copy),
                                            ),
                                    )
                                    })),
                        ),
                )
        };
        let mod_files = dedup_subagent_files(&session.modified_files, &ws_root_norm);
        let rev_files = dedup_subagent_files(&session.active_files, &ws_root_norm);
        let mod_count = mod_files.len();
        let rev_count = rev_files.len();
        let first_mod_file = mod_files.first().cloned();
        let mod_card = (!mod_files.is_empty()).then(|| {
            render_file_card(
                crate::i18n::t("Modified files", "Archivos modificados"),
                "sub-mod-file",
                mod_files,
                true,
                cx,
            )
        });
        let rev_card = (!rev_files.is_empty()).then(|| {
            render_file_card(
                crate::i18n::t("Reviewed files", "Archivos revisados"),
                "sub-read-file",
                rev_files,
                false,
                cx,
            )
        });

        let pal = floating_palette(is_dark);
        let panel_close = || {
            Button::new("subagent-panel-back")
                .xsmall()
                .ghost()
                .icon(LucideIconName::Close)
                .tooltip(crate::i18n::t("Back to panels menu", "Volver a paneles y herramientas"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.set_active_subagent_view(None);
                    this.set_right_panel_mode(state::RightPanelMode::Menu);
                    this.right_panel_tab_seq = this.right_panel_tab_seq.wrapping_add(1);
                    cx.notify();
                }))
        };
        let win_ctrl_pad = self.right_panel_win_ctrl_pad();
        let short_model = compact_subagent_model_label(sub_kind, &session.model);
        let meta_strip = format!(
            "{} · {} in / {} out · {}",
            session.engine,
            fmt_tokens(session.input_tokens),
            fmt_tokens(session.output_tokens),
            short_file_label(&session.working_dir.to_string_lossy()),
        );

        let prompt_key = format!("prompt:{run_id}");
        let thinking_key = format!("thinking:{run_id}");
        let activity_key = format!("activity:{run_id}");
        let files_key = format!("files:{run_id}");
        let prompt_expanded = self.subagent_expanded_sections.contains(&prompt_key);
        let thinking_expanded = self.subagent_expanded_sections.contains(&thinking_key);
        let activity_expanded = if running {
            !self.subagent_expanded_sections.contains(&activity_key)
        } else {
            self.subagent_expanded_sections.contains(&activity_key)
        };
        let files_expanded = self.subagent_expanded_sections.contains(&files_key);

        let full_prompt = if !session.prompt_text.trim().is_empty() {
            orchestrator_runtime::coordination::clean_subagent_prompt(&session.prompt_text)
        } else {
            orchestrator_runtime::coordination::clean_subagent_title(&session.title)
        };
        let prompt_is_long = full_prompt.chars().count() > 800 || full_prompt.lines().count() > 14;
        let displayed_prompt = if prompt_is_long && !prompt_expanded {
            let head: String = full_prompt.chars().take(780).collect();
            format!("{}…", head.trim_end())
        } else {
            full_prompt.clone()
        };

        let thinking_text = session.thinking_text.trim().to_string();
        let has_thinking = !thinking_text.is_empty();
        let thinking_preview = has_thinking.then(|| {
            let compact: String = thinking_text.split_whitespace().collect::<Vec<_>>().join(" ");
            clip_chars(&compact, 72)
        });

        let response_text = if !session.response_text.trim().is_empty() {
            session.response_text.trim().to_string()
        } else {
            session
                .result_preview
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .to_string()
        };
        let cached_md = self
            .subagent_md_cache
            .get(&session.run_id)
            .map(|(_, state)| state.clone());
        let open_table_link = Self::chat_link_opener(cx);

        let bubble_bg_opaque: gpui::Hsla =
            if theme_pal.preset == crate::theme::ThemePreset::CockpitGraphite {
                crate::hex_hsla(0x1c1c22, 1.0)
            } else {
                cx.theme().secondary
            };
        let user_bubble_bg = theme_pal.glass_user_bubble(bubble_bg_opaque, false);
        let user_bubble_border = theme_pal.glass_border();

        let activity_summary_line = if running {
            session.activity.last().map(|act| {
                let (verb, summary) = Self::split_activity_step(act);
                match summary {
                    Some(rest) if !rest.is_empty() => format!("{verb} · {}", clip_chars(&rest, 42)),
                    _ => clip_chars(&verb, 48),
                }
            })
        } else {
            None
        };
        let steps_count_label = if is_en {
            if session.activity.len() == 1 {
                "1 step".to_string()
            } else {
                format!("{} steps", session.activity.len())
            }
        } else if session.activity.len() == 1 {
            "1 paso".to_string()
        } else {
            format!("{} pasos", session.activity.len())
        };

        let files_summary_label = match (mod_count, rev_count) {
            (m, r) if m > 0 && r > 0 => {
                if is_en {
                    format!("{m} edited · {r} reviewed")
                } else {
                    format!("{m} editados · {r} revisados")
                }
            }
            (m, 0) if m > 0 => {
                if is_en {
                    format!("{m} edited")
                } else if m == 1 {
                    "1 archivo editado".to_string()
                } else {
                    format!("{m} archivos editados")
                }
            }
            (0, r) if r > 0 => {
                if is_en {
                    format!("{r} reviewed")
                } else if r == 1 {
                    "1 archivo revisado".to_string()
                } else {
                    format!("{r} archivos revisados")
                }
            }
            _ => String::new(),
        };

        let total_tokens = session.input_tokens.saturating_add(session.output_tokens);
        let token_badge_compact = (total_tokens > 0).then(|| format!("{} tok", fmt_tokens(total_tokens)));
        let token_badge_detail = (total_tokens > 0).then(|| {
            format!(
                "{} in / {} out",
                fmt_tokens(session.input_tokens),
                fmt_tokens(session.output_tokens),
            )
        });
        let header_meta_tip = meta_strip;
        let steer_entries: Vec<orchestrator_runtime::coordination::SubagentSteer> = self
            .subagent_steers
            .get(&session.run_id)
            .cloned()
            .unwrap_or_default();
        let has_peer_tabs = peer_sessions.len() > 1;
        let sub_copied = self.copied_subagent.as_ref().is_some_and(|(id, at)| {
            id == &session.run_id && at.elapsed() < std::time::Duration::from_secs(2)
        });
        let copy_payload = if !response_text.is_empty() {
            response_text.clone()
        } else {
            format_subagent_session_report(session)
        };
        let steer_has_draft = !self.subagent_steer_input.read(cx).value().trim().is_empty();
        let composer_bg = theme_pal.glass_composer_bg();
        let composer_border = gpui::rgb_to_hsla(theme_pal.glass_composer_border());
        let primary_bg = cx.theme().primary;
        let primary_fg = cx.theme().primary_foreground;
        let primary_hover = cx.theme().primary_hover;
        let sel_bd = gpui::rgb_to_hsla(if is_dark { rgba(0xffffff42) } else { rgba(0x00000038) });
        let sel_bg = gpui::rgb_to_hsla(if is_dark { rgba(0xffffff12) } else { rgba(0x0000000a) });

        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(
                h_flex()
                    .flex_shrink_0()
                    .px_2p5()
                    .when(win_ctrl_pad > 0.0, |row| row.pr(ui_px(win_ctrl_pad)))
                    .py_2()
                    .border_b_1()
                    .border_color(pal.hairline)
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(if has_peer_tabs {
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_1()
                            .flex_wrap()
                            .children(peer_sessions.iter().enumerate().map(|(ix, ps)| {
                                let is_sel = ps.run_id == session.run_id;
                                let pk = Self::subagent_engine_kind(&ps.engine, &ps.model);
                                let p_rgb = crate::usage_ring::brand_accent_for_model(pk, &ps.model, is_dark);
                                let p_running =
                                    !matches!(ps.status.as_str(), "Listo" | "Interrumpido" | "Error");
                                let rid = ps.run_id.clone();
                                let tab_model = compact_subagent_model_label(pk, &ps.model);
                                let tab_label = format!("#{} · {}", ix + 1, clip_chars(&tab_model, 14));
                                let clean_title =
                                    orchestrator_runtime::coordination::clean_subagent_title(&ps.title);
                                let tab_tip = if is_sel {
                                    format!("{clean_title}\n{header_meta_tip}")
                                } else {
                                    clean_title
                                };
                                h_flex()
                                    .id(("sub-tab-pill", ix))
                                    .items_center()
                                    .gap_1()
                                    .px_2()
                                    .py(ui_px(3.))
                                    .rounded(crate::theme::radius::control())
                                    .border_1()
                                    .border_color(if is_sel { sel_bd } else { border })
                                    .bg(if is_sel { sel_bg } else { theme_bg })
                                    .cursor_pointer()
                                    .tooltip(move |w, cx| make_wrapped_tooltip(tab_tip.clone(), w, cx))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_active_subagent_view(Some(rid.clone()));
                                        cx.notify();
                                    }))
                                    .child(crate::usage_ring::provider_mark_for_model(
                                        pk,
                                        &ps.model,
                                        p_rgb,
                                        11.,
                                    ))
                                    .child(
                                        div()
                                            .text_size(ui_px(10.5))
                                            .font_weight(if is_sel {
                                                gpui::FontWeight::SEMIBOLD
                                            } else {
                                                gpui::FontWeight::NORMAL
                                            })
                                            .text_color(if is_sel { theme_fg } else { muted })
                                            .child(tab_label),
                                    )
                                    .when(p_running, |r| {
                                        r.child(crate::usage_ring::orbital_arc(
                                            ("sub-tab-arc", ix),
                                            11.,
                                            theme_fg,
                                            is_dark,
                                        ))
                                    })
                            }))
                            .into_any_element()
                    } else {
                        let meta_tip = header_meta_tip.clone();
                        h_flex()
                            .id("subagent-header-meta")
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .gap_1p5()
                            .items_center()
                            .tooltip(move |w, cx| make_wrapped_tooltip(meta_tip.clone(), w, cx))
                            .child(crate::usage_ring::provider_mark_for_model(
                                sub_kind,
                                &session.model,
                                brand_rgb,
                                13.,
                            ))
                            .child(
                                div()
                                    .min_w_0()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(short_model.clone()),
                            )
                            .into_any_element()
                    })
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1()
                            .child(panel_close())
                            .map(Self::drawer_actions),
                    ),
            )
            .child(
                div()
                    .id("subagent-panel-scroll")
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        v_flex()
                            .w_full()
                            .min_w_0()
                            .p_3()
                            .gap_3()
                            // 1. User / Coordinator prompt bubble (right-aligned, matching main chat)
                            .when(!displayed_prompt.is_empty(), |feed| {
                                let p_key = prompt_key.clone();
                                let prompt_copy = full_prompt.clone();
                                feed.child(
                                    v_flex()
                                        .w_full()
                                        .min_w_0()
                                        .items_end()
                                        .gap_1()
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .gap_1()
                                                .child(
                                                    div()
                                                        .text_size(ui_px(10.))
                                                        .text_color(muted)
                                                        .child(crate::i18n::t("Prompt sent", "Prompt enviado")),
                                                )
                                                .child(
                                                    Clipboard::new("sub-prompt-copy")
                                                        .xsmall()
                                                        .tooltip(crate::i18n::t("Copy prompt", "Copiar prompt"))
                                                        .value(prompt_copy),
                                                ),
                                        )
                                        .child(
                                            v_flex()
                                                .max_w(gpui::relative(0.92))
                                                .min_w_0()
                                                .px_3()
                                                .py_2()
                                                .gap_1()
                                                .rounded(crate::theme::radius::surface())
                                                .when(!cfg!(target_os = "windows"), |d| {
                                                    d.rounded_smoothing_ios()
                                                })
                                                .border_1()
                                                .border_color(user_bubble_border)
                                                .bg(user_bubble_bg)
                                                .child(
                                                    div()
                                                        .w_full()
                                                        .min_w_0()
                                                        .text_xs()
                                                        .text_color(theme_fg)
                                                        .whitespace_normal()
                                                        .child(displayed_prompt),
                                                )
                                                .when(prompt_is_long, |b| {
                                                    b.child(
                                                        div()
                                                            .id("sub-prompt-toggle")
                                                            .cursor_pointer()
                                                            .text_size(ui_px(10.5))
                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                            .text_color(primary)
                                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                                if !this.subagent_expanded_sections.remove(&p_key) {
                                                                    this.subagent_expanded_sections.insert(p_key.clone());
                                                                }
                                                                cx.notify();
                                                            }))
                                                            .child(if prompt_expanded {
                                                                crate::i18n::t("Show less", "Ver menos")
                                                            } else {
                                                                crate::i18n::t("Show full prompt", "Ver prompt completo")
                                                            }),
                                                    )
                                                }),
                                        ),
                                )
                            })
                            // 2. Subagent assistant turn (left-aligned)
                            .child(
                                v_flex()
                                    .w_full()
                                    .min_w_0()
                                    .gap_2()
                                    // Assistant header
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .items_center()
                                            .gap_1p5()
                                            .child(crate::usage_ring::provider_mark_for_model(
                                                sub_kind,
                                                &session.model,
                                                brand_rgb,
                                                13.,
                                            ))
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(theme_fg)
                                                    .child(short_model),
                                            ),
                                    )
                                    // Collapsible Thinking block
                                    .when(has_thinking, |col| {
                                        let t_key = thinking_key.clone();
                                        col.child(
                                            v_flex()
                                                .w_full()
                                                .min_w_0()
                                                .when(thinking_expanded, |c| {
                                                    c.rounded(crate::theme::radius::surface())
                                                        .when(!cfg!(target_os = "windows"), |d| {
                                                            d.rounded_smoothing_ios()
                                                        })
                                                        .border_1()
                                                        .border_color(pal.hairline)
                                                        .bg(theme_pal.glass_card_bg())
                                                })
                                                .child(
                                                    h_flex()
                                                        .id("sub-thinking-toggle")
                                                        .w_full()
                                                        .px_2()
                                                        .py(ui_px(4.5))
                                                        .rounded(crate::theme::radius::control())
                                                        .items_center()
                                                        .justify_between()
                                                        .gap_2()
                                                        .cursor_pointer()
                                                        .hover(move |s| s.bg(row_hover))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            if !this.subagent_expanded_sections.remove(&t_key) {
                                                                this.subagent_expanded_sections.insert(t_key.clone());
                                                            }
                                                            cx.notify();
                                                        }))
                                                        .child(
                                                            h_flex()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .items_center()
                                                                .gap_1p5()
                                                                .child(
                                                                    div()
                                                                        .flex_shrink_0()
                                                                        .text_size(ui_px(11.))
                                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                                        .text_color(muted)
                                                                        .child(crate::i18n::t("Thinking", "Razonamiento")),
                                                                )
                                                                .when(!thinking_expanded, |r| {
                                                                    r.when_some(thinking_preview, |r, prev| {
                                                                        r.child(
                                                                            div()
                                                                                .flex_1()
                                                                                .min_w_0()
                                                                                .truncate()
                                                                                .text_size(ui_px(10.5))
                                                                                .text_color(gpui::Hsla {
                                                                                    alpha: 0.72,
                                                                                    ..muted
                                                                                })
                                                                                .child(format!("· {prev}")),
                                                                        )
                                                                    })
                                                                }),
                                                        )
                                                        .child(
                                                            Icon::new(if thinking_expanded {
                                                                LucideIconName::ChevronUp
                                                            } else {
                                                                LucideIconName::ChevronDown
                                                            })
                                                            .size(ui_px(12.))
                                                            .text_color(muted),
                                                        ),
                                                )
                                                .when(thinking_expanded, |c| {
                                                    c.child(
                                                        div()
                                                            .id("sub-thinking-scroll")
                                                            .w_full()
                                                            .max_h(ui_px(220.))
                                                            .overflow_y_scroll()
                                                            .border_t_1()
                                                            .border_color(pal.hairline)
                                                            .px_2p5()
                                                            .py_2()
                                                            .text_size(ui_px(11.))
                                                            .text_color(muted)
                                                            .whitespace_normal()
                                                            .child(thinking_text),
                                                    )
                                                }),
                                        )
                                    })
                                    // Collapsible Activity / Tool steps row (compact by default)
                                    .when(!session.activity.is_empty(), |col| {
                                        let a_key = activity_key.clone();
                                        col.child(
                                            v_flex()
                                                .w_full()
                                                .min_w_0()
                                                .when(activity_expanded, |c| {
                                                    c.rounded(crate::theme::radius::surface())
                                                        .when(!cfg!(target_os = "windows"), |d| {
                                                            d.rounded_smoothing_ios()
                                                        })
                                                        .border_1()
                                                        .border_color(pal.hairline)
                                                        .bg(theme_pal.glass_card_bg())
                                                })
                                                .child(
                                                    h_flex()
                                                        .id("sub-activity-toggle")
                                                        .w_full()
                                                        .px_2()
                                                        .py(ui_px(4.5))
                                                        .rounded(crate::theme::radius::control())
                                                        .items_center()
                                                        .justify_between()
                                                        .gap_2()
                                                        .cursor_pointer()
                                                        .hover(move |s| s.bg(row_hover))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            if !this.subagent_expanded_sections.remove(&a_key) {
                                                                this.subagent_expanded_sections.insert(a_key.clone());
                                                            }
                                                            cx.notify();
                                                        }))
                                                        .child(
                                                            h_flex()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .items_center()
                                                                .gap_1p5()
                                                                .child(if running {
                                                                    crate::usage_ring::orbital_arc(
                                                                        "sub-act-arc",
                                                                        11.5,
                                                                        primary,
                                                                        is_dark,
                                                                    )
                                                                } else if is_error {
                                                                    Icon::new(LucideIconName::Close)
                                                                        .size(ui_px(11.))
                                                                        .text_color(err_col)
                                                                        .into_any_element()
                                                                } else {
                                                                    Icon::new(LucideIconName::Check)
                                                                        .size(ui_px(11.))
                                                                        .text_color(gpui::Hsla {
                                                                            alpha: 0.78,
                                                                            ..ok_col
                                                                        })
                                                                        .into_any_element()
                                                                })
                                                                .child(
                                                                    div()
                                                                        .flex_shrink_0()
                                                                        .text_size(ui_px(11.))
                                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                                        .text_color(if running { theme_fg } else { muted })
                                                                        .child(steps_count_label),
                                                                )
                                                                .when_some(activity_summary_line, |r, line| {
                                                                    r.child(
                                                                        div()
                                                                            .flex_1()
                                                                            .min_w_0()
                                                                            .truncate()
                                                                            .text_size(ui_px(10.5))
                                                                            .text_color(muted)
                                                                            .child(format!("· {line}")),
                                                                    )
                                                                }),
                                                        )
                                                        .child(
                                                            Icon::new(if activity_expanded {
                                                                LucideIconName::ChevronUp
                                                            } else {
                                                                LucideIconName::ChevronDown
                                                            })
                                                            .size(ui_px(12.))
                                                            .text_color(muted),
                                                        ),
                                                )
                                                .when(activity_expanded, |c| {
                                                    c.child(
                                                        v_flex()
                                                            .w_full()
                                                            .border_t_1()
                                                            .border_color(pal.hairline)
                                                            .p_1p5()
                                                            .gap(ui_px(2.))
                                                            .children(
                                                                session
                                                                    .activity
                                                                    .iter()
                                                                    .skip(step_skip)
                                                                    .enumerate()
                                                                    .map(|(idx, a)| {
                                                                        let is_last = idx + 1 == step_total;
                                                                        let (label, summary) =
                                                                            Self::split_activity_step(a);
                                                                        Self::render_unified_step_row(
                                                                            step_skip + idx + 1,
                                                                            running && is_last,
                                                                            is_error && is_last,
                                                                            label,
                                                                            summary,
                                                                            is_dark,
                                                                            theme_fg,
                                                                            muted,
                                                                            primary,
                                                                        )
                                                                    }),
                                                            ),
                                                    )
                                                }),
                                        )
                                    })
                                    // Main Assistant Chat Response (live streaming + final Markdown)
                                    .child(if is_error && !response_text.is_empty() {
                                        div()
                                            .w_full()
                                            .min_w_0()
                                            .px_2p5()
                                            .py_2()
                                            .rounded(crate::theme::radius::surface())
                                            .border_1()
                                            .border_color(rgba(0xef444444))
                                            .bg(rgba(0xef444412))
                                            .text_xs()
                                            .text_color(theme_fg)
                                            .whitespace_normal()
                                            .child(response_text)
                                            .into_any_element()
                                    } else if let Some(md_state) = cached_md {
                                        div()
                                            .w_full()
                                            .min_w_0()
                                            .overflow_x_hidden()
                                            .child(
                                                Self::chat_markdown_view(&md_state, cx)
                                                    .text_size(ui_px(13.))
                                                    .w_full()
                                                    .min_w_0()
                                                    .overflow_x_hidden()
                                                    .style(Self::markdown_view_style(is_dark))
                                                    .markdown_block_parser(
                                                        crate::markdown_table::parse_cockpit_table,
                                                    )
                                                    .markdown_block_renderer(
                                                        "cockpit-table",
                                                        move |node, _, cx| {
                                                            crate::markdown_table::render_cockpit_table(
                                                                node,
                                                                cx,
                                                                open_table_link.clone(),
                                                            )
                                                        },
                                                    )
                                                    .selectable(true)
                                                    .stream_fade(running && response_text.len() < 12_000)
                                                    .code_block_actions(|block, _, _| {
                                                        turn_verify::render_sticky_code_copy_action(
                                                            "sub-md-code-copy",
                                                            block.code(),
                                                        )
                                                    }),
                                            )
                                            .into_any_element()
                                    } else if !response_text.is_empty() {
                                        div()
                                            .w_full()
                                            .min_w_0()
                                            .text_size(ui_px(13.))
                                            .text_color(theme_fg)
                                            .whitespace_normal()
                                            .child(response_text)
                                            .into_any_element()
                                    } else if running {
                                        h_flex()
                                            .w_full()
                                            .py_1()
                                            .items_center()
                                            .gap_1p5()
                                            .child(crate::usage_ring::orbital_arc(
                                                "sub-chat-wait-arc",
                                                12.,
                                                muted,
                                                is_dark,
                                            ))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(muted)
                                                    .child(crate::i18n::t(
                                                        "Working on response…",
                                                        "Trabajando en la respuesta…",
                                                    )),
                                            )
                                            .into_any_element()
                                    } else {
                                        div()
                                            .w_full()
                                            .py_1()
                                            .text_xs()
                                            .text_color(muted)
                                            .child(crate::i18n::t(
                                                "No text response recorded.",
                                                "Sin respuesta textual registrada.",
                                            ))
                                            .into_any_element()
                                    })
                                    // Compact collapsible Files footer
                                    .when(mod_count > 0 || rev_count > 0, |col| {
                                        let f_key = files_key.clone();
                                        let review_target = first_mod_file.clone();
                                        col.child(
                                            v_flex()
                                                .w_full()
                                                .min_w_0()
                                                .gap_2()
                                                .pt_1()
                                                .child(
                                                    h_flex()
                                                        .id("sub-files-toggle")
                                                        .w_full()
                                                        .px_2()
                                                        .py(ui_px(4.5))
                                                        .rounded(crate::theme::radius::control())
                                                        .items_center()
                                                        .justify_between()
                                                        .gap_2()
                                                        .cursor_pointer()
                                                        .hover(move |s| s.bg(row_hover))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            if !this.subagent_expanded_sections.remove(&f_key) {
                                                                this.subagent_expanded_sections.insert(f_key.clone());
                                                            }
                                                            cx.notify();
                                                        }))
                                                        .child(
                                                            h_flex()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .items_center()
                                                                .gap_1p5()
                                                                .child(
                                                                    Icon::new(LucideIconName::FileText)
                                                                        .size(ui_px(11.5))
                                                                        .text_color(if mod_count > 0 {
                                                                            ok_col
                                                                        } else {
                                                                            muted
                                                                        }),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .min_w_0()
                                                                        .truncate()
                                                                        .text_size(ui_px(11.))
                                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                                        .text_color(muted)
                                                                        .child(files_summary_label),
                                                                ),
                                                        )
                                                        .child(
                                                            h_flex()
                                                                .flex_shrink_0()
                                                                .items_center()
                                                                .gap_1()
                                                                .when(mod_count > 0, |r| {
                                                                    r.child(
                                                                        Button::new("sub-files-review-btn")
                                                                            .xsmall()
                                                                            .ghost()
                                                                            .icon(LucideIconName::PanelRightOpen)
                                                                            .label(crate::i18n::t("Review", "Revisar"))
                                                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                                                cx.stop_propagation();
                                                                                this.open_file_in_changes_panel(
                                                                                    review_target.clone(),
                                                                                    cx,
                                                                                );
                                                                            })),
                                                                    )
                                                                })
                                                                .child(
                                                                    Icon::new(if files_expanded {
                                                                        LucideIconName::ChevronUp
                                                                    } else {
                                                                        LucideIconName::ChevronDown
                                                                    })
                                                                    .size(ui_px(12.))
                                                                    .text_color(muted),
                                                                ),
                                                        ),
                                                )
                                                .when(files_expanded, |c| {
                                                    c.when_some(mod_card, |c, card| c.child(card))
                                                        .when_some(rev_card, |c, card| c.child(card))
                                                }),
                                        )
                                    })
                                    // Turn action bar (Copy + token badge) matching main chat
                                    .child({
                                        let copy_rid = run_id.clone();
                                        let copy_text = copy_payload.clone();
                                        h_flex()
                                            .w_full()
                                            .pt_1()
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .child(
                                                h_flex()
                                                    .id("subagent-turn-copy")
                                                    .px_1p5()
                                                    .py(ui_px(2.))
                                                    .rounded(crate::theme::radius::compact())
                                                    .items_center()
                                                    .gap_1()
                                                    .cursor_pointer()
                                                    .text_size(ui_px(11.))
                                                    .text_color(if sub_copied { theme_fg } else { muted })
                                                    .hover(move |s| s.bg(row_hover).text_color(theme_fg))
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        cx.write_to_clipboard(
                                                            gpui::ClipboardItem::new_string(
                                                                copy_text.clone(),
                                                            ),
                                                        );
                                                        this.copied_subagent = Some((
                                                            copy_rid.clone(),
                                                            std::time::Instant::now(),
                                                        ));
                                                        cx.notify();
                                                    }))
                                                    .child(
                                                        Icon::new(if sub_copied {
                                                            LucideIconName::Check
                                                        } else {
                                                            LucideIconName::Copy
                                                        })
                                                        .size(ui_px(11.5)),
                                                    )
                                                    .child(if sub_copied {
                                                        crate::i18n::t("Copied", "Copiado")
                                                    } else {
                                                        crate::i18n::t("Copy", "Copiar")
                                                    }),
                                            )
                                            .child(
                                                h_flex()
                                                    .flex_shrink_0()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .child(
                                                        h_flex()
                                                            .flex_shrink_0()
                                                            .items_center()
                                                            .gap_1()
                                                            .px_1p5()
                                                            .py(ui_px(1.5))
                                                            .rounded_full()
                                                            .bg(status_bg)
                                                            .when(running, |r| {
                                                                r.child(crate::usage_ring::orbital_arc(
                                                                    "sub-panel-arc",
                                                                    10.,
                                                                    gpui::rgb_to_hsla(status_fg),
                                                                    is_dark,
                                                                ))
                                                            })
                                                            .child(
                                                                div()
                                                                    .text_size(ui_px(9.5))
                                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                    .text_color(status_fg)
                                                                    .child(format!(
                                                                        "{} · {}s",
                                                                        session.status, secs
                                                                    )),
                                                            ),
                                                    )
                                                    .when_some(token_badge_compact, |row, tok_lbl| {
                                                        let tok_tip = token_badge_detail
                                                            .unwrap_or_else(|| tok_lbl.clone());
                                                        row.child(
                                                            div()
                                                                .id("subagent-token-pill")
                                                                .px_1p5()
                                                                .py(ui_px(1.5))
                                                                .rounded_full()
                                                                .border_1()
                                                                .border_color(badge_border)
                                                                .text_size(ui_px(10.))
                                                                .text_color(gpui::Hsla {
                                                                    alpha: 0.78,
                                                                    ..muted
                                                                })
                                                                .tooltip(move |w, cx| {
                                                                    make_wrapped_tooltip(
                                                                        tok_tip.clone(),
                                                                        w,
                                                                        cx,
                                                                    )
                                                                })
                                                                .child(tok_lbl),
                                                        )
                                                    }),
                                            )
                                    }),
                            )
                            // Live steering notes sent by user or coordinator
                            .when(!steer_entries.is_empty(), |feed| {
                                feed.children(steer_entries.into_iter().enumerate().map(|(ix, st)| {
                                    let is_user = st.from == "user";
                                    let who = if is_user {
                                        crate::i18n::t("You · Steer", "Tú · Guiar")
                                    } else {
                                        crate::i18n::t("Coordinator · Steer", "Coordinador · Guiar")
                                    };
                                    let receipt_label = if st.seen_at.is_some() {
                                        crate::i18n::t("✓✓ Seen", "✓✓ Visto")
                                    } else {
                                        crate::i18n::t("Sent", "Enviado")
                                    };
                                    let receipt_col = if st.seen_at.is_some() { ok_col } else { muted };
                                    v_flex()
                                        .id(("sub-steer-msg", ix))
                                        .w_full()
                                        .min_w_0()
                                        .items_end()
                                        .gap_1()
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .gap_1p5()
                                                .child(
                                                    div()
                                                        .text_size(ui_px(10.))
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(muted)
                                                        .child(who),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(ui_px(9.5))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(receipt_col)
                                                        .child(receipt_label),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .max_w(gpui::relative(0.92))
                                                .min_w_0()
                                                .px_3()
                                                .py_1p5()
                                                .rounded(crate::theme::radius::surface())
                                                .when(!cfg!(target_os = "windows"), |d| {
                                                    d.rounded_smoothing_ios()
                                                })
                                                .border_1()
                                                .border_color(if is_user {
                                                    user_bubble_border
                                                } else {
                                                    badge_border
                                                })
                                                .bg(if is_user {
                                                    user_bubble_bg
                                                } else {
                                                    gpui::rgb_to_hsla(badge_bg)
                                                })
                                                .text_xs()
                                                .text_color(theme_fg)
                                                .whitespace_normal()
                                                .child(st.body),
                                        )
                                }))
                            }),
                    ),
            )
            // Slim floating glass pill composer matching main chat aesthetic
            .child(
                div()
                    .flex_shrink_0()
                    .w_full()
                    .px_2p5()
                    .pb_2p5()
                    .pt_1()
                    .child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .items_center()
                            .gap_1()
                            .px(ui_px(6.))
                            .py(ui_px(4.))
                            .rounded_full()
                            .border_1()
                            .border_color(composer_border)
                            .bg(composer_bg)
                            .child(self.render_subagent_chat_actions(cx))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&self.subagent_steer_input).small().appearance(false)),
                            )
                            .child({
                                if running && !steer_has_draft {
                                    let stop_rid = run_id.clone();
                                    let stop_tip: String = crate::i18n::t(
                                        "Stop subagent\nCancels this subagent cleanly",
                                        "Detener subagente\nCancela este subagente de forma segura",
                                    )
                                    .into();
                                    div()
                                        .id("subagent-panel-stop")
                                        .flex_shrink_0()
                                        .size(ui_px(26.))
                                        .rounded_full()
                                        .bg(primary_bg)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(primary_hover))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.stop_subagent_session(&stop_rid, cx);
                                        }))
                                        .tooltip(move |w, cx| {
                                            make_wrapped_tooltip(stop_tip.clone(), w, cx)
                                        })
                                        .child(
                                            gpui::canvas(
                                                |_, _, _| (),
                                                move |bounds, _, window, _| {
                                                    let sq = ui_px(8.5);
                                                    let rect = gpui::Bounds::centered_at(
                                                        bounds.center(),
                                                        gpui::size(sq, sq),
                                                    );
                                                    window.paint_quad(
                                                        gpui::PaintQuad::new(rect)
                                                            .background(primary_fg)
                                                            .corner_radii(ui_px(2.)),
                                                    );
                                                },
                                            )
                                            .size_full(),
                                        )
                                        .into_any_element()
                                } else {
                                    let action_tip: String = if running {
                                        crate::i18n::t(
                                            "Steer subagent live (Enter)\nInjects guidance without stopping",
                                            "Guiar al subagente en vivo (Enter)\nInyecta corrección sin detenerlo",
                                        )
                                        .into()
                                    } else {
                                        crate::i18n::t(
                                            "Follow up in main chat (Enter)\nSends a follow-up referencing this subagent",
                                            "Seguir en el chat principal (Enter)\nEnvía seguimiento sobre este subagente",
                                        )
                                        .into()
                                    };
                                    div()
                                        .id("sub-steer-send-btn")
                                        .flex_shrink_0()
                                        .size(ui_px(26.))
                                        .rounded_full()
                                        .bg(primary_bg)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .when(!steer_has_draft, |d| d.opacity(0.45))
                                        .when(steer_has_draft, |d| {
                                            d.cursor_pointer()
                                                .hover(move |s| s.bg(primary_hover))
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.submit_subagent_steer_input(window, cx);
                                                }))
                                        })
                                        .tooltip(move |w, cx| {
                                            make_wrapped_tooltip(action_tip.clone(), w, cx)
                                        })
                                        .child(if running {
                                            Icon::empty()
                                                .data(live_voice_ui::COMPASS_STEER_SVG)
                                                .size(ui_px(13.5))
                                                .text_color(primary_fg)
                                                .into_any_element()
                                        } else {
                                            Icon::new(LucideIconName::ArrowUp)
                                                .size(ui_px(14.))
                                                .text_color(primary_fg)
                                                .into_any_element()
                                        })
                                        .into_any_element()
                                }
                            }),
                    ),
            )
    }

    pub(in crate::app) fn submit_subagent_steer_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let raw = self.subagent_steer_input.read(cx).value().to_string();
        let text = raw.trim().to_string();
        if text.is_empty() {
            return;
        }
        let Some(session) = self.active_subagent_session().cloned() else {
            return;
        };
        let running = !matches!(session.status.as_str(), "Listo" | "Interrumpido" | "Error");
        self.subagent_steer_input.update(cx, |s, cx| {
            s.set_value(String::new(), window, cx);
        });
        if running {
            match orchestrator_runtime::coordination::send_subagent_steer(
                &session.run_id,
                "user",
                &text,
            ) {
                Ok(entry) => {
                    self.subagent_steers
                        .entry(session.run_id.clone())
                        .or_default()
                        .push(entry);
                    cx.notify();
                }
                Err(err) => {
                    self.prompt_opt_notice = Some(format!(
                        "No se pudo enviar guía al subagente: {err}"
                    ));
                    cx.notify();
                }
            }
        } else {
            let sub_kind = Self::subagent_engine_kind(&session.engine, &session.model);
            let short_model = compact_subagent_model_label(sub_kind, &session.model);
            let follow_up = format!("[Seguimiento · Subagente {short_model}]: {text}");
            self.prompt_input.update(cx, |s, cx| {
                s.set_value(follow_up, window, cx);
            });
            self.submit_prompt(false, window, cx);
        }
    }

    pub(in crate::app) fn has_other_right_panel_open(&self) -> bool {
        self.right_panel_menu_open
            || self.right_panel_terminal_open
            || self.right_panel_preview_open
            || self.right_panel_roblox_open
            || self.right_panel_changes_open
            || self.right_panel_media_open
    }

    pub(in crate::app) fn active_subagent_session(
        &self,
    ) -> Option<&orchestrator_runtime::coordination::ActiveSession> {
        if self.project_hub_dir.is_some() {
            return None;
        }
        let active_tid = self.active_thread?.to_string();
        let run_id = self.subagent_view.as_deref()?;
        let session = self.subagent_cache.get(run_id)?;
        (session.thread_id == active_tid).then_some(session)
    }

    pub(in crate::app) fn set_active_subagent_view(&mut self, run_id: Option<String>) {
        self.subagent_view = run_id.clone();
        if let Some(tid) = self.active_thread {
            match run_id {
                Some(rid) => {
                    self.subagent_views.insert(tid, rid);
                }
                None => {
                    self.subagent_views.remove(&tid);
                }
            }
        }
    }

    pub(in crate::app) fn switch_subagent_owner(&mut self) {
        let prev_tid = self.rendered_thread;
        let retain_prev = prev_tid
            .is_some_and(|id| self.threads.iter().any(|t| t.id == id && !t.is_trashed()));
        let other_panel_open = self.has_other_right_panel_open();
        let (next_view, next_open) = resolve_subagent_panel_switch(
            prev_tid,
            self.active_thread,
            retain_prev,
            self.project_hub_dir.is_some(),
            self.right_panel_open,
            other_panel_open,
            self.subagent_view.as_deref(),
            &mut self.subagent_views,
            &self.subagent_cache,
        );
        self.subagent_view = next_view;
        self.right_panel_open = next_open;
    }

    pub(in crate::app) fn sync_subagent_panel_visibility(&mut self) {
        if !self.has_other_right_panel_open()
            && self.subagent_view.is_some()
            && self.active_subagent_session().is_none()
        {
            self.subagent_view = None;
            if self.right_panel_open {
                self.right_panel_open = false;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(in crate::app) fn resolve_subagent_panel_switch(
    prev_tid: Option<ThreadId>,
    next_tid: Option<ThreadId>,
    retain_prev: bool,
    hub_active: bool,
    right_panel_open: bool,
    other_panel_open: bool,
    current_view: Option<&str>,
    saved_views: &mut HashMap<ThreadId, String>,
    cache: &HashMap<String, orchestrator_runtime::coordination::ActiveSession>,
) -> (Option<String>, bool) {
    let was_viewing_subagent = right_panel_open && !other_panel_open && current_view.is_some();

    if let Some(prev) = prev_tid {
        if retain_prev && was_viewing_subagent {
            if let Some(rid) = current_view
                && cache
                    .get(rid)
                    .is_some_and(|s| s.thread_id == prev.to_string())
            {
                saved_views.insert(prev, rid.to_string());
            }
        } else {
            saved_views.remove(&prev);
        }
    }

    if let Some(next) = next_tid
        && !hub_active
        && !other_panel_open
        && let Some(saved_rid) = saved_views.get(&next).cloned()
        && cache
            .get(&saved_rid)
            .is_some_and(|s| s.thread_id == next.to_string())
    {
        return (Some(saved_rid), true);
    }

    let next_open = if was_viewing_subagent {
        false
    } else {
        right_panel_open
    };
    (None, next_open)
}

#[cfg(test)]
mod tests {
    use super::*;
    use orchestrator_runtime::coordination::ActiveSession;

    fn mock_session(run_id: &str, thread_id: ThreadId) -> ActiveSession {
        ActiveSession {
            run_id: run_id.to_string(),
            thread_id: thread_id.to_string(),
            parent_run: None,
            pid: 1,
            engine: "Codex".to_string(),
            model: "gpt-5".to_string(),
            working_dir: PathBuf::from("."),
            title: "Task".to_string(),
            status: "Trabajando".to_string(),
            active_files: Vec::new(),
            modified_files: Vec::new(),
            activity: Vec::new(),
            input_tokens: 0,
            output_tokens: 0,
            result_preview: None,
            prompt_text: String::new(),
            thinking_text: String::new(),
            response_text: String::new(),
            started_at: 100,
            heartbeat_at: 105,
        }
    }

    #[test]
    fn compact_subagent_model_label_matches_chat_style() {
        assert_eq!(
            compact_subagent_model_label(AgentKind::Antigravity, "gemini-4-neon-medium"),
            "Neon Med"
        );
        assert_eq!(
            compact_subagent_model_label(AgentKind::Antigravity, "gemini-4-neon-high"),
            "Neon High"
        );
        assert_eq!(
            compact_subagent_model_label(AgentKind::Antigravity, "gemini-4-neon-xhigh"),
            "Neon XHigh"
        );
        assert_eq!(
            compact_subagent_model_label(AgentKind::Antigravity, "gemini-3.8-flash"),
            "3.8 Flash"
        );
        assert_eq!(
            compact_subagent_model_label(AgentKind::ClaudeCode, "claude-sonnet-5-5"),
            "Sonnet 5.5"
        );
        assert_eq!(
            compact_subagent_model_label(AgentKind::CodexCli, "gpt-6.2-sol"),
            "6.2 Sol"
        );
    }

    #[test]
    fn switching_to_chat_without_subagents_closes_subagent_panel() {
        let chat_a = ThreadId::new();
        let chat_b = ThreadId::new();
        let mut cache = HashMap::new();
        cache.insert("run-a".to_string(), mock_session("run-a", chat_a));
        let mut saved = HashMap::new();

        let (view, open) = resolve_subagent_panel_switch(
            Some(chat_a),
            Some(chat_b),
            true,
            false,
            true,
            false,
            Some("run-a"),
            &mut saved,
            &cache,
        );
        assert_eq!(view, None);
        assert!(!open);
        assert_eq!(saved.get(&chat_a).map(String::as_str), Some("run-a"));

        // Returning to chat_a restores its subagent panel.
        let (view_back, open_back) = resolve_subagent_panel_switch(
            Some(chat_b),
            Some(chat_a),
            true,
            false,
            open,
            false,
            view.as_deref(),
            &mut saved,
            &cache,
        );
        assert_eq!(view_back.as_deref(), Some("run-a"));
        assert!(open_back);
    }

    #[test]
    fn switching_between_chats_shows_each_chats_own_subagent() {
        let chat_a = ThreadId::new();
        let chat_b = ThreadId::new();
        let mut cache = HashMap::new();
        cache.insert("run-a".to_string(), mock_session("run-a", chat_a));
        cache.insert("run-b".to_string(), mock_session("run-b", chat_b));
        let mut saved = HashMap::new();
        saved.insert(chat_b, "run-b".to_string());

        let (view, open) = resolve_subagent_panel_switch(
            Some(chat_a),
            Some(chat_b),
            true,
            false,
            true,
            false,
            Some("run-a"),
            &mut saved,
            &cache,
        );
        assert_eq!(view.as_deref(), Some("run-b"));
        assert!(open);
        assert_eq!(saved.get(&chat_a).map(String::as_str), Some("run-a"));
    }

    #[test]
    fn switching_never_closes_other_right_panels_or_leaks_across_hub() {
        let chat_a = ThreadId::new();
        let chat_b = ThreadId::new();
        let mut cache = HashMap::new();
        cache.insert("run-a".to_string(), mock_session("run-a", chat_a));
        let mut saved = HashMap::new();
        saved.insert(chat_a, "run-a".to_string());

        // Other panel open (e.g. terminal/changes) stays open and is not replaced by subagent.
        let (view, open) = resolve_subagent_panel_switch(
            Some(chat_b),
            Some(chat_a),
            true,
            false,
            true,
            true,
            None,
            &mut saved,
            &cache,
        );
        assert_eq!(view, None);
        assert!(open);

        // Project hub never displays a chat's subagent panel.
        let (hub_view, hub_open) = resolve_subagent_panel_switch(
            Some(chat_a),
            Some(chat_a),
            true,
            true,
            true,
            false,
            Some("run-a"),
            &mut saved,
            &cache,
        );
        assert_eq!(hub_view, None);
        assert!(!hub_open);
    }
}
