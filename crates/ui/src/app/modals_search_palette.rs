//! Modales de búsqueda rápida de hilos (`Ctrl+K`) y paleta de comandos.

use super::*;

/// Finds the starting UTF-8 byte offset of `query` inside `hay` using Unicode-aware case-insensitive
/// character matching so uppercase accents (`Á`, `Ñ`) and variable-width folds (`İ`, `ẞ`) never panic.
pub(in crate::app) fn find_case_insensitive_byte_pos(hay: &str, query: &str) -> Option<usize> {
    let q_chars: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    if q_chars.is_empty() {
        return Some(0);
    }
    let mut folded: Vec<(char, usize)> = Vec::with_capacity(hay.len());
    for (byte_idx, ch) in hay.char_indices() {
        for lower in ch.to_lowercase() {
            folded.push((lower, byte_idx));
        }
    }
    folded
        .windows(q_chars.len())
        .find(|win| win.iter().zip(q_chars.iter()).all(|((a, _), b)| a == b))
        .map(|win| win[0].1)
}

pub(in crate::app) fn extract_search_snippet(hay: &str, query: &str) -> Option<String> {
    let pos = find_case_insensitive_byte_pos(hay, query)?;
    let before = hay.get(..pos).unwrap_or("");
    let start = before
        .char_indices()
        .rev()
        .nth(36)
        .map(|(i, _)| i)
        .unwrap_or(0);
    let tail = hay.get(start..).unwrap_or(hay);
    Some(
        tail.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(140)
            .collect(),
    )
}

impl AgentCockpitApp {
    pub(in crate::app) fn render_quick_search_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let query_raw = self.quick_search_input.read(cx).value().to_string();
        let query_trimmed = query_raw.trim();
        let query = query_trimmed.to_lowercase();
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let surface = modal_surface_bg(is_dark);
        let row_hover = pal.row_hover;
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;

        struct Hit {
            tid: ThreadId,
            title: String,
            project: String,
            turn_label: String,
            snippet: String,
        }

