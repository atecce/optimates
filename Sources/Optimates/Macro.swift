import Equities
import Foundation
import SwiftUI

// What the macro panels compute from FRED's series: inflation over a year,
// the output gap, the Taylor rule. The API serves the series as published;
// the arithmetic is equities::measures (Rust, atecce/lib), the code the
// server runs, through the Equities package; the tests here pin it.

/// Percent change over twelve months, for an index (CPI, PCE): each point
/// against the one a year before it, where there is one.
func yearOverYear(_ points: [Point]) -> [Point] {
    Equities.yearOverYear(points: points.observations).points
}

/// `actual` against `potential`, in percent of potential, where both have
/// the date: the output gap, from real GDP and CBO's potential.
func percentGap(_ actual: [Point], _ potential: [Point]) -> [Point] {
    Equities.percentGap(actual: actual.observations, potential: potential.observations).points
}

/// `a - b` at `a`'s dates, `b` read as of each (its last value on or
/// before): unemployment against its natural rate.
func difference(_ a: [Point], _ b: [Point]) -> [Point] {
    Equities.difference(a: a.observations, b: b.observations).points
}

/// Taylor's rule (1993): i = r* + π + ½(π − π*) + ½·gap, at the inflation
/// series' dates, the gap read as of each. Taylor's own r* was 2 and π* 2.
func taylorRule(inflation: [Point], gap: [Point], rStar: Double, target: Double = 2) -> [Point] {
    taylorRule(inflation: inflation, gap: gap, rStar: inflation.map { Point(time: $0.time, value: rStar) }, target: target)
}

/// The same with r* changing over time (the New York Fed's estimates, read
/// as of each date): Taylor's rule as the Fed's own staff would write it now.
func taylorRule(inflation: [Point], gap: [Point], rStar: [Point], target: Double = 2) -> [Point] {
    Equities.taylorRule(inflation: inflation.observations, gap: gap.observations, rStar: rStar.observations, target: target).points
}

// The app's points and equities' observations: the same (a time, a value).
extension Array where Element == Point {
    var observations: [Observation] { map { Observation(time: $0.time.timeIntervalSince1970, value: $0.value) } }
}
extension Array where Element == Observation {
    var points: [Point] { map { Point(time: Date(timeIntervalSince1970: $0.time), value: $0.value) } }
}

/// A chart of a FRED screen: its title, its lines, how its axis reads.
struct FREDPanel {
    let title: String
    let lines: [Series]
    var format: Format = .points
    /// Its own dates, whatever the picker says: a history since 1870 shows
    /// nothing in the last five years' window.
    var span: ClosedRange<Date>? = nil
}

/// A screen of FRED series (the API's Macro): it fetches `series`, keeps the
/// reply on the device, and draws `panels` of what came back, with the
/// dashboards' charts, crosshair and date range.
struct FREDScreen: View {
    let title: String
    /// Where the reply is kept on the device.
    let cacheKey: String
    let series: [String]
    /// Who publishes the data, for the footnote.
    let source: String
    /// Charts of the screen's own, above its panels, once data is in.
    var header: ((_ data: [String: [Point]]) -> AnyView)? = nil
    let panels: (_ data: [String: [Point]]) -> [FREDPanel]

    @State private var data: [String: [Point]]?
    @State private var keptFrom: Date?
    @State private var notUpdated: String?
    /// Pulled down to refresh: the load runs again.
    @State private var reloads = 0
    @State private var error: String?
    @State private var selected: Date?
    @AppStorage(Pins.defaultsKey) private var pins = Pins.initial
    // The same range as the dashboards.
    @AppStorage("range") private var range = DateRange.all
    @AppStorage("rangeFrom") private var rangeFrom = Date().addingTimeInterval(-10 * 365.25 * 86_400).timeIntervalSince1970
    @AppStorage("rangeTo") private var rangeTo = Date().timeIntervalSince1970

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                Picker("Dates", selection: $range) {
                    ForEach(DateRange.allCases) { Text($0.rawValue).tag($0) }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                if let error {
                    Text(error).foregroundStyle(.red).font(.callout)
                }
                if let keptFrom {
                    Text("Saved \(keptFrom.formatted(.relative(presentation: .named)))" + (notUpdated.map { ": not updated, " + $0 } ?? ", updating…"))
                        .font(.caption).foregroundStyle(.secondary)
                }
                if let header, let data {
                    header(data)
                }
                ForEach(panels(data ?? [:]), id: \.title) { panel in
                    Panel(title: panel.title, series: panel.lines, loading: data == nil && error == nil,
                          format: panel.format,
                          range: panel.span ?? range.dates(from: Date(timeIntervalSince1970: rangeFrom), to: Date(timeIntervalSince1970: rangeTo)),
                          selected: $selected)
                }
                Text("FRED (St. Louis Fed): \(source).")
                    .font(.caption).foregroundStyle(.secondary)
            }
            .padding()
        }
        .navigationTitle(title)
        .toolbar { PinButton(key: cacheKey, pins: $pins) }
        .refreshable { reloads += 1 }
        .task(id: reloads) {
            if data == nil, let (kept, fetched) = ReplyCache.shared.get(Equities_V1_MacroResponse.self, cacheKey) {
                data = macroData(kept)
                keptFrom = fetched
            }
            if directOnly {
                data = await fredDirect(series)
                (keptFrom, notUpdated) = (nil, "read from FRED directly (OPTIMATES_DIRECT)")
                return
            }
            // iCloud's public copies next (CloudData.swift); the server only
            // for what they lack (its own series: r*, the computed ones).
            let cloud = await fredFromCloud(series)
            if Set(cloud.keys).isSuperset(of: series) {
                data = cloud
                (keptFrom, notUpdated, error) = (nil, nil, nil)
                return
            }
            var request = Equities_V1_MacroRequest()
            request.series = series
            do {
                let reply = try await ReplyCache.shared.fetch(cacheKey, .macro, request)
                data = macroData(reply)
                (keptFrom, notUpdated) = (nil, nil)
            } catch where isCancellation(error) {
            } catch {
                // The API out of reach: FRED's own series, read directly
                // (Direct.swift), when nothing was kept on the device.
                if data == nil {
                    let direct = await fredDirect(series)
                    if direct.isEmpty {
                        self.error = describe(error)
                    } else {
                        data = direct
                        notUpdated = "read from FRED directly: \(describe(error))"
                    }
                } else {
                    notUpdated = describe(error)
                }
            }
        }
    }
}

