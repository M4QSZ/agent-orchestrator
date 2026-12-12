//! Local routing references. No chat text, task title or private memory is shared.
use super::*;
use crate::workspace_state::TodoItem;
use std::{collections::BTreeSet, path::PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BotLink {
    Project(PathBuf),
    Chat(String),
    Task(String),
}

impl BotProfiles {
    pub fn owner(&self, link: &BotLink) -> Option<&PersonalBotConfig> {
        self.additional_assistants
            .iter()
            .find(|bot| bot.cockpit_links.contains(link))
    }

    // Save only the edits made in this sheet. The file can change on another device.
    pub fn assign(
        &mut self,
        id: u64,
        before: &BTreeSet<BotLink>,
        after: &BTreeSet<BotLink>,
        previous: &Self,
    ) -> Result<(), String> {
        if id == 0
            || &self.get_mut(id)?.cockpit_links != before
            || before.symmetric_difference(after).any(|link| {
                self.owner(link).map(|b| b.profile_id) != previous.owner(link).map(|b| b.profile_id)
            })
        {
            return Err("Los vínculos cambiaron. Vuelve a abrir el asistente.".into());
        }
        for bot in &mut self.additional_assistants {
            if bot.profile_id != id {
                bot.cockpit_links.retain(|link| !after.contains(link));
            }
        }
        self.get_mut(id)?.cockpit_links.clone_from(after);
        Ok(())
    }

    pub fn for_work(
        &self,
        project: &Path,
        thread: Option<&str>,
        tasks: &[TodoItem],
    ) -> &PersonalBotConfig {
        let links = || {
            self.additional_assistants
                .iter()
                .filter(|b| b.enabled && !b.cockpit_links.is_empty())
        };
        if links().next().is_none() {
            return &self.primary;
        }
        let has = |link: &BotLink| links().find(|b| b.cockpit_links.contains(link));
        if let Some(tid) = thread {
            // Task order is the same as in the chat. Finishing the first task
            // automatically hands off to the next one, then to the chat.
            for task in tasks.iter().filter(|task| {
                !task.completed
                    && task.thread_id.as_deref() == Some(tid)
                    && task
                        .project_dir
                        .as_deref()
                        .is_none_or(|dir| Path::new(dir) == project)
            }) {
                if let Some(bot) = has(&BotLink::Task(task.id.clone())) {
                    return bot;
                }
            }
            if let Some(bot) = has(&BotLink::Chat(tid.into())) {
                return bot;
            }
        }
        has(&BotLink::Project(project.to_owned())).unwrap_or(&self.primary)
    }

    pub fn retired_threads(&self) -> impl Iterator<Item = &str> {
        self.primary
            .extra
            .get("archived_assistants")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|bot| bot.get("bot_thread_id")?.as_str())
    }
}

impl PersonalBotConfig {
    /// Only the fingerprint goes into a workspace snapshot. An assistant change
    /// invalidates all provider sessions, including inactive slots on restart.
    pub fn context_key(&self, prompt: &str) -> String {
        use sha2::{Digest, Sha256};
        format!(
            "{}:{:x}",
            self.profile_id,
            Sha256::digest(prompt.as_bytes())
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_by_pending_task_chat_and_project_without_copying_private_notes() {
        let dir = Path::new("/project");
        let mut bots = BotProfiles::default();
        assert_eq!(bots.primary.display_name(), "Pit");
        assert_eq!(bots.primary.pet_id(), Some("simple:0:0:5984ff"));
        let legacy: PersonalBotConfig =
            serde_json::from_str(r##"{"name":"Croki","accent_hex":"#006655"}"##).unwrap();
        assert_eq!(legacy.pet_id(), None);
        assert_eq!(legacy.display_name(), "Croki");
        for (n, key) in [
            (1, BotLink::Project(dir.into())),
            (2, BotLink::Chat("C".into())),
            (3, BotLink::Task("T".into())),
        ] {
            let bot = PersonalBotConfig {
                profile_id: n,
                ..Default::default()
            };
            let old = bots.clone();
            bots.save_draft(&bot, true).unwrap();
            bots.assign(n, &BTreeSet::new(), &BTreeSet::from([key]), &old)
                .unwrap();
        }
        bots.get_mut(3).unwrap().memory_notes.push("PRIVATE".into());
        let mut tasks = [TodoItem {
            id: "T".into(),
            project_dir: Some("/project".into()),
            thread_id: Some("C".into()),
            title: "x".into(),
            completed: false,
            created_at: 0,
            completed_at: None,
        }];
        let mut bots: BotProfiles =
            serde_json::from_slice(&serde_json::to_vec(&bots).unwrap()).unwrap();
        let b = bots.for_work(dir, Some("C"), &tasks);
        assert_eq!(b.profile_id, 3);
        assert!(b.persona(true).unwrap().contains("PRIVATE"));
        assert!(!b.persona(false).unwrap().contains("PRIVATE"));
        assert_ne!(b.context_key("a"), b.context_key("b"));
        tasks[0].completed = true;
        assert_eq!(bots.for_work(dir, Some("C"), &tasks).profile_id, 2);
        assert_eq!(bots.for_work(dir, Some("D"), &tasks).profile_id, 1);
        assert_eq!(
            bots.for_work(Path::new("/elsewhere"), None, &tasks)
                .profile_id,
            0
        );
        bots.get_mut(2).unwrap().enabled = false;
        assert_eq!(bots.for_work(dir, Some("C"), &tasks).profile_id, 1);
    }

    #[test]
    fn reassignment_and_removal_are_atomic_and_stale_forms_cannot_resurrect_profiles() {
        let mut bots = BotProfiles::default();
        let link = BTreeSet::from([BotLink::Chat("thread".into())]);
        let empty = BTreeSet::new();
        for id in [1, 2] {
            bots.save_draft(
                &PersonalBotConfig {
                    profile_id: id,
                    ..Default::default()
                },
                true,
            )
            .unwrap();
        }
        let old = bots.clone();
        bots.assign(1, &empty, &link, &old).unwrap();
        assert!(bots.assign(2, &empty, &link, &old).is_err());
        bots.assign(2, &empty, &link, &bots.clone()).unwrap();
        assert!(bots.get_mut(1).unwrap().cockpit_links.is_empty());
        assert!(bots.remove_secondary(0).is_err());
        bots.get_mut(2).unwrap().bot_thread_id = Some("abc".into());
        let stale = bots.get_mut(2).unwrap().clone();
        bots.remove_secondary(2).unwrap();
        assert!(bots.save_draft(&stale, false).is_err());
        assert_eq!(bots.retired_threads().next(), Some("abc"));
        assert_eq!(bots.iter().count(), 2);
    }
}
