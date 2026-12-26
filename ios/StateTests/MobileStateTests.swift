import AVFoundation
import XCTest
@testable import Cockpit

private final class RefreshFixture: URLProtocol {
    override class func canInit(with request: URLRequest) -> Bool {
        ["paused.example.invalid", "offline.example.invalid"].contains(request.url?.host ?? "")
    }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func stopLoading() {}
    override func startLoading() {
        let url = request.url!
        if url.path == "/v1/hello" {
            let response = HTTPURLResponse(url: url, statusCode: 200, httpVersion: nil, headerFields: nil)!
            client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
            client?.urlProtocol(self, didLoad: Data("{}".utf8))
            client?.urlProtocolDidFinishLoading(self)
        } else {
            let code: URLError.Code = url.host == "paused.example.invalid" ? .cancelled : .notConnectedToInternet
            client?.urlProtocol(self, didFailWithError: URLError(code))
        }
    }
}

final class MobileStateTests: XCTestCase {
    @MainActor func testRefreshCancellationPreservesConnectionButOfflineStillDisconnects() async throws {
        try requireTestHost()
        XCTAssertTrue(URLProtocol.registerClass(RefreshFixture.self))
        defer { URLProtocol.unregisterClass(RefreshFixture.self) }
        let store = CockpitStore()
        store.node = Node(url: "https://paused.example.invalid", token: "fixture")
        store.isConnected = true
        store.statusBanner = "Same session"
        await store.refreshNow()
        XCTAssertEqual(store.transport.activeEndpoint, "https://paused.example.invalid")
        XCTAssertTrue(store.isConnected)
        XCTAssertEqual(store.statusBanner, "Same session")
        store.node = Node(url: "https://offline.example.invalid", token: "fixture")
        await store.refreshNow()
        XCTAssertFalse(store.isConnected)
        XCTAssertNotEqual(store.statusBanner, "Same session")
    }

    @MainActor func testPetColorLabelsPreserveCustomColors() throws {
        try requireTestHost()
        let saved = UserDefaults.standard.string(forKey: "mobile_ui_language")
        defer { UserDefaults.standard.set(saved, forKey: "mobile_ui_language") }
        let colors = ["e7eaf7", "f56ba8", "d366dc", "a361ff", "5984ff", "15b7f5", "15bfa7", "b7d924", "ffcb43", "ff8267"]
        MobileLanguage.current = .es
        XCTAssertEqual(colors.map(petColorLabel), ["Perla", "Rosa", "Orquídea", "Violeta", "Azul", "Celeste", "Turquesa", "Verde lima", "Amarillo dorado", "Coral"])
        MobileLanguage.current = .en
        XCTAssertEqual(colors.map(petColorLabel), ["Pearl", "Pink", "Orchid", "Violet", "Blue", "Sky blue", "Turquoise", "Lime green", "Golden yellow", "Coral"])
        XCTAssertEqual(petColorLabel("15BFA7"), "Turquoise")
        XCTAssertEqual(petColorLabel("112233"), "Color #112233")
    }

    @MainActor func testChatAnnouncementsOnlyFollowTheSameDeviceAndThread() throws {
        try requireTestHost()
        let saved = UserDefaults.standard.string(forKey: "mobile_ui_language")
        defer { UserDefaults.standard.set(saved, forKey: "mobile_ui_language") }
        let busy = ChatProgress(server: "one", thread: "a", running: true, queued: 2, connected: true)
        let idle = ChatProgress(server: "one", thread: "a", running: false, queued: 0, connected: true)
        let offline = ChatProgress(server: "one", thread: "a", running: true, queued: 2, connected: false)
        for other in [
            ChatProgress(server: "two", thread: "a", running: false, queued: 0, connected: true),
            ChatProgress(server: "one", thread: "b", running: false, queued: 0, connected: true),
            ChatProgress(server: "one", thread: nil, running: false, queued: 0, connected: true)
        ] {
            XCTAssertFalse(other.finished(since: busy))
            XCTAssertNil(other.announcement(since: busy))
        }
        XCTAssertNil(busy.announcement(since: nil))
        XCTAssertNil(busy.announcement(since: busy))
        XCTAssertNil(offline.announcement(since: offline))
        XCTAssertFalse(offline.finished(since: busy))
        XCTAssertTrue(idle.finished(since: busy))
        MobileLanguage.current = .es
        XCTAssertEqual(offline.announcement(since: busy), "Se perdió la conexión")
        XCTAssertEqual(busy.announcement(since: idle), "Trabajando. 2 en fila")
        XCTAssertEqual(idle.announcement(since: offline), "Conexión restablecida. Turno completado. Fila vacía")
        MobileLanguage.current = .en
        XCTAssertEqual(idle.announcement(since: busy), "Turn complete. Queue empty")
        XCTAssertEqual(busy.announcement(since: idle), "Working. 2 queued")
    }

