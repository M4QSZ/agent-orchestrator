//! Perfiles de compactación por familia de modelo (basados en NVIDIA arXiv:2611.05306, NOOA y prompt caching).

use orchestrator_core::AgentKind;

/// Familia de modelo usada para calibrar techo activo, costo de caché y presupuesto de handoff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelFamily {
    /// Claude (Opus/Sonnet/Haiku): sensible a context rot >64K; 90% cache discount.
    Claude,
    /// GPT / Codex (GPT-5/6, o-series): aguanta ~72K; invalidar caché muy pronto sube costo.
    GptCodex,
    /// Gemini (4 Neon/Argon/Hydrogen, 3.8 Flash): ventana 1M + 95% cache discount.
    Gemini,
    /// Open-weight frontier (DeepSeek V4, Kimi K3, GLM 5.2, MiniMax M2.7): óptimo 32K–48K.
    FrontierOpenWeight,
    /// Open-weight locales/chicos (Qwen, Llama, Nemotron, Gemma, Mistral): techo medio + handoff rico, nunca <24K.
    OpenWeightLocal,
}

/// Parámetros de compactación adaptados a la familia de modelo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompactionProfile {
    pub family: ModelFamily,
    /// Techo práctico de tokens activos antes de auto-compactar (`NearWindow`).
    pub active_token_cap: u64,
    /// Porcentaje máximo de la ventana de contexto antes de auto-compactar.
    pub window_ratio_pct: u64,
    /// Piso mínimo de tokens antes de compactar (evita colapso <24K en open-weight / rotura prematura de caché).
    pub min_token_floor: u64,
    /// Costo relativo de lectura de caché vs. input fresco (`0.05` Gemini, `0.10` Claude/Codex, `0.25–0.45` open-weight).
    pub cache_read_ratio: f64,
    /// Presupuesto máximo en bytes del handoff de rebase (~3 bytes por token).
    pub handoff_bytes: usize,
    /// Si es `true`, emite handoff enriquecido (más turnos recientes, más archivos y mayor detalle).
    pub rich_handoff: bool,
    /// Límites de respaldo por pasos/turnos (solo se usan si el CLI reporta `usage == 0`).
    pub fallback_step_limit: usize,
    pub fallback_turn_limit: usize,
}

impl Default for CompactionProfile {
    fn default() -> Self {
        Self::for_family(ModelFamily::GptCodex)
    }
}

impl CompactionProfile {
    /// Devuelve el perfil calibrado para una familia concreta.
    pub const fn for_family(family: ModelFamily) -> Self {
        match family {
            ModelFamily::Claude => Self {
                family,
                active_token_cap: 56_000,
                window_ratio_pct: 50,
                min_token_floor: 28_000,
                cache_read_ratio: 0.10,
                handoff_bytes: 2_400,
                rich_handoff: false,
                fallback_step_limit: 180,
                fallback_turn_limit: 24,
            },
            ModelFamily::GptCodex => Self {
                family,
                active_token_cap: 72_000,
                window_ratio_pct: 55,
                min_token_floor: 32_000,
                cache_read_ratio: 0.10,
                handoff_bytes: 2_800,
                rich_handoff: false,
                fallback_step_limit: 200,
                fallback_turn_limit: 28,
            },
            ModelFamily::Gemini => Self {
                family,
                active_token_cap: 112_000,
                window_ratio_pct: 60,
                min_token_floor: 36_000,
                cache_read_ratio: 0.05,
                handoff_bytes: 2_800,
                rich_handoff: false,
                fallback_step_limit: 240,
                fallback_turn_limit: 32,
            },
            ModelFamily::FrontierOpenWeight => Self {
                family,
                active_token_cap: 40_000,
                window_ratio_pct: 50,
                min_token_floor: 24_000,
                cache_read_ratio: 0.10,
                handoff_bytes: 3_600,
                rich_handoff: true,
                fallback_step_limit: 160,
                fallback_turn_limit: 22,
            },
            ModelFamily::OpenWeightLocal => Self {
                family,
                active_token_cap: 36_000,
                window_ratio_pct: 50,
                min_token_floor: 24_000,
                cache_read_ratio: 0.15,
                handoff_bytes: 4_800,
                rich_handoff: true,
                fallback_step_limit: 140,
                fallback_turn_limit: 20,
            },
        }
    }

