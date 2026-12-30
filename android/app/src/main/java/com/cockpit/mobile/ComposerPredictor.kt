// cockpit-size: Self-contained Android mobile predictor keeping static bilingual verb/phrase tables cohesive in one object.
package com.cockpit.mobile

internal enum class SuggestionKind { SLASH, FILE, COMPLETION, FOLLOW_UP }

internal data class ComposerSuggestion(
    val label: String,
    val replacement: String,
    val kind: SuggestionKind,
)

/**
 * Zero-dependency bilingual (English + Spanish) predictive composer engine (`<0.3ms`, `$0`).
 * Never auto-sends: selecting a suggestion always fills the editable composer.
 */
internal object ComposerPredictor {
    private data class EsVerb(val inf: String, val ger: String, val part: String, val subj: String, val ind: String)
    private data class EnVerb(val base: String, val ing: String, val part: String, val s3: String)

    private val esVerbs = listOf(
        EsVerb("abrir", "abriendo", "abierto", "abra", "abre"),
        EsVerb("actualizar", "actualizando", "actualizado", "actualice", "actualiza"),
        EsVerb("agregar", "agregando", "agregado", "agregue", "agrega"),
        EsVerb("analizar", "analizando", "analizado", "analice", "analiza"),
        EsVerb("añadir", "añadiendo", "añadido", "añada", "añade"),
        EsVerb("aplicar", "aplicando", "aplicado", "aplique", "aplica"),
        EsVerb("arreglar", "arreglando", "arreglado", "arregle", "arregla"),
        EsVerb("buscar", "buscando", "buscado", "busque", "busca"),
        EsVerb("cambiar", "cambiando", "cambiado", "cambie", "cambia"),
        EsVerb("cargar", "cargando", "cargado", "cargue", "carga"),
        EsVerb("cerrar", "cerrando", "cerrado", "cierre", "cierra"),
        EsVerb("compilar", "compilando", "compilado", "compile", "compila"),
        EsVerb("comprobar", "comprobando", "comprobado", "compruebe", "comprueba"),
        EsVerb("conectar", "conectando", "conectado", "conecte", "conecta"),
        EsVerb("construir", "construyendo", "construido", "construya", "construye"),
        EsVerb("corregir", "corrigiendo", "corregido", "corrija", "corrige"),
        EsVerb("correr", "corriendo", "corrido", "corra", "corre"),
        EsVerb("crear", "creando", "creado", "cree", "crea"),
        EsVerb("decir", "diciendo", "dicho", "diga", "dice"),
        EsVerb("detener", "deteniendo", "detenido", "detenga", "detiene"),
        EsVerb("devolver", "devolviendo", "devuelto", "devuelva", "devuelve"),
        EsVerb("ejecutar", "ejecutando", "ejecutado", "ejecute", "ejecuta"),
        EsVerb("eliminar", "eliminando", "eliminado", "elimine", "elimina"),
        EsVerb("enviar", "enviando", "enviado", "envíe", "envía"),
        EsVerb("escribir", "escribiendo", "escrito", "escriba", "escribe"),
        EsVerb("explicar", "explicando", "explicado", "explique", "explica"),
        EsVerb("fallar", "fallando", "fallado", "falle", "falla"),
        EsVerb("funcionar", "funcionando", "funcionado", "funcione", "funciona"),
        EsVerb("guardar", "guardando", "guardado", "guarde", "guarda"),
        EsVerb("hacer", "haciendo", "hecho", "haga", "hace"),
        EsVerb("implementar", "implementando", "implementado", "implemente", "implementa"),
        EsVerb("instalar", "instalando", "instalado", "instale", "instala"),
        EsVerb("leer", "leyendo", "leído", "lea", "lee"),
        EsVerb("limpiar", "limpiando", "limpiado", "limpie", "limpia"),
        EsVerb("mejorar", "mejorando", "mejorado", "mejore", "mejora"),
        EsVerb("mostrar", "mostrando", "mostrado", "muestre", "muestra"),
        EsVerb("optimizar", "optimizando", "optimizado", "optimice", "optimiza"),
        EsVerb("pasar", "pasando", "pasado", "pase", "pasa"),
        EsVerb("poner", "poniendo", "puesto", "ponga", "pone"),
        EsVerb("probar", "probando", "probado", "pruebe", "prueba"),
        EsVerb("refactorizar", "refactorizando", "refactorizado", "refactorice", "refactoriza"),
        EsVerb("reiniciar", "reiniciando", "reiniciado", "reinicie", "reinicia"),
        EsVerb("renderizar", "renderizando", "renderizado", "renderice", "renderiza"),
        EsVerb("resolver", "resolviendo", "resuelto", "resuelva", "resuelve"),
        EsVerb("resumir", "resumiendo", "resumido", "resuma", "resume"),
        EsVerb("revisar", "revisando", "revisado", "revise", "revisa"),
        EsVerb("romper", "rompiendo", "roto", "rompa", "rompe"),
        EsVerb("seguir", "siguiendo", "seguido", "siga", "sigue"),
        EsVerb("subir", "subiendo", "subido", "suba", "sube"),
        EsVerb("usar", "usando", "usado", "use", "usa"),
        EsVerb("validar", "validando", "validado", "valide", "valida"),
        EsVerb("ver", "viendo", "visto", "vea", "ve"),
        EsVerb("verificar", "verificando", "verificado", "verifique", "verifica"),
        EsVerb("volver", "volviendo", "vuelto", "vuelva", "vuelve"),
    )

