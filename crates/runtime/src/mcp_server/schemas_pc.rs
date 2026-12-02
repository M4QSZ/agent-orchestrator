//! Esquemas MCP de control local del equipo (`pc_*`: UI Automation, captura, ratón y teclado).

use super::*;

pub(super) fn pc_control_schemas() -> Vec<Value> {
    let mut tools = Vec::new();
        tools.extend([
            json!({
                "name": "pc_ui_tree",
                "annotations": {"readOnlyHint": true},
                "description": "Win32 UI Automation tree (#49): inspect native app buttons, inputs, text, and exact click centers (cx,cy) in ~200 tokens BEFORE taking a screenshot.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "window": { "type": "string", "description": "Optional window title substring (defaults to active foreground window)." },
                        "max_nodes": { "type": "integer", "description": "Max UI controls to return (10..120, default 60)." }
                    }
                }
            }),
            json!({
                "name": "pc_act",
                "description": "Stagehand semantic UIA action (0 vision tokens): locate a native Windows control by name/automation_id via UIA and perform click/double_click/right_click/type without fragile coordinates.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "target": { "type": "string", "description": "Control name or automation_id substring (e.g. 'Guardar', 'Export')." },
                        "action": { "type": "string", "enum": ["click", "double_click", "right_click", "type"], "description": "Default 'click'." },
                        "text": { "type": "string", "description": "Text to type when action='type'." },
                        "control_type": { "type": "string", "description": "Optional UIA type filter (Button, Edit, MenuItem, TabItem)." },
                        "window": { "type": "string", "description": "Optional window title substring." }
                    },
                    "required": ["target"]
                }
            }),
            json!({
                "name": "pc_screenshot",
                "annotations": {"readOnlyHint": true, "idempotentHint": true},
                "description": "Capture the Windows desktop or a cropped region as compact JPEG. Prefer `pc_ui_tree` first for native apps; set `diff_prev:true` to return only the changed bounding box or UNCHANGED (0 vision tokens).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "detail": { "type": "string", "enum": ["low", "medium", "high"], "description": "low=768px q62, medium=960px q72 (default), high=1440px q84" },
                        "max_width": { "type": "integer", "description": "Optional explicit target width in px" },
                        "diff_prev": { "type": "boolean", "description": "Default false. When true, compares against previous screenshot and returns UNCHANGED or cropped changed region." },
                        "region": {
                            "type": "object",
                            "description": "Optional screen-pixel crop {x, y, width, height} to inspect a UI widget with tiny tokens",
                            "properties": {
                                "x": { "type": "integer" },
                                "y": { "type": "integer" },
                                "width": { "type": "integer" },
                                "height": { "type": "integer" }
                            }
                        }
                    }
                }
            }),
            json!({
                "name": "pc_list_windows",
                "annotations": {"readOnlyHint": true, "idempotentHint": true},
                "description": "List all visible Windows desktop applications with their title, bounds (x, y, width, height), minimized state, and active flag.",
                "inputSchema": { "type": "object", "properties": {} }
            }),
            json!({
                "name": "pc_focus_window",
                "description": "Bring a window to the foreground (and restore it if minimized) by matching a substring of its title.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "title": { "type": "string" } },
                    "required": ["title"]
                }
            }),
            json!({
                "name": "pc_mouse",
                "description": "Control the Windows mouse pointer. By default x/y are pixel coordinates matching the latest pc_screenshot image (pass screenshot_width/screenshot_height so DPI scaling maps accurately).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "action": { "type": "string", "enum": ["click", "double_click", "right_click", "move", "drag", "scroll"] },
                        "x": { "type": "number" },
                        "y": { "type": "number" },
                        "end_x": { "type": "number" },
                        "end_y": { "type": "number" },
                        "scroll_delta": { "type": "integer", "description": "Positive scrolls up, negative scrolls down (in notches, e.g. -3)" },
                        "screenshot_width": { "type": "integer", "description": "image_width returned by pc_screenshot (for automatic scaling)" },
                        "screenshot_height": { "type": "integer", "description": "image_height returned by pc_screenshot (for automatic scaling)" }
                    },
                    "required": ["action", "x", "y"]
                }
            }),
            json!({
                "name": "pc_keyboard",
                "description": "Type text (supports full Unicode/accents) and/or press a hotkey combo like 'ctrl+c', 'alt+tab', 'enter', 'win+r'.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "text": { "type": "string" },
                        "keys": { "type": "string" }
                    }
                }
            }),
            json!({
                "name": "pc_launch_app",
                "description": "Launch a Windows application, file path, or URL (uses Windows shell `start`).",
                "inputSchema": {
                    "type": "object",
                    "properties": { "target": { "type": "string" } },
                    "required": ["target"]
                }
            }),
        ]);
    tools
}
