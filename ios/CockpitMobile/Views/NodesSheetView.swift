import SwiftUI

/// Hojas de administración de equipos (`Node`), salida rápida de IA local, conmutador 4G
/// y enlace directo PC-a-PC (`/v1/peer-link/propose`), en paridad 1:1 con `CockpitNodesSheet.kt`.
struct NodesSheetView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let _ = store.themeRevision
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    if store.localAiMode {
                        optionRow(
                            icon: "arrow.left",
                            title: store.node != nil ? "Volver a mi PC" : "Salir de IA local",
                            subtitle: store.node != nil ? "Regresar al chat de tu PC" : "Volver a la pantalla de inicio"
                        ) {
                            dismiss()
                            store.exitLocalAiMode()
                        }
                    }

                    if !store.savedNodes.isEmpty {
                        sheetSectionTitle("MIS EQUIPOS", badge: "\(store.savedNodes.count)")
                        ForEach(store.savedNodes) { n in
                            let isCur = n.url == store.node?.url && !store.localAiMode
                            let cleanUrl = n.url
                                .replacingOccurrences(of: "http://", with: "")
                                .replacingOccurrences(of: "https://", with: "")
                            let forced4g = store.isForceRelay(for: n)
                            VStack(spacing: 8) {
                                HStack(spacing: 10) {
                                    Circle()
                                        .fill(isCur ? (store.isConnected ? CockpitTheme.connectedGreen : CockpitTheme.workingAmber) : CockpitTheme.dim)
                                        .frame(width: 9, height: 9)
                                    Button {
                                        dismiss()
                                        store.switchNode(n)
                                    } label: {
                                        VStack(alignment: .leading, spacing: 2) {
                                            Text(n.displayHost)
                                                .font(.system(size: 14, weight: .bold))
                                                .foregroundColor(CockpitTheme.ink)
                                                .lineLimit(1)
                                            Text(cleanUrl)
                                                .font(.system(size: 11, design: .monospaced))
                                                .foregroundColor(CockpitTheme.muted)
                                                .lineLimit(1)
                                        }
                                        .frame(maxWidth: .infinity, alignment: .leading)
                                    }
                                    if !n.remoteUrl.isEmpty {
                                        Button {
                                            store.setForceRelay(!forced4g, for: n)
                                        } label: {
                                            Text(forced4g ? "4G fijo" : "Auto")
                                                .font(.system(size: 11, weight: .bold))
                                                .foregroundColor(forced4g ? CockpitTheme.primaryFg : CockpitTheme.muted)
                                                .padding(.horizontal, 8)
                                                .padding(.vertical, 4)
                                                .background(forced4g ? CockpitTheme.primaryBg : CockpitTheme.elevated)
                                                .overlay(RoundedRectangle(cornerRadius: 8).stroke(CockpitTheme.border, lineWidth: 1))
                                                .cornerRadius(8)
                                        }
                                    }
                                    if isCur {
                                        Text("Activo")
                                            .font(.system(size: 11, weight: .bold))
                                            .foregroundColor(CockpitTheme.connectedGreen)
                                            .padding(.horizontal, 7)
                                            .padding(.vertical, 3)
                                            .background(CockpitTheme.greenTint)
                                            .cornerRadius(8)
                                    }
                                    Button {
                                        store.removeNode(n)
                                    } label: {
                                        Image(systemName: "trash")
                                            .font(.system(size: 13))
                                            .foregroundColor(CockpitTheme.muted)
                                            .frame(width: 30, height: 30)
                                            .background(CockpitTheme.elevated)
                                            .overlay(RoundedRectangle(cornerRadius: 9).stroke(CockpitTheme.border, lineWidth: 1))
                                            .cornerRadius(9)
                                    }
                                }
                            }
                            .padding(.horizontal, 12)
                            .padding(.vertical, 10)
                            .background(isCur ? CockpitTheme.activeBg : CockpitTheme.card)
                            .overlay(RoundedRectangle(cornerRadius: 12).stroke(isCur ? CockpitTheme.accent : CockpitTheme.border, lineWidth: 1))
                            .cornerRadius(12)
                        }
                    }

                    if store.savedNodes.count >= 2 {
                        optionRow(
                            icon: "shield.lefthalf.filled",
                            title: "Conectar mis PCs entre sí",
                            subtitle: "Envía solicitud a 2 PCs · si ambas pulsan Aceptar se enlazan solas",
                            badge: "Fácil"
                        ) {
                            dismiss()
                            DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) {
                                store.showLinkPcsSheet = true
                            }
                        }
                    }

                    sheetSectionTitle("CONECTAR EQUIPO")
                        .padding(.top, 6)

                    VStack(spacing: 0) {
                        flatRow(
                            icon: "shield",
                            title: store.cloudEmail != nil ? "Mi sesión Cockpit" : "Sesión Cockpit",
                            trailing: store.cloudEmail ?? "Sin QR"
                        ) {
                            dismiss()
                            DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) {
                                store.showCloudAccountSheet = true
                            }
                        }
                        Rectangle().fill(CockpitTheme.border).frame(height: 1).padding(.leading, 42)
                        flatRow(icon: "wifi", title: "Buscar en Wi-Fi", trailing: nil) {
                            dismiss()
                            store.scanLan()
                            if store.node != nil {
                                store.showToast("Escaneando Wi-Fi local…")
                            }
                        }
                        Rectangle().fill(CockpitTheme.border).frame(height: 1).padding(.leading, 42)
                        flatRow(icon: "qrcode.viewfinder", title: "Escanear QR", trailing: nil) {
                            dismiss()
                            DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) {
                                store.showQrScanner = true
                            }
                        }
                        Rectangle().fill(CockpitTheme.border).frame(height: 1).padding(.leading, 42)
                        flatRow(icon: "keyboard", title: "Código manual", trailing: nil) {
                            dismiss()
                            DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) {
                                store.openManualPairing()
                            }
                        }
                    }
                    .background(CockpitTheme.card)
                    .overlay(RoundedRectangle(cornerRadius: 14).stroke(CockpitTheme.border, lineWidth: 1))
                    .cornerRadius(14)
                }
                .padding(18)
            }
            .background(CockpitTheme.popoverBg.ignoresSafeArea())
            .navigationTitle("Equipos")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cerrar") { dismiss() }.foregroundColor(CockpitTheme.muted)
                }
            }
        }
    }

    private func flatRow(icon: String, title: String, trailing: String?, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 12) {
                Image(systemName: icon)
                    .font(.system(size: 15))
                    .foregroundColor(CockpitTheme.muted)
                    .frame(width: 20)
                Text(title)
                    .font(.system(size: 15, weight: .medium))
                    .foregroundColor(CockpitTheme.ink)
                    .lineLimit(1)
                    .layoutPriority(1)
                Spacer(minLength: 8)
                if let trailing, !trailing.isEmpty {
                    Text(trailing)
                        .font(.system(size: 12))
                        .foregroundColor(CockpitTheme.dim)
                        .lineLimit(1)
                        .truncationMode(.tail)
                }
                Image(systemName: "chevron.right")
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundColor(CockpitTheme.dim)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 14)
        }
    }

    private func sheetSectionTitle(_ label: String, badge: String? = nil) -> some View {
        HStack {
            Text(label)
                .font(.system(size: 11, weight: .bold))
                .tracking(0.6)
                .foregroundColor(CockpitTheme.muted)
            Spacer()
            if let badge {
                Text(badge)
                    .font(.system(size: 11, weight: .bold))
                    .foregroundColor(CockpitTheme.muted)
                    .padding(.horizontal, 7)
                    .padding(.vertical, 2)
                    .background(CockpitTheme.elevated)
                    .cornerRadius(8)
            }
        }
    }

    private func optionRow(icon: String, title: String, subtitle: String, badge: String? = nil, action: @escaping () -> Void) -> some View {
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
                if let badge {
                    Text(badge)
                        .font(.system(size: 11, weight: .bold))
                        .foregroundColor(CockpitTheme.accent)
                        .padding(.horizontal, 7)
                        .padding(.vertical, 3)
                        .background(CockpitTheme.accentTint)
                        .cornerRadius(8)
                }
            }
            .padding(12)
            .background(CockpitTheme.card)
            .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
            .cornerRadius(12)
        }
    }
}

