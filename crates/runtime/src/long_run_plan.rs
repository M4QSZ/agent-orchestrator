//! Plan Maestro estructurado para trabajos largos (`/goal`): Partes -> Pasos,
//! fase de preguntas previas (solo si hay dudas reales) y ejecución autónoma parte por parte.

use std::path::{Path, PathBuf};

use orchestrator_core::{TaskNode, TaskPlan, TaskStatus};
use serde::{Deserialize, Serialize};

use super::LongRunState;
use crate::workspace_state::atomic_write_bytes;

/// Etapa del ciclo de vida de un trabajo largo con Plan Maestro.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum LongRunStage {
    /// Turno 0: analiza el proyecto, arma el Plan Maestro (Partes -> Pasos) y pregunta si tiene dudas.
    Planning,
    /// La IA dejó preguntas concretas antes de ejecutar; pausado hasta respuesta del usuario.
    AwaitingAnswers,
    /// Ejecución autónoma Parte 1 -> Parte N sin volver a pedir permiso.
    #[default]
    Executing,
    /// Todas las partes completadas y verificadas.
    Completed,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum GoalPartStatus {
    #[default]
    Pending,
    InProgress,
    Done,
    Blocked,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GoalStep {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GoalPart {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default)]
    pub steps: Vec<GoalStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_cmd: Option<String>,
    #[serde(default)]
    pub status: GoalPartStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handoff_summary: Option<String>,
    #[serde(default)]
    pub iterations_spent: u32,
}

impl GoalPart {
    pub fn step_counts(&self) -> (usize, usize) {
        let total = self.steps.len();
        let done = self.steps.iter().filter(|s| s.done).count();
        (done, total)
    }

    pub fn all_steps_done(&self) -> bool {
        !self.steps.is_empty() && self.steps.iter().all(|s| s.done)
    }
}

/// Plan Maestro concreto dividido en Partes ordenadas, donde cada Parte tiene sus propios Pasos.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct GoalPlan {
    pub title: String,
    #[serde(default)]
    pub parts: Vec<GoalPart>,
    #[serde(default)]
    pub current_part_ix: usize,
}

impl GoalPlan {
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    pub fn parts_counts(&self) -> (usize, usize) {
        let total = self.parts.len();
        let done = self
            .parts
            .iter()
            .filter(|p| p.status == GoalPartStatus::Done)
            .count();
        (done, total)
    }

    pub fn steps_counts(&self) -> (usize, usize) {
        self.parts.iter().fold((0, 0), |(d, t), p| {
            let (pd, pt) = p.step_counts();
            (d + pd, t + pt)
        })
    }

    pub fn current_part(&self) -> Option<&GoalPart> {
        self.parts.get(self.current_part_ix)
    }

    pub fn current_part_mut(&mut self) -> Option<&mut GoalPart> {
        self.parts.get_mut(self.current_part_ix)
    }

    pub fn has_unfinished_parts(&self) -> bool {
        self.parts.iter().any(|p| p.status != GoalPartStatus::Done)
    }

    pub fn is_current_part_steps_all_done(&self) -> bool {
        self.current_part().is_some_and(GoalPart::all_steps_done)
    }

    /// Asegura que `current_part_ix` apunte a la primera Parte no completada y la marque `InProgress`.
    pub fn normalize(&mut self) {
        for (p_ix, part) in self.parts.iter_mut().enumerate() {
            if part.id.trim().is_empty() {
                part.id = format!("P{}", p_ix + 1);
            }
            for (s_ix, step) in part.steps.iter_mut().enumerate() {
                if step.id.trim().is_empty() {
                    step.id = format!("{}.{}", p_ix + 1, s_ix + 1);
                }
            }
            if part.all_steps_done() {
                part.status = GoalPartStatus::Done;
            }
        }
        if let Some(next_ix) = self
            .parts
            .iter()
            .position(|p| p.status != GoalPartStatus::Done)
        {
            self.current_part_ix = next_ix;
            if self.parts[next_ix].status == GoalPartStatus::Pending {
                self.parts[next_ix].status = GoalPartStatus::InProgress;
            }
        } else if !self.parts.is_empty() {
            self.current_part_ix = self.parts.len() - 1;
        }
    }

