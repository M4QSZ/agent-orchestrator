// cockpit-size: Self-contained iOS mobile predictor keeping static bilingual verb/phrase tables cohesive in one enum.
import Foundation

enum SuggestionKind: String, Equatable {
    case slash
    case file
    case completion
    case followUp
}

struct ComposerSuggestion: Identifiable, Equatable {
    var id: String { "\(kind.rawValue)|\(label)|\(replacement)" }
    let label: String
    let replacement: String
    let kind: SuggestionKind
}

/// Zero-dependency bilingual (English + Spanish) predictive composer engine (`<0.3ms`, `$0`).
/// Selecting a chip always writes into the editable composer without auto-sending.
enum ComposerPredictor {
    private struct EsVerb { let inf, ger, part, subj, ind: String }
    private struct EnVerb { let base, ing, part, s3: String }

    private static let esVerbs: [EsVerb] = [
        EsVerb(inf: "abrir", ger: "abriendo", part: "abierto", subj: "abra", ind: "abre"),
        EsVerb(inf: "actualizar", ger: "actualizando", part: "actualizado", subj: "actualice", ind: "actualiza"),
        EsVerb(inf: "agregar", ger: "agregando", part: "agregado", subj: "agregue", ind: "agrega"),
        EsVerb(inf: "analizar", ger: "analizando", part: "analizado", subj: "analice", ind: "analiza"),
        EsVerb(inf: "añadir", ger: "añadiendo", part: "añadido", subj: "añada", ind: "añade"),
        EsVerb(inf: "aplicar", ger: "aplicando", part: "aplicado", subj: "aplique", ind: "aplica"),
        EsVerb(inf: "arreglar", ger: "arreglando", part: "arreglado", subj: "arregle", ind: "arregla"),
        EsVerb(inf: "buscar", ger: "buscando", part: "buscado", subj: "busque", ind: "busca"),
        EsVerb(inf: "cambiar", ger: "cambiando", part: "cambiado", subj: "cambie", ind: "cambia"),
        EsVerb(inf: "cargar", ger: "cargando", part: "cargado", subj: "cargue", ind: "carga"),
        EsVerb(inf: "cerrar", ger: "cerrando", part: "cerrado", subj: "cierre", ind: "cierra"),
        EsVerb(inf: "compilar", ger: "compilando", part: "compilado", subj: "compile", ind: "compila"),
        EsVerb(inf: "comprobar", ger: "comprobando", part: "comprobado", subj: "compruebe", ind: "comprueba"),
        EsVerb(inf: "conectar", ger: "conectando", part: "conectado", subj: "conecte", ind: "conecta"),
        EsVerb(inf: "construir", ger: "construyendo", part: "construido", subj: "construya", ind: "construye"),
        EsVerb(inf: "corregir", ger: "corrigiendo", part: "corregido", subj: "corrija", ind: "corrige"),
        EsVerb(inf: "correr", ger: "corriendo", part: "corrido", subj: "corra", ind: "corre"),
        EsVerb(inf: "crear", ger: "creando", part: "creado", subj: "cree", ind: "crea"),
        EsVerb(inf: "decir", ger: "diciendo", part: "dicho", subj: "diga", ind: "dice"),
        EsVerb(inf: "detener", ger: "deteniendo", part: "detenido", subj: "detenga", ind: "detiene"),
        EsVerb(inf: "devolver", ger: "devolviendo", part: "devuelto", subj: "devuelva", ind: "devuelve"),
        EsVerb(inf: "ejecutar", ger: "ejecutando", part: "ejecutado", subj: "ejecute", ind: "ejecuta"),
        EsVerb(inf: "eliminar", ger: "eliminando", part: "eliminado", subj: "elimine", ind: "elimina"),
        EsVerb(inf: "enviar", ger: "enviando", part: "enviado", subj: "envíe", ind: "envía"),
        EsVerb(inf: "escribir", ger: "escribiendo", part: "escrito", subj: "escriba", ind: "escribe"),
        EsVerb(inf: "explicar", ger: "explicando", part: "explicado", subj: "explique", ind: "explica"),
        EsVerb(inf: "fallar", ger: "fallando", part: "fallado", subj: "falle", ind: "falla"),
        EsVerb(inf: "funcionar", ger: "funcionando", part: "funcionado", subj: "funcione", ind: "funciona"),
        EsVerb(inf: "guardar", ger: "guardando", part: "guardado", subj: "guarde", ind: "guarda"),
        EsVerb(inf: "hacer", ger: "haciendo", part: "hecho", subj: "haga", ind: "hace"),
        EsVerb(inf: "implementar", ger: "implementando", part: "implementado", subj: "implemente", ind: "implementa"),
        EsVerb(inf: "instalar", ger: "instalando", part: "instalado", subj: "instale", ind: "instala"),
        EsVerb(inf: "leer", ger: "leyendo", part: "leído", subj: "lea", ind: "lee"),
        EsVerb(inf: "limpiar", ger: "limpiando", part: "limpiado", subj: "limpie", ind: "limpia"),
        EsVerb(inf: "mejorar", ger: "mejorando", part: "mejorado", subj: "mejore", ind: "mejora"),
        EsVerb(inf: "mostrar", ger: "mostrando", part: "mostrado", subj: "muestre", ind: "muestra"),
        EsVerb(inf: "optimizar", ger: "optimizando", part: "optimizado", subj: "optimice", ind: "optimiza"),
        EsVerb(inf: "pasar", ger: "pasando", part: "pasado", subj: "pase", ind: "pasa"),
        EsVerb(inf: "poner", ger: "poniendo", part: "puesto", subj: "ponga", ind: "pone"),
        EsVerb(inf: "probar", ger: "probando", part: "probado", subj: "pruebe", ind: "prueba"),
        EsVerb(inf: "refactorizar", ger: "refactorizando", part: "refactorizado", subj: "refactorice", ind: "refactoriza"),
        EsVerb(inf: "reiniciar", ger: "reiniciando", part: "reiniciado", subj: "reinicie", ind: "reinicia"),
        EsVerb(inf: "renderizar", ger: "renderizando", part: "renderizado", subj: "renderice", ind: "renderiza"),
        EsVerb(inf: "resolver", ger: "resolviendo", part: "resuelto", subj: "resuelva", ind: "resuelve"),
        EsVerb(inf: "resumir", ger: "resumiendo", part: "resumido", subj: "resuma", ind: "resume"),
        EsVerb(inf: "revisar", ger: "revisando", part: "revisado", subj: "revise", ind: "revisa"),
        EsVerb(inf: "romper", ger: "rompiendo", part: "roto", subj: "rompa", ind: "rompe"),
        EsVerb(inf: "seguir", ger: "siguiendo", part: "seguido", subj: "siga", ind: "sigue"),
        EsVerb(inf: "subir", ger: "subiendo", part: "subido", subj: "suba", ind: "sube"),
        EsVerb(inf: "usar", ger: "usando", part: "usado", subj: "use", ind: "usa"),
        EsVerb(inf: "validar", ger: "validando", part: "validado", subj: "valide", ind: "valida"),
        EsVerb(inf: "ver", ger: "viendo", part: "visto", subj: "vea", ind: "ve"),
        EsVerb(inf: "verificar", ger: "verificando", part: "verificado", subj: "verifique", ind: "verifica"),
        EsVerb(inf: "volver", ger: "volviendo", part: "vuelto", subj: "vuelva", ind: "vuelve"),
    ]

