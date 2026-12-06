import ActivityKit
import AppIntents
import SwiftUI
import WidgetKit

// UrBudget's widgets, its New transaction control and the shopping run's Live Activity. They draw
// the file the app writes into the App Group (UrBudget/Widgets/WidgetModel.swift) and never open
// the budget themselves.

@main
struct UrBudgetWidgets: WidgetBundle {
    var body: some Widget {
        LeftToSpendWidget()
        EnvelopesWidget()
        UnassignedWidget()
        QuickAddWidget()
        SpendingWidget()
        ComingUpWidget()
        MonthWidget()
        NeedsYouWidget()
        AskWidget()
        AssistantWidget()
        WeeklyNoteWidget()
        ShoppingRunWidget()
        MoreWidgets().body
        if #available(iOS 18.0, *) {
            NewTransactionControl()
        }
    }
}

/// The widgets the plan's section 8 added (UrBudget/Widgets/WidgetMore.swift).
struct MoreWidgets: WidgetBundle {
    var body: some Widget {
        SafeToSpendWidget()
        GoalWidget()
        AccountsWidget()
        RecentWidget()
        PaydayWidget()
        NoSpendWidget()
        PaceWidget()
        RunwayWidget()
        BillCalendarWidget()
        KeypadWidget()
        UsualsWidget()
    }
}

// MARK: - Timelines

struct BudgetEntry: TimelineEntry {
    var date: Date
    var context: WidgetContext?
    /// How much the widget matters at this entry, for a stack that turns to the one that does.
    var relevance: TimelineEntryRelevance?
}

/// The entry for `date`, from the file as it is now.
private func entry(_ date: Date, sample: Bool = false, kind: String? = nil) -> BudgetEntry {
    if sample { return BudgetEntry(date: WidgetSample.date, context: WidgetContext(file: WidgetSample.file(), prefs: WidgetPrefs(), date: WidgetSample.date)) }
    guard let file = WidgetGroup.read() else { return BudgetEntry(date: date, context: nil) }
    let context = WidgetContext(file: file, prefs: .load(), date: date, key: WidgetLinkKey.current())
    return BudgetEntry(date: date, context: context, relevance: kind.map { TimelineEntryRelevance(score: WidgetRelevance.score($0, context)) })
}

/// Now, then each of the next midnights: a day's share and the days left move on by themselves.
/// The app reloads the widgets whenever the budget changes. The usual adds the moment its
/// "Added" and Undo go away.
private func budgetTimeline(_ now: Date, kind: String? = nil) -> Timeline<BudgetEntry> {
    let midnights = WidgetDates.midnights(after: now, count: 3)
    var dates = [now] + midnights.dropLast()
    if kind == "Usuals", let added = WidgetPrefs.load().added {
        let gone = Date(timeIntervalSince1970: added.at + UsualAdded.shown)
        if gone > now { dates = (dates + [gone]).sorted() }
    }
    return Timeline(entries: dates.map { entry($0, kind: kind) }, policy: .after(midnights.last ?? now.addingTimeInterval(86_400)))
}

struct BudgetProvider: TimelineProvider {
    /// The widget's kind, for one that says when it matters or changes by itself.
    var kind: String?

    func placeholder(in context: Context) -> BudgetEntry { entry(Date(), sample: true) }
    func getSnapshot(in context: Context, completion: @escaping (BudgetEntry) -> Void) {
        let now = entry(Date())
        completion(context.isPreview && now.context?.snapshot?.hasMore != true ? entry(Date(), sample: true) : now)
    }
    func getTimeline(in context: Context, completion: @escaping (Timeline<BudgetEntry>) -> Void) { completion(budgetTimeline(Date(), kind: kind)) }
}

struct ConfiguredEntry<Intent: WidgetConfigurationIntent>: TimelineEntry {
    var date: Date
    var context: WidgetContext?
    var intent: Intent
    var relevance: TimelineEntryRelevance?
}

struct ConfiguredProvider<Intent: WidgetConfigurationIntent>: AppIntentTimelineProvider {
    var kind: String?

    func placeholder(in context: Context) -> ConfiguredEntry<Intent> {
        let sample = entry(Date(), sample: true)
        return ConfiguredEntry(date: sample.date, context: sample.context, intent: Intent())
    }
    func snapshot(for configuration: Intent, in context: Context) async -> ConfiguredEntry<Intent> {
        var now = entry(Date())
        if context.isPreview && now.context?.snapshot?.hasMore != true { now = entry(Date(), sample: true) }
        return ConfiguredEntry(date: now.date, context: now.context, intent: configuration)
    }
    func timeline(for configuration: Intent, in context: Context) async -> Timeline<ConfiguredEntry<Intent>> {
        let plain = budgetTimeline(Date(), kind: kind)
        let entries = plain.entries.map { ConfiguredEntry(date: $0.date, context: $0.context, intent: configuration, relevance: $0.relevance) }
        return Timeline(entries: entries, policy: plain.policy)
    }
}

