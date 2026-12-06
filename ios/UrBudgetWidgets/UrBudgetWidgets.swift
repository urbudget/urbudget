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
        if #available(iOS 18.0, *) {
            NewTransactionControl()
        }
    }
}

// MARK: - Timelines

struct BudgetEntry: TimelineEntry {
    var date: Date
    var context: WidgetContext?
}

/// The entry for `date`, from the file as it is now.
private func entry(_ date: Date, sample: Bool = false) -> BudgetEntry {
    if sample { return BudgetEntry(date: WidgetSample.date, context: WidgetContext(file: WidgetSample.file(), prefs: WidgetPrefs(), date: WidgetSample.date)) }
    guard let file = WidgetGroup.read() else { return BudgetEntry(date: date, context: nil) }
    return BudgetEntry(date: date, context: WidgetContext(file: file, prefs: .load(), date: date, key: WidgetLinkKey.current()))
}

/// Now, then each of the next midnights: a day's share and the days left move on by themselves.
/// The app reloads the widgets whenever the budget changes.
private func budgetTimeline(_ now: Date) -> Timeline<BudgetEntry> {
    let midnights = WidgetDates.midnights(after: now, count: 3)
    let entries = [entry(now)] + midnights.dropLast().map { entry($0) }
    return Timeline(entries: entries, policy: .after(midnights.last ?? now.addingTimeInterval(86_400)))
}

struct BudgetProvider: TimelineProvider {
    func placeholder(in context: Context) -> BudgetEntry { entry(Date(), sample: true) }
    func getSnapshot(in context: Context, completion: @escaping (BudgetEntry) -> Void) {
        let now = entry(Date())
        completion(context.isPreview && now.context?.snapshot == nil ? entry(Date(), sample: true) : now)
    }
    func getTimeline(in context: Context, completion: @escaping (Timeline<BudgetEntry>) -> Void) { completion(budgetTimeline(Date())) }
}

struct ConfiguredEntry<Intent: WidgetConfigurationIntent>: TimelineEntry {
    var date: Date
    var context: WidgetContext?
    var intent: Intent
}

struct ConfiguredProvider<Intent: WidgetConfigurationIntent>: AppIntentTimelineProvider {
    func placeholder(in context: Context) -> ConfiguredEntry<Intent> {
        let sample = entry(Date(), sample: true)
        return ConfiguredEntry(date: sample.date, context: sample.context, intent: Intent())
    }
    func snapshot(for configuration: Intent, in context: Context) async -> ConfiguredEntry<Intent> {
        var now = entry(Date())
        if context.isPreview && now.context?.snapshot == nil { now = entry(Date(), sample: true) }
        return ConfiguredEntry(date: now.date, context: now.context, intent: configuration)
    }
    func timeline(for configuration: Intent, in context: Context) async -> Timeline<ConfiguredEntry<Intent>> {
        let plain = budgetTimeline(Date())
        return Timeline(entries: plain.entries.map { ConfiguredEntry(date: $0.date, context: $0.context, intent: configuration) }, policy: plain.policy)
    }
}

private func name(_ key: String.LocalizationValue) -> String {
    String(localized: key, bundle: WidgetL10n.bundle(WidgetGroup.read()?.language ?? (Locale.preferredLanguages.first?.hasPrefix("ar") == true ? "ar" : "en")))
}

// MARK: - Widgets

struct LeftToSpendWidget: Widget {
    var body: some WidgetConfiguration {
        AppIntentConfiguration(kind: "LeftToSpend", intent: LeftToSpendIntent.self, provider: ConfiguredProvider<LeftToSpendIntent>()) { entry in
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
        StaticConfiguration(kind: "Unassigned", provider: BudgetProvider()) { UnassignedView(context: $0.context) }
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
        StaticConfiguration(kind: "ComingUp", provider: BudgetProvider()) { ComingUpView(context: $0.context) }
            .configurationDisplayName(name("Coming up"))
            .description(name("Bills due in the next two weeks, and whether their money is there."))
            .supportedFamilies([.systemMedium, .systemLarge])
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
        StaticConfiguration(kind: "NeedsYou", provider: BudgetProvider()) { NeedsYouView(context: $0.context) }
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
