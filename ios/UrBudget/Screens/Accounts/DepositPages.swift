import SwiftUI

/// A savings or certificate account's own page, pushed from its card over the transactions: what
/// it holds and earns, whatever needs an answer, and every step a button away. In two columns
/// where there's room (an open fold, a wide window).
struct DepositPageView: View {
    @Environment(BudgetStore.self) private var store
    var account: JSON
    @State private var report = Loaded<JSON>()
    @State private var desk = DepositDesk()
    @State private var attempt = 0

    private static let twoColumns: CGFloat = 700
    private var savings: Bool { account.isSavingsAccount }
    private var editable: Bool { !store.viewOnly && !account.flag("archived") }
    private var act: ((DepositAsk) -> Void)? {
        store.viewOnly ? nil : { desk.begin($0, account: account.text("id"), store: store) }
    }

    var body: some View {
        GeometryReader { geometry in
            ScrollView {
                if let problem = report.error {
                    VStack(alignment: .leading, spacing: 8) {
                        FormErrorView(message: problem)
                        Button("Try again") { attempt += 1 }.buttonStyle(.bordered)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(16)
                }
                if let value = report.value {
                    columns(value, width: geometry.size.width)
                        .padding(.horizontal, 16)
                        .padding(.vertical, 8)
                        .heldStill(report.held || desk.busy)
                }
            }
            .background(Color.groupedBackground)
        }
        .clearOfSideBar()
        .pageProgress(report)
        .navigationTitle(account.text("name"))
        .inlineTitle()
        .toolbar {
            ToolbarItem(placement: .principal) {
                VStack(spacing: 0) {
                    Text(account.text("name")).font(.headline).lineLimit(1)
                    Text(savings ? "Interest and Goals" : "Certificates").font(.caption).foregroundStyle(Color.secondary).lineLimit(1)
                }
                .accessibilityElement(children: .combine)
                .accessibilityAddTraits(.isHeader)
            }
            if editable, !savings, let value = report.value {
                ToolbarItem(placement: .trailingBar) { more(value) }
            }
        }
        .loadPage(Deposits.page, scope: account.text("id"), version: DayVersion(store.version), attempt: attempt, into: $report) { [account] in
            try await Deposits.account(store, account)
        }
        .animation(.snappy(duration: 0.35), value: report.stamp)
        .sheet(item: $desk.form) { DepositFormSheet(request: $0) }
    }

    /// The steps few need, off the page: one credit for several certificates, and whether the
    /// account's money is in the budget.
    private func more(_ report: JSON) -> some View {
        let held = report["allocation"][0]
        func step(_ title: LocalizedStringKey, _ symbol: String, _ mode: String) -> some View {
            Button { act?(DepositAsk(command: .certificate, mode: mode)) } label: { Label(title, systemImage: symbol) }
        }
        return Menu {
            if Deposits.active(report).count > 1 { step("One payment for several", "square.stack.3d.up", "batch") }
            if held.long("difference") > 0 { step("Add one already in this balance", "tray.and.arrow.down", "existing") }
            if held.flag("onBudget") {
                step("Exclude from budget", "minus.circle", "excludeBudget")
            } else {
                step("Include in budget", "plus.circle", "includeBudget")
            }
        } label: {
            Label("More actions", systemImage: "ellipsis.circle")
        }
        .disabled(desk.busy || !self.report.current)
    }

    @ViewBuilder private func columns(_ report: JSON, width: CGFloat) -> some View {
        if width >= Self.twoColumns {
            HStack(alignment: .top, spacing: 16) {
                VStack(spacing: 12) { start(report) }.frame(maxWidth: .infinity)
                // What's coming up and what's past, a little narrower than the certificates or goals.
                VStack(spacing: 12) { end(report) }.frame(width: min(420, width * 0.4))
            }
        } else {
            VStack(spacing: 12) {
                start(report)
                end(report)
            }
        }
    }

    @ViewBuilder private func start(_ report: JSON) -> some View {
        if savings { SavingsStart(report: report, act: editable ? act : nil) } else { CertificatesStart(report: report, act: act, opens: editable) }
    }

    @ViewBuilder private func end(_ report: JSON) -> some View {
        if savings { SavingsEnd(report: report, act: editable ? act : nil) } else { CertificatesEnd(report: report) }
    }
}

// MARK: Parts

/// A card of the page: its heading with something across from it, then its rows.
private struct DepositSection<Aside: View, Content: View>: View {
    var title: String
    @ViewBuilder var aside: Aside
    @ViewBuilder var content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .firstTextBaseline) {
                Text(title).font(.headline).accessibilityAddTraits(.isHeader)
                Spacer(minLength: 8)
                aside
            }
            .padding(EdgeInsets(top: 14, leading: 16, bottom: 10, trailing: 16))
            content
        }
        .holdingsCard()
    }
}

