import Equities
import Foundation
import SwiftUI

// Money: the medium of exchange itself, before its price (π and r). FRED's
// monetary series, and since 1870 the Jordà–Schularick–Taylor
// macrohistory data (JST_*, loaded beside FRED's by store-housing in
// atecce/lib's equities). The history and the arguments are MONEY.md there.

/// `a / b` at `a`'s dates, `b` read as of each: the money multiplier,
/// broad money over narrow.
func quotient(_ a: [Point], _ b: [Point]) -> [Point] {
    a.compactMap { p in
        guard let d = asOf(b, p.time), d != 0 else { return nil }
        return Point(time: p.time, value: p.value / d)
    }
}

/// `points` from `from` to `to`, as 100 at `base` (each at or before it).
func indexed(_ points: [Point], base: Date, from: Date, to: Date) -> [Point] {
    guard let b = asOf(points, base), b != 0 else { return [] }
    return points.filter { $0.time >= from && $0.time <= to }.map { Point(time: $0.time, value: 100 * $0.value / b) }
}

/// January 1st of `year`, the macrohistory data's date for it.
private func year(_ year: Int) -> Date {
    Calendar(identifier: .gregorian).date(from: DateComponents(timeZone: TimeZone(identifier: "UTC"), year: year, month: 1, day: 1))!
}

/// The countries whose money since 1870 the screen compares.
private let countries = [("USA", "US"), ("GBR", "UK"), ("DEU", "Germany (1923: hyperinflation)"), ("JPN", "Japan (1945: defeat, GDP collapsed)")]

struct MoneyView: View {
    /// The sidebar's tag for this screen.
    static let tag = "★ money"

    var body: some View {
        FREDScreen(title: "Money", cacheKey: "money",
                   series: ["BOGMBASE", "CURRCIR", "M1SL", "M2SL", "M1NS", "M2NS", "M1V", "M2V", "GDP",
                            "WALCL", "WRESBAL", "RRPONTSYD", "IOER", "IORB", "FEDFUNDS"]
                       + countries.flatMap { iso, _ in ["MONEY", "NARROWM", "GDP", "CPI", "PEG"].map { "JST_\($0)_\(iso)" } },
                   source: "the Fed (H.6, H.4.1, H.3), BEA; since 1870, Jordà, Schularick and Taylor's Macrohistory Database",
                   header: { _ in AnyView(MoneyNotes()) }) { d in
            let s = { (id: String) in d[id] ?? [] }
            let us = { (kind: String) in s("JST_\(kind)_USA") }
            // The macrohistory panels show their whole span whatever the picker says.
            let history = year(1870)...year(2021)
            return [
                FREDPanel(title: "the layers of money ($ trillions)", lines: [
                    Series(name: "M2: M1, small time deposits, retail money funds", points: scaled(s("M2SL"), by: 1e-3)),
                    Series(name: "M1: currency, checking, and since May 2020 savings", points: scaled(s("M1SL"), by: 1e-3)),
                    Series(name: "the monetary base: currency and reserves", points: scaled(s("BOGMBASE"), by: 1e-3)),
                    Series(name: "currency in circulation", points: scaled(s("CURRCIR"), by: 1e-3)),
                ], format: .ratio),
                FREDPanel(title: "money's growth over a year (%)", lines: [
                    Series(name: "M2", points: yearOverYear(s("M2SL"))),
                    Series(name: "the monetary base", points: yearOverYear(s("BOGMBASE"))),
                ]),
            ] + bankShares(m1: s("M1NS"), m2: s("M2NS")) + [
                // Fisher's V: spending per dollar.
                FREDPanel(title: "velocity: nominal GDP per dollar of money", lines: [
                    Series(name: "M2", points: s("M2V")),
                    Series(name: "M1 (redefined May 2020)", points: s("M1V")),
                ], format: .ratio),
                // Sumner: judge money by spending, not by interest rates.
                FREDPanel(title: "money against spending, over a year (%)", lines: [
                    Series(name: "M2", points: yearOverYear(s("M2SL"))),
                    Series(name: "nominal GDP", points: yearOverYear(s("GDP"))),
                ]),
                FREDPanel(title: "the Fed's balance sheet ($ trillions)", lines: [
                    Series(name: "total assets", points: scaled(s("WALCL"), by: 1e-6)),
                    Series(name: "banks' reserves", points: scaled(s("WRESBAL"), by: 1e-6)),
                    Series(name: "overnight reverse repurchases", points: scaled(s("RRPONTSYD"), by: 1e-3)),
                ], format: .ratio),
                // The floor: with reserves abundant, what they earn is the policy rate.
                FREDPanel(title: "the floor: what reserves earn, and the fed funds rate (%)", lines: [
                    Series(name: "interest on reserves (excess to 2021, all since)", points: s("IOER") + s("IORB")),
                    Series(name: "fed funds", points: s("FEDFUNDS")),
                ]),
                FREDPanel(title: "since 1870: broad money as a share of GDP (%)", lines: countries.map { iso, name in
                    Series(name: name, points: percentOf(s("JST_MONEY_\(iso)"), s("JST_GDP_\(iso)")))
                }, span: history),
                FREDPanel(title: "since 1870, US: the money multiplier (broad money over narrow)", lines: [
                    Series(name: "broad over narrow money", points: quotient(us("MONEY"), us("NARROWM"))),
                ], format: .ratio, span: history),
                FREDPanel(title: "since 1870, US: money and prices over a year (%)", lines: [
                    Series(name: "broad money", points: yearOverYear(us("MONEY"))),
                    Series(name: "prices", points: yearOverYear(us("CPI"))),
                ], span: history),
                FREDPanel(title: "since 1870: a fixed exchange rate (1: the gold standard, Bretton Woods)", lines: countries.map { iso, name in
                    Series(name: name, points: s("JST_PEG_\(iso)"))
                }, format: .ratio, span: history),
                // Friedman and Schwartz's Great Contraction: the base rose, the money on it fell.
                FREDPanel(title: "the Great Contraction, US, 1925–1940 (1929 = 100)", lines: [
                    ("broad money", "MONEY"), ("narrow money (about the base)", "NARROWM"),
                    ("prices", "CPI"), ("nominal GDP", "GDP"),
                ].map { name, kind in
                    Series(name: name, points: indexed(us(kind), base: year(1929), from: year(1925), to: year(1940)))
                }, format: .ratio, span: year(1925)...year(1940)),
            ]
        }
    }

