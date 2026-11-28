//! Auto-detección y consulta de motores de IA local ($0 tokens, 100% privado):
//! Ollama (`127.0.0.1:11434`), LM Studio (`127.0.0.1:1234`), `llama.cpp` (`127.0.0.1:8080`)
//! y MLX-LM (`127.0.0.1:8081`).

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Motor de inferencia local soportado por Cockpit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalAiEngine {
    Ollama,
    LmStudio,
    LlamaCpp,
    MlxLm,
}

impl LocalAiEngine {
    pub fn id(self) -> &'static str {
        match self {
            Self::Ollama => "ollama",
            Self::LmStudio => "lm_studio",
            Self::LlamaCpp => "llama_cpp",
            Self::MlxLm => "mlx_lm",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ollama => "Ollama",
            Self::LmStudio => "LM Studio",
            Self::LlamaCpp => "llama.cpp",
            Self::MlxLm => "MLX-LM",
        }
    }

    pub fn default_base_url(self) -> &'static str {
        match self {
            Self::Ollama => "http://127.0.0.1:11434",
            Self::LmStudio => "http://127.0.0.1:1234/v1",
            Self::LlamaCpp => "http://127.0.0.1:8080/v1",
            Self::MlxLm => "http://127.0.0.1:8081/v1",
        }
    }

    pub fn probe_url(self) -> &'static str {
        match self {
            Self::Ollama => "http://127.0.0.1:11434/api/tags",
            Self::LmStudio => "http://127.0.0.1:1234/v1/models",
            Self::LlamaCpp => "http://127.0.0.1:8080/v1/models",
            Self::MlxLm => "http://127.0.0.1:8081/v1/models",
        }
    }

    pub fn openai_chat_url(self) -> &'static str {
        match self {
            Self::Ollama => "http://127.0.0.1:11434/v1/chat/completions",
            Self::LmStudio => "http://127.0.0.1:1234/v1/chat/completions",
            Self::LlamaCpp => "http://127.0.0.1:8080/v1/chat/completions",
            Self::MlxLm => "http://127.0.0.1:8081/v1/chat/completions",
        }
    }

    pub fn all() -> &'static [Self] {
        &[Self::Ollama, Self::LmStudio, Self::LlamaCpp, Self::MlxLm]
    }
}

/// Modelo detectado en un motor de IA local.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalModelEntry {
    pub engine: LocalAiEngine,
    pub id: String,
    pub label: String,
    pub base_url: String,
    pub size_gb: Option<f32>,
    pub quant: Option<String>,
}

/// Estado de sondeo de un motor local concreto.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalEngineStatus {
    pub engine: LocalAiEngine,
    pub label: String,
    pub online: bool,
    pub base_url: String,
    pub models: Vec<LocalModelEntry>,
}

