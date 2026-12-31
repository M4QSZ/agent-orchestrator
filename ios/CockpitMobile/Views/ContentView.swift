import SwiftUI
import UIKit

// cockpit-size: Root iOS view coordinates drawer gesture transitions, top chrome, running strip, and sheet presentation.

@MainActor
func announceStatus(_ text: String) {
    guard UIAccessibility.isVoiceOverRunning, UIApplication.shared.applicationState == .active else { return }
    UIAccessibility.post(notification: .announcement, argument: text)
}

/// Pantalla raíz de Cockpit Mobile iOS en paridad 1:1 con Cockpit Android:
/// sin barra superior en bienvenida, indicador de transporte monocromo adaptativo
/// (icono puro en retrato, píldora completa en horizontal), cajón lateral y hojas modales.
struct ContentView: View {
    @EnvironmentObject var store: CockpitStore
    @StateObject private var voice = VoiceDictationManager()
    @StateObject private var liveVoice = LiveVoiceManager()
    @AccessibilityFocusState private var menuFocused: Bool
    @Environment(\.dynamicTypeSize) private var textSize
    @State private var playingThread: String?
    @State private var petPointer = PetPointer()
    @State private var drawerDragX: CGFloat = 0
    @State private var rightDrawerDragX: CGFloat = 0
    @State private var navBarsHidden = false
    @State private var composerExpanded = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var drawerSpring: Animation? {
        reduceMotion ? nil : .spring(response: 0.34, dampingFraction: 0.86)
    }

    private var runningStripThreads: [ChatThread] {
        guard !store.localAiMode else { return [] }
        let running = store.snapshot.threads.filter { $0.running || $0.queued > 0 }
        guard !running.isEmpty else { return [] }
        let curId = store.activeThread?.id
        if store.isPendingNewThread || running.count > 1 || running.contains(where: { $0.id != curId }) {
            return Array(running.prefix(8))
        }
        return []
    }

