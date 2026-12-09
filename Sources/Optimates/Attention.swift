import Equities
import Foundation
import SwiftUI
#if canImport(CreateML)
import CoreML
import CreateML
import TabularData
#endif

// Learning what the owner looks at, on the device: lib's attention rows
// (every company visited, every day: its visits in the 7, 30 and 90 days
// before, days since the last, marked or not; and whether it was opened
// in the week after), with each company's page's own signals
// (CompanyPage.attentionSignals), fitted by Create ML's boosted trees on
// this device, then today's rows scored: the companies most likely to be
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

    /// Fitted and scored now, or nil: no store, too little history, or no
    /// Create ML on this device.
    static func fit() async -> AttentionModel? {
        #if canImport(CreateML)
        guard let store = LocalCompanies.store else { return nil }
        return await Task.detached(priority: .utility) { () -> AttentionModel? in
            guard let visits = try? store.visitLog(), visits.count >= 20 else { return nil }
            let marked = ((try? store.habits()) ?? []).filter { $0.mark == true }.map(\.ticker)
            let today = Int32(Date.now.timeIntervalSince1970 / 86_400)
            let rows = attentionSamples(visits: visits, marked: marked, today: today, horizon: horizon)
            // Both answers, a few of each, or there's nothing to learn.
            guard rows.count >= 60, rows.contains(where: \.opened), rows.contains(where: { !$0.opened }) else { return nil }
            let cut = rows.map(\.day).sorted()[rows.count * 4 / 5]
            let (train, test) = (rows.filter { $0.day < cut }, rows.filter { $0.day >= cut })
            guard !train.isEmpty, !test.isEmpty else { return nil }
            do {
                let model = try MLBoostedTreeClassifier(trainingData: await frame(train), targetColumn: "opened")
                let predicted = try model.predictions(from: await frame(test))
                let truth = test.map { $0.opened ? "yes" : "no" }
                let right = zip(predicted, truth).filter { ($0.0 as? String) == $0.1 }.count
                let accuracy = Double(right) / Double(test.count)
                let baseline = Double(test.filter { !$0.opened }.count) / Double(test.count)
                // Today's rows, scored by the chance of "yes".
                let now = attentionToday(visits: visits, marked: marked, today: today)
                var ranked: [AttentionRank] = []
                for r in now {
                    let input = try MLDictionaryFeatureProvider(dictionary: await features(r).mapValues { NSNumber(value: $0) })
                    let out = try await model.model.prediction(from: input)
                    let p = (out.featureValue(for: "openedProbability")?.dictionaryValue["yes"] as? NSNumber)?.doubleValue ?? 0
                    ranked.append(AttentionRank(ticker: r.ticker, probability: p))
                }
                ranked.sort { $0.probability > $1.probability }
                return AttentionModel(ranked: ranked, accuracy: accuracy, baseline: baseline, rows: rows.count)
            } catch {
                print("attention: \(error)")
                return nil
            }
        }.value
        #else
        return nil
        #endif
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

    #if canImport(CreateML)
    @MainActor
    private static func frame(_ rows: [AttentionRow]) -> DataFrame {
        var df = DataFrame()
        let names = ["visits7", "visits30", "visits90", "daysSince", "marked"] + signals
        let all = rows.map(features)
        for n in names { df.append(column: Column(name: n, contents: all.map { $0[n] ?? 0 })) }
        df.append(column: Column(name: "opened", contents: rows.map { $0.opened ? "yes" : "no" }))
        return df
    }
    #endif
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
