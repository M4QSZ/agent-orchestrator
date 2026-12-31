//! Persistencia atómica del espacio de trabajo, borradores por hilo y atajos de atención.
// cockpit-size: Atomic snapshot serialization and draft lifecycle handlers share the same app state transitions.

use std::cell::RefCell;
use std::io::Write;
use std::sync::Arc;

use super::*;

const SNAPSHOT_FNV_OFFSET: u64 = 0xcbf29ce484222325;
const SNAPSHOT_FNV_PRIME: u64 = 0x100000001b3;
const KEEP_FULL_RECENT_TURNS: usize = 4;
const MAX_OLD_THINKING_CHARS: usize = 2_000;
const MAX_OLD_SNIPPET_CHARS: usize = 600;
const MAX_OLD_TOOLS: usize = 20;
// Soportar workspaces con >100 hilos sin expulsiones LRU ni reclonado constante en cada autoguardado.
const MAX_SNAPSHOT_CACHE_THREADS: usize = 192;

struct UiFnvHasher(u64);

impl UiFnvHasher {
    #[inline]
    const fn new() -> Self {
        Self(SNAPSHOT_FNV_OFFSET)
    }

    #[inline]
    fn write_bytes(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(SNAPSHOT_FNV_PRIME);
        }
        self.0 = h;
    }

    #[inline]
    fn mix_u64(&mut self, v: u64) {
        self.write_bytes(&v.to_le_bytes());
    }

    #[inline]
    fn mix_usize(&mut self, v: usize) {
        self.mix_u64(v as u64);
    }

    #[inline]
    fn mix_bool(&mut self, v: bool) {
        self.write_bytes(&[u8::from(v)]);
    }

    #[inline]
    fn mix_str_exact(&mut self, s: &str) {
        self.mix_usize(s.len());
        self.write_bytes(s.as_bytes());
    }

    #[inline]
    fn mix_str_fast(&mut self, s: &str) {
        let b = s.as_bytes();
        self.mix_usize(b.len());
        if b.len() <= 256 {
            self.write_bytes(b);
        } else {
            self.mix_usize(b.as_ptr() as usize);
            let mid = b.len() / 2;
            self.write_bytes(&b[..64]);
            self.write_bytes(&b[mid - 32..mid + 32]);
            self.write_bytes(&b[b.len() - 64..]);
        }
    }

    #[inline]
    fn mix_path_exact(&mut self, p: &Path) {
        let b = p.as_os_str().as_encoded_bytes();
        self.mix_usize(b.len());
        self.write_bytes(b);
    }

    fn mix_task_nodes(&mut self, nodes: &[orchestrator_core::TaskNode]) {
        self.mix_usize(nodes.len());
        for node in nodes {
            self.mix_str_exact(&node.id);
            self.mix_str_exact(&node.title);
            let status_tag = match node.status {
                orchestrator_core::TaskStatus::Pending => 0u8,
                orchestrator_core::TaskStatus::InProgress => 1,
                orchestrator_core::TaskStatus::Completed => 2,
                orchestrator_core::TaskStatus::Blocked => 3,
                orchestrator_core::TaskStatus::Reopened => 4,
            };
            self.write_bytes(&[status_tag]);
            if let Some(label) = node.active_label.as_deref() {
                self.mix_bool(true);
                self.mix_str_exact(label);
            } else {
                self.mix_bool(false);
            }
            self.mix_usize(node.blocked_by.len());
            for b in &node.blocked_by {
                self.mix_str_exact(b);
            }
            self.mix_task_nodes(&node.children);
        }
    }

    fn mix_task_plan(&mut self, plan: Option<&orchestrator_core::TaskPlan>) {
        match plan {
            Some(p) => {
                self.mix_bool(true);
                if let Some(title) = p.title.as_deref() {
                    self.mix_bool(true);
                    self.mix_str_exact(title);
                } else {
                    self.mix_bool(false);
                }
                self.mix_task_nodes(&p.tasks);
            }
            None => self.mix_bool(false),
        }
    }

    #[inline]
    const fn finish(self) -> u64 {
        self.0
    }
}

impl Write for UiFnvHasher {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.write_bytes(buf);
        Ok(buf.len())
    }

    #[inline]
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[inline]
fn agent_kind_tag(kind: AgentKind) -> u8 {
    match kind {
        AgentKind::ClaudeCode => 1,
        AgentKind::CodexCli => 2,
        AgentKind::Antigravity => 3,
        AgentKind::OpenCode => 4,
    }
}

fn turn_fingerprint(tu: &ChatTurn) -> u64 {
    let mut h = UiFnvHasher::new();
    let is_active = tu.status.is_active();
    h.mix_usize(tu.id);
    h.mix_bool(tu.is_user);
    h.mix_bool(is_active);
    h.mix_bool(tu.starred);
    h.write_bytes(&[agent_kind_tag(tu.kind)]);
    h.mix_str_fast(&tu.user_text);
    h.mix_str_fast(&tu.markdown_text);
    h.mix_str_fast(&tu.thinking_text);
    h.mix_str_exact(&tu.model_label);
    h.mix_path_exact(&tu.working_dir);
    h.mix_usize(tu.attachments.len());
    for att in &tu.attachments {
        h.mix_path_exact(&att.path);
        h.mix_str_exact(&att.name);
        h.mix_bool(att.is_image);
        h.mix_u64(att.size_bytes);
        h.mix_bool(att.compressed);
    }
    h.mix_usize(tu.analyzed_files.len());
    for f in &tu.analyzed_files {
        h.mix_str_fast(f);
    }
    h.mix_usize(tu.modified_files.len());
    for mf in &tu.modified_files {
        h.mix_str_fast(&mf.path);
        match mf.snippet.as_deref() {
            Some(s) => {
                h.mix_bool(true);
                h.mix_str_fast(s);
            }
            None => h.mix_bool(false),
        }
    }
    h.mix_usize(tu.tools.len());
    for (name, detail) in &tu.tools {
        h.mix_str_fast(name);
        h.mix_str_fast(detail);
    }
    h.mix_u64(tu.usage.input);
    h.mix_u64(tu.usage.output);
    h.mix_u64(tu.usage.cache);
    h.mix_u64(tu.usage.thinking);
    h.mix_u64(tu.usage.cost.to_bits());
    h.mix_bool(tu.usage.has_cost);
    h.mix_u64(tu.usage.turns as u64);
    match tu.error_text.as_deref() {
        Some(err) => {
            h.mix_bool(true);
            h.mix_str_exact(err);
        }
        None => h.mix_bool(false),
    }
    h.mix_task_plan(tu.task_plan.as_ref());
    h.finish()
}

