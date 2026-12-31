use std::fs;
use std::time::{Duration, SystemTime};

use super::cargo_prune::{
    discover_suite_workspaces, prune_after_release_build, prune_workspace_target_at,
};

#[test]
fn discovers_cockpit_agenda_equipo_and_inertia_workspaces() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("agent-orchestrator");
    let ae = root.join("Agenda-Equipo");
    let inertia = ae.join("inertia");
    for d in [&root, &ae, &inertia] {
        fs::create_dir_all(d).unwrap();
        fs::write(d.join("Cargo.toml"), "[workspace]\n").unwrap();
    }
    let found = discover_suite_workspaces(&root);
    assert_eq!(found, vec![root, ae, inertia]);
}

#[test]
fn prunes_stale_incremental_ephemeral_backups_and_preserves_live_release_exes() {
    let tmp = tempfile::tempdir().unwrap();
    let ws = tmp.path();
    fs::write(ws.join("Cargo.toml"), "[workspace]\n").unwrap();

    let rel = ws.join("target").join("release");
    let inc = rel.join("incremental");
    let deps = rel.join("deps");
    let ephem = ws.join("target").join("stage23-iter2");
    let staging = ws.join(".cockpit").join("release-058");
    for d in [
        inc.join("orchestrator_ui-old1"),
        inc.join("orchestrator_ui-new2"),
        deps.clone(),
        ephem.clone(),
        staging.clone(),
    ] {
        fs::create_dir_all(&d).unwrap();
    }
    fs::write(rel.join("Cockpit.exe"), b"live").unwrap();
    fs::write(rel.join("Cockpit.old.123.exe"), b"old").unwrap();
    fs::write(rel.join("Cockpit.pre-v4.bak"), b"bak").unwrap();
    fs::write(deps.join("stale.rlib"), b"rlib").unwrap();

    let future = SystemTime::now() + Duration::from_secs(7 * 86_400);
    let removed = prune_workspace_target_at(
        ws,
        future,
        Duration::from_secs(60),
        Duration::from_secs(86_400),
        Duration::from_secs(86_400),
        Duration::from_secs(86_400),
        Duration::from_secs(86_400),
    );
    assert!(removed >= 5, "expected stale artifacts removed, got {removed}");
    assert!(rel.join("Cockpit.exe").is_file(), "live release exe must survive");
    assert!(!rel.join("Cockpit.old.123.exe").exists());
    assert!(!rel.join("Cockpit.pre-v4.bak").exists());
    assert!(!deps.join("stale.rlib").exists());
    assert!(!ephem.exists());
    assert!(!staging.exists());
}

#[test]
fn skips_recently_active_cargo_profile_and_prunes_after_release_build() {
    let tmp = tempfile::tempdir().unwrap();
    let ws = tmp.path();
    let rel = ws.join("target").join("release");
    fs::create_dir_all(rel.join("deps")).unwrap();
    fs::create_dir_all(rel.join("incremental").join("crate-aaa")).unwrap();
    fs::write(rel.join("Cockpit.exe"), b"live").unwrap();
    fs::write(rel.join("deps").join("fresh.rlib"), b"rlib").unwrap();

    // Active profile (mtime == now, within 15m grace) is untouched during startup sweep.
    let skipped = prune_workspace_target_at(
        ws,
        SystemTime::now(),
        Duration::from_secs(900),
        Duration::from_secs(3600),
        Duration::from_secs(3600),
        Duration::from_secs(3600),
        Duration::from_secs(3600),
    );
    assert_eq!(skipped, 0);
    assert!(rel.join("deps").join("fresh.rlib").is_file());

    // Low-disk post-release cleanup strips deps/incremental while preserving final Cockpit.exe.
    let pruned = prune_after_release_build(ws, true);
    assert!(pruned >= 2);
    assert!(rel.join("Cockpit.exe").is_file());
    assert!(!rel.join("deps").exists());
}
