import SwiftUI

/// One thing a bank row can do: "review" (still to decide), "new", "skip", or "match:<candidate>".
struct BankReviewOption: Identifiable, Hashable, Sendable {
    var id: String
    var label: String
    /// A line under the label: which scheduled occurrence "schedule" enters.
    var detail: String? = nil
}

/// A bank row as its review shows it, built off the main thread from the engine's preview; the
/// source JSON stays read-only. A `locked` row is already imported and has nothing to decide.
/// "review" is a decision still to make: the import waits until no row has it.
struct BankReviewRow: Identifiable, Sendable {
    var id: String
    var source: JSON
    var options: [BankReviewOption]
    var initial: String
    var manualImportId: String
    var previouslyMatched: Set<String>
    var locked = false
    var date = ""
    var payee = ""
    var bankText: String?
    var memo = ""
    var amount: Int64 = 0
    var amountText = ""
    var duplicate = false
    var possibleDuplicate = false
    var idless = false
    var detail = ""
    /// The transaction in another account it's offered as the other side of, when there is one.
    var transfer: String?
    /// The bank text backs that transfer up, so it's chosen; otherwise it's only suggested.
    var transferSure = false
    /// Money in that may be a refund of a purchase: what it's of ("Refund of Shop · 23.99 on 7 Oct 2026 · Shopping").
    var refund: String?
    /// On a planned loan's own account, the installment a lender's charge is the statement for, and the estimate it replaces.
    var statement: String?
    /// Why the engine suggests what it does (`bank_import::reason`), and the suggestion itself.
    var reason = ""
    var suggested = ""

    /// The row's decision, given the choices made so far. An account chosen for it that it can
    /// no longer be a transfer with is forgotten.
    func decision(_ chosen: String?) -> String {
        if locked { return "skip" }
        if let chosen, chosen.hasPrefix("transfer:") || chosen == "schedule", !options.contains(where: { $0.id == chosen }) { return initial }
        return chosen ?? initial
    }
}

/// The review's figures: rows already imported, rows a payee rule renamed, and what a note should say.
struct BankReviewSummary: Equatable, Sendable {
    var rows: Int
    var duplicates: Int
    var renamed: Int
    var idless: Bool
    var allIn: Bool
    var transfers = false
    var refunds = 0
}

/// The bank review the desktop's BankImport.tsx and Android's EditorPreparation.kt build: each
/// row's choices and default, and the choices `bankApply` and `simplefin_import` take.
enum BankReview {
    /// Desktop's defaultChoice: the engine's suggestion for the row (`suggestedAction`, B03), a
    /// match only to a candidate the row still has. A row without one (an older engine's) is never
    /// matched on its amount alone: with candidates, the user chooses.
    static func defaultChoice(duplicate: Bool, possibleDuplicate: Bool, candidates: [String],
                              suggestedAction: String = "", suggestedMatch: String = "") -> String {
        switch suggestedAction {
        case "skip", "new", "review": return suggestedAction
        case "match": return candidates.contains(suggestedMatch) ? "match:\(suggestedMatch)" : "review"
        default:
            if duplicate { return "skip" }
            return possibleDuplicate || !candidates.isEmpty ? "review" : "new"
        }
    }

    /// Why a row waits for a choice, under its chooser (`bank_import::reason`).
    static func waiting(_ reason: String, possibleDuplicate: Bool) -> String {
        if possibleDuplicate { return String(localized: "May already be imported: compare the memo and amount, then choose") }
        switch reason {
        case "noMerchantEvidence": return String(localized: "Same amount, another payee: choose the matching transaction, or add it as new")
        case "dateGap": return String(localized: "Same amount, days apart: choose the matching transaction, or add it as new")
        case "ambiguous": return String(localized: "Several transactions could be this one: choose one, or add it as new")
        case "sharedCandidate": return String(localized: "Another row may be the same transaction: choose for each")
        case "previouslyMatched": return String(localized: "Already matched to another bank row: choose it again, or add it as new")
        case "nearAmount": return String(localized: "The amounts differ a little: choose the matching transaction, or add it as new")
        case "structural": return String(localized: "Matching would make the transaction a transfer: choose, or add it as new")
        default: return String(localized: "Choose the matching transaction, or add it as new")
        }
    }