struct LinkPcsSheetView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.dismiss) private var dismiss

    @State private var firstIdx = 0
    @State private var secondIdx = 1
    @State private var isSending = false
    @State private var errorMsg: String?

    var body: some View {
        let _ = store.themeRevision
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    let items = store.savedNodes
                    if items.count >= 2 {
                        let safeA = min(firstIdx, items.count - 1)
                        let safeB = min(secondIdx, items.count - 1)
                        Text("Tu teléfono enviará una invitación privada a las dos PCs. Solo tienes que pulsar \"Aceptar y conectar\" en Cockpit Desktop › Equipos en cada PC.")
                            .font(.system(size: 13))
                            .foregroundColor(CockpitTheme.muted)
                            .padding(12)
                            .background(CockpitTheme.card)
                            .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                            .cornerRadius(12)

                        Text("\(items[safeA].displayHost)  ↔  \(items[safeB].displayHost)")
                            .font(.system(size: 15, weight: .bold))
                            .foregroundColor(CockpitTheme.ink)
                            .frame(maxWidth: .infinity)
                            .padding(12)
                            .background(CockpitTheme.activeBg)
                            .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.accent, lineWidth: 1))
                            .cornerRadius(12)

                        if items.count > 2 {
                            Text("Toca para cambiar qué 2 PCs enlazar:")
                                .font(.system(size: 12))
                                .foregroundColor(CockpitTheme.muted)
                            ForEach(Array(items.enumerated()), id: \.element.url) { idx, item in
                                let selected = idx == safeA || idx == safeB
                                Button {
                                    if idx != firstIdx {
                                        secondIdx = firstIdx
                                        firstIdx = idx
                                    }
                                } label: {
                                    HStack {
                                        Text(item.displayHost).font(.system(size: 14, weight: selected ? .bold : .regular)).foregroundColor(CockpitTheme.ink)
                                        Spacer()
                                        if selected {
                                            Image(systemName: "checkmark").foregroundColor(CockpitTheme.accent)
                                        }
                                    }
                                    .padding(12)
                                    .background(selected ? CockpitTheme.activeBg : CockpitTheme.card)
                                    .overlay(RoundedRectangle(cornerRadius: 12).stroke(selected ? CockpitTheme.accent : CockpitTheme.border, lineWidth: 1))
                                    .cornerRadius(12)
                                }
                            }
                        }

                        if let errorMsg {
                            Text(errorMsg)
                                .font(.system(size: 12))
                                .foregroundColor(CockpitTheme.dangerRed)
                        }

                        Button {
                            sendProposal(items[safeA], items[safeB])
                        } label: {
                            Text(isSending ? "Enviando solicitudes…" : "Enviar solicitud a ambas PCs")
                                .font(.system(size: 14, weight: .bold))
                                .foregroundColor(CockpitTheme.primaryFg)
                                .frame(maxWidth: .infinity)
                                .frame(height: 48)
                                .background(CockpitTheme.primaryBg.opacity(isSending ? 0.5 : 1))
                                .cornerRadius(12)
                        }
                        .disabled(isSending)
                    }
                }
                .padding(18)
            }
            .background(CockpitTheme.popoverBg.ignoresSafeArea())
            .navigationTitle("Conectar PCs entre sí")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cerrar") { dismiss() }.foregroundColor(CockpitTheme.muted)
                }
            }
        }
    }

    private func sendProposal(_ a: Node, _ b: Node) {
        isSending = true
        errorMsg = nil
        Task {
            do {
                try await store.transport.proposePeerLink(first: a, second: b)
                isSending = false
                dismiss()
                store.showToast("Solicitud enviada a \(a.displayHost) y \(b.displayHost)")
            } catch {
                isSending = false
                errorMsg = error.localizedDescription
            }
        }
    }
}