    /// Marca la Parte actual como completada, guarda su resumen handoff y avanza a la siguiente.
    /// Devuelve `true` si queda al menos una Parte pendiente por ejecutar.
    pub fn advance_current_part(&mut self, handoff_summary: Option<String>) -> bool {
        if let Some(part) = self.parts.get_mut(self.current_part_ix) {
            part.status = GoalPartStatus::Done;
            for step in &mut part.steps {
                step.done = true;
            }
            if let Some(summary) = handoff_summary
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
            {
                part.handoff_summary = Some(summary);
            }
        }
        if let Some(next_ix) = self
            .parts
            .iter()
            .position(|p| p.status != GoalPartStatus::Done)
        {
            self.current_part_ix = next_ix;
            self.parts[next_ix].status = GoalPartStatus::InProgress;
            true
        } else {
            false
        }
    }

    /// Convierte el Plan Maestro en un `TaskPlan` jerárquico (Partes como nodos padre, Pasos como hijos)
    /// para renderizarlo nativamente en la UI del chat.
    pub fn to_task_plan(&self) -> TaskPlan {
        let mut tasks = Vec::with_capacity(self.parts.len());
        for (p_ix, part) in self.parts.iter().enumerate() {
            let is_current = p_ix == self.current_part_ix && part.status != GoalPartStatus::Done;
            let mut active_marked = false;
            let children: Vec<TaskNode> = part
                .steps
                .iter()
                .enumerate()
                .map(|(s_ix, step)| {
                    let status = if step.done || part.status == GoalPartStatus::Done {
                        TaskStatus::Completed
                    } else if is_current && !active_marked {
                        active_marked = true;
                        TaskStatus::InProgress
                    } else {
                        TaskStatus::Pending
                    };
                    TaskNode {
                        id: if step.id.is_empty() {
                            format!("{}.{}", p_ix + 1, s_ix + 1)
                        } else {
                            step.id.clone()
                        },
                        title: step.title.clone(),
                        status,
                        active_label: None,
                        blocked_by: Vec::new(),
                        children: Vec::new(),
                    }
                })
                .collect();
            let part_status = match part.status {
                GoalPartStatus::Done => TaskStatus::Completed,
                GoalPartStatus::InProgress => TaskStatus::InProgress,
                GoalPartStatus::Blocked => TaskStatus::Blocked,
                GoalPartStatus::Pending => TaskStatus::Pending,
            };
            tasks.push(TaskNode {
                id: if part.id.is_empty() {
                    format!("P{}", p_ix + 1)
                } else {
                    part.id.clone()
                },
                title: part.title.clone(),
                status: part_status,
                active_label: part.scope.clone(),
                blocked_by: Vec::new(),
                children,
            });
        }
        let mut tp = TaskPlan {
            title: Some(if self.title.trim().is_empty() {
                "Plan Maestro".to_string()
            } else {
                self.title.clone()
            }),
            tasks,
        };
        tp.normalize_and_enforce_order();
        tp
    }