    /// The largest banks' deposits, as their Call Reports give them
    /// (library_money_counted: the ten largest together, then JPMorgan Chase
    /// Bank's alone): what M1 and M2 count of them, as a share of M1 and M2
    /// not seasonally adjusted (as the Call Report isn't), each quarter's
    /// end against that month's average. FRED's are in billions.
    private func bankShares(m1: [Point], m2: [Point]) -> [FREDPanel] {
        let counted = libraryMoneyCounted()
        guard !counted.isEmpty else { return [] }
        let lines: [Series] = counted.flatMap { b -> [Series] in
            let points = { (values: [Double]) in
                zip(b.times, values).map { Point(time: Date(timeIntervalSince1970: TimeInterval($0)), value: $1) }
            }
            return [
                Series(name: "\(b.bank): of M2", points: percentOf(points(b.m2), m2, scale: 1e-9)),
                Series(name: "\(b.bank): of M1", points: percentOf(points(b.m1), m1, scale: 1e-9)),
            ]
        }
        return [FREDPanel(title: "the largest banks' share of M1 and M2 (%), from their Call Reports", lines: lines)]
    }
}

/// The history behind the charts, short; MONEY.md in atecce/lib's equities has it
/// in full.
struct MoneyNotes: View {
    @State private var open = false

    private let sections: [(String, String)] = [
        ("What money is",
         "What is generally accepted in payment, in layers, each someone's liability: the monetary base (currency and banks' reserves, the Fed's), M1 (with checking and, since May 2020, savings deposits, banks'), M2 (with small time deposits and retail money funds)."),
        ("Florence: the florin, the bill and the books",
         "Florence grew rich on wool, then silk, and needed money that traveled. The gold florin (1252) held its 3.5 grams for centuries and became Europe's coin of account. The bill of exchange paid in Bruges what was paid in Florence, months later and in another currency: payment without shipping coin, and interest inside the exchange rate, around the Church's ban on usury (de Roover). Double entry (Farolfi, 1299; Datini; Pacioli's Summa, 1494) wrote every transaction twice and made a firm's capital and profit its own: the Medici bank (1397–1494) was a partnership for each branch under a Florentine parent. The Monte (1345) made the city's debt into shares that paid interest and could be sold. When Edward III stopped paying, the Bardi and Peruzzi failed (1343–46). States and banks have grown up together ever since, each needing the other: Calomiris and Haber, Fragile by Design (2014)."),
        ("From metal to the interest rate",
         "Mercantilists counted wealth in gold; Hume (1752) showed gold flows only move prices. The US ran on silver and gold (1792), then gold alone (1873, 1900); Fisher's MV = PY (1911) made prices follow a stock of money. Wicksell (1898) saw instead credit created by banks, governed by the bank rate against the natural rate: today's central banks set a rate and supply the money demanded at it. Bretton Woods (1944) tied the dollar to gold at $35; Nixon cut it in 1971."),
        ("The Great Depression",
         "Friedman and Schwartz (1963): money fell by about a third from 1929 to 1933 as banks failed, while the base rose, and the Fed let it. Bernanke added the credit channel (1983) and the gold standard as the transmitter (1995): the sooner a country left gold, the sooner it recovered; the US from 1933. In 2002, to Friedman: \"You're right, we did it. We're very sorry.\""),
        ("Monetarism, and its fading",
         "Volcker targeted reserves from 1979 and broke inflation, but velocity stopped being stable: the Fed dropped M1 targets in 1987 and M2 by 1993. DeLong (2000): monetarism won by being absorbed into the mainstream, money targets aside."),
        ("Since 2008",
         "The base rose 4.6 times from 2007 to 2014; broad money 56%, prices 14%. Krugman (1998): at a zero rate money and bonds are the same thing, so swapping them does little; DeLong and Summers (2012): fiscal policy, then. Rognlie (2011): once reserves pay interest, money is just government debt, and a helicopter drop is fiscal policy. Sumner: interest rates don't measure money's stance, nominal GDP does; tight money made 2008 and the 1930s. Then M2 rose 41% from 2020 to 2022, inflation followed, and M2 fell for the first time since 1959."),
    ]

    var body: some View {
        DisclosureGroup(isExpanded: $open) {
            VStack(alignment: .leading, spacing: 12) {
                ForEach(sections, id: \.0) { title, text in
                    VStack(alignment: .leading, spacing: 4) {
                        Text(title).font(.subheadline.weight(.semibold))
                        Text(text).font(.callout).foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            .padding(.top, 8)
        } label: {
            Text("From gold to the interest rate").font(.headline)
        }
    }
}
