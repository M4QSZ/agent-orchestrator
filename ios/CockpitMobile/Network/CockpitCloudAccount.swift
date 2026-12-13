import AuthenticationServices
import CryptoKit
import Foundation
import Security
import SwiftUI
import UIKit

/// Sesión Cockpit opcional con Supabase Auth (Google, GitHub, Discord, Apple, Email OTP
/// y contraseña) + descubrimiento y conexión en 1 toque a tus PCs (`user_devices` con RLS),
/// en paridad 1:1 con `CockpitCloudAccount.kt`.
enum CockpitCloudClient {
    static let redirectUri = "cockpit://auth/callback"
    static let defaultSupabaseUrl = "https://xgmpxbelimekyftgshgf.supabase.co"
    static let defaultSupabaseKey = "sb_publishable_YfjW5Sao6_FfVE-As2E1-g_A1SIlHDh"

    enum CloudError: LocalizedError {
        case notConfigured
        case message(String)

        var errorDescription: String? {
            switch self {
            case .notConfigured: return uiText("Set up your Supabase project first.", "Primero configura tu proyecto Supabase.")
            case .message(let m): return m
            }
        }
    }

    static func config(from store: PrivateStore) -> (url: String, key: String)? {
        let savedUrl = (store.get("cloud_sb_url") ?? "").trimmingCharacters(in: CharacterSet(charactersIn: "/ \n\t"))
        let savedKey = (store.get("cloud_sb_key") ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let url = savedUrl.isEmpty ? defaultSupabaseUrl : savedUrl
        let key = savedKey.isEmpty ? defaultSupabaseKey : savedKey
        guard url.hasPrefix("https://"), key.count >= 20,
              !key.hasPrefix("sb_secret_"), !key.contains("service_role") else {
            return nil
        }
        return (url, key)
    }

    static func generatePkcePair() -> (verifier: String, challenge: String) {
        var bytes = [UInt8](repeating: 0, count: 32)
        _ = SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes)
        let verifier = base64Url(Data(bytes))
        let digest = SHA256.hash(data: Data(verifier.utf8))
        let challenge = base64Url(Data(digest))
        return (verifier, challenge)
    }

    private static func base64Url(_ data: Data) -> String {
        data.base64EncodedString()
            .replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
    }

    static func fetchEnabledOAuthProviders(baseUrl: String, pubKey: String) async throws -> Set<String> {
        let data = try await supabaseRaw(baseUrl: baseUrl, pubKey: pubKey, method: "GET", path: "/auth/v1/settings", bearer: nil, body: nil)
        guard let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let ext = obj["external"] as? [String: Any] else {
            return []
        }
        var out = Set<String>()
        for p in ["google", "github", "discord", "apple"] where (ext[p] as? Bool) == true {
            out.insert(p)
        }
        return out
    }

    static func sendEmailOtp(baseUrl: String, pubKey: String, email: String) async throws {
        _ = try await supabaseJSON(
            baseUrl: baseUrl, pubKey: pubKey, method: "POST", path: "/auth/v1/otp", bearer: nil,
            body: ["email": email, "create_user": true]
        )
    }

    static func verifyEmailOtp(baseUrl: String, pubKey: String, email: String, code: String) async throws -> [String: Any] {
        try await supabaseJSON(
            baseUrl: baseUrl, pubKey: pubKey, method: "POST", path: "/auth/v1/verify", bearer: nil,
            body: ["email": email, "token": code, "type": "email"]
        )
    }

    static func signInPassword(baseUrl: String, pubKey: String, email: String, password: String) async throws -> [String: Any] {
        try await supabaseJSON(
            baseUrl: baseUrl, pubKey: pubKey, method: "POST", path: "/auth/v1/token?grant_type=password", bearer: nil,
            body: ["email": email, "password": password]
        )
    }

    static func signUpPassword(baseUrl: String, pubKey: String, email: String, password: String) async throws -> [String: Any] {
        try await supabaseJSON(
            baseUrl: baseUrl, pubKey: pubKey, method: "POST", path: "/auth/v1/signup", bearer: nil,
            body: ["email": email, "password": password]
        )
    }

