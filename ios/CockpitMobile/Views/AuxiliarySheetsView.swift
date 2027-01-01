import SwiftUI
import UIKit

/// Hojas auxiliares: Uso y recursos, Archivos modificados, Solicitudes interactivas del agente
/// (incluyendo envío de portapapeles) y configuración de API key para IA directa en el teléfono.

struct UsageSheetView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    if !store.snapshot.resources.isEmpty {
                        Text(store.snapshot.resources)
                            .font(.system(size: 12, design: .monospaced))
                            .foregroundColor(CockpitTheme.muted)
                    }
                    if store.snapshot.usageLines.isEmpty {
                        Text(uiText("No usage data available yet.", "Sin métricas de uso disponibles todavía."))
                            .font(.system(size: 14))
                            .foregroundColor(CockpitTheme.muted)
                            .padding(.vertical, 12)
                    } else {
                        ForEach(store.snapshot.usageLines, id: \.self) { line in
                            Text(line)
                                .font(.system(size: 13))
                                .foregroundColor(CockpitTheme.ink)
                                .textSelection(.enabled)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .padding(12)
                                .background(CockpitTheme.card)
                                .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                                .cornerRadius(12)
                        }
                    }
                }
                .padding(18)
            }
            .background(CockpitTheme.popoverBg.ignoresSafeArea())
            .navigationTitle(uiText("Usage and resources", "Uso y recursos"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(uiText("Close", "Cerrar")) { dismiss() }.foregroundColor(CockpitTheme.muted)
                }
            }
        }
    }
}

