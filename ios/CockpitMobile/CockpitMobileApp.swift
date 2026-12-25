import SwiftUI
import UserNotifications

/// Notification delegate so iOS presents turn-completion banners even while the user is
/// viewing a different chat in Cockpit, and jumps directly to that thread when tapped.
final class CockpitNotificationDelegate: NSObject, UNUserNotificationCenterDelegate {
    weak var store: CockpitStore?

    func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification,
        withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        completionHandler([.banner, .sound, .list])
    }

    func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        didReceive response: UNNotificationResponse,
        withCompletionHandler completionHandler: @escaping () -> Void
    ) {
        if let threadId = response.notification.request.content.userInfo["thread_id"] as? String,
           !threadId.isEmpty {
            Task { @MainActor [weak store] in
                store?.selectThread(threadId)
            }
        }
        completionHandler()
    }
}

/// Punto de entrada principal de Cockpit Mobile para iOS (iPhone y iPad).
@main
struct CockpitMobileApp: App {
    @StateObject private var store = CockpitStore()
    @Environment(\.scenePhase) private var scenePhase
    private let notificationDelegate = CockpitNotificationDelegate()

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
                        store.handleBecomeActive()
                    case .background:
                        store.handleEnterBackground()
                    case .inactive:
                        break
                    @unknown default:
                        break
                    }
                }
                .onAppear {
                    notificationDelegate.store = store
                    UNUserNotificationCenter.current().delegate = notificationDelegate
                    IncidentReports.shared.configure()
                    store.handleBecomeActive()
                }
        }
    }
}
