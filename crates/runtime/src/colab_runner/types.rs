//! Tipos, perfiles GPU, máquina de estados y persistencia para Google Colab GPU en Cockpit.

use serde::{Deserialize, Serialize};

/// Puerto local loopback por defecto para el túnel SSH hacia Project Maya en Colab G4.
pub const DEFAULT_COLAB_LLM_PORT: u16 = 18100;
/// Puerto remoto donde Project Maya escucha dentro de la VM de Colab.
pub const DEFAULT_MAYA_REMOTE_PORT: u16 = 8090;
/// Timeout por defecto de auto-stop por inactividad (minutos) para no quemar Compute Units.
pub const DEFAULT_IDLE_TIMEOUT_MINS: u32 = 15;
/// Mínimo permitido para auto-stop por inactividad (minutos).
pub const MIN_IDLE_TIMEOUT_MINS: u32 = 5;
/// Máximo permitido para auto-stop por inactividad (minutos).
pub const MAX_IDLE_TIMEOUT_MINS: u32 = 120;

/// Cuantización soportada para `llm-glm53` en Colab G4 (96 GB VRAM).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Glm53Tier {
    /// ~98 GiB en `/content` de Colab, 131K ctx (cold start más rápido).
    #[default]
    #[serde(rename = "2.51")]
    T251,
    /// ~120 GiB en `/content` de Colab, 196K ctx (balance calidad/arranque).
    #[serde(rename = "3.05")]
    T305,
    /// ~154 GiB en `/content` de Colab, 262K ctx (máxima calidad).
    #[serde(rename = "4.05")]
    T405,
}

impl Glm53Tier {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "2.51" | "251" | "iq2" | "fast" => Some(Self::T251),
            "3.05" | "305" | "iq3" | "balanced" => Some(Self::T305),
            "4.05" | "405" | "iq4" | "max" | "quality" => Some(Self::T405),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::T251 => "2.51",
            Self::T305 => "3.05",
            Self::T405 => "4.05",
        }
    }

    pub fn default_ctx(self) -> u32 {
        match self {
            Self::T251 => 131_072,
            Self::T305 => 196_608,
            Self::T405 => 262_144,
        }
    }

    pub fn model_id(self) -> String {
        format!("glm-5.3-flash-colab-{}", self.code())
    }

    pub fn approx_cloud_gib(self) -> u16 {
        match self {
            Self::T251 => 98,
            Self::T305 => 120,
            Self::T405 => 154,
        }
    }
}

/// Aceleradores GPU soportados por `google-colab-cli`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ColabGpu {
    #[default]
    T4,
    L4,
    A100,
    H100,
    G4,
}

impl ColabGpu {
    pub const ALL: &'static [Self] = &[Self::T4, Self::L4, Self::A100, Self::H100, Self::G4];

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "t4" => Some(Self::T4),
            "l4" => Some(Self::L4),
            "a100" => Some(Self::A100),
            "h100" => Some(Self::H100),
            "g4" => Some(Self::G4),
            _ => None,
        }
    }

    pub fn cli_flag(self) -> &'static str {
        match self {
            Self::T4 => "T4",
            Self::L4 => "L4",
            Self::A100 => "A100",
            Self::H100 => "H100",
            Self::G4 => "G4",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::T4 => "T4 16GB",
            Self::L4 => "L4 24GB",
            Self::A100 => "A100 40GB",
            Self::H100 => "H100 80GB",
            Self::G4 => "G4 96GB",
        }
    }

    pub fn short_label(self) -> &'static str {
        self.cli_flag()
    }

    pub fn vram_gb(self) -> u16 {
        match self {
            Self::T4 => 16,
            Self::L4 => 24,
            Self::A100 => 40,
            Self::H100 => 80,
            Self::G4 => 96,
        }
    }

    pub fn is_free_tier_friendly(self) -> bool {
        matches!(self, Self::T4)
    }

    /// G4 nunca debe recibir `--high-mem` (provoca error o coste innecesario en `colab-g4-glm53`).
    pub fn allows_high_mem_flag(self) -> bool {
        !matches!(self, Self::G4)
    }
}

