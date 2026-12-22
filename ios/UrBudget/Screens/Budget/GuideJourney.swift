import SwiftUI
import UserNotifications

/// Your first month, on Budget under the tip (docs/plans/learn-the-method-2.md, part 5): the five
/// milestones, "2 of 5" and the next with its action; opened, all five with their ticks. It takes
/// the place of the getting-started steps. Milestones stay done once done (`Guide.sticky`).
struct GuideJourneyCard: View {
    var journey: GuideJourney
    var act: (GuideMilestone, GuideTip.Action) -> Void
    /// The weekly check-in, offered once money is in and has its jobs.
    var checkin: (() -> Void)?
    var hide: () -> Void
    @State private var open = false
    @State private var chosen: String?

    var body: some View {
        let next = Guide.nextMilestone(journey)
        let shown = journey.milestones.first { $0.id == chosen } ?? next
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Button { withAnimation(.snappy) { open.toggle(); chosen = nil } } label: {
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text("Your first month").font(.headline).foregroundStyle(Color.primary)
                        Text(verbatim: "·").foregroundStyle(Color.secondary).accessibilityHidden(true)
                        Text("\(journey.doneCount) of \(journey.milestones.count)").font(.subheadline).foregroundStyle(Color.secondary)
                        Image(systemName: "chevron.down").font(.caption.weight(.bold)).foregroundStyle(Color.secondary)
                            .rotationEffect(.degrees(open ? 180 : 0))
                            .accessibilityHidden(true)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(.isHeader)
                .accessibilityValue(open ? String(localized: "Expanded") : String(localized: "Collapsed"))
                Spacer(minLength: 4)
                Button(action: hide) {
                    Image(systemName: "xmark").font(.footnote.weight(.bold)).foregroundStyle(Color.secondary).frame(width: 28, height: 28)
                }
                .buttonStyle(.borderless)
                .accessibilityLabel("Hide")
            }
            ProgressView(value: Double(journey.doneCount), total: Double(max(1, journey.milestones.count))).tint(.urPositive)
            if open {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(journey.milestones) { milestone in
                        let selected = milestone.id == shown?.id
                        Button { withAnimation(.snappy) { chosen = milestone.id } } label: {
                            HStack(spacing: 10) {
                                Image(systemName: milestone.done ? "checkmark.circle.fill" : selected ? "circle.inset.filled" : "circle")
                                    .foregroundStyle(milestone.done ? Color.urPositive : selected ? Color.urAccent : Color.secondary)
                                Text(milestone.title).foregroundStyle(milestone.done ? Color.secondary : Color.primary)
                                    .fontWeight(selected ? .semibold : .regular)
                                Spacer(minLength: 0)
                            }
                            .padding(.vertical, 5)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityValue(milestone.done ? String(localized: "Done") : "")
                    }
                }
                .transition(.opacity)
            }
            if let shown {
                if !open { Text("Next: \(shown.title)").font(.subheadline.weight(.semibold)).fixedSize(horizontal: false, vertical: true) }
                Text(shown.text).font(.subheadline).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
                if !shown.done, shown.action != nil || shown.other != nil {
                    HStack(spacing: 16) {
                        if let action = shown.action {
                            Button(action.label) { act(shown, action) }.buttonStyle(.borderedProminent).controlSize(.small)
                        }
                        if let other = shown.other {
                            Button(other.label) { act(shown, other) }.font(.subheadline.weight(.semibold)).buttonStyle(.borderless)
                        }
                    }
                }
            }
            if let checkin {
                Button(action: checkin) { Label("Weekly check-in", systemImage: "checklist").font(.subheadline.weight(.semibold)) }
                    .buttonStyle(.borderless)
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.urAccent.opacity(0.08), in: RoundedRectangle(cornerRadius: 18, style: .continuous))
        // A milestone just done: on to the next.
        .onChange(of: journey.doneCount) { _, _ in chosen = nil }
    }
}

/// The first month in numbers, once all five milestones are done: shown this once, then gone.
struct GuideJourneySummary: View {
    var summary: AttributedString?
    var hide: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Image(systemName: "checkmark.seal.fill").foregroundStyle(Color.urPositive).accessibilityHidden(true)
                Text("All five milestones done").font(.headline).frame(maxWidth: .infinity, alignment: .leading)
                    .accessibilityAddTraits(.isHeader)
                Button(action: hide) {
                    Image(systemName: "xmark").font(.footnote.weight(.bold)).foregroundStyle(Color.secondary).frame(width: 28, height: 28)
                }
                .buttonStyle(.borderless)
                .accessibilityLabel("Hide")
            }
            if let summary {
                Text(amounts: summary).font(.subheadline).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.urPositive.opacity(0.1), in: RoundedRectangle(cornerRadius: 18, style: .continuous))
    }
}