fn thread_turns_quick_sig(turns: &[ChatTurn]) -> (u64, bool) {
    let mut h = UiFnvHasher::new();
    let mut any_active = false;
    h.mix_usize(turns.len());
    for tu in turns {
        let active = tu.status.is_active();
        if active {
            any_active = true;
        }
        h.mix_usize(tu.id);
        h.mix_bool(tu.is_user);
        h.mix_bool(active);
        h.mix_bool(tu.starred);
        h.mix_usize(tu.user_text.len());
        h.mix_usize(tu.user_text.as_ptr() as usize);
        h.mix_usize(tu.markdown_text.len());
        h.mix_usize(tu.markdown_text.as_ptr() as usize);
        h.mix_usize(tu.thinking_text.len());
        h.mix_usize(tu.tools.len());
        h.mix_usize(tu.modified_files.len());
        h.mix_usize(tu.analyzed_files.len());
        h.mix_usize(tu.attachments.len());
        h.mix_u64(tu.usage.input);
        h.mix_u64(tu.usage.output);
        h.mix_u64(tu.usage.cache);
        h.mix_usize(tu.error_text.as_ref().map_or(usize::MAX, String::len));
        h.mix_usize(tu.task_plan.as_ref().map_or(usize::MAX, |p| p.tasks.len()));
    }
    (h.finish(), any_active)
}

fn thread_turns_fingerprint(turns: &[ChatTurn]) -> (u64, bool) {
    let mut h = UiFnvHasher::new();
    let mut any_active = false;
    h.mix_usize(turns.len());
    for tu in turns {
        if tu.status.is_active() {
            any_active = true;
        }
        h.mix_u64(turn_fingerprint(tu));
    }
    (h.finish(), any_active)
}

fn truncate_to_chars_owned(s: &str, max_chars: usize) -> String {
    if s.len() <= max_chars {
        return s.to_owned();
    }
    if let Some((byte_idx, _)) = s.char_indices().nth(max_chars) {
        let mut out = String::with_capacity(byte_idx + '…'.len_utf8());
        out.push_str(&s[..byte_idx]);
        out.push('…');
        out
    } else {
        s.to_owned()
    }
}

fn convert_chat_turn(
    tu: &ChatTurn,
    compact_old: bool,
    thread_dir: &Path,
    thread_dir_str: &str,
) -> SavedTurn {
    let was_active = tu.status.is_active();
    let apply_compact = compact_old && !was_active;
    let working_dir = if tu.working_dir == thread_dir {
        thread_dir_str.to_owned()
    } else {
        tu.working_dir.display().to_string()
    };
    let thinking_text = if apply_compact {
        truncate_to_chars_owned(&tu.thinking_text, MAX_OLD_THINKING_CHARS)
    } else {
        tu.thinking_text.clone()
    };
    let modified_files = tu
        .modified_files
        .iter()
        .map(|m| SavedModifiedFile {
            path: m.path.clone(),
            snippet: m.snippet.as_deref().map(|s| {
                if apply_compact {
                    truncate_to_chars_owned(s, MAX_OLD_SNIPPET_CHARS)
                } else {
                    s.to_owned()
                }
            }),
        })
        .collect();
    let tools = if apply_compact && tu.tools.len() > MAX_OLD_TOOLS {
        tu.tools[tu.tools.len() - MAX_OLD_TOOLS..].to_vec()
    } else {
        tu.tools.clone()
    };
    SavedTurn {
        id: tu.id,
        is_user: tu.is_user,
        user_text: tu.user_text.clone(),
        attachments: tu.attachments.iter().map(SavedAttachment::from).collect(),
        markdown_text: tu.markdown_text.clone(),
        kind: tu.kind,
        model_label: tu.model_label.clone(),
        working_dir,
        was_active,
        thinking_text,
        analyzed_files: tu.analyzed_files.clone(),
        modified_files,
        tools,
        usage: SavedUsageTotals {
            input: tu.usage.input,
            output: tu.usage.output,
            cache: tu.usage.cache,
            thinking: tu.usage.thinking,
            cost: tu.usage.cost,
            has_cost: tu.usage.has_cost,
            turns: tu.usage.turns,
        },
        error_text: tu.error_text.clone(),
        task_plan: tu.task_plan.clone(),
        starred: tu.starred,
    }
}

struct CachedTurnEntry {
    fp: u64,
    compacted: bool,
    shared: Arc<workspace_state::SharedTurn>,
}

struct CachedThreadTurns {
    full_fp: u64,
    entries: Arc<Vec<CachedTurnEntry>>,
    shared_turns: Arc<Vec<Arc<workspace_state::SharedTurn>>>,
    last_touch: u64,
}

#[derive(Default)]
struct SnapshotCacheState {
    threads: HashMap<ThreadId, CachedThreadTurns>,
    quick_turn_fps: HashMap<ThreadId, (u64, u64)>,
    last_async_ws_fp: Option<u64>,
    last_ack_epoch: u64,
    touch_clock: u64,
}

thread_local! {
    static SNAPSHOT_CACHE: RefCell<SnapshotCacheState> = RefCell::new(SnapshotCacheState::default());
}

fn cached_thread_turns(
    thread: &ChatThread,
    thread_dir_str: &str,
    full_fp: u64,
    any_active: bool,
    touch_seq: u64,
    cache: &mut HashMap<ThreadId, CachedThreadTurns>,
) -> Arc<Vec<Arc<workspace_state::SharedTurn>>> {
    if !any_active
        && let Some(hit) = cache.get_mut(&thread.id)
        && hit.full_fp == full_fp
        && hit.entries.len() == thread.turns.len()
    {
        hit.last_touch = touch_seq;
        return Arc::clone(&hit.shared_turns);
    }

    let prev_entries = cache.get(&thread.id).map(|c| Arc::clone(&c.entries));
    let keep_from = thread.turns.len().saturating_sub(KEEP_FULL_RECENT_TURNS);
    let mut entries = Vec::with_capacity(thread.turns.len());
    let mut shared_turns = Vec::with_capacity(thread.turns.len());

    for (idx, tu) in thread.turns.iter().enumerate() {
        let fp = turn_fingerprint(tu);
        let is_active = tu.status.is_active();
        let compact_old = idx < keep_from && !is_active;
        let shared = if !is_active
            && let Some(prev) = prev_entries.as_deref().and_then(|v| v.get(idx))
            && prev.fp == fp
            && prev.compacted == compact_old
        {
            Arc::clone(&prev.shared)
        } else {
            Arc::new(workspace_state::SharedTurn::new(Arc::new(
                convert_chat_turn(tu, compact_old, &thread.working_dir, thread_dir_str),
            )))
        };
        shared_turns.push(Arc::clone(&shared));
        entries.push(CachedTurnEntry {
            fp,
            compacted: compact_old,
            shared,
        });
    }

    let entries_arc = Arc::new(entries);
    let shared_arc = Arc::new(shared_turns);
    cache.insert(
        thread.id,
        CachedThreadTurns {
            full_fp,
            entries: entries_arc,
            shared_turns: Arc::clone(&shared_arc),
            last_touch: touch_seq,
        },
    );
    shared_arc
}

