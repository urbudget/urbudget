import SwiftUI

extension JSON {
    var isSavingsAccount: Bool {
        let chosen = text("accountType")
        let type = chosen.isEmpty ? self["source"].text("type") : chosen
        return text("kind") == "cash" && flag("onBudget", true) && type == "savings"
    }

    /// An account with a page of its own for what it earns: certificates of deposit, or savings.
    var keepsDeposits: Bool { text("accountType") == "termDeposit" || isSavingsAccount }
}

/// The words and small sums the savings and certificate screens share. The facts are the engine's
/// (urbudget-core `deposits/` and `savings/`): cents, ISO dates, basis points and millionths.
enum Deposits {
    /// These say more than one thing in other languages (a locked screen, a loan's interest).
    static var locked: String { String(localized: "deposit.locked", defaultValue: "Locked", comment: "Money in a certificate of deposit, until it matures.") }
    static var interest: String { String(localized: "deposit.interest", defaultValue: "Interest", comment: "What a savings account earns.") }
    static var rate: String { String(localized: "deposit.rate", defaultValue: "Rate", comment: "A savings account's yearly interest rate.") }
    static var savings: String { String(localized: "deposit.savings", defaultValue: "Savings", comment: "Aggregate savings accounts in reports and filters.") }

    /// A certificate's yearly rate, to the four decimals a bank may quote; nil with none.
    static func certificateRate(_ certificate: JSON) -> String? {
        let ppm = certificate.long("ratePpm")
        return ppm > 0 ? savingsRate(ppm) : nil
    }
    /// 42000 is "4.20%", 41375 is "4.1375%".
    static func savingsRate(_ ppm: Int64) -> String { rate(Double(ppm) / 10_000, most: 4) }
    static func yield(_ value: JSON) -> String {
        switch value {
        case .int(let percent): return rate(Double(percent), most: 2)
        case .double(let percent): return rate(percent, most: 2)
        default: return "—"
        }
    }

    /// Two decimals, and up to `most` where the rate has them, in the budget's number format.
    private static func rate(_ value: Double, most: Int) -> String {
        var text = String(format: "%.\(most)f", locale: Locale(identifier: "en_US_POSIX"), value)
        while text.hasSuffix("0"), let point = text.firstIndex(of: "."), text.distance(from: point, to: text.endIndex) > 3 { text.removeLast() }
        return AppLanguage.leftToRight(text.replacingOccurrences(of: ".", with: Money.decimalMark()) + "%")
    }

    /// How far a day ahead is: "3 days left", "Today".
    static func days(_ days: Int64) -> String {
        days > 0 ? String(localized: "\(Int(days)) days left", locale: .app) : String(localized: "Today")
    }

    /// Where a certificate stands: matured, a payment that's due, or how far its last day is.
    static func standing(_ certificate: JSON) -> String {
        let next = certificate["next"]
        if next.flag("due") { return next.flag("maturity") ? String(localized: "Matured") : String(localized: "Payment due") }
        return days(certificate.long("daysLeft"))
    }

    /// "Matures 3 Feb 2027"; the day alone once it has come, which its standing says.
    static func ends(_ certificate: JSON) -> String {
        let day = Money.date(certificate.text("maturity")), next = certificate["next"]
        return next.flag("due") && next.flag("maturity") ? day : "\(String(localized: "Matures")) \(day)"
    }

    /// What happens to a certificate when it matures, and where its money goes then.
    static func outcome(_ certificate: JSON, account: (String) -> String) -> DepositFigure {
        let label = String(localized: "When it matures")
        switch certificate.text("plan") {
        case "redeem":
            let into = account(certificate.text("destination"))
            return DepositFigure(label: label, value: String(localized: "Cash out"), note: into.isEmpty ? nil : String(localized: "Into \(into)"))
        case "renewPrincipal": return DepositFigure(label: label, value: String(localized: "Renew"), note: String(localized: "Profit paid out"))
        case "renewAll": return DepositFigure(label: label, value: String(localized: "Renew"), note: String(localized: "With the profit"))
        default: return DepositFigure(label: label, value: String(localized: "Decide then"))
        }
    }

