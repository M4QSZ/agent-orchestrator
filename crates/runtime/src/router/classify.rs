//! Clasificación heurística y calibrada de prompts, roles de modelo e intención de delegación.

use orchestrator_core::AgentKind;

use super::types::{DelegateIntent, ModelRole, TaskClass, TaskEstimate};

/// Separa modelos destinados solo a búsqueda/resúmenes rápidos de los aptos para código.
pub fn classify_model_role(kind: AgentKind, model_id: &str) -> ModelRole {
    let lower = model_id.to_ascii_lowercase();
    if lower.starts_with("openrouter/")
        || lower.starts_with("groq/")
        || lower.contains("gemini-3.8-flash")
        || lower.contains("gemini-2.5-flash")
        || lower.contains("flash-lite")
        || lower.contains("haiku")
        || lower.contains("gpt-5-mini")
        || lower.contains("gpt-4.1")
        || lower.contains("gpt-6-luna")
        || lower.contains("big-pickle")
        || lower.contains("iceman")
        || lower.contains("beam")
        || lower.contains("tidepool")
        || lower.contains("longcat")
        || lower.contains("lightning-free")
        || lower.contains("deepseek-v4.1-flash")
        || lower.contains("nemotron")
    {
        return ModelRole::InfoOnly;
    }
    let _ = kind;
    ModelRole::CodeCapable
}

/// Clasifica una tarea delegada en `InfoSearch`, `Spatial3D`, `VisionUi`, `CodeReviewPolish` o `CodeCreate`.
pub fn classify_delegate_intent(task: &str, read_only: bool) -> DelegateIntent {
    let lower = task.to_ascii_lowercase();
    let has_any = |keys: &[&str]| keys.iter().any(|k| lower.contains(k));

    let spatial_3d = has_any(&[
        "blender",
        "roblox",
        "3d",
        "three.js",
        "webgl",
        "mesh",
        "malla",
        "shader",
        "cad",
        "escena 3d",
        "modelo 3d",
        "geometr",
        "coordenadas",
        "cámara 3d",
        "camara 3d",
        "rigging",
        "uv map",
        "textura 3d",
        "workspace 3d",
    ]);
    if spatial_3d {
        return DelegateIntent::Spatial3D;
    }

    let vision_ui = has_any(&[
        "captura",
        "screenshot",
        "imagen",
        "foto",
        "visual",
        "layout",
        "wireframe",
        "píxel",
        "pixel",
    ]);
    let code_signals = has_any(&[
        "código",
        "codigo",
        "code",
        "archivo",
        "file",
        "función",
        "funcion",
        "struct",
        "crate",
        "rust",
        "cargo",
        "ts",
        "tsx",
        "js",
        "py",
        "lua",
        "luau",
        "sql",
        "bug",
        "error",
        "stack",
        "diff",
        "git",
        "test",
        "prueba",
        "módulo",
        "modulo",
        "endpoint",
        "api",
        "ui",
        "componente",
        ".rs",
        ".ts",
        ".py",
        ".lua",
        ".json",
        ".toml",
        "src/",
        "crates/",
    ]);
    if vision_ui && !has_any(&["crea ", "crear", "implementa", "construye"]) {
        return DelegateIntent::VisionUi;
    }
    let review_signals = has_any(&[
        "audit",
        "audita",
        "auditor",
        "revis",
        "review",
        "pulir",
        "pule",
        "mejor",
        "polish",
        "refactor",
        "optimiz",
        "inspeccion",
        "verific",
        "comprob",
        "diagnos",
        "analiz",
        "corrige",
        "arregla",
        "fix",
        "lint",
        "cheque",
        "check",
        "solo lectura",
        "read_only",
    ]);
    let create_signals = has_any(&[
        "crea ",
        "crear",
        "creación",
        "creacion",
        "implementa",
        "implementar",
        "construye",
        "construir",
        "diseña",
        "disena",
        "genera ",
        "generar",
        "escribe un",
        "escribe una",
        "nuevo ",
        "nueva ",
        "añade ",
        "anade ",
        "agrega ",
        "build ",
        "create ",
        "scaffold",
        "desde cero",
        "feature",
    ]);

    if !code_signals
        && !review_signals
        && !create_signals
        && classify_prompt(task, false) == TaskClass::Simple
    {
        return DelegateIntent::InfoSearch;
    }
    if read_only {
        return if code_signals || review_signals || create_signals {
            DelegateIntent::CodeReviewPolish
        } else {
            DelegateIntent::InfoSearch
        };
    }
    if create_signals && !review_signals {
        DelegateIntent::CodeCreate
    } else if review_signals {
        DelegateIntent::CodeReviewPolish
    } else if code_signals {
        DelegateIntent::CodeCreate
    } else {
        DelegateIntent::InfoSearch
    }
}