extension DepositSection where Aside == EmptyView {
    init(title: String, @ViewBuilder content: () -> Content) {
        self.init(title: title, aside: { EmptyView() }, content: content)
    }
}

/// A line of a card: what it is and its detail, its amount, and a menu of what can be done to it.
private struct DepositRow<Actions: View>: View {
    var title: String
    var detail: String? = nil
    var amount: String? = nil
    var color: Color = .primary
    var strong = false
    @ViewBuilder var actions: Actions

    var body: some View {
        VStack(spacing: 0) {
            Hairline().padding(.leading, 16)
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(amounts: title).fontWeight(strong ? .semibold : .regular)
                    if let detail { Text(amounts: detail).font(.footnote).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true) }
                }
                Spacer(minLength: 8)
                if let amount { Text(amounts: amount).monospacedDigit().fontWeight(.semibold).foregroundStyle(color).lineLimit(1).layoutPriority(1) }
                actions
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 10)
            .accessibilityElement(children: .combine)
        }
    }
}

extension DepositRow where Actions == EmptyView {
    init(title: String, detail: String? = nil, amount: String? = nil, color: Color = .primary, strong: Bool = false) {
        self.init(title: title, detail: detail, amount: amount, color: color, strong: strong) { EmptyView() }
    }
}

/// Rows that start short: the rest is one button away.
private struct DepositRows<Row: View>: View {
    var items: [JSON]
    var first = 5
    @ViewBuilder var row: (JSON) -> Row
    @State private var all = false

    var body: some View {
        ForEach(Array((all ? items : Array(items.prefix(first))).enumerated()), id: \.offset) { _, item in row(item) }
        if items.count > first {
            Hairline().padding(.leading, 16)
            Button(all ? String(localized: "Show fewer") : String(localized: "Show all \(items.count)", locale: .app)) {
                withAnimation(.snappy(duration: 0.3)) { all.toggle() }
            }
            .font(.subheadline.weight(.semibold))
            .frame(maxWidth: .infinity, minHeight: 44)
        }
    }
}

/// The menu at the end of a row or a certificate, under the dots.
private struct DepositMenu<Items: View>: View {
    var name: String
    @ViewBuilder var items: Items

    var body: some View {
        Menu { items } label: {
            Image(systemName: "ellipsis").font(.body.weight(.semibold)).foregroundStyle(Color.secondary)
                .frame(width: 36, height: 36).contentShape(Rectangle())
        }
        .accessibilityLabel(Text("Actions for \(name)"))
    }
}

// MARK: Certificates

private struct CertificatesStart: View {
    @Environment(BudgetStore.self) private var store
    var report: JSON
    var act: ((DepositAsk) -> Void)?
    /// New certificates can be opened: the account isn't closed.
    var opens: Bool

