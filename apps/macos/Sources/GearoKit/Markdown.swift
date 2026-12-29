import Foundation

/// Một khối đã phân tích, vẽ được độc lập.
public enum Block: Equatable, Sendable {
    case paragraph(AttributedString)
    case heading(Int, AttributedString)
    case item(depth: Int, marker: String, AttributedString)
    case quote(AttributedString)
    case code(language: String?, String)
    case table(header: [AttributedString], rows: [[AttributedString]])
    case rule
}

/// Markdown nối dần theo luồng trả lời. Đoạn đã xong được giữ nguyên, chỉ đoạn cuối phân tích lại.
public struct MarkdownStream: Sendable {
    /// `settled` chỉ được nối thêm, nên (id, số khối) là đủ để biết nó có đổi hay không.
    public let id = UUID()
    public private(set) var settled: [Block] = []
    public private(set) var tail: [Block] = []
    private var open = ""

    public init(_ text: String = "") { append(text) }

    public var blocks: [Block] { settled + tail }

    public mutating func append(_ text: String) {
        guard !text.isEmpty else { return }
        open += text
        if let cut = Self.boundary(open) {
            settled += Self.parse(String(open[..<cut]))
            open = String(open[cut...])
        }
        tail = Self.parse(open)
    }

    /// Vị trí bắt đầu đoạn cuối: sau dòng trống gần nhất nằm ngoài khối code, hoặc mục danh sách ngoài cùng gần nhất.
    static func boundary(_ text: String) -> String.Index? {
        var cut: String.Index?
        var fence: Substring?
        var blank = false
        var item: Item?
        var line = text.startIndex
        while line < text.endIndex {
            let end = text[line...].firstIndex(of: "\n") ?? text.endIndex
            let content = text[line..<end]
            let body = content.drop { $0 == " " || $0 == "\t" }
            if let f = fence {
                if body.hasPrefix(f), body.allSatisfy({ $0 == f.first || $0.isWhitespace }) { fence = nil }
                blank = false
            } else if body.isEmpty {
                blank = true
            } else {
                // Dòng thụt vào có thể vẫn thuộc đoạn trước.
                if body.startIndex == content.startIndex {
                    let next = Item(body)
                    // Mục đánh số lặp "1." phải ở cùng danh sách mới được đánh số lại đúng.
                    if let next, let item, next.follows(item) { cut = line }
                    if next == nil, blank, line > text.startIndex { cut = line }
                    // Chữ liền ngay dưới một mục vẫn thuộc mục đó.
                    if next != nil || blank { item = next }
                }
                blank = false
                if body.hasPrefix("```") || body.hasPrefix("~~~") { fence = body.prefix { $0 == body.first } }
            }
            guard end < text.endIndex else { break }
            line = text.index(after: end)
        }
        return cut
    }

    /// Dòng mở đầu một mục danh sách ở lề trái.
    private struct Item {
        var mark: Character
        var number: Int?

        init?(_ s: Substring) {
            guard let c = s.first else { return nil }
            let digits = s.prefix { $0.isASCII && $0.isNumber }
            let rest = s.dropFirst(digits.count)
            guard let m = digits.isEmpty ? c : rest.first, (digits.isEmpty ? "-*+" : ".)").contains(m) else { return nil }
            guard rest.dropFirst().first == " " else { return nil }
            mark = m
            number = digits.isEmpty ? nil : Int(digits)
        }

        func follows(_ last: Item) -> Bool {
            mark == last.mark && (number == nil ? last.number == nil : number == last.number.map { $0 + 1 })
        }
    }

    static func parse(_ source: String) -> [Block] {
        guard !source.allSatisfy(\.isWhitespace) else { return [] }
        let options = AttributedString.MarkdownParsingOptions(
            allowsExtendedAttributes: false, interpretedSyntax: .full,
            failurePolicy: .returnPartiallyParsedIfPossible)
        guard let parsed = try? AttributedString(markdown: source, options: options) else {
            return [.paragraph(AttributedString(source))]
        }
        var out: [Block] = []
        var table: Table?
        var lastItem: Int?

        for (intent, range) in parsed.runs[\.presentationIntent] {
            var text = AttributedString(parsed[range])
            text.presentationIntent = nil
            text.imageURL = nil  // Ảnh do model chèn không bao giờ được tải.
            breakLines(&text)
            let parts = intent?.components ?? []

            if let t = parts.first(where: { if case .table = $0.kind { true } else { false } }) {
                if table?.id != t.identity {
                    if let table { out.append(table.block) }
                    var columns = 0
                    if case .table(let c) = t.kind { columns = c.count }
                    table = Table(id: t.identity, columns: columns)
                }
                table?.add(text, parts)
                continue
            }
            if let done = table {
                out.append(done.block)
                table = nil
            }

            var level: Int?, code: (hint: String?, Void)?, quoted = false, rule = false
            var depth = 0, ordinal = 1, item: Int?, ordered: Bool?
            for p in parts {
                switch p.kind {
                case .header(let l): level = l
                case .codeBlock(let hint): code = (hint, ())
                case .blockQuote: quoted = true
                case .thematicBreak: rule = true
                case .listItem(let n):
                    depth += 1
                    if item == nil { (item, ordinal) = (p.identity, n) }
                case .orderedList: ordered = ordered ?? true
                case .unorderedList: ordered = ordered ?? false
                default: break
                }
            }
            if rule {
                out.append(.rule)
            } else if let code {
                var body = String(text.characters)
                if body.hasSuffix("\n") { body.removeLast() }
                out.append(.code(language: code.hint.flatMap { $0.isEmpty ? nil : $0 }, body))
            } else if let level {
                out.append(.heading(level, text))
            } else if depth > 0 {
                let marker = item == lastItem ? "" : (ordered == true ? "\(ordinal)." : "•")
                lastItem = item
                out.append(.item(depth: depth, marker: marker, text))
            } else if quoted {
                out.append(.quote(text))
            } else {
                out.append(.paragraph(text))
            }
        }
        if let table { out.append(table.block) }
        return out
    }

    /// Model hay viết `<br>` trong ô bảng.
    private static func breakLines(_ text: inout AttributedString) {
        for tag in ["<br>", "<br/>", "<br />"] {
            while let r = text.range(of: tag, options: .caseInsensitive) {
                text.replaceSubrange(r, with: AttributedString("\n"))
            }
        }
    }

    private struct Table {
        let id: Int
        let columns: Int
        var header: [AttributedString]
        var rows: [Int: [AttributedString]] = [:]

        init(id: Int, columns: Int) {
            (self.id, self.columns) = (id, columns)
            header = Array(repeating: AttributedString(), count: columns)
        }

        /// Ô trống không sinh ra đoạn chữ nào, nên đặt theo số cột chứ không nối đuôi.
        mutating func add(_ text: AttributedString, _ parts: [PresentationIntent.IntentType]) {
            var column = 0, row: Int?
            for p in parts {
                if case .tableCell(let c) = p.kind { column = c }
                if case .tableRow(let r) = p.kind { row = r }
            }
            guard column < columns else { return }
            if let row {
                rows[row, default: Array(repeating: AttributedString(), count: columns)][column] = text
            } else {
                header[column] = text
            }
        }

        var block: Block { .table(header: header, rows: rows.sorted { $0.key < $1.key }.map(\.value)) }
    }
}

/// Chỉ mở liên kết web và thư; `file:`, `javascript:` và scheme lạ bị bỏ.
public func openable(_ url: URL) -> Bool {
    ["http", "https", "mailto"].contains(url.scheme?.lowercased() ?? "")
}
