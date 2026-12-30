import Foundation

/// Modelos de datos compartidos, decodificación de QR `cockpit://pair?...`
/// y utilidades de parseo de mensajes en paridad 1:1 con Cockpit Android.

struct Node: Codable, Equatable, Identifiable {
    var id: String { url }
    let url: String
    let token: String
    var host: String
    var remoteUrl: String
    var deviceId: String
    var meshKey: String
    var nodeId: String

    enum CodingKeys: String, CodingKey {
        case url, token, host
        case remoteUrl = "remote_url"
        case deviceId = "device_id"
        case meshKey = "mesh_key"
        case nodeId = "node_id"
    }

    init(
        url: String,
        token: String,
        host: String = "",
        remoteUrl: String = "",
        deviceId: String = "",
        meshKey: String = "",
        nodeId: String = ""
    ) {
        self.url = url
        self.token = token
        self.host = host
        self.remoteUrl = remoteUrl
        self.deviceId = deviceId
        self.meshKey = meshKey
        self.nodeId = nodeId
    }

    var hasMeshE2ee: Bool {
        !deviceId.trimmingCharacters(in: .whitespaces).isEmpty &&
        !meshKey.trimmingCharacters(in: .whitespaces).isEmpty &&
        !nodeId.trimmingCharacters(in: .whitespaces).isEmpty
    }

    var displayHost: String {
        let cleaned = PairingHelpers.cleanDeviceName(host)
        if !cleaned.isEmpty { return cleaned }
        return URL(string: url)?.host ?? url
    }
}

struct PairingPayload: Identifiable, Equatable {
    let id = UUID()
    let url: String
    let otp: String
    let host: String?
    let relayUrl: String?
}

struct DiscoveredHost: Identifiable, Equatable {
    var id: String { url }
    let host: String
    let url: String
    let port: Int
}

struct ConnectedModelOpt: Identifiable, Equatable {
    let id: String
    let label: String
    let provider: String
    let free: Bool
    let remainingPct: Int?
}

struct QuotaInfo: Identifiable, Equatable {
    var id: String { name }
    let name: String
    let remainingPct: Int?
}

struct ModifiedFileInfo: Identifiable, Equatable {
    var id: String { path }
    let name: String
    let path: String
    var summary: String? = nil
    var added: Int = 0
    var removed: Int = 0
    var diffLines: [String] = []
}

struct AttachmentFileInfo: Identifiable, Equatable {
    var id: String { path }
    let name: String
    let path: String
    let isImage: Bool
    let sizeBytes: Int64
}

struct AnalyzedFileInfo: Identifiable, Equatable {
    var id: String { path }
    let name: String
    let path: String
}

struct TaskStepInfo: Identifiable, Equatable {
    let id: Int
    let title: String
    let status: String
}

struct TaskPlanInfo: Equatable {
    let title: String?
    let done: Int
    let total: Int
    let steps: [TaskStepInfo]
}

struct SubagentInfo: Identifiable, Equatable {
    let id: Int
    let model: String
    let title: String
    let status: String
}

struct ChatTurn: Identifiable, Equatable {
    let id: String
    let isUser: Bool
    let text: String
    let status: String?
    let error: String?
    let thinking: String?
    let model: String?
    let steps: Int
    let tokens: Int64
    let attachments: [String]
    let modifiedFiles: [ModifiedFileInfo]
    let subagents: [SubagentInfo]
    var activity: [String] = []
    var attachmentFiles: [AttachmentFileInfo] = []
    var analyzedFiles: [AnalyzedFileInfo] = []
    var taskPlan: TaskPlanInfo? = nil
    var provider: String? = nil
}

struct ChatTokenUsage: Equatable {
    let input: Int64
    let output: Int64
    let cache: Int64
    let total: Int64
}

struct PerformanceSnapshot: Equatable {
    let cpuPct: Double?
    let gpuPct: Double?
    let ramUsedPct: Double?
    let ramUsedGb: Double?
    let ramFreeGb: Double?
    let diskUsedPct: Double?
    let diskFreeGb: Double?

    var hasAnyMetric: Bool {
        [cpuPct, gpuPct, ramUsedPct, ramUsedGb, ramFreeGb, diskUsedPct, diskFreeGb].contains { $0 != nil }
    }
}