fn build_uncached_thread_turns(
    thread: &ChatThread,
    thread_dir_str: &str,
) -> Arc<Vec<Arc<workspace_state::SharedTurn>>> {
    let keep_from = thread.turns.len().saturating_sub(KEEP_FULL_RECENT_TURNS);
    let mut shared_turns = Vec::with_capacity(thread.turns.len());
    for (idx, tu) in thread.turns.iter().enumerate() {
        let is_active = tu.status.is_active();
        let compact_old = idx < keep_from && !is_active;
        shared_turns.push(Arc::new(workspace_state::SharedTurn::new(Arc::new(
            convert_chat_turn(tu, compact_old, &thread.working_dir, thread_dir_str),
        ))));
    }
    Arc::new(shared_turns)
}

fn evict_lru_snapshot_cache(
    cache: &mut HashMap<ThreadId, CachedThreadTurns>,
    active_thread: Option<ThreadId>,
    live_ids: &HashSet<ThreadId>,
) {
    cache.retain(|tid, _| live_ids.contains(tid));
    if cache.len() <= MAX_SNAPSHOT_CACHE_THREADS {
        return;
    }
    let mut order: Vec<(ThreadId, u64)> = cache
        .iter()
        .filter(|(tid, _)| Some(**tid) != active_thread)
        .map(|(tid, c)| (*tid, c.last_touch))
        .collect();
    order.sort_by_key(|(_, touch)| *touch);
    let to_drop = cache.len().saturating_sub(MAX_SNAPSHOT_CACHE_THREADS);
    for (tid, _) in order.into_iter().take(to_drop) {
        cache.remove(&tid);
    }
    if cache.capacity() > MAX_SNAPSHOT_CACHE_THREADS * 4 {
        cache.shrink_to(MAX_SNAPSHOT_CACHE_THREADS * 2);
    }
}

fn fingerprint_pending_snapshot(ws_meta: &SavedWorkspaceState, thread_fps: &[u64]) -> u64 {
    let mut h = UiFnvHasher::new();
    let _ = serde_json::to_writer(&mut h, ws_meta);
    for &fp in thread_fps {
        h.mix_u64(fp);
    }
    h.finish()
}

impl AgentCockpitApp {
    pub(crate) fn save_workspace_on_close(&self, cx: &gpui::App) {
        self.save_workspace_on_close_with_bounds(None, cx);
    }

    pub(crate) fn prepare_workspace_snapshot_for_close(
        &self,
        window_bounds: Option<gpui::Bounds<gpui::Pixels>>,
        cx: &gpui::App,
    ) -> orchestrator_runtime::workspace_state::SavedWorkspaceState {
        let live_draft = self.prompt_input.read(cx).value().to_string();
        self.flush_draft_index(&live_draft);
        SNAPSHOT_CACHE.with(|c| {
            c.borrow_mut().last_async_ws_fp = None;
        });
        let mut snap = self.build_workspace_snapshot();
        if let Some(b) = window_bounds {
            let w = b.size.width.as_f32();
            let h = b.size.height.as_f32();
            if w >= 340.0 && h >= 420.0 {
                snap.window_bounds = Some(orchestrator_runtime::workspace_state::SavedWindowBounds {
                    x: b.origin.x.as_f32(),
                    y: b.origin.y.as_f32(),
                    width: w,
                    height: h,
                });
            }
        }
        if let drafts::Owner::Chat(tid) = self.composers.owner {
            let tid_s = tid.to_string();
            if let Some(t) = snap.threads.iter_mut().find(|t| t.id == tid_s) {
                if self.composers.edits.get(tid).is_none() {
                    t.draft_text = live_draft;
                }
            }
        } else {
            snap.new_chat_draft = live_draft;
        }
        snap
    }

    pub(crate) fn save_workspace_on_close_with_bounds(
        &self,
        window_bounds: Option<gpui::Bounds<gpui::Pixels>>,
        cx: &gpui::App,
    ) {
        let snap = self.prepare_workspace_snapshot_for_close(window_bounds, cx);
        let _ = workspace_state::flush_workspace_state_durable(
            snap,
            std::time::Duration::from_millis(1500),
        );
    }

    pub(in crate::app) fn build_app_settings_snapshot(
        &self,
    ) -> orchestrator_runtime::app_settings::AppSettingsSnapshot {
        let model = self.current_model();
        let profile = match self.default_access {
            PermissionProfile::SafeReadOnly => "read_only",
            PermissionProfile::AcceptEdits => "accept_edits",
            PermissionProfile::FullAutoBypass => "full_access",
        };
        orchestrator_runtime::app_settings::AppSettingsSnapshot {
            simple_mode: self.simple_mode,
            simple_fast_mode: self.simple_fast_mode,
            auto_mode: self.automatic_model(),
            coordinator_mode: self.coordinating(),
            auto_include_go: self.auto_include_go,
            game_mode: self.game_mode,
            caveman_mode: self.caveman_mode,
            lean_mcp: self.lean_mcp,
            browser: self.browser,
            pc_control: self.pc_control,
            sidebar_open: self.sidebar_open,
            right_panel_open: self.right_panel_open,
            isolate_next_chat_worktree: self.isolate_next_chat_worktree,
            theme_preset: self.theme_preset.id().to_string(),
            theme_monochrome_accent: self.theme_monochrome_accent,
            theme_high_contrast: self.theme_high_contrast,
            theme_glass: self.theme_glass,
            theme_glass_opacity_pct: crate::theme::clamp_glass_opacity_pct(self.theme_glass_opacity_pct),
            theme_warm_filter: self.theme_warm_filter,
            theme_warm_filter_pct: orchestrator_runtime::app_settings::clamp_warm_filter_pct(self.theme_warm_filter_pct),
            sound_enabled: self.sound_enabled,
            sound_pack: self.sound_pack.id().to_string(),
            sound_volume_pct: orchestrator_runtime::ui_sounds::clamp_volume_pct(self.sound_volume_pct),
            sound_only_unfocused: self.sound_only_unfocused,
            sound_micro_ui: self.sound_micro_ui,
            sound_nav_ui: self.sound_nav_ui,
            sound_pet_sfx: self.sound_pet_sfx,
            ui_language: self.ui_language.code().to_string(),
            permission_profile: profile.to_string(),
            effort: self.current_effort().unwrap_or("auto").to_string(),
            subagent_effort_policy: String::new(),
            model_id: model.id.to_string(),
            model_label: model.label.to_string(),
            active_preset_id: self.active_preset_id.clone(),
            mcp_profile: self.mcp_profile.clone(),
        }
    }

    pub(in crate::app) fn sync_ui_sound_config(&self) {
        orchestrator_runtime::ui_sounds::configure(orchestrator_runtime::ui_sounds::SoundConfig {
            enabled: self.sound_enabled,
            pack: self.sound_pack,
            volume_pct: orchestrator_runtime::ui_sounds::clamp_volume_pct(self.sound_volume_pct),
            only_unfocused: self.sound_only_unfocused,
            micro_ui: self.sound_micro_ui,
            nav_ui: self.sound_nav_ui,
            pet_sfx: self.sound_pet_sfx,
        });
    }

