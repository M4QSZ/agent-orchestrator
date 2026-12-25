import SafariServices
import SwiftUI
import UIKit

/// Live online document metadata (Google Docs/Sheets/Slides/Drive, Figma, Notion,
/// Canva, Microsoft 365, Dropbox, GitHub, PDFs) in 1:1 parity with Android & Web PWA.
struct OnlineDocLink: Identifiable, Equatable {
    var id: String { url }
    let url: String
    let label: String
    let service: String
    let badge: String
    let badgeHex: UInt32
    let useInkBadge: Bool
    let host: String
}

struct IdentifiableURL: Identifiable {
    let id = UUID()
    let url: URL
}

struct LightboxImageItem: Identifiable {
    let id = UUID()
    let image: UIImage
    let name: String
}

struct RemoteFileTarget: Identifiable, Equatable {
    var id: String { path }
    let path: String
    let name: String
}

struct SharePayload: Identifiable {
    let id = UUID()
    let items: [Any]
}

enum OnlineDocExtractor {
    private static let mdLinkRe = try? NSRegularExpression(pattern: #"(!?)\[([^\]]{1,160})\]\((https?://[^)\s]+)\)"#)
    private static let bareUrlRe = try? NSRegularExpression(pattern: #"https?://[^\s<>()"'`]+"#)
    private static let imageExtRe = try? NSRegularExpression(pattern: #"(?i).*\.(png|jpe?g|webp|gif|bmp|avif|heic)(\?.*)?$"#)

    private static func trimTrailingPunct(_ s: String) -> String {
        var out = s.trimmingCharacters(in: .whitespacesAndNewlines)
        while let last = out.last, ".,;:!?)]".contains(last) {
            out.removeLast()
        }
        return out
    }

    static func classify(_ rawUrl: String, explicitLabel: String? = nil) -> OnlineDocLink? {
        let clean = trimTrailingPunct(rawUrl)
        guard clean.hasPrefix("https://") || clean.hasPrefix("http://") else { return nil }
        if let re = imageExtRe {
            let ns = clean as NSString
            if re.firstMatch(in: clean, range: NSRange(location: 0, length: ns.length)) != nil {
                return nil
            }
        }
        guard let comps = URLComponents(string: clean), let rawHost = comps.host else { return nil }
        let host = rawHost.lowercased().hasPrefix("www.") ? String(rawHost.lowercased().dropFirst(4)) : rawHost.lowercased()
        let path = comps.path.lowercased()

        let service: String
        let badge: String
        let badgeHex: UInt32
        var useInk = false

        if host == "docs.google.com" && path.contains("/document/") {
            service = "Google Docs"; badge = "DOC"; badgeHex = 0x4285F4
        } else if host == "docs.google.com" && path.contains("/spreadsheets/") {
            service = "Google Sheets"; badge = "XLS"; badgeHex = 0x0F9D58
        } else if host == "docs.google.com" && path.contains("/presentation/") {
            service = "Google Slides"; badge = "PPT"; badgeHex = 0xF4B400
        } else if host == "docs.google.com" && path.contains("/forms/") {
            service = "Google Forms"; badge = "FRM"; badgeHex = 0x7248B9
        } else if host == "drive.google.com" {
            service = "Google Drive"; badge = "DRV"; badgeHex = 0x1FA463
        } else if host == "figma.com" || host.hasSuffix(".figma.com") {
            service = "Figma"; badge = "FIG"; badgeHex = 0xA259FF
        } else if host == "notion.so" || host.hasSuffix(".notion.site") {
            service = "Notion"; badge = "NOT"; badgeHex = 0xD0CCE2; useInk = true
        } else if host == "canva.com" || host.hasSuffix(".canva.com") {
            service = "Canva"; badge = "CNV"; badgeHex = 0x00C4CC
        } else if host == "onedrive.live.com" || host == "1drv.ms" || host.hasSuffix(".sharepoint.com") || host.hasSuffix(".office.com") || host.hasSuffix(".live.com") {
            service = "Microsoft 365"; badge = "DOC"; badgeHex = 0x0078D4
        } else if host == "dropbox.com" || host.hasSuffix(".dropbox.com") {
            service = "Dropbox"; badge = "DBX"; badgeHex = 0x0061FF
        } else if host == "github.com" || host == "gitlab.com" {
            service = host.hasPrefix("github") ? "GitHub" : "GitLab"; badge = "GIT"; badgeHex = 0xD0CCE2; useInk = true
        } else if path.hasSuffix(".pdf") {
            service = "PDF"; badge = "PDF"; badgeHex = 0xE5484D
        } else {
            service = uiText("Web link", "Enlace web"); badge = "WEB"; badgeHex = 0x5B95FF
        }

        let lastSeg = comps.path.trimmingCharacters(in: CharacterSet(charactersIn: "/")).split(separator: "/").last.map(String.init) ?? ""
        let fallbackTitle = (!lastSeg.isEmpty && lastSeg.count > 2 && lastSeg.lowercased() != "edit" && lastSeg.lowercased() != "view")
            ? (lastSeg.removingPercentEncoding ?? lastSeg)
            : host
        let trimmedLabel = explicitLabel?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let finalLabel: String
        if !trimmedLabel.isEmpty && trimmedLabel.caseInsensitiveCompare(clean) != .orderedSame {
            finalLabel = trimmedLabel
        } else if badge != "WEB" && fallbackTitle == host {
            finalLabel = service
        } else {
            finalLabel = fallbackTitle
        }

        return OnlineDocLink(
            url: clean,
            label: String(finalLabel.prefix(72)),
            service: service,
            badge: badge,
            badgeHex: badgeHex,
            useInkBadge: useInk,
            host: host
        )
    }

    static func extract(from text: String) -> [OnlineDocLink] {
        guard text.contains("http://") || text.contains("https://") else { return [] }
        var seen = Set<String>()
        var out: [OnlineDocLink] = []
        let ns = text as NSString
        let fullRange = NSRange(location: 0, length: ns.length)

        if let re = mdLinkRe {
            for m in re.matches(in: text, range: fullRange) where m.numberOfRanges >= 4 {
                if ns.substring(with: m.range(at: 1)) == "!" { continue }
                let label = ns.substring(with: m.range(at: 2))
                let url = ns.substring(with: m.range(at: 3))
                if let doc = classify(url, explicitLabel: label), seen.insert(doc.url).inserted {
                    out.append(doc)
                }
            }
        }
        if let re = bareUrlRe {
            for m in re.matches(in: text, range: fullRange) {
                let raw = ns.substring(with: m.range)
                if let doc = classify(raw), seen.insert(doc.url).inserted {
                    out.append(doc)
                }
            }
        }
        return out.sorted { ($0.badge == "WEB" ? 1 : 0) < ($1.badge == "WEB" ? 1 : 0) }.prefix(5).map { $0 }
    }
}

/// In-app Safari sheet sharing Safari's Google/Microsoft/Figma cookies so private online docs open live.
struct SafariSheetView: UIViewControllerRepresentable {
    let url: URL

    func makeUIViewController(context: Context) -> SFSafariViewController {
        let cfg = SFSafariViewController.Configuration()
        cfg.entersReaderIfAvailable = false
        cfg.barCollapsingEnabled = true
        let vc = SFSafariViewController(url: url, configuration: cfg)
        vc.preferredBarTintColor = UIColor(CockpitTheme.sidebarBg)
        vc.preferredControlTintColor = UIColor(CockpitTheme.primaryBg)
        vc.dismissButtonStyle = .done
        return vc
    }

    func updateUIViewController(_ uiViewController: SFSafariViewController, context: Context) {}
}

struct ShareSheetView: UIViewControllerRepresentable {
    let items: [Any]

    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: items, applicationActivities: nil)
    }

    func updateUIViewController(_ uiViewController: UIActivityViewController, context: Context) {}
}

final class CockpitPhotoSaver: NSObject {
    private static var active: [CockpitPhotoSaver] = []
    private let completion: (Error?) -> Void

