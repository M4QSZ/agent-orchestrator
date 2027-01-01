import Foundation
import SwiftUI
import UIKit
import AVFoundation
import UserNotifications

struct MobileDiffFile: Identifiable, Hashable {
    let id: String
    let path: String
    let section: String
    let statusCode: String
    let additions: Int
    let deletions: Int
}

struct MobileDiffHunk: Identifiable, Hashable {
    let id: String
    let file: String
    let header: String
    let bodyLines: [String]
}

struct MobileDiffSnapshot {
    let branch: String
    let baseBranch: String
    let totalAdditions: Int
    let totalDeletions: Int
    let files: [MobileDiffFile]
    let hunks: [MobileDiffHunk]
}

/// Estado reactivo aislado del borrador del compositor para que escribir en `TextField`
/// no emita `CockpitStore.objectWillChange` ni re-evalúe todo `ChatView` / `ContentView`.
@MainActor
final class ComposerDraftState: ObservableObject {
    @Published var text: String = "" {
        didSet {
            guard oldValue != text else { return }
            onTextChanged?(oldValue, text)
        }
    }
    var onTextChanged: ((String, String) -> Void)?
}

/// Estado central `@MainActor` de Cockpit Mobile iOS: coordina emparejamiento, polling 2.5 s,
/// cola offline en Keychain, conmutación Wi-Fi ↔ 4G, 23 temas, Sesión Cockpit, Modo Sencillo/Pro
/// e IA local multi-conversación en el teléfono, en paridad 1:1 con Android.
@MainActor
final class CockpitStore: ObservableObject {
    private static let localChatsKey = "local_ai_chats"
    private static let forceRelayKey = "force_relay_urls"

    let store = PrivateStore()
    let transport = CockpitTransport()

    @Published var savedNodes: [Node] = []
    @Published var node: Node? {
        didSet {
            if oldValue != node {
                previousProgress = nil
                stateEtag = nil
                helloDoneForNodeUrl = nil
                lastPendingCheckAt = .distantPast
                lastKnownPendingCount = nil
                consecutiveNotModified = 0
                consecutivePollFailures = 0
            }
            bindDraft()
        }
    }
    @Published var snapshot = ParsedSnapshot()
    @Published var selectedThreadId: String? { didSet { bindDraft() } }
    @Published var selectedProjectFilter: String?

    @Published var isConnected = false
    @Published var isTrustedDevice: Bool?
    @Published var activeTransportTag = ""
    @Published var activeEndpoint = ""
    @Published var statusBanner: String?

    @Published var proMode = false
    @Published var activeSpaceKey: String = "chat"
    @Published var activeSpaceId: Int?
    @Published var wallpaperImage: UIImage?
    @Published var wallpaperMediaURL: URL?
    @Published var wallpaperKind: WallpaperMediaKind = .image
    @Published var pendingAttachments: [PendingAttachment] = []
    @Published var localAiMode = false {
        didSet {
            bindDraft()
            if localAiMode {
                stopPolling()
            } else if node != nil {
                startPolling()
            }
        }
    }
    @Published var localChats: [LocalAiChat] = []
    @Published var activeLocalChatId: String? { didSet { bindDraft() } }
    @Published var localTurns: [LocalAiTurn] = []

    // Apariencia (23 paletas + monocromo + vidrio líquido + sync Desktop)
    @Published var themeId: String = "suite-cockpit"
    @Published var monochromeAccent: Bool = false
    @Published var glassEnabled: Bool = true
    @Published var glassOpacityPct: Int = 55
    @Published var themeSyncWithDesktop: Bool = true
    @Published var uiLanguage = MobileLanguage.current {
        didSet {
            MobileLanguage.current = uiLanguage
            refreshCloudEmail()
            if !isScanningLan { discoveryHint = nil }
        }
    }
    @Published var themeRevision: Int = 0
    @Published var isDarkTheme: Bool = true

    // Sesión Cockpit (Supabase opcional)
    @Published var cloudEmail: String?

    // Actualizaciones OTA (GitHub Releases)
    @Published var availableUpdate: AppUpdateRelease?
    @Published var isCheckingUpdate: Bool = false

    @Published var selectedModelId: String?
    @Published var selectedModelLabel: String?
    @Published var selectedEffort = "auto"
    @Published var selectedProfile = "SafeReadOnly"
    private var lastSyncedThreadConfigKey: String = ""
    private var suppressRemoteConfigUntil: Date = .distantPast

    struct Draft: Codable, Identifiable {
        let server: String?
        let thread: String
        let project: String?
        let text: String
        var id: String { (server ?? "local") + "|" + thread }
    }

    private static let draftsKey = "unsent_chat_drafts_v1"
    private(set) var drafts: [Draft] = []
    private var restoringDraft = false
    private var draftWrite: Task<Void, Never>?
    private var consecutivePollFailures = 0
    private var consecutiveNotModified = 0
    private var lastKnownPendingCount: Int?
    let composerDraft = ComposerDraftState()
    var composerText: String {
        get { composerDraft.text }
        set { composerDraft.text = newValue }
    }

