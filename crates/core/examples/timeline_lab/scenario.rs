//! Sample conversation scenario and dual Legacy/Adaptive state for the web lab.

use orchestrator_core::chat_timeline::{
    BAND_COUNT, SlotKind, TimelineAnimator, TimelineConfig, TimelineFrame, TimelineFrameInput,
    TimelineSlotInput, TimelineStyle, VoiceActivity, is_audio_attachment_name,
    synthesize_demo_system_bands,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
pub struct DemoTurn {
    pub slot_id: usize,
    pub index: usize,
    pub title: &'static str,
    pub user_prompt: &'static str,
    pub assistant_reply: &'static str,
    pub kind: SlotKind,
    pub is_landmark: bool,
    pub files_modified: usize,
    pub tool_steps: usize,
    pub voice_note_file: Option<&'static str>,
    pub voice_duration: Option<&'static str>,
    pub timestamp: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DemoMode {
    #[default]
    Idle,
    HoverDemo,
    UserSpeaking,
    AssistantSpeaking,
    VoiceNote,
    SystemAudio,
    LiveCombo,
}

fn double_option<'de, T, D>(de: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Deserialize::deserialize(de).map(Some)
}

#[derive(Debug, Clone, Deserialize)]
pub struct InputPatch {
    pub mode: Option<DemoMode>,
    pub sync_hover: Option<bool>,
    pub before_hovered: Option<bool>,
    #[serde(default, deserialize_with = "double_option")]
    pub before_cursor: Option<Option<f32>>,
    pub after_hovered: Option<bool>,
    #[serde(default, deserialize_with = "double_option")]
    pub after_cursor: Option<Option<f32>>,
    pub active_slot: Option<usize>,
    #[serde(default, deserialize_with = "double_option")]
    pub playing_voice_slot: Option<Option<usize>>,
    pub compact_scale: Option<f32>,
    pub reduce_motion: Option<bool>,
    pub paused: Option<bool>,
    pub mic_live: Option<bool>,
    pub mic_level: Option<f32>,
    pub mic_bands: Option<Vec<f32>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FramePair {
    pub seq: u64,
    pub mode: DemoMode,
    pub paused: bool,
    pub reduce_motion: bool,
    pub compact_scale: f32,
    pub sync_hover: bool,
    pub active_slot: usize,
    pub playing_voice_slot: Option<usize>,
    pub mic_live: bool,
    pub elapsed_secs: f32,
    pub before: TimelineFrame,
    pub after: TimelineFrame,
}

pub struct LabWorld {
    pub seq: u64,
    pub turns: Vec<DemoTurn>,
    pub mode: DemoMode,
    pub sync_hover: bool,
    pub before_hovered: bool,
    pub before_cursor: Option<f32>,
    pub after_hovered: bool,
    pub after_cursor: Option<f32>,
    pub active_slot: usize,
    pub playing_voice_slot: Option<usize>,
    pub compact_scale: f32,
    pub reduce_motion: bool,
    pub paused: bool,
    pub mic_live: bool,
    pub mic_level: f32,
    pub mic_bands: [f32; BAND_COUNT],
    pub elapsed_secs: f32,
    legacy_anim: TimelineAnimator,
    adaptive_anim: TimelineAnimator,
}

impl LabWorld {
    pub fn new() -> Self {
        Self {
            seq: 0,
            turns: demo_turns(),
            mode: DemoMode::Idle,
            sync_hover: true,
            before_hovered: false,
            before_cursor: None,
            after_hovered: false,
            after_cursor: None,
            active_slot: 10,
            playing_voice_slot: None,
            compact_scale: 1.0,
            reduce_motion: false,
            paused: false,
            mic_live: false,
            mic_level: 0.0,
            mic_bands: [0.0; BAND_COUNT],
            elapsed_secs: 0.0,
            legacy_anim: TimelineAnimator::new(),
            adaptive_anim: TimelineAnimator::new(),
        }
    }

    pub fn apply_patch(&mut self, patch: InputPatch) {
        if let Some(m) = patch.mode {
            self.mode = m;
            if m == DemoMode::VoiceNote && self.playing_voice_slot.is_none() {
                self.playing_voice_slot = Some(8);
            } else if m != DemoMode::VoiceNote && m != DemoMode::LiveCombo {
                self.playing_voice_slot = None;
            }
            if m != DemoMode::UserSpeaking {
                self.mic_live = false;
            }
        }
        if let Some(v) = patch.sync_hover { self.sync_hover = v; }
        if let Some(v) = patch.before_hovered {
            self.before_hovered = v;
            if !v && patch.before_cursor.is_none() { self.before_cursor = None; }
        }
        if let Some(v) = patch.before_cursor { self.before_cursor = v; }
        if let Some(v) = patch.after_hovered {
            self.after_hovered = v;
            if !v && patch.after_cursor.is_none() { self.after_cursor = None; }
        }
        if let Some(v) = patch.after_cursor { self.after_cursor = v; }
        if let Some(v) = patch.active_slot { self.active_slot = v.min(self.turns.len().saturating_sub(1)); }
        if let Some(v) = patch.playing_voice_slot {
            self.playing_voice_slot = v;
            if v.is_some() && !matches!(self.mode, DemoMode::VoiceNote | DemoMode::LiveCombo) {
                self.mode = DemoMode::VoiceNote;
            } else if v.is_none() && self.mode == DemoMode::VoiceNote {
                self.mode = DemoMode::Idle;
            }
        }
        if let Some(v) = patch.compact_scale { self.compact_scale = v.clamp(0.7, 1.25); }
        if let Some(v) = patch.reduce_motion { self.reduce_motion = v; }
        if let Some(v) = patch.paused { self.paused = v; }
        if let Some(v) = patch.mic_live { self.mic_live = v; }
        if let Some(v) = patch.mic_level { self.mic_level = v.clamp(0.0, 1.0); }
        if let Some(vec) = patch.mic_bands {
            for (dst, src) in self.mic_bands.iter_mut().zip(vec.into_iter().chain(std::iter::repeat(0.0))) {
                *dst = src.clamp(0.0, 1.0);
            }
        }
    }

    pub fn step(&mut self, dt_secs: f32) -> FramePair {
        let dt = if self.paused { 0.0 } else { dt_secs.clamp(0.0, 0.05) };
        self.elapsed_secs += dt;
        let slots = self.slot_inputs();
        let count = slots.len();
        let auto_cursor = if self.mode == DemoMode::HoverDemo && !self.reduce_motion {
            let sweep = 0.5 - 0.5 * (self.elapsed_secs * 1.15).cos();
            Some(sweep * (count.saturating_sub(1)) as f32)
        } else {
            None
        };

        let (voice, voice_override) = self.resolve_voice();
        let sys_active = matches!(self.mode, DemoMode::SystemAudio | DemoMode::LiveCombo);
        let sys_bands = if sys_active { synthesize_demo_system_bands(self.elapsed_secs) } else { [0.0; BAND_COUNT] };

        let b_hov = auto_cursor.is_some() || if self.sync_hover { self.before_hovered || self.after_hovered } else { self.before_hovered };
        let a_hov = auto_cursor.is_some() || if self.sync_hover { self.after_hovered || self.before_hovered } else { self.after_hovered };
        let b_cur = if b_hov { auto_cursor.or(if self.sync_hover { self.before_cursor.or(self.after_cursor) } else { self.before_cursor }) } else { None };
        let a_cur = if a_hov { auto_cursor.or(if self.sync_hover { self.after_cursor.or(self.before_cursor) } else { self.after_cursor }) } else { None };

        let make_in = |hovered: bool, cur: Option<f32>| TimelineFrameInput {
            hovered,
            hover_slot: cur.map(|c| (c.round() as usize).min(count.saturating_sub(1))),
            hover_cursor_slot: cur,
            voice,
            voice_bands_override: voice_override,
            system_bands: sys_bands,
            system_active: sys_active,
            elapsed_secs: self.elapsed_secs,
        };

        let base_cfg = TimelineConfig {
            style: TimelineStyle::Legacy,
            rail_width: 36.0,
            rail_height: 460.0,
            reduce_motion: self.reduce_motion,
            compact_scale: self.compact_scale,
        };
        let before = self.legacy_anim.step(&slots, base_cfg, make_in(b_hov, b_cur), dt);
        let after = self.adaptive_anim.step(
            &slots,
            TimelineConfig { style: TimelineStyle::Adaptive, ..base_cfg },
            make_in(a_hov, a_cur),
            dt,
        );
        self.seq = self.seq.wrapping_add(1);
        FramePair {
            seq: self.seq,
            mode: self.mode,
            paused: self.paused,
            reduce_motion: self.reduce_motion,
            compact_scale: self.compact_scale,
            sync_hover: self.sync_hover,
            active_slot: self.active_slot,
            playing_voice_slot: self.playing_voice_slot,
            mic_live: self.mic_live,
            elapsed_secs: self.elapsed_secs,
            before,
            after,
        }
    }

    fn resolve_voice(&self) -> (VoiceActivity, Option<[f32; BAND_COUNT]>) {
        if let Some(slot_idx) = self.playing_voice_slot {
            return (VoiceActivity::VoiceNotePlaying { slot_idx, level: 0.92 }, None);
        }
        match self.mode {
            DemoMode::UserSpeaking => {
                if self.mic_live {
                    (VoiceActivity::UserSpeaking { level: self.mic_level.max(0.05) }, Some(self.mic_bands))
                } else {
                    (VoiceActivity::UserSpeaking { level: 0.86 }, None)
                }
            }
            DemoMode::AssistantSpeaking | DemoMode::LiveCombo => {
                (VoiceActivity::AssistantSpeaking { level: 0.88 }, None)
            }
            DemoMode::VoiceNote => (VoiceActivity::VoiceNotePlaying { slot_idx: 8, level: 0.92 }, None),
            _ => (VoiceActivity::Idle, None),
        }
    }

    fn slot_inputs(&self) -> Vec<TimelineSlotInput> {
        self.turns.iter().enumerate().map(|(i, t)| TimelineSlotInput {
            slot_id: t.slot_id,
            is_active: i == self.active_slot,
            is_marked: false,
            kind: t.kind,
            is_landmark: t.is_landmark,
            is_hidden: false,
            is_starred: i == 3 || i == 10,
            has_voice_note: t.voice_note_file.is_some_and(is_audio_attachment_name),
        }).collect()
    }
}

fn demo_turns() -> Vec<DemoTurn> {
    vec![
        DemoTurn { slot_id: 1, index: 0, title: "Arquitectura del timeline", user_prompt: "¿Cómo está construida la barra lateral de tiempo en Cockpit?", assistant_reply: "Usa 22 buckets máximos en chat_timeline.rs con anchos fijos de 7.5px a 21px.", kind: SlotKind::Normal, is_landmark: false, files_modified: 0, tool_steps: 2, voice_note_file: None, voice_duration: None, timestamp: "12:04" },
        DemoTurn { slot_id: 2, index: 1, title: "Auditar tamaño visual", user_prompt: "Siento que las líneas siempre están muy grandes aunque no pase el ratón.", assistant_reply: "Sí: actualmente base_w nunca baja de 7.5px y el alto de cada fila es fijo en 14px.", kind: SlotKind::Normal, is_landmark: false, files_modified: 0, tool_steps: 1, voice_note_file: None, voice_duration: None, timestamp: "12:06" },
        DemoTurn { slot_id: 3, index: 2, title: "Nota de voz · idea inicial", user_prompt: "Nota de voz: \"Quiero que en reposo sea mini y al pasar el cursor respire suavemente…\"", assistant_reply: "Entendido: 3.2px en reposo, resorte crítico al entrar y ola gaussiana líquida.", kind: SlotKind::Normal, is_landmark: false, files_modified: 0, tool_steps: 1, voice_note_file: Some("idea_timeline_01.m4a"), voice_duration: Some("0:14"), timestamp: "12:09" },
        DemoTurn { slot_id: 4, index: 3, title: "Crear módulo en core", user_prompt: "Extrae la matemática pura a orchestrator_core::chat_timeline.", assistant_reply: "Creado módulo sin dependencias GPUI para reutilizar en la app y en web.", kind: SlotKind::Modified, is_landmark: true, files_modified: 4, tool_steps: 5, voice_note_file: None, voice_duration: None, timestamp: "12:12" },
        DemoTurn { slot_id: 5, index: 4, title: "Curva de resorte 120Hz", user_prompt: "Asegura que la animación no vibre a 60Hz ni a 120Hz.", assistant_reply: "Integrador con sub-pasos <= 1/120s y asentamiento exacto sin rebotes bruscos.", kind: SlotKind::Normal, is_landmark: false, files_modified: 0, tool_steps: 2, voice_note_file: None, voice_duration: None, timestamp: "12:15" },
        DemoTurn { slot_id: 6, index: 5, title: "Test de bordes extremos", user_prompt: "Verifica qué pasa cuando una conversación tiene error en el último turno.", assistant_reply: "Falló un check de contraste en tema claro; ajustado tono coral accesible.", kind: SlotKind::Error, is_landmark: false, files_modified: 1, tool_steps: 3, voice_note_file: None, voice_duration: None, timestamp: "12:18" },
        DemoTurn { slot_id: 7, index: 6, title: "Reacción a Voz en Vivo", user_prompt: "Haz que se mueva si estoy hablando o si responde Voz en Vivo.", assistant_reply: "Agregado VoiceActivity::UserSpeaking y AssistantSpeaking con formantes orgánicos.", kind: SlotKind::Modified, is_landmark: true, files_modified: 2, tool_steps: 4, voice_note_file: None, voice_duration: None, timestamp: "12:22" },
        DemoTurn { slot_id: 8, index: 7, title: "Audio del sistema 22 bandas", user_prompt: "Mantén compatibilidad con el espectro FFT de system_audio.", assistant_reply: "Mapeo 1:1 de 22 bandas logarítmicas (graves abajo, agudos arriba).", kind: SlotKind::Normal, is_landmark: false, files_modified: 0, tool_steps: 2, voice_note_file: None, voice_duration: None, timestamp: "12:25" },
        DemoTurn { slot_id: 9, index: 8, title: "Nota de voz · ajuste fino", user_prompt: "Nota de voz: \"Cuando reproduzco un audio del chat quiero que vibre justo en ese punto.\"", assistant_reply: "Implementado VoiceNotePlaying { slot_idx } con onda localizada alrededor del turno.", kind: SlotKind::Modified, is_landmark: true, files_modified: 2, tool_steps: 3, voice_note_file: Some("ajuste_onda_02.ogg"), voice_duration: Some("0:27"), timestamp: "12:29" },
        DemoTurn { slot_id: 10, index: 9, title: "Movimiento reducido", user_prompt: "Respeta prefers-reduced-motion y el flag de Windows.", assistant_reply: "Modo reduce_motion desactiva oscilaciones y muestra indicadores estáticos claros.", kind: SlotKind::Normal, is_landmark: false, files_modified: 1, tool_steps: 2, voice_note_file: None, voice_duration: None, timestamp: "12:33" },
        DemoTurn { slot_id: 11, index: 10, title: "Comparativa Antes vs Después", user_prompt: "Muéstrame una página web en Rust para probar ambos lado a lado.", assistant_reply: "Servidor local en Rust con stream 60Hz directo desde TimelineAnimator.", kind: SlotKind::Modified, is_landmark: true, files_modified: 3, tool_steps: 6, voice_note_file: None, voice_duration: None, timestamp: "12:38" },
        DemoTurn { slot_id: 12, index: 11, title: "Nota de voz · prueba mic", user_prompt: "Nota de voz: \"Probemos también con mi micrófono real desde el navegador.\"", assistant_reply: "Añadido botón Mic real (Web Audio 22 bandas -> API Rust en vivo).", kind: SlotKind::Normal, is_landmark: false, files_modified: 0, tool_steps: 2, voice_note_file: Some("prueba_mic_03.wav"), voice_duration: Some("0:09"), timestamp: "12:41" },
        DemoTurn { slot_id: 13, index: 12, title: "Pruebas unitarias Rust", user_prompt: "Asegura tests automáticos antes de integrar en crates/ui.", assistant_reply: "5 tests verificando reposo compacto, resorte hover, notas de voz y reduce_motion.", kind: SlotKind::Normal, is_landmark: false, files_modified: 1, tool_steps: 3, voice_note_file: None, voice_duration: None, timestamp: "12:44" },
        DemoTurn { slot_id: 14, index: 13, title: "Integración lista en Cockpit", user_prompt: "Deja todo listo para enchufar directo en chat_timeline.rs.", assistant_reply: "En curso: esperando tu visto bueno visual en la comparativa web…", kind: SlotKind::Running, is_landmark: false, files_modified: 0, tool_steps: 1, voice_note_file: None, voice_duration: None, timestamp: "Ahora" },
    ]
}
