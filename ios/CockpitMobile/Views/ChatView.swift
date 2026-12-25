import SwiftUI
import UIKit

private enum AssistantIconCache {
    static let cache: NSCache<NSString, UIImage> = {
        let c = NSCache<NSString, UIImage>()
        c.countLimit = 16
        return c
    }()

    static func image(for encoded: String) -> UIImage? {
        let key = encoded as NSString
        if let hit = cache.object(forKey: key) { return hit }
        guard let data = Data(base64Encoded: encoded), let img = UIImage(data: data) else { return nil }
        cache.setObject(img, forKey: key)
        return img
    }
}

/// Vista de conversación en vivo: burbujas del usuario, respuestas Markdown + bloques de código
/// copiables, imágenes adjuntas autenticadas, pensamiento plegable, subagentes y archivos modificados.
struct ChatView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    var reading = ChatReading()
    var playingThread: String?
    @State private var fullscreenImage: UIImage?

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: reading.spacing) {
                    if store.localAiMode {
                        localAiTranscript
                    } else {
                        remoteTranscript
                    }
                    Color.clear.frame(height: 6).id("chat-bottom")
                }
                .font(reading.messageFont)
                .padding(.horizontal, 16)
                .padding(.vertical, 10)
            }
            .onChange(of: scrollFingerprint) { _ in
                withAnimation(reduceMotion ? nil : .easeOut(duration: 0.18)) {
                    proxy.scrollTo("chat-bottom", anchor: .bottom)
                }
            }
        }
        .overlay {
            if !reduceMotion, !store.localAiMode, let thread = store.activeThread,
               playingThread == thread.id, let encoded = thread.assistantIcon,
               let image = AssistantIconCache.image(for: encoded) {
                ChatPet(image: image, strideSheet: thread.assistantStride)
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
            }
        }
        .fullScreenCover(isPresented: Binding(
            get: { fullscreenImage != nil },
            set: { if !$0 { fullscreenImage = nil } }
        )) {
            if let img = fullscreenImage {
                ZStack(alignment: .topTrailing) {
                    Color.black.ignoresSafeArea()
                    Image(uiImage: img)
                        .resizable()
                        .scaledToFit()
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .accessibilityLabel(uiText("Attached image", "Imagen adjunta"))
                        .onTapGesture { fullscreenImage = nil }
                    Button {
                        fullscreenImage = nil
                    } label: {
                        Image(systemName: "xmark")
                            .font(.system(size: 16, weight: .bold))
                            .foregroundColor(.white)
                            .padding(12)
                            .background(Color.black.opacity(0.6))
                            .clipShape(Circle())
                    }
                    .accessibilityLabel(uiText("Close image", "Cerrar imagen"))
                    .padding()
                }
            }
        }
    }

    private var scrollFingerprint: String {
        if store.localAiMode { return "local-\(store.localTurns.count)" }
        let t = store.activeThread
        return "\(t?.id ?? "")-\(t?.turns.count ?? 0)-\(t?.turns.last?.text.count ?? 0)"
    }

    @ViewBuilder
    private var localAiTranscript: some View {
        if store.localTurns.isEmpty {
            VStack(spacing: 8) {
                CockpitLogoShape()
                    .fill(CockpitTheme.ink)
                    .frame(width: 34, height: 34)
                    .padding(.bottom, 6)
                Text(uiText("Local AI on your phone", "IA local en el teléfono"))
                    .font(.headline.weight(.bold))
                    .foregroundColor(CockpitTheme.ink)
                Text(uiText("Use ☰ to start or switch chats, or ✕ at the top right to exit.", "Usa ☰ para crear o cambiar de chat, o ✕ arriba a la derecha para salir."))
                    .font(.footnote)
                    .foregroundColor(CockpitTheme.muted)
                    .multilineTextAlignment(.center)
            }
            .frame(maxWidth: .infinity)
            .padding(.horizontal, 20)
            .padding(.top, 64)
        } else {
            ForEach(store.localTurns) { turn in
                if turn.isUser {
                    userBubble(text: turn.text, attachments: [])
                } else {
                    AssistantTurnCard(
                        turn: ChatTurn(
                            id: turn.id,
                            isUser: false,
                            text: turn.text,
                            status: nil,
                            error: nil,
                            thinking: nil,
                            model: nil,
                            steps: 0,
                            tokens: 0,
                            attachments: [],
                            modifiedFiles: [],
                            subagents: []
                        ),
                        proMode: store.proMode,
                        answerPadding: reading.answerPadding,
                        onOpenImage: { fullscreenImage = $0 }
                    )
                }
            }
        }
    }

    @ViewBuilder
    private var remoteTranscript: some View {
        let turns = store.activeThread?.turns ?? []
        if turns.isEmpty {
            VStack(spacing: 6) {
                Text(store.isPendingNewThread ? uiText("How can I help?", "¿En qué te ayudo?") : uiText("Ready to start", "Listo para empezar"))
                    .font(.headline.weight(.bold))
                    .foregroundColor(CockpitTheme.ink)
                Text(uiText("Type below or open ☰ to see your chats and projects.", "Escribe abajo o abre ☰ para ver tus chats y proyectos."))
                    .font(.footnote)
                    .foregroundColor(CockpitTheme.muted)
                    .multilineTextAlignment(.center)
            }
            .frame(maxWidth: .infinity)
            .padding(.top, 64)
        } else {
            ForEach(turns) { turn in
                if turn.isUser {
                    userBubble(
                        text: PairingHelpers.stripRemotePrefix(turn.text),
                        attachments: turn.attachments
                    )
                } else {
                    AssistantTurnCard(
                        turn: turn,
                        proMode: store.proMode,
                        answerPadding: reading.answerPadding,
                        onOpenImage: { fullscreenImage = $0 }
                    )
                }
            }
        }
    }

    private func userBubble(text: String, attachments: [String]) -> some View {
        let imgs = PairingHelpers.extractImagePaths(text: text, attachments: attachments)
        return VStack(alignment: .trailing, spacing: 8) {
            HStack {
                Spacer(minLength: 48)
                Text(text)
                    .foregroundColor(CockpitTheme.ink)
                    .textSelection(.enabled)
                    .padding(.horizontal, 14)
                    .padding(.vertical, reading.bubblePadding)
                    .background(CockpitTheme.userPillBg)
                    .overlay(RoundedRectangle(cornerRadius: 16).stroke(CockpitTheme.userPillBorder, lineWidth: 1))
                    .cornerRadius(16)
            }
            if !imgs.isEmpty {
                InlineAttachmentsRow(paths: imgs, onTap: { fullscreenImage = $0 })
            }
        }
    }
}

