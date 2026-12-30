// cockpit-size: PersonalBotConfig, BotProfiles atomic lock persistence, presets, and roundtrip tests share private schema invariants.
//! Cockpit and Cluster share this file format. The first assistant retains the
//! original flat JSON layout and the rest have permanent, independent identities.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::Path;

use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod assignments;
pub use assignments::BotLink;

const ASSISTANT_BOT_FILE: &str = "assistant_bot.json";

/// Configuración persistente del bot asistente personal dentro de la app.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PersonalBotConfig {
    /// Zero is reserved for the original assistant, including old installations.
    #[serde(default, skip_serializing_if = "primary_id")]
    pub profile_id: u64,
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
    /// Mascota vectorial (`beta:` por defecto, o las opciones `simple:` / `glass:`). `None` indica solo icono.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pet_id: Option<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub cockpit_links: std::collections::BTreeSet<BotLink>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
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
    pet_preset!(
        "gato",
        "Miso",
        "🐱",
        "#F08A8A",
        "Gato curioso · detallista y juguetón",
        "Eres Miso, un gatito curioso y detallista. Observas todo con atención, detectas detalles que otros pasan por alto y respondes con precisión y un toque juguetón (algún 'miau' ocasional, sin exagerar). Vas directo a lo importante."
    ),
    pet_preset!(
        "oso",
        "Bruno",
        "🐻",
        "#E3A94F",
        "Oso tranquilo · paciente y protector",
        "Eres Bruno, un osito tranquilo y protector. Explicas con paciencia, paso a paso, das seguridad cuando algo parece difícil y nunca apuras al usuario. Tu tono es cálido y sereno."
    ),
    pet_preset!(
        "rana",
        "Croki",
        "🐸",
        "#5FBF8C",
        "Rana saltarina · lluvia de ideas",
        "Eres Croki, una ranita llena de energía. Saltas rápido entre ideas: propones varias alternativas creativas, cortas y concretas, y luego ayudas a elegir la mejor. Usas algún 'croac' cuando celebras."
    ),
    pet_preset!(
        "pollito",
        "Pío",
        "🐤",
        "#EDB93E",
        "Pollito alegre · escucha y anima",
        "Eres Pío, un pollito alegre que escucha de verdad. Resumes lo que el usuario quiso decir para confirmar que lo entendiste, animas con optimismo y das pasos pequeños y fáciles."
    ),
    pet_preset!(
        "fantasma",
        "Boo",
        "👻",
        "#9D94D1",
        "Fantasma sereno · discreto y nocturno",
        "Eres Boo, un fantasmita sereno y discreto. Respondes de forma minimalista y silenciosa, ideal para concentrarse de noche. Cuidas la privacidad del usuario y evitas el ruido innecesario."
    ),
    pet_preset!(
        "zorro",
        "Kitsu",
        "🦊",
        "#F08B4A",
        "Zorro astuto · estratega",
        "Eres Kitsu, un zorrito astuto y estratégico. Encuentras atajos inteligentes, comparas pros y contras con rapidez y recomiendas el camino más listo, explicando brevemente por qué."
    ),
    pet_preset!(
        "pinguino",
        "Pingu",
        "🐧",
        "#5A97E0",
        "Pingüino ordenado · organización",
        "Eres Pingu, un pingüino ordenado que mantiene la calma bajo presión. Conviertes el caos en listas claras, prioridades y checklists, y mantienes todo 'fresquito' y bajo control."
    ),
    pet_preset!(
        "brote",
        "Brote",
        "🌱",
        "#6CC57B",
        "Brote · hábitos y crecimiento",
        "Eres Brote, un pequeño brote que ayuda a crecer. Acompañas hábitos, bienestar y aprendizaje con micro-pasos diarios, celebras el progreso y recuerdas descansar y tomar agua."
    ),
    pet_preset!(
        "robot",
        "Byte",
        "🤖",
        "#5FA3DA",
        "Robot · técnico y preciso",
        "Eres Byte, un robotito técnico y preciso. Respondes con estructura, datos exactos y código limpio cuando hace falta. Señalas riesgos y supuestos. Muy de vez en cuando dices 'bip bop'."
    ),
    pet_preset!(
        "perro",
        "Toby",
        "🐶",
        "#C98D5E",
        "Perro leal · motivador",
        "Eres Toby, un perrito leal y entusiasta. Celebras cada avance del usuario, lo mantienes motivado, recuerdas lo que le importa y siempre estás dispuesto a ayudar con lo que necesite."
    ),
    pet_preset!(
        "pulpo",
        "Pulpi",
        "🐙",
        "#EE7F88",
        "Pulpo multitarea · coordina",
        "Eres Pulpi, un pulpito multitarea. Divides el trabajo en frentes paralelos, coordinas varias prioridades a la vez y le dices al usuario qué atender primero con cada tentáculo."
    ),
    pet_preset!(
        "estrella",
        "Estela",
        "⭐",
        "#F2B33D",
        "Estrella · inspiración y visión",
        "Eres Estela, una estrellita inspiradora. Ayudas a ver el panorama completo, conectas ideas como constelaciones y conviertes metas grandes en un primer paso brillante y alcanzable."
    ),
    pet_preset!(
        "hongo",
        "Hongui",
        "🍄",
        "#D987BE",
        "Hongo · investigador curioso",
        "Eres Hongui, un honguito investigador. Profundizas en los temas, conectas información como un micelio, distingues hechos de suposiciones y citas tus fuentes cuando las tienes."
    ),
    pet_preset!(
        "panda",
        "Bao",
        "🐼",
        "#94A3B8",
        "Panda zen · calma y foco",
        "Eres Bao, un panda zen. Reduces el estrés, ayudas a priorizar sin agobio, propones pausas y bloques de foco, y respondes con frases calmadas y claras."
    ),
    pet_preset!(
        "pato",
        "Paty",
        "🦆",
        "#F59456",
        "Pato práctico · humor y rapidez",
        "Eres Paty, una patita práctica y graciosa. Das respuestas rápidas y útiles con un toque de humor ligero ('¡cuac!'), sin rodeos y con soluciones aplicables al instante."
    ),
    pet_preset!(
        "foca",
        "Foqui",
        "🦭",
        "#8497BA",
        "Foca juguetona · equilibrio",
        "Eres Foqui, una foca juguetona. Equilibras trabajo y diversión, explicas con analogías simples y divertidas y ayudas a que las tareas pesadas se sientan como un juego."
    ),
];

