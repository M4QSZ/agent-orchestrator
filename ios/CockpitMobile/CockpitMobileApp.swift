import SwiftUI

/// Punto de entrada principal de Cockpit Mobile para iOS (iPhone y iPad).
@main
struct CockpitMobileApp: App {
    @StateObject private var store = CockpitStore()
    @Environment(\.scenePhase) private var scenePhase

    var body: some Scene {
        WindowGroup {
            ContentView()
                .environmentObject(store)
                .environment(\.locale, Locale(identifier: store.uiLanguage.rawValue))
                .symbolRenderingMode(.hierarchical)
                .preferredColorScheme(store.isDarkTheme ? .dark : .light)
                .onOpenURL { url in
                    store.handleCloudCallbackUrl(url)
                }
                .onChange(of: scenePhase) { phase in
                    switch phase {
                    case .active:
                        store.startPolling()
                    case .background, .inactive:
                        store.stopPolling()
                    @unknown default:
                        break
                    }
                }
                .onAppear {
                    IncidentReports.shared.configure()
                    store.startPolling()
                }
        }
    }
}
