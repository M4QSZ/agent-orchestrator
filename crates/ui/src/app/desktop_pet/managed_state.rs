//! Estado efímero de chats delegados por mascotas y generación de prompt ejecutivo por lote.

use std::collections::HashMap;

use crate::app::ThreadId;
#[cfg(test)]
use orchestrator_core::AgentId;

pub(in crate::app) const MAX_MANAGED_PER_BOT: usize = 4;
pub(in crate::app) const PET_REPORT_STATUS_HINT: &str = "Reporte mascota";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ManagedChatEntry {
    pub owner_bot_thread: ThreadId,
    pub batch_id: String,
    pub title: String,
    pub project: String,
    pub finished: bool,
    pub is_error: bool,
    pub summary_line: String,
    pub modified_files: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BatchCompletion {
    Partial {
        owner_bot_thread: ThreadId,
        done: usize,
        total: usize,
        child_title: String,
        is_error: bool,
    },
    Ready {
        owner_bot_thread: ThreadId,
        entries: Vec<ManagedChatEntry>,
    },
}

/// Estado en memoria de chats delegados explícitamente por una mascota (`ChatManager`).
/// Al ser efímero y limpiarse al terminar cada lote, los chats manuales posteriores nunca se mezclan.
#[derive(Default)]
pub(crate) struct PetManagedChats {
    entries: HashMap<ThreadId, ManagedChatEntry>,
    latest_notice: HashMap<ThreadId, String>,
}

impl gpui::Global for PetManagedChats {}

impl PetManagedChats {
    pub(crate) fn is_managed(&self, tid: ThreadId) -> bool {
        self.entries.contains_key(&tid)
    }

    pub(crate) fn running_count_for_bot(&self, bot_tid: ThreadId) -> usize {
        self.entries
            .values()
            .filter(|e| e.owner_bot_thread == bot_tid && !e.finished)
            .count()
    }

    pub(crate) fn register(
        &mut self,
        child_tid: ThreadId,
        owner_bot_thread: ThreadId,
        batch_id: String,
        title: String,
        project: String,
    ) {
        self.entries.insert(
            child_tid,
            ManagedChatEntry {
                owner_bot_thread,
                batch_id,
                title,
                project,
                finished: false,
                is_error: false,
                summary_line: String::new(),
                modified_files: Vec::new(),
            },
        );
    }

    pub(crate) fn mark_finished(
        &mut self,
        child_tid: ThreadId,
        is_error: bool,
        summary_line: String,
        modified_files: Vec<String>,
    ) -> Option<BatchCompletion> {
        let (owner_bot_thread, batch_id, child_title) = {
            let entry = self.entries.get_mut(&child_tid)?;
            entry.finished = true;
            entry.is_error = is_error;
            entry.summary_line = summary_line;
            entry.modified_files = modified_files;
            (
                entry.owner_bot_thread,
                entry.batch_id.clone(),
                entry.title.clone(),
            )
        };

        let siblings: Vec<ThreadId> = self
            .entries
            .iter()
            .filter(|(_, e)| e.owner_bot_thread == owner_bot_thread && e.batch_id == batch_id)
            .map(|(tid, _)| *tid)
            .collect();
        let total = siblings.len();
        let done = siblings
            .iter()
            .filter(|tid| self.entries.get(tid).is_some_and(|e| e.finished))
            .count();

        if done < total {
            return Some(BatchCompletion::Partial {
                owner_bot_thread,
                done,
                total,
                child_title,
                is_error,
            });
        }

        // Batch completo: desacoplamos todos los hijos para no volver a mezclar futuros mensajes.
        let mut entries = Vec::with_capacity(total);
        for tid in siblings {
            if let Some(entry) = self.entries.remove(&tid) {
                entries.push(entry);
            }
        }
        entries.sort_by(|a, b| a.title.cmp(&b.title));
        Some(BatchCompletion::Ready {
            owner_bot_thread,
            entries,
        })
    }

    pub(crate) fn set_notice(&mut self, bot_tid: ThreadId, msg: String) {
        self.latest_notice.insert(bot_tid, msg);
    }

    pub(crate) fn notice_for(&self, bot_tid: ThreadId) -> Option<&str> {
        self.latest_notice.get(&bot_tid).map(String::as_str)
    }

    pub(crate) fn clear_notice(&mut self, bot_tid: ThreadId) {
        self.latest_notice.remove(&bot_tid);
    }
}

pub(crate) fn build_batch_summary_prompt(entries: &[ManagedChatEntry], english: bool) -> String {
    let mut out = if english {
        String::from(
            "[Managed chats finished — deliver a concise executive report (3-6 bullets) summarizing outcomes, touched files, and any error. Do not dispatch new chats.]\n",
        )
    } else {
        String::from(
            "[Chats delegados terminados — entrega un reporte ejecutivo breve (3-6 bullets) resumiendo resultados, archivos tocados y si hubo algún error. No lances nuevos chats.]\n",
        )
    };
    for item in entries {
        let status = if item.is_error { "ERROR" } else { "OK" };
        out.push_str(&format!("- [{}] {}", status, item.title));
        if !item.project.is_empty() {
            out.push_str(&format!(" ({})", item.project));
        }
        if !item.modified_files.is_empty() {
            out.push_str(&format!(" · files: {}", item.modified_files.join(", ")));
        }
        if !item.summary_line.is_empty() {
            out.push_str(&format!("\n  {}", item.summary_line));
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_reports_only_once_all_siblings_finish_and_detaches_cleanly() {
        let mut mgr = PetManagedChats::default();
        let bot = AgentId::new();
        let c1 = AgentId::new();
        let c2 = AgentId::new();
        let unrelated = AgentId::new();

        mgr.register(c1, bot, "batch-a".into(), "Tests".into(), "/repo".into());
        mgr.register(c2, bot, "batch-a".into(), "Docs".into(), "/repo".into());
        assert!(mgr.is_managed(c1));
        assert!(mgr.is_managed(c2));
        assert!(!mgr.is_managed(unrelated));
        assert_eq!(mgr.running_count_for_bot(bot), 2);

        let step1 = mgr
            .mark_finished(c1, false, "All tests pass".into(), vec!["a.rs".into()])
            .unwrap();
        assert!(matches!(
            step1,
            BatchCompletion::Partial {
                done: 1,
                total: 2,
                is_error: false,
                ..
            }
        ));
        assert_eq!(mgr.running_count_for_bot(bot), 1);

        let step2 = mgr
            .mark_finished(c2, true, "Lint failed".into(), vec![])
            .unwrap();
        match step2 {
            BatchCompletion::Ready {
                owner_bot_thread,
                entries,
            } => {
                assert_eq!(owner_bot_thread, bot);
                assert_eq!(entries.len(), 2);
                let prompt = build_batch_summary_prompt(&entries, false);
                assert!(prompt.contains("[OK] Tests"));
                assert!(prompt.contains("[ERROR] Docs"));
                assert!(prompt.contains("a.rs"));
            }
            _ => panic!("expected Ready"),
        }

        // Detached after batch completion so later manual turns never report back.
        assert!(!mgr.is_managed(c1));
        assert!(!mgr.is_managed(c2));
        assert_eq!(mgr.running_count_for_bot(bot), 0);
        assert!(mgr.mark_finished(c1, false, "manual".into(), vec![]).is_none());
    }
}
