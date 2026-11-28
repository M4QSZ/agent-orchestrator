# Cockpit Mobile (iOS — Swift / SwiftUI)

Cliente nativo de Cockpit para **iPhone y iPad (iOS 16+)** en paridad 1:1 con el cliente nativo de Android (`android/`), sin dependencias de terceros (solo frameworks de Apple: `SwiftUI`, `CryptoKit`, `Security`, `AVFoundation`, `Speech`, `URLSession`).

## Capacidades incluidas (paridad 1:1 con Android)
- **Cockpit Mesh E2EE v1 (`MeshCrypto.swift`)**: Cifrado AES-256-GCM con AAD y protección anti-replay 100% interoperable con `crates/runtime/src/mesh_crypto.rs`.
- **Conmutación invisible Wi-Fi LAN ↔ 4G Relay (`CockpitTransport.swift`)**: Usa LAN local (`192.168.x.x:47823`) cuando estás en casa y cambia automáticamente al relay HTTPS en 4G.
- **Emparejamiento completo**: Escáner QR nativo (`AVFoundation`), auto-descubrimiento UDP en Wi-Fi (`255.255.255.255:47824`), código manual de 8 dígitos y enlace PC-a-PC (`/v1/peer-link/propose`).
- **Keychain seguro (`PrivateStore.swift`)**: Credenciales, claves Mesh, cola offline (`outbox`) y clave opcional de IA en teléfono cifradas en iOS Keychain.
- **Chat en vivo + Modo Sencillo / Modo Programador**: Markdown + bloques de código copiables, adjuntos de imagen autenticados, pensamientos/pasos, subagentes, archivos modificados, deslizador táctil de ritmo/esfuerzo, permisos, cuotas en vivo, guía en vivo (`/v1/steer`) y solicitudes interactivas del agente (incluyendo portapapeles).
- **Dictado de voz nativo (`VoiceDictationManager.swift`)** vía `SFSpeechRecognizer`.
- **IA directa en el teléfono (`CockpitLocalAi.swift`)** sin PC (OpenRouter / Gemini).

## Cómo generar y compilar en macOS
```bash
brew install xcodegen
cd ios
xcodegen generate
open CockpitMobile.xcodeproj
```

Para compilar sin firmar desde terminal (verificación CI / simulador):
```bash
xcodebuild -project CockpitMobile.xcodeproj \
  -scheme CockpitMobile \
  -destination 'generic/platform=iOS Simulator' \
  CODE_SIGNING_ALLOWED=NO build
```
