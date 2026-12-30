//! Cálculo de líneas diff, caché por turno y etiqueta localizada para Archivos modificados.

use std::cell::RefCell;
use std::collections::HashMap;

use super::ChatTurn;

pub(super) fn count_diff_lines(sn: &str) -> (usize, usize) {
    let mut add = 0usize;
    let mut del = 0usize;
    for line in sn.lines() {
        if line.starts_with('+') && !line.starts_with("+++") {
            add += 1;
        } else if line.starts_with('-') && !line.starts_with("---") {
            del += 1;
        }
    }
    (add, del)
}

pub(super) fn modified_files_summary_label(modified_count: usize, is_en: bool) -> String {
    match (is_en, modified_count) {
        (true, 1) => "1 modified file".to_string(),
        (true, n) => format!("{n} modified files"),
        (false, 1) => "1 archivo modificado".to_string(),
        (false, n) => format!("{n} archivos modificados"),
    }
}

pub(super) fn cached_turn_diff_totals(turn: &ChatTurn, modified_count: usize) -> (usize, usize) {
    let last_snip_len = turn
        .modified_files
        .last()
        .and_then(|mf| mf.snippet.as_ref().map(String::len))
        .unwrap_or(0);
    let key = (turn.id, modified_count, last_snip_len);
    thread_local! {
        static DIFF_TOTALS_CACHE: RefCell<HashMap<(usize, usize, usize), (usize, usize)>> =
            RefCell::new(HashMap::new());
    }
    DIFF_TOTALS_CACHE.with(|cell| {
        if let Some(&cached) = cell.borrow().get(&key) {
            return cached;
        }
        let computed = turn.modified_files.iter().fold((0usize, 0usize), |(a, d), mf| {
            let (fa, fd) = mf.snippet.as_deref().map(count_diff_lines).unwrap_or((0, 0));
            (a + fa, d + fd)
        });
        let mut map = cell.borrow_mut();
        if map.len() >= 256 {
            map.clear();
        }
        map.insert(key, computed);
        computed
    })
}

#[cfg(test)]
mod tests {
    use super::{count_diff_lines, modified_files_summary_label};

    #[test]
    fn feed_turn_diffs_summary_label_handles_singular_and_plural() {
        assert_eq!(modified_files_summary_label(1, false), "1 archivo modificado");
        assert_eq!(modified_files_summary_label(10, false), "10 archivos modificados");
        assert_eq!(modified_files_summary_label(1, true), "1 modified file");
        assert_eq!(modified_files_summary_label(4, true), "4 modified files");
    }

    #[test]
    fn feed_turn_diffs_counts_added_and_removed_lines() {
        let patch = "--- a/foo.rs\n+++ b/foo.rs\n-old\n+new1\n+new2\n context\n";
        assert_eq!(count_diff_lines(patch), (2, 1));
    }
}
