import Foundation
import SwiftUI

// Shared by the app and its widget extension (UrBudgetWidgets): what the app writes for the
// widgets, how they read it, and the words and links they show. The engine works out the figures
// (crates/urbudget-core/src/widgets.rs); docs/plans/2026-12-02-widgets.md is the contract.

/// The App Group both the app and the widgets open: `group.app.urbudget`, or the debug copy's own,
/// as each target's Info.plist names it (`UrBudgetAppGroup`, from the APP_GROUP build setting).
enum WidgetGroup {
    static var id: String {
        (Bundle.main.object(forInfoDictionaryKey: "UrBudgetAppGroup") as? String).flatMap { $0.isEmpty ? nil : $0 } ?? "group.app.urbudget"
    }

    static var container: URL? { FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: id) }

    /// The widgets' settings, which both sides read. The app writes them; the keypad widget writes
    /// its own amount as it's typed.
    static var defaults: UserDefaults { UserDefaults(suiteName: id) ?? .standard }

    static var fileURL: URL? { container?.appendingPathComponent("widgets.json") }

    static func read() -> WidgetFile? {
        guard let url = fileURL, let data = try? Data(contentsOf: url) else { return nil }
        return try? JSONDecoder().decode(WidgetFile.self, from: data)
    }
}

// MARK: - What the app writes

/// Everything a widget draws: the engine's snapshot of the open budget, how its amounts are
/// written, and what the assistant adds when it's switched on.
struct WidgetFile: Codable, Equatable {
    var version = 1
    /// Seconds since 1970, when it was written.
    var writtenAt: Double = 0
    /// "en" or "ar": the app's language, which the widgets use whatever the system's.
    var language = "en"
    var format = WidgetFormat()
    var budgetKey: String?
    /// Nil until a budget is open.
    var snapshot: WidgetSnapshot?
    var assistant = WidgetAssistant()
}

struct WidgetFormat: Codable, Equatable {
    var decimal = "."
    var group = ","
    /// before, after or none.
    var symbolPlacement = "before"
    var symbol = "$"
    var currency = "USD"
    /// iso, dmy, mdy or dmmmy, the budget's.
    var dateFormat = "iso"
}

struct WidgetAssistant: Codable, Equatable {
    var connected = false
    var waiting: Waiting?
    var note: Note?

    struct Waiting: Codable, Equatable {
        var count = 0
        var threadId: String?
        var titles: [String] = []
    }

    struct Note: Codable, Equatable {
        var text: String
        var threadId: String
        /// Seconds since 1970.
        var writtenAt: Double
        /// The budget it was written about; nil on a note from before that was kept.
        var budget: String?
    }
}

/// The engine's `widgetSnapshot`, as widgets.rs writes it. Amounts are cents.
struct WidgetSnapshot: Codable, Equatable {
    var today: String
    var month: String
    var daysInMonth: Int
    var daysLeft: Int
    var name: String
    var currency: String
    var readyToAssign: Int64
    var needsCategory: Int
    var assigned: Int64
    var activity: Int64
    var available: Int64
    var spending: Spending
    var categories: [Category]
    var upcoming: [Bill]
    var payees: [Payee]
    var nudges: [Nudge]
    /// The budget's saved number format, nil when it has none, and its date format.
    var numberFormat: NumberFormat?
    var dateFormat: String?
    /// What the plan's section 8 adds. Nil in a file an earlier app wrote: a widget that needs
    /// one asks for the app to be opened.
    var accounts: [Account]? = nil
    var cash: Int64? = nil
    var netWorth: Int64? = nil
    /// How many days `cash` lasts at an average day's spending; nil with none of either.
    var runway: Int? = nil
    var recent: [Recent]? = nil
    var income: Income? = nil
    var agenda: [Due]? = nil
    var usuals: [Usual]? = nil
    /// The warning window its bill nudges were worked out for (3, 7 or 14 days), and what Coming
    /// up and those nudges leave out, counted before their limits. Nil in a file an earlier app
    /// wrote: a week's window, and no counts.
    var billNudgeDays: Int? = nil
    var moreBills: Int? = nil
    var moreBillWarnings: Int? = nil
    /// Envelopes' order, worked out by the engine (widgets.rs `attention_order`): the ids of the
    /// categories that aren't hidden or a card's payment. Nil in a file an earlier app wrote.
    var attention: [String]? = nil

    struct NumberFormat: Codable, Equatable {
        var decimal: String?
        var group: String?
        var symbol: String?
    }

    struct Spending: Codable, Equatable {
        var assigned: Int64
        var spent: Int64
        var days: [Int64]
        /// Spent on `today` alone, less its refunds. Nil in a file an earlier app wrote.
        var today: Int64? = nil
        /// Spent a day on average over the last 30 days.
        var average: Int64? = nil
    }

    struct Category: Codable, Equatable, Identifiable {
        var id: String
        var name: String
        var group: String
        var hidden: Bool
        var payment: Bool
        var assigned: Int64
        var activity: Int64
        var available: Int64
        var status: String
        var needed: Int64
        var progress: Int?
        var daily: Int64?
        var spent: Int64
        var spentWeek: Int64
        var purchases: Int
        var runsOut: String?
        var spentToday: Int64? = nil
        /// One of the categories Safe to spend adds up when none are chosen.
        var everyday: Bool? = nil
        /// What its target asks for and has, like for like.
        var targetRequired: Int64? = nil
        var targetFunded: Int64? = nil
        /// A linked loan goal's envelope: held for the loan's payments, so it has no share for the
        /// day. Nil in a file an earlier app wrote.
        var loan: Bool? = nil
    }

    struct Account: Codable, Equatable, Identifiable {
        var id: String
        var name: String
        /// cash, credit or tracking.
        var kind: String
        var onBudget: Bool
        var balance: Int64
    }

    struct Recent: Codable, Equatable, Identifiable {
        var id: String
        var date: String
        var payee: String
        /// As its account sees it: negative out, positive in.
        var amount: Int64
        var accountId: String
        var accountName: String
        var categoryName: String?
        /// That line's subcategory, shown as the category's path. Nil in a file an earlier app wrote.
        var subcategoryName: String? = nil
        /// The other account's name, when it moves money between two.
        var transferAccount: String?
        var split: Bool
    }

    struct Income: Codable, Equatable {
        var date: String
        var payee: String
        var amount: Int64
        var scheduleId: String?
        /// Not scheduled: worked out from the last paydays.
        var estimated: Bool
    }

    struct Due: Codable, Equatable {
        var date: String
        var payee: String
        var amount: Int64
        var income: Bool
        var short: Bool
    }

    struct Usual: Codable, Equatable {
        var payee: String
        var amount: Int64
        var accountId: String
        var categoryId: String
        var categoryName: String
        var count: Int
        /// The subcategory the payee's own rule or saved default gives under `categoryId`, which a
        /// tap checks again before saving it (plan 3.6). Nil in a file an earlier app wrote.
        var subcategoryId: String? = nil
        var subcategoryName: String? = nil
    }

    struct Bill: Codable, Equatable {
        /// Nil for an obligation with no schedule: a loan plan's own payment.
        var scheduleId: String?
        /// The loan it pays. Nil in a file an earlier app wrote.
        var loanAccountId: String? = nil
        /// The day it sorts by: a late bill's is the day the file was written.
        var date: String
        var payee: String
        var amount: Int64
        var categoryId: String?
        var categoryName: String?
        /// funded, short, later or none, as an earlier widget reads it.
        var status: String
        var short: Int64
        /// The day it was due, which `date` moves on from once it's late. Nil in a file an earlier
        /// app wrote, which never says a bill is overdue.
        var dueDate: String? = nil
        /// funded, short or unknown, and what it's short of (nil when that isn't known).
        var fundingStatus: String? = nil
        var shortfall: Int64? = nil