/// Resuelve la GPU óptima para una tarea respetando las `eligible_gpus` de la cuenta del usuario.
///
/// - Si `requested` es `Some(g)`: valida que no esté explícitamente en `ineligible_gpus`.
/// - Si `requested` es `None` (modo Auto): elige la primera GPU de `preferred_order` habilitada
///   en `eligible_gpus`; si aún no se conocen `eligible_gpus`, usa el fallback seguro (`fallback`).
pub fn resolve_adaptive_gpu(
    requested: Option<ColabGpu>,
    preferred_order: &[ColabGpu],
    eligible_gpus: &[ColabGpu],
    ineligible_gpus: &[ColabGpu],
    fallback: ColabGpu,
) -> Result<ColabGpu, String> {
    if let Some(explicit) = requested {
        if !eligible_gpus.is_empty() && !eligible_gpus.contains(&explicit)
            || ineligible_gpus.contains(&explicit)
        {
            let avail = if eligible_gpus.is_empty() {
                "ninguna GPU de pago detectada".to_string()
            } else {
                eligible_gpus
                    .iter()
                    .map(|g| g.cli_flag())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            return Err(format!(
                "Tu cuenta de Google Colab no tiene habilitada la GPU `{}` (habilitadas: {}). Usa modo Auto o elige una GPU habilitada.",
                explicit.label(),
                avail
            ));
        }
        return Ok(explicit);
    }

    if !eligible_gpus.is_empty() {
        for &candidate in preferred_order {
            if eligible_gpus.contains(&candidate) {
                return Ok(candidate);
            }
        }
        return Ok(eligible_gpus[0]);
    }

    Ok(fallback)
}

/// Tamaños adaptativos de LLM en Google Colab (funciona desde cuenta Gratis T4 hasta Pro+ G4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ColabLlmSize {
    /// Detecta automáticamente la mejor GPU habilitada en la cuenta del usuario (`eligibleGpus`).
    #[default]
    Auto,
    /// Ligero (~7B, 32K ctx) — corre en T4 16 GB (apto para cuenta Gratis y Pro).
    Small,
    /// Medio (~14B, 64K ctx) — corre en L4 24 GB o superior.
    Medium,
    /// Grande (~32B, 64K ctx) — corre en A100 / H100 / G4 (40–96 GB).
    Large,
    /// Ultra (GLM-5.3 vía Project Maya, 131K–262K ctx) — requiere G4 96 GB.
    Ultra,
}

/// Plan concreto ya resuelto tras adaptar `ColabLlmSize` a las GPUs habilitadas de la cuenta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedColabLlmPlan {
    pub requested_size: ColabLlmSize,
    pub effective_size: ColabLlmSize,
    pub gpu: ColabGpu,
    pub model_id: String,
    pub backend_model: String,
    pub display_label: String,
    pub ctx: u32,
    pub glm53_tier: Option<Glm53Tier>,
    pub uses_maya: bool,
}