private struct AssistantTurnCard: View {
    @EnvironmentObject var store: CockpitStore
    let turn: ChatTurn
    let proMode: Bool
    let answerPadding: CGFloat
    let onOpenImage: (UIImage) -> Void

    @State private var showThinking = false
    @State private var showSubagents = false

    private var thinkingOrStatus: String? { turn.thinking ?? turn.status }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if let model = turn.model, !model.isEmpty {
                HStack(spacing: 6) {
                    Image(systemName: "sparkles").font(.system(size: 11)).foregroundColor(CockpitTheme.muted)
                    Text(PairingHelpers.shortModelDisplayName(model))
                        .font(.caption.weight(.bold))
                        .foregroundColor(CockpitTheme.muted)
                }
            }

            if let warning = turn.activity.last(where: { $0.hasPrefix("⚠ ") }) {
                Text(warning).font(.caption).foregroundColor(CockpitTheme.muted)
            }
            if proMode && !turn.activity.isEmpty {
                DisclosureGroup(uiText("Recent activity", "Actividad reciente")) {
                    Text(turn.activity.joined(separator: "\n"))
                        .font(.system(.caption, design: .monospaced))
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .textSelection(.enabled)
                }
                .font(.caption)
            }

            let imgs = PairingHelpers.extractImagePaths(text: turn.text, attachments: turn.attachments)
            if !imgs.isEmpty {
                InlineAttachmentsRow(paths: imgs, onTap: onOpenImage)
            }

