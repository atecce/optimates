import Foundation
#if os(iOS)
import CloudKit
import UIKit
import UserNotifications
#endif

/// Push notifications, to the phone and the watch beside it: the Mac's
/// jobs write an Alert record to the container's public database (a short
/// lease's premium shrinking: lease-alerts), and a subscription to new
/// Alert records has CloudKit push each one, its title and body read from
/// the record's fields. No server of our own sends anything. The watch
/// shows what the phone gets, when the phone is locked.
enum Notifications {
    /// At launch: ask once, register with APNs, and subscribe once.
    static func start() {
        #if os(iOS)
        Task { await subscribe() }
        #endif
    }

    #if os(iOS)
    private static let subscriptionID = "alerts-v1"
    private static let subscribedKey = "notifications.subscribed.\(subscriptionID)"

    private static func subscribe() async {
        let center = UNUserNotificationCenter.current()
        guard (try? await center.requestAuthorization(options: [.alert, .sound, .badge])) == true else { return }
        await MainActor.run { UIApplication.shared.registerForRemoteNotifications() }
        guard !UserDefaults.standard.bool(forKey: subscribedKey) else { return }
        let subscription = CKQuerySubscription(recordType: "Alert", predicate: NSPredicate(value: true),
                                               subscriptionID: subscriptionID, options: [.firesOnRecordCreation])
        let info = CKSubscription.NotificationInfo()
        // A format with no translation is its own: "%1$@" shows the field.
        info.titleLocalizationKey = "%1$@"
        info.titleLocalizationArgs = ["title"]
        info.alertLocalizationKey = "%1$@"
        info.alertLocalizationArgs = ["body"]
        info.soundName = "default"
        info.desiredKeys = ["url", "kind"]
        subscription.notificationInfo = info
        do {
            _ = try await CKContainer(identifier: HabitMirror.container).publicCloudDatabase.save(subscription)
            UserDefaults.standard.set(true, forKey: subscribedKey)
        } catch {
            print("notifications: \(error)")
        }
    }
    #endif
}
