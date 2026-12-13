//! Unsent text belongs to a conversation, or to its project before the first send.
//! The small local index can be flushed without cloning chat histories per keystroke.
use super::*;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) enum Owner {
    Chat(ThreadId),
    New(PathBuf),
}

impl Owner {
    pub(super) fn at(thread: Option<ThreadId>, dir: &Path) -> Self {
        thread
            .map(Self::Chat)
            .unwrap_or_else(|| Self::New(dir.to_owned()))
    }

    pub(super) fn can_submit(&self, active: Option<ThreadId>, dir: &Path, threads: &[ChatThread]) -> bool {
        match self {
            Self::Chat(id) => active == Some(*id) && threads.iter().any(|t| t.id == *id && !t.is_trashed()),
            Self::New(path) => active.is_none() && path == dir,
        }
    }

    // A file picker, import or resize may finish after switching tabs.
    pub(super) fn files_mut<'a>(
        &self,
        visible: &Self,
        live: &'a mut Vec<AttachmentItem>,
        threads: &'a mut [ChatThread],
        projects: &'a mut HashMap<PathBuf, Vec<AttachmentItem>>,
    ) -> Option<&'a mut Vec<AttachmentItem>> {
        if self == visible {
            return Some(live);
        }
        match self {
            Self::Chat(id) => threads.iter_mut().find(|t| t.id == *id).map(|t| &mut t.draft_attachments),
            Self::New(dir) => Some(projects.entry(dir.clone()).or_default()),
        }
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Index {
    chats: BTreeMap<String, String>,
    projects: BTreeMap<PathBuf, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pending_rules: BTreeMap<PathBuf, Vec<String>>,
}

impl Index {
    fn path() -> PathBuf {
        workspace_state::composer_draft_path().with_file_name("chat_drafts.json")
    }

    fn set(&mut self, owner: &Owner, text: String) {
        match owner {
            Owner::Chat(id) => {
                self.chats.insert(id.to_string(), text);
            }
            Owner::New(dir) => {
                if text.trim().is_empty() {
                    self.projects.remove(dir);
                } else {
                    self.projects.insert(dir.clone(), text);
                }
            }
        }
    }

    // A cleared value must win over a workspace snapshot that still contains
    // the pre-send text. Unknown IDs (e.g. imported chats) keep their own copy.
    fn restore(mut self, threads: &mut [ChatThread]) -> BTreeMap<PathBuf, String> {
        for t in threads {
            if let Some(saved) = self.chats.remove(&t.id.to_string()) {
                t.draft_text = saved;
            }
        }
        self.projects
    }