            if let info = thinkingOrStatus, !info.isEmpty {
                let bodyEmpty = turn.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && turn.error == nil
                if bodyEmpty {
                    HStack(spacing: 6) {
                        ProgressView().scaleEffect(0.7).tint(CockpitTheme.muted)
                        Text(info).font(.footnote).foregroundColor(CockpitTheme.muted)
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 6)
                    .background(CockpitTheme.card)
                    .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                    .cornerRadius(12)
                } else if proMode {
                    Button {
                        showThinking.toggle()
                    } label: {
                        HStack(spacing: 6) {
                            Image(systemName: showThinking ? "chevron.down" : "chevron.right")
                                .font(.system(size: 11, weight: .semibold))
                            Text(thinkingSummary)
                                .font(.caption)
                        }
                        .foregroundColor(CockpitTheme.muted)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 5)
                        .background(CockpitTheme.card)
                        .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                        .cornerRadius(12)
                    }
                    if showThinking {
                        Text(info)
                            .font(.caption)
                            .foregroundColor(CockpitTheme.muted)
                            .textSelection(.enabled)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 4)
                    }
                }
            } else if proMode && (turn.steps > 0 || turn.tokens > 0) {
                let parts = [
                    turn.steps > 0 ? (MobileLanguage.current == .en ? "\(turn.steps) steps" : "\(turn.steps) pasos") : nil,
                    turn.tokens > 0 ? PairingHelpers.formatCompactTokens(turn.tokens) : nil,
                ].compactMap { $0 }.joined(separator: " · ")
                if !parts.isEmpty {
                    Text(parts)
                        .font(.caption2)
                        .foregroundColor(CockpitTheme.muted)
                }
            }

            if !turn.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                let streaming = !store.localAiMode && store.activeThread?.running == true
                    && store.activeThread?.turns.last?.id == turn.id
                let choices = streaming || turn.error != nil ? nil : ReplyChoices.cached(turn.text)
                ForEach(PairingHelpers.parseMessageBlocks(choices?.before ?? turn.text)) { block in
                    switch block {
                    case .text(_, let content):
                        MarkdownProseText(raw: content)
                    case .code(_, let lang, let code):
                        CodeBlockCard(lang: lang, code: code) {
                            UIPasteboard.general.string = code
                            store.showToast(uiText("Code copied", "Código copiado"))
                        }
                    }
                }
                if let choices {
                    ForEach(choices.labels.indices, id: \.self) { index in
                        Button {
                            store.composerText = choices.draft(store.composerText, selecting: index)
                        } label: {
                            Text(verbatim: choices.labels[index])
                                .multilineTextAlignment(.leading)
                                .frame(minHeight: 32)
                        }
                        .buttonStyle(.bordered)
                        .tint(CockpitTheme.accent)
                    }
                    if !choices.after.isEmpty { MarkdownProseText(raw: choices.after) }
                }
            } else if thinkingOrStatus == nil && turn.error == nil {
                Text(uiText("Thinking…", "Pensando…")).font(.subheadline).foregroundColor(CockpitTheme.muted)
            }

            if !turn.subagents.isEmpty {
                subagentsSection
            }

            if proMode && !turn.modifiedFiles.isEmpty {
                modifiedFilesSection
            }

            if let err = turn.error, !err.isEmpty {
                Text(err)
                    .font(.footnote)
                    .foregroundColor(CockpitTheme.dangerRed)
                    .textSelection(.enabled)
                    .padding(10)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(CockpitTheme.dangerTint)
                    .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.dangerRed, lineWidth: 1))
                    .cornerRadius(10)
            }
        }
        .padding(.vertical, answerPadding)
    }

    private var thinkingSummary: String {
        var parts: [String] = [turn.steps > 0 ? uiText("\(turn.steps) steps", "\(turn.steps) pasos") : uiText("Thinking", "Pensamiento")]
        if turn.tokens > 0 { parts.append(PairingHelpers.formatCompactTokens(turn.tokens)) }
        return parts.joined(separator: " · ")
    }

    private func statusLabel(_ status: String) -> String {
        switch status {
        case "Trabajando", "Working": return uiText("Working", "Trabajando")
        case "Listo", "Ready": return uiText("Ready", "Listo")
        case "Interrumpido", "Interrupted": return uiText("Interrupted", "Interrumpido")
        case "": return uiText("Unknown", "Sin estado")
        default: return status
        }
    }

    private var subagentLabel: String {
        if turn.subagents.count == 1, let agent = turn.subagents.first {
            let name = agent.model.isEmpty ? uiText("1 subagent", "1 subagente") : agent.model
            return "\(name) · \(statusLabel(agent.status))"
        }
        let total = turn.subagents.count
        let ready = turn.subagents.filter { $0.status == "Listo" || $0.status == "Ready" }.count
        return uiText("Subagents ready · \(ready)/\(total)", "Subagentes listos · \(ready)/\(total)")
    }

    private var subagentsSection: some View {
        VStack(alignment: .leading, spacing: 6) {
            Button {
                showSubagents.toggle()
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: "square.stack.3d.up").font(.system(size: 12))
                    Text(subagentLabel).font(.caption)
                    Image(systemName: showSubagents ? "chevron.down" : "chevron.right").font(.system(size: 11))
                }
                .foregroundColor(CockpitTheme.muted)
                .padding(.horizontal, 10)
                .padding(.vertical, 6)
                .background(CockpitTheme.card)
                .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                .cornerRadius(12)
                .frame(minHeight: 44)
                .contentShape(Rectangle())
            }
            .accessibilityValue(Text(showSubagents ? uiText("Expanded", "Desplegado") : uiText("Collapsed", "Contraído")))
            if showSubagents {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(turn.subagents) { s in
                        let name = [s.model, s.title].filter { !$0.isEmpty }.joined(separator: " · ")
                        VStack(alignment: .leading, spacing: 2) {
                            Text(name.isEmpty ? uiText("Subagent", "Subagente") : name)
                                .font(.caption)
                                .foregroundColor(CockpitTheme.ink)
                            Text(statusLabel(s.status)).font(.caption2).foregroundColor(CockpitTheme.muted)
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
                .padding(10)
                .background(CockpitTheme.codeBg)
                .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                .cornerRadius(12)
            }
        }
    }

    private var modifiedFilesSection: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Image(systemName: "doc.text.magnifyingglass").font(.system(size: 12)).foregroundColor(CockpitTheme.muted)
                Text(uiText("Modified files · \(turn.modifiedFiles.count)", "Archivos modificados · \(turn.modifiedFiles.count)"))
                    .font(.caption.weight(.bold))
                    .foregroundColor(CockpitTheme.ink)
            }
            ForEach(turn.modifiedFiles.prefix(6)) { mf in
                HStack(spacing: 8) {
                    Text(mf.name)
                        .font(.system(.caption, design: .monospaced))
                        .foregroundColor(CockpitTheme.ink)
                        .lineLimit(1)
                    Text(mf.path)
                        .font(.caption2)
                        .foregroundColor(CockpitTheme.dim)
                        .lineLimit(1)
                        .truncationMode(.head)
                }
            }
        }
        .padding(11)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(CockpitTheme.card)
        .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
        .cornerRadius(12)
    }
}

