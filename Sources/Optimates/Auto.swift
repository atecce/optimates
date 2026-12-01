import SwiftUI

// The auto market from FRED: units sold, prices, loans, production and
// inventories. The car makers' own lenders, taken out of their statements,
// are industries/auto/FINANCE.md in atecce/lib's equities; the notes above the charts sum it up.

struct AutoView: View {
    /// The sidebar's tag for this screen.
    static let tag = "★ auto"

    var body: some View {
        FREDScreen(title: "Auto", cacheKey: "auto",
                   series: ["TOTALSA", "ALTSALES", "LAUTOSA", "LTRUCKSA", "HTRUCKSSAAR",
                            "CUSR0000SETA01", "CUSR0000SETA02", "CPIAUCSL",
                            "TERMCBAUTO48NS", "RIFLPBCIANM60NM", "FEDFUNDS",
                            "MVLOAS", "DAUPSA", "AISRSA"],
                   source: "BEA (unit sales), BLS (prices), the Fed (G.19 consumer credit, rates), the Census Bureau (inventories)",
                   header: { _ in AnyView(AutoNotes()) }) { d in
            let s = { (id: String) in d[id] ?? [] }
            return [
                FREDPanel(title: "vehicles sold in the US (millions a year, seasonally adjusted)", lines: [
                    Series(name: "all vehicles", points: s("TOTALSA")),
                    Series(name: "light trucks (pickups, SUVs, vans)", points: s("LTRUCKSA")),
                    Series(name: "cars", points: s("LAUTOSA")),
                    Series(name: "heavy trucks", points: s("HTRUCKSSAAR")),
                ], format: .ratio),
                FREDPanel(title: "light trucks' share of light vehicles sold (%)", lines: [
                    Series(name: "light trucks", points: percentOf(s("LTRUCKSA"), s("ALTSALES"))),
                ]),
                FREDPanel(title: "prices over a year (%)", lines: [
                    Series(name: "new vehicles", points: yearOverYear(s("CUSR0000SETA01"))),
                    Series(name: "used cars and trucks", points: yearOverYear(s("CUSR0000SETA02"))),
                    Series(name: "all items (CPI)", points: yearOverYear(s("CPIAUCSL"))),
                ]),
                FREDPanel(title: "new car loans at banks, and the fed funds rate (%)", lines: [
                    Series(name: "48 months", points: s("TERMCBAUTO48NS")),
                    Series(name: "60 months", points: s("RIFLPBCIANM60NM")),
                    Series(name: "fed funds", points: s("FEDFUNDS")),
                ]),
                FREDPanel(title: "motor vehicle loans outstanding ($ trillions)", lines: [
                    Series(name: "owned and securitized", points: scaled(s("MVLOAS"), by: 1e-6)),
                ], format: .ratio),
                FREDPanel(title: "domestic auto production (thousands a month)", lines: [
                    Series(name: "production", points: s("DAUPSA")),
                ], format: .ratio),
                FREDPanel(title: "inventories: months of sales on dealers' lots", lines: [
                    Series(name: "inventory to sales", points: s("AISRSA")),
                ], format: .ratio),
            ]
        }
    }
}

/// The car makers with their lenders taken out, short (auto/FINANCE.md).
struct AutoNotes: View {
    @State private var open = false

    private let rows: [(String, String)] = [
        ("The lenders look alike",
         "Ford Credit, GM Financial, Toyota Financial Services and Honda's finance subsidiaries each hold about half their group's assets and earn low teens on their equity. Consolidated, a car maker's leverage averages a lightly levered manufacturer and a bank: most of the debt that makes Ford look fragile, about $140bn, is Ford Credit's."),
        ("The car businesses don't",
         "Toyota's and Honda's carry almost no debt and earn steadily: Toyota's lost money in one fiscal year of 23. Ford's and GM's carry more debt and swing far more, Ford's from −33% to +90% return on equity."),
        ("Persistence follows the car business",
         "Toyota's car business carries its residual income from year to year (ω 0.56); Ford's and GM's don't at all, and at Ford and GM it is the lender that persists. Tesla, with no lender, is above all of them (0.91), though nine of its fourteen years are losses."),
        ("The market",
         "16 million vehicles a year, five in six of the light ones trucks: cars were most of it until 1999. Used car prices rose 45% in the year to June 2021, new ones as much as 13% (April 2022)."),
    ]

    var body: some View {
        DisclosureGroup(isExpanded: $open) {
            VStack(alignment: .leading, spacing: 12) {
                ForEach(rows, id: \.0) { title, text in
                    VStack(alignment: .leading, spacing: 4) {
                        Text(title).font(.subheadline.weight(.semibold))
                        Text(text).font(.callout).foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            .padding(.top, 8)
        } label: {
            Text("The car makers and their lenders").font(.headline)
        }
    }
}
