import SwiftUI

/// Learn, a page of its own from More: How budgeting works to start, the lessons in four tracks
/// (each ticked once its last step has been shown on this device), the practice budget, the
/// weekly check-in with its reminder, the pages' tours, the glossary, searchable, and the
/// website's guide. A lesson opens in the lesson player and Done comes back here.
struct GuideLearnView: View {
    @Environment(BudgetStore.self) private var store
    @AppStorage(Guide.lessonsKey) private var lessonsDone = ""
    @AppStorage(Guide.tasksKey) private var tasksDone = ""
    @AppStorage(Guide.reminderKey) private var guideReminder = "off"
    /// The reminder's day (ISO, Monday 1 to Sunday 7) and time, kept on this phone (GuideReminder.Time).
    @AppStorage(GuideReminder.Time.weekdayKey) private var reminderWeekday = GuideReminder.Time.standard.weekday
    @AppStorage(GuideReminder.Time.hourKey) private var reminderHour = GuideReminder.Time.standard.hour
    @AppStorage(GuideReminder.Time.minuteKey) private var reminderMinute = GuideReminder.Time.standard.minute
    @Environment(\.scenePhase) private var phase
    /// Whether the phone lets UrBudget notify, read again each time the page shows or the app comes back.
    @State private var reminderPermission: GuideReminder.Permission?
    @State private var learn: GuideLearn?
    @State private var lesson: GuideLessonRequest?
    @State private var query = ""
    @State private var checkin = false
    @State private var practiceTasks = false
    /// Notifications aren't allowed, so the reminder stayed off: said under its switch.
    @State private var reminderBlocked = false
    @State private var error: String?
    /// Where search opened Learn (Request 57): an item scrolled to, a term found in the glossary.
    /// Nothing starts: no lesson, practice or progress.
    var opening: GuideLearnOpening?

    init(opening: GuideLearnOpening? = nil) { self.opening = opening }

    var body: some View {
        ScrollViewReader { proxy in
            page
                .task(id: learn == nil) {
                    guard let opening, let learn else { return }
                    if opening.kind == "term", let term = learn.term(opening.id) { query = term.term }
                    try? await Task.sleep(for: .milliseconds(200))
                    proxy.scrollTo(opening.id, anchor: .top)
                }
        }
    }

    private var page: some View {
        let done = Guide.seen(lessonsDone)
        let currency = store.budget == nil ? (Locale.current.currency?.identifier ?? "SAR") : store.currency
        return AppList {
            if let minute = learn?.lesson("minute") { startSection(minute, done: done.contains("minute")) }
            ForEach(learn?.tracks ?? []) { track in
                let lessons = track.lessons.filter { $0.id != "minute" }
                if !lessons.isEmpty {
                    Section(track.title) {
                        ForEach(lessons) { item in
                            GuideLessonRow(lesson: item, done: done.contains(item.id)) { lesson = GuideLessonRequest(lesson: item.id) }
                        }
                    }
                }
            }
            if store.budget != nil {
                practiceSection
                checkinSection
                toursSection
            }
            if let learn { glossarySection(learn) }
            guideSection
        }
        .groupedList()
        // The glossary's keyboard goes as the page scrolls.
        .scrollDismissesKeyboard(.immediately)
        .navigationTitle("Learn")
        .inlineTitle()
        .task { if learn == nil { learn = await Task.detached(priority: .userInitiated) { Guide.learn() }.value } }
        .sheet(item: $lesson) { GuideLesson(lesson: $0.lesson, ending: .done, amount: { money($0, currency) }) }
        .sheet(isPresented: $checkin) { GuideCheckinSheet() }
        .sheet(isPresented: $practiceTasks) { GuidePracticeTasks() }
    }

