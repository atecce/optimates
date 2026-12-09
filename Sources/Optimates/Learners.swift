import Charts
import Equities
import Foundation
import SwiftUI
#if canImport(CreateML)
import CoreML
import CreateML
import TabularData
#endif

// Models learned on the device, one per CompanyPage.learners entry: lib's
// learning::lagged lines the series up by quarter (the features a quarter
// or more before the target), Create ML fits a linear regression on this
// phone, holding out the last four quarters to say how far off it is
// against the plainest guess (the target the same as the last known), and
// the latest features predict the quarter to come. The data is the
// company's own figures, already on the device; nothing is sent anywhere.

struct LearnedFit {
    struct Point: Identifiable {
        let quarter: Int32
        let actual: Double
        let fitted: Double
        let heldOut: Bool
        var id: Int32 { quarter }
        var date: Date { quarterEnd(quarter) }
    }
    let learner: CompanyLearner
    let points: [Point]
    /// The quarter to come and its prediction, if the features have it.
    let next: (quarter: Int32, value: Double)?
    /// Mean absolute error over the held-out quarters, as a fraction of the
    /// actual: the model's, and "the same as the last known"'s.
    let error: Double
    let naiveError: Double?
}

/// A quarter index (year × 4 + quarter − 1) as the quarter's last day.
func quarterEnd(_ q: Int32) -> Date {
    let year = Int(q) / 4, month = (Int(q) % 4) * 3 + 3
    let first = Calendar(identifier: .gregorian).date(from: DateComponents(timeZone: TimeZone(identifier: "UTC"), year: year, month: month, day: 1))!
    return Calendar(identifier: .gregorian).date(byAdding: DateComponents(month: 1, day: -1), to: first)!
}

private func quarterName(_ q: Int32) -> String { "Q\(Int(q) % 4 + 1) \(Int(q) / 4)" }

enum Learn {
    static let heldOut = 4

    static func fit(_ learner: CompanyLearner, _ lines: [Source: [Point]]) async -> LearnedFit? {
        #if canImport(CreateML)
        guard let target = lines[learner.target.1] else { return nil }
        // The features the company has (not every company reports R&D, say).
        let used = learner.features.filter { !(lines[$0.1] ?? []).isEmpty }
        guard !used.isEmpty else { return nil }
        let learner = CompanyLearner(title: learner.title, target: learner.target, features: used, lag: learner.lag)
        let features = used.map { lines[$0.1] ?? [] }
        let lagged = Equities.lagged(target: target.observations, features: features.map(\.observations), lag: learner.lag)
        let rows = lagged.rows
        guard rows.count >= heldOut + 6 else { return nil }
        let names = learner.features.indices.map { "f\($0)" }
        let frame:  ([LaggedRow], Bool) -> DataFrame = { rows, withTarget in
            var df = DataFrame()
            for (i, n) in names.enumerated() { df.append(column: Column(name: n, contents: rows.map { $0.features[i] })) }
            if withTarget { df.append(column: Column(name: "target", contents: rows.map(\.target))) }
            return df
        }
        let lag = learner.lag
        return await Task.detached(priority: .utility) { () -> LearnedFit? in
            do {
                return try train(learner, rows, lagged.next, lag, frame)
            } catch {
                print("learner \(learner.title): \(error)")
                return nil
            }
        }.value
        #else
        return nil
        #endif
    }