    /// Resuelve el perfil a partir del `AgentKind` y los identificadores/etiquetas del modelo.
    /// Prioriza el nombre real del modelo (p. ej. Claude vía Antigravity o DeepSeek vía OpenCode)
    /// y usa `AgentKind` como respaldo.
    pub fn for_model(kind: AgentKind, model_id: &str, model_label: &str) -> Self {
        let combined = format!(
            "{} {}",
            model_id.to_ascii_lowercase(),
            model_label.to_ascii_lowercase()
        );
        let tokens: Vec<&str> = combined
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '.')
            .filter(|t| !t.is_empty())
            .collect();
        let has_token = |needle: &str| tokens.iter().any(|t| *t == needle);
        let has_prefix = |prefix: &str| tokens.iter().any(|t| t.starts_with(prefix));

        let family = if combined.contains("claude")
            || has_token("sonnet")
            || has_token("opus")
            || has_token("haiku")
        {
            ModelFamily::Claude
        } else if combined.contains("gemini")
            || has_token("neon")
            || has_token("carbon")
            || has_token("argon")
            || has_token("hydrogen")
        {
            ModelFamily::Gemini
        } else if combined.contains("deepseek")
            || combined.contains("kimi")
            || combined.contains("moonshot")
            || has_token("glm")
            || has_prefix("glm")
            || combined.contains("minimax")
            || combined.contains("big-pickle")
            || has_token("beam")
        {
            ModelFamily::FrontierOpenWeight
        } else if combined.contains("qwen")
            || combined.contains("llama")
            || combined.contains("mistral")
            || combined.contains("mixtral")
            || combined.contains("gemma")
            || combined.contains("nemotron")
            || has_token("phi")
            || combined.contains("ollama")
            || combined.contains("lmstudio")
        {
            ModelFamily::OpenWeightLocal
        } else if combined.contains("gpt")
            || combined.contains("codex")
            || has_token("o1")
            || has_token("o3")
            || has_token("o4")
            || has_token("sol")
            || has_token("luna")
            || has_token("astra")
            || has_token("terra")
        {
            ModelFamily::GptCodex
        } else {
            match kind {
                AgentKind::ClaudeCode => ModelFamily::Claude,
                AgentKind::CodexCli => ModelFamily::GptCodex,
                AgentKind::Antigravity => ModelFamily::Gemini,
                AgentKind::OpenCode => ModelFamily::OpenWeightLocal,
            }
        };
        let mut profile = Self::for_family(family);
        // Keep long work sessions on Astra within the existing global ceiling.
        // near_window_threshold still applies the reported model window and ratio.
        if family == ModelFamily::GptCodex && has_token("astra") {
            profile.active_token_cap = super::MAX_ACTIVE_CONTEXT_TOKENS;
            profile.handoff_bytes = 4_800;
            profile.rich_handoff = true;
        }
        profile
    }

    /// Umbral efectivo de tokens activos para disparar `RebaseReason::NearWindow`.
    /// Respeta `min_token_floor` (salvo ventanas minúsculas, donde acota al 75%).
    pub fn near_window_threshold(&self, window: Option<u64>) -> u64 {
        match window.filter(|w| *w > 0) {
            Some(w) => {
                let pct_cap = w.saturating_mul(self.window_ratio_pct) / 100;
                let capped = pct_cap.min(self.active_token_cap);
                let safe_floor = self.min_token_floor.min(w.saturating_mul(75) / 100);
                capped.max(safe_floor)
            }
            None => self.active_token_cap,
        }
    }

    /// Techo duro cuando hay un error activo sin resolver (pospone la compactación para no perder stacktrace).
    pub fn hard_error_threshold(&self, window: Option<u64>) -> u64 {
        let max_hard = self.active_token_cap.saturating_mul(2).clamp(96_000, 260_000);
        match window.filter(|w| *w > 0) {
            Some(w) => (w.saturating_mul(92) / 100).min(max_hard),
            None => max_hard,
        }
    }

    /// Límites `(pasos, turnos_asistente)` de respaldo para CLIs sin telemetría de tokens (`usage == 0`).
    pub fn fallback_limits(&self, has_unresolved_error: bool) -> (usize, usize) {
        if has_unresolved_error {
            (
                self.fallback_step_limit.saturating_mul(2),
                self.fallback_turn_limit.saturating_mul(2),
            )
        } else {
            (self.fallback_step_limit, self.fallback_turn_limit)
        }
    }

    /// Umbral mínimo de tokens de prefijo para activar caché de prompt según la familia.
    pub const fn cache_min_tokens(&self) -> u64 {
        match self.family {
            ModelFamily::Claude => 1_024,
            ModelFamily::GptCodex => 1_024,
            ModelFamily::Gemini => 4_096,
            ModelFamily::FrontierOpenWeight => 1_024,
            ModelFamily::OpenWeightLocal => 256,
        }
    }

    /// Costo relativo de escritura de caché frente a input fresco (`1.25` Claude/Gemini, `1.0` resto).
    pub const fn cache_write_ratio(&self) -> f64 {
        match self.family {
            ModelFamily::Claude | ModelFamily::Gemini => 1.25,
            ModelFamily::GptCodex
            | ModelFamily::FrontierOpenWeight
            | ModelFamily::OpenWeightLocal => 1.0,
        }
    }
}

