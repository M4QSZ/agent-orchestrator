//! Stable short display names. Routing always uses the original run id.
const NAMES: &[&str] = &[
    "Ada", "Bruno", "Cora", "Dante", "Eva", "Félix", "Gala", "Hugo",
    "Inés", "Joel", "Kira", "Leo", "Maya", "Nico", "Olga", "Pablo",
    "Rita", "Saúl", "Tina", "Uri", "Vera", "Yago", "Zoe", "Alma",
];

pub(in crate::app) fn activity_id(run_id: &str) -> usize {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    run_id.hash(&mut hasher);
    hasher.finish() as usize
}

/// Peers arrive in start order. Resolve duplicate names within the same chat.
pub(super) fn peer_names<'a>(ids: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut used = std::collections::HashSet::new();
    ids.map(|id| {
        let start = activity_id(id) % NAMES.len();
        for offset in 0..NAMES.len() {
            let name = NAMES[(start + offset) % NAMES.len()];
            if used.insert(name.to_owned()) {
                return name.to_owned();
            }
        }
        let mut name = NAMES[start].to_owned();
        while !used.insert(name.clone()) {
            name.push(' ');
            name.push_str(NAMES[used.len() % NAMES.len()]);
        }
        name
    }).collect()
}

use super::AgentCockpitApp;
use orchestrator_runtime::coordination::ActiveSession;

impl AgentCockpitApp {
    pub(in crate::app) fn named_peers<'a>(
        &'a self,
        session: &'a ActiveSession,
    ) -> Vec<(&'a ActiveSession, String)> {
        let mut by_run = std::collections::HashMap::<&str, &ActiveSession>::new();
        for peer in self.delegated.iter()
            .chain(self.subagent_cache.values())
            .chain(std::iter::once(session))
            .filter(|peer| peer.thread_id == session.thread_id)
        {
            let current = by_run.entry(&peer.run_id).or_insert(peer);
            if peer.heartbeat_at >= current.heartbeat_at {
                *current = peer;
            }
        }
        let mut peers: Vec<_> = by_run.into_values().collect();
        peers.sort_by(|a, b| a.started_at.cmp(&b.started_at).then(a.run_id.cmp(&b.run_id)));
        let names = peer_names(peers.iter().map(|s| s.run_id.as_str()));
        peers.into_iter().zip(names).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peer_labels_are_distinct_without_numbering() {
        let ids = (0..40).map(|n| format!("run-{n}")).collect::<Vec<_>>();
        let names = peer_names(ids.iter().map(String::as_str));
        assert_eq!(names, peer_names(ids.iter().map(String::as_str)));
        assert_eq!(names.iter().collect::<std::collections::HashSet<_>>().len(), ids.len());
        assert!(names.iter().all(|s| s.chars().all(|c| c.is_alphabetic() || c == ' ')));
    }
}