    pub(in crate::app) fn is_codemode_enabled(&self) -> bool {
        match self
            .mcp_profile
            .as_deref()
            .and_then(orchestrator_runtime::app_settings::normalize_mcp_profile)
        {
            None | Some("codemode") => true,
            Some(_) => false,
        }
    }

    pub(in crate::app) fn toggle_codemode(&mut self, cx: &mut Context<Self>) {
        self.mcp_profile = if self.is_codemode_enabled() {
            Some("full".into())
        } else {
            Some("codemode".into())
        };
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn save_workspace_snapshot(&self) {
        self.sync_history_search();
        let (pending, thread_fps, ack_epoch) = self.build_shared_workspace_snapshot(false);
        let ws_fp = fingerprint_pending_snapshot(&pending.ws, &thread_fps);
        let changed = SNAPSHOT_CACHE.with(|c| {
            let mut state = c.borrow_mut();
            let epoch_bumped = state.last_ack_epoch != ack_epoch;
            if epoch_bumped {
                state.last_ack_epoch = ack_epoch;
            }
            if !epoch_bumped && state.last_async_ws_fp == Some(ws_fp) {
                false
            } else {
                state.last_async_ws_fp = Some(ws_fp);
                true
            }
        });
        if !changed {
            return;
        }
        workspace_state::save_shared_workspace_state_async(pending);
    }

    /// Triggers an immediate non-blocking durable flush (`sync_all()` + SQLite `FULL` on
    /// `cockpit-persist`) passing zero-copy `Arc<SharedTurn>` payloads so completed turns survive
    /// sudden power loss without deep-cloning histories or stalling UI frames.
    pub(in crate::app) fn save_workspace_snapshot_durable(&self) {
        self.sync_history_search();
        let (pending, thread_fps, ack_epoch) = self.build_shared_workspace_snapshot(false);
        let ws_fp = fingerprint_pending_snapshot(&pending.ws, &thread_fps);
        SNAPSHOT_CACHE.with(|c| {
            let mut state = c.borrow_mut();
            state.last_ack_epoch = ack_epoch;
            state.last_async_ws_fp = Some(ws_fp);
        });
        workspace_state::save_shared_workspace_state_durable_async(pending);
    }

    pub(super) fn persist_history_edit(&self, id: ThreadId, cx: &mut Context<Self>) {
        self.sync_history_search();
        workspace_state::invalidate_persisted_turn_ack(&id.to_string());
        SNAPSHOT_CACHE.with(|c| {
            let mut state = c.borrow_mut();
            state.threads.remove(&id);
            state.quick_turn_fps.remove(&id);
            state.last_async_ws_fp = None;
        });
        let snap = self.build_workspace_snapshot();
        let result = workspace_state::save_history_edit_async(snap, id.to_string());
        cx.spawn(async move |view, cx| {
            if !matches!(result.recv_async().await, Ok(Ok(()))) {
                let _ = view.update(cx, |this, cx| {
                    this.attach_notice = Some(crate::i18n::t(
                        "Could not save the edited history to disk. Check free space and permissions.",
                        "No se pudo guardar el historial editado. Revisa el espacio y los permisos."
                    ).into());
                    cx.notify();
                });
            }
        }).detach();
    }

    fn sync_history_search(&self) {
        let settings_snap = self.build_app_settings_snapshot();
        {
            static LAST_SETTINGS_HASH: std::sync::OnceLock<std::sync::Mutex<Option<u64>>> =
                std::sync::OnceLock::new();
            let mut h: u64 = 0xcbf29ce484222325;
            if let Ok(bytes) = serde_json::to_vec(&settings_snap) {
                for &b in &bytes {
                    h ^= u64::from(b);
                    h = h.wrapping_mul(0x100000001b3);
                }
            }
            let changed = LAST_SETTINGS_HASH
                .get_or_init(|| std::sync::Mutex::new(None))
                .lock()
                .map(|mut prev| {
                    if *prev == Some(h) {
                        false
                    } else {
                        *prev = Some(h);
                        true
                    }
                })
                .unwrap_or(true);
            if changed {
                workspace_state::save_app_settings_async(settings_snap);
            }
        }
        // Indexa el hilo activo en SQLite FTS5 en segundo plano solo cuando no está en streaming
        // y hubo cambios reales en los turnos (evita reescribir FTS5 cada 12s en disco).
        if let Some(active_id) = self.active_thread
            && let Some(th) = self.threads.iter().find(|t| t.id == active_id)
            && !th.is_running()
        {
            static LAST_FTS_FP: std::sync::OnceLock<std::sync::Mutex<HashMap<String, (usize, usize)>>> =
                std::sync::OnceLock::new();
            let tid_s = th.id.to_string();
            let total_bytes: usize = th
                .turns
                .iter()
                .map(|tu| if tu.is_user { tu.user_text.len() } else { tu.markdown_text.len() })
                .sum();
            let fp = (th.turns.len(), total_bytes);
            let changed = LAST_FTS_FP
                .get_or_init(|| std::sync::Mutex::new(HashMap::new()))
                .lock()
                .map(|mut map| {
                    if map.get(&tid_s) == Some(&fp) {
                        false
                    } else {
                        const MAX_FTS_FP_ENTRIES: usize = 512;
                        if map.len() >= MAX_FTS_FP_ENTRIES && !map.contains_key(&tid_s) {
                            map.clear();
                            map.shrink_to(64);
                        }
                        map.insert(tid_s.clone(), fp);
                        true
                    }
                })
                .unwrap_or(true);
            if changed {
                let title = th.title.clone();
                let proj = th
                    .working_dir
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| th.working_dir.display().to_string());
                let turns: Vec<(usize, String, String)> = th
                    .turns
                    .iter()
                    .enumerate()
                    .map(|(ix, tu)| {
                        let role = if tu.is_user {
                            "Tú".to_string()
                        } else {
                            tu.model_label.clone()
                        };
                        let body = if tu.is_user {
                            tu.user_text.clone()
                        } else {
                            tu.markdown_text.clone()
                        };
                        (ix, role, body)
                    })
                    .collect();
                // Preserve save order so an older indexing job cannot resurrect
                // deleted messages after a newer one finishes.
                type IndexUpdate = (String, String, String, Vec<(usize, String, String)>);
                static INDEX: std::sync::OnceLock<std::sync::mpsc::Sender<IndexUpdate>> = std::sync::OnceLock::new();
                let writer = INDEX.get_or_init(|| {
                    let (sender, receiver) = std::sync::mpsc::channel::<IndexUpdate>();
                    std::thread::spawn(move || {
                        for (id, title, project, turns) in receiver {
                            let _ = orchestrator_runtime::memory_db::sync_thread_turns(&id, &title, &project, &turns);
                        }
                    });
                    sender
                });
                let _ = writer.send((tid_s, title, proj, turns));
            }
        }
    }

