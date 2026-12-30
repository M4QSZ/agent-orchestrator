//! Slot classification and dense-chat bucketing for the lateral chat timeline.

use orchestrator_core::chat_timeline::{MAX_BUCKETS, SlotKind, is_audio_attachment_name};

use super::{AgentStatus, ChatThread, ChatTurn};

#[derive(Clone, Copy)]
pub(super) struct TurnClassification {
    pub kind: SlotKind,
    pub is_landmark: bool,
    pub is_starred: bool,
    pub mod_count: usize,
    pub tool_count: usize,
    pub has_voice_note: bool,
}

pub(super) struct TimelineSlot {
    pub slot_id: usize,
    pub target_turn_ix: usize,
    pub is_active: bool,
    pub kind: SlotKind,
    pub is_landmark: bool,
    pub is_starred: bool,
    pub is_hidden: bool,
    pub has_voice_note: bool,
    pub range_lo: usize,
    pub range_hi: usize,
    pub mod_count: usize,
    pub tool_count: usize,
}

pub(super) fn classify_turn(
    thread: &ChatThread,
    markers: &[(usize, &ChatTurn)],
    pos: usize,
) -> TurnClassification {
    let (turn_ix, user_turn) = markers[pos];
    let end_ix = markers.get(pos + 1).map_or(thread.turns.len(), |(i, _)| *i);
    let next_reply = thread.turns.get(turn_ix + 1).filter(|t| !t.is_user);
    let reply_running = next_reply.is_some_and(|t| t.status.is_active());
    let reply_error = next_reply.is_some_and(|t| t.status == AgentStatus::Error);
    let mod_count = next_reply.map(|t| t.modified_files.len()).unwrap_or(0);
    let tool_count = next_reply.map(|t| t.tools.len()).unwrap_or(0);
    let is_starred = thread.turns[turn_ix..end_ix].iter().any(|t| t.starred);
    let has_voice_note = std::iter::once(user_turn)
        .chain(next_reply)
        .any(|t| t.attachments.iter().any(|a| is_audio_attachment_name(&a.name)));
    let kind = if reply_running {
        SlotKind::Running
    } else if reply_error {
        SlotKind::Error
    } else if mod_count > 0 {
        SlotKind::Modified
    } else {
        SlotKind::Normal
    };
    let is_landmark = mod_count > 0 || tool_count >= 3 || is_starred;
    TurnClassification {
        kind,
        is_landmark,
        is_starred,
        mod_count,
        tool_count,
        has_voice_note,
    }
}

pub(super) fn should_promote_bucket_candidate(
    is_act: bool,
    best_active: bool,
    kind: SlotKind,
    best_kind: SlotKind,
    is_starred: bool,
    best_starred: bool,
    is_landmark: bool,
    best_landmark: bool,
) -> bool {
    is_act
        || (!best_active
            && (kind > best_kind
                || (kind == best_kind && is_starred && !best_starred)
                || (kind == best_kind && !best_starred && is_landmark && !best_landmark)))
}

#[cfg(test)]
#[test]
fn dense_bucket_promotion_preserves_active_priority_and_starred_turns() {
    assert!(should_promote_bucket_candidate(
        false, false, SlotKind::Normal, SlotKind::Normal, true, false, true, false
    ));
    assert!(!should_promote_bucket_candidate(
        false, false, SlotKind::Normal, SlotKind::Normal, false, true, true, true
    ));
    assert!(should_promote_bucket_candidate(
        false, false, SlotKind::Error, SlotKind::Normal, false, true, false, true
    ));
    assert!(!should_promote_bucket_candidate(
        false, true, SlotKind::Running, SlotKind::Normal, true, false, true, false
    ));
}

/// Bounded density engine:
/// <= 22 turns -> 1:1 turns; > 22 turns -> 22 priority-pinned buckets (active/running/error/starred/code preserved).
pub(super) fn build_timeline_slots(
    thread: &ChatThread,
    markers: &[(usize, &ChatTurn)],
    selected: Option<usize>,
    start_ix: usize,
) -> Vec<TimelineSlot> {
    let total = markers.len();
    if total <= MAX_BUCKETS {
        return markers
            .iter()
            .enumerate()
            .map(|(pos_0, (turn_ix, turn))| {
                let c = classify_turn(thread, markers, pos_0);
                TimelineSlot {
                    slot_id: turn.id,
                    target_turn_ix: *turn_ix,
                    is_active: selected == Some(*turn_ix),
                    kind: c.kind,
                    is_landmark: c.is_landmark,
                    is_starred: c.is_starred,
                    is_hidden: *turn_ix < start_ix,
                    has_voice_note: c.has_voice_note,
                    range_lo: pos_0,
                    range_hi: pos_0 + 1,
                    mod_count: c.mod_count,
                    tool_count: c.tool_count,
                }
            })
            .collect();
    }

    let mut out = Vec::with_capacity(MAX_BUCKETS);
    for b in 0..MAX_BUCKETS {
        let lo = b * total / MAX_BUCKETS;
        let hi = ((b + 1) * total / MAX_BUCKETS).max(lo + 1).min(total);
        if lo >= total {
            break;
        }
        let mut best_pos = lo;
        let mut best_kind = SlotKind::Normal;
        let mut best_landmark = false;
        let mut best_starred = false;
        let mut best_active = false;
        let mut best_mod = 0usize;
        let mut best_tools = 0usize;
        let mut any_visible = false;
        let mut any_voice = false;
        let mut any_starred = false;
        for pos in lo..hi {
            let (t_ix, _) = markers[pos];
            if t_ix >= start_ix {
                any_visible = true;
            }
            let is_act = selected == Some(t_ix);
            let c = classify_turn(thread, markers, pos);
            any_voice |= c.has_voice_note;
            any_starred |= c.is_starred;
            let promote = should_promote_bucket_candidate(
                is_act,
                best_active,
                c.kind,
                best_kind,
                c.is_starred,
                best_starred,
                c.is_landmark,
                best_landmark,
            );
            if pos == lo || promote {
                best_pos = pos;
                best_kind = c.kind;
                best_landmark = c.is_landmark;
                best_starred = c.is_starred;
                best_active = best_active || is_act;
                best_mod = c.mod_count;
                best_tools = c.tool_count;
            }
        }
        let (target_turn_ix, _) = markers[best_pos];
        out.push(TimelineSlot {
            slot_id: b,
            target_turn_ix,
            is_active: best_active,
            kind: best_kind,
            is_landmark: best_landmark || any_starred,
            is_starred: any_starred,
            is_hidden: !any_visible,
            has_voice_note: any_voice,
            range_lo: lo,
            range_hi: hi,
            mod_count: best_mod,
            tool_count: best_tools,
        });
    }
    out
}
