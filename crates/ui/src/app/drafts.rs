//! Unsent text belongs to a conversation, or to its project before the first send.
//! The small local index can be flushed without cloning chat histories per keystroke.
// cockpit-size: Per-chat and per-project draft index persistence, queue edit buffers, modal rendering, and unit tests share private draft state.
use super::*;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

#[derive(Default)]
struct DraftWriteState {
    revision: u64,
    last_hash: Option<u64>,
    last_bak_at: Option<std::time::Instant>,
}

#[inline]
fn fnv1a_draft_bytes(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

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

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Materials {
    pub(super) files: Vec<AttachmentItem>,
    pub(super) quotes: Vec<attachments::CodeQuote>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct QueueEdit {
    pub(super) index: usize,
    signature: String,
    pub(super) original_text: String,
    original: Materials,
}

impl QueueEdit {
    fn signature(item: &QueuedPrompt) -> String {
        // Keep a small drift check across restarts, not another copy of the queued prompt.
        attachments::fnv1a_hex(&format!("{:?}", item))
    }

    fn begin(index: usize, item: &QueuedPrompt, text: String,
             files: &mut Vec<AttachmentItem>, quotes: &mut Vec<attachments::CodeQuote>) -> Self {
        Self {
            index,
            signature: Self::signature(item),
            original_text: text,
            original: Materials {
                files: std::mem::replace(files, item.attachments.clone()),
                quotes: std::mem::take(quotes),
            },
        }
    }

    pub(super) fn matches(&self, queue: &[QueuedPrompt]) -> bool {
        queue.get(self.index).is_some_and(|item| Self::signature(item) == self.signature)
    }
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct QueueEdits(HashMap<ThreadId, QueueEdit>);

impl QueueEdits {
    pub(super) fn get(&self, id: ThreadId) -> Option<&QueueEdit> {
        self.0.get(&id)
    }

    pub(super) fn forget(&mut self, id: ThreadId) {
        self.0.remove(&id);
    }

    pub(super) fn originals(&self) -> impl Iterator<Item = &AttachmentItem> {
        self.0.values().flat_map(|edit| edit.original.files.iter())
    }

    pub(super) fn prepend(&mut self, thread: &mut ChatThread, item: QueuedPrompt) {
        if let Some(edit) = self.0.get_mut(&thread.id) {
            edit.index += 1;
        }
        thread.queued_prompts.insert(0, item);
    }

    pub(super) fn remove_row(&mut self, thread: &mut ChatThread, index: usize) -> bool {
        if index >= thread.queued_prompts.len() {
            return false;
        }
        if let Some(edit) = self.0.get_mut(&thread.id) {
            if edit.index == index {
                return false;
            }
            if index < edit.index {
                edit.index -= 1;
            }
        }
        thread.queued_prompts.remove(index);
        true
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Index {
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    chat_materials: HashMap<ThreadId, Materials>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    project_materials: HashMap<PathBuf, Materials>,
    #[serde(default)]
    edits: QueueEdits,
    chats: BTreeMap<String, String>,
    projects: BTreeMap<PathBuf, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pending_rules: BTreeMap<PathBuf, Vec<String>>,
}

impl Index {
    fn path() -> PathBuf {
        workspace_state::composer_draft_path().with_file_name("chat_drafts.json")
    }

    fn bak_path(path: &Path) -> PathBuf {
        let mut os = path.as_os_str().to_os_string();
        os.push(".bak");
        PathBuf::from(os)
    }

    /// Carga `chat_drafts.json` con recuperación automática desde `chat_drafts.json.bak` si
    /// el archivo principal quedó truncado o en ceros tras un apagón eléctrico.
    fn load_from(path: &Path) -> Option<(Self, Option<u64>)> {
        if let Ok(data) = std::fs::read(path)
            && let Ok(index) = serde_json::from_slice::<Self>(&data)
        {
            return Some((index, Some(fnv1a_draft_bytes(&data))));
        }
        let bak = Self::bak_path(path);
        let bak_data = std::fs::read(&bak).ok()?;
        let index = serde_json::from_slice::<Self>(&bak_data).ok()?;
        let _ = workspace_state::atomic_write_bytes_durable(path, &bak_data);
        Some((index, Some(fnv1a_draft_bytes(&bak_data))))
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

    fn set_materials(&mut self, owner: &Owner, files: &[AttachmentItem], quotes: &[attachments::CodeQuote]) {
        let value = || Materials { files: files.to_vec(), quotes: quotes.to_vec() };
        let empty = files.is_empty() && quotes.is_empty();
        match owner {
            Owner::Chat(id) => {
                if empty { self.chat_materials.remove(id); } else { self.chat_materials.insert(*id, value()); }
            }
            Owner::New(path) => {
                if empty { self.project_materials.remove(path); } else { self.project_materials.insert(path.clone(), value()); }
            }
        }
    }

    fn restore_materials(&mut self, threads: &mut [ChatThread], composers: &mut Composers) {
        for thread in threads {
            let id = thread.id;
            if let Some(edit) = self.edits.0.remove(&id) {
                if edit.matches(&thread.queued_prompts) {
                    composers.edits.0.insert(id, edit);
                } else {
                    // An older draft file can outlive the corresponding queued row.
                    // Never apply that editing buffer to a different message.
                    self.chats.insert(id.to_string(), edit.original_text);
                    self.chat_materials.insert(id, edit.original);
                }
            }
            if let Some(chips) = self.chat_materials.remove(&id) {
                thread.draft_attachments = chips.files;
                if !chips.quotes.is_empty() {
                    composers.quotes.0.insert(Owner::Chat(id), chips.quotes);
                }
            }
        }
        for (path, chips) in self.project_materials.drain() {
            if !chips.files.is_empty() {
                composers.files.insert(path.clone(), chips.files);
            }
            if !chips.quotes.is_empty() {
                composers.quotes.0.insert(Owner::New(path), chips.quotes);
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

    fn write(
        self,
        path: &Path,
        revision: u64,
        written: &Mutex<DraftWriteState>,
        durable_bak: bool,
    ) -> Result<(), String> {
        let bytes = serde_json::to_vec(&self).map_err(|e| e.to_string())?;
        let hash = fnv1a_draft_bytes(&bytes);
        let mut state = written.lock().unwrap_or_else(|poison| poison.into_inner());
        if revision <= state.revision {
            return Ok(());
        }
        let bak = Self::bak_path(path);
        if state.last_hash == Some(hash) && path.is_file() {
            state.revision = revision;
            if durable_bak && !bak.is_file() {
                let _ = workspace_state::atomic_write_bytes_durable(&bak, &bytes);
                state.last_bak_at = Some(std::time::Instant::now());
            }
            return Ok(());
        }
        // Rotar copia previa válida a `.bak` antes de reemplazar (sin duplicar `fsync` al teclear).
        let need_bak = durable_bak
            || !bak.is_file()
            || state
                .last_bak_at
                .is_none_or(|at| at.elapsed() >= Duration::from_secs(30));
        if need_bak
            && let Ok(prev) = std::fs::read(path)
            && !prev.is_empty()
            && prev != bytes
            && serde_json::from_slice::<serde::de::IgnoredAny>(&prev).is_ok()
        {
            let _ = if durable_bak {
                workspace_state::atomic_write_bytes_durable(&bak, &prev)
            } else {
                workspace_state::atomic_write_bytes(&bak, &prev)
            };
            state.last_bak_at = Some(std::time::Instant::now());
        }
        workspace_state::atomic_write_bytes_durable(path, &bytes)?;
        if !bak.is_file() {
            let _ = workspace_state::atomic_write_bytes(&bak, &bytes);
            state.last_bak_at = Some(std::time::Instant::now());
        }
        state.revision = revision;
        state.last_hash = Some(hash);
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
    pub(super) edits: QueueEdits,
    // Only quote locations and fingerprints are durable.
    pub(super) quotes: QuoteDrafts,
    written: Arc<Mutex<DraftWriteState>>,
    revision: u64,
}

impl Composers {
    fn empty(owner: Owner) -> Self {
        Self {
            owner,
            reload: None,
            projects: BTreeMap::new(),
            pending_rules: BTreeMap::new(),
            files: HashMap::new(),
            edits: QueueEdits::default(),
            quotes: QuoteDrafts::default(),
            written: Default::default(),
            revision: 0,
        }
    }

    pub(super) fn load(
        threads: &mut [ChatThread],
        active: Option<ThreadId>,
        dir: &Path,
        pending: String,
    ) -> Self {
        let owner = Owner::at(active, dir);
        let mut composers = Self::empty(owner.clone());
        composers.projects = if let Some((mut index, initial_hash)) = Index::load_from(&Index::path()) {
            if let Ok(mut w) = composers.written.lock() {
                w.last_hash = initial_hash;
            }
            composers.pending_rules = std::mem::take(&mut index.pending_rules);
            index.restore_materials(threads, &mut composers);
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
        composers
    }

    pub(super) fn take_initial_materials(&mut self, threads: &mut [ChatThread]) -> Materials {
        let files = match &self.owner {
            Owner::Chat(id) => threads.iter_mut().find(|t| t.id == *id)
                .map(|t| std::mem::take(&mut t.draft_attachments)).unwrap_or_default(),
            Owner::New(path) => self.files.remove(path).unwrap_or_default(),
        };
        Materials { files, quotes: self.quotes.0.remove(&self.owner).unwrap_or_default() }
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

    pub(super) fn editing_queue_item(&self) -> Option<(ThreadId, usize)> {
        let Owner::Chat(id) = self.composers.owner else { return None; };
        Some((id, self.composers.edits.get(id)?.index))
    }

    pub(super) fn edit_queue_row(&mut self, id: ThreadId, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_submit_draft() || self.active_thread != Some(id) || self.pending_attachments != 0 {
            return;
        }
        if let Some((_, current)) = self.editing_queue_item() {
            if current != index {
                self.attach_notice = Some(crate::i18n::t("Save or cancel the current edit first.", "Guarda o cancela la edición actual primero.").into());
            }
            self.prompt_input.update(cx, |i, cx| i.focus(window, cx));
            cx.notify();
            return;
        }
        let Some(item) = self.threads.iter().find(|t| t.id == id).and_then(|t| t.queued_prompts.get(index)) else { return; };
        let text = item.text.strip_prefix("[Corrección en vivo del usuario]")
            .map(|s| s.trim().to_owned()).unwrap_or_else(|| item.text.clone());
        let edit = QueueEdit::begin(index, item, self.prompt_input.read(cx).value().to_string(),
            &mut self.attachments, &mut self.code_quotes);
        self.composers.edits.0.insert(id, edit);
        self.show_queue_buffer(text, window, cx);
    }

    fn show_queue_buffer(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.draft_was_empty = text.trim().is_empty();
        self.autocomplete = None;
        self.inline_ghost_suggestion = None;
        self.attach_notice = None;
        self.update_draft_text(text.clone(), cx);
        self.prompt_input.update(cx, |i, cx| {
            i.set_value(text, window, cx);
            i.focus(window, cx);
        });
        self.schedule_draft_write(true, cx);
        cx.notify();
    }

    pub(super) fn finish_queue_edit(&mut self, cancelled: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, _)) = self.editing_queue_item() else { return; };
        if self.pending_attachments != 0 {
            self.attach_notice = Some(crate::i18n::t("Wait until the files are ready.", "Espera a que se preparen los archivos.").into());
            cx.notify();
            return;
        }
        let Some(edit) = self.composers.edits.0.remove(&id) else { return; };
        if cancelled && let Some(t) = self.threads.iter_mut().find(|t| t.id == id)
            && !t.is_running() && !t.queued_prompts.is_empty()
        {
            t.queue_paused = true;
        }
        self.attachments = edit.original.files;
        self.code_quotes = edit.original.quotes;
        self.show_queue_buffer(edit.original_text, window, cx);
        self.save_workspace_snapshot();
    }

    fn draft_index(&self) -> Index {
        let mut index = Index {
            chats: self
                .threads
                .iter()
                .map(|t| (t.id.to_string(), t.draft_text.clone()))
                .collect(),
            projects: self.composers.projects.clone(),
            pending_rules: self.composers.pending_rules.clone(),
            edits: self.composers.edits.clone(),
            ..Default::default()
        };
        for thread in &self.threads {
            let owner = Owner::Chat(thread.id);
            let quotes = self.composers.quotes.0.get(&owner).map(Vec::as_slice).unwrap_or_default();
            index.set_materials(&owner, &thread.draft_attachments, quotes);
        }
        for (path, files) in &self.composers.files {
            index.set_materials(&Owner::New(path.clone()), files, &[]);
        }
        for (owner, quotes) in &self.composers.quotes.0 {
            if let Owner::New(path) = owner {
                index.project_materials.entry(path.clone()).or_default().quotes = quotes.clone();
            }
        }
        if !matches!(self.composers.owner, Owner::Chat(id) if !index.chats.contains_key(&id.to_string())) {
            index.set_materials(&self.composers.owner, &self.attachments, &self.code_quotes);
        }
        index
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
            true,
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
                true,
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
                    .timer(Duration::from_millis(450))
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
                        .spawn(async move { snapshot.write(&Index::path(), rev, &lock, false) })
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

    fn chat_draft_preview<'a>(&self, thread: &'a ChatThread) -> Option<&'a str> {
        if thread.is_trashed() { return None; }
        if !thread.draft_text.trim().is_empty() { return Some(&thread.draft_text); }
        let owner = Owner::Chat(thread.id);
        let live = self.composers.owner == owner;
        if self.composers.edits.get(thread.id).is_some() {
            Some(crate::i18n::t("Editing a queued message", "Editando un mensaje en cola"))
        } else if !thread.draft_attachments.is_empty()
            || self.composers.quotes.0.contains_key(&owner)
            || (live && (!self.attachments.is_empty() || !self.code_quotes.is_empty()))
        {
            Some(crate::i18n::t("Files or code quotes", "Archivos o citas de código"))
        } else { None }
    }

    fn new_chat_drafts(&self) -> impl Iterator<Item = (&PathBuf, &str)> {
        let mut entries: BTreeMap<_, _> = self.composers.projects.iter()
            .map(|(dir, text)| (dir, text.as_str())).collect();
        for (dir, rules) in &self.composers.pending_rules {
            if let Some(rule) = rules.first() {
                entries.entry(dir).or_insert(rule);
            }
        }
        let preview = crate::i18n::t("Files or code quotes", "Archivos o citas de código");
        for (dir, files) in &self.composers.files {
            if !files.is_empty() { entries.entry(dir).or_insert(preview); }
        }
        for owner in self.composers.quotes.0.keys() {
            if let Owner::New(dir) = owner { entries.entry(dir).or_insert(preview); }
        }
        if let Owner::New(dir) = &self.composers.owner
            && (!self.attachments.is_empty() || !self.code_quotes.is_empty())
        {
            entries.entry(dir).or_insert(preview);
        }
        entries.into_iter().filter(|(dir, _)| !self.trashed_projects.iter()
            .any(|p| Path::new(&p.path) == dir.as_path()))
    }

    pub(super) fn draft_count(&self) -> usize {
        self.threads.iter().filter_map(|t| self.chat_draft_preview(t)).count()
            + self.new_chat_drafts().count()
    }

    pub(super) fn render_drafts(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = crate::theme::current_palette();
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let mut rows = Vec::new();
        for th in &self.threads {
            let Some(preview) = self.chat_draft_preview(th) else { continue; };
            let mut title = sidebar_rows::clean_sidebar_thread_title(&th.title, &th.working_dir);
            if th.archived {
                title.push_str(crate::i18n::t(" · Archived", " · Archivado"));
            }
            rows.push((Owner::Chat(th.id), title, &th.working_dir, preview));
        }
        for (dir, text) in self.new_chat_drafts() {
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
                            .rounded(crate::theme::radius::surface())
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
                                    .size(crate::readability::ui_px(15.))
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
                                    .size(crate::readability::ui_px(14.))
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
    fn draft_queue_prepend_and_remove_keep_the_same_target() {
        let id = ThreadId::new();
        let mut thread = ChatThread::blank(id, "test".into(), "A".into(), AgentKind::CodexCli, String::new());
        let mut edits = QueueEdits::default();
        thread.queued_prompts.push(queued("original"));
        let mut files = vec![file("draft")];
        let mut quotes = vec![quote()];
        let edit = QueueEdit::begin(0, &thread.queued_prompts[0], "draft".into(), &mut files, &mut quotes);
        edits.0.insert(id, edit);
        assert_eq!(files, [file("original")]);
        assert!(quotes.is_empty());
        edits.prepend(&mut thread, queued("steer"));
        let edit = edits.get(id).unwrap();
        assert!(edit.matches(&thread.queued_prompts));
        assert_eq!(edit.index, 1);
        assert!(thread.update_queued_draft(edit.index, "corrected".into(), &mut files));
        assert_eq!(thread.queued_prompts[0].text, "steer");
        assert_eq!(thread.queued_prompts[1].text, "corrected");
        assert_eq!(thread.queued_prompts[1].attachments, [file("original")]);
        assert!(!edit.matches(&thread.queued_prompts));
        assert!(!edits.remove_row(&mut thread, 1));
        assert!(edits.remove_row(&mut thread, 0));
        assert_eq!(edits.get(id).unwrap().index, 0);
        let saved = edits.0.remove(&id).unwrap();
        assert_eq!(saved.original_text, "draft");
        assert_eq!(saved.original.files, [file("draft")]);
        assert_eq!(saved.original.quotes, [quote()]);
    }

    fn file(name: &str) -> AttachmentItem {
        AttachmentItem {
            path: name.into(), name: name.into(), is_image: false, size_bytes: 10, compressed: false,
        }
    }

    fn queued(name: &str) -> QueuedPrompt {
        QueuedPrompt {
            text: name.into(), attachments: vec![file(name)], model_kind: AgentKind::CodexCli,
            model_id: "model".into(), model_label: "test".into(), effort: None, routing_reason: None,
        }
    }

    fn quote() -> attachments::CodeQuote {
        attachments::CodeQuote {
            path: "sample.rs".into(), display_path: "sample.rs".into(), start_line: 1, end_line: 1,
            content: "private source".into(), hash: "test".into(), stale: false,
        }
    }

    #[test]
    fn draft_reopen_restores_editor_and_original_or_rejects_replaced_row() {
        let id = ThreadId::new();
        let owner = Owner::Chat(id);
        let project = Owner::New("project".into());
        let mut index = Index::default();
        let edit = QueueEdit::begin(0, &queued("queued"), "original".into(),
            &mut vec![file("original")], &mut vec![quote()]);
        index.edits.0.insert(id, edit);
        index.set(&owner, "in progress".into());
        index.set_materials(&owner, &[file("edited")], &[]);
        index.set_materials(&project, &[file("project")], &[quote()]);
        let encoded = serde_json::to_string(&index).unwrap();
        assert!(!encoded.contains("private source"));
        for (target, expected, attached) in [
            ("queued", "in progress", "edited"), ("changed", "original", "original"),
        ] {
            let mut data: Index = serde_json::from_str(&encoded).unwrap();
            let mut composers = Composers::empty(owner.clone());
            let mut threads = [ChatThread::blank(id, "test".into(), "A".into(), AgentKind::CodexCli, String::new())];
            threads[0].queued_prompts.push(queued(target));
            threads[0].queue_paused = true;
            data.restore_materials(&mut threads, &mut composers);
            composers.projects = data.restore(&mut threads);
            assert!(threads[0].queue_paused);
            assert_eq!(composers.text(&threads), expected);
            assert_eq!(composers.take_initial_materials(&mut threads).files, [file(attached)]);
            assert_eq!(composers.edits.get(id).is_some(), target == "queued");
            if let Some(edit) = composers.edits.get(id) {
                assert_eq!(edit.original_text, "original");
                assert_eq!(edit.original.files, [file("original")]);
                assert_eq!(edit.original.quotes[0].display_path, "sample.rs");
            }
            composers.owner = project.clone();
            let chips = composers.take_initial_materials(&mut threads);
            assert_eq!(chips.files, [file("project")]);
            assert_eq!(chips.quotes[0].hash, "test");
            assert!(chips.quotes[0].content.is_empty());
        }
    }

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
        let bak_path = Index::bak_path(&path);
        let written = Mutex::new(DraftWriteState::default());
        index.write(&path, 2, &written, true).unwrap();
        Index::default().write(&path, 1, &written, true).unwrap();
        let (saved, _) = Index::load_from(&path).unwrap();
        // Verify blackout fallback: zeroing primary `chat_drafts.json` recovers from `.bak`.
        std::fs::write(&path, vec![0u8; 256]).unwrap();
        let (recovered, _) = Index::load_from(&path).expect("must recover drafts from .bak");
        assert_eq!(recovered.chats.get(&threads[0].id.to_string()).map(String::as_str), Some("  👋\ntexto  "));
        // Dedupe test: rewriting identical index content does not touch disk again.
        let mtime_before = std::fs::metadata(&path).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(25));
        let mut index_dup = Index::default();
        index_dup.set(&Owner::Chat(threads[0].id), "  👋\ntexto  ".into());
        index_dup.set(&Owner::Chat(threads[1].id), String::new());
        index_dup.set(&Owner::New("A".into()), "A".into());
        index_dup.write(&path, 3, &written, true).unwrap();
        let mtime_after = std::fs::metadata(&path).unwrap().modified().unwrap();
        assert_eq!(mtime_before, mtime_after, "identical draft index write must skip redundant fsync");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&bak_path);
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
