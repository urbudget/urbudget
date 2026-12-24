import SwiftUI

/// What a budget row is made of (`BudgetRowLayout`).
enum BudgetCell { case name, note, bar, assigned, available }

private struct BudgetCellKey: LayoutValueKey { static let defaultValue = BudgetCell.name }

extension String {
    /// A name of one word, which shrinks a little to keep to its line rather than break inside the
    /// word. Scripts written without spaces (Thai, Chinese, Japanese) wrap anywhere, as they should.
    var isOneShortWord: Bool { count <= 16 && unicodeScalars.allSatisfy { !$0.properties.isWhitespace && $0.value < 0x0E00 } }
}

extension View {
    func budgetCell(_ cell: BudgetCell) -> some View { layoutValue(key: BudgetCellKey.self, value: cell) }
}

/// A budget row: the name, Assigned and Available in the list's columns, with the note and the
/// target's bar under the name. Where the name's column is narrow (a phone), the note runs the
/// row's whole width beneath the figures instead of wrapping onto line after line beside them;
/// where there's room (an iPad, an unfolded screen) it stays in the name's column.
struct BudgetRowLayout: Layout {
    /// The figures' columns. Each cell takes its own column's width.
    var assigned: CGFloat
    var available: CGFloat

    static let gap: CGFloat = 6
    /// The least a name is given: a row with less room is stacked (`ViewThatFits` asks for this).
    static let leastName: CGFloat = 84
    /// A name's column this wide holds the notes too.
    static let roomForNotes: CGFloat = 220

    struct Arrangement { var size = CGSize.zero; var frames: [CGRect] = [] }
    /// The last arrangement: placing the row asks for the one just measured.
    typealias Cache = Arrangement?

    func makeCache(subviews: Subviews) -> Cache { nil }
    func updateCache(_ cache: inout Cache, subviews: Subviews) { cache = nil }

    static func leastWidth(_ assigned: CGFloat, _ available: CGFloat) -> CGFloat { leastName + assigned + available + 2 * gap }
    private var leastWidth: CGFloat { Self.leastWidth(assigned, available) }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout Cache) -> CGSize {
        let asked = proposal.width ?? leastWidth
        let found = arrangement(asked.isFinite ? max(asked, leastWidth) : leastWidth, subviews)
        cache = found
        return found.size
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout Cache) {
        let found: Arrangement
        if let kept = cache, kept.size.width == bounds.width, kept.frames.count == subviews.count { found = kept }
        else { found = arrangement(bounds.width, subviews); cache = found }
        for (subview, frame) in zip(subviews, found.frames) {
            subview.place(at: CGPoint(x: bounds.minX + frame.minX, y: bounds.minY + frame.minY), proposal: ProposedViewSize(width: frame.width, height: frame.height))
        }
    }

    private func arrangement(_ width: CGFloat, _ subviews: Subviews) -> Arrangement {
        let cells = subviews.map { $0[BudgetCellKey.self] }
        let nameWidth = width - assigned - available - 2 * Self.gap
        let beneath = cells.contains(.note) && nameWidth < Self.roomForNotes
        let widths = cells.map { cell -> CGFloat in
            switch cell {
            case .name, .bar: nameWidth
            case .note: beneath ? width : nameWidth
            case .assigned: assigned
            case .available: available
            }
        }
        let heights = zip(subviews, widths).map { $0.sizeThatFits(ProposedViewSize(width: $1, height: nil)).height }
        func height(_ cell: BudgetCell) -> CGFloat? { cells.firstIndex(of: cell).map { heights[$0] } }
        let name = height(.name) ?? 0, figures = max(height(.assigned) ?? 0, height(.available) ?? 0)
        let under = (height(.note).map { $0 + 3 } ?? 0) + (height(.bar).map { $0 + 6 } ?? 0)
        // The figures are centred on the name and all under it, or on the name alone.
        let line = beneath ? max(name, figures) : max(name + under, figures)
        let nameTop = beneath ? (line - name) / 2 : (line - name - under) / 2
        // Beneath, the note clears a figure's own padding: it starts where the line ends, or 3 under a name of two lines.
        let noteTop = beneath ? max(line - 1, nameTop + name + 3) : nameTop + name + 3
        let barTop = (height(.note).map { noteTop + $0 } ?? nameTop + name) + 6
        let total = beneath ? noteTop + (height(.note) ?? 0) + (height(.bar).map { $0 + 6 } ?? 0) : line
        let frames = cells.indices.map { i -> CGRect in
            let top: CGFloat, left: CGFloat
            switch cells[i] {
            case .name: (left, top) = (0, nameTop)
            case .note: (left, top) = (0, noteTop)
            case .bar: (left, top) = (0, barTop)
            case .assigned: (left, top) = (nameWidth + Self.gap, (line - heights[i]) / 2)
            case .available: (left, top) = (width - available, (line - heights[i]) / 2)
            }
            return CGRect(x: left, y: top, width: widths[i], height: heights[i])
        }
        return Arrangement(size: CGSize(width: width, height: total), frames: frames)
    }
}
