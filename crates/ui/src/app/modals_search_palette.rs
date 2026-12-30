//! Modales de búsqueda rápida de hilos (`Ctrl+K`) y paleta de comandos.
// cockpit-size: Quick-search modal and command palette share Unicode snippet matching, async FTS5 cache, and modal keyboard navigation.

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

pub(super) fn assistant_shortcut(query: &str, name: &str) -> bool {
    let query = query.trim();
    !query.is_empty() && query.to_lowercase() == name.trim().to_lowercase()
}

fn palette_chat_matches(title: &str, project: &str, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let title = title.to_lowercase();
    let project = project.to_lowercase();
    query.split_whitespace().all(|word| title.contains(word) || project.contains(word))
}

#[cfg(test)]
mod palette_tests {
    use super::{assistant_shortcut, palette_chat_matches};

    #[test]
    fn search_can_combine_project_and_title() {
        assert!(palette_chat_matches("Campaña enero", "Diseño", "diseño enero"));
        assert!(!palette_chat_matches("Campaña enero", "Diseño", "diseño mayo"));
    }

    #[test]
    fn only_a_full_nonempty_name_is_an_assistant_shortcut() {
        assert!(assistant_shortcut("  CLÉO ", "Cléo"));
        assert!(!assistant_shortcut("Cl", "Cléo"));
        assert!(!assistant_shortcut("  ", ""));
    }
}

#[derive(Clone)]
struct QuickSearchHit {
    tid: ThreadId,
    title: String,
    project: String,
    turn_label: String,
    snippet: String,
}

struct QuickSearchCache {
    query: String,
    lang: crate::i18n::UiLanguage,
    threads_sig: u64,
    fts_rev: u64,
    hits: Vec<QuickSearchHit>,
}

struct QuickSearchFtsState {
    query: String,
    pending: bool,
    rev: u64,
    hits: Vec<orchestrator_runtime::memory_db::ThreadSearchHit>,
}

thread_local! {
    static QUICK_SEARCH_CACHE: std::cell::RefCell<Option<QuickSearchCache>> =
        const { std::cell::RefCell::new(None) };
    static QUICK_SEARCH_FTS: std::cell::RefCell<QuickSearchFtsState> =
        const {
            std::cell::RefCell::new(QuickSearchFtsState {
                query: String::new(),
                pending: false,
                rev: 0,
                hits: Vec::new(),
            })
        };
}

impl AgentCockpitApp {
    pub(in crate::app) fn render_quick_search_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let query_raw = self.quick_search_input.read(cx).value().to_string();
        let query_trimmed = query_raw.trim();
        let query = query_trimmed.to_lowercase();
        let lang = crate::i18n::current();
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let surface = modal_surface_bg(is_dark);
        let row_hover = pal.row_hover;
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;

        let threads_sig = {
            let mut h: u64 = 0xcbf29ce484222325;
            let mix = |h: &mut u64, v: u64| {
                *h ^= v;
                *h = h.wrapping_mul(0x100000001b3);
            };
            mix(&mut h, self.threads.len() as u64);
            for th in &self.threads {
                if !self.visible_chat(th) || th.is_trashed() {
                    continue;
                }
                mix(&mut h, th.turns.len() as u64);
                mix(&mut h, th.title.len() as u64);
                if let Some(last) = th.turns.last() {
                    let last_len = if last.is_user {
                        last.user_text.len()
                    } else {
                        last.markdown_text.len()
                    };
                    mix(&mut h, last.id as u64);
                    mix(&mut h, last_len as u64);
                }
            }
            h
        };

