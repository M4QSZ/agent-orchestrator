import SwiftUI
import UIKit

/// Icono vectorial de 5 barras de Voz en Vivo en paridad exacta con Desktop y Android (`LIVE_VOICE_WAVE`).
struct LiveVoiceWaveformView: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let color: Color
    let active: Bool
    let level: CGFloat

    private let baseHeights: [CGFloat] = [5.5, 11.0, 15.0, 9.5, 4.5]
    private let boosts: [CGFloat] = [0.65, 0.95, 1.0, 0.85, 0.55]

    var body: some View {
        HStack(spacing: 2.2) {
            ForEach(0..<5, id: \.self) { idx in
                let dynamicBoost: CGFloat = active ? (1.0 + 0.36 * level * boosts[idx]) : 1.0
                let h = min(17.0, max(4.0, baseHeights[idx] * dynamicBoost))
                Capsule()
                    .fill(color)
                    .frame(width: 2.1, height: h)
            }
        }
        .frame(width: 18, height: 18)
        .animation(reduceMotion ? nil : .easeOut(duration: 0.12), value: level)
    }
}

/// Barra inline minimalista sobre el compositor mientras el dictado nativo está escuchando.
struct DictationStripView: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @ObservedObject var voice: VoiceDictationManager

    private let multipliers: [CGFloat] = [0.55, 1.0, 0.78, 0.45]

    var body: some View {
        HStack(spacing: 8) {
            Circle()
                .fill(CockpitTheme.dangerRed)
                .frame(width: 8, height: 8)
                .opacity(0.55 + 0.45 * Double(voice.audioLevel))

            Text(uiText("Listening for dictation…", "Escuchando dictado…"))
                .font(.system(size: 12, weight: .bold))
                .foregroundColor(CockpitTheme.ink)
                .lineLimit(1)

            Spacer(minLength: 4)

            HStack(spacing: 3) {
                ForEach(0..<4, id: \.self) { idx in
                    let h = max(4, min(16, 5 + 11 * voice.audioLevel * multipliers[idx]))
                    Capsule()
                        .fill(CockpitTheme.dangerRed)
                        .frame(width: 3, height: h)
                }
            }
            .frame(height: 16)
            .animation(reduceMotion ? nil : .easeOut(duration: 0.10), value: voice.audioLevel)

            Button {
                voice.stopRecording()
            } label: {
                Text(uiText("Ready", "Listo"))
                    .font(.system(size: 11, weight: .bold))
                    .foregroundColor(CockpitTheme.dangerRed)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 4)
                    .background(CockpitTheme.dangerTint)
                    .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.dangerRed, lineWidth: 1))
                    .cornerRadius(10)
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 7)
        .background(CockpitTheme.card)
        .overlay(RoundedRectangle(cornerRadius: 16).stroke(CockpitTheme.dangerRed, lineWidth: 1))
        .cornerRadius(16)
    }
}

