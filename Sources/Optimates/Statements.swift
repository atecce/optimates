import Equities
import SwiftUI

/// A company's statements as the library types them (library_statements):
/// its income statement's quarters, its balance sheet's quarter ends, its
/// cash flows' years, each a table of its latest eight, read as filed.
struct StatementsView: View {
    let ticker: String
    private var tables: [StatementTable] { libraryStatements(ticker: ticker) }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                ForEach(tables, id: \.title) { table in
                    VStack(alignment: .leading, spacing: 8) {
                        Text(table.title.prefix(1).capitalized + table.title.dropFirst()).font(.headline)
                        StatementGrid(table: table)
                    }
                }
                Text("In millions of dollars, as filed: each line the statement reports, in its latest order.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            .padding()
        }
        .navigationTitle("\(ticker) statements")
    }
}

/// One statement: its lines down the side, its dates across, the latest
/// on the right; scrolled sideways where it doesn't fit.
private struct StatementGrid: View {
    let table: StatementTable

    var body: some View {
        ScrollView(.horizontal) {
            Grid(alignment: .trailing, horizontalSpacing: 14, verticalSpacing: 5) {
                GridRow {
                    Text("").gridColumnAlignment(.leading)
                    ForEach(Array(table.times.enumerated()), id: \.offset) { _, t in
                        Text(Date(timeIntervalSince1970: TimeInterval(t)).formatted(.dateTime.month(.abbreviated).year(.twoDigits)))
                            .font(.caption.bold()).foregroundStyle(.secondary)
                    }
                }
                Divider()
                ForEach(Array(table.rows.enumerated()), id: \.offset) { _, row in
                    GridRow {
                        Text(row.label).font(.callout).lineLimit(1).frame(minWidth: 180, alignment: .leading)
                        ForEach(Array(row.values.enumerated()), id: \.offset) { _, v in
                            Text(v.map(Self.millions) ?? "—").font(.callout.monospacedDigit())
                                .foregroundStyle(v.map { $0 < 0 } == true ? .red : .primary)
                        }
                    }
                }
            }
            .padding(12)
        }
        .background(.quaternary.opacity(0.4), in: RoundedRectangle(cornerRadius: 10))
    }

    static func millions(_ v: Double) -> String {
        let m = (v / 1e6).formatted(.number.precision(.fractionLength(0)))
        return v < 0 ? "(\(m.dropFirst()))" : m
    }
}