struct ChatThread: Identifiable, Equatable {
    let id: String
    let title: String
    let project: String
    let projectPath: String
    let pinned: Bool
    let running: Bool
    let queued: Int
    let model: String
    let turns: [ChatTurn]
    var tokenUsage: ChatTokenUsage? = nil
    var modelId: String? = nil
    var modelLabel: String? = nil
    var modelAuto: Bool? = nil
    var effort: String? = nil
    var profile: String? = nil
    var assistant: String? = nil
    var assistantOrder: Int = 0
    var assistantAccent: String? = nil
    var assistantStride: String? = nil
    var assistantIcon: String? = nil
    var assistantHead: String? = nil
    var assistantGaze: String? = nil
    var provider: String? = nil
    var needsAttention: String? = nil
}

struct DeviceRequest: Identifiable, Equatable {
    let id: String
    let kind: String
    let title: String
    let body: String
    let options: [String]
}

struct LocalAiTurn: Codable, Identifiable, Equatable {
    let id: String
    let isUser: Bool
    let text: String

    init(id: String = UUID().uuidString.lowercased(), isUser: Bool, text: String) {
        self.id = id
        self.isUser = isUser
        self.text = text
    }
}

struct LocalAiChat: Codable, Identifiable, Equatable {
    let id: String
    var title: String
    var updatedAt: TimeInterval
    var turns: [LocalAiTurn]
}

struct CloudDeviceItem: Identifiable, Equatable {
    var id: String { nodeId }
    let nodeId: String
    let deviceName: String
    let platform: String
    let lanOrigin: String
    let relayOrigin: String
    let autoOtp: String
    let otpExpiresEpoch: Int64
    let online: Bool
}

struct RemoteThemeState: Equatable {
    let id: String
    let monochromeAccent: Bool
    var glass: Bool = true
    var glassOpacityPct: Int = 55
}

struct RemoteSpaceItem: Identifiable, Equatable {
    let id: String
    let spaceId: Int?
    let name: String
    let icon: String
    let mode: String
}

struct RemoteUserProfile: Equatable {
    let displayName: String
    let accountEmail: String
}

struct RemoteCloudAuthConfig: Equatable {
    let supabaseUrl: String
    let supabaseKey: String
}

struct PendingAttachment: Identifiable, Equatable {
    let id = UUID()
    let name: String
    let data: Data
}

struct OutboxPrompt: Codable, Equatable {
    let id: String
    let thread: String
    let text: String
    let project: String?
    let model: String?
    let effort: String?
    let profile: String?
    let attachments: [String]?

    init(
        id: String,
        thread: String,
        text: String,
        project: String?,
        model: String?,
        effort: String?,
        profile: String?,
        attachments: [String]? = nil
    ) {
        self.id = id
        self.thread = thread
        self.text = text
        self.project = project
        self.model = model
        self.effort = effort
        self.profile = profile
        self.attachments = attachments
    }

    func toJSONObject() -> [String: Any] {
        var obj: [String: Any] = ["id": id, "thread": thread, "text": text]
        if let project, !project.isEmpty { obj["project"] = project }
        if let model, !model.isEmpty { obj["model"] = model }
        if let effort, !effort.isEmpty, effort != "auto" { obj["effort"] = effort }
        if let profile, !profile.isEmpty, profile != "SafeReadOnly" { obj["profile"] = profile }
        if let attachments, !attachments.isEmpty { obj["attachments"] = attachments }
        return obj
    }
}

enum MessageBlock: Identifiable, Equatable {
    case text(id: Int, content: String)
    case code(id: Int, lang: String, content: String)

    var id: Int {
        switch self {
        case .text(let id, _): return id
        case .code(let id, _, _): return id
        }
    }
}

