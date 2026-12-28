import Charts
import SwiftUI

// MARK: Loan list

/// A loan row: a debt with its details, or one still waiting for them, as the engine lists it.
private struct LoanLine: Identifiable {
    var id: String
    var account: JSON
    var name: String
    var subtitle: String
    /// The register's balance, which says what kind of account it is where none is saved (its icon).
    var balance: Int64
    var terms: JSON?
    /// What's owed today, never below zero (the engine's, A6-F8: the figure the loan's own screens show).
    var owed: Int64
}

/// The engine's loan rows (`loansOverview`: every account that is a loan, with what's owed and,
/// with saved details, their payment and the rate in effect today), each with its account.
private func loanLines(_ overview: JSON, budget: JSON, balances: [String: Int64]) -> [LoanLine] {
    let currency = budget.text("currency")
    return overview.rows("loans").compactMap { row in
        let id = row.text("accountId")
        guard let account = budget.row("accounts", id: id) else { return nil }
        var subtitle = String(localized: "Add loan details to see the payoff date")
        if row.has("monthlyPayment") {
            let payment = money(row.long("monthlyPayment"), currency)
            let rate = LoanMath.rateText(row.long("rate"), decimal: Money.decimalMark()) + "%"
            subtitle = String(localized: "Payment \(payment) · \(rate)")
        }
        return LoanLine(id: id, account: account, name: account.text("name"), subtitle: subtitle,
                        balance: balances[id] ?? account.long("openingBalance"), terms: LoanQuote.entry(budget, id), owed: row.long("owed"))
    }
}

/// A loan row's quote for today (loanSummary): when it's paid off, and the estimate what's owed
/// includes.
struct LoanListQuote: Equatable {
    var payoff: String?
    var includes: String?

    init(_ quote: JSON, currency: String) {
        if quote.text("unavailable") == "paidOff" {
            payoff = String(localized: "Paid off")
        } else if quote["estimate"].isObject {
            let month = Dates.shortMonthLabel(String(quote["estimate"].text("payoffDate").prefix(7)))
            payoff = String(localized: "Paid off \(month)")
        }
        includes = LoanQuote.owedIncludes(quote, currency)
    }
}

/// The loan list's reads for today: the loans, what each owes and all of them together (the
/// engine's `loansOverview`, A6-F8: the figure the loan's own screens show), and each quote.
private struct LoanListRead {
    var overview: JSON
    var lines: [LoanLine]
    var quotes: [String: LoanListQuote] = [:]
}

/// An account to open in the loan editor, with its saved details for the form to start on, and
/// whether it opens at the payoff plan.
private struct LoanEditorRequest: Identifiable {
    var id: String
    var terms: JSON?
    var plan = false
}

/// Loan planner: each debt with its payment, payoff date and what's owed; a tap opens its details
/// and payoff planner (MoreScreen.kt's LoanPlannerPage).
struct LoanPlannerView: View {
    @Environment(BudgetStore.self) private var store
    @State private var editing: LoanEditorRequest?
    /// A new loan's account, from the empty planner's button.
    @State private var adding: AccountFormRequest?
    /// The loans with what each owes and its quote for today, kept so the rows open with them
    /// rather than growing a line each.
    @State private var payoffs = Loaded<LoanListRead>()
    @State private var comparing = false

    init() {}

    var body: some View {
        let currency = store.currency
        // Nothing is listed until the engine has read the loans (loansOverview).
        let read = payoffs.value
        let lines = read?.lines ?? []
        AppList {
            if let problem = payoffs.error { Section { FormErrorView(message: problem) } }
            if read != nil && lines.isEmpty {
                EmptyState(title: String(localized: "Make a payoff plan"),
                           detail: String(localized: "Add a tracking account of a loan type, such as Mortgage or Auto loan, with what you owe as a negative balance. Then add its rate and payment here."),
                           symbol: "chart.line.downtrend.xyaxis", action: String(localized: "Add account")) { adding = AccountFormRequest(type: "personalLoan") }
                    .listRowBackground(Color.clear)
            } else if let read {
                Section {
                    let overview = read.overview
                    Figure(label: String(localized: "Owed on \(Int(overview.long("count"))) loans", locale: .app), value: money(overview.long("owed"), currency))
                        .padding(.vertical, 4)
                }
                Section {
                    ForEach(lines) { line in
                        Button { editing = LoanEditorRequest(id: line.id, terms: line.terms) } label: { row(line, currency) }
                            .accessibilityHint("Opens the loan's details and payoff planner")
                    }
                } footer: {
                    if store.supportsPlans { Text("Owed is what's left on each loan. The planner tries extra payments without changing anything; Record payment adds the transfer and the month's interest.") }
                }
                // Several debts from one monthly amount (loanCompare): only a comparison.
                if store.supportsPlans && lines.count(where: { $0.terms != nil }) > 1 {
                    Section {
                        Button { comparing = true } label: { Label("Compare debts", systemImage: "chart.bar.xaxis") }
                    }
                }
            }
        }
        .groupedList()
        .navigationTitle("Loan planner")
        .inlineTitle()
        .sheet(item: $editing) { LoanEditor(accountId: $0.id, terms: $0.terms, opensPlan: $0.plan) }
        .sheet(item: $adding) { AccountForm(request: $0) }
        .navigationDestination(isPresented: $comparing) {
            LoanCompareView { id in
                comparing = false
                editing = LoanEditorRequest(id: id, terms: LoanQuote.entry(store.budget, id), plan: true)
            }
        }
        .pageProgress(payoffs)
        .loadPage("loans", version: DayVersion(store.version), into: $payoffs) { try await loadPayoffs() }
        // The loans' icons are their types' (`AccountIcon`).
        .task(id: store.version) { await AccountsKeep.shared.load(store) }
    }

    private func row(_ line: LoanLine, _ currency: String) -> some View {
        let owed = line.owed
        let quoted = payoffs.value?.quotes[line.id]
        return HStack(spacing: 12) {
            AccountIcon(account: line.account)
            VStack(alignment: .leading, spacing: 2) {
                Text(line.name).foregroundStyle(Color.primary)
                Text(amounts: line.subtitle).font(.footnote).foregroundStyle(Color.secondary)
                if let payoff = quoted?.payoff {
                    Text(payoff).font(.footnote).foregroundStyle(owed == 0 ? Color.urPositive : .secondary)
                }
                if let includes = quoted?.includes {
                    Text(amounts: includes).font(.footnote).foregroundStyle(Color.secondary)
                }
            }
            Spacer(minLength: 8)
            VStack(alignment: .trailing, spacing: 2) {
                Text(amounts: money(owed, currency)).monospacedDigit().lineLimit(1).layoutPriority(1).fontWeight(.semibold).foregroundStyle(Color.primary)
                Text("Owed").font(.caption).foregroundStyle(Color.secondary)
            }
        }
        .accessibilityElement(children: .combine)
    }

    /// The loans and what's owed today (loansOverview), and when each loan with details is paid
    /// off, from its quote for today (loanSummary): "Paid off" only once the quote says so.
    private func loadPayoffs() async throws -> LoanListRead {
        let today = Dates.today
        let currency = store.currency
        let (budget, balances) = (store.budget ?? [:], store.planningBalances)
        let overview = try await store.query("loansOverview", ["asOfDate": .string(today)])
        var found = LoanListRead(overview: overview, lines: loanLines(overview, budget: budget, balances: balances))
        for line in found.lines where line.terms != nil {
            guard let quote = try? await store.query("loanSummary", LoanQuote.ask(line.id, today: today)) else { continue }
            guard !Task.isCancelled else { return found }
            found.quotes[line.id] = LoanListQuote(quote, currency: currency)
        }
        return found
    }
}

// MARK: Loan editor

/// The editor's pages: the payment category, the schedule, a payoff plan (this loan's, or another
/// debt's opened from the comparison) and the comparison of debts.
private enum LoanRoute: Hashable {
    case category, schedule, compare
    case plan(String, LoanPlanSeed)
}

/// An engine reply, or the sentence it failed with.
private enum LoanOutcome {
    case value(JSON)
    case failure(String)

    var value: JSON? { if case .value(let value) = self { return value } else { return nil } }
    var failure: String? { if case .failure(let message) = self { return message } else { return nil } }
}

/// What the payoff planner works out, so a result is only shown for the inputs it was worked out from.
/// What the planner asks the engine (loanSchedule): the saved loan at a budget version and day,
/// with the what-if's extra and one-off.
private struct LoanPlanKey: Hashable {
    var version: Int
    var today: String
    var owed: Int64
    var extra: Int64
    var lump: Int64
    var changed: Bool
}