    /// What backs a suggested match, or nil.
    static func because(_ reason: String) -> String? {
        switch reason {
        case "sameMerchant": return String(localized: "Suggested: same payee")
        case "payeeRule": return String(localized: "Suggested: your payee rule")
        case "scheduled": return String(localized: "Suggested: scheduled transaction")
        case "sameTransfer": return String(localized: "Suggested: same transfer")
        default: return nil
        }
    }

    /// How many rows a review imports or matches, and how many still need a choice.
    static func counts(_ rows: [BankReviewRow], _ chosen: [Int: String]) -> (importing: Int, undecided: Int) {
        var importing = 0
        var undecided = 0
        for (index, row) in rows.enumerated() {
            switch row.decision(chosen[index]) {
            case "skip": break
            case "review": undecided += 1
            default: importing += 1
            }
        }
        return (importing, undecided)
    }

    static func summarize(_ rows: [BankReviewRow]) -> BankReviewSummary {
        BankReviewSummary(rows: rows.count, duplicates: rows.count(where: \.duplicate),
                          renamed: rows.count { !$0.duplicate && $0.bankText != nil },
                          idless: rows.contains { $0.possibleDuplicate || $0.idless && $0.duplicate },
                          allIn: rows.count >= 3 && rows.allSatisfy { $0.amount > 0 },
                          transfers: rows.contains { $0.transfer != nil }, refunds: rows.count { $0.refund != nil })
    }

    /// "12 rows · 3 already imported · 2 renamed by your payee rules".
    static func countsText(_ summary: BankReviewSummary) -> String {
        var parts = [String(localized: "\(summary.rows) rows", locale: .app)]
        if summary.duplicates > 0 { parts.append(String(localized: "\(summary.duplicates) already imported", locale: .app)) }
        if summary.renamed > 0 { parts.append(String(localized: "\(summary.renamed) renamed by your payee rules", locale: .app)) }
        if summary.refunds > 0 { parts.append(String(localized: "\(summary.refunds) refunds", locale: .app)) }
        return ImportsText.line(parts)
    }

    /// Under every review's rows.
    static let matchingNote = String(localized: "Matching keeps your category and memo and marks the transaction cleared. Imported transactions wait for your approval.")

    private static let alreadyImported = [BankReviewOption(id: "skip", label: String(localized: "Already imported — skip")),
                                          BankReviewOption(id: "new", label: String(localized: "Add as a separate transaction"))]

    /// One candidate pool's choices, built once and shared by every row that uses the pool.
    private struct Pool {
        var choose: [BankReviewOption]
        var possible: [BankReviewOption]
        var candidates: [String]
        var previouslyMatched: Set<String>
        var transfer: String?
        var transferSure: Bool
    }

    /// The accounts a row dated `date` can be added as a transfer with: those whose history reaches
    /// back to that day, a transaction on it or before. One with no transactions, or whose first is
    /// later, has that money in its opening balance already, and a transfer would take it out twice.
    static func offered(_ others: [(id: String, name: String, since: String?)], on date: String) -> [(id: String, name: String, since: String?)] {
        others.filter { account in
            guard let since = account.since else { return false }
            return date.isEmpty || since <= date
        }
    }

