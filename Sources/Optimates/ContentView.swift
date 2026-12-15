import Charts
import Equities
import SwiftUI

struct ContentView: View {
    @State private var tickers: [String] = []
    @State private var ticker: String?
    @State private var search = ""
    @State private var error: String?
    @State private var loading = true
    /// Asking the API now, and when it last failed.
    @State private var trying = false
    @State private var lastTried: Date?
    @State private var showSettings = false
    /// The server couldn't be reached, or wants a sign-in: said in a line at
    /// the top of the list, never in a sheet over it. The app keeps working
    /// from what's on the device.
    @State private var needsSignIn = false
    /// What the device has learned the owner opens (Attention.swift).
    @State private var attention: AttentionModel?
    /// Bumped after the settings change, to load the companies again.
    @State private var loads = 0

    init() {
        // Clears what an earlier version kept for InfluxDB.
        _ = ServerSettings.load()
    }

    var body: some View {
        NavigationSplitView {
            List(selection: $ticker) {
                if let error {
                    // Offline or signed out: a line, not a wall.
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Image(systemName: needsSignIn ? "person.crop.circle.badge.exclamationmark" : "wifi.slash")
                            .foregroundStyle(.secondary)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(needsSignIn ? "Signed out of the server: showing what's on this device" : "Server unreachable: showing what's on this device")
                                .font(.caption)
                            Text(error + (lastTried.map { " · tried \($0.formatted(date: .omitted, time: .standard))" } ?? ""))
                                .font(.caption2).foregroundStyle(.secondary).lineLimit(3)
                        }
                        Spacer()
                        if trying {
                            ProgressView().controlSize(.small)
                        } else if needsSignIn {
                            Button("Sign in") { showSettings = true }.font(.caption).buttonStyle(.borderless)
                        } else {
                            Button("Retry") { loads += 1 }.font(.caption).buttonStyle(.borderless)
                        }
                    }
                    .selectionDisabled()
                }
                if search.isEmpty {
                    Label("Portfolio", systemImage: "chart.pie").tag(PortfolioView.tag)
                    Label("Money", systemImage: "banknote").tag(MoneyView.tag)
                    Label("π and r", systemImage: "percent").tag(MacroView.tag)
                    Label("Labor", systemImage: "person.3").tag(LaborView.tag)
                    Label("Real estate", systemImage: "house").tag(RealEstateView.tag)
                    Label("Short leases", systemImage: "map").tag(ShortLeasesView.tag)
                    Label("Auto", systemImage: "car").tag(AutoView.tag)
                    Label("Semiconductors", systemImage: "cpu").tag(SemisView.tag)
                    Label("Funds", systemImage: "square.stack.3d.up").tag(FundsView.tag)
                    Label("Commodities", systemImage: "drop").tag(CommoditiesView.tag)
                    Label("Pairs", systemImage: "arrow.left.arrow.right").tag(PairsView.tag)
                    Label("Rate trade", systemImage: "chart.line.uptrend.xyaxis").tag(RateTradeView.tag)
                    Label("Apple against Rust", systemImage: "gauge.with.dots.needle.50percent").tag(BenchmarkView.tag)
                }
                if search.isEmpty, let attention, !attention.ranked.isEmpty {
                    LikelyNext(model: attention)
                }
                ForEach(filtered, id: \.self) { Text($0.uppercased()).tag($0) }
            }
                .searchable(text: $search, placement: .sidebar)
                // Pulled down: the API asked again (offline, or after the server's back).
                .refreshable { loads += 1 }
                .navigationSplitViewColumnWidth(min: 120, ideal: 150)
                // In the list, so a phone shows it too (its detail pane is
                // hidden until a company is picked).
                .overlay {
                    if loading && tickers.isEmpty { ProgressView() }
                }
                .toolbar {
                    ToolbarItem {
                        Button { showSettings = true } label: { Label("Server", systemImage: "gearshape") }
                    }
                }
        } detail: {
            if ticker == PortfolioView.tag {
                PortfolioView()
            } else if ticker == MoneyView.tag {
                MoneyView()
            } else if ticker == MacroView.tag {
                MacroView()
            } else if ticker == LaborView.tag {
                LaborView()
            } else if ticker == RealEstateView.tag {
                RealEstateView()
            } else if ticker == ShortLeasesView.tag {
                ShortLeasesView()
            } else if ticker == AutoView.tag {
                AutoView()
            } else if ticker == SemisView.tag {
                SemisView()
            } else if ticker == CommoditiesView.tag {
                CommoditiesView()
            } else if ticker == PairsView.tag {
                PairsView()
            } else if ticker == RateTradeView.tag {
                RateTradeView()
            } else if ticker == BenchmarkView.tag {
                BenchmarkView()
            } else if ticker == FundsView.tag {
                FundsView { listing in ticker = listing }
            } else if let ticker {
                Dashboard(ticker: ticker).id(ticker)
            } else {
                Text("Choose a company").foregroundStyle(.secondary)
            }
        }
        .task { attention = await Attention.fit() }
        .sheet(isPresented: $showSettings) {
            SettingsView { loads += 1 }
        }
        .task(id: loads) {
            // The read layers: the device first (the companies it keeps, and
            // the list kept from last time), at once; then the API's.
            if tickers.isEmpty {
                tickers = Self.onDevice()
                openFromEnvironment()
            }
            loading = tickers.isEmpty
            // Shown at the line, so a retry that fails again is seen to have tried.
            trying = true
            defer { (loading, trying) = (false, false) }
            do {
                let reply = try await ReplyCache.shared.fetch("tickers", .tickers, Equities_V1_TickersRequest())
                tickers = reply.tickers + Self.onDevice().filter { !reply.tickers.contains($0) }
                (error, needsSignIn) = (nil, false)
                openFromEnvironment()
                // Through to the API: bring the pinned replies up to date.
                await ReplyCache.shared.refreshPinned()
            } catch where isCancellation(error) {
                // A newer load replaces this one.
            } catch {
                // Said in a line at the top; the list stays what the device
                // has. The settings open only when asked (the line's button).
                self.error = describe(error)
                lastTried = .now
                if case APIError.signIn = error { needsSignIn = true } else { needsSignIn = false }
            }
        }
    }

    /// EQUITIES_TICKER=aapl opens a company at launch (simulator.sh), and
    /// EQUITIES_TICKER=portfolio the portfolio, EQUITIES_TICKER=macro π and r.
    /// The companies this device has without the server: the list kept from
    /// the last reply, and every company it keeps or has visited (its
    /// habits, in its own store, synced across the owner's devices).
    @MainActor static func onDevice() -> [String] {
        var all = ReplyCache.shared.get(Equities_V1_TickersResponse.self, "tickers")?.0.tickers ?? []
        let visited = ((try? LocalCompanies.store?.habits()) ?? []).map { $0.ticker.uppercased() }
        for t in visited where !all.contains(t) { all.append(t) }
        return all
    }

    private func openFromEnvironment() {
        guard ticker == nil, let t = ProcessInfo.processInfo.environment["EQUITIES_TICKER"]?.uppercased() else { return }
        switch t {
        case "PORTFOLIO": ticker = PortfolioView.tag
        case "MONEY": ticker = MoneyView.tag
        case "MACRO": ticker = MacroView.tag
        case "LABOR": ticker = LaborView.tag
        case "REALESTATE": ticker = RealEstateView.tag
        case "LEASES": ticker = ShortLeasesView.tag
        case "AUTO": ticker = AutoView.tag
        case "SEMIS": ticker = SemisView.tag
        case "YIELDCURVE": ticker = MacroView.tag   // folded into π and r
        case "FUNDS": ticker = FundsView.tag
        case "COMMODITIES": ticker = CommoditiesView.tag
        case "PAIRS": ticker = PairsView.tag
        case "RATETRADE": ticker = RateTradeView.tag
        default: if tickers.contains(t) { ticker = t }
        }
    }

    private var filtered: [String] {
        // The data model's tickers (companies with filings), and the view
        // model's: a company with a report but no filings yet (ANT, listed
        // in November 2026 with only a prospectus).
        let all = tickers + CompanyPages.reportedTickers.filter { !tickers.contains($0) }
        return search.isEmpty ? all : all.filter { $0.localizedCaseInsensitiveContains(search) }
    }
}

