import Foundation

/// Only compare polls for the same remote chat. Never pass message text, names,
/// resource usage or credentials to the screen reader.
struct ChatProgress: Equatable {
    let server: String
    let thread: String?
    let running: Bool
    let queued: Int
    let connected: Bool

    func finished(since previous: ChatProgress?) -> Bool {
        guard let previous, let thread, !thread.isEmpty else { return false }
        return connected && server == previous.server && thread == previous.thread
            && previous.running && !running
    }

    func announcement(since previous: ChatProgress?) -> String? {
        guard let previous, previous.server == server else { return nil }
        guard connected else {
            return previous.connected ? uiText("Connection lost", "Se perdió la conexión") : nil
        }
        var changes: [String] = []
        if !previous.connected {
            changes.append(uiText("Reconnected", "Conexión restablecida"))
        }
        if let thread, !thread.isEmpty, thread == previous.thread {
            if finished(since: previous) {
                changes.append(uiText("Turn complete", "Turno completado"))
            } else if running && !previous.running {
                changes.append(uiText("Working", "Trabajando"))
            }
            if queued != previous.queued {
                changes.append(queued > 0
                    ? uiText("\(queued) queued", "\(queued) en fila")
                    : uiText("Queue empty", "Fila vacía"))
            }
        }
        return changes.isEmpty ? nil : changes.joined(separator: ". ")
    }
}
