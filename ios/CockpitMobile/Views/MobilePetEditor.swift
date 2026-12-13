import SwiftUI
import UIKit

func petColorLabel(_ hex: String) -> String {
    switch hex.lowercased() {
    case "e7eaf7": return uiText("Pearl", "Perla")
    case "f56ba8": return uiText("Pink", "Rosa")
    case "d366dc": return uiText("Orchid", "Orquídea")
    case "a361ff": return uiText("Violet", "Violeta")
    case "5984ff": return uiText("Blue", "Azul")
    case "15b7f5": return uiText("Sky blue", "Celeste")
    case "15bfa7": return uiText("Turquoise", "Turquesa")
    case "b7d924": return uiText("Lime green", "Verde lima")
    case "ffcb43": return uiText("Golden yellow", "Amarillo dorado")
    case "ff8267": return "Coral"
    default: return "Color #\(hex)"
    }
}

struct AssistantEditorTarget: Identifiable {
    let id = UUID()
    let thread: String?
    var chatID: String { thread ?? id.uuidString.lowercased() }
}

private struct PetCatalog: Decodable {
    struct Tile: Decodable, Identifiable {
        let id, label: String
        let preview: UIImage?

        private enum CodingKeys: String, CodingKey { case id, label, image, color }
        init(from decoder: Decoder) throws {
            let fields = try decoder.container(keyedBy: CodingKeys.self)
            id = try fields.decode(String.self, forKey: .id)
            label = try fields.decode(String.self, forKey: .label)
            color = try fields.decodeIfPresent(String.self, forKey: .color)
            let image = try fields.decodeIfPresent(Data.self, forKey: .image)
            preview = image.flatMap { UIImage(data: $0) }
        }
        let color: String?
    }
    let name, pet, color, rev: String
    let removable: Bool?
    let colors: [String]
    let shapes, eyes, pets: [Tile]
}