    /// Review rows for the engine's items. Candidates come as a shared pool (`candidateSets`), or
    /// on each row; neither is expanded once per row. `others` are accounts a row can be added as
    /// a transfer with, for rows that say money moved without saying where from (a broker's
    /// deposits), each offered only from its first transaction's date (`offered`); `plain` is what
    /// adding such a row with no other account is called.
    static func prepare(rows: [JSON], budget: JSON, allowIdlessDuplicate: Bool, candidateSets: [JSON]? = nil,
                        others: [(id: String, name: String, since: String?)] = [], plain: String? = nil) throws -> [BankReviewRow] {
        let currency = budget.text("currency").isEmpty ? "SAR" : budget.text("currency")
        var transactions: [String: JSON] = [:]
        for transaction in budget.rows("transactions") { transactions[transaction.text("id")] = transaction }
        var accountNames: [String: String] = [:]
        for account in budget.rows("accounts") { accountNames[account.text("id")] = account.text("name") }
        var categoryNames: [String: String] = [:]
        for category in budget.rows("categories") { categoryNames[category.text("id")] = category.text("name") }
        // Each subcategory's parent and name, for a refund that takes one.
        var subcategoryNames: [String: (category: String, name: String)] = [:]
        for child in budget.rows("subcategories") { subcategoryNames[child.text("id")] = (child.text("categoryId"), child.text("name")) }
        var pools: [Int: Pool] = [:]

        func pool(_ source: JSON) -> Pool {
            var details: [String: JSON] = [:]
            for detail in source.rows("candidateDetails") { details[detail.text("id")] = detail }
            let previouslyMatched = Set(source["previouslyMatchedCandidates"].array.map(\.string))
            let candidates = source["candidates"].array.map(\.string)
            let transfers = Set(source["transferCandidates"].array.map(\.string))
            let transfer = source["transferCandidates"].array.first?.string
            let matches = candidates.map { id -> BankReviewOption in
                let detail = details[id]
                let transactionId = detail?.text("transactionId") ?? ""
                let saved = transactions[transactionId.isEmpty ? id : transactionId]
                let other = transfers.contains(id) ? saved.flatMap { accountNames[$0.text("accountId")] } : nil
                return BankReviewOption(id: "match:\(id)", label: matchLabel(id, saved, detail, previouslyMatched.contains(id), other: other))
            }
            let add = BankReviewOption(id: "new", label: String(localized: "Add as a new transaction"))
            let skip = BankReviewOption(id: "skip", label: String(localized: "Skip"))
            return Pool(
                choose: [.init(id: "review", label: String(localized: "Choose a match or add it")), add, skip] + matches,
                possible: [.init(id: "review", label: String(localized: "May already be imported — choose")), add, skip] + matches,
                candidates: candidates, previouslyMatched: previouslyMatched, transfer: transfer, transferSure: source.flag("transferSure"))
        }

        let noPayee = String(localized: "No payee")
        var prepared: [BankReviewRow] = []
        prepared.reserveCapacity(rows.count)
        for (index, row) in rows.enumerated() {
            if index % 128 == 0 { try Task.checkCancellation() }
            let set: Pool
            if row.has("candidateSet") {
                let setIndex = Int(row.long("candidateSet"))
                if let cached = pools[setIndex] {
                    set = cached
                } else {
                    guard let sets = candidateSets, sets.indices.contains(setIndex) else {
                        throw AppError(String(localized: "Bank match details are missing. Preview again."))
                    }
                    set = pool(sets[setIndex])
                    pools[setIndex] = set
                }
            } else {
                set = pool(row)
            }
            let duplicate = row.flag("duplicate")
            let possible = row.flag("possibleDuplicate")
            let idless = row.flag("idless")
            // An already-imported row can only be added again when it has no bank ID and that's allowed.
            let separate = duplicate && allowIdlessDuplicate && idless
            let listed = separate ? alreadyImported : duplicate ? [] : possible ? set.possible : set.choose
            let target = row.text("transferAccountId")
            let amount = row.long("amount")
            var options = listed
            if !duplicate && (plain != nil || !others.isEmpty) {
                // After adding it plainly, each account it could be a transfer with; a row that
                // already names its other account is only added as that transfer.
                options = []
                for option in listed {
                    if option.id != "new" {
                        options.append(option)
                    } else if !target.isEmpty {
                        options.append(BankReviewOption(id: "new", label: String(localized: "Add as a transfer")))
                    } else {
                        options.append(BankReviewOption(id: "new", label: plain ?? option.label))
                        for account in offered(others, on: row.text("date")) {
                            let name = account.name
                            options.append(BankReviewOption(
                                id: "transfer:\(account.id)",
                                label: amount > 0 ? String(localized: "Add as a transfer from \(name)") : String(localized: "Add as a transfer to \(name)")))
                        }
                    }
                }
            }
            // A schedule's occurrence not entered yet: the person says whether this is it, after adding it plainly.
            if !duplicate && row["scheduleLink"].isObject, let at = options.firstIndex(where: { $0.id == "new" }) {
                let link = BankStatementText.scheduleLink(row["scheduleLink"])
                options.insert(BankReviewOption(id: "schedule", label: link.label, detail: link.detail), at: at + 1)
            }
            let bankPayee = row.text("payee")
            let renamed = row.text("rename")
            let rename: String? = !renamed.trimmingCharacters(in: .whitespaces).isEmpty && renamed != bankPayee ? renamed : nil
            let other = accountNames[target] ?? target
            let shownPayee = target.isEmpty ? (rename ?? bankPayee) : String(localized: "Transfer: \(other)")
            let date = Money.date(row.text("date"))
            let memo = row.text("memo")
            prepared.append(BankReviewRow(
                id: "\(index):\(row.text("id"))", source: small(row), options: options,
                initial: defaultChoice(duplicate: duplicate, possibleDuplicate: possible, candidates: set.candidates,
                                       suggestedAction: row.text("suggestedAction"), suggestedMatch: row.text("suggestedMatchId")),
                manualImportId: "bank:manual:\(UUID().uuidString.lowercased())", previouslyMatched: set.previouslyMatched,
                locked: duplicate && !separate, date: date,
                payee: shownPayee.trimmingCharacters(in: .whitespaces).isEmpty ? noPayee : shownPayee,
                bankText: rename == nil ? nil : bankPayee, memo: memo, amount: amount,
                amountText: Money.format(amount, currency: currency), duplicate: duplicate, possibleDuplicate: possible, idless: idless,
                detail: ImportsText.line([date, memo].filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }),
                transfer: duplicate ? nil : set.transfer, transferSure: set.transferSure,
                refund: duplicate || !row["refundOf"].isObject ? nil : BankStatementText.refund(row["refundOf"], categories: categoryNames, currency: currency,
                                                                                               subcategories: subcategoryNames),
                statement: duplicate || !row["statementCharge"].isObject ? nil : BankStatementText.statementCharge(row["statementCharge"], currency: currency),
                reason: row.text("matchReason"), suggested: row.text("suggestedAction")))
        }
        return prepared
    }

    /// "Match: 3 Oct 2026 · Shop · Split 2 · memo · Previously imported", as the desktop labels a match;
    /// "Transfer from Savings: 2 Oct 2026 · TO EVERYDAY" for the other side of money moved from `other`.
    private static func matchLabel(_ id: String, _ saved: JSON?, _ detail: JSON?, _ previously: Bool, other: String? = nil) -> String {
        let previous = String(localized: "Previously imported")
        guard let saved else {
            let about = ImportsText.line(previously ? [id, previous] : [id])
            return String(localized: "Match: \(about)")
        }
        let splits = saved.rows("splits")
        let splitIndex = detail.map { Int($0.long("splitIndex")) }
        let part = splitIndex.flatMap { splits.indices.contains($0) ? splits[$0] : nil }
        let partMemo = part?.text("memo") ?? ""
        let memo = partMemo.trimmingCharacters(in: .whitespaces).isEmpty ? saved.text("memo") : partMemo
        let payee = saved.text("payee")
        var parts = [Money.date(saved.text("date")), payee.trimmingCharacters(in: .whitespaces).isEmpty ? String(localized: "Transfer") : payee]
        if let splitIndex {
            let number = splitIndex + 1
            parts.append(String(localized: "Split \(number)", locale: .app))
        }
        if !memo.trimmingCharacters(in: .whitespaces).isEmpty { parts.append(memo) }
        if previously { parts.append(previous) }
        let about = ImportsText.line(parts)
        guard let other else { return String(localized: "Match: \(about)") }
        // Money out of the other account is money into this one, and the other way round.
        return saved.long("amount") < 0 ? String(localized: "Transfer from \(other): \(about)") : String(localized: "Transfer to \(other): \(about)")
    }

    /// Matching revalidates against the current ledger; only the selected prior match is needed.
    private static func small(_ source: JSON) -> JSON {
        var row = source
        for key in ["candidateSet", "candidates", "candidateDetails", "previouslyMatchedCandidates", "transferCandidates", "transferSure"] { row.remove(key) }
        return row
    }

    /// The choices for `bankApply` and `simplefin_import`. A row nobody decided on is skipped,
    /// never imported or matched.
    static func choices(_ rows: [BankReviewRow], _ overrides: [Int: String], allowIdlessDuplicate: Bool, mode: String = "rules", categories: [Int:JSON] = [:]) -> JSON {
        var choices: [JSON] = []
        choices.reserveCapacity(rows.count)
        for (index, prepared) in rows.enumerated() {
            var decision = prepared.decision(overrides[index])
            if decision == "review" { decision = "skip" }
            let source = prepared.source
            var row = small(source)
            if allowIdlessDuplicate && decision == "new" && source.flag("idless") && (source.flag("duplicate") || source.flag("possibleDuplicate")) {
                row["importId"] = .string(prepared.manualImportId)
            }
            let matchId: String? = decision.hasPrefix("match:") ? String(decision.dropFirst("match:".count)) : nil
            if let matchId, prepared.previouslyMatched.contains(matchId) { row["previouslyMatchedCandidates"] = [.string(matchId)] }
            // Added as a transfer with the account chosen for it.
            let other: String? = decision.hasPrefix("transfer:") ? String(decision.dropFirst("transfer:".count)) : nil
            if let other { row["transferAccountId"] = .string(other) }
            let action = matchId != nil ? "match" : other != nil ? "new" : decision
            // The engine's suggestion goes back only with a choice left to it, to be checked again.
            if overrides[index] != nil && row.has("suggestedAction") { row["suggestedAction"] = .string("") }
            if decision == "new", source.has("filing") {
                let s = source["filing"]["suggestion"]
                if let pick = categories[index] { row["reviewedFiling"] = pick }
                else if mode != "rules" && s.flag("automatic") {
                    row["reviewedFiling"] = ["source":"history", "categoryId":s["categoryId"], "subcategoryId":s["subcategoryId"]]
                }
            }
            choices.append(["row": row, "action": .string(action), "matchId": matchId.map(JSON.string) ?? .null])
        }
        return .array(choices)
    }
}

