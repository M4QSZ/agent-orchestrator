import AVFoundation
import Foundation
import UIKit

enum LiveVoiceState: Equatable {
    case disconnected
    case connecting
    case listening
    case speaking
    case executingTool
    case error
}

enum LiveVoiceMode: String, CaseIterable, Identifiable {
    case continuous = "continuous"
    case pushToTalk = "push_to_talk"

    var id: String { rawValue }
    var label: String {
        switch self {
        case .continuous: return uiText("Continuous", "Continuo")
        case .pushToTalk: return uiText("Push-to-Talk", "Pulsar para hablar")
        }
    }
}

/// Motor nativo de Voz en Vivo para iOS (Gemini Live 1 · `BidiGenerateContent`) usando
/// `URLSessionWebSocketTask` + `AVAudioEngine` (captura 16 kHz PCM16 + reproducción 24 kHz PCM16,
/// cancelación de eco por hardware `.voiceChat`, barge-in inmediato y tools `NON_BLOCKING`).
@MainActor
final class LiveVoiceManager: ObservableObject {
    static let modelId = "gemini-live-1"
    static let wsEndpoint = "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent"
    static let voices = ["Fola", "Aoede", "Kore", "Puck", "Charon", "Fenrir", "Leda", "Zephyr"]

    static let keyApi = "live_voice_api_key"
    static let keyVoice = "live_voice_name"
    static let keyMode = "live_voice_mode"
    static let keyEcho = "live_voice_echo_guard"

    @Published var state: LiveVoiceState = .disconnected
    private var microphoneDenied = false

    /// Keep transcripts, server errors, audio samples and elapsed time out of announcements.
    var spokenStatus: String {
        switch state {
        case .disconnected: return uiText("Live Voice ended", "Voz en Vivo finalizada")
        case .connecting: return uiText("Connecting Live Voice", "Conectando Voz en Vivo")
        case .listening: return micActive ? uiText("Listening", "Escuchando") : uiText("Microphone muted", "Micrófono silenciado")
        case .speaking: return uiText("Speaking", "Hablando")
        case .executingTool: return uiText("Sending instructions", "Enviando instrucciones")
        case .error:
            return microphoneDenied ? Self.permissionNotice : uiText("Live Voice error", "Error de Voz en Vivo")
        }
    }

    static var permissionNotice: String {
        uiText("Allow microphone access in Settings to use Live Voice.", "Activa el permiso de Micrófono en Ajustes para Voz en Vivo.")
    }
    @Published var micActive = false
    @Published var speakerMuted = false
    @Published var collapsed = false
    @Published var mode: LiveVoiceMode = .continuous
    @Published var voiceName: String = "Fola"
    @Published var echoGuard: Bool = true
    @Published var elapsedSeconds: Int = 0
    @Published var inputTranscript: String = ""
    @Published var outputTranscript: String = ""
    @Published var notice: String?
    @Published var errorMessage: String? {
        didSet { if errorMessage != nil { IncidentReports.shared.record(.voice) } }
    }
    @Published var audioLevel: CGFloat = 0

    var isActive: Bool {
        state != .disconnected && state != .error
    }

    var hasHud: Bool {
        isActive || !(errorMessage ?? "").isEmpty || !(notice ?? "").isEmpty
    }

    var elapsedLabel: String? {
        guard isActive else { return nil }
        return String(format: "%d:%02d", elapsedSeconds / 60, elapsedSeconds % 60)
    }

    private let store = PrivateStore()
    private var webSocket: URLSessionWebSocketTask?
    private var receiveTask: Task<Void, Never>?
    private var timerTask: Task<Void, Never>?
    private var activeApiKey: String = ""

    private let audioEngine = AVAudioEngine()
    private let playerNode = AVAudioPlayerNode()
    private var playbackFormat: AVAudioFormat?
    private var inputConverter: AVAudioConverter?
    private var targetInputFormat: AVAudioFormat?
    private var audioConfigured = false
    private var routeChangeObserver: NSObjectProtocol?

