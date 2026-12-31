//! Reglas estrictas de solo lectura (`SafeReadOnly` / `--mode plan`) para Antigravity (`agy`).

use std::path::Path;

use super::normalize_agy_permission_path;

pub(super) fn append_readonly_rules(
    home_dir: Option<&Path>,
    normalized_bridges: &[String],
    allow: &mut Vec<String>,
    deny: &mut Vec<String>,
) {
    if normalized_bridges.is_empty() {
        allow.push("mcp(*)".to_string());
    } else {
        for b in normalized_bridges {
            allow.push(format!("mcp({b}/*)"));
        }
        // Mantener herramientas FS de solo lectura de Cockpit disponibles porque `agy` no tiene
        // `list_dir`/`grep` nativos en modo plan.
        for fs_tool in [
            "mcp(cockpit/fs_tree)",
            "mcp(cockpit/fs_search)",
            "mcp(cockpit/fs_fast_context)",
            "mcp(cockpit/fs_read_range)",
            "mcp(cockpit/fs_skeleton)",
            "mcp(cockpit/cockpit_tasks)",
            "mcp(cockpit/cluster)",
            "mcp(cockpit/cockpit_search)",
            "mcp(cockpit/cockpit_execute)",
            "mcp(cockpit/cockpit_use_skill)",
        ] {
            if !allow.iter().any(|a| a == fs_tool) {
                allow.push(fs_tool.to_string());
            }
        }
    }
    if let Some(home) = home_dir {
        let mcp_dir = normalize_agy_permission_path(
            &home.join(".gemini").join("antigravity-cli").join("mcp"),
        );
        if !mcp_dir.is_empty() {
            allow.push(format!("read_file({mcp_dir})"));
        }
    }

    const RO_CMD_PREFIXES: &[&str] = &[
        "Get-ChildItem", "gci", "dir", "Get-Content", "gc", "Select-String", "sls",
        "Test-Path", "Get-Item", "Resolve-Path", "findstr", "where", "ls", "rg", "grep",
        "find", "cat", "head", "tail", "wc", "tree", "pwd", "which", "stat", "file",
        "git status", "git diff", "git log", "git show", "git branch", "git rev-parse",
        "git ls-files", "git grep",
        "gh status", "gh run list", "gh run view", "gh pr list", "gh pr view",
        "gh issue list", "gh issue view", "gh release list", "gh release view", "gh repo view",
    ];
    for cmd in RO_CMD_PREFIXES {
        allow.push(format!("command({cmd})"));
        allow.push(format!("unsandboxed({cmd})"));
    }

    const RO_CMD_REGEXES: &[&str] = &[
        "regex:(?i)(Get-ChildItem|gci|dir|Get-Content|gc|Select-String|sls|Test-Path|Get-Item|Resolve-Path|findstr|where|ls|rg|grep|find|cat|head|tail|wc|tree|pwd|which|stat|file)(\\s.*)?",
        "regex:(?i)git\\s+(status|diff|log|show|branch|rev-parse|ls-files|grep)(\\s.*)?",
        "regex:(?i)gh\\s+(status|(run|pr|issue|release|repo)\\s+(list|view))(\\s.*)?",
    ];
    for rx in RO_CMD_REGEXES {
        allow.push(format!("command({rx})"));
        allow.push(format!("unsandboxed({rx})"));
    }

    const RO_DENY: &[&str] = &[
        "write_file(*)",
        "command(rm)",
        "command(del)",
        "command(Remove-Item)",
        "command(Set-Content)",
        "command(Add-Content)",
        "command(Out-File)",
        "command(Move-Item)",
        "command(Copy-Item)",
        "command(git reset)",
        "command(git checkout)",
        "command(git push)",
        "command(git commit)",
        "command(git add)",
        "command(git clean)",
        "command(git stash)",
        "command(git merge)",
        "command(git rebase)",
        "command(mv)",
        "command(cp)",
        "command(mkdir)",
        "command(touch)",
        "command(tee)",
        "command(chmod)",
        "command(chown)",
        "command(sudo)",
        "command(curl)",
        "command(wget)",
        "command(npm install)",
        "command(pip install)",
        "command(regex:.*>.*)",
        "unsandboxed(regex:.*>.*)",
        "command(regex:(?i).*(Remove-Item|Set-Content|Add-Content|Out-File|Move-Item|Copy-Item|\\brm\\b|\\bdel\\b|\\bmv\\b|\\bcp\\b|\\bmkdir\\b|\\btouch\\b|\\btee\\b|\\bchmod\\b|\\bchown\\b|\\bsudo\\b|git\\s+(reset|checkout|push|commit|clean|add|stash|merge|rebase)).*)",
        "unsandboxed(regex:(?i).*(Remove-Item|Set-Content|Add-Content|Out-File|Move-Item|Copy-Item|\\brm\\b|\\bdel\\b|\\bmv\\b|\\bcp\\b|\\bmkdir\\b|\\btouch\\b|\\btee\\b|\\bchmod\\b|\\bchown\\b|\\bsudo\\b|git\\s+(reset|checkout|push|commit|clean|add|stash|merge|rebase)).*)",
        // Herramientas mutantes de Cockpit MCP
        "mcp(cockpit/fs_patch)",
        "mcp(cockpit/cockpit_self_rebuild)",
        "mcp(cockpit/cockpit_add_connection)",
        "mcp(cockpit/cockpit_toggle_bridge)",
        "mcp(cockpit/cockpit_remove_connection)",
        "mcp(cockpit/cockpit_settings)",
        "mcp(cockpit/cockpit_add_model)",
        "mcp(cockpit/cockpit_save_skill)",
        "mcp(cockpit/cockpit_sync_antigravity)",
        "mcp(cockpit/cockpit_video_edit)",
        "mcp(cockpit/cockpit_debug_probes)",
        "mcp(cockpit/cockpit_skills_sync)",
        "mcp(cockpit/cockpit_compiled_flow)",
        "mcp(cockpit/cockpit_media_studio)",
        "mcp(cockpit/cockpit_generate_image)",
        "mcp(cockpit/cockpit_git_bisect)",
        "mcp(cockpit/cockpit_colab)",
        "mcp(cockpit/cockpit_open_chat)",
        "mcp(cockpit/cockpit_canva_studio)",
        "mcp(cockpit/cockpit_whatsapp)",
        "mcp(cockpit/cockpit_preset)",
        "mcp(cockpit/cockpit_offload)",
        "mcp(cockpit/cockpit_delegate_agent)",
        "mcp(cockpit/pc_act)",
        "mcp(cockpit/pc_ui_tree)",
        "mcp(cockpit/pc_screenshot)",
        "mcp(cockpit/pc_list_windows)",
        "mcp(cockpit/pc_focus_window)",
        "mcp(cockpit/pc_mouse)",
        "mcp(cockpit/pc_keyboard)",
        "mcp(cockpit/pc_launch_app)",
        "mcp(cockpit/pc_run_command_queued)",
        // Herramientas destructivas de Roblox Studio MCP (`execute_luau` permanece para inspección)
        "mcp(roblox-studio/multi_edit)",
        "mcp(roblox-studio/save_place)",
        "mcp(roblox-studio/insert_asset)",
        "mcp(roblox-studio/start_stop_play)",
        "mcp(roblox-studio/upload_image)",
        "mcp(roblox-studio/store_image)",
        "mcp(roblox-studio/open_cloud_invoke)",
        "mcp(roblox-studio/generate_scene)",
        "mcp(roblox-studio/generate_mesh)",
        "mcp(roblox-studio/generate_procedural_model)",
        "mcp(roblox-studio/generate_material)",
        "mcp(roblox-studio/generate_texture)",
        "mcp(roblox-studio/generate_animation)",
        "mcp(roblox-studio/generate_avatar)",
        "mcp(roblox-studio/auto_setup_avatar)",
        "mcp(roblox-studio/segment_mesh)",
        "mcp(roblox-studio/user_mouse_input)",
        "mcp(roblox-studio/user_keyboard_input)",
        "mcp(roblox-studio/character_navigation)",
        "mcp(roblox-studio/open_plugin)",
        "mcp(roblox-studio/create_skill)",
        "mcp(roblox-studio/edit_skill)",
        // Herramientas destructivas de Blender MCP (`execute_blender_code` permanece para inspección)
        "mcp(blender/import_asset)",
        "mcp(blender/generate_3d)",
        "mcp(blender/generate_gaussian_world)",
        // Herramientas mutantes de Chrome DevTools MCP
        "mcp(chrome-devtools/click)",
        "mcp(chrome-devtools/fill)",
        "mcp(chrome-devtools/fill_form)",
        "mcp(chrome-devtools/drag)",
        "mcp(chrome-devtools/type_text)",
        "mcp(chrome-devtools/press_key)",
        "mcp(chrome-devtools/upload_file)",
        "mcp(chrome-devtools/evaluate_script)",
        "mcp(chrome-devtools/navigate_page)",
        "mcp(chrome-devtools/new_page)",
        "mcp(chrome-devtools/close_page)",
        "mcp(chrome-devtools/handle_dialog)",
        // Herramientas mutantes de Playwright MCP
        "mcp(playwright/browser_click)",
        "mcp(playwright/browser_type)",
        "mcp(playwright/browser_fill_form)",
        "mcp(playwright/browser_drag)",
        "mcp(playwright/browser_press_key)",
        "mcp(playwright/browser_file_upload)",
        "mcp(playwright/browser_navigate)",
        "mcp(playwright/browser_evaluate)",
        "mcp(playwright/browser_run_code_unsafe)",
        "mcp(playwright/browser_handle_dialog)",
        "mcp(playwright/browser_close)",
    ];
    deny.extend(RO_DENY.iter().map(|s| (*s).to_string()));
}