    fn build_shared_workspace_snapshot(
        &self,
        force_full: bool,
    ) -> (workspace_state::SharedWorkspaceSnapshot, Vec<u64>, u64) {
        let mut projects: Vec<String> = self
            .open_projects
            .iter()
            .filter(|p| !is_general_chat_dir(p))
            .map(|p| p.display().to_string())
            .collect();
        let active_dir_str = self.working_dir.display().to_string();
        if !is_general_chat_dir(&self.working_dir) && !projects.contains(&active_dir_str) {
            projects.insert(0, active_dir_str.clone());
        }

        let mut saved_threads = Vec::with_capacity(self.threads.len());
        let mut thread_turns = Vec::with_capacity(self.threads.len());
        let mut thread_fps = Vec::with_capacity(self.threads.len());
        let mut ack_epoch = 0u64;

        SNAPSHOT_CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            let mut live_ids: HashSet<ThreadId> = HashSet::with_capacity(self.threads.len());

            workspace_state::with_persisted_turn_acks(|epoch, acked| {
                ack_epoch = epoch;
                for t in &self.threads {
                    live_ids.insert(t.id);
                    let tid_str = t.id.to_string();
                    let working_dir_str = t.working_dir.display().to_string();
                    let (quick_sig, any_active) = thread_turns_quick_sig(&t.turns);
                    let turns_fp = if !any_active
                        && let Some(&(cached_sig, cached_fp)) = cache.quick_turn_fps.get(&t.id)
                        && cached_sig == quick_sig
                    {
                        cached_fp
                    } else {
                        let (fp, _) = thread_turns_fingerprint(&t.turns);
                        if !any_active {
                            cache.quick_turn_fps.insert(t.id, (quick_sig, fp));
                        } else {
                            cache.quick_turn_fps.remove(&t.id);
                        }
                        fp
                    };
                    thread_fps.push(turns_fp);

                    let is_active_thread = Some(t.id) == self.active_thread;
                    let can_omit_turns = !force_full
                        && !any_active
                        && !t.turns.is_empty()
                        && acked.get(&tid_str) == Some(&turns_fp);

                    if can_omit_turns {
                        thread_turns.push(workspace_state::SharedThreadTurns::Unchanged {
                            ui_fp: turns_fp,
                            turn_count: t.turns.len(),
                        });
                    } else {
                        cache.touch_clock = cache.touch_clock.wrapping_add(1);
                        let touch_seq = cache.touch_clock;
                        let should_cache = is_active_thread
                            || any_active
                            || cache.threads.contains_key(&t.id)
                            || cache.threads.len() < MAX_SNAPSHOT_CACHE_THREADS;
                        let turns_arc = if should_cache {
                            cached_thread_turns(
                                t,
                                &working_dir_str,
                                turns_fp,
                                any_active,
                                touch_seq,
                                &mut cache.threads,
                            )
                        } else {
                            build_uncached_thread_turns(t, &working_dir_str)
                        };
                        thread_turns.push(workspace_state::SharedThreadTurns::Provided {
                            ui_fp: turns_fp,
                            turns: turns_arc,
                        });
                    }

                    saved_threads.push(SavedThread {
                        id: tid_str,
                        title: t.title.clone(),
                        working_dir: working_dir_str,
                        last_kind: t.last_kind,
                        last_model_label: t.last_model_label.clone(),
                        model_selection: t.model_selection.clone(),
                        permission_profile: Some(t.permission_profile),
                        cli_sessions: t.cli_sessions.clone(),
                        cli_synced_turns: t.cli_synced_turns,
                        cli_epoch_start: t.cli_epoch_start,
                        cli_epoch_lean: t.cli_epoch_lean,
                        compact_pending: t.compact_pending,
                        draft_text: self
                            .composers
                            .edits
                            .get(t.id)
                            .map(|edit| &edit.original_text)
                            .unwrap_or(&t.draft_text)
                            .clone(),
                        queue_paused: t.queue_paused,
                        auto_resume_at: t.auto_resume_at,
                        auto_resume_prompt: t.auto_resume_prompt.clone(),
                        queued_prompts: t
                            .queued_prompts
                            .iter()
                            .map(|q| SavedQueuedPrompt {
                                text: q.text.clone(),
                                attachments: q
                                    .attachments
                                    .iter()
                                    .map(SavedAttachment::from)
                                    .collect(),
                                model_kind: q.model_kind,
                                model_id: q.model_id.clone(),
                                model_label: q.model_label.clone(),
                                effort: q.effort.map(str::to_owned),
                                routing_reason: q.routing_reason.clone(),
                            })
                            .collect(),
                        usage: SavedUsageTotals {
                            input: t.usage.input,
                            output: t.usage.output,
                            cache: t.usage.cache,
                            thinking: t.usage.thinking,
                            cost: t.usage.cost,
                            has_cost: t.usage.has_cost,
                            turns: t.usage.turns,
                        },
                        pinned: t.pinned,
                        archived: t.archived,
                        archived_at: t.archived_at,
                        trashed_at: t.trashed_at,
                        is_assistant_bot: t.is_assistant_bot,
                        assistant_context: t.assistant_context.clone(),
                        pinned_rules: t.pinned_rules.clone(),
                        pinned_skills: t.pinned_skills.clone(),
                        muted_skills: t.muted_skills.clone(),
                        worktree: t.worktree.clone(),
                        action_plan: t.action_plan.clone(),
                        action_plan_collapsed: t.action_plan_collapsed,
                        persistent_mode: t.persistent_mode,
                        marathon: t.marathon.clone(),
                        compaction_anchor: t.compaction_anchor.clone(),
                        epoch_base_sha: t.epoch_base_sha.clone(),
                        needs_attention: t.needs_attention.clone(),
                        attention_dismissed_turns: t.attention_dismissed_turns,
                        turns: Vec::new(),
                    });
                }
            });

            cache.quick_turn_fps.retain(|tid, _| live_ids.contains(tid));
            evict_lru_snapshot_cache(&mut cache.threads, self.active_thread, &live_ids);
        });

        let ws = SavedWorkspaceState {
            spaces: self.space_snapshot(),
            open_projects: projects,
            project_sections: self.project_sections.clone(),
            active_working_dir: active_dir_str,
            active_thread_id: self.active_thread.map(|id| id.to_string()),
            collapsed_folders: self
                .collapsed_folders
                .iter()
                .map(|p| p.display().to_string())
                .collect(),
            new_chat_draft: self
                .composers
                .projects
                .get(&self.working_dir)
                .cloned()
                .unwrap_or_default(),
            selected_model_ix: self.selected_model_ix,
            new_chat_model: Some(self.new_chat_selection()),
            auto_mode: self.auto_mode && self.coordinator_mode,
            coordinator_mode: self.coordinator_mode,
            auto_include_go: self.auto_include_go,
            simple_mode: self.simple_mode,
            simple_fast_mode: self.simple_fast_mode,
            enter_starts_new_line: self.enter_starts_new_line,
            skip_list_delete_prompt: self.skip_list_delete_prompt,
            theme_preset: self.theme_preset.id().to_string(),
            theme_monochrome_accent: self.theme_monochrome_accent,
            theme_high_contrast: self.theme_high_contrast,
            theme_glass: self.theme_glass,
            theme_glass_opacity_pct: crate::theme::clamp_glass_opacity_pct(self.theme_glass_opacity_pct),
            theme_warm_filter: self.theme_warm_filter,
            theme_warm_filter_pct: orchestrator_runtime::app_settings::clamp_warm_filter_pct(self.theme_warm_filter_pct),
            theme_gpu_blur: self.theme_gpu_blur,
            theme_wallpaper_path: self
                .theme_wallpaper_path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            sound_enabled: self.sound_enabled,
            sound_pack: self.sound_pack.id().to_string(),
            sound_volume_pct: orchestrator_runtime::ui_sounds::clamp_volume_pct(self.sound_volume_pct),
            sound_only_unfocused: self.sound_only_unfocused,
            sound_micro_ui: self.sound_micro_ui,
            sound_nav_ui: self.sound_nav_ui,
            sound_pet_sfx: self.sound_pet_sfx,
            ui_language: self.ui_language.code().to_string(),
            todos: self.todos.clone(),
            trashed_projects: self.trashed_projects.clone(),
            sidebar_width: Some(self.sidebar_width),
            sidebar_open: Some(self.sidebar_open),
            recents_collapsed: self.recents_collapsed,
            sidebar_more_open: self.sidebar_more_open,
            sidebar_archived_open: self.sidebar_archived_open,
            right_panel_open: self.right_panel_open,
            right_panel_width: Some(self.right_panel_width),
            window_bounds: None,
            account_choice: self.account_choice.clone(),
            threads: saved_threads,
        };

        (
            workspace_state::SharedWorkspaceSnapshot { ws, thread_turns },
            thread_fps,
            ack_epoch,
        )
    }

    pub(in crate::app) fn build_workspace_snapshot(&self) -> SavedWorkspaceState {
        let (mut snap, _, _) = self.build_shared_workspace_snapshot(true);
        for (thread, turns) in snap.ws.threads.iter_mut().zip(snap.thread_turns) {
            if let workspace_state::SharedThreadTurns::Provided { turns, .. } = turns {
                thread.turns = match Arc::try_unwrap(turns) {
                    Ok(vec) => vec
                        .into_iter()
                        .map(|st| match Arc::try_unwrap(st) {
                            Ok(st) => Arc::try_unwrap(st.turn).unwrap_or_else(|a| (*a).clone()),
                            Err(st) => (*st.turn).clone(),
                        })
                        .collect(),
                    Err(arc_vec) => arc_vec.iter().map(|st| (*st.turn).clone()).collect(),
                };
            }
        }
        snap.ws
    }

    pub(in crate::app) fn on_prompt_draft_changed(&mut self, cx: &mut Context<Self>) {
        self.on_prompt_draft_changed_in(None, cx);
    }

    pub(in crate::app) fn on_prompt_draft_changed_in(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let (is_empty, may_trigger_ac, mut text_snap, mut cursor_snap) = {
            let input = self.prompt_input.read(cx);
            let text = input.value();
            let cursor = input.cursor();
            let empty = text.is_empty() || text.chars().all(char::is_whitespace);
            let mut ac = self.autocomplete.is_some();
            if !ac && !empty {
                let mut byte_end = cursor.min(text.len());
                while byte_end > 0 && !text.is_char_boundary(byte_end) {
                    byte_end -= 1;
                }
                let before = &text[..byte_end];
                let mut token_first: Option<char> = None;
                for (steps, ch) in before.chars().rev().enumerate() {
                    if steps >= 96 || ch.is_whitespace() {
                        break;
                    }
                    token_first = Some(ch);
                }
                ac = matches!(token_first, Some('@' | '/'));
            }
            (empty, ac, text.to_string(), cursor)
        };

        let was_empty = self.draft_was_empty;
        self.draft_was_empty = is_empty;

        let ac_notified = if may_trigger_ac {
            self.refresh_autocomplete(cx)
        } else {
            false
        };
        // Skip inline ghost computation on huge pasted text (>2 KB) to guarantee zero UI freezes.
        // Flicker-free prefix trimming: when the newly typed text extends the previous prompt and
        // matches the start of the active ghost suggestion, immediately advance/trim the ghost
        // suffix instead of clearing to None before recomputing — EXCEPT when the active ghost came
        // from Stage (f) 2-char curated fallback and the user crossed >=3 chars (unlocking higher tiers).
        let prev_autocorrect = self.last_autocorrect.clone();
        if !is_empty && !may_trigger_ac {
            if let Some(window) = window {
                let prev_snapshot = self.last_ghost_text.clone();
                if let Some((corrected, next_cursor)) = self.try_apply_gboard_autocorrect(
                    &prev_snapshot,
                    &text_snap,
                    cursor_snap,
                    window,
                    cx,
                ) {
                    text_snap = corrected;
                    cursor_snap = next_cursor;
                }
            }
        } else {
            self.last_autocorrect = None;
        }
        let trimmed_draft = text_snap.trim_start();
        if let Some(dismissed) = self.dismissed_ghost_prefix.as_deref() {
            let tail_after = trimmed_draft.strip_prefix(dismissed);
            // Keep suppression active across the current word/clause after `Esc`, clearing only
            // when the user backspaces past it or advances past a new whitespace word boundary.
            if tail_after.is_none()
                || tail_after.is_some_and(|rest| rest.chars().any(char::is_whitespace))
            {
                self.dismissed_ghost_prefix = None;
            }
        }
        let suppressed_by_esc = self
            .dismissed_ghost_prefix
            .as_deref()
            .is_some_and(|d| trimmed_draft.starts_with(d));
        let (next_ghost, next_tier) = if self.autocomplete.is_some() {
            (self.inline_ghost_suggestion.clone(), None)
        } else if !is_empty && !suppressed_by_esc && text_snap.len() <= 2_048 {
            let added_tail = text_snap.strip_prefix(&self.last_ghost_text);
            let added_whitespace = added_tail
                .is_some_and(|added| !added.is_empty() && added.chars().any(char::is_whitespace));
            let added_clause_boundary = added_tail.is_some_and(|added| {
                added
                    .chars()
                    .any(|c| matches!(c, '\n' | '.' | ',' | ';' | '!' | '?'))
            });
            if added_whitespace
                || added_clause_boundary
                || text_snap.len() < self.last_ghost_text.len()
            {
                self.ghost_reject_recorded_for_word = false;
            }
            if added_whitespace || added_clause_boundary {
                self.autocomplete_usage
                    .recover_fatigue_on_boundary(added_clause_boundary);
            }
            let should_recompute_upgrade = added_whitespace || self.inline_ghost_from_curated;
            if !should_recompute_upgrade
                && let Some(current_ghost) = self.inline_ghost_suggestion.as_deref()
                && let Some(trimmed_rest) = crate::app::thread_manage::advance_inline_ghost_on_typing(
                    &self.last_ghost_text,
                    &text_snap,
                    cursor_snap,
                    current_ghost,
                )
            {
                if trimmed_rest.is_empty() {
                    self.compute_inline_ghost_suggestion_detailed(&text_snap, cursor_snap)
                } else {
                    (Some(trimmed_rest), self.inline_ghost_tier)
                }
            } else {
                // Record at most 1 implicit reject per word (accent/case-insensitive) so normal
                // typing of an unpredicted word never starves non-curated tiers.
                if !self.ghost_reject_recorded_for_word
                    && let Some(prev_ghost) = self.inline_ghost_suggestion.as_deref()
                    && !self.last_ghost_text.is_empty()
                    && let Some(added) = added_tail
                    && added.chars().any(|c| !c.is_whitespace())
                {
                    let added_fold =
                        orchestrator_runtime::autocomplete_usage::fold_spanish(added);
                    let ghost_fold =
                        orchestrator_runtime::autocomplete_usage::fold_spanish(prev_ghost);
                    if !added_fold.is_empty() && !ghost_fold.starts_with(&added_fold) {
                        let prev_line = self
                            .last_ghost_text
                            .rsplit('\n')
                            .next()
                            .unwrap_or(&self.last_ghost_text)
                            .trim_start();
                        self.autocomplete_usage.record_implicit_reject_with_tier(
                            prev_line,
                            prev_ghost,
                            self.inline_ghost_tier,
                        );
                        self.ghost_reject_recorded_for_word = true;
                    }
                }
                self.compute_inline_ghost_suggestion_detailed(&text_snap, cursor_snap)
            }
        } else {
            self.ghost_reject_recorded_for_word = false;
            (None, None)
        };
        self.last_ghost_text = text_snap.clone();
        self.last_ghost_cursor = cursor_snap;
        self.inline_ghost_tier = next_tier;
        self.inline_ghost_from_curated =
            next_tier.is_some_and(orchestrator_runtime::predictive::SuggestionTier::is_curated);
        let ghost_changed = self.inline_ghost_suggestion != next_ghost;
        if ghost_changed {
            self.inline_ghost_suggestion = next_ghost;
        }
        let autocorrect_changed = self.last_autocorrect != prev_autocorrect;
        if !ac_notified && (ghost_changed || autocorrect_changed || was_empty != is_empty) {
            // Always notify when empty <-> non-empty changes so the unified Voice/Send
            // action button and the prompt structurer button update in every chat.
            cx.notify();
        }

        self.update_draft_text(text_snap, cx);
    }

    pub(in crate::app) fn ensure_project_open(&mut self, dir: &Path) {
        if is_general_chat_dir(dir) {
            return;
        }
        let p = dir.to_path_buf();
        if !self.open_projects.contains(&p) {
            if !self.spaces.projects.contains_key(p.to_string_lossy().as_ref()) {
                self.spaces.assign(&p, self.spaces.active);
            }
            self.open_projects.push(p);
        }
    }

    pub(in crate::app) fn close_project(&mut self, dir: &Path, cx: &mut Context<Self>) {
        if self.open_projects.len() <= 1 {
            return;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let dir_str = dir.display().to_string();
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| dir_str.clone());
        let mut prev_section_id = None;
        for sec in &mut self.project_sections {
            if sec.projects.iter().any(|p| p == &dir_str) {
                prev_section_id = Some(sec.id.clone());
                sec.projects.retain(|p| p != &dir_str);
            }
        }
        self.trashed_projects.retain(|p| p.path != dir_str);
        self.trashed_projects.insert(
            0,
            orchestrator_runtime::workspace_state::TrashedProject {
                path: dir_str,
                name,
                section_id: prev_section_id,
                trashed_at: now,
            },
        );
        // Use the same stop and pause path as individual chat removal.
        let ids: Vec<_> = self.threads.iter()
            .filter(|t| !t.is_assistant_bot && !t.is_trashed() && t.working_dir == dir)
            .map(|t| t.id)
            .collect();
        for id in ids {
            self.trash_thread_without_snapshot(id);
        }
        self.sync_tray_attention_badge();
        self.open_projects.retain(|p| p != dir);
        self.collapsed_folders.remove(dir);
        if self.working_dir == dir
            && let Some(next_dir) = self.open_projects.iter().find(|d| self.in_space(d)).cloned()
        {
            self.working_dir = next_dir;
            self.refresh_workspace_entries(cx);
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn store_current_draft_before_switch(&mut self, cx: &mut Context<Self>) {
        self.update_draft_text(self.prompt_input.read(cx).value().to_string(), cx);
        let files = std::mem::take(&mut self.attachments);
        match &self.composers.owner {
            drafts::Owner::Chat(id) => {
                if let Some(thread) = self.threads.iter_mut().find(|t| t.id == *id) {
                    thread.draft_attachments = files;
                }
            }
            drafts::Owner::New(dir) => {
                self.composers.files.insert(dir.clone(), files);
            }
        }
    }

    pub(in crate::app) fn restore_draft_into_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let owner = self.rule_owner();
        if self.composers.owner != owner {
            self.attach_notice = None;
        }
        self.composers.quotes.switch(&self.composers.owner, &owner, &mut self.code_quotes);
        self.composers.owner = owner;
        let target = self.composers.text(&self.threads).to_owned();
        self.attachments = match &self.composers.owner {
            drafts::Owner::Chat(id) => self.threads.iter_mut().find(|t| t.id == *id)
                .map(|t| std::mem::take(&mut t.draft_attachments)).unwrap_or_default(),
            drafts::Owner::New(dir) => self.composers.files.remove(dir).unwrap_or_default(),
        };
        if self.project_hub_dir.is_some() {
            self.project_hub_prompt_input.update(cx, |i, cx| i.set_value(&target, window, cx));
        }
        self.clear_composer_ephemeral_overlays();
        self.draft_was_empty = target.trim().is_empty();
        self.prompt_input.update(cx, |i, cx| {
            i.set_value(&target, window, cx);
        });
        self.sync_live_voice_context(cx);
    }

    pub(in crate::app) fn sync_tray_attention_badge(&self) {
        let count = self.threads.iter().filter(|t| t.needs_attention.is_some()).count();
        crate::tray::set_attention_badge(count);
    }

    pub(in crate::app) fn jump_next_attention_thread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let attention_ids: Vec<ThreadId> = self
            .threads
            .iter()
            .filter(|t| self.visible_chat(t) && !t.is_trashed() && t.needs_attention.is_some())
            .map(|t| t.id)
            .collect();
        if let Some(next_id) = attention_ids.first().copied() {
            self.switch_to_thread(next_id, window, cx);
        }
    }

    pub(in crate::app) fn jump_thread_by_shortcut(
        &mut self,
        one_based: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(tid) = self.threads.iter().filter(|t| self.visible_chat(t) && !t.is_trashed()).nth(one_based.saturating_sub(1)).map(|t|t.id) {
            self.switch_to_thread(tid, window, cx);
        }
    }

}

