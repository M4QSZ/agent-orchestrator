use super::*;

pub(super) const VOCAB_ES: &[&str] = &[
    "abajo", "abrir", "abriendo", "acabar", "acelerar", "acerca", "activar", "actual",
    "actualización", "actualizaciones", "actualizador", "actualizar", "actualizando", "actualizado",
    "adelante", "además", "agente", "agentes", "agregar", "agregando", "agrupar", "ahora",
    "ajustar", "ajustando", "ajuste", "ajustes", "alguien", "alrededor", "analizar", "analizando",
    "animación", "anterior", "antes", "añadir", "aplicación", "aplicaciones", "aprovechar",
    "archivo", "archivos", "arquitectura", "arreglar", "arreglando", "arreglado", "arregles",
    "arriba", "asegurar", "auditoría", "audio", "aumentar", "aunque", "autenticación",
    "autocompletado", "automáticamente", "automático", "automática", "aviso", "avisos", "ayudar",
    "bajar", "bastante", "batería", "bloque", "bloquear", "bloques", "borrar", "botón", "botones",
    "breve", "bueno", "buscar", "buscando", "búsqueda", "caché", "calcular", "calidad", "cambiar",
    "cambiando", "cambio", "cambios", "campo", "campos", "cantidad", "cargar", "cargando",
    "carpeta", "carpetas", "caso", "causa", "centro", "cerca", "cerrar", "cerrando", "cierre",
    "clara", "claro", "clave", "claves", "cliente", "código", "color", "colores", "combinar",
    "comenzar", "comparar", "compatibilidad", "compilación", "compilar", "compilando", "compilado",
    "compile", "complejo", "completar", "completando", "completa", "completo", "componente",
    "componentes", "comportamiento", "comprender", "comprobar", "comprobando", "común", "conectar",
    "conectando", "conexión", "conexiones", "configuración", "configurar", "confirmar",
    "conseguir", "conservar", "consola", "construir", "consumo", "contexto", "continuar", "contra",
    "convertir", "copiar", "correcta", "correctamente", "correcto", "corregir", "corrigiendo",
    "corregido", "corrijas", "correr", "corriendo", "corrido", "corra", "cortar", "corto", "costo",
    "creación", "crear", "creando", "creer", "cualquier", "cuándo", "cuanto", "cuenta", "cuentas",
    "dato", "datos", "debajo", "deber", "decidir", "decir", "diciendo", "dejar", "delante",
    "demasiado", "dentro", "depuración", "depurar", "dependencia", "dependencias", "derecha",
    "desactivar", "desarrollo", "descarga", "descargar", "desconectar", "desde", "deshabilitar",
    "desinstalar", "después", "detalle", "detalles", "detener", "diagnosticar", "diferente",
    "diferentes", "directamente", "diseñar", "diseño", "dispositivo", "dispositivos", "dividir",
    "documentación", "dónde", "durante", "editar", "editando", "efecto", "ejecución", "ejecutar",
    "ejecutando", "ejecutes", "ejemplo", "ejemplos", "elegir", "elemento", "elementos", "eliminar",
    "empezar", "encima", "encontrar", "encontrando", "enlace", "enlaces", "entender", "entonces",
    "entorno", "entrada", "entrar", "entre", "enviar", "enviando", "equipo", "equipos", "error",
    "errores", "escribir", "escribiendo", "escritorio", "espaciado", "espacio", "específico",
    "esperar", "estado", "estar", "estilo", "estructura", "evaluación", "evaluar", "evitar",
    "exacta", "exacto", "experiencia", "explicación", "explicar", "explicando", "extensión",
    "extensiones", "fácilmente", "fallar", "fallando", "fallado", "fallo", "fallos", "faltar",
    "filtrar", "final", "forma", "formato", "frase", "frases", "fuente", "fuera", "funcionalidad",
    "funcionamiento", "funcionar", "funcione", "funcionando", "garantizar", "generación",
    "general", "generar", "generando", "grande", "grupo", "grupos", "guardar", "guardando",
    "gustar", "habilitar", "hacer", "haciendo", "hacia", "hasta", "herramienta", "herramientas",
    "hilo", "hilos", "historial", "icono", "iconos", "idioma", "imagen", "imágenes",
    "implementación", "implementar", "implementando", "importante", "imposible", "incluir",
    "información", "inicialización", "inicio", "instalación", "instalador", "instalar",
    "instalando", "integración", "intentar", "intentando", "interfaz", "interfaces", "investigar",
    "izquierda", "largo", "latencia", "leer", "leyendo", "lejos", "lenta", "lento", "límite",
    "límites", "limpiar", "limpiando", "limpieza", "línea", "líneas", "lista", "llegar", "llevar",
    "lograr", "lugar", "manera", "mantener", "margen", "mediante", "medir", "mejora", "mejor",
    "mejorar", "mejorando", "memoria", "mensaje", "mensajes", "menú", "meter", "mientras",
    "migración", "misma", "mismo", "modelo", "modelos", "modificar", "modificando", "modo",
    "módulo", "módulos", "momento", "mostrar", "mostrando", "motivo", "motor", "mover", "moviendo",
    "mucho", "natural", "navegación", "necesario", "necesitar", "ninguna", "ninguno", "nivel",
    "normal", "notificación", "nueva", "nuevas", "nuevo", "nuevos", "número", "nunca", "objetivo",
    "obtener", "ocultar", "opción", "opciones", "optimización", "optimizar", "optimizando",
    "orden", "ordenar", "organizar", "palabra", "palabras", "panel", "paneles", "pantalla",
    "pantallas", "parámetro", "parámetros", "parar", "parecer", "parte", "particular", "pasar",
    "pasando", "paso", "pasos", "pegar", "pendiente", "pendientes", "pensar", "pequeña",
    "pequeñas", "pequeño", "pequeños", "perfil", "perfiles", "permisos", "permitir",
    "persistencia", "peso", "pestaña", "pestañas", "planificar", "plantilla", "plantillas",
    "poder", "poner", "porque", "posible", "precio", "precisión", "predecir", "prediciendo",
    "predicción", "predictivo", "preferencias", "preferir", "pregunta", "preguntas", "preservar",
    "prevenir", "principal", "principio", "probar", "probando", "problema", "problemas", "proceso",
    "procesos", "protocolo", "proyecto", "proyectos", "prueba", "pruebas", "publicar", "puerto",
    "punto", "quedar", "querer", "quién", "quitar", "rápida", "rápido", "razón", "realmente",
    "recibir", "recibiendo", "reciente", "redacción", "reducir", "refactorización", "refactorizar",
    "registro", "registros", "regla", "reglas", "regresión", "regresiones", "reiniciar",
    "reiniciando", "rendimiento", "repositorio", "repositorios", "reproducir", "resolver",
    "resolviendo", "respuesta", "respuestas", "resultado", "resultados", "resumen", "resumir",
    "revisión", "revisar", "revisando", "revises", "ruta", "rutas", "saber", "sacar", "salir",
    "saliendo", "sección", "secciones", "según", "seguir", "siguiendo", "seguridad", "selección",
    "sencillo", "separar", "servidor", "servidores", "servir", "sesión", "sesiones", "siempre",
    "siguiente", "simple", "simplificar", "sincronización", "sistema", "sistemas", "sobre",
    "solución", "soluciones", "solucionar", "sonido", "soportar", "subir", "subiendo",
    "suficiente", "sugerencia", "sugerencias", "sugerir", "sugiriendo", "tabla", "tamaño",
    "también", "tampoco", "tardar", "tarea", "tareas", "teclado", "telemetría", "tema", "tener",
    "terminal", "terminar", "texto", "tiempo", "todavía", "tomar", "traducir", "traer",
    "transformar", "transición", "turno", "turnos", "unir", "usar", "usando", "usuario",
    "usuarios", "utilizar", "validación", "validar", "validando", "valor", "velocidad", "ventana",
    "ventanas", "verdad", "verificación", "verificar", "verificando", "verifiques", "versión",
    "versiones", "video", "visualización", "volver",
];

