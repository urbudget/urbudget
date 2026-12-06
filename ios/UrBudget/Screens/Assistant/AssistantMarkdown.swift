import SwiftUI

/// One block of a reply or report: a paragraph, heading, list item, quote, code, rule or table.
/// Inline formatting stays in `text`; `inline` is that text read for drawing, made with the block.
struct AssistantMarkdownBlock: Equatable, Sendable {
    /// "text", "heading", "item", "quote", "code", "rule" or "table".
    var kind: String
    var text = ""
    /// A heading's level (1…6), or a list item's nesting (0…3).
    var level = 0
    /// A list item's bullet ("•", "3.", "☐" or "☑").
    var marker = ""
    /// A table's rows, its header first.
    var rows: [[String]] = []
    /// Each column's alignment from the divider row: "leading", "center" or "trailing".
    var alignments: [String] = []
    /// Each column's width in characters, measured over the whole table so its pieces line up.
    var widths: [Int] = []
    /// A later piece of a long table in a report: drawn without the header row.
    var continued = false
    /// A paragraph's, heading's, list item's or quote's words as they're drawn: `text` with its
    /// bold, links and the rest read (`AssistantMarkdown.inline`). `blocks` reads them as it
    /// makes the block, off the main thread for a finished reply, so drawing one reads nothing.
    var inline = AttributedString()

    /// `inline` is `text` read, so it isn't compared as well: blocks are compared at every frame
    /// of a reply being written.
    static func == (a: AssistantMarkdownBlock, b: AssistantMarkdownBlock) -> Bool {
        a.kind == b.kind && a.text == b.text && a.level == b.level && a.marker == b.marker && a.rows == b.rows
            && a.alignments == b.alignments && a.widths == b.widths && a.continued == b.continued
    }
}

/// Small native Markdown reader for provider replies and reports, as Android's AssistantMarkdown:
/// paragraphs, headings, lists, quotes, code, rules and tables. No HTML runs, and only web
/// addresses become links.
enum AssistantMarkdown {
    /// Table rows per page in a chat reply.
    static let chatTablePage = 30
    /// Table rows per lazily drawn piece of a report.
    static let documentTableChunk = 40

    /// The kinds of block whose words are read into `inline`. Code is drawn as it's written, and
    /// a table's cells are read by the rows that draw them, a page of a long table at a time.
    private static let worded: Set<String> = ["text", "heading", "item", "quote"]

