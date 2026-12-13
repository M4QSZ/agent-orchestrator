import SwiftUI

/// Pantalla de bienvenida minimalista en puro B/N integrada al lienzo (sin tarjeta ni marcos),
/// en paridad 1:1 con `CockpitLayout.kt` (Android), más hojas de ingreso manual y confirmación QR.
struct PairingWelcomeView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        let _ = store.themeRevision
        GeometryReader { geo in
            ScrollView {
                VStack(spacing: 0) {
                    Spacer(minLength: 28)

                    // Marca minimalista: logo Cockpit vectorial real, sin caja ni borde
                    VStack(spacing: 0) {
                        CockpitLogoShape()
                            .fill(CockpitTheme.ink)
                            .frame(width: 48, height: 48)
                            .padding(.bottom, 16)

                        Text("Cockpit")
                            .font(.title.weight(.bold))
                            .tracking(-0.5)
                            .foregroundColor(CockpitTheme.ink)

                        Text(uiText("Connect your PC or start here", "Conecta tu PC o empieza aquí"))
                            .font(.footnote)
                            .foregroundColor(CockpitTheme.muted)
                            .multilineTextAlignment(.center)
                            .padding(.top, 5)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 16)

                    // Resultados de descubrimiento Wi-Fi inline
                    if let hint = store.discoveryHint {
                        Text(hint)
                            .font(.caption)
                            .foregroundColor(CockpitTheme.muted)
                            .multilineTextAlignment(.center)
                            .padding(.vertical, 6)
                    }

                    if !store.discoveredHosts.isEmpty {
                        VStack(spacing: 8) {
                            ForEach(store.discoveredHosts) { item in
                                Button {
                                    store.openManualPairing(url: item.url, host: item.host)
                                } label: {
                                    HStack(spacing: 10) {
                                        Circle().fill(CockpitTheme.connectedGreen).frame(width: 8, height: 8)
                                        VStack(alignment: .leading, spacing: 2) {
                                            Text(item.host)
                                                .font(.subheadline.weight(.bold))
                                                .foregroundColor(CockpitTheme.ink)
                                            Text(item.url)
                                                .font(.system(.caption2, design: .monospaced))
                                                .foregroundColor(CockpitTheme.muted)
                                        }
                                        Spacer()
                                        Text(uiText("Connect", "Conectar"))
                                            .font(.caption.weight(.bold))
                                            .foregroundColor(CockpitTheme.ink)
                                    }
                                    .padding(12)
                                    .background(CockpitTheme.elevated)
                                    .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                                    .cornerRadius(12)
                                }
                            }
                        }
                        .padding(.bottom, 12)
                    }

                    Spacer(minLength: 32)

                    // Zona inferior al alcance del pulgar: píldoras limpias sobre el lienzo
                    Button {
                        store.scanLan()
                    } label: {
                        HStack(spacing: 8) {
                            if store.isScanningLan {
                                ProgressView().tint(CockpitTheme.primaryFg).scaleEffect(0.85)
                            } else {
                                Image(systemName: "wifi").font(.system(size: 15, weight: .semibold))
                            }
                            Text(store.isScanningLan ? uiText("Searching Wi-Fi…", "Buscando en Wi-Fi…") : uiText("Find PC on Wi-Fi", "Buscar PC en Wi-Fi"))
                                .font(.subheadline.weight(.bold))
                        }
                        .foregroundColor(CockpitTheme.primaryFg)
                        .frame(maxWidth: .infinity)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 6)
                        .frame(minHeight: 52)
                        .background(CockpitTheme.primaryBg)
                        .clipShape(Capsule())
                    }
                    .disabled(store.isScanningLan)
                    .padding(.bottom, 10)

                    let pairingLayout = textSize.isAccessibilitySize
                        ? AnyLayout(VStackLayout(spacing: 8)) : AnyLayout(HStackLayout(spacing: 8))
                    pairingLayout {
                        Button {
                            store.showQrScanner = true
                        } label: {
                            HStack(spacing: 6) {
                                Image(systemName: "qrcode.viewfinder").font(.system(size: 14))
                                Text(uiText("Scan QR", "Escanear QR")).font(.footnote.weight(.bold))
                            }
                            .foregroundColor(CockpitTheme.ink)
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 6)
                            .frame(minHeight: 46)
                            .background(CockpitTheme.elevated)
                            .clipShape(Capsule())
                        }

                        Button {
                            store.openManualPairing()
                        } label: {
                            HStack(spacing: 6) {
                                Image(systemName: "keyboard").font(.system(size: 14))
                                Text(uiText("Code", "Código")).font(.footnote.weight(.medium))
                            }
                            .foregroundColor(CockpitTheme.ink)
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 6)
                            .frame(minHeight: 46)
                            .background(CockpitTheme.elevated)
                            .clipShape(Capsule())
                        }
                    }
                    .padding(.bottom, 18)

                    // Separador sutil y filas planas integradas directamente en la pantalla
                    Rectangle().fill(CockpitTheme.border).frame(height: 1)

                    minimalRow(
                        icon: "shield",
                        title: uiText("Cockpit account", "Sesión Cockpit"),
                        trailing: store.cloudEmail ?? uiText("No QR", "Sin QR")
                    ) {
                        store.showCloudAccountSheet = true
                    }

                    Rectangle().fill(CockpitTheme.border).frame(height: 1).padding(.leading, 32)

                    minimalRow(
                        icon: "sparkles",
                        title: uiText("Use without a PC", "Usar sin PC"),
                        trailing: uiText("Local AI", "IA local")
                    ) {
                        store.openLocalAiChat()
                    }

                    Rectangle().fill(CockpitTheme.border).frame(height: 1).padding(.leading, 32)

                    minimalRow(
                        icon: "square.3.layers.3d",
                        title: uiText("Appearance", "Apariencia"),
                        trailing: CockpitTheme.currentSpec.shortName
                    ) {
                        store.showThemePickerSheet = true
                    }
                }
                .padding(.horizontal, 24)
                .padding(.vertical, 24)
                .frame(minHeight: geo.size.height)
            }
        }
        .background(CockpitTheme.bg.ignoresSafeArea())
    }

    private func minimalRow(icon: String, title: String, trailing: String?, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 12) {
                Image(systemName: icon)
                    .font(.system(size: 15))
                    .foregroundColor(CockpitTheme.muted)
                    .frame(width: 20)
                let details = textSize.isAccessibilitySize
                    ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4))
                    : AnyLayout(HStackLayout(spacing: 8))
                details {
                    Text(title)
                        .font(.subheadline.weight(.medium))
                        .foregroundColor(CockpitTheme.ink)
                        .layoutPriority(1)
                    if !textSize.isAccessibilitySize { Spacer(minLength: 0) }
                    if let trailing, !trailing.isEmpty {
                        Text(trailing)
                            .font(.caption)
                            .foregroundColor(CockpitTheme.fieldHint)
                            .lineLimit(textSize.isAccessibilitySize ? 2 : 1)
                    }
                }
                .multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, alignment: .leading)
                Image(systemName: "chevron.right")
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundColor(CockpitTheme.dim)
            }
            .padding(.horizontal, 4)
            .padding(.vertical, 14)
        }
    }
}