/// Panel acoplado de Voz en Vivo sobre el compositor en paridad 1:1 con Desktop y Android.
struct LiveVoiceHudView: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @EnvironmentObject var store: CockpitStore
    @ObservedObject var liveVoice: LiveVoiceManager

    private var dotColor: Color {
        switch liveVoice.state {
        case .connecting: return CockpitTheme.workingAmber
        case .listening: return liveVoice.micActive ? CockpitTheme.connectedGreen : CockpitTheme.muted
        case .speaking, .executingTool: return CockpitTheme.primaryBg
        case .error: return CockpitTheme.dangerRed
        case .disconnected: return CockpitTheme.muted
        }
    }

    private var statusSuffix: String {
        if liveVoice.collapsed {
            if let err = liveVoice.errorMessage, !err.isEmpty { return err }
            if !liveVoice.outputTranscript.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                return liveVoice.outputTranscript.trimmingCharacters(in: .whitespacesAndNewlines)
            }
            if !liveVoice.inputTranscript.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                return uiText("You: \(liveVoice.inputTranscript.trimmingCharacters(in: .whitespacesAndNewlines))", "Tú: \(liveVoice.inputTranscript.trimmingCharacters(in: .whitespacesAndNewlines))")
            }
        }
        switch liveVoice.state {
        case .connecting: return uiText("· Connecting…", "· Conectando…")
        case .listening: return liveVoice.micActive ? "" : uiText("· Muted", "· Silenciado")
        case .speaking: return uiText("· Speaking…", "· Hablando…")
        case .executingTool: return uiText("· Sending…", "· Enviando…")
        case .error: return "· Error"
        case .disconnected: return ""
        }
    }

    private var endBg: Color {
        CockpitTheme.monochromeAccent ? CockpitTheme.primaryBg : Color(hex: 0xD44C47)
    }

    private var endFg: Color {
        CockpitTheme.monochromeAccent ? CockpitTheme.primaryFg : .white
    }

    var body: some View {
        let _ = store.themeRevision
        let active = liveVoice.isActive

        VStack(spacing: 0) {
            HStack(spacing: 6) {
                HStack(spacing: 3) {
                    ForEach(0..<3, id: \.self) { idx in
                        let mult: [CGFloat] = [0.65, 1.0, 0.55]
                        let d: CGFloat = active && liveVoice.audioLevel > 0.12
                            ? 4 + 3 * liveVoice.audioLevel * mult[idx]
                            : 4
                        Circle()
                            .fill(dotColor)
                            .frame(width: 4, height: d)
                            .opacity(active ? Double(0.50 + 0.50 * liveVoice.audioLevel * mult[idx]) : 0.55)
                    }
                }
                .frame(height: 16)
                .animation(reduceMotion ? nil : .easeOut(duration: 0.12), value: liveVoice.audioLevel)

                Text("Cockpit")
                    .accessibilityLabel(uiText("Live Voice", "Voz en Vivo"))
                    .accessibilityValue(liveVoice.spokenStatus)
                    .font(.system(size: 13, weight: .bold))
                    .foregroundColor(CockpitTheme.ink)
                    .lineLimit(1)

                if let clk = liveVoice.elapsedLabel {
                    Text(clk)
                        .accessibilityLabel(uiText("Elapsed time", "Tiempo transcurrido"))
                        .accessibilityValue(clk)
                        .font(.system(size: 11, design: .monospaced))
                        .foregroundColor(CockpitTheme.muted)
                        .lineLimit(1)
                }

                if !statusSuffix.isEmpty {
                    Text(statusSuffix)
                        .accessibilityHidden(!liveVoice.collapsed)
                        .font(.system(size: 11))
                        .foregroundColor(liveVoice.state == .error ? CockpitTheme.dangerRed : CockpitTheme.muted)
                        .lineLimit(1)
                        .truncationMode(.tail)
                }

                Spacer(minLength: 4)

                HStack(spacing: 5) {
                    if active {
                        Button {
                            liveVoice.toggleMic()
                        } label: {
                            Image(systemName: liveVoice.micActive ? "mic.fill" : "mic.slash.fill")
                                .font(.system(size: 13))
                                .foregroundColor(liveVoice.micActive ? CockpitTheme.ink : CockpitTheme.dangerRed)
                                .frame(width: 30, height: 30)
                                .background(liveVoice.micActive ? CockpitTheme.elevated : CockpitTheme.dangerTint)
                                .overlay(
                                    Circle().stroke(
                                        liveVoice.micActive ? Color.clear : CockpitTheme.dangerRed,
                                        lineWidth: 1
                                    )
                                )
                                .clipShape(Circle())
                        }
                        .accessibilityLabel(liveVoice.micActive ? uiText("Mute microphone", "Silenciar micrófono") : uiText("Unmute microphone", "Activar micrófono"))

                        Button {
                            liveVoice.toggleSpeakerMuted()
                        } label: {
                            Image(systemName: liveVoice.speakerMuted ? "speaker.slash.fill" : "speaker.wave.2.fill")
                                .font(.system(size: 13))
                                .foregroundColor(liveVoice.speakerMuted ? CockpitTheme.dangerRed : CockpitTheme.ink)
                                .frame(width: 30, height: 30)
                                .background(liveVoice.speakerMuted ? CockpitTheme.dangerTint : CockpitTheme.elevated)
                                .overlay(
                                    Circle().stroke(
                                        liveVoice.speakerMuted ? CockpitTheme.dangerRed : Color.clear,
                                        lineWidth: 1
                                    )
                                )
                                .clipShape(Circle())
                        }
                        .accessibilityLabel(liveVoice.speakerMuted ? uiText("Unmute speaker", "Activar altavoz") : uiText("Mute speaker", "Silenciar altavoz"))
                    }

                    Button {
                        store.liveVoiceAutoStartAfterSave = false
                        store.showLiveVoiceSettingsSheet = true
                    } label: {
                        Image(systemName: "slider.horizontal.3")
                            .font(.system(size: 13))
                            .foregroundColor(CockpitTheme.muted)
                            .frame(width: 30, height: 30)
                            .background(CockpitTheme.elevated)
                            .clipShape(Circle())
                    }
                    .accessibilityLabel(uiText("Live Voice settings", "Ajustes de Voz en Vivo"))

                    Button {
                        withAnimation(reduceMotion ? nil : .spring(response: 0.25, dampingFraction: 0.82)) {
                            liveVoice.toggleCollapsed()
                        }
                    } label: {
                        Image(systemName: liveVoice.collapsed ? "chevron.up" : "chevron.down")
                            .font(.system(size: 12, weight: .semibold))
                            .foregroundColor(CockpitTheme.muted)
                            .frame(width: 26, height: 26)
                    }
                    .accessibilityLabel(liveVoice.collapsed ? uiText("Expand transcript", "Mostrar transcripción") : uiText("Collapse transcript", "Ocultar transcripción"))

                    Button {
                        if active {
                            liveVoice.stop(clearBanner: true)
                        } else {
                            liveVoice.dismissNoticeOrError()
                        }
                    } label: {
                        HStack(spacing: 4) {
                            Image(systemName: "xmark")
                                .font(.system(size: 10, weight: .bold))
                            Text(active ? uiText("End", "Fin") : uiText("Close", "Cerrar"))
                                .font(.system(size: 11, weight: .bold))
                        }
                        .foregroundColor(endFg)
                        .padding(.horizontal, 10)
                        .frame(height: 28)
                        .background(endBg)
                        .clipShape(Capsule())
                    }
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)

            if !liveVoice.collapsed {
                Rectangle()
                    .fill(CockpitTheme.border)
                    .frame(height: 1)

                VStack(alignment: .leading, spacing: 8) {
                    ScrollViewReader { proxy in
                        ScrollView(.vertical, showsIndicators: false) {
                            VStack(alignment: .leading, spacing: 6) {
                                transcriptContent
                                Color.clear.frame(height: 1).id("lv-bottom")
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                        }
                        .frame(maxHeight: 146)
                        .onChange(of: liveVoice.outputTranscript) { _ in
                            proxy.scrollTo("lv-bottom", anchor: .bottom)
                        }
                        .onChange(of: liveVoice.inputTranscript) { _ in
                            proxy.scrollTo("lv-bottom", anchor: .bottom)
                        }
                    }

                    if active && liveVoice.mode == .pushToTalk {
                        Button {
                            liveVoice.toggleMic()
                        } label: {
                            HStack(spacing: 6) {
                                Image(systemName: liveVoice.micActive ? "mic.fill" : "mic")
                                    .font(.system(size: 13, weight: .semibold))
                                Text(liveVoice.micActive ? uiText("Speaking… tap to pause", "Hablando… toca para pausar") : uiText("Tap to speak (push to talk)", "Toca para hablar (Push-to-Talk)"))
                                    .font(.system(size: 12, weight: .bold))
                            }
                            .foregroundColor(liveVoice.micActive ? CockpitTheme.connectedGreen : CockpitTheme.ink)
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 8)
                            .background(liveVoice.micActive ? CockpitTheme.greenTint : CockpitTheme.elevated)
                            .overlay(
                                RoundedRectangle(cornerRadius: 12).stroke(
                                    liveVoice.micActive ? CockpitTheme.connectedGreen : CockpitTheme.border,
                                    lineWidth: 1
                                )
                            )
                            .cornerRadius(12)
                        }
                    }
                }
                .padding(.horizontal, 13)
                .padding(.vertical, 9)
            }
        }
        .background(CockpitTheme.card)
        .overlay(RoundedRectangle(cornerRadius: 18).stroke(CockpitTheme.border, lineWidth: 1))
        .cornerRadius(18)
    }

    @ViewBuilder
    private var transcriptContent: some View {
        let err = liveVoice.errorMessage?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let outTxt = liveVoice.outputTranscript.trimmingCharacters(in: .whitespacesAndNewlines)
        let inTxt = liveVoice.inputTranscript.trimmingCharacters(in: .whitespacesAndNewlines)
        let notice = liveVoice.notice?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""

        if !err.isEmpty {
            Text(err)
                .font(.system(size: 13))
                .foregroundColor(CockpitTheme.dangerRed)
        } else {
            if !outTxt.isEmpty {
                let parts = splitLiveGreeting(outTxt)
                if let lead = parts.0 {
                    Text(lead)
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundColor(CockpitTheme.ink)
                }
                if !parts.1.isEmpty {
                    Text(parts.1)
                        .font(.system(size: 13))
                        .foregroundColor(CockpitTheme.ink.opacity(0.88))
                }
            }
            if !inTxt.isEmpty {
                Text(uiText("You: \(inTxt)", "Tú: \(inTxt)"))
                    .font(.system(size: outTxt.isEmpty ? 13 : 11.5))
                    .foregroundColor(CockpitTheme.muted)
            }
            if !notice.isEmpty {
                Text(notice)
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundColor(CockpitTheme.accent)
            }
            if outTxt.isEmpty && inTxt.isEmpty && notice.isEmpty {
                let placeholder: String = {
                    if liveVoice.state == .connecting { return uiText("Connecting to Gemini Live…", "Conectando con Gemini Live…") }
                    if liveVoice.mode == .pushToTalk && !liveVoice.micActive {
                        return uiText("Tap the microphone to speak…", "Toca el botón de micrófono para hablar…")
                    }
                    return uiText("Listening… speak naturally", "Escuchando… habla con naturalidad")
                }()
                Text(placeholder)
                    .font(.system(size: 13))
                    .foregroundColor(CockpitTheme.muted)
            }
        }
    }

    private func splitLiveGreeting(_ raw: String) -> (String?, String) {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if let nl = trimmed.firstIndex(of: "\n") {
            let head = String(trimmed[..<nl]).trimmingCharacters(in: .whitespaces)
            let tail = String(trimmed[trimmed.index(after: nl)...]).trimmingCharacters(in: .whitespacesAndNewlines)
            if !head.isEmpty && !tail.isEmpty && head.count <= 42 {
                return (head, tail)
            }
        }
        for idx in trimmed.indices {
            let ch = trimmed[idx]
            if ch == "!" || ch == "?" || ch == "." {
                let after = trimmed.index(after: idx)
                let head = String(trimmed[..<after]).trimmingCharacters(in: .whitespaces)
                let tail = String(trimmed[after...]).trimmingCharacters(in: .whitespacesAndNewlines)
                if !tail.isEmpty && head.count <= 32 {
                    return (head, tail)
                }
                break
            }
        }
        return (nil, trimmed)
    }
}