// MARK: Review rows

extension BankReview {
    /// A choice's symbol.
    static func symbol(_ choice: String) -> String {
        switch choice {
        case "review": return "questionmark.circle"
        case "new": return "plus.circle"
        case "skip": return "forward"
        default: return choice.hasPrefix("transfer:") ? "arrow.left.arrow.right" : "link"
        }
    }
}

/// One bank row: what the bank says, and what to do with it (add, match or skip); `under` is what
/// that choice needs next, a new purchase's category.
struct BankReviewItem<Under: View>: View {
    var row: BankReviewRow
    var decision: String
    var enabled: Bool
    var choose: (String) -> Void
    @ViewBuilder var under: Under

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Text(row.payee).font(.body.weight(.semibold)).lineLimit(2)
                    .foregroundStyle(row.locked ? .secondary : .primary)
                Spacer(minLength: 0)
                Text(amounts: row.amountText).font(.body.weight(.semibold)).monospacedDigit().lineLimit(1)
                    .foregroundStyle(row.locked ? .secondary : row.amount > 0 && !AmountPrivacy.shared.hidden ? Color.urPositive : .primary)
            }
            if let bank = row.bankText {
                Text("Bank: \(bank)").font(.footnote).foregroundStyle(Color.secondary).lineLimit(1)
            }
            // Imported, a refund takes its purchase's category when it has none.
            if let refund = row.refund {
                Label { Text(amounts: refund) } icon: { Image(systemName: "arrow.uturn.backward") }.font(.footnote.weight(.semibold)).foregroundStyle(Color.urAccent).lineLimit(2)
            }
            // Imported, a lender's charge is its installment's statement, in the estimate's place.
            if let statement = row.statement {
                Label { Text(amounts: statement) } icon: { Image(systemName: "building.columns") }.font(.footnote.weight(.semibold)).foregroundStyle(Color.urAccent).lineLimit(3)
            }
            if !row.detail.isEmpty {
                Text(row.detail).font(.footnote).foregroundStyle(Color.secondary).lineLimit(2)
            }
            if row.locked {
                Label("Already imported · skipped", systemImage: "checkmark.circle")
                    .font(.footnote.weight(.semibold)).foregroundStyle(Color.secondary)
            } else {
                if decision == "review" {
                    Text(BankReview.waiting(row.reason, possibleDuplicate: row.possibleDuplicate))
                        .font(.footnote.weight(.semibold)).foregroundStyle(Color.urWarning)
                } else if decision == row.initial, row.suggested == "match", let because = BankReview.because(row.reason) {
                    // The symbol close to its words, as a footnote's (a Label leaves a list icon's gap).
                    HStack(alignment: .firstTextBaseline, spacing: 5) {
                        Image(systemName: "checkmark.seal").accessibilityHidden(true)
                        Text(because)
                    }
                    .font(.footnote).foregroundStyle(Color.secondary)
                }
                chooser.padding(.top, 4)
                under.padding(.top, 4)
            }
        }
        .padding(.vertical, 4)
        // The line under the row starts where the row does, never at a label's words.
        .alignmentGuide(.listRowSeparatorLeading) { $0[.leading] }
    }

    private var chooser: some View {
        let chosen = row.options.first { $0.id == decision }
        let label = chosen?.label ?? decision
        let attention = decision == "review"
        return Menu {
            // Each choice a toggle, ticked while it's the one chosen, as a picker's items are: a
            // picker's item shows no subtitle, and a toggle's text after its label is one, so the
            // scheduled choice names its occurrence ("Rent · due 5 Jan 2027") in the menu (A6-F26).
            ForEach(row.options) { option in
                Toggle(isOn: Binding(get: { decision == option.id }, set: { if $0 { choose(option.id) } })) {
                    Label(option.label, systemImage: BankReview.symbol(option.id))
                    if let detail = option.detail { Text(detail) }
                }
            }
        } label: {
            HStack(spacing: 8) {
                Image(systemName: BankReview.symbol(decision))
                VStack(alignment: .leading, spacing: 1) {
                    Text(label).multilineTextAlignment(.leading).lineLimit(2)
                    if let detail = chosen?.detail { Text(detail).font(.footnote).multilineTextAlignment(.leading).lineLimit(2) }
                }
                Spacer(minLength: 4)
                Image(systemName: "chevron.up.chevron.down").font(.caption.weight(.semibold))
            }
            .font(.subheadline.weight(.semibold))
            .foregroundStyle(attention ? Color.urWarning : Color.urAccent)
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background((attention ? Color.urWarning : Color.urAccent).opacity(0.1), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
        }
        .disabled(!enabled)
        .accessibilityLabel("What to do with \(row.payee)")
        .accessibilityValue([label, chosen?.detail].compactMap { $0 }.joined(separator: ", "))
    }
}