/// The two sides of a company's accounts: stocks are levels at a point in
/// time (the balance sheet, market value), flows are what changes them over
/// a period (the income and cash flow statements).
enum Side: String, CaseIterable, Identifiable {
    case stocks, flows
    var id: Self { self }
}

/// The period of a flow: a quarter or a year (stored as `3m`, `12m`).
enum FlowPeriod: String, CaseIterable, Identifiable {
    case quarter = "3m", year = "12m"
    var id: Self { self }
    var label: String { self == .quarter ? "Quarter" : "Year" }
    var proto: Equities_V1_Period { self == .quarter ? .quarter : .year }
}

/// The dates the charts show, as Grafana's time picker: the last year, five
/// or ten, all of it, or a range of your own.
enum DateRange: String, CaseIterable, Identifiable {
    case year = "1Y", fiveYears = "5Y", tenYears = "10Y", all = "All", custom = "Custom"
    var id: Self { self }

    /// The dates, ending today; nil for all of them. `from` and `to` are the
    /// custom range's.
    func dates(from: Date, to: Date, now: Date = Date()) -> ClosedRange<Date>? {
        let back = { (years: Int) in Calendar.current.date(byAdding: .year, value: -years, to: now)! ... now }
        switch self {
        case .year: return back(1)
        case .fiveYears: return back(5)
        case .tenYears: return back(10)
        case .all: return nil
        case .custom: return min(from, to) ... max(from, to)
        }
    }
}

/// One chart's worth: what equities.json shows in a panel.
struct PanelSpec {
    let title: String
    let lines: [(String, Source)]
    var format: Format? = nil   // money in the company's currency unless set
    var log = false
    /// Under the tab's "More charts", closed by default: what answers a
    /// question the tab's first charts already answer in brief.
    var more = false
}

/// The panels of equities.json for one company, stocks and flows on two
/// tabs. Each stock panel has a flow panel at the same position, the flows
/// that change it, as in the dashboard's rows.
struct Dashboard: View {
    let ticker: String
    @State private var currency = "USD"
    /// Everything the two tabs draw, fetched in one query when the company
    /// opens: switching tabs, periods or currencies fetches nothing.
    @State private var data: CompanyData?
    /// The conditional factor model's reading of the company, when the reply had one.
    @State private var factorReading: Equities_V1_FactorReading?
    /// The owner's position in it, where there are brokerage records (Washes.swift).
    @State private var position: Equities.Position?
    /// The last market day's close, in dollars: what the position is valued at.
    private var latestClose: Double? { data?["USD"]?[.market(.close)]?.last?.value }
    /// When the API sent what's shown, if it came from the device's cache and
    /// the API hasn't answered since; why not, if it failed.
    @State private var keptFrom: Date?
    @State private var notUpdated: String?
    /// Counts the loads from the device's store, so its pin reads again.
    @State private var localLoads = 0
    /// Pulled down to refresh: the load runs again.
    @State private var reloads = 0
    @State private var error: String?
    // Kept across companies, and across launches.
    @AppStorage("side") private var side = Side.stocks
    @AppStorage("period") private var period = FlowPeriod.quarter
    @AppStorage("range") private var range = DateRange.all
    /// The valuation model the market value chart shows, by name, and the
    /// models the API has (load-valuation in data/load; MODELS.md in atecce/lib's equities).
    @AppStorage("valuationModelName") private var chosenModel = "fitted"
    @State private var models: [Equities_V1_ValuationModel] = []
    /// Without the API's models: the company valued on this device by the
    /// published fit (LocalCompanies.modelValues).
    @State private var deviceModels: [ModelValue] = []
    /// The latest month-end's breakpoints of the characteristics across the
    /// listings (PublishedBreakpoints), to place this company among them.
    @State private var breakpoints: Equities.Breakpoints?
    /// The custom range, as seconds since 1970 (what AppStorage keeps).
    @AppStorage("rangeFrom") private var rangeFrom = Date().addingTimeInterval(-10 * 365.25 * 86_400).timeIntervalSince1970
    @AppStorage("rangeTo") private var rangeTo = Date().timeIntervalSince1970
    /// The crosshair, shared by every panel.
    @State private var selected: Date?

    private func pit(_ item: Equities_Records_V1_Item) -> Source { .reported(item, .pointInTime) }
    private func flow(_ item: Equities_Records_V1_Item) -> Source { .reported(item, period.proto) }

    /// Every line of both tabs, for both flow periods: what to fetch.
    private var allSources: [Source] {
        // What the page's learners read (Learners.swift).
        let learned: [Source] = CompanyPages.page(for: ticker).learners.flatMap(\.sources)
        // The lead's (return on equity, for an asset manager) and the
        // People card's, which aren't the tabs' charts.
        let leading: [PanelSpec] = leads ? (business.map(leadPanels) ?? []) : []
        let lead: [Source] = leading.flatMap { $0.lines.map(\.1) }
        let tabs: [Source] = (stocks + flows).flatMap { $0.lines.map(\.1) }
        // Every model's market values come together, so the menu switches
        // without a fetch.
        let valuation: [Source] = [.valuation(chosenModel)]
        // Flows' lines over the year too, for the period picker.
        let years: [Source] = flows.flatMap { $0.lines.map(\.1) }.compactMap {
            if case let .reported(item, _) = $0 { return .reported(item, .year) }
            return nil
        }
        return tabs + lead + PeopleCard.sources + valuation + learned + years
    }

