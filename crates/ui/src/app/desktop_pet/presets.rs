//! Four independent, toggleable assistant presets usable with any pet.
//! Stored independently of pet silhouette/profile so users can mix and match freely.

use gpui::Global;
use gpui_kit::assets::IconName as LucideIconName;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const PRESETS_FILE: &str = "pet_presets.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PetPreset {
    BasicTasks,
    CreativeDesigner,
    Coding,
    ChatManager,
}

impl PetPreset {
    pub(crate) const ALL: [Self; 4] = [
        Self::BasicTasks,
        Self::CreativeDesigner,
        Self::Coding,
        Self::ChatManager,
    ];

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::BasicTasks => "basic_tasks",
            Self::CreativeDesigner => "creative_designer",
            Self::Coding => "coding",
            Self::ChatManager => "chat_manager",
        }
    }

    pub(crate) fn label(self, english: bool) -> &'static str {
        match (self, english) {
            (Self::BasicTasks, true) => "Basic Tasks",
            (Self::BasicTasks, false) => "Tareas básicas",
            (Self::CreativeDesigner, true) => "Creative / Designer",
            (Self::CreativeDesigner, false) => "Creativo · Diseñador",
            (Self::Coding, _) => "Coding",
            (Self::ChatManager, true) => "Chat Manager",
            (Self::ChatManager, false) => "Gestor de chats",
        }
    }

    pub(crate) fn short_label(self, english: bool) -> &'static str {
        match (self, english) {
            (Self::BasicTasks, true) => "Basic",
            (Self::BasicTasks, false) => "Básico",
            (Self::CreativeDesigner, true) => "Creative",
            (Self::CreativeDesigner, false) => "Creativo",
            (Self::Coding, _) => "Coding",
            (Self::ChatManager, _) => "Chats",
        }
    }

    pub(crate) fn icon(self) -> LucideIconName {
        match self {
            Self::BasicTasks => LucideIconName::List,
            Self::CreativeDesigner => LucideIconName::Palette,
            Self::Coding => LucideIconName::SquareTerminal,
            Self::ChatManager => LucideIconName::Users,
        }
    }

    pub(crate) fn guidance(self) -> &'static str {
        match self {
            Self::BasicTasks => {
                "Basic Tasks mode: prioritize clear, practical everyday help — concise checklists, step-by-step plans, quick message drafts, summaries, and actionable reminders."
            }
            Self::CreativeDesigner => {
                "Creative / Designer mode: bring strong visual design craft and creative direction — explore fresh concepts, typography, layout hierarchy, color harmony, copy polish, and inventive options."
            }
            Self::Coding => {
                "Coding mode: focus on clean, accurate software engineering — concise technical reasoning, idiomatic code, edge-case awareness, clear debugging, and verifiable solutions."
            }
            Self::ChatManager => {
                "Chat Manager mode (STRICT OPT-IN): ONLY inspect, dispatch, steer, or stop other Cockpit chats when the user explicitly asks to delegate, split tasks across chats, check other chats, or run work in parallel. NEVER mix unrelated chats or touch other chats unprompted — answer normal questions directly here. When asked to delegate, call `cockpit_offload` via `cockpit_execute`: `action:'digest'` ($0 compact chat status), `action:'dispatch_local'` (single chat or `batch:[{prompt,project?,title?,model?,effort?}]`, max 4, always `focus:false` with clear distinct titles/projects so chats never mix), `action:'steer_local'` (redirect a live chat), or `action:'stop_local'` (halt a chat). Reply with concise bullet reports."
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PetPresetState {
    #[serde(default)]
    pub basic_tasks: bool,
    #[serde(default)]
    pub creative_designer: bool,
    #[serde(default)]
    pub coding: bool,
    #[serde(default)]
    pub chat_manager: bool,
}

impl Global for PetPresetState {}

impl PetPresetState {
    fn storage_path() -> PathBuf {
        orchestrator_runtime::skills::app_data_dir().join(PRESETS_FILE)
    }

    pub(crate) fn load() -> Self {
        let Ok(bytes) = std::fs::read(Self::storage_path()) else {
            return Self::default();
        };
        serde_json::from_slice(&bytes).unwrap_or_default()
    }

    pub(crate) fn save(&self) {
        let path = Self::storage_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(bytes) = serde_json::to_vec_pretty(self) {
            let _ = std::fs::write(path, bytes);
        }
    }

    pub(crate) fn is_active(&self, preset: PetPreset) -> bool {
        match preset {
            PetPreset::BasicTasks => self.basic_tasks,
            PetPreset::CreativeDesigner => self.creative_designer,
            PetPreset::Coding => self.coding,
            PetPreset::ChatManager => self.chat_manager,
        }
    }

    pub(crate) fn toggle(&mut self, preset: PetPreset) {
        match preset {
            PetPreset::BasicTasks => self.basic_tasks = !self.basic_tasks,
            PetPreset::CreativeDesigner => self.creative_designer = !self.creative_designer,
            PetPreset::Coding => self.coding = !self.coding,
            PetPreset::ChatManager => self.chat_manager = !self.chat_manager,
        }
    }

    #[allow(dead_code)]
    pub(crate) fn any_active(&self) -> bool {
        self.basic_tasks || self.creative_designer || self.coding || self.chat_manager
    }

    pub(crate) fn active_id_tag(&self) -> Option<String> {
        let active: Vec<&'static str> = PetPreset::ALL
            .into_iter()
            .filter(|p| self.is_active(*p))
            .map(PetPreset::id)
            .collect();
        if active.is_empty() {
            None
        } else {
            Some(format!("pet:{}", active.join("+")))
        }
    }

    pub(crate) fn prompt_guidance(&self) -> Option<String> {
        let lines: Vec<&'static str> = PetPreset::ALL
            .into_iter()
            .filter(|p| self.is_active(*p))
            .map(PetPreset::guidance)
            .collect();
        if lines.is_empty() {
            return None;
        }
        Some(format!(
            "[Active Companion Presets]\n{}",
            lines
                .into_iter()
                .map(|line| format!("- {line}"))
                .collect::<Vec<_>>()
                .join("\n")
        ))
    }

    /// Maps active presets to an expressive visual pose when the pet is idle.
    pub(crate) fn visual_pose(&self) -> Option<&'static str> {
        if self.coding {
            Some("coding")
        } else if self.creative_designer {
            Some("creative")
        } else if self.basic_tasks || self.chat_manager {
            Some("basic")
        } else {
            None
        }
    }
}

/// Ensures the global `PetPresetState` is loaded from disk on first access.
pub(crate) fn current_presets(cx: &gpui::App) -> PetPresetState {
    if cx.has_global::<PetPresetState>() {
        *cx.global::<PetPresetState>()
    } else {
        PetPresetState::load()
    }
}

pub(crate) fn toggle_global_preset(preset: PetPreset, cx: &mut gpui::App) -> PetPresetState {
    if !cx.has_global::<PetPresetState>() {
        cx.set_global(PetPresetState::load());
    }
    let next = {
        let state = cx.global_mut::<PetPresetState>();
        state.toggle(preset);
        state.save();
        *state
    };
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_toggle_independently_and_combine_prompt_guidance() {
        let mut state = PetPresetState::default();
        assert!(!state.any_active());
        assert_eq!(state.prompt_guidance(), None);
        assert_eq!(state.visual_pose(), None);

        state.toggle(PetPreset::BasicTasks);
        assert!(state.is_active(PetPreset::BasicTasks));
        assert_eq!(state.visual_pose(), Some("basic"));
        assert_eq!(state.active_id_tag().as_deref(), Some("pet:basic_tasks"));
        assert!(
            state
                .prompt_guidance()
                .unwrap()
                .contains("Basic Tasks mode")
        );

        state.toggle(PetPreset::CreativeDesigner);
        assert!(state.is_active(PetPreset::BasicTasks));
        assert!(state.is_active(PetPreset::CreativeDesigner));
        assert_eq!(state.visual_pose(), Some("creative"));
        assert_eq!(
            state.active_id_tag().as_deref(),
            Some("pet:basic_tasks+creative_designer")
        );
        let combined = state.prompt_guidance().unwrap();
        assert!(combined.contains("Basic Tasks mode"));
        assert!(combined.contains("Creative / Designer mode"));

        state.toggle(PetPreset::Coding);
        assert_eq!(state.visual_pose(), Some("coding"));
        assert!(state.prompt_guidance().unwrap().contains("Coding mode"));

        state.toggle(PetPreset::ChatManager);
        assert!(state.is_active(PetPreset::ChatManager));
        let mgr_guidance = state.prompt_guidance().unwrap();
        assert!(mgr_guidance.contains("STRICT OPT-IN"));
        assert!(mgr_guidance.contains("NEVER mix unrelated chats"));

        state.toggle(PetPreset::ChatManager);
        state.toggle(PetPreset::Coding);
        state.toggle(PetPreset::CreativeDesigner);
        state.toggle(PetPreset::BasicTasks);
        assert!(!state.any_active());
        assert_eq!(state.prompt_guidance(), None);
    }
}
