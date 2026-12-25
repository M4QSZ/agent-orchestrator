import Foundation
import UIKit

/// Capa de transporte HTTP + cifrado Cockpit Mesh (AES-256-GCM), conmutación invisible
/// Wi-Fi LAN ↔ 4G Relay, emparejamiento multi-ruta y descarga segura de adjuntos.
final class CockpitTransport {
    enum TransportError: LocalizedError {
        case meshNotSupported
        case httpError(code: Int, message: String)
        case invalidURL
        case unreachable(String)

        var errorDescription: String? {
            switch self {
            case .meshNotSupported: return uiText("Host does not support /v1/mesh", "Host sin /v1/mesh")
            case .httpError(_, let msg): return msg
            case .invalidURL: return uiText("Invalid device address.", "Dirección de equipo no válida.")
            case .unreachable(let msg): return msg
            }
        }
    }

    private let stateLock = NSLock()
    private var _activeEndpoint: String = ""
    private var _activeTransportTag: String = ""
    var forceRelayNodeUrls: Set<String> = []
    private var _lastLanProbeDate: Date = .distantPast
    private let attachmentCache: NSCache<NSString, UIImage> = {
        let c = NSCache<NSString, UIImage>()
        c.countLimit = 24
        c.totalCostLimit = 24 * 1024 * 1024
        return c
    }()

    var activeEndpoint: String {
        stateLock.lock(); defer { stateLock.unlock() }
        return _activeEndpoint
    }
    var activeTransportTag: String {
        stateLock.lock(); defer { stateLock.unlock() }
        return _activeTransportTag
    }
    var isUsingRelay: Bool { activeEndpoint.hasPrefix("https://") }

    private func setActiveEndpoint(_ endpoint: String, tag: String) {
        stateLock.lock(); defer { stateLock.unlock() }
        _activeEndpoint = endpoint
        _activeTransportTag = tag
    }

    private func getLastLanProbeDate() -> Date {
        stateLock.lock(); defer { stateLock.unlock() }
        return _lastLanProbeDate
    }

    private func setLastLanProbeDate(_ date: Date) {
        stateLock.lock(); defer { stateLock.unlock() }
        _lastLanProbeDate = date
    }

    func resetForNode(_ node: Node) {
        let useRelay = forceRelayNodeUrls.contains(node.url) && !node.remoteUrl.isEmpty
        let ep = useRelay ? node.remoteUrl : node.url
        setActiveEndpoint(ep, tag: Self.transportLabel(endpoint: ep, target: node))
        setLastLanProbeDate(.distantPast)
    }

    static func isPrivateLanIpv4(_ host: String) -> Bool {
        let parts = host.split(separator: ".")
        guard parts.count == 4 else { return false }
        let octets = parts.compactMap { Int($0) }
        guard octets.count == 4, octets.allSatisfy({ (0...255).contains($0) }) else { return false }
        return octets[0] == 10
            || (octets[0] == 192 && octets[1] == 168)
            || (octets[0] == 172 && (16...31).contains(octets[1]))
    }