    private var currencies: [String] { (data?.keys).map { $0.sorted() } ?? [] }

    /// The valuation models ranked for this company, best first: each one's
    /// typical error against its market value, on the month-ends every
    /// model values it (equities' rank_models; MODELS.md, "Per company").
    private var modelFits: [ModelFit] {
        guard let lines = data?.values.first(where: { $0[.market(.marketCap)] != nil }),
              let market = lines[.market(.marketCap)] else { return [] }
        let observed = { (points: [Point]) in points.map { Equities.Observation(time: $0.time.timeIntervalSince1970, value: $0.value) } }
        let series = models.compactMap { m in lines[.valuation(m.name)].map { ModelSeries(name: m.name, points: observed($0)) } }
        return rankModels(market: observed(market), models: series)
    }

    /// This company's own charts (Companies.swift), first on their tab.
    private func companyPanels(_ kind: CompanyPanel.Kind) -> [PanelSpec] {
        CompanyPages.page(for: ticker).allPanels.filter { $0.kind == kind }.map { p in
            PanelSpec(title: p.title, lines: p.lines.map { ($0.0, kind == .stock ? pit($0.1) : flow($0.1)) }, log: p.log)
        }
    }

    // Price-to-book and its models first (the card above, then these two):
    // what the market pays for the book, and what the models say it's
    // worth; then the company's own, then the balance sheet.
    private var stocks: [PanelSpec] { [
        // The valuation model (VALUATION.md 2 in atecce/lib's equities), each day from
        // what was known that day: Ohlson's price-to-book at the estimated r
        // and ω, against the market's.
        PanelSpec(title: "price-to-book: the market's and the model's", lines: [
            ("the market's", .market(.priceToBook)),
            ("the model's (Ohlson, estimated r and ω)", .market(.fairPriceToBook)),
        ], format: .ratio),
        // The model's expected market value beside the market's, each day
        // from what was known that day (its price-to-book times book value).
        PanelSpec(title: "market value: the market's and the model's, and book value (log scale)", lines: [
            ("market cap", .market(.marketCap)),
            ("the model's: " + (models.first { $0.name == chosenModel }?.description_p ?? chosenModel), .valuation(chosenModel)),
            ("book value", pit(.stockholdersEquity)),
        ], log: true, more: true),
    ] + companyPanels(.stock) + [
        // What it owns and owes, its cash among them; the rest of the
        // balance sheet under "More charts".
        PanelSpec(title: "equity and debt", lines: [
            ("total assets", pit(.totalAssets)),
            ("total liabilities", pit(.totalLiabilities)),
            ("stockholders' equity", pit(.stockholdersEquity)),
            ("total debt", pit(.totalDebt)),
            ("cash", pit(.cashAndCashEquivalents)),
        ]),
        PanelSpec(title: "cash", lines: [
            ("cash", pit(.cashAndCashEquivalents)),
            ("marketable securities", pit(.marketableSecurities)),
        ], more: true),
        // Every company's: what its operations tie up, and what its
        // suppliers finance.
        PanelSpec(title: "working capital", lines: [
            ("current assets", pit(.totalCurrentAssets)),
            ("current liabilities", pit(.totalCurrentLiabilities)),
            ("receivables", pit(.accountsReceivableNet)),
            ("inventories", pit(.inventories)),
            ("payables", pit(.accountsPayable)),
        ], more: true),
        PanelSpec(title: "long-lived assets", lines: [
            ("property and equipment", pit(.propertyAndEquipmentNet)),
            ("goodwill", pit(.goodwill)),
            ("intangibles", pit(.intangibleAssetsNet)),
        ], more: true),
        // No chart of the market over the model: tested, it predicts nothing
        // beyond the Fama-French factors (VALUATION.md, "The test"), so
        // read as cheap or dear it would mislead. Nor of r and ω over time:
        // today's are in the card below the charts.
    ]}

    /// The valuation model's card, with today's market values and
    /// estimates (in dollars, whatever the statements' currency); none
    /// until the server has them.
    @ViewBuilder private var valuationModel: some View {
        let today = { (m: MarketField) in data?["USD"]?[.market(m)]?.last?.value }
        if let pb = today(.priceToBook), let roe = today(.returnOnEquity),
           let r = today(.costOfEquity), let omega = today(.persistence) {
            ValuationModel(ticker: ticker.uppercased(), priceToBook: pb, roe: roe, r: r, omega: omega,
                           marketCap: today(.marketCap), modelMarketCap: data?["USD"]?[.valuation(chosenModel)]?.last?.value,
                           modelName: models.first { $0.name == chosenModel }?.description_p ?? chosenModel)
        }
    }

    /// Flows' counterpart: price-to-earnings, the market's and the models'
    /// (the last four quarters, in dollars); none until the server has them.
    @ViewBuilder private var earningsModel: some View {
        let today = { (m: MarketField) in data?["USD"]?[.market(m)]?.last?.value }
        if let ey = today(.earningsYield), let cap = today(.marketCap) {
            EarningsModel(ticker: ticker.uppercased(), earnings: ey * cap, marketCap: cap,
                          fairPriceToEarnings: today(.fairPriceToEarnings),
                          industryMarketCap: data?["USD"]?[.valuation("industry_pe")]?.last?.value,
                          industryName: models.first { $0.name == "industry_pe" }?.description_p ?? "the industry's price-to-earnings")
        }
    }

    /// Where this company sits among the listings on each characteristic,
    /// as percentiles (equities' characteristics_from_series and place,
    /// against the published breakpoints): its own series in its market's
    /// currency, size only in dollars. Nothing until both are here.
    /// The company's percentiles among the listings (the published
    /// breakpoints), from its own series.
    private var placement: Placement? {
        guard let breakpoints, let lines = data?.first(where: { $0.value[.market(.marketCap)] != nil }) else { return nil }
        let observed = { (s: Source) in (lines.value[s] ?? []).map { Equities.Observation(time: $0.time.timeIntervalSince1970, value: $0.value) } }
        let c = characteristicsFromSeries(marketValue: lines.key == "USD" ? observed(.market(.marketCap)) : [],
                                          book: observed(.reported(.stockholdersEquity, .pointInTime)),
                                          operatingIncome: observed(.reported(.operatingIncome, .year)),
                                          totalAssets: observed(.reported(.totalAssets, .pointInTime)))
        return place(characteristics: c, breakpoints: breakpoints)
    }

