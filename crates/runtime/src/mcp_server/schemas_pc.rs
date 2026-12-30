//! Esquemas MCP de control local del equipo (`pc_*`: UI Automation, captura, ratón y teclado).

use super::*;

pub(super) fn pc_control_schemas() -> Vec<Value> {
    let mut tools = Vec::new();
        tools.extend([
            json!({
                "name": "pc_ui_tree",
                "annotations": {"readOnlyHint": true},
                "description": "Fast Accessibility-tree-first desktop inspector (Windows UIA, macOS AX, Linux AT-SPI2): returns numbered interactive controls (#1, #2, #3...) with role, label, bounds, and exact click centers in ~200 tokens WITHOUT screenshots. Pass `#id` directly to `pc_act`.",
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
                "description": "Act on a desktop UI control by numeric `#id` from `pc_ui_tree` (e.g. '#4') or by name/automation_id without screenshots. Flies Cockpit's glowing cursor to the element, highlights its bounds, and supports click/double_click/right_click/hover/focus/scroll/type/clear_and_type.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "target": { "type": "string", "description": "Element ref '#id' from pc_ui_tree (fastest) OR control name/automation_id substring (e.g. '#3', 'Save', 'Search')." },
                        "ref_id": { "type": "integer", "description": "Optional numeric element ID from pc_ui_tree (alternative to passing '#id' in target)." },
                        "action": { "type": "string", "enum": ["click", "double_click", "right_click", "hover", "focus", "scroll", "type", "clear_and_type"], "description": "Default 'click'." },
                        "text": { "type": "string", "description": "Text to type when action is 'type'/'clear_and_type', or integer scroll delta when action is 'scroll'." },
                        "control_type": { "type": "string", "description": "Optional UIA/AX type filter (Button, Edit, TextField, MenuItem, TabItem)." },
                        "window": { "type": "string", "description": "Optional window title substring." },
                        "confirm": { "type": "boolean", "description": "Set true only after explicit user confirmation for destructive or payment actions." }
                    }
                }
            }),
            json!({
                "name": "pc_screenshot",
                "annotations": {"readOnlyHint": true, "idempotentHint": true},
                "description": "Capture the desktop on Windows, macOS or Linux or a cropped region as compact JPEG. Prefer `pc_ui_tree` first for native apps; set `diff_prev:true` to return only the changed bounding box or UNCHANGED (0 vision tokens).",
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
                "description": "List all visible desktop applications with their title, bounds (x, y, width, height), minimized state, and active flag.",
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
                "description": "Control the desktop mouse pointer. By default x/y are pixel coordinates matching the latest pc_screenshot image (pass screenshot_width/screenshot_height so DPI scaling maps accurately).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "action": { "type": "string", "enum": ["click", "double_click", "right_click", "move", "drag", "scroll"] },
                        "x": { "type": "number" },
                        "y": { "type": "number" },
                        "end_x": { "type": "number" },
                        "end_y": { "type": "number" },
                        "scroll_delta": { "type": "integer", "description": "Positive scrolls up, negative scrolls down (in notches, e.g. -3)" },
                        "coord_space": { "type": "string", "enum": ["pixels", "normalized_1000"], "description": "Optional: 'normalized_1000' maps 0..1000 coords across virtual screen bounds." },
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
                "description": "Open an application, file path or URL on Windows, macOS or Linux.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "target": { "type": "string" } },
                    "required": ["target"]
                }
            }),
            json!({
                "name": "pc_annotate",
                "annotations": {"readOnlyHint": true},
                "description": "Highlight a screen control (`#id`/label from pc_ui_tree) or rectangle with a glowing Guide Mode callout box and short caption WITHOUT clicking.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "target": { "type": "string", "description": "Optional '#id' or control name from pc_ui_tree." },
                        "x": { "type": "integer" },
                        "y": { "type": "integer" },
                        "width": { "type": "integer" },
                        "height": { "type": "integer" },
                        "label": { "type": "string", "description": "Short 2-6 word guide caption." },
                        "ttl_ms": { "type": "integer", "description": "Duration in ms (1000..15000, default 4500)." }
                    }
                }
            }),
        ]);
    tools
}