    /// Valida direcciones LAN RFC1918 (`http://192.168.x.x:47823`) u orígenes remotos HTTPS.
    static func validNode(_ text: String) -> String? {
        var raw = text.trimmingCharacters(in: .whitespacesAndNewlines)
        while raw.hasSuffix("/") { raw.removeLast() }
        guard !raw.isEmpty else { return nil }
        if !raw.contains("://") {
            let hostPart = raw.split(separator: ":").first.map(String.init)?.split(separator: "/").first.map(String.init)?.lowercased() ?? ""
            if isPrivateLanIpv4(hostPart) {
                raw = "http://\(raw)"
            } else if hostPart.contains(".") {
                raw = "https://\(raw)"
            } else {
                return nil
            }
        }
        guard let comps = URLComponents(string: raw),
              let scheme = comps.scheme?.lowercased(),
              let host = comps.host?.lowercased(),
              comps.user == nil, comps.password == nil,
              comps.query == nil, comps.fragment == nil else {
            return nil
        }
        if let port = comps.port, !(1...65535).contains(port) { return nil }
        switch scheme {
        case "https":
            guard host.contains("."), !host.hasPrefix("."), !host.hasSuffix("."), !host.contains("..") else {
                return nil
            }
            var cleanPath = comps.path
            while cleanPath.hasSuffix("/") { cleanPath.removeLast() }
            if !cleanPath.isEmpty {
                guard cleanPath.range(of: #"^/n/[A-Za-z0-9_-]{4,64}$"#, options: .regularExpression) != nil else {
                    return nil
                }
            }
            let portPart = (comps.port != nil && comps.port != 443) ? ":\(comps.port!)" : ""
            return "https://\(host)\(portPart)\(cleanPath)"
        case "http":
            guard isPrivateLanIpv4(host), comps.path.isEmpty || comps.path == "/" else { return nil }
            let port = comps.port ?? 47823
            return "http://\(host):\(port)"
        default:
            return nil
        }
    }

    static func transportLabel(endpoint: String, target: Node) -> String {
        let net = endpoint.hasPrefix("http://") ? "Wi-Fi" : "4G"
        return target.hasMeshE2ee ? "Mesh · \(net)" : net
    }

    static func isNetworkUnreachable(_ error: Error) -> Bool {
        let ns = error as NSError
        if ns.domain == NSURLErrorDomain {
            let codes: Set<Int> = [
                NSURLErrorTimedOut,
                NSURLErrorCannotFindHost,
                NSURLErrorCannotConnectToHost,
                NSURLErrorNetworkConnectionLost,
                NSURLErrorDNSLookupFailed,
                NSURLErrorNotConnectedToInternet,
            ]
            return codes.contains(ns.code)
        }
        return false
    }

    static func friendlyPairError(_ error: Error) -> String {
        if isNetworkUnreachable(error) {
            return uiText("Couldn’t reach your PC. Check that both devices are on the same Wi-Fi network and the firewall allows port 47823.", "No se pudo conectar con la PC. Verifica que ambos estén en el mismo Wi-Fi y que el firewall permita el puerto 47823.")
        }
        let msg = error.localizedDescription.trimmingCharacters(in: .whitespacesAndNewlines)
        return msg.isEmpty ? uiText("Couldn’t pair. Generate a new QR code and try again.", "No se pudo emparejar. Genera un nuevo QR e inténtalo otra vez.") : msg
    }

    static func shortNetError(_ error: Error) -> String {
        if isNetworkUnreachable(error) { return uiText("PC unreachable", "PC inalcanzable") }
        let msg = error.localizedDescription.trimmingCharacters(in: .whitespacesAndNewlines)
        return msg.isEmpty ? uiText("retrying…", "reintentando…") : String(msg.prefix(36))
    }

    struct ConditionalResult {
        let notModified: Bool
        let etag: String?
        let json: [String: Any]
    }

    func callNode(target: Node, path: String, body: [String: Any]? = nil) async throws -> [String: Any] {
        do {
            return try await callWithFailover(target: target, path: path, body: body, ifNoneMatch: nil).json
        } catch {
            if !Task.isCancelled && (error as? URLError)?.code != .cancelled {
                IncidentReports.shared.record(.transport)
            }
            throw error
        }
    }

    func callNodeConditional(target: Node, path: String, ifNoneMatch: String?) async throws -> ConditionalResult {
        do {
            return try await callWithFailover(target: target, path: path, body: nil, ifNoneMatch: ifNoneMatch)
        } catch {
            if !Task.isCancelled && (error as? URLError)?.code != .cancelled {
                IncidentReports.shared.record(.transport)
            }
            throw error
        }
    }

