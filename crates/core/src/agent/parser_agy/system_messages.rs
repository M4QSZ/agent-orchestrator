use super::*;

const SYS_MSG_OPEN: &str = "<SYSTEM_MESSAGE>";
const SYS_MSG_CLOSE: &str = "</SYSTEM_MESSAGE>";

fn trailing_partial_tag_len(s: &str, tag: &str, ignore_after_backtick: bool) -> usize {
    let max_k = tag.len().saturating_sub(1).min(s.len());
    for k in (1..=max_k).rev() {
        let start = s.len() - k;
        if !s.is_char_boundary(start) {
            continue;
        }
        if ignore_after_backtick && start > 0 && s.as_bytes()[start - 1] == b'`' {
            continue;
        }
        if tag.starts_with(&s[start..]) {
            return k;
        }
    }
    0
}

pub(super) fn filter_agy_stream_delta(delta: &str, parse_state: &mut StreamParseState) -> String {
    let mut buf = std::mem::take(&mut parse_state.agy_sysmsg_buf);
    buf.push_str(delta);
    let mut out = String::new();
    let mut pos = 0usize;

    while pos < buf.len() {
        if parse_state.in_agy_system_message {
            if let Some(rel_end) = buf[pos..].find(SYS_MSG_CLOSE) {
                pos += rel_end + SYS_MSG_CLOSE.len();
                while pos < buf.len() && matches!(buf.as_bytes()[pos], b'\r' | b'\n') {
                    pos += 1;
                }
                parse_state.in_agy_system_message = false;
            } else {
                let keep = trailing_partial_tag_len(&buf[pos..], SYS_MSG_CLOSE, false);
                if keep > 0 {
                    parse_state.agy_sysmsg_buf.push_str(&buf[buf.len() - keep..]);
                }
                break;
            }
        } else if let Some(rel_start) = buf[pos..].find(SYS_MSG_OPEN) {
            let tag_start = pos + rel_start;
            let preceded_by_backtick = tag_start > 0 && buf.as_bytes()[tag_start - 1] == b'`';
            if preceded_by_backtick {
                let next_pos = tag_start + SYS_MSG_OPEN.len();
                out.push_str(&buf[pos..next_pos]);
                pos = next_pos;
            } else {
                out.push_str(&buf[pos..tag_start]);
                pos = tag_start + SYS_MSG_OPEN.len();
                parse_state.in_agy_system_message = true;
            }
        } else {
            let keep = trailing_partial_tag_len(&buf[pos..], SYS_MSG_OPEN, true);
            let emit_end = buf.len() - keep;
            out.push_str(&buf[pos..emit_end]);
            if keep > 0 {
                parse_state.agy_sysmsg_buf.push_str(&buf[emit_end..]);
            }
            break;
        }
    }

    out
}

pub(super) fn flush_agy_stream_buf(parse_state: &mut StreamParseState) -> String {
    let tail = std::mem::take(&mut parse_state.agy_sysmsg_buf);
    if parse_state.in_agy_system_message {
        String::new()
    } else {
        tail
    }
}

/// Elimina bloques `<SYSTEM_MESSAGE>...</SYSTEM_MESSAGE>` filtrados/alucinados en respuestas de Antigravity,
/// preservando menciones inline entre backticks como `` `<SYSTEM_MESSAGE>` ``.
pub fn strip_system_message_blocks(raw: &str) -> String {
    let mut state = StreamParseState::default();
    let mut out = filter_agy_stream_delta(raw, &mut state);
    out.push_str(&flush_agy_stream_buf(&mut state));
    out
}
