import SwiftUI

/// The optional guide for people new to envelope budgeting (docs/plans/learn-the-method.md and
/// learn-the-method-2.md): Learn's lessons, glossary and practice, the tours of the main pages, one
/// tip at a time on Budget, How it adds up, the first month and the weekly check-in. What they say,
/// and when, is the engine's (guide.rs and guide/), as on desktop and Android; this is what the app
/// decides and keeps itself.
enum Guide {
    /// The tips seen on this device, their ids comma-separated.
    static let seenKey = "guide.seen"
    /// The switch in Settings: tips show unless it's "off".
    static let tipsKey = "guide.tips"
    /// The lessons whose last step has been shown on this device.
    static let lessonsKey = "guide.lessons"
    /// The practice budget's library id, and the one to go back to when practice is left.
    static let practiceKey = "guide.practice"
    static let practiceFromKey = "guide.practiceFrom"
    /// The practice tasks done.
    static let tasksKey = "guide.tasks"
    /// The weekly check-in reminder: "on" or off.
    static let reminderKey = "guide.reminder"
    /// The forms whose tour has started on this device ("transaction", "account", "target"): each
    /// starts by itself only the once.
    static let formsKey = "guide.forms"

    /// The first month's milestones done, the ticks the app recorded ("accounts", "moved"), and
    /// whether the card was hidden. Kept for each budget (`budgetKey`): one budget's first month
    /// isn't another's, as the getting-started steps before it were kept.
    static func milestonesKey(_ budget: String) -> String { "guide.milestones.\(budget)" }
    static func ticksKey(_ budget: String) -> String { "guide.ticks.\(budget)" }
    static func journeyHiddenKey(_ budget: String) -> String { "guide.journeyHidden.\(budget)" }

    /// The ids in a kept list, in the order they were added, from what's kept.
    static func seen(_ stored: String?) -> [String] {
        var ids: [String] = []
        for part in (stored ?? "").split(separator: ",") {
            let id = part.trimmingCharacters(in: .whitespaces)
            if !id.isEmpty && !ids.contains(id) { ids.append(id) }
        }
        return ids
    }

    /// What's kept once `id` is in the list too.
    static func marking(_ id: String, seen stored: String?) -> String {
        let ids = seen(stored)
        return (ids.contains(id) || id.isEmpty ? ids : ids + [id]).joined(separator: ",")
    }

    /// Adds `id` to the list kept under `key` in `defaults`.
    static func mark(_ id: String, in key: String, defaults: UserDefaults = .standard) {
        let next = marking(id, seen: defaults.string(forKey: key))
        if next != defaults.string(forKey: key) { defaults.set(next, forKey: key) }
    }

    /// Takes `id` back out of the list kept under `key`: what it was marked for didn't happen.
    static func unmark(_ id: String, in key: String, defaults: UserDefaults = .standard) {
        let ids = seen(defaults.string(forKey: key))
        if ids.contains(id) { defaults.set(ids.filter { $0 != id }.joined(separator: ","), forKey: key) }
    }

    /// Whether tips show: on unless the switch says "off".
    static func tipsOn(_ stored: String?) -> Bool { stored != "off" }

    /// Whether Budget asks for a tip at all: only on today's month, with the switch on.
    static func asksForTip(month: String, currentMonth: String, tipsOn: Bool) -> Bool {
        tipsOn && month == currentMonth
    }

    /// A sentence from the engine with its amounts and months filled in: `{amount}`, `{amount2}` and
    /// `{amount3}` as money in the budget's format, in bold, and `{month}` and `{month2}` as month
    /// names. A `{month}` with no months is `shown`, the month on screen (a tip's). A placeholder
    /// with nothing to fill it is left as it is.
    static func phrase(_ text: String, amounts: [Int64], months: [String], shown: String? = nil,
                       money: (Int64) -> String, monthName: (String) -> String) -> AttributedString {
        var out = AttributedString()
        var rest = Substring(text)
        while let open = rest.firstIndex(of: "{") {
            out += AttributedString(String(rest[..<open]))
            guard let close = rest[open...].firstIndex(of: "}") else { rest = rest[open...]; break }
            let name = String(rest[rest.index(after: open)..<close])
            let token = String(rest[open...close])
            rest = rest[rest.index(after: close)...]
            let amountAt = ["amount": 0, "amount2": 1, "amount3": 2][name]
            let monthAt = ["month": 0, "month2": 1][name]
            if let index = amountAt, amounts.indices.contains(index) {
                var figure = AttributedString(AppLanguage.leftToRight(money(amounts[index])))
                figure.inlinePresentationIntent = .stronglyEmphasized
                out += figure
            } else if let index = monthAt, months.indices.contains(index) {
                out += AttributedString(monthName(months[index]))
            } else if monthAt == 0, months.isEmpty, let shown {
                out += AttributedString(monthName(shown))
            } else {
                out += AttributedString(token)
            }
        }
        out += AttributedString(String(rest))
        return out
    }