    #if canImport(CreateML)
    private static func train(_ learner: CompanyLearner, _ rows: [LaggedRow], _ nextRow: LaggedRow?, _ lag: UInt32,
                              _ frame: ([LaggedRow], Bool) -> DataFrame) throws -> LearnedFit? {
            do {
                let train = Array(rows.dropLast(heldOut)), test = Array(rows.suffix(heldOut))
                // Judged on quarters it didn't see; then fitted on all of them.
                let judge = try MLLinearRegressor(trainingData: frame(train, true), targetColumn: "target")
                let tested = try judge.predictions(from: frame(test, false)).compactMap { $0 as? Double }
                let model = try MLLinearRegressor(trainingData: frame(rows, true), targetColumn: "target")
                let fitted = try model.predictions(from: frame(Array(rows.dropLast(heldOut)), false)).compactMap { $0 as? Double }
                guard tested.count == test.count, fitted.count == train.count else { return nil }
                let errors: [Double] = zip(tested, test).map { relative($0, $1.target) }
                let err = errors.reduce(0, +) / Double(test.count)
                // The plainest guess: the last known target, `lag` quarters back.
                let known = Dictionary(rows.map { ($0.quarter, $0.target) }, uniquingKeysWith: { a, _ in a })
                let naive: [Double] = test.compactMap { r in known[r.quarter - Int32(lag)].map { relative($0, r.target) } }
                var points = zip(train, fitted).map { LearnedFit.Point(quarter: $0.quarter, actual: $0.target, fitted: $1, heldOut: false) }
                points += zip(test, tested).map { LearnedFit.Point(quarter: $0.quarter, actual: $0.target, fitted: $1, heldOut: true) }
                var next: (Int32, Double)?
                if let n = nextRow, let v = try model.predictions(from: frame([n], false)).first as? Double { next = (n.quarter, v) }
                return LearnedFit(learner: learner, points: points, next: next, error: err,
                                  naiveError: naive.count == test.count ? naive.reduce(0, +) / Double(naive.count) : nil)
            }
    }
    #endif
}

/// A company's learners, each fitted on the device when its figures are in.
struct LearnersView: View {
    let page: CompanyPage
    let data: CompanyData?
    @State private var fits: [LearnedFit] = []
    /// Why a learner has no model here: said, not left blank.
    @State private var missing: [String] = []

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            ForEach(Array(fits.enumerated()), id: \.offset) { _, fit in
                LearnedFitView(fit: fit)
            }
            ForEach(missing, id: \.self) { m in
                Label(m, systemImage: "brain").font(.caption).foregroundStyle(.secondary)
            }
        }
        .task(id: data?.count ?? 0) {
            guard let lines = data?["USD"] ?? data?.values.first else { return }
            var all: [LearnedFit] = [], none: [String] = []
            for l in page.learners {
                if let f = await Learn.fit(l, lines) { all.append(f) }
                else { none.append("No model learned for \(l.target.0): fewer than \(Learn.heldOut + 6) quarters with the figures it needs, or no Create ML on this device.") }
            }
            (fits, missing) = (all, none)
        }
    }
}

private struct LearnedFitView: View {
    let fit: LearnedFit

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Label("Learned on this device: \(fit.learner.title)", systemImage: "brain").font(.subheadline.bold())
            Chart {
                ForEach(fit.points) { p in
                    LineMark(x: .value("quarter", p.date), y: .value("value", p.actual)).foregroundStyle(by: .value("", "actual"))
                    PointMark(x: .value("quarter", p.date), y: .value("value", p.fitted))
                        .foregroundStyle(by: .value("", p.heldOut ? "predicted, unseen" : "fitted"))
                        .symbolSize(p.heldOut ? 40 : 14)
                }
                if let next = fit.next {
                    PointMark(x: .value("quarter", quarterEnd(next.quarter)), y: .value("value", next.value))
                        .foregroundStyle(by: .value("", "next quarter"))
                        .symbol(.diamond).symbolSize(60)
                }
            }
            .frame(height: 160)
            Text(summary).font(.caption).foregroundStyle(.secondary)
        }
        .padding(12)
        .background(.quaternary.opacity(0.4), in: RoundedRectangle(cornerRadius: 10))
    }

    private var summary: String {
        var s = "Off by \(fit.error.formatted(.percent.precision(.fractionLength(1)))) on average over the last \(Learn.heldOut) quarters, which it didn't see"
        if let n = fit.naiveError { s += ", against \(n.formatted(.percent.precision(.fractionLength(1)))) for guessing the last quarter again" }
        s += "."
        if let next = fit.next {
            s += " \(quarterName(next.quarter)): \(compactDollarsOrNumber(next.value, fit.learner.target.1))."
        }
        return s + " A linear regression fitted by Create ML on this device; it can be wrong."
    }
}

/// Dollars for a reported item, a plain number for a metric.
private func compactDollarsOrNumber(_ v: Double, _ source: Source) -> String {
    if case .reported = source { return compactDollars(v) }
    return v.formatted(.number.precision(.fractionLength(0...1)))
}

/// How far a prediction is from the actual, as a fraction of it.
private func relative(_ predicted: Double, _ actual: Double) -> Double {
    abs(predicted - actual) / max(abs(actual), 1e-9)
}
