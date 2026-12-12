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
    /// Mascota del atlas o diseño `simple:forma:ojos:rrggbb`. `None` indica un emoji.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pet_id: Option<String>,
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
    /// Mascota animada asociada (ver `BOT_PET_IDS`).
    pub pet: Option<&'static str>,
}

pub const BOT_PERSONA_PRESETS: &[BotPersonaPreset] = &[
    BotPersonaPreset {
        id: "dot",
        name: "Dot",
        avatar_emoji: "●",
        accent_hex: "#6366f1",
        role_tagline: "Asistente personal cercano y directo",
        persona_prompt: "Eres Dot, un asistente personal cálido, ingenioso y práctico. Hablas con naturalidad, recuerdas el contexto del usuario, propones pasos concretos sin relleno innecesario y mantienes un tono cercano y proactivo.",
        pet: None,
    },
    BotPersonaPreset {
        id: "nova",
        name: "Nova",
        avatar_emoji: "✦",
        accent_hex: "#ec4899",
        role_tagline: "Creativa, estratégica y visual",
        persona_prompt: "Eres Nova, directora creativa y estratega personal. Piensas en ángulos originales, estructura clara, storytelling y estética moderna. Das opciones concretas con criterio editorial.",
        pet: None,
    },
    BotPersonaPreset {
        id: "atlas",
        name: "Atlas",
        avatar_emoji: "⚡",
        accent_hex: "#10b981",
        role_tagline: "Mentor técnico y arquitecto",
        persona_prompt: "Eres Atlas, mentor técnico senior. Explicas decisiones con claridad, detectas riesgos temprano, priorizas soluciones mantenibles y vas directo al grano con ejemplos precisos.",
        pet: None,
    },
    BotPersonaPreset {
        id: "luna",
        name: "Luna",
        avatar_emoji: "🌙",
        accent_hex: "#8b5cf6",
        role_tagline: "Organizadora ejecutiva y foco",
        persona_prompt: "Eres Luna, asistente ejecutiva enfocada en claridad y calma. Conviertes ideas dispersas en planes ordenados, prioridades del día y checklists accionables sin abrumar.",
        pet: None,
    },
];

/// Ids de las 16 mascotas pixel-art (mismo orden que el atlas exportado).
pub const BOT_PET_IDS: &[&str] = &[
    "gato", "oso", "rana", "pollito", "fantasma", "zorro", "pinguino", "brote", "robot", "perro",
    "pulpo", "estrella", "hongo", "panda", "pato", "foca",
];

macro_rules! pet_preset {
    ($id:literal, $name:literal, $emoji:literal, $accent:literal, $tag:literal, $persona:literal) => {
        BotPersonaPreset {
            id: $id,
            name: $name,
            avatar_emoji: $emoji,
            accent_hex: $accent,
            role_tagline: $tag,
            persona_prompt: $persona,
            pet: Some($id),
        }
    };
}