    /// The tour's stops whose controls are on screen, in `order`: most of the control inside
    /// `visible`. A stop whose control isn't there (no categories yet) is left out.
    static func keptStops(_ frames: [GuideStop: CGRect], visible: CGRect, order: [GuideStop] = GuideStop.budget) -> [GuideStop] {
        order.filter { stop in
            guard let frame = frames[stop], frame.width >= 1, frame.height >= 1 else { return false }
            let shown = frame.intersection(visible)
            return !shown.isNull && shown.width * shown.height >= 0.6 * frame.width * frame.height
        }
    }

    /// The urbudget.app page a tip's guide button opens. The phones open only the pages made for
    /// them, without the site's navigation, checkout or account links (web/README.md); any other
    /// page opens the app's guide, which covers it.
    static func sitePath(_ path: String?) -> String {
        let made = [AppGuide.path, "/privacy/app/"]
        guard let path, made.contains(where: { path.hasPrefix($0) }) else { return AppGuide.path }
        return path
    }

    /// The seen tips to tell the engine, with "minuteDone" once How budgeting works has been
    /// finished on this device (its last step reached, from the first screen or anywhere): the
    /// welcome then offers the tour first and the method again second.
    static func tipSeen(_ seen: [String], lessons: [String]) -> [String] {
        lessons.contains("minute") && !seen.contains("minuteDone") ? seen + ["minuteDone"] : seen
    }

    /// The engine's request for the tip a budget is at on `month`.
    static func tipParams(month: String, today: String, seen: [String]) -> JSON {
        ["month": .string(month), "today": .string(today), "seen": JSON(seen)]
    }

    /// The cards of the engine's `guideLesson` reply, or of a lesson in `guideLearn`'s.
    static func cards(_ reply: JSON) -> [GuideCard] {
        reply.rows("cards").map { card in
            GuideCard(id: card.text("id"), title: card.text("title"), text: card.text("text"),
                      rows: card.rows("rows").map(GuideRow.init), total: card["total"].isObject ? GuideRow(card["total"]) : nil)
        }
    }

    static func action(_ value: JSON) -> GuideTip.Action? {
        value.isObject && !value.text("kind").isEmpty ? GuideTip.Action(kind: value.text("kind"), label: value.text("label")) : nil
    }

    private static func optional(_ reply: JSON, _ key: String) -> String? {
        reply.text(key).isEmpty ? nil : reply.text(key)
    }

    /// The tip of the engine's `guideTip` reply; none for null.
    static func tip(_ reply: JSON) -> GuideTip? {
        guard reply.isObject, !reply.text("id").isEmpty else { return nil }
        var amounts = reply["amounts"].array.map(\.int)
        // The first version's engines gave one `amount`.
        if amounts.isEmpty, reply.has("amount"), !reply["amount"].isNull { amounts = [reply.long("amount")] }
        return GuideTip(id: reply.text("id"), title: reply.text("title"), text: reply.text("text"),
                        action: action(reply["action"]) ?? GuideTip.Action(kind: "done", label: String(localized: "Done")),
                        other: action(reply["other"]), amounts: amounts, months: reply["months"].array.map(\.string),
                        categoryId: optional(reply, "categoryId"), accountId: optional(reply, "accountId"),
                        lesson: optional(reply, "lesson"), path: optional(reply, "path"))
    }

    /// The method in five cards, in the language in use; none if the engine can't say.
    static func lesson() -> [GuideCard] {
        (try? NativeCore.engine("guideLesson")).map(cards) ?? []
    }

    // MARK: Learn