private struct LoanNeededKey: Hashable {
    var version: Int
    var today: String
    var due: String
    var lump: Int64
}

/// One point of the payoff chart.
private struct LoanChartPoint: Identifiable, Equatable {
    var id: String
    /// On the line with the changes tried, not the current plan's.
    var changes: Bool
    var date: Date
    var owed: Double
}

/// The payoff chart's lines for a plan: what's owed after each payment, from the balance the
/// plan starts on. They're made once, when the plan is worked out: the form is drawn again with
/// every key typed, and a long loan has hundreds of payments.
private struct LoanChartLines {
    /// The current plan's line alone, and with the changes' line after it.
    var current: [LoanChartPoint]
    var both: [LoanChartPoint]

    init(owed: Int64, today: String, base: JSON?, scenario: JSON?) {
        let now = Dates.day(today) ?? Date()
        let plan = base.map { Self.line($0, changes: false, from: owed, now: now) } ?? []
        current = plan
        // The engine takes a one-off with the first payment, so both lines start from what's owed today.
        both = plan + (scenario.map { Self.line($0, changes: true, from: owed, now: now) } ?? [])
    }

    private static func line(_ projection: JSON, changes: Bool, from: Int64, now: Date) -> [LoanChartPoint] {
        let name = changes ? "changes" : "plan"
        return [LoanChartPoint(id: "\(name):now", changes: changes, date: now, owed: Double(from) / 100)]
            + projection.rows("schedule").enumerated().map { index, row in
                LoanChartPoint(id: "\(name):\(index)", changes: changes, date: Dates.day(row.text("date")) ?? now, owed: Double(row.long("balance")) / 100)
            }
    }
}

/// The balance after each payment, the current plan against the changes, from today's balance
/// (LoanPlanner.tsx's PayoffChart). It's told apart by its points, so typing in the form around
/// it doesn't draw the chart again.
private struct LoanPayoffChart: View, Equatable {
    var points: [LoanChartPoint]
    /// The changes' line is among the points: the current plan's is dashed beside it, and the
    /// legend names the two.
    var compared: Bool

    nonisolated static func == (a: LoanPayoffChart, b: LoanPayoffChart) -> Bool {
        a.compared == b.compared && a.points == b.points
    }

    var body: some View {
        // Hidden amounts (AmountPrivacy): its axis and shape are the balance owed, so it's concealed whole.
        if AmountPrivacy.shared.hidden { ConcealedChart(height: 200).padding(.vertical, 6) } else { chart }
    }

    @ViewBuilder private var chart: some View {
        // The series' names are the legend's words.
        let current = String(localized: "Current plan")
        let changes = String(localized: "With changes")
        Chart(points) { point in
            LineMark(x: .value("Date", point.date), y: .value("Owed", point.owed), series: .value("Plan", point.changes ? changes : current))
                .foregroundStyle(by: .value("Plan", point.changes ? changes : current))
                .lineStyle(StrokeStyle(lineWidth: 2, dash: compared && !point.changes ? [5, 4] : []))
                .interpolationMethod(.monotone)
        }
        .chartForegroundStyleScale([current: Color.secondary, changes: Color.urAccent])
        .chartLegend(compared ? .visible : .hidden)
        .chartYAxis {
            AxisMarks { value in
                AxisGridLine()
                AxisValueLabel { if let owed = value.as(Double.self) { Text(owed.formatted(.number.notation(.compactName).locale(.app))) } }
            }
        }
        .chartXAxis {
            AxisMarks(values: .automatic(desiredCount: 5)) { _ in
                AxisGridLine()
                AxisValueLabel(format: .dateTime.year().locale(.app))
            }
        }
        // Time runs left to right in every language, as the reports' charts do.
        .environment(\.layoutDirection, .leftToRight)
        .frame(height: 200)
        .padding(.vertical, 6)
        .accessibilityLabel("Balance owed after each payment")
    }
}

/// What the loan's form reads many times each time it's drawn, kept for the state it was worked
/// out from: a key typed anywhere in the form draws all of it again.
private final class LoanFormMemo {
    /// The details as loan terms, and those as text, for what's typed and the budget they were
    /// read with.
    var terms: (draft: LoanDraft, version: Int, value: Result<JSON, Error>, text: String?)?
}

