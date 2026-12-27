//! Caché thread-local con TTL corto para configuración, reglas aprendidas,
//! memorias y estado de hooks de workspace en Project Hub.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use orchestrator_runtime::memory_db;
use orchestrator_runtime::project_config::{ProjectConfig, load_project_config};

const PROJECT_UI_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(4);
const PROJECT_UI_CACHE_MAX_ENTRIES: usize = 64;

#[derive(Default)]
struct ProjectUiCache {
    configs: HashMap<PathBuf, (std::time::Instant, ProjectConfig)>,
    learned_rules: HashMap<PathBuf, (std::time::Instant, Vec<String>)>,
    memories: HashMap<String, (std::time::Instant, Vec<memory_db::MemoryEntry>)>,
    hooks_state:
        HashMap<PathBuf, (std::time::Instant, orchestrator_runtime::hooks::TrustStatus, bool)>,
}

thread_local! {
    static PROJECT_UI_CACHE: std::cell::RefCell<ProjectUiCache> =
        std::cell::RefCell::new(ProjectUiCache::default());
}

pub(in crate::app) fn cached_project_config(dir: &Path) -> ProjectConfig {
    let now = std::time::Instant::now();
    if let Some(hit) = PROJECT_UI_CACHE.with(|cell| {
        cell.borrow()
            .configs
            .get(dir)
            .filter(|(ts, _)| now.duration_since(*ts) < PROJECT_UI_CACHE_TTL)
            .map(|(_, cfg)| cfg.clone())
    }) {
        return hit;
    }
    let fresh = load_project_config(dir);
    PROJECT_UI_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if cache.configs.len() >= PROJECT_UI_CACHE_MAX_ENTRIES {
            cache
                .configs
                .retain(|_, (ts, _)| now.duration_since(*ts) < PROJECT_UI_CACHE_TTL);
            if cache.configs.len() >= PROJECT_UI_CACHE_MAX_ENTRIES {
                cache.configs.clear();
            }
        }
        cache.configs.insert(dir.to_path_buf(), (now, fresh.clone()));
    });
    fresh
}

pub(in crate::app) fn invalidate_project_config_cache(dir: &Path) {
    PROJECT_UI_CACHE.with(|cell| {
        cell.borrow_mut().configs.remove(dir);
    });
}

pub(in crate::app) fn cached_project_learned_rules(dir: &Path) -> Vec<String> {
    let now = std::time::Instant::now();
    if let Some(hit) = PROJECT_UI_CACHE.with(|cell| {
        cell.borrow()
            .learned_rules
            .get(dir)
            .filter(|(ts, _)| now.duration_since(*ts) < PROJECT_UI_CACHE_TTL)
            .map(|(_, rules)| rules.clone())
    }) {
        return hit;
    }
    let fresh = orchestrator_runtime::pinned_rules::load_project_learned_rules(dir);
    PROJECT_UI_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if cache.learned_rules.len() >= PROJECT_UI_CACHE_MAX_ENTRIES {
            cache
                .learned_rules
                .retain(|_, (ts, _)| now.duration_since(*ts) < PROJECT_UI_CACHE_TTL);
            if cache.learned_rules.len() >= PROJECT_UI_CACHE_MAX_ENTRIES {
                cache.learned_rules.clear();
            }
        }
        cache
            .learned_rules
            .insert(dir.to_path_buf(), (now, fresh.clone()));
    });
    fresh
}

pub(in crate::app) fn invalidate_project_learned_rules_cache(dir: &Path) {
    PROJECT_UI_CACHE.with(|cell| {
        cell.borrow_mut().learned_rules.remove(dir);
    });
}

pub(in crate::app) fn cached_project_memories(scope: &str) -> Vec<memory_db::MemoryEntry> {
    let now = std::time::Instant::now();
    if let Some(hit) = PROJECT_UI_CACHE.with(|cell| {
        cell.borrow()
            .memories
            .get(scope)
            .filter(|(ts, _)| now.duration_since(*ts) < PROJECT_UI_CACHE_TTL)
            .map(|(_, mems)| mems.clone())
    }) {
        return hit;
    }
    let fresh: Vec<memory_db::MemoryEntry> = memory_db::list_memories(Some(scope), 30)
        .unwrap_or_default()
        .into_iter()
        .filter(|m| {
            m.scope == scope
                && !m.category.eq_ignore_ascii_case("rule")
                && !m.category.eq_ignore_ascii_case("rules")
                && !m.category.eq_ignore_ascii_case("pinned_rule")
        })
        .collect();
    PROJECT_UI_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if cache.memories.len() >= PROJECT_UI_CACHE_MAX_ENTRIES {
            cache
                .memories
                .retain(|_, (ts, _)| now.duration_since(*ts) < PROJECT_UI_CACHE_TTL);
            if cache.memories.len() >= PROJECT_UI_CACHE_MAX_ENTRIES {
                cache.memories.clear();
            }
        }
        cache
            .memories
            .insert(scope.to_string(), (now, fresh.clone()));
    });
    fresh
}

pub(in crate::app) fn invalidate_project_memories_cache(scope: Option<&str>) {
    PROJECT_UI_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        match scope {
            Some(s) => {
                cache.memories.remove(s);
            }
            None => cache.memories.clear(),
        }
    });
}

pub(in crate::app) fn cached_workspace_hooks_state(
    dir: &Path,
) -> (orchestrator_runtime::hooks::TrustStatus, bool) {
    let now = std::time::Instant::now();
    if let Some(hit) = PROJECT_UI_CACHE.with(|cell| {
        cell.borrow()
            .hooks_state
            .get(dir)
            .filter(|(ts, _, _)| now.duration_since(*ts) < PROJECT_UI_CACHE_TTL)
            .map(|(_, trust, has_hooks)| (trust.clone(), *has_hooks))
    }) {
        return hit;
    }
    let trust = orchestrator_runtime::hooks::check_workspace_trust(dir);
    let has_hooks = orchestrator_runtime::hooks::workspace_has_executable_hooks(dir);
    PROJECT_UI_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if cache.hooks_state.len() >= PROJECT_UI_CACHE_MAX_ENTRIES {
            cache
                .hooks_state
                .retain(|_, (ts, _, _)| now.duration_since(*ts) < PROJECT_UI_CACHE_TTL);
            if cache.hooks_state.len() >= PROJECT_UI_CACHE_MAX_ENTRIES {
                cache.hooks_state.clear();
            }
        }
        cache
            .hooks_state
            .insert(dir.to_path_buf(), (now, trust.clone(), has_hooks));
    });
    (trust, has_hooks)
}

pub(in crate::app) fn invalidate_workspace_hooks_cache(dir: &Path) {
    PROJECT_UI_CACHE.with(|cell| {
        cell.borrow_mut().hooks_state.remove(dir);
    });
}
