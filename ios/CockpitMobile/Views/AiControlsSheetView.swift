import SwiftUI

/// Hoja de control IA en paridad 1:1 con `CockpitAiControls.kt`:
/// deslizador táctil de ritmo/esfuerzo, sección de Permisos disponible tanto en Modo Sencillo
/// como en Modo Programador, cuotas en tiempo real y selector de modelos conectados.
struct AiControlsSheetView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.dismiss) private var dismiss
    @State private var searchQuery = ""

    private let simpleStops: [(title: String, desc: String)] = [
        ("Rápido", "Respuestas directas y veloces para preguntas simples"),
        ("Equilibrado", "El mejor balance entre velocidad y calidad"),
        ("Profundo", "Piensa a fondo y coordina subagentes para tareas difíciles"),
    ]

    private let proStops: [(title: String, desc: String, key: String)] = [
        ("Auto", "Nivel recomendado según el prompt", "auto"),
        ("Bajo", "Respuestas rápidas y ligeras", "low"),
        ("Med", "Equilibrio velocidad y profundidad", "medium"),
        ("Alto", "Análisis profundo y depuración", "high"),
        ("Máx", "Máximo esfuerzo de razonamiento", "max"),
    ]

    var body: some View {
        let _ = store.themeRevision
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    if store.proMode {
                        proEffortSection
                        permissionsSection
                        liveQuotasSection
                    } else {
                        simplePaceSection
                        permissionsSection
                    }

                    modelsSection
                }
                .padding(18)
            }
            .background(CockpitTheme.popoverBg.ignoresSafeArea())
            .navigationTitle(store.proMode ? "Modelo y control Pro" : "Tu IA y ritmo")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cerrar") { dismiss() }.foregroundColor(CockpitTheme.muted)
                }
            }
        }
    }

    private var simplePaceSection: some View {
        PillSliderView(
            headerTitle: "RITMO",
            stops: simpleStops,
            selectedIndex: Binding(
                get: { store.simplePaceIndex },
                set: { idx in
                    switch idx {
                    case 0: store.selectedEffort = "low"
                    case 2: store.selectedEffort = "high"
                    default: store.selectedEffort = "auto"
                    }
                }
            )
        )
    }

    private var proEffortSection: some View {
        let idx = proStops.firstIndex(where: { $0.key == store.selectedEffort }) ?? 0
        return PillSliderView(
            headerTitle: "ESFUERZO",
            stops: proStops.map { ($0.title, $0.desc) },
            selectedIndex: Binding(
                get: { idx },
                set: { next in
                    if proStops.indices.contains(next) {
                        store.selectedEffort = proStops[next].key
                    }
                }
            )
        )
    }

    private var permissionsSection: some View {
        let opts: [(value: String, title: String, desc: String, icon: String)] = [
            ("SafeReadOnly", "Solo lectura", "Consulta y análisis sin modificar archivos", "lock"),
            ("AcceptEdits", "Editar archivos", "Permite cambios en el repositorio", "pencil"),
            ("FullAutoBypass", "Full Auto", "Acceso completo (requiere equipo de confianza)", "shield.lefthalf.filled"),
        ]
        let note: String = {
            switch store.isTrustedDevice {
            case true: return "Dispositivo de confianza: Editar y Full Auto activos"
            case false: return "Solo lectura · Pulsa 'Confiar' en Cockpit Desktop › Equipos para Editar/Full Auto"
            default: return "Requiere 'Confiar' en Cockpit Desktop › Equipos para Editar/Full Auto"
            }
        }()
        return VStack(alignment: .leading, spacing: 8) {
            Text("PERMISOS")
                .font(.system(size: 11, weight: .bold))
                .tracking(0.6)
                .foregroundColor(CockpitTheme.muted)
            Text(note).font(.system(size: 11)).foregroundColor(CockpitTheme.dim)
            ForEach(opts, id: \.value) { opt in
                let isSel = store.selectedProfile == opt.value
                Button {
                    store.selectedProfile = opt.value
                } label: {
                    HStack(spacing: 10) {
                        Image(systemName: opt.icon)
                            .font(.system(size: 14))
                            .foregroundColor(isSel ? CockpitTheme.accent : CockpitTheme.muted)
                            .frame(width: 30, height: 30)
                            .background(CockpitTheme.elevated)
                            .cornerRadius(8)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(opt.title).font(.system(size: 14, weight: isSel ? .bold : .medium)).foregroundColor(CockpitTheme.ink)
                            Text(opt.desc).font(.system(size: 11)).foregroundColor(CockpitTheme.muted)
                        }
                        Spacer()
                        if isSel { Image(systemName: "checkmark").foregroundColor(CockpitTheme.accent) }
                    }
                    .padding(11)
                    .background(isSel ? CockpitTheme.activeBg : CockpitTheme.card)
                    .overlay(RoundedRectangle(cornerRadius: 12).stroke(isSel ? CockpitTheme.accent : CockpitTheme.border, lineWidth: 1))
                    .cornerRadius(12)
                }
            }
        }
    }

    @ViewBuilder
    private var liveQuotasSection: some View {
        if !store.snapshot.quotas.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                Text("CUOTAS EN VIVO")
                    .font(.system(size: 11, weight: .bold))
                    .tracking(0.6)
                    .foregroundColor(CockpitTheme.muted)
                LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 8) {
                    ForEach(store.snapshot.quotas) { q in
                        let pct = q.remainingPct ?? -1
                        let low = (0...20).contains(pct)
                        VStack(alignment: .leading, spacing: 6) {
                            HStack {
                                Text(q.name).font(.system(size: 12, weight: .bold)).foregroundColor(CockpitTheme.ink).lineLimit(1)
                                Spacer()
                                Text(pct >= 0 ? "\(pct)%" : "OK")
                                    .font(.system(size: 11))
                                    .foregroundColor(low ? CockpitTheme.dangerRed : CockpitTheme.muted)
                            }
                            GeometryReader { geo in
                                ZStack(alignment: .leading) {
                                    RoundedRectangle(cornerRadius: 2).fill(CockpitTheme.elevated)
                                    let frac = pct >= 0 ? CGFloat(max(0, min(100, pct))) / 100.0 : 1.0
                                    RoundedRectangle(cornerRadius: 2)
                                        .fill(low ? CockpitTheme.dangerRed : CockpitTheme.ink)
                                        .frame(width: max(6, geo.size.width * frac))
                                }
                            }
                            .frame(height: 3)
                        }
                        .padding(10)
                        .background(CockpitTheme.card)
                        .overlay(RoundedRectangle(cornerRadius: 11).stroke(CockpitTheme.border, lineWidth: 1))
                        .cornerRadius(11)
                    }
                }
            }
        }
    }

    private var modelsSection: some View {
        let models = store.snapshot.models
        let q = searchQuery.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let filtered = models.filter {
            q.isEmpty || $0.label.lowercased().contains(q) || $0.provider.lowercased().contains(q) || $0.id.lowercased().contains(q)
        }
        let providers = Array(NSOrderedSet(array: filtered.map { $0.provider })) as? [String] ?? []

        return VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("TUS IAS DISPONIBLES")
                    .font(.system(size: 11, weight: .bold))
                    .tracking(0.6)
                    .foregroundColor(CockpitTheme.muted)
                Spacer()
                Text("\(models.count) activas")
                    .font(.system(size: 11, weight: .bold))
                    .foregroundColor(CockpitTheme.muted)
                    .padding(.horizontal, 7)
                    .padding(.vertical, 2)
                    .background(CockpitTheme.elevated)
                    .cornerRadius(8)
            }

            if models.count > 6 {
                HStack(spacing: 8) {
                    Image(systemName: "magnifyingglass").font(.system(size: 13)).foregroundColor(CockpitTheme.dim)
                    TextField("Buscar modelo…", text: $searchQuery)
                        .font(.system(size: 14))
                        .foregroundColor(CockpitTheme.ink)
                }
                .padding(.horizontal, 11)
                .padding(.vertical, 8)
                .background(CockpitTheme.inputBg)
                .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.border, lineWidth: 1))
                .cornerRadius(10)
            }

            let isAuto = store.selectedModelId == nil
            Button {
                store.selectedModelId = nil
                store.selectedModelLabel = nil
                dismiss()
            } label: {
                HStack(spacing: 10) {
                    Image(systemName: "sparkles")
                        .foregroundColor(isAuto ? CockpitTheme.accent : CockpitTheme.muted)
                        .frame(width: 30, height: 30)
                        .background(CockpitTheme.elevated)
                        .cornerRadius(8)
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Automático").font(.system(size: 14, weight: .bold)).foregroundColor(CockpitTheme.ink)
                        Text("Elige tu mejor IA y subagentes según cuota y tarea").font(.system(size: 11)).foregroundColor(CockpitTheme.muted)
                    }
                    Spacer()
                    if isAuto { Image(systemName: "checkmark").foregroundColor(CockpitTheme.accent) }
                }
                .padding(12)
                .background(isAuto ? CockpitTheme.activeBg : CockpitTheme.card)
                .overlay(RoundedRectangle(cornerRadius: 12).stroke(isAuto ? CockpitTheme.accent : CockpitTheme.border, lineWidth: 1))
                .cornerRadius(12)
            }

            if providers.isEmpty {
                Text("Conecta tus cuentas en Cockpit Desktop o usa Automático.")
                    .font(.system(size: 12))
                    .foregroundColor(CockpitTheme.muted)
                    .padding(.vertical, 8)
            } else {
                ForEach(providers, id: \.self) { prov in
                    Text(prov.uppercased())
                        .font(.system(size: 10, weight: .bold))
                        .tracking(0.6)
                        .foregroundColor(CockpitTheme.dim)
                        .padding(.top, 4)
                    ForEach(filtered.filter { $0.provider == prov }) { m in
                        let isCur = store.selectedModelId == m.id
                        Button {
                            store.selectedModelId = m.id
                            store.selectedModelLabel = m.label
                            dismiss()
                        } label: {
                            HStack {
                                Text(m.label)
                                    .font(.system(size: 14, weight: isCur ? .bold : .regular))
                                    .foregroundColor(CockpitTheme.ink)
                                    .lineLimit(1)
                                Spacer()
                                if m.free {
                                    Text("Gratis")
                                        .font(.system(size: 11, weight: .bold))
                                        .foregroundColor(CockpitTheme.connectedGreen)
                                        .padding(.horizontal, 7)
                                        .padding(.vertical, 2)
                                        .background(CockpitTheme.greenTint)
                                        .cornerRadius(8)
                                } else if let rem = m.remainingPct, rem < 35 {
                                    Text("\(rem)%")
                                        .font(.system(size: 11, weight: .bold))
                                        .foregroundColor(CockpitTheme.workingAmber)
                                        .padding(.horizontal, 7)
                                        .padding(.vertical, 2)
                                        .background(CockpitTheme.amberTint)
                                        .cornerRadius(8)
                                }
                                if isCur {
                                    Image(systemName: "checkmark").foregroundColor(CockpitTheme.accent)
                                }
                            }
                            .padding(12)
                            .background(isCur ? CockpitTheme.activeBg : CockpitTheme.card)
                            .overlay(RoundedRectangle(cornerRadius: 12).stroke(isCur ? CockpitTheme.accent : CockpitTheme.border, lineWidth: 1))
                            .cornerRadius(12)
                        }
                    }
                }
            }
        }
    }
}