    /// Construye un `GoalPlan` desde un `TaskPlan` (creado con `cockpit_tasks` o `update_steps`).
    pub fn from_task_plan(goal_title: &str, tp: &TaskPlan) -> Option<Self> {
        if tp.tasks.is_empty() {
            return None;
        }
        let has_nested = tp.tasks.iter().any(|n| !n.children.is_empty());
        let mut parts: Vec<GoalPart> = Vec::new();
        if has_nested {
            for (p_ix, node) in tp.tasks.iter().enumerate() {
                let steps: Vec<GoalStep> = if node.children.is_empty() {
                    vec![GoalStep {
                        id: format!("{}.1", p_ix + 1),
                        title: node.title.clone(),
                        done: node.status == TaskStatus::Completed,
                    }]
                } else {
                    node.children
                        .iter()
                        .enumerate()
                        .map(|(s_ix, c)| GoalStep {
                            id: format!("{}.{}", p_ix + 1, s_ix + 1),
                            title: c.title.clone(),
                            done: c.status == TaskStatus::Completed,
                        })
                        .collect()
                };
                let status = if node.status == TaskStatus::Completed
                    || (!steps.is_empty() && steps.iter().all(|s| s.done))
                {
                    GoalPartStatus::Done
                } else if node.status == TaskStatus::InProgress {
                    GoalPartStatus::InProgress
                } else if node.status == TaskStatus::Blocked {
                    GoalPartStatus::Blocked
                } else {
                    GoalPartStatus::Pending
                };
                parts.push(GoalPart {
                    id: format!("P{}", p_ix + 1),
                    title: node.title.clone(),
                    scope: node.active_label.clone(),
                    steps,
                    verify_cmd: None,
                    status,
                    handoff_summary: None,
                    iterations_spent: 0,
                });
            }
        } else if tp.tasks.len() >= 2 {
            // Plan plano -> 1 parte con todos los pasos concretos.
            let steps: Vec<GoalStep> = tp
                .tasks
                .iter()
                .enumerate()
                .map(|(s_ix, c)| GoalStep {
                    id: format!("1.{}", s_ix + 1),
                    title: c.title.clone(),
                    done: c.status == TaskStatus::Completed,
                })
                .collect();
            let all_done = steps.iter().all(|s| s.done);
            parts.push(GoalPart {
                id: "P1".into(),
                title: "Parte 1: Ejecución principal".into(),
                scope: None,
                steps,
                verify_cmd: None,
                status: if all_done {
                    GoalPartStatus::Done
                } else {
                    GoalPartStatus::InProgress
                },
                handoff_summary: None,
                iterations_spent: 0,
            });
        } else {
            return None;
        }
        let title = tp
            .title
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("Plan: {}", clip_single_line(goal_title, 48)));
        let mut plan = Self {
            title,
            parts,
            current_part_ix: 0,
        };
        plan.normalize();
        Some(plan)
    }

    /// Extrae un `GoalPlan` estructurado desde la respuesta Markdown del agente (con `## Parte N: ...`,
    /// `> Alcance:`, `> Verificar:` y casillas `- [ ]` / `- [x]`), con fallback al `TaskPlan` del hilo.
    pub fn extract_from_response(
        goal_title: &str,
        markdown: &str,
        fallback_task_plan: Option<&TaskPlan>,
    ) -> Option<Self> {
        if let Some(parsed) = parse_goal_plan_markdown(goal_title, markdown) {
            return Some(parsed);
        }
        fallback_task_plan.and_then(|tp| Self::from_task_plan(goal_title, tp))
    }

    /// Sincroniza el progreso de pasos completados desde el `TaskPlan` vivo del hilo (`cockpit_tasks`).
    pub fn sync_progress_from_task_plan(&mut self, tp: &TaskPlan) {
        let mut done_ids = std::collections::HashSet::new();
        let mut done_titles = std::collections::HashSet::new();
        fn collect(
            nodes: &[TaskNode],
            ids: &mut std::collections::HashSet<String>,
            titles: &mut std::collections::HashSet<String>,
        ) {
            for n in nodes {
                if n.status == TaskStatus::Completed {
                    ids.insert(n.id.trim().to_ascii_lowercase());
                    titles.insert(norm_match_key(&n.title));
                }
                collect(&n.children, ids, titles);
            }
        }
        collect(&tp.tasks, &mut done_ids, &mut done_titles);
        if done_ids.is_empty() && done_titles.is_empty() {
            return;
        }
        for part in &mut self.parts {
            if part.status == GoalPartStatus::Done {
                continue;
            }
            for step in &mut part.steps {
                if step.done {
                    continue;
                }
                let id_hit = done_ids.contains(&step.id.trim().to_ascii_lowercase());
                let title_hit = done_titles.contains(&norm_match_key(&step.title));
                if id_hit || title_hit {
                    step.done = true;
                }
            }
        }
    }

    /// Sincroniza casillas `- [x] ...` marcadas directamente en el texto Markdown de respuesta.
    pub fn sync_progress_from_markdown(&mut self, markdown: &str) {
        let mut checked = std::collections::HashSet::new();
        let mut in_fence = false;
        for line in markdown.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") {
                in_fence = !in_fence;
                continue;
            }
            if in_fence {
                continue;
            }
            let rest = trimmed
                .strip_prefix("- ")
                .or_else(|| trimmed.strip_prefix("* "))
                .or_else(|| trimmed.strip_prefix("+ "));
            if let Some(after) = rest
                && let Some(label) = after
                    .strip_prefix("[x] ")
                    .or_else(|| after.strip_prefix("[X] "))
            {
                let key = norm_match_key(label);
                if !key.is_empty() {
                    checked.insert(key);
                }
            }
        }
        if checked.is_empty() {
            return;
        }
        for part in &mut self.parts {
            if part.status == GoalPartStatus::Done {
                continue;
            }
            for step in &mut part.steps {
                if !step.done && checked.contains(&norm_match_key(&step.title)) {
                    step.done = true;
                }
            }
        }
    }

    /// Mapa compacto de todas las Partes para prompts y `/goal status`.
    pub fn render_compact_map(&self) -> String {
        let mut lines = Vec::with_capacity(self.parts.len());
        for (ix, part) in self.parts.iter().enumerate() {
            let (sd, st) = part.step_counts();
            let (mark, suffix) = match part.status {
                GoalPartStatus::Done => ("x", ""),
                GoalPartStatus::InProgress if ix == self.current_part_ix => (">", " ← ACTUAL"),
                GoalPartStatus::InProgress => (">", ""),
                GoalPartStatus::Blocked => ("!", " (bloqueada)"),
                GoalPartStatus::Pending => (" ", ""),
            };
            lines.push(format!(
                "- [{mark}] {} ({sd}/{st} pasos){suffix}",
                part.title
            ));
        }
        lines.join("\n")
    }

    /// Renderiza el Plan Maestro completo en formato Markdown legible para `.cockpit/runs/<id>-plan.md`.
    pub fn render_markdown(&self, goal: &str, stage: LongRunStage) -> String {
        let (pd, pt) = self.parts_counts();
        let (sd, st) = self.steps_counts();
        let stage_label = match stage {
            LongRunStage::Planning => "Planificando",
            LongRunStage::AwaitingAnswers => "Esperando respuestas",
            LongRunStage::Executing => "En ejecución",
            LongRunStage::Completed => "Completado",
        };
        let mut out = format!(
            "# {}\n\n- **Estado:** {stage_label}\n- **Progreso:** {pd}/{pt} partes · {sd}/{st} pasos\n- **Objetivo:** {goal}\n\n",
            self.title
        );
        for (ix, part) in self.parts.iter().enumerate() {
            let badge = match part.status {
                GoalPartStatus::Done => "✅",
                GoalPartStatus::InProgress if ix == self.current_part_ix => "🔄",
                GoalPartStatus::InProgress => "🔄",
                GoalPartStatus::Blocked => "⛔",
                GoalPartStatus::Pending => "⬜",
            };
            out.push_str(&format!("## {badge} {}\n", part.title));
            if let Some(ref scope) = part.scope {
                out.push_str(&format!("> Alcance: {scope}\n"));
            }
            if let Some(ref vcmd) = part.verify_cmd {
                out.push_str(&format!("> Verificar: `{vcmd}`\n"));
            }
            for step in &part.steps {
                let mark = if step.done { "x" } else { " " };
                out.push_str(&format!("- [{mark}] {}\n", step.title));
            }
            if let Some(ref summary) = part.handoff_summary {
                out.push_str(&format!("\n*Resumen cierre:* {summary}\n"));
            }
            out.push('\n');
        }
        out
    }
}

