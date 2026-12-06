//! Pruebas unitarias del parser y ordenamiento del Explorer de Roblox Studio.

use super::*;

#[test]
fn parses_live_studios_and_datamodels() {
    let raw = r#"{"studios":[{"file":"DemoPlace.rbxlx","id":"d3e7bec7-2630-4e0f-bf29-fcb8d1519019","mode":"Edit","name":"DemoPlace.rbxlx","persistedToCloud":false,"state":"- Current Studio Mode: Edit\n- Available DataModels: Edit\n- Focused DataModel in the viewport: Edit"}]}"#;
    let list = parse_studios_payload(raw).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, "d3e7bec7-2630-4e0f-bf29-fcb8d1519019");
    assert_eq!(list[0].focused_datamodel, "Edit");
    assert_eq!(list[0].available_datamodels, vec!["Edit"]);

    let (focused, dms) = parse_state_text(
        "- Current Studio Mode: Play\n- Available DataModels: Client, Server\n- Focused DataModel in the viewport: Client",
    );
    assert_eq!(focused, "Client");
    assert_eq!(dms, vec!["Client", "Server"]);
}

#[test]
fn parses_truncated_game_tree_and_sorts_canonical_services_and_children() {
    let raw = "Note: Output limited to 25 nodes (results truncated)\n\n[\
        {\"fullPath\":\"DemoPlace.rbxlx\",\"name\":\"DemoPlace.rbxlx\",\"className\":\"DataModel\"},\
        {\"fullPath\":\"TimerService\",\"name\":\"TimerService\",\"className\":\"TimerService\"},\
        {\"fullPath\":\"ReplicatedStorage\",\"name\":\"ReplicatedStorage\",\"className\":\"ReplicatedStorage\",\"unexploredChildCount\":12,\"childSummary\":\"12 children\"},\
        {\"fullPath\":\"Workspace\",\"name\":\"Workspace\",\"className\":\"Workspace\",\"unexploredChildCount\":4,\"childSummary\":\"4 children\"}\
    ]";
    let mut root = parse_tree_payload(raw).unwrap();
    sort_root_services(&mut root, false);
    assert_eq!(root.len(), 2);
    assert_eq!(root[0].name, "Workspace");
    assert_eq!(root[1].name, "ReplicatedStorage");
    assert!(root[1].has_children());

    let mut all = parse_tree_payload(raw).unwrap();
    sort_root_services(&mut all, true);
    assert_eq!(all.len(), 3);
    assert_eq!(all[2].name, "TimerService");

    let child_raw = r#"[
        {"fullPath":"ReplicatedStorage","name":"ReplicatedStorage","className":"ReplicatedStorage"},
        {"fullPath":"ReplicatedStorage.Foo","name":"Foo","className":"ModuleScript"},
        {"fullPath":"ReplicatedStorage.Items","name":"Items","className":"Folder","unexploredChildCount":26}
    ]"#;
    let mut kids = parse_tree_payload(child_raw).unwrap();
    sort_children(&mut kids, "ReplicatedStorage");
    assert_eq!(kids.len(), 2);
    assert_eq!(kids[0].name, "Items");
    assert_eq!(
        kids[1].composer_ref(),
        "game.ReplicatedStorage.Foo [ModuleScript]"
    );
}

#[test]
fn parses_inspect_instance_and_formats_compact_snippet() {
    let raw = r#"{
        "name":"ShopSign",
        "className":"MeshPart",
        "path":"Workspace.Zones.ShopSign",
        "properties":{"Anchored":true,"CanCollide":true,"CFrame.Position":"12, 4, -8","Mass":42.5},
        "attributes":{"Zone":"M07"},
        "children":{"childrenCount":2,"totalDescendants":5}
    }"#;
    let info = parse_inspect_payload(raw).unwrap();
    assert_eq!(info.composer_ref(), "game.Workspace.Zones.ShopSign [MeshPart]");
    let snippet = info.compact_prompt_snippet();
    assert!(snippet.contains("game.Workspace.Zones.ShopSign (MeshPart)"));
    assert!(snippet.contains("Anchored=true"));
    assert!(snippet.contains("Zone=M07"));
}

#[test]
fn ui_audit_script_includes_mobile_safe_zone_and_gamepad_checks() {
    let luau = build_ui_audit_luau(None, 44).expect("ui audit script");
    assert!(luau.contains("gamepad_not_selectable"));
    assert!(luau.contains("top_bar_safe_zone"));
    assert!(luau.contains("small_tap_target"));
    assert!(luau.contains("missing_aspect_or_scale"));
}
