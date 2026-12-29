use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn rebuild_workspace_entity_index(&mut self) {
        use orchestrator_runtime::predictive::{EntityKind, MentionEntity, WorkspaceEntityIndex};

        let mut raw: Vec<MentionEntity> = Vec::new();
        let now_secs = orchestrator_runtime::autocomplete_usage::now_unix_secs();

        // 1. Open projects
        for proj in &self.open_projects {
            if is_general_chat_dir(proj) {
                continue;
            }
            let path_s = proj.to_string_lossy().to_string();
            let folder = short_file_label(&path_s);
            if folder.is_empty() {
                continue;
            }
            let boost = if self.pinned_projects.contains(proj) { 48 } else { 36 };
            raw.push(MentionEntity {
                kind: EntityKind::Project,
                id: folder.clone(),
                label: folder,
                detail: compact_display_dir(&path_s),
                path_or_ref: path_s,
                aliases: Vec::new(),
                boost,
            });
        }

        // 2. Nested repos
        for repo in &self.nested_repos {
            let full_s = repo.to_string_lossy().to_string();
            let folder = short_file_label(&full_s);
            if folder.is_empty() {
                continue;
            }
            let rel_path = repo
                .strip_prefix(&self.working_dir)
                .ok()
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| folder.clone());
            let mut aliases = Vec::new();
            if !rel_path.eq_ignore_ascii_case(&folder) {
                aliases.push(rel_path.clone());
            }
            raw.push(MentionEntity {
                kind: EntityKind::Repo,
                id: folder,
                label: rel_path,
                detail: "repo".to_string(),
                path_or_ref: full_s,
                aliases,
                boost: 42,
            });
        }

        // 3. Workspace crates / packages
        raw.extend(self.workspace_crates.iter().cloned());

        // 4. Skills
        for s in &self.skills {
            if s.name.trim().is_empty() {
                continue;
            }
            let slash_bonus = self.autocomplete_usage.slash_bonus(&s.name, now_secs).clamp(0, 30);
            raw.push(MentionEntity {
                kind: EntityKind::Skill,
                id: s.name.clone(),
                label: s.name.clone(),
                detail: s.description.clone(),
                path_or_ref: s.path.to_string_lossy().to_string(),
                aliases: s.triggers.clone(),
                boost: 28 + slash_bonus,
            });
        }

        // 5. Git branches
        for b in &self.git_publish_branches {
            let trimmed = b.trim();
            if trimmed.is_empty() {
                continue;
            }
            raw.push(MentionEntity {
                kind: EntityKind::Branch,
                id: trimmed.to_string(),
                label: trimmed.to_string(),
                detail: "git branch".to_string(),
                path_or_ref: trimmed.to_string(),
                aliases: Vec::new(),
                boost: 24,
            });
        }
        let cur_branch = self.git_publish_branch.trim();
        if !cur_branch.is_empty()
            && !self
                .git_publish_branches
                .iter()
                .any(|b| b.trim().eq_ignore_ascii_case(cur_branch))
        {
            raw.push(MentionEntity {
                kind: EntityKind::Branch,
                id: cur_branch.to_string(),
                label: cur_branch.to_string(),
                detail: "git branch".to_string(),
                path_or_ref: cur_branch.to_string(),
                aliases: Vec::new(),
                boost: 26,
            });
        }

        // 6. MCP Bridges (catalog + custom)
        for b in bridges::CATALOG {
            let mut aliases = Vec::new();
            if !b.name.eq_ignore_ascii_case(b.id) {
                aliases.push(b.name.to_string());
            }
            raw.push(MentionEntity {
                kind: EntityKind::Bridge,
                id: b.id.to_string(),
                label: b.name.to_string(),
                detail: format!("{} · {}", b.category, b.command),
                path_or_ref: b.id.to_string(),
                aliases,
                boost: 22,
            });
        }
        for cb in &self.custom_bridges {
            if cb.id.trim().is_empty() {
                continue;
            }
            let mut aliases = Vec::new();
            if !cb.name.is_empty() && !cb.name.eq_ignore_ascii_case(&cb.id) {
                aliases.push(cb.name.clone());
            }
            let detail = if !cb.description.trim().is_empty() {
                cb.description.clone()
            } else {
                cb.command_or_url.clone()
            };
            raw.push(MentionEntity {
                kind: EntityKind::Bridge,
                id: cb.id.clone(),
                label: if cb.name.is_empty() { cb.id.clone() } else { cb.name.clone() },
                detail,
                path_or_ref: cb.id.clone(),
                aliases,
                boost: 22,
            });
        }

        // 7. Models
        for m in self.available_models_cached().iter() {
            if m.id.trim().is_empty() {
                continue;
            }
            let mut aliases = Vec::new();
            if let Some((_, short_id)) = m.id.rsplit_once('/')
                && !short_id.is_empty()
                && !short_id.eq_ignore_ascii_case(&m.id)
            {
                aliases.push(short_id.to_string());
            }
            raw.push(MentionEntity {
                kind: EntityKind::Model,
                id: m.id.clone(),
                label: m.label.clone(),
                detail: m.hint.clone(),
                path_or_ref: m.id.clone(),
                aliases,
                boost: 16,
            });
        }

        // 8. Presets (cached on WorkspaceEntityIndex so `/` ghost arg lookup never touches disk)
        let mut preset_ids: Vec<String> = Vec::new();
        for p in orchestrator_runtime::presets::list_presets(Some(&self.working_dir), None) {
            if p.id.trim().is_empty() {
                continue;
            }
            preset_ids.push(p.id.clone());
            raw.push(MentionEntity {
                kind: EntityKind::Preset,
                id: p.id.clone(),
                label: p.name.clone(),
                detail: p.description.clone(),
                path_or_ref: p.id.clone(),
                aliases: Vec::new(),
                boost: 18,
            });
        }

        // 9. Recent threads (up to 20 non-archived, non-trashed)
        for th in self
            .threads
            .iter()
            .filter(|t| !t.archived && !t.is_trashed())
            .take(20)
        {
            let full_id = th.id.to_string();
            let short_id: String = full_id.chars().take(8).collect();
            let proj_folder = short_file_label(&th.working_dir.to_string_lossy());
            raw.push(MentionEntity {
                kind: EntityKind::Thread,
                id: short_id,
                label: th.title.clone(),
                detail: proj_folder,
                path_or_ref: full_id,
                aliases: Vec::new(),
                boost: 14,
            });
        }

        // 10. Configured remote peers
        for peer in &self.peers.peers {
            let peer_id = if !peer.label.trim().is_empty() {
                peer.label.trim().to_string()
            } else {
                peer.id.clone()
            };
            if peer_id.is_empty() {
                continue;
            }
            let mut aliases = Vec::new();
            if !peer.id.is_empty() && !peer.id.eq_ignore_ascii_case(&peer_id) {
                aliases.push(peer.id.clone());
            }
            raw.push(MentionEntity {
                kind: EntityKind::Peer,
                id: peer_id.clone(),
                label: if peer.label.is_empty() { peer_id } else { peer.label.clone() },
                detail: peer.origin.clone(),
                path_or_ref: peer.id.clone(),
                aliases,
                boost: 20,
            });
        }

        // 11. Recent symbols
        raw.extend(self.workspace_recent_symbols.iter().cloned());

        // 12. Top workspace directories (up to 40 depth <= 2 dirs)
        let mut dir_count = 0usize;
        for e in &self.workspace_entries {
            if !e.is_dir || e.rel_path == "./" {
                continue;
            }
            let norm = e.rel_path.replace('\\', "/").trim_end_matches('/').to_string();
            if norm.is_empty() || norm == "." || norm.matches('/').count() > 1 {
                continue;
            }
            raw.push(MentionEntity {
                kind: EntityKind::Directory,
                id: norm.clone(),
                label: norm.clone(),
                detail: "dir".to_string(),
                path_or_ref: norm,
                aliases: Vec::new(),
                boost: 12,
            });
            dir_count += 1;
            if dir_count >= 40 {
                break;
            }
        }

        // 13. Repo & common CLI commands (`cargo ...`, `git ...`, `npm ...`, etc.)
        for cmd in &self.workspace_repo_commands {
            let trimmed = cmd.trim();
            if trimmed.is_empty() {
                continue;
            }
            raw.push(MentionEntity {
                kind: EntityKind::Command,
                id: trimmed.to_string(),
                label: trimmed.to_string(),
                detail: "repo command".to_string(),
                path_or_ref: trimmed.to_string(),
                aliases: Vec::new(),
                boost: 30,
            });
        }
        const COMMON_CLI_COMMANDS: &[&str] = &[
            "cargo test",
            "cargo check",
            "cargo build --release",
            "cargo clippy",
            "git status",
            "git diff",
            "git pull",
            "git push",
            "git commit -m ",
            "git checkout -b ",
            "npm run dev",
            "npm run build",
            "npm test",
            "pnpm test",
            "bun test",
            "pytest",
            "uv run",
            "docker compose up",
        ];
        for &cmd in COMMON_CLI_COMMANDS {
            raw.push(MentionEntity {
                kind: EntityKind::Command,
                id: cmd.to_string(),
                label: cmd.to_string(),
                detail: "cli".to_string(),
                path_or_ref: cmd.to_string(),
                aliases: Vec::new(),
                boost: 18,
            });
        }

        // Pre-normalized workspace files for sub-millisecond filename/path prediction.
        let workspace_files: Vec<orchestrator_runtime::predictive::WorkspaceFileEntry> = self
            .workspace_entries
            .iter()
            .filter(|e| !e.is_dir)
            .filter_map(|e| {
                orchestrator_runtime::predictive::WorkspaceFileEntry::from_rel_path(&e.rel_path)
            })
            .collect();

        // Deduplicate by (kind, lowercase id), retaining the highest boost.
        let mut dedup: Vec<MentionEntity> = Vec::with_capacity(raw.len());
        let mut idx_map: HashMap<(EntityKind, String), usize> = HashMap::new();
        for ent in raw {
            let key = (ent.kind, ent.id.to_ascii_lowercase());
            if let Some(&pos) = idx_map.get(&key) {
                if ent.boost > dedup[pos].boost {
                    dedup[pos] = ent;
                }
            } else {
                idx_map.insert(key, dedup.len());
                dedup.push(ent);
            }
        }

        self.workspace_entity_index = std::sync::Arc::new(WorkspaceEntityIndex {
            entities: dedup,
            repo_commands: self.workspace_repo_commands.clone(),
            preset_ids,
            workspace_files,
        });
    }

    pub(in crate::app) fn refresh_workspace_entries(&mut self, cx: &mut Context<Self>) {
        let dir = self.working_dir.clone();
        let mut recent_files_for_syms: Vec<String> = Vec::new();
        let mut seen_rf: HashSet<String> = HashSet::new();
        if let Some(th) = self.active_thread_ref() {
            for turn in th.turns.iter().rev().filter(|t| !t.is_user).take(4) {
                for mf in &turn.modified_files {
                    let norm = mf.path.replace('\\', "/");
                    if !norm.is_empty() && seen_rf.insert(norm.to_ascii_lowercase()) {
                        recent_files_for_syms.push(norm);
                    }
                }
                for af in &turn.analyzed_files {
                    let norm = af.replace('\\', "/");
                    if !norm.is_empty() && seen_rf.insert(norm.to_ascii_lowercase()) {
                        recent_files_for_syms.push(norm);
                    }
                }
            }
        }
        for df in &self.diff_files {
            let norm = df.path.replace('\\', "/");
            if !norm.is_empty() && seen_rf.insert(norm.to_ascii_lowercase()) {
                recent_files_for_syms.push(norm);
            }
        }
        recent_files_for_syms.truncate(12);

        let target_dir = dir.clone();
        cx.spawn(async move |weak, cx| {
            let (entries, skills_list, nested_repos, workspace_crates, repo_commands, recent_syms) = cx
                .background_executor()
                .spawn(async move {
                    use orchestrator_runtime::predictive::WorkspaceEntityIndex;
                    let entries = scan_workspace_entries(&dir);
                    let skills_list = skills::discover_skills(&dir);
                    let nested_repos = detect_nested_repos(&dir);
                    let workspace_crates = WorkspaceEntityIndex::detect_workspace_crates(&dir);
                    let repo_commands = WorkspaceEntityIndex::detect_repo_commands(&dir);
                    let recent_syms =
                        WorkspaceEntityIndex::extract_recent_symbols(&dir, &recent_files_for_syms, 12);
                    (
                        entries,
                        skills_list,
                        nested_repos,
                        workspace_crates,
                        repo_commands,
                        recent_syms,
                    )
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this.working_dir != target_dir {
                    return;
                }
                this.workspace_entries = entries;
                this.skills = skills_list;
                this.nested_repos = nested_repos;
                this.workspace_crates = workspace_crates;
                this.workspace_repo_commands = repo_commands;
                this.workspace_recent_symbols = recent_syms;
                this.rebuild_workspace_entity_index();
                if this.autocomplete.is_some() {
                    this.refresh_autocomplete(cx);
                }
            });
        })
        .detach();
    }
}