        /// Where a tap on it goes: Assign for a short one, the loan's account for a loan plan's
        /// own payment (Scheduled doesn't list it), else Scheduled.
        var link: URL {
            if status == "short", let category = categoryId { return WidgetLink.assign(category, amount: short) }
            if scheduleId == nil, let loan = loanAccountId { return WidgetLink.account(loan) }
            return WidgetLink.scheduled
        }
    }

    struct Payee: Codable, Equatable {
        var payee: String
        var accountId: String
        var categoryId: String?
        var categoryName: String?
        var amount: Int64
        var count: Int
    }

    struct Nudge: Codable, Equatable {
        var kind: String
        var categoryId: String?
        var name: String?
        var amount: Int64?
        var date: String?
        var count: Int?
        var payee: String?
        var scheduleId: String?
        var payees: [String]?
        var pace: Int64?
        var daily: Int64?
        var coverable: Bool?
        /// A billShort's own due date, which `date` moves on from once it's late.
        var dueDate: String? = nil
    }

    /// Categories a person would pick or watch: not hidden, not a card's payment.
    var ordinary: [Category] { categories.filter { !$0.hidden && !$0.payment } }

    func category(_ id: String?) -> Category? { id.flatMap { id in categories.first { $0.id == id } } }

    /// Whether the app that wrote this knew of section 8's figures.
    var hasMore: Bool { accounts != nil }
}

// MARK: - Settings

/// Settings › Widgets, kept in the App Group's defaults.
struct WidgetPrefs: Equatable {
    var overspent = true
    var bills = true
    var needsCategory = true
    var runningOut = true
    var newMonth = true
    var askAboutNudge = false
    var weeklyNote = false
    var waiting = false
    var hideWhileLocked = true
    var noAmounts = false
    /// How near a short bill must be to warn: 3, 7 or 14 days (`billDayChoices`), a week until chosen.
    var billDays = 7
    /// The keypad widget's amount as it's typed: digits of cents.
    var keypad = ""
    /// The usual just added from its widget, while Undo is offered.
    var added: UsualAdded?

    enum Key {
        static let overspent = "widgets.nudge.overspent", bills = "widgets.nudge.bills", needsCategory = "widgets.nudge.needsCategory"
        static let runningOut = "widgets.nudge.runningOut", newMonth = "widgets.nudge.newMonth", billDays = "widgets.nudge.billDays"
        static let askAboutNudge = "widgets.assistant.ask", weeklyNote = "widgets.assistant.note", waiting = "widgets.assistant.waiting"
        static let hideWhileLocked = "widgets.privacy.hideLocked", noAmounts = "widgets.privacy.noAmounts"
        /// The weekly note, and when one was last asked for.
        static let note = "widgets.note", noteAsked = "widgets.note.asked"
        static let keypad = "widgets.keypad", added = "widgets.usual.added"
    }

    /// The warning windows offered, in days; the engine takes no other.
    static let billDayChoices = [3, 7, 14]

    /// A kept window, or a week for one that's missing or not offered.
    static func billDays(_ value: Any?) -> Int {
        (value as? Int).flatMap { billDayChoices.contains($0) ? $0 : nil } ?? 7
    }

    static func load(_ defaults: UserDefaults = WidgetGroup.defaults) -> WidgetPrefs {
        func flag(_ key: String, _ fallback: Bool) -> Bool { defaults.object(forKey: key) as? Bool ?? fallback }
        return WidgetPrefs(overspent: flag(Key.overspent, true), bills: flag(Key.bills, true), needsCategory: flag(Key.needsCategory, true),
                           runningOut: flag(Key.runningOut, true), newMonth: flag(Key.newMonth, true),
                           askAboutNudge: flag(Key.askAboutNudge, false), weeklyNote: flag(Key.weeklyNote, false), waiting: flag(Key.waiting, false),
                           hideWhileLocked: flag(Key.hideWhileLocked, true), noAmounts: flag(Key.noAmounts, false),
                           billDays: billDays(defaults.object(forKey: Key.billDays)),
                           keypad: KeypadText.digits(defaults.string(forKey: Key.keypad) ?? ""),
                           added: defaults.data(forKey: Key.added).flatMap { try? JSONDecoder().decode(UsualAdded.self, from: $0) })
    }
}

/// The keypad widget's amount: digits that come in from the right as cents, as on the app's own
/// keypad (1, 2, 5, 0 makes 12.50), nine at most.
enum KeypadText {
    static let most = 9

    static func digits(_ text: String) -> String {
        let plain = String(text.filter { ("0"..."9").contains($0) }.drop { $0 == "0" })
        return String(plain.prefix(most))
    }

    /// The text after a key: a digit, "00", or "delete".
    static func press(_ key: String, on text: String) -> String {
        let now = digits(text)
        if key == "delete" { return String(now.dropLast()) }
        // A key that wouldn't fit whole does nothing, so "00" never adds half of itself.
        let joined = String((now + key.filter { ("0"..."9").contains($0) }).drop { $0 == "0" })
        return joined.count > most ? now : joined
    }

    static func cents(_ text: String) -> Int64 { Int64(digits(text)) ?? 0 }
}

/// A usual purchase the widget added, kept while its Undo shows; or one it couldn't add, kept
/// while the widget offers the editor filled in instead.
struct UsualAdded: Codable, Equatable {
    var id: String
    var payee: String
    var amount: Int64
    /// Seconds since 1970.
    var at: Double
    var accountId: String? = nil
    var categoryId: String? = nil
    /// Nothing was added: no budget open, or its account or category is gone.
    var failed: Bool? = nil
    var budgetKey: String? = nil

    /// How long Undo is offered.
    static let shown: TimeInterval = 120
}

// MARK: - Words

/// The widgets' words, from the app's string catalog (which the extension compiles too) in the language the app is in. The
/// extension's own preferred language may not be the app's (a language chosen for the app alone).
enum WidgetL10n {
    nonisolated(unsafe) private static var cache: (String, Bundle)?
    private static let lock = NSLock()

    static func bundle(_ language: String) -> Bundle {
        lock.withLock {
            if let cache, cache.0 == language { return cache.1 }
            let found = Bundle.main.path(forResource: language, ofType: "lproj").flatMap(Bundle.init(path:)) ?? .main
            cache = (language, found)
            return found
        }
    }

    static func locale(_ language: String) -> Locale {
        let valid = ["en", "ar", "es", "de", "fr", "pt-BR", "ja", "ko", "it", "tr", "pl", "ru", "zh-Hans", "zh-Hant"].contains(language) ? language : "en"
        var components = Locale.Components(locale: Locale(identifier: valid))
        components.numberingSystem = Locale.NumberingSystem("latn")
        components.region = Locale.current.region
        return Locale(components: components)
    }
}

/// What a widget draws with: the file, the day it's drawn for, and its settings.
struct WidgetContext {
    var file: WidgetFile
    var prefs: WidgetPrefs
    var date: Date
    /// This install's key, which a question's link carries (`WidgetLinkKey`); none in the
    /// gallery's preview or a test, which nothing is sent from.
    var key = ""

    /// The link that asks the assistant `question`, sent as it's tapped.
    func ask(_ question: String) -> URL { WidgetLink.assistant(ask: question, key: key) }

    var language: String { file.language }
    var rightToLeft: Bool { language == "ar" }
    var bundle: Bundle { WidgetL10n.bundle(language) }
    var locale: Locale { WidgetL10n.locale(language) }

