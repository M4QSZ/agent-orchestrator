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
