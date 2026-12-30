import SwiftUI
import UIKit

// cockpit-size: Live chat feed, markdown blocks, turn cards, and streaming indicators share scroll anchoring and caches.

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

private struct ChatScrollTopOffsetKey: PreferenceKey {
    static var defaultValue: CGFloat = 0
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) { value = nextValue() }
}

private struct ChatScrollBottomOffsetKey: PreferenceKey {
    static var defaultValue: CGFloat = 0
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) { value = nextValue() }
}

/// Vista de conversación en vivo: burbujas del usuario, respuestas Markdown + bloques de código
/// copiables, imágenes adjuntas autenticadas, pensamiento plegable, subagentes y archivos modificados.
struct ChatView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    var reading = ChatReading()
    var playingThread: String?
    var topInset: CGFloat = 62
    var bottomInset: CGFloat = 112
    @Binding var navBarsHidden: Bool
    @Binding var composerExpanded: Bool
    @State private var lightboxImage: LightboxImageItem?
    @State private var safariUrl: IdentifiableURL?
    @State private var remoteFileTarget: RemoteFileTarget?
    @State private var sharePayload: SharePayload?
    @State private var showScrollToBottom = false
    @State private var lastTopOffset: CGFloat = 0
    @State private var scrollHideAccum: CGFloat = 0
    @State private var bottomOffset: CGFloat = 0
    @State private var ignoreScrollUntil: Date = .distantPast

    init(
        reading: ChatReading = ChatReading(),
        playingThread: String? = nil,
        topInset: CGFloat = 62,
        bottomInset: CGFloat = 112,
        navBarsHidden: Binding<Bool> = .constant(false),
        composerExpanded: Binding<Bool> = .constant(false)
    ) {
        self.reading = reading
        self.playingThread = playingThread
        self.topInset = topInset
        self.bottomInset = bottomInset
        self._navBarsHidden = navBarsHidden
        self._composerExpanded = composerExpanded
    }

    private func handleOpenUrl(_ url: URL) -> OpenURLAction.Result {
        let scheme = url.scheme?.lowercased() ?? ""
        if scheme == "https" || scheme == "http" {
            safariUrl = IdentifiableURL(url: url)
            return .handled
        }
        if scheme == "file" {
            var p = url.path
            if p.count >= 3, p.first == "/", p[p.index(p.startIndex, offsetBy: 2)] == ":" {
                p.removeFirst()
            }
            if !p.isEmpty {
                let name = (p as NSString).lastPathComponent
                remoteFileTarget = RemoteFileTarget(path: p, name: name.isEmpty ? p : name)
                return .handled
            }
        }
        return .systemAction
    }

    var body: some View {
        GeometryReader { viewport in
            ScrollViewReader { proxy in
                ZStack(alignment: .bottom) {
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: reading.spacing) {
                            Color.clear
                                .frame(height: 1)
                                .id("chat-top")
                                .background(
                                    GeometryReader { g in
                                        Color.clear.preference(
                                            key: ChatScrollTopOffsetKey.self,
                                            value: g.frame(in: .named("cockpit-chat-scroll")).minY
                                        )
                                    }
                                )
                            if store.localAiMode {
                                localAiTranscript
                            } else {
                                remoteTranscript
                            }
                            Color.clear
                                .frame(height: 6)
                                .id("chat-bottom")
                                .background(
                                    GeometryReader { g in
                                        Color.clear.preference(
                                            key: ChatScrollBottomOffsetKey.self,
                                            value: g.frame(in: .named("cockpit-chat-scroll")).maxY
                                        )
                                    }
                                )
                        }
                        .font(reading.messageFont)
                        .padding(.horizontal, 16)
                        .padding(.top, topInset)
                        .padding(.bottom, bottomInset)
                    }
                    .coordinateSpace(name: "cockpit-chat-scroll")
                    .onPreferenceChange(ChatScrollBottomOffsetKey.self) { val in
                        bottomOffset = val
                        let awayFromBottom = (val - viewport.size.height) > 140
                        if showScrollToBottom != awayFromBottom {
                            withAnimation(reduceMotion ? nil : .easeOut(duration: 0.20)) {
                                showScrollToBottom = awayFromBottom
                            }
                        }
                    }
                    .onPreferenceChange(ChatScrollTopOffsetKey.self) { topY in
                        if Date() < ignoreScrollUntil {
                            lastTopOffset = topY
                            scrollHideAccum = 0
                            return
                        }
                        let dy = abs(topY - lastTopOffset)
                        lastTopOffset = topY
                        let atTop = topY >= topInset - 14
                        let atBottom = bottomOffset <= viewport.size.height + 24
                        let overflows = (bottomOffset - topY) > viewport.size.height + 64
                        if !overflows || atTop || atBottom {
                            scrollHideAccum = 0
                            if navBarsHidden { navBarsHidden = false }
                            return
                        }
                        scrollHideAccum += dy
                        if scrollHideAccum >= 24 {
                            scrollHideAccum = 0
                            if !composerExpanded && !navBarsHidden {
                                navBarsHidden = true
                            }
                        }
                    }
                    .simultaneousGesture(
                        TapGesture().onEnded {
                            if navBarsHidden { navBarsHidden = false }
                            if composerExpanded && store.composerDraft.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                                UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
                                composerExpanded = false
                            }
                        }
                    )
                    .environment(\.openURL, OpenURLAction(handler: handleOpenUrl))
                    .onChange(of: scrollFingerprint) { _ in
                        ignoreScrollUntil = Date().addingTimeInterval(0.35)
                        withAnimation(reduceMotion ? nil : .easeOut(duration: 0.18)) {
                            proxy.scrollTo("chat-bottom", anchor: .bottom)
                        }
                    }

                    if showScrollToBottom {
                        Button {
                            ignoreScrollUntil = Date().addingTimeInterval(0.65)
                            navBarsHidden = false
                            withAnimation(reduceMotion ? nil : .easeOut(duration: 0.28)) {
                                proxy.scrollTo("chat-bottom", anchor: .bottom)
                            }
                        } label: {
                            HStack(spacing: 5) {
                                Image(systemName: "arrow.down")
                                    .font(.system(size: 13, weight: .bold))
                                Text(uiText("Latest", "Lo más nuevo"))
                                    .font(.caption.weight(.bold))
                            }
                            .foregroundColor(CockpitTheme.ink)
                            .padding(.horizontal, 14)
                            .frame(minHeight: 38)
                            .background(.ultraThinMaterial)
                            .background(CockpitTheme.card.opacity(CockpitTheme.isDark ? 0.72 : 0.86))
                            .overlay(Capsule().stroke(CockpitTheme.glassComposerBorder, lineWidth: 1))
                            .clipShape(Capsule())
                            .shadow(color: .black.opacity(CockpitTheme.isDark ? 0.32 : 0.12), radius: 10, y: 4)
                            .frame(minWidth: 44, minHeight: 44)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(uiText("Jump to latest messages", "Ir a lo más nuevo"))
                        .padding(.bottom, navBarsHidden ? 18 : (composerExpanded ? 124 : 84))
                        .transition(.opacity.combined(with: .move(edge: .bottom)))
                        .animation(reduceMotion ? nil : .easeOut(duration: 0.22), value: navBarsHidden)
                    }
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
        .fullScreenCover(item: $lightboxImage) { item in
            ZoomableImageLightboxView(item: item) { lightboxImage = nil }
        }
        .sheet(item: $safariUrl) { item in
            SafariSheetView(url: item.url).ignoresSafeArea()
        }
        .sheet(item: $remoteFileTarget) { target in
            RemoteFileViewerSheet(target: target).environmentObject(store)
        }
        .sheet(item: $sharePayload) { payload in
            ShareSheetView(items: payload.items)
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
                        onOpenImage: { lightboxImage = $0 },
                        onOpenUrl: { safariUrl = IdentifiableURL(url: $0) },
                        onOpenFile: { remoteFileTarget = $0 },
                        onShareItems: { sharePayload = SharePayload(items: $0) }
                    )
                }
            }
        }
    }

    @ViewBuilder
    private var remoteTranscript: some View {
        let turns = store.activeThread?.turns ?? []
        if turns.isEmpty {
            VStack(spacing: 8) {
                if let asst = store.activeThread, let name = asst.assistant,
                   let encoded = asst.assistantIcon ?? asst.assistantHead,
                   let img = AssistantIconCache.image(for: encoded) {
                    Image(uiImage: img)
                        .interpolation(img.size.width == 48 ? .none : .high)
                        .resizable()
                        .scaledToFit()
                        .frame(width: 58, height: 58)
                        .padding(.bottom, 4)
                    Text(name)
                        .font(.headline.weight(.bold))
                        .foregroundColor(CockpitTheme.ink)
                    Text(uiText("Tap your mascot above to play or type below.", "Toca a tu mascota arriba para jugar o escribe abajo."))
                        .font(.footnote)
                        .foregroundColor(CockpitTheme.muted)
                        .multilineTextAlignment(.center)
                } else {
                    CockpitLogoShape()
                        .fill(CockpitTheme.ink)
                        .frame(width: 34, height: 34)
                        .padding(.bottom, 6)
                    Text(store.isPendingNewThread ? uiText("How can I help?", "¿En qué te ayudo?") : uiText("Ready to start", "Listo para empezar"))
                        .font(.headline.weight(.bold))
                        .foregroundColor(CockpitTheme.ink)
                    Text(uiText("Type below or open the sidebar to see your chats and projects.", "Escribe abajo o abre el panel para ver tus chats y proyectos."))
                        .font(.footnote)
                        .foregroundColor(CockpitTheme.muted)
                        .multilineTextAlignment(.center)
                }
            }
            .frame(maxWidth: .infinity)
            .padding(.top, 64)
        } else {
            ForEach(turns) { turn in
                if turn.isUser {
                    userBubble(
                        text: PairingHelpers.stripRemotePrefix(turn.text),
                        attachments: turn.attachments,
                        attachmentFiles: turn.attachmentFiles
                    )
                } else {
                    AssistantTurnCard(
                        turn: turn,
                        proMode: store.proMode,
                        answerPadding: reading.answerPadding,
                        onOpenImage: { lightboxImage = $0 },
                        onOpenUrl: { safariUrl = IdentifiableURL(url: $0) },
                        onOpenFile: { remoteFileTarget = $0 },
                        onShareItems: { sharePayload = SharePayload(items: $0) }
                    )
                }
            }
        }
    }

    private func userBubble(
        text: String,
        attachments: [String],
        attachmentFiles: [AttachmentFileInfo] = []
    ) -> some View {
        let imgs = PairingHelpers.extractImagePaths(text: text, attachments: attachments)
        let nonImageFiles = attachmentFiles.filter { !$0.isImage }
        let userDocs = OnlineDocExtractor.extract(from: text)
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
            if !nonImageFiles.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(nonImageFiles.prefix(6)) { af in
                            let sz = PairingHelpers.formatFileSize(af.sizeBytes)
                            Button {
                                if !af.path.isEmpty {
                                    remoteFileTarget = RemoteFileTarget(path: af.path, name: af.name)
                                }
                            } label: {
                                HStack(spacing: 5) {
                                    CockpitDuotoneIcon(glyph: .fileText, size: 12, color: CockpitTheme.muted)
                                    Text(sz.isEmpty ? af.name : "\(af.name) · \(sz)")
                                        .font(.caption)
                                        .foregroundColor(CockpitTheme.ink)
                                        .lineLimit(1)
                                }
                                .padding(.horizontal, 10)
                                .padding(.vertical, 6)
                                .background(CockpitTheme.card)
                                .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                                .cornerRadius(12)
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
            }
            if !imgs.isEmpty {
                InlineAttachmentsRow(
                    paths: imgs,
                    onTap: { lightboxImage = $0 },
                    onShareImage: { sharePayload = SharePayload(items: [$0]) }
                )
            }
            if !userDocs.isEmpty {
                OnlineDocumentCardsList(
                    docs: userDocs,
                    onOpen: { safariUrl = IdentifiableURL(url: $0) },
                    onShare: { sharePayload = SharePayload(items: [$0]) },
                    onCopy: {
                        UIPasteboard.general.string = $0
                        store.showToast(uiText("Link copied", "Enlace copiado"))
                    }
                )
            }
        }
    }
}

