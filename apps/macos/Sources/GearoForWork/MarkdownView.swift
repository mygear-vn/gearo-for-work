import GearoKit
import SwiftUI

struct MarkdownView: View {
    @Environment(\.textScale) private var scale
    let text: MarkdownStream

    var body: some View {
        VStack(alignment: .leading, spacing: 10 * scale) {
            if !text.settled.isEmpty { Settled(id: text.id, blocks: text.settled).equatable() }
            ForEach(text.tail.indices, id: \.self) { BlockView(block: text.tail[$0]) }
        }
        .font(.system(size: 14 * scale)).lineSpacing(4 * scale).textSelection(.enabled)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Phần đã viết xong, không dựng hay so sánh lại từng chữ mỗi khi có chữ mới.
private struct Settled: View, Equatable {
    @Environment(\.textScale) private var scale
    let id: UUID
    let blocks: [Block]

    nonisolated static func == (a: Self, b: Self) -> Bool { a.id == b.id && a.blocks.count == b.blocks.count }

    var body: some View {
        VStack(alignment: .leading, spacing: 10 * scale) {
            ForEach(blocks.indices, id: \.self) { BlockView(block: blocks[$0]) }
        }
    }
}

private struct BlockView: View {
    @Environment(\.textScale) private var scale
    let block: Block

    var body: some View {
        switch block {
        case .paragraph(let t): Text(t)
        case .heading(let level, let t):
            Text(t).font(.system(size: [24, 20, 17, 15][min(level, 4) - 1] * scale, weight: .semibold))
                .padding(.top, 6 * scale).accessibilityAddTraits(.isHeader)
        case .item(let depth, let marker, let t):
            HStack(alignment: .firstTextBaseline, spacing: 6 * scale) {
                Text(marker).foregroundStyle(.secondary).monospacedDigit().frame(minWidth: 18 * scale, alignment: .trailing)
                Text(t)
            }
            .padding(.leading, CGFloat(depth - 1) * 20 * scale)
        case .quote(let t):
            Text(t).foregroundStyle(.secondary).padding(.leading, 12)
                .overlay(alignment: .leading) { Capsule().fill(.tertiary).frame(width: 3) }
        case .code(let language, let text): CodeBlock(language: language, text: text)
        case .table(let header, let rows): TableBlock(header: header, rows: rows)
        case .rule: Divider()
        }
    }
}

private struct CodeBlock: View {
    @Environment(\.textScale) private var scale
    @Environment(Store.self) private var store
    let language: String?
    let text: String

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text(language ?? "").font(.caption).foregroundStyle(.secondary)
                Spacer()
                Button(store.t("Sao chép mã", "Copy code"), systemImage: "doc.on.doc") {
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(text, forType: .string)
                    announce(store.t("Đã sao chép", "Copied"))
                }
                .labelStyle(.iconOnly).buttonStyle(.borderless).foregroundStyle(.secondary).help(store.t("Sao chép mã", "Copy code"))
            }
            .padding(.horizontal, 12).padding(.top, 8)
            ScrollView(.horizontal) {
                Text(text).font(.system(size: 13 * scale, design: .monospaced)).lineSpacing(3).fixedSize().padding(12)
            }
        }
        .background(.quaternary.opacity(0.6), in: .rect(cornerRadius: 10))
    }
}

private struct TableBlock: View {
    let header: [AttributedString]
    let rows: [[AttributedString]]

    var body: some View {
        Grid(alignment: .topLeading, horizontalSpacing: 0, verticalSpacing: 0) {
            GridRow { ForEach(header.indices, id: \.self) { cell(header[$0]).fontWeight(.semibold) } }
                .background(.quaternary.opacity(0.6))
            ForEach(rows.indices, id: \.self) { r in
                Divider()
                GridRow { ForEach(rows[r].indices, id: \.self) { cell(rows[r][$0]) } }
            }
        }
        .clipShape(.rect(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(.separator))
    }

    private func cell(_ t: AttributedString) -> some View {
        Text(t).padding(.horizontal, 12).padding(.vertical, 8).frame(maxWidth: .infinity, alignment: .leading)
    }
}