/// A review's rows, each with its choice; swipe right to add a row, left to skip it. A purchase
/// that's added has its category under that choice.
struct BankReviewRows: View {
    var rows: [BankReviewRow]
    @Binding var decisions: [Int: String]
    var enabled: Bool
    /// The categories chosen here, by each purchase's place in the review; nil for a review that takes none.
    var filing: Binding<[Int: JSON]>?
    /// The purchase whose category is being chosen (`filingPicker`), by its place in the review.
    var asking: Binding<FilingAsk?> = .constant(nil)
    @AppStorage(Filing.preference) private var mode = "smart"

    var body: some View {
        let same = alike
        ForEach(Array(rows.enumerated()), id: \.element.id) { index, row in
            let decision = row.decision(decisions[index])
            BankReviewItem(row: row, decision: decision, enabled: enabled, choose: { choice in withAnimation(.snappy) { decisions[index] = choice } }) {
                if files(row, decision) { line(index, row, same[row.source.text("payee")] ?? []) }
            }
            .swipeActions(edge: .leading, allowsFullSwipe: true) {
                if enabled && !row.locked && decision != "new" && row.options.contains(where: { $0.id == "new" }) {
                    Button { decisions[index] = "new" } label: { Label("Add", systemImage: "plus.circle") }.tint(.urPositive)
                }
            }
            .swipeActions(edge: .trailing, allowsFullSwipe: true) {
                if enabled && !row.locked && decision != "skip" && row.options.contains(where: { $0.id == "skip" }) {
                    Button { decisions[index] = "skip" } label: { Label("Skip", systemImage: "forward") }.tint(.gray)
                }
            }
        }
    }

