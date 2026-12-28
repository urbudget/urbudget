import SwiftUI

/// One thing the budget asks of the person, a row of the card under Unassigned.
struct BudgetNeed: Identifiable, Equatable {
    enum Kind: Equatable {
        /// Overspent categories, and what covers them all.
        case overspent(count: Int, amount: Int64)
        /// Spending with no category yet, through `day`.
        case categorize(count: Int, amount: Int64, day: String)
        /// A later month with more assigned than there is for it.
        case short(month: String, amount: Int64)
        /// Cash runs short before a certificate matures, in the engine's words for it.
        case cash(String)
    }

    var kind: Kind

    var id: String {
        switch kind {
        case .overspent: return "overspent"
        case .categorize: return "categorize"
        case .short(let month, _): return "short:\(month)"
        case .cash: return "cash"
        }
    }

    /// The most later months that have a row each.
    static let shortMonths = 3

    /// What the budget asks for, in the order it matters. What waits in an import's own
    /// "Uncategorized" is overspent there too, and is said once, by the row that asks for a category.
    static func list(_ model: BudgetModel, showHidden: Bool, cash warning: String? = nil) -> [BudgetNeed] {
        var needs: [BudgetNeed] = []
        let over = model.groups.filter { showHidden || $0.name != HiddenGroup }.flatMap(\.rows)
            .filter { $0.inView("overspent") && !SubcategoryIndex.placeholder(id: $0.id, name: $0.name) }
        if !over.isEmpty { needs.append(BudgetNeed(kind: .overspent(count: over.count, amount: -over.reduce(0) { $0 + $1.available }))) }
        if let waiting = model.needsCategory, waiting.total > 0 {
            needs.append(BudgetNeed(kind: .categorize(count: waiting.total, amount: waiting.amount, day: waiting.day)))
        }
        needs += model.shortfalls.prefix(shortMonths).map { BudgetNeed(kind: .short(month: $0.month, amount: $0.amount)) }
        if let warning { needs.append(BudgetNeed(kind: .cash(warning))) }
        return needs
    }

    /// The tips that say again what these rows, or the line about later months in Unassigned, say.
    static func covers(_ needs: [BudgetNeed], later: Bool) -> [String] {
        var tips: [String] = []
        for need in needs {
            switch need.kind {
            case .overspent: tips += ["overspent", "overspendCarried", "cardOverspent"]
            case .categorize: tips.append("toCategorize")
            case .short, .cash: break
            }
        }
        return later ? tips + ["ahead"] : tips
    }

    var symbol: String {
        switch kind {
        case .overspent: return "exclamationmark"
        case .categorize: return "tag.fill"
        case .short: return "calendar"
        case .cash: return "exclamationmark.triangle.fill"
        }
    }

    var tint: Color {
        switch kind {
        case .overspent, .short: return .urNegative
        case .categorize, .cash: return .urWarning
        }
    }

    func title(_ currency: String) -> String {
        switch kind {
        case .overspent(let count, _): return String(localized: "\(count) overspent categories", locale: .app)
        case .categorize(let count, _, _): return String(localized: "\(count) transactions need a category", locale: .app)
        case .short(let month, let amount): return String(localized: "\(Dates.monthLabel(month)) is short by \(money(amount, currency))")
        case .cash(let warning): return warning
        }
    }

    func detail(_ currency: String) -> String? {
        switch kind {
        case .overspent(_, let amount): return String(localized: "\(money(amount, currency)) to cover")
        case .categorize(let count, let amount, _):
            return count == 1 ? String(localized: "\(money(amount, currency)) counts as overspending until it has one.")
                : String(localized: "\(money(amount, currency)) counts as overspending until they have one.")
        case .short: return String(localized: "Move money back from a future month.")
        case .cash: return nil
        }
    }
}

/// What needs the person, under Unassigned: one quiet card with a row for each thing, where a
/// notice for each pushed the categories off the screen. A row leads to where it's put right.
struct NeedsYouCard: View {
    var needs: [BudgetNeed]
    var currency: String
    var open: (BudgetNeed) -> Void
    /// Asks the assistant to cover what's overspent, from that row.
    var fix: () -> Void

    var body: some View {
        VStack(spacing: 0) {
            ForEach(needs) { need in
                VStack(spacing: 0) {
                    // The line starts at the words, as a list's does.
                    if need.id != needs.first?.id { Hairline().padding(.leading, 60) }
                    NeedRow(need: need, currency: currency, open: { open(need) }, fix: need.id == "overspent" ? fix : nil)
                }
                .transition(.opacity)
            }
        }
        .background(Color.cardBackground, in: RoundedRectangle(cornerRadius: 18, style: .continuous))
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Needs you")
    }
}

private struct NeedRow: View {
    var need: BudgetNeed
    var currency: String
    var open: () -> Void
    var fix: (() -> Void)?

    var body: some View {
        HStack(spacing: 0) {
            Button(action: open) {
                HStack(spacing: 12) {
                    PlanningRowIcon(symbol: need.symbol, tint: need.tint)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(amounts: need.title(currency)).font(.subheadline.weight(.semibold)).foregroundStyle(Color.primary)
                        if let detail = need.detail(currency) {
                            Text(amounts: detail).font(.footnote).foregroundStyle(Color.secondary)
                        }
                    }
                    .multilineTextAlignment(.leading)
                    .fixedSize(horizontal: false, vertical: true)
                    .contentTransition(.numericText())
                    Spacer(minLength: 0)
                    if fix == nil { chevron }
                }
                .padding(.leading, 14)
                .padding(.trailing, fix == nil ? 14 : 4)
                .padding(.vertical, 9)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            if let fix {
                Button(action: fix) {
                    Image(systemName: "sparkles").font(.body).foregroundStyle(Color.urAccent)
                        .frame(width: 44, height: 44).contentShape(Rectangle())
                }
                .buttonStyle(.borderless)
                .accessibilityLabel("Fix with the assistant")
                // The row's own chevron stays at the card's edge, in line with the others'.
                Button(action: open) { chevron.padding(.leading, 4).padding(.trailing, 14).frame(minHeight: 44).contentShape(Rectangle()) }
                    .buttonStyle(.plain)
                    .accessibilityHidden(true)
            }
        }
    }

    private var chevron: some View {
        Image(systemName: "chevron.forward").font(.footnote.weight(.semibold)).foregroundStyle(Color.urTertiary).accessibilityHidden(true)
    }
}