    var body: some View {
        let currency = store.currency
        let active = Deposits.active(report)
        let issues = Deposits.issues(report, currency: currency)
        // A certificate asks on its own card; what isn't about one asks above them all.
        let apart = issues.filter { $0.brief == nil }
        let onBudget = report["allocation"][0].flag("onBudget")
        let free = onBudget ? active.reduce(0) { $0 + Deposits.unlinked($1) } : 0
        let next = Deposits.nextMaturity(report)
        let place = onBudget ? String(localized: "On budget") : String(localized: "Off budget"), loose = money(free, currency)
        if !active.isEmpty {
            VStack(alignment: .leading, spacing: 16) {
                DepositFigures(figures: [
                    DepositFigure(label: Deposits.locked, value: money(report["totals"].long("principal"), currency),
                                  note: free > 0 && active.count > 1 ? "\(place) · \(String(localized: "\(loose) not in a category"))" : place),
                ], large: true)
                // A lone certificate's card says the rest itself.
                if active.count > 1 {
                    DepositFigures(figures: [
                        DepositFigure(label: String(localized: "Next Maturity"), value: next.map { Money.date($0.text("maturity")) } ?? "—", note: next.map { Deposits.days($0.long("daysLeft")) }),
                        DepositFigure(label: String(localized: "Expected Profit"), value: DepositCard.expected(active, currency)),
                    ])
                }
            }
            .padding(16)
            .holdingsCard()
        }
        if !apart.isEmpty {
            DepositSection(title: String(localized: "Needs a look")) {
                ForEach(apart) { issue in
                    Hairline().padding(.leading, 16)
                    DepositIssueView(issue: issue, act: act).padding(.horizontal, 16).padding(.vertical, 12)
                }
            }
        }
        if active.isEmpty {
            DepositPrompt(symbol: "building.columns", title: String(localized: "No certificates open"),
                          detail: String(localized: "Add each deposit your bank is holding to see when it matures and what it earns.")) {
                if opens, let act {
                    Button { act(DepositAsk(command: .certificate, mode: "open")) } label: { Label("Open certificate", systemImage: "plus").frame(maxWidth: .infinity) }
                        .buttonStyle(.borderedProminent)
                }
            }
            .padding(16)
            .holdingsCard()
        } else {
            HStack(alignment: .firstTextBaseline) {
                Text("Certificates").font(.title3.weight(.semibold)).accessibilityAddTraits(.isHeader)
                Spacer(minLength: 8)
                if opens, let act {
                    Button { act(DepositAsk(command: .certificate, mode: "open")) } label: { Label("Open certificate", systemImage: "plus") }
                        .font(.subheadline.weight(.semibold))
                }
            }
            .padding(.horizontal, 4).padding(.top, 8)
            ForEach(active, id: \.idText) { certificate in
                CertificateCard(certificate: certificate, issue: issues.first { $0.id == certificate.idText && $0.brief != nil }, act: act)
            }
        }
    }
}

/// One certificate: its reference, rate and money, how far through its term it is, what happens at
/// the end, and what it backs. Everything that can be done to it is on the card or under its dots.
private struct CertificateCard: View {
    @Environment(BudgetStore.self) private var store
    var certificate: JSON
    /// What it needs an answer to.
    var issue: DepositIssue?
    var act: ((DepositAsk) -> Void)?

    private func ask(_ mode: String, category: String = "") {
        act?(DepositAsk(command: .certificate, mode: mode, id: certificate.text("id"), category: category))
    }

    private func name(_ account: String) -> String { store.budget?.row("accounts", id: account)?.text("name") ?? "" }