    /// How budgeting works, first: the method in a minute.
    private func startSection(_ minute: GuideLessonInfo, done: Bool) -> some View {
        Section {
            Button { lesson = GuideLessonRequest(lesson: "minute") } label: {
                HStack(spacing: 12) {
                    Image(systemName: "graduationcap.fill").font(.title3).foregroundStyle(Color.urAccent)
                        .frame(width: 32).accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 2) {
                        Text("How budgeting works").font(.headline).foregroundStyle(Color.primary)
                        Text(minute.summary).font(.subheadline).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                    Spacer(minLength: 8)
                    if done {
                        Image(systemName: "checkmark.circle.fill").foregroundStyle(Color.urPositive).accessibilityLabel("Done")
                    }
                    Image(systemName: "chevron.forward").font(.caption.weight(.bold)).foregroundStyle(Color.urTertiary)
                        .accessibilityHidden(true)
                }
                .padding(.vertical, 4)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
        } header: {
            Text("Start here")
        }
    }

    /// The practice budget: open it or carry on, with how many tasks are done; in it, leave it.
    private var practiceSection: some View {
        let practice = GuidePractice.shared
        let inPractice = GuidePractice.isPractice(store.budget)
        let order = learn?.tasks.map(\.id) ?? []
        let count = Guide.seen(tasksDone).filter(order.contains).count
        let title = inPractice ? String(localized: "Tasks") : count > 0 ? String(localized: "Continue practice") : String(localized: "Open the practice budget")
        return Section {
            Button {
                if inPractice { practiceTasks = true } else { open(practice) }
            } label: {
                learnRow(title, detail: order.isEmpty ? "" : String(localized: "\(count) of \(order.count) tasks done", locale: .app),
                         symbol: "checklist.checked")
            }
            .disabled(practice.working || store.busy)
            if inPractice {
                Button { practice.leave(store) } label: {
                    learnRow(String(localized: "Leave practice"), detail: String(localized: "Back to your own budget."), symbol: "arrow.uturn.backward")
                }
                .disabled(practice.working || store.busy)
            }
        } header: {
            Text("Practice")
        } footer: {
            Text("A budget to try things in, with tasks that check themselves. It's kept on this device only and isn't synced.")
        }
    }

    /// Opens the practice budget and goes to Budget, where its tasks are.
    private func open(_ practice: GuidePractice) {
        practice.open(store)
        AppActions.shared.destination = AppActions.Destination(month: Dates.currentMonth)
    }

    /// The reminder's time as kept, with anything out of range back to Sunday at 18:00.
    private var reminderTime: GuideReminder.Time {
        let standard = GuideReminder.Time.standard
        return GuideReminder.Time(weekday: (1...7).contains(reminderWeekday) ? reminderWeekday : standard.weekday,
                                  hour: (0...23).contains(reminderHour) ? reminderHour : standard.hour,
                                  minute: (0...59).contains(reminderMinute) ? reminderMinute : standard.minute)
    }

    /// The weekly check-in, opened here, and its reminder with the day and time it comes.
    private var checkinSection: some View {
        let time = reminderTime
        let on = guideReminder == "on"
        let calendar = Calendar.app
        return Section {
            Button { checkin = true } label: {
                learnRow(String(localized: "Start the check-in"), detail: String(localized: "Five steps, about ten minutes."), symbol: "checklist")
            }
            Toggle(isOn: Binding(get: { on }, set: { setReminder($0) })) {
                // In the icon column, as the row above it (A6-F96).
                HStack(alignment: .firstTextBaseline, spacing: 12) {
                Image(systemName: "bell").foregroundStyle(Color.urAccent).frame(width: 28).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text("Weekly check-in reminder")
                    Text(reminderWhen(time, calendar: calendar)).font(.footnote).foregroundStyle(Color.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                    if on, reminderPermission == .allowed, let next = reminderNext(time, calendar: calendar) {
                        Text(next).font(.footnote).foregroundStyle(Color.secondary)
                    }
                    if reminderBlocked || (on && reminderPermission == .denied) {
                        Text("Notifications are off for UrBudget. Allow them in the Settings app to get the reminder.")
                            .font(.footnote).foregroundStyle(Color.urWarning).fixedSize(horizontal: false, vertical: true)
                            .padding(.top, 2)
                    }
                }
                }
            }
            if on {
                // Its words and its choice side by side, like Settings' Open on.
                HStack(spacing: 8) {
                    // Its own key: the older "Day" is a chart's calendar day, not a day of the week.
                    let day = String(localized: "reminder.day", defaultValue: "Day", comment: "The weekly check-in reminder's day of the week, beside the picker that chooses it.")
                    Text(day)
                    Spacer(minLength: 4)
                    Picker(day, selection: Binding(get: { time.weekday }, set: { changeReminder(GuideReminder.Time(weekday: $0, hour: time.hour, minute: time.minute)) })) {
                        ForEach(GuideReminder.weekdays(firstWeekday: calendar.firstWeekday), id: \.self) { iso in
                            Text(calendar.standaloneWeekdaySymbols[GuideReminder.Time.apple(iso: iso) - 1]).tag(iso)
                        }
                    }
                    .labelsHidden()
                    .fixedSize()
                }
                // The reminder's day and time start at its words, past the icon column.
                .padding(.leading, 40)
                DatePicker(String(localized: "Time", comment: "The weekly check-in reminder's time of day, beside the picker that chooses it."),
                           selection: Binding(get: { time.date(calendar) }, set: { changeReminder(time.with(time: $0, calendar)) }),
                           displayedComponents: .hourAndMinute)
                    .environment(\.locale, .app)
                    .padding(.leading, 40)
            }
        } header: {
            Text("Weekly check-in")
        }
        .task(id: "\(guideReminder)|\(phase == .active)") {
            guard phase == .active else { return }
            reminderPermission = await GuideReminder.permission()
        }
    }

    /// Under the reminder's switch: when it comes, the time as this phone writes it (12- or 24-hour).
    private func reminderWhen(_ time: GuideReminder.Time, calendar: Calendar) -> String {
        let day = calendar.standaloneWeekdaySymbols[GuideReminder.Time.apple(iso: time.weekday) - 1]
        let clock = time.date(calendar).formatted(Date.FormatStyle(date: .omitted, time: .shortened, calendar: calendar).locale(.app))
        // An iPad isn't a phone (A6-F56); the phone keeps its words.
        return UIDevice.current.userInterfaceIdiom == .pad ? String(localized: "Weekly on \(day) at \(clock), on this device.")
            : String(localized: "Weekly on \(day) at \(clock), on this phone.")
    }

    /// Once it's on and allowed, the next time it's planned for on this phone's clock.
    private func reminderNext(_ time: GuideReminder.Time, calendar: Calendar) -> String? {
        guard let next = GuideReminder.next(after: Date(), time, calendar: calendar) else { return nil }
        let planned = next.formatted(Date.FormatStyle(calendar: calendar).weekday(.abbreviated).day().month(.abbreviated).hour().minute().locale(.app))
        return String(localized: "Next reminder: \(planned)")
    }

    /// A new day or time while it's on: kept, and the one request waiting replaced with it.
    private func changeReminder(_ time: GuideReminder.Time) {
        time.save()
        Task { await GuideReminder.ensure() }
    }

    /// One row per page's tour: each goes to its tab, which starts it.
    private var toursSection: some View {
        Section {
            ForEach(Guide.tourPages, id: \.page) { item in
                Button { GuideTour.shared.ask(item.page) } label: {
                    learnRow(item.title, detail: "", symbol: item.symbol)
                }
            }
        } header: {
            Text("Tours")
        } footer: {
            Text("Where things are on each page, one at a time.")
        }
    }

    private func glossarySection(_ learn: GuideLearn) -> some View {
        let terms = Guide.search(learn.glossary, query)
        return Section {
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass").foregroundStyle(Color.secondary).accessibilityHidden(true)
                TextField("Search the glossary", text: $query)
                    .autocorrectionDisabled()
                if !query.isEmpty {
                    Button { query = "" } label: { Image(systemName: "xmark.circle.fill").foregroundStyle(Color.urTertiary) }
                        .buttonStyle(.borderless)
                        .accessibilityLabel("Clear")
                }
            }
            ForEach(terms) { term in
                GuideTermRow(term: term, lesson: learn.lesson(term.lesson ?? "")?.title) { lesson = GuideLessonRequest(lesson: $0) }
            }
        } header: {
            Text("Glossary")
        } footer: {
            Text("The words the app uses, in a line or two.")
        }
    }

