import SwiftUI

// Semiconductors from FRED: US production, capacity use, prices and new
// orders. The companies by business model (who owns a factory, and what it
// costs them) are industries/semis/README.md in atecce/lib's equities; the notes above the
// charts sum it up.

struct SemisView: View {
    /// The sidebar's tag for this screen.
    static let tag = "★ semis"

    var body: some View {
        FREDScreen(title: "Semiconductors", cacheKey: "semis",
                   series: ["IPG3344S", "CAPUTLG3344S", "PCU33443344", "A34SNO"],
                   source: "the Fed (industrial production, capacity utilization), BLS (producer prices), the Census Bureau (new orders)",
                   header: { _ in AnyView(SemisNotes()) }) { d in
            let s = { (id: String) in d[id] ?? [] }
            return [
                FREDPanel(title: "US production of semiconductors and other electronic components (index, 2017 = 100)", lines: [
                    Series(name: "production", points: s("IPG3344S")),
                ], format: .ratio),
                FREDPanel(title: "their capacity in use (%)", lines: [
                    Series(name: "capacity utilization", points: s("CAPUTLG3344S")),
                ]),
                FREDPanel(title: "their producer prices over a year (%)", lines: [
                    Series(name: "producer prices", points: yearOverYear(s("PCU33443344"))),
                ]),
                FREDPanel(title: "new orders for computers and electronic products ($ billions a month)", lines: [
                    Series(name: "new orders", points: scaled(s("A34SNO"), by: 1e-3)),
                ], format: .ratio),
            ]
        }
    }
}

/// The industry by business model, short (semis/README.md).
struct SemisNotes: View {
    @State private var open = false

    private let rows: [(String, String)] = [
        ("The factory divides the industry",
         "Designers without factories (NVIDIA, AMD, Qualcomm, Broadcom) spend 1–6% of revenue on capital; owners of leading-edge factories a fifth to a half: TSMC a third, Intel 28%, Texas Instruments 26%, Micron 23%."),
        ("The designers' margins rose",
         "The median fabless company's operating margin went from 12% in 2012 to 27% in 2025; NVIDIA's is 60% on 3% capital spending. The equipment makers, ASML alone for the smallest features, rose alongside."),
        ("TSMC is the foundry business",
         "It earns half its revenue as operating profit while spending a third of it on factories; GlobalFoundries, a few generations behind, earns 12%."),
        ("Intel, the integrated model under strain",
         "TSMC's spending (28% of revenue) without TSMC's return: an operating loss in 2025, its factories serving one customer, itself."),
        ("Memory is a commodity cycle",
         "Micron's operating margin from −37% (2023) to 75% (fiscal 2026), capital spending a fifth to a half of revenue throughout."),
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
            Text("Who owns a factory, and what it costs them").font(.headline)
        }
    }
}
