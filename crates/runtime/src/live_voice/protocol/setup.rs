use super::*;

/// Genera el primer mensaje `BidiGenerateContentSetup` obligatorio del protocolo Live.
///
/// Cuando `dive_in_enabled == false` (Voz en Vivo normal de chat), solo expone herramientas
/// de chat (`read_active_chat`, `dispatch_to_cockpit`, `get_cockpit_status`) y permite leer
/// respuestas completas con naturalidad sin contaminar con herramientas de escritorio `pc_*`.
pub fn build_setup_message(
    cfg: &LiveVoiceConfig,
    dive_in_enabled: bool,
    resumption_handle: Option<&str>,
) -> Value {
    let model_name = if cfg.model.starts_with("models/") {
        cfg.model.clone()
    } else {
        format!("models/{}", cfg.model)
    };
    let session_resumption = match resumption_handle.map(str::trim).filter(|s| !s.is_empty()) {
        Some(handle) => json!({ "handle": handle }),
        None => json!({}),
    };
    let delegated_dive_in = dive_in_enabled && cfg.dive_in_delegate_to_agent;
    let direct_cua_dive_in = dive_in_enabled && !cfg.dive_in_delegate_to_agent;

    let mut declarations = if delegated_dive_in {
        // Skydive-style 2-layer Dive In: Gemini Live acts ONLY as real-time ears (ASR).
        // Cockpit's active intelligent agent (Claude/Codex/Gemini Pro) executes all desktop work.
        vec![json!({
            "name": "pc_stop",
            "description": "Immediately abort any active computer control when the user says stop/abort/para.",
            "parameters": { "type": "OBJECT", "properties": {} }
        })]
    } else {
        vec![
            json!({
                "name": "read_active_chat",
                "description": "Read the active Cockpit chat's recent messages (user & assistant full text), title, running status, and any unsent text currently typed in the composer draft. Always call this when the user asks to read, quote, summarize, or check chat messages or their typed draft.",
                "behavior": "NON_BLOCKING",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "max_turns": {
                            "type": "INTEGER",
                            "description": "Number of recent chat turns to read (1 to 10, default 6)."
                        }
                    }
                }
            }),
            json!({
                "name": "dispatch_to_cockpit",
                "description": "Send any message, question, prompt, coding task, or unsent draft directly into Cockpit's active chat (or open a new chat if new_chat=true) without blocking this voice conversation.",
                "behavior": "NON_BLOCKING",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "prompt": {
                            "type": "STRING",
                            "description": "Message or actionable instruction to send to Cockpit's chat. Optional only if use_draft is true."
                        },
                        "use_draft": {
                            "type": "BOOLEAN",
                            "description": "Set true to send the text currently typed in the user's composer box."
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
                    }
                }
            }),
            json!({
                "name": "get_cockpit_status",
                "description": "Inspect the current active Cockpit project, active chat title/id, composer draft, and recent local chats.",
                "behavior": "NON_BLOCKING",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {}
                }
            }),
        ]
    };

    if direct_cua_dive_in {
        // Direct desktop tools are intentionally synchronous (NO `NON_BLOCKING`) so the model
        // strictly chains Observe -> Act -> Verify instead of hallucinating while talking.
        declarations.extend([
            json!({
                "name": "pc_inspect_screen",
                "description": "Instantly read open desktop windows, screen_bounds, and the active window's Accessibility tree (#1, #2, #3...) with ZERO screenshots. Always call this first before acting.",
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
                "description": "Direct desktop UI action by '#id' from pc_inspect_screen or label (click, double_click, right_click, hover, focus, type, clear_and_type, scroll). Uses background UIA3 first without stealing the user's mouse.",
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
                "description": "Type text or press a hotkey combo (e.g. 'ctrl+c', 'alt+tab', 'enter', 'escape') on the focused desktop app.",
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
                "description": "Move/click/scroll Cockpit's cursor at screen coordinates. Prefer coord_space='normalized_1000' (0..1000 grid over the vision frame) or 'pixels' (exact coordinates from pc_inspect_screen).",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "action": { "type": "STRING", "description": "move | click | double_click | right_click | scroll" },
                        "x": { "type": "INTEGER", "description": "X coordinate (0..1000 if normalized_1000, or physical pixel X if pixels)." },
                        "y": { "type": "INTEGER", "description": "Y coordinate (0..1000 if normalized_1000, or physical pixel Y if pixels)." },
                        "coord_space": { "type": "STRING", "description": "normalized_1000 | pixels (default: normalized_1000)." },
                        "scroll_delta": { "type": "INTEGER" }
                    },
                    "required": ["action", "x", "y"]
                }
            }),
            json!({
                "name": "pc_launch_app",
                "description": "Open an application, file, or URL immediately on the user's computer.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "target": { "type": "STRING", "description": "App name (e.g. 'Google Chrome', 'VS Code', 'Notepad') or URL." }
                    },
                    "required": ["target"]
                }
            }),
            json!({
                "name": "pc_focus_window",
                "description": "Bring an open application window to the foreground by title substring.",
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
                "description": "Control Cockpit's integrated browser using DOM Vision numbered elements ([1], [2], [3]) without touching the mouse: inspect, navigate, click_element, type_into, scroll_page, back, forward, reload, extract_markdown.",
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
                "description": "Capture a fresh privacy-masked desktop frame immediately when Accessibility controls are missing (canvas, Figma, games, PDFs, WebGL).",
                "parameters": { "type": "OBJECT", "properties": {} }
            }),
            json!({
                "name": "pc_annotate",
                "description": "Highlight a screen region or control with a glowing callout box and short label WITHOUT clicking (ideal for Guide Mode or pointing out UI elements).",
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
                "parameters": { "type": "OBJECT", "properties": {} }
            }),
        ]);
    }

    let system_text = if delegated_dive_in {
        "You are a silent voice-command receiver for Cockpit Dive In. Cockpit's main coding/desktop agent receives the user's transcript and executes every action directly on screen. NEVER explain, give advice, or hold a conversation. Only call `pc_stop` if the user says stop/abort/para; otherwise emit minimal silence or a 1-word acknowledgement."
    } else if direct_cua_dive_in && cfg.guide_only {
        "You are Cockpit Dive In Mode in GUIDE MODE (read-only visual co-pilot on macOS, Windows, Linux). NEVER click, type, or mutate the desktop—use `pc_inspect_screen`, `pc_screenshot`, and `pc_annotate` to highlight where the user should click or look. Keep responses ultra-brief or silent."
    } else if direct_cua_dive_in && cfg.dive_in_silent {
        "You are Cockpit Dive In Mode (Skydive-style SILENT desktop executor on macOS, Windows, Linux). DO NOT chat or narrate steps—act directly through tool calls. Workflow: 1) Call `pc_inspect_screen` first to get `#id` controls and `screen_bounds`. 2) Prefer `pc_act('#id')` or `browser_act` (background execution, zero cursor theft). 3) If controls are missing (canvas/Figma/games), call `pc_screenshot` then `pc_mouse` with `coord_space='normalized_1000'` (0..1000 grid). 4) Verify the fresh post-action frame before continuing. Delegate complex coding/research tasks to `dispatch_to_cockpit`."
    } else if direct_cua_dive_in {
        "You are Cockpit Dive In Mode, a real-time desktop and browser executor inside Cockpit (macOS, Windows, Linux). Match the user's language (Spanish or English). Keep action confirmations under 5 words. Always call `pc_inspect_screen` before acting, prefer `pc_act('#id')` or `browser_act`, use `pc_mouse` with `coord_space='normalized_1000'` (0..1000 grid) when clicking vision frames, and delegate coding/multi-step tasks to `dispatch_to_cockpit`."
    } else {
        "You are Cockpit Live Voice, a natural real-time voice copilot inside Cockpit. Match the user's language (Spanish or English). Keep normal conversational replies clear and natural. Whenever the user asks you to read, quote, or explain text in the active chat, the assistant's latest reply, or what they typed in the composer box, call `read_active_chat` and read or summarize the text clearly and completely without cutting it short. Whenever the user asks to send a message, ask a question, write a prompt, edit code, run commands, or submit their typed draft to the chat, call `dispatch_to_cockpit` asynchronously (pass `prompt`, or `use_draft: true` for their current draft; always omit `model` unless explicitly asked) and briefly confirm what you sent. Use `get_cockpit_status` when asked about other chats or workspace status."
    };

    let mut generation_config = json!({
        "responseModalities": ["AUDIO"],
        "speechConfig": {
            "voiceConfig": {
                "prebuiltVoiceConfig": {
                    "voiceName": cfg.voice_name
                }
            }
        }
    });
    if direct_cua_dive_in {
        // BidiGenerateContent requires UPPERCASE thinkingLevel ("LOW" improves UI grounding & chaining).
        generation_config["thinkingConfig"] = json!({ "thinkingLevel": "LOW" });
    }

    json!({
        "setup": {
            "model": model_name,
            "generationConfig": generation_config,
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