    @MainActor func testVoiceStatusDoesNotAnnounceTranscriptsOrErrors() throws {
        try requireTestHost()
        let saved = UserDefaults.standard.string(forKey: "mobile_ui_language")
        defer { UserDefaults.standard.set(saved, forKey: "mobile_ui_language") }
        let voice = LiveVoiceManager()
        voice.inputTranscript = "Private QA input"
        voice.outputTranscript = "Private QA output"
        voice.state = .listening
        MobileLanguage.current = .es
        XCTAssertEqual(voice.spokenStatus, "Micrófono silenciado")
        voice.micActive = true
        XCTAssertEqual(voice.spokenStatus, "Escuchando")
        XCTAssertTrue(LiveVoiceManager.permissionNotice.contains("Micrófono"))
        MobileLanguage.current = .en
        XCTAssertEqual(voice.spokenStatus, "Listening")
        voice.state = .error
        XCTAssertEqual(voice.spokenStatus, "Live Voice error")
        XCTAssertTrue(LiveVoiceManager.permissionNotice.contains("microphone"))
    }

    func testLanguagePriority() {
        XCTAssertEqual(MobileLanguage.resolve(saved: "en", preferred: ["es-MX"]), .en)
        XCTAssertEqual(MobileLanguage.resolve(saved: nil, preferred: ["it", "es-AR", "en"]), .es)
        XCTAssertEqual(MobileLanguage.resolve(saved: "bad", preferred: ["fr", "en-GB"]), .en)
        XCTAssertEqual(MobileLanguage.resolve(saved: nil, preferred: ["fr"]), .es)
    }

    @MainActor func testChatDeletionAndDraftRecovery() throws {
        try requireTestHost()
        let store = CockpitStore()
        let first = LocalAiChat(id: "fixture-a", title: "Buscar PC en Wi-Fi", updatedAt: 2, turns: [])
        let other = LocalAiChat(id: "fixture-b", title: "Ejemplo B", updatedAt: 1, turns: [
            LocalAiTurn(isUser: true, text: "Mensaje ficticio")
        ])
        let data = try JSONEncoder().encode([first, other])
        let keys = ["local_ai_chats", "unsent_chat_drafts_v1"]
        let originalLanguage = UserDefaults.standard.string(forKey: "mobile_ui_language")
        defer {
            UserDefaults.standard.set(originalLanguage, forKey: "mobile_ui_language")
            for key in keys { store.store.remove(key) }
        }
        store.store.put(keys[0], value: String(decoding: data, as: UTF8.self))
        store.selectLocalChat(first.id)
        store.composerText = "Borrador ficticio"
        store.uiLanguage = .en
        XCTAssertEqual(store.headerTitle, first.title)
        XCTAssertEqual(store.composerText, "Borrador ficticio")
        store.deleteLocalChat("missing")
        XCTAssertEqual(store.loadLocalChats(), [first, other])
        store.deleteLocalChat(first.id)
        XCTAssertEqual(store.activeLocalChatId, other.id)
        XCTAssertEqual(store.composerText, "")
        let reopened = CockpitStore()
        XCTAssertEqual(reopened.loadLocalChats(), [other])
        XCTAssertEqual(reopened.uiLanguage, .en)
        let draft = try XCTUnwrap(reopened.visibleDrafts.first { $0.thread == first.id })
        reopened.resumeDraft(draft)
        XCTAssertEqual(reopened.composerText, "Borrador ficticio")
        XCTAssertTrue(reopened.localTurns.isEmpty)
    }

    @MainActor func testRemoveOnlyConfirmedDevice() throws {
        try requireTestHost()
        let store = CockpitStore()
        defer { store.store.remove("nodes") }
        let original = Node(url: "https://one.example.invalid", token: "fixture-1", host: "PC A")
        let other = Node(url: "https://two.example.invalid", token: "fixture-2", host: "PC B")
        store.savedNodes = [original, other]
        store.removeNode(Node(url: original.url, token: "obsolete"))
        XCTAssertEqual(store.savedNodes, [original, other])
        store.removeNode(original)
        XCTAssertEqual(store.store.loadNodes(), [other])
    }