    /// `source` read into blocks, each with its words read for drawing. `known` is what the same
    /// text read into a moment ago (a reply being written is read again at each frame): a block
    /// that's the same as the one in its place there takes its words from it, not read again.
    static func blocks(_ source: String, reusing known: [AssistantMarkdownBlock] = []) -> [AssistantMarkdownBlock] {
        let lines = source.replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: "\r", with: "\n")
            .components(separatedBy: "\n")
        var blocks: [AssistantMarkdownBlock] = []
        var paragraph: [String] = []
        var quote: [String] = []
        func flush() {
            if !paragraph.isEmpty { blocks.append(AssistantMarkdownBlock(kind: "text", text: paragraph.joined(separator: "\n"))) }
            if !quote.isEmpty { blocks.append(AssistantMarkdownBlock(kind: "quote", text: quote.joined(separator: "\n"))) }
            paragraph = []
            quote = []
        }
        var index = 0
        while index < lines.count {
            let line = lines[index]
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            if trimmed.isEmpty {
                flush()
                index += 1
            } else if let fence = ["```", "~~~"].first(where: { trimmed.hasPrefix($0) }) {
                flush()
                index += 1
                var code: [String] = []
                while index < lines.count && !lines[index].trimmingCharacters(in: .whitespaces).hasPrefix(fence) {
                    code.append(lines[index])
                    index += 1
                }
                if index < lines.count { index += 1 }
                blocks.append(AssistantMarkdownBlock(kind: "code", text: code.joined(separator: "\n")))
            } else if line.contains("|"), index + 1 < lines.count, let alignments = dividerAlignments(lines[index + 1]),
                      alignments.count == cells(line).count {
                flush()
                var rows = [cells(line)]
                index += 2
                while index < lines.count && lines[index].contains("|") && !lines[index].trimmingCharacters(in: .whitespaces).isEmpty {
                    rows.append(cells(lines[index]))
                    index += 1
                }
                blocks.append(table(rows, alignments))
            } else if isRule(trimmed) {
                flush()
                blocks.append(AssistantMarkdownBlock(kind: "rule"))
                index += 1
            } else if let heading = heading(trimmed) {
                flush()
                blocks.append(heading)
                index += 1
            } else if let item = listItem(line) {
                flush()
                blocks.append(item)
                index += 1
            } else if trimmed.hasPrefix(">") {
                if !paragraph.isEmpty { flush() }
                var text = trimmed.dropFirst()
                if text.hasPrefix(" ") { text = text.dropFirst() }
                quote.append(String(text))
                index += 1
            } else {
                if !quote.isEmpty { flush() }
                paragraph.append(trimmed)
                index += 1
            }
        }
        flush()
        for place in blocks.indices where worded.contains(blocks[place].kind) {
            if place < known.count, known[place].kind == blocks[place].kind, known[place].text == blocks[place].text {
                blocks[place].inline = known[place].inline
            } else {
                blocks[place].inline = inline(blocks[place].text)
            }
        }
        return blocks
    }

    // MARK: A reply being written

    /// A link at the end of a line that's still being written: its words, with or without the
    /// start of its address.
    private static let linkPart = try! NSRegularExpression(pattern: #"\[([^\]]*)(?:\](?:\([^)\s]*)?)?$"#)
    /// A mark with nothing after it yet: a list's, a quote's, a heading's, the start of code.
    private static let loneMark = try! NSRegularExpression(pattern: #"^(?:[-*+>]|#{1,6}|`{1,2}|~{1,2})$"#)
    /// The line under a table's headings, as far as it has been written.
    private static let dividerPart = try! NSRegularExpression(pattern: #"^[\s|:-]*$"#)

    private static func matches(_ expression: NSRegularExpression, _ text: String) -> Bool {
        expression.firstMatch(in: text, range: NSRange(text.startIndex..., in: text)) != nil
    }

    /// How many times `mark` stands in `line`, counted as its pairs are read: left to right, never overlapping.
    private static func count(of mark: String, in line: String) -> Int { line.components(separatedBy: mark).count - 1 }

    /// A reply that's still being written, as it's read into blocks meanwhile (Android's
    /// markdownLive): the same text, less the marks its last line hasn't finished making, which
    /// would otherwise show as symbols until the rest of them came. Bold, strikethrough and code
    /// that have begun are drawn as they'll be; a link shows its words; a list's or heading's
    /// mark waits for its first word; and a table's headings are a table's from their first
    /// cell, before the line under them has come. Whole lines are left as they are, so the
    /// finished reply is laid out exactly as the live one was.
    static func live(_ source: String) -> String {
        let written = source.components(separatedBy: "\n")
        // Inside a block of code nothing is a mark. A block ends only with the fence it began with.
        var fence: String?
        for line in written {
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            if let open = fence {
                if trimmed.hasPrefix(open) { fence = nil }
            } else {
                fence = ["```", "~~~"].first { trimmed.hasPrefix($0) }
            }
        }
        if fence != nil { return source }
        let last = written.count - 1
        var line = written[last]
        // A link shows its words while its address is written, and before it.
        line = linkPart.stringByReplacingMatches(in: line, range: NSRange(line.startIndex..., in: line), withTemplate: "$1")
        // Half of a closing or opening pair of stars, or of the tildes that strike text through,
        // is not a mark to show.
        if line.hasSuffix("*") && !line.hasSuffix("**") && line.trimmingCharacters(in: .whitespaces) != "*" { line.removeLast() }
        if line.hasSuffix("~") && !line.hasSuffix("~~") { line.removeLast() }
        // A pair begun and not ended: closed where the line stands, or dropped when it's all there is of it.
        for mark in ["**", "~~"] where count(of: mark, in: line) % 2 == 1 {
            if line.hasSuffix(mark) { line.removeLast(2) } else { line += mark }
        }
        if count(of: "`", in: line) % 2 == 1 {
            if line.hasSuffix("`") { line.removeLast() } else { line += "`" }
        }
        if matches(loneMark, line.trimmingCharacters(in: .whitespaces)) { line = "" }
        var lines = written
        lines[last] = line
        // The table being written: the run of lines with cells that ends the text, or ends just
        // before its last, empty line.
        let end = lines[last].isEmpty && last > 0 ? last - 1 : last
        var start = end
        while start >= 0 && !lines[start].trimmingCharacters(in: .whitespaces).isEmpty && lines[start].contains("|") { start -= 1 }
        start += 1
        if start <= end && lines[start].trimmingCharacters(in: .whitespaces).hasPrefix("|") {
            let columns = cells(lines[start]).count
            if end == start {
                // Only its headings so far: they're a table's already, before the line under
                // them has come. That line has a cell for each heading, as `blocks` asks of one.
                lines.insert("|" + Array(repeating: "---", count: columns).joined(separator: "|") + "|", at: end + 1)
            } else if end == start + 1 && end == last && matches(dividerPart, lines[end]) {
                // That line is part way: it stands whole, with what it already says of how each
                // column lines up, and a plain cell for each column it hasn't reached.
                let parts = cells(lines[end])
                if parts.count != columns || dividerAlignments(lines[end]) == nil {
                    let whole = (0..<columns).map { column -> String in
                        guard column < parts.count, dividerAlignments("|" + parts[column] + "|") != nil else { return "---" }
                        return parts[column]
                    }
                    lines[end] = "|" + whole.joined(separator: "|") + "|"
                }
            }
        }
        return lines == written ? source : lines.joined(separator: "\n")
    }

    /// Where the part of a reply still being written that can change begins, as an index into
    /// `text`: just after its last blank line outside a block of code, from `start`, which must
    /// itself be such a place (or the text's start). What comes before it reads into the same
    /// blocks however the reply goes on (`blocks` ends every block at a blank line, and a block of
    /// code only at its fence), so it's read once and only what follows is read again.
    static func settledEnd(_ text: [Character], from start: Int, to end: Int) -> Int {
        var cut = start
        var fence: String?
        var lineStart = start
        var index = start
        while index < end {
            if text[index] == "\n" {
                let line = String(text[lineStart..<index]).trimmingCharacters(in: .whitespaces)
                if let open = fence {
                    if line.hasPrefix(open) { fence = nil }
                } else if let open = ["```", "~~~"].first(where: { line.hasPrefix($0) }) {
                    fence = open
                } else if line.isEmpty || line == "\r" {
                    cut = index + 1
                }
                lineStart = index + 1
            }
            index += 1
        }
        return cut
    }

    /// A report's blocks: a long table becomes pieces, so only the rows on screen are drawn.
    static func documentBlocks(_ source: String) -> [AssistantMarkdownBlock] {
        blocks(source).flatMap { block -> [AssistantMarkdownBlock] in
            guard block.kind == "table", block.rows.count - 1 > documentTableChunk else { return [block] }
            let header = block.rows[0]
            let body = Array(block.rows.dropFirst())
            return stride(from: 0, to: body.count, by: documentTableChunk).map { start in
                var piece = block
                piece.rows = [header] + body[start..<min(body.count, start + documentTableChunk)]
                piece.continued = start > 0
                return piece
            }
        }
    }

    // MARK: Lines

    private static func cells(_ line: String) -> [String] {
        var text = line.trimmingCharacters(in: .whitespaces)
        if text.hasPrefix("|") { text.removeFirst() }
        if text.hasSuffix("|") && !text.hasSuffix("\\|") { text.removeLast() }
        // An escaped bar belongs to its cell.
        let placeholder = "\u{0}"
        return text.replacingOccurrences(of: "\\|", with: placeholder).components(separatedBy: "|").map {
            $0.replacingOccurrences(of: placeholder, with: "|").trimmingCharacters(in: .whitespaces)
        }
    }

    /// The column alignments when `line` is a table's divider row ("| --- | ---: |").
    private static func dividerAlignments(_ line: String) -> [String]? {
        guard line.contains("-") else { return nil }
        let parts = cells(line)
        guard !parts.isEmpty else { return nil }
        var alignments: [String] = []
        for part in parts {
            let dashes = part.trimmingCharacters(in: CharacterSet(charactersIn: ":"))
            guard !dashes.isEmpty, dashes.allSatisfy({ $0 == "-" }), part.count - dashes.count <= 2 else { return nil }
            let leading = part.hasPrefix(":")
            let trailing = part.hasSuffix(":")
            alignments.append(leading && trailing ? "center" : trailing ? "trailing" : "leading")
        }
        return alignments
    }

    private static func table(_ rows: [[String]], _ alignments: [String]) -> AssistantMarkdownBlock {
        let columns = rows.map(\.count).max() ?? 0
        let padded = rows.map { $0 + Array(repeating: "", count: columns - $0.count) }
        let widths = (0..<columns).map { column in
            min(28, max(3, Int((padded.map { displayLength($0[column]) }.max() ?? 3).rounded(.up))))
        }
        let aligned = (0..<columns).map { $0 < alignments.count ? alignments[$0] : "leading" }
        return AssistantMarkdownBlock(kind: "table", rows: padded, alignments: aligned, widths: widths)
    }

    /// A web link as it's written in a cell: its words, then its address.
    private static let webLink = try! NSRegularExpression(pattern: #"\[([^\]]+)\]\((https?://[^)\s]+)\)"#)

    /// Roughly how many characters a cell shows once its markup is drawn: without its marks, a
    /// link as its words and its host (as `inline` draws one), and a wide character (Chinese,
    /// Japanese, Korean) counted as nearly two.
    static func displayLength(_ text: String) -> Double {
        var shown = text
        // Most cells are plain words and figures, and a table being written is measured again at
        // every frame: only a cell with a link in it is searched for one, and only one with
        // marks has them taken out.
        if text.contains("](") {
            for match in webLink.matches(in: text, range: NSRange(text.startIndex..., in: text)).reversed() {
                guard let whole = Range(match.range, in: shown), let words = Range(match.range(at: 1), in: shown),
                      let address = Range(match.range(at: 2), in: shown) else { continue }
                let said = String(shown[words])
                let host = URL(string: String(shown[address]))?.host ?? ""
                let drawn = host.isEmpty || said.lowercased().contains(host.lowercased()) ? said : "\(said) (\(host))"
                shown.replaceSubrange(whole, with: drawn)
            }
        }
        if shown.contains("**") { shown = shown.replacingOccurrences(of: "**", with: "") }
        if shown.contains("`") { shown = shown.replacingOccurrences(of: "`", with: "") }
        return shown.reduce(0) { $0 + (($1.unicodeScalars.first?.value ?? 0) >= 0x2E80 ? 1.8 : 1) }
    }

    private static func isRule(_ trimmed: String) -> Bool {
        let compact = trimmed.replacingOccurrences(of: " ", with: "")
        guard compact.count >= 3, let first = compact.first, "-*_".contains(first) else { return false }
        return compact.allSatisfy { $0 == first }
    }

    private static func heading(_ trimmed: String) -> AssistantMarkdownBlock? {
        let hashes = trimmed.prefix { $0 == "#" }.count
        guard (1...6).contains(hashes) else { return nil }
        let rest = trimmed.dropFirst(hashes)
        guard rest.isEmpty || rest.first == " " || rest.first == "\t" else { return nil }
        var text = rest.trimmingCharacters(in: .whitespaces)
        // A closing run of hashes ("## Title ##") isn't part of the title.
        while text.hasSuffix("#") { text.removeLast() }
        return AssistantMarkdownBlock(kind: "heading", text: text.trimmingCharacters(in: .whitespaces), level: hashes)
    }

    private static func listItem(_ line: String) -> AssistantMarkdownBlock? {
        var spaces = 0
        var rest = Substring(line)
        while let first = rest.first, first == " " || first == "\t" {
            spaces += first == "\t" ? 4 : 1
            rest = rest.dropFirst()
        }
        let level = min(3, spaces / 2)
        if let first = rest.first, "-*+".contains(first), rest.dropFirst().first == " " {
            var text = rest.dropFirst(2).trimmingCharacters(in: .whitespaces)
            var marker = "•"
            if text.hasPrefix("[ ] ") { marker = "☐"; text = String(text.dropFirst(4)) }
            else if text.lowercased().hasPrefix("[x] ") { marker = "☑"; text = String(text.dropFirst(4)) }
            return AssistantMarkdownBlock(kind: "item", text: text, level: level, marker: marker)
        }
        let digits = rest.prefix { $0.isASCII && $0.isNumber }
        guard (1...3).contains(digits.count) else { return nil }
        let after = rest.dropFirst(digits.count)
        guard let close = after.first, close == "." || close == ")", after.dropFirst().first == " " else { return nil }
        return AssistantMarkdownBlock(kind: "item", text: after.dropFirst(2).trimmingCharacters(in: .whitespaces), level: level, marker: String(digits) + ".")
    }

    // MARK: Inline

    /// Bold, italic, strikethrough, code and links, with links kept only for web addresses. A
    /// link's host follows its text ("the bank's page (example.com)") unless the text already
    /// names it, so friendly words can't hide where a link goes. `showHosts: false` leaves that
    /// to the caller: a printed report writes the whole address out.
    static func inline(_ text: String, showHosts: Bool = true) -> AttributedString {
        guard text.contains(where: { "*_`[~\\<".contains($0) }) else { return AttributedString(text) }
        let options = AttributedString.MarkdownParsingOptions(allowsExtendedAttributes: false,
                                                              interpretedSyntax: .inlineOnlyPreservingWhitespace,
                                                              failurePolicy: .returnPartiallyParsedIfPossible)
        guard let value = try? AttributedString(markdown: text, options: options) else { return AttributedString(text) }
        guard value.runs.contains(where: { $0.link != nil }) else { return value }
        // Rebuilt run by run: a link that isn't a web address loses its link, and a web link is
        // followed by its host once its last run is written.
        var out = AttributedString()
        var current: URL?
        var shown = ""
        func finishLink() {
            if showHosts, let host = current?.host, !host.isEmpty, !shown.lowercased().contains(host.lowercased()) {
                out.append(AttributedString(" (\(host))"))
            }
            current = nil
            shown = ""
        }
        for run in value.runs {
            var piece = AttributedString(value[run.range])
            var web: URL?
            if let link = run.link, ["http", "https"].contains(link.scheme?.lowercased() ?? "") { web = link }
            if web == nil { piece.link = nil }
            if current != web { finishLink() }
            current = web
            if web != nil { shown += String(piece.characters) }
            out.append(piece)
        }
        finishLink()
        return out
    }

    // MARK: Printing

    /// The report as a self-contained HTML page for the print system. Every piece of text is
    /// escaped, so a reply can't add markup, scripts or remote images.
    static func html(title: String, meta: String, body: String) -> String {
        // An Arabic app prints right to left: quote bars and list indents move to the right.
        let rtl = AppLanguage.isRightToLeft
        let rtlStyle = rtl ? " blockquote { border-left: none; padding-left: 0; border-right: 2pt solid #999; padding-right: 8pt; }" : ""
        let direction = rtl ? " dir='rtl'" : ""
        let indentSide = rtl ? "margin-right" : "margin-left"
        var out = """
        <!doctype html><html\(direction)><head><meta charset="utf-8"><style>
        body { font-family: -apple-system, Helvetica, sans-serif; font-size: 11pt; color: #000; line-height: 1.35; }
        h1 { font-size: 19pt; margin: 0 0 4pt; } h2 { font-size: 14pt; margin: 14pt 0 4pt; }
        h3, h4, h5, h6 { font-size: 12pt; margin: 12pt 0 3pt; }
        p { margin: 4pt 0; } .meta { color: #444; font-size: 9pt; margin-bottom: 14pt; }
        .item { margin: 2pt 0; } .marker { display: inline-block; min-width: 14pt; color: #444; }
        table { border-collapse: collapse; margin: 6pt 0; font-size: 9.5pt; }
        thead { display: table-header-group; } tr { page-break-inside: avoid; }
        th, td { border: 0.5pt solid #999; padding: 3pt 6pt; vertical-align: top; }
        th { background: #eee; }
        pre { font-family: Menlo, monospace; font-size: 9pt; background: #f2f2f2; padding: 6pt; white-space: pre-wrap; }
        code { font-family: Menlo, monospace; font-size: 9.5pt; }
        blockquote { border-left: 2pt solid #999; margin: 6pt 0; padding-left: 8pt; color: #333; }
        hr { border: none; border-top: 0.5pt solid #999; margin: 10pt 0; }\(rtlStyle)
        </style></head><body>
        """
        out += "<h1>\(escape(title))</h1>"
        if !meta.isEmpty { out += "<p class=\"meta\">\(escape(meta))</p>" }
        for block in blocks(body) {
            switch block.kind {
            case "heading":
                let level = min(6, max(2, block.level + 1))
                out += "<h\(level)>\(inlineHTML(block.text))</h\(level)>"
            case "code": out += "<pre>\(escape(block.text))</pre>"
            case "rule": out += "<hr>"
            case "quote": out += "<blockquote>\(inlineHTML(block.text))</blockquote>"
            case "item":
                out += "<p class=\"item\" style=\"\(indentSide): \(block.level * 14)pt\"><span class=\"marker\">\(escape(block.marker))</span>\(inlineHTML(block.text))</p>"
            case "table":
                out += "<table><thead><tr>"
                for (column, cell) in (block.rows.first ?? []).enumerated() {
                    out += "<th style=\"text-align: \(cssAlignment(block, column))\">\(inlineHTML(cell))</th>"
                }
                out += "</tr></thead><tbody>"
                for row in block.rows.dropFirst() {
                    out += "<tr>"
                    for (column, cell) in row.enumerated() {
                        out += "<td style=\"text-align: \(cssAlignment(block, column))\">\(inlineHTML(cell))</td>"
                    }
                    out += "</tr>"
                }
                out += "</tbody></table>"
            default: out += "<p>\(inlineHTML(block.text))</p>"
            }
        }
        return out + "</body></html>"
    }

    private static func cssAlignment(_ block: AssistantMarkdownBlock, _ column: Int) -> String {
        let rtl = AppLanguage.isRightToLeft
        switch column < block.alignments.count ? block.alignments[column] : "leading" {
        case "center": return "center"
        case "trailing": return rtl ? "left" : "right"
        default: return rtl ? "right" : "left"
        }
    }

    /// Inline formatting as HTML; a link is written out as its text and address, as Android prints it.
    static func inlineHTML(_ text: String) -> String {
        let value = inline(text, showHosts: false)
        var out = ""
        for run in value.runs {
            var piece = escape(String(value[run.range].characters))
            if let intent = run.inlinePresentationIntent {
                if intent.contains(.code) { piece = "<code>\(piece)</code>" }
                if intent.contains(.stronglyEmphasized) { piece = "<strong>\(piece)</strong>" }
                if intent.contains(.emphasized) { piece = "<em>\(piece)</em>" }
                if intent.contains(.strikethrough) { piece = "<s>\(piece)</s>" }
            }
            if let link = run.link { piece += " (\(escape(link.absoluteString)))" }
            out += piece
        }
        return out.replacingOccurrences(of: "\n", with: "<br>")
    }

    static func escape(_ text: String) -> String {
        var out = ""
        out.reserveCapacity(text.count)
        for character in text {
            switch character {
            case "&": out += "&amp;"
            case "<": out += "&lt;"
            case ">": out += "&gt;"
            case "\"": out += "&quot;"
            case "'": out += "&#39;"
            default: out.append(character)
            }
        }
        return out
    }
}

// MARK: Views

/// A reply's blocks. A very long reply is paged so one message never draws thousands of views.
/// One that was written while the assistant was open showed whole as it came, and stays `whole`
/// once it's finished: whoever was reading it is where they were, not back on a first page.
struct AssistantMarkdownView: View {
    var blocks: [AssistantMarkdownBlock]
    var pageSize = 60
    var whole = false
    /// Where the page it's on, and the page of each of its tables, is kept (`AssistantCards`),
    /// by the reply's place in the conversation: kept in the view, they were lost when its row
    /// scrolled away, and the reply was on its first page again, another height, on coming back.
    var cards: AssistantCards
    var reply: Int

    var body: some View {
        let pageSize = whole ? max(1, blocks.count) : pageSize
        let pages = max(1, (blocks.count + pageSize - 1) / pageSize)
        let name = AssistantCards.replyPage(reply)
        // Asked only by a reply with pages to turn, so turning a page draws no other reply again.
        let current = pages > 1 ? min(max(0, cards.page(name)), pages - 1) : 0
        VStack(alignment: .leading, spacing: 10) {
            ForEach(Array(current * pageSize..<min(blocks.count, (current + 1) * pageSize)), id: \.self) { index in
                AssistantMarkdownBlockView(block: blocks[index], cards: cards, reply: reply, index: index)
            }
            if pages > 1 { AssistantPager(page: current, pages: pages) { cards.show(page: $0, of: name) } }
        }
    }
}

/// A report: the scroll view owns the page, so only the visible paragraphs and table pieces are drawn.
struct AssistantMarkdownDocument<Header: View>: View {
    var blocks: [AssistantMarkdownBlock]
    @ViewBuilder var header: Header

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                header.padding(.bottom, 12)
                ForEach(Array(blocks.indices), id: \.self) { index in
                    AssistantMarkdownBlockView(block: blocks[index], document: true)
                        .padding(.top, index == 0 || blocks[index].continued ? 0 : 10)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 12)
            .textSelection(.enabled)
        }
    }
}

struct AssistantMarkdownBlockView: View {
    var block: AssistantMarkdownBlock
    var document = false
    /// The last block of a reply still being written (`AssistantLiveReply`): a soft dot pulses
    /// after its last words.
    var writing = false
    /// How many of its last characters are still fading in, as they're shown (`AssistantReveal`).
    var fading: Double = 0
    /// For a table in a reply: where the page it's on is kept, and the reply's place in the
    /// conversation and the block's in the reply, which name it there. A report has none.
    var cards: AssistantCards? = nil
    var reply = 0
    var index = 0
    @ScaledMetric(relativeTo: .body) private var indent: CGFloat = 18

    var body: some View {
        content
            .overlay(alignment: .bottomLeading) {
                // A table, code or a rule has no last words to follow: the dot is just under
                // the block's start, in the room below it, so it never moves the reply.
                if writing && !dotAfterWords {
                    AssistantWritingDot().alignmentGuide(.bottom) { $0[.top] - 6 }
                }
            }
    }

    /// The dot is drawn after the block's last words (a text renderer, from iOS 18).
    private var dotAfterWords: Bool {
        guard #available(iOS 18.0, *) else { return false }
        return !["code", "rule", "table"].contains(block.kind)
    }

    /// The block's words, with the dot after the last of them while the reply is written.
    @ViewBuilder
    private func words(_ text: Text) -> some View {
        if #available(iOS 18.0, *), writing {
            AssistantWritingWords(text: text, fading: fading)
        } else {
            text
        }
    }

    @ViewBuilder
    private var content: some View {
        switch block.kind {
        case "heading":
            words(Text(block.inline))
                .font(block.level <= 1 ? .title3.bold() : block.level == 2 ? .headline : .subheadline.bold())
                .padding(.top, 4)
                .accessibilityAddTraits(.isHeader)
        case "code":
            // Code reads left to right in every language.
            ScrollView(.horizontal, showsIndicators: false) {
                Text(block.text).font(.footnote.monospaced()).padding(10).textSelection(.enabled)
            }
            .environment(\.layoutDirection, .leftToRight)
            .background(Color.insetBackground, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
        case "rule":
            Divider().padding(.vertical, 2)
        case "table":
            AssistantTableView(block: block, paged: !document, cards: cards,
                               name: cards == nil ? "" : AssistantCards.tablePage(reply, block: index))
        case "item":
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text(block.marker).monospacedDigit().foregroundStyle(Color.secondary).accessibilityHidden(block.marker == "•")
                words(Text(block.inline)).fixedSize(horizontal: false, vertical: true)
            }
            .padding(.leading, CGFloat(block.level) * indent)
        case "quote":
            HStack(alignment: .top, spacing: 10) {
                RoundedRectangle(cornerRadius: 1.5).fill(Color.secondary.opacity(0.4)).frame(width: 3)
                words(Text(block.inline)).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
            }
            .fixedSize(horizontal: false, vertical: true)
        default:
            words(Text(block.inline)).fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// The soft dot a reply being written ends with, as the desktop's: 6 points of the secondary
/// colour, pulsing between faint and clear once a second. Its brightness is read off the clock,
/// so it pulses on steadily whatever the words around it do, and nothing it does is animated
/// in a way that could carry the words with it. With Reduce Motion it's still.
struct AssistantWritingDot: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        TimelineView(.animation(minimumInterval: nil, paused: reduceMotion)) { context in
            Circle().fill(Color.secondary).frame(width: 6, height: 6).opacity(Self.level(context.date, still: reduceMotion))
        }
        .accessibilityHidden(true)
    }

    /// How clear the dot is at `date`: 0.25 to 0.9 and back over a second, easing at each end.
    static func level(_ date: Date, still: Bool) -> Double {
        guard !still else { return 0.6 }
        let phase = date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 1)
        return 0.575 - 0.325 * cos(2 * .pi * phase)
    }
}

