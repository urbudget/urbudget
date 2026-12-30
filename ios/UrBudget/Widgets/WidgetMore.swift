import AppIntents
import SwiftUI
import WidgetKit

// The widgets the plan's section 8 adds (docs/plans/2026-12-02-widgets.md), shared by the
// extension and the app (whose tests render them): what each works out from the file the app
// wrote, and how it draws. Android works the same figures out the same way.

// MARK: - What they work out

/// Which categories Safe to spend adds up.
enum SafeShow: String, Codable, CaseIterable { case everyday, pinned, group }

/// Today's share of what a set of categories has left, and how today stands against it.
struct SafeToSpend: Equatable {
    /// Left to spend today, never below zero.
    var left: Int64
    /// What today is over its share by, when it is.
    var over: Int64
    /// Today's share: what the categories had this morning, over the days left.
    var share: Int64
    var spent: Int64
    /// Their Available above zero, added up.
    var pool: Int64
}

/// The next money coming in, counted down to.
struct Payday: Equatable {
    var income: WidgetSnapshot.Income
    var days: Int
    /// What the everyday categories have a day until then.
    var daily: Int64
}

/// The month's days by what was spent on each.
struct NoSpend: Equatable {
    enum Mark: Equatable { case none, under, over, today, ahead }
    /// One for each day of the month.
    var marks: [Mark]
    /// The days before today with nothing spent, and the run of them up to yesterday.
    var count: Int
    var run: Int
    /// The longest run of them this month.
    var best: Int
}

extension WidgetRenderingMode {
    /// What's behind a ring or a gauge, and a day still to come: grey in full colour, which a tinted
    /// Home Screen would turn solid white, as heavy as what's drawn over it.
    var track: Color { self == .fullColor ? .wgZero : Color.primary.opacity(0.15) }
}

/// Spending against an even pace to what's assigned.
struct Pace: Equatable {
    var spent: Int64
    var assigned: Int64
    /// What an even pace would have spent by today.
    var even: Int64

    /// Above zero is over pace.
    var over: Int64 { spent - even }
    var fraction: Double { assigned > 0 ? min(1, max(0, Double(spent) / Double(assigned))) : spent > 0 ? 1 : 0 }
    var evenFraction: Double { assigned > 0 ? min(1, max(0, Double(even) / Double(assigned))) : 0 }
    var percent: Int { assigned > 0 ? Int((Double(spent) / Double(assigned) * 100).rounded()) : 0 }
}

/// A day of the bill calendar.
struct CalendarDay: Equatable, Identifiable {
    var id: String { iso }
    var iso: String
    var number: String
    var today: Bool
    var past: Bool
    var payment = false
    var short = false
    var income = false
}

extension WidgetContext {
    /// The file is of the day drawn, so what it says of "today" still holds.
    var writtenToday: Bool { snapshot?.today == WidgetDates.iso(date) }

    var dayOfMonth: Int { WidgetDates.calendar.component(.day, from: date) }

    /// What Coming up lists: bills from this day on, and any still short. A later app's file keeps
    /// a late bill, with the day it was due, until it's entered; an earlier one's moved it to the day
    /// it was written, so a past one there may have been entered since.
    var upcomingBills: [WidgetSnapshot.Bill] {
        let today = WidgetDates.iso(date)
        return (snapshot?.upcoming ?? []).filter { $0.date >= today || $0.status == "short" || $0.dueDate != nil }
    }

    /// Bills of the fortnight Coming up doesn't show: past the `shown` rows it has room for, and
    /// those the file counted past its own eight.
    func moreBills(shown: Int) -> Int {
        max(0, upcomingBills.count - shown) + max(0, snapshot?.moreBills ?? 0)
    }

    /// The day a bill's date tile shows: the day it was due, where the file says.
    func tileDay(_ bill: WidgetSnapshot.Bill) -> String { bill.dueDate ?? bill.date }

    // MARK: Safe to spend

    /// The chosen categories, else the everyday ones, else those bought from this month, else all.
    /// Besides the ones chosen by name, a loan's envelope never counts: its money is held for the loan.
    func safeCategories(show: SafeShow = .everyday, pinned: [String] = [], group: String? = nil) -> [WidgetSnapshot.Category] {
        guard let snapshot else { return [] }
        let ordinary = snapshot.ordinary.filter { $0.loan != true }
        switch show {
        case .pinned:
            let chosen = pinned.compactMap { snapshot.category($0) }
            if !chosen.isEmpty { return chosen }
        case .group:
            let chosen = ordinary.filter { $0.group == group }
            if !chosen.isEmpty { return chosen }
        case .everyday:
            break
        }
        let everyday = ordinary.filter { $0.everyday == true }
        if !everyday.isEmpty { return everyday }
        let bought = ordinary.filter { $0.purchases > 0 }
        return bought.isEmpty ? ordinary : bought
    }

    func safe(_ categories: [WidgetSnapshot.Category]) -> SafeToSpend {
        let pool = categories.reduce(Int64(0)) { $0 + max(0, $1.available) }
        let spent = writtenToday ? categories.reduce(Int64(0)) { $0 + ($1.spentToday ?? 0) } : 0
        let share = (pool + spent) / Int64(max(1, daysLeft))
        return SafeToSpend(left: max(0, share - spent), over: max(0, spent - share), share: share, spent: spent, pool: pool)
    }

    // MARK: Until payday

    var payday: Payday? {
        guard let income = snapshot?.income, let due = WidgetDates.day(income.date) else { return nil }
        let days = max(0, WidgetDates.days(from: date, to: due))
        // A payday after this month: the month's money only has to last the month.
        let over = income.date.prefix(7) > WidgetDates.month(date) ? daysLeft : max(1, days)
        return Payday(income: income, days: days, daily: safe(safeCategories()).pool / Int64(max(1, over)))
    }

    // MARK: No-spend days

    var noSpend: NoSpend? {
        guard let snapshot else { return nil }
        let totals = snapshot.spending.days
        let today = dayOfMonth
        let even = snapshot.spending.assigned / Int64(max(1, snapshot.daysInMonth))
        var marks: [NoSpend.Mark] = []
        for day in 1...max(1, snapshot.daysInMonth) {
            if day > today {
                marks.append(.ahead)
            } else if day == today {
                marks.append(.today)
            } else {
                // A day the file doesn't reach had nothing entered on it.
                let spent = day <= totals.count ? totals[day - 1] - (day >= 2 ? totals[day - 2] : 0) : 0
                marks.append(spent <= 0 ? .none : spent <= even ? .under : .over)
            }
        }
        let before = marks.prefix(max(0, today - 1))
        var run = 0
        for mark in before.reversed() {
            guard mark == .none else { break }
            run += 1
        }
        var best = 0, running = 0
        for mark in before {
            running = mark == .none ? running + 1 : 0
            best = max(best, running)
        }
        return NoSpend(marks: marks, count: before.filter { $0 == .none }.count, run: run, best: best)
    }

    // MARK: Pace

    var pace: Pace? {
        guard let snapshot else { return nil }
        let assigned = snapshot.spending.assigned
        let even = assigned * Int64(dayOfMonth) / Int64(max(1, snapshot.daysInMonth))
        return Pace(spent: snapshot.spending.spent, assigned: assigned, even: even)
    }

    // MARK: Goal

    /// How full a category's target is, 0–100.
    func goalPercent(_ category: WidgetSnapshot.Category) -> Int {
        if let progress = category.progress { return min(100, max(0, progress)) }
        let required = category.targetRequired ?? 0
        return required > 0 ? Int(min(100, max(0, (category.targetFunded ?? 0) * 100 / required))) : 0
    }

