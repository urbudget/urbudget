import ActivityKit
import BackgroundTasks
import SwiftUI
import UIKit
import WidgetKit

/// Keeps the file the widgets draw (WidgetFile, in the App Group) up to date: after every change
/// the app publishes (a second after the last), when it comes to the front or goes to the back,
/// after a sync in the background, and just after midnight. The engine works out the figures
/// (`widgetSnapshot`); here they get the budget's number format, the app's language and what the
/// assistant adds when it's switched on.
@MainActor
enum WidgetSync {
    private static var pending: Task<Void, Never>?
    private static var writing: Task<Void, Never>?
    private static var again = false

    /// Writes the file a moment after the last change asks for it.
    static func schedule(_ store: BudgetStore, after delay: Duration = .seconds(1)) {
        pending?.cancel()
        pending = Task {
            try? await Task.sleep(for: delay)
            guard !Task.isCancelled else { return }
            await refresh(store)
        }
    }

    /// Writes it now, with the time iOS grants an app going to the back.
    static func flush(_ store: BudgetStore) {
        pending?.cancel()
        let id = UIApplication.shared.beginBackgroundTask(withName: "widgets")
        Task {
            await refresh(store)
            UIApplication.shared.endBackgroundTask(id)
        }
        WidgetBackground.schedule()
    }

    /// Writes the file. Asked for while a write is under way (a change landed, or the app went to
    /// the back, after that write had read the budget), it is written once more when that one
    /// ends, and the caller waits for it: dropped, the file kept the older figures until the next change.
    static func refresh(_ store: BudgetStore) async {
        if let writing {
            again = true
            return await writing.value
        }
        let task = Task {
            repeat {
                again = false
                await write(from: store)
            } while again
            writing = nil
        }
        writing = task
        await task.value
    }

    /// What `widgetSnapshot` is asked for: today, and this phone's warning window for bills.
    nonisolated static func ask(_ prefs: WidgetPrefs = .load()) -> JSON {
        ["today": .string(Dates.today), "billNudgeDays": .int(Int64(prefs.billDays))]
    }

    private static func write(from store: BudgetStore) async {
        guard !store.loading else { return }
        // The key the widgets' questions for the assistant carry (`WidgetLinkKey`), made the
        // first time through. Widgets drawn before it have questions without one, which the app
        // won't send for them: they're drawn again now, whether or not the file changes.
        if WidgetLinkKey.make() { WidgetCenter.shared.reloadAllTimelines() }
        // The file is read, decoded, compared and written off the main thread: this runs a second
        // after every change, often while a screen is still moving, and took a frame or more there.
        var file = await Task.detached(priority: .utility) { WidgetGroup.read() ?? WidgetFile() }.value
        if file.budgetKey != store.budgetKey {
            file = WidgetFile()
            file.budgetKey = store.budgetKey
        }
        file.language = AppLanguage.code
        // The figures as the engine gives them now, for the shopping runs: nil when it gave none
        // and the file keeps its older ones.
        var fresh: WidgetSnapshot?
        // The budget and window it's asked for. Either changed by the time it answers (another
        // budget opened, a new window chosen), the answer is of neither: dropped, and asked again.
        let window = WidgetPrefs.load()
        let asked = (store.identity, store.generation, window.billDays)
        if let budget = store.budget {
            file.format = format(budget)
            if let reply = try? await store.query("widgetSnapshot", ask(window)),
               let snapshot = await Task.detached(priority: .utility, operation: {
                   try? JSONDecoder().decode(WidgetSnapshot.self, from: reply.data())
               }).value {
                guard asked == (store.identity, store.generation, WidgetPrefs.load().billDays) else {
                    again = true
                    return
                }
                file.snapshot = snapshot
                file.format = format(snapshot)
                fresh = snapshot
            }
        } else {
            file.snapshot = nil
        }
        let prefs = WidgetPrefs.load()
        let status = try? await store.service("assistant_status")
        file.assistant.connected = status?.flag("ready") == true
        if file.assistant.connected, prefs.waiting, let reply = try? await store.service("assistant_waiting") {
            file.assistant.waiting = try? JSONDecoder().decode(WidgetAssistant.Waiting.self, from: reply.data())
        } else {
            file.assistant.waiting = nil
        }
        // The week's note shows beside the budget it was written about, not one opened since.
        file.assistant.note = WeeklyNote.saved().flatMap { $0.budget == nil || $0.budget == store.identity ? $0 : nil }
        guard asked == (store.identity, store.generation, WidgetPrefs.load().billDays) else { again = true; return }
        let finished = file
        await Task.detached(priority: .utility) { write(finished) }.value
        guard asked == (store.identity, store.generation, WidgetPrefs.load().billDays) else { again = true; return }
        ShoppingRuns.update(store, fresh)
    }