struct MobilePetEditor: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.dismiss) private var dismiss
    let target: AssistantEditorTarget
    @State private var host: Node?
    @State private var catalog: PetCatalog?
    @State private var name = ""
    @State private var pet = ""
    @State private var shape = 0
    @State private var eyes = 0
    @State private var hex = ""
    @State private var saving = false
    @State private var pixelsOpen = false
    @State private var confirmRemoval = false
    @State private var thumbnail: UIImage?
    @State private var failure = ""

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private var accent: Color { Color(hex: UInt32(hex, radix: 16) ?? 0xf56ba8) }
    private var simple: Bool { pet.hasPrefix("simple:") }
    private var design: String { simple ? "simple:\(shape):\(eyes):\(hex)" : pet }
    private var cleanName: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    if let catalog {
                        HStack(spacing: 10) {
                            Group {
                                if let thumbnail {
                                    Image(uiImage: thumbnail).interpolation(.none).resizable().scaledToFit()
                                } else {
                                    Image(systemName: "person.crop.circle").foregroundColor(accent)
                                }
                            }
                            .frame(width: 60, height: 60)
                            .accessibilityHidden(true)
                            .task(id: design + hex) { await refreshPreview() }
                            TextField(uiText("Assistant name", "Nombre del asistente"), text: $name)
                                .textFieldStyle(.roundedBorder)
                                .submitLabel(.done)
                                .onChange(of: name) { if $0.count > 40 { name = String($0.prefix(40)) } }
                        }
                        HStack {
                            Text("Color").font(.headline)
                            Button { pet = "" } label: {
                                Label(uiText("Icon only", "Solo icono"), systemImage: pet.isEmpty ? "checkmark.circle.fill" : "person.crop.circle")
                                    .frame(minHeight: 44)
                            }.accessibilityAddTraits(pet.isEmpty ? .isSelected : [])
                        }
                        LazyVGrid(columns: Array(repeating: GridItem(.flexible(minimum: 44), spacing: 4, alignment: .leading), count: 5), spacing: 4) {
                            ForEach(catalog.colors, id: \.self) { color in
                                Button { hex = color } label: {
                                    Circle().fill(Color(hex: UInt32(color, radix: 16) ?? 0))
                                        .frame(width: 28, height: 28)
                                        .padding(4)
                                        .overlay(Circle().stroke(hex == color ? CockpitTheme.ink : .clear, lineWidth: 2))
                                        .frame(width: 44, height: 44)
                                }.accessibilityLabel(Text(petColorLabel(color))).accessibilityAddTraits(hex == color ? .isSelected : [])
                            }
                        }
                        tiles(uiText("Customize Pit", "Personalizar Pit"), catalog.shapes, selected: simple ? shape : nil) { shape = $0; pet = "simple:" }
                        tiles(uiText("Eyes", "Mirada"), catalog.eyes, selected: simple ? eyes : nil) { eyes = $0; pet = "simple:" }
                        DisclosureGroup(uiText("Pixel pets", "Mascotas pixel"), isExpanded: $pixelsOpen) {
                            if pixelsOpen {
                                tiles("", catalog.pets, selected: catalog.pets.firstIndex { $0.id == pet }) { index in
                                    let tile = catalog.pets[index]
                                    pet = tile.id
                                    if let color = tile.color { hex = color }
                                }
                            }
                        }
                        .padding(.horizontal, 14)
                        .padding(.vertical, 12)
                        .background(CockpitTheme.elevated, in: RoundedRectangle(cornerRadius: 22))
                        if catalog.removable == true {
                            Button(uiText("Delete assistant", "Eliminar asistente"), role: .destructive) { confirmRemoval = true }
                                .frame(minHeight: 44)
                                .confirmationDialog(uiText("Delete \(catalog.name)?", "¿Eliminar a \(catalog.name)?"), isPresented: $confirmRemoval, titleVisibility: .visible) {
                                    Button(uiText("Delete assistant", "Eliminar asistente"), role: .destructive) { Task { await remove(catalog) } }
                                    Button(uiText("Cancel", "Cancelar"), role: .cancel) {}
                                } message: {
                                    Text(uiText("This assistant will be removed from Cockpit and Cluster. The chat will be archived, keeping its memory, starred items and draft.", "Se eliminará de Cockpit y Cluster. Se archivará el chat y se conservarán la memoria, los destacados y el borrador."))
                                }
                        }
                    } else if failure.isEmpty {
                        ProgressView(uiText("Loading assistants", "Cargando asistentes")).frame(maxWidth: .infinity)
                    } else {
                        Button(uiText("Try again", "Reintentar")) { Task { await load() } }
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding().disabled(saving)
                .animation(reduceMotion ? nil : .easeOut(duration: 0.16), value: pixelsOpen)
            }
            .scrollDismissesKeyboard(.interactively)
            .background(CockpitTheme.sidebarBg.ignoresSafeArea())
            .foregroundColor(CockpitTheme.ink)
            .safeAreaInset(edge: .bottom) {
                if !failure.isEmpty {
                    Text(failure).font(.callout).padding().frame(maxWidth: .infinity).background(CockpitTheme.elevated)
                }
            }
            .navigationTitle(target.thread == nil ? uiText("New assistant", "Nuevo asistente") : uiText("Edit assistant", "Editar asistente"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItemGroup(placement: .navigationBarLeading) {
                    if saving { ProgressView() } else {
                        Button(uiText("Save", "Guardar")) { Task { await save() } }
                            .disabled(catalog == nil || cleanName.isEmpty)
                            .fontWeight(.semibold)
                    }
                }
                ToolbarItem(placement: .navigationBarTrailing) {
                    Button { dismiss() } label: {
                        Image(systemName: "xmark")
                    }.accessibilityLabel(uiText("Close", "Cerrar")).disabled(saving)
                }
            }
        }
        .interactiveDismissDisabled(saving)
        .task { await load() }
    }

    private func tiles(_ title: String, _ items: [PetCatalog.Tile], selected: Int?, pick: @escaping (Int) -> Void) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            if !title.isEmpty { Text(title).font(.headline) }
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(minimum: 48), spacing: 8), count: 4), spacing: 8) {
                ForEach(items.indices, id: \.self) { i in
                    let tile = items[i]
                    Button { pick(i) } label: {
                        Group {
                            if let image = tile.preview {
                                Image(uiImage: image).interpolation(.none).resizable().scaledToFit().padding(6)
                            } else {
                                Text(tile.label).font(.caption)
                            }
                        }
                        .frame(maxWidth: .infinity).frame(height: 60)
                        .background(CockpitTheme.elevated)
                        .clipShape(RoundedRectangle(cornerRadius: 13))
                        .overlay(RoundedRectangle(cornerRadius: 13).stroke(selected == i ? accent : CockpitTheme.border, lineWidth: selected == i ? 2 : 1))
                    }.accessibilityLabel(tile.label).accessibilityAddTraits(selected == i ? .isSelected : [])
                }
            }
        }
    }

    @MainActor private func load() async {
        failure = ""
        guard let node = store.node, store.isTrustedDevice == true else { failure = uiText("Connect a trusted device.", "Conecta un equipo de confianza."); return }
        var body = ["op": "catalog"]
        body["thread"] = target.thread
        do {
            let result = try await store.transport.callNode(target: node, path: "/v1/assistant", body: body)
            let data = try JSONSerialization.data(withJSONObject: result)
            let options = try JSONDecoder().decode(PetCatalog.self, from: data)
            host = node
            name = options.name
            hex = options.color
            pet = options.pet
            let parts = options.pet.split(separator: ":")
            if parts.count == 4 {
                shape = Int(parts[1]) ?? 0
                eyes = Int(parts[2]) ?? 0
            }
            catalog = options
        } catch { failure = uiText("Couldn’t load the editor. Check your connection.", "No se pudo cargar el editor. Comprueba la conexión.") }
    }

    @MainActor private func refreshPreview() async {
        guard let node = host, let catalog else { return }
        let key = design
        if let cached = (catalog.pets + catalog.shapes + catalog.eyes).first(where: { $0.id == key })?.preview {
            thumbnail = cached
            return
        }
        do {
            try await Task.sleep(nanoseconds: 230_000_000)
            guard !saving, store.node == node, store.isTrustedDevice == true else { return }
            let body = ["op": "preview", "pet": key, "color": hex]
            let result = try await store.transport.callNode(target: node, path: "/v1/assistant", body: body)
            if !Task.isCancelled, let bytes = result["image"] as? String, let data = Data(base64Encoded: bytes) {
                thumbnail = UIImage(data: data)
            }
        } catch {
            if !Task.isCancelled { thumbnail = nil }
        }
    }

    @MainActor private func remove(_ profile: PetCatalog) async {
        guard !saving, profile.removable == true, let thread = target.thread,
              let node = host, store.node == node, store.isTrustedDevice == true else { return }
        saving = true
        defer { saving = false }
        let body: [String: Any] = ["op": "remove", "thread": thread, "rev": profile.rev, "confirmed": true]
        do {
            let result = try await store.transport.callNode(target: node, path: "/v1/assistant", body: body)
            guard result["removed"] as? String == thread, store.node == node else { throw URLError(.badServerResponse) }
            dismiss()
            if store.selectedThreadId == thread { store.startNewChat() }
            await store.refreshNow()
        } catch { failure = uiText("Couldn’t delete the assistant. Check the profile and wait for the chat to finish.", "No se pudo eliminar. Revisa el perfil y espera a que termine el chat.") }
    }

    @MainActor private func save() async {
        guard !saving, let catalog, let node = host, store.node == node, store.isTrustedDevice == true else {
            failure = uiText("Reconnect the trusted device.", "Vuelve a conectar el equipo de confianza.")
            return
        }
        saving = true
        defer { saving = false }
        let body: [String: Any] = [
            "op": "save", "thread": target.chatID, "create": target.thread == nil,
            "rev": catalog.rev, "name": cleanName, "color": hex,
            "pet": design
        ]
        do {
            let result = try await store.transport.callNode(target: node, path: "/v1/assistant", body: body)
            guard let id = result["thread"] as? String, store.node == node else { throw URLError(.badServerResponse) }
            dismiss()
            store.selectThread(id)
            await store.refreshNow()
        } catch { failure = uiText("Couldn’t save. Check your connection and whether the profile changed on another device.", "No se pudo guardar. Comprueba la conexión y si el perfil cambió en otro equipo.") }
    }
}