    var body: some View {
        let c = certificate, currency = store.currency
        let next = c["next"]
        let due = next.flag("due")
        let soon = next.flag("soon") && next.flag("maturity")
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .top, spacing: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(amounts: c.text("name")).font(.subheadline.weight(.semibold)).lineLimit(2)
                    Text(amounts: money(c.long("outstanding"), currency)).figure(20, weight: .bold).lineLimit(1).minimumScaleFactor(0.7)
                }
                .accessibilityElement(children: .combine)
                Spacer(minLength: 8)
                if let rate = Deposits.certificateRate(c) {
                    Text(rate).font(.footnote.weight(.semibold)).monospacedDigit()
                        .padding(.horizontal, 9).padding(.vertical, 4)
                        .background(Color.insetBackground, in: Capsule())
                        .padding(.top, act == nil ? 0 : 6)
                }
                if act != nil { menu.padding(.trailing, -8) }
            }
            VStack(spacing: 6) {
                DepositBar(share: Double(c.long("progress")) / 100, color: due ? .urWarning : .urAccent)
                HStack(alignment: .firstTextBaseline) {
                    Text(Money.date(c.text("start"))).foregroundStyle(Color.secondary)
                    Spacer(minLength: 8)
                    Text(Deposits.standing(c))
                        .fontWeight(due || soon ? .semibold : .regular).foregroundStyle(due || soon ? Color.urWarning : Color.secondary)
                    Spacer(minLength: 8)
                    Text(Money.date(c.text("maturity"))).foregroundStyle(Color.secondary)
                }
                .font(.footnote).monospacedDigit().lineLimit(1).minimumScaleFactor(0.8)
            }
            .accessibilityElement(children: .combine)
            if let issue {
                DepositIssueView(issue: issue, own: true, act: act)
            } else {
                DepositFigures(figures: figures(c, next, currency))
            }
            if act != nil, c.long("interval") > 0, !due {
                Button { ask("payout") } label: { Text("Record profit").frame(maxWidth: .infinity) }.buttonStyle(.bordered)
            }
            if c.flag("onBudget") { links(c, currency) }
        }
        .padding(16)
        .holdingsCard()
    }

    /// What happens to it, and what it should pay: over its term, and next where that's sooner.
    private func figures(_ c: JSON, _ next: JSON, _ currency: String) -> [DepositFigure] {
        var figures = [Deposits.outcome(c, account: name),
                       DepositFigure(label: String(localized: "Expected Profit"), value: c["estimatedProfit"].isNull ? "—" : money(c.long("estimatedProfit"), currency))]
        if next.isObject, !next.flag("maturity"), !next.flag("due") {
            let day = Money.date(next.text("date")), amount = money(next.long("profit"), currency)
            figures[1].note = String(localized: "Next payment \(day): about \(amount)")
        }
        return figures
    }

    private var menu: some View {
        DepositMenu(name: certificate.text("name")) {
            Button { ask("redeem") } label: { Label("Cash out", systemImage: "banknote") }
            Button { ask(certificate.text("plan") == "renewPrincipal" ? "renewPrincipal" : "renewAll") } label: { Label("Renew", systemImage: "arrow.clockwise") }
            Button { ask("payout") } label: { Label("Record profit", systemImage: "plus.circle") }
            Button { ask("partial") } label: { Label("Partial withdrawal", systemImage: "arrow.up.forward.circle") }
            Divider()
            Button { ask("edit") } label: { Label("Edit terms", systemImage: "pencil") }
        }
    }

    /// The categories its principal backs, as chips, and the way to link what isn't yet.
    @ViewBuilder private func links(_ c: JSON, _ currency: String) -> some View {
        let free = Deposits.unlinked(c)
        let rows = c.rows("links")
        if !rows.isEmpty || free > 0 {
            Hairline()
            ReportFlowLayout(spacing: 8, lineSpacing: 8) {
                ForEach(rows, id: \.idText) { link in
                    if act != nil {
                        Menu {
                            Button { ask("link", category: link.text("id")) } label: { Label("Edit", systemImage: "pencil") }
                            Button { ask("unlink", category: link.text("id")) } label: { Label("Unlink", systemImage: "minus.circle") }
                        } label: { chip(link, currency, opens: true) }
                        .buttonStyle(.plain)
                    } else { chip(link, currency, opens: false) }
                }
                if act != nil, free > 0 {
                    Button { ask("link") } label: {
                        Label("Link category", systemImage: "plus").font(.footnote.weight(.semibold)).padding(.horizontal, 11).padding(.vertical, 7)
                            .overlay { Capsule().strokeBorder(Color.urHairline, lineWidth: 1) }
                    }
                    .buttonStyle(.borderless)
                }
            }
            if free > 0 {
                let amount = money(free, currency)
                Text(amounts: String(localized: "\(amount) not in a category")).font(.footnote).foregroundStyle(Color.secondary)
            }
        }
    }

    private func chip(_ link: JSON, _ currency: String, opens: Bool) -> some View {
        HStack(spacing: 6) {
            Text(link.text("name")).lineLimit(1)
            Text(amounts: money(link.long("amount"), currency)).monospacedDigit().fontWeight(.semibold).lineLimit(1)
            if opens { Image(systemName: "chevron.down").font(.caption2.weight(.bold)).foregroundStyle(Color.secondary).accessibilityHidden(true) }
        }
        .font(.footnote)
        .foregroundStyle(Color.primary)
        .padding(.horizontal, 11)
        .padding(.vertical, 7)
        .background(Color.insetBackground, in: Capsule())
    }
}