/// The weekly check-in: the routine's five steps in order, each ticked when there's nothing to do
/// in it this week, with what it found and its action, and the line it ends with. Its actions open
/// here, over it, so the routine carries on where it was.
struct GuideCheckinSheet: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var checkin: GuideCheckin?
    @State private var flow: Flow?
    @State private var editing: TransactionEditorRequest?
    @State private var path: [RegisterTarget] = []

    private enum Flow: Identifiable {
        case unassigned, move(MoveRequest), planning, reconcile(JSON), importFile

        var id: String {
            switch self {
            case .unassigned: return "unassigned"
            case .move(let request): return "move:\(request.category):\(request.direction)"
            case .planning: return "planning"
            case .reconcile(let account): return "reconcile:\(account.text("id"))"
            case .importFile: return "import"
            }
        }
    }

    var body: some View {
        let currency = store.currency
        let fill = { (phrase: GuidePhrase) in
            Guide.phrase(phrase.text, amounts: phrase.amounts, months: phrase.months, shown: Dates.currentMonth,
                         money: { money($0, currency) }, monthName: Dates.monthName)
        }
        NavigationStack(path: $path) {
            AppList {
                Section {
                    Text("Five steps, about ten minutes.").foregroundStyle(Color.secondary)
                        .listRowBackground(Color.clear)
                        .listRowInsets(EdgeInsets(top: 0, leading: 4, bottom: 0, trailing: 4))
                }
                if let checkin {
                    Section {
                        ForEach(Array(checkin.steps.enumerated()), id: \.element.id) { index, step in
                            row(step, number: index + 1, detail: fill(step.detail))
                        }
                    }
                    Section {
                        Label { Text(amounts: fill(checkin.closing)).fixedSize(horizontal: false, vertical: true) } icon: {
                            Image(systemName: "flag.checkered").foregroundStyle(Color.urPositive)
                        }
                        .font(.subheadline)
                    }
                }
            }
            .groupedList()
            .tightTop()
            .navigationTitle("Weekly check-in")
            .inlineTitle()
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } } }
            .navigationDestination(for: RegisterTarget.self) { TransactionsList(target: $0) }
        }
        .sheetDetents([.large])
        .task(id: store.version) {
            guard store.budget != nil, let reply = try? await store.query("guideCheckin", ["today": .string(Dates.today)]),
                  !Task.isCancelled else { return }
            let next = GuideCheckin(reply)
            // Everything has a category now: from the register it was done in, back to the
            // check-in for the next step, as the other steps' sheets come back to it by closing.
            let categorized = Guide.stepDone("categorize", was: checkin, now: next)
            if next != checkin { withAnimation(.snappy) { checkin = next } }
            if categorized && !path.isEmpty {
                // Once the transaction form over the register has gone.
                try? await Task.sleep(for: .milliseconds(500))
                if !Task.isCancelled { withAnimation { path = [] } }
            }
        }
        .sheet(item: $flow) { flow in
            switch flow {
            case .unassigned:
                UnassignedSheet(assignTo: {
                    self.flow = .move(MoveRequest(category: Unassigned, direction: (store.summary?.long("readyToAssign") ?? 0) < 0 ? "from" : "to"))
                }, editIncome: { self.flow = .planning })
            case .move(let request): MoveMoneySheet(request: request, summary: store.summary)
            case .planning: BudgetPlanningForm(month: store.month)
            case .reconcile(let account): ReconcileSheet(account: account)
            case .importFile: BankFileImportView()
            }
        }
        .cover(item: $editing) { TransactionEditor(request: $0) }
    }

    private func row(_ step: GuideCheckin.Step, number: Int, detail: AttributedString) -> some View {
        HStack(alignment: .top, spacing: 12) {
            ZStack {
                if step.done {
                    Image(systemName: "checkmark.circle.fill").font(.title3).foregroundStyle(Color.urPositive)
                } else {
                    Circle().strokeBorder(Color.urAccent, lineWidth: 1.5).frame(width: 24, height: 24)
                    Text(verbatim: "\(number)").font(.footnote.weight(.bold)).foregroundStyle(Color.urAccent)
                }
            }
            .frame(width: 26, height: 26)
            .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 4) {
                Text(step.title).font(.body.weight(.semibold)).foregroundStyle(step.done ? Color.secondary : Color.primary)
                    .fixedSize(horizontal: false, vertical: true)
                Text(amounts: detail).font(.subheadline).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
                if !step.done, step.action != nil || step.other != nil {
                    HStack(spacing: 16) {
                        if let action = step.action {
                            Button(action.label) { act(action, step) }.buttonStyle(.borderedProminent).controlSize(.small)
                        }
                        if let other = step.other {
                            Button(other.label) { act(other, step) }.font(.subheadline.weight(.semibold)).buttonStyle(.borderless)
                        }
                    }
                    .padding(.top, 4)
                }
            }
            // The line under every step starts at its words, a step with buttons too.
            .alignmentGuide(.listRowSeparatorLeading) { $0[.leading] }
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .contain)
        .accessibilityValue(step.done ? String(localized: "Done") : "")
    }

    /// A step's button, as the app's own flow for it.
    private func act(_ action: GuideTip.Action, _ step: GuideCheckin.Step) {
        switch action.kind {
        // The form's tour starts by itself the first time it's opened from here.
        case "add": editing = TransactionEditorRequest(guided: true)
        case "import": flow = .importFile
        case "categorize": path.append(.needsCategory(on: Dates.today))
        case "reconcile":
            if let id = step.accountId, let account = store.budget?.row("accounts", id: id) { flow = .reconcile(account) }
        case "cover":
            if let id = step.categoryId { flow = .move(MoveRequest(category: id, direction: "from")) }
        // The loans' step: money into a loan's category for a minimum it doesn't cover yet.
        case "fund":
            if let id = step.categoryId { flow = .move(MoveRequest(category: id, direction: "to")) }
        case "assign": flow = .unassigned
        default: break
        }
    }
}