    /// Learn's lessons, glossary, tours and practice tasks (guide/content.rs), in the language in
    /// use: asked once, as the language holds for the life of the app.
    static func learn() -> GuideLearn? {
        if let kept = learnCache.withLock({ $0 }) { return kept }
        guard let reply = try? NativeCore.engine("guideLearn", params: ["platform": "ios"]) else { return nil }
        let learn = GuideLearn(reply)
        guard !learn.tracks.isEmpty else { return nil }
        learnCache.withLock { $0 = learn }
        return learn
    }
    private static let learnCache = GuideKept<GuideLearn?>(nil)

    /// What a page's help lists, by the engine's ids: its lessons, and the words on it. Ids this
    /// app's Learn doesn't have are left out where they're shown.
    static func pageLessons(_ page: String) -> [String] {
        switch page {
        case "budget": return ["minute", "numbers", "unassigned", "overspend", "bills", "targets", "weekly"]
        case "transactions": return ["adding", "importing", "income", "future", "repeating"]
        case "accounts": return ["accounts", "tracking", "reconcile", "cardDebt", "starting", "loans"]
        case "reports": return ["reports", "ahead"]
        default: return []
        }
    }

    static func pageTerms(_ page: String) -> [String] {
        switch page {
        case "budget": return ["unassigned", "assigned", "activity", "available", "carried", "overspent", "overspentCard", "payment",
                               "target", "needed", "underfunded", "quickAssign", "hidden"]
        case "transactions": return ["payee", "memo", "transfer", "income", "refund", "split", "cleared", "scheduled", "needsCategory"]
        case "accounts": return ["budgetAccount", "trackingAccount", "transfer", "cleared", "reconciled", "adjustment"]
        case "reports": return ["cashAge", "income", "trackingAccount"]
        default: return []
        }
    }

    /// The pages with a tour, in the tabs' order, as Learn lists them: each row goes to its tab,
    /// which starts the tour.
    static var tourPages: [(page: String, title: String, symbol: String)] {
        [("budget", String(localized: "Budget"), "square.grid.2x2"),
         ("transactions", String(localized: "Transactions"), "arrow.left.arrow.right"),
         ("accounts", String(localized: "Accounts"), "building.columns"),
         ("reports", String(localized: "Reports"), "chart.bar.xaxis")]
    }

    /// The glossary's terms matching what's typed: in the word or what it says, any case.
    static func search(_ terms: [GuideTerm], _ query: String) -> [GuideTerm] {
        let words = query.trimmingCharacters(in: .whitespaces)
        guard !words.isEmpty else { return terms }
        return terms.filter { $0.term.localizedCaseInsensitiveContains(words) || $0.text.localizedCaseInsensitiveContains(words) }
    }

    // MARK: Practice and the first month

    /// The practice task to show: the one picked, else the first not done, else the last.
    static func currentTask(_ order: [String], done: [String], picked: String?) -> String? {
        if let picked, order.contains(picked) { return picked }
        return order.first { !done.contains($0) } ?? order.last
    }

    /// The task after `id` that isn't done yet, going round to the start; none when all are done.
    static func nextTask(after id: String, _ order: [String], done: [String]) -> String? {
        guard let at = order.firstIndex(of: id) else { return order.first { !done.contains($0) } }
        let rest = order[(at + 1)...] + order[..<at]
        return rest.first { !done.contains($0) }
    }

    /// The journey with every milestone that was ever done still done (they never come undone),
    /// and what to keep: the ids done before and the ones done now.
    static func sticky(_ journey: GuideJourney, done stored: String?) -> (journey: GuideJourney, stored: String) {
        var kept = seen(stored)
        var journey = journey
        for index in journey.milestones.indices {
            let id = journey.milestones[index].id
            if journey.milestones[index].done {
                if !kept.contains(id) { kept.append(id) }
            } else if kept.contains(id) {
                journey.milestones[index].done = true
            }
        }
        return (journey, kept.joined(separator: ","))
    }

    /// The milestone the card offers next: the first not done.
    static func nextMilestone(_ journey: GuideJourney) -> GuideMilestone? {
        journey.milestones.first { !$0.done }
    }

    /// The engine's request for the first month: the ticks the app recorded ("accounts", "moved")
    /// and every milestone kept as done, which the engine counts as done too, so the summary
    /// comes once the five the card shows are done and a milestone doesn't come undone.
    static func journeyParams(today: String, ticks: [String], kept: String?) -> JSON {
        var all = ticks
        for id in seen(kept) where !all.contains(id) { all.append(id) }
        return ["today": .string(today), "ticks": JSON(all)]
    }

