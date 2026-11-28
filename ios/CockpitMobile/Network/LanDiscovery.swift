import Darwin
import Foundation

/// Descubrimiento automático de equipos Cockpit en Wi-Fi local mediante broadcast UDP
/// (`COCKPIT_DISCOVER` al puerto `47824`), equivalente 1:1 a `LanDiscovery.kt`.
enum LanDiscovery {
    static let discoveryPort: UInt16 = 47824
    private static let probePayload = "COCKPIT_DISCOVER"

    static func scan(timeoutMs: Int = 1800) async -> [DiscoveredHost] {
        await Task.detached(priority: .userInitiated) {
            scanBlocking(timeoutMs: timeoutMs)
        }.value
    }

    private static func scanBlocking(timeoutMs: Int) -> [DiscoveredHost] {
        let fd = Darwin.socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP)
        guard fd >= 0 else { return [] }
        defer { Darwin.close(fd) }

        var broadcastEnable: Int32 = 1
        setsockopt(fd, SOL_SOCKET, SO_BROADCAST, &broadcastEnable, socklen_t(MemoryLayout<Int32>.size))

        var tv = timeval(tv_sec: 0, tv_usec: 350_000)
        setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, socklen_t(MemoryLayout<timeval>.size))

        var localAddr = sockaddr_in()
        localAddr.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        localAddr.sin_family = sa_family_t(AF_INET)
        localAddr.sin_port = 0
        localAddr.sin_addr = in_addr(s_addr: INADDR_ANY.bigEndian)
        let bindOk = withUnsafePointer(to: &localAddr) { ptr in
            ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.bind(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
            }
        }
        guard bindOk == 0 else { return [] }

        var destAddr = sockaddr_in()
        destAddr.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        destAddr.sin_family = sa_family_t(AF_INET)
        destAddr.sin_port = discoveryPort.bigEndian
        destAddr.sin_addr = in_addr(s_addr: INADDR_BROADCAST.bigEndian)

        let probeBytes = Array(probePayload.utf8)
        for _ in 0..<2 {
            _ = withUnsafePointer(to: &destAddr) { ptr in
                ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) { sa in
                    Darwin.sendto(fd, probeBytes, probeBytes.count, 0, sa, socklen_t(MemoryLayout<sockaddr_in>.size))
                }
            }
        }

        let deadline = Date().addingTimeInterval(Double(timeoutMs) / 1000.0)
        var byUrl: [String: DiscoveredHost] = [:]
        var buffer = [UInt8](repeating: 0, count: 1024)

        while Date() < deadline {
            var sender = sockaddr_in()
            var senderLen = socklen_t(MemoryLayout<sockaddr_in>.size)
            let n = withUnsafeMutablePointer(to: &sender) { ptr in
                ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) { sa in
                    Darwin.recvfrom(fd, &buffer, buffer.count, 0, sa, &senderLen)
                }
            }
            if n <= 0 { continue }
            let data = Data(buffer.prefix(n))
            guard let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  (json["app"] as? String) == "cockpit" else { continue }

            var ipBuf = [CChar](repeating: 0, count: Int(INET_ADDRSTRLEN))
            var addrCopy = sender.sin_addr
            let senderIp: String
            if inet_ntop(AF_INET, &addrCopy, &ipBuf, socklen_t(INET_ADDRSTRLEN)) != nil {
                senderIp = String(cString: ipBuf)
            } else {
                senderIp = ""
            }

            let port = (json["port"] as? NSNumber)?.intValue ?? 47823
            let rawUrl = (json["url"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
            let fallbackUrl = senderIp.isEmpty ? "" : "http://\(senderIp):\(port)"
            guard let cleanUrl = CockpitTransport.validNode(rawUrl?.isEmpty == false ? rawUrl! : fallbackUrl) else {
                continue
            }
            let host = (json["host"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
            let finalHost = (host?.isEmpty == false ? host! : nil) ?? (senderIp.isEmpty ? "PC" : senderIp)
            byUrl[cleanUrl] = DiscoveredHost(host: finalHost, url: cleanUrl, port: port)
        }

        return byUrl.values.sorted { $0.host.localizedCaseInsensitiveCompare($1.host) == .orderedAscending }
    }
}