private struct CertificatesEnd: View {
    @Environment(BudgetStore.self) private var store
    var report: JSON

    var body: some View {
        let currency = store.currency
        // Each certificate's card says when it ends: what's worth a list is what's paid before then.
        let ahead = report.rows("upcoming").filter { !$0.flag("due") }
        let upcoming = ahead.contains { !$0.flag("maturity") } ? ahead : []
        let past = report.rows("certificates").filter { !$0["closed"].isNull }.sorted { $0.text("closed") > $1.text("closed") }
        let totals = report["totals"]
        let flows: [(String, Int64)] = [
            (String(localized: "New certificates"), totals.long("placed")), (String(localized: "Principal Returned"), totals.long("returned")),
            (String(localized: "Profit paid out"), totals.long("distributed")), (String(localized: "Profit kept in"), totals.long("retained")),
            (String(localized: "Fees"), -totals.long("fees")),
        ].filter { $0.1 != 0 }
        if !upcoming.isEmpty {
            DepositSection(title: String(localized: "Coming Up")) {
                DepositRows(items: upcoming) { row in
                    let cash = row.long("cash")
                    DepositRow(title: Money.date(row.text("date")), detail: "\(row.text("name")) · \(Self.kind(row))",
                               amount: money(row.flag("maturity") && cash == 0 ? row.long("principal") : cash, currency), color: cash != 0 ? .urPositive : .secondary)
                }
            }
        }
        if !flows.isEmpty || totals.long("gain") != 0 {
            let gain = totals.long("gain")
            DepositSection(title: String(localized: "Last 12 months")) {
                ForEach(flows, id: \.0) { flow in DepositRow(title: flow.0, amount: money(flow.1, currency)) }
                DepositRow(title: String(localized: "Net Earnings"), amount: Investments.signed(gain, currency),
                           color: gain < 0 ? .urNegative : gain > 0 ? .urPositive : .primary, strong: true)
            }
        }
        if !past.isEmpty {
            DepositSection(title: String(localized: "Past Certificates")) {
                DepositRows(items: past) { row in
                    let earned = row.long("earned")
                    DepositRow(title: row.text("name"),
                               detail: "\(money(row.long("principal"), currency)) · \(Money.date(row.text("start"))) – \(Money.date(row.text("closed")))",
                               amount: Investments.signed(earned, currency), color: earned < 0 ? .urNegative : earned > 0 ? .urPositive : .primary)
                }
            }
        }
    }

    /// What a payment ahead is.
    static func kind(_ row: JSON) -> String {
        !row.flag("maturity") ? String(localized: "Profit")
            : row.text("plan") == "review" ? String(localized: "Decide at maturity")
            : row.long("renewing") != 0 ? String(localized: "Renews") : String(localized: "Matures")
    }
}

// MARK: Savings

private struct SavingsStart: View {
    @Environment(BudgetStore.self) private var store
    var report: JSON
    var act: ((DepositAsk) -> Void)?

