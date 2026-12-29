use std::collections::HashSet;
use std::sync::OnceLock;

use super::fold_spanish;

pub(super) struct EsDevVocabIndex {
    pub(super) set: HashSet<String>,
    pub(super) entries: Vec<(String, &'static str, usize)>,
}

pub(super) fn vocab_es_index() -> &'static EsDevVocabIndex {
    static IDX: OnceLock<EsDevVocabIndex> = OnceLock::new();
    IDX.get_or_init(|| {
        let mut set = HashSet::with_capacity(VOCAB_ES.len());
        let mut entries = Vec::with_capacity(VOCAB_ES.len());
        for &word in VOCAB_ES {
            let folded = fold_spanish(word);
            if set.insert(folded.clone()) {
                entries.push((folded, word, word.chars().count()));
            }
        }
        EsDevVocabIndex { set, entries }
    })
}

pub(super) fn vocab_en_set() -> &'static HashSet<&'static str> {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| VOCAB_EN.iter().copied().collect())
}

#[allow(dead_code)]
#[inline]
pub(super) fn is_in_vocab_es_folded(low: &str) -> bool {
    vocab_es_index().set.contains(low)
}

#[allow(dead_code)]
#[inline]
pub(super) fn is_in_vocab_en(low: &str) -> bool {
    vocab_en_set().contains(low)
}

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
    "clara", "claro", "clave", "claves", "cliente", "cockpit", "código", "color", "colores",
    "comando", "comandos", "combinar", "comenzar", "commitear", "comparar", "compatibilidad",
    "compilación", "compilar", "compilando", "compilado", "compile", "complejo", "completar",
    "completando", "completa", "completo", "componente", "componentes", "comportamiento",
    "comprender", "comprobar", "comprobando", "común", "conectar", "conectando", "conexión",
    "conexiones", "configuración", "configurar", "confirmar", "conseguir", "conservar", "consola",
    "construir", "consumo", "contexto", "continuar", "contra", "convertir", "copiar", "correcta",
    "correctamente", "correcto", "corregir", "corrigiendo", "corregido", "corrijas", "correr",
    "corriendo", "corrido", "corra", "cortar", "corto", "costo", "creación", "crear", "creando",
    "creer", "cualquier", "cuándo", "cuanto", "cuenta", "cuentas", "dato", "datos", "debajo",
    "deber", "decidir", "decir", "diciendo", "dejar", "delante", "demasiado", "dentro",
    "depuración", "depurar", "debuggear", "dependencia", "dependencias", "derecha", "desactivar",
    "desarrollo", "descarga", "descargar", "desconectar", "desde", "deshabilitar", "desinstalar",
    "desplegar", "despliegue", "después", "detalle", "detalles", "detener", "diagnosticar",
    "diccionario", "diccionarios", "diferente", "diferentes", "directamente", "directorio",
    "directorios", "diseñar", "diseño", "dispositivo", "dispositivos", "dividir", "docker",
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
    "predicción", "predicciones", "predictivo", "predictiva", "preferencias", "preferir",
    "pregunta", "preguntas", "preservar", "prevenir", "principal", "principio", "probar",
    "probando", "problema", "problemas", "proceso", "procesos", "prompt", "prompts", "protocolo",
    "proyecto", "proyectos", "prueba", "pruebas", "publicar", "puerto", "pushear", "punto",
    "quedar", "querer", "quién", "quitar", "rápida", "rápido", "razón", "realmente", "recibir",
    "recibiendo", "reciente", "redacción", "reducir", "refactorización", "refactorizar",
    "registro", "registros", "regla", "reglas", "regresión", "regresiones", "reiniciar",
    "reiniciando", "rendimiento", "repositorio", "repositorios", "reproducir", "resolver",
    "resolviendo", "respuesta", "respuestas", "resultado", "resultados", "resumen", "resumir",
    "revisión", "revisar", "revisando", "revises", "ruta", "rutas", "saber", "sacar", "salir",
    "saliendo", "sección", "secciones", "según", "seguir", "siguiendo", "seguridad", "selección",
    "sencillo", "separar", "servidor", "servidores", "servir", "sesión", "sesiones", "siempre",
    "siguiente", "simple", "simplificar", "sincronización", "sistema", "sistemas", "sobre",
    "solución", "soluciones", "solucionar", "sonido", "soportar", "subagente", "subagentes",
    "subcomando", "subcomandos", "subir", "subiendo", "suficiente", "sugerencia", "sugerencias",
    "sugerir", "sugiriendo", "tabla", "tamaño", "también", "tampoco", "tardar", "tarea", "tareas",
    "teclado", "telemetría", "tema", "tener", "terminal", "terminar", "testear", "texto", "tiempo",
    "todavía", "token", "tokens", "tomar", "traducir", "traer", "transformar", "transición",
    "turno", "turnos", "unir", "usar", "usando", "usuario", "usuarios", "utilizar", "validación",
    "validar", "validando", "valor", "velocidad", "ventana", "ventanas", "verdad", "verificación",
    "verificar", "verificando", "verifiques", "versión", "versiones", "video", "visualización",
    "volver", "worktree", "commit", "commits", "merge", "branch", "shader", "shaders", "deploy",
    "frontend", "backend", "endpoint", "endpoints", "webhook", "payload", "schema", "sidebar",
    "tooltip", "popover", "modal", "canvas", "layout", "viewport", "blender", "roblox", "luau",
    "docker", "supabase", "postgres", "sqlite", "github", "claude", "codex", "gemini", "opencode",
    "antigravity", "diccionario", "vocabulario", "compositor", "autocorrección", "bilingüe",
];