struct ModifiedFilesSheetView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let files = store.activeThreadModifiedFiles
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    if store.isLoadingDiff {
                        HStack(spacing: 8) {
                            ProgressView().tint(CockpitTheme.muted)
                            Text(uiText("Checking /v1/diff on your PC…", "Consultando /v1/diff en tu PC…"))
                                .font(.system(size: 12))
                                .foregroundColor(CockpitTheme.muted)
                        }
                        .padding(.vertical, 6)
                    }
                    if let diff = store.liveDiff, (!diff.files.isEmpty || !diff.hunks.isEmpty) {
                        HStack {
                            Text(uiText("Branch \(diff.branch) → \(diff.baseBranch)", "Rama \(diff.branch) → \(diff.baseBranch)"))
                                .font(.system(size: 12, weight: .semibold, design: .monospaced))
                                .foregroundColor(CockpitTheme.ink)
                            Spacer()
                            Text("+\(diff.totalAdditions) / -\(diff.totalDeletions)")
                                .font(.system(size: 12, weight: .bold, design: .monospaced))
                                .foregroundColor(CockpitTheme.muted)
                        }
                        ForEach(diff.files) { df in
                            Button {
                                UIPasteboard.general.string = df.path
                                store.showToast(uiText("Path copied", "Ruta copiada"))
                            } label: {
                                HStack(spacing: 10) {
                                    Text(df.section.prefix(1).uppercased())
                                        .font(.system(size: 11, weight: .bold, design: .monospaced))
                                        .foregroundColor(CockpitTheme.ink)
                                        .frame(width: 26, height: 26)
                                        .background(CockpitTheme.elevated)
                                        .cornerRadius(7)
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(df.path.split(separator: "/").last.map(String.init) ?? df.path)
                                            .font(.system(size: 13, weight: .semibold))
                                            .foregroundColor(CockpitTheme.ink)
                                        Text("[\(df.section)] \(df.path) · +\(df.additions)/-\(df.deletions)")
                                            .font(.system(size: 11, design: .monospaced))
                                            .foregroundColor(CockpitTheme.muted)
                                            .lineLimit(2)
                                    }
                                    Spacer()
                                }
                                .padding(10)
                                .background(CockpitTheme.card)
                                .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                                .cornerRadius(12)
                            }
                        }
                        if !diff.hunks.isEmpty {
                            Text(uiText("Preview changes", "Vista previa de hunks"))
                                .font(.system(size: 12, weight: .bold))
                                .foregroundColor(CockpitTheme.ink)
                                .padding(.top, 6)
                            ForEach(diff.hunks) { hunk in
                                VStack(alignment: .leading, spacing: 3) {
                                    Text("\(hunk.file) · \(hunk.header)")
                                        .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                        .foregroundColor(Color.blue.opacity(0.9))
                                    ForEach(Array(hunk.bodyLines.enumerated()), id: \.offset) { _, line in
                                        Text(line)
                                            .font(.system(size: 10, design: .monospaced))
                                            .foregroundColor(
                                                line.hasPrefix("+") ? Color.green :
                                                line.hasPrefix("-") ? Color.red : CockpitTheme.muted
                                            )
                                            .frame(maxWidth: .infinity, alignment: .leading)
                                    }
                                }
                                .padding(10)
                                .background(CockpitTheme.card)
                                .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.border, lineWidth: 1))
                                .cornerRadius(10)
                            }
                        }
                        Button {
                            store.composerText = uiText(
                                "Review the current diff on `\(diff.branch)` (+\(diff.totalAdditions)/-\(diff.totalDeletions)) and flag any risks before I commit.",
                                "Revisa el diff actual en `\(diff.branch)` (+\(diff.totalAdditions)/-\(diff.totalDeletions)) y dime si hay riesgos antes de hacer commit."
                            )
                            dismiss()
                        } label: {
                            Text(uiText("Request review in chat", "Pedir revisión en el chat"))
                                .font(.system(size: 14, weight: .bold))
                                .foregroundColor(CockpitTheme.primaryFg)
                                .frame(maxWidth: .infinity)
                                .frame(height: 44)
                                .background(CockpitTheme.primaryBg)
                                .cornerRadius(12)
                        }
                        .padding(.top, 6)
                    } else if files.isEmpty && !store.isLoadingDiff {
                        Text(uiText("No modified files yet.", "Sin archivos modificados todavía."))
                            .font(.system(size: 13))
                            .foregroundColor(CockpitTheme.muted)
                            .padding(.vertical, 12)
                    } else {
                        ForEach(files) { mf in
                            Button {
                                UIPasteboard.general.string = mf.path
                                store.showToast(uiText("Path copied", "Ruta copiada"))
                            } label: {
                                HStack(spacing: 10) {
                                    Image(systemName: "doc.text.magnifyingglass")
                                        .font(.system(size: 15))
                                        .foregroundColor(CockpitTheme.muted)
                                        .frame(width: 32, height: 32)
                                        .background(CockpitTheme.elevated)
                                        .cornerRadius(9)
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(mf.name).font(.system(size: 14, weight: .semibold)).foregroundColor(CockpitTheme.ink)
                                        Text(mf.path).font(.system(size: 11, design: .monospaced)).foregroundColor(CockpitTheme.muted).lineLimit(2)
                                        if let summary = mf.summary, !summary.isEmpty {
                                            Text(summary).font(.system(size: 11)).foregroundColor(CockpitTheme.dim).lineLimit(2)
                                        }
                                    }
                                    Spacer()
                                }
                                .padding(12)
                                .background(CockpitTheme.card)
                                .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                                .cornerRadius(12)
                            }
                        }
                    }
                }
                .padding(18)
            }
            .background(CockpitTheme.popoverBg.ignoresSafeArea())
            .navigationTitle(uiText("Diff and files (\(store.liveDiff?.files.count ?? files.count))", "Diff y archivos (\(store.liveDiff?.files.count ?? files.count))"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(uiText("Close", "Cerrar")) { dismiss() }.foregroundColor(CockpitTheme.muted)
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(uiText("Refresh", "Actualizar")) { store.loadLiveDiff() }.foregroundColor(CockpitTheme.ink)
                }
            }
            .onAppear {
                store.loadLiveDiff()
            }
        }
    }
}