    private val enVerbs = listOf(
        EnVerb("add", "adding", "added", "adds"),
        EnVerb("apply", "applying", "applied", "applies"),
        EnVerb("break", "breaking", "broken", "breaks"),
        EnVerb("build", "building", "built", "builds"),
        EnVerb("check", "checking", "checked", "checks"),
        EnVerb("clean", "cleaning", "cleaned", "cleans"),
        EnVerb("close", "closing", "closed", "closes"),
        EnVerb("commit", "committing", "committed", "commits"),
        EnVerb("compile", "compiling", "compiled", "compiles"),
        EnVerb("connect", "connecting", "connected", "connects"),
        EnVerb("create", "creating", "created", "creates"),
        EnVerb("debug", "debugging", "debugged", "debugs"),
        EnVerb("delete", "deleting", "deleted", "deletes"),
        EnVerb("deploy", "deploying", "deployed", "deploys"),
        EnVerb("do", "doing", "done", "does"),
        EnVerb("explain", "explaining", "explained", "explains"),
        EnVerb("fail", "failing", "failed", "fails"),
        EnVerb("find", "finding", "found", "finds"),
        EnVerb("fix", "fixing", "fixed", "fixes"),
        EnVerb("get", "getting", "got", "gets"),
        EnVerb("give", "giving", "given", "gives"),
        EnVerb("go", "going", "gone", "goes"),
        EnVerb("have", "having", "had", "has"),
        EnVerb("keep", "keeping", "kept", "keeps"),
        EnVerb("load", "loading", "loaded", "loads"),
        EnVerb("make", "making", "made", "makes"),
        EnVerb("merge", "merging", "merged", "merges"),
        EnVerb("open", "opening", "opened", "opens"),
        EnVerb("optimize", "optimizing", "optimized", "optimizes"),
        EnVerb("parse", "parsing", "parsed", "parses"),
        EnVerb("pass", "passing", "passed", "passes"),
        EnVerb("print", "printing", "printed", "prints"),
        EnVerb("push", "pushing", "pushed", "pushes"),
        EnVerb("read", "reading", "read", "reads"),
        EnVerb("refactor", "refactoring", "refactored", "refactors"),
        EnVerb("remove", "removing", "removed", "removes"),
        EnVerb("render", "rendering", "rendered", "renders"),
        EnVerb("restart", "restarting", "restarted", "restarts"),
        EnVerb("return", "returning", "returned", "returns"),
        EnVerb("revert", "reverting", "reverted", "reverts"),
        EnVerb("review", "reviewing", "reviewed", "reviews"),
        EnVerb("run", "running", "run", "runs"),
        EnVerb("save", "saving", "saved", "saves"),
        EnVerb("search", "searching", "searched", "searches"),
        EnVerb("see", "seeing", "seen", "sees"),
        EnVerb("send", "sending", "sent", "sends"),
        EnVerb("show", "showing", "shown", "shows"),
        EnVerb("start", "starting", "started", "starts"),
        EnVerb("stop", "stopping", "stopped", "stops"),
        EnVerb("take", "taking", "taken", "takes"),
        EnVerb("test", "testing", "tested", "tests"),
        EnVerb("update", "updating", "updated", "updates"),
        EnVerb("use", "using", "used", "uses"),
        EnVerb("verify", "verifying", "verified", "verifies"),
        EnVerb("work", "working", "worked", "works"),
        EnVerb("write", "writing", "written", "writes"),
    )