    fn write(self, path: &Path, revision: u64, written: &Mutex<u64>) -> Result<(), String> {
        let bytes = serde_json::to_vec(&self).map_err(|e| e.to_string())?;
        let mut last = written.lock().unwrap_or_else(|poison| poison.into_inner());
        if revision > *last {
            workspace_state::atomic_write_bytes_durable(path, &bytes)?;
            *last = revision;
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct QuoteDrafts(HashMap<Owner, Vec<attachments::CodeQuote>>);

impl QuoteDrafts {
    pub(super) fn switch(&mut self, from: &Owner, to: &Owner, live: &mut Vec<attachments::CodeQuote>) {
        if from != to {
            if !live.is_empty() {
                self.0.insert(from.clone(), std::mem::take(live));
            }
            *live = self.0.remove(to).unwrap_or_default();
        }
    }

    pub(super) fn forget(&mut self, id: ThreadId) {
        self.0.remove(&Owner::Chat(id));
    }
}

pub(super) struct Composers {
    pub(super) owner: Owner,
    pub(super) reload: Option<Owner>,
    pub(super) projects: BTreeMap<PathBuf, String>,
    pub(super) pending_rules: BTreeMap<PathBuf, Vec<String>>,
    pub(super) files: HashMap<PathBuf, Vec<AttachmentItem>>,
    // Keep excerpts in memory only, just like the active code chips.
    pub(super) quotes: QuoteDrafts,
    written: Arc<Mutex<u64>>,
    revision: u64,
}

impl Composers {
    pub(super) fn load(
        threads: &mut [ChatThread],
        active: Option<ThreadId>,
        dir: &Path,
        pending: String,
    ) -> Self {
        let owner = Owner::at(active, dir);
        let mut pending_rules = BTreeMap::new();
        let projects = if let Some(mut index) = std::fs::read(Index::path())
            .ok()
            .and_then(|data| serde_json::from_slice::<Index>(&data).ok())
        {
            pending_rules = std::mem::take(&mut index.pending_rules);
            index.restore(threads)
        } else {
            let mut projects = BTreeMap::new();
            if !pending.trim().is_empty() {
                projects.insert(dir.to_owned(), pending);
            }
            // Migrate the legacy unscoped recovery buffer once. Never copy a
            // different conversation's text over an existing scoped draft.
            let legacy = workspace_state::load_composer_draft();
            if !legacy.trim().is_empty()
                && !threads.iter().any(|t| t.draft_text == legacy)
                && !projects.values().any(|v| v == &legacy)
            {
                match owner {
                    Owner::Chat(id) => {
                        if let Some(t) = threads
                            .iter_mut()
                            .find(|t| t.id == id && t.draft_text.is_empty())
                        {
                            t.draft_text = legacy;
                        }
                    }
                    Owner::New(ref path) => {
                        projects.entry(path.clone()).or_insert(legacy);
                    }
                }
            }
            projects
        };
        Self {
            owner,
            reload: None,
            projects,
            pending_rules,
            files: HashMap::new(),
            quotes: QuoteDrafts::default(),
            written: Default::default(),
            revision: 0,
        }
    }
    pub(super) fn text<'a>(&'a self, threads: &'a [ChatThread]) -> &'a str {
        match &self.owner {
            Owner::Chat(id) => threads
                .iter()
                .find(|t| t.id == *id)
                .map(|t| t.draft_text.as_str()),
            Owner::New(dir) => self.projects.get(dir).map(String::as_str),
        }
        .unwrap_or_default()
    }
}

impl AgentCockpitApp {
    pub(super) fn can_submit_draft(&self) -> bool {
        self.project_hub_dir.is_none()
            && self.composers.reload.is_none()
            && self.composers.owner.can_submit(self.active_thread, &self.working_dir, &self.threads)
    }

    fn draft_index(&self) -> Index {
        Index {
            chats: self
                .threads
                .iter()
                .map(|t| (t.id.to_string(), t.draft_text.clone()))
                .collect(),
            projects: self.composers.projects.clone(),
            pending_rules: self.composers.pending_rules.clone(),
        }
    }
    // A pin is an explicit save, so wait for the same revision barrier as a close.
    pub(super) fn set_draft_rules(&mut self, dir: &Path, rules: Vec<String>) -> Result<(), String> {
        let mut index = self.draft_index();
        if rules.is_empty() {
            index.pending_rules.remove(dir);
        } else {
            index.pending_rules.insert(dir.to_owned(), rules.clone());
        }
        self.composers.revision += 1;
        index.write(
            &Index::path(),
            self.composers.revision,
            &self.composers.written,
        )?;
        if rules.is_empty() {
            self.composers.pending_rules.remove(dir);
        } else {
            self.composers.pending_rules.insert(dir.to_owned(), rules);
        }
        Ok(())
    }

    pub(super) fn flush_draft_index(&self, live: &str) {
        let mut index = self.draft_index();
        index.set(&self.composers.owner, live.to_owned());
        // Close is a barrier even if an older background write completes late.
        if index
            .write(
                &Index::path(),
                self.composers.revision + 1,
                &self.composers.written,
            )
            .is_ok()
        {
            workspace_state::save_composer_draft("");
        }
    }
    pub(super) fn update_draft_text(&mut self, text: String, cx: &mut Context<Self>) {
        if self.composers.text(&self.threads) == text {
            return;
        }
        let empty = text.trim().is_empty();
        match &self.composers.owner {
            Owner::Chat(id) => {
                if let Some(t) = self.threads.iter_mut().find(|t| t.id == *id) {
                    t.draft_text = text;
                }
            }
            Owner::New(dir) => {
                if empty {
                    self.composers.projects.remove(dir);
                } else {
                    self.composers.projects.insert(dir.clone(), text);
                }
            }
        }
        self.schedule_draft_write(empty, cx);
    }
    pub(super) fn schedule_draft_write(&mut self, immediate: bool, cx: &mut Context<Self>) {
        if self.draft_save_task.is_some() && !immediate {
            return;
        }
        self.draft_save_task = Some(cx.spawn(async move |weak, cx| {
            if !immediate {
                cx.background_executor()
                    .timer(Duration::from_millis(320))
                    .await;
            }
            let _ = weak.update(cx, |this, cx| {
                this.draft_save_task = None;
                this.composers.revision += 1;
                let snapshot = this.draft_index();
                let rev = this.composers.revision;
                let lock = this.composers.written.clone();
                cx.spawn(async move |weak, cx| {
                    let result = cx
                        .background_executor()
                        .spawn(async move { snapshot.write(&Index::path(), rev, &lock) })
                        .await;
                    if result.is_err() {
                        let _ = weak.update(cx, |this, cx| {
                            this.attach_notice = Some(
                                crate::i18n::t(
                                    "Draft not saved. Check disk space and permissions.",
                                    "No se guardó el borrador. Revisa el espacio y los permisos.",
                                )
                                .into(),
                            );
                            cx.notify();
                        });
                    }
                })
                .detach();
            });
        }));
    }

    fn new_chat_drafts(&self) -> impl Iterator<Item = (&PathBuf, &String)> {
        let pending = &self.composers.pending_rules;
        let projects = &self.composers.projects;
        projects
            .iter()
            .chain(pending.iter().filter_map(move |(dir, rules)| {
                if projects.contains_key(dir) {
                    return None;
                }
                Some((dir, rules.first()?))
            }))
    }

    pub(super) fn draft_count(&self) -> usize {
        self.threads
            .iter()
            .filter(|t| !t.is_trashed() && !t.draft_text.trim().is_empty())
            .count()
            + self
                .new_chat_drafts()
                .filter(|(p, _)| {
                    !self
                        .trashed_projects
                        .iter()
                        .any(|t| Path::new(&t.path) == p.as_path())
                })
                .count()
    }

    pub(super) fn render_drafts(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = crate::theme::current_palette();
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let mut rows = Vec::new();
        for th in &self.threads {
            if th.is_trashed() || th.draft_text.trim().is_empty() {
                continue;
            }
            let mut title = sidebar_rows::clean_sidebar_thread_title(&th.title, &th.working_dir);
            if th.archived {
                title.push_str(crate::i18n::t(" · Archived", " · Archivado"));
            }
            rows.push((Owner::Chat(th.id), title, &th.working_dir, &th.draft_text));
        }
        for (dir, text) in self.new_chat_drafts() {
            if self
                .trashed_projects
                .iter()
                .any(|t| Path::new(&t.path) == dir)
            {
                continue;
            }
            rows.push((
                Owner::New(dir.clone()),
                crate::i18n::t("New chat", "Chat nuevo").to_string(),
                dir,
                text,
            ));
        }
        rows.sort_by_key(|(key, ..)| *key != self.composers.owner);
        v_flex()
            .id("drafts-scroll")
            .size_full()
            .min_h_0()
            .overflow_y_scroll()
            .gap_2()
            .px_4()
            .py_3()
            .child(div().text_xs().text_color(muted).child(crate::i18n::t(
                "Unsent text is saved automatically on this device.",
                "El texto sin enviar se guarda automáticamente en este dispositivo.",
            )))
            .when(rows.is_empty(), |col| {
                col.child(
                    div()
                        .py_4()
                        .text_sm()
                        .text_color(fg)
                        .child(crate::i18n::t("No drafts", "No tienes borradores")),
                )
            })
            .children(
                rows.into_iter()
                    .enumerate()
                    .map(|(i, (owner, title, path, text))| {
                        let folder = path.file_name().unwrap_or_default().to_string_lossy();
                        let title = if is_general_chat_dir(path) || folder.is_empty() {
                            title
                        } else {
                            format!("{title} · {folder}")
                        };
                        let preview = text
                            .trim()
                            .chars()
                            .take(180)
                            .collect::<String>()
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                        h_flex()
                            .id(("draft-row", i))
                            .w_full()
                            .min_w_0()
                            .flex_shrink_0()
                            .rounded_lg()
                            .px_3()
                            .py_2()
                            .gap_3()
                            .items_center()
                            .bg(pal.pill_bg)
                            .hover(move |s| s.bg(pal.row_hover))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                match &owner {
                                    Owner::Chat(id) => this.switch_to_thread(*id, window, cx),
                                    Owner::New(path) => {
                                        this.new_chat_in_folder(path.clone(), window, cx)
                                    }
                                }
                                this.active_modal = None;
                                this.prompt_input
                                    .update(cx, |input, cx| input.focus(window, cx));
                                cx.notify();
                            }))
                            .child(
                                Icon::new(LucideIconName::Pencil)
                                    .size(px(15.))
                                    .text_color(cx.theme().primary),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_1()
                                    .child(
                                        div()
                                            .truncate()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(fg)
                                            .child(title),
                                    )
                                    .child(
                                        div().truncate().text_xs().text_color(muted).child(preview),
                                    ),
                            )
                            .child(
                                Icon::new(LucideIconName::ChevronRight)
                                    .size(px(14.))
                                    .text_color(muted),
                            )
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drafts_survive_restart_without_crossing_projects_or_resurrecting_sent_text() {
        let mut threads: Vec<_> = ["A", "B"]
            .into_iter()
            .map(|name| {
                ChatThread::blank(
                    ThreadId::new(),
                    name.into(),
                    PathBuf::from(name),
                    AgentKind::CodexCli,
                    String::new(),
                )
            })
            .collect();
        threads[1].draft_text = "already sent".into();
        let mut index = Index::default();
        index.set(&Owner::Chat(threads[0].id), "  👋\ntexto  ".into());
        index.set(&Owner::Chat(threads[1].id), String::new());
        for name in ["A", "B"] {
            index.set(&Owner::New(name.into()), name.into());
        }
        index.set(&Owner::New("B".into()), " \n ".into());
        let path = std::env::temp_dir().join(format!("drafts-{}.json", ThreadId::new()));
        let written = Mutex::new(0);
        index.write(&path, 2, &written).unwrap();
        Index::default().write(&path, 1, &written).unwrap();
        let saved: Index = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        std::fs::remove_file(path).unwrap();
        let projects = saved.restore(&mut threads);
        assert_eq!(threads[0].draft_text, "  👋\ntexto  ");
        assert!(threads[1].draft_text.is_empty());
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[Path::new("A")], "A");
    }

    #[test]
    fn draft_quotes_follow_only_their_chat_or_new_project() {
        let a = Owner::Chat(ThreadId::new());
        let b = Owner::Chat(ThreadId::new());
        let hub_a = Owner::New("A".into());
        let hub_b = Owner::New("B".into());
        let quote = attachments::CodeQuote {
            path: "demo.rs".into(), display_path: "demo.rs".into(), start_line: 1, end_line: 1,
            content: "solo A".into(), hash: "test".into(), stale: false,
        };
        let mut live = vec![quote.clone()];
        let mut stored = QuoteDrafts::default();
        stored.switch(&a, &b, &mut live);
        assert!(live.is_empty());
        stored.switch(&b, &hub_a, &mut live);
        assert!(live.is_empty());
        live.push(attachments::CodeQuote { content: "proyecto".into(), ..quote.clone() });
        stored.switch(&hub_a, &hub_b, &mut live);
        assert!(live.is_empty());
        stored.switch(&hub_b, &a, &mut live);
        assert_eq!(live, [quote]);
        live.clear();
        stored.switch(&a, &hub_a, &mut live);
        assert_eq!(live[0].content, "proyecto");
        stored.switch(&hub_a, &a, &mut live);
        assert!(live.is_empty());
    }

    #[test]
    fn pending_pins_belong_to_one_draft_even_after_restart() {
        let mut index: Index = serde_json::from_str(r#"{"chats":{},"projects":{}}"#).unwrap();
        assert!(index.pending_rules.is_empty());
        index
            .pending_rules
            .insert("A".into(), vec!["Solo A".into()]);
        index
            .pending_rules
            .insert("B".into(), vec!["Solo B".into()]);
        index.set(&Owner::New("A".into()), String::new());
        let mut saved: Index =
            serde_json::from_slice(&serde_json::to_vec(&index).unwrap()).unwrap();
        assert_eq!(
            saved.pending_rules.remove(Path::new("A")).unwrap(),
            ["Solo A"]
        );
        assert!(!saved.pending_rules.contains_key(Path::new("A")));
        assert_eq!(saved.pending_rules[Path::new("B")], ["Solo B"]);
    }
}
