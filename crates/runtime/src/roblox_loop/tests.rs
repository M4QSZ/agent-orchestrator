//! Pruebas unitarias del auditor Luau, generador BFS y detector de proyectos Roblox.

use super::*;

#[test]
fn detects_ten_roblox_rules_and_respects_clean_code() {
    let bad_server = r#"
local RunService = game:GetService("RunService")
local target = workspace:WaitForChild("Boss")
RunService.RenderStepped:Connect(function(dt)
    wait(0.1)
end)
remote.OnServerEvent:Connect(function(player, dmg)
    boss.Health -= dmg
end)
local lp = game.Players.LocalPlayer
local data = ds:GetAsync("u_1")
local part = Instance.new("Part", workspace)
local bv = Instance.new("BodyVelocity")
while true do
    local x = 1 + 1
end
"#;
    let findings = audit_luau_source("src/Server/Combat.server.luau", bad_server);
    let rules: Vec<&str> = findings.iter().map(|f| f.rule.as_str()).collect();
    assert!(rules.contains(&"leak_unmanaged_connection"));
    assert!(rules.contains(&"infinite_yield_waitforchild"));
    assert!(rules.contains(&"tight_while_true_loop"));
    assert!(rules.contains(&"deprecated_scheduler_global"));
    assert!(rules.contains(&"remote_security_no_validation"));
    assert!(rules.contains(&"client_server_boundary"));
    assert!(rules.contains(&"datastore_unprotected"));
    assert!(rules.contains(&"instance_new_parent_arg"));
    assert!(rules.contains(&"deprecated_body_mover"));

    let clean = r#"
local conn = RunService.Heartbeat:Connect(function() end)
local boss = workspace:WaitForChild("Boss", 5)
remote.OnServerEvent:Connect(function(player, dmg)
    if os.clock() - (last[player] or 0) < 0.2 then return end
    if typeof(dmg) ~= "number" or dmg ~= dmg or dmg <= 0 then return end
end)
local ok, data = pcall(function() return ds:GetAsync("u_1") end)
conn:Disconnect()
"#;
    assert!(audit_luau_source("src/Server/Clean.server.luau", clean).is_empty());

    let pro_bad = r#"
local ds = game:GetService("DataStoreService"):GetDataStore("Coins")
remote.OnServerEvent:Connect(function(player, amount)
    if typeof(amount) ~= "number" then return end
    giveCoins(player, amount)
end)
RunService.Heartbeat:Connect(function()
    remote:FireServer("pos")
end)
"#;
    let pro_rules: Vec<String> = audit_luau_source("src/Server/Shop.server.luau", pro_bad)
        .into_iter()
        .map(|f| f.rule)
        .collect();
    assert!(pro_rules.iter().any(|r| r == "remote_missing_rate_limit"));
    assert!(pro_rules.iter().any(|r| r == "remote_nan_or_range_risk"));
    assert!(pro_rules.iter().any(|r| r == "datastore_raw_no_session_lock"));
    assert!(pro_rules.iter().any(|r| r == "remote_fire_in_heartbeat"));

    let economy_bad = r#"
local ds = game:GetService("DataStoreService"):GetDataStore("Wallet")
game.Players.PlayerRemoving:Connect(function(plr)
    pcall(function() ds:SetAsync(plr.UserId, 100) end)
end)
MarketplaceService.ProcessReceipt = function(receipt)
    giveRobuxItem(receipt.PlayerId)
    return Enum.ProductPurchaseDecision.PurchaseGranted
end
"#;
    let eco_rules: Vec<String> = audit_luau_source("src/Server/Monetization.server.luau", economy_bad)
        .into_iter()
        .map(|f| f.rule)
        .collect();
    assert!(eco_rules.iter().any(|r| r == "datastore_raw_set_async"));
    assert!(eco_rules.iter().any(|r| r == "process_receipt_not_idempotent"));
    assert!(eco_rules.iter().any(|r| r == "datastore_missing_bind_to_close"));
}