impl ColabLlmSize {
    pub const SELECTABLE: &'static [Self] = &[
        Self::Auto,
        Self::Small,
        Self::Medium,
        Self::Large,
        Self::Ultra,
    ];

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" | "adapt" | "adaptive" => Some(Self::Auto),
            "small" | "s" | "ligero" | "free" | "gratis" | "t4" | "7b" | "8b" => Some(Self::Small),
            "medium" | "m" | "medio" | "l4" | "14b" => Some(Self::Medium),
            "large" | "l" | "grande" | "a100" | "h100" | "32b" => Some(Self::Large),
            "ultra" | "xl" | "max" | "g4" | "glm53" | "llm-glm53" => Some(Self::Ultra),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
            Self::Ultra => "ultra",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Small => "Ligero · T4",
            Self::Medium => "Medio · L4",
            Self::Large => "Grande · A100",
            Self::Ultra => "Ultra · G4",
        }
    }

    pub fn detail_label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (según tu cuenta)",
            Self::Small => "Ligero (T4 16GB · 7B · Gratis/Pro)",
            Self::Medium => "Medio (L4 24GB · 14B · Pro)",
            Self::Large => "Grande (A100/H100 · 32B · Pro+)",
            Self::Ultra => "Ultra (G4 96GB · GLM-5.3 · Pro+)",
        }
    }

    /// Orden preferido de GPUs para cada tamaño (de más económico/adecuado a mayor).
    pub fn preferred_gpus(self) -> &'static [ColabGpu] {
        match self {
            Self::Auto => &[
                ColabGpu::G4,
                ColabGpu::H100,
                ColabGpu::A100,
                ColabGpu::L4,
                ColabGpu::T4,
            ],
            Self::Small => &[
                ColabGpu::T4,
                ColabGpu::L4,
                ColabGpu::A100,
                ColabGpu::H100,
                ColabGpu::G4,
            ],
            Self::Medium => &[ColabGpu::L4, ColabGpu::A100, ColabGpu::H100, ColabGpu::G4],
            Self::Large => &[ColabGpu::A100, ColabGpu::H100, ColabGpu::G4],
            Self::Ultra => &[ColabGpu::G4],
        }
    }

    pub fn default_ctx(self, tier: Glm53Tier) -> u32 {
        match self {
            Self::Auto | Self::Small => 32_768,
            Self::Medium => 65_536,
            Self::Large => 65_536,
            Self::Ultra => tier.default_ctx(),
        }
    }

    pub fn ollama_tag(self) -> Option<&'static str> {
        match self {
            Self::Small => Some("qwen2.5-coder:7b"),
            Self::Medium => Some("qwen2.5-coder:14b"),
            Self::Large => Some("qwen2.5-coder:32b"),
            Self::Auto | Self::Ultra => None,
        }
    }

    pub fn model_id(self, tier: Glm53Tier) -> String {
        match self {
            Self::Small | Self::Auto => "colab-small-qwen2.5-coder-7b".into(),
            Self::Medium => "colab-medium-qwen2.5-coder-14b".into(),
            Self::Large => "colab-large-qwen2.5-coder-32b".into(),
            Self::Ultra => tier.model_id(),
        }
    }

    /// Indica si este tamaño puede correr en la cuenta actual con las `eligible_gpus` conocidas.
    /// Cuando aún no se consultó `eligible_gpus` (vacío), devuelve `true` para no bloquear.
    pub fn is_supported_by(self, eligible_gpus: &[ColabGpu], ineligible_gpus: &[ColabGpu]) -> bool {
        if matches!(self, Self::Auto) {
            return true;
        }
        if !eligible_gpus.is_empty() {
            return self
                .preferred_gpus()
                .iter()
                .any(|g| eligible_gpus.contains(g));
        }
        if !ineligible_gpus.is_empty() {
            return self
                .preferred_gpus()
                .iter()
                .any(|g| !ineligible_gpus.contains(g));
        }
        true
    }

    /// Resuelve un plan ejecutable adaptándolo a las GPUs habilitadas y Compute Units de la cuenta.
    pub fn resolve_for(
        self,
        eligible_gpus: &[ColabGpu],
        ineligible_gpus: &[ColabGpu],
        remaining_cu: Option<f64>,
        tier: Glm53Tier,
        gpu_override: Option<ColabGpu>,
        ctx_override: Option<u32>,
    ) -> Result<ResolvedColabLlmPlan, String> {
        let has_paid_cu = remaining_cu.map(|cu| cu > 0.5).unwrap_or(true);

        let (effective_size, gpu) = match self {
            Self::Auto => {
                if let Some(explicit_gpu) = gpu_override {
                    let g = resolve_adaptive_gpu(
                        Some(explicit_gpu),
                        Self::Auto.preferred_gpus(),
                        eligible_gpus,
                        ineligible_gpus,
                        ColabGpu::T4,
                    )?;
                    let eff = match g {
                        ColabGpu::T4 => Self::Small,
                        ColabGpu::L4 => Self::Medium,
                        ColabGpu::A100 | ColabGpu::H100 => Self::Large,
                        ColabGpu::G4 => Self::Ultra,
                    };
                    (eff, g)
                } else if eligible_gpus.is_empty() {
                    // Sin telemetría previa de cuenta: T4 funciona en cuentas Free, Pro y Pro+ de todo el mundo.
                    (Self::Small, ColabGpu::T4)
                } else if has_paid_cu && eligible_gpus.contains(&ColabGpu::G4) {
                    (Self::Ultra, ColabGpu::G4)
                } else if has_paid_cu && eligible_gpus.contains(&ColabGpu::H100) {
                    (Self::Large, ColabGpu::H100)
                } else if has_paid_cu && eligible_gpus.contains(&ColabGpu::A100) {
                    (Self::Large, ColabGpu::A100)
                } else if has_paid_cu && eligible_gpus.contains(&ColabGpu::L4) {
                    (Self::Medium, ColabGpu::L4)
                } else if eligible_gpus.contains(&ColabGpu::T4) {
                    (Self::Small, ColabGpu::T4)
                } else {
                    let first = eligible_gpus[0];
                    let eff = match first {
                        ColabGpu::T4 => Self::Small,
                        ColabGpu::L4 => Self::Medium,
                        ColabGpu::A100 | ColabGpu::H100 => Self::Large,
                        ColabGpu::G4 => Self::Ultra,
                    };
                    (eff, first)
                }
            }
            concrete => {
                let fallback = concrete.preferred_gpus()[0];
                let chosen_gpu = if let Some(explicit_gpu) = gpu_override {
                    if !concrete.preferred_gpus().contains(&explicit_gpu) {
                        return Err(format!(
                            "El tamaño `{}` requiere una GPU de {} GB o más (no `{}`).",
                            concrete.short_label(),
                            fallback.vram_gb(),
                            explicit_gpu.label()
                        ));
                    }
                    resolve_adaptive_gpu(
                        Some(explicit_gpu),
                        concrete.preferred_gpus(),
                        eligible_gpus,
                        ineligible_gpus,
                        fallback,
                    )?
                } else {
                    if !concrete.is_supported_by(eligible_gpus, ineligible_gpus) {
                        let avail = if eligible_gpus.is_empty() {
                            "T4".to_string()
                        } else {
                            eligible_gpus
                                .iter()
                                .map(|g| g.cli_flag())
                                .collect::<Vec<_>>()
                                .join(", ")
                        };
                        return Err(format!(
                            "El tamaño `{}` no está habilitado en tu cuenta de Google Colab (GPUs habilitadas: {}). Elige `Auto` o un tamaño compatible (p. ej. `Ligero · T4`).",
                            concrete.detail_label(),
                            avail
                        ));
                    }
                    resolve_adaptive_gpu(
                        None,
                        concrete.preferred_gpus(),
                        eligible_gpus,
                        ineligible_gpus,
                        fallback,
                    )?
                };
                (concrete, chosen_gpu)
            }
        };

        let ctx = ctx_override.unwrap_or_else(|| effective_size.default_ctx(tier));
        let uses_maya = matches!(effective_size, Self::Ultra);
        let model_id = effective_size.model_id(tier);
        let backend_model = if uses_maya {
            model_id.clone()
        } else {
            effective_size
                .ollama_tag()
                .unwrap_or("qwen2.5-coder:7b")
                .to_string()
        };
        let display_label = match effective_size {
            Self::Small | Self::Auto => format!("Qwen2.5-Coder 7B · Colab {}", gpu.short_label()),
            Self::Medium => format!("Qwen2.5-Coder 14B · Colab {}", gpu.short_label()),
            Self::Large => format!("Qwen2.5-Coder 32B · Colab {}", gpu.short_label()),
            Self::Ultra => format!("GLM-5.3 ({}) · Colab {}", tier.code(), gpu.short_label()),
        };

        Ok(ResolvedColabLlmPlan {
            requested_size: self,
            effective_size,
            gpu,
            model_id,
            backend_model,
            display_label,
            ctx,
            glm53_tier: uses_maya.then_some(tier),
            uses_maya,
        })
    }
}