struct ManualPairingSheetView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.dismiss) private var dismiss

    @State var urlText: String
    let prefillHost: String
    @State private var otpText = ""
    @State private var errorMsg: String?
    @State private var isSubmitting = false

    init(prefillUrl: String, prefillHost: String) {
        _urlText = State(initialValue: prefillUrl)
        self.prefillHost = prefillHost
    }

    var body: some View {
        let _ = store.themeRevision
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    Text(uiText("Enter the Wi-Fi address or 4G link and the 8-digit code", "Ingresa la dirección Wi-Fi o enlace 4G y el código de 8 dígitos"))
                        .font(.system(size: 13))
                        .foregroundColor(CockpitTheme.muted)

                    Text(uiText("Device address", "Dirección del equipo"))
                        .font(.system(size: 12, weight: .medium))
                        .foregroundColor(CockpitTheme.muted)
                    TextField("http://192.168.1.10:47823", text: $urlText)
                        .accessibilityLabel(uiText("Device address", "Dirección del equipo"))
                        .keyboardType(.URL)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .font(.system(size: 14, design: .monospaced))
                        .foregroundColor(CockpitTheme.ink)
                        .padding(12)
                        .background(CockpitTheme.inputBg)
                        .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.border, lineWidth: 1))
                        .cornerRadius(10)

                    Text(uiText("8-digit code", "Código de 8 dígitos"))
                        .font(.system(size: 12, weight: .medium))
                        .foregroundColor(CockpitTheme.muted)
                    TextField("1234 5678", text: $otpText)
                        .accessibilityLabel(uiText("8-digit code", "Código de 8 dígitos"))
                        .keyboardType(.numberPad)
                        .font(.system(size: 18, weight: .semibold, design: .monospaced))
                        .foregroundColor(CockpitTheme.ink)
                        .padding(12)
                        .background(CockpitTheme.inputBg)
                        .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.border, lineWidth: 1))
                        .cornerRadius(10)

                    if let errorMsg {
                        Text(errorMsg)
                            .font(.system(size: 12))
                            .foregroundColor(CockpitTheme.ink)
                            .onAppear { UIAccessibility.post(notification: .announcement, argument: errorMsg) }
                            .id(errorMsg)
                            .padding(10)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(CockpitTheme.dangerTint)
                            .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.dangerRed, lineWidth: 1))
                            .cornerRadius(10)
                    }

                    Button {
                        submit()
                    } label: {
                        Text(isSubmitting ? uiText("Pairing…", "Emparejando…") : uiText("Pair", "Emparejar"))
                            .font(.system(size: 15, weight: .bold))
                            .foregroundColor(CockpitTheme.primaryFg)
                            .frame(maxWidth: .infinity)
                            .frame(height: 48)
                            .background(CockpitTheme.primaryBg.opacity(isSubmitting ? 0.5 : 1))
                            .cornerRadius(12)
                    }
                    .disabled(isSubmitting)
                    .padding(.top, 6)
                }
                .padding(18)
            }
            .background(CockpitTheme.popoverBg.ignoresSafeArea())
            .navigationTitle(prefillHost.isEmpty ? uiText("Pair device", "Emparejar equipo") : uiText("Connect to \(prefillHost)", "Conectar \(prefillHost)"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(uiText("Close", "Cerrar")) { dismiss() }.foregroundColor(CockpitTheme.muted)
                }
            }
        }
    }

    private func submit() {
        errorMsg = nil
        guard let address = CockpitTransport.validNode(urlText) else {
            errorMsg = uiText("Enter a local IP address (e.g. 192.168.1.10:47823) or a valid HTTPS 4G Relay link.", "Usa una dirección IP local (ej. 192.168.1.10:47823) o enlace Relay 4G HTTPS válido.")
            return
        }
        guard let otp = PairingHelpers.normalizeOtp(otpText) else {
            errorMsg = uiText("Enter all 8 digits of the code", "Introduce los 8 dígitos del código")
            return
        }
        isSubmitting = true
        Task {
            let res = await store.pair(address: address, otp: otp, expectedHost: prefillHost.isEmpty ? nil : prefillHost)
            isSubmitting = false
            switch res {
            case .success:
                dismiss()
            case .failure(let err):
                errorMsg = CockpitTransport.friendlyPairError(err)
            }
        }
    }
}

