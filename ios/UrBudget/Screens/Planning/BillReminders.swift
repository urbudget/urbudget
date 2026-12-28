import SwiftUI
import UserNotifications

/// Reminders of the bills coming up, off until chosen on the Scheduled page: a notification on
/// this phone on the day a bill is due, the day before or three days before, at the time chosen,
/// with what it still needs. The engine says which bills and which days (`billReminders`): one
/// request a day, under `prefix` and that day, asked for afresh as the budget changes. Only for
/// the budget that's open; its tap opens Scheduled.
enum BillReminders {
    static let prefix = "bills."

    enum Choice: String, CaseIterable, Identifiable {
        case off, day = "0", dayBefore = "1", threeDaysBefore = "3"

        var id: String { rawValue }
        /// How many days before a bill is due it comes; nil while it's off.
        var lead: Int? { Int(rawValue) }

        var title: String {
            switch self {
            case .off: return String(localized: "Off")
            case .day: return String(localized: "On the day")
            case .dayBefore: return String(localized: "The day before")
            case .threeDaysBefore: return String(localized: "3 days before")
            }
        }
    }

    /// What's chosen, kept on this phone (never synced): when it comes, and the time on the phone's
    /// clock, 09:00 to start with.
    struct Setting: Equatable {
        var choice: Choice
        var hour: Int
        var minute: Int

        static let standard = Setting(choice: .off, hour: 9, minute: 0)
        static let choiceKey = "bills.reminder.choice", hourKey = "bills.reminder.hour", minuteKey = "bills.reminder.minute"

        static func load(_ defaults: UserDefaults = .standard) -> Setting {
            func number(_ key: String, _ range: ClosedRange<Int>, _ fallback: Int) -> Int {
                (defaults.object(forKey: key) as? Int).flatMap { range.contains($0) ? $0 : nil } ?? fallback
            }
            return Setting(choice: defaults.string(forKey: choiceKey).flatMap(Choice.init) ?? standard.choice,
                           hour: number(hourKey, 0...23, standard.hour), minute: number(minuteKey, 0...59, standard.minute))
        }

        func save(_ defaults: UserDefaults = .standard) {
            defaults.set(choice.rawValue, forKey: Self.choiceKey)
            defaults.set(hour, forKey: Self.hourKey)
            defaults.set(minute, forKey: Self.minuteKey)
        }

        /// This time on a day, for the time picker; the day itself doesn't matter.
        func date(_ calendar: Calendar = .current) -> Date {
            calendar.date(bySettingHour: hour, minute: minute, second: 0, of: Date()) ?? Date()
        }

        /// "The day before, 09:00", the time as this phone writes it; "Off".
        func summary(_ calendar: Calendar = .app) -> String {
            guard choice != .off else { return choice.title }
            return planningList([choice.title, date(calendar).formatted(Date.FormatStyle(date: .omitted, time: .shortened, calendar: calendar).locale(.app))])
        }
    }

    /// One day's notification.
    struct Notice: Equatable {
        /// The day it comes, which its request is kept under.
        var day: String
        var title: String
        var body: String
        var when: DateComponents

        var id: String { prefix + day }

        var request: UNNotificationRequest {
            let content = UNMutableNotificationContent()
            content.title = title
            content.body = body
            content.sound = .default
            return UNNotificationRequest(identifier: id, content: content, trigger: UNCalendarNotificationTrigger(dateMatching: when, repeats: false))
        }

        /// Whether `request` already says this at this time.
        func matches(_ request: UNNotificationRequest) -> Bool {
            func fields(_ when: DateComponents?) -> [Int?] { [when?.year, when?.month, when?.day, when?.hour, when?.minute] }
            return request.identifier == id && request.content.title == title && request.content.body == body
                && fields((request.trigger as? UNCalendarNotificationTrigger)?.dateComponents) == fields(when)
        }
    }

    /// The days still to come of the engine's read, each with its words. `shown` is the last day one
    /// has come on: a later time chosen that same day doesn't bring a second. With amounts hidden
    /// the words have no figures in them, on the lock screen least of all.
    static func notices(_ read: JSON, _ setting: Setting, currency: String, hidden: Bool, shown: String = "",
                        now: Date = Date(), calendar: Calendar = .current) -> [Notice] {
        var taken: Set<String> = []
        return read["days"].array.compactMap { entry in
            let day = entry.text("day"), bills = entry.rows("bills")
            let parts = day.split(separator: "-").compactMap { Int($0) }
            guard !bills.isEmpty, parts.count == 3, day > shown, taken.insert(day).inserted else { return nil }
            // The day and the time are the phone's own, in the calendar the days are written in: on a
            // phone set to another one (Hijri, Buddhist), a year with no calendar named is that one's.
            var gregorian = Calendar(identifier: .gregorian)
            gregorian.timeZone = calendar.timeZone
            var when = DateComponents(calendar: gregorian)
            (when.year, when.month, when.day, when.hour, when.minute) = (parts[0], parts[1], parts[2], setting.hour, setting.minute)
            guard let time = gregorian.date(from: when), time > now else { return nil }
            let words = words(bills, day: day, due: entry.text("due"), total: entry.long("total"), currency: currency, hidden: hidden)
            return Notice(day: day, title: words.title, body: words.body, when: when)
        }
    }

