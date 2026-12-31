import PhotosUI
import SwiftUI

/// Selector nativo de las 23 apariencias de Cockpit (5 categorías),
/// toggle de Acento Monocromo y sincronización automática con Cockpit Desktop,
/// en paridad 1:1 con `CockpitThemePicker.kt`.
struct ThemePickerSheetView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.dismiss) private var dismiss

    @State private var collection: ThemeCategory?
    @State private var pickedWallpaper: PhotosPickerItem?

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

                    NavigationLink {
                        ChatReadingSettings()
                    } label: {
                        HStack(spacing: 10) {
                            Image(systemName: "textformat.size")
                                .frame(width: 30, height: 30)
                                .background(CockpitTheme.elevated, in: RoundedRectangle(cornerRadius: 8))
                            Text(uiText("Chat accessibility", "Accesibilidad del chat"))
                                .font(.subheadline.weight(.semibold))
                            Spacer(minLength: 0)
                            Image(systemName: "chevron.right").font(.caption).foregroundColor(CockpitTheme.muted)
                        }
                        .foregroundColor(CockpitTheme.ink)
                        .padding(12)
                        .background(CockpitTheme.card, in: RoundedRectangle(cornerRadius: 12))
                        .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border))
                    }
                    .accessibilityIdentifier("appearance.chatReading")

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

                    // 2b. Fondo de pantalla (Foto, GIF o Video) estilo Escritorio
                    let hasWallpaper = store.wallpaperMediaURL != nil || store.wallpaperImage != nil
                    VStack(alignment: .leading, spacing: 8) {
                        HStack(spacing: 10) {
                            Group {
                                if let wp = store.wallpaperImage {
                                    Image(uiImage: wp)
                                        .resizable()
                                        .scaledToFill()
                                } else {
                                    Image(systemName: store.wallpaperKind == .video ? "film" : "photo")
                                        .font(.system(size: 14))
                                        .foregroundColor(CockpitTheme.muted)
                                }
                            }
                            .frame(width: 44, height: 28)
                            .background(CockpitTheme.elevated)
                            .clipShape(RoundedRectangle(cornerRadius: 7))
                            .overlay(RoundedRectangle(cornerRadius: 7).stroke(CockpitTheme.border, lineWidth: 0.75))

                            VStack(alignment: .leading, spacing: 2) {
                                Text(uiText("Background media", "Fondo (foto, GIF o video)"))
                                    .font(.system(size: 14, weight: .semibold))
                                    .foregroundColor(CockpitTheme.ink)
                                Text(hasWallpaper
                                     ? uiText("Custom wallpaper active", "Fondo personalizado activo")
                                     : uiText("Photo, GIF, or looping video behind Cockpit", "Foto, GIF animado o video en bucle detrás de Cockpit"))
                                    .font(.system(size: 11))
                                    .foregroundColor(CockpitTheme.muted)
                            }
                            Spacer()
                        }

                        HStack(spacing: 8) {
                            PhotosPicker(selection: $pickedWallpaper, matching: .any(of: [.images, .videos])) {
                                Text(hasWallpaper
                                     ? uiText("Change", "Cambiar")
                                     : uiText("Choose", "Elegir"))
                                    .font(.system(size: 13, weight: .semibold))
                                    .foregroundColor(CockpitTheme.ink)
                                    .frame(maxWidth: .infinity, minHeight: 38)
                                    .background(CockpitTheme.elevated)
                                    .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.border, lineWidth: 1))
                                    .cornerRadius(10)
                            }
                            if hasWallpaper {
                                Button {
                                    store.clearWallpaper()
                                } label: {
                                    Text(uiText("Remove", "Quitar"))
                                        .font(.system(size: 13, weight: .semibold))
                                        .foregroundColor(CockpitTheme.dangerRed)
                                        .padding(.horizontal, 14)
                                        .frame(minHeight: 38)
                                        .background(CockpitTheme.dangerTint)
                                        .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.dangerRed, lineWidth: 1))
                                        .cornerRadius(10)
                                }
                            }
                        }
                    }
                    .padding(12)
                    .background(CockpitTheme.card)
                    .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                    .cornerRadius(12)
                    .onChange(of: pickedWallpaper) { item in
                        guard let item else { return }
                        Task {
                            if let movie = try? await item.loadTransferable(type: WallpaperVideoTransferable.self) {
                                store.saveVideoWallpaper(from: movie.url)
                            } else if let data = try? await item.loadTransferable(type: Data.self) {
                                store.saveWallpaper(data: data)
                            }
                            pickedWallpaper = nil
                        }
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

// Reading preferences belong to this device, independent of desktop theme sync.
struct ChatReading: DynamicProperty {
    static let sizes = [12, 14, 15, 16, 18, 20, 24]
    static let gaps = [0, 4, 6, 8, 12, 16, 20, 24]
    @AppStorage("chat.reading.size") var size = 15
    @AppStorage("chat.reading.gap") var gap = 12
    @AppStorage("chat.reading.compact") var compact = false
    @ScaledMetric(relativeTo: .subheadline) private var scaledBase: CGFloat = 15

    var points: Int { Self.sizes.contains(size) ? size : 15 }
    var spacing: CGFloat { CGFloat(Self.gaps.contains(gap) ? gap : 12) }
    var messageFont: Font {
        points == 15 ? .subheadline : .system(size: scaledBase * CGFloat(points) / 15)
    }
    var codeFont: Font {
        points == 15 ? .system(.footnote, design: .monospaced)
            : .system(size: scaledBase * CGFloat(max(12, points - 2)) / 15, design: .monospaced)
    }
    var bubblePadding: CGFloat { compact ? 5 : 10 }
    var answerPadding: CGFloat { compact ? 0 : 4 }
}

private struct ChatReadingSettings: View {
    private var reading = ChatReading()

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Text(uiText("Preview", "Vista previa")).font(.headline)
                VStack(alignment: .leading, spacing: reading.spacing) {
                    Text(uiText("What’s next?", "¿Qué sigue?"))
                        .padding(.horizontal, 14)
                        .padding(.vertical, reading.bubblePadding)
                        .background(CockpitTheme.userPillBg, in: RoundedRectangle(cornerRadius: 16))
                        .overlay(RoundedRectangle(cornerRadius: 16).stroke(CockpitTheme.userPillBorder))
                        .frame(maxWidth: .infinity, alignment: .trailing)
                    Text(uiText("Review tomorrow’s tasks.", "Revisar las tareas de mañana."))
                        .padding(.vertical, reading.answerPadding)
                }
                .font(reading.messageFont)
                .padding(14)
                .background(CockpitTheme.elevated, in: RoundedRectangle(cornerRadius: 12))

                VStack(spacing: 12) {
                    readingStep(uiText("Text size", "Tamaño del texto"), reading.$size, ChatReading.sizes, 15)
                    Divider()
                    readingStep(uiText("Message spacing", "Separación de mensajes"), reading.$gap, ChatReading.gaps, 12)
                    Divider()
                    Toggle(uiText("Compact messages", "Mensajes compactos"), isOn: reading.$compact)
                }
                .tint(CockpitTheme.accent)
                .padding(14)
                .background(CockpitTheme.card, in: RoundedRectangle(cornerRadius: 12))
                .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border))
                Text(uiText("On this device only. Text also follows your system settings.", "Solo en este dispositivo. El texto también respeta los ajustes del sistema."))
                    .font(.footnote).foregroundColor(CockpitTheme.muted)
                Button {
                    reading.size = 15
                    reading.gap = 12
                    reading.compact = false
                } label: {
                    Text(uiText("Reset reading settings", "Restablecer lectura"))
                        .font(.subheadline.weight(.semibold))
                        .frame(maxWidth: .infinity, minHeight: 48)
                        .background(CockpitTheme.card, in: RoundedRectangle(cornerRadius: 12))
                        .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border))
                }
            }
            .foregroundColor(CockpitTheme.ink)
            .padding(18)
        }
        .background(CockpitTheme.popoverBg.ignoresSafeArea())
        .navigationTitle(uiText("Chat accessibility", "Accesibilidad del chat"))
        .navigationBarTitleDisplayMode(.inline)
    }

    private func readingStep(_ label: String, _ value: Binding<Int>, _ stops: [Int], _ fallback: Int) -> some View {
        let index = Binding<Int>(
            get: { stops.firstIndex(of: value.wrappedValue) ?? stops.firstIndex(of: fallback) ?? 0 },
            set: { if stops.indices.contains($0) { value.wrappedValue = stops[$0] } }
        )
        let amount = "\(stops[index.wrappedValue]) pt"
        return Stepper(value: index, in: 0...(stops.count - 1)) {
            VStack(alignment: .leading, spacing: 3) {
                Text(label).fixedSize(horizontal: false, vertical: true)
                Text(amount).font(.subheadline.monospacedDigit()).foregroundColor(CockpitTheme.muted)
            }
        }
        .accessibilityLabel(Text(label))
        .accessibilityValue(Text(amount))
    }
}