    /// Whether money went from one category to another (the first month's "The plan bent"), read
    /// from the budget's own log of moves: one that took from a category and gave to another,
    /// however it was made (Move money from a pill, a category, a tip's or the check-in's Cover,
    /// or the assistant), and on whichever device.
    static func movedBetweenCategories(_ budget: JSON) -> Bool {
        budget.rows("moneyMoves").contains { row in
            let changes = row.rows("changes").map { $0.long("amount") }
            return row.text("kind") == "move" && changes.contains { $0 < 0 } && changes.contains { $0 > 0 }
        }
    }

    /// The one guide card at the top of Budget: in practice, its task bar alone; otherwise a tip
    /// that's due, or else the first month (its card or its summary) or the note to add an
    /// account. Closing or acting on a tip brings the first month back.
    enum BudgetCard: Equatable { case practice, tip, firstMonth, setup, none }

    static func budgetCard(practice: Bool, tip: Bool, firstMonth: Bool, setup: Bool) -> BudgetCard {
        if practice { return .practice }
        if tip { return .tip }
        if firstMonth { return .firstMonth }
        return setup ? .setup : .none
    }

    /// Whether a check-in step has just become done: open before, done now.
    static func stepDone(_ id: String, was: GuideCheckin?, now: GuideCheckin?) -> Bool {
        guard let before = was?.steps.first(where: { $0.id == id }), let after = now?.steps.first(where: { $0.id == id }) else { return false }
        return !before.done && after.done
    }

    /// The first-month card offers the weekly check-in once money is in and has its jobs (from the
    /// third milestone on).
    static func offersCheckin(_ journey: GuideJourney) -> Bool {
        journey.milestones.prefix(2).allSatisfy(\.done)
    }

    // MARK: The forms' tours

    /// Whether a form's tour starts by itself as the form opens: the first time on this device,
    /// with tips on, when the guide opened the form (the first month's or the check-in's Add) or
    /// the practice budget is open. An ordinary open never starts it, so someone who has used the
    /// app for years sees nothing new unasked; the form's ? starts it any time.
    static func formTourStartsItself(_ form: String, guided: Bool, practice: Bool, tipsOn: Bool, seen: [String]) -> Bool {
        tipsOn && (guided || practice) && !seen.contains(form)
    }

    /// The same, with the tips' switch and the tours started as this device keeps them.
    static func formTourStartsItself(_ form: String, guided: Bool, practice: Bool, defaults: UserDefaults = .standard) -> Bool {
        if formTourLaunchStep != nil { return true }
        return formTourStartsItself(form, guided: guided, practice: practice, tipsOn: tipsOn(defaults.string(forKey: tipsKey)),
                                    seen: seen(defaults.string(forKey: formsKey)))
    }

    /// Debug builds start every form's tour as the form opens, at a stop (`-formTour 2`), for
    /// screenshots.
    #if DEBUG
    static let formTourLaunchStep: Int? = {
        let arguments = ProcessInfo.processInfo.arguments
        guard let index = arguments.firstIndex(of: "-formTour"), arguments.indices.contains(index + 1) else { return nil }
        return Int(arguments[index + 1])
    }()
    #else
    static let formTourLaunchStep: Int? = nil
    #endif

    /// The transaction form's stops, in the order it lays out their fields as it stands. The
    /// transfer's field is the payee's (a transfer is an account picked from the payee list); the
    /// category shows only while it needs one; a split's lines take the category's place, and
    /// otherwise Split's button is under Cleared; Cleared is a switch unless it's reconciled.
    static func transactionStops(splitting: Bool, needsCategory: Bool, clearable: Bool) -> [String] {
        var stops = ["amount", "payee", "transfer"]
        if needsCategory { stops.append(splitting ? "split" : "category") }
        if clearable { stops.append("cleared") }
        if needsCategory && !splitting { stops.append("split") }
        return stops
    }

    /// The account form's stops: Count in net worth shows only for a tracking account.
    static func accountStops(tracking: Bool) -> [String] {
        tracking ? ["type", "balance", "netWorth"] : ["type", "balance"]
    }

