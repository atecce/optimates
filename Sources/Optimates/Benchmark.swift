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
    /// A neural network trained by Apple's MLX on the GPU, where it applies.
    var mlx: (seconds: Double, error: Double)? = nil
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
                            if let m = r.mlx { Text("MLX (GPU): \(cell(m))").font(.caption).monospacedDigit() }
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
        results.map { "\($0.dataset)\t\($0.learner)\t\($0.rows)\tapple \(cell($0.apple))\trust \(cell($0.rust))\tmlx \(cell($0.mlx))" }.joined(separator: "\n")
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
        // The valuation rows: November 2026's companies, folds 0-3 against 4.
        let (vtrain, vtest) = valuationTables()
        out.append(compare("Valuation, November 2026 (log price-to-book)", "linear", vtrain, vtest, classify: false, .linear))
        out.append(compare("Valuation, November 2026 (log price-to-book)", "boosted trees", vtrain, vtest, classify: false, trees(false)))
        #if canImport(MLX)
        // The network on the GPU, beside each regression's trees.
        for i in out.indices where out[i].learner == "boosted trees" && !out[i].dataset.contains("classification") {
            let (train, test) = out[i].dataset.hasPrefix("Valuation") ? (vtrain, vtest) : (friedman(rows: UInt32(out[i].rows), seed: 1, classify: false), test)
            out[i].mlx = MLXBench.compare(train, test)
        }
        #endif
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
            // Naming validation picks the current initializer (the bare one is deprecated).
            var p = MLBoostedTreeRegressor.ModelParameters(validation: .none)
            (p.maxIterations, p.maxDepth, p.stepSize, p.validation) = (Int(rounds), Int(depth), step, .none)
            let m = try MLBoostedTreeRegressor(trainingData: frame(train, label: false), targetColumn: "y", parameters: p)
            return try m.predictions(from: testFrame).compactMap { $0 as? Double }
        }
    }
    #endif
}

extension BenchmarkView {
    /// November 2026's companies: folds 0-3 to train, fold 4 to value, the
    /// missing inputs zero (the same table for every learner).
    nonisolated static func valuationTables() -> (Equities.Table, Equities.Table) {
        let clean = { (x: [Double]) in x.map { $0.isFinite ? $0 : 0 } }
        let train = BenchmarkValuation.rows.filter { $0.fold != 4 }
        let test = BenchmarkValuation.rows.filter { $0.fold == 4 }
        return (Equities.Table(x: train.map { clean($0.x) }, y: train.map(\.logPB)),
                Equities.Table(x: test.map { clean($0.x) }, y: test.map(\.logPB)))
    }
}

#if canImport(MLX)
import MLX
import MLXNN
import MLXOptimizers

/// Two hidden layers of 64 with ReLU: the network of the Mac's test
/// (data/mlx's mlx-valuation), here on the phone's GPU.
final class BenchmarkNetwork: Module, UnaryLayer {
    @ModuleInfo var layers: [Linear]

    init(inputs: Int) {
        layers = [Linear(inputs, 64), Linear(64, 64), Linear(64, 1)]
    }

    func callAsFunction(_ x: MLXArray) -> MLXArray {
        var h = x
        for layer in layers.dropLast() { h = relu(layer(h)) }
        return layers[layers.count - 1](h)
    }
}

enum MLXBench {
    /// Trained on `train` (inputs standardized by its means and spreads),
    /// by Adam on the squared error in mini-batches of 256, each step
    /// evaluated; timed with predicting `test`, and its error there (root
    /// mean squared).
    nonisolated static func compare(_ train: Equities.Table, _ test: Equities.Table) -> (seconds: Double, error: Double)? {
        let k = train.x.first?.count ?? 0, n = train.x.count
        guard k > 0, n > 1, !test.x.isEmpty else { return nil }
        var mean = [Double](repeating: 0, count: k), sd = [Double](repeating: 1, count: k)
        for j in 0..<k {
            var s = 0.0
            for r in train.x { s += r[j] }
            mean[j] = s / Double(n)
            var v = 0.0
            for r in train.x { v += (r[j] - mean[j]) * (r[j] - mean[j]) }
            sd[j] = max((v / Double(n - 1)).squareRoot(), 1e-9)
        }
        func flat(_ rows: [[Double]]) -> [Float] {
            var out: [Float] = []
            out.reserveCapacity(rows.count * k)
            for r in rows { for j in 0..<k { out.append(Float(max(-5, min(5, (r[j] - mean[j]) / sd[j])))) } }
            return out
        }
        let clock = ContinuousClock()
        var predictions: [Float] = []
        let time = clock.measure {
            let model = BenchmarkNetwork(inputs: k)
            eval(model)
            let optimizer = Adam(learningRate: 1e-3)
            func loss(model: BenchmarkNetwork, x: MLXArray, y: MLXArray) -> MLXArray {
                mseLoss(predictions: model(x), targets: y, reduction: .mean)
            }
            let step = valueAndGrad(model: model, loss)
            let xs = flat(train.x), ys = train.y.map(Float.init)
            let epochs = max(10, min(300, 100_000 / n))
            for epoch in 0..<epochs {
                // A fixed shuffle per epoch, so runs repeat.
                let offset = (epoch * 7919) % n
                let order = (0..<n).map { ($0 * 7 + offset) % n }
                for start in stride(from: 0, to: n, by: 256) {
                    let batch = order[start..<min(start + 256, n)]
                    var bx: [Float] = [], by: [Float] = []
                    for i in batch { bx.append(contentsOf: xs[(i * k)..<((i + 1) * k)]); by.append(ys[i]) }
                    let (_, grads) = step(model, MLXArray(bx, [batch.count, k]), MLXArray(by, [batch.count, 1]))
                    optimizer.update(model: model, gradients: grads)
                    eval(model, optimizer)
                }
            }
            predictions = model(MLXArray(flat(test.x), [test.x.count, k])).asArray(Float.self)
        }
        guard predictions.count == test.y.count else { return nil }
        var sum = 0.0
        for (p, y) in zip(predictions, test.y) { sum += (Double(p) - y) * (Double(p) - y) }
        let seconds = Double(time.components.seconds) + Double(time.components.attoseconds) / 1e18
        return (seconds, (sum / Double(test.y.count)).squareRoot())
    }
}
#endif
