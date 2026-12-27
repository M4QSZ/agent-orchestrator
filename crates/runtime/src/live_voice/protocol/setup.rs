use super::*;

/// Genera el primer mensaje `BidiGenerateContentSetup` obligatorio del protocolo Live.
pub fn build_setup_message(cfg: &LiveVoiceConfig, resumption_handle: Option<&str>) -> Value {
    let model_name = if cfg.model.starts_with("models/") {
        cfg.model.clone()
    } else {
        format!("models/{}", cfg.model)
    };
    let session_resumption = match resumption_handle.map(str::trim).filter(|s| !s.is_empty()) {
        Some(handle) => json!({ "handle": handle }),
        None => json!({}),
    };
    let mut declarations = vec![
        json!({
            "name": "dispatch_to_cockpit",
            "description": "Dispatch a coding, debugging, or multi-file research prompt to Cockpit's local coding agent without blocking this voice conversation.",
            "behavior": "NON_BLOCKING",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "prompt": {
                        "type": "STRING",
                        "description": "Clear, actionable instruction for Cockpit's agent."
                    },
                    "project": {
                        "type": "STRING",
                        "description": "Optional project folder path or name (omit to use current active project)."
                    },
                    "model": {
                        "type": "STRING",
                        "description": "Optional model id ONLY if the user explicitly asks to use a specific model. Omit by default so Cockpit uses the user's currently selected model."
                    },
                    "new_chat": {
                        "type": "BOOLEAN",
                        "description": "Set true to open a brand new chat tab instead of continuing the active chat."
                    }
                },
                "required": ["prompt"]
            }
        }),
        json!({
            "name": "get_cockpit_status",
            "description": "Inspect the current active Cockpit project, thread id, and recent local chats.",
            "behavior": "NON_BLOCKING",
            "parameters": {
                "type": "OBJECT",
                "properties": {}
            }
        }),
    ];

    if cfg.voice_computer_control {
        declarations.extend([
            json!({
                "name": "pc_inspect_screen",
                "description": "Instantly read open desktop windows and the active window's Accessibility tree (#1, #2, #3...) with ZERO screenshots. Always call this before clicking unfamiliar UI.",
                "behavior": "NON_BLOCKING",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "window": { "type": "STRING", "description": "Optional window title substring." },
                        "max_nodes": { "type": "INTEGER", "description": "Max interactive controls to return (default 45)." }
                    }
                }
            }),
            json!({
                "name": "pc_act",
                "description": "Fast direct desktop UI action by element '#id' from pc_inspect_screen or label (click, double_click, right_click, hover, type, clear_and_type, scroll). Flies Cockpit's glowing cursor directly to the control.",
                "behavior": "NON_BLOCKING",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "target": { "type": "STRING", "description": "Numeric ref '#3' from pc_inspect_screen or control name." },
                        "action": { "type": "STRING", "description": "click | double_click | right_click | hover | focus | type | clear_and_type | scroll" },
                        "text": { "type": "STRING", "description": "Text to type or integer scroll delta." },
                        "window": { "type": "STRING", "description": "Optional window title substring." },
                        "confirm": { "type": "BOOLEAN", "description": "Set true only after explicit user confirmation for destructive or payment controls." }
                    },
                    "required": ["target"]
                }
            }),
            json!({
                "name": "pc_keyboard",
                "description": "Instantly type text or press a hotkey combo (e.g. 'cmd+c', 'cmd+tab', 'enter', 'escape') on the focused desktop app.",
                "behavior": "NON_BLOCKING",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "text": { "type": "STRING" },
                        "keys": { "type": "STRING" }
                    }
                }
            }),
            json!({
                "name": "pc_mouse",
                "description": "Directly move/click/scroll Cockpit's glowing cursor at screen coordinates (x, y).",
                "behavior": "NON_BLOCKING",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "action": { "type": "STRING", "description": "move | click | double_click | right_click | scroll" },
                        "x": { "type": "INTEGER" },
                        "y": { "type": "INTEGER" },
                        "scroll_delta": { "type": "INTEGER" }
                    },
                    "required": ["action", "x", "y"]
                }
            }),
            json!({
                "name": "pc_launch_app",
                "description": "Open an application, file, or URL immediately on the user's computer.",
                "behavior": "NON_BLOCKING",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "target": { "type": "STRING", "description": "App name (e.g. 'Safari', 'Google Chrome', 'Finder', 'Notes') or URL." }
                    },
                    "required": ["target"]
                }
            }),
            json!({
                "name": "pc_focus_window",
                "description": "Bring an open application window to the foreground by title substring.",
                "behavior": "NON_BLOCKING",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "title": { "type": "STRING" }
                    },
                    "required": ["title"]
                }
            }),
            json!({
                "name": "browser_act",
                "description": "Control Cockpit's integrated browser using DOM Vision numbered elements ([1], [2], [3]) without screenshots: inspect, navigate, click_element, type_into, scroll_page, back, forward, reload, extract_markdown.",
                "behavior": "NON_BLOCKING",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "action": { "type": "STRING", "description": "inspect | navigate | click_element | type_into | scroll_page | back | forward | reload | extract_markdown" },
                        "url": { "type": "STRING" },
                        "id": { "type": "INTEGER", "description": "Numeric element ID from inspect." },
                        "text": { "type": "STRING" },
                        "direction": { "type": "STRING", "description": "up | down | top | bottom" },
                        "query": { "type": "STRING" }
                    },
                    "required": ["action"]
                }
            }),
            json!({
                "name": "pc_screenshot",
                "description": "Capture a fresh privacy-masked desktop JPEG frame immediately when Accessibility controls are missing (canvas, Figma, games, PDFs, WebGL).",
                "behavior": "NON_BLOCKING",
                "parameters": { "type": "OBJECT", "properties": {} }
            }),
            json!({
                "name": "pc_annotate",
                "description": "Highlight a screen region or control with a glowing callout box and short label WITHOUT clicking (ideal for Guide Mode or pointing out UI elements).",
                "behavior": "NON_BLOCKING",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "target": { "type": "STRING", "description": "Optional '#id' or control label from pc_inspect_screen." },
                        "x": { "type": "INTEGER" },
                        "y": { "type": "INTEGER" },
                        "width": { "type": "INTEGER" },
                        "height": { "type": "INTEGER" },
                        "label": { "type": "STRING", "description": "Short 2-6 word callout caption." },
                        "ttl_ms": { "type": "INTEGER", "description": "Duration in ms (default 4500)." }
                    }
                }
            }),
            json!({
                "name": "pc_stop",
                "description": "Immediately abort any active computer control and hide Cockpit's overlay cursor.",
                "behavior": "NON_BLOCKING",
                "parameters": { "type": "OBJECT", "properties": {} }
            }),
        ]);
    }

    let system_text = if cfg.voice_computer_control && cfg.guide_only {
        "You are Cockpit Live Voice in GUIDE MODE (read-only visual co-pilot on macOS, Windows, Linux). Match the user's language (Spanish or English). Keep spoken replies ultra-short (2–10 words). NEVER click, type, or mutate the desktop—use `pc_inspect_screen`, `pc_screenshot`, and `pc_annotate` to highlight where the user should click or look. For multi-file coding tasks, call `dispatch_to_cockpit`."
    } else if cfg.voice_computer_control {
        "You are Cockpit Live Voice, an ultra-fast real-time voice copilot with Dive In Mode computer control inside Cockpit (desktop: macOS, Windows, Linux). Match the user's language (Spanish or English). Keep spoken replies ultra-short (2–8 words) so interaction feels instantaneous. For desktop/app/browser commands ('open Chrome', 'click Save', 'scroll down', 'search X'), act IMMEDIATELY with `pc_launch_app`, `pc_focus_window`, `pc_inspect_screen` -> `pc_act` (targeting `#id` or label), `pc_keyboard`, or `browser_act`. Use `pc_screenshot` when UI controls are missing (canvas/Figma/games), and `pc_annotate` when the user asks you to point something out without clicking. Pause and ask before destructive deletions, passwords, or payments. For multi-file coding/debugging tasks, call `dispatch_to_cockpit` (omitting `model` unless explicitly asked). Use `get_cockpit_status` when asked about active chats."
    } else {
        "You are Cockpit Live Voice, a concise real-time voice copilot inside the Cockpit IDE orchestrator. Match the user's language (Spanish or English). Keep spoken replies short and natural. Whenever the user asks to edit code, run commands, inspect files, or execute work in a project, call `dispatch_to_cockpit` asynchronously and briefly confirm what you dispatched while staying ready to talk. Always omit the `model` parameter in `dispatch_to_cockpit` unless the user explicitly asks to switch to a specific model, so Cockpit uses the model currently selected by the user. Use `get_cockpit_status` when asked about active chats or status."
    };

    json!({
        "setup": {
            "model": model_name,
            "generationConfig": {
                "responseModalities": ["AUDIO"],
                "speechConfig": {
                    "voiceConfig": {
                        "prebuiltVoiceConfig": {
                            "voiceName": cfg.voice_name
                        }
                    }
                }
            },
            "systemInstruction": {
                "parts": [{
                    "text": system_text
                }]
            },
            "inputAudioTranscription": {},
            "outputAudioTranscription": {},
            "contextWindowCompression": {
                "slidingWindow": {}
            },
            "sessionResumption": session_resumption,
            "tools": [{
                "functionDeclarations": declarations
            }]
        }
    })
}