#[cfg(test)]
mod persistence_snapshot_tests {
    use super::*;

    fn sample_chat_turn(id: usize, active: bool, oversized: bool) -> ChatTurn {
        ChatTurn {
            id,
            is_user: id % 2 == 1,
            user_text: if id % 2 == 1 {
                format!("user prompt {id}")
            } else {
                String::new()
            },
            attachments: Vec::new(),
            kind: AgentKind::Antigravity,
            model_label: "Gemini 4 Neon".into(),
            working_dir: PathBuf::from("C:/repo"),
            status: if active {
                AgentStatus::Thinking
            } else {
                AgentStatus::Completed
            },
            status_reason: None,
            thinking_text: if oversized {
                "x".repeat(3_500)
            } else {
                "short".into()
            },
            show_thinking: false,
            analyzed_files: vec!["src/lib.rs".into()],
            show_analyzed: false,
            modified_files: vec![ModifiedFileEntry {
                path: "src/lib.rs".into(),
                snippet: Some(if oversized {
                    "y".repeat(1_100)
                } else {
                    "+line".into()
                }),
            }],
            show_diffs: false,
            markdown_text: format!("markdown reply {id} {}", "z".repeat(320)),
            frozen_markdown: None,
            markdown_state: None,
            ansi_parser: None,
            ansi_lines: Vec::new(),
            show_raw: false,
            tools: if oversized {
                (0..30).map(|i| (format!("t{i}"), "ok".into())).collect()
            } else {
                vec![("fs_read".into(), "ok".into())]
            },
            process_logs: Vec::new(),
            show_tools: false,
            usage: UsageTotals {
                input: 100,
                output: 50,
                cache: 20,
                thinking: 5,
                cost: 0.0,
                has_cost: false,
                turns: 1,
            },
            error_text: None,
            cached_image_paths: Vec::new(),
            task_plan: None,
            show_tasks: false,
            compacted_note: None,
            starred: false,
        }
    }