    /// The target form's stops, as it lays them out: the amount at the top, then the four kinds;
    /// how often it repeats for Set aside and Refill up to; and a due date where one shows (a
    /// repeat that isn't every month, a weekly target's day, Reach a balance by a date's date).
    static func targetStops(behaviour: String, cadence: Int, interval: Int, changes: Bool = false) -> [String] {
        let need = behaviour == "set" || behaviour == "refill"
        var stops = ["amount", "behavior"]
        if need { stops.append("repeat") }
        // Every repeating target has a due day or date (a monthly one, its day of the month).
        if need || behaviour == "TBD" { stops.append("due") }
        // A target that can change from a later month: its "Change from a later month…", under
        // the fields (Request 59).
        if changes { stops.append("changes") }
        return stops
    }

    /// The field a form's stop points at: its own, but for the transaction's transfer, which is
    /// the payee's.
    static func formField(_ form: String, _ stop: String) -> String {
        form == "transaction" && stop == "transfer" ? "payee" : stop
    }

    /// Where a field is: all its parts together (the direction and the amount, a picker's first
    /// and last choice), from where each part was last laid out; nil while none of it is.
    static func fieldFrame(_ frames: [String: CGRect], _ field: String) -> CGRect? {
        let parts = frames.filter { ($0.key == field || $0.key.hasPrefix(field + "#")) && $0.value.width >= 1 && $0.value.height >= 1 }
        guard let first = parts.first?.value else { return nil }
        return parts.values.reduce(first) { $0.union($1) }
    }

    /// A field as wide as the form's rows: from the leftmost to the rightmost edge of any field laid
    /// out, so a picker's choice (whose tick is beside it) or a button's label has the row's gap.
    static func acrossRows(_ field: CGRect, _ frames: [String: CGRect]) -> CGRect {
        let laid = frames.values.filter { $0.width >= 1 && $0.height >= 1 }
        guard let left = laid.map(\.minX).min(), let right = laid.map(\.maxX).max() else { return field }
        let minX = min(field.minX, left), maxX = max(field.maxX, right)
        return CGRect(x: minX, y: field.minY, width: maxX - minX, height: field.height)
    }
}

/// A lock around a value, for what's kept across threads (Learn, asked off the main thread).
final class GuideKept<Value>: @unchecked Sendable {
    private var value: Value
    private let lock = NSLock()
    init(_ value: Value) { self.value = value }
    func withLock<T>(_ body: (inout Value) -> T) -> T {
        lock.lock()
        defer { lock.unlock() }
        return body(&value)
    }
}

/// One card of a lesson.
struct GuideCard: Identifiable, Equatable {
    var id: String
    var title: String
    var text: String
    var rows: [GuideRow]
    /// The line under the rows that sums them up.
    var total: GuideRow?
}

/// A line of a card's example, in cents: "before → amount" where it changed.
struct GuideRow: Equatable {
    var label: String
    var amount: Int64
    var before: Int64?
    /// "positive", "negative" or "attention"; nil for plain.
    var tone: String?

    init(label: String, amount: Int64, before: Int64? = nil, tone: String? = nil) {
        self.label = label
        self.amount = amount
        self.before = before
        self.tone = tone
    }

    init(_ json: JSON) {
        self.init(label: json.text("label"), amount: json.long("amount"),
                  before: json.has("before") && !json["before"].isNull ? json.long("before") : nil,
                  tone: json.text("tone").isEmpty ? nil : json.text("tone"))
    }
}

/// The one tip a budget is at: what it says, its button, and what that's about.
struct GuideTip: Equatable {
    struct Action: Equatable {
        /// What the button does (guide.rs `TipAction`): "lesson", "learn", "tour", "cover", "assign",
        /// "fund", "target", "categorize", "reconcile", "add", "import", "addAccount", "tick",
        /// "guide" or "done".
        var kind: String
        var label: String
    }

    var id: String
    var title: String
    /// With `{amount}`… and `{month}`… for the app to fill in (`Guide.phrase`).
    var text: String
    var action: Action
    /// A quieter second way on (the welcome's tour).
    var other: Action?
    var amounts: [Int64] = []
    var months: [String] = []
    var categoryId: String?
    var accountId: String?
    /// The lesson a "learn" action opens.
    var lesson: String?
    var path: String?

    var amount: Int64? { amounts.first }
}

/// A sentence with amounts and months for the app to fill in (guide.rs `Phrase`).
struct GuidePhrase: Equatable {
    var text: String
    var amounts: [Int64] = []
    var months: [String] = []

