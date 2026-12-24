import CryptoKit
import Foundation
import Security

/// Cifrado extremo a extremo Cockpit Mesh v1 (AES-256-GCM) 100% interoperable con
/// `crates/runtime/src/mesh_crypto.rs` y `android/.../MeshCrypto.kt`.
///
/// Formato de sobre en tránsito (`POST /v1/mesh`):
/// - Solicitud: `{"v":1, "dev":"<device_id>", "ts":<epoch>, "nonce":"<b64u>", "ct":"<b64u>"}`
/// - AAD solicitud: `"cockpit-mesh-v1:req:<node_id>:<device_id>:<ts>:<nonce>"`
/// - AAD respuesta: `"cockpit-mesh-v1:res:<node_id>:<device_id>:<ts>:<req_nonce>"`
/// - `ct` contiene `ciphertext || tag(16 bytes)` igual que `aes-gcm` en Rust y JCE en Android.
enum MeshCrypto {
    static let version = 1
    private static let tagSize = 16
    private static let nonceSize = 12
    private static let maxSkewSeconds: Int64 = 300

    struct MeshResponse {
        let status: Int
        let contentType: String
        let body: String?
        let bodyB64: String?
        let etag: String?
    }

    enum CryptoError: LocalizedError {
        case invalidKey
        case invalidEnvelope
        case invalidTimestamp
        case authenticationFailed

        var errorDescription: String? {
            switch self {
            case .invalidKey: return uiText("Invalid Cockpit Mesh key (expected 32 bytes).", "Clave Cockpit Mesh inválida (se esperaban 32 bytes).")
            case .invalidEnvelope: return uiText("Invalid Cockpit Mesh E2EE envelope.", "Sobre E2EE Cockpit Mesh inválido.")
            case .invalidTimestamp: return uiText("E2EE response timestamp outside the allowed range (±300 s).", "Timestamp de respuesta E2EE fuera de ventana (±300 s).")
            case .authenticationFailed: return uiText("Cockpit Mesh AES-256-GCM authentication failed.", "Falló la autenticación AES-256-GCM de Cockpit Mesh.")
            }
        }
    }

    static func encodeB64Url(_ data: Data) -> String {
        data.base64EncodedString()
            .replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
    }

    static func decodeB64Url(_ text: String) -> Data? {
        var b64 = text
            .replacingOccurrences(of: "-", with: "+")
            .replacingOccurrences(of: "_", with: "/")
        let rem = b64.count % 4
        if rem > 0 {
            b64.append(String(repeating: "=", count: 4 - rem))
        }
        return Data(base64Encoded: b64)
    }

    private static func randomBytes(_ count: Int) -> Data {
        var bytes = [UInt8](repeating: 0, count: count)
        _ = SecRandomCopyBytes(kSecRandomDefault, count, &bytes)
        return Data(bytes)
    }

    private static func symmetricKey(from b64u: String) throws -> SymmetricKey {
        guard let raw = decodeB64Url(b64u), raw.count == 32 else {
            throw CryptoError.invalidKey
        }
        return SymmetricKey(data: raw)
    }

    static func reqAad(nodeId: String, deviceId: String, ts: Int64, nonce: String) -> Data {
        Data("cockpit-mesh-v1:req:\(nodeId):\(deviceId):\(ts):\(nonce)".utf8)
    }

    static func resAad(nodeId: String, deviceId: String, ts: Int64, reqNonce: String) -> Data {
        Data("cockpit-mesh-v1:res:\(nodeId):\(deviceId):\(ts):\(reqNonce)".utf8)
    }

    static func sealRequest(
        meshKeyB64: String,
        nodeId: String,
        deviceId: String,
        token: String,
        method: String,
        path: String,
        body: [String: Any]?,
        ifNoneMatch: String? = nil
    ) throws -> (reqNonce: String, envelopeData: Data) {
        let key = try symmetricKey(from: meshKeyB64)
        let ts = Int64(Date().timeIntervalSince1970)
        var inner: [String: Any] = [
            "method": method,
            "path": path,
            "token": token,
        ]
        if let body {
            inner["body"] = body
        }
        if let ifNoneMatch, !ifNoneMatch.isEmpty {
            inner["if_none_match"] = ifNoneMatch
        }
        let plaintext = try JSONSerialization.data(withJSONObject: inner, options: [])
        let nonceData = randomBytes(nonceSize)
        let nonce = try AES.GCM.Nonce(data: nonceData)
        let aad = reqAad(nodeId: nodeId, deviceId: deviceId, ts: ts, nonce: encodeB64Url(nonceData))
        let sealed = try AES.GCM.seal(plaintext, using: key, nonce: nonce, authenticating: aad)

        var combinedCt = Data()
        combinedCt.append(sealed.ciphertext)
        combinedCt.append(sealed.tag)

        let reqNonce = encodeB64Url(nonceData)
        let envelope: [String: Any] = [
            "v": version,
            "dev": deviceId,
            "ts": ts,
            "nonce": reqNonce,
            "ct": encodeB64Url(combinedCt),
        ]
        let envelopeData = try JSONSerialization.data(withJSONObject: envelope, options: [])
        return (reqNonce, envelopeData)
    }

    static func openResponse(
        meshKeyB64: String,
        nodeId: String,
        deviceId: String,
        reqNonce: String,
        envelope: [String: Any]
    ) throws -> MeshResponse {
        guard let v = envelope["v"] as? Int, v == version,
              let tsNum = envelope["ts"] as? NSNumber,
              let nonceStr = envelope["nonce"] as? String,
              let ctStr = envelope["ct"] as? String else {
            throw CryptoError.invalidEnvelope
        }
        let ts = tsNum.int64Value
        let now = Int64(Date().timeIntervalSince1970)
        if abs(now - ts) > maxSkewSeconds {
            throw CryptoError.invalidTimestamp
        }
        guard let nonceData = decodeB64Url(nonceStr), nonceData.count == nonceSize,
              let combined = decodeB64Url(ctStr), combined.count >= tagSize else {
            throw CryptoError.invalidEnvelope
        }
        let key = try symmetricKey(from: meshKeyB64)
        let ciphertext = combined.prefix(combined.count - tagSize)
        let tag = combined.suffix(tagSize)
        let nonce = try AES.GCM.Nonce(data: nonceData)
        let sealedBox = try AES.GCM.SealedBox(nonce: nonce, ciphertext: ciphertext, tag: tag)
        let aad = resAad(nodeId: nodeId, deviceId: deviceId, ts: ts, reqNonce: reqNonce)

        let plaintext: Data
        do {
            plaintext = try AES.GCM.open(sealedBox, using: key, authenticating: aad)
        } catch {
            throw CryptoError.authenticationFailed
        }

        guard let obj = try JSONSerialization.jsonObject(with: plaintext) as? [String: Any] else {
            throw CryptoError.invalidEnvelope
        }
        let status = (obj["status"] as? NSNumber)?.intValue ?? 500
        let contentType = (obj["content_type"] as? String) ?? "application/json"
        let body = obj["body"] as? String
        let bodyB64 = obj["body_b64"] as? String
        let etag = obj["etag"] as? String
        return MeshResponse(status: status, contentType: contentType, body: body, bodyB64: bodyB64, etag: etag)
    }
}
