import Equities
import SwiftUI

/// A company's report (lib's reports), laid out for reading: its blocks as
/// SwiftUI's own text, lists and grids, the inline marks (bold, links) by
/// SwiftUI's Markdown; a wide table scrolls sideways rather than squeeze.
struct ReportView: View {
    let report: Report

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Text(report.title).font(.largeTitle.bold())
                Text(report.date).font(.subheadline).foregroundStyle(.secondary)
                ForEach(Array(report.blocks.enumerated()), id: \.offset) { _, block in
                    BlockView(block: block)
                }
            }
            .padding()
            .frame(maxWidth: 720, alignment: .leading)
            .frame(maxWidth: .infinity)
        }
        .navigationTitle(report.ticker)
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
        .textSelection(.enabled)
    }
}

/// Inline Markdown (bold, italics, links, code), else the text as it is.
func inline(_ text: String) -> AttributedString {
    (try? AttributedString(markdown: text, options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace))) ?? AttributedString(text)
}

private struct BlockView: View {
    let block: Block

    var body: some View {
        switch block {
        case let .heading(level, text):
            Text(inline(text))
                .font(level <= 2 ? .title2.bold() : .title3.bold())
                .padding(.top, 8)
        case let .paragraph(text):
            Text(inline(text)).fixedSize(horizontal: false, vertical: true)
        case let .list(items):
            VStack(alignment: .leading, spacing: 8) {
                ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        switch item.checked {
                        case nil: Text("•").foregroundStyle(.secondary)
                        case false?: Image(systemName: "square").foregroundStyle(.secondary)
                        case true?: Image(systemName: "checkmark.square").foregroundStyle(.tint)
                        }
                        Text(inline(item.text)).fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
        case let .table(header, rows):
            // A column of prose (a cell over 24 characters) gets a width of
            // its own to wrap in, left-aligned; numbers stay right-aligned
            // at their own width.
            let prose = header.indices.map { i in rows.contains { i < $0.count && $0[i].count > 24 } }
            ScrollView(.horizontal, showsIndicators: false) {
                Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 8) {
                    GridRow {
                        ForEach(Array(header.enumerated()), id: \.offset) { i, cell in
                            Text(inline(cell)).font(.caption.bold()).foregroundStyle(.secondary)
                                .gridColumnAlignment(i == 0 || prose[i] ? .leading : .trailing)
                        }
                    }
                    Divider()
                    ForEach(Array(rows.enumerated()), id: \.offset) { _, row in
                        GridRow(alignment: .firstTextBaseline) {
                            ForEach(Array(row.enumerated()), id: \.offset) { i, cell in
                                if i < prose.count, prose[i] {
                                    Text(inline(cell)).font(.callout)
                                        .frame(width: 240, alignment: .leading)
                                        .fixedSize(horizontal: false, vertical: true)
                                } else {
                                    Text(inline(cell)).font(.callout).monospacedDigit()
                                }
                            }
                        }
                    }
                }
                .padding(12)
            }
            .background(.quaternary.opacity(0.4), in: RoundedRectangle(cornerRadius: 10))
        }
    }
}
