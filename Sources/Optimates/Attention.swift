import Equities
import Foundation
import SwiftUI

// Learning what the owner looks at, on the device: lib's attention rows
// (every company visited, every day: its visits in the 7, 30 and 90 days
// before, days since the last, marked or not; and whether it was opened
// in the week after), with each company's page's own signals
// (CompanyPage.attentionSignals), fitted by lib's boosted trees (learn: forust-ml,
// Rust; at parity with Create ML's and faster, the Apple against Rust
// screen) on this device, then today's rows scored: the companies most likely to be
// opened next. The model is fitted on the earlier days and judged on the
// latest fifth, against always guessing "not opened". Nothing leaves the
// device; the visits are the device's own (and its synced habits).

struct AttentionRank: Identifiable {
    let ticker: String
    /// The chance it's opened in the next week, as the model sees it.
    let probability: Double
    var id: String { ticker }
}

struct AttentionModel {
    let ranked: [AttentionRank]
    /// On the held-out latest days: the model's accuracy, and a constant
    /// guess's ("never opened").
    let accuracy: Double
    let baseline: Double
    let rows: Int
}

enum Attention {
    static let horizon: Int32 = 7
    /// The page's signals' names: the same columns for every company.
    static let signals = ["report", "ownPage"]

    /// Fitted and scored now, or nil: no store, or too little history.
    @MainActor
    static func fit() async -> AttentionModel? {
        guard let store = LocalCompanies.store else { return nil }
        let found = await Task.detached(priority: .utility) { () -> (rows: [AttentionRow], now: [AttentionRow])? in
            guard let visits = try? store.visitLog(), visits.count >= 20 else { return nil }
            let marked = ((try? store.habits()) ?? []).filter { $0.mark == true }.map(\.ticker)
            let today = Int32(Date.now.timeIntervalSince1970 / 86_400)
            return (attentionSamples(visits: visits, marked: marked, today: today, horizon: horizon),
                    attentionToday(visits: visits, marked: marked, today: today))
        }.value
        guard let (rows, now) = found else { return nil }
        // Both answers, a few of each, or there's nothing to learn.
        guard rows.count >= 60, rows.contains(where: \.opened), rows.contains(where: { !$0.opened }) else { return nil }
        let cut = rows.map(\.day).sorted()[rows.count * 4 / 5]
        let (train, test) = (rows.filter { $0.day < cut }, rows.filter { $0.day >= cut })
        guard !train.isEmpty, !test.isEmpty else { return nil }
        // The features on the main actor (the pages' signals), the fitting off it.
        let (trainX, testX, allX, nowX) = (train.map(vector), test.map(vector), rows.map(vector), now.map(vector))
        let label = { (r: AttentionRow) in r.opened ? 1.0 : 0.0 }
        let learner = Learner.boostedTrees(rounds: 100, depth: 4, learningRate: 0.1, classify: true)
        return await Task.detached(priority: .utility) { () -> AttentionModel? in
            // Judged on the latest fifth of days, against always guessing "not opened".
            let judged = fitPredict(learner: learner, trainX: trainX, trainY: train.map(label), testX: testX)
            guard judged.count == test.count else { return nil }
            var right = 0
            for (p, r) in zip(judged, test) where (p > 0.5) == r.opened { right += 1 }
            let accuracy = Double(right) / Double(test.count)
            let baseline = Double(test.filter { !$0.opened }.count) / Double(test.count)
            // Then fitted on every day, and today's rows scored by the chance of opening.
            let chances = fitPredict(learner: learner, trainX: allX, trainY: rows.map(label), testX: nowX)
            guard chances.count == now.count else { return nil }
            let ranked = zip(now, chances).map { AttentionRank(ticker: $0.ticker, probability: $1) }.sorted { $0.probability > $1.probability }
            return AttentionModel(ranked: ranked, accuracy: accuracy, baseline: baseline, rows: rows.count)
        }.value
    }

    /// The features' names, in a row's vector's order.
    static let names = ["visits7", "visits30", "visits90", "daysSince", "marked"] + signals

    /// A row as the learner reads it: its features in `names`' order.
    @MainActor
    static func vector(_ r: AttentionRow) -> [Double] {
        let f = features(r)
        return names.map { f[$0] ?? 0 }
    }

    /// A row's features: its history, and its company's page's signals.
    @MainActor
    static func features(_ r: AttentionRow) -> [String: Double] {
        var f: [String: Double] = [
            "visits7": Double(r.visits7), "visits30": Double(r.visits30), "visits90": Double(r.visits90),
            "daysSince": Double(r.daysSince), "marked": r.marked ? 1 : 0,
        ]
        let page = CompanyPages.page(for: r.ticker).attentionSignals
        for s in signals { f[s] = page[s] ?? 0 }
        return f
    }

}

/// The sidebar's section: the companies the device expects the owner to
/// open next, and how well its model has done.
struct LikelyNext: View {
    let model: AttentionModel

    var body: some View {
        Section {
            ForEach(model.ranked.prefix(5)) { r in
                HStack {
                    Text(r.ticker.uppercased())
                    Spacer()
                    Text(r.probability.formatted(.percent.precision(.fractionLength(0)))).font(.caption).foregroundStyle(.secondary).monospacedDigit()
                }
                .tag(r.ticker.uppercased())
            }
        } header: {
            Text("Likely next")
        } footer: {
            Text("Learned on this device from your visits (\(model.rows.formatted()) company-days): right \(model.accuracy.formatted(.percent.precision(.fractionLength(0)))) of the latest days, against \(model.baseline.formatted(.percent.precision(.fractionLength(0)))) for always guessing \"not opened\".")
        }
    }
}