struct DeviceRequestSheetView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.dismiss) private var dismiss
    let request: DeviceRequest

    var body: some View {
        NavigationStack {
            VStack(alignment: .leading, spacing: 14) {
                Text(uiText("Request from", "Solicitud enviada desde") + " " + (store.node?.displayHost ?? uiText("your PC", "tu PC")))
                    .font(.system(size: 12))
                    .foregroundColor(CockpitTheme.muted)

                if !request.body.isEmpty {
                    Text(request.body)
                        .font(.system(size: 13))
                        .foregroundColor(CockpitTheme.ink)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(12)
                        .background(CockpitTheme.card)
                        .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                        .cornerRadius(12)
                }

                if request.kind == "clipboard" {
                    Button {
                        let clip = UIPasteboard.general.string ?? ""
                        store.respondToDeviceRequest(request, approved: true, replyText: clip)
                        dismiss()
                    } label: {
                        Text(uiText("Send clipboard to PC", "Enviar portapapeles a la PC"))
                            .font(.system(size: 14, weight: .bold))
                            .foregroundColor(CockpitTheme.primaryFg)
                            .frame(maxWidth: .infinity)
                            .frame(height: 46)
                            .background(CockpitTheme.primaryBg)
                            .cornerRadius(12)
                    }
                }

                HStack(spacing: 10) {
                    Button {
                        store.respondToDeviceRequest(request, approved: false, replyText: "Rechazado desde iOS")
                        dismiss()
                    } label: {
                        Text(uiText("Reject", "Rechazar"))
                            .font(.system(size: 14, weight: .bold))
                            .foregroundColor(CockpitTheme.dangerRed)
                            .frame(maxWidth: .infinity)
                            .frame(height: 46)
                            .background(CockpitTheme.dangerTint)
                            .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.dangerRed, lineWidth: 1))
                            .cornerRadius(12)
                    }

                    Button {
                        store.respondToDeviceRequest(request, approved: true, replyText: "Aprobado desde iOS")
                        dismiss()
                    } label: {
                        Text(uiText("Approve", "Aprobar"))
                            .font(.system(size: 14, weight: .bold))
                            .foregroundColor(CockpitTheme.primaryFg)
                            .frame(maxWidth: .infinity)
                            .frame(height: 46)
                            .background(CockpitTheme.primaryBg)
                            .cornerRadius(12)
                    }
                }
                Spacer()
            }
            .padding(18)
            .background(CockpitTheme.popoverBg.ignoresSafeArea())
            .navigationTitle(request.title)
            .navigationBarTitleDisplayMode(.inline)
        }
    }
}

struct LocalAiKeySheetView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.dismiss) private var dismiss
    @State private var apiKey = ""

    var body: some View {
        let _ = store.themeRevision
        NavigationStack {
            VStack(alignment: .leading, spacing: 14) {
                Text(uiText("Use your OpenRouter, Grok (xAI) or Gemini API key to chat without a PC. Your key is encrypted in the iOS Keychain.", "Usa tu API key de OpenRouter, Grok (xAI) o Gemini para chatear sin PC. Se guarda cifrada en el Keychain de iOS."))
                    .font(.system(size: 13))
                    .foregroundColor(CockpitTheme.muted)

                SecureField(uiText("Paste API key (sk-or-..., xai-... or AIza...)", "Pega tu API key (sk-or-..., xai-... o AIza...)"), text: $apiKey)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .font(.system(size: 14, design: .monospaced))
                    .foregroundColor(CockpitTheme.ink)
                    .padding(12)
                    .background(CockpitTheme.inputBg)
                    .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.border, lineWidth: 1))
                    .cornerRadius(10)

                Button {
                    store.saveLocalAiKey(apiKey)
                    dismiss()
                } label: {
                    HStack(spacing: 6) {
                        Image(systemName: "sparkles")
                        Text(store.localAiKeyOpenAfterSave ? uiText("Save and open chat", "Guardar y abrir chat") : uiText("Save API key", "Guardar API key"))
                            .font(.system(size: 14, weight: .bold))
                    }
                    .foregroundColor(CockpitTheme.primaryFg)
                    .frame(maxWidth: .infinity)
                    .frame(height: 46)
                    .background(CockpitTheme.primaryBg)
                    .cornerRadius(12)
                }
                .disabled(apiKey.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                Spacer()
            }
            .padding(18)
            .background(CockpitTheme.popoverBg.ignoresSafeArea())
            .navigationTitle(uiText("AI on your phone (no PC)", "IA en el Teléfono (sin PC)"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(uiText("Close", "Cerrar")) { dismiss() }.foregroundColor(CockpitTheme.muted)
                }
            }
            .onAppear {
                if apiKey.isEmpty {
                    apiKey = store.store.get("phone_ai_key") ?? ""
                }
            }
        }
    }
}