/// Modelos open-source 3D efímeros en Colab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Colab3dModel {
    #[default]
    Hunyuan3d2,
    Trellis,
    TripoSg,
}

impl Colab3dModel {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "hunyuan" | "hunyuan3d" | "hunyuan3d-2" | "hunyuan3d2" | "hunyuan3d_2" => {
                Some(Self::Hunyuan3d2)
            }
            "trellis" | "trellis2" | "trellis.2" => Some(Self::Trellis),
            "triposg" | "tripo" | "tripo-sg" | "tripo_sg" => Some(Self::TripoSg),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Hunyuan3d2 => "hunyuan3d2",
            Self::Trellis => "trellis",
            Self::TripoSg => "triposg",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Hunyuan3d2 => "Hunyuan3D-2",
            Self::Trellis => "TRELLIS",
            Self::TripoSg => "TripoSG",
        }
    }
}

/// Subtareas efímeras del perfil Audio en Colab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ColabAudioTask {
    #[default]
    Sfx,
    Music,
    Tts,
    Stems,
}

impl ColabAudioTask {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "sfx" | "fx" | "sound" | "sonido" => Some(Self::Sfx),
            "music" | "musica" | "música" | "song" => Some(Self::Music),
            "tts" | "voice" | "voz" | "speech" => Some(Self::Tts),
            "stems" | "stem" | "demucs" | "separate" => Some(Self::Stems),
            _ => None,
        }
    }

    pub fn default_model(self) -> ColabAudioModel {
        match self {
            Self::Sfx => ColabAudioModel::AudioGen,
            Self::Music => ColabAudioModel::StableAudioOpen,
            Self::Tts => ColabAudioModel::Chatterbox,
            Self::Stems => ColabAudioModel::Demucs,
        }
    }
}