pub(super) const VOCAB_EN: &[&str] = &[
    "accessibility", "actually", "ahead", "algorithm", "alignment", "already", "although", "always",
    "animation", "another", "anything", "application", "architecture", "around", "argument",
    "assistant", "asynchronous", "authentication", "autocomplete", "automatic", "background",
    "battery", "because", "before", "behind", "benchmark", "better", "between", "branch",
    "branches", "breaking", "breakpoint", "browser", "build", "building", "caching", "callback",
    "cancellation", "carefully", "change", "changelog", "changes", "check", "checking",
    "checkpoint", "cleanup", "clearly", "clipboard", "cockpit", "command", "commands", "commit",
    "commits", "compatibility", "compilation", "compile", "compiling", "completely", "component",
    "components", "composer", "compression", "concurrency", "configuration", "connection",
    "console", "container", "context", "continue", "controller", "coverage", "currently",
    "database", "debug", "debugger", "debugging", "default", "dependency", "dependencies",
    "deployment", "description", "desktop", "detection", "development", "diagnostics",
    "dictionary", "different", "directly", "directory", "disabled", "dispatch", "display",
    "docker", "documentation", "download", "dropdown", "duplicate", "easily", "editing",
    "efficiency", "element", "enabled", "encoding", "endpoint", "endpoints", "enough",
    "environment", "error", "errors", "especially", "evaluation", "everything", "exactly",
    "example", "exception", "execution", "experience", "explanation", "extension", "failing",
    "fallback", "faster", "feature", "features", "feedback", "file", "filename", "filenames",
    "files", "filtering", "finally", "fixing", "folder", "formatting", "forward", "framework",
    "frontend", "function", "functions", "functionality", "general", "generation", "getting",
    "github", "guardrail", "handling", "hardware", "hotfix", "highlight", "history", "however",
    "identifier", "implementation", "implement", "implementing", "important", "impossible",
    "improvement", "improvements", "indexing", "indicator", "inference", "initialization",
    "installation", "installer", "instead", "integration", "interface", "interval",
    "investigation", "issue", "issues", "keyboard", "knowing", "language", "latency", "layout",
    "library", "lifecycle", "loading", "logging", "looking", "making", "markdown", "matching",
    "maybe", "meaning", "memory", "message", "messages", "metadata", "migration", "minimal",
    "missing", "mobile", "modal", "module", "modules", "monitor", "mutex", "natural", "navigation",
    "necessary", "network", "nothing", "notification", "obviously", "onboarding", "optimization",
    "optimize", "optimizing", "orchestrator", "otherwise", "output", "overlay", "package",
    "packages", "packaging", "padding", "pagination", "parallel", "parameter", "parsing",
    "particular", "password", "pattern", "payload", "pending", "performance", "perhaps",
    "permission", "permissions", "persistence", "phrase", "phrases", "pipeline", "platform",
    "platforms", "polling", "popover", "possible", "prediction", "predictive", "preference",
    "preferences", "preview", "priority", "probably", "problem", "process", "processes", "profile",
    "progress", "project", "projects", "prompt", "prompts", "properly", "protocol", "provider",
    "publish", "pushing", "quality", "queue", "quickly", "readability", "really", "recently",
    "recovery", "refactor", "refactoring", "reference", "regex", "regression", "regressions",
    "release", "reliability", "remember", "rendering", "repository", "request", "resolution",
    "resource", "resources", "response", "responsiveness", "restart", "result", "results",
    "review", "reviewing", "roadmap", "rollback", "routing", "running", "runtime", "sandbox",
    "saving", "schedule", "schema", "screenshot", "script", "scripts", "scrolling", "search",
    "searching", "security", "selection", "semantic", "sentence", "sentences", "sequence",
    "server", "servers", "session", "sessions", "settings", "several", "shortcut", "shortly",
    "should", "sidebar", "signature", "similar", "simple", "simply", "skeleton", "smaller",
    "snapshot", "solution", "something", "sometimes", "somewhere", "sorting", "spacing",
    "specific", "stability", "staging", "startup", "statement", "still", "storage", "streaming",
    "structure", "subagent", "subagents", "suddenly", "suggestion", "suggestions", "summary",
    "summarize", "support", "synchronization", "synchronous", "telemetry", "template",
    "templates", "terminal", "test", "testing", "tests", "thread", "threading", "threads",
    "throttle", "through", "timeout", "timestamp", "together", "token", "tokens", "toolbar",
    "tooltip", "towards", "tracking", "transaction", "transition", "translation", "transport",
    "trigger", "trying", "typing", "understand", "understanding", "update", "updater", "updates",
    "updating", "upgrade", "upload", "usage", "user", "users", "usually", "validation", "variable",
    "variables", "verification", "verify", "verifying", "version", "viewport", "visibility",
    "warning", "warnings", "whether", "window", "windows", "without", "words", "workflow",
    "working", "workspace", "worktree", "worktrees", "autocorrect", "bilingual", "blender",
    "canvas", "claude", "codex", "copilot", "crate", "crates", "deploy", "deploying", "diff",
    "diffs", "gemini", "luau", "merge", "merging", "opencode", "openrouter", "postgres", "rebase",
    "roblox", "shader", "shaders", "sqlite", "supabase", "typescript", "vocabulary", "webhook",
];
