import Foundation

/// Keep the original turn intact. Only an explicit closing menu becomes tappable.
struct ReplyChoices {
    let before: String
    let after: String
    let labels: [String]
    let prompts: [String]

    private final class CacheBox: NSObject {
        let value: ReplyChoices?
        init(_ value: ReplyChoices?) { self.value = value }
    }

    private static let cache: NSCache<NSString, CacheBox> = {
        let c = NSCache<NSString, CacheBox>()
        c.countLimit = 64
        return c
    }()

    static func cached(_ text: String) -> ReplyChoices? {
        guard text.count >= 16 else { return nil }
        let key = "\(MobileLanguage.current.rawValue)|\(text.count)|\(text.suffix(48))|\(text.hashValue)" as NSString
        if let box = cache.object(forKey: key) { return box.value }
        let parsed = ReplyChoices(text)
        cache.setObject(CacheBox(parsed), forKey: key)
        return parsed
    }

    init?(_ text: String) {
        let lines = text.components(separatedBy: .newlines)
        var index = lines.count
        var options: [String] = []
        var closing: [String] = []
        var start = index
        var indent: Int?
        while index > 0 {
            index -= 1
            let line = lines[index]
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            if trimmed.isEmpty { continue }
            let parts = trimmed.split(maxSplits: 1, whereSeparator: { $0.isWhitespace })
            let marker = String(parts[0])
            let key = marker.trimmingCharacters(in: CharacterSet(charactersIn: "*"))
            let numbered = key.count == 2 && "123456789ABCDEFGHabcdefgh".contains(key.first!)
                && ".)".contains(key.last!)
            if parts.count != 2 || (!numbered && !["-", "*", "+", "•", "▪", "◦"].contains(marker)) {
                if !options.isEmpty { break }
                guard closing.count < 2, trimmed.utf8.count <= 320,
                      !trimmed.hasPrefix("```"), !trimmed.hasPrefix("~~~") else { return nil }
                closing.insert(trimmed, at: 0)
                continue
            }
            let label = parts[1].replacingOccurrences(of: "**", with: "")
                .replacingOccurrences(of: "__", with: "")
                .trimmingCharacters(in: CharacterSet.whitespaces.union(CharacterSet(charactersIn: "*")))
            let spaces = line.prefix(while: { $0.isWhitespace }).count
            guard indent == nil || indent == spaces else { return nil }
            indent = spaces
            guard options.count < 8, !line.hasPrefix("    "), !line.hasPrefix("\t"),
                  !label.isEmpty, label.count <= 100, !options.contains(label),
                  !label.contains("://"), !label.contains(where: { "[]`|<>".contains($0) }) else { return nil }
            start = index
            options.insert(label, at: 0)
        }
        guard options.count >= 2 else { return nil }
        let lead = lines[..<start].map { $0.trimmingCharacters(in: .whitespaces) }
        guard lead.filter({ $0.hasPrefix("```") || $0.hasPrefix("~~~") }).count % 2 == 0 else { return nil }
        let context = ComposerPredictor.foldDiacritics(([lead.last(where: { !$0.isEmpty }) ?? ""] + closing).joined(separator: "\n"))
        let esCues = [
            "elige", "escoge", "selecciona", "prefieres", "cual ", "cual quieres",
            "que quieres", "que te gustaria", "por donde", "puedo ayudarte",
            "opciones:", "responde con", "te gustaria", "siguiente paso", "quieres que", "como quieres",
        ]
        let enCues = [
            "choose", "pick one", "pick a", "select one", "select an", "select a ", "which ",
            "would you like", "do you prefer", "what do you want", "where should we",
            "i can help", "reply with", "options:", "next step", "how would you like",
            "want me to", "shall i", "should i", "let me know",
        ]
        let esHits = esCues.filter { context.contains($0) }.count
        let enHits = enCues.filter { context.contains($0) }.count
        guard esHits > 0 || enHits > 0 else { return nil }
        let spanish = esHits != enHits ? (esHits > enHits) : (MobileLanguage.current == .es)
        before = lines[..<start].joined(separator: "\n")
        after = closing.joined(separator: "\n")
        labels = options
        prompts = options.map { label in
            let parts = label.split(maxSplits: 1, whereSeparator: { $0.isWhitespace })
            let icon = parts.count == 2 && parts[0].allSatisfy { !$0.isLetter && !$0.isNumber }
            let title = icon ? String(parts[1]) : label
            return spanish ? "Elijo «\(title)»." : "I choose “\(title)”."
        }
    }

    func draft(_ current: String, selecting index: Int) -> String {
        let last = current.components(separatedBy: "\n").last ?? ""
        if prompts.contains(last) { return String(current.dropLast(last.count)) + prompts[index] }
        return current + (last.isEmpty ? "" : "\n") + prompts[index]
    }
}