    private val esProgAux = setOf("está", "están", "estás", "esté", "estén", "estés", "estoy", "estamos", "estaba", "estaban", "sigue", "siguen", "anda", "lleva")
    private val esPartAux = setOf("ha", "han", "hemos", "había", "habían", "haya")
    private val esHasPrev2 = setOf("ya", "tu", "yo", "no", "que", "me", "te", "lo", "la", "le", "nos", "se", "nunca", "siempre")
    private val esHePrev2 = setOf("ya", "tu", "yo", "no", "que", "te", "lo", "la", "le", "nos", "se", "nunca", "siempre")
    private val enHasPrev2 = setOf("it", "he", "she", "this", "that", "which", "who", "there", "already", "just", "still", "never")
    private val enHePrev2 = setOf("if", "when", "what", "that", "and", "but", "so", "because", "while", "where", "then", "now", "maybe")
    private val enToPrev2 = setOf("have", "has", "had", "want", "wants", "need", "needs", "try", "trying", "able", "going", "used", "how", "fail", "fails", "failed", "way", "time", "ready", "hard", "easy")
    private val esInfAux = setOf("para", "sin", "al", "puedes", "puede", "puedo", "quiero", "necesito", "debes", "debe")
    private val enBeAux = setOf("is", "are", "am", "was", "were", "been")
    private val enProgAux = setOf("is", "are", "am", "was", "were", "been", "still", "currently", "without", "before", "after", "keep", "avoid")
    private val enPartAux = setOf("has", "have", "had", "got", "gets")
    private val enModalAux = setOf("can", "could", "should", "would", "will", "must", "does", "did", "don't", "dont", "doesn't", "doesnt", "didn't", "didnt")
    private val en3SgSubj = setOf("it", "he", "she")
    private val enValidAfterBe = setOf("open", "clean", "fast", "clear", "ready", "fine", "free", "empty", "null", "true", "false", "ok", "good", "bad", "valid", "invalid", "live", "done", "broken", "fixed", "built", "enabled", "disabled")
    private val enBaseBlockedAfterBe = setOf("run", "read", "put", "set", "cut", "hit", "go", "write", "break", "compile", "fail", "build", "take", "give", "do", "be")
    private val enBaseBlockedAfterHave = setOf("break", "write", "go", "begin", "choose", "drive", "fall", "forget", "grow", "know", "see", "speak", "take", "throw", "do", "be", "fail", "build", "compile", "send", "make", "find", "give", "keep", "leave")

    private fun hasSpanishOpenPunct(tok: String): Boolean {
        val t = tok.trimStart()
        return t.startsWith('¿') || t.startsWith('¡')
    }

    private fun stripOpeningPunct(tok: String): String =
        tok.trimStart('¿', '¡', '(', '[', '{', '"', '\'', '«', '“', '‘')

    private fun inflectPartialWord(prev2: String?, prev1: String, partial: String, english: Boolean): String? {
        if (partial.length < 2 || !partial.all { it.isLetter() }) return null
        val hasEsOpen = hasSpanishOpenPunct(prev1) || (prev2 != null && hasSpanishOpenPunct(prev2))
        val p1 = stripOpeningPunct(prev1).lowercase()
        val p1f = foldDiacritics(p1)
        val p2Clean = prev2?.let { stripOpeningPunct(it).lowercase() }
        val p2f = p2Clean?.let { foldDiacritics(it) }
        val pf = foldDiacritics(partial.lowercase())

        val primary: List<String> = when {
            p1 == "he" -> when {
                p2Clean in enModalAux -> return null
                hasEsOpen || p2f in esHePrev2 -> esVerbs.map { it.part }
                p2Clean in enHePrev2 -> enVerbs.map { it.s3 }
                english -> enVerbs.map { it.s3 }
                else -> esVerbs.map { it.part }
            }
            p1 == "has" -> when {
                p2Clean in enHasPrev2 -> enVerbs.map { it.part }
                hasEsOpen || p2f in esHasPrev2 -> esVerbs.map { it.part }
                english -> enVerbs.map { it.part }
                else -> esVerbs.map { it.part }
            }
            p1 == "to" && (english || p2Clean in enToPrev2) -> enVerbs.map { it.base }
            p1 in esProgAux -> esVerbs.map { it.ger }
            p1 in esPartAux -> esVerbs.map { it.part }
            p1f == "que" && p2f in setOf("para", "quiero", "necesito", "espero", "sin") -> esVerbs.map { it.subj }
            p1f in esInfAux || (p1f == "a" && p2f in setOf("voy", "vas", "va", "vamos")) -> esVerbs.map { it.inf }
            p1 in enProgAux -> enVerbs.map { it.ing }
            p1 in enPartAux -> enVerbs.map { it.part }
            p1 in enModalAux -> enVerbs.map { it.base }
            p1 in en3SgSubj && p2Clean !in enModalAux -> enVerbs.map { it.s3 }
            else -> emptyList()
        }
        val direct = primary
            .filter { foldDiacritics(it.lowercase()).startsWith(pf) && it.length > partial.length }
            .minByOrNull { it.length }
        if (direct != null) return direct
        if (p1 in setOf("está", "están", "estaba", "estaban")) {
            return esVerbs.map { it.part }
                .filter { foldDiacritics(it.lowercase()).startsWith(pf) && it.length > partial.length }
                .minByOrNull { it.length }
        }
        if (p1 in enBeAux) {
            return enVerbs.map { it.part }
                .filter { foldDiacritics(it.lowercase()).startsWith(pf) && it.length > partial.length }
                .minByOrNull { it.length }
        }
        return null
    }

