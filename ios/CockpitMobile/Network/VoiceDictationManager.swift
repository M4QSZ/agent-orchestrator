import AVFoundation
import Foundation
import Speech

/// Dictado de voz nativo de iOS (`SFSpeechRecognizer` + `AVAudioEngine`) para dictar prompts
/// directamente al compositor, equivalente a `RecognizerIntent` en Android.
@MainActor
final class VoiceDictationManager: ObservableObject {
    @Published var isRecording = false
    @Published var errorMessage: String?

    private let audioEngine = AVAudioEngine()
    private var recognitionRequest: SFSpeechAudioBufferRecognitionRequest?
    private var recognitionTask: SFSpeechRecognitionTask?
    private let speechRecognizer = SFSpeechRecognizer(locale: Locale.current)
        ?? SFSpeechRecognizer(locale: Locale(identifier: "es-ES"))

    func toggleRecording(onTranscript: @escaping (String) -> Void) {
        if isRecording {
            stopRecording()
            return
        }
        requestPermissionsAndStart(onTranscript: onTranscript)
    }

    private func requestPermissionsAndStart(onTranscript: @escaping (String) -> Void) {
        SFSpeechRecognizer.requestAuthorization { [weak self] authStatus in
            Task { @MainActor [weak self] in
                guard let self else { return }
                guard authStatus == .authorized else {
                    self.errorMessage = "Activa Reconocimiento de Voz en Ajustes para dictar."
                    return
                }
                AVAudioSession.sharedInstance().requestRecordPermission { [weak self] granted in
                    Task { @MainActor [weak self] in
                        guard let self else { return }
                        guard granted else {
                            self.errorMessage = "Activa el permiso de Micrófono en Ajustes para dictar."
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
            errorMessage = "Dictado de voz no disponible en este dispositivo."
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
            inputNode.installTap(onBus: 0, bufferSize: 1024, format: format) { buffer, _ in
                request.append(buffer)
            }

            audioEngine.prepare()
            try audioEngine.start()
            isRecording = true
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
            errorMessage = "No se pudo iniciar el micrófono: \(error.localizedDescription)"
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
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }
}