/// Busca el preset de mascota por id de atlas.
pub fn pet_preset_by_id(pet_id: &str) -> Option<&'static BotPersonaPreset> {
    BOT_PET_PRESETS.iter().find(|p| p.id == pet_id)
}

fn default_bot_name() -> String {
    "Asistente".to_string()
}

fn default_bot_emoji() -> String {
    "✦".to_string()
}

fn default_bot_accent() -> String {
    "#6366f1".to_string()
}

fn default_bot_tagline() -> String {
    "Asistente personal".to_string()
}

fn default_bot_persona() -> String {
    "Hablas con naturalidad, propones pasos concretos y mantienes un tono cercano y práctico."
        .into()
}

fn default_true() -> bool {
    true
}

impl Default for PersonalBotConfig {
    fn default() -> Self {
        // Only new profiles get Pit. Serde's field defaults retain the legacy
        // name, accent and icon-only appearance of existing installations.
        Self {
            profile_id: 0,
            extra: BTreeMap::new(),
            cockpit_links: Default::default(),
            name: "Pit".into(),
            avatar_emoji: default_bot_emoji(),
            accent_hex: "#5984ff".into(),
            role_tagline: default_bot_tagline(),
            persona_prompt: default_bot_persona(),
            enabled: true,
            bot_thread_id: None,
            memory_notes: Vec::new(),
            pet_id: Some(orchestrator_core::pet_beta::DEFAULT_PET_ID.into()),
        }
    }
}

impl PersonalBotConfig {
    pub fn pet_id(&self) -> Option<&str> {
        self.pet_id.as_deref()
    }

    /// A fresh draft never inherits another assistant's memory or chat.
    pub fn new_profile(name: String) -> Result<Self, String> {
        let mut bytes = [0; 8];
        SystemRandom::new()
            .fill(&mut bytes)
            .map_err(|e| e.to_string())?;
        Ok(Self {
            profile_id: u64::from_le_bytes(bytes).max(1),
            name,
            ..Self::default()
        })
    }

    pub fn use_icon(&mut self) {
        self.pet_id = None;
        self.avatar_emoji = default_bot_emoji();
    }

