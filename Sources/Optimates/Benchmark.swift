import Equities
import Foundation
import SwiftUI
#if canImport(CreateML)
import CreateML
import TabularData
#endif

// Apple's learners against Rust's, on this device, on the same rows: Create
// ML's MLLinearRegressor, MLLogisticRegressionClassifier and MLBoostedTree*
// against lib's learn::fit_predict (least squares, Newton's logistic
// regression, forust-ml's boosted trees), with the same settings. On
// Friedman's benchmark table (lib's friedman, the same rows on every
// device) at three sizes, and on this device's own attention rows (what
// it learns the owner opens). Each: seconds to fit and predict, and the
// error on rows it didn't see (root mean squared error, or the share
// classified wrong).

struct BenchmarkResult: Identifiable {
    let dataset: String
    let learner: String
    let rows: Int
    let apple: (seconds: Double, error: Double)?
    let rust: (seconds: Double, error: Double)?
    var id: String { "\(dataset)|\(learner)|\(rows)" }
}

struct BenchmarkView: View {
    static let tag = "★ benchmark"
    @State private var results: [BenchmarkResult] = []
    @State private var running = false

    var body: some View {
        List {
            Section {
                Button(running ? "Running…" : "Run on this device") { Task { await run() } }.disabled(running)
            } footer: {
                Text("Create ML against lib's Rust learners, each fitting the same rows with the same settings (trees: 100 rounds, depth 6, step 0.3). Error: root mean squared error for a regression, the share classified wrong for a classifier, on rows neither saw.")
            }
            ForEach(Array(Dictionary(grouping: results, by: \.dataset).keys.sorted()), id: \.self) { dataset in
                Section(dataset) {
                    ForEach(results.filter { $0.dataset == dataset }) { r in
                        VStack(alignment: .leading, spacing: 2) {
                            Text("\(r.learner), \(r.rows.formatted()) rows").font(.subheadline.bold())
                            Text("Create ML: \(cell(r.apple))").font(.caption).monospacedDigit()
                            Text("Rust:      \(cell(r.rust))").font(.caption).monospacedDigit()
                        }
                    }
                }
            }
            if !results.isEmpty {
                ShareLink(item: report) { Label("Share the results", systemImage: "square.and.arrow.up") }
            }
        }
        .navigationTitle("Apple against Rust")
    }

    private func cell(_ c: (seconds: Double, error: Double)?) -> String {
        guard let c else { return "–" }
        return "\(c.seconds.formatted(.number.precision(.fractionLength(3)))) s, error \(c.error.formatted(.number.precision(.fractionLength(3))))"
    }

    private var report: String {
        results.map { "\($0.dataset)\t\($0.learner)\t\($0.rows)\tapple \(cell($0.apple))\trust \(cell($0.rust))" }.joined(separator: "\n")
    }

    @MainActor
    private func run() async {
        running = true
        defer { running = false }
        results = []
        let found = await Task.detached(priority: .userInitiated) { Self.all() }.value
        results = found
    }

    /// Every comparison, in turn.
    nonisolated private static func all() -> [BenchmarkResult] {
        var out: [BenchmarkResult] = []
        let test = friedman(rows: 2_000, seed: 99, classify: false)
        for n: UInt32 in [1_000, 10_000, 50_000] {
            let train = friedman(rows: n, seed: 1, classify: false)
            out.append(compare("Friedman, regression", "linear", train, test, classify: false, .linear))
            out.append(compare("Friedman, regression", "boosted trees", train, test, classify: false, trees(false)))
        }
        let ctest = friedman(rows: 2_000, seed: 98, classify: true)
        let ctrain = friedman(rows: 10_000, seed: 2, classify: true)
        out.append(compare("Friedman, classification", "logistic", ctrain, ctest, classify: true, .logistic))
        out.append(compare("Friedman, classification", "boosted trees", ctrain, ctest, classify: true, trees(true)))
        return out
    }