/// Hoja de ajustes y primera vez para Voz en Vivo (BYOK · Gemini Live).
struct LiveVoiceSettingsSheetView: View {
    @EnvironmentObject var store: CockpitStore
    @ObservedObject var liveVoice: LiveVoiceManager
    @Environment(\.dismiss) private var dismiss

    @State private var confirmKeyRemoval = false
    @State private var apiKeyInput: String = ""
    @State private var selectedVoice: String = "Aoede"
    @State private var selectedMode: LiveVoiceMode = .continuous
    @State private var echoGuard: Bool = true

    var body: some View {
        let _ = store.themeRevision
        let existingDedicated = liveVoice.dedicatedApiKey()
        let resolvedKey = liveVoice.resolvedApiKey()

        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    Text(uiText("Use your own GEMINI_API_KEY from Google AI Studio (free tier or pay as you go). Audio is sent only while the live session is active.", "Usa tu propia GEMINI_API_KEY de Google AI Studio (Free Tier o pago por uso). El audio solo se transmite mientras la sesión en vivo está activa."))
                        .font(.system(size: 12))
                        .foregroundColor(CockpitTheme.muted)

                    VStack(alignment: .leading, spacing: 8) {
                        HStack {
                            Text("GEMINI_API_KEY (BYOK)")
                                .font(.system(size: 11, weight: .bold))
                                .foregroundColor(CockpitTheme.muted)
                            Spacer()
                            if !resolvedKey.isEmpty {
                                Text(LiveVoiceManager.maskKey(resolvedKey))
                                    .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                    .foregroundColor(CockpitTheme.connectedGreen)
                            }
                        }

                        SecureField(
                            !resolvedKey.isEmpty && existingDedicated.isEmpty
                                ? uiText("Using the local AI Gemini key (\(LiveVoiceManager.maskKey(resolvedKey)))", "Usando clave Gemini de IA local (\(LiveVoiceManager.maskKey(resolvedKey)))")
                                : uiText("Paste your GEMINI_API_KEY (AIza…)", "Pega tu GEMINI_API_KEY (AIza…)"),
                            text: $apiKeyInput
                        )
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .font(.system(size: 14))
                        .foregroundColor(CockpitTheme.ink)
                        .padding(12)
                        .background(CockpitTheme.inputBg)
                        .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.border, lineWidth: 1))
                        .cornerRadius(10)

