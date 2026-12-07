// Create ML's gradient-boosted trees on trees.rs's splits: for each
// WINDOW-DATE-FOLD-train.csv in DIR, an MLBoostedTreeRegressor of log
// price-to-book on the industry (a category) and the inputs, its
// predictions for the matching -test.csv written beside it, one a line in
// the test table's order (-predictions.csv); the seconds each window's fits
// took to createml-seconds.txt. The same hyperparameters as trees.rs's
// forust: 300 rounds, depth 5, step 0.1.
//
//     swift data/load/examples/trees.swift DIR

import CreateML
import Foundation
import TabularData

let dir = URL(fileURLWithPath: CommandLine.arguments[1])
let features = ["industry", "log_book", "roe", "earnings_3y_to_book", "cash_flow_to_book",
                "leverage", "rnd_to_book", "cost_of_equity", "persistence"]
let parameters = MLBoostedTreeRegressor.ModelParameters(
    validation: .none, maxDepth: 5, maxIterations: 300, minLossReduction: 0, minChildWeight: 1,
    randomSeed: 42, stepSize: 0.1, earlyStoppingRounds: nil, rowSubsample: 1, columnSubsample: 1)

// Every column a number but the ticker and the industry; empty is missing.
var types: [String: CSVType] = ["ticker": .string, "industry": .string, "log_pb": .double]
for f in features.dropFirst() { types[f] = .double }

let trains = try FileManager.default.contentsOfDirectory(atPath: dir.path)
    .filter { $0.hasSuffix("-train.csv") }.sorted()
var seconds: [String: Double] = [:]
for (i, file) in trains.enumerated() {
    let stem = String(file.dropLast("-train.csv".count))
    let window = String(stem.prefix { $0 != "-" })
    let train = try DataFrame(contentsOfCSVFile: dir.appendingPathComponent(file), types: types)
    let test = try DataFrame(contentsOfCSVFile: dir.appendingPathComponent(stem + "-test.csv"), types: types)
    let start = Date()
    let model = try MLBoostedTreeRegressor(trainingData: train, targetColumn: "log_pb",
                                           featureColumns: features, parameters: parameters)
    seconds[window, default: 0] += Date().timeIntervalSince(start)
    let predicted = try model.predictions(from: test)
    let lines = predicted.assumingType(Double.self).map { $0.map { String($0) } ?? "" }.joined(separator: "\n") + "\n"
    try lines.write(to: dir.appendingPathComponent(stem + "-predictions.csv"), atomically: true, encoding: .utf8)
    FileHandle.standardError.write("\(i + 1)/\(trains.count) \(stem): \(train.rows.count) rows\n".data(using: .utf8)!)
}
let summary = seconds.sorted { $0.key < $1.key }.map { "\($0.key): \(String(format: "%.1f", $0.value)) s" }.joined(separator: "\n") + "\n"
try summary.write(to: dir.appendingPathComponent("createml-seconds.txt"), atomically: true, encoding: .utf8)