    private func ask(_ mode: String, _ id: String = "") { act?(DepositAsk(command: .savings, mode: mode, id: id)) }

    var body: some View {
        let currency = store.currency
        let account = report["accounts"][0]
        VStack(alignment: .leading, spacing: 16) {
            if account.rows("terms").isEmpty {
                DepositPrompt(symbol: "percent", title: String(localized: "How much does this account earn?"),
                              detail: String(localized: "Add its interest rate to see the next payment and what to expect over a year.")) { EmptyView() }
                if act != nil {
                    Button { ask("configure") } label: { Label("Add interest rate", systemImage: "plus").frame(maxWidth: .infinity) }.buttonStyle(.borderedProminent)
                    Button { ask("credit") } label: { Text("Record interest").frame(maxWidth: .infinity) }.buttonStyle(.bordered)
                }
            } else {
                DepositFigures(figures: Deposits.earning(report, currency) { store.budget?.row("accounts", id: $0)?.text("name") ?? "" }, large: true)
                DepositFigures(figures: figures(account, currency))
                if act != nil {
                    let record = Button { ask("credit") } label: { Label("Record interest", systemImage: "plus").lineLimit(1).frame(maxWidth: .infinity) }.buttonStyle(.borderedProminent)
                    let settings = Button { ask("configure") } label: { Text("Interest settings").lineLimit(1).frame(maxWidth: .infinity) }.buttonStyle(.bordered)
                    ViewThatFits(in: .horizontal) {
                        HStack(spacing: 8) { record; settings }
                        VStack(spacing: 8) { record; settings }
                    }
                }
            }
        }
        .padding(16)
        .holdingsCard()
        goals
        if account.long("earned") > 0 {
            VStack(alignment: .leading, spacing: 12) {
                Text("Interest by Month").font(.headline).accessibilityAddTraits(.isHeader)
                ReportColumnChart(model: Self.chart(report.rows("months"), currency), height: 180)
            }
            .padding(16)
            .holdingsCard()
        }
    }

    private func figures(_ account: JSON, _ currency: String) -> [DepositFigure] {
        let yield = account["yieldPercent"].isNull ? nil : Deposits.yield(account["yieldPercent"])
        return [
            DepositFigure(label: String(localized: "Earned in 12 Months"), value: money(account.long("earned"), currency), note: yield.map { String(localized: "\($0) yield") }),
            DepositFigure(label: String(localized: "Next 12 months"), value: money(report["combined"].long("projectedInterest"), currency),
                          note: report.flag("incomplete") ? String(localized: "Forecast incomplete") : String(localized: "Estimate")),
        ]
    }

    @ViewBuilder private var goals: some View {
        let goals = report.rows("goals")
        if goals.isEmpty {
            if act != nil {
                DepositPrompt(symbol: "target", title: String(localized: "What are you saving for?"), detail: String(localized: "Link a category to follow its progress here.")) {
                    Button { ask("goal") } label: { Label("Link goal", systemImage: "plus").frame(maxWidth: .infinity) }.buttonStyle(.bordered)
                }
                .padding(16)
                .holdingsCard()
            }
        } else {
            DepositSection(title: String(localized: "Savings Goals")) {
                if act != nil {
                    Button { ask("goal") } label: { Label("Link goal", systemImage: "plus") }.font(.subheadline.weight(.semibold))
                }
            } content: {
                ForEach(goals, id: \.categoryId) { goal in
                    Hairline().padding(.leading, 16)
                    SavingsGoalRow(goal: goal, act: act).padding(.horizontal, 16).padding(.vertical, 12)
                }
            }
        }
    }

    static func chart(_ months: [JSON], _ currency: String) -> ReportColumnModel {
        ReportMath.columnModel(
            label: String(localized: "Interest by Month"), keys: months.map { $0.text("month") },
            series: [ReportColumnSeries(key: "interest", label: Deposits.interest, color: 0, values: months.map { Double($0.long("interest")) })],
            format: { money(ReportMath.jround($0), currency) }, axis: { ReportMath.compactMoney($0) }, unit: HoldingsPage.axisUnit(currency))
    }
}

