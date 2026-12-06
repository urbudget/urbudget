import SwiftUI
import WidgetKit

/// Settings › Widgets: which nudges the widgets show, the assistant's parts once it's connected,
/// and what stays private. The switches live in the App Group, where the widgets read them.
struct WidgetSettingsView: View {
    @Environment(BudgetStore.self) private var store
    private let controller = AssistantController.shared

    @AppStorage(WidgetPrefs.Key.overspent, store: WidgetGroup.defaults) private var overspent = true
    @AppStorage(WidgetPrefs.Key.bills, store: WidgetGroup.defaults) private var bills = true
    @AppStorage(WidgetPrefs.Key.needsCategory, store: WidgetGroup.defaults) private var needsCategory = true
    @AppStorage(WidgetPrefs.Key.runningOut, store: WidgetGroup.defaults) private var runningOut = true
    @AppStorage(WidgetPrefs.Key.newMonth, store: WidgetGroup.defaults) private var newMonth = true
    @AppStorage(WidgetPrefs.Key.askAboutNudge, store: WidgetGroup.defaults) private var askAboutNudge = false
    @AppStorage(WidgetPrefs.Key.weeklyNote, store: WidgetGroup.defaults) private var weeklyNote = false
    @AppStorage(WidgetPrefs.Key.waiting, store: WidgetGroup.defaults) private var waiting = false
    @AppStorage(WidgetPrefs.Key.hideWhileLocked, store: WidgetGroup.defaults) private var hideWhileLocked = true
    @AppStorage(WidgetPrefs.Key.noAmounts, store: WidgetGroup.defaults) private var noAmounts = false

    private var snapshot: [Bool] {
        [overspent, bills, needsCategory, runningOut, newMonth, askAboutNudge, weeklyNote, waiting, hideWhileLocked, noAmounts]
    }

    var body: some View {
        CompactForm {
            Section {
                row($overspent, "Overspending", "A category that went below zero, and more assigned than you have")
                row($bills, "Bills that are short", "A scheduled bill due this week whose category doesn't have enough yet")
                row($needsCategory, "Needs a category", "Spending still waiting for a category")
                row($runningOut, "A category running out early", "From how fast it's being spent this month")
                row($newMonth, "A new month's money", "In a month's first days, what's waiting to be assigned")
            } header: {
                Text("Nudges")
            } footer: {
                Text("Worked out on this device. A nudge appears on Envelopes and Needs you when something needs you, and leaves once it's dealt with.")
            }
            if controller.ready {
                Section {
                    row($askAboutNudge, "Ask about a nudge", "Adds Ask beside a nudge's fix, which opens the assistant on it")
                    row($weeklyNote, "Weekly note", "Each Sunday evening the assistant writes two sentences about your week. One request a week.")
                    row($waiting, "Changes waiting for you", "Cards the assistant proposed that you haven't applied or discarded")
                } header: {
                    Label("The assistant on widgets", systemImage: "sparkles")
                } footer: {
                    Text("These use the AI service you connected, as the assistant does. Widgets never change your budget: they open the assistant, where you apply or discard what it proposes.")
                }
            }
            Section {
                row($hideWhileLocked, "Hide amounts while locked", "On the Lock Screen and in StandBy, until you unlock your device")
                row($noAmounts, "Show colours without amounts", "Widgets show how each category is doing, with no figures")
            } header: {
                Text("Privacy")
            }
            Section {
                VStack(alignment: .leading, spacing: 6) {
                    Text("Adding a widget").font(.subheadline.weight(.semibold))
                    Text("Touch and hold the Home Screen or the Lock Screen, tap Edit, then Add Widget, and choose UrBudget. Touch and hold a widget to choose its category.")
                        .font(.footnote).foregroundStyle(Color.secondary)
                }
                .padding(.vertical, 2)
            }
        }
        .navigationTitle("Widgets")
        .inlineTitle()
        .task { controller.connect(store); controller.refreshStatus() }
        .onChange(of: snapshot) { _, _ in
            // The switches aren't in the widgets' file, so writing it again changes nothing and asks
            // for no redraw: the widgets are told here, and read the switches as they draw.
            WidgetCenter.shared.reloadAllTimelines()
            WidgetSync.schedule(store, after: .milliseconds(300))
            if weeklyNote { WeeklyNote.runIfDue(store) }
        }
    }

    private func row(_ value: Binding<Bool>, _ title: LocalizedStringKey, _ detail: LocalizedStringKey) -> some View {
        Toggle(isOn: value) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                Text(detail).font(.footnote).foregroundStyle(Color.secondary)
            }
        }
    }
}