    private static let enVerbs: [EnVerb] = [
        EnVerb(base: "add", ing: "adding", part: "added", s3: "adds"),
        EnVerb(base: "apply", ing: "applying", part: "applied", s3: "applies"),
        EnVerb(base: "break", ing: "breaking", part: "broken", s3: "breaks"),
        EnVerb(base: "build", ing: "building", part: "built", s3: "builds"),
        EnVerb(base: "check", ing: "checking", part: "checked", s3: "checks"),
        EnVerb(base: "clean", ing: "cleaning", part: "cleaned", s3: "cleans"),
        EnVerb(base: "close", ing: "closing", part: "closed", s3: "closes"),
        EnVerb(base: "commit", ing: "committing", part: "committed", s3: "commits"),
        EnVerb(base: "compile", ing: "compiling", part: "compiled", s3: "compiles"),
        EnVerb(base: "connect", ing: "connecting", part: "connected", s3: "connects"),
        EnVerb(base: "create", ing: "creating", part: "created", s3: "creates"),
        EnVerb(base: "debug", ing: "debugging", part: "debugged", s3: "debugs"),
        EnVerb(base: "delete", ing: "deleting", part: "deleted", s3: "deletes"),
        EnVerb(base: "deploy", ing: "deploying", part: "deployed", s3: "deploys"),
        EnVerb(base: "do", ing: "doing", part: "done", s3: "does"),
        EnVerb(base: "explain", ing: "explaining", part: "explained", s3: "explains"),
        EnVerb(base: "fail", ing: "failing", part: "failed", s3: "fails"),
        EnVerb(base: "find", ing: "finding", part: "found", s3: "finds"),
        EnVerb(base: "fix", ing: "fixing", part: "fixed", s3: "fixes"),
        EnVerb(base: "get", ing: "getting", part: "got", s3: "gets"),
        EnVerb(base: "give", ing: "giving", part: "given", s3: "gives"),
        EnVerb(base: "go", ing: "going", part: "gone", s3: "goes"),
        EnVerb(base: "have", ing: "having", part: "had", s3: "has"),
        EnVerb(base: "keep", ing: "keeping", part: "kept", s3: "keeps"),
        EnVerb(base: "load", ing: "loading", part: "loaded", s3: "loads"),
        EnVerb(base: "make", ing: "making", part: "made", s3: "makes"),
        EnVerb(base: "merge", ing: "merging", part: "merged", s3: "merges"),
        EnVerb(base: "open", ing: "opening", part: "opened", s3: "opens"),
        EnVerb(base: "optimize", ing: "optimizing", part: "optimized", s3: "optimizes"),
        EnVerb(base: "parse", ing: "parsing", part: "parsed", s3: "parses"),
        EnVerb(base: "pass", ing: "passing", part: "passed", s3: "passes"),
        EnVerb(base: "print", ing: "printing", part: "printed", s3: "prints"),
        EnVerb(base: "push", ing: "pushing", part: "pushed", s3: "pushes"),
        EnVerb(base: "read", ing: "reading", part: "read", s3: "reads"),
        EnVerb(base: "refactor", ing: "refactoring", part: "refactored", s3: "refactors"),
        EnVerb(base: "remove", ing: "removing", part: "removed", s3: "removes"),
        EnVerb(base: "render", ing: "rendering", part: "rendered", s3: "renders"),
        EnVerb(base: "restart", ing: "restarting", part: "restarted", s3: "restarts"),
        EnVerb(base: "return", ing: "returning", part: "returned", s3: "returns"),
        EnVerb(base: "revert", ing: "reverting", part: "reverted", s3: "reverts"),
        EnVerb(base: "review", ing: "reviewing", part: "reviewed", s3: "reviews"),
        EnVerb(base: "run", ing: "running", part: "run", s3: "runs"),
        EnVerb(base: "save", ing: "saving", part: "saved", s3: "saves"),
        EnVerb(base: "search", ing: "searching", part: "searched", s3: "searches"),
        EnVerb(base: "see", ing: "seeing", part: "seen", s3: "sees"),
        EnVerb(base: "send", ing: "sending", part: "sent", s3: "sends"),
        EnVerb(base: "show", ing: "showing", part: "shown", s3: "shows"),
        EnVerb(base: "start", ing: "starting", part: "started", s3: "starts"),
        EnVerb(base: "stop", ing: "stopping", part: "stopped", s3: "stops"),
        EnVerb(base: "take", ing: "taking", part: "taken", s3: "takes"),
        EnVerb(base: "test", ing: "testing", part: "tested", s3: "tests"),
        EnVerb(base: "update", ing: "updating", part: "updated", s3: "updates"),
        EnVerb(base: "use", ing: "using", part: "used", s3: "uses"),
        EnVerb(base: "verify", ing: "verifying", part: "verified", s3: "verifies"),
        EnVerb(base: "work", ing: "working", part: "worked", s3: "works"),
        EnVerb(base: "write", ing: "writing", part: "written", s3: "writes"),
    ]