/// A category being saved for: what it has, how close that is to its target.
struct SavingsGoalRow: View {
    @Environment(BudgetStore.self) private var store
    var goal: JSON
    var act: ((DepositAsk) -> Void)? = nil

    var body: some View {
        let currency = store.currency
        let targeted = !goal["target"].isNull
        let reached = targeted && goal.long("remaining") == 0
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Text(goal.text("category")).lineLimit(2)
                Spacer(minLength: 8)
                Text(amounts: money(goal.long("available"), currency)).monospacedDigit().fontWeight(.semibold).lineLimit(1).layoutPriority(1)
                if let act {
                    DepositMenu(name: goal.text("category")) {
                        Button { act(DepositAsk(command: .savings, mode: "goal", id: goal.text("categoryId"))) } label: { Label("Edit", systemImage: "pencil") }
                        Button { act(DepositAsk(command: .savings, mode: "unlinkGoal", id: goal.text("categoryId"))) } label: { Label("Unlink", systemImage: "minus.circle") }
                    }
                    .padding(.trailing, -8).padding(.vertical, -8)
                }
            }
            if targeted {
                let target = money(goal.long("target"), currency), left = money(goal.long("remaining"), currency)
                // How full it is would give a hidden amount away.
                if !AmountPrivacy.shared.hidden { DepositBar(share: Double(goal.long("progress")) / 100, color: reached ? .urPositive : .urAccent) }
                Text(amounts: reached ? String(localized: "Reached: \(target)") : String(localized: "\(left) to go of \(target)"))
                    .font(.footnote).foregroundStyle(Color.secondary)
            }
        }
    }
}

private struct SavingsEnd: View {
    @Environment(BudgetStore.self) private var store
    var report: JSON
    var act: ((DepositAsk) -> Void)?

    var body: some View {
        let currency = store.currency
        let account = report["accounts"][0]
        let history = account.rows("history")
        let rates = Array(account.rows("terms").reversed())
        if !history.isEmpty {
            DepositSection(title: String(localized: "Interest Received")) {
                DepositRows(items: history) { credit in
                    let day = Money.date(credit.text("date"))
                    let into = credit.text("destination") == account.text("accountId") ? "" : store.budget?.row("accounts", id: credit.text("destination"))?.text("name") ?? ""
                    DepositRow(title: day, detail: into.isEmpty ? nil : String(localized: "Into \(into)"), amount: Investments.signed(credit.long("amount"), currency), color: .urPositive) {
                        if let act {
                            DepositMenu(name: day) {
                                Button { act(DepositAsk(command: .savings, mode: "unlinkCredit", id: credit.text("id"))) } label: { Label("Unlink", systemImage: "minus.circle") }
                            }
                            .padding(.trailing, -8).padding(.vertical, -6)
                        }
                    }
                }
            }
        }
        if !rates.isEmpty {
            DepositSection(title: String(localized: "Rates")) {
                DepositRows(items: rates, first: 3) { terms in
                    let rate = Deposits.savingsRate(terms.long("ratePpm")), day = Money.date(terms.text("id"))
                    DepositRow(title: rate, detail: String(localized: "deposit.fromDate", defaultValue: "From \(day)", comment: "Date a savings interest rate takes effect.")) {
                        if let act {
                            DepositMenu(name: rate) {
                                Button { act(DepositAsk(command: .savings, mode: "configure", id: terms.text("id"))) } label: { Label("Edit", systemImage: "pencil") }
                                Button(role: .destructive) { act(DepositAsk(command: .savings, mode: "removeRate", id: terms.text("id"))) } label: { Label("Remove", systemImage: "trash") }
                            }
                            .padding(.trailing, -8).padding(.vertical, -6)
                        }
                    }
                }
            }
        }
    }
}

extension JSON {
    var categoryId: String { text("categoryId") }
}
