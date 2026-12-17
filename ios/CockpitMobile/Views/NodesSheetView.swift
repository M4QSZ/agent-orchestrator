import SwiftUI

/// Hojas de administración de equipos (`Node`), salida rápida de IA local, conmutador 4G
/// y enlace directo PC-a-PC (`/v1/peer-link/propose`), en paridad 1:1 con `CockpitNodesSheet.kt`.
struct NodesSheetView: View {
    @State private var pendingRemoval: Node?
    @State private var cloudDevices: [CloudDeviceItem] = []
    @State private var cloudLoading = false
    @State private var cloudError: String?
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
                            title: store.node != nil ? uiText("Back to my PC", "Volver a mi PC") : uiText("Exit local AI", "Salir de IA local"),
                            subtitle: store.node != nil ? uiText("Return to the chat on your PC", "Regresar al chat de tu PC") : uiText("Back to the home screen", "Volver a la pantalla de inicio")
                        ) {
                            dismiss()
                            store.exitLocalAiMode()
                        }
                    }

                    if !store.savedNodes.isEmpty {
                        sheetSectionTitle(uiText("MY DEVICES", "MIS EQUIPOS"), badge: "\(store.savedNodes.count)")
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
                                            Text(forced4g ? uiText("4G only", "4G fijo") : "Auto")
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
                                        Text(uiText("Active", "Activo"))
                                            .font(.system(size: 11, weight: .bold))
                                            .foregroundColor(CockpitTheme.connectedGreen)
                                            .padding(.horizontal, 7)
                                            .padding(.vertical, 3)
                                            .background(CockpitTheme.greenTint)
                                            .cornerRadius(8)
                                    }
                                    Button {
                                        pendingRemoval = n
                                    } label: {
                                        Image(systemName: "trash")
                                            .font(.system(size: 13))
                                            .foregroundColor(CockpitTheme.muted)
                                            .frame(width: 30, height: 30)
                                            .background(CockpitTheme.elevated)
                                            .overlay(RoundedRectangle(cornerRadius: 9).stroke(CockpitTheme.border, lineWidth: 1))
                                            .cornerRadius(9)
                                            .frame(width: 44, height: 44)
                                            .contentShape(Rectangle())
                                    }
                                    .accessibilityLabel(uiText("Remove device", "Quitar equipo") + ", " + n.displayHost)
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
                            title: uiText("Link my PCs", "Conectar mis PCs entre sí"),
                            subtitle: uiText("Send a request to two PCs. They’ll link when both accept.", "Envía solicitud a 2 PCs · si ambas pulsan Aceptar se enlazan solas"),
                            badge: uiText("Easy", "Fácil")
                        ) {
                            dismiss()
                            DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) {
                                store.showLinkPcsSheet = true
                            }
                        }
                    }

                    if let email = store.cloudEmail {
                        sheetSectionTitle(uiText("PCS ON YOUR ACCOUNT", "PCS EN TU CUENTA"))
                            .padding(.top, 6)
                        if cloudLoading {
                            Text(uiText("Looking for PCs on \(email)…", "Buscando PCs en \(email)…"))
                                .font(.system(size: 12))
                                .foregroundColor(CockpitTheme.muted)
                                .padding(.vertical, 4)
                        } else if let err = cloudError {
                            Text(err)
                                .font(.system(size: 12))
                                .foregroundColor(CockpitTheme.dangerRed)
                                .padding(.vertical, 4)
                        } else if cloudDevices.isEmpty {
                            Text(uiText("No PCs announced on this account yet. Sign in on Cockpit Desktop.", "Aún no hay PCs anunciadas en esta cuenta. Inicia sesión en Cockpit Desktop."))
                                .font(.system(size: 12))
                                .foregroundColor(CockpitTheme.muted)
                                .padding(.vertical, 4)
                        } else {
                            let nowSec = Int64(Date().timeIntervalSince1970)
                            ForEach(cloudDevices) { dev in
                                let canAutoPair = dev.autoOtp.count == 8 && dev.otpExpiresEpoch > nowSec + 5 && (!dev.lanOrigin.isEmpty || !dev.relayOrigin.isEmpty)
                                let targetUrl = dev.lanOrigin.isEmpty ? dev.relayOrigin : dev.lanOrigin
                                HStack(spacing: 10) {
                                    Circle()
                                        .fill(dev.online ? CockpitTheme.connectedGreen : CockpitTheme.dim)
                                        .frame(width: 9, height: 9)
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(dev.deviceName)
                                            .font(.system(size: 14, weight: .bold))
                                            .foregroundColor(CockpitTheme.ink)
                                            .lineLimit(1)
                                        Text("\(dev.platform) · \(dev.online ? uiText("Online", "En línea") : uiText("Offline", "Sin conexión"))")
                                            .font(.system(size: 11))
                                            .foregroundColor(CockpitTheme.muted)
                                    }
                                    Spacer()
                                    if canAutoPair {
                                        Button {
                                            dismiss()
                                            Task {
                                                let res = await store.pair(
                                                    address: targetUrl,
                                                    otp: dev.autoOtp,
                                                    expectedHost: dev.deviceName,
                                                    relayUrl: dev.relayOrigin.isEmpty ? nil : dev.relayOrigin
                                                )
                                                if case .failure(let err) = res {
                                                    store.errorAlert = (uiText("Couldn’t connect", "No se pudo conectar"), CockpitTransport.friendlyPairError(err))
                                                }
                                            }
                                        } label: {
                                            Text(uiText("Connect", "Conectar"))
                                                .font(.system(size: 12, weight: .bold))
                                                .foregroundColor(CockpitTheme.primaryFg)
                                                .padding(.horizontal, 12)
                                                .padding(.vertical, 7)
                                                .background(CockpitTheme.primaryBg)
                                                .cornerRadius(9)
                                        }
                                    } else {
                                        Text(uiText("Offline", "Sin conexión"))
                                            .font(.system(size: 11, weight: .bold))
                                            .foregroundColor(CockpitTheme.muted)
                                            .padding(.horizontal, 8)
                                            .padding(.vertical, 4)
                                            .background(CockpitTheme.elevated)
                                            .cornerRadius(8)
                                    }
                                }
                                .padding(.horizontal, 12)
                                .padding(.vertical, 10)
                                .background(CockpitTheme.card)
                                .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                                .cornerRadius(12)
                            }
                        }
                    }

                    sheetSectionTitle(uiText("CONNECT DEVICE", "CONECTAR EQUIPO"))
                        .padding(.top, 6)

                    VStack(spacing: 0) {
                        flatRow(
                            icon: "shield",
                            title: store.cloudEmail != nil ? uiText("My Cockpit account", "Mi sesión Cockpit") : uiText("Cockpit account", "Sesión Cockpit"),
                            trailing: store.cloudEmail ?? uiText("No QR", "Sin QR")
                        ) {
                            dismiss()
                            DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) {
                                store.showCloudAccountSheet = true
                            }
                        }
                        Rectangle().fill(CockpitTheme.border).frame(height: 1).padding(.leading, 42)
                        flatRow(icon: "wifi", title: uiText("Search Wi-Fi", "Buscar en Wi-Fi"), trailing: nil) {
                            dismiss()
                            store.scanLan()
                            if store.node != nil {
                                store.showToast(uiText("Scanning local Wi-Fi…", "Escaneando Wi-Fi local…"))
                            }
                        }
                        Rectangle().fill(CockpitTheme.border).frame(height: 1).padding(.leading, 42)
                        flatRow(icon: "qrcode.viewfinder", title: uiText("Scan QR", "Escanear QR"), trailing: nil) {
                            dismiss()
                            DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) {
                                store.showQrScanner = true
                            }
                        }
                        Rectangle().fill(CockpitTheme.border).frame(height: 1).padding(.leading, 42)
                        flatRow(icon: "keyboard", title: uiText("Manual code", "Código manual"), trailing: nil) {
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
            .task(id: store.cloudEmail) {
                guard store.cloudEmail != nil else {
                    cloudDevices = []
                    cloudError = nil
                    return
                }
                cloudLoading = true
                cloudError = nil
                do {
                    cloudDevices = try await CockpitCloudClient.fetchCloudDevices(store: store.store)
                } catch {
                    cloudError = error.localizedDescription
                }
                cloudLoading = false
            }
            .alert(item: $pendingRemoval) { device in
                Alert(
                    title: Text(uiText("Remove device?", "¿Quitar equipo?")),
                    message: Text(verbatim: device.displayHost + "\n" + uiText(
                        "You’ll need to pair again to reconnect.",
                        "Tendrás que volver a emparejarlo para conectarte."
                    )),
                    primaryButton: .destructive(Text(uiText("Remove", "Quitar"))) { store.removeNode(device) },
                    secondaryButton: .cancel(Text(uiText("Cancel", "Cancelar")))
                )
            }
            .navigationTitle(uiText("Devices", "Equipos"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(uiText("Close", "Cerrar")) { dismiss() }.foregroundColor(CockpitTheme.muted)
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
                        Text(uiText("Your phone will send a private invitation to both PCs. Select \"Accept and connect\" under Devices in Cockpit Desktop on each PC.", "Tu teléfono enviará una invitación privada a las dos PCs. Solo tienes que pulsar \"Aceptar y conectar\" en Cockpit Desktop › Equipos en cada PC."))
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
                            Text(uiText("Tap to choose which two PCs to link", "Toca para cambiar qué 2 PCs enlazar:"))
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
                            Text(isSending ? uiText("Sending requests…", "Enviando solicitudes…") : uiText("Send request to both PCs", "Enviar solicitud a ambas PCs"))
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
            .navigationTitle(uiText("Link PCs", "Conectar PCs entre sí"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(uiText("Close", "Cerrar")) { dismiss() }.foregroundColor(CockpitTheme.muted)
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
                store.showToast(uiText("Request sent to \(a.displayHost) and \(b.displayHost)", "Solicitud enviada a \(a.displayHost) y \(b.displayHost)"))
            } catch {
                isSending = false
                errorMsg = error.localizedDescription
            }
        }
    }
}
