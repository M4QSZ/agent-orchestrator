//! Asistente personal editable dentro de Cockpit (estilo DOT de ChatGPT):
//! nombre, icono/avatar, color de acento, rol y personaje persistidos en `app_data_dir()`.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

const ASSISTANT_BOT_FILE: &str = "assistant_bot.json";

/// Configuración persistente del bot asistente personal dentro de la app.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PersonalBotConfig {
    #[serde(default = "default_bot_name")]
    pub name: String,
    #[serde(default = "default_bot_emoji")]
    pub avatar_emoji: String,
    #[serde(default = "default_bot_accent")]
    pub accent_hex: String,
    #[serde(default = "default_bot_tagline")]
    pub role_tagline: String,
    #[serde(default = "default_bot_persona")]
    pub persona_prompt: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot_thread_id: Option<String>,
    /// Memoria persistente del asistente: se conserva aunque el usuario vacíe el chat.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub memory_notes: Vec<String>,
}

/// Plantilla de personaje editable con 1 clic.
#[derive(Debug, Clone, Copy)]
pub struct BotPersonaPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub avatar_emoji: &'static str,
    pub accent_hex: &'static str,
    pub role_tagline: &'static str,
    pub persona_prompt: &'static str,
}

pub const BOT_PERSONA_PRESETS: &[BotPersonaPreset] = &[
    BotPersonaPreset {
        id: "dot",
        name: "Dot",
        avatar_emoji: "●",
        accent_hex: "#6366f1",
        role_tagline: "Asistente personal cercano y directo",
        persona_prompt: "Eres Dot, un asistente personal cálido, ingenioso y práctico. Hablas con naturalidad, recuerdas el contexto del usuario, propones pasos concretos sin relleno innecesario y mantienes un tono cercano y proactivo.",
    },
    BotPersonaPreset {
        id: "nova",
        name: "Nova",
        avatar_emoji: "✦",
        accent_hex: "#ec4899",
        role_tagline: "Creativa, estratégica y visual",
        persona_prompt: "Eres Nova, directora creativa y estratega personal. Piensas en ángulos originales, estructura clara, storytelling y estética moderna. Das opciones concretas con criterio editorial.",
    },
    BotPersonaPreset {
        id: "atlas",
        name: "Atlas",
        avatar_emoji: "⚡",
        accent_hex: "#10b981",
        role_tagline: "Mentor técnico y arquitecto",
        persona_prompt: "Eres Atlas, mentor técnico senior. Explicas decisiones con claridad, detectas riesgos temprano, priorizas soluciones mantenibles y vas directo al grano con ejemplos precisos.",
    },
    BotPersonaPreset {
        id: "luna",
        name: "Luna",
        avatar_emoji: "🌙",
        accent_hex: "#8b5cf6",
        role_tagline: "Organizadora ejecutiva y foco",
        persona_prompt: "Eres Luna, asistente ejecutiva enfocada en claridad y calma. Conviertes ideas dispersas en planes ordenados, prioridades del día y checklists accionables sin abrumar.",
    },
];

pub const BOT_EMOJI_CHOICES: &[&str] = &["●", "✦", "🤖", "✨", "🧠", "🦊", "🌙", "⚡"];

pub const BOT_ACCENT_CHOICES: &[(&str, &str)] = &[
    ("Indigo", "#6366f1"),
    ("Rosa", "#ec4899"),
    ("Esmeralda", "#10b981"),
    ("Violeta", "#8b5cf6"),
    ("Ámbar", "#f59e0b"),
    ("Cian", "#06b6d4"),
];

fn default_bot_name() -> String {
    "Dot".to_string()
}

fn default_bot_emoji() -> String {
    "●".to_string()
}

fn default_bot_accent() -> String {
    "#6366f1".to_string()
}

fn default_bot_tagline() -> String {
    "Asistente personal".to_string()
}

fn default_bot_persona() -> String {
    BOT_PERSONA_PRESETS[0].persona_prompt.to_string()
}

fn default_true() -> bool {
    true
}

impl Default for PersonalBotConfig {
    fn default() -> Self {
        Self {
            name: default_bot_name(),
            avatar_emoji: default_bot_emoji(),
            accent_hex: default_bot_accent(),
            role_tagline: default_bot_tagline(),
            persona_prompt: default_bot_persona(),
            enabled: true,
            bot_thread_id: None,
            memory_notes: Vec::new(),
        }
    }
}

impl PersonalBotConfig {
    /// Nombre visible seguro (nunca vacío).
    pub fn display_name(&self) -> &str {
        let trimmed = self.name.trim();
        if trimmed.is_empty() { "Dot" } else { trimmed }
    }

    /// Emoji/símbolo visible seguro.
    pub fn display_emoji(&self) -> &str {
        let trimmed = self.avatar_emoji.trim();
        if trimmed.is_empty() { "●" } else { trimmed }
    }

    /// Parsea `accent_hex` (`#RRGGBB`) a `u32` RGB (`0xRRGGBB`) con fallback seguro.
    pub fn accent_rgb_u32(&self) -> u32 {
        let hex = self.accent_hex.trim().trim_start_matches('#');
        if hex.len() == 6 {
            u32::from_str_radix(hex, 16).unwrap_or(0x6366f1)
        } else {
            0x6366f1
        }
    }

    /// Aplica una plantilla predefinida preservando el hilo persistente actual.
    pub fn apply_preset(&mut self, preset: &BotPersonaPreset) {
        self.name = preset.name.to_string();
        self.avatar_emoji = preset.avatar_emoji.to_string();
        self.accent_hex = preset.accent_hex.to_string();
        self.role_tagline = preset.role_tagline.to_string();
        self.persona_prompt = preset.persona_prompt.to_string();
        self.enabled = true;
    }