    var body: some View {
        let _ = store.themeRevision
        let inWelcome = store.node == nil && !store.localAiMode

        GeometryReader { geo in
            let isLandscape = geo.size.width > geo.size.height
            let drawerWidth = geo.size.width
            let leftOpenProgress: CGFloat = store.showDrawer
                ? max(0, min(1, 1 + drawerDragX / max(1, drawerWidth)))
                : 0
            let rightPanelW = drawerWidth
            let rightOpenProgress: CGFloat = store.showRightPanel
                ? max(0, min(1, 1 - rightDrawerDragX / max(1, rightPanelW)))
                : 0
            let openProgress = max(leftOpenProgress, rightOpenProgress)
            let anyPanelOpen = store.showDrawer || store.showRightPanel

            ZStack(alignment: .leading) {
                CockpitTheme.bg.ignoresSafeArea()

                if store.wallpaperMediaURL != nil || store.wallpaperImage != nil {
                    let norm = Double(max(20, min(95, CockpitTheme.glassOpacityPct))) / 100.0
                    let scrimAlpha = CockpitTheme.glassEnabled ? (0.36 + norm * 0.34) : 0.68
                    WallpaperBackgroundView(
                        kind: store.wallpaperKind,
                        url: store.wallpaperMediaURL,
                        fallbackImage: store.wallpaperImage
                    )
                    .frame(width: geo.size.width, height: geo.size.height)
                    .clipped()
                    .ignoresSafeArea()
                    CockpitTheme.bg
                        .opacity(min(0.78, scrimAlpha))
                        .ignoresSafeArea()
                }

                if !inWelcome, !store.localAiMode,
                   let activeAssistant = store.activeThread, activeAssistant.assistant != nil {
                    AssistantAuraBackdrop(
                        accentHex: activeAssistant.assistantAccent,
                        isEmpty: activeAssistant.turns.isEmpty
                    )
                }

                Group {
                    if inWelcome {
                        PairingWelcomeView()
                    } else {
                        let hasRunStrip = !runningStripThreads.isEmpty
                        let hideTop = navBarsHidden
                        let hideDock = navBarsHidden && !composerExpanded && !voice.isRecording && !liveVoice.isActive
                        ZStack {
                            ChatView(
                                playingThread: playingThread,
                                topInset: hasRunStrip ? 112 : 70,
                                bottomInset: composerExpanded ? 148 : 112,
                                navBarsHidden: $navBarsHidden,
                                composerExpanded: $composerExpanded
                            )

                            VStack(spacing: 0) {
                                VStack(spacing: 0) {
                                    topBar(isLandscape: isLandscape)
                                    if let rel = store.availableUpdate {
                                        updateBanner(rel)
                                    }
                                    if hasRunStrip {
                                        runningChatsStrip
                                    }
                                }
                                .offset(y: hideTop ? -140 : 0)
                                .opacity(hideTop ? 0 : 1)
                                .allowsHitTesting(!hideTop)

                                Spacer(minLength: 0)

                                ComposerDockView(
                                    draft: store.composerDraft,
                                    voice: voice,
                                    liveVoice: liveVoice,
                                    isLandscape: isLandscape,
                                    isExpanded: $composerExpanded
                                )
                                .offset(y: hideDock ? 160 : 0)
                                .opacity(hideDock ? 0 : 1)
                                .allowsHitTesting(!hideDock)
                            }
                            .animation(reduceMotion ? nil : .easeOut(duration: 0.22), value: hideTop)
                            .animation(reduceMotion ? nil : .easeOut(duration: 0.22), value: hideDock)
                        }
                        .simultaneousGesture(
                            DragGesture(minimumDistance: 24, coordinateSpace: .local)
                                .onEnded { value in
                                    guard !anyPanelOpen else { return }
                                    let dx = value.translation.width
                                    let dy = value.translation.height
                                    let predX = value.predictedEndTranslation.width
                                    guard abs(dx) > abs(dy) * 1.45, (abs(dx) > 54 || abs(predX) > 120) else { return }
                                    if dx > 0 {
                                        withAnimation(drawerSpring) {
                                            drawerDragX = 0
                                            store.showDrawer = true
                                        }
                                    } else {
                                        withAnimation(drawerSpring) {
                                            rightDrawerDragX = 0
                                            store.showRightPanel = true
                                        }
                                    }
                                }
                        )
                    }
                }
                .scaleEffect(reduceMotion ? 1.0 : (1.0 - 0.016 * openProgress))
                .blur(radius: (reduceMotion || !CockpitTheme.glassEnabled) ? 0 : (14.0 * openProgress))
                .disabled(anyPanelOpen)
                .accessibilityElement(children: anyPanelOpen ? .ignore : .contain)
                .accessibilityHidden(anyPanelOpen)
                .allowsHitTesting(!anyPanelOpen)
                .coordinateSpace(name: PetPointer.space)
                .onContinuousHover(coordinateSpace: .named(PetPointer.space)) { phase in
                    guard !reduceMotion, !store.localAiMode, !anyPanelOpen,
                          store.activeThread?.assistantGaze != nil else { return }
                    switch phase {
                    case .active(let point): petPointer.follow(point)
                    case .ended: petPointer.follow(nil)
                    }
                }
                .onChange(of: store.activeThread?.id) { _ in
                    playingThread = nil
                    petPointer.follow(nil)
                    navBarsHidden = false
                }
                .onChange(of: store.showDrawer) { open in
                    if open {
                        store.showRightPanel = false
                        navBarsHidden = false
                    }
                }
                .onChange(of: store.showRightPanel) { open in
                    if open {
                        store.showDrawer = false
                        navBarsHidden = false
                    }
                    rightDrawerDragX = 0
                }

                if store.showDrawer {
                    Color.black.opacity(0.20 * Double(leftOpenProgress))
                        .accessibilityHidden(true)
                        .ignoresSafeArea()
                        .transition(.opacity)
                    SidebarDrawerView(availableWidth: drawerWidth, dragOffsetX: $drawerDragX)
                        .offset(x: drawerDragX)
                        .accessibilityElement(children: .contain)
                        .accessibilityAddTraits(.isModal)
                        .accessibilityAction(.escape) {
                            withAnimation(drawerSpring) {
                                drawerDragX = 0
                                store.showDrawer = false
                            }
                        }
                        .transition(
                            .asymmetric(
                                insertion: .move(edge: .leading).combined(with: .opacity),
                                removal: .move(edge: .leading).combined(with: .opacity)
                            )
                        )
                }

                if store.showRightPanel {
                    Color.black.opacity(0.22 * Double(rightOpenProgress))
                        .accessibilityHidden(true)
                        .ignoresSafeArea()
                        .onTapGesture {
                            withAnimation(drawerSpring) {
                                rightDrawerDragX = 0
                                store.showRightPanel = false
                            }
                        }
                        .transition(.opacity)
                    HStack(spacing: 0) {
                        Spacer(minLength: 0)
                        RightPanelDrawerView(availableWidth: drawerWidth, dragOffsetX: $rightDrawerDragX)
                            .offset(x: rightDrawerDragX)
                            .accessibilityElement(children: .contain)
                            .accessibilityAddTraits(.isModal)
                            .accessibilityAction(.escape) {
                                withAnimation(drawerSpring) {
                                    rightDrawerDragX = 0
                                    store.showRightPanel = false
                                }
                            }
                    }
                    .transition(
                        .asymmetric(
                            insertion: .move(edge: .trailing).combined(with: .opacity),
                            removal: .move(edge: .trailing).combined(with: .opacity)
                        )
                    )
                }

                if !anyPanelOpen, let toast = store.toastMessage {
                    VStack {
                        Spacer()
                        Button { store.toastMessage = nil } label: {
                            Text(toast).lineLimit(4)
                        }
                            .accessibilityHint(uiText("Tap to dismiss", "Toca para cerrar"))
                            .buttonStyle(.plain)
                            .font(.footnote.weight(.semibold))
                            .foregroundColor(CockpitTheme.ink)
                            .padding(.horizontal, 14)
                            .padding(.vertical, 9)
                            .background(.ultraThinMaterial)
                            .background(CockpitTheme.panelTintBase.opacity(CockpitTheme.isDark ? 0.65 : 0.78))
                            .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).stroke(CockpitTheme.glassPanelBorder, lineWidth: 1))
                            .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
                            .shadow(color: .black.opacity(CockpitTheme.isDark ? 0.34 : 0.14), radius: 14, y: 6)
                            .padding(.bottom, 86)
                    }
                    .frame(maxWidth: .infinity)
                    .transition(.opacity.combined(with: .move(edge: .bottom)))
                }
            }
        }
        .onChange(of: store.showDrawer) { open in
            drawerDragX = 0
            if !open { menuFocused = true }
        }
        .animation(drawerSpring, value: store.showDrawer)
        .animation(drawerSpring, value: store.showRightPanel)
        .animation(reduceMotion ? nil : .spring(response: 0.28, dampingFraction: 0.84), value: store.toastMessage)
        .sheet(isPresented: $store.showNodesSheet) {
            NodesSheetView().environmentObject(store)
        }
        .sheet(isPresented: $store.showLinkPcsSheet) {
            LinkPcsSheetView().environmentObject(store)
        }
        .sheet(isPresented: $store.showAiControlsSheet) {
            AiControlsSheetView().environmentObject(store)
        }
        .sheet(isPresented: $store.showLocalAiControlSheet) {
            LocalAiControlSheetView().environmentObject(store)
        }
        .sheet(isPresented: $store.showThemePickerSheet) {
            ThemePickerSheetView().environmentObject(store)
        }
        .sheet(isPresented: $store.showCloudAccountSheet) {
            CloudAccountSheetView().environmentObject(store)
        }
        .sheet(isPresented: $store.showManualPairingSheet) {
            ManualPairingSheetView(
                prefillUrl: store.manualPrefillUrl,
                prefillHost: store.manualPrefillHost
            ).environmentObject(store)
        }
        .sheet(item: $store.pendingQrPayload) { payload in
            QrConfirmSheetView(payload: payload).environmentObject(store)
        }
        .fullScreenCover(isPresented: $store.showQrScanner) {
            QrScannerSheetView().environmentObject(store)
        }
        .sheet(isPresented: $store.showUsageSheet) {
            UsageSheetView().environmentObject(store)
        }
        .sheet(isPresented: $store.showPerformanceSheet) {
            PerformanceSheetView().environmentObject(store)
        }
        .sheet(isPresented: $store.showModifiedFilesSheet) {
            ModifiedFilesSheetView().environmentObject(store)
        }
        .sheet(item: $store.pendingDeviceRequest) { req in
            DeviceRequestSheetView(request: req).environmentObject(store)
        }
        .sheet(isPresented: $store.showLocalAiKeySheet) {
            LocalAiKeySheetView().environmentObject(store)
        }
        .sheet(isPresented: $store.showLiveVoiceSettingsSheet) {
            LiveVoiceSettingsSheetView(liveVoice: liveVoice).environmentObject(store)
        }
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.willResignActiveNotification)) { _ in
            store.flushDrafts()
        }
        .onAppear { [weak store] in
            liveVoice.onDispatchPrompt = { [weak store] prompt, model, newChat in
                store?.dispatchFromLiveVoice(prompt: prompt, modelOverride: model, newChat: newChat)
                    ?? ["ok": false, "error": "Store unavailable"]
            }
            liveVoice.onStatusQuery = { [weak store] in
                store?.liveVoiceStatusPayload() ?? ["ok": true]
            }
        }
        .onDisappear {
            voice.stopRecording()
            liveVoice.stop(clearBanner: false)
        }
        .alert(
            store.errorAlert?.title ?? uiText("Notice", "Aviso"),
            isPresented: Binding(
                get: { store.errorAlert != nil },
                set: { if !$0 { store.errorAlert = nil } }
            )
        ) {
            Button(uiText("Got it", "Entendido"), role: .cancel) { store.errorAlert = nil }
        } message: {
            Text(store.errorAlert?.message ?? "")
        }
    }

    private func topBar(isLandscape: Bool) -> some View {
        HStack(spacing: 6) {
            Button {
                withAnimation(drawerSpring) {
                    drawerDragX = 0
                    store.showDrawer = true
                }
            } label: {
                CockpitDuotoneIcon(glyph: .panelLeftClosed, size: 19, color: CockpitTheme.ink)
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .accessibilityLabel(uiText("Open menu", "Abrir menú"))
            .accessibilityFocused($menuFocused)

            let assistant = store.localAiMode ? nil : store.activeThread.flatMap { $0.assistant == nil ? nil : $0 }
            HStack(spacing: 6) {
                if let assistant, let name = assistant.assistant {
                    PetHeading(name: name, thread: assistant, compact: true,
                               pointer: petPointer, playingThread: $playingThread)
                        .id(assistant.id)
                }
                // Remove the covered action from the control tree while the drawer is modal.
                if !store.showDrawer {
                    Button {
                        if store.proMode && store.node != nil && !store.localAiMode {
                            store.showUsageSheet = true
                        } else {
                            withAnimation(drawerSpring) {
                                drawerDragX = 0
                                store.showDrawer = true
                            }
                        }
                    } label: {
                        VStack(spacing: 1) {
                            Text(assistant?.assistant ?? store.headerTitle)
                                .font(.callout.weight(.bold))
                                .foregroundColor(CockpitTheme.ink)
                                .lineLimit(1)
                            if let sub = store.headerStatusLine {
                                let brand = CockpitAiBrand.resolve(provider: store.activeThread?.provider, model: store.activeThread?.model)
                                HStack(spacing: 5) {
                                    Text(sub)
                                        .font(.caption)
                                        .foregroundColor(store.isRunning && !store.localAiMode ? CockpitTheme.ink : CockpitTheme.muted)
                                        .multilineTextAlignment(.center)
                                        .lineLimit(textSize.isAccessibilitySize ? 3 : 1)
                                        .fixedSize(horizontal: false, vertical: true)
                                    if store.isRunning && !store.localAiMode {
                                        CockpitEqBars(color: brand.accentColor, size: CGSize(width: 12, height: 10))
                                    }
                                }
                            }
                        }
                        .frame(minWidth: 44, minHeight: 44)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
            .frame(maxWidth: .infinity)

            Button {
                withAnimation(drawerSpring) {
                    rightDrawerDragX = 0
                    store.showRightPanel = true
                }
            } label: {
                ZStack(alignment: .topTrailing) {
                    CockpitDuotoneIcon(
                        glyph: .panelRightClosed,
                        size: 19,
                        color: (store.isConnected || store.localAiMode) ? CockpitTheme.ink : CockpitTheme.muted
                    )
                    .frame(width: 44, height: 44)
                    if !store.localAiMode && !store.activeThreadModifiedFiles.isEmpty {
                        Circle()
                            .fill(CockpitTheme.accent)
                            .frame(width: 7, height: 7)
                            .offset(x: -9, y: 10)
                    } else if !store.localAiMode && store.node != nil && !store.isConnected {
                        Circle()
                            .fill(CockpitTheme.workingAmber)
                            .frame(width: 7, height: 7)
                            .offset(x: -9, y: 10)
                    }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(uiText("Open right panel", "Abrir panel derecho"))
        }
        .padding(.horizontal, 6)
        .padding(.vertical, 4)
        .background {
            let isDark = CockpitTheme.currentSpec.isDark
            let shape = Capsule(style: .continuous)
            if CockpitTheme.glassEnabled {
                let norm = Double(max(20, min(95, CockpitTheme.glassOpacityPct))) / 100.0
                let cardAlpha = isDark ? (0.36 + norm * 0.34) : (0.44 + norm * 0.30)
                ZStack {
                    shape.fill(.regularMaterial)
                    shape.fill(CockpitTheme.card.opacity(min(0.82, cardAlpha)))
                    shape.fill(
                        LinearGradient(
                            colors: [
                                Color.white.opacity(isDark ? 0.16 : 0.48),
                                Color.white.opacity(isDark ? 0.04 : 0.12),
                                .clear
                            ],
                            startPoint: .top,
                            endPoint: UnitPoint(x: 0.5, y: 0.52)
                        )
                    )
                }
            } else {
                shape.fill(CockpitTheme.card)
            }
        }
        .overlay(
            Capsule(style: .continuous)
                .stroke(
                    CockpitTheme.glassEnabled ? CockpitTheme.glassComposerBorder : CockpitTheme.border,
                    lineWidth: 1
                )
        )
        .clipShape(Capsule(style: .continuous))
        .shadow(
            color: Color.black.opacity(CockpitTheme.currentSpec.isDark ? 0.28 : 0.10),
            radius: 14,
            x: 0,
            y: 5
        )
        .padding(.horizontal, 12)
        .padding(.top, 6)
        .padding(.bottom, 4)
    }

    private func updateBanner(_ release: AppUpdateRelease) -> some View {
        HStack(spacing: 8) {
            Image(systemName: "arrow.down.circle.fill")
                .font(.system(size: 14, weight: .semibold))
                .foregroundColor(CockpitTheme.accent)
            Text(uiText("Cockpit \(release.tag) available", "Cockpit \(release.tag) disponible"))
                .font(.caption.weight(.bold))
                .foregroundColor(CockpitTheme.ink)
                .lineLimit(1)
            Spacer(minLength: 4)
            Button {
                store.installAvailableUpdate()
            } label: {
                Text(uiText("Update", "Actualizar"))
                    .font(.caption.weight(.bold))
                    .foregroundColor(CockpitTheme.primaryFg)
                    .padding(.horizontal, 11)
                    .padding(.vertical, 5)
                    .background(CockpitTheme.primaryBg)
                    .clipShape(Capsule())
            }
            .buttonStyle(.plain)
            Button {
                store.dismissAvailableUpdate()
            } label: {
                Image(systemName: "xmark")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundColor(CockpitTheme.muted)
                    .frame(width: 26, height: 26)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(uiText("Dismiss update", "Ocultar actualización"))
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 7)
        .background {
            let shape = RoundedRectangle(cornerRadius: 18, style: .continuous)
            if CockpitTheme.glassEnabled {
                ZStack {
                    shape.fill(.regularMaterial)
                    shape.fill(CockpitTheme.card.opacity(CockpitTheme.isDark ? 0.52 : 0.62))
                }
            } else {
                shape.fill(CockpitTheme.card)
            }
        }
        .overlay(
            RoundedRectangle(cornerRadius: 18, style: .continuous)
                .stroke(CockpitTheme.accent.opacity(0.65), lineWidth: 1)
        )
        .clipShape(RoundedRectangle(cornerRadius: 18, style: .continuous))
        .shadow(color: .black.opacity(CockpitTheme.isDark ? 0.24 : 0.08), radius: 10, y: 4)
        .padding(.horizontal, 12)
        .padding(.top, 2)
        .padding(.bottom, 4)
    }

    private var runningChatsStrip: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                ForEach(runningStripThreads) { rt in
                    let isCur = !store.isPendingNewThread && rt.id == store.activeThread?.id
                    let brand = CockpitAiBrand.resolve(provider: rt.provider, model: rt.model)
                    let title = rt.assistant ?? PairingHelpers.cleanThreadTitle(rt.title, turns: rt.turns)
                    Button {
                        navBarsHidden = false
                        store.selectThread(rt.id)
                    } label: {
                        HStack(spacing: 6) {
                            Text(title)
                                .font(.caption.weight(.semibold))
                                .foregroundColor(CockpitTheme.ink)
                                .lineLimit(1)
                            if !rt.running && rt.queued > 0 {
                                Text(uiText("\(rt.queued)q", "\(rt.queued) fila"))
                                    .font(.caption2.weight(.semibold))
                                    .foregroundColor(CockpitTheme.workingAmber)
                            }
                            CockpitEqBars(color: brand.accentColor, size: CGSize(width: 12, height: 10))
                        }
                        .padding(.horizontal, 10)
                        .frame(minHeight: 32)
                        .background(.ultraThinMaterial)
                        .background(CockpitTheme.card.opacity(CockpitTheme.isDark ? 0.78 : 0.88))
                        .overlay(Capsule().stroke(isCur ? CockpitTheme.primaryBg : CockpitTheme.border, lineWidth: 1))
                        .clipShape(Capsule())
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 12)
            .padding(.bottom, 6)
        }
    }

    private func transportButton(isLandscape: Bool) -> some View {
        let iconName: String = {
            if store.localAiMode { return "xmark" }
            if store.node == nil { return "desktopcomputer" }
            if !store.isConnected { return "wifi.slash" }
            return store.isUsingRelay ? "cellularbars" : "wifi"
        }()
        let iconColor = (store.isConnected || store.localAiMode) ? CockpitTheme.ink : CockpitTheme.muted
        let labelText: String = {
            if store.localAiMode { return uiText("Exit", "Salir") }
            if store.node == nil { return uiText("No PC", "Sin PC") }
            if !store.isConnected { return uiText("Offline", "Sin conexión") }
            return store.isUsingRelay ? uiText("Cellular · \(store.transportHostName)", "Datos · \(store.transportHostName)") : "Wi-Fi · \(store.transportHostName)"
        }()

        return Button {
            if store.localAiMode {
                store.exitLocalAiMode()
            } else {
                store.showNodesSheet = true
            }
        } label: {
            if isLandscape {
                HStack(spacing: 6) {
                    Image(systemName: iconName)
                        .font(.system(size: 14, weight: .medium))
                        .foregroundColor(iconColor)
                    Text(labelText)
                        .font(.caption.weight(.medium))
                        .foregroundColor(iconColor)
                        .lineLimit(1)
                }
                .padding(.horizontal, 10)
                .frame(minHeight: 32)
                .background(CockpitTheme.card)
                .overlay(RoundedRectangle(cornerRadius: 16).stroke(CockpitTheme.border, lineWidth: 1))
                .cornerRadius(16)
            } else {
                Image(systemName: iconName)
                    .font(.system(size: 17, weight: .medium))
                    .foregroundColor(iconColor)
                    .frame(width: 44, height: 44)
            }
        }
        .accessibilityLabel(store.localAiMode ? uiText("Exit local AI", "Salir de IA local") : uiText("Connection and devices", "Conexión y equipos"))
        .accessibilityValue(store.localAiMode ? "" : labelText)
    }
}