/// A loan: where it stands, its details (rate, payment, fees or escrow, payment category and dated
/// rate changes), its payoff plan, and a planner that only tries things out (LoanDialog.kt,
/// LoanPlanner.tsx). Every figure is the engine's quote of the saved loan for today (loanSummary,
/// loanSchedule, brief 06): unsaved details are tried once saved. Recording a payment uses the
/// saved details, never unsaved ones.
struct LoanEditor: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    private let accountId: String

    /// `terms` is the loan's saved details, from whoever opens the editor with them at hand: the
    /// form then starts on them, so its first frame has the rate and the payment. Without them it
    /// reads them from the budget as it appears.
    /// `opensPlan` opens at the payoff plan (Edit plan, Set up payoff plan), as every entry point does.
    init(accountId: String, terms: JSON? = nil, opensPlan: Bool = false) {
        self.accountId = accountId
        self.opensPlan = opensPlan
        let fresh = LoanDraft(saved: terms)
        _loaded = State(initialValue: terms != nil)
        _baseline = State(initialValue: fresh)
        _draft = State(initialValue: fresh)
        _route = State(initialValue: opensPlan ? [.plan(accountId, LoanPlanSeed())] : [])
    }

    /// The account ID, or the plan's ("plan:" and the ID) that `opening` reads: for screens that
    /// keep which loan to open as text.
    static func planOf(_ accountId: String) -> String { "plan:" + accountId }

    /// The editor for `planOf`'s text or a plain account ID.
    init(opening: String, budget: JSON?) {
        let plan = opening.hasPrefix("plan:")
        let id = plan ? String(opening.dropFirst(5)) : opening
        self.init(accountId: id, terms: LoanQuote.entry(budget, id), opensPlan: plan)
    }

    private let opensPlan: Bool

    @State private var loaded: Bool
    @State private var baseline: LoanDraft
    @State private var draft: LoanDraft
    @State private var extraText = ""
    @State private var oneOffText = ""
    @State private var by = ""
    /// The saved loan's quote for today, and this month's payments the engine finds without their
    /// interest (loanUncharged), and what the plan's category holds for the next payments (brief 07).
    @State private var quote: JSON?
    @State private var uncharged: [String] = []
    @State private var reservations: [JSON] = []
    /// The engine's answers to what needs a look, and the saved waivers (loanRepairChoices).
    @State private var choices: JSON?
    @State private var confirmingPayoff = false
    /// The plan last worked out, with the chart's lines for it and, with changes, the engine's
    /// read of what they save (loanSchedule's `interestSaved` and `monthsSaved`).
    @State private var plan: (key: LoanPlanKey, base: LoanOutcome?, scenario: LoanOutcome?, lines: LoanChartLines, gains: JSON?)?
    @State private var memo = LoanFormMemo()
    /// The plan on screen has been behind what's typed for a moment: only then does a spinner say
    /// it's being worked out, rather than one flashing with every pause in typing.
    @State private var slowPlan = false
    @State private var needed: (key: LoanNeededKey, outcome: LoanOutcome)?
    @State private var imported: JSON?
    @State private var error: String?
    @State private var saving = false
    @State private var paying = false
    @State private var confirmRemove = false
    @State private var edits = FormEdits()
    @State private var route: [LoanRoute] = []

    private var today: String { Dates.today }
    private var account: JSON? { store.budget?.row("accounts", id: accountId) }
    private var saved: JSON? { store.budget?.rows("loans").first { $0.text("accountId") == accountId } }
    private var balance: Int64 { store.planningBalance(accountId) ?? account?.long("openingBalance") ?? 0 }
    /// The register's balance owed: it keys the plan, so the quote's arrival doesn't work it out again.
    private var owed: Int64 { max(0, -balance) }
    /// A mortgage's monthly charges are escrow; any other loan's are fees.
    private var mortgage: Bool { AccountsKeep.shared.latest(store)?.account(accountId)?.type == "mortgage" }
    private var feeLabel: String { mortgage ? String(localized: "Escrow") : String(localized: "Fees") }
    private var dirty: Bool { draft != baseline }
    private var terms: Result<JSON, Error> { termsRead.value }
    /// The typed details as loan terms, and those as text for the planner's keys (nil when they
    /// don't read). The form asks many times each time it's drawn, so they're worked out once for
    /// what's typed and the budget's saved details, which change only with its version.
    private var termsRead: (value: Result<JSON, Error>, text: String?) {
        let version = store.version
        if let kept = memo.terms, kept.version == version, kept.draft == draft { return (kept.value, kept.text) }
        let value: Result<JSON, Error> = Result { try draft.terms(accountId: accountId, saved: saved, requireCategory: false) }
        let text = (try? value.get())?.serialized()
        memo.terms = (draft, version, value, text)
        return (value, text)
    }
    private var extra: Int64? { LoanMath.plannerAmount(extraText) }
    private var oneOff: Int64? { LoanMath.plannerAmount(oneOffText) }
    /// The engine takes a one-off with the next payment (loanSchedule's scenario `lump`), and says
    /// what's left after it, a one-off that clears the loan included.
    private var lump: Int64 { oneOff ?? 0 }
    private var changed: Bool { (extra ?? 0) > 0 || (oneOff ?? 0) > 0 }
    /// The saved plan, and the regular payment the quote says (else the plan's, else the terms').
    private var savedPlan: JSON? { saved.flatMap { $0["payoffPlan"].isObject ? $0["payoffPlan"] : nil } }
    private var regular: Int64 { LoanQuote.payment(quote, terms: saved, plan: savedPlan) }

    private var planKey: LoanPlanKey? {
        guard saved != nil else { return nil }
        return LoanPlanKey(version: store.version, today: today, owed: owed, extra: extra ?? 0, lump: lump, changed: changed)
    }

    private var neededKey: LoanNeededKey? {
        guard saved != nil, !by.isEmpty else { return nil }
        return LoanNeededKey(version: store.version, today: today, due: by, lump: lump)
    }

    var body: some View {
        NavigationStack(path: $route) {
            Group {
                if let account { form(account) } else { ContentUnavailableView("This account was deleted", systemImage: "trash") }
            }
            .navigationDestination(for: LoanRoute.self) { destination($0) }
        }
        .sheetDetents([.large])
        .onChange(of: dirty, initial: true) { _, dirty in edits.mark(dirty) }
        .asksBeforeDiscarding(edits, saving: saving)
        .retainingEditorDraft("loan", values: ["accountId": .string(accountId), "rate": .string(draft.rate), "payment": .string(draft.payment), "fees": .string(draft.fees), "category": .string(draft.category), "rates": .array(draft.rates.map { ["month": .string($0.month), "rate": .string($0.rate)] }), "extra": .string(extraText), "oneOff": .string(oneOffText), "by": .string(by)])
        .onAppear(perform: load)
        .onChange(of: store.version) {
            // Without unsaved edits the form follows the budget (a payment just recorded, a sync).
            let fresh = LoanDraft(saved: saved)
            if draft == baseline { baseline = fresh; draft = fresh }
        }
        .task(id: DayVersion(store.version)) { await loadChecks() }
        .task(id: store.version) { await AccountsKeep.shared.load(store) }
        .task(id: planKey) { await project() }
        .whenSlow(planKey != nil && owed > 0 && plan?.key != planKey, $slowPlan)
        .task(id: neededKey) { await solve() }
        .task {
            // A loan imported from YNAB may carry its terms; offer them while nothing is saved.
            guard saved == nil, account?["source"].isObject == true else { return }
            imported = try? await store.query("loanTerms", ["accountId": .string(accountId)])
        }
        .sheet(isPresented: $paying) {
            if let account, let saved { LoanPaymentSheet(account: account, terms: saved) }
        }
        .confirmationDialog("Remove loan details?", isPresented: $confirmRemove, titleVisibility: .visible) {
            Button("Remove", role: .destructive, action: remove)
        } message: {
            removeMessage
        }
    }

    private var removeMessage: Text {
        guard let name = account?.text("name") else {
            return Text("The payoff date and interest are no longer worked out for this account. Its transactions stay. You can undo this.")
        }
        return Text("The payoff date and interest are no longer worked out for \(name). Its transactions stay. You can undo this.")
    }

    private func load() {
        guard !loaded else { return }
        loaded = true
        let fresh = LoanDraft(saved: saved)
        baseline = fresh
        draft = fresh
    }

    // MARK: Engine

    /// The saved loan's quote and payments for today (loanSchedule), and with the what-if's extra
    /// and one-off as a scenario: never saved, and never of unsaved details.
    private func project() async {
        guard let key = planKey else {
            quote = nil
            return
        }
        try? await Task.sleep(for: .milliseconds(200))
        if Task.isCancelled { return }
        let read: JSON
        do {
            read = try await store.query("loanSchedule", LoanQuote.ask(accountId, today: key.today))
        } catch {
            if !Task.isCancelled { withAnimation(plan == nil ? nil : .snappy) { plan = (key, .failure(error.localizedDescription), nil, LoanChartLines(owed: key.owed, today: key.today, base: nil, scenario: nil), nil) } }
            return
        }
        if Task.isCancelled { return }
        let saved = read["quote"]
        quote = saved
        let code = saved.text("unavailable")
        // Paid off: nothing to plan, and no error to show.
        if code == "paidOff" {
            plan = nil
            return
        }
        let base: LoanOutcome = read["current"].isObject ? .value(read["current"]) : .failure(LoanQuote.unavailable(code.isEmpty ? "incomplete" : code))
        var scenario: LoanOutcome?
        var gains: JSON?
        if key.changed {
            let tried: JSON = ["acceptedMonthly": .int(LoanQuote.payment(saved, terms: self.saved, plan: savedPlan) + key.extra), "lump": .int(key.lump)]
            do {
                let reply = try await store.query("loanSchedule", LoanQuote.ask(accountId, today: key.today, ["scenario": tried]))
                let unavailable = reply["quote"].text("unavailable")
                scenario = reply["projected"].isObject ? .value(reply["projected"]) : .failure(LoanQuote.unavailable(unavailable.isEmpty ? "incomplete" : unavailable))
                if reply.has("interestSaved") { gains = reply }
            } catch {
                scenario = .failure(error.localizedDescription)
            }
        }
        if Task.isCancelled { return }
        let lines = LoanChartLines(owed: max(0, saved.long("owed")), today: key.today, base: base.value, scenario: scenario?.value)
        // What the changes save comes and goes in place, and the figures move to the new plan.
        withAnimation(plan == nil ? nil : .snappy) { plan = (key, base, scenario, lines, gains) }
    }

    /// The payment that clears what's left by the chosen date (the quote's scenario `payoffBy`);
    /// the difference becomes the extra.
    private func solve() async {
        guard let key = neededKey else { return }
        try? await Task.sleep(for: .milliseconds(200))
        if Task.isCancelled { return }
        do {
            let base = quote != nil ? quote : try await store.query("loanSummary", LoanQuote.ask(accountId, today: key.today))
            let reply = try await store.query("loanSummary", LoanQuote.ask(accountId, today: key.today, ["scenario": ["payoffBy": .string(key.due), "lump": .int(key.lump)]]))
            if Task.isCancelled { return }
            let code = reply.text("unavailable")
            guard code.isEmpty, reply["estimate"].isObject else {
                needed = (key, .failure(LoanQuote.unavailable(code.isEmpty ? "infeasible" : code)))
                return
            }
            let e = reply["estimate"]
            let amount = e.has("solvedMonthly") ? e.long("solvedMonthly") : e.long("regularMonthly")
            needed = (key, .value(.int(amount)))
            let more = amount - LoanQuote.payment(base, terms: saved, plan: savedPlan)
            extraText = more > 0 ? Money.editable(more) : ""
        } catch {
            if !Task.isCancelled { needed = (key, .failure(error.localizedDescription)) }
        }
    }

    /// This month's payments the engine finds without their interest (loanUncharged, by the core
    /// classifier, for a loan without a plan), and what the plan's category holds for the next
    /// payments (brief 07's fundingReservations).
    private func loadChecks() async {
        guard saved != nil else {
            uncharged = []
            reservations = []
            choices = nil
            return
        }
        let day = today
        let ids = (try? await store.query("loanUncharged", LoanQuote.ask(accountId, today: day)))?["transactionIds"].array.map(\.string) ?? []
        var held: [JSON] = []
        if let plan = savedPlan, plan.flag("fundFromCategory"),
           let reply = try? await store.query("fundingReservations", ["asOfDate": .string(day), "through": .string(LoanQuote.reservationsThrough(day))]) {
            held = LoanQuote.reservations(reply, accountId: accountId, plan: plan)
        }
        let answers = savedPlan == nil ? nil
            : try? await store.query("loanRepairChoices", ["loanAccountId": .string(accountId), "asOfDate": .string(day)])
        if Task.isCancelled { return }
        uncharged = ids
        reservations = held
        choices = answers
    }

    // MARK: Form

    private func form(_ account: JSON) -> some View {
        let currency = store.currency
        let saved = saved
        let termsValue = try? terms.get()
        // The last plan stays on screen while the next one is worked out, so typing doesn't flicker.
        let current = planKey != nil && owed > 0 ? plan : nil
        let fresh = current != nil && current?.key == planKey
        let base = current?.base?.value
        let then = changed ? current?.scenario?.value : nil
        // Paid off now: the engine's projection with the one-off clears it in its first payment.
        let paidNow = changed && (then.map { $0.long("months") == 1 && (oneOff ?? 0) >= ($0.rows("schedule").first?.long("payment") ?? .max) } ?? false)
        let fees = termsValue?.long("monthlyFees") ?? 0
        return CompactForm {
            facts(account, saved: saved, terms: termsValue, currency: currency)
            if let saved, !dirty { interestNotice(saved, currency: currency) }
            if let quote { LoanIssuesSection(quote: quote, choices: choices) }
            if store.supportsPlans && saved != nil { planSection(currency) }
            if saved == nil, let imported {
                Section {
                    Notice(text: String(localized: "Your import has this loan's rate and payment."), tone: "info", icon: "square.and.arrow.down",
                           action: String(localized: "Use them")) {
                        var fresh = LoanDraft(saved: imported)
                        if fresh.category.isEmpty { fresh.category = draft.category }
                        draft = fresh
                    }
                }
                .listRowInsets(EdgeInsets(top: 4, leading: 12, bottom: 4, trailing: 12))
                .listRowBackground(Color.clear)
            }
            detailsSection(currency)
            ratesSection
            if case .failure(let problem) = terms, !draft.isEmpty { FormErrorView(message: problem.localizedDescription) }
            if dirty && saved != nil {
                Notice(text: String(localized: "Unsaved changes. The plan and the planner below use the saved details until you save."), tone: "info")
                    .listRowInsets(EdgeInsets(top: 4, leading: 12, bottom: 4, trailing: 12))
                    .listRowBackground(Color.clear)
            }
            plannerSection(currency, terms: termsValue)
            if fresh, let message = current?.base?.failure { FormErrorView(message: message) }
            if fresh, changed, let message = current?.scenario?.failure { FormErrorView(message: message) }
            if let base, let lines = current?.lines {
                results(base: base, then: then, gains: changed ? current?.gains : nil, lines: lines, paidNow: paidNow, fees: fees,
                        updating: !fresh && slowPlan, currency: currency)
            } else if termsValue != nil && owed > 0 && !fresh && slowPlan {
                Section { ProgressRow() }
            }
            Section {
                if saved != nil {
                    Button("Remove loan details", role: .destructive) { confirmRemove = true }.frame(maxWidth: .infinity)
                }
            } footer: {
                Text("Interest compounds monthly and each charge is rounded to the cent, so a lender's own figures may differ a little. Recording a payment adds local transactions; it doesn't pay your bank.")
            }
            if let error { FormErrorView(message: error) }
        }
        .navigationTitle("Loan · \(account.text("name"))")
        .inlineTitle()
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { CancelButton(edits: edits, saving: saving) { dismiss() } }
            ToolbarItem(placement: .confirmationAction) {
                SlowSpinner(busy: saving) {
                    Button("Save", action: save).fontWeight(.semibold).disabled(termsValue == nil || saved != nil && !dirty)
                }
            }
        }
    }

    /// Where the loan stands: owed, rate and payment, when it's paid off and the interest still to pay (LoanHeader.tsx).
    /// Every figure is the saved loan's quote for today (loanSummary through loanSchedule), the
    /// rate in effect today included, so nothing here mixes typed details with saved ones.
    private func facts(_ account: JSON, saved: JSON?, terms: JSON?, currency: String) -> some View {
        let shown = saved ?? terms
        let rate = quote.flatMap { $0.has("rate") ? "\(LoanMath.rateText($0.long("rate"), decimal: Money.decimalMark()))%" : nil } ?? "—"
        let owedNow = quote.map { $0.long("owed") } ?? -balance
        let paidOff = quote?.text("unavailable") == "paidOff"
        let linked = savedPlan.flatMap { plan in store.budget?.row("schedules", id: plan.text("linkedScheduleId")) }
        return Section {
            Grid(alignment: .leading, horizontalSpacing: 12, verticalSpacing: 12) {
                GridRow {
                    Figure(label: String(localized: "Owed"), value: money(max(0, owedNow), currency))
                    Figure(label: String(localized: "Rate"), value: rate)
                    Figure(label: String(localized: "Payment"), value: shown.map { _ in money(regular, currency) } ?? "—")
                }
                GridRow {
                    Figure(label: String(localized: "Paid off"), value: saved == nil ? "—" : LoanQuote.payoff(quote))
                    Figure(label: String(localized: "Interest to pay"), value: saved == nil ? "—" : LoanQuote.interest(quote, currency)).gridCellColumns(2)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.vertical, 4)
            .accessibilityElement(children: .combine)
            // A6-F8: "Owed" is more than the register while an estimate isn't saved; say by what.
            if let includes = LoanQuote.owedIncludes(quote, currency) {
                Text(amounts: includes).font(.footnote).foregroundStyle(Color.secondary)
            }
            // The next installment: upcoming, part paid, paid, late or waived, with what's set aside.
            if let quote, quote.text("basis") == "plan", quote["firstOpen"].isObject {
                let open = quote["firstOpen"]
                VStack(alignment: .leading, spacing: 2) {
                    Text(amounts: LoanQuote.installment(open, currency)).foregroundStyle(open.flag("overdue") ? Color.urWarning : Color.primary)
                    if let funding = LoanQuote.funding(quote, currency) { Text(amounts: funding).foregroundStyle(Color.secondary) }
                }
                .font(.subheadline)
            }
            if paidOff && owedNow < 0 {
                Text(amounts: String(localized: "\(money(-owedNow, currency)) more was paid than owed: a credit on this loan.")).font(.subheadline)
            }
            if store.supportsPlans && owed > 0 && !account.flag("archived") {
                Button { paying = true } label: { Label("Record payment", systemImage: "banknote") }
                    .disabled(saved == nil || dirty)
            }
            // A confirmed payoff pauses the linked transfer (loanConfirmPayoff).
            if store.supportsPlans, paidOff, let linked, !linked.flag("paused") {
                Button { confirmingPayoff = true } label: { Label("Confirm paid off", systemImage: "checkmark.circle") }
                    .confirmationDialog("Confirm \(account.text("name")) is paid off?", isPresented: $confirmingPayoff, titleVisibility: .visible) {
                        Button("Confirm paid off", action: confirmPayoff)
                    } message: {
                        Text("Its monthly transfer is paused. You can undo this.")
                    }
            }
        } footer: {
            if owed > 0 && !account.flag("archived") {
                factsFooter(saved: saved, terms: terms)
            }
        }
    }

    /// The payoff plan: what it is, with Edit plan (or Set up payoff plan) and Compare debts, and
    /// what its category holds for the next payments (brief 07). The same plan every entry point opens.
    private func planSection(_ currency: String) -> some View {
        Section {
            if let plan = savedPlan {
                Text(amounts: String(localized: "Your plan: \(money(plan.long("acceptedMonthly"), currency)) a month, due on the \(Dates.ordinal(Int(plan.long("dueDay")))) from \(Money.date(plan.text("firstDueDate")))."))
                    .font(.subheadline)
            } else {
                Text("No payoff plan yet: these figures use the loan's details from next month.").font(.subheadline).foregroundStyle(Color.secondary)
            }
            ForEach(reservations.map { ("\($0["key"].text("kind")):\($0.text("dueDate"))", $0) }, id: \.0) { _, r in
                Text(amounts: LoanQuote.reservation(r, currency)).font(.footnote)
                    .foregroundStyle(LoanQuote.reservationWarns(r) ? Color.urWarning : Color.secondary)
            }
            NavigationLink(value: LoanRoute.plan(accountId, LoanPlanSeed())) {
                Label(savedPlan == nil ? String(localized: "Set up payoff plan") : String(localized: "Edit plan"), systemImage: CategorySheet.planSymbol)
            }
            .disabled(dirty)
            NavigationLink(value: LoanRoute.compare) { Label("Compare debts", systemImage: "chart.bar.xaxis") }
        } header: {
            Text("Payoff plan")
        }
    }

    private func confirmPayoff() {
        let name = account?.text("name") ?? ""
        attempt($error, saving: $saving) {
            try await store.committing("loanConfirmPayoff", ["loanAccountId": .string(accountId), "asOfDate": .string(Dates.today)])
            store.showToast(String(localized: "Confirmed \(name) is paid off."), undo: true)
        }
    }

    /// What recording a payment needs, or what it adds to the loan.
    private func factsFooter(saved: JSON?, terms: JSON?) -> Text {
        if saved == nil { return Text("Save the loan details first to record a payment with them.") }
        if dirty { return Text("Save your changes first: a payment uses the saved details.") }
        guard (terms?.long("monthlyFees") ?? 0) > 0 else { return Text("Interest is added to the loan with the first payment each month.") }
        return mortgage ? Text("Interest and escrow are added to the loan with the first payment each month.")
            : Text("Interest and fees are added to the loan with the first payment each month.")
    }

    /// This month's payment is in, but not its interest: a transfer entered before the loan had details.
    /// The engine lists them only when adding the month's charge would add something (loanUncharged).
    @ViewBuilder private func interestNotice(_ saved: JSON, currency: String) -> some View {
        let payments = uncharged
        if !payments.isEmpty {
            Section {
                Notice(text: interestMissing(fees: saved.long("monthlyFees") > 0), tone: "attention", icon: "percent", action: String(localized: "Add")) {
                    addInterest(payments)
                }
            }
            .listRowInsets(EdgeInsets(top: 4, leading: 12, bottom: 4, trailing: 12))
            .listRowBackground(Color.clear)
        }
    }

    /// "This month's payment is in, but its interest isn't on the loan yet."
    private func interestMissing(fees: Bool) -> String {
        guard fees else { return String(localized: "This month's payment is in, but its interest isn't on the loan yet.") }
        return mortgage ? String(localized: "This month's payment is in, but its interest and escrow isn't on the loan yet.")
            : String(localized: "This month's payment is in, but its interest and fees isn't on the loan yet.")
    }

    private func detailsSection(_ currency: String) -> some View {
        Section {
            LoanTermsFields(draft: $draft, mortgage: mortgage)
            NavigationLink(value: LoanRoute.category) { LoanCategoryRow(category: draft.category) }
        } header: {
            Text("Loan details")
        } footer: {
            Text("What the payoff date and the interest are worked out from. Amounts in \(currency).")
        }
    }

    private var ratesSection: some View {
        Section {
            ForEach($draft.rates) { $row in
                VStack(alignment: .leading, spacing: 8) {
                    // Not a month another rate change has: the save keeps one rate per month (Request 65).
                    MonthRow(title: String(localized: "target.change.fromLabel", defaultValue: "From", comment: "Month a rate change starts."), month: $row.month,
                             limits: MonthLimits(taken: Set(draft.rates.filter { $0.id != row.id }.map(\.month))))
                    LabeledContent("New annual rate (%)") {
                        TextField("0", text: $row.rate).decimalKeyboard().multilineTextAlignment(.trailing).monospacedDigit()
                    }
                }
                .swipeActions {
                    Button(role: .destructive) { draft.rates.removeAll { $0.id == row.id } } label: { Label("Remove", systemImage: "trash") }
                }
                .contextMenu {
                    Button(role: .destructive) { draft.rates.removeAll { $0.id == row.id } } label: { Label("Remove rate change", systemImage: "trash") }
                }
            }
            Button {
                draft.rates.append(LoanRateDraft(month: LoanDraft.freeMonth(from: Dates.currentMonth, besides: draft.rates), rate: draft.rate))
            } label: {
                Label("Add rate change", systemImage: "plus")
            }
        } header: {
            Text("Rate changes")
        } footer: {
            Text("For a variable rate: each one replaces the rate above from its month. Swipe to remove one.")
        }
    }

    private func plannerSection(_ currency: String, terms: JSON?) -> some View {
        Section {
            if owed == 0 {
                Notice(text: String(localized: "Nothing is owed on this account."), tone: "positive", icon: "checkmark.circle.fill")
                    .listRowInsets(EdgeInsets(top: 4, leading: 12, bottom: 4, trailing: 12))
            }
            LabeledContent("Extra each month") {
                TextField(Money.editable(0), text: $extraText).decimalKeyboard().multilineTextAlignment(.trailing).monospacedDigit()
                    .privateAmount(extraText, title: String(localized: "Extra each month"))
            }
            LabeledContent("One-off payment now") {
                TextField(Money.editable(0), text: $oneOffText).decimalKeyboard().multilineTextAlignment(.trailing).monospacedDigit()
                    .privateAmount(oneOffText, title: String(localized: "One-off payment now"))
            }
            if by.isEmpty {
                Button { by = Dates.addDays(today, 365 * 5) } label: { Label("Pay off by a date…", systemImage: "calendar.badge.clock") }
            } else {
                HStack {
                    DayPicker(title: String(localized: "Pay off by"), iso: $by)
                    Button {
                        by = ""
                        needed = nil
                    } label: {
                        Image(systemName: "xmark.circle.fill").foregroundStyle(Color.secondary)
                    }
                    .buttonStyle(.borderless)
                    .accessibilityLabel("Clear the payoff date")
                }
            }
            if extra == nil || oneOff == nil { FormErrorView(message: String(localized: "Enter amounts like 50 or 25.50.")) }
            if terms != nil, let key = neededKey, let needed, needed.key == key {
                neededNotice(needed.outcome, currency: currency)
            }
            // The what-if becomes a plan only in the plan, reviewed and saved there.
            if store.supportsPlans && saved != nil && !dirty && (extra ?? 0) > 0 {
                NavigationLink(value: LoanRoute.plan(accountId, seed)) {
                    Label(savedPlan == nil ? String(localized: "Set up a plan like this") : String(localized: "Use as my plan"), systemImage: "checkmark.circle")
                }
            }
        } header: {
            Text("What if")
        } footer: {
            Text("Only a sandbox: nothing here changes your budget or the loan's details.")
        }
    }

    /// What the what-if becomes as a plan: paid off by a date, or more each month.
    private var seed: LoanPlanSeed {
        if !by.isEmpty { return LoanPlanSeed(mode: "deadline", payoffBy: by) }
        return LoanPlanSeed(mode: "monthly", acceptedMonthly: regular + (extra ?? 0))
    }

    @ViewBuilder private func neededNotice(_ outcome: LoanOutcome, currency: String) -> some View {
        let month = Dates.monthLabel(String(by.prefix(7)))
        let payment = regular
        switch outcome {
        case .failure(let message):
            Notice(text: message, tone: "attention", icon: "calendar")
                .listRowInsets(EdgeInsets(top: 4, leading: 12, bottom: 4, trailing: 12))
        case .value(let reply):
            let amount = reply.isObject ? reply.long("items") : reply.int
            Notice(text: neededText(amount: amount, payment: payment, month: month, currency: currency), tone: "info", icon: "calendar")
                .listRowInsets(EdgeInsets(top: 4, leading: 12, bottom: 4, trailing: 12))
        }
    }

    /// The payment that pays the loan off by the chosen month, or that the current one already does.
    private func neededText(amount: Int64, payment: Int64, month: String, currency: String) -> String {
        guard amount > payment else { return String(localized: "Your current payment already pays it off by \(month).") }
        let monthly = money(amount, currency), more = money(amount - payment, currency)
        return String(localized: "To pay it off by \(month), pay \(monthly) a month: \(more) more than now, tried below as the extra.")
    }

    @ViewBuilder private func results(base: JSON, then: JSON?, gains: JSON?, lines: LoanChartLines, paidNow: Bool, fees: Int64, updating: Bool,
                                      currency: String) -> some View {
        let showChanges = changed && (then != nil || paidNow)
        if showChanges {
            Section {
                HStack(alignment: .top) {
                    Figure(label: String(localized: "Interest saved"), value: gains.map { money($0.long("interestSaved"), currency) } ?? "—", color: .urPositive)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    Figure(label: String(localized: "Time saved"), value: gains.map { LoanMath.span(Int($0.long("monthsSaved"))) } ?? "—", color: .urPositive)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    Figure(label: String(localized: "Paid off"),
                           value: paidNow || then == nil ? String(localized: "Now") : Dates.shortMonthLabel(String(then!.text("payoffDate").prefix(7))),
                           color: .urPositive)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                .padding(.vertical, 4)
                .contentTransition(.numericText())
                .accessibilityElement(children: .combine)
            }
            .listRowBackground(Color.urPositive.opacity(0.12))
        }
        Section {
            comparison(base: base, then: then, paidNow: paidNow, fees: fees, currency: currency)
            // The plan's own lines, made when it was worked out; the changes' line shows with their figures.
            let points = then != nil ? lines.both : lines.current
            if points.count > 2 { LoanPayoffChart(points: points, compared: then != nil) }
            let shown = (then ?? base).rows("schedule")
            if !shown.isEmpty {
                NavigationLink(value: LoanRoute.schedule) {
                    Label { scheduleLinkTitle(count: shown.count, changes: then != nil) } icon: { Image(systemName: "list.bullet.rectangle") }
                }
            }
        } header: {
            HStack {
                changed ? Text("Current plan and with changes") : Text("Current plan")
                Spacer()
                // The last plan stays while the next is worked out (it's a calculator: what's typed
                // changes it), with this in the header's corner once that takes a while.
                ProgressMark(busy: updating, label: "Calculating", after: .zero)
            }
        }
    }

    /// "Payment schedule · 120 payments", or the schedule with the changes tried.
    private func scheduleLinkTitle(count: Int, changes: Bool) -> Text {
        changes ? Text("Payment schedule with changes · \(count) payments") : Text("Payment schedule · \(count) payments")
    }

    private func comparison(base: JSON, then: JSON?, paidNow: Bool, fees: Int64, currency: String) -> some View {
        func payoff(_ p: JSON) -> String { Dates.shortMonthLabel(String(p.text("payoffDate").prefix(7))) }
        var rows: [(String, (JSON) -> String)] = [
            (String(localized: "Paid off"), payoff),
            (String(localized: "Time left"), { LoanMath.span(Int($0.long("months"))) }),
            (String(localized: "Interest"), { money($0.long("totalInterest"), currency) }),
        ]
        if fees > 0 { rows.append((feeLabel, { money($0.long("totalFees"), currency) })) }
        rows.append((String(localized: "Total cost"), { money($0.long("totalCost"), currency) }))
        return Grid(alignment: .leading, horizontalSpacing: 10, verticalSpacing: 8) {
            GridRow {
                Color.clear.frame(height: 1)
                Text("Current plan").font(.caption.weight(.semibold)).foregroundStyle(Color.secondary)
                if changed { Text("With changes").font(.caption.weight(.semibold)).foregroundStyle(Color.urAccent) }
            }
            ForEach(rows.indices, id: \.self) { index in
                let (label, value) = rows[index]
                GridRow {
                    Text(label).font(.subheadline).foregroundStyle(Color.secondary)
                    Text(amounts: value(base)).font(.subheadline.weight(.semibold)).monospacedDigit()
                    if changed {
                        Text(amounts: then.map(value) ?? (paidNow ? "—" : "")).font(.subheadline.weight(.semibold)).monospacedDigit().foregroundStyle(Color.urAccent)
                    }
                }
            }
        }
        .padding(.vertical, 4)
    }

    @ViewBuilder private func destination(_ route: LoanRoute) -> some View {
        switch route {
        case .category:
            CategoryPicker(title: String(localized: "Payment category"), selected: draft.category, includePayment: false) { picked in
                draft.category = picked
                self.route = []
            }
        case .plan(let id, let seed):
            LoanPlanForm(accountId: id, plan: LoanQuote.plan(store.budget, id), seed: seed) {
                if opensPlan && self.route.count <= 1 { dismiss() } else if !self.route.isEmpty { self.route.removeLast() }
            }
        case .compare:
            LoanCompareView { id in self.route.append(.plan(id, LoanPlanSeed())) }
        case .schedule:
            let current = planKey != nil ? plan : nil
            let shown = (changed ? current?.scenario?.value : nil) ?? current?.base?.value
            LoanScheduleList(projection: shown ?? [:], mortgage: mortgage, currency: store.currency)
        }
    }

    // MARK: Changes

    private func save() {
        let record: JSON
        do {
            // The payment category can wait: the first payment recorded asks for it and keeps it.
            record = try draft.terms(accountId: accountId, saved: saved, requireCategory: false)
        } catch {
            self.error = error.localizedDescription
            return
        }
        let guarded = saved.map { (collection: "loans", record: $0) }
        let done = account.map { String(localized: "Saved the loan details for \($0.text("name")).") }
            ?? String(localized: "Saved the loan details for the loan.")
        saving = true
        error = nil
        Task {
            defer { saving = false }
            do {
                try await store.committing("loanSavePlan", ["accountId": .string(accountId), "terms": LoanDraft.termsEdit(record)], original: guarded)
                store.showToast(done, undo: true)
                baseline = draft
                dismiss()
            } catch {
                self.error = error.localizedDescription
            }
        }
    }

    private func remove() {
        guard let saved else { return }
        let accountId = accountId
        saving = true
        Task {
            defer { saving = false }
            do {
                try await store.committing("loanRemoveTerms", ["accountId": .string(accountId)], original: (collection: "loans", record: saved))
                store.showToast(String(localized: "Removed the loan details."), undo: true)
                dismiss()
            } catch {
                self.error = error.localizedDescription
            }
        }
    }

    /// Adds the month's interest (and fees) for payments already in, as recording them would have (loans.rs's apply_new_payments).
    private func addInterest(_ ids: [String]) {
        saving = true
        error = nil
        Task {
            defer { saving = false }
            do {
                try await store.committing("applyLoanPayments", ["ids": JSON(ids)], original: saved.map { (collection: "loans", record: $0) })
                store.showToast(String(localized: "Added this month's interest to the loan."), undo: true)
            } catch {
                self.error = error.localizedDescription
            }
        }
    }
}

/// Every payment until the loan is paid off, a section a year with the year's interest (the
/// projection's `years`).
private struct LoanScheduleList: View {
    /// `loanSchedule`'s projection: its payments and their totals by year.
    var projection: JSON
    /// A mortgage's charges are escrow; any other loan's are fees.
    var mortgage: Bool
    var currency: String

    var body: some View {
        let rows = projection.rows("schedule")
        let years = Dictionary(grouping: rows.enumerated(), by: { String($0.element.text("date").prefix(4)) })
        let order = projection.rows("years").map { ($0.text("year"), $0.long("interest")) }
        AppList {
            if rows.isEmpty {
                EmptyState(title: String(localized: "No payments"), detail: String(localized: "Nothing is owed, or the plan is still being worked out."),
                           symbol: "list.bullet.rectangle")
            }
            ForEach(order, id: \.0) { year, interest in
                let lines = years[year] ?? []
                Section {
                    ForEach(lines, id: \.offset) { _, row in
                        VStack(alignment: .leading, spacing: 3) {
                            HStack {
                                Text(Money.date(row.text("date"))).fontWeight(.semibold)
                                Spacer()
                                Text(amounts: money(row.long("payment"), currency)).monospacedDigit().lineLimit(1).layoutPriority(1).fontWeight(.semibold)
                            }
                            breakdown(row)
                                .font(.footnote).foregroundStyle(Color.secondary)
                            Text(amounts: String(localized: "Still owed \(money(row.long("balance"), currency))")).font(.footnote).monospacedDigit().foregroundStyle(Color.secondary)
                        }
                        .padding(.vertical, 2)
                        .accessibilityElement(children: .combine)
                    }
                } header: {
                    HStack {
                        Text(year)
                        Spacer()
                        Text(amounts: String(localized: "Interest \(money(interest, currency))")).textCase(nil)
                    }
                }
            }
        }
        .groupedList()
        .navigationTitle("Payment schedule")
        .inlineTitle()
    }

    /// "Interest 12.00 · Fees 5.00 · Principal 300.00" for one payment.
    private func breakdown(_ row: JSON) -> Text {
        let interest = money(row.long("interest"), currency), fees = money(row.long("fees"), currency)
        let principal = money(row.long("principal"), currency)
        return mortgage ? Text("Interest \(interest) · Escrow \(fees) · Principal \(principal)")
            : Text("Interest \(interest) · Fees \(fees) · Principal \(principal)")
    }
}

// MARK: Recording a payment

private enum LoanPaymentRoute: Hashable { case from, category }

/// Recording a loan payment (LoanPayment.tsx): a transfer from a budget account to the loan,
/// spending its payment category, with the saved loan details. The month's interest and fees go
/// onto the loan with its first payment that month (loans.rs's record).
struct LoanPaymentSheet: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var account: JSON
    var terms: JSON

    // Stable across a retry, so a save that failed late records one payment, not two.
    @State private var paymentId = UUID().uuidString.lowercased()
    @State private var pad: PadState
    @State private var keypad = false
    @State private var from = ""
    @State private var date = Dates.today
    @State private var category: String
    @State private var error: String?
    @State private var saving = false
    @State private var route: [LoanPaymentRoute] = []
    /// A planned loan's choices (brief 06): the installment the payment counts toward, and the
    /// interest and fees paid with it as their own line; with the engine's preview and quote.
    @State private var match = ""
    @State private var costText = ""
    @State private var edits = FormEdits()
    @State private var component = "interest"
    @State private var applied: JSON?
    @State private var quote: JSON?

    init(account: JSON, terms: JSON) {
        self.account = account
        self.terms = terms
        _pad = State(initialValue: PadState(terms.long("monthlyPayment")))
        _category = State(initialValue: terms.text("categoryId"))
    }

    private var loanId: String { account.text("id") }
    private var planned: Bool { terms["payoffPlan"].isObject || LoanQuote.plan(store.budget, loanId) != nil }
    private var cost: Int64? { LoanMath.plannerAmount(costText) }
    /// A payment dated ahead: the engine takes it for the next installment, with no choices (a
    /// matched or itemized payment is entered when it's paid, loan_writes.rs).
    private var ahead: Bool { date > Dates.today }
    /// The first open installment's due date, when the person chooses what the payment counts toward.
    private var nextDue: String? {
        guard planned, !ahead, let open = quote?["firstOpen"], open.isObject else { return nil }
        return open.text("dueDate")
    }
    /// What it counts toward (L03): once the month's installment is paid, extra principal unless
    /// the person picks the next installment.
    private var counts: String { LoanQuote.entryMatch(match, nextDue: nextDue, date: date) }
    /// What the payment preview is asked with: nothing while costs are split out or it can't be read.
    private var previewAsk: JSON? {
        guard planned, let amount = pad.cents, amount > 0, !from.isEmpty, Dates.day(date) != nil, ahead || (cost ?? 0) == 0 else { return nil }
        return LoanPayment.preview(LoanPayment.params(id: paymentId, loan: loanId, from: from, amount: amount,
            date: date, today: Dates.today, category: category, match: ahead ? "" : counts))
    }
    /// Where it can be paid from: the engine's `paymentSource` (open, cash and in the budget).
    private var sources: [JSON] {
        let read = AccountsKeep.shared.latest(store)
        return (store.budget?.rows("accounts") ?? []).filter { read?.account($0.text("id"))?.paymentSource == true }
    }

    var body: some View {
        let currency = store.currency
        let balance = store.planningBalance(loanId) ?? account.long("openingBalance")
        let mortgage = AccountsKeep.shared.latest(store)?.account(loanId)?.type == "mortgage"
        let source = sources.first { $0.text("id") == from }
        NavigationStack(path: $route) {
            CompactForm {
                Section {
                    HStack(alignment: .top) {
                        // A6-F8: the figure the loan's header shows, so "Owed after" follows from it.
                        Figure(label: String(localized: "Owed on the loan"), value: money(max(0, LoanQuote.owed(quote, balance: balance)), currency))
                        Spacer()
                        Figure(label: String(localized: "Monthly payment"), value: money(terms.long("monthlyPayment"), currency), alignment: .trailing)
                    }
                    .accessibilityElement(children: .combine)
                    if let includes = LoanQuote.owedIncludes(quote, currency) {
                        Text(amounts: includes).font(.footnote).foregroundStyle(Color.secondary)
                    }
                }
                Section {
                    Button {
                        keypad = true
                        pad.fresh = true
                    } label: {
                        VStack(spacing: 4) {
                            PadAmount(pad: pad, currency: currency)
                            Text(keypad ? "Type the amount" : "Tap to change").font(.footnote).foregroundStyle(Color.secondary)
                        }
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 8)
                    }
                    .listRowBackground(keypad ? Color.urAccent.opacity(0.12) : Color.cardBackground)
                    .accessibilityLabel(Text("Amount, \(pad.spoken(currency)). Edit amount"))
                }
                Section {
                    if sources.isEmpty {
                        Notice(text: String(localized: "Add a cash account in your budget to pay the loan from."), tone: "info")
                    } else {
                        NavigationLink(value: LoanPaymentRoute.from) {
                            PlanningPickerRow(icon: "building.columns", label: String(localized: "from.source", defaultValue: "From"), value: source?.text("name"),
                                              placeholder: String(localized: "Choose account"))
                        }
                    }
                    DayField(iso: $date) {
                        Label("Date", systemImage: "calendar")
                    }
                    NavigationLink(value: LoanPaymentRoute.category) {
                        PlanningPickerRow(icon: "tag", label: String(localized: "Category"), value: store.budget?.row("categories", id: category)?.text("name"),
                                          placeholder: String(localized: "Where the payment comes from"), attention: category.isEmpty)
                    }
                } footer: {
                    paymentFooter(source: source?.text("name"), mortgage: mortgage)
                }
                if planned { plannedSection(currency) }
                if let error { FormErrorView(message: error) }
            }
            // Every loan's quote, so "Owed on the loan" is the engine's (A6-F8) and a plan's
            // choices have its next installment.
            .task(id: DayVersion(store.version)) {
                quote = try? await store.query("loanSummary", LoanQuote.ask(loanId))
                // The account it starts on is the quote's (`defaultSource`), ranked as a card payment's.
                if from.isEmpty { from = quote?.text("defaultSource") ?? "" }
            }
            .task(id: store.version) { await AccountsKeep.shared.load(store) }
            .navigationTitle("Pay \(account.text("name"))")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { CancelButton(edits: edits, saving: saving) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    SlowSpinner(busy: saving) {
                        Button("Pay", action: save).fontWeight(.semibold).disabled(sources.isEmpty || (pad.cents ?? 0) <= 0)
                    }
                }
            }
            .safeAreaInset(edge: .bottom) {
                if keypad { AmountKeypad(pad: pad) { keypad = false } }
            }
            .navigationDestination(for: LoanPaymentRoute.self) { destination($0) }
        }
        .sheetDetents([.large])
        .asksBeforeDiscarding(edits, saving: saving)
        .retainingEditorDraft("loanPayment", values: ["accountId": account["id"], "paymentId": .string(paymentId), "expression": .string(pad.text), "from": .string(from), "date": .string(date), "category": .string(category)])
        // The account it starts on is the quote's, not a choice of the person's.
        .notingEdits(edits, ["amount": .string(pad.text), "from": from == quote?.text("defaultSource") ?? "" ? "" : .string(from), "date": .string(date),
                             "category": .string(category), "match": .string(match), "cost": .string(costText), "component": .string(component)])
    }

    /// A planned loan's payment (loanPaymentPreview): which installment it counts toward, its
    /// interest and fees as their own line, and where the engine puts it. Upcoming, paid and late
    /// are the quote's; nothing here is worked out on the phone.
    @ViewBuilder private func plannedSection(_ currency: String) -> some View {
        Section {
            if let open = quote.flatMap({ $0["firstOpen"].isObject ? $0["firstOpen"] : nil }) {
                // Late in the warning colour, as the loan card and the register's header show it.
                Text(amounts: LoanQuote.installment(open, currency)).font(.subheadline)
                    .foregroundStyle(open.flag("overdue") ? Color.urWarning : Color.primary)
            }
            if ahead {
                Text("A payment dated ahead goes to the next installment. What it counts toward, and its interest and fees, are chosen once it's paid.")
                    .font(.footnote).foregroundStyle(Color.secondary)
            } else {
                Picker("Counts toward", selection: Binding(get: { counts }, set: { match = $0 })) {
                    if let next = nextDue, LoanQuote.early(nextDue: next, date: date) {
                        Text("The next installment, due \(Money.date(next))").tag(next)
                    } else {
                        Text("The next installment due").tag("")
                    }
                    Text("Extra principal only").tag("principal")
                }
                // Its own row, whose label wraps rather than being cut ("Of which interest an…").
                AmountField(title: String(localized: "Of which interest and fees"), text: $costText)
            }
            if (cost ?? 0) > 0 && !ahead {
                Picker("Charge type", selection: $component) {
                    Text("Interest").tag("interest")
                    Text("Fees").tag("fees")
                    Text("Escrow").tag("escrow")
                }
            }
            if cost == nil && !ahead { FormErrorView(message: String(localized: "Enter amounts like 50 or 25.50.")) }
            if let applied, previewAsk != nil {
                let payment = applied["payment"]
                ForEach(payment["applied"]["installments"].object.sorted { $0.key < $1.key }, id: \.key) { due, split in
                    let required = split[0].int, extra = split[1].int
                    extra > 0
                        ? Text(amounts: String(localized: "\(money(required, currency)) for the installment due \(Money.date(due)), \(money(extra, currency)) extra")).font(.footnote)
                        : Text(amounts: String(localized: "\(money(required, currency)) for the installment due \(Money.date(due))")).font(.footnote)
                }
                if payment["applied"].long("principal") > 0 {
                    Text(amounts: String(localized: "\(money(payment["applied"].long("principal"), currency)) extra principal")).font(.footnote)
                }
                // A6-F8: what it brings with it, so "Owed after" follows from "Owed on the loan".
                if let added = LoanQuote.chargesAdded(payment, currency) { Text(amounts: added).font(.footnote) }
                Text(amounts: String(localized: "Owed after: \(money(max(0, applied.long("owed")), currency))")).font(.footnote)
                // What the payment will ask about once saved (A5-06), as desktop and Android show.
                ForEach(Array(payment.rows("reviews").enumerated()), id: \.offset) { _, review in
                    Text(LoanQuote.review(review)).font(.footnote).foregroundStyle(Color.urWarning)
                }
            }
        } header: {
            Text("Where this payment goes")
        } footer: {
            if let cost, cost > 0, !ahead {
                Text(amounts: String(localized: "The \(money(cost, currency)) of interest and fees is its own line, spending the category; the rest goes to the loan."))
            }
        }
        .task(id: previewAsk?.serialized() ?? "") {
            guard let ask = previewAsk else { applied = nil; return }
            try? await Task.sleep(for: .milliseconds(150))
            if Task.isCancelled { return }
            let read = try? await store.query("loanPaymentPreview", ask)
            if !Task.isCancelled { applied = read }
        }
    }

    /// How the payment is recorded, and what the month's first payment brings onto the loan; a
    /// planned loan's category is for this payment only.
    private func paymentFooter(source: String?, mortgage: Bool) -> Text {
        let loan = account.text("name")
        let recorded = source.map { Text("Recorded as a transfer from \($0) to \(loan), spending the category.") }
            ?? Text("Recorded as a transfer from the account you choose to \(loan), spending the category.")
        if planned { return recorded + Text(verbatim: " ") + Text("The category is for this payment only; the plan keeps its own.") }
        let charges: Text
        if terms.long("monthlyFees") <= 0 {
            charges = Text("The month's interest is added to the loan with its first payment that month.")
        } else if mortgage {
            charges = Text("The month's interest and escrow are added to the loan with its first payment that month.")
        } else {
            charges = Text("The month's interest and fees are added to the loan with its first payment that month.")
        }
        return recorded + Text(verbatim: " ") + charges
    }

    @ViewBuilder private func destination(_ route: LoanPaymentRoute) -> some View {
        switch route {
        case .from:
            let currency = store.currency
            let balances = store.planningBalances
            AppList(sources, id: \.idText) { source in
                let id = source.text("id")
                Button {
                    from = id
                    self.route = []
                } label: {
                    HStack(spacing: 12) {
                        AccountIcon(account: source)
                        Text(source.text("name")).foregroundStyle(Color.primary)
                        Spacer()
                        Text(amounts: money(balances[id] ?? 0, currency)).monospacedDigit().lineLimit(1).layoutPriority(1)
                        if id == from { Image(systemName: "checkmark").foregroundStyle(Color.urAccent).fontWeight(.semibold) }
                    }
                }
            }
            .groupedList()
            .navigationTitle("Pay from")
            .inlineTitle()
        case .category:
            CategoryPicker(title: String(localized: "Payment category"), selected: category, includePayment: false) { picked in
                category = picked
                self.route = []
            }
        }
    }

    private func save() {
        attempt($error) {
            guard let amount = pad.cents else { throw AppError(String(localized: "Finish the sum first.")) }
            guard !from.isEmpty else { throw AppError(String(localized: "Choose the account the payment comes from.")) }
            guard amount > 0 else { throw AppError(String(localized: "Enter an amount to pay.")) }
            guard !category.isEmpty else { throw AppError(String(localized: "Choose the category the payment comes from.")) }
            guard Dates.day(date) != nil else { throw AppError(String(localized: "Choose a valid date.")) }
            let planned = planned, chooses = planned && !ahead
            guard let cost = chooses ? cost : 0 else { throw AppError(String(localized: "Enter amounts like 50 or 25.50.")) }
            guard cost < amount else { throw AppError(String(localized: "Enter interest and fees as less than the payment.")) }
            var params = LoanPayment.params(id: paymentId, loan: account.text("id"), from: from, amount: amount, date: date, today: Dates.today,
                                            category: category, match: chooses ? counts : "", cost: cost, component: component)
            // Without a plan, the category chosen here becomes the loan's payment category when it
            // has none or the one it had is gone, in the same change, as the desktop does; a plan's
            // is never relinked by one payment (loan_writes.rs `relink`).
            params["relink"] = true
            let name = account.text("name")
            let currency = store.currency
            let original = (collection: "loans", record: terms)
            let day = date
            saving = true
            Task {
                defer { saving = false }
                do {
                    try await store.committing("loanRecordPayment", params, original: original)
                    store.showToast(LoanPayment.recorded(money(amount, currency), to: name, on: day, today: Dates.today), undo: true)
                    dismiss()
                } catch {
                    self.error = error.localizedDescription
                }
            }
        }
    }
}