    private func callWithFailover(
        target: Node,
        path: String,
        body: [String: Any]?,
        ifNoneMatch: String?
    ) async throws -> ConditionalResult {
        let hasRelay = !target.remoteUrl.isEmpty && target.remoteUrl.lowercased() != target.url.lowercased()
        let now = Date()
        let currentEndpoint = activeEndpoint
        let isLongPoll = body == nil && path.contains("wait=")
        let probePath = isLongPoll ? (path.split(separator: "?").first.map(String.init) ?? path) : path
        // Never stall interactive POST actions (/v1/prompt, /v1/stop, /v1/thread/config) on a 1.8s LAN re-probe while on 4G.
        let preferRelay = hasRelay
            && currentEndpoint == target.remoteUrl
            && (body != nil || now.timeIntervalSince(getLastLanProbeDate()) < 60.0)
        let relayTimeout: TimeInterval = isLongPoll ? 15.0 : 5.5

        func send(to endpoint: String, reqPath: String, timeoutSec: TimeInterval) async throws -> ConditionalResult {
            try Task.checkCancellation()
            if target.hasMeshE2ee {
                do {
                    return try await callMeshConditional(
                        endpoint: endpoint,
                        target: target,
                        path: reqPath,
                        body: body,
                        ifNoneMatch: ifNoneMatch,
                        timeout: timeoutSec
                    )
                } catch TransportError.meshNotSupported {
                    try Task.checkCancellation()
                    return try await callPlainConditional(
                        url: endpoint,
                        path: reqPath,
                        token: target.token,
                        body: body,
                        ifNoneMatch: ifNoneMatch,
                        timeout: timeoutSec
                    )
                }
            }
            return try await callPlainConditional(
                url: endpoint,
                path: reqPath,
                token: target.token,
                body: body,
                ifNoneMatch: ifNoneMatch,
                timeout: timeoutSec
            )
        }

        if forceRelayNodeUrls.contains(target.url) && hasRelay {
            let res = try await send(to: target.remoteUrl, reqPath: path, timeoutSec: isLongPoll ? 15.0 : 6.5)
            setActiveEndpoint(target.remoteUrl, tag: Self.transportLabel(endpoint: target.remoteUrl, target: target))
            return res
        }

        if preferRelay {
            do {
                let res = try await send(to: target.remoteUrl, reqPath: path, timeoutSec: relayTimeout)
                setActiveEndpoint(target.remoteUrl, tag: Self.transportLabel(endpoint: target.remoteUrl, target: target))
                return res
            } catch {
                setLastLanProbeDate(now)
                let res = try await send(to: target.url, reqPath: probePath, timeoutSec: 2.0)
                setActiveEndpoint(target.url, tag: Self.transportLabel(endpoint: target.url, target: target))
                return res
            }
        }

        let probingFromRelay = hasRelay && currentEndpoint == target.remoteUrl
        if probingFromRelay {
            setLastLanProbeDate(now)
        }
        do {
            // URLRequest.timeoutInterval bounds total read time on iOS: never apply 1.8s to a live ?wait=8 long-poll.
            let lanReqPath = probingFromRelay ? probePath : path
            let lanTimeout: TimeInterval
            if probingFromRelay {
                lanTimeout = 1.8
            } else if isLongPoll {
                lanTimeout = 15.0
            } else {
                lanTimeout = (hasRelay && target.url.hasPrefix("http://")) ? 1.8 : 4.5
            }
            let res = try await send(to: target.url, reqPath: lanReqPath, timeoutSec: lanTimeout)
            setActiveEndpoint(target.url, tag: Self.transportLabel(endpoint: target.url, target: target))
            return res
        } catch {
            if Self.isNetworkUnreachable(error) && hasRelay {
                let res = try await send(to: target.remoteUrl, reqPath: path, timeoutSec: relayTimeout)
                setActiveEndpoint(target.remoteUrl, tag: Self.transportLabel(endpoint: target.remoteUrl, target: target))
                setLastLanProbeDate(now)
                return res
            }
            throw error
        }
    }

    func callPlain(
        url: String,
        path: String,
        token: String?,
        body: [String: Any]? = nil,
        timeout: TimeInterval = 5.5
    ) async throws -> [String: Any] {
        try await callPlainConditional(
            url: url,
            path: path,
            token: token,
            body: body,
            ifNoneMatch: nil,
            timeout: timeout
        ).json
    }