/// A block's words with the writing dot after the last of them. Only the dot's brightness
/// changes with each frame: the words are the ones the block made.
@available(iOS 18.0, *)
private struct AssistantWritingWords: View {
    var text: Text
    var fading: Double
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.layoutDirection) private var layoutDirection

    var body: some View {
        TimelineView(.animation(minimumInterval: nil, paused: reduceMotion)) { context in
            text.textRenderer(AssistantWritingEnd(level: AssistantWritingDot.level(context.date, still: reduceMotion),
                                                  rightToLeft: layoutDirection == .rightToLeft, fading: fading))
        }
    }
}

/// Draws a block's words, the newest of them (`fading`) fainter the newer they are, and the
/// writing dot just after the last of them: on the last line, a few points past its end, about
/// halfway up its small letters. It's drawn, not laid out, so the words wrap exactly as they will
/// once the reply is finished and the dot is gone.
@available(iOS 18.0, *)
struct AssistantWritingEnd: TextRenderer {
    var level: Double
    var rightToLeft: Bool
    var fading: Double = 0

    // No `displayPadding`: the words are laid out that much wider with it, and would wrap
    // differently once the reply is finished.

    func draw(layout: Text.Layout, in context: inout GraphicsContext) {
        if fading > 0.05 {
            // Words written right to left don't stand along their line in the order they were
            // written, so their newest are found another way. Words all written left to right
            // are drawn as they always were.
            if layout.contains(where: { line in line.contains { $0.layoutDirection == .rightToLeft } }) {
                drawFadingByCharacter(layout, in: context)
            } else {
                drawFading(layout, in: context)
            }
        } else {
            for line in layout { context.draw(line) }
        }
        guard let line = layout.last else { return }
        let bounds = line.typographicBounds
        let size: CGFloat = 6, gap: CGFloat = 5
        let x = rightToLeft ? bounds.rect.minX - gap - size : bounds.rect.maxX + gap
        let baseline = bounds.rect.maxY - bounds.descent
        let y = baseline - bounds.ascent * 0.28 - size / 2
        var dot = context
        dot.opacity = level
        dot.fill(Path(ellipseIn: CGRect(x: x, y: y, width: size, height: size)), with: .color(.secondary))
    }

