import SwiftUI
#if canImport(UIKit)
import UIKit
#endif

// Brief 01 (Requests 35, 36, 50): the review of an edit that needs the person's approval before
// it's saved (edit_review.rs), as the desktop and Android show it: the first use of the newer
// budget format, and changes to reconciled entries of an account that asks first (F05). The engine
// refuses such an edit with CONFIRM_UPGRADE: or CONFIRM_RECONCILED:; the repository asks for its
// review (`edit_preview`, or `history_peek` for Undo and Redo), and the edit is made again with the
// review's key once approved. STALE_PREVIEW: means it changed since: it's reviewed and asked again.

/// What the person chose: save with the review's key, keep things as they are, or (a budget the
/// old sync keeps) go to the account's move to the new sync.
enum EditReviewAnswer: Sendable { case approve, later, move }

/// The person chose not to save a change that needed approval: nothing was saved. A sheet that
/// sent it stays open, with the change, to try again.
struct ReviewDeclined: LocalizedError {
    var answer: EditReviewAnswer
    var errorDescription: String? { String(localized: "Not saved. Your change is still here to try again.") }
}

/// The change Later (or Cancel, or the move to the new sync) at its review left unsaved, kept for its
/// message's Try again, as Android's DeclinedChanges and the desktop's Redo keep it (brief 01 wave 3,
/// review 5). Each declined change gets a number; Try again makes the newest once, while `mark` (what
/// has been saved since, and on which budget) is as it was when it was declined.
struct DeclinedChanges<Change> {
    private var kept: (change: Change, mark: AnyHashable)?
    /// The newest declined change's number.
    private(set) var newest = 0

    /// Keeps `change`, in place of any older one: the number its message's Try again gives back.
    mutating func decline(_ change: Change, mark: AnyHashable) -> Int {
        newest += 1
        kept = (change, mark)
        return newest
    }

    /// The change to make again for the message numbered `number`, once: none for an older message,
    /// once tried or forgotten, or once something else has been saved since.
    mutating func take(_ number: Int, mark: AnyHashable) -> Change? {
        guard number == newest, let kept, kept.mark == mark else { return nil }
        self.kept = nil
        return kept.change
    }

    mutating func forget() { kept = nil }
}

enum EditReview {
    /// A refusal the person can answer by reviewing the edit: the newer format, protected reconciled
    /// entries, or, for an edit sent with a review's key (`keySent`), that review gone stale. Without
    /// a key, `STALE_PREVIEW:` is a sheet's own preview gone stale (brief 03b: money back, a
    /// category's delete, a payee rule's apply): never a review, the sheet reads again and asks.
    static func needsReview(_ error: Error, keySent: Bool = false) -> Bool {
        let message = error.localizedDescription
        return ["CONFIRM_UPGRADE:", "CONFIRM_RECONCILED:"].contains { message.hasPrefix($0) } || keySent && message.hasPrefix("STALE_PREVIEW:")
    }

    /// The open budget is synced by the old sync (protocol 1), so the newer format waits for the
    /// account's move to the new sync: signed in, not on the new sync, and this budget in the last
    /// sync's report as one that syncs.
    static func oldSync(_ status: JSON, budget id: String) -> Bool {
        guard !status.text("email").isEmpty, status["sync"]["protocol"].int != 2 else { return false }
        return status["sync"]["last"].rows("budgets").contains { entry in
            entry.text("id") == id && !["local_only", "cloud_only"].contains(entry.text("state"))
        }
    }

    static func reason(_ key: String) -> String {
        switch key {
        case "subcategories": return String(localized: "Subcategories")
        case "loanPlans": return String(localized: "Loan payoff plans")
        case "loanPayments": return String(localized: "Loan payment details")
        case "loanHistory": return String(localized: "Loan history")
        case "loanPauses": return String(localized: "Paused loan payments")
        case "reconciledProtection": return String(localized: "Asking before reconciled entries change")
        default: return genericLine(key, .bool(true)) ?? key
        }
    }