private struct AssistantTurnCard: View {
    @EnvironmentObject var store: CockpitStore
    let turn: ChatTurn
    let proMode: Bool
    let answerPadding: CGFloat
    let onOpenImage: (LightboxImageItem) -> Void
    let onOpenUrl: (URL) -> Void
    let onOpenFile: (RemoteFileTarget) -> Void
    let onShareItems: ([Any]) -> Void

    @State private var showDetails = false
    @State private var showSubagents = false
    @State private var expandedDiffPaths: Set<String> = []

    private var thinkingOrStatus: String? { turn.thinking ?? turn.status }

    private var hasDetailsDrawer: Bool {
        (turn.thinking?.isEmpty == false)
            || !turn.activity.isEmpty
            || !turn.analyzedFiles.isEmpty
    }

    private var detailsSummaryLabel: String {
        var parts: [String] = []
        if turn.steps > 0 {
            parts.append(uiText("\(turn.steps) steps", "\(turn.steps) pasos"))
        } else if !turn.activity.isEmpty {
            parts.append(uiText("\(turn.activity.count) steps", "\(turn.activity.count) pasos"))
        }
        if !turn.analyzedFiles.isEmpty {
            parts.append(uiText("\(turn.analyzedFiles.count) files", "\(turn.analyzedFiles.count) arch."))
        }
        if turn.tokens > 0 {
            parts.append(PairingHelpers.formatCompactTokens(turn.tokens))
        }
        if parts.isEmpty {
            return uiText("Thinking & details", "Razonamiento y detalles")
        }
        return parts.joined(separator: " · ")
    }