        let (fts_rev, fts_hits_ready, needs_fts_fetch) = if query.is_empty() {
            (0u64, Vec::new(), false)
        } else {
            QUICK_SEARCH_FTS.with(|cell| {
                let mut st = cell.borrow_mut();
                if st.query == query_trimmed {
                    (st.rev, st.hits.clone(), false)
                } else {
                    st.query = query_trimmed.to_string();
                    st.pending = true;
                    st.hits.clear();
                    st.rev = st.rev.wrapping_add(1);
                    (st.rev, Vec::new(), true)
                }
            })
        };
        if needs_fts_fetch {
            let q_owned = query_trimmed.to_string();
            let req_rev = fts_rev;
            cx.spawn(async move |weak, cx| {
                let q_bg = q_owned.clone();
                let rows = cx
                    .background_executor()
                    .spawn(async move {
                        orchestrator_runtime::memory_db::search_threads(&q_bg, 24)
                            .unwrap_or_default()
                    })
                    .await;
                let updated = QUICK_SEARCH_FTS.with(|cell| {
                    let mut st = cell.borrow_mut();
                    if st.rev == req_rev && st.query == q_owned {
                        st.hits = rows;
                        st.pending = false;
                        st.rev = st.rev.wrapping_add(1);
                        true
                    } else {
                        false
                    }
                });
                if updated {
                    let _ = weak.update(cx, |_, cx| cx.notify());
                }
            })
            .detach();
        }

        let cached_hits = QUICK_SEARCH_CACHE.with(|cell| {
            let guard = cell.borrow();
            guard
                .as_ref()
                .filter(|c| {
                    c.query == query_trimmed
                        && c.lang == lang
                        && c.threads_sig == threads_sig
                        && c.fts_rev == fts_rev
                })
                .map(|c| c.hits.clone())
        });