    /// A short line for what this build doesn't know yet (an impact field brief 05 adds, a review
    /// section of another owner): its name in words, and a count or nothing.
    static func genericLine(_ key: String, _ value: JSON) -> String? {
        var words = ""
        for character in key {
            if character.isUppercase && !words.isEmpty { words.append(" ") }
            words.append(contentsOf: character.lowercased())
        }
        let name = words.prefix(1).uppercased() + words.dropFirst()
        switch value {
        case .bool(true): return name
        case .array(let items): return items.isEmpty ? nil : "\(name): \(items.count)"
        case .int(let number): return "\(name): \(number)"
        case .string(let text): return text.isEmpty ? nil : "\(name): \(text)"
        case .object(let fields): return fields.isEmpty ? nil : name
        default: return nil
        }
    }

    /// The first few of a list of names, and how many more: the close question stays short enough
    /// for its action to show, even in a popover at the largest text (iPad).
    static func firstNames(_ names: [String], shown: Int = 3) -> [String] {
        guard names.count > shown + 1 else { return names }
        return Array(names.prefix(shown)) + [String(localized: "\(names.count - shown) more", locale: .app)]
    }

    /// What an account's close, reopen or type change touches beyond the account
    /// (`accountUpdatePreview`), as lines to show before it's saved; fields this build doesn't
    /// know are shown plainly. Empty when it touches nothing else.
    static func impactLines(_ impact: JSON, budget: JSON) -> [String] {
        var lines: [String] = []
        let schedules = impact["schedules"].array.map(\.string)
        if !schedules.isEmpty {
            let names = schedules.compactMap { id in budget.rows("schedules").first { $0.text("id") == id }?["transaction"].text("payee") }
                .filter { !$0.isEmpty }
            if names.isEmpty {
                lines.append(String(localized: "Scheduled transactions that use this account stay as they are."))
            } else {
                let list = AppLanguage.list(firstNames(names))
                lines.append(String(localized: "Scheduled transactions that use this account stay as they are: \(list)."))
            }
        }
        // The loan plans the account is the loan or the payment source of (`Impact.loans`).
        let loans = impact["loans"].array.count
        if loans > 0 { lines.append(String(localized: "\(loans) loan payoff plans use this account.", locale: .app)) }
        if impact.flag("loanTerms") { lines.append(String(localized: "Its loan details are kept.")) }
        if impact.flag("loanCapableBefore") && !impact.flag("loanCapableAfter") {
            lines.append(String(localized: "Loan details won't be offered for this account type."))
        }
        if !impact.flag("loanCapableBefore") && impact.flag("loanCapableAfter") {
            lines.append(String(localized: "Loan details will be offered for this account type."))
        }
        if impact["paymentCategory"].array.count == 2 {
            let name = impact["paymentCategory"].array[1].string
            lines.append(String(localized: "Its payment category is renamed \(name)."))
        }
        if impact.flag("paymentCategoryAdded") { lines.append(String(localized: "A payment category is added for it.")) }
        let known: Set<String> = ["paymentCategory", "paymentCategoryAdded", "loanCapableBefore", "loanCapableAfter", "loanTerms", "schedules", "loans"]
        for (key, value) in impact.object.sorted(by: { $0.key < $1.key }) where !known.contains(key) {
            if let line = genericLine(key, value) { lines.append(line) }
        }
        return lines
    }
}

/// The review, as a sheet: the format update and its reasons (or the move to the new sync first),
/// and changed reconciled entries with their accounts' balances before and after.
struct EditReviewSheet: View {
    var review: JSON
    var budgetName: String
    var currency: String
    var monthFirst: Bool
    var oldSync: Bool
    var answer: (EditReviewAnswer) -> Void
    /// Hidden amounts (AmountPrivacy): the entries' and balances' figures show with this review's eye.
    @State private var reveal = AmountReveal()

    private var upgrade: Bool { review["approvals"].array.contains(.string("upgrade")) }
    private var reconciled: Bool { review["approvals"].array.contains(.string("reconciled")) }