    #[test]
    fn turn_cache_reuses_unchanged_arcs_and_precompacts_old_turns() {
        let mut thread = ChatThread::blank(
            ThreadId::new(),
            "Cached".into(),
            PathBuf::from("C:/repo"),
            AgentKind::Antigravity,
            "Gemini 4 Neon".into(),
        );
        thread.turns = (1..=6).map(|i| sample_chat_turn(i, false, i <= 2)).collect();
        let mut cache: HashMap<ThreadId, CachedThreadTurns> = HashMap::new();

        let (fp1, active1) = thread_turns_fingerprint(&thread.turns);
        let entries1 = cached_thread_turns(&thread, "C:/repo", fp1, active1, 1, &mut cache);
        let (fp2, active2) = thread_turns_fingerprint(&thread.turns);
        let entries2 = cached_thread_turns(&thread, "C:/repo", fp2, active2, 2, &mut cache);
        assert_eq!(fp1, fp2);
        assert!(
            Arc::ptr_eq(&entries1, &entries2),
            "unchanged closed thread must reuse cached Arc<Vec<Arc<SharedTurn>>> without cloning"
        );
        assert!(entries1[0].turn.thinking_text.chars().count() <= MAX_OLD_THINKING_CHARS + 1);
        assert!(
            entries1[0].turn.modified_files[0]
                .snippet
                .as_ref()
                .unwrap()
                .chars()
                .count()
                <= MAX_OLD_SNIPPET_CHARS + 1
        );
        assert_eq!(entries1[0].turn.tools.len(), MAX_OLD_TOOLS);

        // Appending an active streaming turn reuses all unchanged closed prefix turns (and their cached hashes).
        thread.turns.push(sample_chat_turn(7, true, false));
        let (fp3, active3) = thread_turns_fingerprint(&thread.turns);
        let entries3 = cached_thread_turns(&thread, "C:/repo", fp3, active3, 3, &mut cache);
        assert_ne!(fp3, fp1);
        assert_eq!(entries3.len(), 7);
        assert!(
            Arc::ptr_eq(&entries1[0], &entries3[0]),
            "unchanged old closed turn must reuse cached Arc<SharedTurn>"
        );
        assert!(entries3[6].turn.was_active);

        // Starring a closed turn invalidates its fingerprint cleanly.
        thread.turns[6].status = AgentStatus::Completed;
        let (fp4, active4) = thread_turns_fingerprint(&thread.turns);
        let _ = cached_thread_turns(&thread, "C:/repo", fp4, active4, 4, &mut cache);
        thread.turns[1].starred = true;
        let (fp5, active5) = thread_turns_fingerprint(&thread.turns);
        let entries5 = cached_thread_turns(&thread, "C:/repo", fp5, active5, 5, &mut cache);
        assert_ne!(fp4, fp5);
        assert!(entries5[1].turn.starred);
    }

