import Foundation

/// UI language is independent of the connected PC, voice, and saved chat content.
enum MobileLanguage: String, CaseIterable, Identifiable {
    case es, en
    var id: String { rawValue }
    var name: String { self == .es ? "Español" : "English" }

    private static let key = "mobile_ui_language"

    static func resolve(saved: String?, preferred: [String]) -> MobileLanguage {
        if let saved, let lang = MobileLanguage(rawValue: saved) { return lang }
        for identifier in preferred {
            let code = Locale(identifier: identifier).language.languageCode?.identifier ?? ""
            if let lang = MobileLanguage(rawValue: code) { return lang }
        }
        return .es
    }

    private static let system = resolve(saved: nil, preferred: Locale.preferredLanguages)
    static var current: MobileLanguage {
        get { UserDefaults.standard.string(forKey: key).flatMap(MobileLanguage.init(rawValue:)) ?? system }
        set { UserDefaults.standard.set(newValue.rawValue, forKey: key) }
    }
}

// Same argument order as the desktop i18n helper. Evaluate only the displayed value.
func uiText(_ en: @autoclosure () -> String, _ es: @autoclosure () -> String) -> String {
    MobileLanguage.current == .en ? en() : es()
}