    private var micActiveUnsafe = false
    private var speakerMutedUnsafe = false
    private var echoGuardUnsafe = true
    private var lastSpeakerPlayDate = Date.distantPast

    private var inputTurnDone = false
    private var outputTurnDone = false
    private var activeTools = 0

    var onDispatchPrompt: ((_ prompt: String, _ model: String?, _ newChat: Bool) -> [String: Any])?
    var onStatusQuery: (() -> [String: Any])?

    init() {
        let savedVoice = store.get(Self.keyVoice) ?? "Fola"
        voiceName = Self.voices.contains(savedVoice) ? savedVoice : "Fola"
        mode = LiveVoiceMode(rawValue: store.get(Self.keyMode) ?? "") ?? .continuous
        echoGuard = store.get(Self.keyEcho) != "0"
        echoGuardUnsafe = echoGuard
    }

    func dedicatedApiKey() -> String {
        (store.get(Self.keyApi) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    func resolvedApiKey() -> String {
        let dedicated = dedicatedApiKey()
        if !dedicated.isEmpty { return dedicated }
        let phoneKey = (store.get("phone_ai_key") ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        if phoneKey.hasPrefix("AIza") { return phoneKey }
        return ""
    }

    func hasApiKey() -> Bool {
        !resolvedApiKey().isEmpty
    }

    static func maskKey(_ key: String) -> String {
        let k = key.trimmingCharacters(in: .whitespacesAndNewlines)
        if k.count <= 8 { return "••••" }
        return "\(k.prefix(4))••••\(k.suffix(4))"
    }

    static func redactKey(_ text: String, key: String) -> String {
        let trimmed = key.trimmingCharacters(in: .whitespacesAndNewlines)
        var out = trimmed.isEmpty ? text : text.replacingOccurrences(of: trimmed, with: "[REDACTED_KEY]")
        if let range = out.range(of: "key=") {
            let tail = out[range.upperBound...]
            let endIdx = tail.firstIndex(where: { $0.isWhitespace || "&\"')]".contains($0) }) ?? out.endIndex
            if endIdx > range.upperBound {
                out.replaceSubrange(range.upperBound..<endIdx, with: "[REDACTED_KEY]")
            }
        }
        return out
    }

    static func normalizeDispatchModel(_ raw: String?) -> String? {
        guard let s = raw?.trimmingCharacters(in: .whitespacesAndNewlines), !s.isEmpty else { return nil }
        let low = s.lowercased()
        if low == "auto" || low == "default" || low == "current" { return nil }
        return s
    }

    func removeDedicatedKey() {
        objectWillChange.send()
        store.remove(Self.keyApi)
    }

    func saveSettings(apiKey: String?, voice: String, mode: LiveVoiceMode, echoGuard: Bool) {
        if let apiKey {
            let clean = apiKey.trimmingCharacters(in: .whitespacesAndNewlines)
            if clean.isEmpty {
                store.remove(Self.keyApi)
            } else {
                store.put(Self.keyApi, value: clean)
            }
        }
        let validVoice = Self.voices.contains(voice) ? voice : "Fola"
        store.put(Self.keyVoice, value: validVoice)
        store.put(Self.keyMode, value: mode.rawValue)
        store.put(Self.keyEcho, value: echoGuard ? "1" : "0")
        self.voiceName = validVoice
        self.mode = mode
        self.echoGuard = echoGuard
        self.echoGuardUnsafe = echoGuard
    }

    func start() {
        microphoneDenied = false
        stop(clearBanner: true)
        let key = resolvedApiKey()
        guard !key.isEmpty else {
            state = .error
            errorMessage = uiText("Set up your GEMINI_API_KEY to start Live Voice.", "Configura tu GEMINI_API_KEY para iniciar Voz en Vivo.")
            return
        }
        AVAudioSession.sharedInstance().requestRecordPermission { [weak self] granted in
            Task { @MainActor [weak self] in
                guard let self else { return }
                guard granted else {
                    self.microphoneDenied = true
                    self.state = .error
                    self.errorMessage = Self.permissionNotice
                    return
                }
                self.beginSession(apiKey: key)
            }
        }
    }

    private func beginSession(apiKey: String) {
        activeApiKey = apiKey
        inputTurnDone = false
        outputTurnDone = false
        activeTools = 0
        elapsedSeconds = 0
        inputTranscript = ""
        outputTranscript = ""
        notice = nil
        errorMessage = nil
        collapsed = false
        audioLevel = 0

        let startMic = (mode == .continuous)
        micActive = startMic
        micActiveUnsafe = startMic
        speakerMuted = false
        speakerMutedUnsafe = false
        echoGuardUnsafe = echoGuard
        state = .connecting

        guard let encodedKey = apiKey.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed),
              let url = URL(string: "\(Self.wsEndpoint)?key=\(encodedKey)") else {
            state = .error
            errorMessage = uiText("Invalid Gemini Live URL.", "URL de Gemini Live inválida.")
            return
        }

        let ws = URLSession.shared.webSocketTask(with: url)
        webSocket = ws
        ws.resume()

        timerTask?.cancel()
        timerTask = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 1_000_000_000)
                guard let self, self.isActive else { break }
                self.elapsedSeconds += 1
            }
        }