#[test]
fn generates_bfs_solvable_level_and_detects_roblox_project_hint() {
    let lvl = generate_solvable_level(10, 10, 42, 40);
    assert!(lvl.shortest_path_steps >= 14);
    assert!(lvl.ascii_map.contains('S') && lvl.ascii_map.contains('G'));
    assert!(lvl.roblox_luau.contains("GeneratedLevel_42"));

    let dir = tempfile::tempdir().expect("tempdir");
    assert!(roblox_project_context_hint(dir.path()).is_none());
    std::fs::write(dir.path().join("default.project.json"), r#"{"name":"Juego"}"#).unwrap();
    let hint = roblox_project_context_hint(dir.path()).expect("should detect Rojo project");
    assert!(hint.contains("[Roblox-Tech-Ready"));
    assert!(hint.contains("cockpit_roblox_audit"));
    assert!(hint.contains("cockpit_blender_audit"));
}

#[test]
fn compute_layout_view_scene_and_ui_style_work_at_zero_tokens() {
    for kind in [
        "wall_with_door",
        "wall_with_window",
        "room",
        "stairs",
        "arch",
        "ring",
        "roof_gable",
    ] {
        let mut req = LayoutRequest::default();
        req.layout_type = kind.into();
        req.include_roof = true;
        let res = compute_layout(&req).expect(kind);
        assert!(res.part_count >= 2, "kind={kind} parts={}", res.part_count);
        assert!(res.luau_script.contains("Instance.new"));
        if kind == "room" {
            let geom = analyze_scene_geometry(&res.parts);
            assert!(
                geom.overlapping_pairs.is_empty(),
                "room should have 0 overlaps: {:?}",
                geom.overlapping_pairs
            );
            assert!(
                geom.floating_parts.is_empty(),
                "room should have 0 floating parts: {:?}",
                geom.floating_parts
            );
        }
    }

    let dir = tempfile::tempdir().expect("tempdir");
    let png_path = dir.path().join("scene_blueprint.png");
    let mut parts = compute_layout(&LayoutRequest {
        layout_type: "room".into(),
        ..Default::default()
    })
    .unwrap()
    .parts;
    // Inject an intentionally floating part to confirm geometric QA catches it
    parts.push(LayoutPart {
        name: "FloatingCrate".into(),
        shape: "Part".into(),
        pos: [0.0, 40.0, 0.0],
        size: [2.0, 2.0, 2.0],
        rot_deg: [0.0, 0.0, 0.0],
        color: [255, 80, 80],
        material: "Wood".into(),
    });
    let rep = render_view_scene_png(&parts, &png_path).unwrap();
    assert!(png_path.is_file());
    assert!(std::fs::metadata(&png_path).unwrap().len() > 1_000);
    assert!(rep.floating_parts.iter().any(|s| s.contains("FloatingCrate")));

    // Offline UI style token extraction from Luau source
    std::fs::write(
        dir.path().join("HUD.client.luau"),
        r##"
local frame = Instance.new("Frame")
frame.BackgroundColor3 = Color3.fromRGB(24, 28, 38)
local lbl = Instance.new("TextLabel")
lbl.Font = Enum.Font.GothamBold
lbl.TextColor3 = Color3.fromHex("#F8FAFC")
local corner = Instance.new("UICorner")
corner.CornerRadius = UDim.new(0, 12)
local stroke = Instance.new("UIStroke")
stroke.Thickness = 2
"##,
    )
    .unwrap();
    let style = extract_ui_style_from_project(dir.path(), 50);
    assert_eq!(style.files_scanned, 1);
    assert!(style.top_colors.iter().any(|(c, _)| c == "#181C26"));
    assert!(style.top_colors.iter().any(|(c, _)| c == "#F8FAFC"));
    assert!(style.top_fonts.iter().any(|(f, _)| f == "GothamBold"));
    assert!(style.corner_radii.iter().any(|(r, _)| r == "0, 12"));
    assert!(style.stroke_thicknesses.iter().any(|(s, _)| s == "2px"));
}

#[test]
fn compute_layout_wraps_change_history_and_view_gui_detects_oob_and_overlap() {
    let layout = compute_layout(&LayoutRequest {
        layout_type: "wall_with_door".into(),
        model_name: "AtomicWall".into(),
        ..Default::default()
    })
    .unwrap();
    assert!(layout.luau_script.contains("ChangeHistoryService"));
    assert!(layout.luau_script.contains("TryBeginRecording"));
    assert!(layout.luau_script.contains("FinishRecording"));

    let gui_lua = build_gui_snapshot_luau(Some("StarterGui.MainHUD"), 1280, 720);
    assert!(gui_lua.contains("StarterGui.MainHUD") && gui_lua.contains("AnchorPoint"));

    let dir = tempfile::tempdir().unwrap();
    let png = dir.path().join("gui_preview.png");
    let nodes = vec![
        GuiRectNode {
            name: "MainHUD.PlayBtn".into(),
            class_name: "TextButton".into(),
            x: 100.0,
            y: 200.0,
            w: 180.0,
            h: 60.0,
            bg_rgb: [37, 99, 235],
            bg_alpha: 1.0,
            z_index: 2,
            interactive: true,
        },
        GuiRectNode {
            name: "MainHUD.ShopBtn".into(),
            class_name: "TextButton".into(),
            x: 200.0,
            y: 210.0,
            w: 180.0,
            h: 60.0,
            bg_rgb: [16, 185, 129],
            bg_alpha: 1.0,
            z_index: 3,
            interactive: true,
        },
        GuiRectNode {
            name: "MainHUD.OffscreenTag".into(),
            class_name: "TextLabel".into(),
            x: 1220.0,
            y: 100.0,
            w: 120.0,
            h: 40.0,
            bg_rgb: [239, 68, 68],
            bg_alpha: 0.9,
            z_index: 1,
            interactive: false,
        },
    ];
    let rep = render_view_gui_png([1280, 720], &nodes, &png).unwrap();
    assert!(png.is_file());
    assert_eq!(rep.element_count, 3);
    assert_eq!(rep.out_of_bounds_elements, vec!["MainHUD.OffscreenTag"]);
    assert_eq!(rep.overlapping_interactives.len(), 1);
}

#[test]
fn luau_scanner_skips_artifacts_and_backups_and_selene_default_uses_roblox_std() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    let art = dir.path().join("artifacts").join("b62-old");
    let bak = dir.path().join("respaldo_2026-10-22");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&art).unwrap();
    std::fs::create_dir_all(&bak).unwrap();
    std::fs::write(src.join("Main.server.luau"), "local x = 1\nx += 1\nreturn x\n").unwrap();
    std::fs::write(art.join("Old.lua"), "while true do wait() end\n").unwrap();
    std::fs::write(bak.join("Old2.lua"), "while true do wait() end\n").unwrap();

    let audit = audit_luau_project(dir.path(), 20);
    assert_eq!(audit.scripts_scanned, 1);

    let cfg = ensure_default_selene_config(dir.path()).expect("default selene config");
    let body = std::fs::read_to_string(&cfg).unwrap();
    assert!(body.contains("std = \"roblox\""));
    assert!(body.contains("artifacts/**"));
    assert!(body.contains("respaldo*/**"));
}