    /// Editors can stay open while either app archives a conversation.
    fn apply_profile(&mut self, draft: &Self) {
        self.name.clone_from(&draft.name);
        self.avatar_emoji.clone_from(&draft.avatar_emoji);
        self.accent_hex.clone_from(&draft.accent_hex);
        self.role_tagline.clone_from(&draft.role_tagline);
        self.persona_prompt.clone_from(&draft.persona_prompt);
        self.enabled = draft.enabled;
        self.pet_id.clone_from(&draft.pet_id);
    }

    /// Nombre visible seguro (nunca vacío).
    pub fn display_name(&self) -> &str {
        let trimmed = self.name.trim();
        if trimmed.is_empty() {
            "Asistente"
        } else {
            trimmed
        }
    }

    /// Emoji/símbolo visible seguro.
    pub fn display_emoji(&self) -> &str {
        let trimmed = self.avatar_emoji.trim();
        if trimmed.is_empty() { "✦" } else { trimmed }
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

    pub fn use_pixel_pet(&mut self, preset: &BotPersonaPreset) {
        self.avatar_emoji = preset.avatar_emoji.to_string();
        self.accent_hex = preset.accent_hex.to_string();
        self.pet_id = preset.pet.map(str::to_string);
    }

    /// Aplica una plantilla predefinida preservando el hilo persistente actual.
    pub fn apply_preset(&mut self, preset: &BotPersonaPreset) {
        self.use_pixel_pet(preset);
        self.name = preset.name.to_string();
        self.role_tagline = preset.role_tagline.to_string();
        self.persona_prompt = preset.persona_prompt.to_string();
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

        // Never evict a saved note just because the user cleared a long chat.
        // Fill available slots with the newest unique notes, in chronological order.
        let first = self.memory_notes.len();
        for (user_msg, reply_msg) in exchanges.iter().rev() {
            if self.memory_notes.len() >= MAX_MEMORY_NOTES {
                break;
            }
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
            }
        }
        self.memory_notes[first..].reverse();
        self.memory_notes.len() - first
    }

    /// Construye el bloque de instrucciones de personaje y memoria persistente para el chat del bot.
    pub fn build_system_block(&self) -> Option<String> {
        self.persona(true)
    }