    private static func words(_ bills: [JSON], day: String, due: String, total: Int64, currency: String, hidden: Bool) -> (title: String, body: String) {
        let today = due <= day, tomorrow = due == Dates.addDays(day, 1)
        if bills.count == 1, let bill = bills.first {
            let name = bill.text("payee")
            let title = today ? String(localized: "\(name) is due today") : tomorrow ? String(localized: "\(name) is due tomorrow")
                : String(localized: "\(name) is due in 3 days")
            let short = bill["short"].isNull ? 0 : bill.long("short")
            if hidden { return (title, short > 0 ? String(localized: "It still needs money.") : "") }
            let amount = exactMoney(bill.long("amount"), currency)
            return (title, short > 0 ? String(localized: "\(amount). It still needs \(exactMoney(short, currency)).") : amount)
        }
        let title = today ? String(localized: "\(bills.count) bills due today", locale: .app)
            : tomorrow ? String(localized: "\(bills.count) bills due tomorrow", locale: .app)
            : String(localized: "\(bills.count) bills due in 3 days", locale: .app)
        var names: [String] = []
        for name in bills.map({ $0.text("payee") }) where !name.isEmpty && !names.contains(name) { names.append(name) }
        let list = AppLanguage.list(names)
        return (title, hidden ? list : String(localized: "\(list). \(exactMoney(total, currency)) in all."))
    }

    // MARK: On this phone

    /// The budget what waits is for, when each waiting one comes, and the last day one came on.
    private static let budgetKey = "bills.reminder.budget", timesKey = "bills.reminder.times", shownKey = "bills.reminder.shown"

    /// The last day a reminder has come on, from the times kept with what was asked for.
    static func lastShown(_ defaults: UserDefaults = .standard, now: Date = Date()) -> String {
        let times = defaults.dictionary(forKey: timesKey) as? [String: Double] ?? [:]
        let come = times.filter { $0.value <= now.timeIntervalSince1970 }.keys.max() ?? ""
        let shown = max(come, defaults.string(forKey: shownKey) ?? "")
        if !shown.isEmpty { defaults.set(shown, forKey: shownKey) }
        return shown
    }

    /// Nothing waits; what's chosen is kept.
    static func clear(_ defaults: UserDefaults = .standard) async {
        _ = lastShown(defaults)
        defaults.removeObject(forKey: timesKey)
        defaults.removeObject(forKey: budgetKey)
        let center = UNUserNotificationCenter.current()
        let ours = await center.pendingNotificationRequests().map(\.identifier).filter { $0.hasPrefix(prefix) }
        if !ours.isEmpty { center.removePendingNotificationRequests(withIdentifiers: ours) }
    }

    /// Exactly `notices` wait. The new ones go in before the old ones go, so there's no moment
    /// without any; a day's own request is replaced, never joined by a second.
    private static func replace(with notices: [Notice], budget: String, _ defaults: UserDefaults = .standard) async {
        let center = UNUserNotificationCenter.current()
        let waiting = await center.pendingNotificationRequests().filter { $0.identifier.hasPrefix(prefix) }
        for notice in notices where !waiting.contains(where: notice.matches) { try? await center.add(notice.request) }
        let gone = Set(waiting.map(\.identifier)).subtracting(notices.map(\.id))
        if !gone.isEmpty { center.removePendingNotificationRequests(withIdentifiers: Array(gone)) }
        let gregorian = Calendar(identifier: .gregorian)
        defaults.set(Dictionary(uniqueKeysWithValues: notices.compactMap { notice in
            gregorian.date(from: notice.when).map { (notice.day, $0.timeIntervalSince1970) }
        }), forKey: timesKey)
        defaults.set(budget, forKey: budgetKey)
    }

    @MainActor private static var pending: Task<Void, Never>?

    /// Asks for them again a moment after the last change that could move them.
    @MainActor static func schedule(_ store: BudgetStore, after delay: Duration = .seconds(2)) {
        pending?.cancel()
        pending = Task {
            try? await Task.sleep(for: delay)
            guard !Task.isCancelled else { return }
            pending = nil
            await refresh(store)
        }
    }

    /// The app goes to the back with a change just made: asked for now, in the time iOS grants.
    @MainActor static func flush(_ store: BudgetStore) {
        guard let waiting = pending else { return }
        waiting.cancel()
        pending = nil
        let id = UIApplication.shared.beginBackgroundTask(withName: "bills")
        Task {
            await refresh(store)
            UIApplication.shared.endBackgroundTask(id)
        }
    }

