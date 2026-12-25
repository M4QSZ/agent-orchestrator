import SwiftUI
import UIKit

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
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let _ = store.themeRevision
        let inWelcome = store.node == nil && !store.localAiMode

        GeometryReader { geo in
            let isLandscape = geo.size.width > geo.size.height

            ZStack(alignment: .leading) {
                CockpitTheme.bg.ignoresSafeArea()

                VStack(spacing: 0) {
                    if !inWelcome {
                        topBar(isLandscape: isLandscape)
                    }
                    if inWelcome {
                        PairingWelcomeView()
                    } else {
                        ChatView(playingThread: playingThread)
                        ComposerDockView(
                            draft: store.composerDraft,
                            voice: voice,
                            liveVoice: liveVoice,
                            isLandscape: isLandscape
                        )
                    }
                }
                .disabled(store.showDrawer)
                .accessibilityElement(children: store.showDrawer ? .ignore : .contain)
                .accessibilityHidden(store.showDrawer)
                .allowsHitTesting(!store.showDrawer)
                .coordinateSpace(name: PetPointer.space)
                .onContinuousHover(coordinateSpace: .named(PetPointer.space)) { phase in
                    guard !reduceMotion, !store.localAiMode, !store.showDrawer,
                          store.activeThread?.assistantGaze != nil else { return }
                    switch phase {
                    case .active(let point): petPointer.follow(point)
                    case .ended: petPointer.follow(nil)
                    }
                }
                .onChange(of: store.activeThread?.id) { _ in
                    playingThread = nil
                    petPointer.follow(nil)
                }

                if store.showDrawer {
                    Color.black.opacity(0.28)
                        .accessibilityHidden(true)
                        .ignoresSafeArea()
                        .onTapGesture { withAnimation(reduceMotion ? nil : .easeOut(duration: 0.2)) { store.showDrawer = false } }
                    SidebarDrawerView(availableWidth: geo.size.width)
                        .accessibilityElement(children: .contain)
                        .accessibilityAddTraits(.isModal)
                        .accessibilityAction(.escape) { store.showDrawer = false }
                        .transition(.move(edge: .leading))
                }

                if !store.showDrawer, let toast = store.toastMessage {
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
                            .background(CockpitTheme.elevated)
                            .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                            .cornerRadius(12)
                            .padding(.bottom, 86)
                    }
                    .frame(maxWidth: .infinity)
                    .transition(.opacity)
                }
            }
        }
        .onChange(of: store.showDrawer) { open in
            if !open { menuFocused = true }
        }
        .animation(reduceMotion ? nil : .easeOut(duration: 0.2), value: store.showDrawer)
        .animation(reduceMotion ? nil : .easeInOut(duration: 0.2), value: store.toastMessage)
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
                withAnimation(reduceMotion ? nil : .easeOut(duration: 0.2)) { store.showDrawer = true }
            } label: {
                Image(systemName: "line.3.horizontal")
                    .font(.system(size: 19, weight: .medium))
                    .foregroundColor(CockpitTheme.ink)
                    .frame(width: 44, height: 44)
            }
            .accessibilityLabel(uiText("Open menu", "Abrir menú"))
            .accessibilityFocused($menuFocused)

            let assistant = store.localAiMode ? nil : store.activeThread.flatMap { $0.assistant == nil ? nil : $0 }
            let heading = isLandscape ? AnyLayout(HStackLayout(spacing: 6)) : AnyLayout(VStackLayout(spacing: 0))
            heading {
                if let assistant, let name = assistant.assistant {
                    PetHeading(name: name, thread: assistant, compact: isLandscape,
                               pointer: petPointer, playingThread: $playingThread)
                        .id(assistant.id)
                }
                // Remove the covered action from the control tree while the drawer is modal.
                if !store.showDrawer {
                    Button {
                        if store.proMode && store.node != nil && !store.localAiMode {
                            store.showUsageSheet = true
                        } else {
                            withAnimation(reduceMotion ? nil : .easeOut(duration: 0.2)) { store.showDrawer = true }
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
                                    if store.isRunning && !store.localAiMode {
                                        CockpitEqBars(color: brand.accentColor, size: CGSize(width: 12, height: 10))
                                    }
                                    Text(sub)
                                        .font(.caption)
                                        .foregroundColor(store.isRunning && !store.localAiMode ? CockpitTheme.ink : CockpitTheme.muted)
                                        .multilineTextAlignment(.center)
                                        .lineLimit(textSize.isAccessibilitySize ? 3 : 2)
                                        .fixedSize(horizontal: false, vertical: true)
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

            if !store.localAiMode && !store.activeThreadModifiedFiles.isEmpty {
                Button {
                    store.showModifiedFilesSheet = true
                } label: {
                    Image(systemName: "doc.text.magnifyingglass")
                        .font(.system(size: 16))
                        .foregroundColor(CockpitTheme.muted)
                        .frame(width: 44, height: 44)
                }
                .accessibilityLabel(uiText("Modified files", "Archivos modificados"))
            }

            transportButton(isLandscape: isLandscape)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .background(CockpitTheme.bg)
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