/// Modelos open-source de audio soportados en Colab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ColabAudioModel {
    #[default]
    StableAudioOpen,
    AceStep,
    AudioGen,
    Chatterbox,
    F5Tts,
    Demucs,
}

impl ColabAudioModel {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "stable-audio" | "stable_audio" | "stable-audio-open" | "stable_audio_open" => {
                Some(Self::StableAudioOpen)
            }
            "ace-step" | "ace_step" | "acestep" => Some(Self::AceStep),
            "audiogen" | "audio-gen" | "audio_gen" => Some(Self::AudioGen),
            "chatterbox" => Some(Self::Chatterbox),
            "f5-tts" | "f5_tts" | "f5tts" => Some(Self::F5Tts),
            "demucs" | "htdemucs" => Some(Self::Demucs),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::StableAudioOpen => "stable_audio_open",
            Self::AceStep => "ace_step",
            Self::AudioGen => "audiogen",
            Self::Chatterbox => "chatterbox",
            Self::F5Tts => "f5_tts",
            Self::Demucs => "demucs",
        }
    }
}

/// Perfiles GPU bajo demanda soportados por `colab_runner`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ColabProfile {
    Llm {
        size: ColabLlmSize,
        gpu: ColabGpu,
        model_id: String,
        ctx: u32,
        local_port: u16,
    },
    LlmGlm53 {
        tier: Glm53Tier,
        ctx: u32,
        local_port: u16,
    },
    Job3d {
        model: Colab3dModel,
        gpu: ColabGpu,
    },
    JobMedia {
        task: String,
        gpu: Option<ColabGpu>,
    },
    JobAudio {
        task: ColabAudioTask,
        model: ColabAudioModel,
        gpu: ColabGpu,
    },
}

impl ColabProfile {
    pub fn short_label(&self) -> String {
        match self {
            Self::Llm {
                size,
                gpu,
                model_id,
                ..
            } => format!("llm/{} · {} ({})", size.code(), model_id, gpu.label()),
            Self::LlmGlm53 { tier, .. } => format!("llm-glm53 ({})", tier.code()),
            Self::Job3d { model, gpu } => format!("3d · {} ({})", model.label(), gpu.label()),
            Self::JobMedia { task, .. } => format!("media/{task}"),
            Self::JobAudio { task, model, gpu } => {
                format!("audio/{task:?} · {} ({})", model.id(), gpu.label())
            }
        }
    }
}

/// Máquina de estados determinista del runner de Google Colab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ColabStatePhase {
    #[default]
    Idle,
    Provisioning,
    Tunneling,
    Ready,
    Stopping,
    Stopped,
    Error,
}

impl ColabStatePhase {
    pub fn label_es(self) -> &'static str {
        match self {
            Self::Idle => "Apagada",
            Self::Provisioning => "Iniciando VM…",
            Self::Tunneling => "Conectando túnel SSH…",
            Self::Ready => "Activa",
            Self::Stopping => "Deteniendo…",
            Self::Stopped => "Detenida",
            Self::Error => "Error",
        }
    }

    pub fn is_active(self) -> bool {
        matches!(self, Self::Provisioning | Self::Tunneling | Self::Ready | Self::Stopping)
    }

    /// Valida transiciones permitidas en la máquina de estados del runner.
    pub fn can_transition_to(self, next: Self) -> bool {
        if self == next {
            return true;
        }
        match (self, next) {
            (Self::Idle | Self::Stopped | Self::Error, Self::Provisioning) => true,
            (Self::Provisioning, Self::Tunneling | Self::Stopping | Self::Error | Self::Stopped) => {
                true
            }
            (Self::Tunneling, Self::Ready | Self::Stopping | Self::Error | Self::Stopped) => true,
            (Self::Ready, Self::Stopping | Self::Error) => true,
            (Self::Stopping, Self::Stopped | Self::Idle | Self::Error) => true,
            (Self::Stopped | Self::Error, Self::Idle) => true,
            // Parada de emergencia siempre permitida desde cualquier estado.
            (_, Self::Stopping) => true,
            _ => false,
        }
    }
}