    private fun passesMobileGrammar(prev2: String?, prev1: String?, candidate: String, english: Boolean): Boolean {
        val p1Raw = prev1 ?: return true
        val hasEsOpen = hasSpanishOpenPunct(p1Raw) || (prev2 != null && hasSpanishOpenPunct(prev2))
        val p1 = stripOpeningPunct(p1Raw).lowercase()
        val p2Clean = prev2?.let { stripOpeningPunct(it).lowercase() }
        val p2f = p2Clean?.let { foldDiacritics(it) }
        val c = candidate.lowercase()
        val cf = foldDiacritics(c)
        if (p1 in esProgAux) {
            if (esVerbs.any { foldDiacritics(it.inf) == cf || foldDiacritics(it.ind) == cf }) return false
        }
        val isEsHas = p1 == "has" && (hasEsOpen || p2f in esHasPrev2 || (!english && p2Clean !in enHasPrev2))
        val isEsHe = p1 == "he" && p2Clean !in enModalAux && (hasEsOpen || p2f in esHePrev2 || (!english && p2Clean !in enHePrev2))
        if (p1 in esPartAux || isEsHas || isEsHe) {
            if (esVerbs.any { foldDiacritics(it.inf) == cf || foldDiacritics(it.ger) == cf || foldDiacritics(it.ind) == cf }) return false
            val explicitEsPrev2 = (p1 == "has" && p2f in esHasPrev2) || (p1 == "he" && p2f in esHePrev2)
            if ((p1 in esPartAux || hasEsOpen || explicitEsPrev2) && enVerbs.any { it.part == c && it.part != it.base }) return false
        }
        if (p1 in enBeAux) {
            if (c in enValidAfterBe) return true
            if (c in enBaseBlockedAfterBe) return false
            if (enVerbs.any { (it.base == c && it.base != it.part) || it.s3 == c }) return false
        }
        if (p1 in enPartAux && !isEsHas && c != "to") {
            if (c in enBaseBlockedAfterHave) return false
        }
        if (p1 in enModalAux) {
            if (enVerbs.any { it.ing == c || it.s3 == c }) return false
        }
        if (p1 in en3SgSubj && !isEsHe) {
            if (p2Clean in enModalAux) {
                if (enVerbs.any { it.ing == c || it.s3 == c }) return false
            } else {
                if (c in enBaseBlockedAfterHave || c in enBaseBlockedAfterBe) return false
                if (c !in enValidAfterBe && enVerbs.any { it.base == c && it.base != it.part }) return false
            }
        }
        return true
    }

    private val backtickTokenRegex = Regex("""`([A-Za-z0-9_./:-]{3,64})`""")
    private val whitespaceRegex = Regex("\\s+")

    private val esCues = setOf(
        "revisa", "explica", "corrige", "arregla", "agrega", "anade", "actualiza",
        "elimina", "quita", "busca", "muestra", "crea", "haz", "corre", "ejecuta",
        "compila", "verifica", "comprueba", "optimiza", "refactoriza", "resume",
        "continua", "aplica", "revierte", "analiza", "mejora", "cambia", "ayudame",
        "puedes", "quiero", "dame", "dime", "por", "para", "con", "sin", "como",
        "donde", "cuando", "cual", "esto", "esta", "estos", "los", "las", "del",
        "una", "uno", "que", "archivo", "archivos", "cambios", "pruebas", "fallo",
        "problema", "codigo", "paso", "si", "necesito", "mejores", "sistema",
        "prediccion", "texto", "tambien", "sube", "subelo", "arreglalo", "avisas",
        "listo", "ahora", "antes", "despues", "porque", "hacer", "rendimiento",
        "ya", "tu", "yo", "lo", "la", "te", "le", "nos", "ha", "han", "hemos", "sigue",
        "hola", "gracias", "perfecto", "claro", "genial", "oye", "soy", "era", "son", "porfa",
    )

