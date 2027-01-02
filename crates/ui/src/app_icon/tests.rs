use super::{Icons, Notice, State, catalog};
use std::path::PathBuf;

fn scratch(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "{}-{label}-{}",
        env!("CARGO_PKG_NAME"),
        std::process::id()
    ))
}

fn assert_catalog(icons: Icons) {
    let original = image::load_from_memory(icons[0]).unwrap().into_rgba8();
    for (i, bytes) in icons.iter().enumerate().skip(1) {
        let finish = image::load_from_memory(bytes).unwrap().into_rgba8();
        assert_eq!(finish.dimensions(), original.dimensions());
        assert!(
            finish
                .pixels()
                .zip(original.pixels())
                .all(|(a, b)| a[3] == b[3])
        );
        assert!(!icons[..i].contains(bytes));
    }
}

#[test]
fn every_finish_preserves_the_original_silhouette() {
    assert_catalog(catalog::COCKPIT);
}

#[test]
fn the_preference_survives_relaunch_and_original_resets_it() {
    let root = scratch("roundtrip");
    std::fs::create_dir_all(&root).unwrap();
    let icons = catalog::COCKPIT;
    let mut state = State::load(icons, root.clone());
    std::fs::write(&state.path, "obsolete").unwrap();
    assert_eq!(catalog::read(&state.path), 0);
    for next in [1, 2, 3, 4, 5, 6, 0] {
        state.choose(next, |i, assets| {
            assert_eq!(assets[i], icons[next]);
            Ok(Notice::Ready)
        });
        state = State::load(icons, root.clone());
        assert_eq!(state.selected, next);
    }
    std::fs::remove_file(state.path).unwrap();
    std::fs::remove_dir(root).unwrap();
}

#[test]
fn failed_changes_restore_the_visible_and_saved_selection() {
    let root = scratch("failure");
    let mut state = State::load(catalog::COCKPIT, root.clone());
    state.choose(2, |_, _| Err(()));
    assert_eq!(state.notice, Notice::ApplyFailed);
    assert!(!state.path.exists());

    // A directory at the preference path makes atomic replacement fail.
    std::fs::create_dir_all(&state.path).unwrap();
    let mut applied = Vec::new();
    state.choose(6, |index, _| {
        applied.push(index);
        Ok(Notice::Ready)
    });
    assert_eq!(applied, vec![6, 0]);
    assert_eq!(state.selected, 0);
    assert_eq!(state.notice, Notice::SaveFailed);
    std::fs::remove_dir(state.path).unwrap();
    std::fs::remove_dir(root).unwrap();
}