    var body: some View {
        NavigationStack {
            CompactForm {
                if upgrade { upgradeSection }
                if reconciled { reconciledSections }
                let others = review["sections"].object.sorted { $0.key < $1.key }.compactMap { EditReview.genericLine($0.key, $0.value) }
                if !others.isEmpty {
                    Section { ForEach(others, id: \.self) { Text($0).foregroundStyle(.secondary) } }
                }
            }
            .navigationTitle(title)
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(upgrade ? String(localized: "Later") : String(localized: "Cancel")) { answer(.later) }
                }
                // The question whole, on two lines if it needs them, a size smaller before it's cut.
                ToolbarItem(placement: .principal) {
                    Text(title).font(.headline).multilineTextAlignment(.center).lineLimit(2).minimumScaleFactor(0.8)
                        .fixedSize(horizontal: false, vertical: true)
                        .dynamicTypeSize(...DynamicTypeSize.large)
                        .accessibilityAddTraits(.isHeader)
                }
            }
            // Its answer across the foot, as Quick assign's Apply: on the bar beside Later, its long
            // name cut the question to "Upgrad…" and "Change re…" (iPhone).
            .safeAreaInset(edge: .bottom) {
                Button { answer(upgrade && oldSync ? .move : .approve) } label: {
                    Text(confirmTitle).fontWeight(.semibold).frame(maxWidth: .infinity, minHeight: 34)
                }
                .buttonStyle(.borderedProminent)
                .padding()
                .background(.bar)
            }
        }
    }

    /// What the review's button does: move to the new sync first, upgrade, or save the change.
    private var confirmTitle: String {
        if upgrade { return oldSync ? String(localized: "Move to the new sync…") : String(localized: "Upgrade this budget") }
        return String(localized: "Save the change")
    }

    private var title: String {
        if upgrade { return oldSync ? String(localized: "Move to the new sync first") : String(localized: "Upgrade \(budgetName)?") }
        return String(localized: "Change reconciled entries?")
    }

    @ViewBuilder private var upgradeSection: some View {
        let features = review["upgrade"]["reasons"].array.map { EditReview.reason($0.string) }.joined(separator: ", ")
        Section {
            Text("This change uses features that need a newer budget format: \(features).")
            if oldSync {
                Text("\(budgetName) is synced with the old sync. Before it can use the newer format, your sync account needs to move to the new sync. The move is for your whole account: devices too old for the new sync stop syncing until they're updated.")
                Text("Until then, \(budgetName) stays in its current format and you can keep editing it. To finish, choose Move to the new sync (or Account & sync, then Move to the new sync), then make your change again.")
                    .foregroundStyle(.secondary)
            } else {
                Text("After the upgrade, \(budgetName) can be edited only with this release of UrBudget or a later one.")
                Notice(text: String(localized: "Update UrBudget on your other devices to keep syncing this budget. Undoing this change will not undo the format update."))
                Text("A backup is made first. If one of your devices can't update yet, choose Later: the budget stays as it is and your change isn't saved, so you can make it again.")
                    .foregroundStyle(.secondary)
            }
        }
    }

    @ViewBuilder private var reconciledSections: some View {
        let impact = review["reconciled"]
        let names = Dictionary(impact.rows("accounts").map { ($0.text("accountId"), $0.text("name")) }, uniquingKeysWith: { a, _ in a })
        let counts = Dictionary(impact.rows("changes").map { ($0.text("transactionId"), 1) }, uniquingKeysWith: +)
        Section {
            if AmountPrivacy.shared.hidden {
                HStack {
                    Text("This changes reconciled entries in an account that asks before they change.")
                    Spacer()
                    AmountRevealButton(reveal: reveal)
                }
            } else {
                Text("This changes reconciled entries in an account that asks before they change.")
            }
        }
        Section {
            ForEach(Array(impact.rows("changes").enumerated()), id: \.offset) { _, change in
                let posting = change["after"].isObject ? change["after"] : change["before"]
                let side = (counts[change.text("transactionId")] ?? 0) > 1 || change.text("side") == "destination"
                    ? (change.text("side") == "source" ? String(localized: "Outgoing side") : String(localized: "Incoming side")) : ""
                VStack(alignment: .leading, spacing: 4) {
                    Text(change.text("payee").isEmpty ? String(localized: "No payee") : change.text("payee")).font(.body.weight(.semibold))
                    let place = [names[posting.text("accountId")] ?? "", side].filter { !$0.isEmpty }.joined(separator: " · ")
                    if !place.isEmpty { Text(place).font(.footnote).foregroundStyle(.secondary) }
                    reviewRows([(String(localized: "Before"), describe(change["before"])),
                                (String(localized: "After"), change["after"].isObject ? describe(change["after"]) : String(localized: "Deleted"))])
                }
            }
        }
        Section {
            ForEach(impact.rows("accounts"), id: \.reviewAccount) { account in
                VStack(alignment: .leading, spacing: 4) {
                    Text(account.text("name")).font(.body.weight(.semibold))
                    reviewRows([(String(localized: "Balance"), change(account.long("balanceBefore"), account.long("balanceAfter"))),
                                (String(localized: "Cleared balance"), change(account.long("clearedBefore"), account.long("clearedAfter")))])
                }
            }
        }
    }

    /// Rows of the review, laid out alike: each value at its label's end while every one fits on
    /// its line, else each under its label, so Before and After never differ (A6-F93). Their
    /// figures read "Amount hidden" while they're hidden.
    private func reviewRows(_ rows: [(String, String)]) -> some View {
        ViewThatFits(in: .horizontal) {
            VStack(alignment: .leading, spacing: 4) {
                ForEach(rows.indices, id: \.self) { i in
                    HStack(alignment: .firstTextBaseline, spacing: 12) {
                        Text(rows[i].0)
                        Spacer(minLength: 0)
                        Text(amounts: rows[i].1).foregroundStyle(.secondary).fixedSize()
                    }
                    .accessibilityElement(children: .combine)
                }
            }
            VStack(alignment: .leading, spacing: 6) {
                ForEach(rows.indices, id: \.self) { i in
                    VStack(alignment: .leading, spacing: 1) {
                        Text(rows[i].0)
                        Text(amounts: rows[i].1).foregroundStyle(.secondary)
                    }
                    .accessibilityElement(children: .combine)
                }
            }
        }
    }

    /// A figure as the review shows it: exact while its eye holds, else as the app writes it.
    private func figure(_ cents: Int64) -> String {
        reveal.revealed ? Money.exact(cents, currency: currency) : Money.format(cents, currency: currency)
    }

    private func change(_ before: Int64, _ after: Int64) -> String {
        let from = figure(before), to = figure(after)
        return String(localized: "\(from) to \(to)")
    }

    private func describe(_ posting: JSON) -> String {
        guard posting.isObject else { return String(localized: "None") }
        let status: String
        switch posting.text("status") {
        case "reconciled": status = String(localized: "Reconciled")
        case "cleared": status = String(localized: "Cleared")
        default: status = String(localized: "Uncleared")
        }
        return [Dates.dayLabel(posting.text("date"), monthFirst: monthFirst), figure(posting.long("amount")), status]
            .joined(separator: " · ")
    }
}