    private val enCues = setOf(
        "fix", "review", "explain", "add", "update", "remove", "delete", "check",
        "refactor", "optimize", "search", "find", "show", "create", "make", "please",
        "can", "could", "would", "should", "what", "why", "how", "where", "when", "which",
        "the", "this", "that", "these", "those", "with", "without", "for", "from", "into",
        "about", "help", "write", "summarize", "continue", "file", "files", "changes",
        "step", "yes", "hi", "hello", "thanks", "sorry", "don't", "doesn't", "didn't",
        "isn't", "aren't", "wasn't", "weren't", "it", "she", "is", "are", "am", "was",
        "were", "been", "have", "had", "still", "already", "just", "never", "tell", "let",
        "can't", "won't", "it's", "i'm", "let's", "we're", "you're", "that's", "there's",
        "you", "your", "our",
    )

    private data class SlashEntry(
        val enCmd: String,
        val esCmd: String,
        val aliases: List<String>,
        val enPrompt: String,
        val esPrompt: String,
    )

    private val slashCatalog = listOf(
        SlashEntry("/diff", "/diff", listOf("diff", "cambios"), "Review the current diff and flag any risks.", "Revisa el diff actual y señala posibles riesgos."),
        SlashEntry("/test", "/test", listOf("test", "tests", "pruebas"), "Run the relevant tests and summarize any failures.", "Ejecuta los tests relevantes y resume los fallos."),
        SlashEntry("/fix", "/fix", listOf("fix", "arreglar", "corregir"), "Fix the issue with minimal changes and verify.", "Corrige el fallo con cambios mínimos y verifica."),
        SlashEntry("/plan", "/plan", listOf("plan", "pasos"), "Propose a concise step-by-step plan before editing.", "Propón un plan breve paso a paso antes de editar."),
        SlashEntry("/explain", "/explain", listOf("explain", "explicar"), "Explain this concisely with key files and lines.", "Explícalo brevemente con archivos y líneas clave."),
        SlashEntry("/summary", "/resumen", listOf("summary", "resumen"), "Summarize progress, changed files, and next steps.", "Resume el progreso, archivos cambiados y próximos pasos."),
        SlashEntry("/compact", "/breve", listOf("compact", "breve", "conciso"), "Answer briefly: direct solution first, no fluff.", "Responde breve: solución directa primero, sin relleno."),
        SlashEntry("/optimize", "/optimizar", listOf("optimize", "optimizar", "perf"), "Audit performance, memory, and battery bottlenecks.", "Audita rendimiento, memoria y cuellos de botella."),
    )

    private val phrasesEn = listOf(
        "fix the error and run the tests",
        "review the changes and run the tests",
        "explain how this works step by step",
        "run the tests and report any failures",
        "summarize the changes and next steps",
        "optimize performance and memory usage",
        "add unit tests for this change",
        "refactor this to make it cleaner",
        "create a step-by-step plan before editing",
        "check for regressions across the project",
        "can you review this and suggest improvements",
        "please fix the failing tests and verify",
        "continue with the next pending step",
        "show the diff of the modified files",
        "commit and push these changes",
        "help me debug why this is failing",
        "make sure all tests pass without warnings",
        "i need you to fix this and run the tests",
        "let me know when it's ready",
    )

    private val phrasesEs = listOf(
        "revisa los cambios y corre los tests",
        "corrige el error y vuelve a verificar",
        "arregla el fallo y vuelve a compilar",
        "explica cómo funciona esto paso a paso",
        "ejecuta los tests y resume los fallos",
        "resume los cambios y los próximos pasos",
        "optimiza el rendimiento y consumo de memoria",
        "agrega pruebas unitarias para este cambio",
        "refactoriza esto para hacerlo más limpio",
        "crea un plan paso a paso antes de editar",
        "verifica que no haya regresiones",
        "continúa con el siguiente paso pendiente",
        "muestra el diff de los archivos modificados",
        "haz commit y push de estos cambios",
        "ayúdame a depurar por qué falla esto",
        "necesito que mejores el rendimiento y la precisión",
        "quiero que arregles esto y subas la actualización",
        "arréglalo y súbelo a git",
        "me avisas cuando esté listo",
    )

    private val midClauseEs = listOf(
        "necesito que" to "revises y arregles esto",
        "quiero que" to "arregles esto y lo verifiques",
        "arreglalo y" to "súbelo a git",
        "me avisas cuando" to "esté listo",
        "sin romper" to "compatibilidad ni tests existentes",
        "para que" to "funcione más rápido y consuma menos",
        "paso a" to "paso",
        "antes de" to "hacer commit y push",
        "asegurate de" to "que pasen todos los tests",
        "sistema de" to "predicción de texto",
        "consumo de" to "RAM, CPU y batería",
        "y verifica" to "que pasen todos los tests",
        "y sube" to "los cambios a main",
    )