    private static let esProgAux: Set<String> = ["está", "están", "estás", "esté", "estén", "estés", "estoy", "estamos", "estaba", "estaban", "sigue", "siguen", "anda", "lleva"]
    private static let esPartAux: Set<String> = ["ha", "han", "hemos", "había", "habían", "haya"]
    private static let esHasPrev2: Set<String> = ["ya", "tu", "yo", "no", "que", "me", "te", "lo", "la", "le", "nos", "se", "nunca", "siempre"]
    private static let esHePrev2: Set<String> = ["ya", "tu", "yo", "no", "que", "te", "lo", "la", "le", "nos", "se", "nunca", "siempre"]
    private static let enHasPrev2: Set<String> = ["it", "he", "she", "this", "that", "which", "who", "there", "already", "just", "still", "never"]
    private static let enHePrev2: Set<String> = ["if", "when", "what", "that", "and", "but", "so", "because", "while", "where", "then", "now", "maybe"]
    private static let enToPrev2: Set<String> = ["have", "has", "had", "want", "wants", "need", "needs", "try", "trying", "able", "going", "used", "how", "fail", "fails", "failed", "way", "time", "ready", "hard", "easy"]
    private static let esInfAux: Set<String> = ["para", "sin", "al", "puedes", "puede", "puedo", "quiero", "necesito", "debes", "debe"]
    private static let enBeAux: Set<String> = ["is", "are", "am", "was", "were", "been"]
    private static let enProgAux: Set<String> = ["is", "are", "am", "was", "were", "been", "still", "currently", "without", "before", "after", "keep", "avoid"]
    private static let enPartAux: Set<String> = ["has", "have", "had", "got", "gets"]
    private static let enModalAux: Set<String> = ["can", "could", "should", "would", "will", "must", "does", "did", "don't", "dont", "doesn't", "doesnt", "didn't", "didnt"]
    private static let en3SgSubj: Set<String> = ["it", "he", "she"]
    private static let enValidAfterBe: Set<String> = ["open", "clean", "fast", "clear", "ready", "fine", "free", "empty", "null", "true", "false", "ok", "good", "bad", "valid", "invalid", "live", "done", "broken", "fixed", "built", "enabled", "disabled"]
    private static let enBaseBlockedAfterBe: Set<String> = ["run", "read", "put", "set", "cut", "hit", "go", "write", "break", "compile", "fail", "build", "take", "give", "do", "be"]
    private static let enBaseBlockedAfterHave: Set<String> = ["break", "write", "go", "begin", "choose", "drive", "fall", "forget", "grow", "know", "see", "speak", "take", "throw", "do", "be", "fail", "build", "compile", "send", "make", "find", "give", "keep", "leave"]

    private static let openingPunct: Set<Character> = ["¿", "¡", "(", "[", "{", "\"", "'", "«", "“", "‘"]