    func t(_ key: String.LocalizationValue) -> String {
        String(localized: key, bundle: bundle, locale: locale)
    }

    /// A category with its subcategory as the app shows it ("Food & Drinks › Coffee"), in the
    /// app's language; the category alone without one.
    func path(_ category: String, _ subcategory: String?) -> String {
        guard let subcategory, !subcategory.isEmpty else { return category }
        return subcategoryPath(category, subcategory, bundle: bundle, locale: locale)
    }

    /// Cents in the budget's format, kept left to right inside Arabic; dots when amounts are hidden.
    func money(_ cents: Int64) -> String {
        if prefs.noAmounts { return "•••" }
        let text = WidgetMoney.format(cents, file.format)
        return rightToLeft ? "\u{2066}" + text + "\u{2069}" : text
    }

    /// The snapshot, if it's of the month this day is in.
    var snapshot: WidgetSnapshot? {
        guard let snapshot = file.snapshot, snapshot.month == WidgetDates.month(date) else { return nil }
        return snapshot
    }

    /// The budget is open, but its figures are of an earlier month: the app needs to run.
    var stale: Bool { file.snapshot != nil && snapshot == nil }

    /// Days left in the month on this day, today included.
    var daysLeft: Int { WidgetDates.daysLeft(date) }

    /// A category's Available shared over the days left, for this day.
    func daily(_ category: WidgetSnapshot.Category) -> Int64? {
        category.available > 0 && !category.payment && category.loan != true ? category.available / Int64(max(1, daysLeft)) : nil
    }

    /// Spent on this day and so far this month, by the engine's rule (`spending`): what went out of
    /// categories, less refunds; card payments, transfers, income and money assigned left out.
    /// After midnight, before the app has run, nothing has been spent on the new day yet.
    var spentToday: Int64 {
        guard let snapshot, snapshot.today == WidgetDates.iso(date) else { return 0 }
        let days = snapshot.spending.days
        return snapshot.spending.today ?? max(0, (days.last ?? 0) - (days.dropLast().last ?? 0))
    }

    var spentThisMonth: Int64 { snapshot?.spending.spent ?? 0 }

    /// The category Left to spend shows: the chosen one, or else the one bought from most this
    /// month that still has money (a bill paid once isn't one to watch, nor a loan's envelope,
    /// held for its payments), then the week's spending.
    func spendCategory(_ id: String?) -> WidgetSnapshot.Category? {
        guard let snapshot else { return nil }
        if let id, let chosen = snapshot.category(id) { return chosen }
        let ordinary = snapshot.ordinary.filter { $0.loan != true }
        let left = ordinary.filter { $0.available > 0 }
        return (left.isEmpty ? ordinary : left).max {
            ($0.purchases, $0.spentWeek, $1.name) < ($1.purchases, $1.spentWeek, $0.name)
        } ?? ordinary.first
    }

    /// Whether the file's bill nudges were worked out for the window chosen now: an earlier app's
    /// are a week's. Until the app writes it again, a narrower window's are taken from them and a
    /// wider one's wait, and the count of more is left out.
    var billWindowMatches: Bool { (snapshot?.billNudgeDays ?? 7) == prefs.billDays }

    /// Short bills inside the window past the nudges shown, when bill nudges are switched on and the
    /// count is the window's.
    var moreBillWarnings: Int {
        guard prefs.bills, billWindowMatches else { return 0 }
        return max(0, snapshot?.moreBillWarnings ?? 0)
    }

    /// Whether a bill is overdue on the day drawn: by the day it was due, which only a later app's
    /// file says. An earlier one's date may be the day it was written, which says nothing of it.
    func overdue(_ bill: WidgetSnapshot.Bill) -> Bool {
        guard let due = bill.dueDate else { return false }
        return due < max(snapshot?.today ?? "", WidgetDates.iso(date))
    }

    /// How many days ahead the bill nudges looked: the window chosen, or until the app writes the
    /// file for it, the narrower of that and the file's own (a week in an earlier app's). None
    /// with bill nudges switched off.
    var billDaysChecked: Int? {
        prefs.bills ? min(prefs.billDays, snapshot?.billNudgeDays ?? 7) : nil
    }

    /// Needs you's words under All clear: only what the nudges switched on looked at, overspending
    /// and the short bills of `billDaysChecked` days; none when neither is on.
    var allClearDetail: String? {
        switch (prefs.overspent, billDaysChecked) {
        case (true, let days?): t("Nothing overspent, and bills due in the next \(days) days have what they need.")
        case (true, nil): t("Nothing overspent.")
        case (false, let days?): t("Bills due in the next \(days) days have what they need.")
        case (false, nil): nil
        }
    }

    /// The nudges that are switched on, most pressing first, with the assistant's last.
    var nudges: [WidgetNudge] {
        guard let snapshot else { return [] }
        var seen: Set<String> = []
        // A narrower window than the file's: its bills, until the app writes the file for it.
        let soon = WidgetDates.day(snapshot.today).flatMap { WidgetDates.calendar.date(byAdding: .day, value: prefs.billDays, to: $0) }
            .map(WidgetDates.iso)
        var out: [WidgetNudge] = snapshot.nudges.compactMap { nudge in
            let on: Bool
            switch nudge.kind {
            case "overAssigned", "overspent": on = prefs.overspent
            case "billShort": on = prefs.bills && (billWindowMatches || (soon.map { (nudge.date ?? "") <= $0 } ?? false))
            case "needsCategory": on = prefs.needsCategory
            case "runningOut": on = prefs.runningOut
            case "newMonth": on = prefs.newMonth
            default: on = false
            }
            guard on else { return nil }
            var made = WidgetNudge(nudge, self)
            // Two bills short in one category, or one bill due twice in the week, are nudges of
            // their own: the later one's id says which bill and day, so no two rows share one.
            if !seen.insert(made.id).inserted {
                made.id += ":\(nudge.scheduleId ?? ""):\(nudge.dueDate ?? nudge.date ?? "")"
                seen.insert(made.id)
            }
            return made
        }
        // Short bills past the three, after the last of them: to Scheduled, where they all are.
        if moreBillWarnings > 0, let last = out.lastIndex(where: { $0.id.hasPrefix("billShort:") }) {
            out.insert(WidgetNudge(moreBills: moreBillWarnings, self), at: last + 1)
        }
        if prefs.waiting, file.assistant.connected, let waiting = file.assistant.waiting, waiting.count > 0 {
            out.append(WidgetNudge(waiting: waiting, self))
        }
        if prefs.weeklyNote, file.assistant.connected, let note = file.assistant.note,
           date.timeIntervalSince1970 - note.writtenAt < 7 * 86_400 {
            out.append(WidgetNudge(note: note, self))
        }
        return out
    }
}

/// A nudge as widgets show it: its look, its words, the fix, and the question for the assistant.
struct WidgetNudge: Identifiable {
    enum Tone { case negative, warning, attention, accent, brand, positive }
    var id: String
    var tone: Tone
    var symbol: String
    var title: String
    /// Shorter, for a small widget.
    var short: String
    var detail: String
    var fix: String
    var link: URL
    /// What to ask the assistant about it, when that's switched on.
    var ask: URL?
    var assistant = false

