import Foundation
import MetricKit

/// Optional, anonymous codes only. Never serialize error objects, stack traces or device data.
final class IncidentReports: NSObject, MXMetricManagerSubscriber, URLSessionTaskDelegate, @unchecked Sendable {
    static let shared = IncidentReports()
    static let consent = "cockpit.reportErrors.v1"
    enum Code: String, Codable { case panic, ui, pairing, voice, transport, auth, timeout }
    private struct Event: Codable {
        let id: String
        let code: Code
        let at: Int64
        let version: String
        var object: [String: Any] {
            ["id": id, "app": "Cockpit", "platform": "ios", "version": version,
             "code": code.rawValue, "area": "mobile", "line": 0, "exit": NSNull(), "at": at]
        }
    }
    private let queue = DispatchQueue(label: "cockpit.error.outbox", qos: .utility)
    private let folder = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        .appendingPathComponent("IncidentOutbox", isDirectory: true)
    private var sending = false
    private var subscribed = false
    private var enabled: Bool { UserDefaults.standard.bool(forKey: Self.consent) }
    private lazy var session = URLSession(configuration: .ephemeral, delegate: self, delegateQueue: nil)

    func configure() {
        queue.async { [self] in
            if enabled {
                if !subscribed {
                    MXMetricManager.shared.add(self)
                    subscribed = true
                }
                flush()
            } else {
                if subscribed { MXMetricManager.shared.remove(self); subscribed = false }
                try? FileManager.default.removeItem(at: folder)
            }
        }
    }

    func didReceive(_ payloads: [MXDiagnosticPayload]) {
        for payload in payloads {
            for _ in payload.crashDiagnostics ?? [] { record(.panic) }
            for _ in payload.hangDiagnostics ?? [] { record(.timeout) }
        }
    }

    func record(_ code: Code) {
        guard enabled else { return }
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.0.0"
        let event = Event(id: UUID().uuidString.replacingOccurrences(of: "-", with: "").lowercased(),
                          code: code, at: Int64(Date().timeIntervalSince1970), version: version)
        queue.async { [self] in
            guard enabled else { return }
            do {
                try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
                var directory = folder
                var values = URLResourceValues()
                values.isExcludedFromBackup = true
                try directory.setResourceValues(values)
                try JSONEncoder().encode(event).write(to: folder.appendingPathComponent(event.id), options: .atomic)
                flush()
            } catch { return }
        }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(nil)
    }

    private func flush() {
        guard enabled, !sending,
              let files = try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil) else { return }
        let batch = files.prefix(64).compactMap { try? JSONDecoder().decode(Event.self, from: Data(contentsOf: $0)) }
            .filter { $0.id.range(of: "^[a-f0-9]{32}$", options: .regularExpression) != nil }
        guard !batch.isEmpty, let url = URL(string: "https://cockpit-bug-inbox.maqzdev.workers.dev/v1/events"),
              let body = try? JSONSerialization.data(withJSONObject: batch.map { $0.object }) else { return }
        sending = true
        var req = URLRequest(url: url, timeoutInterval: 12)
        req.httpMethod = "POST"
        req.httpBody = body
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.setValue("Cockpit-Runtime/1.0", forHTTPHeaderField: "User-Agent")
        session.dataTask(with: req) { data, response, _ in
            self.queue.async {
                self.sending = false
                guard self.enabled else { return }
                guard (response as? HTTPURLResponse)?.statusCode == 200, let data,
                      let reply = try? JSONDecoder().decode([String:Int].self, from: data), reply["accepted"] == batch.count else {
                    self.sending = true
                    self.queue.asyncAfter(deadline: .now() + 60) {
                        self.sending = false
                        self.flush()
                    }
                    return
                }
                for event in batch { try? FileManager.default.removeItem(at: self.folder.appendingPathComponent(event.id)) }
                self.flush()
            }
        }.resume()
    }
}