/// π and r: the yield curve (as a surface, at five dates), inflation, the
/// policy rate against Taylor's rule, nominal and real rates, and the gaps.
struct MacroView: View {
    /// The sidebar's tag for this screen.
    static let tag = "★ macro"

    var body: some View {
        FREDScreen(title: "π and r", cacheKey: "macro",
                   series: ["PCEPILFE", "PCEPI", "CPIAUCSL", "EXPINF1YR", "MICH",
                            "FEDFUNDS", "GS10", "FII10", "T10YIEM",
                            "GDPC1", "GDPPOT", "UNRATE", "NROU",
                            "HLW_RSTAR_US", "HLW_RSTAR_CA", "HLW_RSTAR_EA"] + YieldCurve.maturities.map(\.id),
                   source: "BEA, BLS, CBO, the Fed (H.15 for the curve), the Cleveland Fed, the University of Michigan; r*, the New York Fed (Holston, Laubach and Williams)",
                   header: { data in AnyView(YieldCurveCharts(curve: YieldCurve(data)).equatable()) }) { d in
            let s = { (id: String) in d[id] ?? [] }
            let corePCE = yearOverYear(s("PCEPILFE"))
            let gap = percentGap(s("GDPC1"), s("GDPPOT"))
            return [
                FREDPanel(title: "inflation, over a year (%)", lines: [
                    Series(name: "core PCE", points: corePCE),
                    Series(name: "PCE", points: yearOverYear(s("PCEPI"))),
                    Series(name: "CPI", points: yearOverYear(s("CPIAUCSL"))),
                    Series(name: "expected, 1 year (Cleveland Fed)", points: s("EXPINF1YR")),
                    Series(name: "expected, households (Michigan)", points: s("MICH")),
                ]),
                FREDPanel(title: "the policy rate and Taylor's rule (%)", lines: [
                    Series(name: "fed funds", points: s("FEDFUNDS")),
                    Series(name: "Taylor, r* 2 (1993)", points: taylorRule(inflation: corePCE, gap: gap, rStar: 2)),
                    Series(name: "Taylor, r* 0.5", points: taylorRule(inflation: corePCE, gap: gap, rStar: 0.5)),
                    Series(name: "Taylor, r* the New York Fed's", points: taylorRule(inflation: corePCE, gap: gap, rStar: s("HLW_RSTAR_US"))),
                ]),
                // Wicksell's two rates: the natural one, and the market's.
                FREDPanel(title: "r*, the natural rate, and the real rates (%)", lines: [
                    Series(name: "r*, US", points: s("HLW_RSTAR_US")),
                    Series(name: "r*, Canada", points: s("HLW_RSTAR_CA")),
                    Series(name: "r*, euro area", points: s("HLW_RSTAR_EA")),
                    Series(name: "real fed funds (less core PCE)", points: difference(s("FEDFUNDS"), corePCE)),
                    Series(name: "10-year TIPS", points: s("FII10")),
                ]),
                FREDPanel(title: "the curve's slope: 10-year less 3-month (percentage points; below zero, inverted)", lines: [
                    Series(name: "10-year less 3-month", points: difference(s("GS10"), s("TB3MS"))),
                ]),
                FREDPanel(title: "10 years: nominal, real, expected inflation (%)", lines: [
                    Series(name: "Treasury", points: s("GS10")),
                    Series(name: "TIPS (real)", points: s("FII10")),
                    Series(name: "breakeven inflation", points: s("T10YIEM")),
                ]),
                FREDPanel(title: "the gaps (percentage points)", lines: [
                    Series(name: "output gap (GDP vs CBO potential, %)", points: gap),
                    Series(name: "unemployment vs its natural rate", points: difference(s("UNRATE"), s("NROU"))),
                ]),
            ]
        }
    }
}

/// A Macro reply by series ID, its days as dates.
func macroData(_ reply: Equities_V1_MacroResponse) -> [String: [Point]] {
    Dictionary(reply.series.map { s in
        (s.id, s.points.map { Point(time: Date(timeIntervalSince1970: TimeInterval($0.epochDay) * 86_400), value: $0.value) })
    }, uniquingKeysWith: { a, _ in a })
}