    /// What stands out (Companies.swift), every company's first section.
    private var standoutList: [Standout] {
        let best = modelFits.first
        return standouts(placement: placement, bestFit: best, bestName: best.map { describeModel($0.name) })
    }

    private func describeModel(_ name: String) -> String {
        models.first { $0.name == name }?.description_p ?? name
    }

    /// A tab's charts, those that show what stands out first.
    private func ordered(_ specs: [PanelSpec]) -> [PanelSpec] {
        let first = standoutList.filter { $0.side == side }.map(\.chart)
        let lead = specs.filter { s in first.contains { s.title.hasPrefix($0) } }
        return lead + specs.filter { s in !lead.contains { $0.title == s.title } }
    }

    /// A tab's charts in view and under "More charts": a chart a standout
    /// points to stays in view, wherever it would be.
    private func split(_ specs: [PanelSpec]) -> (shown: [PanelSpec], more: [PanelSpec]) {
        let first = standoutList.filter { $0.side == side }.map(\.chart)
        let standing = { (s: PanelSpec) in first.contains { s.title.hasPrefix($0) } }
        let ordered = ordered(specs)
        return (ordered.filter { !$0.more || standing($0) }, ordered.filter { $0.more && !standing($0) })
    }

    @ViewBuilder private var characteristicsLine: some View {
        if let breakpoints, let p = placement {
            let parts = [("size", p.size), ("book-to-market", p.bookToMarket), ("profitability", p.profitability), ("investment", p.investment)]
                .compactMap { name, at in at.map { "\(name) \(ordinal(Int($0.rounded())))" } }
            if !parts.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    Text("Among \(breakpoints.size?.n ?? 0) listings on \(breakpoints.date), by percentile")
                        .font(.caption).foregroundStyle(.secondary)
                    Text(parts.joined(separator: " · ")).font(.callout).monospacedDigit()
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }

    /// This company's operating metrics' charts (Companies.swift), first on
    /// Flows; then its product lines' and geographies', unless its page
    /// leads with them (lead).
    private var metricPanels: [PanelSpec] {
        CompanyPages.page(for: ticker).metricPanels.map { p in
            PanelSpec(title: p.title, lines: p.lines.map { ($0.0, .metric($0.1)) }, format: .ratio)
        } + (leads ? [] : productLinePanels)
    }

    /// What the company does with its capital, as the library declares it
    /// (library_business): none for a company it doesn't carry.
    private var business: Business? { libraryBusiness(ticker: ticker) }

    /// Whether the page leads with the library's breakdowns: for a company
    /// whose business it declares and whose tables it types.
    private var leads: Bool { business != nil && !libraryBreakdownPanels(ticker: ticker).isEmpty }

    /// A company's page leads with what it is, on either tab. An operator:
    /// how it makes its money, revenue by product line and by geography,
    /// the margins it earns and its operating income, each quarter. An
    /// asset manager: what it holds (by industry and by company; a bank's
    /// assets by kind), what it earns (its businesses beside its investment
    /// gains; a bank's net interest income beside its fees), and its return
    /// on equity.
    @ViewBuilder private var lead: some View {
        if leads, let business {
            VStack(alignment: .leading, spacing: 24) {
                Text(business == .operator ? "What it sells, where, and what it earns on it"
                                           : "What it holds, and what it earns on it")
                    .font(.headline)
                ForEach(leadPanels(business), id: \.title) { spec in
                    chart(spec, on: business == .operator ? "operations" : "portfolio")
                }
            }
        }
    }

    /// What else there is to know about the company, closed by default (as
    /// "More charts" is): its people (each 10-K, each proxy), the
    /// conditional factor model's tilt, the models this device learns it
    /// with, and its percentiles among the listings.
    @ViewBuilder private var moreAbout: some View {
        DisclosureGroup {
            VStack(alignment: .leading, spacing: 16) {
                if let lines = data?["USD"] { PeopleCard(lines: lines) }
                if let factorReading { FactorModelCard(reading: factorReading) }
                LearnersView(page: CompanyPages.page(for: ticker), data: data)
                characteristicsLine
            }
            .padding(.top, 12)
        } label: {
            Text("More about \(ticker.uppercased())").font(.callout)
        }
    }

    /// The lead's charts: the library's breakdowns, and for an asset
    /// manager its return on equity after them (moved from Flows).
    private func leadPanels(_ business: Business) -> [PanelSpec] {
        business == .assetManager ? productLinePanels + [returnOnEquity()] : productLinePanels
    }

    /// How a library panel's figures read: in dollars, in percent (a
    /// margin), or as counts (vehicles delivered).
    private func format(_ unit: PanelUnit) -> Format {
        switch unit {
        case .money: return .money("USD")
        case .percent: return .points
        case .units: return .count
        }
    }

    /// A panel of the page: its lines from the data, in the range picked.
    private func chart(_ spec: PanelSpec, on part: String) -> some View {
        // The currency in the title, unless the figures aren't money
        // (vehicles delivered).
        let counted: Bool = { if case .count = spec.format { return true } else { return false } }()
        return Panel(title: "\(ticker.uppercased()) \(part): \(spec.title)" + (counted ? "" : " (\(currency))"),
              series: spec.lines.map { name, source in
                  Series(name: name, points: data?[currency]?[source] ?? [])
              },
              loading: data == nil && error == nil,
              format: spec.format ?? .money(currency), log: spec.log,
              range: range.dates(from: Date(timeIntervalSince1970: rangeFrom), to: Date(timeIntervalSince1970: rangeTo)),
              selected: $selected)
    }

    /// The library's breakdowns of the companies it carries (Apple's,
    /// NVIDIA's, Tesla's: typed in lib, read from their filed tables);
    /// for the others, the lines their filings tag (lib's ixbrl): revenue, gross margin
    /// (where the cost is given too) and operating income, each quarter, by
    /// product, geography, business segment, or a pair of them; a panel
    /// for each, its ten largest lines first. Other axes (consolidation
    /// items, related parties) stay in the store, uncharted; lines the
    /// filings stopped tagging two years before the latest are left out.
    private var productLinePanels: [PanelSpec] {
        // The library's own, typed, where it carries the company: its
        // tables' lines as charts (library_breakdown_panels), whose points
        // withLibraryBreakdowns put in the data.
        let library = libraryBreakdownPanels(ticker: ticker)
        if !library.isEmpty {
            return library.map { p in
                PanelSpec(title: p.title, lines: p.lines.map { ($0.label, .metric($0.name)) },
                          format: format(p.unit))
            }
        }
        let lines = data?["USD"] ?? [:]
        let shown: Set<String> = ["product", "geography", "segment"]
        // (measure, axes) → [(name, source, latest)]
        var groups: [String: [String: [(String, Source, Point)]]] = [:]
        for (source, points) in lines {
            guard case let .metric(name) = source, let last = points.last,
                  let colon = name.firstIndex(of: ":") else { continue }
            let measure = String(name[..<colon])
            guard ["revenue", "margin", "income"].contains(measure) else { continue }
            let rest = String(name[name.index(after: colon)...])
            // "IPhone" is a product line; "geography=US|product=Mac", axes and members.
            let pairs: [(String, String)] = rest.contains("=")
                ? rest.split(separator: "|").compactMap { p in
                    let kv = p.split(separator: "=", maxSplits: 1)
                    return kv.count == 2 ? (String(kv[0]), String(kv[1])) : nil }
                : [("product", rest)]
            guard !pairs.isEmpty, pairs.allSatisfy({ shown.contains($0.0) }) else { continue }
            let axes = pairs.map(\.0).joined(separator: " and ")
            let label = pairs.map { productLineName($0.1) }.joined(separator: " · ")
            groups[measure, default: [:]][axes, default: []].append((label, source, last))
        }
        var out: [PanelSpec] = []
        let titles = ["revenue": "revenue", "margin": "gross margin (%)", "income": "operating income"]
        for measure in ["revenue", "margin", "income"] {
            for (axes, found) in (groups[measure] ?? [:]).sorted(by: { $0.key < $1.key }) {
                guard let newest = found.map(\.2.time).max() else { continue }
                let lines = found.filter { $0.2.time >= newest.addingTimeInterval(-2 * 365 * 86_400) }
                    .sorted { $0.2.value > $1.2.value }.prefix(10).map { ($0.0, $0.1) }
                guard !lines.isEmpty else { continue }
                out.append(PanelSpec(title: "\(titles[measure]!) by \(axes), each quarter", lines: Array(lines),
                                     format: measure == "margin" ? .points : .money("USD")))
            }
        }
        return out
    }

    // Price-to-earnings first (the card above, then the chart), as
    // price-to-book is on Stocks; then what the company is about.
    private var flows: [PanelSpec] { [
        // Always the last four quarters, whatever the period picked: the
        // market's against Ohlson's (its fair value over the same earnings).
        PanelSpec(title: "price-to-earnings: the market's and the model's (last four quarters)", lines: [
            ("the market's", .market(.priceToEarnings)),
            ("the model's (Ohlson, estimated r and ω)", .market(.fairPriceToEarnings)),
        ], format: .ratio),
    ] + metricPanels + companyPanels(.flow) + [
        PanelSpec(title: "income and returns to shareholders", lines: [
            ("revenue", flow(.revenue)),
            ("operating income", flow(.operatingIncome)),
            ("net income", flow(.netIncome)),
            ("buybacks", flow(.paymentsRelatedToRepurchasesOfCommonStock)),
            ("dividends", flow(.dividendsPaid)),
        ]),
        // Its people are the card's at the top (PeopleCard), not charts.
        // What it earns, in view; where the cash goes, under "More charts".
        PanelSpec(title: "cash", lines: [
            ("operating", flow(.netCashProvidedByOperatingActivities)),
            ("investing", flow(.netCashUsedInInvestingActivities)),
            ("financing", flow(.netCashUsedInFinancingActivities)),
        ], more: true),
        PanelSpec(title: "investment", lines: [
            ("capex", flow(.purchasesRelatedToPropertyAndEquipmentAndIntangibleAssets)),
            ("depreciation and amortization", flow(.depreciationAndAmoritization)),
            ("acquisitions", flow(.acquisitionsNetOfCashAcquired)),
        ], more: true),
    ] + (leadsWithReturnOnEquity ? [] : [returnOnEquity(more: true)]) }

    /// Return on equity and earnings yield, always the last four quarters
    /// whatever the period picked: under Flows' "More charts", or in an
    /// asset manager's lead.
    private func returnOnEquity(more: Bool = false) -> PanelSpec {
        PanelSpec(title: "return on equity and earnings yield (last four quarters)", lines: [
            ("return on equity", .market(.returnOnEquity)),
            ("earnings yield", .market(.earningsYield)),
        ], format: .percent, more: more)
    }

    /// Whether the lead shows return on equity (an asset manager's does).
    private var leadsWithReturnOnEquity: Bool { leads && business == .assetManager }

    /// A stored time as a date, for a DatePicker.
    private func date(_ seconds: Binding<Double>) -> Binding<Date> {
        Binding(get: { Date(timeIntervalSince1970: seconds.wrappedValue) },
                set: { seconds.wrappedValue = $0.timeIntervalSince1970 })
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                // The owner's own position first, where they hold or traded it.
                if let position { PositionCard(position: position, price: latestClose) }
                // The company in brief (Companies.swift), and what sets it
                // apart; which valuation model fits it best is the Stocks
                // tab's picker's.
                CompanyBrief(page: CompanyPages.page(for: ticker), data: data)
                StandoutsView(standouts: standoutList)
                // What the company is: an operator's product lines,
                // geographies, margins and operating income; an asset
                // manager's holdings and its businesses' earnings.
                lead
                // What this company's page adds: its report, its own views
                // (Companies.swift).
                CompanyBranches(page: CompanyPages.page(for: ticker))
                // The rest about it, closed: its people, its factor tilt,
                // what learns it, its percentiles.
                moreAbout
                Picker("Side", selection: $side) {
                    ForEach(Side.allCases) { Text($0.rawValue.capitalized).tag($0) }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                if side == .flows {
                    Picker("Period", selection: $period) {
                        ForEach(FlowPeriod.allCases) { Text($0.label).tag($0) }
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                }
                Picker("Dates", selection: $range) {
                    ForEach(DateRange.allCases) { Text($0.rawValue).tag($0) }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                if side == .stocks, !models.isEmpty {
                    let fits = modelFits
                    Picker("Valuation model", selection: $chosenModel) {
                        // Best for this company first (equities' rank_models:
                        // each model's typical error on this company's
                        // month-ends), then its typical error over every
                        // company, out of sample.
                        ForEach(models.sorted { a, b in
                            (fits.firstIndex { $0.name == a.name } ?? .max) < (fits.firstIndex { $0.name == b.name } ?? .max)
                        }, id: \.name) { m in
                            let all = "typically ×" + m.typicalError.formatted(.number.precision(.fractionLength(2)))
                            if let fit = fits.first(where: { $0.name == m.name }) {
                                // Here: its typical error and which way it leans.
                                let here = "×\(fit.typical.formatted(.number.precision(.fractionLength(2)))) here" + (lean(fit).map { ", \($0)" } ?? "")
                                Text("\(m.description_p) (\(here); \(all))").tag(m.name)
                            } else {
                                Text("\(m.description_p) (\(all))").tag(m.name)
                            }
                        }
                    }
                    .pickerStyle(.menu)
                    .font(.callout)
                }
                // Price-to-book and its models, first on Stocks: the card
                // (today's P/B, return on equity, r, ω, and the ω the price implies).
                if side == .stocks { valuationModel }
                // And price-to-earnings, first on Flows.
                if side == .flows { earningsModel }
                if side == .stocks, models.isEmpty, let first = deviceModels.first {
                    // Valued here: each published model's value today, and
                    // the market's over it.
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Valued on this device, \(first.date.formattedDay), by the models fitted to every listing on \(first.fittedOn)")
                            .font(.caption).foregroundStyle(.secondary)
                        ForEach(deviceModels.filter { $0.value != nil }, id: \.name) { m in
                            Text(deviceLine(m))
                                .font(.callout)
                        }
                    }
                }
                if range == .custom {
                    HStack {
                        DatePicker("From", selection: date($rangeFrom), displayedComponents: .date)
                        DatePicker("To", selection: date($rangeTo), displayedComponents: .date)
                    }
                    .font(.callout)
                }
                if let error {
                    Text(error).foregroundStyle(.red).font(.callout)
                }
                if let keptFrom {
                    // From the device: the API hasn't answered yet, or couldn't.
                    Text("Saved \(keptFrom.formatted(.relative(presentation: .named)))" + (notUpdated.map { ": not updated, " + $0 } ?? ", updating…"))
                        .font(.caption).foregroundStyle(.secondary)
                } else if let notUpdated {
                    // From the device's own copy and the sources (the API
                    // couldn't be reached): where its figures are from.
                    Text(notUpdated).font(.caption).foregroundStyle(.secondary)
                }
                let tab = split(side == .stocks ? stocks : flows)
                ForEach(tab.shown, id: \.title) { spec in
                    chart(spec, on: side.rawValue)
                }
                if !tab.more.isEmpty {
                    DisclosureGroup {
                        VStack(alignment: .leading, spacing: 24) {
                            ForEach(tab.more, id: \.title) { spec in
                                chart(spec, on: side.rawValue)
                            }
                        }
                        .padding(.top, 12)
                    } label: {
                        Text("More charts (\(tab.more.count))").font(.callout)
                    }
                }
            }
            .padding()
        }
        .navigationTitle(ticker.uppercased())
        .toolbar {
            if currencies.count > 1 {
                Picker("Currency", selection: $currency) {
                    ForEach(currencies, id: \.self) { Text($0) }
                }
            }
            LocalPinButton(ticker: ticker, loads: localLoads)
        }
        .refreshable { reloads += 1 }
        .task { if breakpoints == nil { breakpoints = await PublishedBreakpoints.latest() } }
        // Again once the price is in, to value the lots at it.
        .task(id: latestClose) {
            let p = await PortfolioMirror.position(ticker, price: latestClose)
            // A load the price has overtaken mustn't overwrite the newer one.
            if !Task.isCancelled { position = p }
        }
        .task(id: reloads) {
            // The read layers, in order (LRU.md): the device (the last reply,
            // kept, or the company as the device's store keeps it); then
            // iCloud (this morning's export of the API's reply); then the
            // API (atec.pub); and only when all of those fail, the sources
            // themselves (EDGAR, from the phone). The visit is counted every
            // way; the device's store is brought up to date from the sources
            // only when they were the ones read.
            let key = "dashboard/\(ticker.uppercased())"
            let periods: [Equities_V1_Period] = [.pointInTime, .quarter, .year]
            var fromSources = false
            defer {
                let synced = fromSources
                Task {
                    if synced { await LocalCompanies.keep(ticker) } else { await LocalCompanies.visit(ticker) }
                    if models.isEmpty { deviceModels = await LocalCompanies.modelValues(ticker) }
                    localLoads += 1
                }
            }
            if data == nil, let (kept, fetched) = ReplyCache.shared.get(Equities_V1_DashboardResponse.self, key) {
                show(companyData(kept))
                models = kept.valuationModels
                factorReading = kept.hasFactorModel ? kept.factorModel : nil
                keptFrom = fetched
            } else if data == nil, await LocalCompanies.available(ticker),
                      let (local, note) = try? await companyDirect(ticker, sources: allSources, periods: periods, sync: false, progress: { _ in }) {
                show(local)
                notUpdated = note
            }
            // The local store and the sources themselves (Direct.swift): with
            // OPTIMATES_DIRECT, or when the API can't be reached. The device's
            // copy, brought up to date, replaces a kept reply line by line:
            // what only the API serves (market lines without a Tiingo key,
            // the valuation models) stays as it was kept.
            let direct = {
                fromSources = true
                let saved = keptFrom
                notUpdated = "reading from \(register(of: ticker))…"
                let (local, note) = try await companyDirect(ticker, sources: allSources, periods: periods) { notUpdated = $0 }
                show((data ?? [:]).merging(local) { kept, fresh in kept.merging(fresh) { _, new in new } })
                keptFrom = nil
                notUpdated = saved.map { note + "; the rest saved \($0.formatted(.relative(presentation: .named)))" } ?? note
            }
            if directOnly {
                do { try await direct() } catch { self.error = describe(error) }
                return
            }
            // iCloud: this morning's export of the API's whole reply.
            if let cloud = await dashboardFromCloud(ticker) {
                ReplyCache.shared.put(key, cloud)
                show(companyData(cloud))
                models = cloud.valuationModels
                factorReading = cloud.hasFactorModel ? cloud.factorModel : nil
                (keptFrom, notUpdated) = (nil, "from iCloud, as of this morning")
                return
            }
            do {
                let request = dashboardRequest(ticker, sources: allSources, periods: periods)
                let reply = try await ReplyCache.shared.fetch(key, .dashboard, request)
                show(companyData(reply))
                models = reply.valuationModels
                factorReading = reply.hasFactorModel ? reply.factorModel : nil
                (keptFrom, notUpdated) = (nil, nil)
            } catch where isCancellation(error) {
                // Shown again, the view loads again.
            } catch {
                // The API not reached: the device's own copy, brought up to
                // date from the sources, over whatever was kept.
                let unreached = describe(error)
                do { try await direct() } catch {
                    if data == nil { self.error = describe(error) } else { notUpdated = unreached }
                }
            }
        }
    }

    private func show(_ fetched: CompanyData) {
        // The library's own breakdowns, where it carries the company.
        let fetched = withLibraryBreakdowns(ticker, fetched)
        // On first showing, the company's reporting currency: the one with
        // the most series (Toyota's yen, not the dollars of two old 20-Fs);
        // after that, whichever was picked, unless the data lacks it.
        if data == nil || fetched[currency] == nil {
            currency = fetched.max { a, b in a.value.count < b.value.count }?.key ?? currency
        }
        data = fetched
    }
}

enum Format {
    /// `percent` for fractions (0.03), `points` for values already in percent
    /// (3, as FRED publishes rates); `count` for things counted (vehicles
    /// delivered: "457K").
    case money(String), ratio, percent, points, count

