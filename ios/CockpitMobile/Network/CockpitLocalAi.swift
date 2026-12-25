import Foundation

/// Cliente directo multi-turno de IA en el teléfono sin PC (OpenRouter `sk-or-...` o Gemini `AIza...`),
/// en paridad 1:1 con `CockpitLocalAi.kt` (envía historial de los últimos 12 turnos).
enum CockpitLocalAi {
    static func send(history: [LocalAiTurn], apiKey: String) async -> String {
        let key = apiKey.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !key.isEmpty else {
            return uiText("Set up your OpenRouter or Gemini API key to chat directly.", "Configura tu API key de OpenRouter o Gemini para usar el modo directo.")
        }
        let window = compactHistory(history)
        guard !window.isEmpty else {
            return uiText("Type a message to start.", "Escribe un mensaje para comenzar.")
        }
        do {
            if key.hasPrefix("sk-or-") {
                return try await callOpenRouter(history: window, apiKey: key)
            } else {
                return try await callGemini(history: window, apiKey: key)
            }
        } catch {
            return uiText("Phone AI error: \(error.localizedDescription)", "Error IA teléfono: \(error.localizedDescription)")
        }
    }

    private static func callOpenRouter(history: [LocalAiTurn], apiKey: String) async throws -> String {
        guard let url = URL(string: "https://openrouter.ai/api/v1/chat/completions") else {
            throw URLError(.badURL)
        }
        var req = URLRequest(url: url, timeoutInterval: 30)
        req.httpMethod = "POST"
        req.setValue("Bearer \(apiKey)", forHTTPHeaderField: "Authorization")
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        let messages: [[String: String]] = history.map {
            ["role": $0.isUser ? "user" : "assistant", "content": $0.text]
        }
        let body: [String: Any] = [
            "model": "openrouter/free",
            "messages": messages,
        ]
        req.httpBody = try JSONSerialization.data(withJSONObject: body)
        let (data, _) = try await URLSession.shared.data(for: req)
        let json = try JSONSerialization.jsonObject(with: data) as? [String: Any]
        if let choices = json?["choices"] as? [[String: Any]],
           let msg = choices.first?["message"] as? [String: Any],
           let content = msg["content"] as? String {
            return content
        }
        if let err = (json?["error"] as? [String: Any])?["message"] as? String {
            return uiText("OpenRouter error: \(err)", "Error OpenRouter: \(err)")
        }
        return uiText("No response from OpenRouter.", "Sin respuesta de OpenRouter.")
    }

    private static func callGemini(history: [LocalAiTurn], apiKey: String) async throws -> String {
        guard let url = URL(string: "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent") else {
            throw URLError(.badURL)
        }
        var req = URLRequest(url: url, timeoutInterval: 30)
        req.httpMethod = "POST"
        req.setValue(apiKey, forHTTPHeaderField: "x-goog-api-key")
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        let contents: [[String: Any]] = history.map {
            ["role": $0.isUser ? "user" : "model", "parts": [["text": $0.text]]]
        }
        let body: [String: Any] = ["contents": contents]
        req.httpBody = try JSONSerialization.data(withJSONObject: body)
        let (data, _) = try await URLSession.shared.data(for: req)
        let json = try JSONSerialization.jsonObject(with: data) as? [String: Any]
        if let candidates = json?["candidates"] as? [[String: Any]],
           let content = candidates.first?["content"] as? [String: Any],
           let parts = content["parts"] as? [[String: Any]],
           let text = parts.first?["text"] as? String {
            return text
        }
        if let err = (json?["error"] as? [String: Any])?["message"] as? String {
            return uiText("Gemini error: \(err)", "Error Gemini: \(err)")
        }
        return uiText("No response from Gemini.", "Sin respuesta de Gemini.")
    }

    private static let maxHistoryTurns = 12
    private static let maxHistoryChars = 16_000
    private static let maxSingleTurnChars = 4_000

    private static func compactHistory(_ history: [LocalAiTurn]) -> [LocalAiTurn] {
        let nonEmpty = history.filter { !$0.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
        guard !nonEmpty.isEmpty else { return [] }
        let recent = Array(nonEmpty.suffix(maxHistoryTurns))
        var kept: [LocalAiTurn] = []
        var totalChars = 0
        for turn in recent.reversed() {
            let text: String
            if turn.text.count > maxSingleTurnChars {
                text = String(turn.text.prefix(maxSingleTurnChars)) + "…"
            } else {
                text = turn.text
            }
            if !kept.isEmpty && totalChars + text.count > maxHistoryChars {
                break
            }
            kept.append(LocalAiTurn(id: turn.id, isUser: turn.isUser, text: text))
            totalChars += text.count
        }
        return Array(kept.reversed())
    }
}
