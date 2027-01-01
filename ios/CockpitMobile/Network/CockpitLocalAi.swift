import Foundation

/// Cliente directo multi-turno de IA en el teléfono sin PC (OpenRouter `sk-or-...`, Grok `xai-...` o Gemini `AIza...`),
/// en paridad 1:1 con `CockpitLocalAi.kt` (envía historial de los últimos 12 turnos).
enum CockpitLocalAi {
    static func send(history: [LocalAiTurn], apiKey: String) async -> String {
        let key = apiKey.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !key.isEmpty else {
            return uiText("Set up your OpenRouter, Grok (xAI) or Gemini API key to chat directly.", "Configura tu API key de OpenRouter, Grok (xAI) o Gemini para usar el modo directo.")
        }
        let window = compactHistory(history)
        guard !window.isEmpty else {
            return uiText("Type a message to start.", "Escribe un mensaje para comenzar.")
        }
        do {
            if key.hasPrefix("sk-or-") {
                return try await callOpenAiCompat(
                    endpoint: "https://openrouter.ai/api/v1/chat/completions",
                    model: "openrouter/free",
                    providerName: "OpenRouter",
                    history: window,
                    apiKey: key
                )
            } else if key.hasPrefix("xai-") {
                return try await callOpenAiCompat(
                    endpoint: "https://api.x.ai/v1/chat/completions",
                    model: "grok-3-mini",
                    providerName: "Grok (xAI)",
                    history: window,
                    apiKey: key
                )
            } else {
                return try await callGemini(history: window, apiKey: key)
            }
        } catch {
            return uiText("Phone AI error: \(error.localizedDescription)", "Error IA teléfono: \(error.localizedDescription)")
        }
    }

    private static func callOpenAiCompat(
        endpoint: String,
        model: String,
        providerName: String,
        history: [LocalAiTurn],
        apiKey: String
    ) async throws -> String {
        guard let url = URL(string: endpoint) else {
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
            "model": model,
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
            return uiText("\(providerName) error: \(err)", "Error \(providerName): \(err)")
        }
        return uiText("No response from \(providerName).", "Sin respuesta de \(providerName).")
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