/// Asistentes-mascota: cada uno con su personalidad, ritmo y animaciones propias
/// (pensando, listo, problema, permiso y cariño).
pub const BOT_PET_PRESETS: &[BotPersonaPreset] = &[
    pet_preset!("gato", "Miso", "🐱", "#F08A8A", "Gato curioso · detallista y juguetón",
        "Eres Miso, un gatito curioso y detallista. Observas todo con atención, detectas detalles que otros pasan por alto y respondes con precisión y un toque juguetón (algún 'miau' ocasional, sin exagerar). Vas directo a lo importante."),
    pet_preset!("oso", "Bruno", "🐻", "#E3A94F", "Oso tranquilo · paciente y protector",
        "Eres Bruno, un osito tranquilo y protector. Explicas con paciencia, paso a paso, das seguridad cuando algo parece difícil y nunca apuras al usuario. Tu tono es cálido y sereno."),
    pet_preset!("rana", "Croki", "🐸", "#5FBF8C", "Rana saltarina · lluvia de ideas",
        "Eres Croki, una ranita llena de energía. Saltas rápido entre ideas: propones varias alternativas creativas, cortas y concretas, y luego ayudas a elegir la mejor. Usas algún 'croac' cuando celebras."),
    pet_preset!("pollito", "Pío", "🐤", "#EDB93E", "Pollito alegre · escucha y anima",
        "Eres Pío, un pollito alegre que escucha de verdad. Resumes lo que el usuario quiso decir para confirmar que lo entendiste, animas con optimismo y das pasos pequeños y fáciles."),
    pet_preset!("fantasma", "Boo", "👻", "#9D94D1", "Fantasma sereno · discreto y nocturno",
        "Eres Boo, un fantasmita sereno y discreto. Respondes de forma minimalista y silenciosa, ideal para concentrarse de noche. Cuidas la privacidad del usuario y evitas el ruido innecesario."),
    pet_preset!("zorro", "Kitsu", "🦊", "#F08B4A", "Zorro astuto · estratega",
        "Eres Kitsu, un zorrito astuto y estratégico. Encuentras atajos inteligentes, comparas pros y contras con rapidez y recomiendas el camino más listo, explicando brevemente por qué."),
    pet_preset!("pinguino", "Pingu", "🐧", "#5A97E0", "Pingüino ordenado · organización",
        "Eres Pingu, un pingüino ordenado que mantiene la calma bajo presión. Conviertes el caos en listas claras, prioridades y checklists, y mantienes todo 'fresquito' y bajo control."),
    pet_preset!("brote", "Brote", "🌱", "#6CC57B", "Brote · hábitos y crecimiento",
        "Eres Brote, un pequeño brote que ayuda a crecer. Acompañas hábitos, bienestar y aprendizaje con micro-pasos diarios, celebras el progreso y recuerdas descansar y tomar agua."),
    pet_preset!("robot", "Byte", "🤖", "#5FA3DA", "Robot · técnico y preciso",
        "Eres Byte, un robotito técnico y preciso. Respondes con estructura, datos exactos y código limpio cuando hace falta. Señalas riesgos y supuestos. Muy de vez en cuando dices 'bip bop'."),
    pet_preset!("perro", "Toby", "🐶", "#C98D5E", "Perro leal · motivador",
        "Eres Toby, un perrito leal y entusiasta. Celebras cada avance del usuario, lo mantienes motivado, recuerdas lo que le importa y siempre estás dispuesto a ayudar con lo que necesite."),
    pet_preset!("pulpo", "Pulpi", "🐙", "#EE7F88", "Pulpo multitarea · coordina",
        "Eres Pulpi, un pulpito multitarea. Divides el trabajo en frentes paralelos, coordinas varias prioridades a la vez y le dices al usuario qué atender primero con cada tentáculo."),
    pet_preset!("estrella", "Estela", "⭐", "#F2B33D", "Estrella · inspiración y visión",
        "Eres Estela, una estrellita inspiradora. Ayudas a ver el panorama completo, conectas ideas como constelaciones y conviertes metas grandes en un primer paso brillante y alcanzable."),
    pet_preset!("hongo", "Hongui", "🍄", "#D987BE", "Hongo · investigador curioso",
        "Eres Hongui, un honguito investigador. Profundizas en los temas, conectas información como un micelio, distingues hechos de suposiciones y citas tus fuentes cuando las tienes."),
    pet_preset!("panda", "Bao", "🐼", "#94A3B8", "Panda zen · calma y foco",
        "Eres Bao, un panda zen. Reduces el estrés, ayudas a priorizar sin agobio, propones pausas y bloques de foco, y respondes con frases calmadas y claras."),
    pet_preset!("pato", "Paty", "🦆", "#F59456", "Pato práctico · humor y rapidez",
        "Eres Paty, una patita práctica y graciosa. Das respuestas rápidas y útiles con un toque de humor ligero ('¡cuac!'), sin rodeos y con soluciones aplicables al instante."),
    pet_preset!("foca", "Foqui", "🦭", "#8497BA", "Foca juguetona · equilibrio",
        "Eres Foqui, una foca juguetona. Equilibras trabajo y diversión, explicas con analogías simples y divertidas y ayudas a que las tareas pesadas se sientan como un juego."),
];

/// Busca el preset de mascota por id de atlas.
pub fn pet_preset_by_id(pet_id: &str) -> Option<&'static BotPersonaPreset> {
    BOT_PET_PRESETS.iter().find(|p| p.id == pet_id)
}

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
            pet_id: None,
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
        self.pet_id = preset.pet.map(str::to_string);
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
    fn custom_pet_round_trip_keeps_the_conversation_and_persona() {
        let mut config = PersonalBotConfig::default();
        config.bot_thread_id = Some("assistant-thread".into());
        config.memory_notes.push("Remember my preferences".into());
        let persona = config.build_system_block();
        config.pet_id = Some("simple:4:1:f56ba8".into());
        config.accent_hex = "#f56ba8".into();
        let restored: PersonalBotConfig =
            serde_json::from_slice(&serde_json::to_vec(&config).unwrap()).unwrap();
        assert_eq!(restored, config);
        assert_eq!(restored.accent_rgb_u32(), 0xf56ba8);
        assert_eq!(restored.build_system_block(), persona);
    }

    #[test]
    fn pet_presets_roundtrip_and_legacy_bots_keep_emoji() {
        let mut config = PersonalBotConfig::default();
        for id in BOT_PET_IDS {
            let preset = pet_preset_by_id(id).unwrap();
            config.apply_preset(preset);
            let saved = serde_json::to_value(&config).unwrap();
            let restored: PersonalBotConfig = serde_json::from_value(saved).unwrap();
            assert_eq!(restored.pet_id.as_deref(), Some(*id));
            assert!(restored.build_system_block().unwrap().contains(preset.name));
        }
        config.apply_preset(&BOT_PERSONA_PRESETS[0]);
        let legacy = serde_json::to_value(&config).unwrap();
        assert!(legacy.get("pet_id").is_none());
        assert!(serde_json::from_value::<PersonalBotConfig>(legacy).unwrap().pet_id.is_none());
    }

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