    @MainActor func testDedicatedVoiceKeyIsIndependent() throws {
        try requireTestHost()
        let storage = PrivateStore()
        let voice = LiveVoiceManager()
        defer {
            storage.remove("phone_ai_key")
            storage.remove(LiveVoiceManager.keyApi)
        }
        storage.put("phone_ai_key", value: "AIza-fixture-local")
        storage.put(LiveVoiceManager.keyApi, value: "fixture-voice")
        XCTAssertEqual(voice.resolvedApiKey(), "fixture-voice")
        voice.removeDedicatedKey()
        XCTAssertTrue(voice.dedicatedApiKey().isEmpty)
        XCTAssertEqual(voice.resolvedApiKey(), "AIza-fixture-local")
    }

    func testBilingualComposerPredictorAndCachedReplyChoices() {
        XCTAssertEqual(
            ComposerPredictor.detectLanguage(draft: "please fix the build", lastAssistantText: nil, uiLanguage: .es),
            .en
        )
        XCTAssertEqual(
            ComposerPredictor.detectLanguage(draft: "revisa los cambios", lastAssistantText: nil, uiLanguage: .en),
            .es
        )
        let enHits = ComposerPredictor.suggest(
            draft: "fix ",
            lastAssistantText: nil,
            lastTurnHasError: false,
            recentFiles: [],
            recentUserPrompts: [],
            isRunning: false,
            hasReplyChoices: false,
            uiLanguage: .es
        )
        XCTAssertTrue(enHits.contains(where: { $0.replacement.contains("tests") }))

        let esHits = ComposerPredictor.suggest(
            draft: "revi",
            lastAssistantText: nil,
            lastTurnHasError: false,
            recentFiles: [],
            recentUserPrompts: [],
            isRunning: false,
            hasReplyChoices: false,
            uiLanguage: .en
        )
        XCTAssertTrue(esHits.contains(where: { $0.replacement.contains("cambios") }))

        let trivial = ComposerPredictor.suggest(
            draft: "",
            lastAssistantText: "OK",
            lastTurnHasError: false,
            recentFiles: [],
            recentUserPrompts: [],
            isRunning: false,
            hasReplyChoices: false,
            uiLanguage: .en
        )
        XCTAssertTrue(trivial.isEmpty)

        let rc = ReplyChoices.cached("Que quieres hacer?\n1. Probar\n2. Subir")
        XCTAssertEqual(rc?.labels.count, 2)
    }

    func testLiveVoicePrefersHeadphoneOutput() {
        XCTAssertTrue(LiveVoiceManager.prefersBluetoothOutput(for: [.bluetoothA2DP]))
        XCTAssertTrue(LiveVoiceManager.prefersBluetoothOutput(for: [.bluetoothHFP]))
        XCTAssertTrue(LiveVoiceManager.prefersBluetoothOutput(for: [.bluetoothLE]))
        XCTAssertFalse(LiveVoiceManager.prefersBluetoothOutput(for: [.headphones]))
        XCTAssertFalse(LiveVoiceManager.prefersBluetoothOutput(for: [.builtInSpeaker]))
        XCTAssertTrue(LiveVoiceManager.prefersHeadphoneOutput(for: [.headphones]))
        XCTAssertTrue(LiveVoiceManager.prefersHeadphoneOutput(for: [.bluetoothA2DP]))
        XCTAssertTrue(LiveVoiceManager.prefersHeadphoneOutput(for: [.bluetoothHFP]))
        XCTAssertTrue(LiveVoiceManager.prefersHeadphoneOutput(for: [.bluetoothLE]))
        XCTAssertTrue(LiveVoiceManager.prefersHeadphoneOutput(for: [.usbAudio]))
        XCTAssertTrue(LiveVoiceManager.prefersHeadphoneOutput(for: [.builtInSpeaker, .headphones]))
        XCTAssertFalse(LiveVoiceManager.prefersHeadphoneOutput(for: [.builtInSpeaker]))
        XCTAssertFalse(LiveVoiceManager.prefersHeadphoneOutput(for: [.builtInReceiver]))
        XCTAssertFalse(LiveVoiceManager.prefersHeadphoneOutput(for: []))
    }

    private func requireTestHost() throws {
        #if targetEnvironment(simulator)
        try XCTSkipUnless(Bundle.main.bundleIdentifier == "com.cockpit.qa.client")
        #else
        throw XCTSkip("Only run fixture tests in the isolated simulator host")
        #endif
    }
}