    /// The words with the last `fading` glyphs ramping from clear to faint toward the newest. Runs
    /// before them are drawn whole; only those glyphs are drawn one by one.
    private func drawFading(_ layout: Text.Layout, in context: GraphicsContext) {
        let total = layout.reduce(0) { sum, line in line.reduce(sum) { $0 + $1.count } }
        let from = total - Int(fading.rounded(.up))
        var index = 0
        for line in layout {
            for run in line {
                if index + run.count <= from {
                    context.draw(run)
                } else {
                    for glyph in run.indices {
                        let back = Double(total - 1 - (index + glyph - run.startIndex))
                        var faint = context
                        faint.opacity = min(1, (back + 1) / (fading + 1))
                        faint.draw(run[glyph])
                    }
                }
                index += run.count
            }
        }
    }

    /// The same, where some of the words are written right to left. A line of those gives its
    /// glyphs as they stand along it, and the newest of a line of Arabic stand first, at its
    /// left end: counted from the end of the line, the fade fell on the line's oldest words. So
    /// how new a glyph is comes from what is certain whichever way the words run: every glyph
    /// on a later line is newer, and on its own line those are newer whose character comes later
    /// in the text (`AssistantPacing.newer`).
    private func drawFadingByCharacter(_ layout: Text.Layout, in context: GraphicsContext) {
        let fadingGlyphs = Int(fading.rounded(.up))
        let counts = layout.map { line in line.reduce(0) { $0 + $1.count } }
        // The glyphs on the lines under the one being drawn.
        var below = counts.reduce(0, +)
        for (number, line) in layout.enumerated() {
            below -= counts[number]
            // Only the last line, or the last two, has a glyph still fading.
            guard below < fadingGlyphs else {
                context.draw(line)
                continue
            }
            // Where in the text the character of each of the line's glyphs is, in order.
            var written: [Text.Layout.CharacterIndex] = []
            for run in line { written.append(contentsOf: run.characterIndices) }
            written.sort()
            for run in line {
                let characters = run.characterIndices
                // A run whose newest glyph has finished fading is drawn whole.
                guard characters.count == run.count, let newest = characters.max(),
                      below + AssistantPacing.newer(than: newest, in: written) < fadingGlyphs else {
                    context.draw(run)
                    continue
                }
                for glyph in run.indices {
                    let back = Double(below + AssistantPacing.newer(than: characters[glyph - run.startIndex], in: written))
                    var faint = context
                    faint.opacity = min(1, (back + 1) / (fading + 1))
                    faint.draw(run[glyph])
                }
            }
        }
    }
}