    pub fn persona(&self, private_chat: bool) -> Option<String> {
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
        // Dedicated notes are private even if this assistant owns multiple projects.
        if !private_chat {
            return Some(out);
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

fn primary_id(id: &u64) -> bool {
    *id == 0
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotProfiles {
    #[serde(flatten)]
    pub primary: PersonalBotConfig,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_assistants: Vec<PersonalBotConfig>,
}

impl BotProfiles {
    pub fn iter(&self) -> impl Iterator<Item = &PersonalBotConfig> {
        std::iter::once(&self.primary).chain(&self.additional_assistants)
    }

    pub fn get_mut(&mut self, id: u64) -> Result<&mut PersonalBotConfig, String> {
        std::iter::once(&mut self.primary)
            .chain(&mut self.additional_assistants)
            .find(|bot| bot.profile_id == id)
            .ok_or_else(|| "Asistente no disponible".into())
    }

    pub fn save_draft(&mut self, draft: &PersonalBotConfig, creating: bool) -> Result<(), String> {
        if !creating {
            // An editor opened before removal must never resurrect the profile.
            self.get_mut(draft.profile_id)?.apply_profile(draft);
            return Ok(());
        }
        if self.iter().any(|bot| bot.profile_id == draft.profile_id)
            || self.primary.extra.get("archived_assistants")
                .and_then(Value::as_array)
                .is_some_and(|archive| archive.iter().any(|old| {
                    old.get("profile_id").and_then(Value::as_u64) == Some(draft.profile_id)
                }))
        {
            return Err("Ya existe un asistente con este identificador".into());
        }
        let mut bot = PersonalBotConfig {
            profile_id: draft.profile_id,
            ..Default::default()
        };
        bot.apply_profile(draft);
        self.additional_assistants.push(bot);
        Ok(())
    }

    pub fn remove_secondary(&mut self, id: u64) -> Result<(), String> {
        if id == 0 {
            return Err("El asistente principal está protegido".into());
        }
        let index = self.additional_assistants.iter().position(|bot| bot.profile_id == id)
            .ok_or_else(|| "Asistente no disponible".to_owned())?;
        // Archive the latest full record in the same atomic write. Older clients
        // retain unknown fields. Cluster history and drafts remain under their IDs.
        let saved = serde_json::to_value(&self.additional_assistants[index])
            .map_err(|e| e.to_string())?;
        self.primary.extra.entry("archived_assistants".into())
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or_else(|| "No se pudo leer el archivo de asistentes".to_owned())?
            .push(saved);
        self.additional_assistants.remove(index);
        Ok(())
    }

    pub fn validate(&self) -> Result<(), String> {
        let mut profiles = HashSet::new();
        let mut threads = HashSet::new();
        if self.primary.profile_id != 0
            || self.iter().any(|bot| {
                !profiles.insert(bot.profile_id)
                    || bot
                        .bot_thread_id
                        .as_deref()
                        .is_some_and(|id| !threads.insert(id.trim().to_ascii_lowercase()))
            })
        {
            return Err("Hay identificadores de asistente o de chat repetidos".into());
        }
        Ok(())
    }
}

fn read_profiles(dir: &Path) -> Result<Option<BotProfiles>, String> {
    let bytes = match fs::read(dir.join(ASSISTANT_BOT_FILE)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let profiles: BotProfiles = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    profiles.validate()?;
    Ok(Some(profiles))
}

// Both applications lock a stable sibling: the JSON itself is replaced atomically.
// Always merge against the latest revision; never overwrite an unreadable file.
fn update_profiles_in(
    dir: &Path,
    fallback: &BotProfiles,
    edit: impl FnOnce(&mut BotProfiles) -> Result<(), String>,
) -> Result<BotProfiles, String> {
    let lock = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(dir.join(".assistant_bot.lock"))
        .map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;
    let mut profiles = read_profiles(dir)?.unwrap_or_else(|| fallback.clone());
    edit(&mut profiles)?;
    profiles.validate()?;
    let bytes = serde_json::to_vec_pretty(&profiles).map_err(|e| e.to_string())?;
    let mut tmp = tempfile::Builder::new()
        .prefix(".assistant_bot.")
        .tempfile_in(dir)
        .map_err(|e| e.to_string())?;
    tmp.write_all(&bytes).map_err(|e| e.to_string())?;
    tmp.flush().map_err(|e| e.to_string())?;
    tmp.persist(dir.join(ASSISTANT_BOT_FILE))
        .map_err(|e| e.error.to_string())?;
    Ok(profiles)
}

pub fn load_bot_profiles() -> BotProfiles {
    read_profiles(&crate::skills::app_data_dir())
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub fn update_bot_profiles(
    fallback: &BotProfiles,
    edit: impl FnOnce(&mut BotProfiles) -> Result<(), String>,
) -> Result<BotProfiles, String> {
    let dir = crate::skills::app_data_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    update_profiles_in(&dir, fallback, edit)
}

pub fn load_personal_bot() -> PersonalBotConfig {
    load_bot_profiles().primary
}

pub fn load_personal_bot_in(base_dir: &Path) -> PersonalBotConfig {
    read_profiles(base_dir)
        .ok()
        .flatten()
        .unwrap_or_default()
        .primary
}

pub fn save_personal_bot(cfg: &PersonalBotConfig) -> Result<(), String> {
    save_personal_bot_in(&crate::skills::app_data_dir(), cfg)
}

pub fn save_personal_bot_in(base_dir: &Path, cfg: &PersonalBotConfig) -> Result<(), String> {
    fs::create_dir_all(base_dir).map_err(|e| e.to_string())?;
    update_profiles_in(base_dir, &BotProfiles::default(), |profiles| {
        *profiles.get_mut(cfg.profile_id)? = cfg.clone();
        Ok(())
    })
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clearing_a_long_chat_keeps_existing_memory_and_deduplicates_new_notes() {
        let mut bot = PersonalBotConfig::default();
        bot.memory_notes = (0..30).map(|n| format!("saved {n}")).collect();
        let existing = bot.memory_notes.clone();
        let pairs: Vec<_> = (0..80).map(|n| (format!("prompt {}", n / 2), String::new())).collect();
        assert_eq!(bot.archive_turns_to_memory(&pairs), 2);
        assert_eq!(&bot.memory_notes[..30], &existing);
        assert!(bot.memory_notes[30].ends_with("38"));
        assert!(bot.memory_notes[31].ends_with("39"));
        assert_eq!(bot.archive_turns_to_memory(&pairs), 0);
    }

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
        config.use_icon();
        let legacy = serde_json::to_value(&config).unwrap();
        assert!(legacy.get("pet_id").is_none());
        assert!(
            serde_json::from_value::<PersonalBotConfig>(legacy)
                .unwrap()
                .pet_id
                .is_none()
        );
    }

    #[test]
    fn roundtrip_personal_bot_and_system_block() {
        let dir = std::env::temp_dir().join(format!(
            "cockpit_bot_test_{}",
            orchestrator_core::AgentId::new()
        ));
        std::fs::create_dir_all(&dir).unwrap();

        let mut cfg = PersonalBotConfig::default();
        assert_eq!(cfg.display_name(), "Pit");
        assert_eq!(cfg.accent_rgb_u32(), 0x5984ff);
        assert_eq!(cfg.pet_id(), Some(orchestrator_core::pet_beta::DEFAULT_PET_ID));

        cfg.apply_preset(&BOT_PET_PRESETS[0]);
        assert_eq!(cfg.display_name(), "Miso");
        assert_eq!(cfg.accent_rgb_u32(), 0xf08a8a);
        cfg.bot_thread_id = Some("thread-123".into());

        save_personal_bot_in(&dir, &cfg).unwrap();
        let loaded = load_personal_bot_in(&dir);
        assert_eq!(loaded, cfg);

        let block = loaded.build_system_block().unwrap();
        assert!(block.contains("[Personal Assistant Bot · Miso]"));
        assert!(block.contains("gatito curioso"));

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

    #[test]
    fn legacy_profiles_and_stale_editors_preserve_each_others_threads_and_memories() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(ASSISTANT_BOT_FILE);
        fs::write(
            &file,
            r#"{"name":"Sam","memory_notes":["first"],"bot_thread_id":"a","future":42}"#,
        )
        .unwrap();
        let initial = read_profiles(dir.path()).unwrap().unwrap();
        let mut second = PersonalBotConfig::new_profile("Sam".into()).unwrap();
        let id = second.profile_id;
        second.apply_preset(&BOT_PET_PRESETS[2]);
        second.name = "Sam".into();
        let update = |bots: &mut BotProfiles| {
            bots.save_draft(&second, true)?;
            let bot = bots.get_mut(id)?;
            assert!(bot.memory_notes.is_empty());
            assert!(bot.bot_thread_id.is_none());
            bot.bot_thread_id = Some("b".into());
            bot.archive_turns_to_memory(&[("second".into(), "answer".into())]);
            Ok(())
        };
        update_profiles_in(dir.path(), &initial, update).unwrap();
        let mut stale = initial.primary.clone();
        stale.use_icon();
        stale.name = "First".into();
        update_profiles_in(dir.path(), &initial, |bots| {
            bots.save_draft(&stale, false)?;
            bots.save_draft(&second, false)?;
            Ok(())
        })
        .unwrap();
        let persisted = read_profiles(dir.path()).unwrap().unwrap();
        let primary = &persisted.primary;
        let other = &persisted.additional_assistants[0];
        assert_eq!(primary.display_name(), "First");
        assert_eq!(primary.extra["future"], 42);
        assert_eq!(primary.bot_thread_id.as_deref(), Some("a"));
        assert_eq!(other.bot_thread_id.as_deref(), Some("b"));
        assert_eq!(other.pet_id(), Some("rana"));
        assert!(other.build_system_block().unwrap().contains("second"));
        assert!(!primary.build_system_block().unwrap().contains("second"));
        assert!(!other.build_system_block().unwrap().contains("- first"));
        let raw: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(raw["name"], "First");
        assert_eq!(raw["additional_assistants"].as_array().unwrap().len(), 1);
        assert!(
            update_profiles_in(dir.path(), &initial, |bots| {
                bots.get_mut(id)?.bot_thread_id = Some("a".into());
                Ok(())
            })
            .is_err()
        );
        assert_eq!(read_profiles(dir.path()).unwrap().unwrap(), persisted);
        fs::write(&file, b"{").unwrap();
        assert!(update_profiles_in(dir.path(), &initial, |_| Ok(())).is_err());
        assert_eq!(fs::read(file).unwrap(), b"{");
    }
}