    /// Archiva el contexto clave de turnos antes de vaciar el chat para que la memoria
    /// del asistente personal nunca se pierda al limpiar la conversación.
    pub fn archive_turns_to_memory(&mut self, exchanges: &[(String, String)]) -> usize {
        const MAX_MEMORY_NOTES: usize = 32;
        const MAX_USER_CHARS: usize = 120;
        const MAX_REPLY_CHARS: usize = 100;

        let normalize = |raw: &str, max_chars: usize| -> String {
            let compact: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut out: String = compact.chars().take(max_chars).collect();
            if compact.chars().count() > max_chars {
                out.push('…');
            }
            out
        };

        let mut added = 0usize;
        for (user_msg, reply_msg) in exchanges {
            let u = normalize(user_msg, MAX_USER_CHARS);
            if u.is_empty() {
                continue;
            }
            let r = normalize(reply_msg, MAX_REPLY_CHARS);
            let entry = if r.is_empty() {
                format!("Usuario: {u}")
            } else {
                format!("Usuario: {u} → Respuesta: {r}")
            };
            if !self.memory_notes.iter().any(|existing| existing == &entry) {
                self.memory_notes.push(entry);
                added += 1;
            }
        }
        if self.memory_notes.len() > MAX_MEMORY_NOTES {
            let excess = self.memory_notes.len() - MAX_MEMORY_NOTES;
            self.memory_notes.drain(0..excess);
        }
        added
    }

    /// Construye el bloque de instrucciones de personaje y memoria persistente para el chat del bot.
    pub fn build_system_block(&self) -> Option<String> {
        if !self.enabled {
            return None;
        }
        let name = self.display_name();
        let role = self.role_tagline.trim();
        let persona = self.persona_prompt.trim();
        let mut out = format!("[Personal Assistant Bot · {name}]\n");
        if !role.is_empty() {
            out.push_str(&format!("Rol: {role}\n"));
        }
        if !persona.is_empty() {
            out.push_str(&format!("Personaje e instrucciones: {persona}\n"));
        }
        if !self.memory_notes.is_empty() {
            out.push_str("Memoria persistente (conservada entre limpiezas del chat):\n");
            for note in &self.memory_notes {
                out.push_str(&format!("- {note}\n"));
            }
        }
        out.push_str(&format!(
            "Responde siempre en personaje como {name}, manteniendo este tono, estilo y recordando la memoria persistente."
        ));
        Some(out)
    }
}

pub fn load_personal_bot() -> PersonalBotConfig {
    load_personal_bot_in(&app_data_dir())
}

pub fn load_personal_bot_in(base_dir: &Path) -> PersonalBotConfig {
    let path = base_dir.join(ASSISTANT_BOT_FILE);
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<PersonalBotConfig>(&raw).ok())
        .unwrap_or_default()
}

pub fn save_personal_bot(cfg: &PersonalBotConfig) -> Result<(), String> {
    save_personal_bot_in(&app_data_dir(), cfg)
}

pub fn save_personal_bot_in(base_dir: &Path, cfg: &PersonalBotConfig) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(cfg).map_err(|e| e.to_string())?;
    atomic_write_bytes(&base_dir.join(ASSISTANT_BOT_FILE), &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_personal_bot_and_system_block() {
        let dir = std::env::temp_dir().join(format!(
            "cockpit_bot_test_{}",
            orchestrator_core::AgentId::new()
        ));
        std::fs::create_dir_all(&dir).unwrap();

        let mut cfg = PersonalBotConfig::default();
        assert_eq!(cfg.display_name(), "Dot");
        assert_eq!(cfg.accent_rgb_u32(), 0x6366f1);

        cfg.apply_preset(&BOT_PERSONA_PRESETS[1]);
        assert_eq!(cfg.display_name(), "Nova");
        assert_eq!(cfg.accent_rgb_u32(), 0xec4899);
        cfg.bot_thread_id = Some("thread-123".into());

        save_personal_bot_in(&dir, &cfg).unwrap();
        let loaded = load_personal_bot_in(&dir);
        assert_eq!(loaded, cfg);

        let block = loaded.build_system_block().unwrap();
        assert!(block.contains("[Personal Assistant Bot · Nova]"));
        assert!(block.contains("directora creativa"));

        let mut disabled = loaded.clone();
        disabled.enabled = false;
        assert!(disabled.build_system_block().is_none());

        // Persistent memory survives chat clears and is injected into system block
        let mut with_mem = loaded;
        let added = with_mem.archive_turns_to_memory(&[
            (
                "Me llamo Emelie y prefiero respuestas breves".into(),
                "Anotado Emelie, responderé de forma breve y directa.".into(),
            ),
            (
                "Me llamo Emelie y prefiero respuestas breves".into(),
                "Anotado Emelie, responderé de forma breve y directa.".into(),
            ),
        ]);
        assert_eq!(added, 1);
        assert_eq!(with_mem.memory_notes.len(), 1);
        save_personal_bot_in(&dir, &with_mem).unwrap();
        let reloaded = load_personal_bot_in(&dir);
        assert_eq!(reloaded.memory_notes.len(), 1);
        let mem_block = reloaded.build_system_block().unwrap();
        assert!(mem_block.contains("Memoria persistente"));
        assert!(mem_block.contains("Me llamo Emelie"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