#[test]
fn astra_respects_window_and_other_gpt_profiles() {
    let p = CompactionProfile::for_model(AgentKind::CodexCli,"gpt-6.3-astra","Astra");
    assert_eq!(p.near_window_threshold(Some(272_000)),120_000);
    assert_eq!(p.near_window_threshold(Some(64_000)),35_200);
    assert_eq!(CompactionProfile::for_model(AgentKind::CodexCli,"gpt-6.2-sol","Sol").active_token_cap,72_000);
}

#[test]
fn carbon_family_and_cache_ratios_match_2026_specs() {
    let carbon = CompactionProfile::for_model(AgentKind::Antigravity, "gemini-4-carbon", "Carbon");
    assert_eq!(carbon.family, ModelFamily::Gemini);
    assert_eq!(carbon.cache_min_tokens(), 4_096);
    assert!((carbon.cache_write_ratio() - 1.25).abs() < f64::EPSILON);

    let claude = CompactionProfile::for_family(ModelFamily::Claude);
    assert_eq!(claude.cache_min_tokens(), 1_024);
    assert!((claude.cache_write_ratio() - 1.25).abs() < f64::EPSILON);

    let codex = CompactionProfile::for_family(ModelFamily::GptCodex);
    assert_eq!(codex.cache_min_tokens(), 1_024);
    assert!((codex.cache_write_ratio() - 1.0).abs() < f64::EPSILON);

    let deepseek = CompactionProfile::for_family(ModelFamily::FrontierOpenWeight);
    assert!((deepseek.cache_read_ratio - 0.10).abs() < f64::EPSILON);
    assert_eq!(deepseek.cache_min_tokens(), 1_024);
    assert!((deepseek.cache_write_ratio() - 1.0).abs() < f64::EPSILON);

    let local = CompactionProfile::for_family(ModelFamily::OpenWeightLocal);
    assert!((local.cache_read_ratio - 0.15).abs() < f64::EPSILON);
    assert_eq!(local.cache_min_tokens(), 256);
    assert!((local.cache_write_ratio() - 1.0).abs() < f64::EPSILON);
}