    var body: some View {
        let brand = CockpitAiBrand.resolve(provider: turn.provider, model: turn.model)
        let isStreamingTurn = !store.localAiMode && store.activeThread?.running == true
            && store.activeThread?.turns.last?.id == turn.id
        VStack(alignment: .leading, spacing: 8) {
            if let model = turn.model, !model.isEmpty {
                HStack(spacing: 6) {
                    CockpitBrandLogo(brand: brand, size: 15)
                    Text(PairingHelpers.shortModelDisplayName(model))
                        .font(.caption.weight(.bold))
                        .foregroundColor(CockpitTheme.ink)
                    if isStreamingTurn {
                        CockpitEqBars(color: brand.accentColor, size: CGSize(width: 12, height: 10))
                    }
                }
            }

            if let warning = turn.activity.last(where: { $0.hasPrefix("⚠ ") }) {
                Text(warning).font(.caption).foregroundColor(CockpitTheme.muted)
            }

            let imgs = PairingHelpers.extractImagePaths(
                text: turn.text,
                attachments: turn.attachments,
                modifiedFiles: turn.modifiedFiles
            )
            if !imgs.isEmpty {
                InlineAttachmentsRow(
                    paths: imgs,
                    onTap: onOpenImage,
                    onShareImage: { onShareItems([$0]) }
                )
            }

            if let plan = turn.taskPlan, !plan.steps.isEmpty {
                taskPlanSection(plan)
            }

            let bodyEmpty = turn.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && turn.error == nil
            if bodyEmpty && (isStreamingTurn || (thinkingOrStatus?.isEmpty == false)) {
                let liveText = (thinkingOrStatus?.isEmpty == false ? thinkingOrStatus! : nil)
                    ?? (turn.status?.isEmpty == false ? turn.status! : nil)
                    ?? uiText("Thinking…", "Pensando…")
                HStack(spacing: 8) {
                    CockpitEqBars(color: brand.accentColor, size: CGSize(width: 15, height: 12))
                    Text(liveText)
                        .font(.footnote)
                        .foregroundColor(CockpitTheme.ink)
                        .lineLimit(3)
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .background(CockpitTheme.card)
                .overlay(RoundedRectangle(cornerRadius: 14).stroke(CockpitTheme.hairlineStrong, lineWidth: 1))
                .cornerRadius(14)
            } else if hasDetailsDrawer {
                Button {
                    showDetails.toggle()
                } label: {
                    HStack(spacing: 6) {
                        Image(systemName: showDetails ? "chevron.down" : "chevron.right")
                            .font(.system(size: 11, weight: .semibold))
                        Text(detailsSummaryLabel)
                            .font(.caption)
                    }
                    .foregroundColor(CockpitTheme.muted)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 5)
                    .background(CockpitTheme.card)
                    .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                    .cornerRadius(12)
                }
                if showDetails {
                    VStack(alignment: .leading, spacing: 8) {
                        if let think = turn.thinking, !think.isEmpty {
                            Text(think)
                                .font(.caption)
                                .foregroundColor(CockpitTheme.muted)
                                .textSelection(.enabled)
                        }
                        if !turn.activity.isEmpty {
                            VStack(alignment: .leading, spacing: 3) {
                                Text(uiText("Activity", "Actividad"))
                                    .font(.caption2.weight(.bold))
                                    .foregroundColor(CockpitTheme.dim)
                                ForEach(Array(turn.activity.enumerated()), id: \.offset) { _, step in
                                    Text("• \(step)")
                                        .font(.system(.caption2, design: .monospaced))
                                        .foregroundColor(CockpitTheme.muted)
                                        .frame(maxWidth: .infinity, alignment: .leading)
                                }
                            }
                        }
                        if !turn.analyzedFiles.isEmpty {
                            VStack(alignment: .leading, spacing: 3) {
                                Text(uiText("Files inspected · \(turn.analyzedFiles.count)", "Archivos analizados · \(turn.analyzedFiles.count)"))
                                    .font(.caption2.weight(.bold))
                                    .foregroundColor(CockpitTheme.dim)
                                ForEach(turn.analyzedFiles.prefix(10)) { af in
                                    Button {
                                        if !af.path.isEmpty {
                                            onOpenFile(RemoteFileTarget(path: af.path, name: af.name))
                                        }
                                    } label: {
                                        HStack(spacing: 6) {
                                            CockpitDuotoneIcon(glyph: .fileText, size: 11, color: CockpitTheme.muted)
                                            Text(af.name)
                                                .font(.system(.caption2, design: .monospaced))
                                                .foregroundColor(CockpitTheme.ink)
                                                .lineLimit(1)
                                            Text(af.path)
                                                .font(.caption2)
                                                .foregroundColor(CockpitTheme.dim)
                                                .lineLimit(1)
                                                .truncationMode(.head)
                                        }
                                        .contentShape(Rectangle())
                                    }
                                    .buttonStyle(.plain)
                                }
                            }
                        }
                    }
                    .padding(10)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(CockpitTheme.codeBg)
                    .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                    .cornerRadius(12)
                }
            } else if turn.steps > 0 || turn.tokens > 0 {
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
                let onlineDocs = OnlineDocExtractor.extract(from: turn.text)
                if !onlineDocs.isEmpty {
                    OnlineDocumentCardsList(
                        docs: onlineDocs,
                        onOpen: onOpenUrl,
                        onShare: { onShareItems([$0]) },
                        onCopy: {
                            UIPasteboard.general.string = $0
                            store.showToast(uiText("Link copied", "Enlace copiado"))
                        }
                    )
                }
            } else if thinkingOrStatus == nil && turn.error == nil && !isStreamingTurn {
                HStack(spacing: 8) {
                    CockpitEqBars(color: brand.accentColor, size: CGSize(width: 14, height: 11))
                    Text(uiText("Thinking…", "Pensando…")).font(.footnote).foregroundColor(CockpitTheme.muted)
                }
                .padding(.horizontal, 11)
                .padding(.vertical, 7)
                .background(CockpitTheme.card)
                .overlay(RoundedRectangle(cornerRadius: 14).stroke(CockpitTheme.border, lineWidth: 1))
                .cornerRadius(14)
            }

            if isStreamingTurn && !bodyEmpty {
                let liveStep = (turn.status?.isEmpty == false ? turn.status : nil)
                    ?? turn.activity.last
                    ?? uiText("Working…", "Trabajando…")
                HStack(spacing: 7) {
                    CockpitEqBars(color: brand.accentColor, size: CGSize(width: 14, height: 11))
                    Text(liveStep)
                        .font(.caption)
                        .foregroundColor(CockpitTheme.muted)
                        .lineLimit(1)
                }
                .padding(.horizontal, 11)
                .padding(.vertical, 6)
                .background(CockpitTheme.card)
                .overlay(RoundedRectangle(cornerRadius: 14).stroke(CockpitTheme.hairlineStrong, lineWidth: 1))
                .cornerRadius(14)
            }

            if !isStreamingTurn && !bodyEmpty {
                HStack(spacing: 16) {
                    Button {
                        UIPasteboard.general.string = turn.text
                        store.showToast(uiText("Copied", "Copiado"))
                    } label: {
                        HStack(spacing: 5) {
                            CockpitDuotoneIcon(glyph: .copy, size: 12, color: CockpitTheme.muted)
                            Text(uiText("Copy", "Copiar"))
                                .font(.caption2.weight(.medium))
                        }
                        .foregroundColor(CockpitTheme.muted)
                        .padding(.vertical, 4)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(uiText("Copy reply", "Copiar respuesta"))

                    Button {
                        onShareItems([turn.text])
                    } label: {
                        HStack(spacing: 5) {
                            CockpitDuotoneIcon(glyph: .share, size: 12, color: CockpitTheme.muted)
                            Text(uiText("Share", "Compartir"))
                                .font(.caption2.weight(.medium))
                        }
                        .foregroundColor(CockpitTheme.muted)
                        .padding(.vertical, 4)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(uiText("Share reply", "Compartir respuesta"))
                    Spacer()
                }
            }

            if !turn.subagents.isEmpty {
                subagentsSection
            }

            if !turn.modifiedFiles.isEmpty {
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

    private func taskPlanSection(_ plan: TaskPlanInfo) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Image(systemName: "checklist")
                    .font(.system(size: 12))
                    .foregroundColor(CockpitTheme.muted)
                Text(plan.title ?? uiText("Tasks", "Tareas"))
                    .font(.caption.weight(.bold))
                    .foregroundColor(CockpitTheme.ink)
                    .lineLimit(1)
                Spacer()
                Text("\(plan.done)/\(plan.total)")
                    .font(.caption2.weight(.semibold))
                    .foregroundColor(CockpitTheme.muted)
            }
            ForEach(plan.steps.prefix(8)) { step in
                HStack(alignment: .top, spacing: 6) {
                    let icon: String = {
                        switch step.status {
                        case "completed": return "checkmark.circle.fill"
                        case "in_progress": return "circle.inset.filled"
                        case "blocked": return "exclamationmark.circle"
                        default: return "circle"
                        }
                    }()
                    let col: Color = {
                        switch step.status {
                        case "completed": return CockpitTheme.connectedGreen
                        case "in_progress": return CockpitTheme.accent
                        case "blocked": return CockpitTheme.dangerRed
                        default: return CockpitTheme.dim
                        }
                    }()
                    if step.status == "in_progress" {
                        CockpitEqBars(color: CockpitTheme.accent, size: CGSize(width: 12, height: 10))
                            .padding(.top, 2)
                    } else {
                        Image(systemName: icon)
                            .font(.system(size: 11))
                            .foregroundColor(col)
                            .padding(.top, 2)
                    }
                    Text(step.title)
                        .font(.caption)
                        .foregroundColor(step.status == "completed" ? CockpitTheme.muted : CockpitTheme.ink)
                        .lineLimit(2)
                }
            }
        }
        .padding(10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(CockpitTheme.card)
        .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
        .cornerRadius(12)
    }

    private var modifiedFilesSection: some View {
        let totalAdded = turn.modifiedFiles.reduce(0) { $0 + $1.added }
        let totalRemoved = turn.modifiedFiles.reduce(0) { $0 + $1.removed }
        return VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                CockpitDuotoneIcon(glyph: .fileDiff, size: 13, color: CockpitTheme.muted)
                Text(uiText("Files changed · \(turn.modifiedFiles.count)", "Archivos modificados · \(turn.modifiedFiles.count)"))
                    .font(.caption.weight(.bold))
                    .foregroundColor(CockpitTheme.ink)
                if totalAdded > 0 {
                    Text("+\(totalAdded)")
                        .font(.system(.caption2, design: .monospaced).weight(.semibold))
                        .foregroundColor(CockpitTheme.connectedGreen)
                }
                if totalRemoved > 0 {
                    Text("-\(totalRemoved)")
                        .font(.system(.caption2, design: .monospaced).weight(.semibold))
                        .foregroundColor(CockpitTheme.dangerRed)
                }
                Spacer()
                if !store.localAiMode {
                    Button {
                        store.showModifiedFilesSheet = true
                    } label: {
                        Text(uiText("View diff ›", "Ver diff ›"))
                            .font(.caption2.weight(.semibold))
                            .foregroundColor(CockpitTheme.accent)
                    }
                    .buttonStyle(.plain)
                }
            }
            ForEach(turn.modifiedFiles.prefix(8)) { mf in
                let hasDiff = !mf.diffLines.isEmpty
                let isExpanded = expandedDiffPaths.contains(mf.path)
                VStack(alignment: .leading, spacing: 3) {
                    Button {
                        if hasDiff {
                            if isExpanded {
                                expandedDiffPaths.remove(mf.path)
                            } else {
                                expandedDiffPaths.insert(mf.path)
                            }
                        } else if !store.localAiMode {
                            store.showModifiedFilesSheet = true
                        }
                    } label: {
                        HStack(spacing: 6) {
                            Text(mf.name)
                                .font(.system(.caption, design: .monospaced))
                                .foregroundColor(CockpitTheme.ink)
                                .lineLimit(1)
                            Text(mf.path)
                                .font(.caption2)
                                .foregroundColor(CockpitTheme.dim)
                                .lineLimit(1)
                                .truncationMode(.head)
                            Spacer(minLength: 4)
                            if mf.added > 0 {
                                Text("+\(mf.added)")
                                    .font(.system(.caption2, design: .monospaced).weight(.semibold))
                                    .foregroundColor(CockpitTheme.connectedGreen)
                            }
                            if mf.removed > 0 {
                                Text("-\(mf.removed)")
                                    .font(.system(.caption2, design: .monospaced).weight(.semibold))
                                    .foregroundColor(CockpitTheme.dangerRed)
                            }
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)

                    if isExpanded && hasDiff {
                        VStack(alignment: .leading, spacing: 1) {
                            ForEach(Array(mf.diffLines.prefix(6).enumerated()), id: \.offset) { _, line in
                                let isAdd = line.hasPrefix("+")
                                let isDel = line.hasPrefix("-")
                                HStack(spacing: 5) {
                                    Rectangle()
                                        .fill(isAdd ? CockpitTheme.connectedGreen : (isDel ? CockpitTheme.dangerRed : Color.clear))
                                        .frame(width: 2)
                                    Text(line)
                                        .font(.system(.caption2, design: .monospaced))
                                        .foregroundColor(isAdd ? CockpitTheme.connectedGreen : (isDel ? CockpitTheme.dangerRed : CockpitTheme.muted))
                                        .lineLimit(1)
                                        .frame(maxWidth: .infinity, alignment: .leading)
                                        .padding(.vertical, 2)
                                }
                                .padding(.trailing, 5)
                                .background(isAdd ? CockpitTheme.greenTint : (isDel ? CockpitTheme.dangerTint : Color.clear))
                            }
                        }
                        .padding(6)
                        .background(CockpitTheme.codeBg)
                        .overlay(RoundedRectangle(cornerRadius: 8).stroke(CockpitTheme.border, lineWidth: 1))
                        .cornerRadius(8)
                    } else if !hasDiff, let summary = mf.summary, !summary.isEmpty {
                        Text(summary)
                            .font(.caption2)
                            .foregroundColor(CockpitTheme.muted)
                            .lineLimit(2)
                    }
                }
            }
            if turn.modifiedFiles.count > 8 {
                Text(uiText("+\(turn.modifiedFiles.count - 8) more files…", "+\(turn.modifiedFiles.count - 8) archivos más…"))
                    .font(.caption2)
                    .foregroundColor(CockpitTheme.dim)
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
        let stripped = raw
            .components(separatedBy: .newlines)
            .filter { line in
                let t = line.trimmingCharacters(in: .whitespaces)
                guard t.count >= 3 else { return true }
                let noSpaces = t.filter { !$0.isWhitespace }
                return !(noSpaces.count >= 3 && (noSpaces.allSatisfy { $0 == "-" } || noSpaces.allSatisfy { $0 == "*" } || noSpaces.allSatisfy { $0 == "_" }))
            }
            .joined(separator: "\n")
        let cleaned = PairingHelpers.cleanMarkdownLinks(stripped)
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
    let onTap: (LightboxImageItem) -> Void
    let onShareImage: (UIImage) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            ForEach(paths.prefix(4), id: \.self) { path in
                RemoteAttachmentImage(path: path, onTap: onTap, onShareImage: onShareImage)
            }
        }
    }
}

private struct RemoteAttachmentImage: View {
    @EnvironmentObject var store: CockpitStore
    let path: String
    let onTap: (LightboxImageItem) -> Void
    let onShareImage: (UIImage) -> Void
    @State private var image: UIImage?
    @State private var loaded = false

    private var shortName: String {
        let base = path.split(separator: "?").first.map(String.init) ?? path
        let last = (base as NSString).lastPathComponent
        return last.isEmpty ? uiText("Image", "Imagen") : last
    }

    var body: some View {
        Group {
            if let image {
                VStack(spacing: 0) {
                    Image(uiImage: image)
                        .resizable()
                        .scaledToFit()
                        .frame(maxWidth: .infinity, maxHeight: 260)
                        .contentShape(Rectangle())
                        .onTapGesture { onTap(LightboxImageItem(image: image, name: shortName)) }

                    HStack(spacing: 6) {
                        Text(shortName)
                            .font(.caption2)
                            .foregroundColor(CockpitTheme.muted)
                            .lineLimit(1)
                        Spacer(minLength: 4)
                        Button {
                            CockpitPhotoSaver.save(image) { err in
                                store.showToast(err == nil
                                    ? uiText("Saved to Photos", "Guardada en Fotos")
                                    : uiText("Allow Photos permission in Settings", "Permite acceso a Fotos en Ajustes"))
                            }
                        } label: {
                            CockpitDuotoneIcon(glyph: .download, size: 14, color: CockpitTheme.muted)
                                .frame(width: 34, height: 34)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(uiText("Save image", "Guardar imagen"))

                        Button {
                            onShareImage(image)
                        } label: {
                            CockpitDuotoneIcon(glyph: .share, size: 14, color: CockpitTheme.muted)
                                .frame(width: 34, height: 34)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(uiText("Share image", "Compartir imagen"))
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 2)
                    .background(CockpitTheme.card)
                }
                .background(CockpitTheme.codeBg)
                .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).stroke(CockpitTheme.border, lineWidth: 1))
                .contextMenu {
                    Button {
                        CockpitPhotoSaver.save(image) { err in
                            store.showToast(err == nil
                                ? uiText("Saved to Photos", "Guardada en Fotos")
                                : uiText("Allow Photos permission in Settings", "Permite acceso a Fotos en Ajustes"))
                        }
                    } label: {
                        Label(uiText("Save to Photos", "Guardar en Fotos"), systemImage: "square.and.arrow.down")
                    }
                    Button { onShareImage(image) } label: {
                        Label(uiText("Share", "Compartir"), systemImage: "square.and.arrow.up")
                    }
                    Button {
                        UIPasteboard.general.image = image
                        store.showToast(uiText("Image copied", "Imagen copiada"))
                    } label: {
                        Label(uiText("Copy image", "Copiar imagen"), systemImage: "doc.on.doc")
                    }
                }
                .accessibilityLabel(uiText("Open attached image", "Abrir imagen adjunta"))
            } else if !loaded {
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .fill(CockpitTheme.codeBg)
                    .frame(height: 120)
                    .overlay(ProgressView().tint(CockpitTheme.muted))
            }
        }
        .task(id: path) {
            guard !loaded else { return }
            if path.lowercased().hasPrefix("https://") {
                image = await store.transport.fetchHttpsImage(urlString: path)
            } else if let target = store.node {
                image = await store.transport.fetchAttachmentImage(target: target, rawPath: path)
            }
            loaded = true
        }
    }
}