    static func exchangePkce(baseUrl: String, pubKey: String, code: String, verifier: String) async throws -> [String: Any] {
        try await supabaseJSON(
            baseUrl: baseUrl, pubKey: pubKey, method: "POST", path: "/auth/v1/token?grant_type=pkce", bearer: nil,
            body: ["auth_code": code, "code_verifier": verifier]
        )
    }

    static func fetchUser(baseUrl: String, pubKey: String, accessToken: String) async throws -> [String: Any] {
        try await supabaseJSON(
            baseUrl: baseUrl, pubKey: pubKey, method: "GET", path: "/auth/v1/user", bearer: accessToken, body: nil
        )
    }

    @discardableResult
    static func persistAuthJSON(_ resp: [String: Any], fallbackProvider: String, into store: PrivateStore) throws -> String {
        guard let token = (resp["access_token"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines),
              !token.isEmpty else {
            throw CloudError.message(uiText("No access token in the response", "Respuesta sin access_token"))
        }
        let refresh = ((resp["refresh_token"] as? String) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let now = Int64(Date().timeIntervalSince1970)
        let expRaw = (resp["expires_at"] as? NSNumber)?.int64Value ?? 0
        let expIn = (resp["expires_in"] as? NSNumber)?.int64Value ?? 3600
        let exp = expRaw > 0 ? expRaw : (now + expIn)
        let user = resp["user"] as? [String: Any]
        let rawEmail = (user?["email"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let email = rawEmail.isEmpty ? "Sesión Cockpit" : rawEmail
        let appMeta = user?["app_metadata"] as? [String: Any]
        let prov = (appMeta?["provider"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? fallbackProvider
        store.put("cloud_access_token", value: token)
        if !refresh.isEmpty { store.put("cloud_refresh_token", value: refresh) }
        store.put("cloud_email", value: email)
        store.put("cloud_provider", value: prov)
        store.put("cloud_expires_at", value: String(exp))
        return email
    }

    static func ensureFreshToken(baseUrl: String, pubKey: String, store: PrivateStore) async throws -> String {
        let token = store.get("cloud_access_token") ?? ""
        let exp = Int64(store.get("cloud_expires_at") ?? "0") ?? 0
        let now = Int64(Date().timeIntervalSince1970)
        if !token.isEmpty && exp > now + 90 { return token }
        let refresh = store.get("cloud_refresh_token") ?? ""
        guard !refresh.isEmpty else {
            throw CloudError.message(uiText("Your session expired. Sign in again.", "Sesión expirada. Vuelve a iniciar sesión."))
        }
        let resp = try await supabaseJSON(
            baseUrl: baseUrl, pubKey: pubKey, method: "POST", path: "/auth/v1/token?grant_type=refresh_token", bearer: nil,
            body: ["refresh_token": refresh]
        )
        _ = try persistAuthJSON(resp, fallbackProvider: store.get("cloud_provider") ?? "email", into: store)
        return store.get("cloud_access_token") ?? ""
    }

    static func fetchCloudDevices(store: PrivateStore) async throws -> [CloudDeviceItem] {
        guard let cfg = config(from: store) else { throw CloudError.notConfigured }
        let token = try await ensureFreshToken(baseUrl: cfg.url, pubKey: cfg.key, store: store)
        let data = try await supabaseRaw(
            baseUrl: cfg.url,
            pubKey: cfg.key,
            method: "GET",
            path: "/rest/v1/user_devices?select=node_id,device_name,platform,lan_origin,relay_origin,auto_otp,otp_expires_at,last_seen_at&order=last_seen_at.desc&limit=16",
            bearer: token,
            body: nil
        )
        guard let arr = try? JSONSerialization.jsonObject(with: data) as? [[String: Any]] else {
            return []
        }
        let nowSec = Int64(Date().timeIntervalSince1970)
        return arr.compactMap { obj in
            let nodeId = (obj["node_id"] as? String) ?? ""
            guard !nodeId.isEmpty else { return nil }
            let lastSeen = parseIsoEpoch(obj["last_seen_at"] as? String)
            let otpExp = parseIsoEpoch(obj["otp_expires_at"] as? String)
            let rawOtp = (obj["auto_otp"] as? String) ?? ""
            let rawName = (obj["device_name"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            return CloudDeviceItem(
                nodeId: nodeId,
                deviceName: rawName.isEmpty ? nodeId : rawName,
                platform: (obj["platform"] as? String) ?? "desktop",
                lanOrigin: (obj["lan_origin"] as? String) ?? "",
                relayOrigin: (obj["relay_origin"] as? String) ?? "",
                autoOtp: otpExp > nowSec ? rawOtp : "",
                otpExpiresEpoch: otpExp > nowSec ? otpExp : 0,
                online: (nowSec - lastSeen) <= 180
            )
        }
    }

    static func parseIsoEpoch(_ raw: String?) -> Int64 {
        guard let raw, !raw.isEmpty else { return 0 }
        let f1 = ISO8601DateFormatter()
        f1.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let d = f1.date(from: raw) { return Int64(d.timeIntervalSince1970) }
        let f2 = ISO8601DateFormatter()
        f2.formatOptions = [.withInternetDateTime]
        if let d = f2.date(from: raw) { return Int64(d.timeIntervalSince1970) }
        return 0
    }

    static func supabaseJSON(
        baseUrl: String,
        pubKey: String,
        method: String,
        path: String,
        bearer: String?,
        body: [String: Any]?
    ) async throws -> [String: Any] {
        let data = try await supabaseRaw(baseUrl: baseUrl, pubKey: pubKey, method: method, path: path, bearer: bearer, body: body)
        if data.isEmpty { return ["ok": true] }
        return (try? JSONSerialization.jsonObject(with: data) as? [String: Any]) ?? ["ok": true]
    }

    static func supabaseRaw(
        baseUrl: String,
        pubKey: String,
        method: String,
        path: String,
        bearer: String?,
        body: [String: Any]?
    ) async throws -> Data {
        let base = baseUrl.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        guard let url = URL(string: "\(base)\(path)") else {
            throw CloudError.message(uiText("Invalid Supabase URL.", "URL Supabase inválida."))
        }
        var req = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 15)
        req.httpMethod = method
        req.setValue(pubKey, forHTTPHeaderField: "apikey")
        if let bearer, !bearer.isEmpty {
            req.setValue("Bearer \(bearer)", forHTTPHeaderField: "Authorization")
        }
        if let body {
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
            req.httpBody = try JSONSerialization.data(withJSONObject: body)
        }
        let (data, resp) = try await URLSession.shared.data(for: req)
        let code = (resp as? HTTPURLResponse)?.statusCode ?? 0
        guard (200...299).contains(code) else {
            var msg = ""
            if let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
                for k in ["msg", "error_description", "message", "error"] {
                    if let s = obj[k] as? String, !s.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                        msg = s
                        break
                    }
                }
            }
            throw CloudError.message(msg.isEmpty ? uiText("Supabase HTTP error \(code)", "Error Supabase HTTP \(code)") : msg)
        }
        return data
    }
}

@MainActor
final class OAuthSessionRunner: NSObject, ObservableObject, ASWebAuthenticationPresentationContextProviding {
    private var session: ASWebAuthenticationSession?

    func start(url: URL, completion: @escaping (Result<URL, Error>) -> Void) {
        let auth = ASWebAuthenticationSession(url: url, callbackURLScheme: "cockpit") { [weak self] callbackURL, error in
            Task { @MainActor in
                self?.session = nil
                if let callbackURL {
                    completion(.success(callbackURL))
                } else {
                    completion(.failure(error ?? CockpitCloudClient.CloudError.message(uiText("Sign-in canceled.", "Inicio de sesión cancelado."))))
                }
            }
        }
        auth.presentationContextProvider = self
        auth.prefersEphemeralWebBrowserSession = false
        self.session = auth
        auth.start()
    }

    func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        UIApplication.shared.connectedScenes
            .compactMap { $0 as? UIWindowScene }
            .flatMap { $0.windows }
            .first { $0.isKeyWindow } ?? ASPresentationAnchor()
    }
}

struct CloudAccountSheetView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.dismiss) private var dismiss

    @AppStorage(IncidentReports.consent) private var reportsEnabled = false

    var body: some View {
        VStack(spacing: 0) {
            if let email = store.cloudEmail {
                CloudDevicesSheetView(email: email)
            } else {
                CloudSignInSheetView()
            }
            Divider()
            Toggle(isOn: $reportsEnabled) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(uiText("Send error reports to Cockpit", "Enviar errores a Cockpit")).font(.subheadline.weight(.medium))
                    Text(uiText("Only the app, platform, version, time and error type are included. No messages or account details.", "Solo app, plataforma, versión, hora y tipo de fallo. Sin mensajes ni datos de cuenta."))
                        .font(.caption).foregroundStyle(.secondary)
                }
            }
            .padding()
            .onChange(of: reportsEnabled) { _ in IncidentReports.shared.configure() }
        }
    }
}