enum PairingHelpers {
    private static let remotePrefixRegex: NSRegularExpression? = try? NSRegularExpression(
        pattern: #"(?i)^\[(?:Android|iOS|iPhone|M[óo]vil|Mobile|Cockpit\s+remoto)(?:\s*[·•-]\s*[^\]]+)?\]\s*"#
    )
    private static let uuidSuffixRegex: NSRegularExpression? = try? NSRegularExpression(
        pattern: #"(?i)\s*[·•(-]?\s*[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\)?"#
    )
    private static let imageExtRegex: NSRegularExpression? = try? NSRegularExpression(
        pattern: #"(?i).*\.(png|jpe?g|webp|gif|bmp|avif|heic)(\?.*)?$"#
    )
    private static let markdownImageRegex: NSRegularExpression? = try? NSRegularExpression(
        pattern: #"!\[[^\]]*\]\(([^)]+)\)"#
    )
    private static let markdownFileLinkRegex: NSRegularExpression? = try? NSRegularExpression(
        pattern: #"\[([^\]]+)\]\((file://[^)]+)\)"#
    )
    private static let modelStripRegexes: [NSRegularExpression] = [
        #"(?i):free$"#,
        #"(?i)\s*\((?:low|medium|high|xhigh|max|free)\)$"#,
        #"(?i)-(?:xhigh|high|medium|low|free)$"#,
        #"(?i)^(?:gemini[\s-]*(?:\d+(?:\.\d+)?)?[\s-]*)"#,
        #"(?i)^(?:claude[\s-]*)"#,
        #"(?i)^(?:gpt[\s-]*(?:\d+(?:\.\d+)?)?[\s-]*)"#,
        #"(?i)^(?:deepseek[\s-]*)"#,
        #"(?i)^(?:nvidia[\s-]*|qwen[\s-]*|openai[\s-]*|anthropic[\s-]*|google[\s-]*)"#,
    ].compactMap { try? NSRegularExpression(pattern: $0) }
    private static let modelVersionDashRegex: NSRegularExpression? = try? NSRegularExpression(
        pattern: #"(\d)-(\d)"#
    )

    static func normalizeOtp(_ raw: String) -> String? {
        let digits = raw.filter { !$0.isWhitespace && $0 != "-" }
        guard digits.count == 8, digits.allSatisfy({ $0.isNumber }) else { return nil }
        return digits
    }

    static func formatOtp(_ otp: String) -> String {
        guard let d = normalizeOtp(otp) else { return otp }
        let idx = d.index(d.startIndex, offsetBy: 4)
        return "\(d[..<idx])  \(d[idx...])"
    }

    static func parsePairing(_ raw: String) -> PairingPayload? {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed.count >= 16, trimmed.count <= 768 else { return nil }
        guard let comps = URLComponents(string: trimmed),
              comps.scheme?.lowercased() == "cockpit",
              comps.host?.lowercased() == "pair" else {
            return nil
        }
        let items = comps.queryItems ?? []
        func param(_ name: String) -> String? {
            items.first(where: { $0.name == name })?.value?.trimmingCharacters(in: .whitespacesAndNewlines)
        }
        if let v = param("v"), v != "1", v != "2" { return nil }
        guard let rawUrl = param("url"), let address = CockpitTransport.validNode(rawUrl),
              let rawOtp = param("otp"), let otp = normalizeOtp(rawOtp) else {
            return nil
        }
        let host = param("host").flatMap { $0.isEmpty ? nil : $0 }
        let relay = param("relay").flatMap { CockpitTransport.validNode($0) }
        return PairingPayload(url: address, otp: otp, host: host, relayUrl: relay)
    }

