//! Caché de proyección y estado virtualizado (`gpui::ListState`) para la barra lateral.

mod attention;
mod build;
mod render;
mod render_more;

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{ListAlignment, ListState, px};

use super::{AgentCockpitApp, AgentStatus, ThreadId};

pub(super) const RECENT_VISIBLE_LIMIT: usize = 8;
pub(super) const FOLDER_VISIBLE_LIMIT: usize = 7;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AttentionDotKind {
    Error,
    Approve,
    Paused,
    Ready,
}

#[derive(Clone)]
pub(super) enum SidebarRowItem {
    SectionSpacer,
    AttentionHeader {
        total: usize,
    },
    AttentionPendingApproval {
        count: usize,
    },
    AttentionRow {
        index: usize,
        thread_id: ThreadId,
        title: String,
        tag: &'static str,
        kind: AttentionDotKind,
    },
    PinnedHeader,
    ThreadRow {
        thread_id: ThreadId,
        section: usize,
        indent_px: f32,
    },
    ProjectsHeader,
    NewSectionForm,
    ProjectSectionHeader {
        s_ix: usize,
        section_id: String,
        name: String,
        proj_count: usize,
        collapsed: bool,
    },
    ProjectSectionEmpty {
        s_ix: usize,
        section_id: String,
    },
    ProjectFolderHeader {
        f_ix: usize,
        folder: PathBuf,
        total_in_folder: usize,
        unread_ready: usize,
        any_error: bool,
        any_running: bool,
        count: usize,
        can_close_project: bool,
    },
    FolderToggleAll {
        f_ix: usize,
        folder: PathBuf,
        count: usize,
        hidden_count: usize,
    },
    RecentsHeader {
        show_projects: bool,
        collapsed: bool,
    },
    RecentsToggleAll {
        total_recents: usize,
        hidden_recents: usize,
    },
    MoreHeader {
        open: bool,
    },
    MoreArchivedHeader {
        open: bool,
        archived_count: usize,
    },
    ArchivedEmpty,
    MoreStarredRow {
        starred_count: usize,
    },
    MoreTrashRow {
        trash_count: usize,
    },
    BottomSpacer,
}

pub(super) struct SidebarProjection {
    pub(super) key: u64,
    pub(super) items: Vec<SidebarRowItem>,
    pub(super) todo_pending_count: usize,
}

pub(in crate::app) struct SidebarProjectionCache {
    cached: RefCell<Option<Arc<SidebarProjection>>>,
    pub(super) list_state: ListState,
    list_len: Cell<usize>,
}

impl SidebarProjectionCache {
    pub(in crate::app) fn new() -> Self {
        Self {
            cached: RefCell::new(None),
            list_state: ListState::new(0, ListAlignment::Top, px(220.)),
            list_len: Cell::new(0),
        }
    }

    pub(super) fn sync_list_len(&self, next_len: usize) {
        let prev = self.list_len.get();
        let cur_count = self.list_state.item_count();
        if prev == next_len && cur_count == next_len {
            return;
        }
        let top = self.list_state.logical_scroll_top();
        if cur_count == 0 {
            self.list_state.reset_with_uniform_height(
                next_len,
                crate::readability::ui_px(super::sidebar::ROW_H),
            );
        } else {
            self.list_state.splice(0..cur_count, next_len);
            if next_len > 0 && top.item_ix > 0 {
                let clamped = gpui::ListOffset {
                    item_ix: top.item_ix.min(next_len.saturating_sub(1)),
                    offset_in_item: top.offset_in_item,
                };
                self.list_state.scroll_to(clamped);
            }
        }
        self.list_len.set(next_len);
    }
}

fn hash_set_unordered<T: Hash>(set: &HashSet<T>, out: &mut DefaultHasher) {
    let mut acc = 0u64;
    for item in set {
        let mut ih = DefaultHasher::new();
        item.hash(&mut ih);
        acc = acc.wrapping_add(ih.finish());
    }
    set.len().hash(out);
    acc.hash(out);
}

impl AgentCockpitApp {
    fn sidebar_projection_digest(&self, show_projects: bool) -> u64 {
        let mut h = DefaultHasher::new();
        show_projects.hash(&mut h);
        std::mem::discriminant(&self.ui_language).hash(&mut h);
        self.spaces.active.hash(&mut h);
        self.active_thread.hash(&mut h);
        self.working_dir.hash(&mut h);
        self.open_projects.hash(&mut h);
        hash_set_unordered(&self.collapsed_folders, &mut h);
        hash_set_unordered(&self.expanded_folder_all, &mut h);
        hash_set_unordered(&self.pinned_projects, &mut h);
        self.project_sections.len().hash(&mut h);
        for sec in &self.project_sections {
            sec.id.hash(&mut h);
            sec.name.hash(&mut h);
            sec.collapsed.hash(&mut h);
            sec.projects.hash(&mut h);
        }
        self.pending_approvals.len().hash(&mut h);
        self.favorite_images.len().hash(&mut h);
        self.trashed_projects.len().hash(&mut h);
        self.show_all_recents.hash(&mut h);
        self.recents_collapsed.hash(&mut h);
        self.sidebar_more_open.hash(&mut h);
        self.sidebar_archived_open.hash(&mut h);
        self.adding_section.hash(&mut h);
        self.todos.len().hash(&mut h);
        for todo in &self.todos {
            todo.completed.hash(&mut h);
        }
        self.threads.len().hash(&mut h);
        for t in &self.threads {
            t.id.hash(&mut h);
            t.archived.hash(&mut h);
            t.is_trashed().hash(&mut h);
            t.pinned.hash(&mut h);
            t.is_assistant_bot.hash(&mut h);
            t.is_running().hash(&mut h);
            t.needs_attention.hash(&mut h);
            t.attention_dismissed_turns.hash(&mut h);
            t.turns.len().hash(&mut h);
            t.starred_count.hash(&mut h);
            t.working_dir.hash(&mut h);
            t.title.hash(&mut h);
            let last_ai_err = t
                .turns
                .iter()
                .rev()
                .find(|turn| !turn.is_user)
                .is_some_and(|turn| {
                    turn.status == AgentStatus::Error || turn.error_text.is_some()
                });
            last_ai_err.hash(&mut h);
        }
        h.finish()
    }

    /// Devuelve la proyección plana y cacheada del sidebar, sincronizando el `ListState` virtualizado.
    pub(super) fn sidebar_projection(&self) -> Arc<SidebarProjection> {
        let show_projects = self.space_display().timeline_and_projects;
        let key = self.sidebar_projection_digest(show_projects);
        if let Some(hit) = self
            .sidebar_cache
            .cached
            .borrow()
            .as_ref()
            .filter(|p| p.key == key)
        {
            self.sidebar_cache.sync_list_len(hit.items.len());
            return Arc::clone(hit);
        }

        let proj = Arc::new(self.build_sidebar_projection(key, show_projects));
        self.sidebar_cache.sync_list_len(proj.items.len());
        *self.sidebar_cache.cached.borrow_mut() = Some(Arc::clone(&proj));
        proj
    }
}