struct LocalAiControlSheetView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let _ = store.themeRevision
        let key = store.store.get("phone_ai_key") ?? ""
        let prov = key.hasPrefix("sk-or-")
            ? "OpenRouter (openrouter/free)"
            : (key.hasPrefix("xai-") ? "Grok · xAI (grok-3-mini)" : "Gemini (gemini-2.5-flash)")

        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    Text(prov)
                        .font(.system(size: 12))
                        .foregroundColor(CockpitTheme.muted)

                    controlCard(icon: "plus", title: uiText("New local conversation", "Nueva conversación local"), subtitle: uiText("Start a separate chat on this phone", "Empieza un chat separado en el teléfono")) {
                        dismiss()
                        store.startNewLocalChat()
                    }
                    controlCard(icon: "line.3.horizontal", title: uiText("View my local chats", "Ver mis chats locales"), subtitle: uiText("Saved conversations: \(store.localChats.count)", "\(store.localChats.count) conversación(es) guardada(s)")) {
                        dismiss()
                        DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) {
                            store.showDrawer = true
                        }
                    }
                    controlCard(
                        icon: "keyboard",
                        title: uiText("Change API key", "Cambiar API key"),
                        subtitle: key.isEmpty ? uiText("Not configured", "Sin configurar") : uiText("Configured (\(String(key.prefix(6)))…)", "Configurada (\(String(key.prefix(6)))…)")
                    ) {
                        dismiss()
                        DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) {
                            store.openLocalAiKeySheet(openAfterSave: false)
                        }
                    }
                    controlCard(
                        icon: "arrow.left",
                        title: store.node != nil ? uiText("Back to my PC", "Volver a mi PC") : uiText("Exit local AI", "Salir de IA local"),
                        subtitle: store.node != nil ? uiText("Return to the chat on your PC", "Regresar al chat de tu PC") : uiText("Back to the home screen", "Volver a la pantalla de inicio")
                    ) {
                        dismiss()
                        store.exitLocalAiMode()
                    }
                }
                .padding(18)
            }
            .background(CockpitTheme.popoverBg.ignoresSafeArea())
            .navigationTitle(uiText("Local AI on this phone", "IA local en teléfono"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(uiText("Close", "Cerrar")) { dismiss() }.foregroundColor(CockpitTheme.muted)
                }
            }
        }
    }

    private func controlCard(icon: String, title: String, subtitle: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 10) {
                Image(systemName: icon)
                    .font(.system(size: 15))
                    .foregroundColor(CockpitTheme.muted)
                    .frame(width: 32, height: 32)
                    .background(CockpitTheme.elevated)
                    .overlay(RoundedRectangle(cornerRadius: 9).stroke(CockpitTheme.border, lineWidth: 1))
                    .cornerRadius(9)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.system(size: 14, weight: .semibold)).foregroundColor(CockpitTheme.ink)
                    Text(subtitle).font(.system(size: 12)).foregroundColor(CockpitTheme.muted).lineLimit(2)
                }
                Spacer()
            }
            .padding(12)
            .background(CockpitTheme.card)
            .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
            .cornerRadius(12)
        }
    }
}
