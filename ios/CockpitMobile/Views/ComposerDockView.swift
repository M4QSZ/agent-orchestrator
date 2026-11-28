import SwiftUI

/// Compositor flotante inferior en paridad 1:1 con `CockpitLayout.kt` / `CockpitActivity.kt`:
/// - Sin chip de Permisos en el compositor (Permisos vive dentro del botón de IA).
/// - Píldora IA/ritmo adaptativa (retrato compacto + esfuerzo; horizontal completo sin "Auto" duplicado).
/// - Botón Guiar a la derecha junto a Enviar (solo cuando el agente corre y hay texto; icono en retrato, icono+etiqueta en horizontal).
/// - El botón Enviar se transforma en Detener cuando el agente corre y la caja está vacía.
struct ComposerDockView: View {
    @EnvironmentObject var store: CockpitStore
    @ObservedObject var voice: VoiceDictationManager
    let isLandscape: Bool

    private var placeholder: String {
        if store.localAiMode { return "Escribe en modo sin PC…" }
        if store.proMode { return "Escribe o guía al agente…" }
        return "Escribe un mensaje…"
    }

    private var isAutoModel: Bool {
        store.selectedModelId == nil || store.selectedModelId?.isEmpty == true
    }

    private var hasText: Bool {
        !store.composerText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    private var showStop: Bool {
        store.isRunning && !hasText && !store.localAiMode
    }

    private var showSteer: Bool {
        store.isRunning && hasText && !store.localAiMode
    }

    private var canSend: Bool {
        store.localAiMode || store.node != nil
    }

    var body: some View {
        let _ = store.themeRevision
        let pillLabel = store.aiPillLabel(landscape: isLandscape)
        let pillMeta = store.aiPillMeta(landscape: isLandscape)

        VStack(spacing: 0) {
            VStack(spacing: 8) {
                TextField(placeholder, text: $store.composerText, axis: .vertical)
                    .lineLimit(1...5)
                    .font(.system(size: 15))
                    .foregroundColor(CockpitTheme.ink)
                    .padding(.horizontal, 4)
                    .padding(.top, 4)

                Rectangle()
                    .fill(CockpitTheme.border)
                    .frame(height: 1)

                HStack(spacing: 6) {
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
                                    Image(systemName: "sparkles")
                                        .font(.system(size: 12))
                                        .foregroundColor((isAutoModel || store.localAiMode) ? CockpitTheme.ink : CockpitTheme.muted)
                                    Text(pillLabel)
                                        .font(.system(size: 12, weight: .bold))
                                        .foregroundColor(CockpitTheme.ink)
                                        .lineLimit(1)
                                    if !pillMeta.isEmpty {
                                        Text(pillMeta)
                                            .font(.system(size: 11))
                                            .foregroundColor(CockpitTheme.muted)
                                            .lineLimit(1)
                                    }
                                    Image(systemName: "chevron.down")
                                        .font(.system(size: 10, weight: .semibold))
                                        .foregroundColor(CockpitTheme.muted)
                                }
                                .padding(.horizontal, 10)
                                .frame(height: 32)
                                .background(CockpitTheme.elevated)
                                .overlay(
                                    RoundedRectangle(cornerRadius: 16)
                                        .stroke(CockpitTheme.border, lineWidth: 1)
                                )
                                .cornerRadius(16)
                            }
                        }
                    }

                    Button {
                        let base = store.composerText.trimmingCharacters(in: .whitespacesAndNewlines)
                        voice.toggleRecording { spoken in
                            store.composerText = base.isEmpty ? spoken : "\(base) \(spoken)"
                        }
                    } label: {
                        Image(systemName: voice.isRecording ? "waveform.circle.fill" : "mic")
                            .font(.system(size: 17))
                            .foregroundColor(voice.isRecording ? CockpitTheme.dangerRed : CockpitTheme.muted)
                            .frame(width: 36, height: 36)
                    }

                    if showSteer {
                        Button {
                            if voice.isRecording { voice.stopRecording() }
                            store.steerNow()
                        } label: {
                            HStack(spacing: 6) {
                                Image(systemName: "safari")
                                    .font(.system(size: 15))
                                    .foregroundColor(CockpitTheme.ink)
                                if isLandscape {
                                    Text("Guiar")
                                        .font(.system(size: 12, weight: .bold))
                                        .foregroundColor(CockpitTheme.ink)
                                }
                            }
                            .padding(.horizontal, isLandscape ? 11 : 0)
                            .frame(width: isLandscape ? nil : 36, height: 36)
                            .background(CockpitTheme.elevated)
                            .overlay(RoundedRectangle(cornerRadius: 18).stroke(CockpitTheme.hairlineStrong, lineWidth: 1))
                            .cornerRadius(18)
                        }
                    }

                    if showStop {
                        Button {
                            store.stopRunning()
                        } label: {
                            Image(systemName: "stop.fill")
                                .font(.system(size: 13))
                                .foregroundColor(CockpitTheme.dangerRed)
                                .frame(width: 36, height: 36)
                                .background(CockpitTheme.dangerTint)
                                .overlay(Circle().stroke(CockpitTheme.dangerRed, lineWidth: 1))
                                .clipShape(Circle())
                        }
                    } else {
                        Button {
                            if voice.isRecording { voice.stopRecording() }
                            store.sendPrompt()
                        } label: {
                            Image(systemName: "arrow.up")
                                .font(.system(size: 15, weight: .bold))
                                .foregroundColor(CockpitTheme.primaryFg)
                                .frame(width: 36, height: 36)
                                .background(CockpitTheme.primaryBg)
                                .clipShape(Circle())
                        }
                        .opacity(canSend ? 1 : 0.35)
                        .disabled(!canSend)
                    }
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 9)
            .background(CockpitTheme.card)
            .overlay(RoundedRectangle(cornerRadius: 22).stroke(CockpitTheme.border, lineWidth: 1))
            .cornerRadius(22)
            .padding(.horizontal, 12)
            .padding(.top, 6)
            .padding(.bottom, 10)
        }
        .background(CockpitTheme.dockBg)
        .onChange(of: voice.errorMessage) { err in
            if let err { store.statusBanner = err }
        }
    }
}