    func label(_ v: Double) -> String {
        switch self {
        case .count: return v.formatted(.number.notation(.compactName))
        case let .money(code): return "\(code) " + v.formatted(.number.notation(.compactName))
        case .ratio: return v.formatted(.number.precision(.fractionLength(0...1)))
        case .percent: return v.formatted(.percent.precision(.fractionLength(0)))
        case .points: return v.formatted(.number.precision(.fractionLength(0...1))) + "%"
        }
    }
}

/// Line colours, in the order of a panel's lines: set, not left to Charts,
/// so the values under the crosshair can wear their line's colour.
private let palette: [Color] = [.blue, .green, .orange, .purple, .red, .teal, .pink]

struct Panel: View {
    let title: String
    let series: [Series]
    let loading: Bool
    let format: Format
    var log = false
    /// The dates shown; nil for all. The axes fit what's in it.
    var range: ClosedRange<Date>? = nil
    /// The crosshair: the date a finger is on, in any panel, shared by all of
    /// them (Grafana's shared crosshair). nil when no finger is down.
    @Binding var selected: Date?

    /// The x axis: the range, or every line's dates.
    private var xDomain: ClosedRange<Date> {
        if let range { return range }
        let times = series.flatMap { $0.points.map(\.time) }
        guard let first = times.min(), let last = times.max() else { return Date() ... Date() }
        return first ... last
    }