/// Sesión reportada por `colab sessions`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColabSessionInfo {
    pub id: String,
    pub gpu: String,
    pub status: String,
    #[serde(default)]
    pub cu_per_hour: Option<f64>,
    #[serde(default)]
    pub uptime: Option<String>,
    #[serde(default)]
    pub raw_line: String,
}

/// Instantánea de consumo y capacidades GPU reportadas por `colab usage`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ColabUsageSnapshot {
    pub cu_per_hour: f64,
    #[serde(default)]
    pub remaining_cu: Option<f64>,
    #[serde(default)]
    pub active_sessions: usize,
    #[serde(default)]
    pub eligible_gpus: Vec<ColabGpu>,
    #[serde(default)]
    pub ineligible_gpus: Vec<ColabGpu>,
    #[serde(default)]
    pub eligible_tpus: Vec<String>,
    #[serde(default)]
    pub raw: String,
}

impl ColabUsageSnapshot {
    /// Verdadero solo cuando el consumo verificado es `0.00 CU/hr` y no hay sesiones activas.
    pub fn is_zero_burn(&self) -> bool {
        self.cu_per_hour.abs() <= 0.001 && self.active_sessions == 0
    }

    /// Resumen legible de las GPUs habilitadas en la cuenta del usuario.
    pub fn eligible_gpus_summary(&self) -> String {
        if self.eligible_gpus.is_empty() {
            return "Sin detectar (pulsa Actualizar)".into();
        }
        let joined = self
            .eligible_gpus
            .iter()
            .map(|g| g.cli_flag())
            .collect::<Vec<_>>()
            .join(", ");
        if self.eligible_gpus == [ColabGpu::T4] && self.remaining_cu.unwrap_or(0.0) <= 0.001 {
            format!("{joined} (Gratis)")
        } else {
            joined
        }
    }
}

/// Estado persistido del runner en `app_data_dir()/colab_state.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColabRunnerState {
    #[serde(default)]
    pub phase: ColabStatePhase,
    #[serde(default)]
    pub active_profile: Option<ColabProfile>,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub gpu: Option<String>,
    #[serde(default = "default_port")]
    pub local_port: u16,
    #[serde(default)]
    pub model_id: Option<String>,
    #[serde(default = "default_idle_timeout")]
    pub idle_timeout_mins: u32,
    #[serde(default)]
    pub last_activity_utc: i64,
    #[serde(default)]
    pub started_at_utc: Option<i64>,
    #[serde(default)]
    pub tunnel_pid: Option<u32>,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub last_usage: Option<ColabUsageSnapshot>,
    #[serde(default)]
    pub preferred_llm_size: ColabLlmSize,
    #[serde(default)]
    pub preferred_glm53_tier: Glm53Tier,
}

fn default_port() -> u16 {
    DEFAULT_COLAB_LLM_PORT
}

fn default_idle_timeout() -> u32 {
    DEFAULT_IDLE_TIMEOUT_MINS
}

impl Default for ColabRunnerState {
    fn default() -> Self {
        Self {
            phase: ColabStatePhase::Idle,
            active_profile: None,
            session_id: None,
            gpu: None,
            local_port: DEFAULT_COLAB_LLM_PORT,
            model_id: None,
            idle_timeout_mins: DEFAULT_IDLE_TIMEOUT_MINS,
            last_activity_utc: 0,
            started_at_utc: None,
            tunnel_pid: None,
            last_error: None,
            last_usage: None,
            preferred_llm_size: ColabLlmSize::Auto,
            preferred_glm53_tier: Glm53Tier::T251,
        }
    }
}

impl ColabRunnerState {
    /// Aplica una transición validada en la máquina de estados.
    pub fn transition_to(&mut self, next: ColabStatePhase) -> Result<(), String> {
        if !self.phase.can_transition_to(next) {
            return Err(format!(
                "Transición inválida en Colab runner: {:?} -> {:?}",
                self.phase, next
            ));
        }
        self.phase = next;
        Ok(())
    }

    pub fn clamp_idle_timeout(mins: u32) -> u32 {
        mins.clamp(MIN_IDLE_TIMEOUT_MINS, MAX_IDLE_TIMEOUT_MINS)
    }

