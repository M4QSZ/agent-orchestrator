import AVFoundation
import Foundation
import Speech
import UIKit

/// Dictado de voz nativo de iOS (`SFSpeechRecognizer` + `AVAudioEngine`) para dictar prompts
/// directamente al compositor con nivel RMS en tiempo real y feedback háptico.
@MainActor
final class VoiceDictationManager: ObservableObject {
    @Published var isRecording = false
    @Published var audioLevel: CGFloat = 0
    @Published var errorMessage: String? {
        didSet { if errorMessage != nil { IncidentReports.shared.record(.voice) } }
    }

    private let audioEngine = AVAudioEngine()
    private var recognitionRequest: SFSpeechAudioBufferRecognitionRequest?
    private var recognitionTask: SFSpeechRecognitionTask?
    private let speechRecognizer = SFSpeechRecognizer(locale: Locale.current)
        ?? SFSpeechRecognizer(locale: Locale(identifier: "es-ES"))

    func toggleRecording(onTranscript: @escaping (String) -> Void) {
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
        if isRecording {
            stopRecording()
            return
        }
        errorMessage = nil
        requestPermissionsAndStart(onTranscript: onTranscript)
    }

    private func requestPermissionsAndStart(onTranscript: @escaping (String) -> Void) {
        SFSpeechRecognizer.requestAuthorization { [weak self] authStatus in
            Task { @MainActor [weak self] in
                guard let self else { return }
                guard authStatus == .authorized else {
                    self.errorMessage = uiText("Enable Speech Recognition in Settings to dictate.", "Activa Reconocimiento de Voz en Ajustes para dictar.")
                    return
                }
                AVAudioSession.sharedInstance().requestRecordPermission { [weak self] granted in
                    Task { @MainActor [weak self] in
                        guard let self else { return }
                        guard granted else {
                            self.errorMessage = uiText("Allow microphone access in Settings to dictate.", "Activa el permiso de Micrófono en Ajustes para dictar.")
                            return
                        }
                        self.startSession(onTranscript: onTranscript)
                    }
                }
            }
        }
    }

    private func startSession(onTranscript: @escaping (String) -> Void) {
        stopRecording()
        guard let recognizer = speechRecognizer, recognizer.isAvailable else {
            errorMessage = uiText("Dictation isn’t available on this device.", "Dictado de voz no disponible en este dispositivo.")
            return
        }
        do {
            let session = AVAudioSession.sharedInstance()
            try session.setCategory(.record, mode: .measurement, options: .duckOthers)
            try session.setActive(true, options: .notifyOthersOnDeactivation)

            let request = SFSpeechAudioBufferRecognitionRequest()
            request.shouldReportPartialResults = true
            recognitionRequest = request

            let inputNode = audioEngine.inputNode
            let format = inputNode.outputFormat(forBus: 0)
            inputNode.removeTap(onBus: 0)
            inputNode.installTap(onBus: 0, bufferSize: 1024, format: format) { [weak self] buffer, _ in
                request.append(buffer)
                let lvl = Self.computeBufferLevel(buffer)
                Task { @MainActor [weak self] in
                    guard let self, self.isRecording else { return }
                    if abs(lvl - self.audioLevel) > 0.04 {
                        self.audioLevel = lvl
                    }
                }
            }

            audioEngine.prepare()
            try audioEngine.start()
            isRecording = true
            audioLevel = 0.12
            errorMessage = nil

            recognitionTask = recognizer.recognitionTask(with: request) { [weak self] result, error in
                Task { @MainActor [weak self] in
                    guard let self else { return }
                    if let result {
                        let spoken = result.bestTranscription.formattedString
                        if !spoken.isEmpty {
                            onTranscript(spoken)
                        }
                        if result.isFinal {
                            self.stopRecording()
                        }
                    }
                    if error != nil {
                        self.stopRecording()
                    }
                }
            }
        } catch {
            errorMessage = uiText("Couldn’t start the microphone: \(error.localizedDescription)", "No se pudo iniciar el micrófono: \(error.localizedDescription)")
            stopRecording()
        }
    }

    func stopRecording() {
        if audioEngine.isRunning {
            audioEngine.stop()
            audioEngine.inputNode.removeTap(onBus: 0)
        }
        recognitionRequest?.endAudio()
        recognitionRequest = nil
        recognitionTask?.cancel()
        recognitionTask = nil
        isRecording = false
        audioLevel = 0
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }

    private nonisolated static func computeBufferLevel(_ buffer: AVAudioPCMBuffer) -> CGFloat {
        guard let ch = buffer.floatChannelData?[0] else { return 0 }
        let n = Int(buffer.frameLength)
        if n <= 0 { return 0 }
        var sumSq: Float = 0
        for i in 0..<n {
            let s = ch[i]
            sumSq += s * s
        }
        let rms = sqrt(sumSq / Float(n))
        return CGFloat(min(1.0, max(0.0, rms * 6.0)))
    }
}
