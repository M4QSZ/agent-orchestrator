use super::plan;
use std::fs;

#[test]
fn separate_checks_for_nested_workspace_and_main_project() {
    let root = std::env::temp_dir().join(format!("cockpit-nested-gate-{}", std::process::id()));
    let nested = root.join(".cockpit/gpui-verify");
    for (dir, name) in [
        (&root, "orchestrator-ui"),
        (&nested, "settings-verification"),
    ] {
        fs::create_dir_all(dir.join("crates/ui/src")).unwrap();
        fs::write(
            dir.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/ui\"]\n",
        )
        .unwrap();
        fs::write(
            dir.join("crates/ui/Cargo.toml"),
            format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n"),
        )
        .unwrap();
        fs::write(dir.join("crates/ui/src/main.rs"), "fn main() {}").unwrap();
    }

    let inner = ".cockpit/gpui-verify/crates/ui/src/main.rs".to_string();
    let outer = root
        .join("crates/ui/src/main.rs")
        .to_string_lossy()
        .into_owned();
    let checks = plan(&root, &root, &[inner.clone(), outer, inner.clone()]);
    assert_eq!(checks.len(), 2);
    for (dir, package) in [
        (&root, "orchestrator-ui"),
        (&nested, "settings-verification"),
    ] {
        let (_, args) = checks
            .iter()
            .find(|(path, _)| path.canonicalize().unwrap() == dir.canonicalize().unwrap())
            .unwrap();
        assert_eq!(args, &["check", "-p", package, "-q", "-j", "2"]);
    }

    let only_nested = plan(&root, &root, &[inner]);
    assert_eq!(only_nested.len(), 1);
    assert_eq!(
        only_nested[0].0.canonicalize().unwrap(),
        nested.canonicalize().unwrap()
    );
    assert_eq!(only_nested[0].1[2], "settings-verification");
    fs::remove_dir_all(root).unwrap();
}
