//! Reglas morfosintácticas ligeras para español (y Spanglish técnico), normalización de claves
//! preservando diacríticos contrastivos, filtro anti-typo y recorte de *ghost-text* a límite de cláusula.
//!
//! Diseñado para ejecutarse en `<0.05 ms` por pulsación a `$0` y `0` GPU.

use crate::autocomplete_usage::fold_spanish;

/// Límite máximo recomendado de caracteres para una sugerencia *ghost-text* (Smart Compose).
pub const MAX_GHOST_CLAUSE_CHARS: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gender {
    Masc,
    Fem,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Number {
    Sg,
    Pl,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordPos {
    Noun,
    VerbInf,
    VerbSubj,
    VerbGerund,
    VerbParticiple,
    VerbIndicative,
    VerbImperative,
    VerbPast,
    Verb3Sg,
    VerbOther,
    Adj,
    CliticOrAdv,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WordMorph {
    pub pos: WordPos,
    pub gender: Option<Gender>,
    pub number: Option<Number>,
    /// Sustantivo femenino singular con `a-`/`ha-` tónica que toma `el`/`un` en singular (`el área`, `el agua`)
    /// pero sigue siendo femenino en plural (`las áreas`).
    pub tonic_a_fem: bool,
}

/// Normaliza una palabra para usarla como clave de bigrama/trigrama preservando diacríticos
/// contrastivos del español (`está` vs `esta`, `sí` vs `si`, `más` vs `mas`, `qué` vs `que`,
/// `cómo` vs `como`, `él` vs `el`, `sé` vs `se`, `dé` vs `de`, `ñ` vs `n`).
pub fn ngram_key_spanish(raw: &str) -> String {
    let low = raw.to_lowercase();
    const CONTRASTIVE: &[&str] = &[
        "está", "están", "estás", "esté", "estén", "sí", "más", "qué", "cómo", "cuándo", "dónde",
        "quién", "quiénes", "cuál", "cuáles", "él", "tú", "mí", "sé", "dé", "té", "aún", "sólo",
    ];
    if CONTRASTIVE.contains(&low.as_str()) {
        return low;
    }
    // Preservar siempre `ñ` para no colisionar `año` / `ano`, `daño` / `dano`, `diseño`.
    low.chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            other => other,
        })
        .collect()
}

/// Analiza rasgos morfosintácticos aproximados de una palabra española o anglicismo técnico.
pub fn analyze_word_morph(raw: &str) -> WordMorph {
    let low = raw.to_lowercase();
    let folded = fold_spanish(&low);

    // 1. Clíticos, adverbios y negaciones frecuentes (válidos tras subjuntivo/determinantes).
    if matches!(
        folded.as_str(),
        "no" | "se" | "lo" | "la" | "los" | "las" | "le" | "les" | "me" | "te" | "nos" | "ya"
            | "mas" | "muy" | "bien" | "mal" | "mejor" | "peor" | "siempre" | "nunca" | "tambien"
            | "solo" | "ahora" | "antes" | "despues" | "aqui" | "ahi" | "todo" | "todos" | "todas"
    ) {
        return WordMorph {
            pos: WordPos::CliticOrAdv,
            gender: None,
            number: None,
            tonic_a_fem: false,
        };
    }

    // 2. Sustantivos femeninos con `a-`/`ha-` tónica (`el área`, `las áreas`).
    if matches!(
        folded.as_str(),
        "area" | "agua" | "arma" | "alma" | "hacha" | "aguila" | "aula"
    ) {
        return WordMorph {
            pos: WordPos::Noun,
            gender: Some(Gender::Fem),
            number: Some(Number::Sg),
            tonic_a_fem: true,
        };
    }
    if matches!(
        folded.as_str(),
        "areas" | "aguas" | "armas" | "almas" | "hachas" | "aguilas" | "aulas"
    ) {
        return WordMorph {
            pos: WordPos::Noun,
            gender: Some(Gender::Fem),
            number: Some(Number::Pl),
            tonic_a_fem: false,
        };
    }

    // 3. Diccionario compacto de excepciones ES + Spanglish técnico (género y número exactos).
    if let Some(m) = lookup_lexicon_morph(&folded, &low) {
        return m;
    }

    // 4. Verbos en infinitivo (`-ar`, `-er`, `-ir` + enclíticos `-arlo`/`-erlo`/`-irlo`/`-arse`).
    if is_spanish_infinitive(&folded) {
        return WordMorph {
            pos: WordPos::VerbInf,
            gender: None,
            number: None,
            tonic_a_fem: false,
        };
    }

    // 5. Subjuntivos frecuentes en desarrollo/conversación.
    if is_common_subjunctive(&folded, &low) {
        return WordMorph {
            pos: WordPos::VerbSubj,
            gender: None,
            number: None,
            tonic_a_fem: false,
        };
    }

    // 5b. Gerundios ES (`-ando`, `-iendo`, `-yendo`), excluyendo falsos positivos (`cuando`, `comando`).
    if crate::predictive::morphology::is_es_gerund(&low) {
        return WordMorph {
            pos: WordPos::VerbGerund,
            gender: None,
            number: None,
            tonic_a_fem: false,
        };
    }

    // 5c. Participios ES irregulares y regulares (`roto`, `hecho`, `compilado`, `resuelto`),
    //     sin romper sustantivos frecuentes tras determinante (`el estado`, `un resultado`).
    if crate::predictive::morphology::is_es_participle(&low)
        && !crate::predictive::morphology::is_es_participle_noun(&folded)
    {
        let (g, n) = if folded.ends_with("os") {
            (Some(Gender::Masc), Some(Number::Pl))
        } else if folded.ends_with("as") {
            (Some(Gender::Fem), Some(Number::Pl))
        } else if folded.ends_with('a') {
            (Some(Gender::Fem), Some(Number::Sg))
        } else if folded.ends_with('o') {
            (Some(Gender::Masc), Some(Number::Sg))
        } else {
            (None, None)
        };
        return WordMorph {
            pos: WordPos::VerbParticiple,
            gender: g,
            number: n,
            tonic_a_fem: false,
        };
    }

    // 5d. Indicativo/imperativo presente frecuente ES (`corre`, `falla`, `compila`, ...).
    if crate::predictive::morphology::is_es_indicative_or_imperative(&folded) {
        return WordMorph {
            pos: WordPos::VerbIndicative,
            gender: None,
            number: Some(Number::Sg),
            tonic_a_fem: false,
        };
    }

    // 6. Heurísticas de sufijos morfológicos de género y número.
    let len = folded.len();
    if len >= 4 {
        // Plurales femeninos claros
        if folded.ends_with("ciones")
            || folded.ends_with("siones")
            || folded.ends_with("dades")
            || folded.ends_with("tades")
            || folded.ends_with("ncias")
            || folded.ends_with("anzas")
            || folded.ends_with("umbres")
        {
            return WordMorph {
                pos: WordPos::Noun,
                gender: Some(Gender::Fem),
                number: Some(Number::Pl),
                tonic_a_fem: false,
            };
        }
        // Singulares femeninos claros
        if folded.ends_with("cion")
            || folded.ends_with("sion")
            || folded.ends_with("dad")
            || folded.ends_with("tad")
            || folded.ends_with("tud")
            || folded.ends_with("ncia")
            || folded.ends_with("anza")
            || folded.ends_with("umbre")
            || folded.ends_with("eza")
            || low.ends_with("ía")
        {
            return WordMorph {
                pos: WordPos::Noun,
                gender: Some(Gender::Fem),
                number: Some(Number::Sg),
                tonic_a_fem: false,
            };
        }
        // Plurales masculinos claros
        if folded.ends_with("mientos")
            || folded.ends_with("mentos")
            || folded.ends_with("ajes")
            || folded.ends_with("ores")
        {
            return WordMorph {
                pos: WordPos::Noun,
                gender: Some(Gender::Masc),
                number: Some(Number::Pl),
                tonic_a_fem: false,
            };
        }
        // Singulares masculinos claros
        if folded.ends_with("miento")
            || folded.ends_with("mento")
            || folded.ends_with("aje")
            || folded.ends_with("dor")
            || folded.ends_with("sor")
        {
            return WordMorph {
                pos: WordPos::Noun,
                gender: Some(Gender::Masc),
                number: Some(Number::Sg),
                tonic_a_fem: false,
            };
        }
        // Reglas generales `-os` / `-as` / `-o` / `-a` (excluyendo sustantivos griegos `-ma/-pa/-ta` masc)
        if folded.ends_with("os") {
            return WordMorph {
                pos: WordPos::Noun,
                gender: Some(Gender::Masc),
                number: Some(Number::Pl),
                tonic_a_fem: false,
            };
        }
        if folded.ends_with("as") {
            return WordMorph {
                pos: WordPos::Noun,
                gender: Some(Gender::Fem),
                number: Some(Number::Pl),
                tonic_a_fem: false,
            };
        }
        if folded.ends_with('o') {
            return WordMorph {
                pos: WordPos::Noun,
                gender: Some(Gender::Masc),
                number: Some(Number::Sg),
                tonic_a_fem: false,
            };
        }
        if folded.ends_with('a')
            && !folded.ends_with("ema")
            && !folded.ends_with("ama")
            && !folded.ends_with("oma")
        {
            return WordMorph {
                pos: WordPos::Noun,
                gender: Some(Gender::Fem),
                number: Some(Number::Sg),
                tonic_a_fem: false,
            };
        }
    }

    WordMorph {
        pos: WordPos::Unknown,
        gender: None,
        number: if folded.ends_with('s') && len >= 4 {
            Some(Number::Pl)
        } else {
            Some(Number::Sg)
        },
        tonic_a_fem: false,
    }
}

fn lookup_lexicon_morph(folded: &str, low: &str) -> Option<WordMorph> {
    let noun = |g: Gender, n: Number| {
        Some(WordMorph {
            pos: WordPos::Noun,
            gender: Some(g),
            number: Some(n),
            tonic_a_fem: false,
        })
    };
    match folded {
        // Masculinos terminados en -a / -e / consonante + anglicismos técnicos
        "sistema" | "problema" | "tema" | "programa" | "idioma" | "mapa" | "diagrama"
        | "esquema" | "clima" | "planeta" | "dia" | "panel" | "error" | "fallo" | "cambio"
        | "archivo" | "codigo" | "texto" | "modulo" | "proyecto" | "servidor" | "usuario"
        | "componente" | "mensaje" | "detalle" | "enlace" | "puente" | "indice" | "nombre"
        | "bloque" | "historial" | "teclado" | "repositorio" | "entorno" | "consumo"
        | "contexto" | "rendimiento" | "resultado" | "proceso" | "dispositivo" | "escritorio"
        | "espaciado" | "parametro" | "elemento" | "instalador" | "actualizador" | "predictivo"
        | "autocompletado" | "commit" | "branch" | "diff" | "build" | "bug" | "crash" | "test"
        | "repo" | "log" | "prompt" | "token" | "mcp" | "cli" | "sdk" | "llm" | "chat"
        | "hilo" | "turno" | "flujo" | "plan" | "motor" | "bot" | "script" | "hook"
        | "plugin" | "skill" | "workspace" | "composer" | "ghost" | "cache" => {
            noun(Gender::Masc, Number::Sg)
        }
        "sistemas" | "problemas" | "temas" | "programas" | "idiomas" | "mapas" | "diagramas"
        | "esquemas" | "dias" | "paneles" | "errores" | "fallos" | "cambios" | "archivos"
        | "modulos" | "proyectos" | "servidores" | "usuarios" | "componentes" | "mensajes"
        | "detalles" | "enlaces" | "puentes" | "indices" | "nombres" | "bloques"
        | "repositorios" | "resultados" | "procesos" | "elementos" | "parametros" | "permisos"
        | "commits" | "branches" | "diffs" | "builds" | "bugs" | "tests" | "repos" | "logs"
        | "prompts" | "tokens" | "chats" | "hilos" | "turnos" | "planes" | "scripts"
        | "hooks" | "plugins" | "skills" => noun(Gender::Masc, Number::Pl),
        // Femeninos en -o / -e / consonante / siglas técnicas
        "mano" | "foto" | "moto" | "radio" | "interfaz" | "terminal" | "red" | "web" | "app"
        | "ui" | "api" | "ia" | "pr" | "ram" | "cpu" | "gpu" | "db" | "bd" | "url" | "ruta"
        | "carpeta" | "pantalla" | "ventana" | "tabla" | "lista" | "linea" | "clave" | "base"
        | "fase" | "clase" | "parte" | "fuente" | "version" | "sesion" | "conexion" | "opcion"
        | "funcion" | "solucion" | "revision" | "extension" | "regresion" | "precision"
        | "velocidad" | "seguridad" | "calidad" | "compatibilidad" | "funcionalidad"
        | "latencia" | "memoria" | "bateria" | "auditoria" | "telemetria" | "busqueda"
        | "limpieza" | "estructura" | "arquitectura" | "herramienta" | "plantilla"
        | "sugerencia" | "respuesta" | "entrada" | "salida" | "descarga" | "consola"
        | "prueba" | "rama" | "cuota" | "regla" | "tarea" | "idea" | "imagen" => {
            noun(Gender::Fem, Number::Sg)
        }
        "manos" | "fotos" | "interfaces" | "terminales" | "redes" | "apps" | "apis" | "ias"
        | "prs" | "urls" | "rutas" | "carpetas" | "pantallas" | "ventanas" | "tablas"
        | "listas" | "lineas" | "claves" | "bases" | "fases" | "clases" | "partes" | "fuentes"
        | "versiones" | "sesiones" | "conexiones" | "opciones" | "funciones" | "soluciones"
        | "revisiones" | "extensiones" | "regresiones" | "dependencias" | "preferencias"
        | "herramientas" | "plantillas" | "sugerencias" | "respuestas" | "pruebas" | "ramas"
        | "cuotas" | "reglas" | "tareas" | "ideas" | "imagenes" | "actualizaciones" => {
            noun(Gender::Fem, Number::Pl)
        }
        // Adjetivos invariantes en género (`mejor`, `grande`, `principal`, `actual`, `local`, `libre`)
        "mejor" | "peor" | "mayor" | "menor" | "grande" | "simple" | "principal" | "actual"
        | "local" | "global" | "libre" | "real" | "total" | "final" | "inicial" | "pendiente"
        | "siguiente" | "diferente" | "posible" | "estable" | "compatible" | "disponible" => {
            Some(WordMorph {
                pos: WordPos::Adj,
                gender: Some(Gender::Both),
                number: Some(Number::Sg),
                tonic_a_fem: false,
            })
        }
        "mejores" | "peores" | "mayores" | "menores" | "grandes" | "simples" | "principales"
        | "actuales" | "locales" | "globales" | "libres" | "reales" | "totales" | "finales"
        | "pendientes" | "siguientes" | "diferentes" | "posibles" | "estables" | "compatibles"
        | "disponibles" => Some(WordMorph {
            pos: WordPos::Adj,
            gender: Some(Gender::Both),
            number: Some(Number::Pl),
            tonic_a_fem: false,
        }),
        // Verbo `está`/`están` vs demostrativo `esta`
        _ if matches!(low, "está" | "están" | "estás") => Some(WordMorph {
            pos: WordPos::VerbOther,
            gender: None,
            number: None,
            tonic_a_fem: false,
        }),
        _ => None,
    }
}

fn is_spanish_infinitive(folded: &str) -> bool {
    if folded.len() < 4 {
        return false;
    }
    // Excluir sustantivos/adverbios comunes ES y EN terminados en -ar/-er/-ir
    if matches!(
        folded,
        "lugar" | "estandar" | "docker" | "server" | "render" | "parser" | "helper" | "filter"
            | "worker" | "router" | "buffer" | "folder" | "header" | "footer" | "border"
            | "cursor" | "vector" | "editor" | "factor" | "motor" | "valor" | "color" | "error"
            | "mejor" | "peor" | "mayor" | "menor" | "sector" | "taller" | "poder" | "user"
            | "browser" | "driver" | "handler" | "logger" | "manager" | "provider" | "runner"
            | "scheduler" | "trigger" | "updater" | "installer" | "builder" | "loader" | "reader"
            | "writer" | "viewer" | "finder" | "picker" | "wrapper" | "mapper" | "planner"
            | "scanner" | "tracker" | "matcher" | "encoder" | "decoder" | "compiler" | "bundler"
            | "linker" | "linter" | "formatter" | "debugger" | "profiler" | "container"
            | "controller" | "parameter" | "character" | "developer" | "computer" | "layer"
            | "player" | "timer" | "counter" | "pointer" | "drawer" | "banner" | "slider"
            | "spinner" | "popover" | "hover" | "after" | "under" | "over" | "other" | "never"
            | "ever" | "super" | "paper" | "power" | "water" | "order" | "number" | "member"
            | "cluster" | "master" | "starter" | "adapter" | "sidebar" | "toolbar" | "menubar"
            | "navbar" | "calendar" | "linear" | "similar" | "regular" | "popular" | "grammar"
            | "clear" | "near" | "year" | "pair" | "fair" | "chair"
    ) {
        return false;
    }
    folded.ends_with("ar")
        || folded.ends_with("er")
        || folded.ends_with("ir")
        || folded.ends_with("arlo")
        || folded.ends_with("erlo")
        || folded.ends_with("irlo")
        || folded.ends_with("arla")
        || folded.ends_with("arlos")
        || folded.ends_with("arse")
        || folded.ends_with("erse")
        || folded.ends_with("irse")
}

fn is_common_subjunctive(folded: &str, low: &str) -> bool {
    matches!(
        low,
        "esté" | "estén" | "estés" | "dé" | "den" | "des"
    ) || matches!(
        folded,
        "arregles"
            | "arregle"
            | "arreglen"
            | "revises"
            | "revise"
            | "revisen"
            | "corras"
            | "corra"
            | "corran"
            | "verifiques"
            | "verifique"
            | "verifiquen"
            | "funcione"
            | "funcionen"
            | "pase"
            | "pasen"
            | "tenga"
            | "tengas"
            | "tengan"
            | "haya"
            | "hayan"
            | "haga"
            | "hagas"
            | "hagan"
            | "pueda"
            | "puedas"
            | "puedan"
            | "sea"
            | "seas"
            | "sean"
            | "quede"
            | "queden"
            | "siga"
            | "sigas"
            | "sigan"
            | "suba"
            | "subas"
            | "suban"
            | "mejore"
            | "mejores"
            | "mejoren"
            | "cambie"
            | "cambies"
            | "cambien"
            | "compile"
            | "compilen"
            | "rompa"
            | "rompan"
            | "pierda"
            | "pierdan"
            | "bloquee"
            | "aparezca"
            | "muestre"
            | "guarde"
            | "cargue"
            | "use"
            | "uses"
            | "usen"
            | "vuelva"
            | "salga"
            | "vaya"
            | "vayan"
            | "sepa"
            | "sepas"
            | "ejecutes"
            | "ejecute"
            | "agregues"
            | "agregue"
            | "añadas"
            | "anadas"
            | "optimices"
            | "actualices"
            | "elimines"
            | "corrijas"
            | "corrija"
            | "expliques"
            | "resumas"
            | "busques"
            | "crees"
            | "pruebes"
            | "pruebe"
            | "mantenga"
            | "soporte"
            | "evite"
            | "permita"
    )
}

/// Evalúa la compatibilidad gramatical española entre el contexto previo `(prev2, prev1)` y
/// la palabra candidata `candidate`.
///
/// Devuelve:
/// - `<= -100`: violación gramatical fuerte (debe descartarse).
/// - `> 0`: concordancia positiva (bonus de ranking).
/// - `0`: neutral.
/// Indica si un token comienza con puntuación de apertura exclusiva del español (`¿` o `¡`).
#[inline]
pub(crate) fn has_spanish_open_punct(tok: &str) -> bool {
    tok.trim_start().starts_with(['¿', '¡'])
}

/// Recorta únicamente signos de puntuación de apertura (`¿`, `¡`, `(`, `[`, `{`, `"`, `'`, `«`, `“`, `‘`)
/// preservando signos de cierre (`.`, `,`, `;`, `?`, `!`, `)`, `]`) para no cruzar límites de cláusula.
#[inline]
pub(crate) fn strip_opening_punct(tok: &str) -> &str {
    tok.trim_start_matches(|c: char| {
        matches!(
            c,
            '¿' | '¡' | '(' | '[' | '{' | '"' | '\'' | '«' | '“' | '‘'
        )
    })
}

pub fn spanish_grammar_score(prev2: Option<&str>, prev1: &str, candidate: &str) -> i32 {
    let has_es_open_punct =
        has_spanish_open_punct(prev1) || prev2.is_some_and(has_spanish_open_punct);
    let prev1 = strip_opening_punct(prev1.trim());
    let prev2 = prev2.map(|p| strip_opening_punct(p.trim()));
    let p1_low = prev1.to_lowercase();
    let p1_fold = fold_spanish(&p1_low);
    let cand_low = candidate.to_lowercase();
    let cand_fold = fold_spanish(&cand_low);

    if p1_fold.is_empty() || cand_fold.is_empty() {
        return 0;
    }

    // 1. Palabra duplicada consecutiva (`que que`, `de de`, `el el`).
    if p1_fold == cand_fold {
        return -200;
    }

    // 2. Contracciones y eufonía obligatorias en español.
    if (p1_fold == "a" || p1_fold == "de") && cand_fold == "el" && cand_low != "él" {
        return -200;
    }
    if p1_fold == "y"
        && (cand_fold.starts_with('i') || cand_fold.starts_with("hi"))
        && !cand_fold.starts_with("hie")
        && !cand_fold.starts_with("hia")
    {
        return -160;
    }
    if p1_fold == "o" && (cand_fold.starts_with('o') || cand_fold.starts_with("ho")) {
        return -160;
    }

    let morph = analyze_word_morph(candidate);

    // 3. Triggers de subjuntivo (`para que`, `quiero que`, `necesito que`, `antes de que`, ...).
    if p1_fold == "que"
        && let Some(p2) = prev2
    {
        let p2_fold = fold_spanish(&p2.to_lowercase());
        if matches!(
            p2_fold.as_str(),
            "para" | "quiero" | "necesito" | "espero" | "sin" | "dudo" | "ojala" | "evitar"
        ) {
            return match morph.pos {
                WordPos::VerbSubj => 50,
                WordPos::CliticOrAdv => 15,
                WordPos::VerbInf => -110,
                _ => 0,
            };
        }
    }

    // 4. Concordancia de determinantes (artículos / demostrativos / cuantificadores).
    // Nota: `está` (con tilde) es verbo, NO demostrativo femenino `esta`.
    let det_expect: Option<(Gender, Number, bool)> = match p1_low.as_str() {
        "el" | "un" | "al" | "del" => Some((Gender::Masc, Number::Sg, true)),
        "este" | "ese" | "aquel" | "ningun" | "ningún" | "algun" | "algún" | "otro" | "mucho"
        | "poco" | "todo" => Some((Gender::Masc, Number::Sg, false)),
        "la" | "una" | "esta" | "esa" | "aquella" | "otra" | "mucha" | "poca" | "toda" => {
            Some((Gender::Fem, Number::Sg, false))
        }
        "los" | "unos" | "estos" | "esos" | "aquellos" | "otros" | "muchos" | "pocos"
        | "todos" | "ambos" => Some((Gender::Masc, Number::Pl, false)),
        "las" | "unas" | "estas" | "esas" | "aquellas" | "otras" | "muchas" | "pocas"
        | "todas" | "ambas" => Some((Gender::Fem, Number::Pl, false)),
        _ => None,
    };

    if let Some((exp_g, exp_n, allows_tonic_a_fem)) = det_expect {
        if morph.pos == WordPos::VerbInf && p1_low != "al" {
            // `la actualizar` / `los compilar` es agramatical (`el compilar` es raro; `al compilar` sí vale).
            if p1_low != "el" {
                return -130;
            }
        }
        if morph.pos == WordPos::VerbSubj || morph.pos == WordPos::VerbGerund {
            return -120;
        }
        if let (Some(g), Some(n)) = (morph.gender, morph.number) {
            let num_ok = n == Number::Both || n == exp_n;
            let gen_ok = g == Gender::Both
                || g == exp_g
                || (allows_tonic_a_fem && morph.tonic_a_fem && exp_n == Number::Sg);
            if gen_ok && num_ok {
                return if morph.pos == WordPos::VerbParticiple {
                    20
                } else {
                    45
                };
            }
            if !gen_ok || !num_ok {
                return -140;
            }
        } else if let Some(n) = morph.number {
            if n != Number::Both && n != exp_n {
                return -120;
            }
        }
        return 0;
    }

    // 5. Triggers de infinitivo (`para`, `sin`, `al`, `puedes`, `quiero`, `necesito`, `hay que`, `voy a`).
    let expects_infinitive = matches!(
        p1_fold.as_str(),
        "para"
            | "sin"
            | "al"
            | "puedes"
            | "puede"
            | "puedo"
            | "podemos"
            | "quiero"
            | "quiere"
            | "necesito"
            | "necesita"
            | "debe"
            | "debes"
            | "debo"
            | "intenta"
            | "intentar"
            | "evitar"
            | "lograr"
    ) || (p1_fold == "a"
        && prev2.is_some_and(|p2| {
            matches!(
                fold_spanish(p2).as_str(),
                "voy" | "vas" | "va" | "vamos" | "vuelve" | "volver" | "empieza" | "ayuda"
            )
        }))
        || (p1_fold == "que"
            && prev2.is_some_and(|p2| {
                matches!(
                    fold_spanish(p2).as_str(),
                    "hay" | "tengo" | "tienes" | "tiene" | "tenemos"
                )
            }))
        || (p1_fold == "de"
            && prev2.is_some_and(|p2| {
                matches!(
                    fold_spanish(p2).as_str(),
                    "antes" | "despues" | "trata" | "deja" | "acaba" | "termina"
                )
            }));

    if expects_infinitive {
        return match morph.pos {
            WordPos::VerbInf => 40,
            WordPos::VerbSubj => -60,
            _ => 0,
        };
    }

    // 5b. Perífrasis progresivas ES (`está`, `están`, `estoy`, `estaba`, `sigue`, `anda`, `lleva`, `viene`).
    // Nota: `esta` (sin tilde) es demostrativo femenino y se maneja arriba en determinantes.
    let is_es_estar_prog = matches!(
        p1_low.as_str(),
        "está" | "están" | "estás" | "esté" | "estén" | "estés" | "estoy" | "estamos"
            | "estaba" | "estaban" | "estabas" | "estuve" | "estuvo"
    );
    let is_es_other_prog = matches!(
        p1_low.as_str(),
        "sigue" | "siguen" | "sigues" | "seguía" | "seguia" | "anda" | "andan" | "lleva"
            | "llevan" | "viene" | "vienen"
    );
    if is_es_estar_prog || is_es_other_prog {
        if cand_fold == "a" || morph.pos == WordPos::CliticOrAdv {
            return 0;
        }
        if morph.pos == WordPos::VerbGerund {
            return 55;
        }
        let allows_adj_participle =
            matches!(p1_low.as_str(), "está" | "están" | "estaba" | "estaban" | "estoy" | "estamos");
        if allows_adj_participle
            && (morph.pos == WordPos::VerbParticiple
                || crate::predictive::morphology::is_es_participle(&cand_low))
        {
            return 30;
        }
        if matches!(
            morph.pos,
            WordPos::VerbInf | WordPos::VerbIndicative | WordPos::VerbImperative
        ) || crate::predictive::morphology::is_es_indicative_or_imperative(&cand_fold)
        {
            return -120;
        }
    }

    // 5c. Tiempos compuestos ES (`ha`, `han`, `hemos`, `había`, `habían`, `habrá`, `habrían`, `haya`, `hayan`),
    //     más desambiguación explícita de homógrafos `has` (`has roto` vs `has broken`) y `he` (`he hecho` vs `he compiles`/`can he appear`).
    let p2_fold = prev2.map(|p2| fold_spanish(&p2.to_lowercase()));
    let p2_low_ascii = prev2.map(|p2| p2.to_ascii_lowercase());
    let prev2_is_es_he_cue = p2_fold.as_deref().is_some_and(|p2| {
        matches!(
            p2,
            "ya" | "tu" | "yo" | "no" | "que" | "te" | "lo" | "la" | "le" | "nos" | "se"
                | "nunca" | "siempre"
        )
    });
    let prev2_is_es_has_cue = prev2_is_es_he_cue || p2_fold.as_deref() == Some("me");
    let prev2_is_en_modal_or_do = p2_low_ascii.as_deref().is_some_and(|p2| {
        matches!(
            p2,
            "can" | "could" | "should" | "would" | "will" | "must"
                | "does" | "did" | "doesn't" | "doesnt" | "didn't" | "didnt"
        )
    });
    let prev2_is_en_has_cue = p2_low_ascii.as_deref().is_some_and(|p2| {
        matches!(
            p2,
            "it" | "this" | "that" | "he" | "she" | "who" | "which" | "there"
                | "already" | "just" | "still" | "never"
        )
    });
    let cand_is_es_verb_form = crate::predictive::morphology::is_es_participle(&cand_low)
        || crate::predictive::morphology::is_es_gerund(&cand_low)
        || crate::predictive::morphology::is_es_indicative_or_imperative(&cand_fold)
        || crate::predictive::morphology::is_es_known_infinitive(&cand_fold)
        || !cand_low.is_ascii();
    if p1_low == "has" && prev2_is_en_has_cue && !has_es_open_punct {
        if cand_is_es_verb_form && !crate::predictive::morphology::is_en_participle(&cand_low) {
            return -120;
        }
    }
    let is_es_haber_strict = matches!(
        p1_low.as_str(),
        "ha" | "han" | "hemos" | "había" | "habia" | "habían" | "habian"
            | "habrá" | "habra" | "habrían" | "habrian" | "haya" | "hayan"
    );
    let is_es_has_ctx = p1_low == "has"
        && !prev2_is_en_has_cue
        && (has_es_open_punct || prev2_is_es_has_cue || cand_is_es_verb_form);
    let is_es_he_ctx = p1_low == "he"
        && !prev2_is_en_modal_or_do
        && (has_es_open_punct || prev2_is_es_he_cue || cand_is_es_verb_form);
    if is_es_haber_strict || is_es_has_ctx || is_es_he_ctx {
        if matches!(cand_fold.as_str(), "de" | "que" | "no" | "ya" | "sido" | "estado" | "podido")
            || morph.pos == WordPos::CliticOrAdv
        {
            return 0;
        }
        if morph.pos == WordPos::VerbParticiple
            || crate::predictive::morphology::is_es_participle(&cand_low)
        {
            return 55;
        }
        if matches!(
            morph.pos,
            WordPos::VerbInf | WordPos::VerbGerund | WordPos::VerbIndicative | WordPos::VerbImperative
        ) || crate::predictive::morphology::is_es_indicative_or_imperative(&cand_fold)
            || crate::predictive::morphology::is_es_known_infinitive(&cand_fold)
        {
            return -120;
        }
        // En contexto explícito ES (`ya has `, `lo has `, `me has `, `¿has `, `ya he `, `ha `), jamás caer a `english_grammar_score`
        // (evita que `ya has broken` o `¿has broken` obtengan +50 por regla EN).
        let explicit_es_cue = is_es_haber_strict
            || has_es_open_punct
            || (p1_low == "has" && prev2_is_es_has_cue)
            || (p1_low == "he" && prev2_is_es_he_cue);
        if explicit_es_cue {
            if crate::predictive::morphology::is_en_participle(&cand_low) {
                return -120;
            }
            return 0;
        }
    }

    // 6. Reglas gramaticales en inglés (no colisionan con español; manejan `a`/`an` fonético,
    //    singular/plural, modales+infinitivo, gerundios/participios y concordancia sujeto-verbo).
    english_grammar_score(prev2, prev1, candidate)
}

/// Alias explícito bilingüe (ES + EN) para puntuar concordancia gramatical.
pub fn bilingual_grammar_score(prev2: Option<&str>, prev1: &str, candidate: &str) -> i32 {
    spanish_grammar_score(prev2, prev1, candidate)
}

/// Evalúa reglas gramaticales en inglés:
/// - `a` vs `an` por sonido inicial (incl. `a user`/`a URL`/`a unit` vs `an hour`/`an error`/`an API`/`an LLM`)
/// - Singular/plural tras `this`/`that`/`a`/`an`/`another`/`every` vs `these`/`those`/`many`/`several`/`both`/`few`
/// - Modales/auxiliares (`can`/`should`/`would`/`could`/`will`/`must`/`don't`/`doesn't`/`didn't`/`let's`) + verbo base
/// - Preposiciones/auxiliares de gerundio (`without`/`before`/`after`/`keep`/`avoid`/`is`/`are`) + `-ing`
/// - Concordancia sujeto-verbo (`it/this/that` vs `they/we/you/these/those`) y duplicados (`the a`, `a the`).
pub fn english_grammar_score(prev2: Option<&str>, prev1: &str, candidate: &str) -> i32 {
    let prev1 = strip_opening_punct(prev1.trim());
    let prev2 = prev2.map(|p| strip_opening_punct(p.trim()));
    let p1 = prev1.to_ascii_lowercase();
    let cand = candidate.to_ascii_lowercase();
    if p1.is_empty() || cand.is_empty() || !cand.is_ascii() {
        return 0;
    }

    // 1. Duplicados o determinantes incompatibles EN (`the a`, `a the`, `an the`, `the an`).
    if matches!(
        (p1.as_str(), cand.as_str()),
        ("the", "a" | "an") | ("a" | "an", "the") | ("to", "to") | ("of", "of")
    ) {
        return -200;
    }

    // 2. Artículo indefinido `a` vs `an` con heurística fonética real.
    let is_en_a_context = p1 == "a"
        && !prev2.is_some_and(|p2| {
            matches!(
                fold_spanish(&p2.to_lowercase()).as_str(),
                "voy" | "vas" | "va" | "vamos" | "ir" | "paso" | "frente" | "junto" | "gracias"
                    | "debido" | "sube" | "subelo" | "vuelve" | "empieza" | "ayuda" | "llega"
                    | "pasa" | "pon" | "envia" | "manda" | "agrega" | "anade" | "cambia"
            )
        })
        && !is_spanish_infinitive(&cand)
        && !matches!(
            cand.as_str(),
            "el" | "la" | "los" | "las" | "mi" | "tu" | "su" | "ver" | "git" | "main" | "partir"
                | "veces" | "traves" | "pesar" | "menos" | "nivel" | "fondo" | "mano" | "tiempo"
                | "mitad" | "todos" | "todas" | "esto" | "eso"
        );

    if p1 == "an" || is_en_a_context {
        if is_english_clear_plural(&cand) {
            return -130;
        }
        let vowel_sound = starts_with_english_vowel_sound(&cand);
        if p1 == "an" {
            return if vowel_sound { 45 } else { -140 };
        }
        if is_en_a_context && vowel_sound && is_known_english_noun_or_adj(&cand) {
            return -140;
        }
        if is_en_a_context && !vowel_sound && is_known_english_noun_or_adj(&cand) {
            return 35;
        }
    }

    // 3. Determinantes singulares vs plurales EN.
    if matches!(p1.as_str(), "this" | "that" | "another" | "every" | "each") {
        if is_english_clear_plural(&cand) {
            return -130;
        }
        if is_english_clear_singular(&cand) {
            return 35;
        }
    }
    if matches!(p1.as_str(), "these" | "those" | "many" | "several" | "both" | "few") {
        if is_english_clear_plural(&cand) {
            return 45;
        }
        if is_english_clear_singular(&cand) {
            return -130;
        }
    }

    // 4. Modales/auxiliares EN -> verbo base (rechaza `-ing` y 3ª persona `-s`).
    if matches!(
        p1.as_str(),
        "can"
            | "could"
            | "should"
            | "would"
            | "will"
            | "must"
            | "don't"
            | "dont"
            | "doesn't"
            | "doesnt"
            | "didn't"
            | "didnt"
            | "let's"
            | "lets"
    ) {
        if is_english_base_verb(&cand) {
            return 40;
        }
        if crate::predictive::morphology::is_en_gerund(&cand) {
            return -130;
        }
        if is_english_third_person_verb(&cand)
            || crate::predictive::morphology::is_en_third_person_s(&cand)
        {
            return -130;
        }
    }

    // 4b. Infinitivo EN tras `to` (`have to compile`, rechaza `have to compiles` / `have to compiling`).
    if p1 == "to"
        && prev2.is_some_and(|p2| {
            matches!(
                p2.to_ascii_lowercase().as_str(),
                "have" | "has" | "had" | "want" | "wants" | "need" | "needs" | "try" | "trying"
                    | "able" | "going" | "used" | "how" | "ready" | "way"
            )
        })
    {
        if is_english_base_verb(&cand)
            || crate::predictive::morphology::is_en_unambiguous_base_verb(&cand)
        {
            return 35;
        }
        if is_english_third_person_verb(&cand)
            || crate::predictive::morphology::is_en_third_person_s(&cand)
            || crate::predictive::morphology::is_en_gerund(&cand)
        {
            return -110;
        }
    }

    // 5. Preposiciones de gerundio (`without`, `before`, `after`, `keep`, `avoid`, `stop`, `finish`).
    if matches!(
        p1.as_str(),
        "without" | "before" | "after" | "keep" | "avoid" | "stop" | "finish"
    ) {
        if crate::predictive::morphology::is_en_gerund(&cand) {
            return 38;
        }
        if is_english_third_person_verb(&cand)
            || crate::predictive::morphology::is_en_third_person_s(&cand)
        {
            return -110;
        }
    }

    // 5b. Adverbios aspectuales EN (`still`, `currently`) admiten `-ing`, base y 3ª sg (`it still fails`, `currently runs`).
    if matches!(p1.as_str(), "still" | "currently") {
        if crate::predictive::morphology::is_en_gerund(&cand) {
            return 50;
        }
        if is_english_third_person_verb(&cand)
            || crate::predictive::morphology::is_en_third_person_s(&cand)
            || is_english_base_verb(&cand)
        {
            return 20;
        }
        return 0;
    }

    // 5b2. Auxiliares progresivos / pasivos EN (`is`, `are`, `am`, `was`, `were`, `been`).
    if matches!(
        p1.as_str(),
        "is" | "are" | "am" | "was" | "were" | "been"
    ) {
        if crate::predictive::morphology::is_en_gerund(&cand) {
            return 50;
        }
        // Verbos base cuya forma coincide con el participio (`run`, `read`, `put`, `set`, `cut`, `hit`, `become`)
        // se tratan como verbo base agramatical tras `is`/`are`/`was`/`were` (en `has`/`have` sí son participios válidos).
        if crate::predictive::morphology::is_en_participle(&cand)
            && !matches!(cand.as_str(), "run" | "read" | "put" | "set" | "cut" | "hit" | "become")
        {
            return 30;
        }
        if crate::predictive::morphology::is_en_valid_after_be(&cand) {
            return 0;
        }
        if is_english_base_verb(&cand)
            || crate::predictive::morphology::is_en_unambiguous_base_verb(&cand)
            || is_english_third_person_verb(&cand)
            || crate::predictive::morphology::is_en_third_person_s(&cand)
            || crate::predictive::morphology::EN_VERBS
                .iter()
                .any(|v| v.base == cand && v.base != v.participle)
        {
            return -130;
        }
    }

    // 5c. Auxiliares perfectivos EN (`has`, `have`, `had`, `got`, `gets`), con excepción `have to` / `has to` / `had to`
    //     y sin bloquear sustantivos posesivos homógrafos (`has tests`, `have changes`, `has better`).
    if matches!(p1.as_str(), "has" | "have" | "had" | "got" | "gets") {
        if cand == "to" && matches!(p1.as_str(), "has" | "have" | "had") {
            return 20;
        }
        if crate::predictive::morphology::is_en_participle(&cand) {
            return 50;
        }
        if matches!(
            cand.as_str(),
            "break" | "write" | "go" | "begin" | "choose" | "drive" | "eat" | "fall"
                | "forget" | "grow" | "know" | "see" | "speak" | "take" | "throw" | "do"
                | "be" | "fail" | "build" | "compile" | "send" | "make" | "find" | "give"
                | "keep" | "leave"
        ) {
            return -120;
        }
    }

    // 6. Concordancia sujeto-verbo básica + 3ª persona singular `-s` EN.
    let p2_low = prev2.map(|s| s.to_ascii_lowercase()).unwrap_or_default();
    let prev2_is_modal_or_do = matches!(
        p2_low.as_str(),
        "can"
            | "could"
            | "should"
            | "would"
            | "will"
            | "must"
            | "does"
            | "did"
            | "doesn't"
            | "doesnt"
            | "didn't"
            | "didnt"
    );
    if matches!(p1.as_str(), "it" | "this" | "that" | "he" | "she") {
        if matches!(cand.as_str(), "are" | "were" | "have" | "do") {
            return -120;
        }
        if prev2_is_modal_or_do {
            // Inversión modal/auxiliar (`can it compile` ok; `can it compiles` / `does it failing` bloqueados).
            if is_english_third_person_verb(&cand)
                || crate::predictive::morphology::is_en_third_person_s(&cand)
                || crate::predictive::morphology::is_en_gerund(&cand)
            {
                return -120;
            }
            if is_english_base_verb(&cand)
                || crate::predictive::morphology::is_en_unambiguous_base_verb(&cand)
            {
                return 40;
            }
        } else {
            if is_english_third_person_verb(&cand)
                || crate::predictive::morphology::is_en_third_person_s(&cand)
            {
                return 40;
            }
            if matches!(p1.as_str(), "it" | "he" | "she")
                && crate::predictive::morphology::is_en_unambiguous_base_verb(&cand)
            {
                return -90;
            }
        }
    }
    if matches!(p1.as_str(), "they" | "we" | "you" | "these" | "those")
        && matches!(cand.as_str(), "is" | "was" | "has" | "does")
    {
        return -120;
    }

    0
}

fn starts_with_english_vowel_sound(w: &str) -> bool {
    // Excepciones con sonido consonántico `/juː/` o `/w/` -> `a user`, `a URL`, `a unit`, `a one`
    if w.starts_with("user")
        || w.starts_with("unit")
        || w.starts_with("uniq")
        || w.starts_with("unif")
        || w.starts_with("util")
        || w.starts_with("univ")
        || w.starts_with("url")
        || w.starts_with("ui")
        || w.starts_with("use")
        || w == "one"
        || w.starts_with("once")
    {
        return false;
    }
    // Excepciones con `h` muda o siglas que suenan con vocal (`an hour`, `an LLM`, `an API`, `an HTML`, `an SQL`, `an MCP`, `an SDK`, `an IDE`)
    if matches!(
        w,
        "hour"
            | "hours"
            | "honest"
            | "honor"
            | "honour"
            | "html"
            | "http"
            | "https"
            | "sql"
            | "llm"
            | "mcp"
            | "sdk"
            | "ide"
            | "env"
            | "ssh"
            | "ssl"
            | "xml"
            | "npm"
            | "r15"
            | "ota"
    ) {
        return true;
    }
    matches!(w.as_bytes().first(), Some(b'a' | b'e' | b'i' | b'o' | b'u'))
}

fn is_english_clear_plural(w: &str) -> bool {
    if w.len() < 4 || !w.ends_with('s') {
        return false;
    }
    // Excluir sustantivos/palabras singulares terminadas en `-s` (`process`, `status`, `this`, `class`, `focus`, `progress`, `windows`, `settings`, `analysis`)
    if w.ends_with("ss")
        || w.ends_with("us")
        || w.ends_with("is")
        || matches!(
            w,
            "this" | "yes" | "was" | "has" | "does" | "windows" | "macos" | "linux" | "always"
                | "less" | "plus" | "thus"
        )
    {
        return false;
    }
    matches!(
        w,
        "files"
            | "changes"
            | "errors"
            | "tests"
            | "updates"
            | "issues"
            | "warnings"
            | "branches"
            | "commits"
            | "components"
            | "dependencies"
            | "endpoints"
            | "features"
            | "functions"
            | "improvements"
            | "messages"
            | "modules"
            | "packages"
            | "permissions"
            | "platforms"
            | "preferences"
            | "processes"
            | "projects"
            | "regressions"
            | "resources"
            | "results"
            | "scripts"
            | "servers"
            | "sessions"
            | "suggestions"
            | "templates"
            | "threads"
            | "tokens"
            | "users"
            | "variables"
            | "bugs"
            | "logs"
            | "repos"
            | "skills"
    ) || w.ends_with("ies")
        || w.ends_with("tions")
        || w.ends_with("ments")
        || w.ends_with("ings")
}

fn is_english_clear_singular(w: &str) -> bool {
    matches!(
        w,
        "file"
            | "change"
            | "error"
            | "test"
            | "update"
            | "issue"
            | "warning"
            | "branch"
            | "commit"
            | "component"
            | "dependency"
            | "endpoint"
            | "feature"
            | "function"
            | "improvement"
            | "message"
            | "module"
            | "package"
            | "permission"
            | "platform"
            | "preference"
            | "process"
            | "project"
            | "regression"
            | "resource"
            | "result"
            | "script"
            | "server"
            | "session"
            | "suggestion"
            | "template"
            | "thread"
            | "token"
            | "user"
            | "variable"
            | "bug"
            | "log"
            | "repo"
            | "skill"
            | "app"
            | "api"
            | "option"
            | "item"
            | "event"
            | "element"
            | "exception"
            | "example"
            | "extension"
            | "index"
            | "input"
            | "output"
            | "window"
            | "screen"
            | "panel"
            | "button"
            | "layout"
            | "build"
            | "diff"
            | "patch"
            | "prompt"
            | "workspace"
            | "problem"
            | "solution"
            | "system"
            | "version"
            | "release"
    )
}

fn is_known_english_noun_or_adj(w: &str) -> bool {
    is_english_clear_singular(w)
        || matches!(
            w,
            "async"
                | "auto"
                | "automatic"
                | "empty"
                | "exact"
                | "extra"
                | "internal"
                | "invalid"
                | "open"
                | "old"
                | "other"
                | "unified"
                | "unique"
                | "unit"
                | "url"
                | "ui"
                | "new"
                | "clean"
                | "fast"
                | "full"
                | "good"
                | "quick"
                | "real"
                | "short"
                | "simple"
                | "small"
                | "local"
                | "global"
                | "hour"
                | "honest"
                | "html"
                | "sql"
                | "llm"
                | "mcp"
                | "sdk"
                | "ide"
                | "env"
        )
}

fn is_english_base_verb(w: &str) -> bool {
    matches!(
        w,
        "add"
            | "apply"
            | "audit"
            | "avoid"
            | "break"
            | "build"
            | "check"
            | "clean"
            | "commit"
            | "compile"
            | "continue"
            | "create"
            | "debug"
            | "delete"
            | "deploy"
            | "explain"
            | "fail"
            | "find"
            | "fix"
            | "get"
            | "handle"
            | "help"
            | "implement"
            | "improve"
            | "install"
            | "keep"
            | "list"
            | "load"
            | "make"
            | "merge"
            | "open"
            | "optimize"
            | "parse"
            | "patch"
            | "print"
            | "publish"
            | "pull"
            | "push"
            | "read"
            | "refactor"
            | "remove"
            | "render"
            | "reset"
            | "restart"
            | "revert"
            | "review"
            | "run"
            | "save"
            | "search"
            | "send"
            | "set"
            | "show"
            | "skip"
            | "start"
            | "stop"
            | "summarize"
            | "support"
            | "sync"
            | "test"
            | "update"
            | "upgrade"
            | "upload"
            | "use"
            | "validate"
            | "verify"
            | "work"
            | "write"
    )
}

fn is_english_third_person_verb(w: &str) -> bool {
    matches!(
        w,
        "adds"
            | "applies"
            | "breaks"
            | "builds"
            | "checks"
            | "compiles"
            | "continues"
            | "creates"
            | "deletes"
            | "explains"
            | "fails"
            | "finds"
            | "fixes"
            | "gets"
            | "handles"
            | "helps"
            | "implements"
            | "improves"
            | "keeps"
            | "loads"
            | "makes"
            | "merges"
            | "opens"
            | "optimizes"
            | "parses"
            | "pushes"
            | "reads"
            | "refactors"
            | "removes"
            | "renders"
            | "restarts"
            | "reviews"
            | "runs"
            | "saves"
            | "searches"
            | "sends"
            | "shows"
            | "starts"
            | "stops"
            | "supports"
            | "updates"
            | "uses"
            | "verifies"
            | "works"
            | "writes"
    )
}

/// Detecta palabras con alta probabilidad de ser errores tipográficos (`mejorarrlo`, `sifue`, `hazta`,
/// `necesto`, `errror`) para no contaminar bigramas ni `bigram_display` cuando `count < 4`.
pub fn is_likely_typo(word: &str, count: u32) -> bool {
    if count >= 4 {
        return false;
    }
    let trimmed = word.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() < 4 || !chars.iter().all(|c| c.is_alphabetic()) {
        return false;
    }
    // 1. Tres letras iguales consecutivas (`errror`, `holaaa`, `siiigue`) casi nunca existen en ES/EN.
    for w in chars.windows(3) {
        if w[0].eq_ignore_ascii_case(&w[1]) && w[1].eq_ignore_ascii_case(&w[2]) {
            return true;
        }
    }
    let folded = fold_spanish(trimmed);
    // 2. Doble `rr` seguida de consonante (`mejorarrlo`) o doble `ll` seguida de consonante.
    if folded.contains("rrl") || folded.contains("rrm") || folded.contains("rrs") {
        return true;
    }
    // 3. Lista de palabras frecuentes ES + EN para detectar typos a distancia 1 sin falsos positivos.
    const KNOWN_COMMON_WORDS: &[&str] = &[
        // Español
        "hasta", "sigue", "necesito", "quiero", "puedes", "revisa", "arregla", "mejora",
        "mejorar", "mejorarlo", "cambios", "archivo", "archivos", "codigo", "sistema", "texto",
        "prediccion", "predictivo", "proyecto", "problema", "problemas", "error", "errores",
        "funciona", "funcione", "pantalla", "ventana", "memoria", "rendimiento", "velocidad",
        "precision", "actualizacion", "compila", "verifica", "ejecuta", "prueba", "pruebas",
        "tambien", "despues", "antes", "ahora", "cuando", "donde", "porque", "siempre", "nunca",
        "entonces", "todavia", "mientras", "cualquier", "siguiente", "pendiente", "terminar",
        "continuar", "explicar", "analizar", "optimizar", "refactorizar", "dispositivos",
        // Inglés
        "should", "would", "could", "please", "without", "before", "after", "between", "through",
        "because", "already", "always", "never", "instead", "another", "together", "change",
        "changes", "update", "updates", "updating", "build", "building", "check", "checking",
        "verify", "verifying", "compile", "compiling", "warning", "warnings", "function",
        "functions", "component", "components", "performance", "memory", "predict", "predictive",
        "keyboard", "terminal", "window", "windows", "screen", "branch", "branches", "commit",
        "commits", "review", "reviewing", "refactor", "refactoring", "optimize", "optimizing",
        "implement", "implementing", "explain", "search", "searching", "debug", "debugging",
        "remove", "delete", "create", "install", "config", "server", "servers", "client",
        "thread", "threads", "message", "messages", "project", "projects", "folder", "module",
        "modules", "system", "broken", "breaking", "failing", "working", "running", "testing",
        "loading", "saving", "pushing", "receive", "improvement", "improvements", "suggestion",
        "suggestions", "template", "templates", "feature", "features", "variable", "variables",
        "endpoint", "endpoints", "package", "packages", "script", "scripts", "issue", "issues",
    ];
    if KNOWN_COMMON_WORDS.contains(&folded.as_str()) {
        return false;
    }
    // Si es una inflexión/palabra técnica válida conocida (ES o EN), nunca marcar como typo.
    if lookup_lexicon_morph(&folded, &trimmed.to_lowercase()).is_some()
        || is_spanish_infinitive(&folded)
        || is_common_subjunctive(&folded, &trimmed.to_lowercase())
        || is_english_base_verb(&folded)
        || is_english_third_person_verb(&folded)
        || is_english_clear_singular(&folded)
        || is_english_clear_plural(&folded)
        || is_known_english_noun_or_adj(&folded)
    {
        return false;
    }
    // Distancia de edición 1 contra palabras frecuentes (>= 5 chars) => probable typo.
    if folded.len() >= 5 {
        for &target in KNOWN_COMMON_WORDS {
            if target.len() < 5 {
                continue;
            }
            if is_edit_distance_one(&folded, target) {
                // Evitar falsos positivos de plural/género/conjugación regular (`cambio`/`cambios`, `nuevo`/`nueva`, `fixed`/`fixes`).
                let same_stem_plural = (folded.len() == target.len() + 1
                    && folded.starts_with(target)
                    && matches!(folded.as_bytes().last(), Some(b's' | b'd')))
                    || (target.len() == folded.len() + 1
                        && target.starts_with(&folded)
                        && matches!(target.as_bytes().last(), Some(b's' | b'd')));
                let same_stem_gender = folded.len() == target.len()
                    && folded[..folded.len() - 1] == target[..target.len() - 1]
                    && matches!(
                        (folded.as_bytes().last(), target.as_bytes().last()),
                        (Some(b'a'), Some(b'o'))
                            | (Some(b'o'), Some(b'a'))
                            | (Some(b'a'), Some(b'e'))
                            | (Some(b'e'), Some(b'a'))
                            | (Some(b's'), Some(b'd'))
                            | (Some(b'd'), Some(b's'))
                    );
                if !same_stem_plural && !same_stem_gender {
                    return true;
                }
            }
        }
    }
    false
}

fn is_edit_distance_one(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let la = ab.len();
    let lb = bb.len();
    if la.abs_diff(lb) > 1 {
        return false;
    }
    if la == lb {
        let mut diffs: Vec<usize> = Vec::with_capacity(2);
        for i in 0..la {
            if ab[i] != bb[i] {
                diffs.push(i);
                if diffs.len() > 2 {
                    return false;
                }
            }
        }
        return match diffs.as_slice() {
            [_] => true,
            [i, j] if *j == *i + 1 && ab[*i] == bb[*j] && ab[*j] == bb[*i] => true,
            _ => false,
        };
    }
    let (short, long) = if la < lb { (ab, bb) } else { (bb, ab) };
    let (mut i, mut j, mut skipped) = (0usize, 0usize, false);
    while i < short.len() && j < long.len() {
        if short[i] == long[j] {
            i += 1;
            j += 1;
        } else if skipped {
            return false;
        } else {
            skipped = true;
            j += 1;
        }
    }
    true
}

/// Recorta un sufijo *ghost-text* excesivamente largo a un límite natural de cláusula (Smart Compose)
/// para evitar sugerencias de párrafo completo que distraen al usuario.
pub fn truncate_ghost_to_clause(suffix: &str, max_chars: usize) -> String {
    let total_chars = suffix.chars().count();
    if total_chars <= max_chars || max_chars < 16 {
        return suffix.to_string();
    }
    // 1. Buscar puntuación de cierre de cláusula dentro de [18..=max_chars].
    let mut best_punct_byte: Option<usize> = None;
    let mut last_space_byte: Option<usize> = None;
    for (ci, (bi, ch)) in suffix.char_indices().enumerate() {
        if ci > max_chars {
            break;
        }
        if ci >= 18 && matches!(ch, ',' | '.' | ';' | '?' | '!') {
            // No cortar dentro de un nombre de archivo (`foo.rs`)
            let next_is_ws = suffix[bi + ch.len_utf8()..]
                .chars()
                .next()
                .is_none_or(char::is_whitespace);
            if next_is_ws {
                best_punct_byte = Some(bi + ch.len_utf8());
            }
        }
        if ch.is_whitespace() && ci >= 14 {
            last_space_byte = Some(bi);
        }
    }
    let cut_byte = best_punct_byte.or(last_space_byte).unwrap_or(suffix.len());
    let mut out = suffix[..cut_byte].trim_end().to_string();

    // 2. Evitar dejar una preposición/artículo/conjunción colgando al final del ghost-text.
    const DANGLING_END: &[&str] = &[
        "de", "del", "en", "el", "la", "los", "las", "un", "una", "unos", "unas", "a", "al",
        "con", "por", "para", "sin", "y", "o", "e", "u", "que", "pero", "si", "the", "of", "to",
        "in", "and", "for", "with", "on", "at", "from", "by", "or",
    ];
    for _ in 0..2 {
        let Some(last_sp) = out.rfind(char::is_whitespace) else {
            break;
        };
        let sp_len = out[last_sp..]
            .chars()
            .next()
            .map(char::len_utf8)
            .unwrap_or(1);
        let last_word = fold_spanish(
            out[last_sp + sp_len..].trim_matches(|c: char| !c.is_alphanumeric()),
        );
        if DANGLING_END.contains(&last_word.as_str()) && last_sp >= 12 {
            out.truncate(last_sp);
            out = out.trim_end().to_string();
        } else {
            break;
        }
    }
    out
}

/// Extrae sub-cláusulas cortas reutilizables (`12..=72 chars`, `2..=10 palabras`) de un prompt largo
/// para que las frases largas de un solo uso no desperdicien capacidad ni oculten hábitos cortos.
pub fn extract_reusable_clauses(clean_phrase: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in clean_phrase.split(|c: char| matches!(c, ',' | ';' | '?' | '!' | '\n')) {
        let trimmed = part.trim().trim_matches('.');
        let chars = trimmed.chars().count();
        let words = trimmed.split_whitespace().count();
        if (12..=72).contains(&chars) && (2..=10).contains(&words) {
            out.push(trimmed.to_string());
        }
    }
    out.truncate(3);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_contrastive_spanish_diacritics_and_enie() {
        assert_eq!(ngram_key_spanish("está"), "está");
        assert_eq!(ngram_key_spanish("esta"), "esta");
        assert_ne!(ngram_key_spanish("está"), ngram_key_spanish("esta"));
        assert_eq!(ngram_key_spanish("año"), "año");
        assert_eq!(ngram_key_spanish("diseño"), "diseño");
        assert_eq!(ngram_key_spanish("actualización"), "actualizacion");
    }

    #[test]
    fn enforces_spanish_gender_number_and_mood_agreement() {
        // Género y número
        assert!(spanish_grammar_score(None, "el", "archivo") > 0);
        assert!(spanish_grammar_score(None, "el", "actualización") <= -100);
        assert!(spanish_grammar_score(None, "la", "actualización") > 0);
        assert!(spanish_grammar_score(None, "la", "archivo") <= -100);
        assert!(spanish_grammar_score(None, "las", "actualizaciones") > 0);
        assert!(spanish_grammar_score(None, "las", "archivo") <= -100);
        assert!(spanish_grammar_score(None, "el", "sistema") > 0);
        assert!(spanish_grammar_score(None, "el", "área") > 0);
        assert!(spanish_grammar_score(None, "las", "áreas") > 0);
        // Spanglish técnico
        assert!(spanish_grammar_score(None, "el", "commit") > 0);
        assert!(spanish_grammar_score(None, "la", "UI") > 0);
        // Infinitivo y subjuntivo
        assert!(spanish_grammar_score(None, "para", "actualizar") > 0);
        assert!(spanish_grammar_score(Some("para"), "que", "funcione") > 0);
        assert!(spanish_grammar_score(Some("para"), "que", "funcionar") <= -100);
        // Contracciones y eufonía
        assert!(spanish_grammar_score(None, "a", "el") <= -100);
        assert!(spanish_grammar_score(None, "de", "el") <= -100);
        assert!(spanish_grammar_score(None, "y", "instalar") <= -100);
        assert!(spanish_grammar_score(None, "o", "optimizar") <= -100);
        assert!(spanish_grammar_score(None, "de", "de") <= -100);
        // `está` (verbo) no aplica restricción de género femenino de `esta`
        assert_eq!(spanish_grammar_score(None, "está", "mejor"), 0);
    }

    #[test]
    fn detects_common_spanish_typos_without_false_positives() {
        assert!(is_likely_typo("mejorarrlo", 1));
        assert!(is_likely_typo("sifue", 1));
        assert!(is_likely_typo("hazta", 2));
        assert!(is_likely_typo("necesto", 1));
        assert!(is_likely_typo("errror", 1));
        assert!(!is_likely_typo("mejorarlo", 1));
        assert!(!is_likely_typo("sigue", 1));
        assert!(!is_likely_typo("hasta", 1));
        assert!(!is_likely_typo("cambios", 1));
        assert!(!is_likely_typo("actualizaciones", 1));
        // Palabras usadas >= 4 veces se respetan como vocabulario personal/jerga
        assert!(!is_likely_typo("hazta", 4));
    }

    #[test]
    fn truncates_long_ghost_text_at_clause_boundary_without_dangling_words() {
        let long = " el rendimiento y la precisión del motor predictivo, pero además revisa todos los archivos de la carpeta";
        let cut = truncate_ghost_to_clause(long, 58);
        assert!(cut.chars().count() <= 58, "got: {cut:?}");
        assert!(!cut.ends_with(" de"), "dangling prep: {cut:?}");
        assert!(!cut.ends_with(" del"), "dangling prep: {cut:?}");
    }

    #[test]
    fn enforces_english_articles_plural_modals_gerunds_and_typos() {
        // Phonetic `a` vs `an`
        assert!(english_grammar_score(None, "an", "error") > 0);
        assert!(english_grammar_score(None, "an", "hour") > 0);
        assert!(english_grammar_score(None, "an", "api") > 0);
        assert!(english_grammar_score(None, "an", "llm") > 0);
        assert!(english_grammar_score(None, "an", "file") <= -100);
        assert!(english_grammar_score(None, "an", "user") <= -100);
        assert!(english_grammar_score(None, "an", "url") <= -100);
        assert!(english_grammar_score(None, "a", "user") > 0);
        assert!(english_grammar_score(None, "a", "url") > 0);
        assert!(english_grammar_score(None, "a", "error") <= -100);
        // Spanish `voy a actualizar` must NOT be rejected by English `a` rule
        assert!(spanish_grammar_score(Some("voy"), "a", "actualizar") > 0);

        // Singular / plural determiners
        assert!(english_grammar_score(None, "this", "file") > 0);
        assert!(english_grammar_score(None, "this", "files") <= -100);
        assert!(english_grammar_score(None, "these", "files") > 0);
        assert!(english_grammar_score(None, "these", "file") <= -100);

        // Modals + base verb vs invalid `-ing` / 3rd person `-s`
        assert!(english_grammar_score(None, "can", "optimize") > 0);
        assert!(english_grammar_score(None, "can", "optimizing") <= -100);
        assert!(english_grammar_score(None, "doesn't", "works") <= -100);

        // Gerund after prepositions
        assert!(english_grammar_score(None, "without", "breaking") > 0);
        assert!(english_grammar_score(None, "before", "pushing") > 0);

        // Subject-verb agreement
        assert!(english_grammar_score(None, "they", "is") <= -100);
        assert!(english_grammar_score(None, "it", "are") <= -100);

        // English typos
        assert!(is_likely_typo("performace", 1));
        assert!(is_likely_typo("improvment", 1));
        assert!(is_likely_typo("erorr", 1));
        assert!(!is_likely_typo("performance", 1));
        assert!(!is_likely_typo("improvements", 1));
    }

    #[test]
    fn enforces_spanish_and_english_verb_conjugation_rules() {
        // ES gerundios y bloqueo de infinitivo/indicativo tras progresivos
        assert!(spanish_grammar_score(None, "está", "corriendo") > 0);
        assert!(spanish_grammar_score(None, "sigue", "fallando") > 0);
        assert!(spanish_grammar_score(None, "estaba", "compilando") > 0);
        assert!(spanish_grammar_score(None, "están", "construyendo") > 0);
        assert!(spanish_grammar_score(None, "está", "corre") <= -100);
        assert!(spanish_grammar_score(None, "sigue", "fallar") <= -100);
        // Participio adjetival tras está/están/estaba NO se bloquea
        assert!(spanish_grammar_score(None, "está", "roto") >= 0);
        assert!(spanish_grammar_score(None, "está", "hecho") >= 0);
        assert!(spanish_grammar_score(None, "están", "guardados") >= 0);
        // `esta` (sin tilde) sigue pidiendo femenino singular, no gerundio
        assert!(spanish_grammar_score(None, "esta", "pantalla") > 0);
        // Sustantivos en -ado NO se rompen tras determinante
        assert!(spanish_grammar_score(None, "el", "estado") > 0);
        assert!(spanish_grammar_score(None, "un", "resultado") > 0);
        // Tiempos compuestos ES
        assert!(spanish_grammar_score(None, "ha", "roto") > 0);
        assert!(spanish_grammar_score(None, "he", "hecho") > 0);
        assert!(spanish_grammar_score(None, "hemos", "resuelto") > 0);
        assert!(spanish_grammar_score(None, "ha", "correr") <= -100);
        assert!(spanish_grammar_score(None, "he", "corriendo") <= -100);
        assert_eq!(spanish_grammar_score(None, "ha", "de"), 0);

        // EN progresivo, voz pasiva y perfectivo
        assert!(english_grammar_score(None, "is", "running") > 0);
        assert!(english_grammar_score(None, "are", "building") > 0);
        assert!(english_grammar_score(None, "is", "using") > 0);
        assert!(english_grammar_score(None, "is", "run") <= -100);
        assert!(english_grammar_score(None, "is", "runs") <= -100);
        assert!(english_grammar_score(None, "is", "broken") >= 0);
        assert!(english_grammar_score(None, "was", "fixed") >= 0);
        assert!(english_grammar_score(None, "are", "built") >= 0);
        assert!(english_grammar_score(None, "is", "ready") >= 0);
        assert!(english_grammar_score(None, "is", "open") >= 0);
        assert!(english_grammar_score(None, "has", "broken") > 0);
        assert!(english_grammar_score(None, "have", "written") > 0);
        assert!(english_grammar_score(None, "has", "break") <= -100);
        assert!(english_grammar_score(None, "have", "to") > 0);
        // 3ª persona singular EN
        assert!(english_grammar_score(None, "it", "compiles") > 0);
        assert!(english_grammar_score(None, "it", "compile") < 0);
        assert!(english_grammar_score(Some("can"), "it", "compile") >= 0);
        assert!(english_grammar_score(Some("can"), "it", "compiles") <= -100);
        assert!(english_grammar_score(None, "can", "doing") <= -100);
        assert!(english_grammar_score(None, "is", "crash") <= -100);
        assert!(english_grammar_score(Some("it"), "still", "fails") > 0);
        assert!(english_grammar_score(Some("have"), "to", "compile") > 0);
        assert!(english_grammar_score(Some("have"), "to", "compiles") <= -100);
        assert!(bilingual_grammar_score(None, "has", "tests") >= 0);
        assert!(bilingual_grammar_score(None, "has", "better") >= 0);
        assert!(spanish_grammar_score(None, "está", "añade") <= -100);
        assert!(spanish_grammar_score(None, "está", "diseña") <= -100);
        assert!(spanish_grammar_score(None, "esta", "fallando") <= -100);
        assert!(spanish_grammar_score(None, "la", "corriendo") <= -100);
        assert!(spanish_grammar_score(None, "esté", "corre") <= -100);
        assert!(spanish_grammar_score(None, "ha", "dado") > 0);
        assert!(english_grammar_score(None, "this", "file") > 0);
    }
}
