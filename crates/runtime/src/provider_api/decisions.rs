//! Clasificación calibrada de complejidad de tareas mediante reglas locales,
//! OpenAI Decisions, TypeSafe Jev (OpenRouter) o Gemini Decisions.

use serde::Serialize;
use serde_json::json;

use crate::router::{TaskClass, classify_prompt};

use super::http::{https, secret};

const QUESTIONS: [(&str, &str); 2] = [
    (
        "deep",
        "Does the request explicitly need architectural reasoning, cross-component debugging, migration or security design?",
    ),
    (
        "edit",
        "Does fulfilling the request require editing or testing executable source code?",
    ),
];

/// Resultado de clasificación de una tarea y consumo reportado por el proveedor.
#[derive(Debug, Serialize)]
pub struct Decision {
    pub class: TaskClass,
    pub provider: String,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
}

/// Clasifica la complejidad de `task` usando `provider` (`local`, `jev`, `openai` o `google`).
pub fn decide(task: &str, provider: &str) -> Result<Decision, String> {
    let local = classify_prompt(task, false);
    // El clasificador solo recibe un extracto corto, nunca historial ni adjuntos.
    let excerpt = task.trim().chars().take(600).collect::<String>();
    let (provider, result) = match provider {
        "openai" => {
            let key = secret("OPENAI_API_KEY")?;
            let questions = QUESTIONS.map(|(name, instructions)| {
                json!({"type":"predicate","name":name,"instructions":instructions})
            });
            (
                "OpenAI Decisions",
                https(
                    "https://api.openai.com/v1/decisions",
                    &format!("Authorization: Bearer {key}"),
                    Some(json!({"model":"gpt-6-luna","input":excerpt,"questions":questions})),
                    8,
                )?,
            )
        }
        "jev" | "google" => {
            let questions = QUESTIONS
                .into_iter()
                .map(|(name, instructions)| {
                    (
                        name.to_string(),
                        json!({"type":"noul","instructions":instructions}),
                    )
                })
                .collect::<serde_json::Map<_, _>>();
            if provider == "jev" {
                let key = secret("OPENROUTER_API_KEY")?;
                (
                    "TypeSafe Jev",
                    https(
                        "https://openrouter.ai/api/alpha/decisions",
                        &format!("Authorization: Bearer {key}"),
                        Some(
                            json!({"model":"typesafe/jev-1.14","state":excerpt,"questions":questions}),
                        ),
                        8,
                    )?,
                )
            } else {
                let key = secret("GEMINI_API_KEY")?;
                (
                    "Gemini Decisions",
                    https(
                        "https://generativelanguage.googleapis.com/v1beta/decisions",
                        &format!("x-goog-api-key: {key}"),
                        Some(
                            json!({"model":"gemini-decision-1","input":excerpt,"questions":questions}),
                        ),
                        8,
                    )?,
                )
            }
        }
        "local" | "" => {
            return Ok(Decision {
                class: local,
                provider: "Reglas locales".into(),
                input_tokens: Some(0),
                output_tokens: Some(0),
            });
        }
        _ => return Err("Proveedor válido: local, jev, openai o google.".into()),
    };

    let probability = |name: &str| {
        result["answers"][name]["noul"]
            .as_f64()
            .or_else(|| {
                result["answers"]
                    .as_array()?
                    .iter()
                    .find(|answer| answer["name"] == name)?["probability"]
                    .as_f64()
            })
            .filter(|value| (0.0..=1.0).contains(value))
    };

    let class = match (probability("deep"), probability("edit")) {
        (Some(deep), _) if deep >= 0.75 => TaskClass::DeepArchitecture,
        (Some(deep), Some(edit)) if deep <= 0.35 && edit >= 0.75 => TaskClass::CodingMedium,
        (Some(deep), Some(edit))
            if deep <= 0.25 && edit <= 0.25 && local == TaskClass::Simple =>
        {
            TaskClass::Simple
        }
        _ => local,
    };

    Ok(Decision {
        class,
        provider: provider.into(),
        input_tokens: result["usage"]["input_tokens"].as_u64(),
        output_tokens: result["usage"]["output_tokens"].as_u64(),
    })
}