    private static func hasSpanishOpenPunct(_ tok: String) -> Bool {
        let t = tok.trimmingCharacters(in: .whitespaces)
        return t.hasPrefix("¿") || t.hasPrefix("¡")
    }

    private static func stripOpeningPunct(_ tok: String) -> String {
        var idx = tok.startIndex
        while idx < tok.endIndex && openingPunct.contains(tok[idx]) {
            idx = tok.index(after: idx)
        }
        return String(tok[idx...])
    }

    private static func inflectPartialWord(prev2: String?, prev1: String, partial: String, english: Bool) -> String? {
        guard partial.count >= 2, partial.allSatisfy({ $0.isLetter }) else { return nil }
        let hasEsOpen = hasSpanishOpenPunct(prev1) || (prev2.map { hasSpanishOpenPunct($0) } ?? false)
        let p1 = stripOpeningPunct(prev1).lowercased()
        let p1f = foldDiacritics(p1)
        let p2Clean = prev2.map { stripOpeningPunct($0).lowercased() }
        let p2f = p2Clean.map { foldDiacritics($0) }
        let pf = foldDiacritics(partial.lowercased())

        let primary: [String]
        if p1 == "he" {
            if let p2c = p2Clean, enModalAux.contains(p2c) {
                return nil
            } else if hasEsOpen || (p2f.map { esHePrev2.contains($0) } ?? false) {
                primary = esVerbs.map(\.part)
            } else if let p2c = p2Clean, enHePrev2.contains(p2c) {
                primary = enVerbs.map(\.s3)
            } else {
                primary = english ? enVerbs.map(\.s3) : esVerbs.map(\.part)
            }
        } else if p1 == "has" {
            if let p2c = p2Clean, enHasPrev2.contains(p2c) {
                primary = enVerbs.map(\.part)
            } else if hasEsOpen || (p2f.map { esHasPrev2.contains($0) } ?? false) {
                primary = esVerbs.map(\.part)
            } else {
                primary = english ? enVerbs.map(\.part) : esVerbs.map(\.part)
            }
        } else if p1 == "to" && (english || (p2Clean.map { enToPrev2.contains($0) } ?? false)) {
            primary = enVerbs.map(\.base)
        } else if esProgAux.contains(p1) {
            primary = esVerbs.map(\.ger)
        } else if esPartAux.contains(p1) {
            primary = esVerbs.map(\.part)
        } else if p1f == "que", let p2 = p2f, ["para", "quiero", "necesito", "espero", "sin"].contains(p2) {
            primary = esVerbs.map(\.subj)
        } else if esInfAux.contains(p1f) || (p1f == "a" && ["voy", "vas", "va", "vamos"].contains(p2f ?? "")) {
            primary = esVerbs.map(\.inf)
        } else if enProgAux.contains(p1) {
            primary = enVerbs.map(\.ing)
        } else if enPartAux.contains(p1) {
            primary = enVerbs.map(\.part)
        } else if enModalAux.contains(p1) {
            primary = enVerbs.map(\.base)
        } else if en3SgSubj.contains(p1) && !enModalAux.contains(p2Clean ?? "") {
            primary = enVerbs.map(\.s3)
        } else {
            return nil
        }

        if let direct = primary
            .filter({ foldDiacritics($0.lowercased()).hasPrefix(pf) && $0.count > partial.count })
            .min(by: { $0.count < $1.count }) {
            return direct
        }
        if ["está", "están", "estaba", "estaban"].contains(p1) {
            return esVerbs.map(\.part)
                .filter { foldDiacritics($0.lowercased()).hasPrefix(pf) && $0.count > partial.count }
                .min(by: { $0.count < $1.count })
        }
        if enBeAux.contains(p1) {
            return enVerbs.map(\.part)
                .filter { foldDiacritics($0.lowercased()).hasPrefix(pf) && $0.count > partial.count }
                .min(by: { $0.count < $1.count })
        }
        return nil
    }

