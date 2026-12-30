import SwiftUI

/// Panel lateral derecho deslizable (Liquid Glass) que consolida conexión/equipos,
/// archivos modificados / diff Git, uso y recursos, y accesos rápidos del chat.
struct RightPanelDrawerView: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @EnvironmentObject var store: CockpitStore
    let availableWidth: CGFloat
    @Binding var dragOffsetX: CGFloat

    private var panelWidth: CGFloat {
        availableWidth
    }

    private func closePanel(_ after: (() -> Void)? = nil) {
        withAnimation(reduceMotion ? nil : .spring(response: 0.30, dampingFraction: 0.86)) {
            dragOffsetX = 0
            store.showRightPanel = false
        }
        if let after {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.16, execute: after)
        }
    }

    var body: some View {
        let _ = store.themeRevision
        let hostName = store.transportHostName
        let connTitle: String = {
            if store.localAiMode { return uiText("Local AI (on phone)", "IA local (en teléfono)") }
            if store.node == nil { return uiText("No PC connected", "Sin PC conectada") }
            if !store.isConnected { return uiText("Offline · \(hostName)", "Sin conexión · \(hostName)") }
            return store.isUsingRelay
                ? uiText("Cellular · \(hostName)", "Datos · \(hostName)")
                : "Wi-Fi · \(hostName)"
        }()
        let connIcon: String = {
            if store.localAiMode { return "sparkles" }
            if store.node == nil { return "desktopcomputer" }
            if !store.isConnected { return "wifi.slash" }
            return store.isUsingRelay ? "cellularbars" : "wifi"
        }()
        let modCount = store.activeThreadModifiedFiles.count

        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 8) {
                CockpitDuotoneIcon(glyph: .panelRightOpen, size: 18, color: CockpitTheme.muted)
                Text(uiText("Chat & device", "Chat y equipo"))
                    .font(.body.weight(.bold))
                    .foregroundColor(CockpitTheme.ink)
                Spacer()
                Button {
                    closePanel()
                } label: {
                    Image(systemName: "xmark")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundColor(CockpitTheme.muted)
                        .frame(width: 40, height: 40)
                        .contentShape(Rectangle())
                }
                .accessibilityLabel(uiText("Close right panel", "Cerrar panel derecho"))
            }

            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    sectionTitle(uiText("CONNECTION", "CONEXIÓN"))

                    panelCard(
                        icon: connIcon,
                        title: connTitle,
                        subtitle: store.localAiMode
                            ? uiText("Tap to return to your PC or exit", "Toca para volver a tu PC o salir")
                            : (store.activeTransportTag.isEmpty
                               ? uiText("Manage devices or switch PC", "Administrar equipos o cambiar PC")
                               : store.activeTransportTag),
                        badge: store.localAiMode
                            ? uiText("Exit", "Salir")
                            : (store.isConnected ? uiText("Online", "En línea") : uiText("Offline", "Off")),
                        badgeActive: store.isConnected
                    ) {
                        closePanel {
                            if store.localAiMode {
                                store.exitLocalAiMode()
                            } else {
                                store.showNodesSheet = true
                            }
                        }
                    }

                    sectionTitle(uiText("PANELS & TOOLS", "PANELES Y HERRAMIENTAS"))
                        .padding(.top, 4)

                    if !store.localAiMode {
                        panelCard(
                            icon: "doc.text.magnifyingglass",
                            title: uiText("Diff & modified files", "Diff y archivos modificados"),
                            subtitle: modCount > 0
                                ? uiText("\(modCount) modified files in this chat", "\(modCount) archivos modificados en este chat")
                                : uiText("Inspect live Git diff on your PC", "Consultar diff Git en vivo en tu PC"),
                            badge: modCount > 0 ? "\(modCount)" : nil,
                            badgeActive: modCount > 0
                        ) {
                            closePanel { store.showModifiedFilesSheet = true }
                        }

                        panelCard(
                            icon: "gauge.medium",
                            title: uiText("Session & usage", "Sesión y usos"),
                            subtitle: store.snapshot.resources.isEmpty
                                ? uiText("Quotas, sessions & PC telemetry", "Cuotas, sesiones y recursos de tu PC")
                                : store.snapshot.resources,
                            badge: nil,
                            badgeActive: false
                        ) {
                            closePanel { store.showUsageSheet = true }
                        }

                        panelCard(
                            icon: "cpu",
                            title: uiText("Session & performance", "Sesión y rendimiento"),
                            subtitle: uiText("Chat tokens, CPU, GPU, RAM & disk", "Tokens del chat, CPU, GPU, RAM y disco"),
                            badge: nil,
                            badgeActive: false
                        ) {
                            closePanel { store.showPerformanceSheet = true }
                        }
                    }

                    panelCard(
                        icon: "plus",
                        title: uiText("New chat", "Nuevo chat"),
                        subtitle: uiText("Start a fresh conversation", "Comenzar una conversación nueva"),
                        badge: nil,
                        badgeActive: false
                    ) {
                        closePanel {
                            if store.localAiMode {
                                store.startNewLocalChat()
                            } else {
                                store.startNewChat(project: store.selectedProjectFilter)
                            }
                        }
                    }

                    panelCard(
                        icon: "paintpalette",
                        title: uiText("Appearance & wallpaper", "Apariencia y fondo"),
                        subtitle: CockpitTheme.currentSpec.shortName,
                        badge: nil,
                        badgeActive: false
                    ) {
                        closePanel { store.showThemePickerSheet = true }
                    }

                    panelCard(
                        icon: "person.crop.circle",
                        title: store.cloudEmail ?? uiText("Sign in · Cockpit account", "Iniciar sesión · Cockpit"),
                        subtitle: store.cloudEmail != nil
                            ? uiText("Active session", "Sesión activa")
                            : uiText("Sync PCs and profile", "Sincroniza PCs y perfil"),
                        badge: nil,
                        badgeActive: false
                    ) {
                        closePanel { store.showCloudAccountSheet = true }
                    }
                }
            }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 14)
        .frame(width: panelWidth)
        .frame(maxHeight: .infinity)
        .background {
            let isDark = CockpitTheme.currentSpec.isDark
            if CockpitTheme.glassEnabled {
                let norm = Double(max(20, min(95, CockpitTheme.glassOpacityPct))) / 100.0
                let tintOpacity = isDark ? (0.30 + norm * 0.30) : (0.42 + norm * 0.28)
                ZStack {
                    Rectangle().fill(.ultraThinMaterial)
                    CockpitTheme.panelTintBase.opacity(min(0.72, tintOpacity))
                    LinearGradient(
                        colors: [
                            Color.white.opacity(isDark ? 0.14 : 0.50),
                            Color.white.opacity(isDark ? 0.03 : 0.12),
                            .clear
                        ],
                        startPoint: .top,
                        endPoint: .bottom
                    )
                }
                .ignoresSafeArea()
            } else {
                CockpitTheme.sidebarBg.ignoresSafeArea()
            }
        }
        .overlay(alignment: .leading) {
            Rectangle()
                .fill(CockpitTheme.glassPanelBorder)
                .frame(width: 1)
                .ignoresSafeArea()
        }
        .simultaneousGesture(
            DragGesture(minimumDistance: 12, coordinateSpace: .global)
                .onChanged { value in
                    let dx = value.translation.width
                    let dy = value.translation.height
                    guard dx > 0, abs(dx) > abs(dy) * 1.15 else { return }
                    dragOffsetX = min(panelWidth, max(0, dx))
                }
                .onEnded { value in
                    guard dragOffsetX > 0 else { return }
                    if dragOffsetX > panelWidth * 0.28 || value.predictedEndTranslation.width > panelWidth * 0.45 {
                        closePanel()
                    } else {
                        withAnimation(reduceMotion ? nil : .spring(response: 0.28, dampingFraction: 0.84)) {
                            dragOffsetX = 0
                        }
                    }
                }
        )
    }

    private func sectionTitle(_ title: String) -> some View {
        Text(title)
            .font(.caption.weight(.bold))
            .tracking(0.6)
            .foregroundColor(CockpitTheme.muted)
            .padding(.horizontal, 4)
    }

    private func panelCard(
        icon: String,
        title: String,
        subtitle: String,
        badge: String?,
        badgeActive: Bool,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            HStack(spacing: 10) {
                Image(systemName: icon)
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundColor(badgeActive ? CockpitTheme.accent : CockpitTheme.ink)
                    .frame(width: 32, height: 32)
                    .background(CockpitTheme.elevated)
                    .cornerRadius(9)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                        .font(.subheadline.weight(.semibold))
                        .foregroundColor(CockpitTheme.ink)
                        .lineLimit(1)
                    Text(subtitle)
                        .font(.caption)
                        .foregroundColor(CockpitTheme.muted)
                        .lineLimit(2)
                }
                Spacer(minLength: 4)
                if let badge {
                    Text(badge)
                        .font(.caption2.weight(.bold))
                        .foregroundColor(badgeActive ? CockpitTheme.connectedGreen : CockpitTheme.muted)
                        .padding(.horizontal, 7)
                        .padding(.vertical, 3)
                        .background(badgeActive ? CockpitTheme.greenTint : CockpitTheme.elevated)
                        .cornerRadius(8)
                }
                Image(systemName: "chevron.right")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundColor(CockpitTheme.dim)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 10)
            .background(CockpitTheme.card.opacity(CockpitTheme.glassEnabled ? 0.72 : 1.0))
            .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).stroke(CockpitTheme.border, lineWidth: 1))
            .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
        }
        .buttonStyle(.plain)
    }
}