/// The weekly check-in's reminder, off unless switched on in Learn: a notification on this phone
/// on the day and at the time chosen there (Sunday at 18:00 until then), which opens the check-in on
/// Budget. It's one repeating request, always under `id`: a change replaces it, never adds a
/// second. Asking for permission waits until it's switched on. The words are the same every week,
/// with nothing from the budget in them.
enum GuideReminder {
    static let id = "guide.weeklyCheckin"

    /// When it comes, as this phone keeps it (never synced): an ISO weekday, Monday 1 to Sunday 7,
    /// and a time on the phone's clock.
    struct Time: Equatable {
        var weekday: Int
        var hour: Int
        var minute: Int

        static let standard = Time(weekday: 7, hour: 18, minute: 0)
        static let weekdayKey = "guide.reminder.weekday", hourKey = "guide.reminder.hour", minuteKey = "guide.reminder.minute"

        /// Apple's weekday (`DateComponents.weekday`, Sunday 1 to Saturday 7) for an ISO one, and back.
        static func apple(iso: Int) -> Int { (iso % 7) + 1 }
        static func iso(apple: Int) -> Int { ((apple + 5) % 7) + 1 }

        /// The time kept on this phone, or Sunday at 18:00 for any part not kept or not valid.
        static func load(_ defaults: UserDefaults = .standard) -> Time {
            func number(_ key: String, _ range: ClosedRange<Int>, _ fallback: Int) -> Int {
                (defaults.object(forKey: key) as? Int).flatMap { range.contains($0) ? $0 : nil } ?? fallback
            }
            return Time(weekday: number(weekdayKey, 1...7, standard.weekday), hour: number(hourKey, 0...23, standard.hour),
                        minute: number(minuteKey, 0...59, standard.minute))
        }

        func save(_ defaults: UserDefaults = .standard) {
            defaults.set(weekday, forKey: Self.weekdayKey)
            defaults.set(hour, forKey: Self.hourKey)
            defaults.set(minute, forKey: Self.minuteKey)
        }

        /// What the calendar trigger matches: the weekday as Apple numbers it, the hour and minute.
        var components: DateComponents {
            var when = DateComponents()
            when.weekday = Self.apple(iso: weekday)
            when.hour = hour
            when.minute = minute
            return when
        }

        /// This time on a day, for the time picker; the day itself doesn't matter.
        func date(_ calendar: Calendar = .current) -> Date {
            calendar.date(bySettingHour: hour, minute: minute, second: 0, of: Date()) ?? Date()
        }