pub(super) const VOCAB_EN: &[&str] = &[
    "accessibility", "actually", "ahead", "algorithm", "alignment", "already", "although", "always",
    "animation", "another", "anything", "application", "architecture", "around",
    "argument", "assistant", "asynchronous", "authentication", "autocomplete", "automatic",
    "background", "battery", "because", "before", "behind", "benchmark", "better", "between",
    "branch", "branches", "breaking", "breakpoint",
    "browser", "build", "building", "caching", "callback", "cancellation", "carefully", "change",
    "changes", "check", "checking", "cleanup", "clearly", "clipboard", "command", "commit",
    "commits", "compatibility", "compilation", "compile", "compiling", "completely", "component",
    "components", "compression", "concurrency", "configuration", "connection", "console",
    "container", "context", "continue", "controller", "coverage", "currently", "database",
    "debugging", "default", "dependency", "dependencies", "deployment", "description", "desktop",
    "detection", "development", "diagnostics", "dictionary", "different", "directly", "directory",
    "disabled", "dispatch", "display", "documentation", "download", "dropdown", "duplicate",
    "easily", "editing", "efficiency", "element", "enabled", "encoding", "endpoint", "endpoints",
    "enough", "environment", "error", "errors", "especially", "evaluation", "everything",
    "exactly", "example", "exception", "execution", "experience", "explanation", "extension",
    "failing", "fallback", "faster", "feature", "features", "feedback", "file", "files",
    "filtering", "finally", "fixing", "formatting", "forward", "framework", "function",
    "functions", "functionality", "general", "generation", "getting", "handling", "hardware",
    "highlight", "history", "however", "identifier", "implementation", "implement", "implementing",
    "important", "impossible", "improvement", "improvements", "indexing", "indicator", "inference",
    "initialization", "installation", "installer", "instead", "integration", "interface",
    "interval", "investigation", "issue", "issues", "keyboard", "knowing", "language", "latency",
    "layout", "library", "lifecycle", "loading", "logging", "looking", "making", "markdown",
    "matching", "maybe", "meaning", "memory", "message", "messages", "metadata", "migration",
    "minimal", "missing", "mobile", "module", "modules", "monitor", "natural", "navigation",
    "necessary", "network", "nothing", "notification", "obviously", "optimization", "optimize",
    "optimizing", "orchestrator", "otherwise", "output", "overlay", "package", "packages",
    "packaging", "padding", "parallel", "parameter", "parsing", "particular", "password",
    "pattern", "pending", "performance", "perhaps", "permission", "permissions", "persistence",
    "phrase", "phrases", "pipeline", "platform", "platforms", "polling", "possible", "prediction",
    "predictive", "preference", "preferences", "preview", "priority", "probably", "problem",
    "process", "processes", "profile", "progress", "project", "projects", "properly", "protocol",
    "provider", "publish", "pushing", "quality", "queue", "quickly", "readability", "really",
    "recently", "recovery", "refactor", "refactoring", "reference", "regression", "regressions",
    "release", "reliability", "remember", "rendering", "repository", "request", "resolution",
    "resource", "resources", "response", "responsiveness", "restart", "result", "results",
    "review", "reviewing", "routing", "running", "runtime", "sandbox", "saving", "schedule",
    "schema", "screenshot", "script", "scripts", "scrolling", "search", "searching", "security",
    "selection", "semantic", "sentence", "sentences", "sequence", "server", "servers", "session",
    "sessions", "settings", "several", "shortcut", "shortly", "should", "sidebar", "signature",
    "similar", "simple", "simply", "skeleton", "smaller", "snapshot", "solution", "something",
    "sometimes", "somewhere", "sorting", "spacing", "specific", "stability", "staging", "startup",
    "statement", "still", "storage", "streaming", "structure", "suddenly", "suggestion",
    "suggestions", "summary", "summarize", "support", "synchronization", "synchronous",
    "telemetry", "template", "templates", "terminal", "test", "testing", "tests", "thread",
    "threading", "threads", "throttle", "through", "timeout", "timestamp", "together", "token",
    "tokens", "toolbar", "tooltip", "towards", "tracking", "transaction", "transition",
    "translation", "transport", "trigger", "trying", "typing", "understand", "understanding",
    "update", "updater", "updates", "updating", "upgrade", "upload", "usage", "user", "users",
    "usually", "validation", "variable", "variables", "verification", "verify", "verifying",
    "version", "viewport", "visibility", "warning", "warnings", "whether", "window", "windows",
    "without", "words", "workflow", "working", "workspace",
];