    /// How often interest is paid, by the months between payments.
    static func frequency(_ months: Int64) -> String {
        switch months {
        case 3: return String(localized: "Every 3 months")
        case 6: return String(localized: "Twice a year")
        case 12: return String(localized: "Yearly")
        default: return String(localized: "Monthly")
        }
    }

    /// A recorded step in a certificate's life.
    static func step(_ mode: String) -> String {
        switch mode {
        case "open", "existing": return String(localized: "Opened")
        case "payout": return String(localized: "Profit paid")
        case "partial": return String(localized: "Partial withdrawal")
        case "redeem": return String(localized: "Cashed out")
        default: return String(localized: "Renewed")
        }
    }

    /// The words on a button that records a step.
    static func action(_ mode: String) -> String {
        switch mode {
        case "redeem": return String(localized: "Cash out")
        case "payout": return String(localized: "Record profit")
        case "open": return String(localized: "Open certificate")
        default: return String(localized: "Renew")
        }
    }

    /// Principal not linked to a category yet, on a certificate that backs the budget.
    static func unlinked(_ certificate: JSON) -> Int64 {
        certificate.long("outstanding") - certificate.rows("links").reduce(0) { $0 + $1.long("amount") }
    }

    static func active(_ report: JSON) -> [JSON] { report.rows("certificates").filter { $0["closed"].isNull } }

    /// The open certificate that matures soonest, of those whose day hasn't passed.
    static func nextMaturity(_ report: JSON) -> JSON? {
        active(report).filter { $0.long("daysLeft") >= 0 }.min { $0.text("maturity") < $1.text("maturity") }
    }

    /// What needs an answer: a payment whose day has come, a bank entry that looks like a
    /// certificate's, and money in the account that isn't in one. A due certificate whose bank
    /// entry is already in is asked about once, by the entry.
    static func issues(_ report: JSON, currency: String) -> [DepositIssue] {
        let matches = report.rows("matches")
        let answered = Set(matches.flatMap { $0.rows("actions").map { $0.text("id") } })
        var issues: [DepositIssue] = active(report).filter { $0["next"].flag("due") && !answered.contains($0.text("id")) }.map { certificate in
            let next = certificate["next"], name = certificate.text("name")
            let text: String, brief: String
            if next.flag("maturity") {
                brief = String(localized: "What did the bank do with the money?")
                let day = Money.date(certificate.text("maturity")), amount = money(certificate.long("outstanding"), currency)
                text = String(localized: "\(name) matured on \(day). Record what the bank did with the \(amount).")
            } else {
                let day = Money.date(next.text("date")), amount = money(next.long("profit"), currency)
                text = String(localized: "\(name) was due to pay about \(amount) on \(day).")
                brief = String(localized: "About \(amount) was due on \(day).")
            }
            return DepositIssue(id: certificate.text("id"), text: text, brief: brief, answers: next["actions"].array.map {
                DepositIssue.Answer(label: action($0.string), ask: DepositAsk(command: .certificate, mode: $0.string, id: certificate.text("id")))
            })
        }
        issues += matches.map { match in
            let actions = match.rows("actions"), day = Money.date(match.text("date"))
            let text: String
            if actions.first?.text("id").isEmpty == false {
                let amount = money(match.long("amount"), currency), payee = match.text("payee")
                text = String(localized: "\(amount) from \(payee) came in on \(day).")
            } else {
                let amount = money(-match.long("amount"), currency)
                text = String(localized: "\(amount) moved here on \(day) isn't in a certificate yet.")
            }
            return DepositIssue(id: match.text("transactionId"), text: text, answers: actions.map {
                DepositIssue.Answer(label: [action($0.text("mode")), $0.text("reference")].filter { !$0.isEmpty }.joined(separator: " "),
                                    ask: DepositAsk(command: .certificate, mode: $0.text("mode"), id: $0.text("id"), match: match.text("transactionId")))
            })
        }
        let difference = report["totals"].long("difference")
        if difference != 0 {
            let amount = money(abs(difference), currency)
            let closed = report["allocation"][0].flag("archived")
            issues.append(DepositIssue(
                id: "difference",
                text: difference > 0 ? String(localized: "\(amount) in this account isn't in a certificate yet.")
                    : String(localized: "The certificates come to \(amount) more than this account holds."),
                answers: difference > 0 && !closed
                    ? [DepositIssue.Answer(label: String(localized: "Add one already in this balance"), ask: DepositAsk(command: .certificate, mode: "existing"))] : []))
        }
        return issues
    }

