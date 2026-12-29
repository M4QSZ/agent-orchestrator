use super::*;
use crate::duotone_icons::{
    SPACE_CODE_DUOTONE_SVG, SPACE_CREATIVE_DUOTONE_SVG, SPACE_FINANCE_DUOTONE_SVG,
    SPACE_GAMES_DUOTONE_SVG, SPACE_GENERAL_DUOTONE_SVG, SPACE_MUSIC_DUOTONE_SVG,
    SPACE_NOTES_DUOTONE_SVG, SPACE_PERSONAL_DUOTONE_SVG, SPACE_RESEARCH_DUOTONE_SVG,
    SPACE_ROCKET_DUOTONE_SVG, SPACE_STUDY_DUOTONE_SVG, SPACE_WORK_DUOTONE_SVG,
};
use crate::readability::ui_px;
use workspace_state::spaces::{Appearance, SpaceMode, Spaces};

mod icons;
mod modal;
mod switcher;

pub(in crate::app) use icons::{
    project_glyph,
    space_display_name,
    space_shortcut_label,
};
use icons::{
    ICONS,
    QUICK_SPACE_TEMPLATES,
    SPACE_ICONS,
    default_icon_key_for_mode,
    resolved_space_icon_key,
    space_icon_svg,
    space_mark,
};

impl AgentCockpitApp {
    pub(in crate::app) fn space_display(
        &self,
    ) -> workspace_state::spaces::ResolvedSpaceDisplay {
        self.spaces.current().resolved_display()
    }

    pub(super) fn in_space(&self, path: &Path) -> bool {
        self.spaces.owner(path) == self.spaces.active
    }

    pub(super) fn visible_chat(&self, th: &ChatThread) -> bool {
        th.is_assistant_bot || self.in_space(&th.working_dir)
    }

    fn loose_dir(&mut self, id: u64) -> PathBuf {
        if id == 0 {
            return general_chat_dir();
        }
        let dir = general_chat_dir().join(format!("space-{id}"));
        let _ = std::fs::create_dir_all(&dir);
        self.spaces.assign(&dir, id);
        dir
    }

    pub(super) fn space_chat_dir(&mut self) -> PathBuf {
        self.loose_dir(self.spaces.active)
    }

    pub(super) fn space_snapshot(&self) -> Spaces {
        let mut spaces = self.spaces.clone();
        let current = spaces.current_mut();
        current.theme = Some(Appearance {
            preset: self.theme_preset.id().into(),
            mono: self.theme_monochrome_accent,
            contrast: self.theme_high_contrast,
            glass: self.theme_glass,
            opacity: self.theme_glass_opacity_pct,
        });
        if self.in_space(&self.working_dir)
            && !self.active_thread_ref().is_some_and(|t| t.is_assistant_bot)
        {
            current.last_chat = self.active_thread.map(|id| id.to_string());
            current.last_dir = Some(self.working_dir.display().to_string());
        }
        spaces
    }

    pub(super) fn load_space_fields(&self, window: &mut Window, cx: &mut Context<Self>) {
        let space = self.spaces.current();
        let display = space_display_name(space, self.ui_language);
        self.space_name
            .update(cx, |i, cx| i.set_value(display, window, cx));
        let icon_val = resolved_space_icon_key(&space.icon, &space.name, Some(space.mode))
            .map(|k| format!(":{k}"))
            .unwrap_or_else(|| space.icon.clone());
        self.space_icon
            .update(cx, |i, cx| i.set_value(icon_val, window, cx));
        self.space_rules
            .update(cx, |i, cx| i.set_value(space.rules.clone(), window, cx));
    }