private struct CloudSignInSheetView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.dismiss) private var dismiss
    @StateObject private var oauthRunner = OAuthSessionRunner()

    @State private var enabledProviders: Set<String> = []
    @State private var loadingProviders = true
    @State private var useOtpMode = true
    @State private var otpSent = false
    @State private var email = ""
    @State private var code = ""
    @State private var password = ""
    @State private var busy = false
    @State private var errorMsg: String?
    @State private var showServerCfg = false
    @State private var sbUrl = ""
    @State private var sbKey = ""

    private let allProviders: [(id: String, label: String)] = [
        ("google", uiText("Continue with Google", "Continuar con Google")),
        ("github", uiText("Continue with GitHub", "Continuar con GitHub")),
        ("discord", uiText("Continue with Discord", "Continuar con Discord")),
        ("apple", uiText("Continue with Apple", "Continuar con Apple")),
    ]

    var body: some View {
        let _ = store.themeRevision
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    Text(uiText("Connect your PCs using the same email address without scanning a QR code.", "Conecta tus PCs con el mismo correo sin escanear QR."))
                        .font(.system(size: 13))
                        .foregroundColor(CockpitTheme.muted)

                    let activeProvs = allProviders.filter { enabledProviders.contains($0.id) }
                    if loadingProviders {
                        Text(uiText("Loading sign-in options…", "Cargando métodos de acceso…"))
                            .font(.system(size: 11))
                            .foregroundColor(CockpitTheme.dim)
                            .padding(.vertical, 4)
                    } else if !activeProvs.isEmpty {
                        ForEach(Array(activeProvs.enumerated()), id: \.element.id) { idx, prov in
                            let isFirst = idx == 0
                            Button {
                                startOAuth(provider: prov.id)
                            } label: {
                                Text(prov.label)
                                    .font(.system(size: 14, weight: isFirst ? .bold : .medium))
                                    .foregroundColor(isFirst ? CockpitTheme.primaryFg : CockpitTheme.ink)
                                    .frame(maxWidth: .infinity)
                                    .frame(height: 46)
                                    .background(isFirst ? CockpitTheme.primaryBg : CockpitTheme.card)
                                    .overlay(RoundedRectangle(cornerRadius: 12).stroke(isFirst ? CockpitTheme.primaryBg : CockpitTheme.border, lineWidth: 1))
                                    .cornerRadius(12)
                            }
                            .disabled(busy)
                        }
                        Divider().background(CockpitTheme.border).padding(.vertical, 4)
                    }

                    TextField(uiText("you@example.com", "tu-correo@ejemplo.com"), text: $email)
                        .keyboardType(.emailAddress)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .font(.system(size: 14))
                        .foregroundColor(CockpitTheme.ink)
                        .padding(12)
                        .background(CockpitTheme.inputBg)
                        .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.border, lineWidth: 1))
                        .cornerRadius(10)

                    if useOtpMode && otpSent {
                        TextField(uiText("6-digit code", "Código de 6 dígitos"), text: $code)
                            .keyboardType(.numberPad)
                            .font(.system(size: 16, weight: .semibold, design: .monospaced))
                            .foregroundColor(CockpitTheme.ink)
                            .padding(12)
                            .background(CockpitTheme.inputBg)
                            .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.border, lineWidth: 1))
                            .cornerRadius(10)
                    }

                    if !useOtpMode {
                        SecureField(uiText("Password (at least 8 characters)", "Contraseña (mín. 8 caracteres)"), text: $password)
                            .font(.system(size: 14))
                            .foregroundColor(CockpitTheme.ink)
                            .padding(12)
                            .background(CockpitTheme.inputBg)
                            .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.border, lineWidth: 1))
                            .cornerRadius(10)
                    }

                    if let errorMsg {
                        Text(errorMsg)
                            .font(.system(size: 12))
                            .foregroundColor(CockpitTheme.dangerRed)
                            .padding(10)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(CockpitTheme.dangerTint)
                            .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.dangerRed, lineWidth: 1))
                            .cornerRadius(10)
                    }

                    Button {
                        submitEmailAction()
                    } label: {
                        Text(primaryButtonTitle)
                            .font(.system(size: 14, weight: .bold))
                            .foregroundColor(CockpitTheme.primaryFg)
                            .frame(maxWidth: .infinity)
                            .frame(height: 48)
                            .background(CockpitTheme.primaryBg.opacity(busy ? 0.5 : 1))
                            .cornerRadius(12)
                    }
                    .disabled(busy)

                    Button {
                        useOtpMode.toggle()
                        errorMsg = nil
                    } label: {
                        Text(useOtpMode ? uiText("Use password", "Usar contraseña") : uiText("Use an email code", "Usar código al correo"))
                            .font(.system(size: 13, weight: .medium))
                            .foregroundColor(CockpitTheme.ink)
                            .frame(maxWidth: .infinity)
                            .frame(height: 44)
                            .background(CockpitTheme.card)
                            .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                            .cornerRadius(12)
                    }

                    if !useOtpMode {
                        Button {
                            signUpPassword()
                        } label: {
                            Text(uiText("Create a new account", "Crear cuenta nueva"))
                                .font(.system(size: 13))
                                .foregroundColor(CockpitTheme.muted)
                                .frame(maxWidth: .infinity)
                                .frame(height: 42)
                                .background(CockpitTheme.elevated)
                                .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                                .cornerRadius(12)
                        }
                        .disabled(busy)
                    }

                    Button {
                        showServerCfg.toggle()
                    } label: {
                        Text(showServerCfg ? uiText("Hide custom server", "Ocultar servidor personalizado") : uiText("Custom server", "Servidor personalizado"))
                            .font(.system(size: 12))
                            .foregroundColor(CockpitTheme.dim)
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 6)
                    }

                    if showServerCfg {
                        VStack(alignment: .leading, spacing: 8) {
                            Text(uiText("Custom Supabase server", "Servidor Supabase personalizado"))
                                .font(.system(size: 11))
                                .foregroundColor(CockpitTheme.muted)
                            TextField(uiText("https://your-project.supabase.co", "https://tu-proyecto.supabase.co"), text: $sbUrl)
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled()
                                .font(.system(size: 13, design: .monospaced))
                                .foregroundColor(CockpitTheme.ink)
                                .padding(10)
                                .background(CockpitTheme.inputBg)
                                .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.border, lineWidth: 1))
                                .cornerRadius(10)
                            TextField(uiText("Publishable Key (sb_publishable_...)", "Clave pública (sb_publishable_...)"), text: $sbKey)
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled()
                                .font(.system(size: 13, design: .monospaced))
                                .foregroundColor(CockpitTheme.ink)
                                .padding(10)
                                .background(CockpitTheme.inputBg)
                                .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.border, lineWidth: 1))
                                .cornerRadius(10)
                            Button {
                                saveCustomServer()
                            } label: {
                                Text(uiText("Save server", "Guardar servidor"))
                                    .font(.system(size: 13, weight: .bold))
                                    .foregroundColor(CockpitTheme.ink)
                                    .frame(maxWidth: .infinity)
                                    .frame(height: 40)
                                    .background(CockpitTheme.elevated)
                                    .overlay(RoundedRectangle(cornerRadius: 10).stroke(CockpitTheme.border, lineWidth: 1))
                                    .cornerRadius(10)
                            }
                        }
                        .padding(12)
                        .background(CockpitTheme.card)
                        .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                        .cornerRadius(12)
                    }
                }
                .padding(18)
            }
            .background(CockpitTheme.popoverBg.ignoresSafeArea())
            .navigationTitle(uiText("Cockpit account", "Sesión Cockpit"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(uiText("Close", "Cerrar")) { dismiss() }.foregroundColor(CockpitTheme.muted)
                }
            }
            .onAppear {
                sbUrl = store.store.get("cloud_sb_url") ?? ""
                sbKey = store.store.get("cloud_sb_key") ?? ""
                loadProviders()
            }
        }
    }

    private var primaryButtonTitle: String {
        if useOtpMode {
            return otpSent ? uiText("Verify code", "Verificar código") : uiText("Email me a code", "Enviar código al correo")
        }
        return uiText("Sign in", "Iniciar sesión")
    }

    private func loadProviders() {
        guard let cfg = store.cloudSupabaseConfig() else {
            loadingProviders = false
            return
        }
        Task {
            let provs = (try? await CockpitCloudClient.fetchEnabledOAuthProviders(baseUrl: cfg.url, pubKey: cfg.key)) ?? []
            enabledProviders = provs
            loadingProviders = false
        }
    }

    private func startOAuth(provider: String) {
        guard let cfg = store.cloudSupabaseConfig() else {
            errorMsg = uiText("Set up your Supabase project below first.", "Primero configura tu proyecto Supabase abajo.")
            return
        }
        let pkce = CockpitCloudClient.generatePkcePair()
        store.store.put("cloud_pkce_verifier", value: pkce.verifier)
        var comps = URLComponents(string: "\(cfg.url)/auth/v1/authorize")
        comps?.queryItems = [
            URLQueryItem(name: "provider", value: provider),
            URLQueryItem(name: "redirect_to", value: CockpitCloudClient.redirectUri),
            URLQueryItem(name: "code_challenge", value: pkce.challenge),
            URLQueryItem(name: "code_challenge_method", value: "s256"),
        ]
        guard let url = comps?.url else {
            errorMsg = uiText("Invalid OAuth URL.", "URL OAuth inválida.")
            return
        }
        errorMsg = nil
        busy = true
        oauthRunner.start(url: url) { result in
            busy = false
            switch result {
            case .success(let callbackURL):
                store.handleCloudCallbackUrl(callbackURL)
            case .failure(let err):
                let ns = err as NSError
                if ns.domain == ASWebAuthenticationSessionErrorDomain && ns.code == ASWebAuthenticationSessionError.canceledLogin.rawValue {
                    return
                }
                errorMsg = err.localizedDescription
            }
        }
    }

    private func submitEmailAction() {
        guard let cfg = store.cloudSupabaseConfig() else {
            errorMsg = uiText("Set up your Supabase project below first.", "Primero configura tu proyecto Supabase abajo.")
            return
        }
        let cleanEmail = email.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard cleanEmail.contains("@"), cleanEmail.count >= 5 else {
            errorMsg = uiText("Enter a valid email address.", "Introduce un correo válido.")
            return
        }
        errorMsg = nil
        busy = true
        Task {
            do {
                if useOtpMode && !otpSent {
                    try await CockpitCloudClient.sendEmailOtp(baseUrl: cfg.url, pubKey: cfg.key, email: cleanEmail)
                    otpSent = true
                    store.showToast(uiText("Code sent to \(cleanEmail)", "Código enviado a \(cleanEmail)"))
                } else if useOtpMode {
                    let cleanCode = code.filter { $0.isLetter || $0.isNumber }
                    guard cleanCode.count >= 6 else {
                        throw CockpitCloudClient.CloudError.message(uiText("Enter the 6-digit code.", "Introduce el código de 6 dígitos."))
                    }
                    let resp = try await CockpitCloudClient.verifyEmailOtp(baseUrl: cfg.url, pubKey: cfg.key, email: cleanEmail, code: cleanCode)
                    let signedEmail = try CockpitCloudClient.persistAuthJSON(resp, fallbackProvider: "email", into: store.store)
                    store.refreshCloudEmail()
                    store.showToast(uiText("Signed in as \(signedEmail)", "Sesión iniciada: \(signedEmail)"))
                } else {
                    guard password.count >= 6 else {
                        throw CockpitCloudClient.CloudError.message(uiText("Enter your password (at least 6 characters).", "Introduce tu contraseña (mín. 6 caracteres)."))
                    }
                    let resp = try await CockpitCloudClient.signInPassword(baseUrl: cfg.url, pubKey: cfg.key, email: cleanEmail, password: password)
                    let signedEmail = try CockpitCloudClient.persistAuthJSON(resp, fallbackProvider: "email", into: store.store)
                    store.refreshCloudEmail()
                    store.showToast(uiText("Signed in as \(signedEmail)", "Sesión iniciada: \(signedEmail)"))
                }
            } catch {
                errorMsg = error.localizedDescription
            }
            busy = false
        }
    }

    private func signUpPassword() {
        guard let cfg = store.cloudSupabaseConfig() else {
            errorMsg = uiText("Set up your Supabase project below first.", "Primero configura tu proyecto Supabase abajo.")
            return
        }
        let cleanEmail = email.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard cleanEmail.contains("@"), password.count >= 8 else {
            errorMsg = uiText("Enter a valid email address and a password of at least 8 characters.", "Correo válido y contraseña de al menos 8 caracteres.")
            return
        }
        errorMsg = nil
        busy = true
        Task {
            do {
                let resp = try await CockpitCloudClient.signUpPassword(baseUrl: cfg.url, pubKey: cfg.key, email: cleanEmail, password: password)
                if let tok = resp["access_token"] as? String, !tok.isEmpty {
                    let signedEmail = try CockpitCloudClient.persistAuthJSON(resp, fallbackProvider: "email", into: store.store)
                    store.refreshCloudEmail()
                    store.showToast(uiText("Account created for \(signedEmail)", "Cuenta creada: \(signedEmail)"))
                } else {
                    store.showToast(uiText("Account created. Check your email to confirm.", "Cuenta creada. Revisa tu correo y confirma."))
                }
            } catch {
                errorMsg = error.localizedDescription
            }
            busy = false
        }
    }

    private func saveCustomServer() {
        let u = sbUrl.trimmingCharacters(in: CharacterSet(charactersIn: "/ \n\t"))
        let k = sbKey.trimmingCharacters(in: .whitespacesAndNewlines)
        guard u.hasPrefix("https://"), k.count >= 20, !k.hasPrefix("sb_secret_"), !k.contains("service_role") else {
            errorMsg = uiText("Use an HTTPS URL and your public publishable key. Never use service_role.", "Usa una URL HTTPS y tu Publishable Key pública (nunca service_role).")
            return
        }
        store.saveCloudSupabaseConfig(url: u, key: k)
        errorMsg = nil
        showServerCfg = false
        store.showToast(uiText("Supabase server saved", "Servidor Supabase guardado"))
        loadProviders()
    }
}