/// Completa la palabra parcial final (>= 3 caracteres alfabéticos) a mitad de frase usando:
/// 1) Vocabulario vivo de la última respuesta del asistente (términos del tema actual),
/// 2) Diccionario bilingüe curado (ES/EN según idioma detectado), preservando tildes.
pub fn complete_word_in_context(
    draft: &str,
    last_ai_text: &str,
    ui_prefer_spanish: bool,
    _is_non_dev_chat: bool,
) -> Option<String> {
    if draft.is_empty() || draft.ends_with(char::is_whitespace) {
        return None;
    }
    let trimmed = draft.trim_start();
    if trimmed.starts_with('/') || trimmed.starts_with('@') {
        return None;
    }
    let last_raw = draft.rsplit(char::is_whitespace).next().unwrap_or("");
    if last_raw.starts_with('/')
        || last_raw.starts_with('@')
        || last_raw.contains('/')
        || last_raw.contains('\\')
        || last_raw.contains('.')
        || last_raw.contains('_')
    {
        return None;
    }
    let clean_last = clean_word_token(last_raw);
    // Do not suggest mid-word if the user already typed trailing punctuation.
    if clean_last.is_empty() || !last_raw.ends_with(clean_last) {
        return None;
    }
    let last_chars = clean_last.chars().count();
    if last_chars < 3 || !clean_last.chars().all(char::is_alphabetic) {
        return None;
    }
    let folded_last = fold_spanish(clean_last);
    // Extraer palabras previas (`prev2`, `prev1`) preservando `¿`/`¡` iniciales para señal ES.
    let prior_words: Vec<&str> = draft[..draft.len().saturating_sub(last_raw.len())]
        .split_whitespace()
        .map(|tok| {
            let trimmed_end = tok.trim_end_matches(|c: char| !c.is_alphanumeric());
            if trimmed_end.starts_with(['¿', '¡']) {
                trimmed_end
            } else {
                clean_word_token(tok)
            }
        })
        .filter(|w| !clean_word_token(w).is_empty())
        .collect();
    let prev1 = prior_words.last().copied().unwrap_or("");
    let prev2 = if prior_words.len() >= 2 {
        Some(prior_words[prior_words.len() - 2])
    } else {
        None
    };

    let effective_es = detect_draft_prefer_spanish(trimmed, last_ai_text, ui_prefer_spanish);

    // 1. Domain words from the active conversation (bounded 6 KB sample for <0.1ms speed).
    if !last_ai_text.is_empty() {
        let sample: &str = if last_ai_text.len() <= 6_144 {
            last_ai_text
        } else {
            let mut start = last_ai_text.len() - 6_144;
            while start < last_ai_text.len() && !last_ai_text.is_char_boundary(start) {
                start += 1;
            }
            &last_ai_text[start..]
        };
        let mut counts: HashMap<String, (u32, String)> = HashMap::new();
        for tok in sample.split_whitespace() {
            let w = clean_word_token(tok);
            let w_chars = w.chars().count();
            if w_chars <= last_chars + 1
                || w_chars > 28
                || !w.chars().all(char::is_alphabetic)
            {
                continue;
            }
            if effective_es && is_likely_english_only_word(w) {
                continue;
            }
            if !effective_es && is_likely_spanish_only_word(w) {
                continue;
            }
            let fw = fold_spanish(w);
            if !fw.starts_with(&folded_last) || fw == folded_last || is_stopword(&fw) {
                continue;
            }
            let lower_display = w.to_lowercase();
            let entry = counts
                .entry(fw)
                .or_insert_with(|| (0, lower_display.clone()));
            entry.0 += 1;
            // Prefer accented spelling if encountered.
            if lower_display.chars().any(|c| !c.is_ascii()) {
                entry.1 = lower_display;
            }
        }
        if let Some((_, word)) = counts
            .into_values()
            .filter_map(|(cnt, w)| {
                let g = if prev1.is_empty() {
                    0
                } else {
                    crate::predictive::spanish_grammar_score(prev2, prev1, &w)
                };
                if g <= -90 {
                    None
                } else {
                    let score = (cnt.min(20) as i32) * 10 + g - (w.len().min(30) as i32);
                    Some((score, w))
                }
            })
            .max_by(|a, b| a.0.cmp(&b.0))
        {
            let suffix: String = word.chars().skip(last_chars).collect();
            if suffix.chars().count() >= 2 {
                return Some(suffix);
            }
        }
    }

    // 2. Curated / extended bilingual vocabulary:
    //    - ES: diccionario comprimido ~38k palabras ordenadas por frecuencia (`O(log N)` prefix lookup)
    //          + concordancia gramatical y coherencia temporal de frase (`sentence_tense_coherence`).
    //    - EN: banco curado pre-plegado en `OnceLock`.
    if effective_es {
        let mut best: Option<(i32, &str)> = None;
        for (word, rank, w_chars) in
            crate::predictive::es_lexicon::prefix_matches(&folded_last, 256)
        {
            if w_chars <= last_chars + 1 {
                continue;
            }
            let g = if prev1.is_empty() {
                0
            } else {
                crate::predictive::spanish_grammar_score(prev2, prev1, word)
            };
            if g <= -90 {
                continue;
            }
            let t = crate::predictive::sentence_tense_coherence(&prior_words, word);
            if t <= -80 {
                continue;
            }
            // Bonus por frecuencia real (top-500: +60, top-3k: +45, top-10k: +25, resto: 0..15).
            let freq_bonus: i32 = if rank < 500 {
                60
            } else if rank < 3_000 {
                45
            } else if rank < 10_000 {
                25
            } else if rank < 20_000 {
                12
            } else {
                0
            };
            let score = g * 5 + t * 3 + freq_bonus - (w_chars as i32);
            if best.is_none_or(|(b_sc, _)| score > b_sc) {
                best = Some((score, word));
            }
        }
        if let Some((_, word)) = best {
            let suffix: String = word.chars().skip(last_chars).collect();
            if suffix.chars().count() >= 2 {
                return Some(suffix);
            }
        }
        return None;
    }

    //    - EN: diccionario comprimido ~38k palabras ordenadas por frecuencia (`O(log N)` prefix lookup)
    //          + concordancia gramatical y coherencia temporal de frase (`english_sentence_tense_coherence`).
    let mut best: Option<(i32, &str)> = None;
    for (word, rank, w_chars) in
        crate::predictive::en_lexicon::prefix_matches(&folded_last, 256)
    {
        if w_chars <= last_chars + 1 {
            continue;
        }
        let g = if prev1.is_empty() {
            0
        } else {
            crate::predictive::spanish_grammar_score(prev2, prev1, word)
        };
        if g <= -90 {
            continue;
        }
        let t = crate::predictive::english_sentence_tense_coherence(&prior_words, word);
        if t <= -80 {
            continue;
        }
        let freq_bonus: i32 = if rank < 500 {
            60
        } else if rank < 3_000 {
            45
        } else if rank < 10_000 {
            25
        } else if rank < 20_000 {
            12
        } else {
            0
        };
        let dev_bonus: i32 = if VOCAB_EN.contains(&word) { 25 } else { 0 };
        let score = g * 5 + t * 3 + freq_bonus + dev_bonus - (w_chars as i32);
        if best.is_none_or(|(b_sc, _)| score > b_sc) {
            best = Some((score, word));
        }
    }
    if let Some((_, word)) = best {
        let suffix: String = word.chars().skip(last_chars).collect();
        if suffix.chars().count() >= 2 {
            return Some(suffix);
        }
    }
    None
}