    init(text: String, amounts: [Int64] = [], months: [String] = []) {
        self.text = text
        self.amounts = amounts
        self.months = months
    }

    init(_ json: JSON) {
        self.init(text: json.text("text"), amounts: json["amounts"].array.map(\.int), months: json["months"].array.map(\.string))
    }
}

/// One question to check yourself with: three answers, which is right, and why.
struct GuideQuestion: Equatable {
    var text: String
    var answers: [String]
    var right: Int
    var why: String
}

/// A lesson of Learn: its cards, its question, and what its last step offers.
struct GuideLessonInfo: Identifiable, Equatable {
    var id: String
    var title: String
    var summary: String
    var cards: [GuideCard]
    var question: GuideQuestion?
    /// The practice task Try it starts.
    var task: String?
    /// The page Show me around tours.
    var tour: String?
}

struct GuideTrack: Identifiable, Equatable {
    var id: String
    var title: String
    var lessons: [GuideLessonInfo]
}

/// A word the app uses, in a line or two, with the lesson that explains it.
struct GuideTerm: Identifiable, Equatable {
    var id: String
    var term: String
    var text: String
    var lesson: String?
}

/// A practice task's words: what to do, and what to notice once it's done.
struct GuideTaskWords: Identifiable, Equatable {
    var id: String
    var title: String
    var hint: String
    var done: String
}

/// What Learn shows (the engine's `guideLearn` for "ios").
struct GuideLearn {
    var tracks: [GuideTrack]
    var glossary: [GuideTerm]
    /// Each page's tour: its title and what each stop says, by page and stop id.
    var tours: [String: (title: String, stops: [(id: String, text: String)])]
    /// The forms' tours, the same way, by form ("transaction", "account", "target").
    var forms: [String: (title: String, stops: [(id: String, text: String)])]
    var tasks: [GuideTaskWords]

    init(_ reply: JSON) {
        tracks = reply.rows("tracks").map { track in
            GuideTrack(id: track.text("id"), title: track.text("title"), lessons: track.rows("lessons").map { lesson in
                let question = lesson["question"]
                return GuideLessonInfo(
                    id: lesson.text("id"), title: lesson.text("title"), summary: lesson.text("summary"), cards: Guide.cards(lesson),
                    question: question.isObject && question["answers"].array.count == 3
                        ? GuideQuestion(text: question.text("text"), answers: question["answers"].array.map(\.string),
                                        right: Int(question.long("right")), why: question.text("why"))
                        : nil,
                    task: lesson.text("task").isEmpty ? nil : lesson.text("task"),
                    tour: lesson.text("tour").isEmpty ? nil : lesson.text("tour"))
            })
        }
        glossary = reply.rows("glossary").map {
            GuideTerm(id: $0.text("id"), term: $0.text("term"), text: $0.text("text"), lesson: $0.text("lesson").isEmpty ? nil : $0.text("lesson"))
        }
        var tours: [String: (title: String, stops: [(id: String, text: String)])] = [:]
        for tour in reply.rows("tours") {
            tours[tour.text("page")] = (tour.text("title"), tour.rows("stops").map { ($0.text("id"), $0.text("text")) })
        }
        self.tours = tours
        var forms: [String: (title: String, stops: [(id: String, text: String)])] = [:]
        for form in reply.rows("forms") {
            forms[form.text("page")] = (form.text("title"), form.rows("stops").map { ($0.text("id"), $0.text("text")) })
        }
        self.forms = forms
        tasks = reply.rows("tasks").map { GuideTaskWords(id: $0.text("id"), title: $0.text("title"), hint: $0.text("hint"), done: $0.text("done")) }
    }

    func lesson(_ id: String) -> GuideLessonInfo? {
        tracks.lazy.flatMap(\.lessons).first { $0.id == id }
    }

    func term(_ id: String) -> GuideTerm? { glossary.first { $0.id == id } }

    /// A page's tour stops, in order, with what each says: Budget's are the app's own words
    /// (`GuideStop.budget`); the others' come from the engine.
    func stops(_ page: String) -> [(stop: GuideStop, text: String)] {
        if page == "budget" { return GuideStop.budget.map { ($0, $0.text) } }
        return (tours[page]?.stops ?? []).map { (GuideStop(page: page, id: $0.id), $0.text) }
    }