    init(_ n: WidgetSnapshot.Nudge, _ c: WidgetContext) {
        let name = n.name ?? ""
        let amount = c.money(n.amount ?? 0)
        id = "\(n.kind):\(n.categoryId ?? n.scheduleId ?? "")"
        let askOn = c.prefs.askAboutNudge && c.file.assistant.connected
        switch n.kind {
        case "overAssigned":
            (tone, symbol) = (.negative, "exclamationmark")
            title = c.t("\(amount) more assigned than you have")
            short = c.t("Over-assigned by \(amount)")
            detail = c.t("Take it back from a category.")
            fix = c.t("Fix it")
            link = WidgetLink.unassigned
        case "overspent":
            (tone, symbol) = (.negative, "exclamationmark")
            title = c.t("\(name) is \(amount) over")
            short = title
            detail = n.coverable == true ? c.t("Unassigned has enough for it.") : c.t("Move money to it from another category.")
            fix = c.t("Move money")
            link = WidgetLink.cover(n.categoryId ?? "", amount: n.amount ?? 0)
            if askOn { ask = c.ask(c.t("Help me fix the overspending in \(name)")) }
        case "billShort":
            let payee = n.payee ?? name
            let day = WidgetDates.dayMonth(n.date ?? "", c.locale)
            (tone, symbol) = (.warning, "calendar")
            // Late, by the day it was due (B08); an earlier app's file never says so.
            if let due = n.dueDate, due < max(c.snapshot?.today ?? "", WidgetDates.iso(c.date)) {
                title = c.t("\(payee) was due \(WidgetDates.dayMonth(due, c.locale))")
            } else {
                title = c.t("\(payee) is due \(day)")
            }
            short = c.t("\(payee) is \(amount) short")
            detail = c.t("\(amount) short of what's due.")
            fix = c.t("Assign \(amount)")
            link = WidgetLink.assign(n.categoryId ?? "", amount: n.amount ?? 0)
            if askOn { ask = c.ask(c.t("Help me set money aside for \(payee) before \(day)")) }
        case "needsCategory":
            let count = n.count ?? 0
            (tone, symbol) = (.attention, "tag")
            title = c.t("\(count) transactions need a category")
            short = c.t("\(count) need a category")
            let payees = n.payees ?? []
            switch payees.count {
            case 0: detail = ""
            case 1: detail = count > 1 ? c.t("From \(payees[0]) and more.") : c.t("From \(payees[0]).")
            default: detail = count > 2 ? c.t("From \(payees[0]), \(payees[1]) and more.") : c.t("From \(payees[0]) and \(payees[1]).")
            }
            fix = c.t("Categorize")
            link = WidgetLink.uncategorized
        case "runningOut":
            let day = WidgetDates.dayMonth(n.date ?? "", c.locale)
            (tone, symbol) = (.accent, "gauge.with.dots.needle.33percent")
            title = c.t("\(name) may run out around \(day)")
            short = c.t("\(name) may run out \(day)")
            detail = c.t("Spending \(c.money(n.pace ?? 0)) a day; \(c.money(n.daily ?? 0)) a day lasts the month.")
            fix = c.t("See \(name)")
            link = WidgetLink.category(n.categoryId ?? "")
            if askOn { ask = c.ask(c.t("How can I make \(name) last the month?")) }
        default: // newMonth
            (tone, symbol) = (.positive, "sparkle")
            let month = WidgetDates.monthName(n.date ?? "", c.locale)
            title = c.t("\(amount) to assign for \(month)")
            short = c.t("\(amount) to assign")
            detail = c.t("Give the new month's money its jobs.")
            fix = c.t("Assign")
            link = WidgetLink.unassigned
        }
    }

    /// The short bills inside the window past the three a widget names: how many, to Scheduled.
    init(moreBills count: Int, _ c: WidgetContext) {
        id = "billShortMore"
        (tone, symbol) = (.warning, "calendar")
        title = c.t("\(count) more bills short")
        short = title
        detail = c.t("Due in the next \(c.prefs.billDays) days.")
        fix = c.t("See bills")
        link = WidgetLink.scheduled
    }

    init(waiting: WidgetAssistant.Waiting, _ c: WidgetContext) {
        id = "assistantWaiting"
        (tone, symbol, assistant) = (.brand, "sparkles", true)
        title = c.t("\(waiting.count) changes waiting")
        short = title
        detail = waiting.titles.prefix(2).joined(separator: c.rightToLeft ? "، " : ", ")
        fix = c.t("Review")
        link = WidgetLink.assistant(thread: waiting.threadId)
    }

    init(note: WidgetAssistant.Note, _ c: WidgetContext) {
        id = "weeklyNote"
        (tone, symbol, assistant) = (.brand, "sparkles", true)
        title = c.t("This week")
        short = title
        detail = note.text
        fix = c.t("Ask more")
        link = WidgetLink.assistant(thread: note.threadId)
    }
}

// MARK: - Money and dates

enum WidgetMoney {
    /// Cents as text, exactly as Money.plain writes them: no floating point, the budget's marks.
    static func format(_ amount: Int64, _ style: WidgetFormat) -> String {
        CurrencyText.format(amount, currency: style.currency, decimal: style.decimal, group: style.group,
                            placement: style.symbolPlacement, symbol: style.symbol)
    }

    /// Whole units only, for a ring's centre ("$96", "1.2K").
    static func compact(_ amount: Int64, _ style: WidgetFormat) -> String {
        let units = amount / 100
        let magnitude = units.magnitude
        let body: String
        if magnitude >= 1_000_000 { body = String(format: "%.1fM", Double(magnitude) / 1_000_000) }
        else if magnitude >= 10_000 { body = "\(magnitude / 1000)K" }
        else if magnitude >= 1000 { body = String(format: "%.1fK", Double(magnitude) / 1000) }
        else { body = "\(magnitude)" }
        let sign = amount < 0 ? "-" : ""
        if style.symbolPlacement == "before" && style.symbol.count <= 2 { return sign + style.symbol + body }
        return sign + body
    }
}

enum WidgetDates {
    static var calendar: Calendar {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = .current
        return calendar
    }

    static func iso(_ date: Date) -> String {
        let parts = calendar.dateComponents([.year, .month, .day], from: date)
        return String(format: "%04d-%02d-%02d", parts.year ?? 2000, parts.month ?? 1, parts.day ?? 1)
    }

    static func month(_ date: Date) -> String { String(iso(date).prefix(7)) }

    static func daysLeft(_ date: Date) -> Int {
        let range = calendar.range(of: .day, in: .month, for: date)?.count ?? 30
        return range - calendar.component(.day, from: date) + 1
    }

    static func day(_ iso: String) -> Date? {
        let parts = iso.split(separator: "-").compactMap { Int($0) }
        guard parts.count == 3 else { return nil }
        return calendar.date(from: DateComponents(year: parts[0], month: parts[1], day: parts[2], hour: 12))
    }

    private static func formatted(_ iso: String, _ template: String, _ locale: Locale) -> String {
        guard let date = day(iso.count == 7 ? iso + "-01" : iso) else { return iso }
        let formatter = DateFormatter()
        formatter.locale = locale
        formatter.calendar = calendar
        formatter.setLocalizedDateFormatFromTemplate(template)
        return formatter.string(from: date)
    }

    /// "Sun 20 Dec".
    static func dayMonth(_ iso: String, _ locale: Locale) -> String { formatted(iso, "EEEdMMM", locale) }
    /// "20 Dec".
    static func shortDay(_ iso: String, _ locale: Locale) -> String { formatted(iso, "dMMM", locale) }
    /// "20 Dec 2027", for a day in another year.
    static func shortDayYear(_ iso: String, _ locale: Locale) -> String {
        guard let date = day(iso) else { return iso }
        let formatter = DateFormatter()
        formatter.locale = locale
        formatter.calendar = calendar
        formatter.setLocalizedDateFormatFromTemplate("dMMMy")
        // Where the locale's own calendar is another one, the pattern names the era ("2027 AD"): the year alone is meant.
        formatter.dateFormat = formatter.dateFormat.replacingOccurrences(of: "G", with: "").trimmingCharacters(in: .whitespaces)
        return formatter.string(from: date)
    }