    /// The budget's way of writing amounts and dates, from the snapshot's own number format by
    /// Money.configure's rules: the same in the background, where Money hasn't seen the budget.
    nonisolated static func format(_ snapshot: WidgetSnapshot) -> WidgetFormat {
        let saved = snapshot.numberFormat
        let currency = snapshot.currency
        let symbol = Money.currencySymbol(currency)
        let decimal = saved?.decimal.flatMap { [".", ","].contains($0) ? $0 : nil } ?? "."
        let group = saved?.group.flatMap { [",", ".", " ", "'", ""].contains($0) ? $0 : nil } ?? ","
        let placement = saved?.symbol.flatMap { ["before", "after", "none"].contains($0) ? $0 : nil }
            ?? (symbol == currency ? "after" : "before")
        return WidgetFormat(decimal: decimal, group: group, symbolPlacement: placement, symbol: symbol, currency: currency,
                            dateFormat: snapshot.dateFormat ?? "iso")
    }

    /// The same from the budget as Money has it, for when the engine gave no snapshot.
    static func format(_ budget: JSON) -> WidgetFormat {
        let style = Money.format
        let currency = budget.text("currency", "SAR")
        return WidgetFormat(decimal: style.decimal, group: style.group, symbolPlacement: style.symbol,
                            symbol: Money.currencySymbol(currency), currency: currency, dateFormat: budget.text("dateFormat", "iso"))
    }

    /// Writes the file whole, then has the widgets draw it again; a file that says what the last
    /// one did is left alone.
    nonisolated static func write(_ file: WidgetFile) {
        guard let url = WidgetGroup.fileURL else { return }
        var stamped = file
        if let old = WidgetGroup.read() {
            var same = old
            same.writtenAt = file.writtenAt
            if same == file { return }
        }
        stamped.writtenAt = Date().timeIntervalSince1970
        guard let data = try? JSONEncoder().encode(stamped) else { return }
        try? data.write(to: url, options: .atomic)
        WidgetCenter.shared.reloadAllTimelines()
    }

    /// The figures again, outside the app's screens: after a sync in the background, or just
    /// after midnight. What the app wrote last (its format, the assistant's parts) stays.
    nonisolated static func refreshInBackground() {
        guard var file = WidgetGroup.read(), file.snapshot != nil else { return }
        let prefs = WidgetPrefs.load()
        do {
            try NativeCore.initialize(directory: BudgetRepository.directory())
            let ask: JSON = ["method": "widgetSnapshot", "params": WidgetSync.ask(prefs)]
            let reply: JSON
            do {
                reply = try NativeCore.service("query_budget", ask)
            } catch {
                // The library is open but no budget is yet: open the one in use, then ask again.
                _ = try NativeCore.service("load_budget", ["light": true])
                reply = try NativeCore.service("query_budget", ask)
            }
            let snapshot = try JSONDecoder().decode(WidgetSnapshot.self, from: reply.data())
            // Written by the app meanwhile, or asked for another window: what it has is newer.
            guard WidgetGroup.read()?.writtenAt == file.writtenAt, WidgetPrefs.load().billDays == prefs.billDays else { return }
            file.snapshot = snapshot
            file.format = format(snapshot)
            write(file)
        } catch {
            // A closed budget must not stay in the widget file. A transient
            // background failure alone says nothing about the open budget.
            if let library = try? NativeCore.service("library_snapshot"), library.has("activeId"),
               library["activeId"].isNull, WidgetGroup.read()?.writtenAt == file.writtenAt {
                write(WidgetFile())
            }
        }
    }
}

