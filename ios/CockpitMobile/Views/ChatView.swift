import SwiftUI
import UIKit

/// Vista de conversación en vivo: burbujas del usuario, respuestas Markdown + bloques de código
/// copiables, imágenes adjuntas autenticadas, pensamiento plegable, subagentes y archivos modificados.
struct ChatView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var petTouched = false
    @State private var playingThread: String?
    @State private var fullscreenImage: UIImage?

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 12) {
                    if store.localAiMode {
                        localAiTranscript
                    } else {
                        remoteTranscript
                    }
                    Color.clear.frame(height: 6).id("chat-bottom")
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 10)
            }
            .onChange(of: scrollFingerprint) { _ in
                withAnimation(.easeOut(duration: 0.18)) {
                    proxy.scrollTo("chat-bottom", anchor: .bottom)
                }
            }
        }
        .overlay {
            if !reduceMotion, !store.localAiMode, let thread = store.activeThread,
               playingThread == thread.id, let encoded = thread.assistantIcon,
               let data = Data(base64Encoded: encoded), let image = UIImage(data: data) {
                ChatPet(image: image)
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
                Text("IA local en el teléfono")
                    .font(.system(size: 18, weight: .bold))
                    .foregroundColor(CockpitTheme.ink)
                Text("Usa ☰ para crear o cambiar de chat, o ✕ arriba a la derecha para salir.")
                    .font(.system(size: 13))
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
                        onOpenImage: { fullscreenImage = $0 }
                    )
                }
            }
        }
    }

    @ViewBuilder
    private var remoteTranscript: some View {
        let turns = store.activeThread?.turns ?? []
        if let thread = store.activeThread, let name = thread.assistant {
            HStack(spacing: 10) {
                if let encoded = thread.assistantIcon, let data = Data(base64Encoded: encoded),
                   let image = UIImage(data: data) {
                    let side: CGFloat = turns.isEmpty ? 96 : 44
                    Button {
                        petTouched = true
                        if !reduceMotion {
                            playingThread = playingThread == thread.id ? nil : thread.id
                        }
                    } label: {
                        Image(uiImage: image).interpolation(.none).resizable()
                            .frame(width: side, height: side)
                            .offset(y: petTouched && !reduceMotion ? -6 : 0)
                            .overlay(alignment: .topTrailing) {
                                if petTouched {
                                    Image(systemName: "heart.fill").foregroundColor(.pink)
                                }
                            }
                            .background(RadialGradient(colors: [Color.accentColor.opacity(0.18), .clear],
                                                       center: .center, startRadius: 0, endRadius: side * 0.55))
                            .animation(reduceMotion ? nil : .spring(response: 0.32), value: petTouched)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Acariciar a \(name)")
                    .accessibilityHint(reduceMotion ? "" : (playingThread == thread.id
                        ? "Toca para detener el juego" : "Toca para jugar por los bordes del chat"))
                    .task(id: petTouched) {
                        guard petTouched else { return }
                        try? await Task.sleep(nanoseconds: 950_000_000)
                        if !Task.isCancelled { petTouched = false }
                    }
                } else {
                    Text(thread.assistantEmoji ?? "✦").font(.title)
                }
                VStack(alignment: .leading, spacing: 3) {
                    Text(name).font(.headline).foregroundColor(CockpitTheme.ink)
                    Text(thread.running ? "Trabajando…" : "Asistente personal")
                        .font(.caption).foregroundColor(CockpitTheme.muted)
                }
            }
            .frame(maxWidth: .infinity, alignment: turns.isEmpty ? .center : .leading)
        }
        if turns.isEmpty {
            VStack(spacing: 6) {
                Text(store.isPendingNewThread ? "¿En qué te ayudo?" : "Listo para empezar")
                    .font(.system(size: 18, weight: .bold))
                    .foregroundColor(CockpitTheme.ink)
                Text("Escribe abajo o abre ☰ para ver tus chats y proyectos.")
                    .font(.system(size: 13))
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
                    .font(.system(size: 15))
                    .foregroundColor(CockpitTheme.ink)
                    .textSelection(.enabled)
                    .padding(.horizontal, 14)
                    .padding(.vertical, 10)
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
                        .font(.system(size: 12, weight: .bold))
                        .foregroundColor(CockpitTheme.muted)
                }
            }

            if let warning = turn.activity.last(where: { $0.hasPrefix("⚠ ") }) {
                Text(warning).font(.caption).foregroundColor(CockpitTheme.muted)
            }
            if proMode && !turn.activity.isEmpty {
                DisclosureGroup("Actividad reciente") {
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
                        Text(info).font(.system(size: 13)).foregroundColor(CockpitTheme.muted)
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
                                .font(.system(size: 12))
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
                            .font(.system(size: 12))
                            .foregroundColor(CockpitTheme.muted)
                            .textSelection(.enabled)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 4)
                    }
                }
            }

            if !turn.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                let streaming = !store.localAiMode && store.activeThread?.running == true
                    && store.activeThread?.turns.last?.id == turn.id
                let choices = streaming || turn.error != nil ? nil : ReplyChoices(turn.text)
                ForEach(PairingHelpers.parseMessageBlocks(choices?.before ?? turn.text)) { block in
                    switch block {
                    case .text(_, let content):
                        MarkdownProseText(raw: content)
                    case .code(_, let lang, let code):
                        CodeBlockCard(lang: lang, code: code) {
                            UIPasteboard.general.string = code
                            store.showToast("Código copiado")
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
                Text("Pensando…").font(.system(size: 14)).foregroundColor(CockpitTheme.muted)
            }

            if !turn.subagents.isEmpty {
                subagentsSection
            }

            if proMode && !turn.modifiedFiles.isEmpty {
                modifiedFilesSection
            }

            if let err = turn.error, !err.isEmpty {
                Text(err)
                    .font(.system(size: 13))
                    .foregroundColor(CockpitTheme.dangerRed)
                    .textSelection(.enabled)
                    .padding(10)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(CockpitTheme.dangerTint)
                    .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.dangerRed, lineWidth: 1))
                    .cornerRadius(10)
            }
        }
        .padding(.vertical, 4)
    }

    private var thinkingSummary: String {
        var parts: [String] = [turn.steps > 0 ? "\(turn.steps) pasos" : "Pensamiento"]
        if turn.tokens > 0 { parts.append(PairingHelpers.formatCompactTokens(turn.tokens)) }
        return parts.joined(separator: " · ")
    }

    private var subagentsSection: some View {
        VStack(alignment: .leading, spacing: 6) {
            let label = turn.subagents.count == 1
                ? "\(turn.subagents[0].model.isEmpty ? "1 subagente" : turn.subagents[0].model) · \(turn.subagents[0].status)"
                : "\(turn.subagents.count) subagentes · Listo"
            Button {
                showSubagents.toggle()
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: "square.stack.3d.up").font(.system(size: 12))
                    Text(label).font(.system(size: 12))
                    Image(systemName: showSubagents ? "chevron.down" : "chevron.right").font(.system(size: 11))
                }
                .foregroundColor(CockpitTheme.muted)
                .padding(.horizontal, 10)
                .padding(.vertical, 6)
                .background(CockpitTheme.card)
                .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                .cornerRadius(12)
            }
            if showSubagents {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(turn.subagents) { s in
                        HStack {
                            Text([s.model, String(s.title.prefix(48))].filter { !$0.isEmpty }.joined(separator: " · "))
                                .font(.system(size: 12))
                                .foregroundColor(CockpitTheme.ink)
                                .lineLimit(1)
                            Spacer()
                            Text(s.status).font(.system(size: 11)).foregroundColor(CockpitTheme.muted)
                        }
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
                Text("Archivos modificados · \(turn.modifiedFiles.count)")
                    .font(.system(size: 12, weight: .bold))
                    .foregroundColor(CockpitTheme.ink)
            }
            ForEach(turn.modifiedFiles.prefix(6)) { mf in
                HStack(spacing: 8) {
                    Text(mf.name)
                        .font(.system(size: 12, design: .monospaced))
                        .foregroundColor(CockpitTheme.ink)
                        .lineLimit(1)
                    Text(mf.path)
                        .font(.system(size: 11))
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

private struct MarkdownProseText: View {
    let raw: String
    var body: some View {
        let cleaned = PairingHelpers.cleanMarkdownLinks(raw)
        if let attr = try? AttributedString(markdown: cleaned, options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace)) {
            Text(attr)
                .font(.system(size: 15))
                .foregroundColor(CockpitTheme.ink)
                .lineSpacing(3)
                .textSelection(.enabled)
        } else {
            Text(cleaned)
                .font(.system(size: 15))
                .foregroundColor(CockpitTheme.ink)
                .lineSpacing(3)
                .textSelection(.enabled)
        }
    }
}

private struct CodeBlockCard: View {
    let lang: String
    let code: String
    let onCopy: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text(lang.isEmpty ? "código" : lang)
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundColor(CockpitTheme.dim)
                Spacer()
                Button(action: onCopy) {
                    HStack(spacing: 4) {
                        Image(systemName: "doc.on.doc").font(.system(size: 11))
                        Text("Copiar").font(.system(size: 11, weight: .medium))
                    }
                    .foregroundColor(CockpitTheme.accent)
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 6)

            ScrollView(.horizontal, showsIndicators: false) {
                Text(code)
                    .font(.system(size: 13, design: .monospaced))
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
