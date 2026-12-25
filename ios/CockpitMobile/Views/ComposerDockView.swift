import SwiftUI
import UIKit

/// Compositor flotante inferior en paridad 1:1 con Desktop y Android (`CockpitLayout.kt` / `CockpitActivity.kt`):
/// - Panel acoplado de Voz en Vivo y tira de dictado inline sobre el compositor con transiciones suaves.
/// - Píldora IA/ritmo adaptativa (retrato compacto + esfuerzo; horizontal completo sin "Auto" duplicado).
/// - Botón de dictado con pulso reactivo al nivel de audio (`voice.audioLevel`).
/// - Botón principal adaptativo:
///   - Agente corriendo + caja vacía (sin Voz en Vivo) -> Detener
///   - Texto escrito -> Enviar / Encolar (+ Guiar si el agente corre)
///   - Caja vacía + Voz en Vivo activa -> Onda animada en color de estado (toca para colgar)
///   - Caja vacía + en reposo -> Onda de Voz en Vivo (toca para hablar en vivo, mantén para ajustes)
struct ComposerDockView: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @EnvironmentObject var store: CockpitStore
    @ObservedObject var draft: ComposerDraftState
    @FocusState private var editingMessage: Bool
    @Environment(\.dynamicTypeSize) private var textSize
    @ObservedObject var voice: VoiceDictationManager
    @ObservedObject var liveVoice: LiveVoiceManager
    @State private var predictiveSuggestions: [ComposerSuggestion] = []
    let isLandscape: Bool

    private enum AdaptiveMode: Equatable {
        case stop
        case send
        case liveActive(LiveVoiceState)
        case liveIdle
    }

    private var placeholder: String {
        if store.localAiMode { return uiText("Type without a PC…", "Escribe en modo sin PC…") }
        if store.proMode { return uiText("Type or guide the agent…", "Escribe o guía al agente…") }
        return uiText("Type a message…", "Escribe un mensaje…")
    }

    private var isAutoModel: Bool {
        store.selectedModelId == nil || store.selectedModelId?.isEmpty == true
    }

    private var hasText: Bool {
        !draft.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    private var suggestionContextKey: String {
        if store.localAiMode {
            let last = store.localTurns.last
            return "local|\(store.activeLocalChatId ?? "")|\(store.localTurns.count)|\(last?.text.count ?? 0)|\(store.uiLanguage)"
        }
        let thread = store.activeThread
        let last = thread?.turns.last
        return "remote|\(thread?.id ?? "")|\(thread?.turns.count ?? 0)|\(thread?.running ?? false)|\(last?.id ?? "")|\(last?.text.count ?? 0)|\(last?.error ?? "")|\(store.uiLanguage)"
    }

    private var showStop: Bool {
        store.isRunning && !hasText && !store.localAiMode && !liveVoice.isActive
    }

    private var showSteer: Bool {
        store.isRunning && hasText && !store.localAiMode
    }

    private var canSend: Bool {
        store.localAiMode || store.node != nil
    }

    private var adaptiveMode: AdaptiveMode {
        if showStop { return .stop }
        if hasText { return .send }
        if liveVoice.isActive { return .liveActive(liveVoice.state) }
        return .liveIdle
    }

    var body: some View {
        let _ = store.themeRevision
        let pillLabel = store.aiPillLabel(landscape: isLandscape)
        let pillMeta = store.aiPillMeta(landscape: isLandscape)

        VStack(spacing: 8) {
            if liveVoice.hasHud {
                LiveVoiceHudView(liveVoice: liveVoice)
                    .padding(.horizontal, 12)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }

            if voice.isRecording {
                DictationStripView(voice: voice)
                    .padding(.horizontal, 12)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }

            if !predictiveSuggestions.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(predictiveSuggestions) { item in
                            Button {
                                draft.text = item.replacement
                                editingMessage = true
                            } label: {
                                Text(item.label)
                                    .font(.caption.weight(.medium))
                                    .foregroundColor(CockpitTheme.ink)
                                    .lineLimit(1)
                                    .padding(.horizontal, 12)
                                    .frame(minWidth: 44, minHeight: 44)
                                    .background(CockpitTheme.elevated)
                                    .overlay(
                                        RoundedRectangle(cornerRadius: 16)
                                            .stroke(CockpitTheme.border, lineWidth: 1)
                                    )
                                    .cornerRadius(16)
                                    .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            .accessibilityLabel(item.label)
                            .accessibilityHint(uiText("Insert into message", "Insertar en el mensaje"))
                        }
                    }
                    .padding(.horizontal, 12)
                }
            }

            VStack(spacing: 4) {
                TextField(placeholder, text: $draft.text,
                          prompt: Text(placeholder).foregroundColor(CockpitTheme.fieldHint),
                          axis: .vertical)
                    .focused($editingMessage)
                    .accessibilityLabel(uiText("Message", "Mensaje"))
                    .lineLimit(1...(textSize.isAccessibilitySize || isLandscape ? 2 : 5))
                    .font(.subheadline)
                    .foregroundColor(CockpitTheme.ink)
                    .padding(.horizontal, 4)
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
                    .onTapGesture { editingMessage = true }

                HStack(spacing: 2) {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 6) {
                            Button {
                                if store.localAiMode {
                                    store.showLocalAiControlSheet = true
                                } else {
                                    store.showAiControlsSheet = true
                                }
                            } label: {
                                HStack(spacing: 5) {
                                    let pillBrand: CockpitAiBrand = {
                                        if store.localAiMode {
                                            return CockpitAiBrand.resolve(provider: store.localAiProviderLabel, model: store.localAiProviderLabel)
                                        }
                                        let activeHint = store.activeThread?.model ?? ""
                                        let activeProv = store.activeThread?.provider
                                        if isAutoModel && activeHint.isEmpty && (activeProv ?? "").isEmpty {
                                            return .auto
                                        }
                                        return CockpitAiBrand.resolve(provider: activeProv, model: store.selectedModelLabel ?? store.selectedModelId ?? activeHint)
                                    }()
                                    CockpitBrandLogo(brand: pillBrand, size: 13)
                                    Text(pillLabel)
                                        .font(.caption.weight(.bold))
                                        .foregroundColor(CockpitTheme.ink)
                                        .lineLimit(1)
                                    if !pillMeta.isEmpty {
                                        Text(pillMeta)
                                            .font(.caption)
                                            .foregroundColor(CockpitTheme.muted)
                                            .lineLimit(1)
                                    }
                                    Image(systemName: "chevron.down")
                                        .font(.system(size: 10, weight: .semibold))
                                        .foregroundColor(CockpitTheme.muted)
                                }
                                .padding(.horizontal, 10)
                                .frame(minHeight: 32)
                                .background(CockpitTheme.elevated)
                                .overlay(
                                    RoundedRectangle(cornerRadius: 16)
                                        .stroke(CockpitTheme.border, lineWidth: 1)
                                )
                                .cornerRadius(16)
                                .frame(minHeight: 44)
                                .contentShape(Rectangle())
                            }
                        }
                    }

                    // Botón de dictado inline con feedback reactivo al audio
                    Button {
                        if liveVoice.isActive {
                            liveVoice.stop()
                        }
                        let base = draft.text.trimmingCharacters(in: .whitespacesAndNewlines)
                        voice.toggleRecording { spoken in
                            draft.text = base.isEmpty ? spoken : "\(base) \(spoken)"
                        }
                    } label: {
                        Image(systemName: voice.isRecording ? "mic.fill" : "mic")
                            .font(.system(size: 16, weight: .medium))
                            .foregroundColor(voice.isRecording ? CockpitTheme.dangerRed : CockpitTheme.muted)
                            .frame(width: 36, height: 36)
                            .background(voice.isRecording ? CockpitTheme.dangerTint : Color.clear)
                            .overlay(
                                Circle().stroke(
                                    voice.isRecording ? CockpitTheme.dangerRed : Color.clear,
                                    lineWidth: 1
                                )
                            )
                            .clipShape(Circle())
                            .frame(width: 44, height: 44)
                            .contentShape(Rectangle())
                            .scaleEffect(voice.isRecording ? (1.0 + 0.08 * voice.audioLevel) : 1.0)
                    }
                    .animation(reduceMotion ? nil : .easeOut(duration: 0.12), value: voice.audioLevel)
                    .accessibilityLabel(voice.isRecording ? uiText("Stop dictation", "Detener dictado") : uiText("Dictate", "Dictar por voz"))

                    if showSteer {
                        Button {
                            if voice.isRecording { voice.stopRecording() }
                            store.steerNow()
                        } label: {
                            HStack(spacing: 6) {
                                Image(systemName: "safari")
                                    .font(.system(size: 15))
                                    .foregroundColor(CockpitTheme.ink)
                                if isLandscape && !textSize.isAccessibilitySize {
                                    Text(uiText("Guide", "Guiar"))
                                        .font(.caption.weight(.bold))
                                        .foregroundColor(CockpitTheme.ink)
                                }
                            }
                            .padding(.horizontal, isLandscape ? 11 : 0)
                            .frame(minWidth: 36, minHeight: 36)
                            .background(CockpitTheme.elevated)
                            .overlay(RoundedRectangle(cornerRadius: 18).stroke(CockpitTheme.hairlineStrong, lineWidth: 1))
                            .cornerRadius(18)
                            .frame(minWidth: 44, minHeight: 44)
                            .contentShape(Rectangle())
                        }
                        .accessibilityLabel(uiText("Guide the running agent", "Guiar al agente en ejecución"))
                        .transition(.scale(scale: 0.85).combined(with: .opacity))
                    }

                    adaptivePrimaryActionButton
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 4)
            .background {
                let isDark = CockpitTheme.currentSpec.isDark
                ZStack {
                    RoundedRectangle(cornerRadius: 22).fill(.ultraThinMaterial)
                    RoundedRectangle(cornerRadius: 22).fill(CockpitTheme.card.opacity(isDark ? 0.64 : 0.74))
                    RoundedRectangle(cornerRadius: 22).fill(
                        LinearGradient(
                            colors: [Color.white.opacity(isDark ? 0.14 : 0.45), .clear],
                            startPoint: .top,
                            endPoint: UnitPoint(x: 0.5, y: 0.48)
                        )
                    )
                }
            }
            .overlay(
                RoundedRectangle(cornerRadius: 22)
                    .stroke(Color.white.opacity(CockpitTheme.currentSpec.isDark ? 0.16 : 0.50), lineWidth: 1)
            )
            .clipShape(RoundedRectangle(cornerRadius: 22))
            .padding(.horizontal, 12)
        }
        .padding(.top, 6)
        .padding(.bottom, 10)
        .background(CockpitTheme.dockBg)
        .animation(reduceMotion ? nil : .spring(response: 0.28, dampingFraction: 0.80), value: liveVoice.hasHud)
        .animation(reduceMotion ? nil : .spring(response: 0.26, dampingFraction: 0.80), value: voice.isRecording)
        .animation(reduceMotion ? nil : .spring(response: 0.28, dampingFraction: 0.78), value: adaptiveMode)
        .animation(reduceMotion ? nil : .spring(response: 0.26, dampingFraction: 0.82), value: showSteer)
        .onChange(of: store.showDrawer) { open in
            if open { editingMessage = false }
        }
        .onChange(of: voice.errorMessage) { err in
            if let err {
                store.showToast(err)
                announceStatus(err)
            }
        }
        .onChange(of: voice.isRecording) { recording in
            if recording { announceStatus(uiText("Listening for dictation", "Escuchando dictado")) }
        }
        .onChange(of: liveVoice.spokenStatus) { status in
            if !store.showDrawer { announceStatus(status) }
        }
        .onAppear {
            predictiveSuggestions = buildComposerSuggestions()
        }
        .onChange(of: draft.text) { _ in
            predictiveSuggestions = buildComposerSuggestions()
        }
        .onChange(of: suggestionContextKey) { _ in
            predictiveSuggestions = buildComposerSuggestions()
        }
    }

    private func buildComposerSuggestions() -> [ComposerSuggestion] {
        let lastAiText: String?
        let lastTurnHasError: Bool
        let recentFiles: [String]
        let recentUserPrompts: [String]
        let hasReplyChoices: Bool
        if store.localAiMode {
            lastAiText = store.localTurns.last(where: { !$0.isUser })?.text
            lastTurnHasError = false
            recentFiles = []
            recentUserPrompts = store.localTurns.filter(\.isUser).map(\.text)
            hasReplyChoices = lastAiText.flatMap { ReplyChoices.cached($0) } != nil
        } else if let thread = store.activeThread {
            let lastAi = thread.turns.last(where: { !$0.isUser })
            lastAiText = lastAi?.text
            lastTurnHasError = (lastAi?.error?.isEmpty == false)
            recentFiles = store.activeThreadModifiedFiles.map(\.path)
            recentUserPrompts = thread.turns
                .filter(\.isUser)
                .map { PairingHelpers.stripRemotePrefix($0.text) }
            let streaming = thread.running && thread.turns.last?.id == lastAi?.id
            hasReplyChoices = !streaming && !lastTurnHasError
                && (lastAiText.flatMap { ReplyChoices.cached($0) } != nil)
        } else {
            lastAiText = nil
            lastTurnHasError = false
            recentFiles = []
            recentUserPrompts = []
            hasReplyChoices = false
        }
        return ComposerPredictor.suggest(
            draft: draft.text,
            lastAssistantText: lastAiText,
            lastTurnHasError: lastTurnHasError,
            recentFiles: recentFiles,
            recentUserPrompts: recentUserPrompts,
            isRunning: store.isRunning,
            hasReplyChoices: hasReplyChoices,
            uiLanguage: store.uiLanguage
        )
    }

    private func openVoiceSettings() {
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
        store.liveVoiceAutoStartAfterSave = false
        store.showLiveVoiceSettingsSheet = true
    }

    @ViewBuilder
    private var adaptivePrimaryActionButton: some View {
        switch adaptiveMode {
        case .stop:
            Button {
                UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                store.stopRunning()
            } label: {
                Image(systemName: "stop.fill")
                    .font(.system(size: 13))
                    .foregroundColor(CockpitTheme.dangerRed)
                    .frame(width: 36, height: 36)
                    .background(CockpitTheme.dangerTint)
                    .overlay(Circle().stroke(CockpitTheme.dangerRed, lineWidth: 1))
                    .clipShape(Circle())
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .transition(.scale(scale: 0.82).combined(with: .opacity))
            .accessibilityLabel(uiText("Stop turn", "Detener turno"))

        case .send:
            Button {
                UIImpactFeedbackGenerator(style: .light).impactOccurred()
                if voice.isRecording { voice.stopRecording() }
                store.sendPrompt()
            } label: {
                Image(systemName: "arrow.up")
                    .font(.system(size: 15, weight: .bold))
                    .foregroundColor(CockpitTheme.primaryFg)
                    .frame(width: 36, height: 36)
                    .background(CockpitTheme.primaryBg)
                    .clipShape(Circle())
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .opacity(canSend ? 1 : 0.35)
            .disabled(!canSend)
            .transition(.scale(scale: 0.82).combined(with: .opacity))
            .accessibilityLabel(showSteer ? uiText("Queue message", "Poner mensaje en fila") : uiText("Send message", "Enviar mensaje"))

        case .liveActive(let lvState):
            let activeBg: Color = {
                switch lvState {
                case .connecting: return CockpitTheme.workingAmber
                case .speaking, .executingTool: return CockpitTheme.primaryBg
                default: return CockpitTheme.connectedGreen
                }
            }()
            LiveVoiceWaveformView(
                color: CockpitTheme.primaryFg,
                active: true,
                level: liveVoice.audioLevel
            )
            .frame(width: 36, height: 36)
            .background(activeBg)
            .clipShape(Circle())
            .frame(width: 44, height: 44)
            .contentShape(Rectangle())
            .onTapGesture {
                liveVoice.stop(clearBanner: true)
            }
            .onLongPressGesture(minimumDuration: 0.45, perform: openVoiceSettings)
            .accessibilityElement(children: .ignore)
            .accessibilityAction(named: Text(uiText("Live Voice settings", "Ajustes de Voz en Vivo")), openVoiceSettings)
            .transition(.scale(scale: 0.82).combined(with: .opacity))
            .accessibilityAddTraits(.isButton)
            .accessibilityLabel(uiText("End Live Voice", "Finalizar Voz en Vivo"))

        case .liveIdle:
            LiveVoiceWaveformView(
                color: CockpitTheme.primaryFg,
                active: false,
                level: 0
            )
            .frame(width: 36, height: 36)
            .background(CockpitTheme.primaryBg)
            .clipShape(Circle())
            .frame(width: 44, height: 44)
            .contentShape(Rectangle())
            .onTapGesture {
                UIImpactFeedbackGenerator(style: .light).impactOccurred()
                if voice.isRecording { voice.stopRecording() }
                if !liveVoice.hasApiKey() {
                    store.liveVoiceAutoStartAfterSave = true
                    store.showLiveVoiceSettingsSheet = true
                } else {
                    liveVoice.start()
                }
            }
            .onLongPressGesture(minimumDuration: 0.45, perform: openVoiceSettings)
            .accessibilityElement(children: .ignore)
            .accessibilityAction(named: Text(uiText("Live Voice settings", "Ajustes de Voz en Vivo")), openVoiceSettings)
            .transition(.scale(scale: 0.82).combined(with: .opacity))
            .accessibilityAddTraits(.isButton)
            .accessibilityLabel(uiText("Start Live Voice", "Iniciar Voz en Vivo"))
        }
    }
}