        let mut hits: Vec<Hit> = Vec::new();
        let mut seen_fts: HashSet<(ThreadId, usize)> = HashSet::new();
        if !query.is_empty()
            && let Ok(fts_hits) = orchestrator_runtime::memory_db::search_threads(query_raw.trim(), 24)
        {
            for fh in fts_hits {
                if let Some(tid) = AgentId::from_uuid_str(&fh.thread_id)
                    && self.threads.iter().any(|t| t.id == tid)
                    && seen_fts.insert((tid, fh.turn_idx))
                {
                    hits.push(Hit {
                        tid,
                        title: fh.title,
                        project: fh.project,
                        turn_label: format!("FTS5 · Turno #{} ({})", fh.turn_idx + 1, fh.role),
                        snippet: fh.snippet,
                    });
                }
            }
        }
        for th in &self.threads {
            let proj = th
                .working_dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| th.working_dir.display().to_string());
            if query.is_empty() {
                let last_snip = th
                    .turns
                    .last()
                    .map(|t| {
                        let s = if t.is_user { &t.user_text } else { &t.markdown_text };
                        s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect::<String>()
                    })
                    .unwrap_or_else(|| "(sin mensajes)".into());
                hits.push(Hit {
                    tid: th.id,
                    title: th.title.clone(),
                    project: proj,
                    turn_label: format!("{} turnos", th.turns.len()),
                    snippet: last_snip,
                });
                if hits.len() >= 24 {
                    break;
                }
                continue;
            }
            if th.title.to_lowercase().contains(&query) || proj.to_lowercase().contains(&query) {
                hits.push(Hit {
                    tid: th.id,
                    title: th.title.clone(),
                    project: proj.clone(),
                    turn_label: "Título / Proyecto".into(),
                    snippet: format!("{} turnos en {}", th.turns.len(), proj),
                });
            }
            for (ix, turn) in th.turns.iter().enumerate() {
                let hay = if turn.is_user { &turn.user_text } else { &turn.markdown_text };
                if let Some(snip) = extract_search_snippet(hay, query_trimmed) {
                    hits.push(Hit {
                        tid: th.id,
                        title: th.title.clone(),
                        project: proj.clone(),
                        turn_label: format!(
                            "Turno #{} ({})",
                            ix + 1,
                            if turn.is_user { "Tú" } else { turn.model_label.as_str() }
                        ),
                        snippet: snip,
                    });
                    if hits.len() >= 40 {
                        break;
                    }
                }
            }
            if hits.len() >= 40 {
                break;
            }
        }

        v_flex()
            .w_full()
            .gap_2p5()
            .child(Input::new(&self.quick_search_input))
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(if query.is_empty() {
                        format!("Mostrando {} chats recientes · escribe para buscar texto dentro de todos los hilos.", hits.len())
                    } else {
                        format!("{} coincidencias para `{}`", hits.len(), query_trimmed)
                    }),
            )
            .children(hits.into_iter().enumerate().map(|(i, h)| {
                let tid = h.tid;
                div()
                    .id(("qsearch-hit", i))
                    .w_full()
                    .px_3()
                    .py_2p5()
                    .rounded(px(10.))
                    .bg(surface)
                    .border_1()
                    .border_color(pal.hairline)
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover).border_color(pal.border))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.switch_to_thread(tid, window, cx);
                    }))
                    .child(
                        v_flex()
                            .gap_1()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(h.title),
                                    )
                                    .child(menu_pill_badge(
                                        format!("{} · {}", h.project, h.turn_label),
                                        false,
                                        false,
                                        is_dark,
                                        fg,
                                        muted,
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(muted)
                                    .child(h.snippet),
                            ),
                    )
            }))
    }

    pub(in crate::app) fn render_command_palette_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let query_raw = self.palette_input.read(cx).value().to_string();
        let query = query_raw.trim().to_lowercase();
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let surface = modal_surface_bg(is_dark);
        let row_hover = pal.row_hover;
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;

        #[derive(Clone, Copy)]
        enum PaletteCmd {
            NewChat,
            SearchChats,
            ForkLatest,
            OpenUsage,
            OpenBenchmarks,
            OpenModels,
            OpenBridges,
            OpenBugs,
            OpenEquipos,
            OpenOnboarding,
            OpenAppearance,
            OpenProfile,
            ToggleWorktree,
        }

        let actions: &[(&str, &str, PaletteCmd)] = &[
            ("Nuevo chat", "Abre una conversación limpia en la carpeta activa", PaletteCmd::NewChat),
            ("Buscar en todos los chats (Ctrl+F)", "Búsqueda full-text en títulos, prompts y respuestas", PaletteCmd::SearchChats),
            ("Fork del chat actual", "Clona el hilo actual hasta el último turno para comparar otro modelo", PaletteCmd::ForkLatest),
            ("Tu perfil y foto de cuenta", "Cambiar nombre visible, foto de avatar y revisar sesiones activas", PaletteCmd::OpenProfile),
            ("Apariencia y paletas (18 temas)", "Cambiar tema (Graphite, Tokyo Night, Catppuccin, Gruvbox, Paper Light…) y acento monocromo", PaletteCmd::OpenAppearance),
            ("Usos y límites reales (4 motores)", "Ver cuotas 5h/7d y consumo por motor", PaletteCmd::OpenUsage),
            ("Benchmarks y comparativa real", "Ver ranking valor/precio, subagentes y pruebas en vivo", PaletteCmd::OpenBenchmarks),
            ("Modelos y Comparativa Real", "Gestionar modelos, presets y benchmarks", PaletteCmd::OpenModels),
            ("Proveedores, MCP y Skills", "Puentes MCP, Roblox, Blender, Supabase y skills", PaletteCmd::OpenBridges),
            ("Detector de bugs", "Ver errores redactados y copiar reporte compacto", PaletteCmd::OpenBugs),
            ("Equipos y acceso remoto", "Emparejar PC o teléfono (Wi-Fi LAN 0 apps / P2P)", PaletteCmd::OpenEquipos),
            ("Asistente inicial (Zero-Config)", "Configurar motores, MCP y QR móvil en 3 pasos", PaletteCmd::OpenOnboarding),
            ("Alternar Worktree Git aislado", "Aislar el próximo chat en su propia rama/worktree", PaletteCmd::ToggleWorktree),
        ];

        let matched_actions: Vec<(&str, &str, PaletteCmd)> = actions
            .iter()
            .copied()
            .filter(|(label, desc, _)| {
                query.is_empty()
                    || label.to_lowercase().contains(&query)
                    || desc.to_lowercase().contains(&query)
            })
            .collect();

        let matched_threads: Vec<(ThreadId, String, String)> = self
            .threads
            .iter()
            .filter(|th| {
                query.is_empty() || th.title.to_lowercase().contains(&query)
            })
            .take(10)
            .map(|th| {
                let proj = th
                    .working_dir
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                (th.id, th.title.clone(), proj)
            })
            .collect();

        v_flex()
            .w_full()
            .gap_2p5()
            .child(Input::new(&self.palette_input))
            .child(modal_section_label("ACCIONES RÁPIDAS", muted))
            .children(matched_actions.into_iter().enumerate().map(|(i, (label, desc, cmd))| {
                div()
                    .id(("palette-cmd", i))
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded(px(10.))
                    .bg(surface)
                    .border_1()
                    .border_color(pal.hairline)
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover).border_color(pal.border))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.active_modal = None;
                        match cmd {
                            PaletteCmd::NewChat => this.new_chat(window, cx),
                            PaletteCmd::SearchChats => {
                                this.active_modal = Some(ActiveModal::QuickSearch);
                                this.quick_search_input.update(cx, |s, cx| s.focus(window, cx));
                            }
                            PaletteCmd::ForkLatest => {
                                if let Some(last_id) = this
                                    .active_thread_ref()
                                    .and_then(|t| t.turns.last().map(|tu| tu.id))
                                {
                                    this.fork_thread_at_turn(last_id, window, cx);
                                }
                            }
                            PaletteCmd::OpenUsage => this.active_modal = Some(ActiveModal::Usage),
                            PaletteCmd::OpenBenchmarks => this.active_modal = Some(ActiveModal::Benchmarks),
                            PaletteCmd::OpenModels => this.active_modal = Some(ActiveModal::Models),
                            PaletteCmd::OpenBridges => this.active_modal = Some(ActiveModal::Bridges),
                            PaletteCmd::OpenBugs => this.open_bug_detector(cx),
                            PaletteCmd::OpenEquipos => this.active_modal = Some(ActiveModal::RemotePairing),
                            PaletteCmd::OpenOnboarding => this.active_modal = Some(ActiveModal::Onboarding),
                            PaletteCmd::OpenAppearance => this.active_modal = Some(ActiveModal::Appearance),
                            PaletteCmd::OpenProfile => this.open_profile_modal(window, cx),
                            PaletteCmd::ToggleWorktree => {
                                this.isolate_next_chat_worktree = !this.isolate_next_chat_worktree;
                            }
                        }
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .child(div().text_xs().font_weight(gpui::FontWeight::MEDIUM).text_color(fg).child(label))
                            .child(div().text_size(px(11.)).text_color(muted).truncate().child(desc)),
                    )
            }))
            .when(!matched_threads.is_empty(), |col| {
                col.child(div().pt_1().child(modal_section_label("SALTAR A CONVERSACIÓN", muted)))
                .children(matched_threads.into_iter().enumerate().map(|(i, (tid, title, proj))| {
                    div()
                        .id(("palette-thread", i))
                        .w_full()
                        .px_3()
                        .py_2()
                        .rounded(px(10.))
                        .bg(surface)
                        .border_1()
                        .border_color(pal.hairline)
                        .cursor_pointer()
                        .hover(move |s| s.bg(row_hover).border_color(pal.border))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.switch_to_thread(tid, window, cx);
                        }))
                        .child(
                            h_flex()
                                .justify_between()
                                .items_center()
                                .gap_2()
                                .child(div().flex_1().min_w_0().truncate().text_xs().text_color(fg).child(title))
                                .child(menu_pill_badge(proj, false, false, is_dark, fg, muted)),
                        )
                }))
            })
    }

}
