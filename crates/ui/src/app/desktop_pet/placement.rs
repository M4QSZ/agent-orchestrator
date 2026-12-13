//! Desktop companions share launch positions across Cockpit and Cluster.
//! Hold the OS lock for the lifetime of the view, not the stale window handle.
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};

pub(super) struct Slot(File);

impl Drop for Slot {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

pub(super) fn reserve(root: Option<&Path>, fallback: usize) -> (usize, Option<Slot>) {
    let Some(root) = root else {
        return (fallback, None);
    };
    let dir = root.join("companion-slots-v1");
    if fs::create_dir_all(&dir).is_ok() {
        for index in 0..128 {
            let Ok(file) = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .open(dir.join(format!("{index}.lock")))
            else {
                break;
            };
            match file.try_lock() {
                Ok(()) => return (index, Some(Slot(file))),
                Err(std::fs::TryLockError::WouldBlock) => continue,
                Err(_) => break,
            }
        }
    }
    (fallback, None)
}

// Only visibility and pin state. A marker can never start a conversation.
pub(super) struct Preference(Option<PathBuf>);

impl Preference {
    pub(super) fn new(root: Option<&Path>, namespace: &str, profile: u64) -> Self {
        Self(root.map(|p| {
            p.join("companion-windows-v1")
                .join(format!("{namespace}-{profile}"))
        }))
    }

    pub(super) fn saved(&self) -> Option<bool> {
        match fs::read(self.0.as_ref()?).ok()?.as_slice() {
            b"open" => Some(false),
            b"pinned" => Some(true),
            _ => None,
        }
    }

    pub(super) fn remember(&self, pinned: bool) -> std::io::Result<()> {
        let Some(path) = &self.0 else { return Ok(()) };
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, if pinned { "pinned" } else { "open" })
    }

    pub(super) fn forget(&self) -> std::io::Result<()> {
        let Some(path) = &self.0 else { return Ok(()) };
        match fs::remove_file(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Preference, reserve};

    struct Fixture(std::path::PathBuf);
    impl Fixture {
        fn new() -> Self {
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path =
                std::env::temp_dir().join(format!("pet-test-{}-{nonce}", std::process::id()));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn both_apps_reuse_only_released_positions() {
        let root = Fixture::new();
        let dir = Some(root.0.as_path());
        let (first, a) = reserve(dir, 0);
        let (second, b) = reserve(dir, 0);
        let (third, c) = reserve(dir, 1);
        assert_eq!([first, second, third], [0, 1, 2]);
        assert!(a.is_some() && b.is_some() && c.is_some());
        drop(b);
        let (next, _lease) = reserve(dir, 3);
        assert_eq!(next, 1);
        assert_eq!(reserve(None, 4).0, 4);
    }

    #[test]
    fn restore_only_the_right_app_account_and_saved_profile() {
        let root = Fixture::new();
        let at = |app, id| Preference::new(Some(root.0.as_path()), app, id);
        at("cockpit", 0).remember(true).unwrap();
        at("cluster-a", 0).remember(false).unwrap();
        at("cluster-a", 7).remember(true).unwrap();
        assert_eq!(at("cluster-b", 0).saved(), None);
        assert_eq!(at("cluster-a", 0).saved(), Some(false));
        at("cluster-a", 0).forget().unwrap();
        assert_eq!(at("cluster-a", 0).saved(), None);
        assert_eq!(at("cluster-a", 7).saved(), Some(true));
        assert_eq!(at("cockpit", 0).saved(), Some(true));
        assert_eq!(at("cockpit", 7).saved(), None);
    }
}