/// Shows the review over whatever is on screen, a sheet included (an editor waiting on its save
/// stays open beneath it), and waits for the answer. "Move to the new sync" then opens Account &
/// sync over it, where the move asks for its own consent.
@MainActor
enum EditReviewPresenter {
    /// Account & sync, with what it reads from the app (set by the app's root view).
    static var syncScreen: (() -> AnyView)?

    static func ask(_ review: JSON, budgetName: String, currency: String, monthFirst: Bool, oldSync: Bool) async -> EditReviewAnswer {
        #if canImport(UIKit)
        return await withCheckedContinuation { continuation in
            guard let top = topmost() else { continuation.resume(returning: .later); return }
            var answered = false
            weak var shown: UIViewController?
            let finish: (EditReviewAnswer) -> Void = { answer in
                guard !answered else { return }
                answered = true
                shown?.dismiss(animated: true) {
                    if answer == .move { showSync() }
                }
                continuation.resume(returning: answer)
            }
            let sheet = EditReviewSheet(review: review, budgetName: budgetName, currency: currency, monthFirst: monthFirst,
                                        oldSync: oldSync, answer: finish)
                .environment(\.locale, .app)
                .environment(\.calendar, .app)
                // Hosted on its own, outside the app's root: its buttons take the app's accent there too.
                .tint(.urAccent)
            let host = UIHostingController(rootView: sheet)
            // Swiping it away is Later, as its button is: nothing is saved.
            host.isModalInPresentation = true
            shown = host
            top.present(host, animated: true)
        }
        #else
        return .later
        #endif
    }

    static func showSync() {
        #if canImport(UIKit)
        guard let screen = syncScreen?(), let top = topmost() else { return }
        top.present(UIHostingController(rootView: screen), animated: true)
        #endif
    }

    #if canImport(UIKit)
    private static func topmost() -> UIViewController? {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        let window = scenes.flatMap(\.windows).first(where: \.isKeyWindow) ?? scenes.first?.windows.first
        var top = window?.rootViewController
        while let presented = top?.presentedViewController, !presented.isBeingDismissed { top = presented }
        return top
    }
    #endif
}

private extension JSON {
    var reviewAccount: String { text("accountId") }
}