/// A refresh just after midnight, so the morning's widgets know the new day's bills and nudges
/// even when the app hasn't run. iOS decides when it runs; the widgets' own timeline keeps a
/// day's share and the days left moving meanwhile.
enum WidgetBackground {
    static let identifier = "app.urbudget.widgets"

    static func register() {
        BGTaskScheduler.shared.register(forTaskWithIdentifier: identifier, using: nil) { task in
            let work = Task.detached(priority: .utility) {
                WidgetSync.refreshInBackground()
                task.setTaskCompleted(success: true)
            }
            task.expirationHandler = { work.cancel() }
            schedule()
        }
    }

    static func schedule() {
        guard WidgetGroup.read()?.snapshot != nil else { return }
        let request = BGAppRefreshTaskRequest(identifier: identifier)
        request.earliestBeginDate = (WidgetDates.midnights(after: Date(), count: 1).first ?? Date()).addingTimeInterval(5 * 60)
        try? BGTaskScheduler.shared.submit(request)
    }
}

/// The assistant's weekly note for the widgets (Settings › Widgets › Weekly note): the first time
/// the app comes to the front after 6 pm on Sunday, one message to the assistant in a new
/// conversation, whose reply is saved for the widgets. Nothing else calls the AI service on its own.
@MainActor
enum WeeklyNote {
    private static var running = false
    /// How long to wait before asking again after a request that failed.
    nonisolated private static let retry: TimeInterval = 6 * 3600

    static func saved(_ defaults: UserDefaults = WidgetGroup.defaults) -> WidgetAssistant.Note? {
        guard let data = defaults.data(forKey: WidgetPrefs.Key.note) else { return nil }
        return try? JSONDecoder().decode(WidgetAssistant.Note.self, from: data)
    }

    /// The last Sunday at 6 pm, on or before `now`.
    nonisolated static func due(before now: Date, calendar: Calendar = .current) -> Date {
        var components = DateComponents()
        components.weekday = 1
        components.hour = 18
        return calendar.nextDate(after: now, matching: components, matchingPolicy: .nextTime, direction: .backward) ?? now
    }

    /// Whether a note is due: the switch is on, and none was written (or tried lately) since Sunday evening.
    nonisolated static func isDue(now: Date, note: WidgetAssistant.Note?, asked: Double, on: Bool, calendar: Calendar = .current) -> Bool {
        guard on else { return false }
        let sunday = due(before: now, calendar: calendar).timeIntervalSince1970
        if let note, note.writtenAt >= sunday { return false }
        return !(asked >= sunday && now.timeIntervalSince1970 - asked < retry)
    }