    /// A line's points in the range (and above zero on a log scale, which
    /// can't show the rest).
    private func shown(_ s: Series) -> [Point] {
        s.points.filter { (range?.contains($0.time) ?? true) && (!log || $0.value > 0) }
    }

    /// Each line's value at the crosshair (`Series.value(at:)`), from all of
    /// its points: a quarter reported before the range still reads inside it.
    private var readout: [(name: String, color: Color, value: Double)] {
        guard let selected else { return [] }
        return series.enumerated().compactMap { i, s in
            s.value(at: selected).map { (s.name, palette[i % palette.count], $0) }
        }
    }

    private func color(_ i: Int) -> Color { palette[i % palette.count] }

    /// The rule at the crosshair, and its readout.
    @ChartContentBuilder private var crosshair: some ChartContent {
        if let selected {
            RuleMark(x: .value("Date", selected))
                .foregroundStyle(.secondary)
                .lineStyle(StrokeStyle(lineWidth: 1))
                .annotation(position: .top, spacing: 4,
                            overflowResolution: .init(x: .fit(to: .chart), y: .fit(to: .chart))) {
                    Readout(date: selected, values: readout, format: format)
                }
        }
    }

    /// The lines: one mark a point, as iOS 17 draws them.
    private var markChart: some View {
        Chart {
            ForEach(Array(series.enumerated()), id: \.element.id) { i, s in
                ForEach(shown(s), id: \.time) { p in
                    LineMark(x: .value("Date", p.time), y: .value("Value", p.value))
                        .foregroundStyle(by: .value("Series", s.name))
                }
            }
            crosshair
        }
        .chartForegroundStyleScale(domain: series.map(\.name), range: series.indices.map(color))
    }