    /// A form's stops in `order` (the form's own, as it stands: `Guide.transactionStops` and the
    /// others), with what the engine says at each; one it has no words for is left out.
    func formStops(_ form: String, order: [String]) -> [(id: String, text: String)] {
        let said = forms[form]?.stops ?? []
        return order.compactMap { id in said.first { $0.id == id && !$0.text.isEmpty }.map { (id, $0.text) } }
    }
}

/// How a number on Budget adds up (the engine's `guideExplain`): the sum with the budget's own
/// figures, what it means, what to do, and the lesson.
struct GuideExplanation: Equatable {
    struct Line: Equatable {
        var label: String
        var amount: Int64
    }

    var title: String
    var lines: [Line]
    var total: Line
    var says: [GuidePhrase]
    var action: GuideTip.Action?
    var lesson: String
    var categoryId: String?

    init?(_ reply: JSON) {
        guard reply.isObject, reply["total"].isObject else { return nil }
        let line = { (json: JSON) in Line(label: json.text("label"), amount: json.long("amount")) }
        title = reply.text("title")
        lines = reply.rows("lines").map(line)
        total = line(reply["total"])
        says = reply.rows("says").map(GuidePhrase.init)
        action = Guide.action(reply["action"])
        lesson = reply.text("lesson")
        categoryId = reply.text("categoryId").isEmpty ? nil : reply.text("categoryId")
    }
}

/// One of the first month's five milestones.
struct GuideMilestone: Identifiable, Equatable {
    var id: String
    var title: String
    var text: String
    var done: Bool
    var action: GuideTip.Action?
    var other: GuideTip.Action?
    var lesson: String?
}

/// The first month (the engine's `guideJourney`): its milestones, and once all are done what the
/// month came to.
struct GuideJourney: Equatable {
    var milestones: [GuideMilestone]
    var summary: GuidePhrase?

    init(milestones: [GuideMilestone], summary: GuidePhrase? = nil) {
        self.milestones = milestones
        self.summary = summary
    }

    /// None for null: a budget that isn't new has no first month.
    init?(_ reply: JSON) {
        guard reply.isObject, !reply.rows("milestones").isEmpty else { return nil }
        milestones = reply.rows("milestones").map {
            GuideMilestone(id: $0.text("id"), title: $0.text("title"), text: $0.text("text"), done: $0.flag("done"),
                           action: Guide.action($0["action"]), other: Guide.action($0["other"]),
                           lesson: $0.text("lesson").isEmpty ? nil : $0.text("lesson"))
        }
        summary = reply["summary"].isObject ? GuidePhrase(reply["summary"]) : nil
    }

    var doneCount: Int { milestones.count { $0.done } }
}

/// The weekly check-in (the engine's `guideCheckin`): five steps in order, and the line it ends with.
struct GuideCheckin: Equatable {
    struct Step: Identifiable, Equatable {
        var id: String
        var title: String
        var detail: GuidePhrase
        var done: Bool
        var action: GuideTip.Action?
        var other: GuideTip.Action?
        var accountId: String?
        var categoryId: String?
    }

    var steps: [Step]
    var closing: GuidePhrase

    init?(_ reply: JSON) {
        guard reply.isObject, !reply.rows("steps").isEmpty else { return nil }
        steps = reply.rows("steps").map {
            Step(id: $0.text("id"), title: $0.text("title"), detail: GuidePhrase($0["detail"]), done: $0.flag("done"),
                 action: Guide.action($0["action"]), other: Guide.action($0["other"]),
                 accountId: $0.text("accountId").isEmpty ? nil : $0.text("accountId"),
                 categoryId: $0.text("categoryId").isEmpty ? nil : $0.text("categoryId"))
        }
        closing = GuidePhrase(reply["closing"])
    }
}

/// A stop of a page's tour: the page, and the control's id there (the engine's stop ids;
/// Budget's are the app's own).
struct GuideStop: Hashable, Sendable {
    var page: String
    var id: String

    static let unassigned = GuideStop(page: "budget", id: "unassigned")
    static let assigned = GuideStop(page: "budget", id: "assigned")
    static let available = GuideStop(page: "budget", id: "available")
    static let add = GuideStop(page: "budget", id: "add")
    static let month = GuideStop(page: "budget", id: "month")

    /// Budget's stops, in order.
    static let budget: [GuideStop] = [.unassigned, .assigned, .available, .add, .month]