    /// The website's short guide, last.
    private var guideSection: some View {
        Section {
            Button {
                Task {
                    do { _ = try await store.service("account_open", ["next": .string(AppGuide.path)]) } catch { self.error = error.localizedDescription }
                }
            } label: {
                learnRow(String(localized: "How this works"),
                         detail: String(localized: "A short guide: envelope budgeting in five steps and a weekly routine"), symbol: "safari")
            }
            if let error { FormErrorView(message: error) }
        }
    }

    private func learnRow(_ title: String, detail: String, symbol: String) -> some View {
        HStack(spacing: 12) {
            Image(systemName: symbol).foregroundStyle(Color.urAccent).frame(width: 28).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).foregroundStyle(Color.primary)
                if !detail.isEmpty {
                    Text(detail).font(.footnote).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 0)
        }
        .contentShape(Rectangle())
    }

    /// Switched on, asks for permission to notify (the first time) and schedules the reminder for
    /// the day and time kept; if notifications aren't allowed it stays off and says where to allow
    /// them. Switched off, nothing waits, and the day and time are kept for next time.
    private func setReminder(_ on: Bool) {
        reminderBlocked = false
        guard on else {
            guideReminder = "off"
            GuideReminder.turnOff()
            return
        }
        guideReminder = "on"
        Task {
            if await !GuideReminder.turnOn(reminderTime) {
                guideReminder = "off"
                withAnimation(.snappy) { reminderBlocked = true }
            }
            reminderPermission = await GuideReminder.permission()
        }
    }
}