    pub(in crate::app) fn open_spaces_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.load_space_fields(window, cx);
        self.spaces_modal_tab = SpacesModalTab::Modes;
        self.modal_standalone = false;
        self.active_modal = Some(ActiveModal::Spaces);
        cx.notify();
    }

    pub(super) fn activate_or_create_space_mode(
        &mut self,
        mode: SpaceMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target_id = if let Some(id) = self.spaces.items.iter().find(|s| s.mode == mode).map(|s| s.id) {
            id
        } else {
            let (name, icon, default_perm) = match mode {
                SpaceMode::SimpleChat => (
                    "Chat",
                    ":personal",
                    Some(orchestrator_core::PermissionProfile::SafeReadOnly),
                ),
                SpaceMode::Work => (
                    "Work",
                    ":work",
                    Some(orchestrator_core::PermissionProfile::AcceptEdits),
                ),
                SpaceMode::Creative => (
                    "Creative",
                    ":creative",
                    Some(orchestrator_core::PermissionProfile::AcceptEdits),
                ),
                SpaceMode::Programming => ("Code", ":code", None),
            };
            self.spaces
                .create_with_mode(name.into(), icon.into(), mode, default_perm)
        };
        if target_id != self.spaces.active {
            self.change_space_internal(target_id, false, true, window, cx);
        }
        self.set_simple_mode(mode.is_simple(), cx);
    }

    fn save_space_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let s = self.spaces.current_mut();
        let name = self
            .space_name
            .read(cx)
            .value()
            .trim()
            .chars()
            .take(48)
            .collect::<String>();
        if !name.is_empty() {
            s.name = name;
        }
        let icon = self
            .space_icon
            .read(cx)
            .value()
            .trim()
            .chars()
            .take(12)
            .collect::<String>();
        let fallback_icon = format!(":{}", default_icon_key_for_mode(s.mode));
        s.icon = if icon.is_empty() { fallback_icon } else { icon };
        s.rules = self.space_rules.read(cx).value().trim().to_owned();
        self.load_space_fields(window, cx);
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(super) fn change_space(
        &mut self,
        id: u64,
        take_current: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_space_internal(id, take_current, false, window, cx);
    }

    fn change_space_internal(
        &mut self,
        id: u64,
        take_current: bool,
        keep_modal: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if id == self.spaces.active || self.spaces.get(id).is_none() {
            return;
        }
        self.spaces = self.space_snapshot();
        let dest = self.spaces.get(id).unwrap().clone();
        if take_current {
            if self
                .active_thread_ref()
                .is_some_and(|th| th.is_assistant_bot)
            {
                return;
            }
            if is_general_chat_dir(&self.working_dir) {
                let Some(tid) = self.active_thread else {
                    return;
                };
                if self.active_thread_ref().is_some_and(|t| t.is_running()) {
                    return;
                }
                let dir = self.loose_dir(id);
                self.move_thread_to_dir(tid, dir, cx);
            } else {
                self.spaces.assign(&self.working_dir, id);
                for th in self.threads.iter_mut().filter(|t| !t.is_assistant_bot && t.working_dir == self.working_dir) {
                    th.cli_sessions = [None, None, None, None];
                    th.compact_pending = !th.turns.is_empty();
                }
            }
        }
        self.spaces.active = id;
        orchestrator_runtime::ui_sounds::play(
            orchestrator_runtime::ui_sounds::SoundCue::SpaceSwitch,
        );
        orchestrator_runtime::ui_sounds::suppress_nav_for_ms(160);
        self.project_hub_dir = None;
        if !keep_modal {
            self.active_modal = None;
        }
        self.simple_mode = dest.mode.is_simple();
        if !dest.mode.is_programming() {
            self.model_picker_options = false;
        }
        if let Some(perm) = dest.default_permission {
            self.default_access = perm;
        }
        if !take_current {
            let last = dest
                .last_chat
                .as_deref()
                .and_then(AgentId::from_uuid_str)
                .filter(|tid| {
                    self.threads.iter().any(|t| {
                        t.id == *tid
                            && !t.is_trashed()
                            && !t.archived
                            && self.in_space(&t.working_dir)
                    })
                });
            if let Some(tid) = last {
                if dest.mode.is_simple() {
                    let fallback = self.space_chat_dir();
                    if let Some(th) = self.threads.iter_mut().find(|t| t.id == tid)
                        && !usable_working_dir(&th.working_dir)
                    {
                        th.working_dir = fallback;
                    }
                }
                self.switch_to_thread(tid, window, cx);
            } else {
                let dir = if dest.mode.is_simple() {
                    self.space_chat_dir()
                } else {
                    dest.last_dir
                        .map(PathBuf::from)
                        .filter(|p| self.in_space(p) && usable_working_dir(p))
                        .or_else(|| {
                            self.open_projects
                                .iter()
                                .find(|p| self.in_space(p) && usable_working_dir(p))
                                .cloned()
                        })
                        .unwrap_or_else(|| self.space_chat_dir())
                };
                self.new_chat_in_folder(dir, window, cx);
            }
        }
        if let Some(theme) = dest.theme {
            self.set_theme_full(
                crate::theme::ThemePreset::from_id(&theme.preset),
                theme.mono,
                theme.contrast,
                theme.glass,
                theme.opacity,
                window,
                cx,
            );
        }
        self.load_space_fields(window, cx);
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(super) fn switch_space_by_index(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(id) = self.spaces.items.get(index).map(|s| s.id) else {
            return false;
        };
        if id != self.spaces.active {
            self.change_space(id, false, window, cx);
        }
        true
    }

    pub(super) fn cycle_space(
        &mut self,
        delta: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let len = self.spaces.items.len();
        if len <= 1 {
            return false;
        }
        let active_ix = self
            .spaces
            .items
            .iter()
            .position(|s| s.id == self.spaces.active)
            .unwrap_or(0);
        let next_ix = (active_ix as isize + delta).rem_euclid(len as isize) as usize;
        self.switch_space_by_index(next_ix, window, cx)
    }
}