        let hits: Vec<QuickSearchHit> = if let Some(cached) = cached_hits {
            cached
        } else {
            let mut hits: Vec<QuickSearchHit> = Vec::new();
            let mut seen_fts: HashSet<(ThreadId, usize)> = HashSet::new();
            for fh in fts_hits_ready {
                if let Some(tid) = AgentId::from_uuid_str(&fh.thread_id)
                    && self.threads.iter().any(|t| t.id == tid && self.visible_chat(t) && !t.is_trashed())
                    && seen_fts.insert((tid, fh.turn_idx))
                {
                    hits.push(QuickSearchHit {
                        tid,
                        title: fh.title,
                        project: fh.project,
                        turn_label: if lang == crate::i18n::UiLanguage::En {
                            format!("FTS5 · Turn #{} ({})", fh.turn_idx + 1, fh.role)
                        } else {
                            format!("FTS5 · Turno #{} ({})", fh.turn_idx + 1, fh.role)
                        },
                        snippet: fh.snippet,
                    });
                }
            }
            for th in &self.threads {
                if !self.visible_chat(th) || th.is_trashed() { continue; }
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
                        .unwrap_or_else(|| crate::i18n::t("(no messages)", "(sin mensajes)").into());
                    hits.push(QuickSearchHit {
                        tid: th.id,
                        title: th.title.clone(),
                        project: proj,
                        turn_label: if lang == crate::i18n::UiLanguage::En {
                            format!("{} turns", th.turns.len())
                        } else {
                            format!("{} turnos", th.turns.len())
                        },
                        snippet: last_snip,
                    });
                    if hits.len() >= 24 {
                        break;
                    }
                    continue;
                }
                if th.title.to_lowercase().contains(&query) || proj.to_lowercase().contains(&query) {
                    hits.push(QuickSearchHit {
                        tid: th.id,
                        title: th.title.clone(),
                        project: proj.clone(),
                        turn_label: crate::i18n::t("Title / Project", "Título / Proyecto").into(),
                        snippet: if lang == crate::i18n::UiLanguage::En {
                            format!("{} turns in {}", th.turns.len(), proj)
                        } else {
                            format!("{} turnos en {}", th.turns.len(), proj)
                        },
                    });
                }
                for (ix, turn) in th.turns.iter().enumerate() {
                    let hay = if turn.is_user { &turn.user_text } else { &turn.markdown_text };
                    if let Some(snip) = extract_search_snippet(hay, query_trimmed) {
                        let who = if turn.is_user {
                            crate::i18n::t("You", "Tú")
                        } else {
                            turn.model_label.as_str()
                        };
                        hits.push(QuickSearchHit {
                            tid: th.id,
                            title: th.title.clone(),
                            project: proj.clone(),
                            turn_label: if lang == crate::i18n::UiLanguage::En {
                                format!("Turn #{} ({who})", ix + 1)
                            } else {
                                format!("Turno #{} ({who})", ix + 1)
                            },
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
            QUICK_SEARCH_CACHE.with(|cell| {
                *cell.borrow_mut() = Some(QuickSearchCache {
                    query: query_trimmed.to_string(),
                    lang,
                    threads_sig,
                    fts_rev,
                    hits: hits.clone(),
                });
            });
            hits
        };

        v_flex()
            .w_full()
            .gap_2p5()
            .child(Input::new(&self.quick_search_input))
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(if query.is_empty() {
                        if crate::i18n::current() == crate::i18n::UiLanguage::En {
                            format!("Showing {} recent chats · type to search text in this space.", hits.len())
                        } else {
                            format!("Mostrando {} chats recientes · escribe para buscar texto en este espacio.", hits.len())
                        }
                    } else if crate::i18n::current() == crate::i18n::UiLanguage::En {
                        format!("{} matches for `{}`", hits.len(), query_trimmed)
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
                    .rounded(crate::theme::radius::control())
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
                                    .text_size(crate::readability::ui_px(11.))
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
            PersonalAssistant(u64),
            SearchChats,
            ForkLatest,
            OpenQuotas,
            OpenUsage,
            OpenColab,
            OpenBenchmarks,
            OpenBlindCompare,
            OpenModels,
            OpenBridges,
            OpenBugs,
            OpenEquipos,
            OpenOnboarding,
            OpenAppearance,
            OpenAccessibility,
            OpenComputerControl,
            OpenProfile,
            ToggleWorktree,
        }

        let actions: &[(&str, &str, PaletteCmd)] = &[
            (
                crate::i18n::t("New chat", "Nuevo chat"),
                crate::i18n::t("Opens a fresh conversation in the active folder", "Abre una conversación limpia en la carpeta activa"),
                PaletteCmd::NewChat,
            ),
            (
                crate::i18n::t("Search across all chats (Ctrl+F)", "Buscar en todos los chats (Ctrl+F)"),
                crate::i18n::t("Full-text search across titles, prompts, and responses", "Búsqueda full-text en títulos, prompts y respuestas"),
                PaletteCmd::SearchChats,
            ),
            (
                crate::i18n::t("Fork current chat", "Fork del chat actual"),
                crate::i18n::t("Clones the current thread up to the last turn to compare another model", "Clona el hilo actual hasta el último turno para comparar otro modelo"),
                PaletteCmd::ForkLatest,
            ),
            (
                crate::i18n::t("Your profile & account photo", "Tu perfil y foto de cuenta"),
                crate::i18n::t("Change display name, avatar photo, and review active sessions", "Cambiar nombre visible, foto de avatar y revisar sesiones activas"),
                PaletteCmd::OpenProfile,
            ),
            (
                crate::i18n::t("Appearance & palettes (23 themes)", "Apariencia y paletas (23 temas)"),
                crate::i18n::t("Switch theme (Nadir, Vega, Lyra, Helios, Luna) and monochrome accent", "Cambiar tema (Nadir, Vega, Lyra, Helios, Luna) y acento monocromo"),
                PaletteCmd::OpenAppearance,
            ),
            (
                crate::i18n::t("Accessibility", "Accesibilidad"),
                crate::i18n::t("Chat text, links, spacing, density and zoom", "Texto del chat, enlaces, separación, densidad y zoom"),
                PaletteCmd::OpenAccessibility,
            ),
            (
                crate::i18n::t("Dive In Mode", "Modo Dive In"),
                crate::i18n::t("Glowing theme cursor, fast voice control, and browser DOM vision", "Cursor con resplandor del tema, voz rápida y visión DOM del navegador"),
                PaletteCmd::OpenComputerControl,
            ),
            (
                crate::i18n::t("Live Quotas (4 engines)", "Cuotas en vivo (4 motores)"),
                crate::i18n::t("View real-time 5h/7d limits per connected provider", "Ver límites 5h/7d en tiempo real por proveedor"),
                PaletteCmd::OpenQuotas,
            ),
            (
                crate::i18n::t("Usage & statistics", "Uso y estadísticas"),
                crate::i18n::t("View session breakdown, savings, trends, and benchmarks", "Ver desglose de sesión, ahorro, tendencias y benchmarks"),
                PaletteCmd::OpenUsage,
            ),
            (
                crate::i18n::t("Google Colab GPU", "Google Colab GPU"),
                crate::i18n::t("Open dedicated Colab GPU runtime, sessions, and model controls", "Abrir panel dedicado de Google Colab GPU, sesiones y modelos"),
                PaletteCmd::OpenColab,
            ),
            (
                crate::i18n::t("Benchmarks & real comparison", "Benchmarks y comparativa real"),
                crate::i18n::t("View value/price ranking, subagents, and live tests", "Ver ranking valor/precio, subagentes y pruebas en vivo"),
                PaletteCmd::OpenBenchmarks,
            ),
            (
                crate::i18n::t("Blind A/B comparison", "Comparativa A/B ciega"),
                crate::i18n::t("Compare 2 connected models side-by-side without revealing identities", "Compara 2 modelos conectados en paralelo sin revelar identidades"),
                PaletteCmd::OpenBlindCompare,
            ),
            (
                crate::i18n::t("Custom Models & Sync", "Modelos personalizados y sincronización"),
                crate::i18n::t("Add custom models, configure routes, and sync discovered catalogs", "Añadir modelos personalizados, configurar rutas y sincronizar catálogos"),
                PaletteCmd::OpenModels,
            ),
            (
                crate::i18n::t("Providers, MCP & Skills", "Proveedores, MCP y Skills"),
                crate::i18n::t("MCP bridges, Roblox, Blender, Supabase, and skills", "Puentes MCP, Roblox, Blender, Supabase y skills"),
                PaletteCmd::OpenBridges,
            ),
            (
                crate::i18n::t("Bug detector", "Detector de bugs"),
                crate::i18n::t("View redacted errors and copy compact report", "Ver errores redactados y copiar reporte compacto"),
                PaletteCmd::OpenBugs,
            ),
            (
                crate::i18n::t("Devices & remote access", "Equipos y acceso remoto"),
                crate::i18n::t("Pair PC or phone (Wi-Fi LAN 0 apps / P2P)", "Emparejar PC o teléfono (Wi-Fi LAN 0 apps / P2P)"),
                PaletteCmd::OpenEquipos,
            ),
            (
                crate::i18n::t("Setup assistant (Zero-Config)", "Asistente inicial (Zero-Config)"),
                crate::i18n::t("Set up engines, MCP, and mobile QR in 3 steps", "Configurar motores, MCP y QR móvil en 3 pasos"),
                PaletteCmd::OpenOnboarding,
            ),
            (
                crate::i18n::t("Toggle isolated Git Worktree", "Alternar Worktree Git aislado"),
                crate::i18n::t("Isolate the next chat in its own branch/worktree", "Aislar el próximo chat en su propia rama/worktree"),
                PaletteCmd::ToggleWorktree,
            ),
        ];

        let assistants = self.assistant_bots.iter().filter(|bot| bot.enabled).map(|bot| (
            crate::i18n::t("Personal assistant", "Asistente personal"),
            bot.display_name(), PaletteCmd::PersonalAssistant(bot.profile_id),
        ));
        let matched_actions: Vec<(&str, &str, PaletteCmd)> = actions[..1]
            .iter().copied().chain(assistants).chain(actions[1..].iter().copied())
            .filter(|(label, desc, _)| {
                query.is_empty()
                    || label.to_lowercase().contains(&query)
                    || desc.to_lowercase().contains(&query)
            })
            .collect();

        let matched_threads: Vec<(ThreadId, String, String)> = self
            .threads
            .iter()
            .filter(|th| self.visible_chat(th) && !th.is_trashed() && !th.is_assistant_bot)
            .filter_map(|th| {
                let project = th.working_dir.file_name().unwrap_or_default().to_string_lossy();
                palette_chat_matches(&th.title, &project, &query)
                    .then(|| (th.id, th.title.clone(), project.into_owned()))
            })
            .take(10)
            .collect();

        v_flex()
            .w_full()
            .gap_2p5()
            .child(Input::new(&self.palette_input))
            .child(modal_section_label(crate::i18n::t("QUICK ACTIONS", "ACCIONES RÁPIDAS"), muted))
            .children(matched_actions.into_iter().enumerate().map(|(i, (label, desc, cmd))| {
                div()
                    .id(("palette-cmd", i))
                    .aria_label(label)
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded(crate::theme::radius::control())
                    .bg(surface)
                    .border_1()
                    .border_color(pal.hairline)
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover).border_color(pal.border))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.active_modal = None;
                        match cmd {
                            PaletteCmd::NewChat => this.new_chat(window, cx),
                            PaletteCmd::PersonalAssistant(profile) => this.open_bot_chat(profile, window, cx),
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
                            PaletteCmd::OpenQuotas => {
                                this.modal_standalone = true;
                                this.active_modal = Some(ActiveModal::Quotas);
                                this.refresh_all_accounts_telemetry(cx);
                            }
                            PaletteCmd::OpenUsage => {
                                this.modal_standalone = false;
                                this.active_modal = Some(ActiveModal::Usage);
                                this.refresh_all_accounts_telemetry(cx);
                            }
                            PaletteCmd::OpenColab => {
                                this.modal_standalone = true;
                                this.active_modal = Some(ActiveModal::Colab);
                                this.refresh_colab_status_async(cx);
                            }
                            PaletteCmd::OpenBenchmarks => this.active_modal = Some(ActiveModal::Benchmarks),
                            PaletteCmd::OpenBlindCompare => this.open_blind_compare_modal("", window, cx),
                            PaletteCmd::OpenModels => this.active_modal = Some(ActiveModal::Models),
                            PaletteCmd::OpenBridges => this.active_modal = Some(ActiveModal::Bridges),
                            PaletteCmd::OpenBugs => this.open_bug_detector(cx),
                            PaletteCmd::OpenEquipos => this.active_modal = Some(ActiveModal::RemotePairing),
                            PaletteCmd::OpenOnboarding => this.active_modal = Some(ActiveModal::Onboarding),
                            PaletteCmd::OpenAppearance => this.active_modal = Some(ActiveModal::Appearance),
                            PaletteCmd::OpenAccessibility => {
                                this.open_accessibility();
                            }
                            PaletteCmd::OpenComputerControl => {
                                this.open_computer_control_modal(window, cx);
                            }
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
                            .child(div().text_size(crate::readability::ui_px(11.)).text_color(muted).truncate().child(
                                desc.to_string(),
                            )),
                    )
            }))
            .when(!matched_threads.is_empty(), |col| {
                col.child(div().pt_1().child(modal_section_label(crate::i18n::t("JUMP TO CONVERSATION", "SALTAR A CONVERSACIÓN"), muted)))
                .children(matched_threads.into_iter().enumerate().map(|(i, (tid, title, proj))| {
                    div()
                        .id(("palette-thread", i))
                        .w_full()
                        .px_3()
                        .py_2()
                        .rounded(crate::theme::radius::control())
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
