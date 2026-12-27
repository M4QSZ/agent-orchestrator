use super::*;

impl AgentCockpitApp {
    /// Nivel B: precalcula en segundo plano (`$0`, 0ms al enviar) el `CompactionAnchor`
    /// incremental y captura `epoch_base_sha` para micro-diffs tras commits intermedios.
    pub(in crate::app) fn maybe_refresh_compaction_anchor_bg(
        &mut self,
        thread_id: ThreadId,
        cx: &mut Context<Self>,
    ) {
        let game_mode = self.game_mode;
        let Some(th) = self.threads.iter_mut().find(|t| t.id == thread_id) else {
            return;
        };
        if th.anchor_refresh_in_flight {
            return;
        }
        let need_sha = th.epoch_base_sha.is_none();
        let total_turns = th.turns.len();
        let total_bytes: usize = th.turns.iter().fold(0usize, |acc, t| {
            acc.saturating_add(if t.is_user {
                t.user_text.len()
            } else {
                t.markdown_text.len()
            })
        });
        // Refresh Level-B `$0` semantic compaction anchor for both Auto and manual long chats.
        let need_anchor = !game_mode
            && compact_context::should_refresh_anchor(
                th.compaction_anchor.as_ref(),
                total_turns,
                total_bytes,
            );
        if !need_sha && !need_anchor {
            return;
        }
        th.anchor_refresh_in_flight = true;

        let cwd = th.working_dir.clone();
        let prev_anchor = th.compaction_anchor.clone();
        let delta: Vec<compact_context::AnchorTurnInput> = if need_anchor {
            let prev_synced = prev_anchor
                .as_ref()
                .map_or(0, |a| a.synced_turns)
                .min(total_turns);
            let start = prev_synced.max(total_turns.saturating_sub(12));
            th.turns[start..]
                .iter()
                .map(|t| compact_context::AnchorTurnInput {
                    is_user: t.is_user,
                    text: if t.is_user {
                        t.user_text.clone()
                    } else {
                        t.markdown_text.clone()
                    },
                    error: t.error_text.clone(),
                    edited_files: t.modified_files.iter().map(|m| m.path.clone()).collect(),
                    tools: t.tools.clone(),
                })
                .collect()
        } else {
            Vec::new()
        };

        cx.spawn(async move |weak, cx| {
            let (head_sha, anchor_res) = cx
                .background_executor()
                .spawn(async move {
                    let sha = if need_sha {
                        compact_context::current_git_head_sha(&cwd)
                    } else {
                        None
                    };
                    let res = if need_anchor && !delta.is_empty() {
                        Some(compact_context::update_compaction_anchor_bg(
                            prev_anchor,
                            delta,
                            total_turns,
                            cwd,
                            None,
                        ))
                    } else {
                        None
                    };
                    (sha, res)
                })
                .await;

            let _ = weak.update(cx, |this, cx| {
                let mut changed = false;
                if let Some(th) = this.threads.iter_mut().find(|t| t.id == thread_id) {
                    th.anchor_refresh_in_flight = false;
                    // History controls also wait for a no-op or failed refresh.
                    if this.active_thread == Some(thread_id) {
                        cx.notify();
                    }
                    if th.epoch_base_sha.is_none() && head_sha.is_some() {
                        th.epoch_base_sha = head_sha;
                        changed = true;
                    }
                    if let Some(Ok(new_anchor)) = anchor_res {
                        let cur_synced =
                            th.compaction_anchor.as_ref().map_or(0, |a| a.synced_turns);
                        if new_anchor.synced_turns >= cur_synced {
                            th.compaction_anchor = Some(new_anchor);
                            changed = true;
                        }
                    }
                }
                if changed {
                    this.save_workspace_snapshot();
                }
            });
        })
        .detach();
    }
}