private func name(_ key: String.LocalizationValue) -> String {
    String(localized: key, bundle: WidgetL10n.bundle(WidgetGroup.read()?.language ?? (Locale.preferredLanguages.first?.hasPrefix("ar") == true ? "ar" : "en")))
}

// MARK: - Widgets

struct LeftToSpendWidget: Widget {
    var body: some WidgetConfiguration {
        AppIntentConfiguration(kind: "LeftToSpend", intent: LeftToSpendIntent.self, provider: ConfiguredProvider<LeftToSpendIntent>(kind: "LeftToSpend")) { entry in
            LeftToSpendView(context: entry.context, categoryId: entry.intent.category?.id)
        }
        .configurationDisplayName(name("Left to spend"))
        .description(name("What's left in a category, and what that is a day."))
        .supportedFamilies([.systemSmall, .accessoryCircular, .accessoryRectangular])
    }
}

struct EnvelopesWidget: Widget {
    var body: some WidgetConfiguration {
        AppIntentConfiguration(kind: "Envelopes", intent: EnvelopesIntent.self, provider: ConfiguredProvider<EnvelopesIntent>()) { entry in
            EnvelopesView(context: entry.context, show: entry.intent.show.show, pinned: entry.intent.categories?.map(\.id) ?? [],
                          group: entry.intent.group?.id)
        }
        .configurationDisplayName(name("Envelopes"))
        .description(name("Your categories with what's available, and anything that needs you."))
        .supportedFamilies([.systemMedium, .systemLarge])
    }
}

struct UnassignedWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "Unassigned", provider: BudgetProvider(kind: "Unassigned")) { UnassignedView(context: $0.context) }
            .configurationDisplayName(name("Unassigned"))
            .description(name("Money waiting for a job, and transactions that need a category."))
            .supportedFamilies([.systemSmall, .accessoryInline])
    }
}

struct QuickAddWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "QuickAdd", provider: BudgetProvider()) { QuickAddView(context: $0.context) }
            .configurationDisplayName(name("Quick add"))
            .description(name("Record a purchase, with the payees you use most filled in."))
            .supportedFamilies([.systemSmall, .systemMedium])
    }
}

struct SpendingWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "Spending", provider: BudgetProvider()) { SpendingView(context: $0.context) }
            .configurationDisplayName(name("Spending"))
            .description(name("What you've spent today and this month, and a button to add a transaction."))
            .supportedFamilies([.systemSmall, .systemMedium])
    }
}

struct ComingUpWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "ComingUp", provider: BudgetProvider(kind: "ComingUp")) { ComingUpView(context: $0.context) }
            .configurationDisplayName(name("Coming up"))
            .description(name("Bills due in the next two weeks, and whether their money is there. Small, it's the next bill alone."))
            .supportedFamilies([.systemSmall, .systemMedium, .systemLarge, .accessoryRectangular])
    }
}

struct MonthWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "Month", provider: BudgetProvider()) { MonthView(context: $0.context) }
            .configurationDisplayName(name("Month"))
            .description(name("The month's totals, spending against an even pace, and what needs you."))
            .supportedFamilies([.systemLarge])
    }
}

struct NeedsYouWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "NeedsYou", provider: BudgetProvider(kind: "NeedsYou")) { NeedsYouView(context: $0.context) }
            .configurationDisplayName(name("Needs you"))
            .description(name("Quiet until something needs you, with the one button that fixes it."))
            .supportedFamilies([.systemSmall])
    }
}

struct AskWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "AssistantAsk", provider: BudgetProvider()) { AskView(context: $0.context) }
            .configurationDisplayName(name("Ask the assistant"))
            .description(name("The assistant's questions and a receipt reader, a tap away."))
            .supportedFamilies([.systemMedium])
    }
}

struct AssistantWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "Assistant", provider: BudgetProvider()) { AssistantSmallView(context: $0.context) }
            .configurationDisplayName(name("Assistant"))
            .description(name("Changes waiting for you, or this week's note."))
            .supportedFamilies([.systemSmall])
    }
}

struct WeeklyNoteWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "WeeklyNote", provider: BudgetProvider()) { WeeklyNoteView(context: $0.context) }
            .configurationDisplayName(name("This week"))
            .description(name("Two sentences from the assistant about your week."))
            .supportedFamilies([.systemMedium])
    }
}

// MARK: - More widgets (the plan's section 8)