/// A lesson in a list: its title and one line on it, ticked once done here.
struct GuideLessonRow: View {
    var lesson: GuideLessonInfo
    var done: Bool
    var open: () -> Void

    var body: some View {
        Button(action: open) {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(lesson.title).foregroundStyle(Color.primary)
                    if !lesson.summary.isEmpty {
                        Text(lesson.summary).font(.footnote).foregroundStyle(Color.secondary)
                    }
                }
                Spacer(minLength: 8)
                if done {
                    Image(systemName: "checkmark.circle.fill").foregroundStyle(Color.urPositive)
                        .accessibilityLabel("Done")
                }
                Image(systemName: "chevron.forward").font(.footnote.weight(.semibold)).foregroundStyle(Color.urTertiary)
                    .accessibilityHidden(true)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

/// A word of the glossary: the word, what it means, and its lesson.
struct GuideTermRow: View {
    var term: GuideTerm
    /// The title of the lesson that explains it, when there is one.
    var lesson: String?
    var open: (String) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(term.term).font(.body.weight(.semibold))
            Text(term.text).font(.subheadline).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
            if let id = term.lesson, lesson != nil {
                Button("Learn more") { open(id) }
                    .font(.subheadline.weight(.semibold))
                    .buttonStyle(.borderless)
                    .accessibilityHint(lesson ?? "")
            }
        }
        .padding(.vertical, 2)
    }
}

/// The ? in a main page's bar: that page's help.
struct GuidePageHelpButton: View {
    var page: String
    @State private var open = false

    var body: some View {
        Button { open = true } label: { Image(systemName: "questionmark.circle") }
            .accessibilityLabel("Help with this page")
            .sheet(isPresented: $open) { GuidePageHelp(page: page) }
    }
}

/// A page's help: its tour (while any of its stops is on screen), its lessons, and its words from
/// the glossary.
struct GuidePageHelp: View {
    var page: String
    @Environment(\.dismiss) private var dismiss
    @Environment(BudgetStore.self) private var store
    @AppStorage(Guide.lessonsKey) private var lessonsDone = ""
    @State private var learn: GuideLearn?
    @State private var lesson: GuideLessonRequest?
    /// Whether the tour has a stop to show, read as the help opens, over the page as it is.
    @State private var tours = false
    @Environment(\.searchHost) private var searchHost
    /// "Search Learn" was chosen: search opens on Learn once this sheet has gone (Request 57).
    @State private var searchingLearn = false