    private val midClauseEn = listOf(
        "i need you to" to "fix this and run the tests",
        "make sure" to "all tests pass without warnings",
        "without breaking" to "existing behavior or tests",
        "so that" to "it works cleanly across all platforms",
        "let me know when" to "it's ready",
        "step by" to "step",
        "before" to "committing and pushing",
        "and verify" to "that everything passes",
        "and push" to "the changes to main",
        "and run" to "the unit tests",
    )

    private val filePreps = setOf(
        "en", "revisa", "edita", "arregla", "corrige", "archivo",
        "in", "review", "edit", "fix", "check", "file",
    )

    fun foldDiacritics(input: String): String {
        val sb = StringBuilder(input.length)
        for (ch in input.lowercase()) {
            sb.append(
                when (ch) {
                    'á', 'à', 'ä', 'â' -> 'a'
                    'é', 'è', 'ë', 'ê' -> 'e'
                    'í', 'ì', 'ï', 'î' -> 'i'
                    'ó', 'ò', 'ö', 'ô' -> 'o'
                    'ú', 'ù', 'ü', 'û' -> 'u'
                    'ñ' -> 'n'
                    else -> ch
                },
            )
        }
        return sb.toString()
    }

    fun detectEnglish(draft: String, lastAssistantText: String?, uiEnglish: Boolean): Boolean {
        val trimmed = draft.trim()
        if (trimmed.isNotEmpty()) {
            if (trimmed.any { it in "¿¡ñÑáéíóúÁÉÍÓÚ" }) return false
            var es = 0
            var en = 0
            val tokens = trimmed.split(whitespaceRegex).take(12)
            for (raw in tokens) {
                val tok = foldDiacritics(raw.trim('.', ',', ';', ':', '!', '?', '(', ')', '"', '`'))
                if (tok.length < 2) continue
                if (tok in esCues) es += 2
                if (tok in enCues) en += 2
            }
            if (es == en && tokens.isNotEmpty()) {
                val last = foldDiacritics(tokens.last().trim('.', ',', ';', ':', '!', '?', '(', ')', '"', '`'))
                if (last.length >= 3) {
                    val esMatch = esCues.any { it.startsWith(last) }
                    val enMatch = enCues.any { it.startsWith(last) }
                    if (esMatch && !enMatch) es += 1 else if (enMatch && !esMatch) en += 1
                }
            }
            if (es != en) return en > es
        }
        val ai = lastAssistantText?.take(1_200)?.lowercase().orEmpty()
        if (ai.isNotEmpty()) {
            val aiEs = '¿' in ai || " los " in ai || " para " in ai || " cambios" in ai
            val aiEn = " the " in ai || " changes " in ai || " would you " in ai
            if (aiEs != aiEn) return aiEn
        }
        return uiEnglish
    }