pub fn classify_prompt(prompt: &str, has_images: bool) -> TaskClass {
    estimate_prompt(prompt, has_images).class
}

/// Devuelve `true` cuando el puntaje heurístico local cae cerca de una frontera de nivel
/// donde un decisor calibrado (`jev`, `google`, `openai`) aporta valor real.
pub fn is_ambiguous_estimate(score: u8) -> bool {
    (22..=42).contains(&score) || (56..=74).contains(&score)
}

fn decider_cache() -> &'static std::sync::Mutex<std::collections::HashMap<(String, u64), TaskClass>>
{
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<(String, u64), TaskClass>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn prompt_hash_u64(text: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Clasificador calibrado para enrutado en segundo plano (`pick_auto_subagent`).
/// Toma ruta rápida local (0 tokens, <1 ms) salvo que `COCKPIT_DECIDER` esté activo
/// y el puntaje heurístico sea ambiguo.
pub fn classify_prompt_calibrated(
    prompt: &str,
    has_images: bool,
) -> (TaskClass, Option<&'static str>) {
    let est = estimate_prompt(prompt, has_images);
    if has_images
        || est.class == TaskClass::VisionOrMegaContext
        || !is_ambiguous_estimate(est.score)
    {
        return (est.class, None);
    }
    let decider = std::env::var("COCKPIT_DECIDER")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let tag: &'static str = match decider.as_str() {
        "jev" => "jev",
        "google" => "gemini-decision-1",
        "openai" => "openai-decisions",
        _ => return (est.class, None),
    };
    let key = (decider.clone(), prompt_hash_u64(prompt.trim()));
    if let Ok(map) = decider_cache().lock()
        && let Some(&cached) = map.get(&key)
    {
        return (cached, Some(tag));
    }
    match crate::provider_api::decide(prompt, &decider) {
        Ok(dec) => {
            if let Ok(mut map) = decider_cache().lock() {
                if map.len() >= 128 {
                    map.clear();
                }
                map.insert(key, dec.class);
            }
            (dec.class, Some(tag))
        }
        Err(_) => (est.class, None),
    }
}

pub fn estimate_prompt(prompt: &str, has_images: bool) -> TaskEstimate {
    if has_images {
        return TaskEstimate {
            class: TaskClass::VisionOrMegaContext,
            score: 95,
            reason: "Imagen adjunta",
        };
    }
    let len = prompt.trim().chars().count();
    if len == 0 {
        return TaskEstimate {
            class: TaskClass::Simple,
            score: 0,
            reason: "Sin mensaje",
        };
    }
    let lower = prompt.to_lowercase();
    let words: Vec<&str> = lower
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let has_word = |terms: &[&str]| words.iter().any(|word| terms.contains(word));
    let has_phrase = |phrase: &[&str]| words.windows(phrase.len()).any(|part| part == phrase);
    let broad_scope = [
        &["todo", "el", "repo"][..],
        &["toda", "la", "carpeta"],
        &["entire", "codebase"],
        &["log", "completo"],
    ]
    .iter()
    .any(|phrase| has_phrase(phrase));
    if len >= 16_000 || broad_scope {
        return TaskEstimate {
            class: TaskClass::VisionOrMegaContext,
            score: 90,
            reason: "Contexto amplio",
        };
    }

    let design = has_word(&[
        "arquitectura",
        "architecture",
        "refactor",
        "refactoriza",
        "rediseña",
        "diseña",
        "migra",
        "migración",
    ]);
    let risk = has_word(&[
        "deadlock",
        "concurrencia",
        "concurrency",
        "seguridad",
        "security",
        "auditoría",
        "auditoria",
    ]) || has_phrase(&["race", "condition"])
        || has_phrase(&["borrow", "checker"]);
    let edits = has_word(&[
        "implementa",
        "arregla",
        "fix",
        "edita",
        "corrige",
        "agrega",
        "añade",
        "crea",
        "cambia",
        "optimiza",
        "implement",
    ]);
    let code = has_word(&[
        "bug",
        "error",
        "cargo",
        "rust",
        "test",
        "tests",
        "prueba",
        "pruebas",
        "compila",
        "compile",
        "función",
        "function",
        "script",
    ]);
    let verification = has_word(&[
        "prueba",
        "pruebas",
        "tests",
        "verifica",
        "test",
        "benchmark",
        "valida",
    ]);
    let multiple_files = has_word(&["multifile"])
        || has_phrase(&["multi", "archivo"])
        || has_phrase(&["varios", "archivos"]);
    let (is_multi_task, workstreams) = super::prompt_tools::detect_multi_task_signals(prompt);
    let quick_single_fix = has_word(&["typo", "rename", "renombra", "comment", "comentario"])
        && !design
        && !risk
        && !is_multi_task
        && !multiple_files;
    let reading = has_word(&[
        "resume",
        "resumen",
        "summarize",
        "explica",
        "describe",
        "lista",
        "define",
    ]);
    let text_score = if len > 600 {
        12
    } else if len > 170 {
        6
    } else {
        0
    };

    let (score, reason) = if design || risk || (edits && (multiple_files || (is_multi_task && workstreams >= 3))) {
        (
            66 + text_score + if verification || (design && risk) { 8 } else { 0 },
            "Diseño, riesgo técnico o cambios paralelos en varios módulos",
        )
    } else if quick_single_fix {
        (36, "Ajuste puntual en un solo archivo (modelo rápido de código)")
    } else if edits || (code && !reading) || (is_multi_task && code) {
        (
            34 + text_score
                + if edits && verification { 12 } else { 0 }
                + if is_multi_task { 8 } else { 0 },
            "Cambios técnicos o verificación",
        )
    } else {
        (10 + text_score, "Consulta, lectura o resumen")
    };
    let class = match score {
        0..=33 => TaskClass::Simple,
        34..=65 => TaskClass::CodingMedium,
        _ => TaskClass::DeepArchitecture,
    };
    TaskEstimate {
        class,
        score,
        reason,
    }
}

/// Detecta el dominio principal de una subtarea para asignar el subagente y esfuerzo óptimos.
pub fn detect_delegate_domain(task: &str) -> &'static str {
    let lower = task.to_ascii_lowercase();
    let has_any = |keys: &[&str]| keys.iter().any(|k| lower.contains(k));

    if has_any(&[
        "blender", "roblox", "3d", "three.js", "webgl", "mesh", "malla", "shader", "cad",
        "rigging", "uv map",
    ]) {
        return "spatial_3d";
    }
    if has_any(&[
        "deadlock",
        "race condition",
        "arquitectura",
        "architecture",
        "concurrency",
        "concurrencia",
        "borrow checker",
        "memory leak",
        "fuga de memoria",
        "unsafe ",
        "migración",
        "migration",
        "seguridad",
        "security audit",
    ]) {
        return "backend_arch";
    }
    if has_any(&[
        "frontend",
        "tailwind",
        "css",
        "gpui",
        "componente",
        "component",
        "sidebar",
        "popover",
        "modal",
        "theme",
        "tema visual",
        "diseño ui",
        "ui design",
        "layout",
        "wireframe",
        "button",
        "botón",
        "boton",
        "crates/ui",
        ".tsx",
        ".css",
    ]) {
        return "ui_frontend";
    }
    if has_any(&[
        "unit test",
        "integration test",
        "e2e",
        "pytest",
        "vitest",
        "jest",
        "cargo test",
        "pruebas unitarias",
        "test coverage",
        "qa ",
        "regression test",
    ]) {
        return "tests_qa";
    }
    if has_any(&[
        "readme",
        "changelog",
        "docstring",
        "documentación",
        "documentacion",
        "documentation",
        "resume ",
        "resumen",
        "summarize",
        "explica ",
        "explain ",
    ]) && !has_any(&["implementa", "arregla", "fix", "refactor", "crea un", "build "])
    {
        return "docs_quick";
    }
    "general_code"
}

/// Recomienda el esfuerzo óptimo (`low` / `medium` / `high`) para un subagente según su dominio y clase.
pub fn recommend_delegate_effort(
    task: &str,
    read_only: bool,
    intent: DelegateIntent,
    task_class: TaskClass,
) -> &'static str {
    let domain = detect_delegate_domain(task);
    match (intent, domain, task_class) {
        (DelegateIntent::InfoSearch, _, _) | (_, "docs_quick", TaskClass::Simple) => "low",
        (DelegateIntent::Spatial3D, _, _)
        | (_, "backend_arch", _)
        | (_, _, TaskClass::DeepArchitecture) => "high",
        (_, "tests_qa", _) => "medium",
        (DelegateIntent::CodeReviewPolish, _, TaskClass::Simple) if read_only => "low",
        _ => "medium",
    }
}
