import Foundation
import Security

/// Almacenamiento cifrado local respaldado por iOS Keychain (`kSecClassGenericPassword`)
/// equivalente a `PrivateStore.kt` (Android Keystore AES-256-GCM).
final class PrivateStore {
    private let service = "com.cockpit.mobile.private-store"

    func get(_ key: String) -> String? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: key,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var result: AnyObject?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        guard status == errSecSuccess, let data = result as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }

    func put(_ key: String, value: String) {
        guard let data = value.data(using: .utf8) else { return }
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: key,
        ]
        let attributes: [String: Any] = [
            kSecValueData as String: data,
            kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
        ]
        let status = SecItemUpdate(query as CFDictionary, attributes as CFDictionary)
        if status == errSecItemNotFound {
            var addQuery = query
            addQuery[kSecValueData as String] = data
            addQuery[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            SecItemAdd(addQuery as CFDictionary, nil)
        }
    }

    func remove(_ key: String) {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: key,
        ]
        SecItemDelete(query as CFDictionary)
    }

    func loadNodes() -> [Node] {
        guard let raw = get("nodes"), let data = raw.data(using: .utf8) else { return [] }
        return (try? JSONDecoder().decode([Node].self, from: data)) ?? []
    }

    func saveNodes(_ list: [Node]) {
        guard let data = try? JSONEncoder().encode(list),
              let raw = String(data: data, encoding: .utf8) else { return }
        put("nodes", value: raw)
    }

    func loadOutbox(for nodeUrl: String) -> [OutboxPrompt] {
        guard let raw = get("outbox:\(nodeUrl)"), let data = raw.data(using: .utf8) else { return [] }
        return (try? JSONDecoder().decode([OutboxPrompt].self, from: data)) ?? []
    }

    func saveOutbox(_ list: [OutboxPrompt], for nodeUrl: String) {
        guard let data = try? JSONEncoder().encode(list),
              let raw = String(data: data, encoding: .utf8) else { return }
        put("outbox:\(nodeUrl)", value: raw)
    }
}