/// Verifica que una URL local apunte estrictamente a loopback (`127.0.0.1`, `localhost` o `[::1]`).
pub fn is_loopback_http_url(url: &str) -> bool {
    let trimmed = url.trim();
    let Some(rest) = trimmed.strip_prefix("http://") else {
        return false;
    };
    let host_port = rest.split('/').next().unwrap_or("");
    let host = if let Some(h) = host_port.strip_prefix('[') {
        h.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

/// Ejecuta una petición HTTP local (solo loopback) con timeout corto y 0 procesos externos.
pub(super) fn loopback_http_json(
    url: &str,
    body: Option<Value>,
    timeout_secs: u32,
) -> Result<Value, String> {
    if !is_loopback_http_url(url) {
        return Err("Solo se permiten URLs locales loopback (127.0.0.1 / localhost).".into());
    }
    let body_str = body.map(|b| b.to_string());
    let req = crate::http_client::HttpRequest {
        method: if body_str.is_some() { "POST" } else { "GET" },
        url,
        headers: &[],
        body: body_str.as_deref().map(str::as_bytes),
        content_type: body_str.as_ref().map(|_| "application/json"),
        timeout_secs: u64::from(timeout_secs.max(1)),
        connect_timeout_secs: 1,
        max_bytes: 1_048_576,
        allow_http: true,
        proxy: None,
    };
    let resp = crate::http_client::send(&req)
        .map_err(|_| "Servidor de IA local no disponible.".to_string())?;
    if resp.status >= 400 {
        return Err(format!("El servidor local respondió HTTP {}.", resp.status));
    }
    serde_json::from_slice(&resp.body).map_err(|_| "Respuesta JSON local inválida.".into())
}

/// Parsea `/api/tags` de Ollama en entradas de modelos locales.
pub fn parse_ollama_tags(json: &Value) -> Vec<LocalModelEntry> {
    let Some(items) = json.get("models").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|m| {
            let name = m.get("name").and_then(|v| v.as_str())?.trim();
            if name.is_empty() {
                return None;
            }
            let size_gb = m
                .get("size")
                .and_then(|v| v.as_u64())
                .map(|b| ((b as f64) / 1_073_741_824.0 * 10.0).round() as f32 / 10.0);
            let quant = m
                .get("details")
                .and_then(|d| d.get("quantization_level"))
                .and_then(|v| v.as_str())
                .map(str::to_string);
            Some(LocalModelEntry {
                engine: LocalAiEngine::Ollama,
                id: format!("ollama/{name}"),
                label: format!("{name} (Ollama)"),
                base_url: LocalAiEngine::Ollama.default_base_url().to_string(),
                size_gb,
                quant,
            })
        })
        .collect()
}

/// Parsea `/v1/models` estilo OpenAI (LM Studio, `llama.cpp`, MLX-LM).
pub fn parse_openai_local_models(engine: LocalAiEngine, json: &Value) -> Vec<LocalModelEntry> {
    let Some(items) = json.get("data").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|m| {
            let raw_id = m.get("id").and_then(|v| v.as_str())?.trim();
            if raw_id.is_empty() {
                return None;
            }
            let short_name = raw_id.rsplit('/').next().unwrap_or(raw_id);
            Some(LocalModelEntry {
                engine,
                id: format!("{}/{raw_id}", engine.id()),
                label: format!("{short_name} ({})", engine.label()),
                base_url: engine.default_base_url().to_string(),
                size_gb: None,
                quant: None,
            })
        })
        .collect()
}

/// Sondea todos los motores locales soportados y devuelve su estado y modelos disponibles.
pub fn discover_local_ai_engines() -> Vec<LocalEngineStatus> {
    LocalAiEngine::all()
        .iter()
        .map(|&engine| {
            let probe = loopback_http_json(engine.probe_url(), None, 2);
            match probe {
                Ok(json) => {
                    let models = if engine == LocalAiEngine::Ollama {
                        parse_ollama_tags(&json)
                    } else {
                        parse_openai_local_models(engine, &json)
                    };
                    LocalEngineStatus {
                        engine,
                        label: engine.label().to_string(),
                        online: true,
                        base_url: engine.default_base_url().to_string(),
                        models,
                    }
                }
                Err(_) => LocalEngineStatus {
                    engine,
                    label: engine.label().to_string(),
                    online: false,
                    base_url: engine.default_base_url().to_string(),
                    models: Vec::new(),
                },
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validates_strict_loopback_urls() {
        assert!(is_loopback_http_url("http://127.0.0.1:11434/api/tags"));
        assert!(is_loopback_http_url("http://localhost:1234/v1/models"));
        assert!(!is_loopback_http_url("http://169.254.169.254/latest/meta-data"));
        assert!(!is_loopback_http_url("http://192.168.1.10:11434/api/tags"));
        assert!(!is_loopback_http_url("https://api.openai.com/v1/models"));
    }

    #[test]
    fn parses_ollama_and_lmstudio_model_lists() {
        let ollama = json!({
            "models": [
                {"name": "qwen2.5-coder:14b", "size": 9_663_676_416u64, "details": {"quantization_level": "Q4_K_M"}}
            ]
        });
        let parsed = parse_ollama_tags(&ollama);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "ollama/qwen2.5-coder:14b");
        assert_eq!(parsed[0].quant.as_deref(), Some("Q4_K_M"));
        assert_eq!(parsed[0].size_gb, Some(9.0));

        let lm = json!({"data": [{"id": "deepseek-r1-distill-qwen-14b"}]});
        let lm_parsed = parse_openai_local_models(LocalAiEngine::LmStudio, &lm);
        assert_eq!(lm_parsed.len(), 1);
        assert_eq!(lm_parsed[0].id, "lm_studio/deepseek-r1-distill-qwen-14b");
    }
}