    private static func passesMobileGrammar(prev2: String?, prev1: String?, candidate: String, english: Bool) -> Bool {
        guard let p1Raw = prev1 else { return true }
        let hasEsOpen = hasSpanishOpenPunct(p1Raw) || (prev2.map { hasSpanishOpenPunct($0) } ?? false)
        let p1 = stripOpeningPunct(p1Raw).lowercased()
        let p2Clean = prev2.map { stripOpeningPunct($0).lowercased() }
        let p2f = p2Clean.map { foldDiacritics($0) }
        let c = candidate.lowercased()
        let cf = foldDiacritics(c)
        if esProgAux.contains(p1) {
            if esVerbs.contains(where: { foldDiacritics($0.inf) == cf || foldDiacritics($0.ind) == cf }) { return false }
        }
        let p2InEsHas = p2f.map { esHasPrev2.contains($0) } ?? false
        let p2InEsHe = p2f.map { esHePrev2.contains($0) } ?? false
        let p2InEnHas = p2Clean.map { enHasPrev2.contains($0) } ?? false
        let p2InEnHe = p2Clean.map { enHePrev2.contains($0) } ?? false
        let p2InEnModal = p2Clean.map { enModalAux.contains($0) } ?? false
        let isEsHas = p1 == "has" && (hasEsOpen || p2InEsHas || (!english && !p2InEnHas))
        let isEsHe = p1 == "he" && !p2InEnModal && (hasEsOpen || p2InEsHe || (!english && !p2InEnHe))
        if esPartAux.contains(p1) || isEsHas || isEsHe {
            if esVerbs.contains(where: { foldDiacritics($0.inf) == cf || foldDiacritics($0.ger) == cf || foldDiacritics($0.ind) == cf }) { return false }
            let explicitEsPrev2 = (p1 == "has" && p2InEsHas) || (p1 == "he" && p2InEsHe)
            if (esPartAux.contains(p1) || hasEsOpen || explicitEsPrev2) && enVerbs.contains(where: { $0.part == c && $0.part != $0.base }) { return false }
        }
        if enBeAux.contains(p1) {
            if enValidAfterBe.contains(c) { return true }
            if enBaseBlockedAfterBe.contains(c) { return false }
            if enVerbs.contains(where: { ($0.base == c && $0.base != $0.part) || $0.s3 == c }) { return false }
        }
        if enPartAux.contains(p1) && !isEsHas && c != "to" {
            if enBaseBlockedAfterHave.contains(c) { return false }
        }
        if enModalAux.contains(p1) {
            if enVerbs.contains(where: { $0.ing == c || $0.s3 == c }) { return false }
        }
        if en3SgSubj.contains(p1) && !isEsHe {
            if p2InEnModal {
                if enVerbs.contains(where: { $0.ing == c || $0.s3 == c }) { return false }
            } else {
                if enBaseBlockedAfterHave.contains(c) || enBaseBlockedAfterBe.contains(c) { return false }
                if !enValidAfterBe.contains(c) && enVerbs.contains(where: { $0.base == c && $0.base != $0.part }) { return false }
            }
        }
        return true
    }

    private static let backtickRegex: NSRegularExpression? = try? NSRegularExpression(
        pattern: "`([A-Za-z0-9_./:-]{3,64})`"
    )

    private static let esCues: Set<String> = [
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
    ]

    private static let enCues: Set<String> = [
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
    ]

    private struct SlashEntry {
        let enCmd: String
        let esCmd: String
        let aliases: [String]
        let enPrompt: String
        let esPrompt: String
    }

    private static let slashCatalog: [SlashEntry] = [
        SlashEntry(enCmd: "/diff", esCmd: "/diff", aliases: ["diff", "cambios"],
                   enPrompt: "Review the current diff and flag any risks.",
                   esPrompt: "Revisa el diff actual y señala posibles riesgos."),
        SlashEntry(enCmd: "/test", esCmd: "/test", aliases: ["test", "tests", "pruebas"],
                   enPrompt: "Run the relevant tests and summarize any failures.",
                   esPrompt: "Ejecuta los tests relevantes y resume los fallos."),
        SlashEntry(enCmd: "/fix", esCmd: "/fix", aliases: ["fix", "arreglar", "corregir"],
                   enPrompt: "Fix the issue with minimal changes and verify.",
                   esPrompt: "Corrige el fallo con cambios mínimos y verifica."),
        SlashEntry(enCmd: "/plan", esCmd: "/plan", aliases: ["plan", "pasos"],
                   enPrompt: "Propose a concise step-by-step plan before editing.",
                   esPrompt: "Propón un plan breve paso a paso antes de editar."),
        SlashEntry(enCmd: "/explain", esCmd: "/explain", aliases: ["explain", "explicar"],
                   enPrompt: "Explain this concisely with key files and lines.",
                   esPrompt: "Explícalo brevemente con archivos y líneas clave."),
        SlashEntry(enCmd: "/summary", esCmd: "/resumen", aliases: ["summary", "resumen"],
                   enPrompt: "Summarize progress, changed files, and next steps.",
                   esPrompt: "Resume el progreso, archivos cambiados y próximos pasos."),
        SlashEntry(enCmd: "/compact", esCmd: "/breve", aliases: ["compact", "breve", "conciso"],
                   enPrompt: "Answer briefly: direct solution first, no fluff.",
                   esPrompt: "Responde breve: solución directa primero, sin relleno."),
        SlashEntry(enCmd: "/optimize", esCmd: "/optimizar", aliases: ["optimize", "optimizar", "perf"],
                   enPrompt: "Audit performance, memory, and battery bottlenecks.",
                   esPrompt: "Audita rendimiento, memoria y cuellos de botella."),
    ]

    private static let phrasesEn: [String] = [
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
    ]

    private static let phrasesEs: [String] = [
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
    ]

    private static let midClauseEs: [(String, String)] = [
        ("necesito que", "revises y arregles esto"),
        ("quiero que", "arregles esto y lo verifiques"),
        ("arreglalo y", "súbelo a git"),
        ("me avisas cuando", "esté listo"),
        ("sin romper", "compatibilidad ni tests existentes"),
        ("para que", "funcione más rápido y consuma menos"),
        ("paso a", "paso"),
        ("antes de", "hacer commit y push"),
        ("asegurate de", "que pasen todos los tests"),
        ("sistema de", "predicción de texto"),
        ("consumo de", "RAM, CPU y batería"),
        ("y verifica", "que pasen todos los tests"),
        ("y sube", "los cambios a main"),
    ]