    /// The chosen category, else the target nearest done that still needs money, else the first
    /// category with a target.
    func goalCategory(_ id: String?) -> WidgetSnapshot.Category? {
        guard let snapshot else { return nil }
        if let id, let chosen = snapshot.category(id) { return chosen }
        let targets = snapshot.ordinary.filter { ($0.targetRequired ?? 0) > 0 || $0.progress != nil }
        var nearest: WidgetSnapshot.Category?
        for category in targets where category.needed > 0 {
            if nearest.map({ goalPercent(category) > goalPercent($0) }) ?? true { nearest = category }
        }
        return nearest ?? targets.first
    }

    // MARK: Accounts

    /// The chosen account, else the first cash account of the budget's own.
    func account(_ id: String?) -> WidgetSnapshot.Account? {
        guard let accounts = snapshot?.accounts else { return nil }
        if let id, let chosen = accounts.first(where: { $0.id == id }) { return chosen }
        return accounts.first { $0.onBudget && $0.kind == "cash" } ?? accounts.first { $0.onBudget } ?? accounts.first
    }

    // MARK: Bill calendar

    /// Five weeks from this week's first day, with what's scheduled from today on.
    func billCalendar(firstWeekday: Int = Calendar.current.firstWeekday) -> [CalendarDay] {
        let weekday = WidgetDates.calendar.component(.weekday, from: date)
        let start = WidgetDates.adding(-((weekday - firstWeekday + 7) % 7), to: date)
        let today = WidgetDates.iso(date)
        var scheduled: [String: [WidgetSnapshot.Due]] = [:]
        for due in snapshot?.agenda ?? [] where due.date >= today { scheduled[due.date, default: []].append(due) }
        return (0..<35).map { offset in
            let iso = WidgetDates.iso(WidgetDates.adding(offset, to: start))
            let due = scheduled[iso] ?? []
            return CalendarDay(iso: iso, number: WidgetDates.dayNumber(iso), today: iso == today, past: iso < today,
                               payment: due.contains { !$0.income }, short: due.contains { !$0.income && $0.short },
                               income: due.contains { $0.income })
        }
    }

    /// The weekdays' initials, from the week's first day.
    func weekdayInitials(firstWeekday: Int = Calendar.current.firstWeekday) -> [String] {
        var calendar = WidgetDates.calendar
        calendar.locale = locale
        let symbols = calendar.veryShortStandaloneWeekdaySymbols
        guard symbols.count == 7 else { return symbols }
        return (0..<7).map { symbols[(firstWeekday - 1 + $0 + 7) % 7] }
    }

    // MARK: The usual

    /// The usual just added (or the one that couldn't be), while the widget still says so.
    var usualAdded: UsualAdded? {
        guard let added = prefs.added, added.budgetKey == file.budgetKey else { return nil }
        let age = date.timeIntervalSince1970 - added.at
        return age > -60 && age < UsualAdded.shown ? added : nil
    }

    // MARK: Words

    /// An amount the person typed themself: shown even when amounts are hidden.
    func typed(_ cents: Int64) -> String {
        let text = WidgetMoney.format(cents, file.format)
        return rightToLeft ? "\u{2066}" + text + "\u{2069}" : text
    }

    /// Money in or out as a list shows it: a plus before what came in, no sign on what went out.
    func signed(_ cents: Int64) -> String {
        if prefs.noAmounts { return "•••" }
        let text = (cents > 0 ? "+" : "") + WidgetMoney.format(abs(cents), file.format)
        return rightToLeft ? "\u{2066}" + text + "\u{2069}" : text
    }

    func percent(_ value: Int) -> String { rightToLeft ? "\u{2066}\(value)%\u{2069}" : "\(value)%" }

    /// "Today", "Yesterday", "Tomorrow" or "20 Dec".
    func dayWords(_ iso: String) -> String {
        guard let day = WidgetDates.day(iso) else { return iso }
        switch WidgetDates.days(from: date, to: day) {
        case 0: return t("Today")
        case -1: return t("Yesterday")
        case 1: return t("Tomorrow")
        default: return WidgetDates.shortDay(iso, locale)
        }
    }

    /// When something is due: "Today", "Tomorrow", "In 3 days", or "Overdue".
    func dueWords(_ iso: String) -> String {
        guard let day = WidgetDates.day(iso) else { return iso }
        let days = WidgetDates.days(from: date, to: day)
        if days < 0 { return t("Overdue") }
        return days == 0 ? t("Today") : days == 1 ? t("Tomorrow") : t("In \(days) days")
    }

    /// When a bill is due: "Overdue · 18 Dec" by the day it was due once that's past, else as `dueWords`.
    func dueWords(_ bill: WidgetSnapshot.Bill) -> String {
        if overdue(bill), let due = bill.dueDate { return t("Overdue · \(WidgetDates.shortDay(due, locale))") }
        return dueWords(bill.date)
    }

    /// A bill's standing: its words and their colour.
    func billStatus(_ bill: WidgetSnapshot.Bill) -> (String, Color) {
        switch bill.status {
        case "short": return (t("\(money(bill.short)) short"), .wgWarning)
        case "funded": return (t("Money set aside"), .wgPositive)
        case "later": return (t("Next month"), .wgMuted)
        default: return (bill.categoryName ?? t("category.split"), .wgMuted)
        }
    }
}

/// The keypad widget's amount, which the app clears once it has opened the editor with it.
enum KeypadAmount {
    static let kind = "Keypad"

    static func clear() {
        let defaults = WidgetGroup.defaults
        guard !(defaults.string(forKey: WidgetPrefs.Key.keypad) ?? "").isEmpty else { return }
        defaults.removeObject(forKey: WidgetPrefs.Key.keypad)
        WidgetCenter.shared.reloadTimelines(ofKind: kind)
    }
}

/// How much each widget matters right now, 0–100, for a stack that turns to the one that does.
enum WidgetRelevance {
    static func score(_ kind: String, _ context: WidgetContext?, category: String? = nil) -> Float {
        guard let c = context, let snapshot = c.snapshot else { return 0 }
        switch kind {
        case "NeedsYou":
            guard let first = c.nudges.first else { return 0 }
            return first.tone == .negative ? 100 : 80
        case "ComingUp":
            guard let next = c.upcomingBills.first else { return 0 }
            if c.upcomingBills.contains(where: { $0.status == "short" }) { return 90 }
            let days = WidgetDates.day(next.date).map { WidgetDates.days(from: c.date, to: $0) } ?? 14
            return days <= 1 ? 70 : 10
        case "Unassigned":
            if snapshot.readyToAssign < 0 { return 90 }
            if snapshot.nudges.contains(where: { $0.kind == "newMonth" }) { return 70 }
            return snapshot.readyToAssign > 0 ? 30 : 0
        case "LeftToSpend":
            return (c.spendCategory(category)?.available ?? 0) < 0 ? 60 : 20
        case "SafeToSpend":
            return c.safe(c.safeCategories()).over > 0 ? 60 : 25
        case "Payday":
            guard let payday = c.payday else { return 0 }
            return payday.days <= 1 ? 50 : 5
        default:
            return 10
        }
    }
}

// MARK: - Parts