    fun suggest(
        draft: String,
        lastAssistantText: String?,
        lastTurnHasError: Boolean,
        recentFiles: List<String>,
        recentUserPrompts: List<String>,
        isRunning: Boolean,
        hasReplyChoices: Boolean,
        uiEnglish: Boolean,
    ): List<ComposerSuggestion> {
        val english = detectEnglish(draft, lastAssistantText, uiEnglish)
        val currentLine = draft.substringAfterLast('\n')
        val trimmedLine = currentLine.trimStart()
        val trailingToken = currentLine.substringAfterLast(' ', currentLine)

        // Mode A: `/` bilingual slash expansions
        if (trailingToken.startsWith("/") && !trailingToken.drop(1).contains('/')) {
            val q = foldDiacritics(trailingToken.drop(1))
            val prefix = draft.dropLast(trailingToken.length)
            return slashCatalog
                .filter { e -> q.isEmpty() || e.aliases.any { it.startsWith(q) } }
                .take(4)
                .map { e ->
                    val label = if (english) e.enCmd else e.esCmd
                    val prompt = if (english) e.enPrompt else e.esPrompt
                    ComposerSuggestion(label, prefix + prompt, SuggestionKind.SLASH)
                }
        }

        // Mode B: `@` file autocomplete from thread modified_files + backticks in last reply
        if (trailingToken.startsWith("@")) {
            val q = trailingToken.drop(1).lowercase()
            val prefix = draft.dropLast(trailingToken.length)
            val candidates = linkedSetOf<String>()
            for (f in recentFiles) {
                val clean = f.replace('\\', '/').trim()
                if (clean.isNotEmpty()) candidates.add(clean)
            }
            if (!lastAssistantText.isNullOrBlank()) {
                for (m in backtickTokenRegex.findAll(lastAssistantText.take(6_000))) {
                    val tok = m.groupValues[1]
                    if ('/' in tok || '.' in tok) candidates.add(tok)
                    if (candidates.size >= 32) break
                }
            }
            return candidates
                .filter { p ->
                    val low = p.lowercase()
                    val base = low.substringAfterLast('/')
                    q.isEmpty() || base.startsWith(q) || low.contains(q)
                }
                .sortedBy { p ->
                    val base = p.substringAfterLast('/').lowercase()
                    if (q.isNotEmpty() && base.startsWith(q)) 0 else 1
                }
                .take(4)
                .map { path ->
                    val label = "@" + path.substringAfterLast('/')
                    ComposerSuggestion(label, "$prefix@$path ", SuggestionKind.FILE)
                }
        }

        // Mode C: Bilingual prefix/phrase, mid-clause, file-preposition & word completion
        if (trimmedLine.length >= 2) {
            val out = mutableListOf<ComposerSuggestion>()
            val seen = mutableSetOf<String>()
            val foldedDraft = foldDiacritics(trimmedLine)
            val prefixBeforeLine = draft.dropLast(currentLine.length)
            val endsWithSpace = currentLine.endsWith(' ') || currentLine.endsWith('\t')

            // 0. Trailing file-preposition recent-file injection ("arregla en " / "fix in ")
            if (endsWithSpace && recentFiles.isNotEmpty()) {
                val prevTok = foldDiacritics(trimmedLine.trimEnd().substringAfterLast(' '))
                if (prevTok in filePreps) {
                    val draftLow = trimmedLine.lowercase()
                    for (f in recentFiles) {
                        val base = f.replace('\\', '/').substringAfterLast('/')
                        if (base.length >= 3 && base.lowercase() !in draftLow && seen.add(base.lowercase())) {
                            out.add(ComposerSuggestion(base, "$draft$base ", SuggestionKind.FILE))
                            if (out.size >= 2) break
                        }
                    }
                }
            }

            // 1. Trailing code identifier / file token from last assistant turn (>= 3 chars)
            if (trailingToken.length >= 3 && !lastAssistantText.isNullOrBlank()) {
                val tokLow = trailingToken.lowercase()
                val basePrefix = draft.dropLast(trailingToken.length)
                for (m in backtickTokenRegex.findAll(lastAssistantText.take(6_000))) {
                    val sym = m.groupValues[1]
                    if (sym.length > trailingToken.length && sym.lowercase().startsWith(tokLow) && seen.add(sym.lowercase())) {
                        out.add(ComposerSuggestion(sym, "$basePrefix$sym ", SuggestionKind.COMPLETION))
                        if (out.size >= 2) break
                    }
                }
            }

            // 1b. Contextual ES/EN verb inflection ("está corr" -> "corriendo", "is run" -> "running")
            if (!endsWithSpace && trailingToken.length >= 2) {
                val beforeTok = trimmedLine.dropLast(trailingToken.length).trimEnd()
                val prevToks = if (beforeTok.isEmpty()) emptyList() else beforeTok.split(whitespaceRegex)
                val p1 = prevToks.lastOrNull()
                val p2 = if (prevToks.size >= 2) prevToks[prevToks.size - 2] else null
                if (p1 != null) {
                    val inflected = inflectPartialWord(p2, p1, trailingToken, english)
                    if (inflected != null && seen.add(foldDiacritics(inflected))) {
                        val basePrefix = draft.dropLast(trailingToken.length)
                        out.add(ComposerSuggestion(inflected, "$basePrefix$inflected ", SuggestionKind.COMPLETION))
                        if (out.size >= 4) return out
                    }
                }
            }

            // 2. Mid-sentence clause continuations (strict language isolation, no cross-language fallback)
            if (endsWithSpace) {
                val clauseFolded = foldDiacritics(trimmedLine.trimEnd())
                val midBank = if (english) midClauseEn else midClauseEs
                for ((trig, cont) in midBank) {
                    if (clauseFolded == trig || clauseFolded.endsWith(" $trig")) {
                        if (seen.add(foldDiacritics(cont))) {
                            out.add(ComposerSuggestion(cont.take(42), "$draft$cont", SuggestionKind.COMPLETION))
                            if (out.size >= 4) return out
                        }
                    }
                }
            }

            // 3. Recent user prompts in this chat
            for (prev in recentUserPrompts.asReversed().take(12)) {
                val clean = prev.trim()
                val foldedPrev = foldDiacritics(clean)
                if (clean.length > trimmedLine.length + 1 && foldedPrev.startsWith(foldedDraft) && seen.add(foldedPrev)) {
                    out.add(ComposerSuggestion(clean.take(46), prefixBeforeLine + clean, SuggestionKind.COMPLETION))
                    if (out.size >= 4) return out
                }
            }

            // 4. Curated phrases strictly matching detected language
            val phraseBank = if (english) phrasesEn else phrasesEs
            for (phrase in phraseBank) {
                val foldedPhrase = foldDiacritics(phrase)
                if (phrase.length > trimmedLine.length + 1 && foldedPhrase.startsWith(foldedDraft) && seen.add(foldedPhrase)) {
                    out.add(ComposerSuggestion(phrase.take(46), prefixBeforeLine + phrase, SuggestionKind.COMPLETION))
                    if (out.size >= 4) return out
                }
            }

            // 5. Live conversation word completion (>= 3 alphabetic chars mid-sentence, grammar-filtered)
            if (!endsWithSpace && trailingToken.length >= 3 && trailingToken.all { it.isLetter() } && !lastAssistantText.isNullOrBlank()) {
                val foldedTok = foldDiacritics(trailingToken)
                val basePrefix = draft.dropLast(trailingToken.length)
                val beforeTok = trimmedLine.dropLast(trailingToken.length).trimEnd()
                val prevToks = if (beforeTok.isEmpty()) emptyList() else beforeTok.split(whitespaceRegex)
                val prevTok = prevToks.lastOrNull()
                val prev2Tok = if (prevToks.size >= 2) prevToks[prevToks.size - 2] else null
                for (raw in lastAssistantText.take(6_000).split(whitespaceRegex)) {
                    val w = raw.trim('.', ',', ';', ':', '!', '?', '(', ')', '"', '`', '*', '#')
                    if (w.length > trailingToken.length + 1 && w.length <= 28 && w.all { it.isLetter() }) {
                        val fw = foldDiacritics(w)
                        if (fw.startsWith(foldedTok) && fw != foldedTok && passesMobileGrammar(prev2Tok, prevTok, w, english) && seen.add(fw)) {
                            val lower = w.lowercase()
                            out.add(ComposerSuggestion(lower, "$basePrefix$lower ", SuggestionKind.COMPLETION))
                            if (out.size >= 4) return out
                        }
                    }
                }
            }
            return out
        }

        // Mode D: Contextual smart follow-up chips (empty draft, idle turn, meaningful last reply)
        if (draft.isNotEmpty() || isRunning || hasReplyChoices) return emptyList()
        val ai = lastAssistantText?.trim().orEmpty()
        if (!lastTurnHasError && recentFiles.isEmpty() && ai.length < 60) return emptyList()
        val aiLow = ai.take(2_500).lowercase()
        val chips = mutableListOf<ComposerSuggestion>()
        fun add(label: String, prompt: String) {
            if (chips.size < 4 && chips.none { it.label == label }) {
                chips.add(ComposerSuggestion(label, prompt, SuggestionKind.FOLLOW_UP))
            }
        }
        val mentionsError = lastTurnHasError || listOf("error[e", "failed", "traceback", "panicked", "falló", "exception").any { it in aiLow }
        if (mentionsError) {
            if (english) {
                add("Fix this error", "Fix this error and verify again.")
                add("Explain root cause", "Explain the root cause of this error.")
            } else {
                add("Corrige este error", "Corrige este error y vuelve a verificar.")
                add("Explica la causa", "Explica la causa raíz de este error.")
            }
        }
        if (recentFiles.isNotEmpty()) {
            if (english) {
                add("Review diff", "Review the modified files and flag any issues.")
                add("Run tests", "Run the tests to verify these changes.")
                add("Summarize", "Summarize the changes made.")
            } else {
                add("Revisa el diff", "Revisa los archivos modificados y señala posibles fallos.")
                add("Ejecuta tests", "Ejecuta los tests para verificar estos cambios.")
                add("Resume cambios", "Resume los cambios realizados.")
            }
        }
        if (listOf("plan", "paso 1", "step 1", "propuesta").any { it in aiLow }) {
            if (english) {
                add("Proceed with step 1", "Proceed with step 1 and keep changes minimal.")
            } else {
                add("Avanza con paso 1", "Avanza con el paso 1 con cambios mínimos.")
            }
        }
        if ("```" in ai) {
            if (english) {
                add("Add tests", "Add unit tests for this code.")
                add("Explain code", "Explain how this code works step by step.")
            } else {
                add("Agrega tests", "Agrega tests unitarios para este código.")
                add("Explica código", "Explica cómo funciona este código paso a paso.")
            }
        }
        return chips
    }
}