    /// What a savings account earns now, and when it's next paid. Only interest paid to another
    /// account says where it goes.
    static func earning(_ report: JSON, _ currency: String, account: (String) -> String) -> [DepositFigure] {
        let current = report["accounts"][0]["current"], next = report.rows("estimates").first
        let destination = current.text("destination"), into = destination == report["accounts"][0].text("accountId") ? "" : account(destination)
        return [
            DepositFigure(label: rate, value: current.isObject ? savingsRate(current.long("ratePpm")) : "—",
                          note: current.isObject ? [frequency(current.long("frequency")), into.isEmpty ? "" : String(localized: "Into \(into)")].filter { !$0.isEmpty }.joined(separator: " · ") : nil),
            DepositFigure(label: String(localized: "Next Interest"), value: next.map { money($0.long("amount"), currency) } ?? "—", note: next.map { Money.date($0.text("date")) }),
        ]
    }

    /// An amount or a rate as the budget writes it; the engine's are plain decimals ("1234.56").
    static func shown(_ field: JSON, _ value: String) -> String {
        let kind = field.text("kind")
        guard kind == "money" || kind == "percent" else { return value }
        let format = Money.format
        if kind == "money", CurrencyText.wholeCurrencies.contains(format.currency), value.hasSuffix(".00") {
            return String(value.dropLast(3))
        }
        return value.replacingOccurrences(of: ".", with: format.decimal)
    }

    /// Back to a plain decimal. What can't be read as an amount goes as it was typed, for the
    /// engine to say so.
    static func plain(_ text: String) -> String {
        (try? Money.parse(text)).map(Investments.decimal) ?? text
    }

    /// What a form comes to with the figures typed so far (its `total`): what's paid out, or the
    /// size of the new certificate.
    static func total(_ form: JSON, _ values: [String: String], currency: String) -> DepositFigure? {
        let total = form["total"]
        guard total.isObject else { return nil }
        func typed(_ list: String) -> Int64 { total[list].array.reduce(0) { $0 + ((try? Money.parse(values[$1.string] ?? "")) ?? 0) } }
        return DepositFigure(label: total.text("label"), value: money(total.long("base") + typed("add") - typed("less"), currency))
    }

    /// An account's own report: the twelve months through this one, and what's ahead.
    @MainActor static func account(_ store: BudgetStore, _ account: JSON) async throws -> JSON {
        let read = try await store.query(account.isSavingsAccount ? "savingsReport" : "termDepositReport", [
            "accountId": .string(account.text("id")), "today": .string(Dates.today),
            "from": .string(Dates.addMonths(Dates.currentMonth, -11)), "to": .string(Dates.currentMonth),
        ])
        guard read.isObject else { throw CancellationError() }
        return read
    }

    /// The name an account's report is kept under: its card and its page show the same one.
    static let page = "deposits.account"
}

/// Something on a certificate account that needs an answer, with the steps that answer it.
struct DepositIssue: Identifiable, Equatable {
    struct Answer: Identifiable, Equatable {
        var label: String
        var ask: DepositAsk
        var id: String { label }
    }
    var id: String
    var text: String
    /// The same on the certificate's own card, which already says which one it is; nil for what
    /// isn't about a certificate.
    var brief: String? = nil
    var answers: [Answer]
}