    private init(completion: @escaping (Error?) -> Void) {
        self.completion = completion
    }

    static func save(_ image: UIImage, completion: @escaping (Error?) -> Void) {
        let saver = CockpitPhotoSaver(completion: completion)
        active.append(saver)
        UIImageWriteToSavedPhotosAlbum(image, saver, #selector(handleSaved(_:didFinishSavingWithError:contextInfo:)), nil)
    }

    @objc private func handleSaved(_ image: UIImage, didFinishSavingWithError error: Error?, contextInfo: UnsafeRawPointer?) {
        let cb = completion
        DispatchQueue.main.async {
            cb(error)
            Self.active.removeAll { $0 === self }
        }
    }
}

/// Fullscreen pinch-to-zoom & double-tap Liquid Glass lightbox with Save to Photos, Share, and Copy.
struct ZoomableImageLightboxView: View {
    let item: LightboxImageItem
    let onClose: () -> Void

    @State private var scale: CGFloat = 1.0
    @State private var lastScale: CGFloat = 1.0
    @State private var offset: CGSize = .zero
    @State private var lastOffset: CGSize = .zero
    @State private var showChrome = true
    @State private var statusBanner: String?
    @State private var sharePayload: SharePayload?

    var body: some View {
        ZStack(alignment: .top) {
            Color.black.ignoresSafeArea()

            Image(uiImage: item.image)
                .resizable()
                .scaledToFit()
                .scaleEffect(scale)
                .offset(offset)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .gesture(
                    MagnificationGesture()
                        .onChanged { value in
                            scale = min(5.0, max(1.0, lastScale * value))
                        }
                        .onEnded { _ in
                            if scale <= 1.05 {
                                withAnimation(.spring(response: 0.28, dampingFraction: 0.85)) {
                                    scale = 1.0; lastScale = 1.0; offset = .zero; lastOffset = .zero
                                }
                            } else {
                                lastScale = scale
                            }
                        }
                )
                .simultaneousGesture(
                    DragGesture(minimumDistance: 8)
                        .onChanged { value in
                            guard scale > 1.05 else { return }
                            offset = CGSize(
                                width: lastOffset.width + value.translation.width,
                                height: lastOffset.height + value.translation.height
                            )
                        }
                        .onEnded { _ in
                            lastOffset = offset
                        }
                )
                .onTapGesture(count: 2) {
                    withAnimation(.spring(response: 0.30, dampingFraction: 0.84)) {
                        if scale > 1.25 {
                            scale = 1.0; lastScale = 1.0; offset = .zero; lastOffset = .zero
                        } else {
                            scale = 2.6; lastScale = 2.6
                        }
                    }
                }
                .onTapGesture(count: 1) {
                    withAnimation(.easeInOut(duration: 0.18)) { showChrome.toggle() }
                }

            if showChrome {
                HStack(spacing: 6) {
                    Text(item.name)
                        .font(.footnote.weight(.semibold))
                        .foregroundColor(.white)
                        .lineLimit(1)
                        .padding(.leading, 4)
                    Spacer(minLength: 4)
                    Button {
                        CockpitPhotoSaver.save(item.image) { err in
                            flashStatus(err == nil
                                ? uiText("Saved to Photos", "Guardada en Fotos")
                                : uiText("Allow Photos permission in Settings", "Permite acceso a Fotos en Ajustes"))
                        }
                    } label: {
                        CockpitDuotoneIcon(glyph: .download, size: 17, color: .white)
                            .frame(width: 40, height: 40)
                            .contentShape(Rectangle())
                    }
                    .accessibilityLabel(uiText("Save image", "Guardar imagen"))

                    Button {
                        sharePayload = SharePayload(items: [item.image])
                    } label: {
                        CockpitDuotoneIcon(glyph: .share, size: 17, color: .white)
                            .frame(width: 40, height: 40)
                            .contentShape(Rectangle())
                    }
                    .accessibilityLabel(uiText("Share image", "Compartir imagen"))

                    Button {
                        UIPasteboard.general.image = item.image
                        flashStatus(uiText("Image copied", "Imagen copiada"))
                    } label: {
                        CockpitDuotoneIcon(glyph: .copy, size: 16, color: .white)
                            .frame(width: 40, height: 40)
                            .contentShape(Rectangle())
                    }
                    .accessibilityLabel(uiText("Copy image", "Copiar imagen"))

                    Button(action: onClose) {
                        CockpitDuotoneIcon(glyph: .close, size: 17, color: .white)
                            .frame(width: 40, height: 40)
                            .contentShape(Rectangle())
                    }
                    .accessibilityLabel(uiText("Close image", "Cerrar imagen"))
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 6)
                .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 18, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 18, style: .continuous).stroke(Color.white.opacity(0.20), lineWidth: 1))
                .padding(.horizontal, 12)
                .padding(.top, 10)
                .transition(.opacity.combined(with: .move(edge: .top)))
            }