private final class CachedMarkdownBox {
    let attributed: AttributedString?
    let cleaned: String
    init(attributed: AttributedString?, cleaned: String) {
        self.attributed = attributed
        self.cleaned = cleaned
    }
}

private struct MarkdownProseText: View {
    private static let cache: NSCache<NSString, CachedMarkdownBox> = {
        let c = NSCache<NSString, CachedMarkdownBox>()
        c.countLimit = 128
        return c
    }()

    let raw: String

    private func parsed() -> CachedMarkdownBox {
        let key = raw as NSString
        if raw.count <= 16_000, let hit = Self.cache.object(forKey: key) {
            return hit
        }
        let cleaned = PairingHelpers.cleanMarkdownLinks(raw)
        let attr = try? AttributedString(
            markdown: cleaned,
            options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace)
        )
        let box = CachedMarkdownBox(attributed: attr, cleaned: cleaned)
        if raw.count <= 16_000 {
            Self.cache.setObject(box, forKey: key)
        }
        return box
    }

    var body: some View {
        let entry = parsed()
        if let attr = entry.attributed {
            Text(attr)
                .foregroundColor(CockpitTheme.ink)
                .lineSpacing(3)
                .textSelection(.enabled)
        } else {
            Text(entry.cleaned)
                .foregroundColor(CockpitTheme.ink)
                .lineSpacing(3)
                .textSelection(.enabled)
        }
    }
}