/// A table with its columns lined up; it scrolls sideways when wider than the screen.
private struct AssistantTableView: View {
    var block: AssistantMarkdownBlock
    var paged: Bool
    /// Where the page it's on is kept (`AssistantCards`), under `name`: a table of a reply in
    /// the conversation, which lost a page kept here when its row scrolled away. A table with
    /// nowhere to keep it (a report's, which has no pages) keeps its own.
    var cards: AssistantCards? = nil
    var name = ""
    @ScaledMetric(relativeTo: .footnote) private var unit: CGFloat = 7.6
    @State private var page = 0

    var body: some View {
        let header = block.rows.first ?? []
        let rows = Array(block.rows.dropFirst())
        let size = AssistantMarkdown.chatTablePage
        let pages = paged ? max(1, (rows.count + size - 1) / size) : 1
        // Asked only by a table with pages to turn, so turning a page draws no other table again.
        let current = pages > 1 ? min(max(0, cards?.page(name) ?? page), pages - 1) : 0
        let shown = paged ? Array(rows[min(rows.count, current * size)..<min(rows.count, (current + 1) * size)]) : rows
        // Each column's width is worked out once for the table, not again for every cell in it.
        let widths = (0..<max(block.widths.count, header.count)).map { width($0) }
        VStack(alignment: .leading, spacing: 6) {
            ScrollView(.horizontal, showsIndicators: false) {
                VStack(alignment: .leading, spacing: 0) {
                    if !block.continued {
                        AssistantTableRow(cells: header, heading: true, widths: widths, alignments: block.alignments)
                        Divider()
                    }
                    ForEach(Array(shown.indices), id: \.self) { index in
                        AssistantTableRow(cells: shown[index], heading: false, widths: widths, alignments: block.alignments)
                        if index < shown.count - 1 { Divider().opacity(0.6) }
                    }
                }
                .background(Color.cardBackground.opacity(0.5))
                .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
            }
            if pages > 1 {
                AssistantPager(page: current, pages: pages) { turned in
                    if let cards { cards.show(page: turned, of: name) } else { page = turned }
                }
            }
        }
    }