pub fn plan_markdown_path(working_dir: &Path, thread_id: &str) -> PathBuf {
    let safe_id: String = thread_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(64)
        .collect();
    let filename = if safe_id.is_empty() {
        "default-plan.md".to_string()
    } else {
        format!("{safe_id}-plan.md")
    };
    working_dir.join(".cockpit").join("runs").join(filename)
}

pub fn save_plan_markdown(working_dir: &Path, state: &LongRunState) -> Result<(), String> {
    let Some(plan) = state.plan.as_ref() else {
        return Ok(());
    };
    let path = plan_markdown_path(working_dir, &state.thread_id);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("No se pudo crear .cockpit/runs: {e}"))?;
    }
    let md = plan.render_markdown(&state.goal, state.stage);
    atomic_write_bytes(&path, md.as_bytes())
}

/// Detecta si el agente marcó el cierre de la Parte actual (`[PART_DONE]` / `[PHASE_DONE]`).
pub fn response_signals_part_done(text: &str) -> bool {
    text.contains("[PART_DONE]") || text.contains("[PHASE_DONE]")
}

/// Detecta si el agente pausó en Fase 0 para hacer preguntas antes de ejecutar el plan.
pub fn response_needs_clarification(text: &str) -> bool {
    text.contains("[NEED_CLARIFICATION]") || text.contains("[PREGUNTAS_PLAN]")
}