    private func handleComposerTextChanged(oldValue: String, newValue: String) {
        guard !restoringDraft, oldValue != newValue, let owner = draftOwner else { return }
        drafts.removeAll { $0.id == owner.id }
        if !newValue.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            drafts.insert(owner, at: 0)
        }
        persistDrafts(immediate: newValue.isEmpty)
    }

    private var draftOwner: Draft? {
        guard localAiMode || node != nil else { return nil }
        let id = (localAiMode ? activeLocalChatId : selectedThreadId) ?? "new"
        return Draft(server: localAiMode ? nil : node?.url, thread: id,
                     project: localAiMode ? nil : selectedProjectFilter, text: composerText)
    }

    var visibleDrafts: [Draft] {
        drafts.filter { $0.server == nil || $0.server == node?.url }
    }

    private func bindDraft() {
        let id = draftOwner?.id
        let value = drafts.first { $0.id == id }?.text ?? ""
        guard value != composerText else { return }
        restoringDraft = true
        composerText = value
        restoringDraft = false
    }

    private func persistDrafts(immediate: Bool) {
        draftWrite?.cancel()
        if immediate { flushDrafts(); return }
        draftWrite = Task { [weak self] in
            do { try await Task.sleep(nanoseconds: 600_000_000) } catch { return }
            self?.flushDrafts()
        }
    }

    func flushDrafts() {
        draftWrite?.cancel()
        draftWrite = nil
        #if COCKPIT_MOBILE_QA && targetEnvironment(simulator)
        // Keep the connected fixture's drafts in this launch only.
        if ProcessInfo.processInfo.arguments.contains("-fixture-chat") { return }
        #endif
        if let data = try? JSONEncoder().encode(drafts), let raw = String(data: data, encoding: .utf8) {
            store.put(Self.draftsKey, value: raw)
        }
    }

    func resumeDraft(_ draft: Draft) {
        if draft.server == nil {
            selectLocalChat(draft.thread)
        } else if draft.server == node?.url {
            if draft.thread == "new" {
                drafts.removeAll { $0.id == draft.id }
                startNewChat(project: draft.project)
                composerText = draft.text
                flushDrafts()
            } else { selectThread(draft.thread, project: draft.project) }
        }
    }

    private func finishDraft(_ submitted: Draft?) {
        guard let submitted, drafts.contains(where: { $0.id == submitted.id && $0.text == submitted.text }) else { return }
        if draftOwner?.id == submitted.id && composerText == submitted.text { composerText = "" }
        else {
            objectWillChange.send()
            drafts.removeAll { $0.id == submitted.id }
            flushDrafts()
        }
    }
    @Published var isSending = false
    @Published var isScanningLan = false
    @Published var discoveredHosts: [DiscoveredHost] = []
    @Published var discoveryHint: String?

    // Hojas y alertas activas
    @Published var showDrawer = false
    @Published var showRightPanel = false
    @Published var showNodesSheet = false
    @Published var showLinkPcsSheet = false
    @Published var showAiControlsSheet = false
    @Published var showLocalAiControlSheet = false
    @Published var showThemePickerSheet = false
    @Published var showCloudAccountSheet = false
    @Published var showUsageSheet = false
    @Published var showPerformanceSheet = false
    @Published var showModifiedFilesSheet = false
    @Published var showManualPairingSheet = false
    @Published var manualPrefillUrl = ""
    @Published var manualPrefillHost = ""
    @Published var showQrScanner = false
    @Published var pendingQrPayload: PairingPayload?
    @Published var pendingDeviceRequest: DeviceRequest?
    @Published var showLocalAiKeySheet = false
    @Published var localAiKeyOpenAfterSave = true
    @Published var showLiveVoiceSettingsSheet = false
    @Published var liveVoiceAutoStartAfterSave = false
    @Published var liveDiff: MobileDiffSnapshot?
    @Published var isLoadingDiff = false
    @Published var toastMessage: String?
    private var toastExpiry: Task<Void, Never>?
    @Published var errorAlert: (title: String, message: String)? {
        didSet { if errorAlert != nil { IncidentReports.shared.record(.ui) } }
    }

    private var shownDeviceReqId: String?
    private var previousProgress: ChatProgress?
    private var prevRunningByThread: [String: Bool] = [:]
    private var prevAttnByThread: [String: String] = [:]
    private var prevProgressNodeUrl: String?
    private var isAppActive: Bool = true
    private var bgTaskId: UIBackgroundTaskIdentifier = .invalid
    private var pushRegisteredFor: String?
    private var pollingTask: Task<Void, Never>?
    private var isRefreshing = false
    private var isFlushingOutbox = false
    private var pendingOutboxFlush = false
    private var lastSentAt: Date = .distantPast
    private var lastPollStateChanged = false
    private var lastPollUsedLongPoll = false
    private var stateEtag: String?
    private var helloDoneForNodeUrl: String?
    private var lastPendingCheckAt: Date = .distantPast

    init() {
        proMode = store.get("mobile_pro_mode") == "1"
        activeSpaceKey = store.get("mobile_space_mode") ?? (proMode ? "code" : "chat")
        let restoredWp = Self.loadSavedWallpaperMedia()
        wallpaperKind = restoredWp.kind
        wallpaperMediaURL = restoredWp.url
        wallpaperImage = restoredWp.preview
        composerDraft.onTextChanged = { [weak self] oldValue, newValue in
            self?.handleComposerTextChanged(oldValue: oldValue, newValue: newValue)
        }
        themeSyncWithDesktop = store.get("mobile_theme_sync") != "0"
        let savedTheme = store.get("mobile_theme_id") ?? "suite-cockpit"
        let savedMono = store.get("mobile_theme_mono") == "1"
        let savedGlass = store.get("mobile_theme_glass") != "0"
        let savedGlassPct = Int(store.get("mobile_theme_glass_pct") ?? "") ?? 55
        CockpitTheme.apply(id: savedTheme, mono: savedMono, glass: savedGlass, opacityPct: savedGlassPct)
        themeId = CockpitTheme.currentId
        monochromeAccent = CockpitTheme.monochromeAccent
        glassEnabled = CockpitTheme.glassEnabled
        glassOpacityPct = CockpitTheme.glassOpacityPct
        Task { [weak self] in
            try? await Task.sleep(nanoseconds: 1_800_000_000)
            await self?.checkForUpdates(manual: false)
        }
        isDarkTheme = CockpitTheme.isDark

        if let rawForce = store.get(Self.forceRelayKey),
           let data = rawForce.data(using: .utf8),
           let arr = try? JSONDecoder().decode([String].self, from: data) {
            transport.forceRelayNodeUrls = Set(arr)
        }

        localChats = loadLocalChats()
        refreshCloudEmail()

        if let raw = store.get(Self.draftsKey) {
            drafts = (try? JSONDecoder().decode([Draft].self, from: Data(raw.utf8))) ?? []
        }
        savedNodes = store.loadNodes()
        if let last = savedNodes.last {
            node = last
            if let previous = store.get("last_thread:\(last.url)"),
               let saved = drafts.first(where: { $0.server == last.url && $0.thread == previous }) {
                selectedThreadId = previous
                selectedProjectFilter = saved.project
            }
            transport.resetForNode(last)
            activeTransportTag = transport.activeTransportTag
            activeEndpoint = transport.activeEndpoint
        }
        bindDraft()
    }

    var isPendingNewThread: Bool {
        guard let sel = selectedThreadId else { return false }
        return !snapshot.threads.contains(where: { $0.id == sel })
    }

    var activeThread: ChatThread? {
        if isPendingNewThread { return nil }
        if let sel = selectedThreadId, let found = snapshot.threads.first(where: { $0.id == sel }) {
            return found
        }
        if let n = node, let saved = store.get("last_thread:\(n.url)"),
           let found = snapshot.threads.first(where: { $0.id == saved }) {
            return found
        }
        if let found = snapshot.threads.first(where: { $0.id == snapshot.activeThreadId }) {
            return found
        }
        return snapshot.threads.first
    }

    var isRunning: Bool { activeThread?.running == true }
    var isUsingRelay: Bool { activeEndpoint.hasPrefix("https://") }

    var transportHostName: String {
        let snapHost = snapshot.host.replacingOccurrences(of: "Cockpit · ", with: "").trimmingCharacters(in: .whitespaces)
        if !snapHost.isEmpty { return snapHost }
        if let n = node { return n.displayHost }
        return uiText("My PC", "Mi PC")
    }

    var currentLocalChatTitle: String {
        if let id = activeLocalChatId,
           let found = localChats.first(where: { $0.id == id }),
           !found.title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return found.title
        }
        return uiText("New local chat", "Nuevo chat local")
    }

    var headerTitle: String {
        if localAiMode { return currentLocalChatTitle }
        if node == nil { return "Cockpit" }
        if isPendingNewThread { return uiText("New chat", "Nuevo chat") }
        guard let thread = activeThread else { return "Cockpit" }
        let title = PairingHelpers.cleanThreadTitle(thread.title, turns: thread.turns)
        return title.isEmpty ? "Cockpit" : title
    }

    var headerStatusLine: String? {
        if localAiMode { return statusBanner ?? uiText("Local AI · no PC", "IA local · sin PC") }
        if let statusBanner, !statusBanner.isEmpty { return statusBanner }
        guard let t = activeThread else { return nil }
        var parts: [String] = []
        if proMode && !t.project.isEmpty { parts.append(t.project) }
        if t.running { parts.append(uiText("Working…", "Trabajando…")) }
        if t.queued > 0 { parts.append(uiText("\(t.queued) queued", "\(t.queued) en fila")) }
        if proMode && !snapshot.resources.isEmpty { parts.append(snapshot.resources) }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    var localAiProviderLabel: String {
        let k = store.get("phone_ai_key") ?? ""
        if k.hasPrefix("sk-or-") { return "OpenRouter" }
        if k.hasPrefix("xai-") { return "Grok" }
        return "Gemini"
    }

    var activeThreadModifiedFiles: [ModifiedFileInfo] {
        guard let turns = activeThread?.turns else { return [] }
        var byPath: [String: ModifiedFileInfo] = [:]
        var ordered: [ModifiedFileInfo] = []
        for turn in turns {
            for f in turn.modifiedFiles where byPath[f.path] == nil {
                byPath[f.path] = f
                ordered.append(f)
            }
        }
        return ordered
    }

    var simplePaceIndex: Int {
        switch selectedEffort {
        case "low": return 0
        case "high", "xhigh", "max": return 2
        default: return 1
        }
    }

    /// Etiqueta principal del chip IA en el compositor (1:1 con `CockpitActivity.updateAiPillUi`).
    func aiPillLabel(landscape: Bool) -> String {
        if localAiMode { return localAiProviderLabel }
        let isAuto = selectedModelId == nil || selectedModelId?.isEmpty == true
        let activeHint = activeThread?.model ?? ""
        let shortHint = PairingHelpers.shortModelDisplayName(activeHint)
        let fullModel = (selectedModelLabel ?? selectedModelId ?? "").isEmpty ? activeHint : (selectedModelLabel ?? selectedModelId ?? "")
        if landscape {
            if isAuto {
                return activeHint.isEmpty ? uiText("Automatic", "Automático") : "Auto · \(activeHint)"
            }
            return fullModel.isEmpty ? uiText("Automatic", "Automático") : fullModel
        } else {
            if isAuto {
                return shortHint.isEmpty ? "Auto" : shortHint
            }
            let s = PairingHelpers.shortModelDisplayName(selectedModelLabel ?? selectedModelId ?? "")
            return s.isEmpty ? "Auto" : s
        }
    }

    /// Sufijo ritmo/esfuerzo (+ permisos solo en horizontal) sin duplicar "Auto".
    func aiPillMeta(landscape: Bool) -> String {
        if localAiMode { return "· Local" }
        let labelText = aiPillLabel(landscape: landscape)
        let paceTag: String
        if proMode {
            switch selectedEffort {
            case "low": paceTag = uiText("Low", "Bajo")
            case "medium": paceTag = "Med"
            case "high": paceTag = uiText("High", "Alto")
            case "xhigh": paceTag = "XHigh"
            case "max": paceTag = uiText("Max", "Máx")
            default:
                let alreadyAuto = labelText.caseInsensitiveCompare("Auto") == .orderedSame || labelText.hasPrefix("Auto ·")
                paceTag = alreadyAuto ? "" : "Auto"
            }
        } else {
            if selectedEffort == "xhigh" {
                paceTag = "XHigh"
            } else {
                switch simplePaceIndex {
                case 0: paceTag = uiText("Fast", "Rápido")
                case 2: paceTag = uiText("Deep", "Profundo")
                default: paceTag = landscape ? uiText("Balanced", "Equilibrado") : uiText("Bal.", "Equil.")
                }
            }
        }
        let permTag: String
        if landscape {
            switch selectedProfile {
            case "AcceptEdits": permTag = uiText("Edit", "Editar")
            case "FullAutoBypass": permTag = "Full Auto"
            default: permTag = uiText("Read", "Lectura")
            }
        } else {
            permTag = ""
        }
        let parts = [paceTag, permTag].filter { !$0.isEmpty }
        return parts.isEmpty ? "" : "· \(parts.joined(separator: " · "))"
    }

    // MARK: - Apariencia (23 temas)

    func applyTheme(id: String, mono: Bool, persistManual: Bool, glass: Bool = CockpitTheme.glassEnabled, opacityPct: Int = CockpitTheme.glassOpacityPct) {
        let spec = CockpitTheme.findById(id)
        let clampedPct = opacityPct <= 0 ? 55 : max(20, min(95, opacityPct))
        store.put("mobile_theme_id", value: spec.id)
        store.put("mobile_theme_mono", value: mono ? "1" : "0")
        store.put("mobile_theme_glass", value: glass ? "1" : "0")
        store.put("mobile_theme_glass_pct", value: "\(clampedPct)")
        if persistManual {
            themeSyncWithDesktop = false
            store.put("mobile_theme_sync", value: "0")
        }
        CockpitTheme.apply(id: spec.id, mono: mono, glass: glass, opacityPct: clampedPct)
        themeId = CockpitTheme.currentId
        monochromeAccent = CockpitTheme.monochromeAccent
        glassEnabled = CockpitTheme.glassEnabled
        glassOpacityPct = CockpitTheme.glassOpacityPct
        isDarkTheme = CockpitTheme.isDark
        themeRevision &+= 1
    }

    func toggleThemeSyncWithDesktop() {
        themeSyncWithDesktop.toggle()
        store.put("mobile_theme_sync", value: themeSyncWithDesktop ? "1" : "0")
        if themeSyncWithDesktop, let remote = snapshot.theme {
            applyTheme(id: remote.id, mono: remote.monochromeAccent, persistManual: false, glass: remote.glass, opacityPct: remote.glassOpacityPct)
        }
        showToast(themeSyncWithDesktop ? uiText("Syncing theme with your PC", "Sincronizando tema con tu PC") : uiText("Using a separate theme on this phone", "Tema independiente en el teléfono"))
    }

    // MARK: - Sesión Cockpit (Supabase)

    func cloudSupabaseConfig() -> (url: String, key: String)? {
        CockpitCloudClient.config(from: store)
    }

    func saveCloudSupabaseConfig(url: String, key: String) {
        store.put("cloud_sb_url", value: url)
        store.put("cloud_sb_key", value: key)
    }

    func refreshCloudEmail() {
        let em = (store.get("cloud_email") ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let tok = (store.get("cloud_access_token") ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let label = em == "Sesión Cockpit" ? uiText("Cockpit account", "Sesión Cockpit") : em
        cloudEmail = (!em.isEmpty && !tok.isEmpty) ? label : nil
    }

    func signOutCloud() {
        store.remove("cloud_access_token")
        store.remove("cloud_refresh_token")
        store.remove("cloud_email")
        store.remove("cloud_provider")
        store.remove("cloud_expires_at")
        cloudEmail = nil
        showToast(uiText("Signed out", "Sesión cerrada"))
    }

    func handleCloudCallbackUrl(_ url: URL) {
        guard url.scheme?.lowercased() == "cockpit",
              url.host?.lowercased() == "auth" else { return }
        let comps = URLComponents(url: url, resolvingAgainstBaseURL: false)
        let qItems = comps?.queryItems ?? []
        func qParam(_ name: String) -> String? {
            qItems.first(where: { $0.name == name })?.value
        }
        var fragMap: [String: String] = [:]
        if let frag = comps?.fragment {
            for part in frag.split(separator: "&") {
                let kv = part.split(separator: "=", maxSplits: 1)
                if kv.count == 2 {
                    let k = String(kv[0]).removingPercentEncoding ?? String(kv[0])
                    let v = String(kv[1]).removingPercentEncoding ?? String(kv[1])
                    fragMap[k] = v
                }
            }
        }
        if let err = qParam("error_description") ?? qParam("error") ?? fragMap["error_description"] ?? fragMap["error"], !err.isEmpty {
            errorAlert = (uiText("Sign-in canceled", "Inicio de sesión cancelado"), err)
            return
        }
        guard let cfg = cloudSupabaseConfig() else {
            showToast(uiText("Set up your Supabase project first.", "Configura tu proyecto Supabase primero."))
            return
        }
        let code = qParam("code")
        let implicitToken = qParam("access_token") ?? fragMap["access_token"]
        let implicitRefresh = qParam("refresh_token") ?? fragMap["refresh_token"] ?? ""
        let implicitExp = Int64(qParam("expires_in") ?? fragMap["expires_in"] ?? "3600") ?? 3600

        Task {
            do {
                let signedEmail: String
                if let code, !code.isEmpty {
                    let verifier = store.get("cloud_pkce_verifier") ?? ""
                    guard !verifier.isEmpty else {
                        throw CockpitCloudClient.CloudError.message(uiText("OAuth session expired. Try again.", "Sesión OAuth expirada; intenta de nuevo."))
                    }
                    store.remove("cloud_pkce_verifier")
                    let resp = try await CockpitCloudClient.exchangePkce(baseUrl: cfg.url, pubKey: cfg.key, code: code, verifier: verifier)
                    signedEmail = try CockpitCloudClient.persistAuthJSON(resp, fallbackProvider: "oauth", into: store)
                } else if let implicitToken, !implicitToken.isEmpty {
                    let userObj = try await CockpitCloudClient.fetchUser(baseUrl: cfg.url, pubKey: cfg.key, accessToken: implicitToken)
                    let email = (userObj["email"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? "Sesión Cockpit"
                    let prov = ((userObj["app_metadata"] as? [String: Any])?["provider"] as? String) ?? "oauth"
                    store.put("cloud_access_token", value: implicitToken)
                    if !implicitRefresh.isEmpty { store.put("cloud_refresh_token", value: implicitRefresh) }
                    store.put("cloud_email", value: email)
                    store.put("cloud_provider", value: prov)
                    store.put("cloud_expires_at", value: String(Int64(Date().timeIntervalSince1970) + implicitExp))
                    signedEmail = email
                } else {
                    throw CockpitCloudClient.CloudError.message(uiText("OAuth callback had no code or token.", "Callback OAuth sin código ni token."))
                }
                refreshCloudEmail()
                showToast(uiText("Signed in as \(signedEmail)", "Sesión iniciada: \(signedEmail)"))
                showCloudAccountSheet = true
            } catch {
                errorAlert = (uiText("Couldn’t sign in", "No se pudo iniciar sesión"), error.localizedDescription)
            }
        }
    }

    // MARK: - Polling y transporte (Wi-Fi / 4G)

    func isForceRelay(for target: Node) -> Bool {
        transport.forceRelayNodeUrls.contains(target.url)
    }

    func setForceRelay(_ force: Bool, for target: Node) {
        if force {
            transport.forceRelayNodeUrls.insert(target.url)
        } else {
            transport.forceRelayNodeUrls.remove(target.url)
        }
        if let data = try? JSONEncoder().encode(Array(transport.forceRelayNodeUrls)),
           let raw = String(data: data, encoding: .utf8) {
            store.put(Self.forceRelayKey, value: raw)
        }
        if node?.url == target.url {
            transport.resetForNode(target)
            activeTransportTag = transport.activeTransportTag
            activeEndpoint = transport.activeEndpoint
            Task { await refreshNow() }
        }
        showToast(force ? uiText("Using 4G Relay only", "Forzando 4G Relay") : uiText("Auto mode (Wi-Fi / 4G)", "Modo Auto (Wi-Fi / 4G)"))
    }

    func startPolling() {
        guard pollingTask == nil, !localAiMode else { return }
        #if COCKPIT_MOBILE_QA && targetEnvironment(simulator)
        if ProcessInfo.processInfo.arguments.contains("-fixture-chat") {
            loadChatFixture()
            return
        }
        #endif
        pollingTask = Task { [weak self] in
            while !Task.isCancelled, let self {
                if !self.localAiMode {
                    await self.refreshNow()
                }
                let hasRunning = self.snapshot.threads.contains(where: { $0.running })
                let recentlySent = Date().timeIntervalSince(self.lastSentAt) < 15.0
                let delayNs: UInt64
                if self.localAiMode {
                    delayNs = 10_000_000_000
                } else if self.consecutivePollFailures > 0 {
                    let shift = min(self.consecutivePollFailures - 1, 3)
                    let secs = min(UInt64(5) << shift, 30)
                    delayNs = secs * 1_000_000_000
                } else if !self.lastPollStateChanged && !self.lastPollUsedLongPoll {
                    if hasRunning || recentlySent {
                        delayNs = 1_800_000_000
                    } else if self.consecutiveNotModified >= 12 {
                        delayNs = 12_000_000_000
                    } else if self.consecutiveNotModified >= 6 {
                        delayNs = 8_000_000_000
                    } else {
                        delayNs = 5_000_000_000
                    }
                } else if self.lastPollStateChanged {
                    delayNs = (hasRunning || recentlySent) ? 120_000_000 : 250_000_000
                } else if hasRunning || recentlySent || self.consecutiveNotModified < 6 {
                    delayNs = 150_000_000
                } else {
                    delayNs = 2_000_000_000
                }
                try? await Task.sleep(nanoseconds: delayNs)
            }
        }
    }

    func stopPolling() {
        pollingTask?.cancel()
        pollingTask = nil
    }

    func handleBecomeActive() {
        isAppActive = true
        endBackgroundWatchTask()
        if let cur = activeThread {
            markThreadSeen(cur)
        }
        startPolling()
    }

    func handleEnterBackground() {
        isAppActive = false
        guard !localAiMode, node != nil, snapshot.threads.contains(where: \.running) else {
            stopPolling()
            return
        }
        // Keep watching active PC turns during iOS's background execution window so
        // the user immediately gets a local notification if the agent finishes after locking the screen.
        endBackgroundWatchTask()
        bgTaskId = UIApplication.shared.beginBackgroundTask(withName: "CockpitTurnWatch") { [weak self] in
            Task { @MainActor [weak self] in
                self?.stopPolling()
                self?.endBackgroundWatchTask()
            }
        }
        startPolling()
    }

    private func endBackgroundWatchTask() {
        if bgTaskId != .invalid {
            UIApplication.shared.endBackgroundTask(bgTaskId)
            bgTaskId = .invalid
        }
    }

    func toggleProMode() {
        proMode.toggle()
        store.put("mobile_pro_mode", value: proMode ? "1" : "0")
        showToast(proMode ? uiText("Developer mode enabled", "Modo Programador activado") : uiText("Simple mode enabled", "Modo Sencillo activado"))
    }

    var availableSpaces: [RemoteSpaceItem] {
        if !snapshot.spaces.isEmpty {
            return snapshot.spaces
        }
        return [
            RemoteSpaceItem(id: "preset-chat", spaceId: nil, name: "Chat", icon: ":personal", mode: "chat"),
            RemoteSpaceItem(id: "preset-work", spaceId: nil, name: uiText("Work", "Trabajo"), icon: ":work", mode: "work"),
            RemoteSpaceItem(id: "preset-code", spaceId: nil, name: uiText("Code", "Código"), icon: ":code", mode: "code"),
            RemoteSpaceItem(id: "preset-study", spaceId: nil, name: uiText("Study", "Estudio"), icon: ":study", mode: "study"),
        ]
    }

    func isSpaceActive(_ item: RemoteSpaceItem) -> Bool {
        let snapId = snapshot.activeSpaceId ?? activeSpaceId
        if let sid = item.spaceId, let activeId = snapId {
            return sid == activeId
        }
        return item.mode == activeSpaceKey
    }

    func switchSpace(_ item: RemoteSpaceItem) {
        activeSpaceId = item.spaceId
        activeSpaceKey = item.mode
        proMode = item.mode == "code"
        store.put("mobile_space_mode", value: activeSpaceKey)
        store.put("mobile_pro_mode", value: proMode ? "1" : "0")
        showDrawer = false
        showToast(item.name)
        guard !localAiMode, let target = node else { return }
        var body: [String: Any] = ["mode": item.mode]
        if let sid = item.spaceId {
            body["space_id"] = sid
        }
        Task {
            _ = try? await transport.callNode(target: target, path: "/v1/space", body: body)
        }
    }

    private static let wallpaperExtensions = ["mp4", "mov", "m4v", "gif", "jpg"]

    private static func wallpaperDir() -> URL? {
        FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
    }

    private static func wallpaperURL(ext: String = "jpg") -> URL? {
        wallpaperDir()?.appendingPathComponent("mobile_wallpaper.\(ext)")
    }

    private static func removeAllWallpaperFiles() {
        for ext in wallpaperExtensions {
            if let url = wallpaperURL(ext: ext) {
                try? FileManager.default.removeItem(at: url)
            }
        }
    }

    private static func generateVideoThumbnail(url: URL) -> UIImage? {
        let asset = AVURLAsset(url: url)
        let gen = AVAssetImageGenerator(asset: asset)
        gen.appliesPreferredTrackTransform = true
        gen.maximumSize = CGSize(width: 512, height: 512)
        guard let cg = try? gen.copyCGImage(at: .zero, actualTime: nil) else { return nil }
        return UIImage(cgImage: cg)
    }

    private static func loadSavedWallpaperMedia() -> (kind: WallpaperMediaKind, url: URL?, preview: UIImage?) {
        for ext in wallpaperExtensions {
            guard let url = wallpaperURL(ext: ext),
                  FileManager.default.fileExists(atPath: url.path) else { continue }
            switch ext {
            case "mp4", "mov", "m4v":
                return (.video, url, generateVideoThumbnail(url: url))
            case "gif":
                let preview = (try? Data(contentsOf: url)).flatMap { UIImage(data: $0) }
                return (.gif, url, preview)
            default:
                if let data = try? Data(contentsOf: url), let img = UIImage(data: data) {
                    return (.image, url, img)
                }
            }
        }
        return (.image, nil, nil)
    }

    private static func isGIFData(_ data: Data) -> Bool {
        data.starts(with: [0x47, 0x49, 0x46])
    }

    func saveWallpaper(data: Data) {
        if Self.isGIFData(data) {
            guard let preview = UIImage(data: data), let url = Self.wallpaperURL(ext: "gif") else {
                showToast(uiText("Couldn’t load GIF", "No se pudo cargar el GIF"))
                return
            }
            Self.removeAllWallpaperFiles()
            try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
            try? data.write(to: url, options: .atomic)
            wallpaperKind = .gif
            wallpaperMediaURL = url
            wallpaperImage = preview
            themeRevision &+= 1
            showToast(uiText("Background GIF updated", "GIF de fondo actualizado"))
            return
        }
        guard let img = UIImage(data: data) else {
            showToast(uiText("Couldn’t load image", "No se pudo cargar la imagen"))
            return
        }
        let maxSide: CGFloat = 1920
        let scale = min(1.0, maxSide / max(img.size.width, img.size.height))
        let finalImg: UIImage
        if scale < 1.0 {
            let newSize = CGSize(width: img.size.width * scale, height: img.size.height * scale)
            let renderer = UIGraphicsImageRenderer(size: newSize)
            finalImg = renderer.image { _ in img.draw(in: CGRect(origin: .zero, size: newSize)) }
        } else {
            finalImg = img
        }
        Self.removeAllWallpaperFiles()
        var savedURL: URL?
        if let url = Self.wallpaperURL(ext: "jpg"), let jpg = finalImg.jpegData(compressionQuality: 0.85) {
            try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
            try? jpg.write(to: url, options: .atomic)
            savedURL = url
        }
        wallpaperKind = .image
        wallpaperMediaURL = savedURL
        wallpaperImage = finalImg
        themeRevision &+= 1
        showToast(uiText("Background updated", "Fondo actualizado"))
    }

    func saveVideoWallpaper(from tempURL: URL) {
        defer { try? FileManager.default.removeItem(at: tempURL) }
        let rawExt = tempURL.pathExtension.lowercased()
        let ext = (rawExt == "mov" || rawExt == "m4v") ? rawExt : "mp4"
        guard let dest = Self.wallpaperURL(ext: ext) else {
            showToast(uiText("Couldn’t save video", "No se pudo guardar el video"))
            return
        }
        Self.removeAllWallpaperFiles()
        do {
            try FileManager.default.createDirectory(at: dest.deletingLastPathComponent(), withIntermediateDirectories: true)
            try FileManager.default.copyItem(at: tempURL, to: dest)
        } catch {
            showToast(uiText("Couldn’t save video", "No se pudo guardar el video"))
            return
        }
        wallpaperKind = .video
        wallpaperMediaURL = dest
        wallpaperImage = Self.generateVideoThumbnail(url: dest)
        themeRevision &+= 1
        showToast(uiText("Background video updated", "Video de fondo actualizado"))
    }

    func clearWallpaper() {
        Self.removeAllWallpaperFiles()
        wallpaperKind = .image
        wallpaperMediaURL = nil
        wallpaperImage = nil
        themeRevision &+= 1
        showToast(uiText("Background removed", "Fondo eliminado"))
    }

    func showToast(_ message: String) {
        toastExpiry?.cancel()
        toastMessage = message
        toastExpiry = Task { [weak self] in
            do { try await Task.sleep(nanoseconds: 20_000_000_000) }
            catch { return }
            self?.toastMessage = nil
        }
    }

    func startNewChat(project: String? = nil) {
        selectedThreadId = UUID().uuidString.lowercased()
        selectedProjectFilter = project
        localAiMode = false
        showDrawer = false
    }

    func selectThread(_ id: String, project: String? = nil) {
        selectedThreadId = id
        selectedProjectFilter = project
        localAiMode = false
        showDrawer = false
        if let n = node { store.put("last_thread:\(n.url)", value: id) }
        if let thread = snapshot.threads.first(where: { $0.id == id }) {
            markThreadSeen(thread)
        } else {
            clearNotification(for: id)
        }
        syncSelectedConfigFromActiveThread(force: true)
    }

    /// Adopta en el teléfono el modelo, esfuerzo y permisos activos del chat en la PC
    /// para que al cambiar de chat (o cambiar en la PC) ambos estén siempre sincronizados.
    func syncSelectedConfigFromActiveThread(force: Bool = false) {
        guard !localAiMode, let thread = activeThread else { return }
        let hasRemoteMeta = thread.modelId != nil || thread.modelAuto != nil
            || thread.effort != nil || thread.profile != nil
        guard hasRemoteMeta else { return }
        let configKey = "\(thread.id)|\(thread.modelAuto == true)|\(thread.modelId ?? "")|\(thread.modelLabel ?? "")|\(thread.effort ?? "")|\(thread.profile ?? "")"
        if !force {
            if configKey == lastSyncedThreadConfigKey { return }
            if Date() < suppressRemoteConfigUntil { return }
        }
        lastSyncedThreadConfigKey = configKey
        if thread.modelAuto == true {
            selectedModelId = nil
            selectedModelLabel = nil
        } else if let mid = thread.modelId, !mid.isEmpty {
            selectedModelId = mid
            selectedModelLabel = thread.modelLabel
                ?? snapshot.models.first(where: { $0.id == mid })?.label
                ?? (thread.model.isEmpty ? mid : thread.model)
        }
        if let eff = thread.effort, !eff.isEmpty {
            selectedEffort = eff
        }
        if let prof = thread.profile, !prof.isEmpty {
            selectedProfile = prof
        }
    }

    /// Actualiza localmente modelo/esfuerzo/permisos y los sincroniza de inmediato con el chat en la PC.
    func updateThreadConfig(
        modelId: String?? = nil,
        modelLabel: String?? = nil,
        effort: String? = nil,
        profile: String? = nil
    ) {
        if let modelId { selectedModelId = modelId }
        if let modelLabel { selectedModelLabel = modelLabel }
        if let effort { selectedEffort = effort }
        if let profile { selectedProfile = profile }
        suppressRemoteConfigUntil = Date().addingTimeInterval(2.5)
        guard !localAiMode, let target = node,
              let tid = activeThread?.id ?? selectedThreadId else { return }
        let effModel = selectedModelId ?? "auto"
        let effEffort = selectedEffort
        let effProfile = selectedProfile
        lastSyncedThreadConfigKey = "\(tid)|\(selectedModelId == nil)|\(selectedModelId ?? "")|\(selectedModelLabel ?? "")|\(effEffort)|\(effProfile)"
        stateEtag = nil
        Task {
            let body: [String: Any] = [
                "thread": tid,
                "model": effModel,
                "effort": effEffort,
                "profile": effProfile,
            ]
            _ = try? await transport.callNode(target: target, path: "/v1/thread/config", body: body)
        }
    }

    func switchNode(_ next: Node) {
        node = next
        localAiMode = false
        transport.resetForNode(next)
        activeTransportTag = transport.activeTransportTag
        activeEndpoint = transport.activeEndpoint
        shownDeviceReqId = nil
        selectedThreadId = nil
        isTrustedDevice = nil
        snapshot = ParsedSnapshot()
        isConnected = true
        statusBanner = nil
        Task { await refreshNow() }
    }

    func removeNode(_ target: Node) {
        guard let index = savedNodes.firstIndex(of: target) else { return }
        flushDrafts()
        savedNodes.remove(at: index)
        store.saveNodes(savedNodes)
        if node?.url == target.url {
            if let fallback = savedNodes.last {
                switchNode(fallback)
            } else {
                node = nil
                selectedThreadId = nil
                snapshot = ParsedSnapshot()
                isConnected = false
                activeEndpoint = ""
                statusBanner = nil
            }
        }
        showToast(uiText("Device removed", "Equipo eliminado"))
    }

    func scanLan() {
        isScanningLan = true
        discoveryHint = uiText("Looking for PCs running Cockpit on your Wi-Fi network…", "Buscando PCs con Cockpit en tu Wi-Fi…")
        discoveredHosts = []
        Task {
            let found = await LanDiscovery.scan()
            isScanningLan = false
            discoveredHosts = found
            discoveryHint = found.isEmpty
                ? uiText("No PCs found on Wi-Fi. Open Cockpit on your PC and check firewall ports 47823 and 47824.", "No se detectaron PCs en Wi-Fi. Abre Cockpit en tu PC y verifica el firewall (47823/47824).")
                : uiText("Devices found on your Wi-Fi network", "Equipos encontrados en tu Wi-Fi:")
        }
    }

    func openManualPairing(url: String = "", host: String = "") {
        manualPrefillUrl = url
        manualPrefillHost = host
        showManualPairingSheet = true
    }

    func pair(address: String, otp: String, expectedHost: String? = nil, relayUrl: String? = nil) async -> Result<Node, Error> {
        statusBanner = uiText("Pairing device…", "Emparejando equipo…")
        do {
            let connected = try await transport.pairNode(
                address: address,
                otp: otp,
                expectedHost: expectedHost,
                relayUrl: relayUrl,
                deviceLabel: UIDevice.current.name
            )
            savedNodes.removeAll { $0.url == connected.url }
            savedNodes.append(connected)
            store.saveNodes(savedNodes)
            switchNode(connected)
            statusBanner = nil
            return .success(connected)
        } catch {
            IncidentReports.shared.record(.pairing)
            statusBanner = CockpitTransport.friendlyPairError(error)
            return .failure(error)
        }
    }

    private func updateChatProgress(for target: Node) {
        guard !localAiMode else {
            previousProgress = nil
            prevRunningByThread = [:]
            prevAttnByThread = [:]
            return
        }
        if prevProgressNodeUrl != target.url {
            prevProgressNodeUrl = target.url
            prevRunningByThread = [:]
            prevAttnByThread = [:]
        }
        var nextRunning: [String: Bool] = [:]
        var nextAttn: [String: String] = [:]
        var anyRunning = false
        for t in snapshot.threads {
            nextRunning[t.id] = t.running
            if t.running { anyRunning = true }
            let attn = t.needsAttention ?? ""
            nextAttn[t.id] = attn
            let cleanTitle = PairingHelpers.cleanThreadTitle(t.title, turns: t.turns)
            let watchingThis = isAppActive && t.id == activeThread?.id
            let sig = threadCompletionSignature(t.turns)
            if watchingThis {
                if !t.running && !sig.isEmpty { markReplySeen(threadId: t.id, sig: sig) }
                if !attn.isEmpty { markAttnSeen(threadId: t.id, attn: attn) }
                clearNotification(for: t.id)
            } else if !attn.isEmpty && attn != (prevAttnByThread[t.id] ?? "") && !isAttnSeen(threadId: t.id, attn: attn) {
                markAttnSeen(threadId: t.id, attn: attn)
                postLocalNotification(
                    title: uiText("Attention · \(cleanTitle)", "Atención · \(cleanTitle)"),
                    body: attn,
                    threadId: t.id
                )
            } else if prevRunningByThread[t.id] == true && !t.running && !sig.isEmpty && !isReplySeen(threadId: t.id, sig: sig) {
                markReplySeen(threadId: t.id, sig: sig)
                let lastAi = t.turns.last(where: { !$0.isUser })
                let snippet: String = {
                    if let err = lastAi?.error, !err.isEmpty { return err }
                    if let text = lastAi?.text {
                        let line = text.components(separatedBy: .newlines)
                            .map { $0.trimmingCharacters(in: CharacterSet(charactersIn: "#-*> ` \t")) }
                            .first(where: { !$0.isEmpty })
                        if let line { return line }
                    }
                    return uiText("Your agent on PC has finished.", "Tu agente en la PC terminó.")
                }()
                postLocalNotification(
                    title: uiText("Chat complete · \(cleanTitle)", "Chat completado · \(cleanTitle)"),
                    body: snippet,
                    threadId: t.id
                )
            }
        }
        prevRunningByThread = nextRunning
        prevAttnByThread = nextAttn
        if !isAppActive && !anyRunning && bgTaskId != .invalid {
            stopPolling()
            endBackgroundWatchTask()
        }

        let thread = activeThread
        let current = ChatProgress(server: target.url, thread: thread?.id, running: thread?.running == true,
                                   queued: max(0, thread?.queued ?? 0), connected: isConnected)
        if !showDrawer, let text = current.announcement(since: previousProgress) {
            announceStatus(text)
        }
        previousProgress = current
    }

    func refreshNow() async {
        guard !Task.isCancelled, !localAiMode, let target = node, !isRefreshing else { return }
        isRefreshing = true
        defer { isRefreshing = false }
        if !store.loadOutbox(for: target.url).isEmpty && !isFlushingOutbox {
            Task { await self.flushOutboxNow() }
        }
        do {
            guard !Task.isCancelled, node == target else { return }
            if helloDoneForNodeUrl != target.url {
                if let hello = try? await transport.callNode(target: target, path: "/v1/hello") {
                    helloDoneForNodeUrl = target.url
                    if let trusted = hello["trusted"] as? Bool { isTrustedDevice = trusted }
                }
                guard !Task.isCancelled, node == target else { return }
            }
            let useLongPoll = stateEtag != nil && isConnected
            let statePath = useLongPoll ? "/v1/state?wait=8" : "/v1/state"
            let pollStart = Date()
            let stateRes = try await transport.callNodeConditional(
                target: target,
                path: statePath,
                ifNoneMatch: stateEtag
            )
            let pollElapsed = Date().timeIntervalSince(pollStart)
            guard !Task.isCancelled, node == target else { return }
            lastPollStateChanged = !stateRes.notModified
            lastPollUsedLongPoll = useLongPoll && (!stateRes.notModified || pollElapsed >= 1.5)

            var pendingReqs: Int? = nil
            if stateRes.notModified {
                consecutiveNotModified = min(consecutiveNotModified + 1, 30)
                pendingReqs = lastKnownPendingCount
            } else {
                consecutiveNotModified = 0
                stateEtag = stateRes.etag
                let rawState = stateRes.json
                if let trusted = rawState["trusted"] as? Bool {
                    isTrustedDevice = trusted
                    helloDoneForNodeUrl = target.url
                }
                if let count = rawState["pending_device_requests"] as? Int {
                    pendingReqs = count
                    lastKnownPendingCount = count
                }
                let parsed = await Task.detached(priority: .userInitiated) {
                    SnapshotParser.parse(rawState)
                }.value
                guard !Task.isCancelled, node == target else { return }
                if snapshot != parsed {
                    snapshot = parsed
                }
                if let ca = parsed.cloudAuth {
                    saveCloudSupabaseConfig(url: ca.supabaseUrl, key: ca.supabaseKey)
                }
                if themeSyncWithDesktop, let remoteTheme = parsed.theme {
                    if remoteTheme.id != themeId
                        || remoteTheme.monochromeAccent != monochromeAccent
                        || remoteTheme.glass != glassEnabled
                        || remoteTheme.glassOpacityPct != glassOpacityPct {
                        applyTheme(
                            id: remoteTheme.id,
                            mono: remoteTheme.monochromeAccent,
                            persistManual: false,
                            glass: remoteTheme.glass,
                            opacityPct: remoteTheme.glassOpacityPct
                        )
                    }
                }
                if !isPendingNewThread, let resolved = activeThread?.id {
                    let changedThread = selectedThreadId != resolved
                    selectedThreadId = resolved
                    store.put("last_thread:\(target.url)", value: resolved)
                    syncSelectedConfigFromActiveThread(force: changedThread)
                }
                updateChatProgress(for: target)
            }

            consecutivePollFailures = 0
            isConnected = true
            activeTransportTag = transport.activeTransportTag
            activeEndpoint = transport.activeEndpoint
            statusBanner = nil

            let shouldCheckPending: Bool
            if let count = pendingReqs {
                shouldCheckPending = count > 0
            } else {
                shouldCheckPending = Date().timeIntervalSince(lastPendingCheckAt) >= 30.0
            }
            if shouldCheckPending {
                lastPendingCheckAt = Date()
                if let rawPending = try? await transport.callNode(target: target, path: "/v1/device/pending"),
                   let req = SnapshotParser.parseDeviceRequest(rawPending),
                   shownDeviceReqId != req.id {
                    shownDeviceReqId = req.id
                    pendingDeviceRequest = req
                    postLocalNotification(
                        title: req.title,
                        body: req.body.isEmpty ? uiText("An agent on your PC needs confirmation.", "Un agente en tu PC espera confirmación.") : req.body
                    )
                }
            }
            if pushRegisteredFor != target.url {
                pushRegisteredFor = target.url
                requestNotificationPermissionIfNeeded()
                Task {
                    _ = try? await transport.callNode(
                        target: target,
                        path: "/v1/push/register",
                        body: ["platform": "ios"]
                    )
                }
            }
        } catch {
            // Suspending the app cancels polling without changing connectivity.
            guard node == target, !Task.isCancelled, !(error is CancellationError),
                  (error as? URLError)?.code != .cancelled else { return }
            consecutivePollFailures = min(consecutivePollFailures + 1, 6)
            isConnected = false
            updateChatProgress(for: target)
            statusBanner = CockpitTransport.shortNetError(error)
        }
    }

    /// Sends queued prompts immediately without blocking behind an active `/v1/state?wait=8` long-poll.
    func flushOutboxNow() async {
        if isFlushingOutbox {
            pendingOutboxFlush = true
            return
        }
        guard !localAiMode, let target = node else { return }
        isFlushingOutbox = true
        defer { isFlushingOutbox = false }
        var sentAny = false
        repeat {
            pendingOutboxFlush = false
            var sent = 0
            while sent < 8 {
                guard !Task.isCancelled, node == target else { return }
                let queue = store.loadOutbox(for: target.url)
                guard let next = queue.first else { break }
                do {
                    _ = try await transport.callNode(target: target, path: "/v1/prompt", body: next.toJSONObject())
                    var latest = store.loadOutbox(for: target.url)
                    latest.removeAll { $0.id == next.id }
                    store.saveOutbox(latest, for: target.url)
                    sent += 1
                    sentAny = true
                } catch {
                    guard node == target, !Task.isCancelled, !(error is CancellationError),
                          (error as? URLError)?.code != .cancelled else { return }
                    statusBanner = CockpitTransport.shortNetError(error)
                    return
                }
            }
        } while pendingOutboxFlush && node == target && !Task.isCancelled
        if sentAny && node == target {
            consecutivePollFailures = 0
            statusBanner = nil
            if !isRefreshing {
                await refreshNow()
            }
        }
    }

    func addPendingAttachment(name: String, data: Data) {
        guard !data.isEmpty else { return }
        if data.count > 8 * 1024 * 1024 {
            statusBanner = uiText("Max 8 MB per file.", "Máximo 8 MB por archivo.")
            return
        }
        guard pendingAttachments.count < 6 else {
            statusBanner = uiText("Max 6 attachments per message.", "Máximo 6 adjuntos por mensaje.")
            return
        }
        pendingAttachments.append(PendingAttachment(name: name, data: data))
    }

    func removePendingAttachment(_ id: UUID) {
        pendingAttachments.removeAll { $0.id == id }
    }

    func sendPrompt() {
        let text = composerText.trimmingCharacters(in: .whitespacesAndNewlines)
        let attachmentsToSend = pendingAttachments
        guard !text.isEmpty || !attachmentsToSend.isEmpty else { return }
        if localAiMode {
            guard !text.isEmpty else {
                statusBanner = uiText("File attachments require a connected PC.", "Adjuntar archivos requiere una PC conectada.")
                return
            }
            sendLocalAi(text)
            return
        }
        guard let target = node else { return }
        if text.utf8.count > 24_000 {
            statusBanner = uiText("The message is too long.", "El mensaje supera el tamaño permitido.")
            return
        }
        let submitted = draftOwner
        let thread = selectedThreadId ?? UUID().uuidString.lowercased()
        let promptText = text.isEmpty ? uiText("Attachment", "Adjunto") : text
        if !attachmentsToSend.isEmpty {
            pendingAttachments = []
            statusBanner = uiText("Uploading attachments…", "Subiendo adjuntos…")
            let proj = selectedProjectFilter
            let mod = selectedModelId
            let eff = selectedEffort == "auto" ? nil : selectedEffort
            let prof = selectedProfile == "SafeReadOnly" ? nil : selectedProfile
            Task {
                var uploadedPaths: [String] = []
                do {
                    for att in attachmentsToSend {
                        let obj = try await transport.callNode(
                            target: target,
                            path: "/v1/upload",
                            body: ["name": att.name, "data_b64": att.data.base64EncodedString()]
                        )
                        if let saved = obj["path"] as? String, !saved.isEmpty {
                            uploadedPaths.append(saved)
                        } else {
                            throw URLError(.cannotParseResponse)
                        }
                    }
                } catch {
                    self.pendingAttachments.insert(contentsOf: attachmentsToSend, at: 0)
                    self.statusBanner = uiText("Upload failed: ", "Error al subir adjunto: ") + CockpitTransport.shortNetError(error)
                    return
                }
                let item = OutboxPrompt(
                    id: UUID().uuidString.lowercased(),
                    thread: thread,
                    text: promptText,
                    project: proj,
                    model: mod,
                    effort: eff,
                    profile: prof,
                    attachments: uploadedPaths
                )
                var queue = self.store.loadOutbox(for: target.url)
                queue.append(item)
                self.store.saveOutbox(queue, for: target.url)
                self.finishDraft(submitted)
                self.selectedThreadId = thread
                self.lastSentAt = Date()
                self.statusBanner = uiText("Sending message…", "Enviando mensaje…")
                await self.flushOutboxNow()
            }
            return
        }
        let item = OutboxPrompt(
            id: UUID().uuidString.lowercased(),
            thread: thread,
            text: promptText,
            project: selectedProjectFilter,
            model: selectedModelId,
            effort: selectedEffort == "auto" ? nil : selectedEffort,
            profile: selectedProfile == "SafeReadOnly" ? nil : selectedProfile
        )
        var queue = store.loadOutbox(for: target.url)
        queue.append(item)
        store.saveOutbox(queue, for: target.url)
        guard store.loadOutbox(for: target.url).contains(where: { $0.id == item.id }) else {
            statusBanner = uiText("Couldn’t save the message.", "No se pudo guardar el mensaje.")
            return
        }
        finishDraft(submitted)
        selectedThreadId = thread
        lastSentAt = Date()
        statusBanner = uiText("Sending message…", "Enviando mensaje…")
        Task { await self.flushOutboxNow() }
    }

    /// Envía un prompt invocado por Voz en Vivo (`dispatch_to_cockpit`), respetando el modelo/esfuerzo/perfil
    /// seleccionado por el usuario (o IA local si está activo ese modo).
    func dispatchFromLiveVoice(prompt: String, modelOverride: String?, newChat: Bool) -> [String: Any] {
        let clean = prompt.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !clean.isEmpty else { return ["ok": false, "error": "Empty prompt"] }
        if localAiMode {
            if newChat { startNewLocalChat() }
            sendLocalAi(clean)
            return ["ok": true, "target": "local_ai"]
        }
        guard let target = node else {
            return ["ok": false, "error": "No hay PC conectada ni modo IA local activo."]
        }
        let thread: String
        if newChat {
            thread = UUID().uuidString.lowercased()
            selectedThreadId = thread
        } else if let sel = selectedThreadId {
            thread = sel
        } else {
            thread = UUID().uuidString.lowercased()
            selectedThreadId = thread
        }
        let effectiveModel = modelOverride ?? selectedModelId
        let item = OutboxPrompt(
            id: UUID().uuidString.lowercased(),
            thread: thread,
            text: clean,
            project: selectedProjectFilter,
            model: effectiveModel,
            effort: selectedEffort == "auto" ? nil : selectedEffort,
            profile: selectedProfile == "SafeReadOnly" ? nil : selectedProfile
        )
        var queue = store.loadOutbox(for: target.url)
        queue.append(item)
        store.saveOutbox(queue, for: target.url)
        lastSentAt = Date()
        statusBanner = uiText("Sending from Live Voice…", "Enviando desde Voz en Vivo…")
        Task { await self.flushOutboxNow() }
        return [
            "ok": true,
            "thread_id": thread,
            "model": effectiveModel ?? "selected",
        ]
    }

    func liveVoiceStatusPayload() -> [String: Any] {
        [
            "ok": true,
            "connected_pc": node != nil && isConnected,
            "local_ai_mode": localAiMode,
            "host": node?.displayHost ?? "",
            "active_thread_title": activeThread?.title ?? "",
            "is_running": isRunning,
            "selected_model": selectedModelLabel ?? selectedModelId ?? "auto",
        ]
    }

    func requestNotificationPermissionIfNeeded() {
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge]) { _, _ in }
    }

    private func stableHash(_ s: String) -> UInt64 {
        var h: UInt64 = 14695981039346656037
        for b in s.utf8 {
            h ^= UInt64(b)
            h = h &* 1099511628211
        }
        return h
    }

    private func threadCompletionSignature(_ turns: [ChatTurn]) -> String {
        guard !turns.isEmpty else { return "" }
        for idx in stride(from: turns.count - 1, through: 0, by: -1) {
            let tu = turns[idx]
            if tu.isUser { continue }
            let err = tu.error ?? ""
            return "\(turns.count):\(idx):\(tu.text.count):\(stableHash(tu.text)):\(stableHash(err))"
        }
        return ""
    }

    private func isReplySeen(threadId: String, sig: String) -> Bool {
        guard !sig.isEmpty else { return true }
        return UserDefaults.standard.string(forKey: "cockpit_notif_reply_\(threadId)") == sig
    }

    private func markReplySeen(threadId: String, sig: String) {
        guard !sig.isEmpty else { return }
        UserDefaults.standard.set(sig, forKey: "cockpit_notif_reply_\(threadId)")
    }

    private func isAttnSeen(threadId: String, attn: String) -> Bool {
        guard !attn.isEmpty else { return true }
        return UserDefaults.standard.string(forKey: "cockpit_notif_attn_\(threadId)") == attn
    }

    private func markAttnSeen(threadId: String, attn: String) {
        guard !attn.isEmpty else { return }
        UserDefaults.standard.set(attn, forKey: "cockpit_notif_attn_\(threadId)")
    }

    private func markThreadSeen(_ thread: ChatThread) {
        let sig = threadCompletionSignature(thread.turns)
        if !thread.running && !sig.isEmpty { markReplySeen(threadId: thread.id, sig: sig) }
        if let attn = thread.needsAttention, !attn.isEmpty { markAttnSeen(threadId: thread.id, attn: attn) }
        clearNotification(for: thread.id)
    }

    private func clearNotification(for threadId: String) {
        guard !threadId.isEmpty else { return }
        UNUserNotificationCenter.current().removeDeliveredNotifications(withIdentifiers: ["cockpit.thread.\(threadId)"])
    }

    func postLocalNotification(title: String, body: String, threadId: String? = nil) {
        let content = UNMutableNotificationContent()
        content.title = title
        content.body = String(body.prefix(180))
        content.sound = .default
        if #available(iOS 15.0, *) {
            content.interruptionLevel = .active
        }
        if let threadId, !threadId.isEmpty {
            content.userInfo = ["thread_id": threadId]
        }
        let identifier = (threadId?.isEmpty == false) ? "cockpit.thread.\(threadId!)" : UUID().uuidString
        let req = UNNotificationRequest(identifier: identifier, content: content, trigger: nil)
        UNUserNotificationCenter.current().add(req)
    }

    func fetchPerformance() async -> PerformanceSnapshot? {
        guard let target = node,
              let raw = try? await transport.callNode(target: target, path: "/v1/performance") else {
            return nil
        }
        func optDouble(_ key: String) -> Double? {
            guard let v = (raw[key] as? NSNumber)?.doubleValue, v.isFinite, v >= 0 else { return nil }
            return v
        }
        return PerformanceSnapshot(
            cpuPct: optDouble("cpu_pct"),
            gpuPct: optDouble("gpu_pct"),
            ramUsedPct: optDouble("ram_used_pct"),
            ramUsedGb: optDouble("ram_used_gb"),
            ramFreeGb: optDouble("ram_free_gb"),
            diskUsedPct: optDouble("disk_used_pct"),
            diskFreeGb: optDouble("disk_free_gb")
        )
    }

    func loadLiveDiff() {
        guard let target = node else {
            liveDiff = nil
            return
        }
        isLoadingDiff = true
        let proj = activeThread?.projectPath ?? ""
        Task {
            defer { isLoadingDiff = false }
            let pathQuery: String
            if !proj.isEmpty, let enc = proj.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) {
                pathQuery = "/v1/diff?project=\(enc)"
            } else {
                pathQuery = "/v1/diff"
            }
            guard let raw = try? await transport.callNode(target: target, path: pathQuery) else {
                liveDiff = nil
                return
            }
            let branch = (raw["branch"] as? String) ?? "HEAD"
            let baseBranch = (raw["base_branch"] as? String) ?? "main"
            let totalAdds = (raw["total_additions"] as? Int) ?? 0
            let totalDels = (raw["total_deletions"] as? Int) ?? 0
            let rawFiles = (raw["files"] as? [[String: Any]]) ?? []
            let files: [MobileDiffFile] = rawFiles.enumerated().map { idx, f in
                let p = (f["path"] as? String) ?? ""
                return MobileDiffFile(
                    id: "\(idx)-\(p)",
                    path: p,
                    section: (f["section"] as? String) ?? "unstaged",
                    statusCode: (f["status_code"] as? String) ?? "M",
                    additions: (f["additions"] as? Int) ?? 0,
                    deletions: (f["deletions"] as? Int) ?? 0
                )
            }
            let rawHunks = (raw["hunks"] as? [[String: Any]]) ?? []
            let hunks: [MobileDiffHunk] = rawHunks.prefix(12).enumerated().map { idx, h in
                MobileDiffHunk(
                    id: "\(idx)-\((h["file"] as? String) ?? "")",
                    file: (h["file"] as? String) ?? "",
                    header: (h["header"] as? String) ?? "",
                    bodyLines: ((h["body_lines"] as? [String]) ?? []).prefix(24).map { $0 }
                )
            }
            liveDiff = MobileDiffSnapshot(
                branch: branch,
                baseBranch: baseBranch,
                totalAdditions: totalAdds,
                totalDeletions: totalDels,
                files: files,
                hunks: hunks
            )
        }
    }

    func stopRunning() {
        guard let target = node, let thread = activeThread?.id ?? selectedThreadId else { return }
        Task {
            do {
                _ = try await transport.callNode(target: target, path: "/v1/stop", body: ["thread": thread])
                statusBanner = uiText("Stop requested", "Parada solicitada")
                await refreshNow()
            } catch {
                statusBanner = uiText("The device didn’t receive the request", "El equipo no recibió la solicitud")
            }
        }
    }

    func steerNow() {
        guard let target = node, let thread = activeThread?.id ?? selectedThreadId else { return }
        let text = composerText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else {
            showToast(uiText("Type your instructions in the message field first", "Escribe primero la guía en la caja de texto"))
            return
        }
        let submitted = draftOwner
        Task {
            do {
                _ = try await transport.callNode(target: target, path: "/v1/steer", body: ["thread": thread, "text": text])
                finishDraft(submitted)
                statusBanner = uiText("Instructions sent to the running agent", "Guía enviada en vivo al agente")
            } catch {
                statusBanner = uiText("Couldn’t guide the agent: \(error.localizedDescription)", "Error al guiar: \(error.localizedDescription)")
            }
        }
    }

    func respondToDeviceRequest(_ req: DeviceRequest, approved: Bool, replyText: String) {
        pendingDeviceRequest = nil
        guard let target = node else { return }
        Task {
            _ = try? await transport.callNode(
                target: target,
                path: "/v1/device/respond",
                body: ["request_id": req.id, "approved": approved, "text": replyText]
            )
        }
    }

    // MARK: - IA local multi-conversación (sin PC)

    func loadLocalChats() -> [LocalAiChat] {
        guard let raw = store.get(Self.localChatsKey),
              let data = raw.data(using: .utf8),
              let decoded = try? JSONDecoder().decode([LocalAiChat].self, from: data) else {
            return []
        }
        return decoded.sorted { $0.updatedAt > $1.updatedAt }
    }

    private func saveLocalChats(_ chats: [LocalAiChat]) {
        let capped = Array(chats.prefix(40))
        localChats = capped
        if let data = try? JSONEncoder().encode(capped),
           let raw = String(data: data, encoding: .utf8) {
            store.put(Self.localChatsKey, value: raw)
        }
    }

    func exitLocalAiMode() {
        localAiMode = false
        statusBanner = nil
        showDrawer = false
        if node != nil {
            consecutiveNotModified = 0
            Task { [weak self] in await self?.refreshNow() }
        }
    }

    func startNewLocalChat() {
        activeLocalChatId = UUID().uuidString.lowercased()
        localTurns = []
        localAiMode = true
        statusBanner = nil
        showDrawer = false
    }

    func selectLocalChat(_ chatId: String) {
        localChats = loadLocalChats()
        activeLocalChatId = chatId
        localTurns = localChats.first(where: { $0.id == chatId })?.turns ?? []
        localAiMode = true
        statusBanner = nil
        showDrawer = false
    }

    func deleteLocalChat(_ chatId: String) {
        let chats = loadLocalChats()
        guard !chatId.isEmpty, chats.filter({ $0.id == chatId }).count == 1 else { return }
        let remaining = chats.filter { $0.id != chatId }
        flushDrafts()
        saveLocalChats(remaining)
        if activeLocalChatId == chatId {
            if let next = remaining.first {
                selectLocalChat(next.id)
            } else {
                startNewLocalChat()
            }
        }
    }

    private func enterLocalAiView() {
        localChats = loadLocalChats()
        let targetId = activeLocalChatId.flatMap { id in localChats.contains(where: { $0.id == id }) ? id : nil }
            ?? localChats.first?.id
        if let targetId {
            selectLocalChat(targetId)
        } else {
            startNewLocalChat()
        }
    }

    func openLocalAiKeySheet(openAfterSave: Bool = true) {
        localAiKeyOpenAfterSave = openAfterSave
        showLocalAiKeySheet = true
    }

    func openLocalAiChat() {
        let key = store.get("phone_ai_key") ?? ""
        if key.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            openLocalAiKeySheet(openAfterSave: true)
            return
        }
        enterLocalAiView()
    }

    func saveLocalAiKey(_ raw: String, openAfterSave: Bool? = nil) {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        store.put("phone_ai_key", value: trimmed)
        showLocalAiKeySheet = false
        let shouldOpen = openAfterSave ?? localAiKeyOpenAfterSave
        if shouldOpen {
            enterLocalAiView()
        } else {
            showToast(uiText("API key saved", "API key guardada"))
        }
    }

    private func persistActiveLocalTurns(firstPromptHint: String? = nil) {
        let id = activeLocalChatId ?? {
            let newId = UUID().uuidString.lowercased()
            activeLocalChatId = newId
            return newId
        }()
        let chats = loadLocalChats()
        let existing = chats.first { $0.id == id }
        let hintTitle = firstPromptHint?
            .trimmingCharacters(in: .whitespacesAndNewlines)
            .replacingOccurrences(of: #"\s+"#, with: " ", options: .regularExpression)
        let firstUser = localTurns.first(where: { $0.isUser })?.text
            .trimmingCharacters(in: .whitespacesAndNewlines)
            .replacingOccurrences(of: #"\s+"#, with: " ", options: .regularExpression)
        let title: String
        if let t = existing?.title, !t.isEmpty {
            title = t
        } else if let h = hintTitle, !h.isEmpty {
            title = String(h.prefix(44))
        } else if let f = firstUser, !f.isEmpty {
            title = String(f.prefix(44))
        } else {
            title = "Chat local"
        }
        let updated = LocalAiChat(
            id: id,
            title: title,
            updatedAt: Date().timeIntervalSince1970,
            turns: Array(localTurns.suffix(80))
        )
        var next = [updated]
        next.append(contentsOf: chats.filter { $0.id != id })
        saveLocalChats(next)
    }

    private func sendLocalAi(_ text: String) {
        let key = store.get("phone_ai_key") ?? ""
        guard !key.isEmpty else {
            openLocalAiKeySheet(openAfterSave: true)
            return
        }
        let submitted = draftOwner
        if activeLocalChatId == nil {
            activeLocalChatId = UUID().uuidString.lowercased()
        }
        let targetChatId = activeLocalChatId!
        localTurns.append(LocalAiTurn(isUser: true, text: text))
        persistActiveLocalTurns(firstPromptHint: text)
        let historySnapshot = Array(localTurns.suffix(12))
        finishDraft(submitted)
        statusBanner = uiText("Thinking on your phone…", "Pensando en teléfono…")
        Task {
            let reply = await CockpitLocalAi.send(history: historySnapshot, apiKey: key)
            if activeLocalChatId == targetChatId {
                localTurns.append(LocalAiTurn(isUser: false, text: reply))
                persistActiveLocalTurns()
                statusBanner = uiText("Local AI · no PC", "IA local · sin PC")
            } else {
                // El usuario cambió de chat local mientras respondía: guardar en el chat original.
                var chats = loadLocalChats()
                if let idx = chats.firstIndex(where: { $0.id == targetChatId }) {
                    chats[idx].turns.append(LocalAiTurn(isUser: false, text: reply))
                    chats[idx].updatedAt = Date().timeIntervalSince1970
                    saveLocalChats(chats)
                }
            }
        }
    }

    // MARK: - Actualizaciones OTA (GitHub Releases)

    func checkForUpdates(manual: Bool = false) async {
        guard !isCheckingUpdate else { return }
        let now = Date().timeIntervalSince1970
        let lastKey = "ota_last_check_ts"
        let dismissedKey = "ota_dismissed_tag"
        if !manual {
            let last = Double(store.get(lastKey) ?? "0") ?? 0
            if availableUpdate == nil && now - last < 1800 { return }
        } else {
            showToast(uiText("Checking for updates…", "Buscando actualizaciones…"))
        }
        isCheckingUpdate = true
        defer { isCheckingUpdate = false }

        let latest = await CockpitUpdater.fetchLatestRelease()
        store.put(lastKey, value: String(Int(Date().timeIntervalSince1970)))
        let current = CockpitUpdater.currentVersion
        if let rel = latest, CockpitUpdater.isNewerVersion(remote: rel.version, current: current) {
            let dismissed = store.get(dismissedKey)
            if manual || dismissed != rel.tag {
                availableUpdate = rel
            }
            if manual {
                showToast(uiText("Update \(rel.tag) available", "Actualización \(rel.tag) disponible"))
            }
        } else {
            availableUpdate = nil
            if manual {
                if latest == nil {
                    showToast(uiText("Could not check updates right now", "No se pudo comprobar actualizaciones ahora"))
                } else {
                    showToast(uiText("Cockpit v\(current) is up to date", "Cockpit v\(current) está al día"))
                }
            }
        }
    }

    func dismissAvailableUpdate() {
        if let tag = availableUpdate?.tag {
            store.put("ota_dismissed_tag", value: tag)
        }
        availableUpdate = nil
    }

    func installAvailableUpdate() {
        guard let rel = availableUpdate else { return }
        CockpitUpdater.openUpdate(rel)
    }
}
