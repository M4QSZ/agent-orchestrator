import AVFoundation
import SwiftUI

/// Escáner nativo de códigos QR (`AVCaptureSession` + `.qr`) sin dependencias externas,
/// con respaldo automático a búsqueda Wi-Fi y código manual si no hay cámara disponible.
struct QrScannerSheetView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.dismiss) private var dismiss
    @State private var cameraError: String?

    var body: some View {
        ZStack {
            CockpitTheme.bg.ignoresSafeArea()

            if let err = cameraError {
                VStack(spacing: 14) {
                    Image(systemName: "qrcode.viewfinder")
                        .font(.system(size: 40))
                        .foregroundColor(CockpitTheme.muted)
                    Text(uiText("QR scanner unavailable", "Escáner QR no disponible"))
                        .font(.system(size: 18, weight: .bold))
                        .foregroundColor(CockpitTheme.ink)
                    Text(err)
                        .font(.system(size: 13))
                        .foregroundColor(CockpitTheme.muted)
                        .multilineTextAlignment(.center)
                        .padding(.horizontal, 24)

                    Button {
                        dismiss()
                        store.scanLan()
                    } label: {
                        Text(uiText("Search Wi-Fi", "Buscar en Wi-Fi"))
                            .font(.system(size: 14, weight: .bold))
                            .foregroundColor(CockpitTheme.primaryFg)
                            .frame(maxWidth: .infinity)
                            .frame(height: 46)
                            .background(CockpitTheme.primaryBg)
                            .cornerRadius(12)
                    }
                    .padding(.horizontal, 24)

                    Button {
                        dismiss()
                        store.openManualPairing()
                    } label: {
                        Text(uiText("Enter code manually", "Usar código manual"))
                            .font(.system(size: 14, weight: .medium))
                            .foregroundColor(CockpitTheme.ink)
                            .frame(maxWidth: .infinity)
                            .frame(height: 46)
                            .background(CockpitTheme.elevated)
                            .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                            .cornerRadius(12)
                    }
                    .padding(.horizontal, 24)
                }
            } else {
                QrCameraPreview { code in
                    handleScannedCode(code)
                } onFailure: { reason in
                    cameraError = reason
                }
                .ignoresSafeArea()

                VStack {
                    HStack {
                        Spacer()
                        Button {
                            dismiss()
                        } label: {
                            Image(systemName: "xmark")
                                .font(.system(size: 15, weight: .bold))
                                .foregroundColor(CockpitTheme.ink)
                                .frame(width: 36, height: 36)
                                .background(CockpitTheme.popoverBg.opacity(0.85))
                                .clipShape(Circle())
                        }
                        .padding()
                    }
                    Spacer()
                    RoundedRectangle(cornerRadius: 20)
                        .stroke(CockpitTheme.accent, lineWidth: 2.5)
                        .frame(width: 240, height: 240)
                    Spacer()
                    Text(uiText("Point the camera at the QR code under Devices in Cockpit Desktop", "Apunta al QR de Cockpit Desktop › Equipos"))
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundColor(CockpitTheme.ink)
                        .padding(.horizontal, 16)
                        .padding(.vertical, 10)
                        .background(CockpitTheme.popoverBg.opacity(0.85))
                        .cornerRadius(12)
                        .padding(.bottom, 36)
                }
            }
        }
    }

    private func handleScannedCode(_ raw: String) {
        dismiss()
        if let payload = PairingHelpers.parsePairing(raw) {
            store.pendingQrPayload = payload
        } else {
            store.errorAlert = (uiText("Unrecognized QR code", "QR no reconocido"), uiText("This isn’t a Cockpit pairing QR code.", "El código escaneado no es un QR de emparejamiento de Cockpit."))
        }
    }
}

private struct QrCameraPreview: UIViewControllerRepresentable {
    let onCode: (String) -> Void
    let onFailure: (String) -> Void

    func makeUIViewController(context: Context) -> QrScannerController {
        let vc = QrScannerController()
        vc.onCode = onCode
        vc.onFailure = onFailure
        return vc
    }

    func updateUIViewController(_ uiViewController: QrScannerController, context: Context) {}
}

private final class QrScannerController: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
    var onCode: ((String) -> Void)?
    var onFailure: ((String) -> Void)?
    private let session = AVCaptureSession()
    private var previewLayer: AVCaptureVideoPreviewLayer?
    private var didEmit = false

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        guard let device = AVCaptureDevice.default(for: .video),
              let input = try? AVCaptureDeviceInput(device: device),
              session.canAddInput(input) else {
            onFailure?(uiText("Couldn’t access the camera on this device.", "No se pudo acceder a la cámara en este dispositivo."))
            return
        }
        session.addInput(input)
        let output = AVCaptureMetadataOutput()
        guard session.canAddOutput(output) else {
            onFailure?(uiText("The QR scanner isn’t available.", "El lector de códigos QR no está disponible."))
            return
        }
        session.addOutput(output)
        output.setMetadataObjectsDelegate(self, queue: DispatchQueue.main)
        output.metadataObjectTypes = [.qr]

        let preview = AVCaptureVideoPreviewLayer(session: session)
        preview.videoGravity = .resizeAspectFill
        preview.frame = view.layer.bounds
        view.layer.addSublayer(preview)
        previewLayer = preview

        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            self?.session.startRunning()
        }
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        previewLayer?.frame = view.layer.bounds
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        if session.isRunning {
            DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                self?.session.stopRunning()
            }
        }
    }

    func metadataOutput(
        _ output: AVCaptureMetadataOutput,
        didOutput metadataObjects: [AVMetadataObject],
        from connection: AVCaptureConnection
    ) {
        guard !didEmit,
              let obj = metadataObjects.first as? AVMetadataMachineReadableCodeObject,
              let raw = obj.stringValue, !raw.isEmpty else { return }
        didEmit = true
        session.stopRunning()
        onCode?(raw)
    }
}