            if let msg = statusBanner {
                VStack {
                    Spacer()
                    Text(msg)
                        .font(.footnote.weight(.semibold))
                        .foregroundColor(.white)
                        .padding(.horizontal, 14)
                        .padding(.vertical, 9)
                        .background(.ultraThinMaterial, in: Capsule())
                        .overlay(Capsule().stroke(Color.white.opacity(0.22), lineWidth: 1))
                        .padding(.bottom, 34)
                }
                .transition(.opacity)
            }
        }
        .sheet(item: $sharePayload) { payload in
            ShareSheetView(items: payload.items)
        }
    }

    private func flashStatus(_ text: String) {
        withAnimation(.easeInOut(duration: 0.18)) { statusBanner = text }
        DispatchQueue.main.asyncAfter(deadline: .now() + 2.2) {
            if statusBanner == text {
                withAnimation(.easeInOut(duration: 0.2)) { statusBanner = nil }
            }
        }
    }
}

/// Liquid Glass online document cards (Google Docs/Sheets/Slides/Drive, Figma, Notion, etc.).
struct OnlineDocumentCardsList: View {
    let docs: [OnlineDocLink]
    let onOpen: (URL) -> Void
    let onShare: (String) -> Void
    let onCopy: (String) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            ForEach(docs) { doc in
                let badgeColor: Color = (CockpitTheme.monochromeAccent || doc.useInkBadge)
                    ? CockpitTheme.ink
                    : Color(hex: doc.badgeHex)
                HStack(spacing: 10) {
                    Text(doc.badge)
                        .font(.system(size: 10, weight: .bold, design: .rounded))
                        .foregroundColor(badgeColor)
                        .frame(width: 38, height: 32)
                        .background(badgeColor.opacity(CockpitTheme.isDark ? 0.18 : 0.12))
                        .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).stroke(badgeColor.opacity(0.40), lineWidth: 1))
                        .clipShape(RoundedRectangle(cornerRadius: 9, style: .continuous))