/// Extrae un resumen corto (1-2 líneas) de lo completado en una Parte para pasarlo como handoff
/// limpio a la siguiente Parte.
pub fn extract_part_handoff_summary(text: &str) -> Option<String> {
    for line in text.lines() {
        let t = line.trim().trim_start_matches(['-', '*', '>']).trim();
        let low = t.to_ascii_lowercase();
        for prefix in [
            "resumen parte:",
            "resumen de parte:",
            "part summary:",
            "resumen:",
            "handoff:",
        ] {
            if low.starts_with(prefix) {
                let body = t[prefix.len()..].trim().trim_matches('*').trim();
                if !body.is_empty() {
                    return Some(clip_single_line(body, 220));
                }
            }
        }
    }
    // Fallback: última línea sustantiva que no sea un marcador ni código.
    text.lines()
        .rev()
        .map(str::trim)
        .find(|l| {
            !l.is_empty()
                && !l.starts_with('[')
                && !l.starts_with("```")
                && !l.starts_with('#')
                && l.chars().count() >= 12
        })
        .map(|l| clip_single_line(l, 200))
}

/// Prompt inicial (Fase 0): crea Plan Maestro concreto (Partes -> Pasos), pregunta SOLO si hay dudas
/// reales; si no hay dudas, arranca de una con la Parte 1.
pub fn build_planning_prompt(state: &LongRunState) -> String {
    let verify_note = state
        .verify_cmd
        .as_deref()
        .map(|c| format!("\nVerificación global configurada: `{c}`."))
        .unwrap_or_default();
    let clarify_rule = if state.ask_clarifications {
        "2. **Dudas antes de arrancar (solo si hacen falta):**\n\
            - Si hay decisiones importantes o ambigüedades reales (alcance, arquitectura, UX, trade-offs destructivos) que podrían hacerte trabajar en dirección equivocada: muestra el Plan Maestro propuesto + haz tus preguntas concretas en lista numerada corta y termina con `[NEED_CLARIFICATION]` (NO edites código todavía). En cuanto el usuario responda, ejecutarás TODAS las partes de corrido sin volver a preguntar.\n\
            - Si el objetivo está claro y NO tienes dudas reales: después de escribir el Plan Maestro y cargarlo en `cockpit_tasks`, **arranca inmediatamente la Parte 1** en este mismo turno. Al terminar la Parte 1, escribe `Resumen parte: <qué dejaste listo>` y `[PART_DONE]` (o `[LONG_RUN_DONE]` si el plan solo tiene 1 parte)."
    } else {
        "2. **Ejecución directa (--no-ask):** NO hagas preguntas ni pauses. Después de escribir el Plan Maestro y cargarlo en `cockpit_tasks`, **arranca inmediatamente la Parte 1** en este mismo turno. Al terminar la Parte 1, escribe `Resumen parte: <qué dejaste listo>` y `[PART_DONE]`."
    };
    format!(
        "[Trabajo Largo · Fase 0: Plan Maestro en Partes → Pasos · presupuesto {max_it} turnos]\n\
         Objetivo completo:\n{goal}{verify_note}\n\n\
         Instrucciones:\n\
         1. Inspecciona brevemente el repositorio si hace falta y diseña un **Plan Maestro concreto** dividido en **Partes ordenadas** (normalmente 2 a 7 Partes), donde cada Parte tiene **sus propios Pasos concretos** y verificables. Usa EXACTAMENTE este formato Markdown para que Cockpit lo persista y muestre por Partes:\n\
         ## Parte 1: <nombre corto>\n\
         > Alcance: <archivos o módulo que toca>\n\
         > Verificar: `<comando opcional de verificación rápida para esta parte>`\n\
         - [ ] <paso 1.1 concreto>\n\
         - [ ] <paso 1.2 concreto>\n\
         \n\
         ## Parte 2: <nombre corto>\n\
         - [ ] <paso 2.1 concreto>\n\
         - [ ] <paso 2.2 concreto>\n\
         (Registra también este árbol de Partes + Pasos en `cockpit_tasks` con `children` si está disponible.)\n\
         {clarify_rule}",
        max_it = state.max_iterations,
        goal = state.goal,
    )
}