    /// Whether the row will be a purchase of its own, so it takes a category.
    private func files(_ row: BankReviewRow, _ decision: String) -> Bool { filing != nil && decision == "new" && row.source.has("filing") }

    /// The purchases of each payee with no choice of their own yet, for one choice to reach.
    private var alike: [String: [Int]] {
        guard let picks = filing?.wrappedValue, !picks.isEmpty else { return [:] }
        return Dictionary(grouping: rows.indices.filter { index in
            let source = rows[index].source, group = source["filing"].text("group")
            // A payment processor's purchases have no group: one choice never reaches them all.
            return picks[index] == nil && files(rows[index], rows[index].decision(decisions[index])) && source.text("categoryId").isEmpty
                && !group.isEmpty && group == source.text("payee")
        }, by: { rows[$0].source.text("payee") })
    }

    private func line(_ index: Int, _ row: BankReviewRow, _ others: [Int]) -> some View {
        let now = Filing(source: row.source, suggestion: row.source["filing"]["suggestion"], pick: filing?.wrappedValue[index], suggests: Filing.suggests(mode))
        return FilingLine(filing: now, payee: row.payee, more: now.origin == .chosen ? others.count : 0) {
            asking.wrappedValue = FilingAsk(id: String(index), payee: row.payee, filing: now)
        } take: { offer in
            withAnimation(.snappy) { filing?.wrappedValue[index] = offer.pick }
        } useForMore: {
            withAnimation(.snappy) { for other in others { filing?.wrappedValue[other] = filing?.wrappedValue[index] } }
        }
        .disabled(!enabled)
    }
}

