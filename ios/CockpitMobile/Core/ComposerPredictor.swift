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
    ]

    private static let enCues: Set<String> = [
        "fix", "review", "explain", "add", "update", "remove", "delete", "check",
        "run", "build", "test", "tests", "refactor", "optimize", "debug", "search",
        "find", "show", "create", "make", "please", "can", "could", "would", "should",
        "what", "why", "how", "where", "when", "which", "the", "this", "that", "these",
        "those", "with", "without", "for", "from", "into", "about", "help", "write",
        "summarize", "continue", "apply", "revert", "commit", "push", "branch", "file",
        "files", "issue", "changes", "code", "step", "yes", "don't", "doesn't",
        "can't", "won't", "it's", "i'm", "let's", "we're", "you", "your", "our",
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

            // Mid-sentence bilingual clause continuations
            if endsWithSpace {
                let clauseFolded = foldDiacritics(trimmedLine.trimmingCharacters(in: .whitespaces))
                let midBanks = english ? [midClauseEn, midClauseEs] : [midClauseEs, midClauseEn]
                for bank in midBanks {
                    for (trig, cont) in bank {
                        if clauseFolded == trig || clauseFolded.hasSuffix(" \(trig)") {
                            if seen.insert(foldDiacritics(cont)).inserted {
                                out.append(ComposerSuggestion(label: String(cont.prefix(42)), replacement: "\(draft)\(cont)", kind: .completion))
                                if out.count >= 4 { return out }
                            }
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

            let banks = english ? [phrasesEn, phrasesEs] : [phrasesEs, phrasesEn]
            for bank in banks {
                for phrase in bank {
                    let foldedPhrase = foldDiacritics(phrase)
                    if phrase.count > trimmedLine.count + 1 && foldedPhrase.hasPrefix(foldedDraft)
                        && seen.insert(foldedPhrase).inserted {
                        out.append(ComposerSuggestion(label: String(phrase.prefix(46)), replacement: prefixBeforeLine + phrase, kind: .completion))
                        if out.count >= 4 { return out }
                    }
                }
            }

            // Live conversation word completion (>= 3 letters mid-sentence)
            if !endsWithSpace && trailingToken.count >= 3 && trailingToken.allSatisfy({ $0.isLetter }),
               let ai = lastAssistantText, !ai.isEmpty {
                let foldedTok = foldDiacritics(trailingToken)
                let basePrefix = String(draft.dropLast(trailingToken.count))
                let trimChars = CharacterSet(charactersIn: ".,;:!?()\"`*#")
                for raw in String(ai.prefix(6_000)).split(whereSeparator: { $0.isWhitespace }) {
                    let w = String(raw).trimmingCharacters(in: trimChars)
                    if w.count > trailingToken.count + 1 && w.count <= 28 && w.allSatisfy({ $0.isLetter }) {
                        let fw = foldDiacritics(w)
                        if fw.hasPrefix(foldedTok) && fw != foldedTok && seen.insert(fw).inserted {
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
