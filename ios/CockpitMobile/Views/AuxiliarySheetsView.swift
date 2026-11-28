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
                        Text("Sin métricas de uso disponibles todavía.")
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
            .navigationTitle("Uso y recursos")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cerrar") { dismiss() }.foregroundColor(CockpitTheme.muted)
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
                            Text("Consultando /v1/diff en tu PC…")
                                .font(.system(size: 12))
                                .foregroundColor(CockpitTheme.muted)
                        }
                        .padding(.vertical, 6)
                    }
                    if let diff = store.liveDiff, (!diff.files.isEmpty || !diff.hunks.isEmpty) {
                        HStack {
                            Text("Rama \(diff.branch) → \(diff.baseBranch)")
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
                                store.showToast("Ruta copiada")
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
                            Text("Vista previa de hunks")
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
                            store.composerText = "Revisa el diff actual en `\(diff.branch)` (+\(diff.totalAdditions)/-\(diff.totalDeletions)) y dime si hay riesgos antes de hacer commit."
                            dismiss()
                        } label: {
                            Text("Pedir revisión en el chat")
                                .font(.system(size: 14, weight: .bold))
                                .foregroundColor(CockpitTheme.primaryFg)
                                .frame(maxWidth: .infinity)
                                .frame(height: 44)
                                .background(CockpitTheme.primaryBg)
                                .cornerRadius(12)
                        }
                        .padding(.top, 6)
                    } else if files.isEmpty && !store.isLoadingDiff {
                        Text("Sin archivos modificados todavía.")
                            .font(.system(size: 13))
                            .foregroundColor(CockpitTheme.muted)
                            .padding(.vertical, 12)
                    } else {
                        ForEach(files) { mf in
                            Button {
                                UIPasteboard.general.string = mf.path
                                store.showToast("Ruta copiada")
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
            .navigationTitle("Diff y archivos (\(store.liveDiff?.files.count ?? files.count))")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cerrar") { dismiss() }.foregroundColor(CockpitTheme.muted)
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Actualizar") { store.loadLiveDiff() }.foregroundColor(CockpitTheme.ink)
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
                Text("Solicitud enviada desde \(store.node?.displayHost ?? "tu PC")")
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
                        Text("Enviar portapapeles a la PC")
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
                        Text("Rechazar")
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
                        Text("Aprobar")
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
                Text("Usa tu API key de OpenRouter o Gemini para chatear sin PC. Se guarda cifrada en el Keychain de iOS.")
                    .font(.system(size: 13))
                    .foregroundColor(CockpitTheme.muted)

                SecureField("Pega tu API key (sk-or-... o AIza...)", text: $apiKey)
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
                        Text(store.localAiKeyOpenAfterSave ? "Guardar y abrir chat" : "Guardar API key")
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
            .navigationTitle("IA en el Teléfono (sin PC)")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cerrar") { dismiss() }.foregroundColor(CockpitTheme.muted)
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
        let prov = key.hasPrefix("sk-or-") ? "OpenRouter (openrouter/free)" : "Gemini (gemini-2.5-flash)"

        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    Text(prov)
                        .font(.system(size: 12))
                        .foregroundColor(CockpitTheme.muted)

                    controlCard(icon: "plus", title: "Nueva conversación local", subtitle: "Empieza un chat separado en el teléfono") {
                        dismiss()
                        store.startNewLocalChat()
                    }
                    controlCard(icon: "line.3.horizontal", title: "Ver mis chats locales", subtitle: "\(store.localChats.count) conversación(es) guardada(s)") {
                        dismiss()
                        DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) {
                            store.showDrawer = true
                        }
                    }
                    controlCard(
                        icon: "keyboard",
                        title: "Cambiar API key",
                        subtitle: key.isEmpty ? "Sin configurar" : "Configurada (\(String(key.prefix(6)))…)"
                    ) {
                        dismiss()
                        DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) {
                            store.openLocalAiKeySheet(openAfterSave: false)
                        }
                    }
                    controlCard(
                        icon: "arrow.left",
                        title: store.node != nil ? "Volver a mi PC" : "Salir de IA local",
                        subtitle: store.node != nil ? "Regresar al chat de tu PC" : "Volver a la pantalla de inicio"
                    ) {
                        dismiss()
                        store.exitLocalAiMode()
                    }
                }
                .padding(18)
            }
            .background(CockpitTheme.popoverBg.ignoresSafeArea())
            .navigationTitle("IA local en teléfono")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cerrar") { dismiss() }.foregroundColor(CockpitTheme.muted)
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