private struct CloudDevicesSheetView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.dismiss) private var dismiss
    let email: String

    @State private var devices: [CloudDeviceItem] = []
    @State private var loading = true
    @State private var statusText: String?

    var body: some View {
        let _ = store.themeRevision
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    Text(email)
                        .font(.system(size: 13))
                        .foregroundColor(CockpitTheme.muted)

                    if loading {
                        HStack(spacing: 8) {
                            ProgressView().tint(CockpitTheme.muted)
                            Text(uiText("Syncing devices…", "Sincronizando equipos…"))
                                .font(.system(size: 13))
                                .foregroundColor(CockpitTheme.muted)
                        }
                        .padding(.vertical, 8)
                    } else if let statusText {
                        Text(statusText)
                            .font(.system(size: 13))
                            .foregroundColor(CockpitTheme.muted)
                            .padding(.vertical, 6)
                    } else if devices.isEmpty {
                        Text(uiText("No PCs are available on this account yet. Use the same email to sign in under Devices in Cockpit Desktop.", "Aún no hay PCs anunciadas en esta cuenta. Inicia sesión con el mismo correo en Cockpit Desktop › Equipos."))
                            .font(.system(size: 13))
                            .foregroundColor(CockpitTheme.muted)
                            .padding(.vertical, 8)
                    } else {
                        let nowSec = Int64(Date().timeIntervalSince1970)
                        ForEach(devices) { dev in
                            let canPair = dev.autoOtp.count == 8 && dev.otpExpiresEpoch > nowSec + 5
                                && (!dev.lanOrigin.isEmpty || !dev.relayOrigin.isEmpty)
                            HStack(spacing: 10) {
                                Circle()
                                    .fill(dev.online ? CockpitTheme.connectedGreen : CockpitTheme.dim)
                                    .frame(width: 9, height: 9)
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(dev.deviceName)
                                        .font(.system(size: 14, weight: .bold))
                                        .foregroundColor(CockpitTheme.ink)
                                        .lineLimit(1)
                                    Text("\(dev.platform) · \(dev.online ? uiText("Online", "En línea") : uiText("Offline", "Sin conexión"))")
                                        .font(.system(size: 11))
                                        .foregroundColor(CockpitTheme.muted)
                                }
                                Spacer()
                                if canPair {
                                    if !dev.relayOrigin.isEmpty && !dev.lanOrigin.isEmpty {
                                        Button {
                                            connectDevice(dev, forceRelay: true)
                                        } label: {
                                            Text("4G")
                                                .font(.system(size: 12, weight: .semibold))
                                                .foregroundColor(CockpitTheme.ink)
                                                .padding(.horizontal, 10)
                                                .frame(height: 34)
                                                .background(CockpitTheme.elevated)
                                                .overlay(RoundedRectangle(cornerRadius: 17).stroke(CockpitTheme.border, lineWidth: 1))
                                                .cornerRadius(17)
                                        }
                                    }
                                    Button {
                                        connectDevice(dev, forceRelay: false)
                                    } label: {
                                        Text(uiText("Connect", "Conectar"))
                                            .font(.system(size: 12, weight: .bold))
                                            .foregroundColor(CockpitTheme.primaryFg)
                                            .padding(.horizontal, 12)
                                            .frame(height: 34)
                                            .background(CockpitTheme.primaryBg)
                                            .cornerRadius(17)
                                    }
                                } else {
                                    Text(uiText("Offline", "Sin conexión"))
                                        .font(.system(size: 11, weight: .bold))
                                        .foregroundColor(CockpitTheme.muted)
                                        .padding(.horizontal, 8)
                                        .padding(.vertical, 4)
                                        .background(CockpitTheme.elevated)
                                        .cornerRadius(8)
                                }
                            }
                            .padding(12)
                            .background(CockpitTheme.card)
                            .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                            .cornerRadius(12)
                        }
                    }

                    HStack(spacing: 8) {
                        Button {
                            loadDevices()
                        } label: {
                            Text(uiText("Refresh", "Actualizar"))
                                .font(.system(size: 13, weight: .medium))
                                .foregroundColor(CockpitTheme.ink)
                                .frame(maxWidth: .infinity)
                                .frame(height: 42)
                                .background(CockpitTheme.elevated)
                                .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.border, lineWidth: 1))
                                .cornerRadius(12)
                        }

                        Button {
                            store.signOutCloud()
                            dismiss()
                        } label: {
                            Text(uiText("Sign out", "Cerrar sesión"))
                                .font(.system(size: 13, weight: .medium))
                                .foregroundColor(CockpitTheme.dangerRed)
                                .frame(maxWidth: .infinity)
                                .frame(height: 42)
                                .background(CockpitTheme.dangerTint)
                                .overlay(RoundedRectangle(cornerRadius: 12).stroke(CockpitTheme.dangerRed, lineWidth: 1))
                                .cornerRadius(12)
                        }
                    }
                    .padding(.top, 8)
                }
                .padding(18)
            }
            .background(CockpitTheme.popoverBg.ignoresSafeArea())
            .navigationTitle(uiText("My Cockpit account", "Mi sesión Cockpit"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(uiText("Close", "Cerrar")) { dismiss() }.foregroundColor(CockpitTheme.muted)
                }
            }
            .onAppear { loadDevices() }
        }
    }

    private func loadDevices() {
        loading = true
        statusText = nil
        Task {
            do {
                devices = try await CockpitCloudClient.fetchCloudDevices(store: store.store)
            } catch {
                statusText = error.localizedDescription
            }
            loading = false
        }
    }

    private func connectDevice(_ dev: CloudDeviceItem, forceRelay: Bool) {
        let targetUrl = forceRelay ? dev.relayOrigin : (dev.lanOrigin.isEmpty ? dev.relayOrigin : dev.lanOrigin)
        let relayUrl = dev.relayOrigin.isEmpty ? nil : dev.relayOrigin
        dismiss()
        Task {
            let res = await store.pair(
                address: targetUrl,
                otp: dev.autoOtp,
                expectedHost: dev.deviceName,
                relayUrl: relayUrl
            )
            switch res {
            case .success(let connected):
                if forceRelay && !connected.remoteUrl.isEmpty {
                    store.setForceRelay(true, for: connected)
                }
            case .failure(let err):
                store.errorAlert = (uiText("Couldn’t connect", "No se pudo conectar"), CockpitTransport.friendlyPairError(err))
            }
        }
    }
}
