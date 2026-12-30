use super::*;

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

    // 5e. Formas verbales finitas claras (condicional `-aría`, futuro `-ará`, pretérito `-ó`, imperfecto `-aba`)
    //     para que `la probaría` / `esta fallará` no sean confundidas con sustantivos femeninos `-ía`/`-a`.
    if let Some(vs) = super::tense::analyze_spanish_verb_tense_precomputed(&low, &folded) {
        let pos = match vs.tense {
            super::tense::EsTense::SubjPresent | super::tense::EsTense::SubjImperfect => {
                WordPos::VerbSubj
            }
            super::tense::EsTense::Preterite | super::tense::EsTense::Imperfect => {
                WordPos::VerbPast
            }
            super::tense::EsTense::Future | super::tense::EsTense::Conditional => {
                WordPos::VerbOther
            }
            super::tense::EsTense::Present => WordPos::VerbIndicative,
        };
        return WordMorph {
            pos,
            gender: None,
            number: None,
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

pub(super) fn lookup_lexicon_morph(folded: &str, low: &str) -> Option<WordMorph> {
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
        | "fase" | "frase" | "clase" | "parte" | "fuente" | "version" | "sesion" | "conexion" | "opcion"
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
        | "listas" | "lineas" | "claves" | "bases" | "fases" | "frases" | "clases" | "partes" | "fuentes"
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

pub(super) fn is_spanish_infinitive(folded: &str) -> bool {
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

pub(super) fn is_common_subjunctive(folded: &str, low: &str) -> bool {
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
