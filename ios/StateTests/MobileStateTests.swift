import XCTest
@testable import Cockpit

final class MobileStateTests: XCTestCase {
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

    private func requireTestHost() throws {
        #if targetEnvironment(simulator)
        try XCTSkipUnless(Bundle.main.bundleIdentifier == "com.cockpit.qa.client")
        #else
        throw XCTSkip("Only run fixture tests in the isolated simulator host")
        #endif
    }
}
