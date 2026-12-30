//! Pruebas unitarias de `pc_control` (mapeo de coordenadas, atajos, diff RGB y UIA).

use super::*;

#[test]
fn maps_scaled_screenshot_coordinates_and_hotkeys() {
    let (sx, sy) = map_image_to_screen(640.0, 360.0, 1280, 720, 0, 0, 1920, 1080);
    assert_eq!((sx, sy), (960, 540));

    assert_eq!(map_normalized_1000_to_screen(500.0, 250.0, 0, 0, 1920, 1080), (960, 270));
    assert_eq!(map_normalized_1000_to_screen(0.0, 1000.0, -1920, 0, 3840, 1080), (-1920, 1080));
    assert_eq!(map_normalized_1000_to_screen(1500.0, -50.0, 0, 0, 1000, 500), (1000, 0));

    let vks = parse_hotkey_vks("ctrl+shift+s").unwrap();
    assert_eq!(vks, vec![0x11, 0x10, b'S' as u16]);
}

#[test]
fn computes_rgb_diff_bbox_and_detects_unchanged_frames() {
    let w = 100u32;
    let h = 100u32;
    let prev = vec![20u8; (w * h * 3) as usize];
    let mut curr = prev.clone();

    let same = compute_rgb_diff_bbox(&prev, &curr, w, h, 18).unwrap();
    assert_eq!(same.4, 0.0);

    for y in 30..40 {
        for x in 40..50 {
            let i = ((y * w + x) * 3) as usize;
            curr[i] = 240;
            curr[i + 1] = 240;
            curr[i + 2] = 240;
        }
    }
    let (bx, by, bw, bh, pct) = compute_rgb_diff_bbox(&prev, &curr, w, h, 18).unwrap();
    assert!(pct > 0.5 && pct < 5.0, "pct={pct}");
    assert!(bx <= 40 && by <= 30 && bx + bw >= 50 && by + bh >= 40);
}

#[test]
fn semantic_ui_node_resolver_prefers_exact_interactive_match() {
    let nodes = vec![
        UiControlNode {
            id: 1,
            control_type: "Text".into(),
            name: "Exportar video".into(),
            automation_id: "".into(),
            x: 0,
            y: 0,
            width: 80,
            height: 20,
            cx: 40,
            cy: 10,
        },
        UiControlNode {
            id: 2,
            control_type: "Button".into(),
            name: "Exportar".into(),
            automation_id: "btnExport".into(),
            x: 100,
            y: 200,
            width: 120,
            height: 36,
            cx: 160,
            cy: 218,
        },
    ];
    let picked = find_best_ui_node(&nodes, "Exportar", None).expect("match");
    assert_eq!(picked.id, 2);
    assert_eq!((picked.cx, picked.cy), (160, 218));

    // macOS AX (`TextField`) & Linux AT-SPI2 (`PushButton`) interactive tie-breaking
    let unix_nodes = vec![
        UiControlNode {
            id: 10,
            control_type: "Label".into(),
            name: "Guardar".into(),
            automation_id: "".into(),
            x: 0, y: 0, width: 60, height: 20, cx: 30, cy: 10,
        },
        UiControlNode {
            id: 11,
            control_type: "PushButton".into(),
            name: "Guardar".into(),
            automation_id: "".into(),
            x: 80, y: 20, width: 90, height: 30, cx: 125, cy: 35,
        },
    ];
    let picked_unix = find_best_ui_node(&unix_nodes, "Guardar", None).expect("unix match");
    assert_eq!(picked_unix.id, 11);

    // Numeric ref IDs (`#11`, `[10]`, `ref:11`) resolve directly without fuzzy matching.
    assert_eq!(parse_element_ref_id("#11"), Some(11));
    assert_eq!(parse_element_ref_id("[10]"), Some(10));
    assert_eq!(parse_element_ref_id("ref:2"), Some(2));
    assert_eq!(parse_element_ref_id("Guardar"), None);
    assert_eq!(find_best_ui_node(&unix_nodes, "#10", None).unwrap().id, 10);

    // Sensitive & destructive safety gates.
    assert!(is_sensitive_control("AXSecureTextField", "Input", ""));
    assert!(is_sensitive_control("Edit", "Password", ""));
    assert!(!is_sensitive_control("Edit", "Search repositories", ""));
    assert!(is_destructive_target("Delete permanently", "click"));
    assert!(is_destructive_target("Pay now ($49)", "click"));
    assert!(!is_destructive_target("Delete permanently", "hover"));
    assert!(!is_destructive_target("Save draft", "click"));
}

#[cfg(target_os = "windows")]
#[test]
fn console_class_matcher_excludes_windows_terminal() {
    assert!(win_windows::is_console_window_class("ConsoleWindowClass"));
    assert!(win_windows::is_console_window_class("PseudoConsoleWindow"));
    assert!(!win_windows::is_console_window_class("CASCADIA_HOSTING_WINDOW_CLASS"));
}

#[cfg(target_os = "windows")]
#[test]
fn console_ownership_requires_a_cockpit_or_explicit_process_root() {
    let cockpit = std::process::id();
    let mut pids = (100..).filter(|&pid| pid != cockpit);
    let [agent, agent_console, explorer, external_cli, external_console] =
        std::array::from_fn(|_| pids.next().unwrap());
    let parents = [
        (agent, cockpit),
        (agent_console, agent),
        (explorer, 0),
        (external_cli, explorer),
        (external_console, external_cli),
    ]
    .into();

    let trusts_parent = |_, _| true;
    let owns = |pid, roots: &[u32]| {
        win_windows::is_pid_descendant(pid, roots, &parents, trusts_parent)
    };
    assert!(owns(agent_console, &[]));
    assert!(!owns(external_cli, &[]));
    assert!(!owns(external_console, &[agent]));
    assert!(owns(external_console, &[external_cli]));
    assert!(!owns(0, &[0]));
    assert!(!win_windows::is_pid_descendant(
        agent_console,
        &[],
        &parents,
        |_, parent| parent != agent,
    ));
}

#[cfg(target_os = "windows")]
#[test]
fn external_console_allowlist_exempts_user_terminal_and_conhost_without_affecting_agents() {
    let cockpit = std::process::id();
    let parents: std::collections::HashMap<u32, u32> = [
        (4001, cockpit), // user external powershell
        (4002, 4001),    // conhost owned by external powershell
        (5001, cockpit), // background agent child
        (5002, 5001),    // agent conhost
    ]
    .into();
    let allowed: std::collections::HashMap<u32, Option<u64>> = [(4001, Some(1000))].into();
    let times = |pid| match pid {
        4001 => Some(1000),
        _ => Some(2000),
    };
    assert!(win_windows::is_pid_in_external_allowlist(4001, &allowed, &parents, times));
    assert!(win_windows::is_pid_in_external_allowlist(4002, &allowed, &parents, times));
    assert!(!win_windows::is_pid_in_external_allowlist(5001, &allowed, &parents, times));
    assert!(!win_windows::is_pid_in_external_allowlist(5002, &allowed, &parents, times));
    // Stale PID reuse (different creation time) must NOT stay exempted.
    let reused_time = |_| Some(9999);
    assert!(!win_windows::is_pid_in_external_allowlist(
        4002,
        &allowed,
        &parents,
        reused_time
    ));
}