    func callPlainConditional(
        url: String,
        path: String,
        token: String?,
        body: [String: Any]? = nil,
        ifNoneMatch: String? = nil,
        timeout: TimeInterval = 5.5
    ) async throws -> ConditionalResult {
        guard let fullUrl = URL(string: url.trimmingCharacters(in: CharacterSet(charactersIn: "/")) + path) else {
            throw TransportError.invalidURL
        }
        var req = URLRequest(url: fullUrl, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: timeout)
        if let token { req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization") }
        if let ifNoneMatch, !ifNoneMatch.isEmpty {
            req.setValue(ifNoneMatch, forHTTPHeaderField: "If-None-Match")
        }
        if let body {
            req.httpMethod = "POST"
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
            req.httpBody = try JSONSerialization.data(withJSONObject: body, options: [])
        } else {
            req.httpMethod = "GET"
        }
        let (data, resp) = try await URLSession.shared.data(for: req)
        let httpResp = resp as? HTTPURLResponse
        let code = httpResp?.statusCode ?? 0
        let respEtag = httpResp?.value(forHTTPHeaderField: "ETag")
        if code == 304 {
            return ConditionalResult(notModified: true, etag: respEtag ?? ifNoneMatch, json: [:])
        }
        guard (200...299).contains(code) else {
            let serverMsg = (try? JSONSerialization.jsonObject(with: data) as? [String: Any])?["error"] as? String ?? ""
            let detail: String
            if !serverMsg.isEmpty {
                detail = serverMsg
            } else {
                switch code {
                case 401: detail = uiText("Session revoked or expired. Pair again.", "Sesión revocada o expirada. Vuelve a emparejar.")
                case 403: detail = uiText("Incorrect 8-digit code or inactive QR code on your PC.", "Código de 8 dígitos incorrecto o QR no activo en la PC.")
                case 429: detail = uiText("The QR code expired after 120 seconds. Generate a new one on your PC.", "El código QR caducó (120 s). Genera uno nuevo en tu PC.")
                default: detail = uiText("HTTP error \(code)", "Error HTTP \(code)")
                }
            }
            throw TransportError.httpError(code: code, message: detail)
        }
        if data.isEmpty {
            return ConditionalResult(notModified: false, etag: respEtag, json: [:])
        }
        if data.count <= 16,
           let tiny = String(data: data, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines),
           tiny.isEmpty || tiny == "null" {
            return ConditionalResult(notModified: false, etag: respEtag, json: [:])
        }
        let obj = (try? JSONSerialization.jsonObject(with: data) as? [String: Any]) ?? [:]
        return ConditionalResult(notModified: false, etag: respEtag, json: obj)
    }

    func callMeshRaw(
        endpoint: String,
        target: Node,
        method: String,
        path: String,
        body: [String: Any]? = nil,
        ifNoneMatch: String? = nil,
        timeout: TimeInterval = 6.0
    ) async throws -> MeshCrypto.MeshResponse {
        let (reqNonce, envelopeData) = try MeshCrypto.sealRequest(
            meshKeyB64: target.meshKey,
            nodeId: target.nodeId,
            deviceId: target.deviceId,
            token: target.token,
            method: method,
            path: path,
            body: body,
            ifNoneMatch: ifNoneMatch
        )
        let base = endpoint.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        guard let url = URL(string: "\(base)/v1/mesh") else { throw TransportError.invalidURL }
        var req = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: timeout)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = envelopeData

        let (data, resp) = try await URLSession.shared.data(for: req)
        let code = (resp as? HTTPURLResponse)?.statusCode ?? 0
        if code == 404 { throw TransportError.meshNotSupported }
        guard (200...299).contains(code) else {
            let serverMsg = (try? JSONSerialization.jsonObject(with: data) as? [String: Any])?["error"] as? String ?? ""
            let fallback = code == 401 ? uiText("Cockpit Mesh session revoked or expired.", "Sesión Cockpit Mesh revocada o expirada.") : uiText("Mesh HTTP error \(code)", "Error Mesh HTTP \(code)")
            throw TransportError.httpError(code: code, message: serverMsg.isEmpty ? fallback : serverMsg)
        }
        guard let envelope = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw MeshCrypto.CryptoError.invalidEnvelope
        }
        return try MeshCrypto.openResponse(
            meshKeyB64: target.meshKey,
            nodeId: target.nodeId,
            deviceId: target.deviceId,
            reqNonce: reqNonce,
            envelope: envelope
        )
    }

    func callMeshJSON(
        endpoint: String,
        target: Node,
        path: String,
        body: [String: Any]? = nil,
        timeout: TimeInterval = 6.0
    ) async throws -> [String: Any] {
        try await callMeshConditional(
            endpoint: endpoint,
            target: target,
            path: path,
            body: body,
            ifNoneMatch: nil,
            timeout: timeout
        ).json
    }

    func callMeshConditional(
        endpoint: String,
        target: Node,
        path: String,
        body: [String: Any]? = nil,
        ifNoneMatch: String? = nil,
        timeout: TimeInterval = 6.0
    ) async throws -> ConditionalResult {
        let method = body != nil ? "POST" : "GET"
        let res = try await callMeshRaw(
            endpoint: endpoint,
            target: target,
            method: method,
            path: path,
            body: body,
            ifNoneMatch: ifNoneMatch,
            timeout: timeout
        )
        if res.status == 304 {
            return ConditionalResult(notModified: true, etag: res.etag ?? ifNoneMatch, json: [:])
        }
        guard (200...299).contains(res.status) else {
            var serverMsg = ""
            if let b = res.body, let d = b.data(using: .utf8),
               let obj = try? JSONSerialization.jsonObject(with: d) as? [String: Any],
               let err = obj["error"] as? String {
                serverMsg = err
            }
            throw TransportError.httpError(code: res.status, message: serverMsg.isEmpty ? uiText("Internal HTTP error \(res.status)", "Error interno HTTP \(res.status)") : serverMsg)
        }
        let rawBody = res.body ?? ""
        if rawBody.isEmpty {
            return ConditionalResult(notModified: false, etag: res.etag, json: [:])
        }
        if rawBody.count <= 16 {
            let tiny = rawBody.trimmingCharacters(in: .whitespacesAndNewlines)
            if tiny.isEmpty || tiny == "null" {
                return ConditionalResult(notModified: false, etag: res.etag, json: [:])
            }
        }
        guard let data = rawBody.data(using: .utf8),
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return ConditionalResult(notModified: false, etag: res.etag, json: [:])
        }
        return ConditionalResult(notModified: false, etag: res.etag, json: obj)
    }

    private func decodeAndCacheAttachment(_ data: Data, cacheKey: NSString) -> UIImage? {
        guard let decoded = UIImage(data: data) else { return nil }
        let maxEdge: CGFloat = 1600
        let w = decoded.size.width
        let h = decoded.size.height
        let finalImg: UIImage
        if max(w, h) > maxEdge, w > 0, h > 0 {
            let scale = maxEdge / max(w, h)
            let targetSize = CGSize(width: max(1, (w * scale).rounded()), height: max(1, (h * scale).rounded()))
            finalImg = decoded.preparingThumbnail(of: targetSize) ?? decoded
        } else {
            finalImg = decoded
        }
        let pxCost = max(1, Int(finalImg.size.width * finalImg.size.height * finalImg.scale * finalImg.scale * 4))
        attachmentCache.setObject(finalImg, forKey: cacheKey, cost: pxCost)
        return finalImg
    }

    private static let queryValueAllowed: CharacterSet = {
        var cs = CharacterSet.urlQueryAllowed
        cs.remove(charactersIn: "&=+#")
        return cs
    }()

    struct RemoteFileResult {
        let data: Data
        let contentType: String
    }

    func fetchHttpsImage(urlString: String) async -> UIImage? {
        let cacheKey = "https|\(urlString)" as NSString
        if let hit = attachmentCache.object(forKey: cacheKey) {
            return hit
        }
        guard urlString.lowercased().hasPrefix("https://"),
              let url = URL(string: urlString) else { return nil }
        let req = URLRequest(url: url, timeoutInterval: 10.0)
        if let (data, resp) = try? await URLSession.shared.data(for: req),
           (resp as? HTTPURLResponse)?.statusCode == 200 {
            return decodeAndCacheAttachment(data, cacheKey: cacheKey)
        }
        return nil
    }

    func fetchAttachmentImage(target: Node, rawPath: String) async -> UIImage? {
        if rawPath.lowercased().hasPrefix("https://") {
            return await fetchHttpsImage(urlString: rawPath)
        }
        let cacheKey = "\(target.url)|\(rawPath)" as NSString
        if let hit = attachmentCache.object(forKey: cacheKey) {
            return hit
        }
        guard let encoded = rawPath.addingPercentEncoding(withAllowedCharacters: Self.queryValueAllowed) else {
            return nil
        }
        let attPath = "/v1/attachment?path=\(encoded)"
        var seen = Set<String>()
        let bases = [activeEndpoint, target.url, target.remoteUrl]
            .map { $0.trimmingCharacters(in: CharacterSet(charactersIn: " /")) }
            .filter { !$0.isEmpty && seen.insert($0).inserted }
        for base in bases {
            if target.hasMeshE2ee {
                if let res = try? await callMeshRaw(endpoint: base, target: target, method: "GET", path: attPath, timeout: 7.0),
                   res.status == 200,
                   let b64 = res.bodyB64,
                   let bytes = MeshCrypto.decodeB64Url(b64) {
                    return decodeAndCacheAttachment(bytes, cacheKey: cacheKey)
                }
            } else if let url = URL(string: "\(base)\(attPath)") {
                var req = URLRequest(url: url, timeoutInterval: 7.5)
                req.setValue("Bearer \(target.token)", forHTTPHeaderField: "Authorization")
                if let (data, resp) = try? await URLSession.shared.data(for: req),
                   (resp as? HTTPURLResponse)?.statusCode == 200 {
                    return decodeAndCacheAttachment(data, cacheKey: cacheKey)
                }
            }
        }
        return nil
    }

    func fetchRemoteFile(target: Node, rawPath: String) async -> RemoteFileResult? {
        guard let encoded = rawPath.addingPercentEncoding(withAllowedCharacters: Self.queryValueAllowed) else {
            return nil
        }
        let filePath = "/v1/file?path=\(encoded)"
        var seen = Set<String>()
        let bases = [activeEndpoint, target.url, target.remoteUrl]
            .map { $0.trimmingCharacters(in: CharacterSet(charactersIn: " /")) }
            .filter { !$0.isEmpty && seen.insert($0).inserted }
        for base in bases {
            if target.hasMeshE2ee {
                if let res = try? await callMeshRaw(endpoint: base, target: target, method: "GET", path: filePath, timeout: 14.0),
                   res.status == 200 {
                    if let b64 = res.bodyB64, let bytes = MeshCrypto.decodeB64Url(b64) {
                        return RemoteFileResult(data: bytes, contentType: res.contentType)
                    }
                    if let text = res.body, let bytes = text.data(using: .utf8) {
                        return RemoteFileResult(data: bytes, contentType: res.contentType)
                    }
                }
            } else if let url = URL(string: "\(base)\(filePath)") {
                var req = URLRequest(url: url, timeoutInterval: 15.0)
                req.setValue("Bearer \(target.token)", forHTTPHeaderField: "Authorization")
                if let (data, resp) = try? await URLSession.shared.data(for: req),
                   let http = resp as? HTTPURLResponse, http.statusCode == 200 {
                    let ct = http.value(forHTTPHeaderField: "Content-Type") ?? "application/octet-stream"
                    return RemoteFileResult(data: data, contentType: ct)
                }
            }
        }
        return nil
    }

    /// Empareja el iPhone/iPad intentando dirección directa, relay opcional o descubrimiento Wi-Fi.
    func pairNode(
        address: String,
        otp: String,
        expectedHost: String? = nil,
        relayUrl: String? = nil,
        deviceLabel: String
    ) async throws -> Node {
        guard let cleanOtp = PairingHelpers.normalizeOtp(otp) else {
            throw TransportError.httpError(code: 400, message: uiText("The code must have 8 digits.", "El código debe tener 8 dígitos."))
        }
        let payload: [String: Any] = ["otp": cleanOtp, "label": deviceLabel]
        var finalUrl = address
        let response: [String: Any]

        do {
            response = try await callPlain(url: address, path: "/v1/pair", token: nil, body: payload, timeout: 5.0)
        } catch {
            guard Self.isNetworkUnreachable(error) else { throw error }
            var recovered: (String, [String: Any])? = nil

            if let r = relayUrl, !r.isEmpty, r != address,
               let attempt = try? await callPlain(url: r, path: "/v1/pair", token: nil, body: payload, timeout: 5.5),
               let tok = attempt["token"] as? String, !tok.isEmpty {
                recovered = (r, attempt)
            }
            if recovered == nil {
                let discovered = await LanDiscovery.scan(timeoutMs: 1400)
                    .filter { $0.url != address }
                    .sorted { a, b in
                        let aMatch = expectedHost != nil && a.host.caseInsensitiveCompare(expectedHost!) == .orderedSame
                        let bMatch = expectedHost != nil && b.host.caseInsensitiveCompare(expectedHost!) == .orderedSame
                        return aMatch && !bMatch
                    }
                for cand in discovered {
                    if let attempt = try? await callPlain(url: cand.url, path: "/v1/pair", token: nil, body: payload, timeout: 3.0),
                       let tok = attempt["token"] as? String, !tok.isEmpty {
                        recovered = (cand.url, attempt)
                        break
                    }
                }
            }
            guard let match = recovered else { throw error }
            finalUrl = match.0
            response = match.1
        }

        guard let token = response["token"] as? String, !token.isEmpty else {
            throw TransportError.httpError(code: 500, message: uiText("The device didn’t return a valid token.", "El equipo no devolvió un token válido."))
        }
        let rawHost = (response["host"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let host = rawHost.isEmpty ? (URL(string: finalUrl)?.host ?? "PC") : rawHost
        let serverRelay = (response["relay_url"] as? String).flatMap { Self.validNode($0) }
        let savedRelay = serverRelay ?? (relayUrl ?? "")
        let primaryUrl = (address.hasPrefix("http://") && finalUrl != address && savedRelay == finalUrl) ? address : finalUrl

        return Node(
            url: primaryUrl,
            token: token,
            host: host,
            remoteUrl: savedRelay,
            deviceId: (response["device_id"] as? String) ?? "",
            meshKey: (response["mesh_key"] as? String) ?? "",
            nodeId: (response["node_id"] as? String) ?? ""
        )
    }

    /// Envía invitación mutua PC-a-PC (`/v1/peer-link/propose`) a dos nodos emparejados.
    func proposePeerLink(first a: Node, second b: Node) async throws {
        let secret = UUID().uuidString.replacingOccurrences(of: "-", with: "")
            + UUID().uuidString.replacingOccurrences(of: "-", with: "")
        let bodyA: [String: Any] = [
            "secret": secret,
            "peer_url": b.url,
            "peer_host": b.displayHost,
            "trusted": true,
        ]
        let bodyB: [String: Any] = [
            "secret": secret,
            "peer_url": a.url,
            "peer_host": a.displayHost,
            "trusted": true,
        ]
        _ = try await callPlain(url: a.url, path: "/v1/peer-link/propose", token: a.token, body: bodyA, timeout: 6.0)
        _ = try await callPlain(url: b.url, path: "/v1/peer-link/propose", token: b.token, body: bodyB, timeout: 6.0)
    }
}
