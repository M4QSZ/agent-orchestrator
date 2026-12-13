#if COCKPIT_MOBILE_QA && targetEnvironment(simulator)
import Foundation

extension CockpitStore {
    /// In-memory snapshot for the isolated UI test host. Never poll or register for push.
    func loadChatFixture() {
        guard node == nil else { return }
        let running = ProcessInfo.processInfo.arguments.contains("-fixture-running")
        let id = running ? "fixture-busy" : "fixture-idle"
        node = Node(url: "https://one.example.invalid", token: "fixture", host: "Equipo QA")
        snapshot = SnapshotParser.parse([
            "host": "Equipo QA", "active": id,
            "threads": [[
                "id": id, "title": "Prueba QA", "project": "Casa QA",
                "running": running, "queued": running ? 2 : 0,
                "turns": [["user": true, "text": "Hola QA"], ["text": "OK"]]
            ]]
        ])
        selectedThreadId = id
        composerText = ProcessInfo.processInfo.arguments.contains("-fixture-draft") ? "QA" : ""
        isConnected = true
    }
}
#endif
