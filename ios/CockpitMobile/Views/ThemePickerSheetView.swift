import SwiftUI

/// Selector nativo de las 23 apariencias de Cockpit (5 categorías),
/// toggle de Acento Monocromo y sincronización automática con Cockpit Desktop,
/// en paridad 1:1 con `CockpitThemePicker.kt`.
struct ThemePickerSheetView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.dismiss) private var dismiss

    @State private var collection: ThemeCategory?

    var body: some View {
        let _ = store.themeRevision
        let activeSpec = CockpitTheme.currentSpec
        let monoNow = store.monochromeAccent

        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    Text("\(activeSpec.name) · \(store.themeSyncWithDesktop ? uiText("Synced with PC", "Sincronizado con PC") : "Manual")")
                        .font(.system(size: 12))
                        .foregroundColor(CockpitTheme.muted)

                    HStack {
                        let label = uiText("Language", "Idioma")
                        Text(label)
                            .font(.system(size: 14, weight: .semibold))
                            .foregroundColor(CockpitTheme.ink)
                            .accessibilityHidden(true)
                        Picker(label, selection: $store.uiLanguage) {
                            ForEach(MobileLanguage.allCases) { language in
                                Text(verbatim: language.name).tag(language)
                            }
                        }
                        .pickerStyle(.segmented)
                        .accessibilityIdentifier("appearance.language")
                    }
                    .padding(.vertical, 6)

                    // 1. Toggle: Igualar con Cockpit Desktop
                    Button {
                        store.toggleThemeSyncWithDesktop()
                        dismiss()
                    } label: {
                        HStack(spacing: 10) {
                            Image(systemName: "desktopcomputer")
                                .font(.system(size: 14))
                                .foregroundColor(store.themeSyncWithDesktop ? CockpitTheme.accent : CockpitTheme.muted)
                                .frame(width: 30, height: 30)
                                .background(CockpitTheme.elevated)
                                .cornerRadius(8)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(uiText("Match Cockpit Desktop", "Igualar con Cockpit Desktop"))
                                    .font(.system(size: 14, weight: .semibold))
                                    .foregroundColor(CockpitTheme.ink)
                                Text(store.themeSyncWithDesktop
                                     ? uiText("On. iOS follows theme changes on your PC", "Activo: al cambiar el tema en tu PC, iOS se actualiza solo")
                                     : uiText("Off. Choose a separate theme for your phone", "Desactivado: usa tu propio tema independiente en el teléfono"))
                                    .font(.system(size: 11))
                                    .foregroundColor(CockpitTheme.muted)
                                    .multilineTextAlignment(.leading)
                            }
                            Spacer()
                            Text(store.themeSyncWithDesktop ? "AUTO" : "MANUAL")
                                .font(.system(size: 10, weight: .bold))
                                .foregroundColor(store.themeSyncWithDesktop ? CockpitTheme.accent : CockpitTheme.muted)
                                .padding(.horizontal, 7)
                                .padding(.vertical, 3)
                                .background(store.themeSyncWithDesktop ? CockpitTheme.accentTint : CockpitTheme.elevated)
                                .cornerRadius(8)
                        }
                        .padding(12)
                        .background(store.themeSyncWithDesktop ? CockpitTheme.activeBg : CockpitTheme.card)
                        .overlay(RoundedRectangle(cornerRadius: 12).stroke(store.themeSyncWithDesktop ? CockpitTheme.accent : CockpitTheme.border, lineWidth: 1))
                        .cornerRadius(12)
                    }

                    // 2. Toggle: Acento monocromo
                    Button {
                        store.applyTheme(id: store.themeId, mono: !monoNow, persistManual: true)
                        dismiss()
                    } label: {
                        HStack(spacing: 10) {
                            Image(systemName: "sparkles")
                                .font(.system(size: 14))
                                .foregroundColor(monoNow ? CockpitTheme.accent : CockpitTheme.muted)
                                .frame(width: 30, height: 30)
                                .background(CockpitTheme.elevated)
                                .cornerRadius(8)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(uiText("Monochrome accent", "Acento monocromo"))
                                    .font(.system(size: 14, weight: .semibold))
                                    .foregroundColor(CockpitTheme.ink)
                                Text(uiText("Use neutral Nadir-style buttons on any palette", "Botones y CTA neutros estilo Nadir sobre cualquier paleta"))
                                    .font(.system(size: 11))
                                    .foregroundColor(CockpitTheme.muted)
                                    .multilineTextAlignment(.leading)
                            }
                            Spacer()
                            Text(monoNow ? uiText("ON", "SÍ") : uiText("OFF", "NO"))
                                .font(.system(size: 10, weight: .bold))
                                .foregroundColor(monoNow ? CockpitTheme.accent : CockpitTheme.muted)
                                .padding(.horizontal, 7)
                                .padding(.vertical, 3)
                                .background(monoNow ? CockpitTheme.accentTint : CockpitTheme.elevated)
                                .cornerRadius(8)
                        }
                        .padding(12)
                        .background(monoNow ? CockpitTheme.activeBg : CockpitTheme.card)
                        .overlay(RoundedRectangle(cornerRadius: 12).stroke(monoNow ? CockpitTheme.accent : CockpitTheme.border, lineWidth: 1))
                        .cornerRadius(12)
                    }

                    // 3. Las 23 paletas agrupadas en las 5 categorías exactas de Desktop
                    Picker(uiText("Collection", "Colección"), selection: Binding(
                        get: { collection ?? activeSpec.category },
                        set: { collection = $0 }
                    )) {
                        ForEach(ThemeCategory.allCases) { cat in
                            Text(cat.title).tag(cat)
                        }
                    }
                    .pickerStyle(.menu)
                    .tint(CockpitTheme.accent)
                    ForEach([collection ?? activeSpec.category]) { cat in
                        let items = CockpitTheme.presets.filter { $0.category == cat }
                        VStack(alignment: .leading, spacing: 6) {
                            HStack {
                                Text(cat.title.uppercased())
                                    .font(.system(size: 11, weight: .bold))
                                    .tracking(0.6)
                                    .foregroundColor(CockpitTheme.muted)
                                Spacer()
                                Text("\(items.count)")
                                    .font(.system(size: 11, weight: .bold))
                                    .foregroundColor(CockpitTheme.muted)
                                    .padding(.horizontal, 7)
                                    .padding(.vertical, 2)
                                    .background(CockpitTheme.elevated)
                                    .cornerRadius(8)
                            }
                            .padding(.top, 6)

                            Text(cat.subtitle)
                                .font(.system(size: 11))
                                .foregroundColor(CockpitTheme.muted)

                            ForEach(items) { spec in
                                let isCur = spec.id == store.themeId
                                let effPrim = monoNow ? spec.fg : spec.primary
                                Button {
                                    store.applyTheme(id: spec.id, mono: monoNow, persistManual: true)
                                    dismiss()
                                } label: {
                                    HStack(spacing: 11) {
                                        // Mini preview de 3 capas (sidebar + bg + primary)
                                        HStack(spacing: 3) {
                                            RoundedRectangle(cornerRadius: 4)
                                                .fill(Color(hex: spec.sidebar))
                                                .frame(width: 10, height: 26)
                                            VStack(alignment: .leading, spacing: 3) {
                                                RoundedRectangle(cornerRadius: 3)
                                                    .fill(Color(hex: spec.card))
                                                    .overlay(RoundedRectangle(cornerRadius: 3).stroke(Color(hex: spec.border), lineWidth: 0.5))
                                                    .frame(width: 22, height: 10)
                                                RoundedRectangle(cornerRadius: 3)
                                                    .fill(Color(hex: effPrim))
                                                    .frame(width: 16, height: 6)
                                            }
                                        }
                                        .padding(3)
                                        .background(Color(hex: spec.bg))
                                        .overlay(RoundedRectangle(cornerRadius: 8).stroke(Color(hex: spec.border), lineWidth: 1))
                                        .cornerRadius(8)

                                        VStack(alignment: .leading, spacing: 4) {
                                            Text(spec.name)
                                                .font(.system(size: 14, weight: isCur ? .bold : .regular))
                                                .foregroundColor(CockpitTheme.ink)
                                                .lineLimit(1)
                                            HStack(spacing: 4) {
                                                ForEach([spec.sidebar, spec.bg, spec.card, effPrim, spec.ok, spec.err], id: \.self) { colHex in
                                                    RoundedRectangle(cornerRadius: 3)
                                                        .fill(Color(hex: colHex))
                                                        .overlay(RoundedRectangle(cornerRadius: 3).stroke(Color(hex: spec.border), lineWidth: 0.5))
                                                        .frame(width: 11, height: 11)
                                                }
                                            }
                                        }
                                        Spacer()
                                        Text(isCur ? uiText("Active", "Activo") : spec.displayTag)
                                            .font(.system(size: 11, weight: .bold))
                                            .foregroundColor(isCur ? CockpitTheme.accent : CockpitTheme.muted)
                                            .padding(.horizontal, 7)
                                            .padding(.vertical, 3)
                                            .background(isCur ? CockpitTheme.accentTint : CockpitTheme.elevated)
                                            .overlay(RoundedRectangle(cornerRadius: 8).stroke(isCur ? CockpitTheme.accentBorder : CockpitTheme.border, lineWidth: 1))
                                            .cornerRadius(8)
                                    }
                                    .padding(.horizontal, 12)
                                    .padding(.vertical, 10)
                                    .background(isCur ? CockpitTheme.activeBg : CockpitTheme.card)
                                    .overlay(RoundedRectangle(cornerRadius: 12).stroke(isCur ? CockpitTheme.accent : CockpitTheme.border, lineWidth: 1))
                                    .cornerRadius(12)
                                }
                                .accessibilityAddTraits(isCur ? .isSelected : [])
                            }
                        }
                    }
                }
                .padding(18)
            }
            .background(CockpitTheme.popoverBg.ignoresSafeArea())
            .navigationTitle(uiText("Appearance", "Apariencia"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(uiText("Close", "Cerrar")) { dismiss() }.foregroundColor(CockpitTheme.muted)
                }
            }
        }
    }
}