/// Prompt cuando el usuario responde las preguntas de Fase 0: fija el plan y arranca TODO de corrido.
pub fn build_clarification_answered_prompt(state: &LongRunState, user_answers: &str) -> String {
    let plan_block = state
        .plan
        .as_ref()
        .map(|p| format!("Plan Maestro actual:\n{}\n", p.render_compact_map()))
        .unwrap_or_default();
    let verify_note = state
        .verify_cmd
        .as_deref()
        .map(|c| format!("Verificación global: `{c}`.\n"))
        .unwrap_or_default();
    format!(
        "[Trabajo Largo · Dudas resueltas · Ejecución autónoma completa]\n\
         Objetivo: {goal}\n\
         {verify_note}{plan_block}\n\
         Respuestas del usuario:\n{answers}\n\n\
         Instrucciones:\n\
         - Si tus respuestas cambian el plan, publica el Plan Maestro ajustado (`## Parte 1: ...` + `- [ ] ...`) y actualízalo en `cockpit_tasks`.\n\
         - A partir de ahora NO vuelvas a pedir permiso ni hacer pausas: **ejecuta la Parte 1 completa** ahora mismo.\n\
         - Al terminar la Parte 1 (y sus pasos), incluye `Resumen parte: <qué dejaste listo>` y `[PART_DONE]` (o `[LONG_RUN_DONE]` solo si todas las Partes del plan ya quedaron 100% terminadas). Cockpit avanzará automáticamente a la Parte 2, 3… hasta terminar todo.",
        goal = state.goal,
        answers = user_answers.trim(),
    )
}

/// Prompt quirúrgico enfocado en la Parte actual del Plan Maestro.
pub fn build_part_execution_prompt(
    state: &LongRunState,
    plan_summary: Option<&str>,
    modified_files: &[String],
    verify_err: Option<&str>,
    last_err: Option<&str>,
) -> String {
    let Some(plan) = state.plan.as_ref().filter(|p| !p.is_empty()) else {
        return super::build_continuation_prompt(
            state,
            plan_summary,
            modified_files,
            verify_err,
            last_err,
        );
    };
    let (pd, pt) = plan.parts_counts();
    let cur_num = (plan.current_part_ix + 1).min(pt.max(1));
    let mut out = format!(
        "[Trabajo Largo · Parte {cur_num}/{pt} ({pd} cerradas) · iteración {}/{}]\n\
         Objetivo global: {}\n\n\
         Mapa del Plan Maestro:\n{}\n",
        state.iteration,
        state.max_iterations,
        state.goal,
        plan.render_compact_map()
    );

    // Resúmenes handoff compactos de las últimas 3 partes ya completadas.
    let completed_notes: Vec<String> = plan
        .parts
        .iter()
        .filter(|p| p.status == GoalPartStatus::Done)
        .filter_map(|p| {
            p.handoff_summary
                .as_deref()
                .map(|s| format!("- {}: {}", p.title, s))
        })
        .collect();
    if !completed_notes.is_empty() {
        let start = completed_notes.len().saturating_sub(3);
        out.push_str("\nContexto de partes ya completadas:\n");
        for note in &completed_notes[start..] {
            out.push_str(note);
            out.push('\n');
        }
    }

    if let Some(cur) = plan.current_part() {
        out.push_str(&format!("\n### FOCO ACTUAL — {}\n", cur.title));
        if let Some(ref scope) = cur.scope {
            out.push_str(&format!("Alcance: {scope}\n"));
        }
        if let Some(vcmd) = cur.verify_cmd.as_deref().or(state.verify_cmd.as_deref()) {
            out.push_str(&format!("Verificación al cerrar esta parte: `{vcmd}`\n"));
        }
        out.push_str("Pasos de esta parte:\n");
        for step in &cur.steps {
            let mark = if step.done { "x" } else { " " };
            out.push_str(&format!("- [{mark}] {}\n", step.title));
        }
    }

    if !modified_files.is_empty() {
        let sample: Vec<&str> = modified_files.iter().take(10).map(String::as_str).collect();
        out.push_str(&format!("\nArchivos recién tocados: {}\n", sample.join(", ")));
    }
    if let Some(verr) = verify_err.filter(|s| !s.trim().is_empty()) {
        out.push_str(&format!(
            "\nVerificación falló (corrige antes de cerrar la parte):\n{verr}\n"
        ));
    }
    if let Some(lerr) = last_err.filter(|s| !s.trim().is_empty()) {
        out.push_str(&format!("\nCorte recuperado del turno anterior: {lerr}\n"));
    }

    let is_final_part = plan
        .parts
        .iter()
        .enumerate()
        .all(|(ix, p)| ix == plan.current_part_ix || p.status == GoalPartStatus::Done);
    if is_final_part {
        out.push_str(
            "\nEjecuta los pasos pendientes de esta ÚLTIMA parte sin pedir confirmación, verifica el estado real en disco y actualiza `cockpit_tasks`. Cuando esté 100% lista y verificada, termina con `Resumen parte: <qué hiciste>` y `[LONG_RUN_DONE]`.",
        );
    } else {
        out.push_str(
            "\nEnfócate SOLO en terminar los pasos pendientes de esta Parte (no saltes a partes futuras todavía). Verifica en disco, actualiza `cockpit_tasks`, y al cerrar esta Parte escribe `Resumen parte: <qué dejaste listo para la siguiente parte>` y `[PART_DONE]`.",
        );
    }
    out
}

