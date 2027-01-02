//! Only the OS window / application icon is personalized. The theme,
//! workspace snapshots and in-product brand assets stay independent.
mod catalog;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
mod picker;
#[cfg(test)]
mod tests;
#[cfg(windows)]
pub mod windows;

use gpui::{App, Global, Image, Window, WindowOptions};
use std::{cell::OnceCell, path::PathBuf, sync::Arc};

pub use picker::picker;
type Icons = [&'static [u8]; 7];

#[derive(Default, Clone, Copy, Debug, PartialEq)]
enum Notice {
    #[default]
    Ready,
    #[cfg(target_os = "linux")]
    Relaunch,
    ApplyFailed,
    SaveFailed,
}

struct State {
    selected: usize,
    icons: Icons,
    path: PathBuf,
    previews: OnceCell<[Arc<Image>; 7]>,
    notice: Notice,
}

impl Global for State {}

impl State {
    fn load(icons: Icons, folder: PathBuf) -> Self {
        let path = folder.join("app-icon.txt");
        Self {
            selected: catalog::read(&path),
            path,
            icons,
            previews: OnceCell::new(),
            notice: Notice::Ready,
        }
    }

    fn choose(&mut self, next: usize, mut apply: impl FnMut(usize, Icons) -> Result<Notice, ()>) {
        if next == self.selected && self.notice != Notice::SaveFailed {
            return;
        }
        let Ok(notice) = apply(next, self.icons) else {
            self.notice = Notice::ApplyFailed;
            return;
        };
        if !catalog::save(&self.path, next) {
            // Restore the visible icon too if persistence failed.
            if apply(self.selected, self.icons).is_err() {
                self.selected = next;
            }
            self.notice = Notice::SaveFailed;
            return;
        }
        self.selected = next;
        self.notice = notice;
    }
}

fn change(index: usize, icons: Icons, _window: Option<&Window>) -> Result<Notice, ()> {
    #[cfg(target_os = "macos")]
    return macos::apply(index, icons);
    #[cfg(windows)]
    return windows::apply(index, icons, _window);
    #[cfg(target_os = "linux")]
    return linux::apply(icons[index], _window.ok_or(())?);
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    Err(())
}

pub fn configure(options: &mut WindowOptions, cx: &mut App) {
    let folder = orchestrator_runtime::skills::app_data_dir();
    let mut state = State::load(catalog::COCKPIT, folder);
    #[cfg(target_os = "linux")]
    {
        // GPUI sets the X11 property or Wayland toplevel icon on creation.
        if let Ok(bitmap) = linux::decode(state.icons[state.selected]) {
            options.icon = Some(Arc::new(bitmap));
        } else {
            state.selected = 0;
            state.notice = Notice::ApplyFailed;
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = options;
        if state.selected != 0 && change(state.selected, state.icons, None).is_err() {
            state.selected = 0;
            state.notice = Notice::ApplyFailed;
        }
    }
    cx.set_global(state);
}