    /// What the bubble says at one of Budget's stops (the phones' words: "Tap").
    var text: String {
        switch self {
        case .unassigned: return String(localized: "Unassigned is money without a job yet. Tap it to give it one. When it says 0, all of your money has a job.")
        case .assigned: return String(localized: "Assigned is what you've put in this category this month. Tap it to change it.")
        case .available: return String(localized: "Available is what's left to spend. Green is fine; red means overspent: tap it to move money over.")
        case .add: return String(localized: "Add what you spend here. Each purchase comes out of its category.")
        case .month: return String(localized: "Each month starts with what was left in every category. Come back when money comes in.")
        default: return ""
        }
    }
}

/// A page's tour: where its stops' controls are, and which stop it's at while it runs. Asked for
/// from a tip, a lesson, a page's help or Help; the tabs go to the page, which starts it once it's
/// laid out, and the tabs draw it over everything (`GuideTourLayer`).
@MainActor @Observable
final class GuideTour {
    static let shared = GuideTour()

    /// Where each stop's control is in the window, as its page lays it out.
    private(set) var frames: [GuideStop: CGRect] = [:]
    /// Which view put each frame there, so one leaving doesn't take another's away.
    @ObservationIgnored private var owners: [GuideStop: UUID] = [:]
    /// The window less its bars and edges, where a control counts as on screen.
    var visible: CGRect = .zero
    /// The stops of the tour running; empty when none is.
    private(set) var stops: [GuideStop] = []
    /// What the bubble says at each stop of the tour running.
    private(set) var texts: [GuideStop: String] = [:]
    private(set) var step = 0
    /// A tour asked for and not yet started: its page starts it.
    private(set) var request: UUID?
    /// The page of the tour asked for, or running.
    private(set) var page = "budget"

    var current: GuideStop? { stops.indices.contains(step) ? stops[step] : nil }
    var running: Bool { current != nil }

    func ask(_ page: String = "budget") {
        self.page = page
        request = UUID()
    }

    /// Starts at the first stop whose control is on screen; with none, there's no tour.
    func begin(_ order: [GuideStop] = GuideStop.budget, texts: [GuideStop: String] = [:]) {
        request = nil
        page = order.first?.page ?? page
        self.texts = texts
        stops = Guide.keptStops(frames, visible: visible, order: order)
        step = 0
    }

    /// Whether any of a page's stops is on screen now: its help offers the tour only then.
    func canTour(_ order: [GuideStop]) -> Bool {
        !Guide.keptStops(frames, visible: visible, order: order).isEmpty
    }

    func text(_ stop: GuideStop) -> String { texts[stop] ?? stop.text }

    func next() {
        if step + 1 < stops.count { step += 1 } else { end() }
    }

    func end() {
        request = nil
        stops = []
        step = 0
    }

    func place(_ stop: GuideStop, _ frame: CGRect, owner: UUID) {
        owners[stop] = owner
        if frames[stop] != frame { frames[stop] = frame }
    }

    func remove(_ stop: GuideStop, owner: UUID) {
        guard owners[stop] == owner else { return }
        owners[stop] = nil
        frames[stop] = nil
    }
}

extension View {
    /// Marks this view as the control a stop of a tour points at, while `active`.
    func guideTarget(_ stop: GuideStop, _ active: Bool = true) -> some View {
        background { if active { GuideTargetMark(stop: stop) } }
    }

    /// Marks this view as the control a stop points at, when there's one.
    func guideTarget(_ stop: GuideStop?) -> some View {
        background { if let stop { GuideTargetMark(stop: stop) } }
    }
}

/// Reports where a stop's control is, in window coordinates, which hold across the list's cells
/// and the bar's items alike. It reports again whenever the control appears, not only when it
/// moves: a page's controls leave the tour's map while another tab shows, and come back unmoved
/// (a tour started from Settings).
private struct GuideTargetMark: View {
    var stop: GuideStop
    @State private var owner = UUID()

    var body: some View {
        GeometryReader { proxy in
            let frame = proxy.frame(in: .global)
            Color.clear
                .onAppear { GuideTour.shared.place(stop, frame, owner: owner) }
                .onChange(of: frame) { _, frame in GuideTour.shared.place(stop, frame, owner: owner) }
                .onDisappear { GuideTour.shared.remove(stop, owner: owner) }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}