        sendJSON(buildSetupMessage(voiceName: voiceName))
        receiveTask?.cancel()
        receiveTask = Task { [weak self] in
            await self?.receiveLoop(task: ws)
        }
    }

    func stop(clearBanner: Bool = false) {
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
        stopInternal(errorMsg: nil, clearBanner: clearBanner)
    }

    func toggleMic() {
        guard isActive else { return }
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
        let next = !micActive
        micActive = next
        micActiveUnsafe = next
        if !next {
            audioLevel = 0
            sendJSON(["realtimeInput": ["audioStreamEnd": true]])
        }
    }

    func toggleSpeakerMuted() {
        guard isActive else { return }
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
        let next = !speakerMuted
        speakerMuted = next
        speakerMutedUnsafe = next
        if next {
            flushPlayback()
        }
    }

    func sendTextTurn(_ text: String) {
        let clean = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard isActive, !clean.isEmpty else { return }
        sendJSON(["realtimeInput": ["text": clean]])
        inputTranscript = clean
    }

    func toggleCollapsed() {
        collapsed.toggle()
    }

    func dismissNoticeOrError() {
        errorMessage = nil
        notice = nil
    }

    private func stopInternal(errorMsg: String?, clearBanner: Bool = false) {
        timerTask?.cancel()
        timerTask = nil
        receiveTask?.cancel()
        receiveTask = nil
        webSocket?.cancel(with: .normalClosure, reason: nil)
        webSocket = nil
        teardownAudio()

        micActive = false
        micActiveUnsafe = false
        speakerMuted = false
        speakerMutedUnsafe = false
        audioLevel = 0
        elapsedSeconds = 0
        state = errorMsg != nil ? .error : .disconnected
        if clearBanner {
            errorMessage = nil
            notice = nil
        } else if let errorMsg {
            errorMessage = Self.redactKey(errorMsg, key: activeApiKey)
        }
    }

    private func receiveLoop(task: URLSessionWebSocketTask) async {
        while !Task.isCancelled && webSocket === task {
            do {
                let message = try await task.receive()
                let rawData: Data
                switch message {
                case .string(let text):
                    rawData = Data(text.utf8)
                case .data(let data):
                    rawData = data
                @unknown default:
                    continue
                }
                handleServerFrame(rawData)
            } catch {
                if webSocket === task && isActive {
                    stopInternal(errorMsg: error.localizedDescription)
                }
                return
            }
        }
    }

    private func handleServerFrame(_ data: Data) {
        guard let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return }

        if obj["setupComplete"] != nil {
            do {
                try startAudioEngine()
                state = .listening
            } catch {
                stopInternal(errorMsg: uiText("Couldn’t start audio: \(error.localizedDescription)", "No se pudo iniciar audio: \(error.localizedDescription)"))
                return
            }
        }

        if let sc = obj["serverContent"] as? [String: Any] {
            if (sc["interrupted"] as? Bool) == true {
                flushPlayback()
                outputTurnDone = true
                state = .listening
                audioLevel = 0
            }

            if let inTr = sc["inputTranscription"] as? [String: Any],
               let txt = inTr["text"] as? String, !txt.isEmpty {
                let base = inputTurnDone ? "" : inputTranscript
                inputTurnDone = false
                inputTranscript = Self.appendTranscript(base, delta: txt, maxChars: 400)
            }

            if let outTr = sc["outputTranscription"] as? [String: Any],
               let txt = outTr["text"] as? String, !txt.isEmpty {
                let base = outputTurnDone ? "" : outputTranscript
                outputTurnDone = false
                outputTranscript = Self.appendTranscript(base, delta: txt, maxChars: 2400)
            }

            if let modelTurn = sc["modelTurn"] as? [String: Any],
               let parts = modelTurn["parts"] as? [[String: Any]] {
                for part in parts {
                    guard let inline = part["inlineData"] as? [String: Any],
                          let mime = inline["mimeType"] as? String,
                          mime.hasPrefix("audio/pcm"),
                          let b64 = inline["data"] as? String,
                          let pcm = Data(base64Encoded: b64) else { continue }
                    if pcm.count <= 4 && pcm.allSatisfy({ $0 == 0 }) { continue }
                    playPcm24k(pcm)
                    inputTurnDone = true
                    let lvl = Self.computePcm16Level(pcm)
                    state = .speaking
                    if abs(lvl - audioLevel) > 0.06 {
                        audioLevel = lvl
                    }
                }
            }

            let interactionStatus = (sc["interactionStatus"] as? String)?.uppercased()
            if (sc["turnComplete"] as? Bool) == true || interactionStatus == "IDLE" {
                outputTurnDone = true
                if activeTools == 0 {
                    state = .listening
                    audioLevel = 0
                }
            }
        }

        if let toolCall = obj["toolCall"] as? [String: Any],
           let calls = toolCall["functionCalls"] as? [[String: Any]] {
            for call in calls {
                guard let id = call["id"] as? String,
                      let name = call["name"] as? String else { continue }
                let args = (call["args"] as? [String: Any]) ?? [:]
                activeTools += 1
                state = .executingTool
                handleToolCall(id: id, name: name, args: args)
            }
        }
    }

    private func handleToolCall(id: String, name: String, args: [String: Any]) {
        let result: [String: Any]
        switch name {
        case "dispatch_to_cockpit":
            let prompt = (args["prompt"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            let model = Self.normalizeDispatchModel(args["model"] as? String)
            let newChat = (args["new_chat"] as? Bool) ?? false
            if prompt.isEmpty {
                result = ["ok": false, "error": "Missing prompt"]
            } else {
                let res = onDispatchPrompt?(prompt, model, newChat) ?? ["ok": false, "error": "Dispatch handler missing"]
                if (res["ok"] as? Bool) == true {
                    notice = uiText("Sent to Cockpit: \(String(prompt.prefix(64)))", "Enviado a Cockpit: \(String(prompt.prefix(64)))")
                }
                result = res
            }
        case "get_cockpit_status":
            result = onStatusQuery?() ?? ["ok": true]
        default:
            result = ["ok": false, "error": "Unknown tool \(name)"]
        }

        sendJSON([
            "toolResponse": [
                "functionResponses": [[
                    "id": id,
                    "name": name,
                    "response": [
                        "result": result,
                        "scheduling": "WHEN_IDLE",
                    ],
                ]],
            ],
        ])
        activeTools = max(0, activeTools - 1)
        if isActive && activeTools == 0 {
            state = .listening
        }
    }

    private func buildSetupMessage(voiceName: String) -> [String: Any] {
        [
            "setup": [
                "model": "models/\(Self.modelId)",
                "generationConfig": [
                    "responseModalities": ["AUDIO"],
                    "speechConfig": [
                        "voiceConfig": [
                            "prebuiltVoiceConfig": [
                                "voiceName": voiceName,
                            ],
                        ],
                    ],
                ],
                "systemInstruction": [
                    "parts": [[
                        "text": "You are Cockpit Live Voice on iOS, a concise real-time voice copilot inside Cockpit. Match the user's language (Spanish or English). Keep spoken replies short and natural. Whenever the user asks to edit code, run commands, inspect files, or execute work, call `dispatch_to_cockpit` asynchronously and briefly confirm what you sent. Always omit `model` unless the user explicitly asks to switch to a specific model. Use `get_cockpit_status` when asked about active chats or status.",
                    ]],
                ],
                "inputAudioTranscription": [:] as [String: Any],
                "outputAudioTranscription": [:] as [String: Any],
                "contextWindowCompression": ["slidingWindow": [:] as [String: Any]],
                "sessionResumption": [:] as [String: Any],
                "tools": [[
                    "functionDeclarations": [
                        [
                            "name": "dispatch_to_cockpit",
                            "description": "Dispatch a coding, debugging, or research prompt to Cockpit without blocking this voice conversation.",
                            "behavior": "NON_BLOCKING",
                            "parameters": [
                                "type": "OBJECT",
                                "properties": [
                                    "prompt": [
                                        "type": "STRING",
                                        "description": "Clear, actionable instruction for Cockpit's agent.",
                                    ],
                                    "model": [
                                        "type": "STRING",
                                        "description": "Optional model id ONLY if the user explicitly asks for a specific model. Omit by default so Cockpit uses the user's selected model.",
                                    ],
                                    "new_chat": [
                                        "type": "BOOLEAN",
                                        "description": "Set true to open a brand new chat thread.",
                                    ],
                                ],
                                "required": ["prompt"],
                            ],
                        ],
                        [
                            "name": "get_cockpit_status",
                            "description": "Inspect the current active Cockpit connection, thread, and status.",
                            "behavior": "NON_BLOCKING",
                            "parameters": [
                                "type": "OBJECT",
                                "properties": [:] as [String: Any],
                            ],
                        ],
                    ],
                ]],
            ],
        ]
    }

    private func sendJSON(_ obj: [String: Any]) {
        guard let ws = webSocket,
              let data = try? JSONSerialization.data(withJSONObject: obj),
              let text = String(data: data, encoding: .utf8) else { return }
        ws.send(.string(text)) { _ in }
    }

    private func startAudioEngine() throws {
        teardownAudio()
        let session = AVAudioSession.sharedInstance()
        #if compiler(>=6.2)
        let handsFree: AVAudioSession.CategoryOptions = .allowBluetoothHFP
        #else
        let handsFree: AVAudioSession.CategoryOptions = .allowBluetooth
        #endif
        try session.setCategory(
            .playAndRecord,
            mode: .voiceChat,
            options: [.defaultToSpeaker, handsFree, .allowBluetoothA2DP]
        )
        try session.setPreferredSampleRate(24_000)
        try session.setActive(true)
        applyPreferredAudioOutputRoute(session)
        installRouteChangeObserver()

        let outFmt = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 24_000, channels: 1, interleaved: false)!
        playbackFormat = outFmt

        audioEngine.attach(playerNode)
        audioEngine.connect(playerNode, to: audioEngine.mainMixerNode, format: outFmt)

        let inputNode = audioEngine.inputNode
        let hwFormat = inputNode.outputFormat(forBus: 0)
        let targetFmt = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16_000, channels: 1, interleaved: true)!
        targetInputFormat = targetFmt
        let converter = AVAudioConverter(from: hwFormat, to: targetFmt)
        inputConverter = converter

        inputNode.removeTap(onBus: 0)
        inputNode.installTap(onBus: 0, bufferSize: 1600, format: hwFormat) { [weak self] buffer, _ in
            guard let converter,
                  let pcmData = Self.convertBufferToPcm16k(buffer, converter: converter, targetFormat: targetFmt) else {
                return
            }
            let lvl = Self.computePcm16Level(pcmData)
            self?.handleCapturedPcm16k(pcmData, level: lvl)
        }

        audioEngine.prepare()
        try audioEngine.start()
        playerNode.play()
        audioConfigured = true
    }

    private nonisolated static func convertBufferToPcm16k(
        _ buffer: AVAudioPCMBuffer,
        converter: AVAudioConverter,
        targetFormat: AVAudioFormat
    ) -> Data? {
        let ratio = targetFormat.sampleRate / buffer.format.sampleRate
        let outFrames = max(1, AVAudioFrameCount(Double(buffer.frameLength) * ratio) + 16)
        guard let outBuf = AVAudioPCMBuffer(pcmFormat: targetFormat, frameCapacity: outFrames) else { return nil }

        var consumed = false
        var convErr: NSError?
        let status = converter.convert(to: outBuf, error: &convErr) { _, outStatus in
            if consumed {
                outStatus.pointee = .noDataNow
                return nil
            }
            consumed = true
            outStatus.pointee = .haveData
            return buffer
        }
        guard status != .error, outBuf.frameLength > 0, let int16Ptr = outBuf.int16ChannelData?[0] else {
            return nil
        }
        let byteCount = Int(outBuf.frameLength) * MemoryLayout<Int16>.size
        return Data(bytes: int16Ptr, count: byteCount)
    }

    private nonisolated func handleCapturedPcm16k(_ pcmData: Data, level: CGFloat) {
        Task { @MainActor [weak self] in
            guard let self, self.isActive, self.micActiveUnsafe else { return }
            let recentlySpoke = Date().timeIntervalSince(self.lastSpeakerPlayDate) < 0.35
            if self.echoGuardUnsafe && recentlySpoke && !self.speakerMutedUnsafe {
                return
            }
            if self.state == .listening && abs(level - self.audioLevel) > 0.06 {
                self.audioLevel = level
            }
            let b64 = pcmData.base64EncodedString()
            self.sendJSON([
                "realtimeInput": [
                    "audio": [
                        "mimeType": "audio/pcm;rate=16000",
                        "data": b64,
                    ],
                ],
            ])
        }
    }

    private func playPcm24k(_ pcm: Data) {
        guard !speakerMutedUnsafe, audioConfigured, let outFmt = playbackFormat else { return }
        let sampleCount = pcm.count / 2
        guard sampleCount > 0,
              let buf = AVAudioPCMBuffer(pcmFormat: outFmt, frameCapacity: AVAudioFrameCount(sampleCount)),
              let floatPtr = buf.floatChannelData?[0] else { return }
        buf.frameLength = AVAudioFrameCount(sampleCount)
        pcm.withUnsafeBytes { raw in
            let samples = raw.bindMemory(to: Int16.self)
            for i in 0..<sampleCount {
                floatPtr[i] = Float(Int16(littleEndian: samples[i])) / 32768.0
            }
        }
        lastSpeakerPlayDate = Date()
        if !playerNode.isPlaying {
            playerNode.play()
        }
        playerNode.scheduleBuffer(buf, completionHandler: nil)
    }

    private func flushPlayback() {
        guard audioConfigured else { return }
        playerNode.stop()
        playerNode.reset()
        playerNode.play()
        lastSpeakerPlayDate = Date.distantPast
    }

    private func teardownAudio() {
        if let observer = routeChangeObserver {
            NotificationCenter.default.removeObserver(observer)
            routeChangeObserver = nil
        }
        if audioEngine.isRunning {
            audioEngine.inputNode.removeTap(onBus: 0)
            playerNode.stop()
            audioEngine.stop()
        }
        if audioConfigured {
            audioEngine.detach(playerNode)
            audioConfigured = false
        }
        inputConverter = nil
        targetInputFormat = nil
        playbackFormat = nil
        let session = AVAudioSession.sharedInstance()
        try? session.setPreferredInput(nil)
        try? session.overrideOutputAudioPort(.none)
        try? session.setActive(false, options: .notifyOthersOnDeactivation)
    }

    private func installRouteChangeObserver() {
        if let observer = routeChangeObserver {
            NotificationCenter.default.removeObserver(observer)
        }
        routeChangeObserver = NotificationCenter.default.addObserver(
            forName: AVAudioSession.routeChangeNotification,
            object: AVAudioSession.sharedInstance(),
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor [weak self] in
                guard let self, self.audioConfigured else { return }
                self.applyPreferredAudioOutputRoute(AVAudioSession.sharedInstance())
            }
        }
    }

    private func applyPreferredAudioOutputRoute(_ session: AVAudioSession) {
        let outputs = session.currentRoute.outputs.map(\.portType)
        let hasWiredOrUsb = outputs.contains { $0 == .headphones || $0 == .usbAudio }
        if !hasWiredOrUsb,
           !Self.prefersBluetoothOutput(for: outputs),
           let btInput = session.availableInputs?.first(where: { $0.portType == .bluetoothHFP })
        {
            try? session.setPreferredInput(btInput)
            try? session.overrideOutputAudioPort(.none)
            return
        }
        if Self.prefersHeadphoneOutput(for: outputs) {
            try? session.overrideOutputAudioPort(.none)
        } else if outputs.contains(.builtInReceiver) {
            try? session.overrideOutputAudioPort(.speaker)
        }
    }

    nonisolated static func prefersBluetoothOutput(for portTypes: [AVAudioSession.Port]) -> Bool {
        portTypes.contains { port in
            switch port {
            case .bluetoothA2DP, .bluetoothHFP, .bluetoothLE:
                return true
            default:
                return false
            }
        }
    }

    nonisolated static func prefersHeadphoneOutput(for portTypes: [AVAudioSession.Port]) -> Bool {
        prefersBluetoothOutput(for: portTypes) || portTypes.contains { port in
            switch port {
            case .headphones, .usbAudio:
                return true
            default:
                return false
            }
        }
    }

    private nonisolated static func computePcm16Level(_ data: Data) -> CGFloat {
        let n = data.count / 2
        if n <= 0 { return 0 }
        var sumSq: Double = 0
        data.withUnsafeBytes { raw in
            let samples = raw.bindMemory(to: Int16.self)
            for i in 0..<n {
                let norm = Double(Int16(littleEndian: samples[i])) / 32768.0
                sumSq += norm * norm
            }
        }
        let rms = sqrt(sumSq / Double(n))
        return CGFloat(min(1.0, max(0.0, rms * 5.2)))
    }

    private static func appendTranscript(_ existing: String, delta: String, maxChars: Int) -> String {
        guard !delta.isEmpty else { return existing }
        let noSpaceBefore = delta.first.map { $0.isWhitespace || ".,!?;:)]'\"".contains($0) } ?? false
        let noSpaceAfter = existing.last.map { $0.isWhitespace || "¡¿(['\"".contains($0) } ?? false
        var combined = (existing.isEmpty || noSpaceBefore || noSpaceAfter) ? (existing + delta) : "\(existing) \(delta)"
        if combined.count > maxChars {
            combined = String(combined.suffix(maxChars)).trimmingCharacters(in: .whitespaces)
        }
        return combined
    }
}