struct SafeToSpendWidget: Widget {
    var body: some WidgetConfiguration {
        AppIntentConfiguration(kind: "SafeToSpend", intent: SafeToSpendIntent.self, provider: ConfiguredProvider<SafeToSpendIntent>(kind: "SafeToSpend")) { entry in
            SafeToSpendWidgetView(context: entry.context, show: entry.intent.show.show, pinned: entry.intent.categories?.map(\.id) ?? [],
                                  group: entry.intent.group?.id)
        }
        .configurationDisplayName(name("Safe to spend"))
        .description(name("What's left to spend today across your everyday categories."))
        .supportedFamilies([.systemSmall, .accessoryCircular, .accessoryInline])
    }
}

struct GoalWidget: Widget {
    var body: some WidgetConfiguration {
        AppIntentConfiguration(kind: "Goal", intent: GoalIntent.self, provider: ConfiguredProvider<GoalIntent>()) { entry in
            GoalWidgetView(context: entry.context, categoryId: entry.intent.category?.id)
        }
        .configurationDisplayName(name("Target"))
        .description(name("A target filling up, and what it still needs."))
        .supportedFamilies([.systemSmall, .accessoryCircular])
    }
}

struct AccountsWidget: Widget {
    var body: some WidgetConfiguration {
        AppIntentConfiguration(kind: "Accounts", intent: AccountsIntent.self, provider: ConfiguredProvider<AccountsIntent>()) { entry in
            AccountsWidgetView(context: entry.context, accountId: entry.intent.account?.id)
        }
        .configurationDisplayName(name("Accounts"))
        .description(name("Your balances and net worth."))
        .supportedFamilies([.systemSmall, .systemMedium])
    }
}

struct RecentWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "Recent", provider: BudgetProvider()) { RecentWidgetView(context: $0.context) }
            .configurationDisplayName(name("Recent"))
            .description(name("Your latest transactions, and a button to add one."))
            .supportedFamilies([.systemMedium, .systemLarge])
    }
}

struct PaydayWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "Payday", provider: BudgetProvider(kind: "Payday")) { PaydayWidgetView(context: $0.context) }
            .configurationDisplayName(name("Until payday"))
            .description(name("Days until your next pay, and what you have a day until then."))
            .supportedFamilies([.systemSmall, .accessoryInline])
    }
}

struct NoSpendWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "NoSpend", provider: BudgetProvider()) { NoSpendWidgetView(context: $0.context) }
            .configurationDisplayName(name("No-spend days"))
            .description(name("The days this month you spent nothing, and your run of them."))
            .supportedFamilies([.systemSmall, .systemMedium])
    }
}

struct PaceWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "Pace", provider: BudgetProvider()) { PaceWidgetView(context: $0.context) }
            .configurationDisplayName(name("Pace"))
            .description(name("This month's spending against an even pace."))
            .supportedFamilies([.systemSmall, .accessoryCircular])
    }
}

struct RunwayWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "Runway", provider: BudgetProvider()) { RunwayWidgetView(context: $0.context) }
            .configurationDisplayName(name("Runway"))
            .description(name("How many days your cash lasts at the pace you spend."))
            .supportedFamilies([.systemSmall])
    }
}

struct BillCalendarWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "BillCalendar", provider: BudgetProvider()) { BillCalendarWidgetView(context: $0.context) }
            .configurationDisplayName(name("Bill calendar"))
            .description(name("Five weeks of bills and paydays at a glance."))
            .supportedFamilies([.systemLarge])
    }
}

struct KeypadWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: KeypadAmount.kind, provider: BudgetProvider()) { KeypadWidgetView(context: $0.context) }
            .configurationDisplayName(name("Keypad"))
            .description(name("Type an amount right on the widget, then add the transaction."))
            .supportedFamilies([.systemLarge])
    }
}

struct UsualsWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "Usuals", provider: BudgetProvider(kind: "Usuals")) { UsualsWidgetView(context: $0.context) }
            .configurationDisplayName(name("The usual"))
            .description(name("One tap adds a purchase you make all the time."))
            .supportedFamilies([.systemMedium])
    }
}

// MARK: - New transaction control

@available(iOS 18.0, *)
struct NewTransactionControl: ControlWidget {
    var body: some ControlWidgetConfiguration {
        StaticControlConfiguration(kind: "NewTransaction") {
            ControlWidgetButton(action: NewTransactionControlIntent()) {
                Label(name("New transaction"), systemImage: "plus.circle")
            }
        }
        .displayName(LocalizedStringResource("New transaction"))
        .description(LocalizedStringResource("Opens UrBudget on a new transaction."))
    }
}

// MARK: - Shopping run