    /// The reply as the widget shows it: plain words on one line, at most about two sentences.
    nonisolated static func clean(_ text: String) -> String {
        var plain = text.replacingOccurrences(of: #"[*_#`>]+"#, with: "", options: .regularExpression)
        plain = plain.replacingOccurrences(of: #"\s+"#, with: " ", options: .regularExpression).trimmingCharacters(in: .whitespaces)
        guard plain.count > 220 else { return plain }
        let cut = String(plain.prefix(220))
        if let end = cut.lastIndex(where: { ".!?؟".contains($0) }) { return String(cut[...end]) }
        return cut + "…"
    }

    static func runIfDue(_ store: BudgetStore) {
        let defaults = WidgetGroup.defaults
        guard !running, store.budget != nil,
              isDue(now: Date(), note: saved(defaults), asked: defaults.double(forKey: WidgetPrefs.Key.noteAsked), on: WidgetPrefs.load(defaults).weeklyNote)
        else { return }
        running = true
        Task {
            defer { running = false }
            let budget = store.identity
            do {
                guard try await store.service("assistant_status").flag("ready") else { return }
                defaults.set(Date().timeIntervalSince1970, forKey: WidgetPrefs.Key.noteAsked)
                let screen: JSON = ["platform": "ios", "page": "assistant", "month": .string(Dates.currentMonth), "today": .string(Dates.today)]
                let thread = try await store.service("assistant_send", ["threadId": .null, "text": .string(prompt), "attachments": [], "screen": screen]).string
                for _ in 0..<90 {
                    try await Task.sleep(for: .seconds(2))
                    let view = try await store.service("assistant_thread", ["id": .string(thread)])
                    guard !view.flag("running") else { continue }
                    let reply = view.rows("entries").last { $0.text("kind") == "assistant" }?.text("text") ?? ""
                    let text = clean(reply)
                    guard !text.isEmpty else { return }
                    let note = WidgetAssistant.Note(text: text, threadId: thread, writtenAt: Date().timeIntervalSince1970, budget: budget)
                    defaults.set(try JSONEncoder().encode(note), forKey: WidgetPrefs.Key.note)
                    await WidgetSync.refresh(store)
                    return
                }
            } catch {
                // Tried again after `retry`, or next Sunday.
            }
        }
    }

    static var prompt: String {
        String(localized: "Write a note for my home-screen widget about how this week went, using this month's figures: at most two short sentences and 160 characters, plain text with no Markdown. Name the category to watch, if there is one.")
    }
}

/// A shopping run: what's left in a category on the Lock Screen and in the Dynamic Island while
/// you shop, kept up to date as purchases are recorded and as Settings › Widgets' privacy
/// switches change, and ended after two hours.
@MainActor
enum ShoppingRuns {
    static var supported: Bool { ActivityAuthorizationInfo().areActivitiesEnabled }

    static func start(_ categoryId: String, store: BudgetStore) {
        guard supported, let budget = store.budget, let category = budget.row("categories", id: categoryId) else { return }
        for activity in Activity<ShoppingRunAttributes>.activities { Task { await activity.end(nil, dismissalPolicy: .immediate) } }
        let name = category.text("name")
        let owner = store.pageOwner
        if store.month == Dates.currentMonth {
            guard let state = state(categoryId, store) else { return }
            request(categoryId, name, state, store)
            return
        }
        // A run is about what's left to spend now. With another month on screen the store's
        // figures are that month's, so today's are asked of the engine, as the widgets' are.
        Task {
            guard let reply = try? await store.query("widgetSnapshot", WidgetSync.ask()),
                  let snapshot = await Task.detached(priority: .userInitiated, operation: {
                      try? JSONDecoder().decode(WidgetSnapshot.self, from: reply.data())
                  }).value,
                  store.pageOwner == owner,
                  let shown = state(categoryId, store, snapshot) else { return }
            request(categoryId, name, shown, store)
        }
    }

    private static func request(_ categoryId: String, _ name: String, _ state: ShoppingRunAttributes.ContentState, _ store: BudgetStore) {
        let attributes = ShoppingRunAttributes(categoryId: categoryId, categoryName: name, language: AppLanguage.code, startedAt: Date(), budgetKey: store.budgetKey)
        do {
            _ = try Activity.request(attributes: attributes, content: ActivityContent(state: state, staleDate: Date().addingTimeInterval(ShoppingRunAttributes.length)))
        } catch {
            store.error = String(localized: "Live Activities are turned off for UrBudget in Settings.")
        }
    }

    /// What a run shows for a category: its figures this month, whichever month is on screen.
    /// They're the store's own while it shows this month, and otherwise `snapshot`'s, the
    /// engine's `widgetSnapshot` for today. With neither there's nothing to show, and a run
    /// keeps what it has: never another month's figures.
    static func state(_ categoryId: String, _ store: BudgetStore, _ snapshot: WidgetSnapshot? = nil,
                      prefs: WidgetPrefs = .load()) -> ShoppingRunAttributes.ContentState? {
        let figures: (available: Int64, assigned: Int64, activity: Int64)
        if store.month == Dates.currentMonth {
            guard let summary = store.summary?.rows("categories").first(where: { $0.text("id") == categoryId }) else { return nil }
            figures = (summary.long("available"), summary.long("assigned"), summary.long("activity"))
        } else {
            guard let snapshot, snapshot.month == Dates.currentMonth, let category = snapshot.category(categoryId) else { return nil }
            figures = (category.available, category.assigned, category.activity)
        }
        return content(available: figures.available, assigned: figures.assigned, activity: figures.activity, currency: store.currency, prefs: prefs)
    }

    /// A run's state from a category's figures, under Settings › Widgets' privacy switches, as the
    /// widgets follow them:
    /// - "Show colours without amounts" leaves both figures out: the run says how the category
    ///   stands, beside its bar and colour, and the system never holds a figure.
    /// - "Hide amounts while locked" marks them privacy-sensitive: the system hides them on the
    ///   Lock Screen and in StandBy, and they come back by themselves once the device is unlocked.
    ///
    /// The app's own Hide amounts doesn't change a run, as it doesn't change the widgets: its
    /// figures are exact.
    static func content(available: Int64, assigned: Int64, activity: Int64, currency: String,
                        prefs: WidgetPrefs) -> ShoppingRunAttributes.ContentState {
        let spent = max(0, -activity)
        let had = spent + max(0, available)
        let standing: ShoppingRunAttributes.ContentState.Standing = available < 0 ? .over : available > 0 ? .left : spent > 0 ? .spent : .empty
        let figures = !prefs.noAmounts
        return .init(left: figures ? exactMoney(available, currency) : nil, assigned: figures ? exactMoney(assigned, currency) : nil,
                     spent: available < 0 ? 1 : had > 0 ? Double(spent) / Double(had) : 0, over: available < 0,
                     hideLocked: prefs.hideWhileLocked, standing: standing)
    }

    /// Brings every run up to date with the budget and the privacy switches, and ends the ones
    /// that have run their time. `snapshot` is this month's figures as the engine has just given
    /// them for the widgets, which a run follows while another month is on screen.
    static func update(_ store: BudgetStore, _ snapshot: WidgetSnapshot? = nil) {
        let prefs = WidgetPrefs.load()
        for activity in Activity<ShoppingRunAttributes>.activities {
            let started = activity.attributes.startedAt
            let shown = activity.content.state
            if activity.attributes.budgetKey == nil || activity.attributes.budgetKey != store.budgetKey ||
                store.budget?.row("categories", id: activity.attributes.categoryId) == nil ||
                Date().timeIntervalSince(started) > ShoppingRunAttributes.length {
                Task { await activity.end(nil, dismissalPolicy: .immediate) }
            } else {
                let next = state(activity.attributes.categoryId, store, snapshot, prefs: prefs) ?? following(prefs, shown)
                if next != shown {
                    Task { await activity.update(ActivityContent(state: next, staleDate: started.addingTimeInterval(ShoppingRunAttributes.length))) }
                }
            }
        }
    }

    /// What a run shows under the switches as they are now, when there are no figures this month to
    /// make its state again from (another month on screen, and the engine not asked yet). Either
    /// switch takes effect at once, except that figures "Show colours without amounts" took away
    /// come back only with the next figures.
    static func following(_ prefs: WidgetPrefs, _ state: ShoppingRunAttributes.ContentState) -> ShoppingRunAttributes.ContentState {
        var state = state
        state.hideLocked = prefs.hideWhileLocked
        if prefs.noAmounts {
            state.left = nil
            state.assigned = nil
        }
        return state
    }

    static func end() {
        for activity in Activity<ShoppingRunAttributes>.activities { Task { await activity.end(nil, dismissalPolicy: .immediate) } }
    }

    static var running: String? { Activity<ShoppingRunAttributes>.activities.first?.attributes.categoryId }
}