    static func stripRemotePrefix(_ raw: String) -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if let regex = remotePrefixRegex {
            let ns = trimmed as NSString
            if let match = regex.firstMatch(in: trimmed, range: NSRange(location: 0, length: ns.length)) {
                return ns.substring(from: match.range.length)
            }
        }
        return trimmed
    }

    static func cleanThreadTitle(_ raw: String, turns: [ChatTurn] = []) -> String {
        let stripped = stripRemotePrefix(raw).trimmingCharacters(in: .whitespacesAndNewlines)
        if !stripped.isEmpty { return stripped }
        for turn in turns where turn.isUser {
            let body = stripRemotePrefix(turn.text)
                .components(separatedBy: .newlines)
                .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
                .first { !$0.isEmpty } ?? ""
            if !body.isEmpty {
                return body.count > 48 ? String(body.prefix(48)) + "…" : body
            }
        }
        return uiText("New chat", "Nuevo chat")
    }

    static func cleanDeviceName(_ raw: String) -> String {
        var base = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if base.hasPrefix("Cockpit · ") { base = String(base.dropFirst("Cockpit · ".count)) }
        if base.hasPrefix("cockpit · ") { base = String(base.dropFirst("cockpit · ".count)) }
        if let regex = uuidSuffixRegex {
            let ns = base as NSString
            base = regex.stringByReplacingMatches(in: base, range: NSRange(location: 0, length: ns.length), withTemplate: "")
        }
        let cleaned = base.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleaned.isEmpty else { return "" }
        return cleaned.count > 22 ? String(cleaned.prefix(21)) + "…" : cleaned
    }

    static func formatCompactTokens(_ total: Int64) -> String {
        if total >= 1_000_000 {
            return String(format: "%.1fM tok", Double(total) / 1_000_000.0)
        }
        if total >= 1_000 {
            return String(format: "%.1fk tok", Double(total) / 1_000.0)
        }
        return "\(total) tok"
    }

    static func parseMessageBlocks(_ raw: String) -> [MessageBlock] {
        var blocks: [MessageBlock] = []
        var textBuf: [String] = []
        var codeBuf: [String] = []
        var inCode = false
        var codeLang = ""
        var nextId = 0

        func flushText() {
            let joined = textBuf.joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
            if !joined.isEmpty {
                blocks.append(.text(id: nextId, content: joined))
                nextId += 1
            }
            textBuf.removeAll()
        }

        for line in raw.components(separatedBy: .newlines) {
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            if trimmed.hasPrefix("```") {
                if !inCode {
                    flushText()
                    inCode = true
                    codeLang = String(trimmed.dropFirst(3)).trimmingCharacters(in: .whitespaces)
                    codeBuf.removeAll()
                } else {
                    blocks.append(.code(id: nextId, lang: codeLang, content: codeBuf.joined(separator: "\n")))
                    nextId += 1
                    inCode = false
                    codeLang = ""
                    codeBuf.removeAll()
                }
            } else if inCode {
                codeBuf.append(line)
            } else {
                textBuf.append(line)
            }
        }
        if inCode && !codeBuf.isEmpty {
            blocks.append(.code(id: nextId, lang: codeLang, content: codeBuf.joined(separator: "\n")))
        } else {
            flushText()
        }
        return blocks
    }

    static func extractImagePaths(
        text: String,
        attachments: [String],
        modifiedFiles: [ModifiedFileInfo] = []
    ) -> [String] {
        var seen = Set<String>()
        var result: [String] = []

        func appendIfImage(_ raw: String) {
            let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !trimmed.isEmpty, let extRe = imageExtRegex else { return }
            let ns = trimmed as NSString
            guard extRe.firstMatch(in: trimmed, range: NSRange(location: 0, length: ns.length)) != nil,
                  seen.insert(trimmed).inserted else { return }
            result.append(trimmed)
        }

        attachments.forEach(appendIfImage)
        modifiedFiles.forEach { appendIfImage($0.path) }
        if let regex = markdownImageRegex {
            let nsText = text as NSString
            let matches = regex.matches(in: text, range: NSRange(location: 0, length: nsText.length))
            for m in matches where m.numberOfRanges >= 2 {
                appendIfImage(nsText.substring(with: m.range(at: 1)))
            }
        }
        return result
    }

    static func formatFileSize(_ bytes: Int64) -> String {
        if bytes <= 0 { return "" }
        if bytes >= 1_048_576 {
            return String(format: "%.1f MB", Double(bytes) / 1_048_576.0)
        }
        if bytes >= 1024 {
            return "\(max(1, bytes / 1024)) KB"
        }
        return "\(bytes) B"
    }

    /// Acorta nombres largos de modelos IA para mostrarlos limpios en retrato (1:1 con Android).
    static func shortModelDisplayName(_ raw: String) -> String {
        var s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !s.isEmpty else { return "" }
        if let last = s.split(separator: "/").last { s = String(last) }
        for re in modelStripRegexes {
            let ns = s as NSString
            s = re.stringByReplacingMatches(in: s, range: NSRange(location: 0, length: ns.length), withTemplate: "")
        }
        s = s.trimmingCharacters(in: CharacterSet(charactersIn: "-_ "))
        if s.isEmpty {
            return String((raw.split(separator: "/").last.map(String.init) ?? raw).prefix(12))
        }
        if let verRe = modelVersionDashRegex {
            let ns = s as NSString
            s = verRe.stringByReplacingMatches(in: s, range: NSRange(location: 0, length: ns.length), withTemplate: "$1.$2")
        }
        s = s.replacingOccurrences(of: "-", with: " ")
        let words = s.split(whereSeparator: { $0.isWhitespace }).map { part -> String in
            let w = String(part)
            guard let first = w.first, !first.isNumber else { return w }
            return first.uppercased() + w.dropFirst()
        }
        return String(words.joined(separator: " ").prefix(13))
    }

    /// Convierte enlaces `[archivo](file://...)` en chips de código en línea `` `archivo` ``.
    static func cleanMarkdownLinks(_ raw: String) -> String {
        guard raw.contains("file://"), let regex = markdownFileLinkRegex else {
            return raw
        }
        let range = NSRange(location: 0, length: (raw as NSString).length)
        return regex.stringByReplacingMatches(in: raw, range: range, withTemplate: "`$1`")
    }
}
