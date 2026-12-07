import Equities
import Foundation
import SwiftUI

// Real estate and the mortgage market, from FRED (fred/realestate.txt in
// atecce/lib's equities): what a house costs, what it costs to borrow for one, what
// it would rent for, how much is built and sold, and how the debt is doing.
// The arithmetic is equities::measures (Rust), as in Macro.swift.

/// `a / b` at `a`'s dates (`b` read as of each), scaled to 100 at the first:
/// price to rent, from a house price index and a rent index.
func ratioIndex(_ a: [Point], _ b: [Point]) -> [Point] {
    Equities.ratioIndex(a: a.observations, b: b.observations).points
}

/// The monthly payment on a fixed-rate loan: `principal` at `annualRate`
/// percent, over `months`.
func monthlyPayment(principal: Double, annualRate: Double, months: Int = 360) -> Double {
    Equities.monthlyPayment(principal: principal, annualRate: annualRate, months: UInt32(months))
}

/// The monthly payment on the median house sold (`prices`, quarterly),
/// borrowing all but `down` of it for 30 years at the mortgage rate of the
/// day (`rates`, read as of each).
func medianPayment(prices: [Point], rates: [Point], down: Double = 0.2) -> [Point] {
    Equities.medianPayment(prices: prices.observations, rates: rates.observations, down: down).points
}

struct RealEstateView: View {
    /// The sidebar's tag for this screen.
    static let tag = "★ real estate"

    var body: some View {
        FREDScreen(title: "Real estate", cacheKey: "realestate",
                   series: ["MORTGAGE30US", "GS10",
                            "CSUSHPISA", "CUSR0000SEHA", "MSPUS",
                            "HOUST", "PERMIT",
                            "DRSFRMACBS", "TDSP", "RHORUSQ156N", "RRVRUSQ156N",
                            "HHMSDODNS", "BOGZ1FL155035015Q", "GDP"],
                   source: "Freddie Mac, S&P CoreLogic Case-Shiller, the Census Bureau, BLS, BEA, the Fed (Financial Accounts, Z.1)",
                   // Housing beside stocks: by metro, and since 1870 (Housing.swift).
                   header: { _ in AnyView(VStack(alignment: .leading, spacing: 16) { MetroRents(); HousingComparison() }) }) { d in
            let s = { (id: String) in d[id] ?? [] }
            let yield = netRentYield(prices: s("CSUSHPISA"), rents: s("CUSR0000SEHA"))
            // Seven charts, a question each; the metros are in the table
            // above them (HousingComparison).
            return [
                FREDPanel(title: "what money costs (%)", lines: [
                    Series(name: "30-year mortgage", points: s("MORTGAGE30US")),
                    Series(name: "10-year Treasury", points: s("GS10")),
                    Series(name: "spread, mortgage over Treasury", points: difference(s("MORTGAGE30US"), s("GS10"))),
                ]),
                // Housing as an asset against its r: does renting a house out
                // pay for the money it takes?
                FREDPanel(title: "the landlord's arithmetic (%)", lines: [
                    Series(name: "house prices, over a year", points: yearOverYear(s("CSUSHPISA"))),
                    Series(name: "rents, over a year", points: yearOverYear(s("CUSR0000SEHA"))),
                    Series(name: "net rent yield (less 2.5% costs)", points: yield),
                    Series(name: "30-year mortgage", points: s("MORTGAGE30US")),
                ]),
                FREDPanel(title: "owning's monthly cost: the median house, 20% down, 30 years fixed", lines: [
                    Series(name: "monthly payment", points: medianPayment(prices: s("MSPUS"), rates: s("MORTGAGE30US"))),
                ], format: .money("USD")),
                FREDPanel(title: "owning's return over a year (%)", lines: [
                    Series(name: "with no mortgage (price change plus net rent)", points: housingReturn(prices: s("CSUSHPISA"), yield: yield, rates: s("MORTGAGE30US"))),
                    Series(name: "20% down, the rest at the 30-year rate", points: housingReturn(prices: s("CSUSHPISA"), yield: yield, rates: s("MORTGAGE30US"), down: 0.2)),
                ]),
                FREDPanel(title: "building (thousands of homes a year)", lines: [
                    Series(name: "starts", points: s("HOUST")),
                    Series(name: "permits", points: s("PERMIT")),
                ], format: .ratio),
                FREDPanel(title: "owning and renting (%)", lines: [
                    Series(name: "homeownership", points: s("RHORUSQ156N")),
                    Series(name: "rental vacancy", points: s("RRVRUSQ156N")),
                ]),
                FREDPanel(title: "debt and its strain (%)", lines: [
                    // Debt in $ millions; GDP in $ billions a year.
                    Series(name: "home mortgages, of GDP", points: percentOf(s("HHMSDODNS"), s("GDP"), scale: 1e-3)),
                    Series(name: "home mortgages, of home values", points: percentOf(s("HHMSDODNS"), s("BOGZ1FL155035015Q"))),
                    Series(name: "debt service, of disposable income", points: s("TDSP")),
                    Series(name: "mortgages delinquent", points: s("DRSFRMACBS")),
                ]),
            ]
        }
    }
}