private struct PillSliderView: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let headerTitle: String
    let stops: [(title: String, desc: String)]
    @Binding var selectedIndex: Int

    var body: some View {
        let safeIdx = max(0, min(selectedIndex, max(0, stops.count - 1)))
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text(headerTitle)
                    .font(.system(size: 11, weight: .bold))
                    .tracking(0.6)
                    .foregroundColor(CockpitTheme.muted)
                Spacer()
                Text(stops[safeIdx].title)
                    .font(.system(size: 12, weight: .bold))
                    .foregroundColor(CockpitTheme.ink)
            }

            GeometryReader { geo in
                let w = max(geo.size.width, 1)
                let fillWidth = max(36, w * CGFloat(safeIdx + 1) / CGFloat(max(1, stops.count)))
                ZStack(alignment: .leading) {
                    RoundedRectangle(cornerRadius: 15)
                        .fill(CockpitTheme.inputBg)
                        .overlay(RoundedRectangle(cornerRadius: 15).stroke(CockpitTheme.border, lineWidth: 1))
                    RoundedRectangle(cornerRadius: 14)
                        .fill(CockpitTheme.activeBg)
                        .overlay(RoundedRectangle(cornerRadius: 14).stroke(CockpitTheme.hairlineStrong, lineWidth: 1))
                        .frame(width: fillWidth)
                        .animation(reduceMotion ? nil : .easeOut(duration: 0.14), value: safeIdx)

                    HStack(spacing: 0) {
                        ForEach(Array(stops.enumerated()), id: \.offset) { idx, stop in
                            ZStack {
                                if idx == safeIdx {
                                    Text(stop.title)
                                        .font(.system(size: 12, weight: .bold))
                                        .foregroundColor(CockpitTheme.ink)
                                        .lineLimit(1)
                                } else {
                                    Circle()
                                        .fill(idx < safeIdx ? CockpitTheme.muted : CockpitTheme.dim)
                                        .frame(width: 5, height: 5)
                                }
                            }
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                        }
                    }
                }
                .contentShape(Rectangle())
                .gesture(
                    DragGesture(minimumDistance: 0)
                        .onChanged { val in
                            let frac = max(0, min(0.999, val.location.x / w))
                            let next = Int(frac * CGFloat(stops.count))
                            if next != selectedIndex { selectedIndex = next }
                        }
                )
            }
            .frame(height: 46)

            Text(stops[safeIdx].desc)
                .font(.system(size: 12))
                .foregroundColor(CockpitTheme.dim)
        }
    }
}