    #[test]
    fn snapshot_cache_evicts_oldest_dormant_threads_and_keeps_active_thread() {
        let mut cache: HashMap<ThreadId, CachedThreadTurns> = HashMap::new();
        let mut live_ids = HashSet::new();
        let active_id = ThreadId::new();
        live_ids.insert(active_id);
        let mut active_thread = ChatThread::blank(
            active_id,
            "Active".into(),
            PathBuf::from("C:/repo"),
            AgentKind::Antigravity,
            "Gemini 4 Neon".into(),
        );
        active_thread.turns = vec![sample_chat_turn(1, false, false)];
        let (afp, aact) = thread_turns_fingerprint(&active_thread.turns);
        // Active thread has the OLDEST touch timestamp (1), yet must never be evicted.
        let _ = cached_thread_turns(&active_thread, "C:/repo", afp, aact, 1, &mut cache);

        let mut newest_id = active_id;
        let mut oldest_dormant_id = active_id;
        for i in 2..=(MAX_SNAPSHOT_CACHE_THREADS as u64 + 12) {
            let tid = ThreadId::new();
            if i == 2 {
                oldest_dormant_id = tid;
            }
            newest_id = tid;
            live_ids.insert(tid);
            let mut th = ChatThread::blank(
                tid,
                format!("T{i}"),
                PathBuf::from("C:/repo"),
                AgentKind::Antigravity,
                "Gemini 4 Neon".into(),
            );
            th.turns = vec![sample_chat_turn(1, false, false)];
            let (fp, act) = thread_turns_fingerprint(&th.turns);
            let _ = cached_thread_turns(&th, "C:/repo", fp, act, i, &mut cache);
        }
        assert!(cache.len() > MAX_SNAPSHOT_CACHE_THREADS);
        evict_lru_snapshot_cache(&mut cache, Some(active_id), &live_ids);
        assert_eq!(cache.len(), MAX_SNAPSHOT_CACHE_THREADS);
        assert!(cache.contains_key(&active_id), "active thread must stay cached");
        assert!(cache.contains_key(&newest_id), "most recently touched thread must stay cached");
        assert!(!cache.contains_key(&oldest_dormant_id), "oldest dormant thread must be evicted");
    }
}