    /// A column's width, from its widest cell in characters. A heading is drawn heavier than the
    /// cells under it: where it's the widest, it gets the room its weight takes rather than
    /// breaking a word ("As-signed").
    private func width(_ column: Int) -> CGFloat {
        let characters = column < block.widths.count ? block.widths[column] : 12
        let heading = block.rows.first.map { column < $0.count ? AssistantMarkdown.displayLength($0[column]) : 0 } ?? 0
        let heavier = !block.continued && heading >= Double(characters) - 0.5 ? 1.12 : 1
        return max(44, CGFloat(characters) * unit * heavier)
    }
}

/// One row of a table. It's told apart by what it shows: while a table is being written, the
/// rows above the one being written are the same at every frame, and aren't read and laid out
/// again with it.
private struct AssistantTableRow: View, Equatable {
    var cells: [String]
    var heading: Bool
    /// Each column's width in points, and how each lines up ("leading", "center" or "trailing").
    var widths: [CGFloat]
    var alignments: [String]

    nonisolated static func == (a: AssistantTableRow, b: AssistantTableRow) -> Bool {
        a.cells == b.cells && a.heading == b.heading && a.widths == b.widths && a.alignments == b.alignments
    }

    var body: some View {
        HStack(alignment: .top, spacing: 0) {
            ForEach(Array(cells.indices), id: \.self) { column in
                Text(AssistantMarkdown.inline(cells[column]))
                    .font(heading ? .footnote.weight(.semibold) : .footnote)
                    .monospacedDigit()
                    .multilineTextAlignment(textAlignment(column))
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(width: column < widths.count ? widths[column] : 44, alignment: alignment(column))
                    .padding(.horizontal, 6)
                    .padding(.vertical, 6)
            }
        }
        .background(heading ? Color.insetBackground : Color.clear)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(heading ? .isHeader : [])
    }

    private func alignment(_ column: Int) -> Alignment {
        switch column < alignments.count ? alignments[column] : "leading" {
        case "center": return .center
        case "trailing": return .trailing
        default: return .leading
        }
    }

    private func textAlignment(_ column: Int) -> TextAlignment {
        switch column < alignments.count ? alignments[column] : "leading" {
        case "center": return .center
        case "trailing": return .trailing
        default: return .leading
        }
    }
}

/// Previous · 2 / 5 · Next, for long tables, replies and proposal rows.
struct AssistantPager: View {
    var page: Int
    var pages: Int
    var previous = String(localized: "Previous")
    var next = String(localized: "Next")
    var select: (Int) -> Void

    var body: some View {
        HStack {
            Button(previous) { select(page - 1) }.disabled(page <= 0)
            Spacer()
            Text("\(page + 1) / \(pages)").font(.footnote).monospacedDigit().foregroundStyle(Color.secondary)
                .accessibilityLabel("Page \(page + 1) of \(pages)")
            Spacer()
            Button(next) { select(page + 1) }.disabled(page + 1 >= pages)
        }
        .font(.subheadline)
        .buttonStyle(.borderless)
    }
}