fn parse_goal_plan_markdown(goal_title: &str, markdown: &str) -> Option<GoalPlan> {
    let mut plan_title: Option<String> = None;
    let mut parts: Vec<GoalPart> = Vec::new();
    let mut cur_title: Option<String> = None;
    let mut cur_scope: Option<String> = None;
    let mut cur_verify: Option<String> = None;
    let mut cur_steps: Vec<GoalStep> = Vec::new();
    let mut in_fence = false;

    let flush_part = |parts: &mut Vec<GoalPart>,
                      cur_title: &mut Option<String>,
                      cur_scope: &mut Option<String>,
                      cur_verify: &mut Option<String>,
                      cur_steps: &mut Vec<GoalStep>| {
        if let Some(title) = cur_title.take()
            && !cur_steps.is_empty()
        {
            let p_num = parts.len() + 1;
            let steps: Vec<GoalStep> = cur_steps
                .drain(..)
                .enumerate()
                .map(|(s_ix, mut st)| {
                    st.id = format!("{p_num}.{}", s_ix + 1);
                    st
                })
                .collect();
            let all_done = steps.iter().all(|s| s.done);
            parts.push(GoalPart {
                id: format!("P{p_num}"),
                title,
                scope: cur_scope.take(),
                steps,
                verify_cmd: cur_verify.take(),
                status: if all_done {
                    GoalPartStatus::Done
                } else {
                    GoalPartStatus::Pending
                },
                handoff_summary: None,
                iterations_spent: 0,
            });
        } else {
            cur_scope.take();
            cur_verify.take();
            cur_steps.clear();
        }
    };

    for raw_line in markdown.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if let Some(h1) = trimmed.strip_prefix("# ") {
            let clean = h1.trim().trim_matches('*').trim();
            if !clean.is_empty() && plan_title.is_none() {
                plan_title = Some(clean.to_string());
            }
            continue;
        }
        if let Some(heading) = extract_part_heading(trimmed) {
            flush_part(
                &mut parts,
                &mut cur_title,
                &mut cur_scope,
                &mut cur_verify,
                &mut cur_steps,
            );
            cur_title = Some(heading);
            continue;
        }
        if cur_title.is_some() {
            let meta = trimmed.trim_start_matches('>').trim();
            let meta_low = meta.to_ascii_lowercase();
            if let Some(rest) = strip_ci_prefix(meta, &meta_low, &["alcance:", "scope:"]) {
                if !rest.is_empty() {
                    cur_scope = Some(clip_single_line(rest, 180));
                }
                continue;
            }
            if let Some(rest) =
                strip_ci_prefix(meta, &meta_low, &["verificar:", "verify:", "verificación:"])
            {
                let cmd = rest.trim().trim_matches('`').trim();
                if !cmd.is_empty() && !cmd.eq_ignore_ascii_case("ninguno") && cmd != "-" {
                    cur_verify = Some(cmd.to_string());
                }
                continue;
            }
            if let Some(after_bullet) = trimmed
                .strip_prefix("- ")
                .or_else(|| trimmed.strip_prefix("* "))
                .or_else(|| trimmed.strip_prefix("+ "))
            {
                let parsed_step = if let Some(t) = after_bullet
                    .strip_prefix("[x] ")
                    .or_else(|| after_bullet.strip_prefix("[X] "))
                {
                    Some((true, t.trim()))
                } else if let Some(t) = after_bullet
                    .strip_prefix("[ ] ")
                    .or_else(|| after_bullet.strip_prefix("[-] "))
                    .or_else(|| after_bullet.strip_prefix("[~] "))
                    .or_else(|| after_bullet.strip_prefix("[/] "))
                {
                    Some((false, t.trim()))
                } else {
                    None
                };
                if let Some((done, label)) = parsed_step
                    && !label.is_empty()
                {
                    cur_steps.push(GoalStep {
                        id: String::new(),
                        title: label.to_string(),
                        done,
                    });
                }
            }
        }
    }
    flush_part(
        &mut parts,
        &mut cur_title,
        &mut cur_scope,
        &mut cur_verify,
        &mut cur_steps,
    );

    let total_steps: usize = parts.iter().map(|p| p.steps.len()).sum();
    if parts.is_empty() || total_steps < 2 {
        return None;
    }

    let title = plan_title
        .unwrap_or_else(|| format!("Plan: {}", clip_single_line(goal_title, 48)));
    let mut plan = GoalPlan {
        title,
        parts,
        current_part_ix: 0,
    };
    plan.normalize();
    Some(plan)
}