    var body: some View {
        let done = Guide.seen(lessonsDone)
        let help = learn?.pageHelp[page]
        let lessons = (help?.lessons ?? []).compactMap { learn?.lesson($0) }
        let terms = (help?.terms ?? []).compactMap { learn?.term($0) }
        let currency = store.currency
        NavigationStack {
            AppList {
                if searchHost != nil {
                    Section {
                        Button {
                            searchingLearn = true
                            dismiss()
                        } label: {
                            Label { Text("Search Learn").foregroundStyle(Color.primary) } icon: { Image(systemName: "magnifyingglass") }
                        }
                        .accessibilityHint("Closes help and searches lessons, words and tours")
                    }
                }
                if tours {
                    Section {
                        Button {
                            dismiss()
                            GuideTour.shared.ask(page)
                        } label: {
                            Label { Text("Tour of this page").foregroundStyle(Color.primary) } icon: { Image(systemName: "hand.point.up.left") }
                        }
                    }
                }
                if !lessons.isEmpty {
                    Section("Lessons") {
                        ForEach(lessons) { item in
                            GuideLessonRow(lesson: item, done: done.contains(item.id)) { lesson = GuideLessonRequest(lesson: item.id) }
                        }
                    }
                }
                if !terms.isEmpty {
                    Section("Words on this page") {
                        ForEach(terms) { term in
                            GuideTermRow(term: term, lesson: learn?.lesson(term.lesson ?? "")?.title) { lesson = GuideLessonRequest(lesson: $0) }
                        }
                    }
                }
            }
            .groupedList()
            .navigationTitle("Help with this page")
            .inlineTitle()
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Close") { dismiss() } } }
        }
        .task {
            if learn == nil { learn = await Task.detached(priority: .userInitiated) { Guide.learn() }.value }
            tours = GuideTour.shared.canTour(learn?.stops(page).map(\.stop) ?? [])
        }
        .sheet(item: $lesson) { GuideLesson(lesson: $0.lesson, ending: .done, amount: { money($0, currency) }) }
        .onDisappear { if searchingLearn { searchHost?.open(page: page, scope: .learn) } }
        // A lesson's Show me around, or Try it: the page takes over.
        .onChange(of: GuideTour.shared.request) { _, request in if request != nil { dismiss() } }
    }
}

/// How a number adds up, in the Unassigned sheet or a category's: the budget's own figures summed
/// under a rule to the number shown, what it means, the action (unless the sheet has it as a
/// button already), and Learn more for its lesson.
struct GuideExplainSection: View {
    var explanation: GuideExplanation
    /// Action kinds the sheet already offers as its own buttons.
    var skip: Set<String> = []
    var act: (GuideTip.Action) -> Void
    var learn: (String) -> Void
    @Environment(BudgetStore.self) private var store

    var body: some View {
        let currency = store.currency
        let action = explanation.action.flatMap { skip.contains($0.kind) ? nil : $0 }
        Section {
            VStack(spacing: 0) {
                ForEach(Array(explanation.lines.enumerated()), id: \.offset) { _, line in
                    figure(line.label, line.amount, currency: currency, bold: false)
                }
                Rectangle().fill(Color.primary.opacity(0.7)).frame(height: 1.5).padding(.vertical, 4)
                figure(explanation.total.label, explanation.total.amount, currency: currency, bold: true)
            }
            .padding(.vertical, 2)
            VStack(alignment: .leading, spacing: 10) {
                ForEach(Array(explanation.says.enumerated()), id: \.offset) { _, said in
                    Text(amounts: Guide.phrase(said.text, amounts: said.amounts, months: said.months, shown: store.month,
                                               money: { money($0, currency) }, monthName: Dates.monthName))
                        .font(.subheadline).fixedSize(horizontal: false, vertical: true)
                }
                HStack(spacing: 16) {
                    if let action {
                        Button(action.label) { act(action) }.buttonStyle(.borderedProminent).controlSize(.small)
                    }
                    Button("Learn more") { learn(explanation.lesson) }
                        .font(.subheadline.weight(.semibold)).buttonStyle(.borderless)
                }
            }
            .padding(.vertical, 4)
        } header: {
            Text("How it adds up")
        }
    }

    private func figure(_ label: String, _ amount: Int64, currency: String, bold: Bool) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text(label).font(bold ? .body.weight(.semibold) : .subheadline).foregroundStyle(bold ? Color.primary : Color.secondary)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 8)
            Text(amounts: money(amount, currency)).font(bold ? .body.weight(.bold) : .subheadline).monospacedDigit()
                .foregroundStyle(amount < 0 && bold ? Color.urNegative : Color.primary)
                .lineLimit(1).layoutPriority(1)
        }
        .padding(.vertical, 3)
        .accessibilityElement(children: .combine)
    }
}

extension Guide {
    /// How Unassigned or a category's Available adds up, for the month on screen, seen today as
    /// Budget's figures are (a loan minimum past due); none if the engine can't say.
    @MainActor static func explain(_ store: BudgetStore, _ subject: JSON) async -> GuideExplanation? {
        guard store.budget != nil else { return nil }
        let reply = try? await store.query("guideExplain", ["month": .string(store.month), "subject": subject, "asOfDate": .string(Dates.today)])
        return reply.flatMap(GuideExplanation.init)
    }
}
