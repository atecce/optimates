import SwiftUI
#if canImport(FoundationModels)
import FoundationModels
#endif

// A company's figures in a few sentences, written on the device by Apple's
// own language model (Foundation Models, iOS 26 and Apple Intelligence):
// the latest fiscal year's against the one before, and the market's view
// today, nothing else. Nothing leaves the phone. Without the model (an
// older iPhone or OS, Apple Intelligence off) there's no row at all.

/// The figures the brief is written from, as lines of text: each item's
/// last two fiscal years and the change, then the market's latest.
func briefFacts(_ page: CompanyPage, _ data: CompanyData?) -> String? {
    let ticker = page.ticker
    guard let data, let currency = data["USD"] != nil ? "USD" : data.keys.sorted().first,
          let lines = data[currency] else { return nil }
    let year = Calendar(identifier: .gregorian)
    func amount(_ v: Double) -> String {
        currency == "USD" ? compactDollars(v) : "\(currency) \(compactDollars(v).replacingOccurrences(of: "$", with: ""))"
    }
    var facts: [String] = []
    let items: [(String, Source)] = [
        ("revenue", .reported(.revenue, .year)),
        ("operating income", .reported(.operatingIncome, .year)),
        ("net income", .reported(.netIncome, .year)),
        ("operating cash flow", .reported(.netCashProvidedByOperatingActivities, .year)),
        ("research and development", .reported(.researchAndDevelopment, .year)),
        ("stockholders' equity", .reported(.stockholdersEquity, .pointInTime)),
    ]
    for (name, source) in items {
        guard let points = lines[source], let last = points.last else { continue }
        var line = "\(name): \(amount(last.value)) (\(year.component(.year, from: last.time)))"
        // The same point a year before, for a flow; four quarters back's
        // end, for a stock.
        if let before = points.last(where: { $0.time < last.time.addingTimeInterval(-300 * 86_400) }), before.value != 0 {
            let change = (last.value / before.value - 1) * 100
            line += ", against \(amount(before.value)) a year before (\(change >= 0 ? "+" : "")\(change.formatted(.number.precision(.fractionLength(0))))%)"
        }
        facts.append(line)
    }
    let market: [(String, MarketField, Bool)] = [
        ("market value", .marketCap, false),
        ("price to book", .priceToBook, false),
        ("return on equity, last four quarters", .returnOnEquity, true),
        ("earnings yield", .earningsYield, true),
    ]
    for (name, field, percent) in market {
        guard let last = lines[.market(field)]?.last else { continue }
        let value = field == .marketCap ? amount(last.value)
            : percent ? "\((last.value * 100).formatted(.number.precision(.fractionLength(1))))%"
            : last.value.formatted(.number.precision(.fractionLength(1)))
        facts.append("\(name): \(value) (\(last.time.formatted(date: .abbreviated, time: .omitted)))")
    }
    // The company's own: its operating metrics (the page's briefExtras).
    facts += page.briefExtras(lines)
    let about = page.briefContext.map { "What it is: \($0)\n" } ?? ""
    return facts.count < 2 ? nil : "Company: \(ticker.uppercased())\n" + about + facts.joined(separator: "\n")
}

/// The brief's row, under the company's branches: on a device with the
/// model, a button that writes it; elsewhere, nothing.
struct CompanyBrief: View {
    /// The company's page (Companies.swift): what it is, and its own figures.
    let page: CompanyPage
    let data: CompanyData?

    var body: some View {
        #if canImport(FoundationModels)
        if #available(iOS 26.0, macOS 26.0, *), SystemLanguageModel.default.isAvailable,
           let facts = briefFacts(page, data) {
            BriefWriter(ticker: page.ticker, facts: facts)
        }
        #endif
    }
}

#if canImport(FoundationModels)
/// What the model writes: a structure, not free text (guided generation).
@available(iOS 26.0, macOS 26.0, *)
@Generable
struct Brief {
    @Guide(description: "One sentence: the most important thing the figures show about the company this year.")
    var headline: String
    @Guide(description: "Two to four short sentences, each about one change in the figures and what it suggests. Cite the numbers.")
    var points: [String]
    @Guide(description: "One sentence on what the market's valuation (market value, price to book, earnings yield) implies, without advice.")
    var valuation: String
}

@available(iOS 26.0, macOS 26.0, *)
private struct BriefWriter: View {
    let ticker: String
    let facts: String
    @State private var brief: Brief?
    @State private var writing = false
    @State private var error: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Label("Brief", systemImage: "apple.intelligence").font(.headline)
                Spacer()
                if writing {
                    ProgressView()
                } else {
                    Button(brief == nil ? "Write" : "Again") { Task { await write() } }
                        .buttonStyle(.bordered)
                }
            }
            if let brief {
                Text(brief.headline).font(.subheadline).bold()
                ForEach(Array(brief.points.enumerated()), id: \.offset) { _, p in
                    Text("• " + p).font(.subheadline)
                }
                Text(brief.valuation).font(.subheadline).foregroundStyle(.secondary)
            }
            if let error {
                Text(error).font(.caption).foregroundStyle(.red)
            }
            Text("Written on this iPhone by Apple's model from the figures below. It can be wrong.")
                .font(.caption2).foregroundStyle(.tertiary)
        }
        .padding(12)
        .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 10))
        // A new company's figures: the last one's brief no longer applies.
        .onChange(of: facts) { brief = nil; error = nil }
    }

    private func write() async {
        writing = true
        defer { writing = false }
        let session = LanguageModelSession(instructions: """
            You summarize a public company's reported financial figures for an investor. \
            Use only the figures given; never add facts, figures or events that aren't in them. \
            Say plainly when a figure fell. Don't recommend buying or selling.
            """)
        do {
            brief = try await session.respond(to: facts, generating: Brief.self).content
            error = nil
        } catch {
            self.error = String(describing: error)
        }
    }
}
#endif