/// An issue as it stands on a card: what's going on, and under it the buttons that settle it.
struct DepositIssueView: View {
    var issue: DepositIssue
    /// On the certificate's own card.
    var own = false
    /// Nil where the budget can't be changed.
    var act: ((DepositAsk) -> Void)?

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Image(systemName: "exclamationmark.circle.fill").foregroundStyle(Color.urWarning).font(.subheadline.weight(.semibold)).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 10) {
                Text(amounts: own ? issue.brief ?? issue.text : issue.text).font(.subheadline).fixedSize(horizontal: false, vertical: true)
                if let act, !issue.answers.isEmpty {
                    ReportFlowLayout(spacing: 8, lineSpacing: 8) {
                        ForEach(issue.answers) { answer in
                            if answer == issue.answers.first {
                                Button(answer.label) { act(answer.ask) }.buttonStyle(.borderedProminent)
                            } else {
                                Button(answer.label) { act(answer.ask) }.buttonStyle(.bordered)
                            }
                        }
                    }
                    .font(.subheadline.weight(.semibold))
                    .buttonBorderShape(.capsule)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

/// A figure with a line of detail under it, two to a row on the cards.
struct DepositFigure: Identifiable, Equatable {
    var label: String
    var value: String
    var note: String? = nil
    var noteColor: Color = .secondary
    var id: String { label }
}

struct DepositFigures: View {
    var figures: [DepositFigure]
    /// The figures a page opens with.
    var large = false
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let one = [GridItem(.flexible(), alignment: .topLeading)]
        LazyVGrid(columns: typeSize.isAccessibilitySize || figures.count == 1 ? one : [GridItem(.flexible(), spacing: 14, alignment: .topLeading)] + one,
                  alignment: .leading, spacing: 14) {
            ForEach(figures) { figure in
                VStack(alignment: .leading, spacing: 2) {
                    Text(figure.label).font(.footnote).foregroundStyle(Color.secondary).lineLimit(2)
                    Text(amounts: figure.value).figure(large ? 26 : 17, weight: large ? .heavy : .semibold).lineLimit(1).minimumScaleFactor(0.7).contentTransition(.numericText())
                    if let note = figure.note { Text(amounts: note).font(.footnote).foregroundStyle(figure.noteColor).lineLimit(2) }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .accessibilityElement(children: .combine)
            }
        }
    }
}

/// What a card says while the account has nothing to show yet, and the step that starts it.
struct DepositPrompt<Actions: View>: View {
    var symbol: String
    var title: String
    var detail: String
    @ViewBuilder var actions: Actions

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .top, spacing: 12) {
                Image(systemName: symbol).foregroundStyle(Color.urAccent).font(.body.weight(.semibold)).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.subheadline.weight(.semibold))
                    Text(detail).font(.footnote).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
            actions
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// How far along something is: a certificate through its term, a goal towards its target.
struct DepositBar: View {
    var share: Double
    var color: Color = .urAccent
    @State private var grown = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        GeometryReader { geometry in
            let drawn = grown || reduceMotion ? min(1, max(0, share)) : 0
            ZStack(alignment: .leading) {
                Capsule().fill(Color.insetBackground)
                Capsule().fill(color).frame(width: drawn > 0 ? max(6, geometry.size.width * drawn) : 0)
            }
        }
        .frame(height: 6)
        .onAppear { withAnimation(.easeOut(duration: 0.6).delay(0.1)) { grown = true } }
        .animation(.easeOut(duration: 0.35), value: share)
        .accessibilityHidden(true)
    }
}

/// A certificate in a list: what it's called and holds, how far through its term it is, and when
/// that ends. The account's card and the report draw the same one.
struct CertificateLine: View {
    var name: String
    var detail: String?
    var amount: String
    var ends: String
    var standing: String
    var due: Bool
    /// Its last day is this week.
    var soon: Bool
    var share: Double
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        // At the largest text sizes each pair stands one over the other.
        let stacked = typeSize.isAccessibilitySize
        let pair = stacked ? AnyLayout(VStackLayout(alignment: .leading, spacing: 1)) : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: 8))
        VStack(alignment: .leading, spacing: 6) {
            pair {
                Text(amounts: name).lineLimit(stacked ? 2 : 1).frame(maxWidth: .infinity, alignment: .leading)
                Text(amounts: amount).monospacedDigit().fontWeight(.semibold).lineLimit(1).layoutPriority(1)
            }
            if let detail { Text(amounts: detail).font(.footnote).foregroundStyle(Color.secondary).padding(.top, -3) }
            DepositBar(share: share, color: due ? .urWarning : .urAccent)
            pair {
                Text(ends).foregroundStyle(Color.secondary).frame(maxWidth: .infinity, alignment: .leading)
                Text(standing).fontWeight(due || soon ? .semibold : .regular).foregroundStyle(due || soon ? Color.urWarning : Color.secondary).layoutPriority(1)
            }
            .font(.footnote).monospacedDigit().lineLimit(1).minimumScaleFactor(0.8)
        }
        .accessibilityElement(children: .combine)
    }
}