/// The rows section's header: how many rows, and a shortcut for every row still to decide.
struct BankReviewHeader: View {
    var rows: [BankReviewRow]
    @Binding var decisions: [Int: String]
    var undecided: Int
    var enabled: Bool

    var body: some View {
        HStack {
            Text("\(rows.count) rows")
            Spacer()
            if undecided > 0 && enabled {
                Menu {
                    let suggested = rows.indices.filter { rows[$0].transfer != nil && rows[$0].decision(decisions[$0]) == "review" }
                    if !suggested.isEmpty {
                        Button {
                            for index in suggested { decisions[index] = "match:\(rows[index].transfer!)" }
                        } label: {
                            // One reads "Pair the suggested transfer".
                            Label("Pair \(suggested.count) suggested transfers", systemImage: "arrow.left.arrow.right")
                        }
                    }
                    Button { decide("new") } label: { Label("Add them as new", systemImage: "plus.circle") }
                    Button { decide("skip") } label: { Label("Skip them", systemImage: "forward") }
                } label: {
                    Text("Decide \(undecided) rows").font(.footnote.weight(.semibold)).textCase(nil)
                }
            }
        }
    }

    private func decide(_ choice: String) {
        for (index, row) in rows.enumerated() where row.decision(decisions[index]) == "review" && row.options.contains(where: { $0.id == choice }) {
            decisions[index] = choice
        }
    }
}

/// What the review says before its rows: files without bank IDs, and rows still to decide.
struct BankReviewNotes: View {
    var summary: BankReviewSummary
    var undecided: Int

    var body: some View {
        if summary.transfers {
            Notice(text: String(localized: "A transfer joins a row to the uncategorized entry it mirrors in another account, so the money you moved isn't counted as spending or income. It's chosen for you when the bank's text names the other account or matches earlier transfers between them; otherwise it's suggested for you to check."),
                   tone: "info", icon: "arrow.left.arrow.right")
                .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
        }
        if summary.idless {
            Notice(text: String(localized: "This file has no bank transaction IDs. A row may already be imported; compare its memo and amount. Skip it if it's the same payment, or add it separately if it's a different one."),
                   tone: "info", icon: "info.circle.fill")
                .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
        }
        if undecided > 0 {
            Notice(text: String(localized: "\(undecided) rows need a choice before importing.", locale: .app),
                   icon: "exclamationmark.triangle.fill")
                .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
        }
    }
}