    private static let midClauseEn: [(String, String)] = [
        ("i need you to", "fix this and run the tests"),
        ("make sure", "all tests pass without warnings"),
        ("without breaking", "existing behavior or tests"),
        ("so that", "it works cleanly across all platforms"),
        ("let me know when", "it's ready"),
        ("step by", "step"),
        ("before", "committing and pushing"),
        ("and verify", "that everything passes"),
        ("and push", "the changes to main"),
        ("and run", "the unit tests"),
    ]

    private static let filePreps: Set<String> = [
        "en", "revisa", "edita", "arregla", "corrige", "archivo",
        "in", "review", "edit", "fix", "check", "file",
    ]

    static func foldDiacritics(_ input: String) -> String {
        input.folding(options: [.diacriticInsensitive, .caseInsensitive], locale: Locale(identifier: "en_US_POSIX"))
    }

    static func detectLanguage(
        draft: String,
        lastAssistantText: String?,
        uiLanguage: MobileLanguage
    ) -> MobileLanguage {
        let trimmed = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        if !trimmed.isEmpty {
            if trimmed.contains(where: { "¿¡ñÑáéíóúÁÉÍÓÚ".contains($0) }) {
                return .es
            }
            var es = 0
            var en = 0
            let trimChars = CharacterSet(charactersIn: ".,;:!?()\"`")
            let tokens = trimmed.split(whereSeparator: { $0.isWhitespace }).prefix(12)
            for raw in tokens {
                let tok = foldDiacritics(String(raw).trimmingCharacters(in: trimChars))
                if tok.count < 2 { continue }
                if esCues.contains(tok) { es += 2 }
                if enCues.contains(tok) { en += 2 }
            }
            if es == en, let lastRaw = tokens.last {
                let last = foldDiacritics(String(lastRaw).trimmingCharacters(in: trimChars))
                if last.count >= 3 {
                    let esMatch = esCues.contains(where: { $0.hasPrefix(last) })
                    let enMatch = enCues.contains(where: { $0.hasPrefix(last) })
                    if esMatch && !enMatch { es += 1 }
                    else if enMatch && !esMatch { en += 1 }
                }
            }
            if es != en { return en > es ? .en : .es }
        }
        if let aiRaw = lastAssistantText, !aiRaw.isEmpty {
            let ai = String(aiRaw.prefix(1_200)).lowercased()
            let aiEs = ai.contains("¿") || ai.contains(" los ") || ai.contains(" para ") || ai.contains(" cambios")
            let aiEn = ai.contains(" the ") || ai.contains(" changes ") || ai.contains(" would you ")
            if aiEs != aiEn { return aiEn ? .en : .es }
        }
        return uiLanguage
    }

    private static func backtickTokens(in text: String) -> [String] {
        guard let regex = backtickRegex else { return [] }
        let sample = String(text.prefix(6_000))
        let ns = sample as NSString
        let matches = regex.matches(in: sample, range: NSRange(location: 0, length: ns.length))
        var out: [String] = []
        var seen: Set<String> = []
        for m in matches where m.numberOfRanges >= 2 {
            let tok = ns.substring(with: m.range(at: 1))
            if seen.insert(tok.lowercased()).inserted {
                out.append(tok)
                if out.count >= 32 { break }
            }
        }
        return out
    }