/// A widget of section 8 in the usual frame; a file an earlier app wrote asks for the app.
struct WidgetMoreFrame<Content: View>: View {
    var context: WidgetContext?
    /// Whether it needs the figures section 8 added to the file.
    var needsMore = true
    @ViewBuilder var content: (WidgetContext, WidgetSnapshot) -> Content

    var body: some View {
        WidgetFrame(context: context) { c in
            if let snapshot = c.snapshot, snapshot.hasMore || !needsMore {
                content(c, snapshot)
            } else {
                WidgetEmpty(context: c, say: c.t("Open UrBudget to update this widget."))
            }
        }
    }
}

/// A widget with nothing to show yet: its name, and what would fill it.
struct WidgetHint: View {
    var caption: String
    var text: String
    var symbol = "envelope.open"
    var link: URL = WidgetLink.budget
    @ShownFamily private var family

    var body: some View {
        switch family {
        case .accessoryInline:
            Text(caption)
        case .accessoryCircular:
            Image(systemName: symbol).font(.title2).widgetAccentable()
        case .accessoryRectangular:
            VStack(alignment: .leading) {
                Text(caption).font(.headline)
                Text(text).font(.caption).lineLimit(2)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        default:
            VStack(alignment: .leading, spacing: 8) {
                WidgetCaption(text: caption, symbol: nil)
                Text(text).font(.system(size: 13)).foregroundStyle(Color.wgMuted).fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .widgetURL(link)
        }
    }
}

/// A ring that fills clockwise from the top, with something in its middle.
struct WidgetRing<Label: View>: View {
    var fraction: Double
    var color: Color
    var width: CGFloat = 9
    @ViewBuilder var label: () -> Label
    @Environment(\.widgetRenderingMode) private var mode

    var body: some View {
        ZStack {
            Circle().stroke(mode.track, lineWidth: width)
            if fraction > 0 {
                Circle().trim(from: 0, to: min(1, fraction))
                    .stroke(color, style: StrokeStyle(lineWidth: width, lineCap: .round))
                    .rotationEffect(.degrees(-90))
                    .widgetAccentable()
            }
            label()
        }
        .padding(width / 2)
    }
}

/// A day as Coming up writes one: the weekday over the day's number, on a panel.
struct WidgetDateTile: View {
    var iso: String
    var locale: Locale

    var body: some View {
        VStack(spacing: 0) {
            Text(WidgetDates.weekday(iso, locale)).font(.system(size: 9.5, weight: .bold)).foregroundStyle(Color.wgNegative)
            Text(WidgetDates.dayNumber(iso)).font(.system(size: 17, weight: .semibold)).foregroundStyle(Color.wgText)
        }
        .frame(width: 40, height: 42)
        .widgetPanel(10)
        .widgetAccentable()
    }
}

/// A round plus, the corner button that adds a transaction.
struct WidgetPlus: View {
    var size: CGFloat = 24
    @Environment(\.widgetRenderingMode) private var mode

    var body: some View {
        Image(systemName: "plus")
            .font(.system(size: size * 0.5, weight: .bold))
            .foregroundStyle(mode == .fullColor ? Color.wgOnSolid : Color.primary)
            .frame(width: size, height: size)
            .background(mode == .fullColor ? Color.wgAccent : Color.primary.opacity(0.2), in: Circle())
            .widgetAccentable()
    }
}

private func accountSymbol(_ kind: String) -> String {
    switch kind {
    case "credit": return "creditcard"
    case "tracking": return "chart.line.uptrend.xyaxis"
    default: return "banknote"
    }
}

private func accountKind(_ kind: String, _ c: WidgetContext) -> String {
    switch kind {
    case "credit": return c.t("Credit card")
    case "tracking": return c.t("Tracking")
    default: return c.t("Cash")
    }
}

// MARK: - Goal

/// One category's target as a ring: how full it is, what it still needs, and what it has of what
/// it asks for.
struct GoalWidgetView: View {
    var context: WidgetContext?
    var categoryId: String?
    @ShownFamily private var family

    var body: some View {
        WidgetMoreFrame(context: context) { c, _ in
            if let category = c.goalCategory(categoryId) {
                if family == .accessoryCircular {
                    circular(category, c)
                } else {
                    small(category, c)
                }
            } else {
                WidgetHint(caption: c.t("Target"), text: c.t("Give a category a target to watch it fill."), symbol: "target")
            }
        }
    }

    private func small(_ category: WidgetSnapshot.Category, _ c: WidgetContext) -> some View {
        let percent = c.goalPercent(category)
        let done = category.needed <= 0 && percent >= 100
        let required = category.targetRequired ?? 0
        return VStack(alignment: .leading, spacing: 0) {
            WidgetCaption(text: category.name, symbol: nil)
            WidgetRing(fraction: Double(percent) / 100, color: done ? .wgPositive : .wgAccent) {
                if done {
                    Image(systemName: "checkmark").font(.system(size: 20, weight: .bold)).foregroundStyle(Color.wgPositive)
                } else {
                    Text(c.percent(percent)).font(.system(size: 17, weight: .bold)).monospacedDigit().foregroundStyle(Color.wgText)
                }
            }
            .frame(width: 70, height: 70)
            .padding(.top, 7)
            Spacer(minLength: 4)
            Text(category.needed > 0 ? c.t("\(c.money(category.needed)) to go") : done ? c.t("Funded") : c.t("On track"))
                .font(.system(size: 14, weight: .bold))
                .foregroundStyle(category.needed > 0 ? Color.wgText : Color.wgPositive)
                .lineLimit(1).minimumScaleFactor(0.7)
                .privacySensitive(c.prefs.hideWhileLocked)
            // With amounts hidden the line would be dots of dots.
            if required > 0, !c.prefs.noAmounts {
                Text(c.t("\(c.money(category.targetFunded ?? 0)) of \(c.money(required))"))
                    .font(.system(size: 12)).foregroundStyle(Color.wgMuted)
                    .lineLimit(1).minimumScaleFactor(0.7)
                    .privacySensitive(c.prefs.hideWhileLocked)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .widgetURL(WidgetLink.category(category.id))
    }

    private func circular(_ category: WidgetSnapshot.Category, _ c: WidgetContext) -> some View {
        let percent = c.goalPercent(category)
        return Gauge(value: Double(percent) / 100) {
            Text(category.name)
        } currentValueLabel: {
            Text(c.percent(percent))
        }
        .gaugeStyle(.accessoryCircularCapacity)
        .widgetAccentable()
        .widgetURL(WidgetLink.category(category.id))
    }
}

// MARK: - Next bill

/// Coming up's small and Lock Screen sizes: the first bill it lists, alone.
struct NextBillView: View {
    var bill: WidgetSnapshot.Bill?
    var context: WidgetContext
    @ShownFamily private var family

    private var link: URL { bill?.link ?? WidgetLink.scheduled }

    var body: some View {
        let c = context
        Group {
            if family == .accessoryRectangular {
                rectangular(c)
            } else {
                small(c)
            }
        }
        .widgetURL(link)
    }

    private func small(_ c: WidgetContext) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            WidgetCaption(text: c.t("Next bill"), symbol: nil)
            if let bill {
                let status = c.billStatus(bill)
                HStack(spacing: 9) {
                    WidgetDateTile(iso: c.tileDay(bill), locale: c.locale)
                    // The tile says the date; beside it, when that is and whether it's covered.
                    VStack(alignment: .leading, spacing: 1) {
                        Text(c.dueWords(bill)).font(.system(size: 13.5, weight: .semibold))
                            .foregroundStyle(c.overdue(bill) ? Color.wgWarning : Color.wgText)
                        Text(status.0).font(.system(size: 11.5, weight: .semibold)).foregroundStyle(status.1)
                            .privacySensitive(c.prefs.hideWhileLocked)
                    }
                    .lineLimit(1).minimumScaleFactor(0.75)
                }
                .padding(.top, 7)
                Spacer(minLength: 4)
                Text(bill.payee).font(.system(size: 13.5, weight: .medium)).foregroundStyle(Color.wgText).lineLimit(1)
                Text(c.money(bill.amount))
                    .font(.system(size: 26, weight: .bold)).monospacedDigit().foregroundStyle(Color.wgText)
                    .lineLimit(1).minimumScaleFactor(0.5)
                    .privacySensitive(c.prefs.hideWhileLocked)
            } else {
                Text(c.t("Nothing scheduled in the next 14 days.")).font(.system(size: 13)).foregroundStyle(Color.wgMuted)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.top, 8)
                Spacer(minLength: 0)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private func rectangular(_ c: WidgetContext) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            if let bill {
                Text(bill.payee).font(.headline).lineLimit(1).widgetAccentable()
                Text(c.money(bill.amount) + " · " + c.dueWords(bill))
                    .font(.system(size: 14, weight: .semibold)).lineLimit(1).minimumScaleFactor(0.7)
                    .privacySensitive(c.prefs.hideWhileLocked)
                Text(c.billStatus(bill).0).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                    .privacySensitive(c.prefs.hideWhileLocked)
            } else {
                Text(c.t("Next bill")).font(.headline).widgetAccentable()
                Text(c.t("Nothing scheduled in the next 14 days.")).font(.caption).lineLimit(2)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

// MARK: - Safe to spend

/// What's left to spend today across the everyday categories (or chosen ones): today's share of
/// what they have, less what today has spent.
struct SafeToSpendWidgetView: View {
    var context: WidgetContext?
    var show: SafeShow = .everyday
    var pinned: [String] = []
    var group: String?
    @ShownFamily private var family

    var body: some View {
        WidgetMoreFrame(context: context) { c, _ in
            let categories = c.safeCategories(show: show, pinned: pinned, group: group)
            if categories.isEmpty {
                WidgetHint(caption: c.t("Safe to spend"), text: c.t("Add a category to your budget."))
            } else {
                let safe = c.safe(categories)
                switch family {
                case .accessoryInline: inline(safe, c)
                case .accessoryCircular: circular(safe, c)
                default: small(safe, c)
                }
            }
        }
    }

    private func small(_ safe: SafeToSpend, _ c: WidgetContext) -> some View {
        let over = safe.over > 0
        let ink: Color = over ? .wgNegative : safe.left > 0 ? .wgPositive : .wgText
        return VStack(alignment: .leading, spacing: 0) {
            WidgetCaption(text: c.t("Safe to spend"), symbol: nil)
            Text(c.money(over ? safe.over : safe.left))
                .font(.system(size: 30, weight: .bold)).monospacedDigit()
                .foregroundStyle(ink)
                .lineLimit(1).minimumScaleFactor(0.5)
                .privacySensitive(c.prefs.hideWhileLocked)
                .widgetAccentable()
                .padding(.top, 8)
            Text(over ? c.t("over today") : c.t("left today"))
                .font(.system(size: 12.5)).foregroundStyle(Color.wgMuted).lineLimit(1)
            WidgetBar(fraction: safe.share > 0 ? Double(safe.spent) / Double(safe.share) : safe.spent > 0 ? 1 : 0,
                      color: over ? .wgNegative : .wgPositive)
                .padding(.top, 9)
            Spacer(minLength: 4)
            Text(c.t("\(c.money(safe.share)) a day") + " · " + c.t("\(c.daysLeft) days"))
                .font(.system(size: 12.5)).foregroundStyle(Color.wgText).lineLimit(1).minimumScaleFactor(0.75)
                .privacySensitive(c.prefs.hideWhileLocked)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .widgetURL(WidgetLink.budget)
    }

    private func circular(_ safe: SafeToSpend, _ c: WidgetContext) -> some View {
        Gauge(value: safe.share > 0 ? Double(safe.left) / Double(safe.share) : 0) {
            Text(c.t("Safe to spend"))
        } currentValueLabel: {
            Text(c.prefs.noAmounts ? "•" : WidgetMoney.compact(safe.over > 0 ? -safe.over : safe.left, c.file.format))
                .privacySensitive(c.prefs.hideWhileLocked)
        }
        .gaugeStyle(.accessoryCircularCapacity)
        .widgetAccentable()
        .widgetURL(WidgetLink.budget)
    }

    private func inline(_ safe: SafeToSpend, _ c: WidgetContext) -> some View {
        Text(safe.over > 0 ? c.t("\(c.money(safe.over)) over today") : c.t("\(c.money(safe.left)) safe today"))
            .privacySensitive(c.prefs.hideWhileLocked)
    }
}

// MARK: - Accounts

/// Balances: one account small, up to four with net worth across.
struct AccountsWidgetView: View {
    var context: WidgetContext?
    var accountId: String?
    @ShownFamily private var family

    var body: some View {
        WidgetMoreFrame(context: context) { c, snapshot in
            let accounts = snapshot.accounts ?? []
            if accounts.isEmpty {
                WidgetHint(caption: c.t("Accounts"), text: c.t("Add an account to see its balance here."), symbol: "banknote", link: WidgetLink.accounts)
            } else if family == .systemMedium {
                medium(accounts, snapshot, c)
            } else if let account = c.account(accountId) {
                small(account, snapshot, c)
            }
        }
    }

    private func small(_ account: WidgetSnapshot.Account, _ snapshot: WidgetSnapshot, _ c: WidgetContext) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 4) {
                WidgetCaption(text: account.name, symbol: nil)
                Spacer(minLength: 0)
                Image(systemName: accountSymbol(account.kind)).font(.system(size: 12, weight: .semibold)).foregroundStyle(Color.wgMuted)
            }
            Text(c.money(account.balance))
                .font(.system(size: 30, weight: .bold)).monospacedDigit()
                .foregroundStyle(account.balance < 0 ? Color.wgNegative : Color.wgText)
                .lineLimit(1).minimumScaleFactor(0.5)
                .privacySensitive(c.prefs.hideWhileLocked)
                .widgetAccentable()
                .padding(.top, 8)
            Text(accountKind(account.kind, c)).font(.system(size: 12.5)).foregroundStyle(Color.wgMuted).lineLimit(1)
            Spacer(minLength: 6)
            Text(c.t("Net Worth")).font(.system(size: 12, weight: .semibold)).foregroundStyle(Color.wgMuted).lineLimit(1)
            SpendingAmount(text: c.money(snapshot.netWorth ?? 0), size: 17, hide: c.prefs.hideWhileLocked)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .widgetURL(WidgetLink.account(account.id))
    }

    private func medium(_ accounts: [WidgetSnapshot.Account], _ snapshot: WidgetSnapshot, _ c: WidgetContext) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Link(destination: WidgetLink.accounts) {
                HStack {
                    WidgetCaption(text: c.t("Accounts"), symbol: nil)
                    Spacer()
                    HStack(spacing: 4) {
                        Text(c.t("Net Worth")).foregroundStyle(Color.wgMuted)
                        Text(c.money(snapshot.netWorth ?? 0)).fontWeight(.semibold)
                            .foregroundStyle((snapshot.netWorth ?? 0) < 0 ? Color.wgNegative : Color.wgText)
                            .privacySensitive(c.prefs.hideWhileLocked)
                    }
                    .font(.system(size: 12.5)).lineLimit(1).minimumScaleFactor(0.8)
                }
            }
            VStack(spacing: 6) {
                ForEach(accounts.prefix(4)) { account in row(account, c) }
            }
            .padding(.top, 9)
            Spacer(minLength: 0)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private func row(_ account: WidgetSnapshot.Account, _ c: WidgetContext) -> some View {
        Link(destination: WidgetLink.account(account.id)) {
            HStack(spacing: 9) {
                Image(systemName: accountSymbol(account.kind))
                    .font(.system(size: 10.5, weight: .semibold)).foregroundStyle(Color.wgAccent)
                    .frame(width: 22, height: 22)
                    .widgetPanel(11, fill: .wgAccentSoft)
                    .widgetAccentable()
                Text(account.name).font(.system(size: 13.5, weight: .medium)).foregroundStyle(Color.wgText).lineLimit(1)
                Spacer(minLength: 6)
                Text(c.money(account.balance))
                    .font(.system(size: 13.5, weight: .semibold)).monospacedDigit()
                    .foregroundStyle(account.balance < 0 ? Color.wgNegative : Color.wgText)
                    .lineLimit(1)
                    .privacySensitive(c.prefs.hideWhileLocked)
            }
        }
    }
}

// MARK: - Recent

/// The last transactions, newest first, and a plus for a new one.
struct RecentWidgetView: View {
    var context: WidgetContext?
    @ShownFamily private var family

    var body: some View {
        WidgetMoreFrame(context: context) { c, snapshot in
            let rows = snapshot.recent ?? []
            let large = family == .systemLarge
            VStack(alignment: .leading, spacing: 0) {
                // The plus hangs beside the caption, so the caption sits where every other widget's does.
                WidgetCaption(text: c.t("Recent"), symbol: nil)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .overlay(alignment: .topTrailing) {
                        Link(destination: WidgetLink.new()) { WidgetPlus(size: 22) }.offset(y: -4)
                    }
                if rows.isEmpty {
                    Spacer()
                    Text(c.t("No transactions yet.")).font(.system(size: 13)).foregroundStyle(Color.wgMuted)
                    Spacer()
                } else {
                    VStack(spacing: large ? 14 : 5) {
                        ForEach(rows.prefix(large ? 7 : 3)) { row in line(row, c) }
                    }
                    .padding(.top, large ? 12 : 5)
                    Spacer(minLength: 0)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
    }

    private func title(_ row: WidgetSnapshot.Recent, _ c: WidgetContext) -> String {
        if !row.payee.isEmpty { return row.payee }
        return row.transferAccount != nil ? c.t("Transfer") : row.accountName
    }

    private func detail(_ row: WidgetSnapshot.Recent, _ c: WidgetContext) -> String {
        let what: String
        if let other = row.transferAccount {
            what = row.amount < 0 ? c.t("To \(other)") : c.t("From \(other)")
        } else if row.split {
            what = c.t("category.split")
        } else {
            what = row.categoryName.map { c.path($0, row.subcategoryName) } ?? (row.amount > 0 ? c.t("Unassigned") : c.t("No category"))
        }
        return what + " · " + c.dayWords(row.date)
    }

    private func line(_ row: WidgetSnapshot.Recent, _ c: WidgetContext) -> some View {
        Link(destination: WidgetLink.transaction(row.id)) {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 0) {
                    Text(title(row, c)).font(.system(size: 13.5, weight: .medium)).foregroundStyle(Color.wgText).lineLimit(1)
                    Text(detail(row, c)).font(.system(size: 11.5)).foregroundStyle(Color.wgMuted).lineLimit(1)
                }
                Spacer(minLength: 6)
                Text(c.signed(row.amount))
                    .font(.system(size: 13.5, weight: .semibold)).monospacedDigit()
                    .foregroundStyle(row.amount > 0 && row.transferAccount == nil ? Color.wgPositive : Color.wgText)
                    .lineLimit(1)
                    .privacySensitive(c.prefs.hideWhileLocked)
            }
        }
    }
}

// MARK: - Until payday

/// Days to the next money coming in, who pays, and what the everyday categories have a day until
/// then.
struct PaydayWidgetView: View {
    var context: WidgetContext?
    @ShownFamily private var family

    var body: some View {
        WidgetMoreFrame(context: context) { c, _ in
            if let payday = c.payday {
                if family == .accessoryInline {
                    Text(payday.days == 0 ? c.t("Payday today") : payday.days == 1 ? c.t("Payday tomorrow") : c.t("Payday in \(payday.days) days"))
                } else {
                    small(payday, c)
                }
            } else {
                WidgetHint(caption: c.t("Payday"), text: c.t("Schedule your pay to count down to it."), symbol: "calendar", link: WidgetLink.scheduled)
            }
        }
    }

    private func small(_ payday: Payday, _ c: WidgetContext) -> some View {
        let amount = payday.income.estimated ? c.t("about \(c.money(payday.income.amount))") : c.money(payday.income.amount)
        // The amount first: a long payee's name is what gets cut short, not the pay.
        let who = payday.income.payee.isEmpty ? amount : amount + " · " + payday.income.payee
        return VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 4) {
                WidgetCaption(text: c.t("Payday"), symbol: nil)
                Spacer(minLength: 0)
                Text(WidgetDates.shortDay(payday.income.date, c.locale)).font(.system(size: 12.5)).foregroundStyle(Color.wgMuted).lineLimit(1)
            }
            Text(payday.days == 0 ? c.t("Today") : payday.days == 1 ? c.t("Tomorrow") : c.t("\(payday.days) days"))
                .font(.system(size: 30, weight: .bold)).monospacedDigit()
                .foregroundStyle(payday.days <= 1 ? Color.wgPositive : Color.wgText)
                .lineLimit(1).minimumScaleFactor(0.5)
                .widgetAccentable()
                .padding(.top, 8)
            Text(who).font(.system(size: 12.5)).foregroundStyle(Color.wgMuted).lineLimit(1).minimumScaleFactor(0.75)
                .privacySensitive(c.prefs.hideWhileLocked)
            Spacer(minLength: 4)
            if payday.days > 0 {
                Text(c.t("\(c.money(payday.daily)) a day until then"))
                    .font(.system(size: 12.5)).foregroundStyle(Color.wgText)
                    .lineLimit(2).minimumScaleFactor(0.8)
                    .privacySensitive(c.prefs.hideWhileLocked)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .widgetURL(WidgetLink.scheduled)
    }
}

// MARK: - No-spend days

/// A day's dot: green for nothing spent, soft blue under an even day's share, amber over it, a
/// ring for today and grey for the days to come.
struct SpendDot: View {
    var mark: NoSpend.Mark
    var size: CGFloat
    @Environment(\.widgetRenderingMode) private var mode

    var body: some View {
        Group {
            switch mark {
            case .none: Circle().fill(Color.wgPositive).widgetAccentable()
            case .under: Circle().fill(Color.wgAccentMid)
            case .over: Circle().fill(Color.wgOverDay)
            case .today: Circle().strokeBorder(Color.wgAccent, lineWidth: 2).widgetAccentable()
            case .ahead: Circle().fill(mode.track)
            }
        }
        .frame(width: size, height: size)
    }
}

struct NoSpendWidgetView: View {
    var context: WidgetContext?
    @ShownFamily private var family

    var body: some View {
        WidgetMoreFrame(context: context, needsMore: false) { c, _ in
            if let days = c.noSpend {
                if family == .systemMedium {
                    HStack(alignment: .top, spacing: 12) {
                        figures(days, c, week: false)
                        month(days, c)
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    .widgetURL(WidgetLink.reports)
                } else {
                    figures(days, c, week: true)
                        .widgetURL(WidgetLink.reports)
                }
            }
        }
    }

    private func figures(_ days: NoSpend, _ c: WidgetContext, week: Bool) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            WidgetCaption(text: c.t("No-Spend Days"), symbol: nil)
            HStack(alignment: .firstTextBaseline, spacing: 5) {
                Text(verbatim: "\(days.count)")
                    .font(.system(size: 30, weight: .bold)).monospacedDigit()
                    .foregroundStyle(days.count > 0 ? Color.wgPositive : Color.wgText)
                    .widgetAccentable()
                // Beside the month's dots there's room to say out of how many.
                if !week, c.dayOfMonth > 1 {
                    Text(c.t("of \(c.dayOfMonth - 1) days")).font(.system(size: 17, weight: .medium)).foregroundStyle(Color.wgMuted)
                        .lineLimit(1).minimumScaleFactor(0.7)
                }
            }
            .padding(.top, 8)
            Text(c.t("this month")).font(.system(size: 12.5)).foregroundStyle(Color.wgMuted).lineLimit(1)
            Spacer(minLength: 6)
            if week {
                // The seven days up to today.
                HStack(spacing: 5) {
                    ForEach(Array(days.marks.prefix(c.dayOfMonth).suffix(7).enumerated()), id: \.offset) { _, mark in
                        SpendDot(mark: mark, size: 13)
                    }
                }
                .padding(.bottom, 6)
            }
            if !week, days.best > days.run {
                Text(c.t("Best run: \(days.best) days")).font(.system(size: 12.5)).foregroundStyle(Color.wgMuted)
                    .lineLimit(1).minimumScaleFactor(0.8)
                    .padding(.bottom, 3)
            }
            if days.run > 0 {
                HStack(spacing: 4) {
                    Image(systemName: "flame.fill").font(.system(size: 11.5, weight: .semibold)).foregroundStyle(Color.wgWarning)
                        .widgetAccentable()
                    Text(c.t("\(days.run)-day run")).font(.system(size: 12.5, weight: .semibold)).foregroundStyle(Color.wgText)
                        .lineLimit(1).minimumScaleFactor(0.8)
                }
            } else {
                Text(c.t("\(c.daysLeft) days left")).font(.system(size: 12.5)).foregroundStyle(Color.wgMuted).lineLimit(1).minimumScaleFactor(0.8)
            }
        }
        .frame(maxWidth: week ? .infinity : nil, maxHeight: .infinity, alignment: .topLeading)
    }

    /// The month, seven days to a row.
    private func month(_ days: NoSpend, _ c: WidgetContext) -> some View {
        let rows = stride(from: 0, to: days.marks.count, by: 7).map { Array(days.marks[$0..<min($0 + 7, days.marks.count)]) }
        return VStack(alignment: .trailing, spacing: 7) {
            VStack(alignment: .leading, spacing: 5) {
                ForEach(Array(rows.enumerated()), id: \.offset) { _, row in
                    HStack(spacing: 5) {
                        ForEach(Array(row.enumerated()), id: \.offset) { _, mark in SpendDot(mark: mark, size: 15) }
                    }
                }
            }
            HStack(spacing: 8) {
                key(.none, c.t("None"))
                key(.under, c.t("Under"))
                key(.over, c.t("Over"))
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .trailing)
    }

    private func key(_ mark: NoSpend.Mark, _ text: String) -> some View {
        HStack(spacing: 3) {
            SpendDot(mark: mark, size: 8)
            Text(text).font(.system(size: 11)).foregroundStyle(Color.wgMuted).lineLimit(1)
        }
    }
}

// MARK: - Pace

/// A half circle that fills with what's spent of what's assigned, and a tick where an even pace
/// would be today. It runs left to right in Arabic too, as the app's charts do.
struct PaceGauge: View {
    var fraction: Double
    var even: Double
    var color: Color
    var width: CGFloat = 10
    @Environment(\.widgetRenderingMode) private var mode

    var body: some View {
        GeometryReader { geometry in
            let radius = max(1, min(geometry.size.width / 2 - width / 2 - 3, geometry.size.height - width - 3))
            let center = CGPoint(x: geometry.size.width / 2, y: geometry.size.height - width / 2)
            ZStack {
                arc(center, radius, to: 1).stroke(mode.track, style: StrokeStyle(lineWidth: width, lineCap: .round))
                if fraction > 0 {
                    arc(center, radius, to: fraction).stroke(color, style: StrokeStyle(lineWidth: width, lineCap: .round))
                        .widgetAccentable()
                }
                // The gap around the tick is the card's colour, which a tinted Home Screen doesn't have.
                if mode == .fullColor {
                    tick(center, radius).stroke(Color.wgSurface, style: StrokeStyle(lineWidth: 6, lineCap: .round))
                }
                tick(center, radius).stroke(Color.wgText, style: StrokeStyle(lineWidth: 2.5, lineCap: .round))
            }
        }
        .environment(\.layoutDirection, .leftToRight)
    }

    private func arc(_ center: CGPoint, _ radius: CGFloat, to share: Double) -> Path {
        Path { p in
            p.addArc(center: center, radius: radius, startAngle: .degrees(180), endAngle: .degrees(180 + 180 * max(0, min(1, share))),
                     clockwise: false)
        }
    }

    private func tick(_ center: CGPoint, _ radius: CGFloat) -> Path {
        let angle = Double.pi * (1 + max(0, min(1, even)))
        let inner = radius - width / 2 - 2, outer = radius + width / 2 + 2
        return Path { p in
            p.move(to: CGPoint(x: center.x + inner * CGFloat(cos(angle)), y: center.y + inner * CGFloat(sin(angle))))
            p.addLine(to: CGPoint(x: center.x + outer * CGFloat(cos(angle)), y: center.y + outer * CGFloat(sin(angle))))
        }
    }
}

struct PaceWidgetView: View {
    var context: WidgetContext?
    @ShownFamily private var family

    var body: some View {
        WidgetMoreFrame(context: context, needsMore: false) { c, _ in
            if let pace = c.pace, pace.assigned > 0 {
                if family == .accessoryCircular {
                    circular(pace, c)
                } else {
                    small(pace, c)
                }
            } else {
                WidgetHint(caption: c.t("Pace"), text: c.t("Nothing assigned"), symbol: "gauge.with.dots.needle.33percent")
            }
        }
    }

    private func ink(_ pace: Pace) -> Color {
        pace.spent > pace.assigned ? .wgNegative : pace.over > 0 ? .wgWarning : .wgPositive
    }

    private func small(_ pace: Pace, _ c: WidgetContext) -> some View {
        let words = pace.over > 0 ? c.t("\(c.money(pace.over)) over pace") : pace.over < 0 ? c.t("\(c.money(-pace.over)) under pace") : c.t("On pace")
        return VStack(alignment: .leading, spacing: 0) {
            WidgetCaption(text: c.t("Pace"), symbol: nil)
            PaceGauge(fraction: pace.fraction, even: pace.evenFraction, color: pace.over > 0 ? ink(pace) : .wgAccent)
                .frame(height: 64)
                .overlay(alignment: .bottom) {
                    Text(c.percent(pace.percent)).font(.system(size: 19, weight: .bold)).monospacedDigit().foregroundStyle(Color.wgText)
                }
                .padding(.top, 6)
            Spacer(minLength: 4)
            Text(c.prefs.noAmounts ? (pace.over > 0 ? c.t("Over pace") : pace.over < 0 ? c.t("Under pace") : c.t("On pace")) : words)
                .font(.system(size: 13.5, weight: .bold)).foregroundStyle(ink(pace))
                .lineLimit(1).minimumScaleFactor(0.7)
                .privacySensitive(c.prefs.hideWhileLocked)
            Text(c.t("Spent \(c.money(pace.spent)) of \(c.money(pace.assigned))"))
                .font(.system(size: 11.5)).foregroundStyle(Color.wgMuted)
                .lineLimit(1).minimumScaleFactor(0.7)
                .privacySensitive(c.prefs.hideWhileLocked)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .widgetURL(WidgetLink.reports)
    }

    private func circular(_ pace: Pace, _ c: WidgetContext) -> some View {
        Gauge(value: pace.fraction) {
            Text(c.t("Pace"))
        } currentValueLabel: {
            Text(c.percent(pace.percent))
        }
        .gaugeStyle(.accessoryCircularCapacity)
        .widgetAccentable()
        .widgetURL(WidgetLink.reports)
    }
}

// MARK: - Keypad

/// An amount typed on the widget itself, then Add opens the editor with it. Its keys stay left to
/// right in Arabic, as the app's own keypad does.
struct KeypadWidgetView: View {
    var context: WidgetContext?
    private static let keys = [["1", "2", "3"], ["4", "5", "6"], ["7", "8", "9"], ["00", "0", "delete"]]

    var body: some View {
        WidgetMoreFrame(context: context, needsMore: false) { c, _ in
            let cents = KeypadText.cents(c.prefs.keypad)
            VStack(alignment: .leading, spacing: 0) {
                WidgetCaption(text: c.t("New transaction"), symbol: nil)
                Text(c.typed(cents))
                    .font(.system(size: 38, weight: .bold)).monospacedDigit()
                    .foregroundStyle(cents > 0 ? Color.wgText : Color.wgMuted.opacity(0.6))
                    .lineLimit(1).minimumScaleFactor(0.5)
                    .frame(maxWidth: .infinity, alignment: .trailing)
                    .privacySensitive(c.prefs.hideWhileLocked)
                    .padding(.top, 2)
                Grid(horizontalSpacing: 7, verticalSpacing: 7) {
                    ForEach(Self.keys, id: \.self) { row in
                        GridRow {
                            ForEach(row, id: \.self) { key in
                                Button(intent: KeypadKeyIntent(key: key, currency: c.file.format.currency)) { face(key) }.buttonStyle(.plain)
                            }
                        }
                    }
                }
                .environment(\.layoutDirection, .leftToRight)
                .padding(.top, 8)
                Link(destination: WidgetLink.new(amount: cents)) { SpendingAddButton(text: c.t("Add transaction"), tall: true) }
                    .padding(.top, 10)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
    }

    private func face(_ key: String) -> some View {
        Group {
            if key == "delete" {
                Image(systemName: "delete.left").font(.system(size: 19, weight: .medium))
            } else {
                Text(verbatim: key).font(.system(size: 22, weight: .medium)).monospacedDigit()
            }
        }
        .foregroundStyle(Color.wgText)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .widgetPanel(12)
    }
}

// MARK: - The usual

/// A button for each purchase made over and over: one tap adds it, with Undo for two minutes.
struct UsualsWidgetView: View {
    var context: WidgetContext?
    @Environment(\.widgetRenderingMode) private var mode

    var body: some View {
        WidgetMoreFrame(context: context) { c, snapshot in
            let usuals = snapshot.usuals ?? []
            VStack(alignment: .leading, spacing: 8) {
                header(c)
                if usuals.isEmpty {
                    Text(c.t("Buy the same thing a few times and it shows up here."))
                        .font(.system(size: 13)).foregroundStyle(Color.wgMuted).lineLimit(3)
                    Spacer(minLength: 0)
                } else {
                    Grid(horizontalSpacing: 7, verticalSpacing: 7) {
                        GridRow {
                            chip(usuals[safe: 0], c)
                            chip(usuals[safe: 1], c)
                        }
                        if usuals.count > 2 {
                            GridRow {
                                chip(usuals[safe: 2], c)
                                chip(usuals[safe: 3], c)
                            }
                        }
                    }
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
    }

    @ViewBuilder private func header(_ c: WidgetContext) -> some View {
        if let added = c.usualAdded {
            let failed = added.failed == true
            HStack(spacing: 6) {
                Image(systemName: failed ? "exclamationmark.circle.fill" : "checkmark.circle.fill")
                    .font(.system(size: 14, weight: .semibold)).foregroundStyle(failed ? Color.wgWarning : Color.wgPositive)
                    .widgetAccentable()
                Text(failed ? c.t("Couldn't add \(added.payee)") : c.t("Added \(added.payee) · \(c.money(added.amount))"))
                    .font(.system(size: 13, weight: .semibold)).foregroundStyle(Color.wgText).lineLimit(1).minimumScaleFactor(0.75)
                    .privacySensitive(c.prefs.hideWhileLocked)
                Spacer(minLength: 4)
                if failed {
                    Link(destination: WidgetLink.new(payee: added.payee, category: added.categoryId ?? "", account: added.accountId ?? "", amount: added.amount)) {
                        WidgetButton(text: c.t("Open"), style: .soft).modifier(RoomToTap())
                    }
                } else {
                    Button(intent: UndoUsualIntent(id: added.id, budgetKey: added.budgetKey)) { WidgetButton(text: c.t("Undo"), style: .soft).modifier(RoomToTap()) }
                        .buttonStyle(.plain)
                }
            }
            .frame(height: 24)
        } else {
            HStack {
                WidgetCaption(text: c.t("The usual"), symbol: nil)
                Spacer()
                Text(c.t("One tap adds it")).font(.system(size: 12.5)).foregroundStyle(Color.wgMuted).lineLimit(1)
            }
            .frame(height: 24)
        }
    }

    @ViewBuilder private func chip(_ usual: WidgetSnapshot.Usual?, _ c: WidgetContext) -> some View {
        if let usual {
            Button(intent: AddUsualIntent(usual, budgetKey: c.file.budgetKey)) {
                HStack(spacing: 6) {
                    VStack(alignment: .leading, spacing: 1) {
                        Text(usual.payee).font(.system(size: 13, weight: .semibold)).foregroundStyle(mode == .fullColor ? Color.wgText : Color.primary)
                            .lineLimit(1)
                        Text(c.money(usual.amount) + " · " + c.path(usual.categoryName, usual.subcategoryName))
                            .font(.system(size: 11.5)).foregroundStyle(mode == .fullColor ? Color.wgMuted : Color.secondary).lineLimit(1)
                            .privacySensitive(c.prefs.hideWhileLocked)
                    }
                    Spacer(minLength: 0)
                    Image(systemName: "plus.circle.fill").font(.system(size: 18))
                        .foregroundStyle(mode == .fullColor ? Color.wgAccent : Color.primary)
                        .widgetAccentable()
                }
                .padding(.horizontal, 10)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
                .widgetPanel(12)
            }
            .buttonStyle(.plain)
        } else {
            Color.clear.frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }
}

/// A small button's reach: the pill stays the size it's drawn, and a tap near it counts. The row it
/// sits in keeps its height, so nothing under it moves.
private struct RoomToTap: ViewModifier {
    func body(content: Content) -> some View {
        content.padding(.vertical, 9).padding(.leading, 12).contentShape(Rectangle())
    }
}

// MARK: - Runway

/// How many days the budget's cash lasts at an average day's spending.
struct RunwayWidgetView: View {
    var context: WidgetContext?

    var body: some View {
        WidgetMoreFrame(context: context) { c, snapshot in
            if let days = snapshot.runway, let average = snapshot.spending.average, average > 0 {
                // Past a year the count says less than "over a year"; under it, the day the cash would run to.
                let far = days > 365
                let end = WidgetDates.iso(WidgetDates.adding(days, to: c.date))
                let until = end.prefix(4) == WidgetDates.iso(c.date).prefix(4) ? WidgetDates.shortDay(end, c.locale) : WidgetDates.shortDayYear(end, c.locale)
                VStack(alignment: .leading, spacing: 0) {
                    WidgetCaption(text: c.t("Runway"), symbol: nil)
                    Text(far ? c.t("Over a year") : c.t("\(days) days"))
                        .font(.system(size: 30, weight: .bold)).monospacedDigit()
                        .foregroundStyle(days < 14 ? Color.wgNegative : days < 30 ? Color.wgWarning : Color.wgText)
                        .lineLimit(1).minimumScaleFactor(0.5)
                        .widgetAccentable()
                        .padding(.top, 8)
                    Text(far ? c.t("of cash at this pace") : c.t("until \(until)")).font(.system(size: 12.5)).foregroundStyle(Color.wgMuted)
                        .lineLimit(1).minimumScaleFactor(0.8)
                    Spacer(minLength: 6)
                    HStack(spacing: 4) {
                        Text(c.t("Cash")).foregroundStyle(Color.wgMuted)
                        Text(c.money(snapshot.cash ?? 0)).fontWeight(.medium).monospacedDigit().foregroundStyle(Color.wgText)
                    }
                    .font(.system(size: 12.5)).lineLimit(1).minimumScaleFactor(0.7)
                    .privacySensitive(c.prefs.hideWhileLocked)
                    Text(c.t("\(c.money(average)) a day"))
                        .font(.system(size: 12)).monospacedDigit().foregroundStyle(Color.wgMuted)
                        .lineLimit(1).minimumScaleFactor(0.7)
                        .privacySensitive(c.prefs.hideWhileLocked)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                .widgetURL(WidgetLink.reports)
            } else {
                WidgetHint(caption: c.t("Runway"), text: c.t("Not enough spending yet to tell."), symbol: "hourglass", link: WidgetLink.reports)
            }
        }
    }
}

// MARK: - Bill calendar

/// Five weeks from this week's first day: a dot under each day something is due (amber when it's
/// short) and one for money coming in, today marked, and the next two written out.
struct BillCalendarWidgetView: View {
    var context: WidgetContext?
    @Environment(\.widgetRenderingMode) private var mode

    var body: some View {
        WidgetMoreFrame(context: context) { c, snapshot in
            let days = c.billCalendar()
            let today = WidgetDates.iso(c.date)
            let next = (snapshot.agenda ?? []).filter { $0.date >= today }.prefix(2)
            VStack(alignment: .leading, spacing: 0) {
                HStack {
                    WidgetCaption(text: c.t("Next 5 weeks"), symbol: nil)
                    Spacer()
                    Text(WidgetDates.dayMonth(today, c.locale)).font(.system(size: 12.5)).foregroundStyle(Color.wgMuted)
                }
                HStack(spacing: 0) {
                    ForEach(Array(c.weekdayInitials().enumerated()), id: \.offset) { _, initial in
                        Text(initial).font(.system(size: 10.5, weight: .semibold)).foregroundStyle(Color.wgMuted).frame(maxWidth: .infinity)
                    }
                }
                .padding(.top, 9)
                VStack(spacing: 2) {
                    ForEach(0..<5, id: \.self) { week in
                        HStack(spacing: 0) {
                            ForEach(days[(week * 7)..<(week * 7 + 7)]) { day in cell(day) }
                        }
                    }
                }
                .padding(.top, 3)
                Spacer(minLength: 6)
                if next.isEmpty {
                    Text(c.t("Nothing scheduled in the next 5 weeks.")).font(.system(size: 12.5)).foregroundStyle(Color.wgMuted)
                } else {
                    VStack(spacing: 5) {
                        ForEach(Array(next.enumerated()), id: \.offset) { _, due in line(due, c) }
                    }
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .widgetURL(WidgetLink.scheduled)
        }
    }

    private func cell(_ day: CalendarDay) -> some View {
        VStack(spacing: 2) {
            Text(day.number)
                .font(.system(size: 13, weight: day.today ? .bold : .medium)).monospacedDigit()
                .foregroundStyle(day.today ? (mode == .fullColor ? Color.wgOnSolid : Color.primary) : day.past ? Color.wgMuted.opacity(0.55) : Color.wgText)
                .frame(width: 28, height: 28)
                .background {
                    if day.today {
                        Circle().fill(mode == .fullColor ? Color.wgAccent : Color.primary.opacity(0.25)).widgetAccentable()
                    }
                }
            HStack(spacing: 3) {
                if day.payment { PaymentDot(short: day.short, size: 6) }
                if day.income { Circle().fill(Color.wgPositive).frame(width: 6, height: 6) }
            }
            .frame(height: 7)
        }
        .frame(maxWidth: .infinity)
        .frame(height: 44, alignment: .top)
    }

    private func line(_ due: WidgetSnapshot.Due, _ c: WidgetContext) -> some View {
        HStack(spacing: 8) {
            if due.income {
                Circle().fill(Color.wgPositive).frame(width: 7, height: 7).widgetAccentable()
            } else {
                PaymentDot(short: due.short, size: 7)
            }
            Text(due.payee).font(.system(size: 13, weight: .medium)).foregroundStyle(Color.wgText).lineLimit(1)
            Spacer(minLength: 4)
            // Short is said in words too: its colour is lost on a tinted Home Screen.
            Text(due.short && !due.income ? c.t("\(c.dueWords(due.date)) · short") : c.dueWords(due.date))
                .font(.system(size: 12, weight: due.short && !due.income ? .semibold : .regular))
                .foregroundStyle(due.short && !due.income ? Color.wgWarning : Color.wgMuted)
                .lineLimit(1).layoutPriority(1)
            Text(due.income ? c.signed(due.amount) : c.money(due.amount))
                .font(.system(size: 13, weight: .semibold)).monospacedDigit()
                .foregroundStyle(due.income ? Color.wgPositive : due.short ? Color.wgWarning : Color.wgText)
                .lineLimit(1).layoutPriority(1)
                .privacySensitive(c.prefs.hideWhileLocked)
        }
    }
}

/// A payment on the bill calendar: a dot, or a ring when its money isn't set aside yet, so the two
/// are told apart by shape where colour is taken away.
private struct PaymentDot: View {
    var short: Bool
    var size: CGFloat

    var body: some View {
        Group {
            if short {
                Circle().strokeBorder(Color.wgWarning, lineWidth: 1.5).frame(width: size + 1, height: size + 1)
            } else {
                Circle().fill(Color.wgAccent).frame(width: size, height: size)
            }
        }
        .widgetAccentable()
    }
}