    /// Whole days from one day to another: 1 from today to tomorrow, whatever the hours.
    static func days(from: Date, to: Date) -> Int {
        calendar.dateComponents([.day], from: calendar.startOfDay(for: from), to: calendar.startOfDay(for: to)).day ?? 0
    }

    static func adding(_ days: Int, to date: Date) -> Date {
        calendar.date(byAdding: .day, value: days, to: date) ?? date.addingTimeInterval(Double(days) * 86_400)
    }

    /// "SUN" over "20", for Coming up's date tiles.
    static func weekday(_ iso: String, _ locale: Locale) -> String { formatted(iso, "EEE", locale).uppercased(with: locale) }
    static func dayNumber(_ iso: String) -> String { iso.count >= 10 ? String(Int(iso.suffix(2)) ?? 0) : "" }
    /// "December".
    static func monthName(_ iso: String, _ locale: Locale) -> String { formatted(iso, "LLLL", locale) }

    /// The next midnights after `date`, for timeline entries.
    static func midnights(after date: Date, count: Int) -> [Date] {
        var out: [Date] = []
        var next = calendar.startOfDay(for: date)
        for _ in 0..<count {
            next = calendar.date(byAdding: .day, value: 1, to: next) ?? next.addingTimeInterval(86_400)
            out.append(next)
        }
        return out
    }
}

// MARK: - Links

/// `urbudget://open/<place>`: where every tap on a widget goes (the app's AppActions routes them).
enum WidgetLink {
    static func make(_ place: String, _ query: [String: String] = [:]) -> URL {
        var parts = URLComponents()
        parts.scheme = "urbudget"
        parts.host = "open"
        parts.path = "/" + place
        let items = query.filter { !$0.value.isEmpty }.sorted { $0.key < $1.key }.map { URLQueryItem(name: $0.key, value: $0.value) }
        if !items.isEmpty { parts.queryItems = items }
        return parts.url ?? URL(string: "urbudget://open/budget")!
    }

    static let budget = make("budget")
    static let unassigned = make("unassigned")
    static let scheduled = make("scheduled")
    static let uncategorized = make("uncategorized")
    static let reports = make("reports")
    static let settings = make("widgets")
    static func category(_ id: String) -> URL { make("category", ["id": id]) }
    static func cover(_ id: String, amount: Int64) -> URL { make("cover", ["id": id, "amount": String(amount)]) }
    static func assign(_ id: String, amount: Int64) -> URL { make("assign", ["id": id, "amount": String(amount)]) }
    static let accounts = make("accounts")
    static func account(_ id: String) -> URL { make("account", ["id": id]) }
    static func transaction(_ id: String) -> URL { make("transaction", ["id": id]) }
    /// `amount` is cents, for the editor to open with it typed.
    static func new(payee: String = "", category: String = "", account: String = "", amount: Int64 = 0) -> URL {
        make("new", ["payee": payee, "category": category, "account": account, "amount": amount > 0 ? String(amount) : ""])
    }
    /// `key`: this install's (`WidgetLinkKey`). It goes with a question, which the app then
    /// sends as it's tapped; a link that only opens a conversation or the camera carries none.
    static func assistant(ask: String = "", thread: String? = nil, receipt: Bool = false, key: String = "") -> URL {
        make("assistant", ["ask": ask, "thread": thread ?? "", "receipt": receipt ? "1" : "", "key": ask.isEmpty ? "" : key])
    }
}

/// What marks a question for the assistant as asked from one of this app's own widgets. Any app
/// or web page can open `urbudget://open/assistant?ask=…`, so the app sends a link's question for
/// the person only when the link carries this key; without it the words wait in the field for
/// them to send or not. A random token, made once per install and kept in the App Group's
/// defaults, which only the app and its widgets can read.
enum WidgetLinkKey {
    static let name = "widgets.link.key"

    /// The key, or "" until the app has made one.
    static func current(_ defaults: UserDefaults = WidgetGroup.defaults) -> String {
        defaults.string(forKey: name) ?? ""
    }

    /// Makes the key if there's none yet, and says whether it did. Only the app makes it: a
    /// widget drawn before then has links without one, so the app has the widgets drawn again.
    @discardableResult
    static func make(_ defaults: UserDefaults = WidgetGroup.defaults) -> Bool {
        guard current(defaults).isEmpty else { return false }
        let bytes = (0..<32).map { _ in UInt8.random(in: .min ... .max) }
        defaults.set(bytes.map { String(format: "%02x", $0) }.joined(), forKey: name)
        return true
    }

    /// Whether `key`, as a link carried it, is this install's.
    static func matches(_ key: String, _ defaults: UserDefaults = WidgetGroup.defaults) -> Bool {
        let own = current(defaults)
        return !own.isEmpty && key == own
    }
}

/// A `urbudget://open/…` link, read.
enum WidgetRoute: Equatable {
    case budget, unassigned, scheduled, uncategorized, reports, widgets, accounts
    case category(String)
    case account(String)
    case transaction(String)
    case cover(String, amount: Int64)
    case assign(String, amount: Int64)
    case new(payee: String, category: String, account: String, amount: Int64 = 0)
    /// `key`: what the link carried as this install's key (`WidgetLinkKey`), or "".
    case assistant(ask: String, thread: String, receipt: Bool, key: String)

    init?(_ url: URL) {
        guard url.scheme?.lowercased() == "urbudget", url.host?.lowercased() == "open" else { return nil }
        let query = Dictionary(URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems?.map { ($0.name, $0.value ?? "") } ?? [],
                               uniquingKeysWith: { first, _ in first })
        let value = { (key: String) in query[key] ?? "" }
        let amount = Int64(value("amount")) ?? 0
        switch url.path.trimmingCharacters(in: CharacterSet(charactersIn: "/")) {
        case "budget": self = .budget
        case "unassigned": self = .unassigned
        case "scheduled": self = .scheduled
        case "uncategorized": self = .uncategorized
        case "reports": self = .reports
        case "widgets": self = .widgets
        case "accounts": self = .accounts
        case "account": guard !value("id").isEmpty else { return nil }; self = .account(value("id"))
        case "transaction": guard !value("id").isEmpty else { return nil }; self = .transaction(value("id"))
        case "category": guard !value("id").isEmpty else { return nil }; self = .category(value("id"))
        case "cover": guard !value("id").isEmpty else { return nil }; self = .cover(value("id"), amount: amount)
        case "assign": guard !value("id").isEmpty else { return nil }; self = .assign(value("id"), amount: amount)
        case "new": self = .new(payee: value("payee"), category: value("category"), account: value("account"), amount: max(0, amount))
        case "assistant": self = .assistant(ask: value("ask"), thread: value("thread"), receipt: value("receipt") == "1", key: value("key"))
        default: return nil
        }
    }
}

// MARK: - Colours

/// UrBudget's colours (UI/Theme.swift), for the widgets, which don't have the app's theme.
extension Color {
    static func widget(light: UInt32, dark: UInt32) -> Color {
        Color(UIColor { traits in
            let value = traits.userInterfaceStyle == .dark ? dark : light
            return UIColor(red: CGFloat((value >> 16) & 0xFF) / 255, green: CGFloat((value >> 8) & 0xFF) / 255,
                           blue: CGFloat(value & 0xFF) / 255, alpha: 1)
        })
    }