                    VStack(alignment: .leading, spacing: 2) {
                        Text(doc.label)
                            .font(.footnote.weight(.semibold))
                            .foregroundColor(CockpitTheme.ink)
                            .lineLimit(1)
                        Text("\(doc.service) · \(doc.host)")
                            .font(.caption2)
                            .foregroundColor(CockpitTheme.muted)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 4)

                    Button { onShare(doc.url) } label: {
                        CockpitDuotoneIcon(glyph: .share, size: 15, color: CockpitTheme.muted)
                            .frame(width: 36, height: 36)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(uiText("Share link", "Compartir enlace"))

                    CockpitDuotoneIcon(glyph: .externalLink, size: 15, color: CockpitTheme.ink)
                        .frame(width: 28, height: 36)
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 8)
                .background {
                    let shape = RoundedRectangle(cornerRadius: 14, style: .continuous)
                    if CockpitTheme.glassEnabled {
                        ZStack {
                            shape.fill(.ultraThinMaterial)
                            shape.fill(CockpitTheme.card.opacity(CockpitTheme.isDark ? 0.70 : 0.80))
                        }
                    } else {
                        shape.fill(CockpitTheme.card)
                    }
                }
                .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).stroke(CockpitTheme.border, lineWidth: 1))
                .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
                .contentShape(Rectangle())
                .onTapGesture {
                    if let url = URL(string: doc.url) { onOpen(url) }
                }
                .contextMenu {
                    Button {
                        if let url = URL(string: doc.url) { onOpen(url) }
                    } label: {
                        Label(uiText("Open live document", "Abrir documento en vivo"), systemImage: "safari")
                    }
                    Button { onShare(doc.url) } label: {
                        Label(uiText("Share link", "Compartir enlace"), systemImage: "square.and.arrow.up")
                    }
                    Button { onCopy(doc.url) } label: {
                        Label(uiText("Copy link", "Copiar enlace"), systemImage: "doc.on.doc")
                    }
                }
            }
        }
    }
}

