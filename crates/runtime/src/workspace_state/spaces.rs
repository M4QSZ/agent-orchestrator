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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Space {
    pub id: u64,
    pub name: String,
    pub icon: String,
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
            self.items.insert(0, Space::new(0, "General".into()));
        }
        if self.get(self.active).is_none() {
            self.active = 0;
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
            rules: String::new(),
            theme: None,
            last_chat: None,
            last_dir: None,
            persistent: true,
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
}