    static let wgAccent = widget(light: 0x0068DA, dark: 0x5B93FF)
    static let wgPositive = widget(light: 0x197A35, dark: 0x56C67F)
    static let wgNegative = widget(light: 0xCC2229, dark: 0xFF8077)
    static let wgWarning = widget(light: 0xAD4F00, dark: 0xE2B44A)
    static let wgAttention = widget(light: 0xFFCC00, dark: 0xE2B44A)
    static let wgOnAttention = widget(light: 0x1D1D1F, dark: 0x14161A)
    static let wgZero = widget(light: 0xE9E9EE, dark: 0x252A3C)
    static let wgOnSolid = widget(light: 0xFFFFFF, dark: 0x0C0E18)
    static let wgSurface = widget(light: 0xFFFFFF, dark: 0x171A28)
    static let wgBand = widget(light: 0xF2F2F7, dark: 0x1D2133)
    static let wgBrand = widget(light: 0x6D4AE8, dark: 0xA88FFF)
    static let wgBrandSoft = widget(light: 0xEFEBFD, dark: 0x2A2150)
    static let wgAccentSoft = widget(light: 0xE8F1FE, dark: 0x1B2944)
    /// A day spent under its share (No-spend days): a colour of its own, since the accent thinned
    /// out was nearly the grey of the days to come in the dark.
    static let wgAccentMid = widget(light: 0xA9CBF4, dark: 0x4064AE)
    /// A day spent over its share: the attention yellow, deeper in the light, where a small dot of it was lost on white.
    static let wgOverDay = widget(light: 0xF0A800, dark: 0xE2B44A)
    static let wgText = widget(light: 0x1D1D1F, dark: 0xE5E8EC)
    static let wgMuted = widget(light: 0x65656C, dark: 0x8C91A7)

    /// The Available pill's fill for a status (CategoryStatus).
    static func wgStatus(_ status: String) -> Color {
        switch status {
        case "positive": return .wgPositive
        case "underfunded", "credit": return .wgWarning
        case "negative": return .wgNegative
        default: return .wgZero
        }
    }
}

extension WidgetNudge.Tone {
    var ink: Color {
        switch self {
        case .negative: return .wgNegative
        case .warning: return .wgWarning
        case .attention: return .wgOnAttention
        case .accent: return .wgAccent
        case .brand: return .wgBrand
        case .positive: return .wgPositive
        }
    }

    var soft: Color {
        switch self {
        case .negative: return .wgNegative.opacity(0.14)
        case .warning: return .wgWarning.opacity(0.16)
        case .attention: return .wgAttention
        case .accent: return .wgAccentSoft
        case .brand: return .wgBrandSoft
        case .positive: return .wgPositive.opacity(0.14)
        }
    }
}

// MARK: - Sample