private struct CodeBlockCard: View {
    var reading = ChatReading()
    let lang: String
    let code: String
    let onCopy: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text(lang.isEmpty ? uiText("code", "código") : lang)
                    .font(.system(.caption2, design: .monospaced))
                    .foregroundColor(CockpitTheme.dim)
                Spacer()
                Button(action: onCopy) {
                    HStack(spacing: 4) {
                        Image(systemName: "doc.on.doc").font(.system(size: 11))
                        Text(uiText("Copy", "Copiar")).font(.caption2.weight(.medium))
                    }
                    .foregroundColor(CockpitTheme.accent)
                    .frame(minWidth: 44, minHeight: 44)
                    .contentShape(Rectangle())
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 6)

            ScrollView(.horizontal, showsIndicators: false) {
                Text(code)
                    .font(reading.codeFont)
                    .foregroundColor(CockpitTheme.ink)
                    .textSelection(.enabled)
                    .padding(.horizontal, 10)
                    .padding(.bottom, 10)
            }
        }
        .background(CockpitTheme.codeBg)
        .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.border, lineWidth: 1))
        .cornerRadius(10)
    }
}

private struct InlineAttachmentsRow: View {
    @EnvironmentObject var store: CockpitStore
    let paths: [String]
    let onTap: (UIImage) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            ForEach(paths.prefix(4), id: \.self) { path in
                RemoteAttachmentImage(path: path, onTap: onTap)
            }
        }
    }
}

private struct RemoteAttachmentImage: View {
    @EnvironmentObject var store: CockpitStore
    let path: String
    let onTap: (UIImage) -> Void
    @State private var image: UIImage?
    @State private var loaded = false

    var body: some View {
        Group {
            if let image {
                Image(uiImage: image)
                    .resizable()
                    .scaledToFit()
                    .frame(maxHeight: 240)
                    .cornerRadius(10)
                    .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.border, lineWidth: 1))
                    .onTapGesture { onTap(image) }
                    .accessibilityAddTraits(.isButton)
                    .accessibilityLabel(uiText("Open attached image", "Abrir imagen adjunta"))
            } else if !loaded {
                RoundedRectangle(cornerRadius: 10)
                    .fill(CockpitTheme.codeBg)
                    .frame(height: 120)
                    .overlay(ProgressView().tint(CockpitTheme.muted))
            }
        }
        .task(id: path) {
            guard !loaded, let target = store.node else { return }
            image = await store.transport.fetchAttachmentImage(target: target, rawPath: path)
            loaded = true
        }
    }
}
