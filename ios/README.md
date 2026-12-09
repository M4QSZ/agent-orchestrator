# Cockpit Mobile (iOS — Swift / SwiftUI)

Native Cockpit companion app for **iPhone and iPad (iOS 16+)** in 1:1 parity with the Android client (`android/`), with zero third-party dependencies (Apple frameworks only: `SwiftUI`, `CryptoKit`, `Security`, `AVFoundation`, `Speech`, `URLSession`).

For maintainers, see the [TestFlight release guide](TESTFLIGHT.md) to sign and upload the native app from GitHub Actions.

## Features
- **Cockpit Mesh E2EE v1 (`MeshCrypto.swift`):** AES-256-GCM encryption with AAD and anti-replay protection, 100% interoperable with `crates/runtime/src/mesh_crypto.rs`.
- **Seamless Wi-Fi LAN ↔ 4G Relay Switching (`CockpitTransport.swift`):** Uses local LAN (`192.168.x.x:47823`) at home and automatically falls back to your HTTPS Cloudflare Relay over 4G/LTE.
- **Full Pairing Flow:** Native QR scanner (`AVFoundation`), UDP LAN auto-discovery (`255.255.255.255:47824`), manual 8-digit pairing code, and PC-to-PC linking (`/v1/peer-link/propose`).
- **Keychain Storage (`PrivateStore.swift`):** Credentials, Mesh keys, offline outbox queue, and optional on-device BYOK API keys stored in the iOS Keychain.
- **Live Chat, Simple/Pro Modes & 18 Themes:** Markdown with copyable code blocks, authenticated image attachments, reasoning/tool steps, subagents, modified files, effort slider, permissions, live steering (`/v1/steer`), and interactive agent requests.
- **Live Voice & Inline Dictation (`LiveVoiceManager.swift`, `VoiceDictationManager.swift`):** Bidirectional Gemini Live BYOK audio (`AVAudioEngine` + `URLSessionWebSocketTask`), reactive inline voice dictation (`SFSpeechRecognizer`), and an adaptive Send/Voice composer button.
- **On-Device BYOK AI (`CockpitLocalAi.swift`):** Use OpenRouter or Gemini directly from your phone without a connected desktop.

## Generate & Build on macOS
```bash
brew install xcodegen
cd ios
xcodegen generate
open CockpitMobile.xcodeproj
```

Unsigned Simulator build check from the terminal (CI / verification):
```bash
xcodebuild -project CockpitMobile.xcodeproj \
  -scheme CockpitMobile \
  -destination 'generic/platform=iOS Simulator' \
  CODE_SIGNING_ALLOWED=NO build
```