/// The example budget of the proposal's mockups: the widget gallery's preview, and tests.
enum WidgetSample {
    static func file(language: String = "en", today: String = "2026-12-17") -> WidgetFile {
        func category(_ id: String, _ name: String, _ group: String, assigned: Int64, available: Int64, status: String,
                      needed: Int64 = 0, spentWeek: Int64 = 0, purchases: Int = 4, runsOut: String? = nil,
                      spentToday: Int64 = 0, everyday: Bool = false, target: (required: Int64, funded: Int64)? = nil) -> WidgetSnapshot.Category {
            let spent = max(0, assigned - available)
            return WidgetSnapshot.Category(id: id, name: name, group: group, hidden: false, payment: false, assigned: assigned,
                                           activity: -spent, available: available, status: status, needed: needed,
                                           progress: target.map { Int($0.funded * 100 / max(1, $0.required)) },
                                           daily: available > 0 ? available / 15 : nil, spent: spent, spentWeek: spentWeek,
                                           purchases: purchases, runsOut: runsOut, spentToday: spentToday, everyday: everyday,
                                           targetRequired: target?.required ?? 0, targetFunded: target?.funded ?? 0)
        }
        let sampleNames: [String: [String: String]] = [
            "es": [
                "Groceries": "Supermercado", "Everyday": "Diario", "Dining out": "Restaurantes",
                "Coffee": "Café", "Mobile plan": "Plan móvil", "Bills": "Facturas",
                "Fuel": "Combustible", "Gifts": "Regalos", "Saving": "Ahorro",
                "Checking": "Cuenta corriente", "Savings": "Ahorros", "Credit card": "Tarjeta de crédito",
                "Salary": "Salario", "Corner Café": "Café de la Esquina", "Fresh Market": "Mercado Fresco",
                "Lunch spot": "Restaurante", "Fuel stop": "Gasolinera", "Home": "Hogar",
                "Streaming": "Streaming", "Car insurance": "Seguro de auto", "Rent": "Alquiler",
                "Investments": "Inversiones",
            ],
            "de": [
                "Groceries": "Lebensmittel", "Everyday": "Alltag", "Dining out": "Ausgehen",
                "Coffee": "Kaffee", "Mobile plan": "Mobilfunk", "Bills": "Rechnungen",
                "Fuel": "Tanken", "Gifts": "Geschenke", "Saving": "Sparen",
                "Checking": "Girokonto", "Savings": "Sparkonto", "Credit card": "Kreditkarte",
                "Salary": "Gehalt", "Corner Café": "Eck-Café", "Fresh Market": "Frischemarkt",
                "Lunch spot": "Mittagstisch", "Fuel stop": "Tankstelle", "Home": "Zuhause",
                "Streaming": "Streaming", "Car insurance": "Kfz-Versicherung", "Rent": "Miete",
                "Investments": "Anlagen",
            ],
            "fr": [
                "Groceries": "Courses", "Everyday": "Quotidien", "Dining out": "Restaurants",
                "Coffee": "Café", "Mobile plan": "Forfait mobile", "Bills": "Factures",
                "Fuel": "Carburant", "Gifts": "Cadeaux", "Saving": "Épargne",
                "Checking": "Compte courant", "Savings": "Épargne", "Credit card": "Carte de crédit",
                "Salary": "Salaire", "Corner Café": "Café du Coin", "Fresh Market": "Marché Frais",
                "Lunch spot": "Déjeuner", "Fuel stop": "Station-service", "Home": "Maison",
                "Streaming": "Streaming", "Car insurance": "Assurance auto", "Rent": "Loyer",
                "Investments": "Investissements",
            ],
            "pt-BR": [
                "Groceries": "Mercado", "Everyday": "Dia a dia", "Dining out": "Restaurantes",
                "Coffee": "Café", "Mobile plan": "Plano de celular", "Bills": "Contas",
                "Fuel": "Combustível", "Gifts": "Presentes", "Saving": "Poupança",
                "Checking": "Conta corrente", "Savings": "Poupança", "Credit card": "Cartão de crédito",
                "Salary": "Salário", "Corner Café": "Café da Esquina", "Fresh Market": "Mercado Fresco",
                "Lunch spot": "Almoço", "Fuel stop": "Posto de combustível", "Home": "Casa",
                "Streaming": "Streaming", "Car insurance": "Seguro do carro", "Rent": "Aluguel",
                "Investments": "Investimentos",
            ],
            "ja": [
                "Groceries": "食料品", "Everyday": "日常", "Dining out": "外食",
                "Coffee": "コーヒー", "Mobile plan": "携帯料金", "Bills": "固定費",
                "Fuel": "ガソリン", "Gifts": "プレゼント", "Saving": "貯蓄",
                "Checking": "普通預金", "Savings": "貯蓄預金", "Credit card": "クレジットカード",
                "Salary": "給与", "Corner Café": "角のカフェ", "Fresh Market": "フレッシュマート",
                "Lunch spot": "ランチ", "Fuel stop": "ガソリンスタンド", "Home": "家計",
                "Streaming": "動画配信", "Car insurance": "自動車保険", "Rent": "家賃",
                "Investments": "投資",
            ],
            "ko": [
                "Groceries": "식료품", "Everyday": "일상", "Dining out": "외식",
                "Coffee": "커피", "Mobile plan": "통신비", "Bills": "고정비",
                "Fuel": "주유", "Gifts": "선물", "Saving": "저축",
                "Checking": "입출금 계좌", "Savings": "저축 계좌", "Credit card": "신용카드",
                "Salary": "급여", "Corner Café": "코너 카페", "Fresh Market": "프레시 마켓",
                "Lunch spot": "점심 식당", "Fuel stop": "주유소", "Home": "가계",
                "Streaming": "스트리밍", "Car insurance": "자동차 보험", "Rent": "월세",
                "Investments": "투자",
            ],
            "it": [
                "Groceries": "Spesa", "Everyday": "Quotidiano", "Dining out": "Ristoranti",
                "Coffee": "Caffè", "Mobile plan": "Piano mobile", "Bills": "Bollette",
                "Fuel": "Carburante", "Gifts": "Regali", "Saving": "Risparmio",
                "Checking": "Conto corrente", "Savings": "Risparmio", "Credit card": "Carta di credito",
                "Salary": "Stipendio", "Corner Café": "Bar all'Angolo", "Fresh Market": "Mercato Fresco",
                "Lunch spot": "Pranzo", "Fuel stop": "Distributore", "Home": "Casa",
                "Streaming": "Streaming", "Car insurance": "Assicurazione auto", "Rent": "Affitto",
                "Investments": "Investimenti",
            ],
            "tr": [
                "Groceries": "Market", "Everyday": "Günlük", "Dining out": "Dışarıda yemek",
                "Coffee": "Kahve", "Mobile plan": "Mobil tarife", "Bills": "Faturalar",
                "Fuel": "Yakıt", "Gifts": "Hediyeler", "Saving": "Birikim",
                "Checking": "Vadesiz hesap", "Savings": "Tasarruf hesabı", "Credit card": "Kredi kartı",
                "Salary": "Maaş", "Corner Café": "Köşe Kafe", "Fresh Market": "Taze Market",
                "Lunch spot": "Öğle yemeği", "Fuel stop": "Akaryakıt", "Home": "Ev",
                "Streaming": "Yayın", "Car insurance": "Araç sigortası", "Rent": "Kira",
                "Investments": "Yatırımlar",
            ],
            "pl": [
                "Groceries": "Zakupy spożywcze", "Everyday": "Codzienne", "Dining out": "Jedzenie na mieście",
                "Coffee": "Kawa", "Mobile plan": "Abonament", "Bills": "Rachunki",
                "Fuel": "Paliwo", "Gifts": "Prezenty", "Saving": "Oszczędności",
                "Checking": "Konto osobiste", "Savings": "Konto oszczędnościowe", "Credit card": "Karta kredytowa",
                "Salary": "Wynagrodzenie", "Corner Café": "Kawiarnia za Rogiem", "Fresh Market": "Świeży Rynek",
                "Lunch spot": "Obiad", "Fuel stop": "Stacja paliw", "Home": "Dom",
                "Streaming": "Streaming", "Car insurance": "Ubezpieczenie auta", "Rent": "Czynsz",
                "Investments": "Inwestycje",
            ],
            "ru": [
                "Groceries": "Продукты", "Everyday": "Повседневные", "Dining out": "Кафе и рестораны",
                "Coffee": "Кофе", "Mobile plan": "Мобильная связь", "Bills": "Счета",
                "Fuel": "Топливо", "Gifts": "Подарки", "Saving": "Сбережения",
                "Checking": "Текущий счёт", "Savings": "Накопительный счёт", "Credit card": "Кредитная карта",
                "Salary": "Зарплата", "Corner Café": "Кофейня на углу", "Fresh Market": "Свежий рынок",
                "Lunch spot": "Обед", "Fuel stop": "АЗС", "Home": "Дом",
                "Streaming": "Стриминг", "Car insurance": "Автострахование", "Rent": "Аренда",
                "Investments": "Инвестиции",
            ],
            "zh-Hans": [
                "Groceries": "日常采购", "Everyday": "日常", "Dining out": "外出就餐",
                "Coffee": "咖啡", "Mobile plan": "话费套餐", "Bills": "账单",
                "Fuel": "油费", "Gifts": "礼物", "Saving": "储蓄",
                "Checking": "活期账户", "Savings": "储蓄账户", "Credit card": "信用卡",
                "Salary": "薪资", "Corner Café": "街角咖啡", "Fresh Market": "生鲜超市",
                "Lunch spot": "午餐", "Fuel stop": "加油站", "Home": "家庭",
                "Streaming": "流媒体", "Car insurance": "车险", "Rent": "房租",
                "Investments": "投资",
            ],
            "zh-Hant": [
                "Groceries": "日常採買", "Everyday": "日常", "Dining out": "外食",
                "Coffee": "咖啡", "Mobile plan": "電信費", "Bills": "帳單",
                "Fuel": "油資", "Gifts": "禮物", "Saving": "儲蓄",
                "Checking": "活期存款", "Savings": "儲蓄帳戶", "Credit card": "信用卡",
                "Salary": "薪資", "Corner Café": "街角咖啡", "Fresh Market": "生鮮超市",
                "Lunch spot": "午餐", "Fuel stop": "加油站", "Home": "家庭",
                "Streaming": "影音串流", "Car insurance": "汽車保險", "Rent": "房租",
                "Investments": "投資",
            ],
        ]
        let arabic = language == "ar"
        let localized = sampleNames[language]
        let n = { (en: String, ar: String) in arabic ? ar : localized?[en] ?? en }
        let categories = [
            category("groceries", n("Groceries", "البقالة"), n("Everyday", "يومي"), assigned: 60000, available: 18765, status: "positive",
                     spentWeek: 10235, runsOut: "2026-12-24", everyday: true),
            category("dining", n("Dining out", "المطاعم"), n("Everyday", "يومي"), assigned: 25000, available: 9600, status: "positive", spentWeek: 15400,
                     spentToday: 725, everyday: true),
            category("coffee", n("Coffee", "القهوة"), n("Everyday", "يومي"), assigned: 6000, available: -1240, status: "negative", spentWeek: 2840,
                     spentToday: 475, everyday: true),
            category("phone", n("Mobile plan", "باقة الهاتف"), n("Bills", "الفواتير"), assigned: 5000, available: 5000, status: "underfunded", needed: 1500, purchases: 0,
                     target: (6500, 5000)),
            category("fuel", n("Fuel", "الوقود"), n("Everyday", "يومي"), assigned: 16000, available: 3820, status: "positive", spentWeek: 4500, everyday: true),
            category("gifts", n("Gifts", "الهدايا"), n("Saving", "ادخار"), assigned: 20000, available: 14000, status: "positive", purchases: 1,
                     spentToday: 6400, target: (20000, 20000)),
        ]
        // Seven days with nothing spent: three in a row early on, and the last two just before today.
        var days: [Int64] = []
        var total: Int64 = 0
        for amount in [4200, 1800, 6500, 0, 0, 0, 9000, 2500, 11000, 0, 5500, 4800, 0, 9500, 0, 0, 7600] as [Int64] {
            total += amount
            days.append(total)
        }
        let checking = n("Checking", "الحساب الجاري"), savings = n("Savings", "التوفير"), card = n("Credit card", "البطاقة الائتمانية")
        let salary = n("Salary", "الراتب"), cafe = n("Corner Café", "مقهى الزاوية"), market = n("Fresh Market", "السوق الطازج")
        let lunch = n("Lunch spot", "مطعم الغداء"), fuelStop = n("Fuel stop", "محطة الوقود"), phone = n("Mobile plan", "باقة الهاتف")
        func recent(_ id: String, _ date: String, _ payee: String, _ amount: Int64, _ account: String, category: String? = nil,
                    transfer: String? = nil) -> WidgetSnapshot.Recent {
            WidgetSnapshot.Recent(id: id, date: date, payee: payee, amount: amount, accountId: "checking", accountName: account,
                                  categoryName: category, transferAccount: transfer, split: false)
        }
        func due(_ date: String, _ payee: String, _ amount: Int64, income: Bool = false, short: Bool = false) -> WidgetSnapshot.Due {
            WidgetSnapshot.Due(date: date, payee: payee, amount: amount, income: income, short: short)
        }
        let snapshot = WidgetSnapshot(
            today: today, month: String(today.prefix(7)), daysInMonth: 31, daysLeft: 15, name: n("Home", "المنزل"), currency: "USD",
            readyToAssign: 24000, needsCategory: 3, assigned: 482000, activity: -310400, available: 171600,
            spending: .init(assigned: 160000, spent: total, days: days, today: 7600, average: 4100), categories: categories,
            upcoming: [
                .init(scheduleId: "s1", date: "2026-12-20", payee: n("Mobile plan", "باقة الهاتف"), amount: 6500, categoryId: "phone",
                      categoryName: n("Mobile plan", "باقة الهاتف"), status: "short", short: 1500),
                .init(scheduleId: "s2", date: "2026-12-21", payee: n("Streaming", "البث"), amount: 1199, categoryId: "dining",
                      categoryName: n("Dining out", "المطاعم"), status: "funded", short: 0),
                .init(scheduleId: "s3", date: "2026-12-28", payee: n("Car insurance", "تأمين السيارة"), amount: 14200, categoryId: "gifts",
                      categoryName: nil, status: "funded", short: 0),
                .init(scheduleId: "s4", date: "2027-01-01", payee: n("Rent", "الإيجار"), amount: 145000, categoryId: "rent",
                      categoryName: nil, status: "later", short: 0),
            ],
            payees: [
                .init(payee: n("Corner Café", "مقهى الزاوية"), accountId: "checking", categoryId: "coffee", categoryName: n("Coffee", "القهوة"), amount: 475, count: 9),
                .init(payee: n("Fresh Market", "السوق الطازج"), accountId: "checking", categoryId: "groceries", categoryName: n("Groceries", "البقالة"), amount: 8420, count: 6),
                .init(payee: n("Fuel stop", "محطة الوقود"), accountId: "card", categoryId: "fuel", categoryName: n("Fuel", "الوقود"), amount: 4500, count: 4),
            ],
            nudges: [
                .init(kind: "overspent", categoryId: "coffee", name: n("Coffee", "القهوة"), amount: 1240, coverable: true),
                .init(kind: "billShort", categoryId: "phone", name: n("Mobile plan", "باقة الهاتف"), amount: 1500, date: "2026-12-20",
                      payee: n("Mobile plan", "باقة الهاتف"), scheduleId: "s1"),
                .init(kind: "needsCategory", count: 3, payees: [n("Fresh Market", "السوق الطازج"), n("Fuel stop", "محطة الوقود")]),
                .init(kind: "runningOut", categoryId: "groceries", name: n("Groceries", "البقالة"), date: "2026-12-24", pace: 2426, daily: 1251),
            ],
            accounts: [
                .init(id: "checking", name: checking, kind: "cash", onBudget: true, balance: 248650),
                .init(id: "savings", name: savings, kind: "cash", onBudget: true, balance: 560000),
                .init(id: "card", name: card, kind: "credit", onBudget: true, balance: -38420),
                .init(id: "invest", name: n("Investments", "الاستثمارات"), kind: "tracking", onBudget: false, balance: 1250000),
            ],
            cash: 770230, netWorth: 2020230, runway: 187,
            recent: [
                recent("r1", "2026-12-17", cafe, -475, checking, category: n("Coffee", "القهوة")),
                recent("r2", "2026-12-17", n("Gift shop", "متجر الهدايا"), -6400, card, category: n("Gifts", "الهدايا")),
                recent("r3", "2026-12-17", lunch, -725, checking, category: n("Dining out", "المطاعم")),
                recent("r4", "2026-12-14", market, -8420, checking, category: n("Groceries", "البقالة")),
                recent("r5", "2026-12-14", salary, 320000, checking),
                recent("r6", "2026-12-12", fuelStop, -4500, card, category: n("Fuel", "الوقود")),
                recent("r7", "2026-12-12", "", -50000, checking, transfer: savings),
                recent("r8", "2026-12-11", n("Streaming", "البث"), -1199, card, category: n("Dining out", "المطاعم")),
            ],
            income: .init(date: "2026-12-31", payee: salary, amount: 320000, scheduleId: "pay", estimated: false),
            agenda: [
                due("2026-12-20", phone, 6500, short: true),
                due("2026-12-21", n("Streaming", "البث"), 1199),
                due("2026-12-28", n("Car insurance", "تأمين السيارة"), 14200),
                due("2026-12-31", salary, 320000, income: true),
                due("2027-01-01", n("Rent", "الإيجار"), 145000),
                due("2027-01-05", n("Internet", "الإنترنت"), 5900),
                due("2027-01-12", n("Gym", "النادي الرياضي"), 3500),
                due("2027-01-15", salary, 320000, income: true),
                due("2027-01-20", phone, 6500),
            ],
            usuals: [
                .init(payee: cafe, amount: 475, accountId: "checking", categoryId: "coffee", categoryName: n("Coffee", "القهوة"), count: 9),
                .init(payee: lunch, amount: 1250, accountId: "checking", categoryId: "dining", categoryName: n("Dining out", "المطاعم"), count: 6),
                .init(payee: fuelStop, amount: 4500, accountId: "card", categoryId: "fuel", categoryName: n("Fuel", "الوقود"), count: 4),
                .init(payee: n("Bakery", "المخبز"), amount: 620, accountId: "checking", categoryId: "groceries", categoryName: n("Groceries", "البقالة"), count: 3),
            ],
            // The engine's order for these categories (widgets.rs `attention_order`).
            attention: ["coffee", "phone", "dining", "groceries", "fuel", "gifts"])
        return WidgetFile(writtenAt: Date().timeIntervalSince1970, language: language, format: WidgetFormat(), snapshot: snapshot,
                          assistant: WidgetAssistant(connected: true, waiting: .init(count: 2, threadId: "t1", titles: [n("Move money to Coffee", "نقل المال إلى القهوة"), n("Categorize 3 transactions", "تصنيف 3 معاملات")]),
                                                     note: .init(text: n("You spent $318, $42 less than a usual week. Coffee went over; Dining out still has $96 for 15 days.",
                                                                         "أنفقت 318$، أقل بـ42$ من أسبوع معتاد. تجاوزت القهوة ميزانيتها، وما زال في المطاعم 96$ لـ15 يومًا."),
                                                                 threadId: "t2", writtenAt: (WidgetDates.day("2026-12-13") ?? Date()).timeIntervalSince1970)))
    }

    /// 17 December 2026 at noon, the sample's day.
    static var date: Date { WidgetDates.day("2026-12-17") ?? Date() }
}