    #if compiler(>=6.0)
    /// The lines as vectorized plots (iOS 18): one plot a line, drawn
    /// together, not one mark a point. Thousands of daily prices draw and
    /// scroll the crosshair much faster. (Built by Xcode Cloud's newer
    /// compiler only: the Mac's Xcode 15 has no LinePlot.)
    ///
    /// Each LinePlot names its series (foregroundStyle(by:), as the marks
    /// do): unnamed, a panel's LinePlots were one series, joined end to start
    /// in one colour (seen on the phone, 2026-11-25). Whether naming keeps
    /// them apart is what the flag (`vectorizedCharts`) is there to see.
    @available(iOS 18, macOS 15, *)
    private var plotChart: some View {
        Chart {
            ForEach(series) { s in
                LinePlot(shown(s), x: .value("Date", \.time), y: .value("Value", \.value))
                    .foregroundStyle(by: .value("Series", s.name))
            }
            crosshair
        }
        .chartForegroundStyleScale(domain: series.map(\.name), range: series.indices.map(color))
    }
    #endif

    /// Vectorized charts, a flag in Settings, off unless turned on: the Mac
    /// can't build or show them, so they're tried on the phone first.
    @AppStorage("vectorizedCharts") private var vectorized = false

    /// The chart: one mark a point, unless the flag is on and the system has
    /// vectorized plots.
    @ViewBuilder private var chart: some View {
        #if compiler(>=6.0)
        if #available(iOS 18, macOS 15, *), vectorized {
            styled(plotChart)
        } else {
            styled(markChart)
        }
        #else
        styled(markChart)
        #endif
    }

    /// What both kinds of chart share: the crosshair, the axes, the legend.
    private func styled(_ chart: some View) -> some View {
        chart
            .chartLegend(.hidden)
            .chartXSelection(value: $selected)
            .chartXScale(domain: xDomain)
            .chartYScale(type: log ? .log : .linear)
            .chartYAxis {
                AxisMarks { value in
                    AxisGridLine()
                    AxisValueLabel { if let v = value.as(Double.self) { Text(format.label(v)) } }
                }
            }
            .frame(height: 260)
            .overlay { if loading { ProgressView() } }
    }

    var body: some View {
        VStack(alignment: .leading) {
            Text(title).font(.headline)
            chart
            // The legend, drawn here: vectorized plots have no automatic one.
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 110), alignment: .leading)], alignment: .leading, spacing: 4) {
                ForEach(Array(series.enumerated()), id: \.element.id) { i, s in
                    HStack(spacing: 4) {
                        Circle().fill(color(i)).frame(width: 8, height: 8)
                        Text(s.name).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                    }
                }
            }
        }
    }
}

