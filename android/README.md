# Cockpit Mobile (Android — Kotlin)

Native Cockpit companion app for **Android 8.0+ (API 26+)** in 1:1 parity with the iOS client (`ios/`), built with native Android Views and a single permissive third-party library (`com.google.zxing:core:3.5.3`, Apache-2.0) for offline QR decoding with zero Google Play Services dependency.

## Features
- **Cockpit Mesh E2EE v1 (`MeshCrypto.kt`):** AES-256-GCM encryption with AAD and anti-replay protection, 100% interoperable with `crates/runtime/src/mesh_crypto.rs`.
- **Seamless Wi-Fi LAN ↔ 4G Relay Switching:** Uses local LAN (`TCP 47823` / `UDP 47824`) when on the same Wi-Fi network and falls back to your HTTPS Cloudflare Relay over 4G/LTE.
- **Transport Security Note:** `android:usesCleartextTraffic="true"` is enabled in `AndroidManifest.xml` solely so the app can reach dynamic local LAN IPs (`192.168.x.x`, `10.x.x.x`, `172.16.x.x`) over HTTP, because Android's `network_security_config.xml` does not support CIDR ranges or IP wildcards. All paired Mesh payloads over LAN and 4G are end-to-end encrypted (`AES-256-GCM`), and external Live Voice / Relay connections enforce strict TLS hostname verification.
- **Native QR Scanner (`QrScannerActivity.kt`):** Camera2 + ZXing offline QR scanner (works on sideloaded APKs and devices without GMS).
- **Live Voice & Inline Dictation (`CockpitLiveVoice.kt`, `LiveVoiceWebSocket.kt`):** Bidirectional Gemini Live BYOK audio (`AudioRecord`/`AudioTrack` + hardware AEC + RFC 6455 TLS WebSocket with hostname/SNI verification), reactive inline dictation, and an adaptive Send/Voice composer button.
- **18 Themes + Monochrome Mode + On-Device BYOK AI:** Syncs visual theme with desktop and supports direct OpenRouter/Gemini chat without a connected PC.

## Build & Install
Prerequisites: JDK 17, Android SDK (`compileSdk 36`), and Gradle 8.13+.

```bash
cd android
./gradlew assembleDebug
# Or with system Gradle 8.13+:
gradle assembleDebug
```

Debug APK output: `android/app/build/outputs/apk/debug/app-debug.apk`.
For signed release builds, configure your own keystore in `android/app/build.gradle.kts` (never commit keystores or signing passwords).
