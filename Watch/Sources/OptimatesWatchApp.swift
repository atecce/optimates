import SwiftUI
import UserNotifications
import WatchKit

// The watch's Optimates: a glance at a surprise, and nothing else. The
// alerts are few by design (data/load's load-surprises: a held company's
// own move, the market taken out, ten times its usual day, two a month at
// most), so each one gets a whole screen: the company, the day's move,
// how much of it the market explains, and how unusual the rest is.

@main
struct OptimatesWatchApp: App {
    var body: some Scene {
        WindowGroup { LastSurpriseView() }
        WKNotificationScene(controller: SurpriseNotificationController.self, category: "surprise")
    }
}

/// A surprise as the payload carries it.
struct Surprise: Codable {
    let ticker: String
    let day: String
    let dayReturn: Double
    let marketPart: Double
    let surprise: Double

    init?(_ info: [AnyHashable: Any]) {
        guard let ticker = info["ticker"] as? String,
              let dayReturn = info["dayReturn"] as? Double,
              let marketPart = info["marketPart"] as? Double,
              let surprise = info["surprise"] as? Double else { return nil }
        (self.ticker, self.day, self.dayReturn, self.marketPart, self.surprise) =
            (ticker, info["day"] as? String ?? "", dayReturn, marketPart, surprise)
    }

    /// The last one received, kept for the app's own screen.
    static var last: Surprise? {
        get { UserDefaults.standard.data(forKey: "lastSurprise").flatMap { try? JSONDecoder().decode(Surprise.self, from: $0) } }
        set { UserDefaults.standard.set(newValue.flatMap { try? JSONEncoder().encode($0) }, forKey: "lastSurprise") }
    }
}

final class SurpriseNotificationController: WKUserNotificationHostingController<SurpriseGlance> {
    private var surprise: Surprise?

    override var body: SurpriseGlance { SurpriseGlance(surprise: surprise) }

    override func didReceive(_ notification: UNNotification) {
        surprise = Surprise(notification.request.content.userInfo)
        if let surprise { Surprise.last = surprise }
    }
}

private func percent(_ v: Double) -> String {
    (v >= 0 ? "+" : "") + v.formatted(.percent.precision(.fractionLength(1)))
}

/// The glance: the company and its day, the market's part and its own.
struct SurpriseGlance: View {
    let surprise: Surprise?

    var body: some View {
        if let s = surprise {
            let own = s.dayReturn - s.marketPart
            VStack(alignment: .leading, spacing: 6) {
                HStack(alignment: .firstTextBaseline) {
                    Text(s.ticker).font(.title2.bold())
                    Spacer()
                    Text(percent(s.dayReturn)).font(.title3.bold()).monospacedDigit()
                        .foregroundStyle(s.dayReturn >= 0 ? .green : .red)
                }
                Text(s.day).font(.caption2).foregroundStyle(.secondary)
                PartBar(market: s.marketPart, own: own)
                HStack {
                    Label(percent(s.marketPart), systemImage: "globe").foregroundStyle(.secondary)
                    Spacer()
                    Label(percent(own), systemImage: "building.2").foregroundStyle(own >= 0 ? .green : .red)
                }
                .font(.caption2).monospacedDigit()
                Text("\(abs(s.surprise).formatted(.number.precision(.fractionLength(0))))× its usual day")
                    .font(.headline)
                Text("Open Optimates on the phone for its page.")
                    .font(.caption2).foregroundStyle(.secondary)
            }
        } else {
            Text("A surprise, without its numbers.").font(.footnote)
        }
    }
}

/// The day's move split in two: the market's part (its beta times the
/// market's day) and the company's own, each as wide as its size.
struct PartBar: View {
    let market: Double
    let own: Double

    var body: some View {
        GeometryReader { g in
            let total = max(abs(market) + abs(own), 1e-9)
            HStack(spacing: 2) {
                RoundedRectangle(cornerRadius: 2).fill(.gray)
                    .frame(width: max(2, g.size.width * abs(market) / total))
                RoundedRectangle(cornerRadius: 2).fill(own >= 0 ? Color.green : Color.red)
            }
        }
        .frame(height: 8)
    }
}

/// The app's own screen: the last surprise, or the quiet.
struct LastSurpriseView: View {
    var body: some View {
        ScrollView {
            if let last = Surprise.last {
                SurpriseGlance(surprise: last)
            } else {
                VStack(alignment: .leading, spacing: 6) {
                    Text("Quiet").font(.title3.bold())
                    Text("Optimates taps you only when a company you hold moves far past its usual day, the market taken out: about once a month.")
                        .font(.footnote).foregroundStyle(.secondary)
                    // Asked only when tapped: the alerts are opt-in.
                    Button("Allow its taps") {
                        Task { _ = try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound]) }
                    }
                }
            }
        }
    }
}
