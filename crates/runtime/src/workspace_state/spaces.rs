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
    #[serde(default = "enabled")]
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
            persistent: true,
            show_in_slider: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn project_icons_survive_workspace_reload_without_changing_space() {
        let mut spaces = Spaces::default().restore();
        spaces.project_icons.insert("demo".into(), "flame".into());
        let restored: Spaces = serde_json::from_str(&serde_json::to_string(&spaces).unwrap()).unwrap();
        assert_eq!(restored.project_icons["demo"], "flame");
        assert_eq!(restored.owner(Path::new("demo")), 0);
        assert!(!restored.project_icons.contains_key("other"));
    }
    #[test]
    fn legacy_workspace_and_space_preferences_round_trip() {
        let legacy: super::super::SavedWorkspaceState = serde_json::from_str("{}").unwrap();
        let mut spaces = legacy.spaces.restore();
        let dir = Path::new("sample-project");
        assert_eq!(spaces.owner(dir), 0);
        let work = spaces.create("Work".into());
        spaces.assign(dir, work);
        spaces.active = work;
        let s = spaces.current_mut();
        s.rules = "Use fictitious data".into();
        s.icon = "🌿".into();
        s.persistent = false;
        s.theme = Some(Appearance {
            preset: "tokyo-night".into(),
            mono: false,
            contrast: true,
            glass: true,
            opacity: 70,
        });
        let saved = serde_json::to_string(&spaces).unwrap();
        let mut restored = serde_json::from_str::<Spaces>(&saved).unwrap().restore();
        assert_eq!(restored.owner(dir), work);
        assert_eq!(restored.current().icon, "🌿");
        assert_eq!(restored.current().theme, spaces.current().theme);
        assert!(!restored.current().persistent);
        restored.active = 0;
        assert!(restored.current().rules.is_empty());
        assert!(restored.current().persistent);
        assert_eq!(restored.owner(Path::new("other")), 0);
    }

    #[test]
    fn space_mode_and_default_permission_round_trip_and_delete() {
        let mut spaces = Spaces::default().restore();
        assert_eq!(spaces.current().mode, SpaceMode::Programming);
        let chat_id = spaces.create_with_mode(
            "Chat".into(),
            ":personal".into(),
            SpaceMode::SimpleChat,
            Some(orchestrator_core::PermissionProfile::SafeReadOnly),
        );
        let work_id = spaces.create_with_mode(
            "Trabajo".into(),
            ":work".into(),
            SpaceMode::Work,
            Some(orchestrator_core::PermissionProfile::AcceptEdits),
        );
        let dir = Path::new("work-docs");
        spaces.assign(dir, work_id);
        spaces.active = work_id;
        let saved = serde_json::to_string(&spaces).unwrap();
        let mut restored = serde_json::from_str::<Spaces>(&saved).unwrap().restore();
        assert_eq!(restored.get(chat_id).unwrap().mode, SpaceMode::SimpleChat);
        assert_eq!(
            restored.get(chat_id).unwrap().default_permission,
            Some(orchestrator_core::PermissionProfile::SafeReadOnly)
        );
        assert_eq!(restored.current().mode, SpaceMode::Work);
        assert_eq!(
            restored.current().default_permission,
            Some(orchestrator_core::PermissionProfile::AcceptEdits)
        );
        assert!(restored.delete(work_id));
        assert!(!restored.delete(0));
        assert_eq!(restored.active, 0);
        assert_eq!(restored.owner(dir), 0);
    }

    #[test]
    fn restore_seeds_chat_work_code_order_and_respects_slider_visibility_and_reorder() {
        let mut spaces = Spaces::default().restore();
        assert!(spaces.core_seeded);
        assert_eq!(spaces.items.len(), 3);
        assert_eq!(spaces.items[0].mode, SpaceMode::SimpleChat);
        assert!(!spaces.items[0].mode.is_programming());
        assert_eq!(spaces.items[1].mode, SpaceMode::Work);
        assert_eq!(spaces.items[1].name, "Work");
        assert!(!spaces.items[1].mode.is_programming());

        // Legacy saved "Work / Study" name migrates cleanly to "Work" on restore.
        let mut legacy = spaces.clone();
        legacy.items[1].name = "Work / Study".into();
        let migrated = legacy.restore();
        assert_eq!(migrated.items[1].name, "Work");
        assert_eq!(spaces.items[2].id, 0);
        assert_eq!(spaces.items[2].mode, SpaceMode::Programming);
        assert!(spaces.items[2].mode.is_programming());
        assert_eq!(spaces.active, 0);

        let chat_id = spaces.items[0].id;
        let work_id = spaces.items[1].id;
        assert!(spaces.set_show_in_slider(work_id, false));
        assert_eq!(
            spaces.slider_items().iter().map(|s| s.id).collect::<Vec<_>>(),
            vec![chat_id, 0]
        );
        // Active space stays visible in slider even if toggled off, and last visible cannot be hidden.
        assert!(spaces.set_show_in_slider(chat_id, false));
        assert!(!spaces.set_show_in_slider(0, false));

        // Reorder and delete survive restore without re-seeding.
        assert!(spaces.move_item(0, -1));
        assert_eq!(spaces.items[1].id, 0);
        assert!(spaces.delete(work_id));
        let saved = serde_json::to_string(&spaces).unwrap();
        let restored = serde_json::from_str::<Spaces>(&saved).unwrap().restore();
        assert_eq!(restored.items.len(), 2);
        assert!(restored.get(work_id).is_none());
        assert_eq!(restored.items[1].id, 0);
    }

    #[test]
    fn space_display_prefs_resolve_defaults_per_mode_and_support_overrides() {
        let chat = SpaceMode::SimpleChat.default_display();
        assert!(!chat.advanced_model_picker);
        assert!(!chat.permissions_and_skills);
        assert!(!chat.tool_activity_and_subagents);
        assert!(!chat.dev_panels_and_bugs);
        assert!(!chat.raw_console_and_tech_errors);

        let work = SpaceMode::Work.default_display();
        assert!(work.advanced_model_picker);
        assert!(work.permissions_and_skills);
        assert!(work.tool_activity_and_subagents);
        assert!(work.analyzed_and_diffs);
        assert!(!work.raw_console_and_tech_errors);
        assert!(!work.dev_panels_and_bugs);
        assert!(work.timeline_and_projects);

        let code = SpaceMode::Programming.default_display();
        assert!(code.raw_console_and_tech_errors);
        assert!(code.dev_panels_and_bugs);

        let mut prefs = SpaceDisplayPrefs::default();
        assert!(!prefs.has_overrides());
        prefs.dev_panels_and_bugs = Some(true);
        prefs.raw_console_and_tech_errors = Some(true);
        assert!(prefs.has_overrides());
        let resolved = prefs.resolve(SpaceMode::Work);
        assert!(resolved.dev_panels_and_bugs);
        assert!(resolved.raw_console_and_tech_errors);

        let saved = serde_json::to_string(&prefs).unwrap();
        let loaded: SpaceDisplayPrefs = serde_json::from_str(&saved).unwrap();
        assert_eq!(loaded, prefs);

        prefs.reset();
        assert!(!prefs.has_overrides());
        assert_eq!(prefs.resolve(SpaceMode::Work), work);
    }

    #[test]
    fn creative_space_mode_round_trip_and_default_display() {
        assert!(SpaceMode::Creative.is_creative());
        assert!(!SpaceMode::Creative.is_simple());
        assert!(!SpaceMode::Creative.is_programming());
        assert!(!SpaceMode::Work.is_creative());

        let creative = SpaceMode::Creative.default_display();
        assert!(creative.advanced_model_picker);
        assert!(creative.permissions_and_skills);
        assert!(creative.tool_activity_and_subagents);
        assert!(!creative.analyzed_and_diffs);
        assert!(!creative.raw_console_and_tech_errors);
        assert!(!creative.dev_panels_and_bugs);
        assert!(creative.timeline_and_projects);

        let json = serde_json::to_string(&SpaceMode::Creative).unwrap();
        assert_eq!(json, "\"creative\"");
        assert_eq!(
            serde_json::from_str::<SpaceMode>(&json).unwrap(),
            SpaceMode::Creative
        );

        let mut spaces = Spaces::default().restore();
        let id = spaces.create_with_mode(
            "Creative".into(),
            ":creative".into(),
            SpaceMode::Creative,
            Some(orchestrator_core::PermissionProfile::AcceptEdits),
        );
        spaces.active = id;
        let saved = serde_json::to_string(&spaces).unwrap();
        let restored = serde_json::from_str::<Spaces>(&saved).unwrap().restore();
        assert_eq!(restored.current().mode, SpaceMode::Creative);
        assert_eq!(restored.current().resolved_display(), creative);
    }
}