extension CertificateLine {
    /// A certificate as its own account lists it: its rate stands beside its last day.
    init(_ c: JSON, currency: String) {
        let next = c["next"], ends = Deposits.ends(c)
        self.init(name: c.text("name"), amount: money(c.long("outstanding"), currency),
                  ends: [Deposits.certificateRate(c), ends].compactMap { $0 }.joined(separator: " · "),
                  standing: Deposits.standing(c), due: next.flag("due"), soon: next.flag("soon") && next.flag("maturity"), share: Double(c.long("progress")) / 100)
    }
}

/// A savings or certificate account's card, over its transactions: the certificates it holds, or
/// what it earns and is for, and whatever needs an answer with the button that gives it. The
/// account's balance is the card above. `open` pushes the account's whole page (DepositPages.swift).
/// The list holds the page and the forms, outside its lazy rows.
struct DepositCard: View {
    @Environment(BudgetStore.self) private var store
    var account: JSON
    var desk: DepositDesk
    var open: () -> Void
    @State private var report = Loaded<JSON>()
    @State private var attempt = 0

    /// Certificates or goals on the card; the page has them all.
    private static let most = 3
    private var savings: Bool { account.isSavingsAccount }
    private var act: ((DepositAsk) -> Void)? {
        store.viewOnly || account.flag("archived") ? nil : { desk.begin($0, account: account.text("id"), store: store) }
    }
    /// The page has something to show.
    private var opens: Bool { savings || report.value?.rows("certificates").isEmpty == false }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Button(action: open) {
                HStack(spacing: 8) {
                    Text(savings ? "Interest and Goals" : "Certificates").font(.headline).foregroundStyle(Color.primary)
                    Spacer(minLength: 8)
                    if opens { Image(systemName: "chevron.forward").font(.footnote.weight(.semibold)).foregroundStyle(Color.secondary).accessibilityHidden(true) }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .allowsHitTesting(opens)
            .accessibilityAddTraits(.isHeader)
            if let problem = report.error {
                FormErrorView(message: problem)
                Button("Try again") { attempt += 1 }.buttonStyle(.bordered)
            }
            if let value = report.value {
                Group { if savings { interest(value) } else { certificates(value) } }.disabled(desk.busy || !report.current)
            } else {
                placeholder.redacted(reason: .placeholder)
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.cardBackground, in: RoundedRectangle(cornerRadius: 18, style: .continuous))
        .loadPage(Deposits.page, scope: account.text("id"), version: DayVersion(store.version), attempt: attempt, into: $report) { [account] in
            try await Deposits.account(store, account)
        }
    }

    /// The room what's coming takes, so the transactions under the card don't jump as it arrives.
    @ViewBuilder private var placeholder: some View {
        if savings {
            DepositFigures(figures: [Deposits.rate, String(localized: "Next Interest")].map { DepositFigure(label: $0, value: "00,000", note: "00/00/0000") })
            let goals = store.budget?.rows("savingsPlans").first { $0.text("id") == account.text("id") }?.rows("goals") ?? []
            ForEach(0..<min(Self.most, goals.count), id: \.self) { _ in
                Hairline()
                SavingsGoalRow(goal: ["category": "0000 0000", "available": 0, "target": 100, "remaining": 100, "progress": 0])
            }
            if act != nil { Button {} label: { Text("Record interest").frame(maxWidth: .infinity) }.buttonStyle(.bordered) }
        } else {
            let held = store.budget?.rows("termDeposits").filter { $0.text("accountId") == account.text("id") && $0["closed"].isNull }.count ?? 0
            ForEach(0..<min(Self.most, max(1, held)), id: \.self) { _ in
                CertificateLine(name: "0000 0000", amount: "00,000.00", ends: "00/00/0000", standing: "000", due: false, soon: false, share: 0)
            }
        }
    }

    @ViewBuilder private func certificates(_ report: JSON) -> some View {
        let currency = store.currency
        let active = Deposits.active(report)
        let issues = Deposits.issues(report, currency: currency)
        if active.isEmpty && issues.isEmpty {
            DepositPrompt(symbol: "building.columns", title: String(localized: "No certificates open"),
                          detail: String(localized: "Add each deposit your bank is holding to see when it matures and what it earns.")) {
                if let act {
                    Button { act(DepositAsk(command: .certificate, mode: "open")) } label: { Label("Open certificate", systemImage: "plus").frame(maxWidth: .infinity) }
                        .buttonStyle(.borderedProminent)
                }
            }
        } else {
            // One question at a time, and the certificate it's about isn't listed again under it.
            if let first = issues.first { DepositIssueView(issue: first, act: act) }
            let rest = active.filter { $0.text("id") != issues.first?.id }
            ForEach(rest.prefix(Self.most), id: \.idText) { certificate in
                if certificate.idText != rest.first?.idText || !issues.isEmpty { Hairline() }
                CertificateLine(certificate, currency: currency)
            }
            .contentShape(Rectangle())
            .onTapGesture(perform: open)
            if rest.count > Self.most || issues.count > 1 {
                Hairline()
                Button(String(localized: "Show all \(active.count)", locale: .app), action: open).font(.subheadline.weight(.semibold)).buttonStyle(.borderless)
                    .frame(maxWidth: .infinity)
            }
        }
    }

    /// What the open certificates are still due to pay, where any says so.
    static func expected(_ certificates: [JSON], _ currency: String) -> String {
        let known = certificates.filter { !$0["estimatedProfit"].isNull }
        return known.isEmpty ? "—" : money(known.reduce(0) { $0 + $1.long("estimatedProfit") }, currency)
    }

    @ViewBuilder private func interest(_ report: JSON) -> some View {
        let currency = store.currency
        let account = report["accounts"][0]
        if account.rows("terms").isEmpty {
            DepositPrompt(symbol: "percent", title: String(localized: "How much does this account earn?"),
                          detail: String(localized: "Add its interest rate to see the next payment and what to expect over a year.")) {
                if let act {
                    Button { act(DepositAsk(command: .savings, mode: "configure")) } label: { Label("Add interest rate", systemImage: "plus").frame(maxWidth: .infinity) }
                        .buttonStyle(.bordered)
                }
            }
        } else {
            DepositFigures(figures: Deposits.earning(report, currency) { store.budget?.row("accounts", id: $0)?.text("name") ?? "" })
        }
        ForEach(report.rows("goals").prefix(Self.most), id: \.categoryId) { goal in
            Hairline()
            SavingsGoalRow(goal: goal)
        }
        if let act, !account.rows("terms").isEmpty {
            Button { act(DepositAsk(command: .savings, mode: "credit")) } label: { Label("Record interest", systemImage: "plus").frame(maxWidth: .infinity) }
                .buttonStyle(.bordered)
        }
    }
}