    /// URL base local OpenAI-compatible (siempre loopback `127.0.0.1`).
    pub fn local_openai_base_url(&self) -> String {
        format!("{}/v1", crate::http_client::loopback_origin(self.local_port))
    }

    /// URL base local Anthropic-compatible (siempre loopback `127.0.0.1`).
    pub fn local_anthropic_base_url(&self) -> String {
        crate::http_client::loopback_origin(self.local_port)
    }
}

/// Instantánea combinada lista para UI (`Usos`, badge header), `/colab status` y `cockpit_colab`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ColabStatusSnapshot {
    pub state: ColabRunnerState,
    pub sessions: Vec<ColabSessionInfo>,
    pub usage: ColabUsageSnapshot,
    pub idle_remaining_secs: Option<u64>,
    pub cli_available: bool,
    pub cli_mode: String,
    pub cli_install_hint: String,
    pub zero_burn_verified: bool,
}

impl ColabStatusSnapshot {
    /// Verdadero si hay sesión activa, runner encendido o consumo > `0.00 CU/hr`.
    pub fn has_live_gpu(&self) -> bool {
        self.state.phase.is_active()
            || !self.sessions.is_empty()
            || self.usage.cu_per_hour > 0.001
    }

    /// Etiqueta corta de GPU activa para el pill de cabecera y la tarjeta de `Usos`.
    pub fn active_gpu_label(&self) -> String {
        if let Some(s) = self.sessions.first()
            && !s.gpu.trim().is_empty()
        {
            return s.gpu.clone();
        }
        self.state
            .gpu
            .clone()
            .unwrap_or_else(|| "Colab GPU".to_string())
    }
}

/// Parámetros para un job efímero 3D en Google Colab.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Colab3dJobRequest {
    pub input_image: Option<String>,
    pub prompt: Option<String>,
    pub output_path: String,
    #[serde(default)]
    pub model: Colab3dModel,
    /// `None` = Auto (elige la mejor GPU habilitada en la cuenta: L4 -> A100 -> G4 -> H100 -> T4).
    #[serde(default)]
    pub gpu: Option<ColabGpu>,
    #[serde(default)]
    pub polish_roblox: bool,
    #[serde(default)]
    pub working_dir: Option<String>,
}

/// Parámetros para un job efímero de Audio en Google Colab.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColabAudioJobRequest {
    #[serde(default)]
    pub task: ColabAudioTask,
    pub model: Option<ColabAudioModel>,
    pub prompt: Option<String>,
    pub input_path: Option<String>,
    pub output_path: String,
    #[serde(default)]
    pub duration_secs: Option<u32>,
    /// `None` = Auto (elige la GPU más económica habilitada: T4 -> L4 -> A100 -> G4 -> H100).
    #[serde(default)]
    pub gpu: Option<ColabGpu>,
    #[serde(default)]
    pub working_dir: Option<String>,
}

/// Resultado estructurado de un job efímero (3D o Audio).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColabJobResult {
    pub ok: bool,
    pub profile: String,
    pub session_id: Option<String>,
    pub gpu: String,
    pub output_path: String,
    pub stopped_verified: bool,
    pub usage_after: ColabUsageSnapshot,
    pub summary: String,
    #[serde(default)]
    pub polished_path: Option<String>,
}

/// Clasificación determinista de errores de Google Colab CLI / Auth / Kernel / Red.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColabErrorKind {
    CliMissing,
    AuthRequired,
    CapacityUnavailable,
    QuotaExhausted,
    SessionNotFound,
    Timeout,
    NetworkOrProxy,
    KernelError,
    Unknown,
}

/// Diagnóstico estructurado de fallo en `cockpit_colab`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColabErrorDiagnostic {
    pub kind: ColabErrorKind,
    pub message: String,
    pub remediation: String,
}

/// Resultado estructurado de ejecución Python en una sesión de Google Colab (`action: "run"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColabExecResult {
    pub ok: bool,
    pub session_id: String,
    pub ephemeral: bool,
    pub stdout: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stderr: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kernel_error: Option<String>,
    pub elapsed_ms: u64,
}

/// Resultado estructurado de transferencia de archivos (`action: "upload"` / `"download"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColabTransferResult {
    pub ok: bool,
    pub direction: String,
    pub session_id: String,
    pub local_path: String,
    pub remote_path: String,
    pub bytes: u64,
}