                        HStack(spacing: 8) {
                            if let url = URL(string: "https://aistudio.google.com/apikey") {
                                Link(destination: url) {
                                    HStack(spacing: 5) {
                                        Image(systemName: "arrow.up.right.square")
                                            .font(.system(size: 12))
                                        Text(uiText("Get a key in AI Studio", "Obtener clave en AI Studio"))
                                            .font(.system(size: 12, weight: .semibold))
                                    }
                                    .foregroundColor(CockpitTheme.ink)
                                    .frame(maxWidth: .infinity)
                                    .padding(.vertical, 9)
                                    .background(CockpitTheme.elevated)
                                    .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.border, lineWidth: 1))
                                    .cornerRadius(10)
                                }
                            }
                            if !existingDedicated.isEmpty {
                                Button {
                                    confirmKeyRemoval = true
                                } label: {
                                    Text(uiText("Delete", "Borrar"))
                                        .font(.system(size: 12, weight: .bold))
                                        .foregroundColor(CockpitTheme.dangerRed)
                                        .padding(.horizontal, 14)
                                        .padding(.vertical, 9)
                                        .background(CockpitTheme.dangerTint)
                                        .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.dangerRed, lineWidth: 1))
                                        .cornerRadius(10)
                                }
                            }
                        }
                    }

                    VStack(alignment: .leading, spacing: 8) {
                        Text(uiText("MICROPHONE MODE", "MODO DE MICRÓFONO"))
                            .font(.system(size: 11, weight: .bold))
                            .foregroundColor(CockpitTheme.muted)
                        HStack(spacing: 8) {
                            ForEach(LiveVoiceMode.allCases) { m in
                                let sel = (m == selectedMode)
                                Button {
                                    selectedMode = m
                                } label: {
                                    Text(m.label)
                                        .font(.system(size: 13, weight: .bold))
                                        .foregroundColor(sel ? CockpitTheme.primaryFg : CockpitTheme.ink)
                                        .frame(maxWidth: .infinity)
                                        .padding(.vertical, 10)
                                        .background(sel ? CockpitTheme.primaryBg : CockpitTheme.elevated)
                                        .overlay(RoundedRectangle(cornerRadius: 12).stroke(sel ? CockpitTheme.primaryBg : CockpitTheme.border, lineWidth: 1))
                                        .cornerRadius(12)
                                }
                            }
                        }
                    }

                    VStack(alignment: .leading, spacing: 8) {
                        Text(uiText("ASSISTANT VOICE", "VOZ DEL ASISTENTE"))
                            .font(.system(size: 11, weight: .bold))
                            .foregroundColor(CockpitTheme.muted)
                        ScrollView(.horizontal, showsIndicators: false) {
                            HStack(spacing: 6) {
                                ForEach(LiveVoiceManager.voices, id: \.self) { v in
                                    let sel = (v == selectedVoice)
                                    Button {
                                        selectedVoice = v
                                    } label: {
                                        Text(v)
                                            .font(.system(size: 12, weight: .bold))
                                            .foregroundColor(sel ? CockpitTheme.primaryFg : CockpitTheme.ink)
                                            .padding(.horizontal, 13)
                                            .padding(.vertical, 8)
                                            .background(sel ? CockpitTheme.primaryBg : CockpitTheme.elevated)
                                            .overlay(RoundedRectangle(cornerRadius: 14).stroke(sel ? CockpitTheme.primaryBg : CockpitTheme.border, lineWidth: 1))
                                            .cornerRadius(14)
                                    }
                                }
                            }
                        }
                    }

                    Toggle(isOn: $echoGuard) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(uiText("Echo protection", "Protección contra eco"))
                                .font(.system(size: 14, weight: .semibold))
                                .foregroundColor(CockpitTheme.ink)
                            Text(echoGuard ? uiText("Pause microphone input while the AI speaks", "Pausa envío de mic mientras habla la IA") : uiText("Allow interruptions at any time", "Permite interrupción continua"))
                                .font(.system(size: 12))
                                .foregroundColor(CockpitTheme.muted)
                        }
                    }
                    .tint(CockpitTheme.connectedGreen)
                    .padding(12)
                    .background(CockpitTheme.card)
                    .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                    .cornerRadius(12)

                    Button {
                        let entered = apiKeyInput.trimmingCharacters(in: .whitespacesAndNewlines)
                        liveVoice.saveSettings(
                            apiKey: entered.isEmpty ? nil : entered,
                            voice: selectedVoice,
                            mode: selectedMode,
                            echoGuard: echoGuard
                        )
                        let shouldStart = store.liveVoiceAutoStartAfterSave || !liveVoice.isActive
                        dismiss()
                        if shouldStart {
                            if liveVoice.hasApiKey() {
                                liveVoice.start()
                            } else {
                                store.showToast(uiText("Enter your GEMINI_API_KEY first", "Ingresa tu GEMINI_API_KEY primero"))
                            }
                        } else {
                            store.showToast(uiText("Live Voice settings saved", "Ajustes de Voz en Vivo guardados"))
                        }
                    } label: {
                        HStack(spacing: 8) {
                            LiveVoiceWaveformView(color: CockpitTheme.primaryFg, active: false, level: 0)
                            Text(store.liveVoiceAutoStartAfterSave || !liveVoice.isActive ? uiText("Save and start Live Voice", "Guardar e iniciar Voz en Vivo") : uiText("Save settings", "Guardar ajustes"))
                                .font(.system(size: 14, weight: .bold))
                                .foregroundColor(CockpitTheme.primaryFg)
                        }
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 13)
                        .background(CockpitTheme.primaryBg)
                        .cornerRadius(14)
                    }
                }
                .padding(18)
            }
            .background(CockpitTheme.popoverBg.ignoresSafeArea())
            .alert(uiText("Delete Live Voice key?", "¿Borrar la clave de Voz en Vivo?"), isPresented: $confirmKeyRemoval) {
                Button(uiText("Delete", "Borrar"), role: .destructive) {
                    liveVoice.removeDedicatedKey()
                    apiKeyInput = ""
                }
                Button(uiText("Cancel", "Cancelar"), role: .cancel) {}
            } message: {
                Text(uiText("Only the dedicated voice key on this phone will be removed.",
                            "Solo se borrará la clave de voz guardada en este teléfono."))
            }
            .navigationTitle(uiText("Live Voice", "Voz en Vivo"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(uiText("Close", "Cerrar")) { dismiss() }
                        .foregroundColor(CockpitTheme.muted)
                }
            }
            .onAppear {
                apiKeyInput = liveVoice.dedicatedApiKey()
                selectedVoice = liveVoice.voiceName
                selectedMode = liveVoice.mode
                echoGuard = liveVoice.echoGuard
            }
        }
    }
}