struct QrConfirmSheetView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.dismiss) private var dismiss
    let payload: PairingPayload
    @State private var isPairing = false

    private var hostLabel: String {
        if let h = payload.host, !h.isEmpty { return h }
        if let u = URL(string: payload.url), let host = u.host {
            return u.port.map { "\(host):\($0)" } ?? host
        }
        return payload.url
    }

    var body: some View {
        let _ = store.themeRevision
        NavigationStack {
            VStack(alignment: .leading, spacing: 14) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(uiText("Device detected", "Equipo detectado")).font(.system(size: 11)).foregroundColor(CockpitTheme.muted)
                    Text(hostLabel).font(.system(size: 15, weight: .bold)).foregroundColor(CockpitTheme.ink)
                }
                .padding(14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(CockpitTheme.card)
                .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                .cornerRadius(12)

                Text(uiText("Verification code", "Código de verificación")).font(.system(size: 12)).foregroundColor(CockpitTheme.muted)
                Text(PairingHelpers.formatOtp(payload.otp))
                    .font(.system(size: 26, weight: .bold, design: .monospaced))
                    .foregroundColor(CockpitTheme.ink)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 16)
                    .background(CockpitTheme.codeBg)
                    .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.accent, lineWidth: 1))
                    .cornerRadius(12)

                Text(uiText("If the 8 digits match the code in Cockpit on your PC, tap Pair.", "Si los 8 dígitos coinciden con los de Cockpit en tu PC, pulsa Emparejar."))
                    .font(.system(size: 12))
                    .foregroundColor(CockpitTheme.muted)

                Button {
                    isPairing = true
                    Task {
                        let res = await store.pair(
                            address: payload.url,
                            otp: payload.otp,
                            expectedHost: payload.host,
                            relayUrl: payload.relayUrl
                        )
                        isPairing = false
                        dismiss()
                        if case .failure(let err) = res {
                            store.errorAlert = (uiText("Couldn’t pair", "No se pudo emparejar"), CockpitTransport.friendlyPairError(err))
                        }
                    }
                } label: {
                    Text(isPairing ? uiText("Pairing…", "Emparejando…") : uiText("Pair", "Emparejar"))
                        .font(.system(size: 15, weight: .bold))
                        .foregroundColor(CockpitTheme.primaryFg)
                        .frame(maxWidth: .infinity)
                        .frame(height: 48)
                        .background(CockpitTheme.primaryBg)
                        .cornerRadius(12)
                }
                .disabled(isPairing)
                Spacer()
            }
            .padding(18)
            .background(CockpitTheme.popoverBg.ignoresSafeArea())
            .navigationTitle(uiText("Confirm pairing", "Confirmar emparejamiento"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(uiText("Cancel", "Cancelar")) { dismiss() }.foregroundColor(CockpitTheme.muted)
                }
            }
        }
    }
}