/// Authenticated PC file viewer (`/v1/file?path=...`): inline preview for text/markdown/code,
/// native iOS share/Quick Look/Files export for PDF, DOCX, XLSX, PPTX, etc.
struct RemoteFileViewerSheet: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.dismiss) private var dismiss
    let target: RemoteFileTarget

    @State private var loading = true
    @State private var errorMsg: String?
    @State private var textPreview: String?
    @State private var fileBytes: Data?
    @State private var stagedFileUrl: URL?
    @State private var sharePayload: SharePayload?

    private static let textExts: Set<String> = [
        "md", "markdown", "txt", "json", "csv", "yaml", "yml", "toml", "log",
        "rs", "kt", "swift", "ts", "tsx", "js", "jsx", "py", "go", "c", "cpp", "h",
        "sh", "ps1", "sql", "css", "html", "htm", "xml"
    ]

    var body: some View {
        NavigationStack {
            ZStack {
                CockpitTheme.bg.ignoresSafeArea()
                if loading {
                    VStack(spacing: 12) {
                        CockpitOrbitalSpinner(size: 24, color: CockpitTheme.accent)
                        Text(uiText("Loading from your PC…", "Cargando desde tu PC…"))
                            .font(.footnote)
                            .foregroundColor(CockpitTheme.muted)
                    }
                } else if let err = errorMsg {
                    VStack(spacing: 10) {
                        CockpitDuotoneIcon(glyph: .fileText, size: 32, color: CockpitTheme.muted)
                        Text(err)
                            .font(.subheadline)
                            .foregroundColor(CockpitTheme.muted)
                            .multilineTextAlignment(.center)
                            .padding(.horizontal, 24)
                    }
                } else if let text = textPreview {
                    VStack(spacing: 10) {
                        HStack(spacing: 8) {
                            Button {
                                UIPasteboard.general.string = text
                                store.showToast(uiText("Copied", "Copiado"))
                            } label: {
                                HStack(spacing: 6) {
                                    CockpitDuotoneIcon(glyph: .copy, size: 14, color: CockpitTheme.ink)
                                    Text(uiText("Copy", "Copiar")).font(.footnote.weight(.semibold))
                                }
                                .foregroundColor(CockpitTheme.ink)
                                .frame(maxWidth: .infinity, minHeight: 40)
                                .background(CockpitTheme.elevated)
                                .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).stroke(CockpitTheme.border, lineWidth: 1))
                                .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                            }
                            if let fileUrl = stagedFileUrl {
                                Button {
                                    sharePayload = SharePayload(items: [fileUrl])
                                } label: {
                                    HStack(spacing: 6) {
                                        CockpitDuotoneIcon(glyph: .share, size: 14, color: CockpitTheme.primaryFg)
                                        Text(uiText("Share / Save", "Compartir / Guardar")).font(.footnote.weight(.semibold))
                                    }
                                    .foregroundColor(CockpitTheme.primaryFg)
                                    .frame(maxWidth: .infinity, minHeight: 40)
                                    .background(CockpitTheme.primaryBg)
                                    .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                                }
                            }
                        }
                        .padding(.horizontal, 14)

                        ScrollView {
                            Text(text)
                                .font(.system(.caption, design: .monospaced))
                                .foregroundColor(CockpitTheme.ink)
                                .textSelection(.enabled)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .padding(12)
                                .background(CockpitTheme.codeBg)
                                .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).stroke(CockpitTheme.border, lineWidth: 1))
                                .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                                .padding(.horizontal, 14)
                                .padding(.bottom, 16)
                        }
                    }
                    .padding(.top, 10)
                } else if let fileUrl = stagedFileUrl {
                    VStack(spacing: 14) {
                        CockpitDuotoneIcon(glyph: .fileText, size: 42, color: CockpitTheme.accent)
                        Text(target.name)
                            .font(.headline.weight(.bold))
                            .foregroundColor(CockpitTheme.ink)
                            .multilineTextAlignment(.center)
                        if let bytes = fileBytes {
                            Text(PairingHelpers.formatFileSize(Int64(bytes.count)))
                                .font(.caption)
                                .foregroundColor(CockpitTheme.muted)
                        }
                        Button {
                            sharePayload = SharePayload(items: [fileUrl])
                        } label: {
                            HStack(spacing: 8) {
                                CockpitDuotoneIcon(glyph: .share, size: 16, color: CockpitTheme.primaryFg)
                                Text(uiText("Open / Save to Files / Share", "Abrir / Guardar en Archivos / Compartir"))
                                    .font(.subheadline.weight(.bold))
                            }
                            .foregroundColor(CockpitTheme.primaryFg)
                            .padding(.horizontal, 18)
                            .frame(minHeight: 46)
                            .background(CockpitTheme.primaryBg)
                            .clipShape(Capsule())
                        }
                    }
                    .padding(24)
                }
            }
            .navigationTitle(target.name)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button(uiText("Done", "Listo")) { dismiss() }
                        .foregroundColor(CockpitTheme.accent)
                }
            }
        }
        .sheet(item: $sharePayload) { payload in
            ShareSheetView(items: payload.items)
        }
        .task(id: target.path) {
            await loadFile()
        }
    }

    private func loadFile() async {
        guard let node = store.node else {
            loading = false
            errorMsg = uiText("Connect to your PC to view this file.", "Conecta tu PC para ver este archivo.")
            return
        }
        guard let result = await store.transport.fetchRemoteFile(target: node, rawPath: target.path) else {
            loading = false
            errorMsg = uiText("File unavailable or outside allowed workspace.", "Archivo no disponible o fuera del workspace.")
            return
        }
        fileBytes = result.data
        let safeName = target.name
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "\\", with: "_")
        let tmpDir = FileManager.default.temporaryDirectory.appendingPathComponent("cockpit_files", isDirectory: true)
        try? FileManager.default.createDirectory(at: tmpDir, withIntermediateDirectories: true)
        let tmpUrl = tmpDir.appendingPathComponent(safeName.isEmpty ? "document" : safeName)
        try? result.data.write(to: tmpUrl, options: .atomic)
        stagedFileUrl = tmpUrl

        let ext = (target.name as NSString).pathExtension.lowercased()
        let ct = result.contentType.lowercased()
        if (ct.hasPrefix("text/") || ct.contains("json") || ct.contains("xml") || Self.textExts.contains(ext)),
           result.data.count <= 512 * 1024,
           let str = String(data: result.data, encoding: .utf8) {
            textPreview = str
        }
        loading = false
    }
}
