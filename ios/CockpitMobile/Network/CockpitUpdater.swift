import Foundation
import UIKit

/// Información de actualización disponible en GitHub Releases para Cockpit iOS
/// (sideload con AltStore / SideStore / TrollStore o descarga directa del `.ipa` antes de App Store).
struct AppUpdateRelease: Equatable {
    let tag: String
    let version: String
    let ipaUrl: URL?
    let htmlUrl: URL
}

enum CockpitUpdater {
    private static let releasesLatestURL = URL(string: "https://api.github.com/repos/M4QSZ/agent-orchestrator/releases/latest")!
    private static let ipaAssetName = "Cockpit-iOS.ipa"

    static var currentVersion: String {
        let raw = (Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String)?
            .trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        return raw.isEmpty ? "0.0.0" : raw
    }

    static func isNewerVersion(remote: String, current: String) -> Bool {
        let r = parseSemver(remote)
        let c = parseSemver(current)
        let n = max(r.count, c.count)
        for i in 0..<n {
            let rv = i < r.count ? r[i] : 0
            let cv = i < c.count ? c[i] : 0
            if rv != cv { return rv > cv }
        }
        return false
    }

    private static func parseSemver(_ raw: String) -> [Int] {
        var s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if s.hasPrefix("v") || s.hasPrefix("V") { s.removeFirst() }
        if let dash = s.firstIndex(of: "-") { s = String(s[..<dash]) }
        return s.split(separator: ".").map { part in
            let digits = part.filter(\.isNumber)
            return Int(digits) ?? 0
        }
    }

    static func fetchLatestRelease() async -> AppUpdateRelease? {
        var req = URLRequest(url: releasesLatestURL)
        req.timeoutInterval = 10
        req.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        req.setValue("CockpitMobile-iOS", forHTTPHeaderField: "User-Agent")

        guard let (data, resp) = try? await URLSession.shared.data(for: req),
              let http = resp as? HTTPURLResponse,
              (200...299).contains(http.statusCode),
              let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
        else { return nil }

        let tag = (obj["tag_name"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        guard !tag.isEmpty else { return nil }
        let htmlStr = (obj["html_url"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
            ?? "https://github.com/M4QSZ/agent-orchestrator/releases/latest"
        guard let htmlUrl = URL(string: htmlStr) else { return nil }

        var ipaUrl: URL?
        if let assets = obj["assets"] as? [[String: Any]] {
            for asset in assets {
                let name = (asset["name"] as? String) ?? ""
                if name.caseInsensitiveCompare(ipaAssetName) == .orderedSame
                    || name.lowercased().hasSuffix(".ipa") {
                    if let dl = asset["browser_download_url"] as? String, let u = URL(string: dl) {
                        ipaUrl = u
                        if name.caseInsensitiveCompare(ipaAssetName) == .orderedSame { break }
                    }
                }
            }
        }
        var ver = tag
        if ver.hasPrefix("v") || ver.hasPrefix("V") { ver.removeFirst() }
        return AppUpdateRelease(tag: tag, version: ver, ipaUrl: ipaUrl, htmlUrl: htmlUrl)
    }

    @MainActor
    static func openUpdate(_ release: AppUpdateRelease) {
        let app = UIApplication.shared
        if let ipa = release.ipaUrl,
           let encoded = ipa.absoluteString.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) {
            if let sideProbe = URL(string: "sidestore://"), app.canOpenURL(sideProbe),
               let sideInstall = URL(string: "sidestore://install?url=\(encoded)") {
                app.open(sideInstall)
                return
            }
            if let altProbe = URL(string: "altstore://"), app.canOpenURL(altProbe),
               let altInstall = URL(string: "altstore://install?url=\(encoded)") {
                app.open(altInstall)
                return
            }
            app.open(ipa)
            return
        }
        app.open(release.htmlUrl)
    }
}