    /// What waits, made to follow the open budget, the choice, the clock and Hide amounts.
    @MainActor static func refresh(_ store: BudgetStore) async {
        guard !store.loading else { return }
        let setting = Setting.load()
        guard let lead = setting.choice.lead, let budget = store.budgetKey, store.budget != nil else { return await clear() }
        // The practice budget is for trying things: the real one's reminders carry on.
        if GuidePractice.isPractice(store.budget) { return }
        if let last = UserDefaults.standard.string(forKey: budgetKey), last != budget { await clear() }
        guard await GuideReminder.permission() == .allowed,
              // One the engine can't answer now leaves what waits.
              let read = try? await store.query("billReminders", ["today": .string(Dates.today), "lead": .int(Int64(lead))]) else { return }
        guard store.budgetKey == budget, Setting.load() == setting else { return }
        let next = notices(read, setting, currency: store.currency, hidden: AmountPrivacy.shared.hidden, shown: lastShown())
        await replace(with: next, budget: budget)
    }
}

// MARK: Choosing them

/// Bill reminders on the Scheduled page: what's chosen, and its sheet a tap away.
struct BillRemindersRow: View {
    @AppStorage(BillReminders.Setting.choiceKey) private var choice = BillReminders.Setting.standard.choice.rawValue
    @AppStorage(BillReminders.Setting.hourKey) private var hour = BillReminders.Setting.standard.hour
    @AppStorage(BillReminders.Setting.minuteKey) private var minute = BillReminders.Setting.standard.minute
    @State private var open = false

    var body: some View {
        let setting = BillReminders.Setting(choice: BillReminders.Choice(rawValue: choice) ?? .off, hour: hour, minute: minute)
        Button { open = true } label: {
            HStack(spacing: 12) {
                PlanningRowIcon(symbol: setting.choice == .off ? "bell" : "bell.fill", tint: setting.choice == .off ? .secondary : .urAccent)
                VStack(alignment: .leading, spacing: 2) {
                    Text("Bill reminders").foregroundStyle(Color.primary)
                    Text(setting.summary()).font(.footnote).foregroundStyle(Color.secondary)
                }
                Spacer(minLength: 8)
                Image(systemName: "chevron.forward").font(.footnote.weight(.semibold)).foregroundStyle(Color.urTertiary).accessibilityHidden(true)
            }
            .contentShape(Rectangle())
        }
        .accessibilityElement(children: .combine)
        .sheet(isPresented: $open) { BillRemindersSheet() }
    }
}

/// When they come: off, on the day, the day before or three days before, and the time. Each
/// choice is kept as it's made. Leave to notify is asked for as they're switched on; without it
/// they stay off, and it says where to allow them.
private struct BillRemindersSheet: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @Environment(\.scenePhase) private var phase
    @State private var setting = BillReminders.Setting.load()
    /// Notifications aren't allowed, so they stayed off.
    @State private var blocked = false
    @State private var permission: GuideReminder.Permission?

    var body: some View {
        let calendar = Calendar.app
        let on = setting.choice != .off
        NavigationStack {
            CompactForm {
                Section {
                    Picker("Bill reminders", selection: Binding(get: { setting.choice }, set: choose)) {
                        ForEach(BillReminders.Choice.allCases) { Text($0.title).tag($0) }
                    }
                    .pickerStyle(.inline)
                    .labelsHidden()
                } footer: {
                    if blocked || on && permission == .denied {
                        Text("Notifications are off for UrBudget. Allow them in the Settings app to get the reminder.").foregroundStyle(Color.urWarning)
                    } else {
                        Text("One notification a day at most, for the budget that's open.")
                    }
                }
                if on {
                    Section {
                        DatePicker(String(localized: "Time", comment: "The weekly check-in reminder's time of day, beside the picker that chooses it."),
                                   selection: Binding(get: { setting.date(calendar) }, set: { time in
                                       setting.hour = calendar.component(.hour, from: time)
                                       setting.minute = calendar.component(.minute, from: time)
                                       keep()
                                   }), displayedComponents: .hourAndMinute)
                            .environment(\.locale, .app)
                    }
                }
            }
            .navigationTitle("Bill reminders")
            .inlineTitle()
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() }.fontWeight(.semibold) } }
        }
        .sheetDetents([.medium, .large])
        .task(id: phase == .active) {
            guard phase == .active else { return }
            permission = await GuideReminder.permission()
        }
    }

    private func choose(_ choice: BillReminders.Choice) {
        let off = setting.choice == .off
        withAnimation(.snappy) {
            setting.choice = choice
            blocked = false
        }
        guard off, choice != .off else { return keep() }
        Task {
            if await GuideReminder.ask() {
                keep()
            } else {
                withAnimation(.snappy) {
                    setting.choice = .off
                    blocked = true
                }
            }
            permission = await GuideReminder.permission()
        }
    }

    private func keep() {
        setting.save()
        BillReminders.schedule(store, after: .milliseconds(300))
    }
}