struct ShoppingRunWidget: Widget {
    var body: some WidgetConfiguration {
        ActivityConfiguration(for: ShoppingRunAttributes.self) { context in
            ShoppingRunLockView(context: context)
                .activityBackgroundTint(Color.black.opacity(0.55))
                .activitySystemActionForegroundColor(.white)
        } dynamicIsland: { context in
            let words = WidgetL10n.bundle(context.attributes.language)
            let t = { (key: String.LocalizationValue) in String(localized: key, bundle: words) }
            return DynamicIsland {
                DynamicIslandExpandedRegion(.leading) {
                    Label(context.attributes.categoryName, systemImage: "cart").font(.subheadline.weight(.semibold)).lineLimit(1)
                }
                DynamicIslandExpandedRegion(.trailing) {
                    Text(context.state.left).font(.title3.weight(.bold)).monospacedDigit()
                        .foregroundStyle(context.state.over ? Color(red: 1, green: 0.5, blue: 0.47) : Color(red: 0.34, green: 0.78, blue: 0.5))
                }
                DynamicIslandExpandedRegion(.bottom) {
                    VStack(spacing: 8) {
                        ProgressView(value: min(1, max(0, context.state.spent))).tint(context.state.over ? .red : .green)
                        HStack {
                            Text(t("left of \(context.state.assigned)")).font(.caption).foregroundStyle(.secondary)
                            Spacer()
                            Button(intent: EndShoppingRunIntent()) {
                                Text(t("End run")).font(.caption.weight(.semibold))
                                    .padding(.horizontal, 12).padding(.vertical, 6)
                                    .background(Color.white.opacity(0.18), in: Capsule())
                            }
                            .buttonStyle(.plain)
                            Link(destination: WidgetLink.new(category: context.attributes.categoryId)) {
                                Label(t("Add"), systemImage: "plus").font(.caption.weight(.semibold))
                                    .padding(.horizontal, 12).padding(.vertical, 6)
                                    .background(Color.blue, in: Capsule())
                            }
                        }
                    }
                }
            } compactLeading: {
                Image(systemName: "cart").foregroundStyle(.green)
            } compactTrailing: {
                Text(context.state.left).font(.caption.weight(.semibold)).monospacedDigit()
                    .foregroundStyle(context.state.over ? .red : .green)
            } minimal: {
                Image(systemName: "cart").foregroundStyle(context.state.over ? .red : .green)
            }
            .widgetURL(WidgetLink.category(context.attributes.categoryId))
        }
    }
}

struct ShoppingRunLockView: View {
    var context: ActivityViewContext<ShoppingRunAttributes>

    var body: some View {
        let words = WidgetL10n.bundle(context.attributes.language)
        let t = { (key: String.LocalizationValue) in String(localized: key, bundle: words) }
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Label(t("Shopping run · \(context.attributes.categoryName)"), systemImage: "cart").font(.subheadline.weight(.semibold))
                    .lineLimit(1).layoutPriority(1)
                Spacer(minLength: 8)
                Text(context.attributes.startedAt, style: .relative).font(.caption).foregroundStyle(.secondary).lineLimit(1)
            }
            // The amount never gives way: it shrinks before it's cut, and its words go under it.
            HStack(alignment: .center) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(context.state.left).font(.title.weight(.bold)).monospacedDigit()
                        .lineLimit(1).minimumScaleFactor(0.6)
                        .foregroundStyle(context.state.over ? Color(red: 1, green: 0.5, blue: 0.47) : Color(red: 0.34, green: 0.78, blue: 0.5))
                    Text(context.isStale ? t("Ended") : t("left of \(context.state.assigned)")).font(.subheadline).foregroundStyle(.secondary)
                        .lineLimit(1)
                }
                .layoutPriority(1)
                Spacer(minLength: 8)
                Link(destination: WidgetLink.new(category: context.attributes.categoryId)) {
                    Label(t("Add"), systemImage: "plus").font(.subheadline.weight(.semibold))
                        .padding(.horizontal, 14).padding(.vertical, 7)
                        .background(Color.blue, in: Capsule())
                        .foregroundStyle(.white)
                }
            }
            HStack(spacing: 10) {
                ProgressView(value: min(1, max(0, context.state.spent))).tint(context.state.over ? .red : .green)
                Button(intent: EndShoppingRunIntent()) {
                    Text(t("End run")).font(.caption.weight(.semibold))
                        .padding(.horizontal, 12).padding(.vertical, 5)
                        .background(Color.white.opacity(0.18), in: Capsule())
                }
                .buttonStyle(.plain)
            }
        }
        .padding(16)
        .foregroundStyle(.white)
        .environment(\.layoutDirection, context.attributes.language == "ar" ? .rightToLeft : .leftToRight)
        .widgetURL(WidgetLink.category(context.attributes.categoryId))
    }
}