    nonisolated private static func trees(_ classify: Bool) -> Learner {
        .boostedTrees(rounds: 100, depth: 6, learningRate: 0.3, classify: classify)
    }

    nonisolated private static func compare(_ dataset: String, _ name: String, _ train: Equities.Table, _ test: Equities.Table, classify: Bool, _ learner: Learner) -> BenchmarkResult {
        func error(_ p: [Double]) -> Double {
            guard p.count == test.y.count else { return .nan }
            if classify {
                var wrong = 0
            for (a, b) in zip(p, test.y) where (a > 0.5) != (b > 0.5) { wrong += 1 }
            return Double(wrong) / Double(p.count)
            }
            var sum = 0.0
            for (a, b) in zip(p, test.y) { sum += (a - b) * (a - b) }
            return (sum / Double(p.count)).squareRoot()
        }
        let clock = ContinuousClock()
        var rustP: [Double] = []
        let rustTime = clock.measure { rustP = fitPredict(learner: learner, trainX: train.x, trainY: train.y, testX: test.x) }
        let rust = (seconds: seconds(rustTime), error: error(rustP))
        var apple: (seconds: Double, error: Double)?
        #if canImport(CreateML)
        var appleP: [Double] = []
        let appleTime = clock.measure { appleP = (try? createML(learner, train, test)) ?? [] }
        if !appleP.isEmpty { apple = (seconds(appleTime), error(appleP)) }
        #endif
        return BenchmarkResult(dataset: dataset, learner: name, rows: train.y.count, apple: apple, rust: rust)
    }

    nonisolated private static func seconds(_ d: Duration) -> Double {
        Double(d.components.seconds) + Double(d.components.attoseconds) / 1e18
    }

    #if canImport(CreateML)
    nonisolated private static func frame(_ t: Equities.Table, label: Bool?) -> DataFrame {
        var df = DataFrame()
        for j in 0..<(t.x.first?.count ?? 0) { df.append(column: Column(name: "x\(j)", contents: t.x.map { $0[j] })) }
        if let label {
            if label { df.append(column: Column(name: "y", contents: t.y.map { $0 > 0.5 ? "1" : "0" })) }
            else { df.append(column: Column(name: "y", contents: t.y)) }
        }
        return df
    }

    /// Create ML's predictions: values for a regression; for a classifier,
    /// 1 or 0 by its label (what it'd answer).
    nonisolated private static func createML(_ learner: Learner, _ train: Equities.Table, _ test: Equities.Table) throws -> [Double] {
        let testFrame = frame(test, label: nil)
        switch learner {
        case .linear:
            let m = try MLLinearRegressor(trainingData: frame(train, label: false), targetColumn: "y")
            return try m.predictions(from: testFrame).compactMap { $0 as? Double }
        case .logistic:
            let m = try MLLogisticRegressionClassifier(trainingData: frame(train, label: true), targetColumn: "y")
            return try m.predictions(from: testFrame).compactMap { ($0 as? String).map { $0 == "1" ? 1 : 0 } }
        case let .boostedTrees(rounds, depth, step, classify):
            if classify {
                var p = MLBoostedTreeClassifier.ModelParameters()
                (p.maxIterations, p.maxDepth, p.stepSize, p.validation) = (Int(rounds), Int(depth), step, .none)
                let m = try MLBoostedTreeClassifier(trainingData: frame(train, label: true), targetColumn: "y", parameters: p)
                return try m.predictions(from: testFrame).compactMap { ($0 as? String).map { $0 == "1" ? 1 : 0 } }
            }
            var p = MLBoostedTreeRegressor.ModelParameters()
            (p.maxIterations, p.maxDepth, p.stepSize, p.validation) = (Int(rounds), Int(depth), step, .none)
            let m = try MLBoostedTreeRegressor(trainingData: frame(train, label: false), targetColumn: "y", parameters: p)
            return try m.predictions(from: testFrame).compactMap { $0 as? Double }
        }
    }
    #endif
}