/// The values under the crosshair, as Grafana's tooltip: the date, then each
/// line's value in its colour.
private struct Readout: View {
    let date: Date
    let values: [(name: String, color: Color, value: Double)]
    let format: Format

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(utcDay(date))
                .font(.caption.bold())
                .foregroundStyle(Color.primary)
            ForEach(values, id: \.name) { v in
                HStack(spacing: 4) {
                    Circle().fill(v.color).frame(width: 7, height: 7)
                    Text(v.name).foregroundStyle(Color.secondary)
                    Spacer(minLength: 8)
                    Text(format.label(v.value)).monospacedDigit().foregroundStyle(Color.primary)
                }
                .font(.caption)
            }
        }
        .padding(8)
        .frame(minWidth: 150)
        // Solid: a material has nothing to blur inside a chart, and renders black.
        .background {
            RoundedRectangle(cornerRadius: 8)
                .fill(Color(white: 0.5).opacity(0.12))
                .background(RoundedRectangle(cornerRadius: 8).fill(.background))
                .shadow(color: .black.opacity(0.15), radius: 3, y: 1)
        }
    }
}

/// A data point's day, "Jan 5, 2026". Points are dated midnight UTC (the
/// API's epoch days), which in the Americas is the evening before: shown
/// in the phone's time zone, every date read a day early.
func utcDay(_ date: Date) -> String {
    var style = Date.FormatStyle.dateTime.year().month(.abbreviated).day()
    style.timeZone = TimeZone(identifier: "UTC")!
    return date.formatted(style)
}

/// The valuation model's estimates for the company today, read-only
/// (VALUATION.md 2 in atecce/lib's equities): r and ω as the server estimated them
/// from what was known, and the price-to-book they give against the
/// market's. The models are equities::valuation (Rust), the code the server
/// runs. Tested, the model predicts no returns beyond the Fama-French factors
/// (VALUATION.md, "The test"): it describes, it doesn't advise.
/// Price-to-earnings, Flows' counterpart to the valuation card: the last
/// four quarters' earnings, the market's multiple of them, Ohlson's multiple (its
/// fair value over the same earnings), and the industry P/E model's.
struct EarningsModel: View {
    let ticker: String
    let earnings: Double
    let marketCap: Double
    var fairPriceToEarnings: Double? = nil
    /// The industry P/E model's market value, and its description.
    var industryMarketCap: Double? = nil
    var industryName = ""

    private func number(_ v: Double) -> String { v.formatted(.number.precision(.fractionLength(1))) }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("\(ticker) price-to-earnings").font(.headline)
            Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 4) {
                GridRow {
                    Text("earnings, last four quarters")
                    Text(compactDollars(earnings)).monospacedDigit()
                }
                if earnings > 0 {
                    GridRow {
                        Text("the market's price-to-earnings").bold()
                        Text(number(marketCap / earnings)).bold().monospacedDigit()
                    }
                    Divider().gridCellUnsizedAxes(.horizontal)
                    if let fairPriceToEarnings {
                        GridRow {
                            Text("the model's (Ohlson, estimated r and ω)")
                            Text(number(fairPriceToEarnings)).monospacedDigit()
                        }
                    }
                    if let industryMarketCap {
                        GridRow {
                            Text("by \(industryName)").lineLimit(2)
                            Text(number(industryMarketCap / earnings)).monospacedDigit()
                        }
                        GridRow {
                            Text("the market over it")
                            Text("×" + (marketCap / industryMarketCap).formatted(.number.precision(.fractionLength(2)))).monospacedDigit()
                        }
                    }
                } else {
                    GridRow {
                        Text("no price-to-earnings: the last four quarters lost money").foregroundStyle(.secondary)
                        Text("")
                    }
                }
            }
            .font(.callout)
        }
        .padding(12)
        .background(.quaternary.opacity(0.4), in: RoundedRectangle(cornerRadius: 10))
    }
}

struct ValuationModel: View {
    let ticker: String
    /// The market's, and return on equity over the last four quarters.
    let priceToBook: Double
    let roe: Double
    /// The server's estimates today: the cost of equity (the 10-year plus
    /// 4%) and persistence ω (fitted to the annual reports, capped at 0.99).
    let r: Double
    let omega: Double
    /// Today's market value, and the model's (the server's, in dollars).
    var marketCap: Double? = nil
    var modelMarketCap: Double? = nil
    /// The model the market value is by (the page's menu).
    var modelName = ""

    private func percent(_ v: Double) -> String { v.formatted(.percent.precision(.fractionLength(1))) }
    private func number(_ v: Double?) -> String { v.map { $0.formatted(.number.precision(.fractionLength(2))) } ?? "—" }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("\(ticker) valuation model").font(.headline)
            Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 4) {
                GridRow {
                    Text("return on equity, last four quarters")
                    Text(percent(roe)).monospacedDigit()
                }
                GridRow {
                    Text("cost of equity r (10-year + 4%)")
                    Text(percent(r)).monospacedDigit()
                }
                GridRow {
                    Text("persistence ω, from its annual reports")
                    Text(omega >= 0.99 ? "\(number(omega)) (the cap)" : number(omega)).monospacedDigit()
                }
                Divider().gridCellUnsizedAxes(.horizontal)
                GridRow {
                    Text("the model's price-to-book")
                    Text(number(ohlsonPriceToBook(roe: roe, r: r, omega: omega))).monospacedDigit()
                }
                GridRow {
                    Text("the market's").bold()
                    Text(number(priceToBook)).bold().monospacedDigit()
                }
                if let marketCap, let modelMarketCap {
                    Divider().gridCellUnsizedAxes(.horizontal)
                    GridRow {
                        Text("market value by \(modelName.isEmpty ? "the model" : modelName)").lineLimit(2)
                        Text(compactDollars(modelMarketCap)).monospacedDigit()
                    }
                    GridRow {
                        Text("the market's").bold()
                        Text(compactDollars(marketCap)).bold().monospacedDigit()
                    }
                    GridRow {
                        Text("the market over the model")
                        Text("×" + number(marketCap / modelMarketCap)).monospacedDigit()
                    }
                    Divider().gridCellUnsizedAxes(.horizontal)
                }
                GridRow {
                    Text("the ω the market's price implies")
                    Text(impliedPersistence(priceToBook: priceToBook, roe: roe, r: r)
                        .map { number($0) } ?? "— (ROE ≤ r, or below book)")
                        .monospacedDigit()
                }
            }
            .font(.callout)
            Text(omega >= 0.99
                 ? "ω at its cap: the company's excess return has grown, not faded, which this model can't describe."
                 : "ω is how much of a year's return above r lasts into the next: near 1, lasting; near 0, gone. An implied ω above 1 means the market prices growth.")
                .font(.caption).foregroundStyle(.secondary)
        }
        .padding()
        .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 12))
    }
}