/// Each value times `by` (millions to trillions: 1e-6).
func scaled(_ points: [Point], by: Double) -> [Point] {
    Equities.scaled(points: points.observations, by: by).points
}

/// `a` as a percent of `b`, at `a`'s dates where `b` has a value; `scale`
/// first puts `a` in `b`'s units (millions over billions: 1e-3).
func percentOf(_ a: [Point], _ b: [Point], scale: Double = 1) -> [Point] {
    Equities.percentOf(a: a.observations, b: b.observations, scale: scale).points
}

// Housing as an asset priced against the 30-year rate (data/load's
// examples/housing.rs, which does the same yearly since 1994).

/// Gross rent over price when both are known: the American Community
/// Survey's 2023 medians, $1,406 a month over $303,400. After it, the yield
/// moves with CPI rent over Case-Shiller.
let rentYieldAnchor = (date: Date(timeIntervalSince1970: 1_701_388_800), gross: 1406.0 * 12 / 303_400) // 2023-12-01
/// What owning costs a year, a share of value: taxes, insurance, upkeep.
let ownershipCosts = 0.025

/// The last value on or before `date`.
func asOf(_ points: [Point], _ date: Date) -> Double? {
    var lo = 0, hi = points.count
    while lo < hi { let mid = (lo + hi) / 2; if points[mid].time <= date { lo = mid + 1 } else { hi = mid } }
    return lo == 0 ? nil : points[lo - 1].value
}

/// Net rent yield (%), from a price index and a rent index, anchored at
/// `rentYieldAnchor`, less `ownershipCosts`.
func netRentYield(prices: [Point], rents: [Point]) -> [Point] {
    let ratio = ratioIndex(prices, rents)
    guard let at = asOf(ratio, rentYieldAnchor.date) else { return [] }
    return ratio.map { Point(time: $0.time, value: 100 * (rentYieldAnchor.gross * at / $0.value - ownershipCosts)) }
}

/// Housing's total return over the year to each date (%): the price change
/// plus the net yield at the year's start; levered, `down` paid and the
/// rest borrowed at the 30-year rate of the year's start, interest only.
func housingReturn(prices: [Point], yield: [Point], rates: [Point], down: Double? = nil) -> [Point] {
    prices.compactMap { p in
        guard let start = Calendar.current.date(byAdding: .year, value: -1, to: p.time),
              let p0 = asOf(prices, start), let y0 = asOf(yield, start) else { return nil }
        let unlevered = 100 * (p.value / p0 - 1) + y0
        guard let down else { return Point(time: p.time, value: unlevered) }
        guard let m = asOf(rates, start) else { return nil }
        return Point(time: p.time, value: (unlevered - (1 - down) * m) / down)
    }
}