/// What recording a loan payment says and keeps, as Android's LoanHeader.
enum LoanPayment {
    static func preview(_ request: JSON) -> JSON {
        var ask = request
        ask["accountId"] = request["loanAccountId"]
        ask["from"] = request["fromAccountId"]
        return ask
    }

    /// `loanRecordPayment`'s parameters (loan_writes.rs): gross, principal and costs together. The
    /// category is this payment's; `match` and the cost line only for a planned loan.
    static func params(id: String, loan: String, from: String, amount: Int64, date: String, today: String, category: String,
                       match: String = "", cost: Int64 = 0, component: String = "interest") -> JSON {
        var params: JSON = ["id": .string(id), "loanAccountId": .string(loan), "fromAccountId": .string(from), "amount": .int(amount),
                            "date": .string(date), "asOfDate": .string(today), "categoryId": .string(category)]
        if !match.isEmpty { params["match"] = .string(match) }
        if cost > 0 { params["costs"] = [["component": .string(component), "amount": .int(cost)]] }
        return params
    }

    /// "Recorded a payment of 500.00 to Car loan.", with the day when it's still to come.
    static func recorded(_ amount: String, to name: String, on date: String, today: String) -> String {
        date > today
            ? String(localized: "Recorded a payment of \(amount) to \(name) for \(Money.date(date)).")
            : String(localized: "Recorded a payment of \(amount) to \(name).")
    }
}

