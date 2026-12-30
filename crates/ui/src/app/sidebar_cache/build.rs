//! Constructor de la lista plana virtualizada del sidebar (ejecutado solo al invalidarse la caché).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::super::sidebar_rows::clean_sidebar_thread_title;
use super::super::{AgentCockpitApp, AgentStatus, ChatThread, ThreadId, is_general_chat_dir};
use super::{
    AttentionDotKind, FOLDER_VISIBLE_LIMIT, RECENT_VISIBLE_LIMIT, SidebarProjection, SidebarRowItem,
};

#[derive(Default)]
struct FolderBucket<'a> {
    threads: Vec<&'a ChatThread>,
    total_in_folder: usize,
    unread_ready: usize,
    any_error: bool,
    any_running: bool,
}

impl AgentCockpitApp {
    pub(super) fn build_sidebar_projection(&self, key: u64, show_projects: bool) -> SidebarProjection {
        let lang = self.ui_language;
        let expanded_visible_projects: HashSet<&Path> = if show_projects {
            self.open_projects
                .iter()
                .filter(|p| self.is_project_folder_visible_expanded(p))
                .map(PathBuf::as_path)
                .collect()
        } else {
            HashSet::new()
        };

        let mut project_folders: Vec<PathBuf> = Vec::new();
        let mut seen_folders: HashSet<&Path> = HashSet::new();
        for p in &self.open_projects {
            if !is_general_chat_dir(p) && self.in_space(p) && seen_folders.insert(p.as_path()) {
                project_folders.push(p.clone());
            }
        }
        if !is_general_chat_dir(&self.working_dir)
            && self.in_space(&self.working_dir)
            && seen_folders.insert(self.working_dir.as_path())
        {
            project_folders.push(self.working_dir.clone());
        }

        let mut pinned_threads: Vec<&ChatThread> = Vec::new();
        let mut recent_threads: Vec<&ChatThread> = Vec::new();
        let mut archived_threads: Vec<&ChatThread> = Vec::new();
        let mut starred_count: usize = self.favorite_images.len();
        let mut trash_count: usize = self.trashed_projects.len();
        let mut has_any_active_visible_chat = false;
        let mut attention_items: Vec<(u8, ThreadId, String, &'static str, AttentionDotKind)> =
            Vec::new();
        let mut folder_buckets: HashMap<&Path, FolderBucket<'_>> = HashMap::new();

        for t in &self.threads {
            if t.is_trashed() {
                trash_count += 1;
                continue;
            }
            if !t.is_assistant_bot && !t.archived && !is_general_chat_dir(&t.working_dir) {
                if self.in_space(&t.working_dir) && seen_folders.insert(t.working_dir.as_path()) {
                    project_folders.push(t.working_dir.clone());
                }
                if show_projects {
                    let bucket = folder_buckets.entry(t.working_dir.as_path()).or_default();
                    bucket.total_in_folder += 1;
                    if !t.pinned {
                        if let Some(ref att) = t.needs_attention {
                            bucket.unread_ready += 1;
                            if att == "Error" {
                                bucket.any_error = true;
                            }
                        }
                        if t.is_running() {
                            bucket.any_running = true;
                        }
                        bucket.threads.push(t);
                    }
                }
            }
            if !self.visible_chat(t) {
                continue;
            }
            starred_count += t.starred_count;
            if t.archived {
                if !t.is_assistant_bot {
                    archived_threads.push(t);
                }
                continue;
            }

            let dismissed_cur = t.attention_dismissed_turns == Some(t.turns.len());
            let last_ai = (!dismissed_cur)
                .then(|| t.turns.iter().rev().find(|turn| !turn.is_user))
                .flatten();
            let is_err = last_ai.is_some_and(|turn| {
                turn.status == AgentStatus::Error || turn.error_text.is_some()
            });
            if !t.is_running() && is_err {
                let title = clean_sidebar_thread_title(&t.title, &t.working_dir);
                attention_items.push((
                    0,
                    t.id,
                    title,
                    crate::i18n::tr(lang, "Error", "Error"),
                    AttentionDotKind::Error,
                ));
            } else if !dismissed_cur
                && let Some(ref attn) = t.needs_attention
            {
                let title = clean_sidebar_thread_title(&t.title, &t.working_dir);
                let lower_attn = attn.to_ascii_lowercase();
                let needs_auth = lower_attn.contains("permis")
                    || lower_attn.contains("aprob")
                    || lower_attn.contains("autoriz");
                let is_paused = lower_attn.contains("unavailable")
                    || lower_attn.contains("no está disponible")
                    || lower_attn.contains("offline")
                    || lower_attn.contains("pausado")
                    || lower_attn.contains("interrump")
                    || lower_attn.contains("corte/reinicio");
                let (prio, tag, kind) = if needs_auth {
                    (
                        1,
                        crate::i18n::tr(lang, "Approve", "Permiso"),
                        AttentionDotKind::Approve,
                    )
                } else if is_paused {
                    (
                        2,
                        crate::i18n::tr(lang, "Paused", "Pausado"),
                        AttentionDotKind::Paused,
                    )
                } else {
                    (
                        2,
                        crate::i18n::tr(lang, "Ready", "Listo"),
                        AttentionDotKind::Ready,
                    )
                };
                attention_items.push((prio, t.id, title, tag, kind));
            }

            if t.is_assistant_bot {
                continue;
            }
            has_any_active_visible_chat = true;
            if t.pinned {
                pinned_threads.push(t);
            } else if !show_projects
                || !expanded_visible_projects.contains(t.working_dir.as_path())
            {
                recent_threads.push(t);
            }
        }
        attention_items.sort_by_key(|x| x.0);

        let todo_pending_count = self.todos.iter().filter(|i| !i.completed).count();
        let can_close_project = project_folders.len() > 1;
        let mut items = Vec::with_capacity(64);

        let push_folder = |items: &mut Vec<SidebarRowItem>, f_ix: usize, folder: &PathBuf| {
            let bucket = folder_buckets.get(folder.as_path());
            let folder_threads: &[&ChatThread] = bucket.map_or(&[], |b| b.threads.as_slice());
            let count = folder_threads.len();
            items.push(SidebarRowItem::ProjectFolderHeader {
                f_ix,
                folder: folder.clone(),
                total_in_folder: bucket.map_or(0, |b| b.total_in_folder),
                unread_ready: bucket.map_or(0, |b| b.unread_ready),
                any_error: bucket.is_some_and(|b| b.any_error),
                any_running: bucket.is_some_and(|b| b.any_running),
                count,
                can_close_project,
            });
            if !self.collapsed_folders.contains(folder) && count > 0 {
                let show_all = self.expanded_folder_all.contains(folder);
                let shown: Vec<ThreadId> = if show_all {
                    folder_threads.iter().map(|t| t.id).collect()
                } else {
                    let mut v: Vec<ThreadId> = folder_threads
                        .iter()
                        .take(FOLDER_VISIBLE_LIMIT)
                        .map(|t| t.id)
                        .collect();
                    if let Some(active_id) = self.active_thread
                        && !v.contains(&active_id)
                        && folder_threads.iter().any(|t| t.id == active_id)
                    {
                        v.push(active_id);
                    }
                    v
                };
                let hidden_count = if show_all {
                    0
                } else {
                    count.saturating_sub(shown.len())
                };
                for thread_id in shown {
                    items.push(SidebarRowItem::ThreadRow {
                        thread_id,
                        section: 1,
                        indent_px: 14.0,
                    });
                }
                if hidden_count > 0 || (show_all && count > FOLDER_VISIBLE_LIMIT) {
                    items.push(SidebarRowItem::FolderToggleAll {
                        f_ix,
                        folder: folder.clone(),
                        count,
                        hidden_count,
                    });
                }
            }
        };

        // Section 0: Attention Inbox
        let pending_approvals = self.pending_approvals.len();
        let attention_total = attention_items.len() + usize::from(pending_approvals > 0);
        if attention_total > 0 {
            items.push(SidebarRowItem::AttentionHeader {
                total: attention_total,
            });
            if pending_approvals > 0 {
                items.push(SidebarRowItem::AttentionPendingApproval {
                    count: pending_approvals,
                });
            }
            for (index, (_prio, thread_id, title, tag, kind)) in
                attention_items.into_iter().take(5).enumerate()
            {
                items.push(SidebarRowItem::AttentionRow {
                    index,
                    thread_id,
                    title,
                    tag,
                    kind,
                });
            }
            items.push(SidebarRowItem::SectionSpacer);
        }

        // Section 1: Pinned
        if !pinned_threads.is_empty() {
            items.push(SidebarRowItem::PinnedHeader);
            for t in pinned_threads {
                items.push(SidebarRowItem::ThreadRow {
                    thread_id: t.id,
                    section: 0,
                    indent_px: 0.0,
                });
            }
            items.push(SidebarRowItem::SectionSpacer);
        }

        // Section 2: Projects
        if show_projects {
            let mut assigned_mask = vec![false; project_folders.len()];
            let mut section_blocks: Vec<(usize, Vec<(usize, PathBuf)>)> = Vec::new();
            for (s_ix, sec) in self.project_sections.iter().enumerate() {
                let mut matched = Vec::new();
                for p_key in &sec.projects {
                    if let Some((f_ix, folder)) = project_folders
                        .iter()
                        .enumerate()
                        .find(|(ix, f)| {
                            !assigned_mask[*ix]
                                && match f.to_str() {
                                    Some(s) => s == p_key.as_str(),
                                    None => f.to_string_lossy() == p_key.as_str(),
                                }
                        })
                    {
                        assigned_mask[f_ix] = true;
                        matched.push((f_ix, folder.clone()));
                    }
                }
                matched.sort_by_key(|(_, folder)| {
                    std::cmp::Reverse(self.pinned_projects.contains(folder))
                });
                if !matched.is_empty() || (sec.projects.is_empty() && self.spaces.active == 0) {
                    section_blocks.push((s_ix, matched));
                }
            }
            let mut pinned_unassigned = Vec::new();
            let mut unassigned_folders = Vec::new();
            for (f_ix, folder) in project_folders.iter().enumerate() {
                if !assigned_mask[f_ix] {
                    if self.pinned_projects.contains(folder) {
                        pinned_unassigned.push((f_ix, folder.clone()));
                    } else {
                        unassigned_folders.push((f_ix, folder.clone()));
                    }
                }
            }
            items.push(SidebarRowItem::ProjectsHeader);
            if self.adding_section {
                items.push(SidebarRowItem::NewSectionForm);
            }
            for (f_ix, folder) in &pinned_unassigned {
                push_folder(&mut items, *f_ix, folder);
            }
            for (s_ix, sec_folders) in &section_blocks {
                let sec = &self.project_sections[*s_ix];
                items.push(SidebarRowItem::ProjectSectionHeader {
                    s_ix: *s_ix,
                    section_id: sec.id.clone(),
                    name: sec.name.clone(),
                    proj_count: sec_folders.len(),
                    collapsed: sec.collapsed,
                });
                if !sec.collapsed {
                    if sec_folders.is_empty() {
                        items.push(SidebarRowItem::ProjectSectionEmpty {
                            s_ix: *s_ix,
                            section_id: sec.id.clone(),
                        });
                    } else {
                        for (f_ix, folder) in sec_folders {
                            push_folder(&mut items, *f_ix, folder);
                        }
                    }
                }
            }
            for (f_ix, folder) in &unassigned_folders {
                push_folder(&mut items, *f_ix, folder);
            }
            items.push(SidebarRowItem::SectionSpacer);
        }

        // Section 3: Recents
        if !recent_threads.is_empty() || has_any_active_visible_chat {
            let total_recents = recent_threads.len();
            let hidden_recents = if self.show_all_recents {
                0
            } else {
                total_recents.saturating_sub(RECENT_VISIBLE_LIMIT)
            };
            let take_n = if self.show_all_recents {
                total_recents
            } else {
                RECENT_VISIBLE_LIMIT
            };
            items.push(SidebarRowItem::RecentsHeader {
                show_projects,
                collapsed: self.recents_collapsed,
            });
            if !self.recents_collapsed {
                for t in recent_threads.into_iter().take(take_n) {
                    items.push(SidebarRowItem::ThreadRow {
                        thread_id: t.id,
                        section: 2,
                        indent_px: 0.0,
                    });
                }
                if total_recents > RECENT_VISIBLE_LIMIT {
                    items.push(SidebarRowItem::RecentsToggleAll {
                        total_recents,
                        hidden_recents,
                    });
                }
            }
            items.push(SidebarRowItem::SectionSpacer);
        }

        // Section 4: More
        items.push(SidebarRowItem::MoreHeader {
            open: self.sidebar_more_open,
        });
        if self.sidebar_more_open {
            items.push(SidebarRowItem::MoreArchivedHeader {
                open: self.sidebar_archived_open,
                archived_count: archived_threads.len(),
            });
            if self.sidebar_archived_open {
                if archived_threads.is_empty() {
                    items.push(SidebarRowItem::ArchivedEmpty);
                } else {
                    for t in archived_threads {
                        items.push(SidebarRowItem::ThreadRow {
                            thread_id: t.id,
                            section: 3,
                            indent_px: 10.0,
                        });
                    }
                }
            }
            items.push(SidebarRowItem::MoreStarredRow { starred_count });
            items.push(SidebarRowItem::MoreTrashRow { trash_count });
        }
        items.push(SidebarRowItem::BottomSpacer);

        SidebarProjection {
            key,
            items,
            todo_pending_count,
        }
    }
}
