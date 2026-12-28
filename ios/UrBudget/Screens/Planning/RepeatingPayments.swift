import SwiftUI

/// A payment the register shows again and again that has no schedule yet, as the engine finds
/// them (`repeatingPayments`).
struct RepeatingPayment: Identifiable, Equatable {
    /// What it's told apart by, and hidden under when it's not wanted.
    var id: String
    var payee: String
    var account: String
    var category: String
    var subcategory: String?
    /// The money that goes out each time, without a sign.
    var amount: Int64
    var frequency: String
    var next: String
    /// The date a schedule for it repeats from.
    var anchor: String
    /// What it used to be, when the price changed lately.
    var previous: Int64?

    init(_ row: JSON) {
        id = row.text("key")
        payee = row.text("payee")
        account = row.text("accountId")
        category = row.text("categoryId")
        subcategory = row.text("subcategoryId").isEmpty ? nil : row.text("subcategoryId")
        amount = row.long("amount")
        frequency = row.text("frequency")
        next = row.text("nextDate")
        anchor = row.text("anchorDate", next)
        previous = row["previousAmount"].isNull ? nil : row.long("previousAmount")
    }

    /// The ones found, without those already said no to; a row that can't be told apart is left out.
    static func list(_ read: JSON, dismissed: Set<String> = []) -> [RepeatingPayment] {
        read.rows("found").map(RepeatingPayment.init).filter { !$0.id.isEmpty && !dismissed.contains($0.id) }
    }
}

/// The payments someone said "Not now" to, kept on this device for each budget.
enum RepeatingDismissals {
    static func key(_ budget: String) -> String { "repeating.dismissed." + budget }

    static func load(_ budget: String?, _ defaults: UserDefaults = .standard) -> Set<String> {
        guard let budget else { return [] }
        return Set(defaults.stringArray(forKey: key(budget)) ?? [])
    }

    static func add(_ payment: String, _ budget: String?, _ defaults: UserDefaults = .standard) {
        guard let budget else { return }
        defaults.set(load(budget, defaults).union([payment]).sorted(), forKey: key(budget))
    }
}

/// "Found in your transactions" on the Scheduled page: payments that repeat, each to put on a
/// schedule, in the schedule's own form filled in for the person to check, or not now. Three, and
/// the rest a tap away. Nothing found (or an engine that can't say) shows nothing, so it's the
/// page that reads them: a section with no rows never appears.
struct RepeatingPaymentsSection: View {
    @Environment(BudgetStore.self) private var store
    /// The engine's read, nil until it's there.
    var read: JSON?
    /// Opens the schedule's form on one.
    var schedule: (RepeatingPayment) -> Void
    @State private var dismissed: Set<String> = []
    @State private var all = false
    static let few = 3

    var body: some View {
        let budget = store.budgetKey
        let found = read.map { RepeatingPayment.list($0, dismissed: dismissed.union(RepeatingDismissals.load(budget))) } ?? []
        Section {
            ForEach(all ? found : Array(found.prefix(Self.few))) { payment in
                RepeatingPaymentRow(payment: payment, currency: store.currency) { schedule(payment) } notNow: {
                    RepeatingDismissals.add(payment.id, budget)
                    _ = withAnimation(.snappy) { dismissed.insert(payment.id) }
                }
            }
            if !all, found.count > Self.few {
                Button("Show all \(found.count)") { withAnimation(.snappy) { all = true } }
            }
        } header: {
            if !found.isEmpty { Text("Found in your transactions") }
        } footer: {
            if !found.isEmpty { Text("Payments that repeat and aren't scheduled yet.") }
        }
    }
}

private struct RepeatingPaymentRow: View {
    var payment: RepeatingPayment
    var currency: String
    var schedule: () -> Void
    var notNow: () -> Void

    var body: some View {
        let next = String(localized: "next \(Money.date(payment.next))")
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 12) {
                PlanningRowIcon(symbol: "repeat", tint: .secondary)
                VStack(alignment: .leading, spacing: 2) {
                    Text(payment.payee).foregroundStyle(Color.primary).lineLimit(2)
                    Text(planningJoined([ScheduleFrequency.label(payment.frequency), next], separator: " · "))
                        .font(.footnote).foregroundStyle(Color.secondary)
                }
                Spacer(minLength: 8)
                VStack(alignment: .trailing, spacing: 2) {
                    Text(amounts: money(-payment.amount, currency)).fontWeight(.semibold)
                    // The price moved: what it was, beside what it is.
                    if let previous = payment.previous {
                        Text(amounts: String(localized: "was \(money(-previous, currency))")).font(.footnote).foregroundStyle(Color.secondary)
                    }
                }
                .monospacedDigit().lineLimit(1).layoutPriority(1)
            }
            .accessibilityElement(children: .combine)
            HStack(spacing: 8) {
                // Heard on their own, they say which payment they're for.
                Button("Schedule", action: schedule).tint(.urAccent)
                    .accessibilityLabel(planningJoined([String(localized: "Schedule"), payment.payee], separator: ", "))
                Button("Not now", action: notNow).tint(.secondary)
                    .accessibilityLabel(planningJoined([String(localized: "Not now"), payment.payee], separator: ", "))
            }
            .buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.small)
            // Under the words, past the icon.
            .padding(.leading, 46)
        }
        .padding(.vertical, 2)
    }
}
