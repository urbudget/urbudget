import SwiftUI

private enum ReimburseRoute: Hashable { case account, payee }

/// Recording money that came back for something paid (friends' shares of a dinner, a work trip
/// paid back): all of it or part, as a new deposit or out of money in already recorded (a bank
/// file's deposit). The engine puts it in the categories the spending came from, so the spending
/// there nets out (crates/urbudget-core/src/reimburse.rs). It works on the saved budget, and reads
/// the expense's details again whenever the budget changes.
struct ReimburseSheet: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let expenseId: String
    let onDeleted: (String) -> Void

    init(expenseId: String, onDeleted: @escaping (String) -> Void = { _ in }) {
        self.expenseId = expenseId
        self.onDeleted = onDeleted
    }

    /// The engine's `reimbursement`: what has come back, what's left, and money in that could be it.
    @State private var details: JSON?
    @State private var loadError: String?
    /// The first read has taken a moment: only then is there a spinner.
    @State private var slowLoad = false
    @State private var started = false
    // Made once, so a retry records one deposit, not two.
    @State private var depositId = UUID().uuidString.lowercased()
    @State private var partial = false
    @State private var pad = PadState(nil)
    @State private var keypad = false
    /// Out of a deposit already recorded, rather than a new one.
    @State private var existing = false
    @State private var account = ""
    @State private var date = Dates.today
    @State private var from = ""
    /// The budget's payees, for From, most used first.
    @State private var payees: [PayeeInfo] = []
    @State private var memo = ""
    @State private var candidate = ""
    @State private var error: String?
    @State private var saving = false
    @State private var confirming: JSON?
    /// Money back that fits the deposit only with less detail, as the engine's preview shows it
    /// for the person to confirm (brief 03b, reimburse.rs).
    @State private var reduced: JSON?
    @State private var route: [ReimburseRoute] = []
    @State private var edits = FormEdits()
    /// The desktop's "New transactions start cleared" (Settings), as the transaction editor has it.
    @AppStorage("newCleared") private var newCleared = false

    private var expense: JSON? { store.budget?.row("transactions", id: expenseId) }
    private var remaining: Int64 { details?.long("remaining") ?? 0 }
    private var amount: Int64 { partial ? pad.cents ?? 0 : remaining }
    private var candidates: [JSON] { details?.rows("candidates") ?? [] }
    private var chosen: JSON? { existing ? candidates.first { $0.text("transactionId") == candidate } : nil }
    /// What's recorded: the amount, or what the chosen deposit has free when that's less.
    private var recorded: Int64 { chosen.map { min(amount, $0.long("free")) } ?? amount }
    /// Where a new deposit can go: the open budget accounts (the engine's `purchaseEligible`).
    private func takesDeposit(_ account: JSON) -> Bool { AccountsKeep.shared.latest(store)?.account(account.text("id"))?.purchaseEligible == true }
    private var accounts: [JSON] { (store.budget?.rows("accounts") ?? []).filter(takesDeposit) }
    private var valid: Bool {
        guard details != nil, !(partial && pad.cents == nil), amount > 0, amount <= remaining else { return false }
        // Money that came back has come: a later date would wait in Scheduled, out of sight.
        return existing ? chosen != nil : accounts.contains { $0.text("id") == account } && Dates.day(date) != nil && date <= Dates.today
    }

    private func accountName(_ id: String) -> String { store.budget?.row("accounts", id: id)?.text("name") ?? "" }

    var body: some View {
        NavigationStack(path: $route) {
            form
                .navigationDestination(for: ReimburseRoute.self) { destination in
                    switch destination {
                    case .account:
                        AccountPicker(selected: account, include: takesDeposit) { id in
                            account = id
                            route = []
                        }
                    case .payee:
                        // Who paid it back, picked or added as on the transaction form; one of your
                        // own accounts would make it a transfer, which pays nothing back.
                        PayeePicker(payees: payees, account: account, payee: from, transfer: "", onPayee: { name in
                            from = name
                            route = []
                        }, onTransfer: { _ in }, offersTransfers: false)
                    }
                }
        }
        .sheetDetents([.large])
        .asksBeforeDiscarding(edits, saving: saving)
        // The amount is on the keypad, which only the draft and what shows the amount read
        // (`PadReader`): a key leaves the rest of the form as it's drawn.
        .retainingEditorDraft("reimburse", values: ["expenseId": .string(expenseId), "partial": .bool(partial),
                                                    "existing": .bool(existing), "account": .string(account), "date": .string(date),
                                                    "from": .string(from), "memo": .string(memo), "candidate": .string(candidate)],
                              amount: "amountExpression", on: pad, edits: edits, ready: started)
        .task(id: store.version) { await load() }
        .task(id: store.version) { await AccountsKeep.shared.load(store) }
        .task(id: store.version) {
            if let found = try? await PayeeList.load(store), !Task.isCancelled { payees = found }
        }
        .whenSlow(details == nil && loadError == nil, $slowLoad)
    }

    private func load() async {
        do {
            let value = try await store.query("reimbursement", ["expenseId": .string(expenseId)])
            // A newer budget's read has started meanwhile: its answer stands, not this one.
            guard !Task.isCancelled else { return }
            take(value)
            loadError = nil
        } catch {
            guard !Task.isCancelled else { return }
            details = nil
            loadError = error.localizedDescription
        }
    }

    /// The details read, keeping what's been chosen while it still stands.
    private func take(_ value: JSON) {
        details = value
        let ids = value.rows("candidates").map { $0.text("transactionId") }
        if !started {
            started = true
            account = value.text("accountId")
            from = expense?.text("payee") ?? ""
            // A deposit for exactly what's left is most likely it.
            if let first = value.rows("candidates").first, first.flag("exact") { candidate = first.text("transactionId") }
            // Debug builds open it on a part, or on money already in (`-open reimbursePartial`,
            // `-open reimburseExisting`), for screenshots.
            switch LaunchRoute.open {
            case "reimbursePartial":
                partial = true
                pad.set(value.long("remaining") / 4)
            case "reimburseExisting":
                existing = !ids.isEmpty
                if candidate.isEmpty { candidate = ids.first ?? "" }
            default: break
            }
            if LaunchRoute.open?.hasPrefix("reimburse") == true { LaunchRoute.open = nil }
        }
        if !candidate.isEmpty && !ids.contains(candidate) { candidate = "" }
        if ids.isEmpty { existing = false }
        if !accounts.contains(where: { $0.text("id") == account }) { account = value.text("accountId") }
    }

    private var form: some View {
        let currency = store.currency
        return CompactForm {
            expenseCard(currency)
            if let details {
                if !details.rows("reimbursements").isEmpty { soFar(details, currency) }
                if details.long("remaining") <= 0 {
                    Notice(text: String(localized: "Reimbursed in full"), tone: "positive", icon: "checkmark.circle.fill")
                        .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
                } else {
                    amountSections(currency)
                    destination
                    moneyIn(currency)
                }
            } else if let loadError {
                FormErrorView(message: loadError)
            } else if slowLoad {
                Section { ProgressRow() }
            }
            if let reduced, remaining > 0 { reducedSection(reduced, currency) }
            if let error { FormErrorView(message: error) }
        }
        // A consent belongs to the request it was given for: any change to it asks again.
        .onChange(of: "\(existing)|\(candidate)|\(account)|\(date)|\(recorded)") { _, _ in reduced = nil }
        .navigationTitle("Reimburse")
        .inlineTitle()
        .toolbar {
            if details != nil && remaining <= 0 {
                ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() }.fontWeight(.semibold) }
            } else {
                ToolbarItem(placement: .cancellationAction) { CancelButton(edits: edits, saving: saving) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    // Whether a part can be recorded follows the keypad.
                    PadReader {
                        SaveButton(title: reduced == nil ? String(localized: "Record") : String(localized: "Confirm and record"), saving: saving, action: record)
                            .disabled(!valid)
                    }
                }
            }
        }
        .lockedWhileSaving(saving)
        .confirmationDialog("Delete transaction?", isPresented: Binding(get: { confirming != nil }, set: { if !$0 { confirming = nil } }),
                            titleVisibility: .visible, presenting: confirming) { back in
            Button("Delete transaction", role: .destructive) { reverse(back.reimbursedBy, delete: true) }
            if back.text("reversal") == "choose" {
                Button("Unlink") { reverse(back.reimbursedBy, delete: false) }
            }
            Button("Cancel", role: .cancel) {}
        } message: { back in
            Text(amounts: [back.text("payee"), accountName(back.text("accountId")), Money.date(back.text("date")),
                  money(back.long("amount"), currency)].filter { !$0.isEmpty }.joined(separator: " · "))
        }
        .safeAreaInset(edge: .bottom) {
            if keypad {
                AmountKeypad(pad: pad) { keypad = false }
                    .transition(.move(edge: .bottom))
            }
        }
        .animation(.snappy(duration: 0.25), value: keypad)
        // The keypad steps aside for the keyboard and for the account list.
        .onChange(of: route) { _, route in if !route.isEmpty { keypad = false } }
    }

    // MARK: The expense and what has come back

    /// The spending being paid back, as its row in the register reads.
    @ViewBuilder private func expenseCard(_ currency: String) -> some View {
        if let expense {
            let payee = expense.text("payee")
            Section {
                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 8) {
                        Text(payee.isEmpty ? String(localized: "No payee") : payee).font(.body.weight(.semibold)).lineLimit(1)
                        Spacer(minLength: 8)
                        Text(amounts: money(expense.long("amount"), currency)).figure(17, weight: .semibold).lineLimit(1).layoutPriority(1)
                    }
                    HStack(spacing: 6) {
                        TagChip(text: categoryLabel(expense))
                        Text([Money.date(expense.text("date")), accountName(expense.text("accountId"))].filter { !$0.isEmpty }.joined(separator: " · "))
                            .font(.subheadline).foregroundStyle(Color.secondary).lineLimit(1)
                    }
                }
                .padding(.vertical, 2)
                .accessibilityElement(children: .combine)
            }
        }
    }

    /// Its category's name, Unassigned, or Split when it was spent from several.
    private func categoryLabel(_ expense: JSON) -> String {
        let categories = Reimbursements.categories(expense)
        guard categories.count == 1 else { return String(localized: "category.split", defaultValue: "Split", comment: "In place of a category: the transaction is split.") }
        return categoryName(categories[0])
    }

    private func categoryName(_ id: String?) -> String {
        guard let id else { return String(localized: "Unassigned") }
        return store.budget?.row("categories", id: id)?.text("name") ?? String(localized: "Category")
    }

    private func soFar(_ details: JSON, _ currency: String) -> some View {
        let spent = details.long("spent"), reimbursed = details.long("reimbursed")
        return Section {
            VStack(alignment: .leading, spacing: 8) {
                Capsule().fill(Color.primary.opacity(0.08))
                    .frame(height: 6)
                    .overlay(alignment: .leading) {
                        GeometryReader { proxy in
                            Capsule().fill(Color.urPositive)
                                .frame(width: proxy.size.width * (spent > 0 ? min(1, CGFloat(reimbursed) / CGFloat(spent)) : 0))
                        }
                    }
                Text(amounts: String(localized: "\(money(reimbursed, currency)) of \(money(spent, currency)) reimbursed"))
                    .font(.subheadline).monospacedDigit().foregroundStyle(Color.secondary)
            }
            .padding(.vertical, 4)
            .accessibilityElement(children: .combine)
            ForEach(details.rows("reimbursements"), id: \.reimbursedBy) { back in
                let account = accountName(back.text("accountId"))
                HStack(spacing: 12) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(back.text("payee").isEmpty ? account : back.text("payee")).lineLimit(1)
                        Text([Money.date(back.text("date")), account].filter { !$0.isEmpty }.joined(separator: " · "))
                            .font(.footnote).foregroundStyle(Color.secondary).lineLimit(1)
                    }
                    Spacer(minLength: 8)
                    Text(amounts: Money.plus(back.long("amount"), currency: currency))
                        .monospacedDigit().fontWeight(.semibold).foregroundStyle(Color.urPositive).lineLimit(1).layoutPriority(1)
                }
                .accessibilityElement(children: .combine)
                .swipeActions(edge: .trailing, allowsFullSwipe: false) { reverseButton(back).tint(.urNegative) }
                .contextMenu { reverseButton(back) }
            }
        } header: {
            Text("Reimbursed so far")
        }
    }

    // MARK: The form

    @ViewBuilder private func reverseButton(_ back: JSON) -> some View {
        switch back.text("reversal") {
        case "delete":
            Button(role: .destructive) { confirming = back } label: { Label("Delete", systemImage: "trash") }
        case "choose":
            Button { confirming = back } label: { Label("Undo", systemImage: "arrow.uturn.backward") }
        default:
            Button { reverse(back.reimbursedBy, delete: false) } label: { Label("Unlink", systemImage: "minus.circle") }
        }
    }

    @ViewBuilder private func amountSections(_ currency: String) -> some View {
        Section {
            // Choosing Partial opens the keypad on the amount; Full puts it away.
            Picker("How much came back?", selection: Binding(get: { partial }, set: { choice in
                partial = choice
                keypad = choice
                if choice { pad.fresh = true }
            })) {
                Text("Full").tag(false)
                Text("Partial").tag(true)
            }
            .pickerStyle(.segmented)
            .listRowBackground(Color.clear)
            .listRowInsets(EdgeInsets())
        } header: {
            Text("How much came back?")
        }
        Section {
            if partial {
                // What VoiceOver says of the amount follows the keypad, a key at a time.
                PadReader {
                    Button {
                        keypad = true
                        pad.fresh = true
                    } label: {
                        VStack(spacing: 4) {
                            PadAmount(pad: pad, currency: currency, color: .urPositive, sign: "+")
                            Text(keypad ? "Type the amount" : "Tap to change").font(.footnote).foregroundStyle(Color.secondary)
                        }
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 8)
                    }
                    .accessibilityLabel(Text("Amount, \(pad.spoken(currency)). Edit amount"))
                }
                .listRowBackground(keypad ? Color.urAccent.opacity(0.12) : Color.cardBackground)
            } else {
                Text(amounts: Money.plus(remaining, currency: currency))
                    .font(.system(size: 42, weight: .heavy)).monospacedDigit()
                    .foregroundStyle(Color.urPositive)
                    .lineLimit(1).minimumScaleFactor(0.5)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 8)
            }
        } footer: {
            if partial {
                PadReader {
                    if let typed = pad.cents, typed > remaining {
                        Text(amounts: String(localized: "That's more than the \(money(remaining, currency)) left to reimburse.")).foregroundStyle(Color.urNegative)
                    } else if let typed = pad.cents, typed > 0, typed < remaining {
                        Text(amounts: String(localized: "\(money(remaining - typed, currency)) left to reimburse after this"))
                    }
                }
            }
        }
    }

    /// A new deposit or money in already recorded, asked only when there's recorded money to choose.
    @ViewBuilder private var destination: some View {
        if !candidates.isEmpty {
            Section {
                Picker("Money in", selection: $existing) {
                    Text("New deposit").tag(false)
                    Text("Already recorded").tag(true)
                }
                .pickerStyle(.segmented)
                .listRowBackground(Color.clear)
                .listRowInsets(EdgeInsets())
            } header: {
                Text("Money in")
            }
        }
    }

    @ViewBuilder private func moneyIn(_ currency: String) -> some View {
        if existing {
            Section {
                ForEach(candidates, id: \.reimbursedBy) { candidateRow($0, currency) }
            } footer: {
                VStack(alignment: .leading, spacing: 6) {
                    if let chosen {
                        // How much of a part it covers follows the keypad.
                        PadReader {
                            if chosen.long("free") < amount {
                                Text(amounts: String(localized: "This deposit covers \(money(chosen.long("free"), currency)) of it.")).foregroundStyle(Color.urWarning)
                            }
                        }
                    }
                    help
                }
            }
        } else {
            // A deposit already in for exactly what's left is offered before a new one is typed.
            if let match = candidates.first(where: { $0.flag("exact") }) {
                Notice(text: matchText(match, currency), tone: "info", icon: "sparkles", action: String(localized: "Use it")) {
                    candidate = match.text("transactionId")
                    existing = true
                }
                .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
            }
            // The account it comes into is an ordinary row beside the date, as Pay card's is.
            Section {
                NavigationLink(value: ReimburseRoute.account) {
                    PlanningPickerRow(icon: "building.columns", label: String(localized: "Into account"),
                                      value: account.isEmpty ? nil : accountName(account),
                                      placeholder: String(localized: "Choose account"))
                }
                DayField(iso: $date, latest: Dates.today) {
                    Label("Date", systemImage: "calendar")
                }
                NavigationLink(value: ReimburseRoute.payee) {
                    PlanningPickerRow(icon: "person", label: String(localized: "from.source", defaultValue: "From"), value: from.isEmpty ? nil : from,
                                      placeholder: String(localized: "Who paid you back"))
                }
                LabeledContent {
                    TextField("Memo", text: $memo, prompt: Text("Optional")).multilineTextAlignment(.trailing)
                } label: {
                    Label("Memo", systemImage: "text.alignleft")
                }
            } header: {
                if candidates.isEmpty { Text("Money in") }
            } footer: {
                help
            }
        }
    }

    /// "120.00 from ACME on 22 Oct 2026 matches."
    private func matchText(_ match: JSON, _ currency: String) -> String {
        let free = money(match.long("free"), currency), on = Money.date(match.text("date")), payee = match.text("payee")
        return payee.isEmpty ? String(localized: "\(free) on \(on) matches.") : String(localized: "\(free) from \(payee) on \(on) matches.")
    }

    /// Money in already recorded, as a choice: its payee and date, what of it is free, and the deposit.
    private func candidateRow(_ deposit: JSON, _ currency: String) -> some View {
        let id = deposit.text("transactionId")
        let free = deposit.long("free")
        var detail = [Money.date(deposit.text("date")), accountName(deposit.text("accountId"))].filter { !$0.isEmpty }
        if free != deposit.long("amount") { detail.append(String(localized: "\(money(free, currency)) left")) }
        return Button {
            candidate = id
            keypad = false
        } label: {
            HStack(spacing: 12) {
                Image(systemName: candidate == id ? "checkmark.circle.fill" : "circle")
                    .font(.title3)
                    .foregroundStyle(candidate == id ? Color.urAccent : .secondary)
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        Text(deposit.text("payee").isEmpty ? String(localized: "No payee") : deposit.text("payee")).foregroundStyle(Color.primary).lineLimit(1)
                        if deposit.flag("exact") { TagChip(text: String(localized: "Match"), positive: true) }
                    }
                    Text(amounts: detail.joined(separator: " · ")).font(.footnote).foregroundStyle(Color.secondary).lineLimit(1)
                }
                Spacer(minLength: 8)
                Text(amounts: Money.plus(deposit.long("amount"), currency: currency))
                    .monospacedDigit().fontWeight(.semibold).foregroundStyle(Color.urPositive).lineLimit(1).layoutPriority(1)
            }
        }
        .accessibilityAddTraits(candidate == id ? .isSelected : [])
    }

    /// Where the money goes: back into the category it was spent from, so the spending nets out.
    private var help: Text {
        let categories = expense.map(Reimbursements.categories) ?? []
        if categories.count == 1 {
            return Text("Recorded as money back into \(categoryName(categories[0])), so the spending there nets out.")
        }
        return Text("Recorded as money back into the categories it was spent from, so the spending there nets out.")
    }

    /// The shares the engine would write with less detail, for the person to confirm.
    private func reducedSection(_ preview: JSON, _ currency: String) -> some View {
        Section {
            ForEach(Array(preview.rows("allocations").enumerated()), id: \.offset) { _, share in
                HStack {
                    Text(categoryName(share.text("categoryId")))
                    Spacer()
                    AmountText(share.long("amount"), currency).monospacedDigit()
                }
            }
        } header: {
            Text("Less detail")
        } footer: {
            Text("This deposit can only take 100 lines, so each category's share goes on one line without its subcategories.")
        }
    }

    // MARK: Changes

    private func record() {
        guard valid, !saving else { return }
        let value = recorded
        var params: JSON = ["expenseId": .string(expenseId), "amount": .int(value)]
        if existing {
            params["existingId"] = .string(candidate)
        } else {
            params["deposit"] = ["id": .string(depositId), "accountId": .string(account), "date": .string(date),
                                 "payee": .string(from.trimmingCharacters(in: .whitespacesAndNewlines)),
                                 "memo": .string(memo.trimmingCharacters(in: .whitespacesAndNewlines)),
                                 // A new transaction's status, as the transaction editor gives one.
                                 "status": .string(date <= Dates.today && newCleared ? "cleared" : "uncleared")]
        }
        let payee = expense?.text("payee") ?? ""
        let currency = store.currency
        let asking = params
        if let reduced { params["confirmedPreviewKey"] = .string(reduced.text("previewKey")) }
        keypad = false
        saving = true
        error = nil
        Task { @MainActor in
            defer { saving = false }
            do {
                try await store.committing("reimburse", params)
                let back = money(value, currency)
                store.showToast(payee.isEmpty ? String(localized: "Recorded \(back) back.") : String(localized: "Recorded \(back) back for \(payee)."), undo: true)
                dismiss()
                // The same deposit id stays when it fails, so a retry records one deposit, not two.
            } catch {
                // The engine's coded refusals, read before any formatting: nothing was written.
                // Read afresh what would be, and ask again; never retried by itself.
                let code = error.serviceCode
                guard code == EngineCodes.reduced || code == EngineCodes.stale else {
                    self.error = error.localizedDescription
                    return
                }
                reduced = nil
                do {
                    let fresh = try await store.query("reimbursementPreview", asking)
                    if fresh.flag("reducedDetail") { reduced = fresh }
                    if code == EngineCodes.stale {
                        self.error = String(localized: "The expense or the deposit changed since you checked. Check what will be recorded and confirm again.")
                    }
                } catch {
                    self.error = error.localizedDescription
                }
            }
        }
    }

    private func reverse(_ transaction: String, delete: Bool) {
        attempt($error, saving: $saving) {
            try await store.committing("unreimburse", ["transactionId": .string(transaction), "expenseId": .string(expenseId),
                                                       "deleteTransaction": .bool(delete)])
            if delete { onDeleted(transaction) }
            store.showToast(delete ? String(localized: "Deleted the transaction.") : String(localized: "Unlinked the reimbursement."), undo: true)
        }
    }
}

/// The engine's coded refusals that sheets answer themselves (edit_review.rs, reimburse.rs).
enum EngineCodes {
    static let reduced = "CONFIRM_REDUCED_DETAIL"
    static let stale = "STALE_PREVIEW"
}

private extension JSON {
    /// A reimbursement's or a candidate's transaction, for lists keyed by it.
    var reimbursedBy: String { text("transactionId") }
}