        func with(time date: Date, _ calendar: Calendar = .current) -> Time {
            Time(weekday: weekday, hour: calendar.component(.hour, from: date), minute: calendar.component(.minute, from: date))
        }
    }

    /// The seven ISO weekdays in the order the region's week runs, from `firstWeekday` (Apple's
    /// numbering, `Calendar.firstWeekday`): Monday first in most of Europe, Sunday first in the US,
    /// Saturday first in much of the Middle East.
    static func weekdays(firstWeekday: Int) -> [Int] {
        (0..<7).map { Time.iso(apple: ((firstWeekday - 1 + $0) % 7) + 1) }
    }

    static func trigger(_ time: Time = .standard) -> UNCalendarNotificationTrigger {
        UNCalendarNotificationTrigger(dateMatching: time.components, repeats: true)
    }

    /// The next time it's planned for after `now`, matched as the calendar trigger matches it: a
    /// time the clocks skip is the first time after the gap, and a time they repeat comes once.
    /// iOS decides the delivery itself; this is what the app says to expect.
    static func next(after now: Date, _ time: Time, calendar: Calendar = .current) -> Date? {
        calendar.nextDate(after: now, matching: time.components, matchingPolicy: .nextTime, repeatedTimePolicy: .first, direction: .forward)
    }

    /// Under the reminder's switch: when it comes, the time as this phone writes it (12- or 24-hour).
    @MainActor static func when(_ time: Time = .load(), calendar: Calendar = .app) -> String {
        let day = calendar.standaloneWeekdaySymbols[Time.apple(iso: time.weekday) - 1]
        let clock = time.date(calendar).formatted(Date.FormatStyle(date: .omitted, time: .shortened, calendar: calendar).locale(.app))
        // An iPad isn't a phone (A6-F56); the phone keeps its words.
        return UIDevice.current.userInterfaceIdiom == .pad ? String(localized: "Weekly on \(day) at \(clock), on this device.")
            : String(localized: "Weekly on \(day) at \(clock), on this phone.")
    }

    /// Whether this phone lets UrBudget notify.
    enum Permission { case allowed, denied, notAsked }

    static func permission() async -> Permission {
        switch await UNUserNotificationCenter.current().notificationSettings().authorizationStatus {
        case .authorized, .provisional, .ephemeral: return .allowed
        case .denied: return .denied
        default: return .notAsked
        }
    }

    /// Asks for permission if it hasn't been, and schedules the reminder; false when notifications
    /// aren't allowed.
    static func turnOn(_ time: Time = .load()) async -> Bool {
        guard (try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound])) == true else { return false }
        return await schedule(time)
    }

    /// The one request, for `time`: added under `id`, which replaces the one waiting.
    @discardableResult
    static func schedule(_ time: Time) async -> Bool {
        let center = UNUserNotificationCenter.current()
        let content = UNMutableNotificationContent()
        content.title = String(localized: "Weekly check-in")
        content.body = String(localized: "A few minutes with your budget: bring in what you spent and give new money its jobs.")
        content.sound = .default
        // Taken away first too: a request never waits beside another for the check-in.
        center.removePendingNotificationRequests(withIdentifiers: [id])
        do {
            try await center.add(UNNotificationRequest(identifier: id, content: content, trigger: trigger(time)))
            return true
        } catch {
            return false
        }
    }

    /// Nothing waits; the time chosen is kept for when it's switched on again.
    static func turnOff() {
        UNUserNotificationCenter.current().removePendingNotificationRequests(withIdentifiers: [id])
    }

    /// Whether what waits is the one request for `time`.
    static func matches(_ pending: [UNNotificationRequest], _ time: Time) -> Bool {
        let ours = pending.filter { $0.identifier == id }
        guard ours.count == 1, let trigger = ours[0].trigger as? UNCalendarNotificationTrigger else { return false }
        return trigger.repeats && trigger.dateComponents == time.components
    }

    /// As the app opens or comes back (after an update, a restore, or leave to notify given in the
    /// Settings app): switched on with leave to notify, exactly one request waits, for the time
    /// chosen; switched off, none does.
    static func ensure(_ defaults: UserDefaults = .standard) async {
        guard defaults.string(forKey: Guide.reminderKey) == "on" else { return turnOff() }
        guard await permission() == .allowed else { return }
        let time = Time.load(defaults)
        if matches(await UNUserNotificationCenter.current().pendingNotificationRequests(), time) { return }
        await schedule(time)
    }
}
