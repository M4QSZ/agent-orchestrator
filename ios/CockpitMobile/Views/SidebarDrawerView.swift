import SwiftUI
import UIKit

/// Cajón lateral deslizable en paridad 1:1 con `CockpitDrawer.kt` (Android):
/// - Cabecera limpia solo con logo Cockpit + nombre (sin línea "Wi-Fi" debajo) + botón `+ Nuevo`.
/// - En modo IA local: salir a PC/inicio, lista multi-chat persistente con búsqueda y borrado, Cambiar API key.
/// - En modo PC: fijados, carpetas expandibles, recientes, equipos, selector de 23 apariencias y Sencillo/Programador.
struct SidebarDrawerView: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @EnvironmentObject var store: CockpitStore
    @AccessibilityFocusState private var drawerFocused: Bool
    @Environment(\.accessibilityVoiceOverEnabled) private var voiceOver
    @Environment(\.dynamicTypeSize) private var textSize
    @Environment(\.verticalSizeClass) private var verticalSizeClass
    let availableWidth: CGFloat
    @Binding var dragOffsetX: CGFloat
    @State private var pendingChatDeletion: LocalAiChat?
    @State private var draftsOpen = false
    @State private var query = ""
    @State private var expandedProjects: Set<String> = []
    @State private var editor: AssistantEditorTarget?

    init(availableWidth: CGFloat, dragOffsetX: Binding<CGFloat> = .constant(0)) {
        self.availableWidth = availableWidth
        self._dragOffsetX = dragOffsetX
    }

    private func closeDrawer() {
        withAnimation(reduceMotion ? nil : .spring(response: 0.34, dampingFraction: 0.86)) {
            dragOffsetX = 0
            store.showDrawer = false
        }
    }

    private var filteredThreads: [ChatThread] {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard !q.isEmpty else { return store.snapshot.threads }
        return store.snapshot.threads.filter {
            thread in
            let fields = [thread.title, thread.project, thread.assistant ?? ""].map { $0.lowercased() }
            return q.split(whereSeparator: { $0.isWhitespace }).allSatisfy { word in
                fields.contains { $0.contains(word) }
            }
        }
    }

    private var projectCounts: [(name: String, count: Int)] {
        var counts: [String: Int] = [:]
        var order: [String] = []
        for p in store.snapshot.projects where counts[p] == nil {
            counts[p] = 0
            order.append(p)
        }
        for t in store.snapshot.threads where t.assistant == nil {
            let p = t.project.trimmingCharacters(in: .whitespacesAndNewlines)
            if !p.isEmpty {
                if counts[p] == nil { order.append(p) }
                counts[p, default: 0] += 1
            }
        }
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return order
            .filter { q.isEmpty || $0.lowercased().contains(q) }
            .map { ($0, counts[$0] ?? 0) }
    }

    var body: some View {
        let _ = store.themeRevision
        let largeText = textSize >= .xxLarge
        let scrollFooter = largeText || verticalSizeClass == .compact
        let width = availableWidth

        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                CockpitLogoShape()
                    .fill(CockpitTheme.ink)
                    .frame(width: 20, height: 20)
                if !textSize.isAccessibilitySize && (width >= 260 || !voiceOver) {
                    Text("Cockpit")
                        .font(.body.weight(.bold))
                        .lineLimit(1)
                        .fixedSize()
                        .foregroundColor(CockpitTheme.ink)
                }
                Spacer(minLength: 0)
                Button {
                    if store.localAiMode {
                        store.startNewLocalChat()
                    } else {
                        store.startNewChat(project: store.selectedProjectFilter)
                    }
                } label: {
                    CockpitDuotoneIcon(glyph: .plus, size: 19, color: CockpitTheme.ink)
                        .frame(width: 36, height: 36)
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .accessibilityLabel(uiText("New chat", "Nuevo chat"))
                Button {
                    closeDrawer()
                } label: {
                    CockpitDuotoneIcon(glyph: .panelLeftOpen, size: 18, color: CockpitTheme.muted)
                        .frame(width: 36, height: 36)
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .accessibilityLabel(uiText("Close sidebar", "Cerrar cajón"))
                .accessibilityFocused($drawerFocused)
                .onAppear { drawerFocused = true }
            }

            HStack(spacing: 8) {
                CockpitDuotoneIcon(glyph: .search, size: 14, color: CockpitTheme.dim)
                let searchHint = uiText("Search chats…", "Buscar chats…")
                let prompt = largeText ? uiText("Search", "Buscar") : searchHint
                TextField(searchHint, text: $query,
                          prompt: Text(prompt).foregroundColor(CockpitTheme.fieldHint))
                    .accessibilityLabel(searchHint)
                    .font(.subheadline)
                    .foregroundColor(CockpitTheme.ink)
                    .frame(minHeight: 34)
            }
            .padding(.horizontal, 11)
            .padding(.vertical, 6)
            .background(CockpitTheme.inputBg.opacity(CockpitTheme.glassEnabled ? 0.78 : 1.0))
            .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).stroke(CockpitTheme.border, lineWidth: 1))
            .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))

            ScrollView {
                VStack(alignment: .leading, spacing: 4) {
                    Button {
                        draftsOpen.toggle()
                    } label: {
                        HStack(spacing: 9) {
                            CockpitDuotoneIcon(glyph: .pencil, size: 14, color: CockpitTheme.ink)
                            Text(uiText("Drafts", "Borradores"))
                            Spacer()
                            Text("\(store.visibleDrafts.count)").monospacedDigit()
                            Image(systemName: draftsOpen ? "chevron.down" : "chevron.right")
                                .font(.caption2.weight(.semibold))
                        }
                        .font(.subheadline.weight(.medium)).foregroundColor(CockpitTheme.ink)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 4)
                        .frame(minHeight: 44)
                        .background(CockpitTheme.elevated.opacity(CockpitTheme.glassEnabled ? 0.76 : 1.0))
                        .overlay(RoundedRectangle(cornerRadius: 16, style: .continuous).stroke(CockpitTheme.border, lineWidth: 0.75))
                        .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
                    }
                    .accessibilityValue(draftsOpen ? uiText("Expanded", "Expandido") : uiText("Collapsed", "Contraído"))
                    if draftsOpen {
                        if store.visibleDrafts.isEmpty {
                            Text(uiText("No drafts", "No tienes borradores")).font(.caption).foregroundColor(CockpitTheme.muted).padding(10)
                        }
                        ForEach(store.visibleDrafts) { draft in
                            Button { store.resumeDraft(draft) } label: {
                                VStack(alignment: .leading, spacing: 3) {
                                    Text(draft.server == nil ? (store.localChats.first { $0.id == draft.thread }?.title ?? uiText("Local chat", "Chat local"))
                                         : (store.snapshot.threads.first { $0.id == draft.thread }?.title ?? draft.project ?? uiText("New chat", "Chat nuevo")))
                                        .font(.subheadline).foregroundColor(CockpitTheme.ink).lineLimit(1)
                                    Text(draft.text).font(.caption).foregroundColor(CockpitTheme.muted).lineLimit(2)
                                }
                                .frame(maxWidth: .infinity, alignment: .leading).padding(10)
                            }
                        }
                    }
                    if store.localAiMode {
                        localAiDrawerList
                    } else {
                        remoteDrawerList
                    }
                    if scrollFooter { preferences.padding(.top, 8) }
                }
            }

            if !scrollFooter { preferences }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 14)
        .frame(width: width)
        .frame(maxHeight: .infinity)
        .background {
            let isDark = CockpitTheme.currentSpec.isDark
            if CockpitTheme.glassEnabled {
                let norm = Double(max(20, min(95, CockpitTheme.glassOpacityPct))) / 100.0
                let tintOpacity = isDark ? (0.30 + norm * 0.30) : (0.42 + norm * 0.28)
                ZStack {
                    Rectangle().fill(.ultraThinMaterial)
                    CockpitTheme.panelTintBase.opacity(min(0.70, tintOpacity))
                    LinearGradient(
                        colors: [
                            Color.white.opacity(isDark ? 0.16 : 0.54),
                            Color.white.opacity(isDark ? 0.04 : 0.14),
                            .clear,
                            Color.white.opacity(isDark ? 0.06 : 0.18)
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
        .alert(item: $pendingChatDeletion) { chat in
            let name = chat.title.isEmpty ? uiText("Local chat", "Chat local") : chat.title
            return Alert(
                title: Text(uiText("Delete local chat?", "¿Eliminar chat local?")),
                message: Text(verbatim: name + "\n" + uiText(
                    "This deletes the conversation on this phone. Your draft will be kept.",
                    "Se borrará la conversación de este teléfono. Se conservará el borrador."
                )),
                primaryButton: .destructive(Text(uiText("Delete", "Eliminar"))) { store.deleteLocalChat(chat.id) },
                secondaryButton: .cancel(Text(uiText("Cancel", "Cancelar")))
            )
        }
        .sheet(item: $editor) { target in
            MobilePetEditor(target: target).environmentObject(store)
        }
        .simultaneousGesture(
            DragGesture(minimumDistance: 12, coordinateSpace: .global)
                .onChanged { value in
                    let dx = value.translation.width
                    let dy = value.translation.height
                    guard dx < 0, abs(dx) > abs(dy) * 1.15 else { return }
                    dragOffsetX = max(-width, min(0, dx))
                }
                .onEnded { value in
                    guard dragOffsetX < 0 else { return }
                    let predicted = value.predictedEndTranslation.width
                    if dragOffsetX < -width * 0.28 || predicted < -width * 0.45 {
                        closeDrawer()
                    } else {
                        withAnimation(reduceMotion ? nil : .spring(response: 0.30, dampingFraction: 0.84)) {
                            dragOffsetX = 0
                        }
                    }
                }
        )
    }

    private var preferences: some View {
        let themeSpec = CockpitTheme.currentSpec
        return VStack(spacing: 12) {
            // Selector de Apariencia (23 paletas)
            Button {
                store.showDrawer = false
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) {
                    store.showThemePickerSheet = true
                }
            } label: {
                HStack(spacing: 8) {
                    HStack(spacing: 3) {
                        ForEach([themeSpec.bg, themeSpec.card, store.monochromeAccent ? themeSpec.fg : themeSpec.primary], id: \.self) { colHex in
                            RoundedRectangle(cornerRadius: 3)
                                .fill(Color(hex: colHex))
                                .overlay(RoundedRectangle(cornerRadius: 3).stroke(CockpitTheme.border, lineWidth: 0.5))
                                .frame(width: 9, height: 9)
                        }
                    }
                    VStack(alignment: .leading, spacing: 1) {
                        Text(uiText("Appearance · \(themeSpec.shortName)", "Apariencia · \(themeSpec.shortName)"))
                            .font(.footnote.weight(.bold))
                            .foregroundColor(CockpitTheme.ink)
                            .fixedSize(horizontal: false, vertical: true)
                        Text(store.themeSyncWithDesktop ? uiText("\(CockpitTheme.presets.count) palettes · Synced with PC", "\(CockpitTheme.presets.count) paletas · Igualada con PC") : uiText("\(CockpitTheme.presets.count) palettes · Manual", "\(CockpitTheme.presets.count) paletas · Manual"))
                            .font(.caption)
                            .foregroundColor(CockpitTheme.muted)
                    }
                    Spacer()
                    Image(systemName: "chevron.right")
                        .font(.system(size: 12))
                        .foregroundColor(CockpitTheme.muted)
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 9)
                .background(CockpitTheme.elevated)
                .overlay(RoundedRectangle(cornerRadius: 22).stroke(CockpitTheme.border, lineWidth: 1))
                .clipShape(RoundedRectangle(cornerRadius: 22))
            }

            Button {
                store.toggleProMode()
                store.showDrawer = false
            } label: {
                HStack(spacing: 10) {
                    VStack(alignment: .leading, spacing: 1) {
                        Text(store.proMode ? uiText("Developer", "Programador") : uiText("Simple", "Sencillo"))
                            .font(.footnote.weight(.bold))
                            .foregroundColor(CockpitTheme.ink)
                        Text(store.proMode ? uiText("Technical controls", "Controles técnicos") : uiText("Simple interface", "Interfaz limpia"))
                            .font(.caption)
                            .foregroundColor(CockpitTheme.muted)
                    }
                    Spacer()
                    ZStack(alignment: store.proMode ? .trailing : .leading) {
                        Capsule()
                            .fill(store.proMode ? CockpitTheme.primaryBg : CockpitTheme.elevated)
                            .overlay(Capsule().stroke(store.proMode ? CockpitTheme.primaryBg : CockpitTheme.hairlineStrong, lineWidth: 1))
                            .frame(width: 38, height: 22)
                        Circle()
                            .fill(store.proMode ? CockpitTheme.primaryFg : CockpitTheme.muted)
                            .frame(width: 16, height: 16)
                            .padding(3)
                    }
                }
                .padding(.horizontal, 4)
                .padding(.vertical, 4)
            }
        }
    }

    @ViewBuilder
    private var localAiDrawerList: some View {
        Button {
            store.exitLocalAiMode()
        } label: {
            HStack(spacing: 8) {
                Image(systemName: "arrow.left").font(.system(size: 14, weight: .semibold)).foregroundColor(CockpitTheme.ink).frame(width: 18, height: 18)
                Text(store.node != nil ? uiText("Back to my PC", "Volver a mi PC") : uiText("Exit local AI", "Salir de IA local"))
                    .font(.footnote.weight(.bold))
                    .foregroundColor(CockpitTheme.ink)
                Spacer()
            }
            .padding(10)
            .background(CockpitTheme.elevated)
            .overlay(Capsule().stroke(CockpitTheme.border, lineWidth: 1))
            .clipShape(Capsule())
        }
        .padding(.bottom, 6)

        let q = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let matching = store.localChats.filter { q.isEmpty || $0.title.lowercased().contains(q) }
        sectionHeader(uiText("Chats on this phone", "Chats en teléfono"), badge: "\(matching.count)")
        if matching.isEmpty {
            Text(uiText("Tap + New or type to start a chat.", "Pulsa + Nuevo o escribe para empezar un chat."))
                .font(.caption)
                .foregroundColor(CockpitTheme.muted)
                .padding(.horizontal, 8)
                .padding(.vertical, 8)
        } else {
            ForEach(matching) { lc in
                let isCur = lc.id == store.activeLocalChatId
                let name = lc.title.isEmpty ? uiText("Local chat", "Chat local") : lc.title
                HStack(spacing: 6) {
                    Button {
                        store.selectLocalChat(lc.id)
                    } label: {
                        HStack(spacing: 6) {
                            Text(name)
                                .font(.subheadline.weight(isCur ? .bold : .regular))
                                .foregroundColor(CockpitTheme.ink)
                                .lineLimit(1)
                            Spacer()
                            if !lc.turns.isEmpty {
                                Text("\(lc.turns.count)")
                                    .font(.caption)
                                    .foregroundColor(CockpitTheme.dim)
                            }
                        }
                    }
                    Button {
                        pendingChatDeletion = lc
                    } label: {
                        CockpitDuotoneIcon(
                            glyph: .trash,
                            size: 14,
                            color: CockpitIconStyle.color(for: .trash, active: false)
                        )
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                    }
                    .accessibilityLabel(uiText("Delete local chat", "Eliminar chat local") + ", " + name)
                }
                .padding(.leading, 10)
                .padding(.trailing, 6)
                .padding(.vertical, 8)
                .background(isCur ? CockpitTheme.elevated : Color.clear)
                .overlay(Capsule().stroke(isCur ? CockpitTheme.border : Color.clear, lineWidth: 1))
                .clipShape(Capsule())
            }
        }

        sectionHeader(uiText("Options", "Opciones"))
            .padding(.top, 8)

        Button {
            store.showDrawer = false
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) {
                store.openLocalAiKeySheet(openAfterSave: false)
            }
        } label: {
            HStack(spacing: 8) {
                Image(systemName: "keyboard").font(.system(size: 13)).foregroundColor(CockpitTheme.muted).frame(width: 18, height: 18)
                Text(uiText("Change API key", "Cambiar API key")).font(.footnote).foregroundColor(CockpitTheme.ink)
                Spacer()
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 9)
        }

        if store.node == nil {
            Button {
                store.showDrawer = false
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) {
                    store.showNodesSheet = true
                }
            } label: {
                HStack(spacing: 8) {
                    Image(systemName: "desktopcomputer").font(.system(size: 13)).foregroundColor(CockpitTheme.muted).frame(width: 18, height: 18)
                    Text(uiText("Connect a PC", "Conectar una PC")).font(.footnote).foregroundColor(CockpitTheme.ink)
                    Spacer()
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 9)
            }
        }
    }

    @ViewBuilder
    private var remoteDrawerList: some View {
        let visible = filteredThreads
        let assistants = visible.filter { $0.assistant != nil }.sorted { $0.assistantOrder < $1.assistantOrder }
        let editable = store.isTrustedDevice == true && store.snapshot.assistantEditor
        if let first = assistants.first {
            let active = !store.localAiMode && assistants.contains { $0.id == store.activeThread?.id }
            HStack(spacing: 0) {
                if assistants.count == 1 {
                    threadRow(first, showProject: false)
                } else {
                    Menu {
                        ForEach(assistants) { chat in
                            Button { store.selectThread(chat.id) } label: {
                                if store.activeThread?.id == chat.id {
                                    Label(chat.assistant ?? chat.title, systemImage: "checkmark")
                                } else {
                                    Text(chat.assistant ?? chat.title)
                                }
                            }
                        }
                    } label: {
                        HStack(spacing: 8) {
                            assistantGlyph(first)
                            Text(first.assistant ?? first.title).lineLimit(1)
                            Spacer()
                            Text("+\(assistants.count - 1)").monospacedDigit()
                            Image(systemName: "chevron.down").font(.caption)
                        }
                        .font(.subheadline.weight(.semibold))
                        .foregroundColor(CockpitTheme.ink)
                        .padding(.horizontal, 10)
                        .frame(minHeight: 44)
                        .contentShape(Capsule())

                    }
                }
                if editable {
                    if assistants.count == 1 {
                        Button { editor = AssistantEditorTarget(thread: first.id) } label: {
                            Image(systemName: "pencil").frame(width: 44, height: 44)
                        }.accessibilityLabel(uiText("Edit assistant", "Editar asistente"))
                    } else {
                        Menu {
                            ForEach(assistants) { chat in
                                Button(chat.assistant ?? chat.title) { editor = AssistantEditorTarget(thread: chat.id) }
                            }
                        } label: {
                            Image(systemName: "pencil").frame(width: 44, height: 44)
                        }.accessibilityLabel(uiText("Choose an assistant to edit", "Elegir asistente para editar"))
                    }
                    Button { editor = AssistantEditorTarget(thread: nil) } label: {
                        Image(systemName: "plus").frame(width: 44, height: 44)
                    }.accessibilityLabel(uiText("Add assistant", "Añadir asistente"))
                }
            }
            .foregroundColor(CockpitTheme.ink)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Capsule().fill(active ? CockpitTheme.elevated : CockpitTheme.inputBg))
            .overlay(Capsule().strokeBorder(CockpitTheme.border, lineWidth: 1).allowsHitTesting(false))
        } else if editable && query.isEmpty {
            Button { editor = AssistantEditorTarget(thread: nil) } label: {
                Label(uiText("Add assistant", "Añadir asistente"), systemImage: "plus")
                    .padding(.horizontal, 10)
                    .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                    .contentShape(Capsule())
            }
            .foregroundColor(CockpitTheme.ink)
            .background(Capsule().fill(CockpitTheme.inputBg))
            .overlay(Capsule().strokeBorder(CockpitTheme.border, lineWidth: 1).allowsHitTesting(false))
        }
        let inProgress = visible.filter { $0.assistant == nil && ($0.running || $0.queued > 0) }
        let inProgressIds = Set(inProgress.map(\.id))
        if !inProgress.isEmpty {
            sectionHeader(uiText("In progress", "En proceso"), badge: "\(inProgress.count)")
                .padding(.top, 4)
            ForEach(inProgress) { t in threadRow(t, showProject: true) }
        }

        let expanded = Set(projectCounts.filter { expandedProjects.contains($0.name) }.map { $0.name.lowercased() })
        let outsideFolders = visible.filter {
            $0.assistant == nil && !inProgressIds.contains($0.id) && !expanded.contains($0.project.lowercased())
        }
        let pinned = outsideFolders.filter { $0.pinned }
        if !pinned.isEmpty {
            sectionHeader(uiText("Pinned", "Fijados"), badge: "\(pinned.count)")
            ForEach(pinned) { t in threadRow(t, showProject: false) }
        }

        if !projectCounts.isEmpty {
            sectionHeader(uiText("Folders", "Carpetas"))
                .padding(.top, 6)
            ForEach(projectCounts, id: \.name) { item in
                let isExpanded = expandedProjects.contains(item.name)
                Button {
                    if isExpanded { expandedProjects.remove(item.name) } else { expandedProjects.insert(item.name) }
                } label: {
                    HStack(spacing: 8) {
                        Image(systemName: isExpanded ? "chevron.down" : "chevron.right")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundColor(CockpitTheme.dim)
                            .frame(width: 18, height: 18)
                        CockpitDuotoneIcon(
                            glyph: .folder,
                            size: 14.5,
                            color: CockpitIconStyle.color(for: .folder, active: isExpanded),
                            filled: isExpanded
                        )
                        Text(item.name)
                            .font(.subheadline.weight(isExpanded ? .bold : .regular))
                            .foregroundColor(CockpitTheme.ink)
                            .lineLimit(textSize >= .xxLarge ? 3 : 1)
                        Spacer()
                        if item.count > 0 {
                            Text("\(item.count)")
                                .font(.caption.weight(.bold))
                                .foregroundColor(CockpitTheme.muted)
                                .padding(.horizontal, 7)
                                .padding(.vertical, 2)
                                .background(CockpitTheme.elevated)
                                .overlay(Capsule().stroke(CockpitTheme.border, lineWidth: 1))
                                .clipShape(Capsule())
                        }
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 9)
                    .frame(minHeight: 44)
                    .background(isExpanded ? CockpitTheme.card : Color.clear)
                    .clipShape(Capsule())
                }

                if isExpanded {
                    VStack(alignment: .leading, spacing: 2) {
                        Button {
                            store.startNewChat(project: item.name)
                        } label: {
                            HStack(spacing: 8) {
                                Image(systemName: "plus").font(.system(size: 12)).foregroundColor(CockpitTheme.muted).frame(width: 18, height: 18)
                                Text(uiText("New chat in \(item.name)", "Nuevo chat en \(item.name)"))
                                    .font(.footnote)
                                    .foregroundColor(CockpitTheme.muted)
                                    .lineLimit(1)
                                Spacer()
                            }
                            .padding(.horizontal, 10)
                            .padding(.vertical, 7)
                        }

                        let projThreads = visible.filter {
                            $0.assistant == nil && $0.project.caseInsensitiveCompare(item.name) == .orderedSame
                        }
                        if projThreads.isEmpty {
                            Text(uiText("No chats in this folder.", "Sin chats en esta carpeta."))
                                .font(.caption)
                                .foregroundColor(CockpitTheme.dim)
                                .padding(.horizontal, 10)
                                .padding(.vertical, 4)
                        } else {
                            ForEach(projThreads) { pt in
                                let ptCur = pt.id == store.activeThread?.id && !store.localAiMode
                                Button {
                                    store.selectThread(pt.id, project: item.name)
                                } label: {
                                    HStack(spacing: 7) {
                                        let ptBrand = CockpitAiBrand.resolve(provider: pt.provider, model: pt.model)
                                        if pt.running {
                                            CockpitEqBars(color: ptBrand.accentColor, size: CGSize(width: 12, height: 10))
                                        } else {
                                            CockpitBrandLogo(brand: ptBrand, size: 13)
                                                .opacity(ptCur ? 1.0 : 0.75)
                                        }
                                        Text(PairingHelpers.cleanThreadTitle(pt.title, turns: pt.turns))
                                            .font(.footnote.weight(ptCur ? .bold : .regular))
                                            .foregroundColor(CockpitTheme.ink)
                                            .lineLimit(1)
                                        Spacer()
                                    }
                                    .padding(.horizontal, 10)
                                    .padding(.vertical, 8)
                                    .background(ptCur ? CockpitTheme.elevated : Color.clear)
                                    .overlay(Capsule().stroke(ptCur ? CockpitTheme.border : Color.clear, lineWidth: 1))
                                    .clipShape(Capsule())
                                }
                            }
                        }
                    }
                    .padding(.leading, 18)
                    .padding(.bottom, 4)
                }
            }
        }

        let recents = outsideFolders.filter { !$0.pinned }
        if !recents.isEmpty {
            sectionHeader(uiText("Recent", "Recientes"), badge: "\(recents.count)")
                .padding(.top, 6)
            ForEach(recents.prefix(24)) { t in threadRow(t, showProject: true) }
        } else if visible.isEmpty {
            Text(uiText("No chats yet.", "Sin chats todavía."))
                .font(.footnote)
                .foregroundColor(CockpitTheme.muted)
                .padding(.horizontal, 10)
                .padding(.vertical, 16)
        }

        if store.proMode || store.savedNodes.count >= 2 {
            sectionHeader(uiText("Devices", "Equipos"))
                .padding(.top, 8)
            ForEach(store.savedNodes) { n in
                let isCur = n.url == store.node?.url && !store.localAiMode
                let meta: String = {
                    if isCur && !store.activeTransportTag.isEmpty { return store.activeTransportTag }
                    if n.hasMeshE2ee { return n.remoteUrl.isEmpty ? "Mesh · Wi-Fi" : "Mesh · Wi-Fi · 4G" }
                    return n.remoteUrl.isEmpty ? "Wi-Fi" : "Wi-Fi · 4G"
                }()
                Button {
                    store.showDrawer = false
                    if !isCur { store.switchNode(n) }
                } label: {
                    HStack(spacing: 8) {
                        Circle()
                            .fill(isCur && store.isConnected ? CockpitTheme.connectedGreen : CockpitTheme.dim)
                            .frame(width: 7, height: 7)
                        Text(n.displayHost)
                            .font(.footnote)
                            .foregroundColor(CockpitTheme.ink)
                            .lineLimit(1)
                        Spacer()
                        Text(meta).font(.caption).foregroundColor(CockpitTheme.dim)
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 9)
                    .background(isCur ? CockpitTheme.elevated : Color.clear)
                    .clipShape(Capsule())
                }
            }

            Button {
                store.openLocalAiChat()
            } label: {
                HStack(spacing: 8) {
                    Image(systemName: "sparkles").font(.system(size: 13)).foregroundColor(CockpitTheme.accent).frame(width: 18, height: 18)
                    Text(uiText("AI on your phone (no PC)", "IA en Teléfono (sin PC)"))
                        .font(.footnote)
                        .foregroundColor(CockpitTheme.ink)
                    Spacer()
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 9)
                .background(store.localAiMode ? CockpitTheme.elevated : Color.clear)
                .clipShape(Capsule())
            }
        }
    }

    @ViewBuilder
    private func assistantGlyph(_ chat: ChatThread) -> some View {
        if let encoded = chat.assistantHead, let data = Data(base64Encoded: encoded),
           let glyph = UIImage(data: data) {
            Image(uiImage: glyph).renderingMode(.original).interpolation(.high).resizable()
                .colorMultiply(CockpitTheme.isDark ? .white : Color(white: 0.72))
                .frame(width: 16, height: 16).accessibilityHidden(true)
        } else {
            Image(systemName: "sparkle").frame(width: 16).accessibilityHidden(true)
        }
    }

    private func threadRow(_ t: ChatThread, showProject: Bool) -> some View {
        let isCur = t.id == store.activeThread?.id && !store.localAiMode
        let meta: String = {
            if t.running { return uiText("In progress", "En curso") }
            if t.queued > 0 { return uiText("\(t.queued) queued", "\(t.queued) cola") }
            if showProject && !t.project.isEmpty { return String(t.project.prefix(12)) }
            return ""
        }()
        let row = textSize >= .xxLarge
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 3))
            : AnyLayout(HStackLayout(spacing: 8))
        return Button {
            store.selectThread(t.id)
        } label: {
            row {
                let rowBrand = CockpitAiBrand.resolve(provider: t.provider, model: t.model)
                if t.assistant != nil {
                    assistantGlyph(t)
                } else if t.running {
                    CockpitEqBars(color: rowBrand.accentColor, size: CGSize(width: 14, height: 11))
                } else {
                    CockpitBrandLogo(brand: rowBrand, size: 14)
                        .opacity(isCur ? 1.0 : 0.78)
                }
                Text(t.assistant ?? PairingHelpers.cleanThreadTitle(t.title, turns: t.turns))
                    .font(.subheadline.weight(isCur ? .bold : .regular))
                    .foregroundColor(CockpitTheme.ink)
                    .lineLimit(textSize >= .xxLarge ? 3 : 1)
                if textSize < .xxLarge { Spacer() }
                if !meta.isEmpty {
                    Text(meta)
                        .font(.caption)
                        .foregroundColor(t.running ? CockpitTheme.workingAmber : CockpitTheme.fieldHint)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 10)
            .padding(.vertical, textSize.isAccessibilitySize ? 6 : 0)
            .frame(minHeight: 44)
            .contentShape(Rectangle())
            .background {
                if isCur && t.assistant == nil {
                    RoundedRectangle(cornerRadius: 22).fill(CockpitTheme.elevated)
                        .overlay(RoundedRectangle(cornerRadius: 22).stroke(CockpitTheme.border, lineWidth: 1))
                }
            }
        }
    }

    private func sectionHeader(_ title: String, badge: String? = nil) -> some View {
        HStack {
            Text(title.uppercased())
                .font(.caption.weight(.bold))
                .tracking(0.6)
                .foregroundColor(CockpitTheme.muted)
            Spacer()
            if let badge {
                Text(badge)
                    .font(.caption.weight(.bold))
                    .foregroundColor(CockpitTheme.muted)
                    .padding(.horizontal, 7)
                    .padding(.vertical, 2)
                    .background(CockpitTheme.elevated)
                    .overlay(Capsule().stroke(CockpitTheme.border, lineWidth: 1))
                    .clipShape(Capsule())
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 4)
    }
}
