import Foundation

/// Instantánea decodificada de `GET /v1/state` para alimentar todas las vistas SwiftUI.
struct ParsedSnapshot: Equatable {
    var host: String = ""
    var assistantEditor = false
    var activeThreadId: String = ""
    var resources: String = ""
    var threads: [ChatThread] = []
    var projects: [String] = []
    var models: [ConnectedModelOpt] = []
    var quotas: [QuotaInfo] = []
    var usageLines: [String] = []
    var theme: RemoteThemeState?
    var activeSpaceId: Int?
    var spaces: [RemoteSpaceItem] = []
    var userProfile: RemoteUserProfile?
    var cloudAuth: RemoteCloudAuthConfig?
}

enum SnapshotParser {
    static func parse(_ json: [String: Any]) -> ParsedSnapshot {
        var snap = ParsedSnapshot()
        snap.assistantEditor = json["assistant_editor"] as? Bool ?? false
        snap.host = (json["host"] as? String) ?? ""
        snap.activeThreadId = (json["active"] as? String) ?? ""
        snap.resources = (json["resources"] as? String) ?? ""

        if let t = json["theme"] as? [String: Any],
           let tid = (t["id"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines),
           !tid.isEmpty {
            let mono = (t["monochrome_accent"] as? Bool) ?? false
            let glass = (t["glass"] as? Bool) ?? true
            let pct = (t["glass_opacity_pct"] as? NSNumber)?.intValue ?? 55
            snap.theme = RemoteThemeState(id: tid, monochromeAccent: mono, glass: glass, glassOpacityPct: pct)
        }

        snap.activeSpaceId = (json["active_space_id"] as? NSNumber)?.intValue
        if let arr = json["spaces"] as? [[String: Any]] {
            snap.spaces = arr.compactMap { s -> RemoteSpaceItem? in
                let name = ((s["name"] as? String) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
                guard !name.isEmpty else { return nil }
                let sid = (s["id"] as? NSNumber)?.intValue
                let icon = (s["icon"] as? String) ?? ""
                let mode = ((s["mode"] as? String) ?? "chat").trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
                return RemoteSpaceItem(
                    id: sid.map { "space-\($0)" } ?? "mode-\(mode)-\(name)",
                    spaceId: sid,
                    name: name,
                    icon: icon,
                    mode: mode
                )
            }
        }

        if let up = json["user_profile"] as? [String: Any] {
            let dn = ((up["display_name"] as? String) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            let em = ((up["account_email"] as? String) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            if !dn.isEmpty || !em.isEmpty {
                snap.userProfile = RemoteUserProfile(displayName: dn, accountEmail: em)
            }
        }

        if let ca = json["cloud_auth"] as? [String: Any],
           let url = (ca["supabase_url"] as? String)?.trimmingCharacters(in: CharacterSet(charactersIn: "/ \n\t")),
           let key = (ca["supabase_key"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines),
           url.hasPrefix("https://"),
           key.count >= 20,
           !key.hasPrefix("sb_secret_"),
           !key.contains("service_role") {
            snap.cloudAuth = RemoteCloudAuthConfig(supabaseUrl: url, supabaseKey: key)
        }

        if let arr = json["projects"] as? [[String: Any]] {
            snap.projects = arr.compactMap { ($0["name"] as? String)?.trimmingCharacters(in: .whitespaces) }
                .filter { !$0.isEmpty }
        }

        if let arr = json["usage"] as? [Any] {
            snap.usageLines = arr.compactMap { ($0 as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) }
                .filter { !$0.isEmpty }
        }

        if let arr = json["models"] as? [[String: Any]] {
            snap.models = arr.compactMap { m in
                let id = ((m["id"] as? String) ?? "").trimmingCharacters(in: .whitespaces)
                if id.isEmpty || id.hasPrefix("opencode-go/") || id.caseInsensitiveCompare("groq/qwen/qwen3.8-27b") == .orderedSame {
                    return nil
                }
                let rawLabel = (m["label"] as? String) ?? ""
                let label = rawLabel.isEmpty ? id : rawLabel
                let prov = ((m["provider"] as? String).flatMap { $0.isEmpty ? nil : $0 })
                    ?? ((m["kind"] as? String).flatMap { $0.isEmpty ? nil : $0 })
                    ?? uiText("AI", "IA")
                let free = (m["free"] as? Bool) ?? false
                let rem = (m["remaining_pct"] as? NSNumber)?.intValue
                return ConnectedModelOpt(id: id, label: label, provider: prov, free: free, remainingPct: rem)
            }
        }

        if let arr = json["quotas"] as? [[String: Any]] {
            snap.quotas = arr.compactMap { q in
                let name = (q["name"] as? String) ?? ""
                guard !name.isEmpty else { return nil }
                let rem = (q["remaining_pct"] as? NSNumber)?.intValue
                return QuotaInfo(name: name, remainingPct: rem)
            }
        }

        if let arr = json["threads"] as? [[String: Any]] {
            snap.threads = arr.map { t in
                let tid = (t["id"] as? String) ?? UUID().uuidString
                let rawTitle = (t["title"] as? String) ?? ""
                let title = rawTitle.isEmpty ? uiText("Untitled chat", "Chat sin título") : rawTitle
                let project = (t["project"] as? String) ?? ""
                let projectPath = (t["project_path"] as? String) ?? ""
                let pinned = (t["pinned"] as? Bool) ?? false
                let running = (t["running"] as? Bool) ?? false
                let queued = (t["queued"] as? NSNumber)?.intValue ?? 0
                let model = (t["model"] as? String) ?? ""

                let rawTurns = (t["turns"] as? [[String: Any]]) ?? []
                let turns: [ChatTurn] = rawTurns.enumerated().map { idx, turn in
                    let isUser = (turn["user"] as? Bool) ?? false
                    let text = (turn["text"] as? String) ?? ""
                    let status = nonNullString(turn["status"])
                    let error = nonNullString(turn["error"])
                    let thinking = nonNullString(turn["thinking"])
                    let turnModel = nonNullString(turn["model"])
                    let turnProvider = nonNullString(turn["provider"])
                    let steps = (turn["steps"] as? NSNumber)?.intValue ?? 0
                    let tokens = (turn["tokens"] as? NSNumber)?.int64Value ?? 0
                    let attachments = (turn["attachments"] as? [Any])?.compactMap { $0 as? String } ?? []
                    let attFiles = ((turn["attachment_files"] as? [[String: Any]]) ?? []).compactMap { af -> AttachmentFileInfo? in
                        let path = (af["path"] as? String) ?? ""
                        guard !path.isEmpty else { return nil }
                        let name = ((af["name"] as? String).flatMap { $0.isEmpty ? nil : $0 }) ?? path
                        let isImage = (af["is_image"] as? Bool) ?? false
                        let sizeBytes = (af["size_bytes"] as? NSNumber)?.int64Value ?? 0
                        return AttachmentFileInfo(name: name, path: path, isImage: isImage, sizeBytes: sizeBytes)
                    }
                    let analyzedFiles = ((turn["analyzed_files"] as? [[String: Any]]) ?? []).compactMap { af -> AnalyzedFileInfo? in
                        let path = (af["path"] as? String) ?? ""
                        guard !path.isEmpty else { return nil }
                        let name = ((af["name"] as? String).flatMap { $0.isEmpty ? nil : $0 }) ?? path
                        return AnalyzedFileInfo(name: name, path: path)
                    }
                    let modFiles = ((turn["modified_files"] as? [[String: Any]]) ?? []).compactMap { mf -> ModifiedFileInfo? in
                        let path = (mf["path"] as? String) ?? ""
                        guard !path.isEmpty else { return nil }
                        let name = ((mf["name"] as? String).flatMap { $0.isEmpty ? nil : $0 }) ?? path
                        let summary = nonNullString(mf["summary"])
                        let added = (mf["added"] as? NSNumber)?.intValue ?? 0
                        let removed = (mf["removed"] as? NSNumber)?.intValue ?? 0
                        let diffLines = (mf["diff_lines"] as? [Any])?.compactMap { $0 as? String } ?? []
                        return ModifiedFileInfo(
                            name: name,
                            path: path,
                            summary: summary,
                            added: added,
                            removed: removed,
                            diffLines: diffLines
                        )
                    }
                    let taskPlan: TaskPlanInfo? = {
                        guard let tp = turn["task_plan"] as? [String: Any] else { return nil }
                        let steps = ((tp["steps"] as? [[String: Any]]) ?? []).enumerated().compactMap { offset, s -> TaskStepInfo? in
                            let title = ((s["title"] as? String) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
                            guard !title.isEmpty else { return nil }
                            let status = (s["status"] as? String) ?? "pending"
                            return TaskStepInfo(id: offset, title: title, status: status)
                        }
                        let total = (tp["total"] as? NSNumber)?.intValue ?? steps.count
                        let done = (tp["done"] as? NSNumber)?.intValue ?? steps.filter { $0.status == "completed" }.count
                        guard total > 0 || !steps.isEmpty else { return nil }
                        return TaskPlanInfo(title: nonNullString(tp["title"]), done: done, total: max(total, steps.count), steps: steps)
                    }()
                    let subagents = ((turn["subagents"] as? [[String: Any]]) ?? []).enumerated().map { offset, s in
                        SubagentInfo(
                            id: offset,
                            model: (s["model"] as? String) ?? "",
                            title: (s["title"] as? String) ?? "",
                            status: nonNullString(s["status"]) ?? ""
                        )
                    }
                    // A rolling transcript can drop earlier turns between snapshots.
                    let turnID = (turn["id"] as? NSNumber)?.stringValue ?? nonNullString(turn["id"])
                    return ChatTurn(
                        id: turnID.map { "\(tid)-turn-\($0)" } ?? "\(tid)-\(idx)",
                        isUser: isUser,
                        text: text,
                        status: status,
                        error: error,
                        thinking: thinking,
                        model: turnModel,
                        steps: steps,
                        tokens: tokens,
                        attachments: attachments,
                        modifiedFiles: modFiles,
                        subagents: subagents,
                        activity: turn["activity"] as? [String] ?? [],
                        attachmentFiles: attFiles,
                        analyzedFiles: analyzedFiles,
                        taskPlan: taskPlan,
                        provider: turnProvider
                    )
                }
                let tokenUsage: ChatTokenUsage? = (t["token_usage"] as? [String: Any]).map { u in
                    ChatTokenUsage(
                        input: (u["input"] as? NSNumber)?.int64Value ?? 0,
                        output: (u["output"] as? NSNumber)?.int64Value ?? 0,
                        cache: (u["cache"] as? NSNumber)?.int64Value ?? 0,
                        total: (u["total"] as? NSNumber)?.int64Value ?? 0
                    )
                }
                return ChatThread(
                    id: tid,
                    title: PairingHelpers.cleanThreadTitle(title, turns: turns),
                    project: project,
                    projectPath: projectPath,
                    pinned: pinned,
                    running: running,
                    queued: queued,
                    model: model,
                    turns: turns,
                    tokenUsage: tokenUsage,
                    modelId: nonNullString(t["model_id"]),
                    modelLabel: nonNullString(t["model_label"]),
                    modelAuto: t["model_auto"] as? Bool,
                    effort: nonNullString(t["effort"]),
                    profile: nonNullString(t["profile"]),
                    assistant: nonNullString(t["assistant"]),
                    assistantOrder: t["assistant_order"] as? Int ?? 0,
                    assistantAccent: nonNullString(t["assistant_accent"]),
                    assistantStride: nonNullString(t["assistant_stride"]),
                    assistantIcon: nonNullString(t["assistant_icon"]),
                    assistantHead: nonNullString(t["assistant_head"]),
                    assistantGaze: nonNullString(t["assistant_gaze"]),
                    provider: nonNullString(t["provider"]),
                    needsAttention: nonNullString(t["needs_attention"])
                )
            }
        }
        return snap
    }

    static func parseDeviceRequest(_ json: [String: Any]) -> DeviceRequest? {
        guard let arr = json["requests"] as? [[String: Any]], let first = arr.first,
              let id = first["id"] as? String, !id.isEmpty else {
            return nil
        }
        return DeviceRequest(
            id: id,
            kind: (first["kind"] as? String) ?? "approve",
            title: (first["title"] as? String) ?? uiText("Agent request", "Solicitud del agente"),
            body: (first["body"] as? String) ?? "",
            options: (first["options"] as? [String]) ?? []
        )
    }

    private static func nonNullString(_ value: Any?) -> String? {
        guard let s = value as? String else { return nil }
        let trimmed = s.trimmingCharacters(in: .whitespacesAndNewlines)
        return (trimmed.isEmpty || trimmed == "null") ? nil : trimmed
    }
}
