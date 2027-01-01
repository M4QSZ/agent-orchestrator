//! Local desktop views. Membership never moves project files or partitions assistants.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Spaces {
    pub active: u64,
    pub items: Vec<Space>,
    pub projects: BTreeMap<String, u64>,
    pub project_icons: BTreeMap<String, String>,
    #[serde(default)]
    pub core_seeded: bool,
    #[serde(default)]
    pub persistent_opt_in_migrated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpaceMode {
    SimpleChat,
    Work,
    Creative,
    #[default]
    Programming,
}

impl SpaceMode {
    pub fn is_simple(self) -> bool {
        matches!(self, Self::SimpleChat)
    }

    pub fn is_creative(self) -> bool {
        matches!(self, Self::Creative)
    }

    pub fn is_programming(self) -> bool {
        matches!(self, Self::Programming)
    }

    pub fn default_display(self) -> ResolvedSpaceDisplay {
        match self {
            Self::SimpleChat => ResolvedSpaceDisplay {
                advanced_model_picker: false,
                permissions_and_skills: false,
                tool_activity_and_subagents: false,
                analyzed_and_diffs: false,
                raw_console_and_tech_errors: false,
                dev_panels_and_bugs: false,
                timeline_and_projects: false,
            },
            Self::Work => ResolvedSpaceDisplay {
                advanced_model_picker: true,
                permissions_and_skills: true,
                tool_activity_and_subagents: true,
                analyzed_and_diffs: true,
                raw_console_and_tech_errors: false,
                dev_panels_and_bugs: false,
                timeline_and_projects: true,
            },
            Self::Creative => ResolvedSpaceDisplay {
                advanced_model_picker: true,
                permissions_and_skills: true,
                tool_activity_and_subagents: true,
                analyzed_and_diffs: false,
                raw_console_and_tech_errors: false,
                dev_panels_and_bugs: false,
                timeline_and_projects: true,
            },
            Self::Programming => ResolvedSpaceDisplay {
                advanced_model_picker: true,
                permissions_and_skills: true,
                tool_activity_and_subagents: true,
                analyzed_and_diffs: true,
                raw_console_and_tech_errors: true,
                dev_panels_and_bugs: true,
                timeline_and_projects: true,
            },
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpaceDisplayPrefs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advanced_model_picker: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permissions_and_skills: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_activity_and_subagents: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub analyzed_and_diffs: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_console_and_tech_errors: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dev_panels_and_bugs: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeline_and_projects: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedSpaceDisplay {
    pub advanced_model_picker: bool,
    pub permissions_and_skills: bool,
    pub tool_activity_and_subagents: bool,
    pub analyzed_and_diffs: bool,
    pub raw_console_and_tech_errors: bool,
    pub dev_panels_and_bugs: bool,
    pub timeline_and_projects: bool,
}

impl SpaceDisplayPrefs {
    pub fn resolve(&self, mode: SpaceMode) -> ResolvedSpaceDisplay {
        let base = mode.default_display();
        ResolvedSpaceDisplay {
            advanced_model_picker: self
                .advanced_model_picker
                .unwrap_or(base.advanced_model_picker),
            permissions_and_skills: self
                .permissions_and_skills
                .unwrap_or(base.permissions_and_skills),
            tool_activity_and_subagents: self
                .tool_activity_and_subagents
                .unwrap_or(base.tool_activity_and_subagents),
            analyzed_and_diffs: self.analyzed_and_diffs.unwrap_or(base.analyzed_and_diffs),
            raw_console_and_tech_errors: self
                .raw_console_and_tech_errors
                .unwrap_or(base.raw_console_and_tech_errors),
            dev_panels_and_bugs: self.dev_panels_and_bugs.unwrap_or(base.dev_panels_and_bugs),
            timeline_and_projects: self
                .timeline_and_projects
                .unwrap_or(base.timeline_and_projects),
        }
    }

    pub fn has_overrides(&self) -> bool {
        self.advanced_model_picker.is_some()
            || self.permissions_and_skills.is_some()
            || self.tool_activity_and_subagents.is_some()
            || self.analyzed_and_diffs.is_some()
            || self.raw_console_and_tech_errors.is_some()
            || self.dev_panels_and_bugs.is_some()
            || self.timeline_and_projects.is_some()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Space {
    pub id: u64,
    pub name: String,
    pub icon: String,
    #[serde(default)]
    pub mode: SpaceMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_permission: Option<orchestrator_core::PermissionProfile>,
    #[serde(default)]
    pub display: SpaceDisplayPrefs,
    #[serde(default)]
    pub rules: String,
    #[serde(default)]
    pub theme: Option<Appearance>,
    #[serde(default)]
    pub last_chat: Option<String>,
    #[serde(default)]
    pub last_dir: Option<String>,
    #[serde(default)]
    pub persistent: bool,
    #[serde(default = "enabled")]
    pub show_in_slider: bool,
}

impl Space {
    pub fn resolved_display(&self) -> ResolvedSpaceDisplay {
        self.display.resolve(self.mode)
    }
}

fn enabled() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Appearance {
    pub preset: String,
    pub mono: bool,
    pub contrast: bool,
    pub glass: bool,
    pub opacity: u8,
}

impl Spaces {
    pub fn restore(mut self) -> Self {
        if !self.items.iter().any(|s| s.id == 0) {
            let mut code = Space::new(0, "Code".into());
            code.icon = ":code".into();
            self.items.push(code);
        }
        if !self.core_seeded {
            self.core_seeded = true;
            if let Some(root) = self.items.iter_mut().find(|s| s.id == 0) {
                if root.name.trim().eq_ignore_ascii_case("General")
                    && (root.icon.trim().is_empty() || root.icon == "◈")
                {
                    root.icon = ":code".into();
                }
            }
            if !self.items.iter().any(|s| s.mode == SpaceMode::SimpleChat) {
                self.create_with_mode(
                    "Chat".into(),
                    ":personal".into(),
                    SpaceMode::SimpleChat,
                    Some(orchestrator_core::PermissionProfile::SafeReadOnly),
                );
            }
            if !self.items.iter().any(|s| s.mode == SpaceMode::Work) {
                self.create_with_mode(
                    "Work".into(),
                    ":work".into(),
                    SpaceMode::Work,
                    Some(orchestrator_core::PermissionProfile::AcceptEdits),
                );
            }
            // Place core spaces first in canonical order: Chat -> Work -> Code (id 0), then custom.
            let chat_id = self
                .items
                .iter()
                .find(|s| s.id != 0 && s.mode == SpaceMode::SimpleChat)
                .map(|s| s.id);
            let work_id = self
                .items
                .iter()
                .find(|s| s.id != 0 && Some(s.id) != chat_id && s.mode == SpaceMode::Work)
                .map(|s| s.id);
            let mut ordered = Vec::with_capacity(self.items.len());
            for want in [chat_id, work_id, Some(0)].into_iter().flatten() {
                if let Some(pos) = self.items.iter().position(|s| s.id == want) {
                    ordered.push(self.items.remove(pos));
                }
            }
            ordered.append(&mut self.items);
            self.items = ordered;
        }
        if !self.persistent_opt_in_migrated {
            self.persistent_opt_in_migrated = true;
            for item in &mut self.items {
                item.persistent = false;
            }
        }
        // Migrate legacy combined "Work / Study" default name to standalone "Work".
        for item in &mut self.items {
            if item.mode == SpaceMode::Work {
                let t = item.name.trim();
                if t.eq_ignore_ascii_case("Work / Study")
                    || t.eq_ignore_ascii_case("Trabajo / Estudio")
                    || t.eq_ignore_ascii_case("Work & Study")
                    || t.eq_ignore_ascii_case("Trabajo y Estudio")
                {
                    item.name = "Work".into();
                }
            }
        }
        if self.get(self.active).is_none() {
            self.active = 0;
        }
        if !self.items.iter().any(|s| s.show_in_slider) {
            self.current_mut().show_in_slider = true;
        }
        self
    }

    pub fn get(&self, id: u64) -> Option<&Space> {
        self.items.iter().find(|s| s.id == id)
    }
    pub fn current(&self) -> &Space {
        self.get(self.active).expect("restored active space")
    }
    pub fn current_mut(&mut self) -> &mut Space {
        self.items
            .iter_mut()
            .find(|s| s.id == self.active)
            .expect("restored active space")
    }
    pub fn slider_items(&self) -> Vec<&Space> {
        let mut out: Vec<&Space> = self
            .items
            .iter()
            .filter(|s| s.show_in_slider || s.id == self.active)
            .collect();
        if out.is_empty() {
            out.push(self.current());
        }
        out
    }
    pub fn set_show_in_slider(&mut self, id: u64, show: bool) -> bool {
        if !show {
            let other_visible = self.items.iter().any(|s| s.id != id && s.show_in_slider);
            if !other_visible {
                return false;
            }
        }
        let Some(sp) = self.items.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        if sp.show_in_slider == show {
            return false;
        }
        sp.show_in_slider = show;
        true
    }
    pub fn move_item(&mut self, id: u64, delta: isize) -> bool {
        let Some(ix) = self.items.iter().position(|s| s.id == id) else {
            return false;
        };
        let target = ix as isize + delta;
        if target < 0 || target as usize >= self.items.len() || target as usize == ix {
            return false;
        }
        self.items.swap(ix, target as usize);
        true
    }
    pub fn create(&mut self, name: String) -> u64 {
        let id = self
            .items
            .iter()
            .map(|s| s.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        self.items.push(Space::new(id, name));
        id
    }
    pub fn create_with_mode(
        &mut self,
        name: String,
        icon: String,
        mode: SpaceMode,
        default_permission: Option<orchestrator_core::PermissionProfile>,
    ) -> u64 {
        let id = self.create(name);
        if let Some(sp) = self.items.iter_mut().find(|s| s.id == id) {
            sp.icon = icon;
            sp.mode = mode;
            sp.default_permission = default_permission;
        }
        id
    }
    pub fn delete(&mut self, id: u64) -> bool {
        if id == 0 {
            return false;
        }
        let before = self.items.len();
        self.items.retain(|s| s.id != id);
        if self.items.len() == before {
            return false;
        }
        for owner in self.projects.values_mut() {
            if *owner == id {
                *owner = 0;
            }
        }
        if self.active == id {
            self.active = 0;
        }
        if !self.items.iter().any(|s| s.show_in_slider) {
            self.current_mut().show_in_slider = true;
        }
        true
    }
    pub fn owner(&self, dir: &Path) -> u64 {
        let id = self
            .projects
            .get(dir.to_string_lossy().as_ref())
            .copied()
            .unwrap_or(0);
        if self.get(id).is_some() { id } else { 0 }
    }
    pub fn assign(&mut self, dir: &Path, id: u64) {
        if self.get(id).is_some() {
            self.projects.insert(dir.to_string_lossy().into_owned(), id);
        }
    }
}
impl Space {
    fn new(id: u64, name: String) -> Self {
        Self {
            id,
            name,
            icon: "◈".into(),
            mode: SpaceMode::Programming,
            default_permission: None,
            display: SpaceDisplayPrefs::default(),
            rules: String::new(),
            theme: None,
            last_chat: None,
            last_dir: None,
            persistent: false,
            show_in_slider: true,
        }
    }
}

#[cfg(test)]
#[path = "spaces_tests.rs"]
mod tests;