fn extract_part_heading(trimmed: &str) -> Option<String> {
    let raw = if let Some(rest) = trimmed
        .strip_prefix("## ")
        .or_else(|| trimmed.strip_prefix("### "))
        .or_else(|| trimmed.strip_prefix("#### "))
    {
        rest.trim()
    } else if let Some(inner) = trimmed
        .strip_prefix("**")
        .and_then(|s| s.strip_suffix("**"))
    {
        let low = inner.trim().to_ascii_lowercase();
        if low.starts_with("parte ")
            || low.starts_with("part ")
            || low.starts_with("fase ")
            || low.starts_with("phase ")
            || low.starts_with("etapa ")
        {
            inner.trim()
        } else {
            return None;
        }
    } else {
        return None;
    };
    let clean = raw
        .trim_end_matches('#')
        .trim()
        .trim_matches('*')
        .trim()
        .trim_start_matches(['✅', '🔄', '⬜', '⛔', ' '])
        .trim();
    if clean.is_empty() || clean.chars().count() > 140 {
        return None;
    }
    // Ignora encabezados que claramente son de preguntas/dudas y no una Parte ejecutable.
    let low = clean.to_ascii_lowercase();
    if low.starts_with("pregunta")
        || low.starts_with("duda")
        || low.starts_with("question")
        || low.starts_with("clarif")
    {
        return None;
    }
    Some(clean.to_string())
}

fn strip_ci_prefix<'a>(orig: &'a str, low: &str, prefixes: &[&str]) -> Option<&'a str> {
    for p in prefixes {
        if low.starts_with(p) {
            return Some(orig[p.len()..].trim());
        }
    }
    None
}

fn norm_match_key(s: &str) -> String {
    s.trim()
        .trim_matches('`')
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn clip_single_line(s: &str, max_chars: usize) -> String {
    let clean = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out: String = clean.chars().take(max_chars).collect();
    if clean.chars().count() > max_chars {
        out.push('…');
    }
    out
}