// MARK: Shared with the Add account form

/// A loan's rate, monthly payment and monthly charges: a mortgage's are escrow, any other loan's are fees.
struct LoanTermsFields: View {
    @Binding var draft: LoanDraft
    var mortgage: Bool

    var body: some View {
        LabeledContent("Interest rate (%)") {
            TextField("0", text: $draft.rate).decimalKeyboard().multilineTextAlignment(.trailing).monospacedDigit()
        }
        LabeledContent("Monthly payment") {
            TextField(Money.editable(0), text: $draft.payment).decimalKeyboard().multilineTextAlignment(.trailing).monospacedDigit()
                .privateAmount(draft.payment, title: String(localized: "Monthly payment"))
        }
        LabeledContent {
            TextField(Money.editable(0), text: $draft.fees).decimalKeyboard().multilineTextAlignment(.trailing).monospacedDigit()
                .privateAmount(draft.fees, title: mortgage ? String(localized: "Monthly escrow") : String(localized: "Monthly fees"))
        } label: {
            mortgage ? Text("Monthly escrow") : Text("Monthly fees")
        }
    }
}

/// The category a loan's payment comes from, or that there's none yet.
struct LoanCategoryRow: View {
    @Environment(BudgetStore.self) private var store
    var category: String

    var body: some View {
        PlanningPickerRow(icon: "tag", label: String(localized: "Payment category"), value: planningCategoryName(store.budget, category),
                          placeholder: String(localized: "Where the payment comes from"))
    }
}

/// Choosing it, on a page of the form's; a choice goes back to the form.
struct LoanCategoryPage: View {
    @Environment(\.dismiss) private var dismiss
    @Binding var category: String

    var body: some View {
        CategoryPicker(title: String(localized: "Payment category"), selected: category, includePayment: false) { picked in
            category = picked
            dismiss()
        }
    }
}