    static func suggest(
        draft: String,
        lastAssistantText: String?,
        lastTurnHasError: Bool,
        recentFiles: [String],
        recentUserPrompts: [String],
        isRunning: Bool,
        hasReplyChoices: Bool,
        uiLanguage: MobileLanguage = MobileLanguage.current
    ) -> [ComposerSuggestion] {
        let lang = detectLanguage(draft: draft, lastAssistantText: lastAssistantText, uiLanguage: uiLanguage)
        let english = (lang == .en)
        let currentLine: String
        if let nl = draft.lastIndex(of: "\n") {
            currentLine = String(draft[draft.index(after: nl)...])
        } else {
            currentLine = draft
        }
        let trimmedLine = currentLine.trimmingCharacters(in: CharacterSet(charactersIn: " \t"))
        let trailingToken: String
        if let sp = currentLine.lastIndex(of: " ") {
            trailingToken = String(currentLine[currentLine.index(after: sp)...])
        } else {
            trailingToken = currentLine
        }

        // Mode A: `/` bilingual slash prompt expansions
        if trailingToken.hasPrefix("/") && !trailingToken.dropFirst().contains("/") {
            let q = foldDiacritics(String(trailingToken.dropFirst()))
            let prefix = String(draft.dropLast(trailingToken.count))
            return slashCatalog
                .filter { e in q.isEmpty || e.aliases.contains(where: { $0.hasPrefix(q) }) }
                .prefix(4)
                .map { e in
                    let label = english ? e.enCmd : e.esCmd
                    let prompt = english ? e.enPrompt : e.esPrompt
                    return ComposerSuggestion(label: label, replacement: prefix + prompt, kind: .slash)
                }
        }

        // Mode B: `@` file autocomplete from thread modified_files + backtick paths
        if trailingToken.hasPrefix("@") {
            let q = String(trailingToken.dropFirst()).lowercased()
            let prefix = String(draft.dropLast(trailingToken.count))
            var candidates: [String] = []
            var seen: Set<String> = []
            for f in recentFiles {
                let clean = f.replacingOccurrences(of: "\\", with: "/").trimmingCharacters(in: .whitespacesAndNewlines)
                if !clean.isEmpty && seen.insert(clean.lowercased()).inserted {
                    candidates.append(clean)
                }
            }
            if let ai = lastAssistantText, !ai.isEmpty {
                for tok in backtickTokens(in: ai) where (tok.contains("/") || tok.contains(".")) {
                    if seen.insert(tok.lowercased()).inserted {
                        candidates.append(tok)
                    }
                }
            }
            let filtered = candidates.filter { p in
                let low = p.lowercased()
                let base = (low as NSString).lastPathComponent
                return q.isEmpty || base.hasPrefix(q) || low.contains(q)
            }.sorted { a, b in
                let aBase = (a.lowercased() as NSString).lastPathComponent
                let bBase = (b.lowercased() as NSString).lastPathComponent
                let aHit = !q.isEmpty && aBase.hasPrefix(q)
                let bHit = !q.isEmpty && bBase.hasPrefix(q)
                if aHit != bHit { return aHit }
                return a.count < b.count
            }
            return filtered.prefix(4).map { path in
                let base = (path as NSString).lastPathComponent
                return ComposerSuggestion(label: "@\(base)", replacement: "\(prefix)@\(path) ", kind: .file)
            }
        }

        // Mode C: Bilingual prefix/phrase, mid-clause, file-preposition & word completion
        if trimmedLine.count >= 2 {
            var out: [ComposerSuggestion] = []
            var seen: Set<String> = []
            let foldedDraft = foldDiacritics(trimmedLine)
            let prefixBeforeLine = String(draft.dropLast(currentLine.count))
            let endsWithSpace = currentLine.hasSuffix(" ") || currentLine.hasSuffix("\t")

            // 0. Trailing file-preposition recent-file injection ("arregla en " / "fix in ")
            if endsWithSpace && !recentFiles.isEmpty {
                let noTrail = trimmedLine.trimmingCharacters(in: .whitespaces)
                let prevTok = foldDiacritics(String(noTrail.split(whereSeparator: { $0.isWhitespace }).last ?? ""))
                if filePreps.contains(prevTok) {
                    let draftLow = trimmedLine.lowercased()
                    for f in recentFiles {
                        let base = (f.replacingOccurrences(of: "\\", with: "/") as NSString).lastPathComponent
                        if base.count >= 3 && !draftLow.contains(base.lowercased()) && seen.insert(base.lowercased()).inserted {
                            out.append(ComposerSuggestion(label: base, replacement: "\(draft)\(base) ", kind: .file))
                            if out.count >= 2 { break }
                        }
                    }
                }
            }

            if trailingToken.count >= 3, let ai = lastAssistantText, !ai.isEmpty {
                let tokLow = trailingToken.lowercased()
                let basePrefix = String(draft.dropLast(trailingToken.count))
                for sym in backtickTokens(in: ai) {
                    if sym.count > trailingToken.count && sym.lowercased().hasPrefix(tokLow)
                        && seen.insert(sym.lowercased()).inserted {
                        out.append(ComposerSuggestion(label: sym, replacement: "\(basePrefix)\(sym) ", kind: .completion))
                        if out.count >= 2 { break }
                    }
                }
            }

            // Contextual ES/EN verb inflection ("está corr" -> "corriendo", "is run" -> "running")
            if !endsWithSpace && trailingToken.count >= 2 {
                let beforeTok = String(trimmedLine.dropLast(trailingToken.count)).trimmingCharacters(in: .whitespaces)
                let prevToks = beforeTok.split(whereSeparator: { $0.isWhitespace }).map(String.init)
                if let p1 = prevToks.last {
                    let p2 = prevToks.count >= 2 ? prevToks[prevToks.count - 2] : nil
                    if let inflected = inflectPartialWord(prev2: p2, prev1: p1, partial: trailingToken, english: english),
                       seen.insert(foldDiacritics(inflected)).inserted {
                        let basePrefix = String(draft.dropLast(trailingToken.count))
                        out.append(ComposerSuggestion(label: inflected, replacement: "\(basePrefix)\(inflected) ", kind: .completion))
                        if out.count >= 4 { return out }
                    }
                }
            }

            // Mid-sentence clause continuations (strict language isolation, no cross-language fallback)
            if endsWithSpace {
                let clauseFolded = foldDiacritics(trimmedLine.trimmingCharacters(in: .whitespaces))
                let midBank = english ? midClauseEn : midClauseEs
                for (trig, cont) in midBank {
                    if clauseFolded == trig || clauseFolded.hasSuffix(" \(trig)") {
                        if seen.insert(foldDiacritics(cont)).inserted {
                            out.append(ComposerSuggestion(label: String(cont.prefix(42)), replacement: "\(draft)\(cont)", kind: .completion))
                            if out.count >= 4 { return out }
                        }
                    }
                }
            }

            for prev in recentUserPrompts.reversed().prefix(12) {
                let clean = prev.trimmingCharacters(in: .whitespacesAndNewlines)
                let foldedPrev = foldDiacritics(clean)
                if clean.count > trimmedLine.count + 1 && foldedPrev.hasPrefix(foldedDraft)
                    && seen.insert(foldedPrev).inserted {
                    out.append(ComposerSuggestion(label: String(clean.prefix(46)), replacement: prefixBeforeLine + clean, kind: .completion))
                    if out.count >= 4 { return out }
                }
            }

            let phraseBank = english ? phrasesEn : phrasesEs
            for phrase in phraseBank {
                let foldedPhrase = foldDiacritics(phrase)
                if phrase.count > trimmedLine.count + 1 && foldedPhrase.hasPrefix(foldedDraft)
                    && seen.insert(foldedPhrase).inserted {
                    out.append(ComposerSuggestion(label: String(phrase.prefix(46)), replacement: prefixBeforeLine + phrase, kind: .completion))
                    if out.count >= 4 { return out }
                }
            }

            // Live conversation word completion (>= 3 letters mid-sentence)
            if !endsWithSpace && trailingToken.count >= 3 && trailingToken.allSatisfy({ $0.isLetter }),
               let ai = lastAssistantText, !ai.isEmpty {
                let foldedTok = foldDiacritics(trailingToken)
                let basePrefix = String(draft.dropLast(trailingToken.count))
                let beforeTok = String(trimmedLine.dropLast(trailingToken.count)).trimmingCharacters(in: .whitespaces)
                let prevToks = beforeTok.split(whereSeparator: { $0.isWhitespace }).map(String.init)
                let prevTok = prevToks.last
                let prev2Tok = prevToks.count >= 2 ? prevToks[prevToks.count - 2] : nil
                let trimChars = CharacterSet(charactersIn: ".,;:!?()\"`*#")
                for raw in String(ai.prefix(6_000)).split(whereSeparator: { $0.isWhitespace }) {
                    let w = String(raw).trimmingCharacters(in: trimChars)
                    if w.count > trailingToken.count + 1 && w.count <= 28 && w.allSatisfy({ $0.isLetter }) {
                        let fw = foldDiacritics(w)
                        if fw.hasPrefix(foldedTok) && fw != foldedTok && passesMobileGrammar(prev2: prev2Tok, prev1: prevTok, candidate: w, english: english) && seen.insert(fw).inserted {
                            let lower = w.lowercased()
                            out.append(ComposerSuggestion(label: lower, replacement: "\(basePrefix)\(lower) ", kind: .completion))
                            if out.count >= 4 { return out }
                        }
                    }
                }
            }
            return out
        }

        // Mode D: Contextual smart follow-up chips (empty draft, idle turn, meaningful reply)
        guard draft.isEmpty, !isRunning, !hasReplyChoices else { return [] }
        let ai = (lastAssistantText ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        guard lastTurnHasError || !recentFiles.isEmpty || ai.count >= 60 else { return [] }
        let aiLow = String(ai.prefix(2_500)).lowercased()
        var chips: [ComposerSuggestion] = []
        func add(_ label: String, _ prompt: String) {
            if chips.count < 4 && !chips.contains(where: { $0.label == label }) {
                chips.append(ComposerSuggestion(label: label, replacement: prompt, kind: .followUp))
            }
        }
        let mentionsError = lastTurnHasError
            || ["error[e", "failed", "traceback", "panicked", "falló", "exception"].contains(where: { aiLow.contains($0) })
        if mentionsError {
            if english {
                add("Fix this error", "Fix this error and verify again.")
                add("Explain root cause", "Explain the root cause of this error.")
            } else {
                add("Corrige este error", "Corrige este error y vuelve a verificar.")
                add("Explica la causa", "Explica la causa raíz de este error.")
            }
        }
        if !recentFiles.isEmpty {
            if english {
                add("Review diff", "Review the modified files and flag any issues.")
                add("Run tests", "Run the tests to verify these changes.")
                add("Summarize", "Summarize the changes made.")
            } else {
                add("Revisa el diff", "Revisa los archivos modificados y señala posibles fallos.")
                add("Ejecuta tests", "Ejecuta los tests para verificar estos cambios.")
                add("Resume cambios", "Resume los cambios realizados.")
            }
        }
        if ["plan", "paso 1", "step 1", "propuesta"].contains(where: { aiLow.contains($0) }) {
            if english {
                add("Proceed with step 1", "Proceed with step 1 and keep changes minimal.")
            } else {
                add("Avanza con paso 1", "Avanza con el paso 1 con cambios mínimos.")
            }
        }
        if ai.contains("```") {
            if english {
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
