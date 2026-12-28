import SwiftUI

private enum ScheduleRoute: Hashable { case payee, category, account, splitCategory(Int) }

/// One split line of a scheduled transaction: its share of the total, without a sign. `original`
/// is the saved line it came from, with all it carries, or empty for a new line.
struct ScheduleSplitDraft: Identifiable {
    let id = UUID()
    var original: JSON = [:]
    var category = ""
    var amount = ""
    var memo = ""
    var transfer = ""
    var payee = ""
    /// The line's subcategory, chosen with its category (its saved line's own until changed).
    var subcategory: String?
}

/// What the schedule editor shows as it opens: a new schedule's starting values, or the fields of
/// the schedule being edited.
struct ScheduleOpening {
    var id = UUID().uuidString.lowercased()
    var account = ""
    var payee = ""
    var transfer = ""
    var nextDate: String
    var frequency = "monthly"
    var paused = false
    var memo = ""
    var flag = ""
    /// The amount for the keypad, without its sign; a new schedule has none yet.
    var amount: Int64?
    var direction = "out"
    var category = ""
    /// The category and where it came from: a new schedule's suggestion follows its payee.
    var choice = PayeeChoices.Choice()
    var splitMode = false
    var splits: [ScheduleSplitDraft] = []
    /// The date it repeats from, as the form works it out (`ScheduleForm.anchorDate`).
    var anchorDate: String

    /// `found`: a new schedule for a payment that repeats, on what the register says of it.
    init(schedule: JSON?, found: RepeatingPayment? = nil, budget: JSON, today: String = Dates.today) {
        nextDate = Dates.addDays(today, 1)
        anchorDate = nextDate
        if schedule == nil, let found {
            account = found.account
            payee = found.payee
            amount = found.amount
            if ScheduleFrequency.all.contains(where: { $0.id == found.frequency }) { frequency = found.frequency }
            if Dates.day(found.next) != nil { nextDate = found.next }
            anchorDate = nextDate == found.next ? found.anchor : nextDate
            category = found.category
            // Its own category, so the payee's usual one doesn't take its place.
            if !category.isEmpty { choice = PayeeChoices.picked(category, subcategory: found.subcategory) }
            return
        }
        guard let schedule else {
            // A new schedule starts on the first account in the budget, else the first there is.
            let accounts = budget.rows("accounts").filter { !$0.flag("archived") }
            account = (accounts.first { $0.text("kind") != "tracking" } ?? accounts.first)?.text("id") ?? ""
            return
        }
        let t = schedule["transaction"]
        id = schedule.text("id")
        account = t.text("accountId")
        payee = t.text("payee")
        transfer = t.text("transferAccountId")
        if !schedule.text("nextDate").isEmpty { nextDate = schedule.text("nextDate") }
        if nextDate == schedule.text("nextDate") { anchorDate = schedule.text("anchorDate", nextDate) }
        let saved = schedule.text("frequency")
        frequency = ScheduleFrequency.all.contains { $0.id == saved } ? saved : "never"
        paused = schedule.flag("paused")
        memo = t.text("memo")
        flag = t.text("flag")
        amount = Int64(t.long("amount").magnitude)
        direction = t.long("amount") > 0 ? "in" : "out"
        let parts = t.rows("splits")
        splitMode = parts.count > 1
        // Income with no category opens on Unassigned, marked or not, as the money counts it.
        let uncategorized = Uncategorized(budget: budget)
        let unassigned = { (part: JSON) in uncategorized.unassigned(t, part) }
        if let first = parts.first { category = unassigned(first) ? Unassigned : first.text("categoryId") }
        choice = PayeeChoices.opening(isNew: false, splits: parts.count, own: category, ownChild: parts.first?.text("subcategoryId"))
        let sign: Int64 = t.long("amount") < 0 ? -1 : 1
        splits = parts.map { part in
            ScheduleSplitDraft(original: part, category: unassigned(part) ? Unassigned : part.text("categoryId"),
                               amount: Money.editable(part.long("amount") * sign), memo: part.text("memo"),
                               transfer: part.text("transferAccountId"), payee: part.text("payee"),
                               subcategory: part.text("subcategoryId").isEmpty ? nil : part.text("subcategoryId"))
        }
    }
}

/// A schedule: the transaction it enters (direction and amount on the keypad, payee or transfer,
/// category or split, account, memo, flag), its next date, how often it repeats, and pausing it.
/// One that's due when saved (dated today or earlier) is entered right away, as the desktop's
/// Register.tsx saveSchedule does; `nil` makes a new schedule, filled in when it's for a payment
/// that repeats already (`found`).
struct ScheduleEditor: View {
    @Environment(BudgetStore.self) private var store
    private let original: JSON?
    private let found: RepeatingPayment?

    init(schedule: JSON?, found: RepeatingPayment? = nil) {
        original = schedule
        self.found = found
    }

    var body: some View {
        // The form is made with what it opens on, so its first frame is already filled in. Filled
        // in as it appeared, the sheet rose empty and then changed, and a new schedule's keypad
        // slid in over the form on its way up.
        ScheduleForm(schedule: original, found: found, budget: store.budget ?? [:])
    }
}

/// The schedule editor's form. Its fields start on `ScheduleOpening`'s values and are the
/// person's from then on: a later change to the budget doesn't move them.
private struct ScheduleForm: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    private let original: JSON?
    /// The next date it opened on, and the date that one repeats from.
    private let opened: (next: String, anchor: String)

    init(schedule: JSON?, found: RepeatingPayment?, budget: JSON) {
        original = schedule
        let opening = ScheduleOpening(schedule: schedule, found: found, budget: budget)
        opened = (opening.nextDate, opening.anchorDate)
        _id = State(initialValue: opening.id)
        _account = State(initialValue: opening.account)
        _payee = State(initialValue: opening.payee)
        _transfer = State(initialValue: opening.transfer)
        _nextDate = State(initialValue: opening.nextDate)
        _frequency = State(initialValue: opening.frequency)
        _paused = State(initialValue: opening.paused)
        _memo = State(initialValue: opening.memo)
        _flag = State(initialValue: opening.flag)
        _pad = State(initialValue: PadState(opening.amount))
        // A new schedule opens on its keypad, which rises with the form; one with its amount doesn't need it.
        _keypad = State(initialValue: schedule == nil && found == nil)
        _direction = State(initialValue: opening.direction)
        _choice = State(initialValue: opening.choice)
        _committedPayee = State(initialValue: opening.payee)
        _splitMode = State(initialValue: opening.splitMode)
        _splits = State(initialValue: opening.splits)
        // Read as it opens, so the first frame has the footer's dates.
        _following = State(initialValue: ScheduleMath.following(opening.nextDate, anchor: opening.anchorDate, frequency: opening.frequency))
    }

    @State private var id: String
    @State private var account: String
    @State private var payee: String
    @State private var transfer: String
    @State private var nextDate: String
    @State private var frequency: String
    @State private var paused: Bool
    @State private var memo: String
    @State private var flag: String
    @State private var pad: PadState
    @State private var keypad: Bool
    @State private var direction: String
    /// The category ("" for none, Unassigned) and where it came from (PayeeChoices), as the
    /// transaction form keeps it.
    @State private var choice: PayeeChoices.Choice
    @State private var choices: PayeeChoices.Projection?
    /// The footer's dates after the next one (the engine's `scheduleDates`).
    @State private var following: [String]
    @State private var committedPayee: String
    @State private var splitMode: Bool
    @State private var splits: [ScheduleSplitDraft]
    @State private var error: String?
    @State private var saving = false
    @State private var confirmDelete = false
    @State private var route: [ScheduleRoute] = []
    @State private var payees: [PayeeInfo] = []
    @State private var edits = FormEdits()

    private var budget: JSON { store.budget ?? [:] }
    private var today: String { Dates.today }
    private var template: JSON { original?["transaction"] ?? [:] }
    private var category: String { choice.category }

    /// Where a payee's suggestion is looked up: this account's context, money in or out.
    private func choiceKey(_ name: String, transfer: String) -> String {
        PayeeChoices.key(PayeeChoices.context(AccountsKeep.shared.latest(store), account: account, transfer: transfer), direction == "in" ? "inflow" : "outflow", name)
    }
    /// A transfer between two budget accounts (or two tracking ones) moves money without a category.
    private var needsCategory: Bool {
        transfer.isEmpty || (budget.row("accounts", id: account)?.text("kind") == "tracking") != (budget.row("accounts", id: transfer)?.text("kind") == "tracking")
    }
    private var accounts: [JSON] {
        budget.rows("accounts").filter { !$0.flag("archived") || $0.text("id") == template.text("accountId") || $0.text("id") == template.text("transferAccountId") }
    }
    private var due: Bool { !paused && nextDate <= today }

    private func accountName(_ id: String) -> String? { budget.row("accounts", id: id)?.text("name") }

    // Subcategories (Request 35): offered where the line can carry one, shown as the category's path while the child holds.
    private func carries(_ lineTransfer: String = "") -> Bool {
        let peer = lineTransfer.isEmpty ? transfer : lineTransfer
        return store.subcategories.carries(account: account, transfer: peer.isEmpty ? nil : peer)
    }
    private func held(_ category: String, _ child: String?, _ lineTransfer: String = "") -> Subcategory? {
        guard let child, let s = store.subcategories.get(child), s.categoryId == category, carries(lineTransfer) else { return nil }
        return s
    }
    private func lineLabel(_ category: String, _ child: String?, _ lineTransfer: String = "") -> String? {
        held(category, child, lineTransfer).map(store.subcategories.pathText) ?? planningCategoryName(store.budget, category)
    }

    /// The payee row's value: the payee, or the transfer it makes.
    private var payeeValue: String? {
        guard !transfer.isEmpty else { return payee.isEmpty ? nil : payee }
        if let name = accountName(transfer) {
            return direction == "out" ? String(localized: "Transfer to \(name)") : String(localized: "Transfer from \(name)")
        }
        return direction == "out" ? String(localized: "Transfer to account") : String(localized: "Transfer from account")
    }

    var body: some View {
        let currency = store.currency
        NavigationStack(path: $route) {
            CompactForm {
                Section {
                    Picker("Direction", selection: $direction) {
                        Text("Outflow").tag("out")
                        Text("Inflow").tag("in")
                    }
                    .pickerStyle(.segmented)
                    .listRowBackground(Color.clear)
                    .listRowInsets(EdgeInsets())
                }
                Section {
                    Button {
                        keypad = true
                        pad.fresh = true
                    } label: {
                        VStack(spacing: 4) {
                            PadAmount(pad: pad, currency: currency, color: direction == "in" ? .urPositive : .primary, sign: direction == "in" ? "+" : "−")
                            Text(keypad ? "Type the amount" : "Tap to change").font(.footnote).foregroundStyle(Color.secondary)
                        }
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 8)
                    }
                    .listRowBackground(keypad ? Color.urAccent.opacity(0.12) : Color.cardBackground)
                    .accessibilityLabel(Text("Amount, \(pad.spoken(currency)). Edit amount"))
                }
                if accounts.isEmpty {
                    Notice(text: String(localized: "Create an account in Accounts before scheduling a transaction."), tone: "info")
                }
                Section {
                    NavigationLink(value: ScheduleRoute.payee) {
                        PlanningPickerRow(icon: "storefront", label: String(localized: "Payee"), value: payeeValue,
                                          placeholder: String(localized: "Choose payee"))
                    }
                    if !splitMode && needsCategory {
                        NavigationLink(value: ScheduleRoute.category) {
                            PlanningPickerRow(icon: "tag", label: String(localized: "Category"), value: lineLabel(category, choice.subcategory),
                                              placeholder: String(localized: "Choose category"), attention: category.isEmpty, lines: 2)
                        }
                    }
                    NavigationLink(value: ScheduleRoute.account) {
                        PlanningPickerRow(icon: "building.columns", label: String(localized: "Account"), value: accountName(account),
                                          placeholder: String(localized: "Choose account"))
                    }
                }
                if splitMode && needsCategory { splitSection(currency) }
                scheduleSection
                Section {
                    TextField("Memo", text: $memo, axis: .vertical).lineLimit(1...4)
                    Picker(selection: $flag) {
                        Text("No flag").tag("")
                        ForEach(flagChoices(budget), id: \.id) { choice in
                            Label { Text(choice.name) } icon: { Image(systemName: "flag.fill").foregroundStyle(Color.flag(choice.id)) }.tag(choice.id)
                        }
                    } label: {
                        Label { Text("Flag") } icon: {
                            Image(systemName: flag.isEmpty ? "flag" : "flag.fill").foregroundStyle(flag.isEmpty ? Color.secondary : Color.flag(flag))
                        }
                    }
                    if !splitMode && needsCategory {
                        Button { startSplit() } label: { Label("Split between categories", systemImage: "arrow.triangle.branch") }
                    }
                }
                if let error { FormErrorView(message: error) }
                if original != nil {
                    Section {
                        Button("Delete schedule", role: .destructive) { confirmDelete = true }.frame(maxWidth: .infinity)
                    }
                }
            }
            .navigationTitle(original == nil ? "New schedule" : "Edit schedule")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { CancelButton(edits: edits, saving: saving) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    SlowSpinner(busy: saving) {
                        Button(due ? "Save & enter" : "Save", action: save).fontWeight(.semibold).disabled(accounts.isEmpty)
                    }
                }
            }
            .navigationDestination(for: ScheduleRoute.self) { destination($0) }
            .safeAreaInset(edge: .bottom) {
                if keypad {
                    AmountKeypad(pad: pad) {
                        keypad = false
                        if original == nil && payee.isEmpty && transfer.isEmpty { route = [.payee] }
                    }
                }
            }
            .confirmationDialog("Delete this schedule?", isPresented: $confirmDelete, titleVisibility: .visible) {
                Button("Delete", role: .destructive, action: delete)
            } message: {
                Text("It won't be entered again. Transactions it already entered stay. You can undo this.")
            }
        }
        .asksBeforeDiscarding(edits, saving: saving)
        .retainingEditorDraft("schedule", values: draft)
        .notingEdits(edits, typed)
        .task(id: store.version) {
            if let found = try? await PayeeList.load(store), !Task.isCancelled { payees = found }
        }
        // Whether the account's money is in the budget, which picks the suggestions' context.
        .task(id: store.version) { await AccountsKeep.shared.load(store) }
        // A new schedule's category comes from the engine's suggestions, as a new transaction's does.
        .task(id: store.version) {
            choices = nil
            guard original == nil, let found = await PayeeChoices.fetch(store) else { return }
            choices = found
            if let pending = choice.pending { choice = PayeeChoices.answered(choice, pending, found) }
        }
        .onChange(of: choiceKey(committedPayee, transfer: transfer)) { _, key in choice = PayeeChoices.reevaluated(choice, key, choices) }
        // The footer's dates, read again off the main thread as the date or the frequency changes;
        // it keeps the last ones until the new ones are in.
        .task(id: [nextDate, anchorDate, frequency]) {
            let (next, anchor, often) = (nextDate, anchorDate, frequency)
            let dates = await Task.detached(priority: .userInitiated) { ScheduleMath.following(next, anchor: anchor, frequency: often) }.value
            if !Task.isCancelled { following = dates }
        }
    }

    private var draft: JSON {
        ["account": .string(account), "payee": .string(payee), "transfer": .string(transfer), "nextDate": .string(nextDate),
         "frequency": .string(frequency), "paused": .bool(paused), "memo": .string(memo), "flag": .string(flag),
         "amountExpression": .string(pad.text), "direction": .string(direction), "category": .string(category),
         "categoryChoice": choiceDraft, "splitMode": .bool(splitMode), "splits": .array(splits.map { part in
            var line: JSON = ["category": .string(part.category), "amount": .string(part.amount), "memo": .string(part.memo), "transfer": .string(part.transfer), "payee": .string(part.payee)]
            if !part.original.text("id").isEmpty { line["line"] = .string(part.original.text("id")) }
            if let child = part.subcategory { line["subcategory"] = .string(child) }
            return line
        })]
    }

    /// What the person has put in it: where its category came from follows by itself.
    private var typed: JSON {
        var typed = draft
        typed.remove("categoryChoice")
        typed["subcategory"] = .string(choice.subcategory ?? "")
        return typed
    }

    /// Where the category came from, with the payee it was looked up for.
    private var choiceDraft: JSON {
        var d = choice.draft
        d["payee"] = .string(committedPayee)
        return d
    }

    private var scheduleSection: some View {
        Section {
            DayField(iso: $nextDate) {
                Label { Text(due ? "Next date · Due" : "Next date") } icon: { Image(systemName: "calendar") }
            }
            Picker(selection: $frequency) {
                ForEach(ScheduleFrequency.all, id: \.id) { Text($0.label).tag($0.id) }
            } label: {
                Label("Repeat", systemImage: "repeat")
            }
            Toggle(isOn: $paused) { Label("Paused", systemImage: "pause.circle") }
        } header: {
            Text("Schedule")
        } footer: {
            VStack(alignment: .leading, spacing: 4) {
                if paused {
                    Text("A paused schedule isn't entered until you resume it.")
                } else if ScheduleFrequency.repeats(frequency) && !following.isEmpty {
                    Text("Then \(planningList(following.map(Money.date))) and on.")
                } else if !ScheduleFrequency.repeats(frequency) {
                    Text("Entered once, then it's done.")
                }
                if !paused { Text("If it's dated today or earlier, it's entered as soon as you save it.") }
            }
        }
    }

    /// The date the schedule repeats from: kept while the next date stays, else the new date (as Android saves it).
    private var anchorDate: String {
        nextDate == opened.next ? opened.anchor : nextDate
    }

    @ViewBuilder private func destination(_ route: ScheduleRoute) -> some View {
        switch route {
        case .payee:
            PayeePicker(payees: payees, account: account, payee: payee, transfer: transfer, onPayee: { name in
                let before = choice
                payee = name
                transfer = ""
                committedPayee = name
                // Its saved default, else its latest category, for an untouched category; a payee with none clears what an
                // earlier one suggested. The category's list opens next only when there was none to clear and none is on its way.
                choice = PayeeChoices.committed(choice, choiceKey(name, transfer: ""), choices)
                self.route = choice.category.isEmpty && before.category.isEmpty && choice.pending == nil && !splitMode ? [.category] : []
            }, onTransfer: { other in
                transfer = other
                self.route = []
            })
        case .category:
            CategoryPicker(title: String(localized: "Category"), selected: category, includeUnassigned: true,
                           includeUncategorized: true, includePayment: false, onSplit: { self.route = []; startSplit() },
                           children: ChildOffer(selected: choice.subcategory, eligible: carries()) { parent, child in
                choice = PayeeChoices.picked(parent, subcategory: child)
                self.route = []
            }) { picked in
                choice = PayeeChoices.picked(picked)
                self.route = []
            }
        case .account:
            AccountPicker(selected: account) { picked in
                account = picked
                if transfer == picked { transfer = "" }
                self.route = []
            }
        case .splitCategory(let index):
            CategoryPicker(title: String(localized: "Split category"), selected: splits.indices.contains(index) ? splits[index].category : "",
                           includeUnassigned: true, includeUncategorized: true, includePayment: false,
                           children: splits.indices.contains(index) ? ChildOffer(selected: splits[index].subcategory, eligible: carries(splits[index].transfer)) { parent, child in
                if splits.indices.contains(index) { splits[index].category = parent; splits[index].subcategory = child }
                self.route = []
            } : nil) { picked in
                if splits.indices.contains(index) { splits[index].category = picked; splits[index].subcategory = nil }
                self.route = []
            }
        }
    }

    private func startSplit() {
        splitMode = true
        if splits.count < 2 {
            // The one line it has stays the first, with what is stored on it; the second starts empty.
            var first = splits.first ?? ScheduleSplitDraft()
            first.category = category
            first.subcategory = choice.subcategory
            first.amount = Money.editable(pad.cents ?? 0)
            splits = [first, ScheduleSplitDraft(amount: Money.editable(0))]
        }
        choice = PayeeChoices.Choice(provenance: "split")
    }

    private func splitSection(_ currency: String) -> some View {
        let total = pad.cents ?? 0
        let assigned = splits.reduce(Int64(0)) { $0 + ((try? Money.parse($1.amount)) ?? 0) }
        let left = total - assigned
        return Section {
            ForEach($splits) { $part in
                let index = splits.firstIndex { $0.id == part.id } ?? 0
                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        Button { route.append(.splitCategory(index)) } label: {
                            HStack {
                                Text(splitTitle(part))
                                    .fontWeight(.semibold)
                                    .multilineTextAlignment(.leading)
                                    .foregroundStyle(part.category.isEmpty && part.transfer.isEmpty ? Color.urWarning : .primary)
                                Image(systemName: "chevron.forward").font(.caption.weight(.bold)).foregroundStyle(Color.urTertiary)
                            }
                        }
                        .buttonStyle(.borderless)
                        .disabled(!part.transfer.isEmpty)
                        Spacer()
                        Button { splits.removeAll { $0.id == part.id } } label: { Image(systemName: "xmark.circle.fill").foregroundStyle(Color.urTertiary) }
                            .buttonStyle(.borderless)
                            .accessibilityLabel("Remove split line \(index + 1)")
                    }
                    HStack {
                        AmountField(title: String(localized: "Amount"), text: $part.amount, labeled: false).frame(maxWidth: 130)
                        TextField("Memo", text: $part.memo)
                    }
                    .textFieldStyle(.filled)
                    if left != 0 && ((try? Money.parse(part.amount)) ?? 0) == 0 {
                        Button(amounts: String(localized: "Use the \(money(Int64(left.magnitude), currency)) left")) { part.amount = Money.editable(left) }
                            .font(.subheadline).buttonStyle(.borderless)
                    }
                }
                .padding(.vertical, 4)
            }
            Button { splits.append(ScheduleSplitDraft(amount: Money.editable(0))) } label: { Label("Add line", systemImage: "plus") }
            if splits.count <= 1 {
                Button("Undo split") {
                    // The line left is the one kept, even when the first was taken away.
                    splitMode = false
                    choice = PayeeChoices.collapsed(isNew: original == nil, splits.first?.category ?? "", subcategory: splits.first?.subcategory)
                }
            }
        } header: {
            HStack {
                Text("Split").textCase(nil).font(.headline).foregroundStyle(Color.primary)
                Spacer()
                splitStatus(left: left, total: total, currency: currency)
                    .textCase(nil)
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(left == 0 ? Color.urPositive : Color.urWarning)
            }
        } footer: {
            Text("Each line is its share of the total.")
        }
    }

    /// A split line's title: its category, or Transfer.
    private func splitTitle(_ part: ScheduleSplitDraft) -> String {
        if !part.transfer.isEmpty { return String(localized: "Transfer") }
        return lineLabel(part.category, part.subcategory, part.transfer) ?? String(localized: "Choose category")
    }

    /// How much of the total the split lines leave, or go over it by.
    private func splitStatus(left: Int64, total: Int64, currency: String) -> Text {
        let amount = money(Int64(left.magnitude), currency)
        if left == 0 { return Text("Fully split") }
        return (total < 0) == (left < 0) ? Text(amounts: String(localized: "\(amount) left to split")) : Text(amounts: String(localized: "\(amount) over the total"))
    }

    /// The schedule as edited, keeping every field of the original this editor doesn't show.
    private func record() throws -> JSON {
        guard !account.isEmpty else { throw AppError(String(localized: "Choose an account.")) }
        guard Dates.day(nextDate) != nil else { throw AppError(String(localized: "Choose a valid date.")) }
        guard let parsed = pad.cents else { throw AppError(String(localized: "Finish the sum first.")) }
        guard parsed >= 0 else { throw AppError(String(localized: "Use Outflow or Inflow to choose the direction.")) }
        guard transfer != account else { throw AppError(String(localized: "Choose a different transfer account.")) }
        let sign: Int64 = direction == "out" ? -1 : 1
        let cents = parsed * sign
        var t: JSON = original == nil ? ["id": .string("schedule:\(id)"), "status": "uncleared"] : template
        t["date"] = .string(nextDate)
        t["accountId"] = .string(account)
        t["payee"] = .string(payee.trimmingCharacters(in: .whitespaces))
        t["memo"] = .string(memo)
        t["amount"] = .int(cents)
        if !t.has("status") { t["status"] = "uncleared" }
        t["flag"] = JSON.text(orNull: flag)
        t["transferAccountId"] = JSON.text(orNull: transfer)
        t["transferStatus"] = transfer.isEmpty ? .null : "uncleared"
        // The one line is the line the form kept (the saved one, or the one a split was taken back
        // to), never another line's records.
        let kept = splits.count == 1 ? SplitIdentity.surviving(original: splits[0].original, memo: splits[0].memo) : nil
        // An untouched suggestion answers the payee as it is now.
        let final = PayeeChoices.saving(choice, choiceKey(payee, transfer: transfer), choices)
        var parts: [JSON]
        if !needsCategory {
            var part = SplitIdentity.kept(kept, category: "")
            part["categoryId"] = .null
            part["unassigned"] = false
            part["amount"] = .int(cents)
            parts = [part]
        } else if splitMode {
            guard splits.count >= 2 else { throw AppError(String(localized: "Add at least two split lines.")) }
            parts = try splits.map { draft in
                var part = SplitIdentity.kept(draft.original, category: draft.category)
                part["categoryId"] = draft.category.isEmpty || draft.category == Unassigned ? .null : .string(draft.category)
                part["unassigned"] = .bool(draft.category == Unassigned)
                part["amount"] = .int(try Money.parse(draft.amount) * sign)
                part["memo"] = .string(draft.memo)
                part["payee"] = JSON.text(orNull: draft.payee)
                part["transferAccountId"] = JSON.text(orNull: draft.transfer)
                part["transferStatus"] = draft.transfer.isEmpty ? .null : "uncleared"
                return SplitIdentity.withChild(part, draft.category.isEmpty || draft.category == Unassigned ? nil : draft.subcategory)
            }
            guard parts.reduce(Int64(0), { $0 + $1.long("amount") }) == cents else { throw AppError(String(localized: "The split amounts must equal the transaction total.")) }
        } else {
            var part = SplitIdentity.kept(kept, category: final.category)
            part["categoryId"] = final.category.isEmpty || final.category == Unassigned ? .null : .string(final.category)
            part["unassigned"] = .bool(final.category == Unassigned)
            part["amount"] = .int(cents)
            parts = [SplitIdentity.withChild(part, final.category.isEmpty || final.category == Unassigned ? nil : final.subcategory)]
        }
        // Each line keeps the child chosen with its category only where it holds (its saved line's own as it was
        // stays); a payee's suggested child only while it's active.
        let savedLines: [JSON?] = needsCategory && splitMode ? splits.map { $0.original } : [kept]
        let index = store.subcategories
        for i in parts.indices {
            let saved = savedLines.indices.contains(i) ? savedLines[i] : nil
            parts[i] = SplitIdentity.withChild(parts[i], index.childToSave(transaction: t, line: parts[i], saved: saved,
                                                                            activeOnly: !splitMode && final.provenance == "suggested"))
        }
        t["splits"] = .array(parts)
        var schedule = original ?? [:]
        schedule["id"] = .string(id)
        schedule["transaction"] = t
        schedule["nextDate"] = .string(nextDate)
        schedule["anchorDate"] = .string(anchorDate)
        schedule["frequency"] = .string(frequency)
        schedule["paused"] = .bool(paused)
        return schedule
    }

    private func save() {
        let schedule: JSON
        do {
            schedule = try record()
        } catch {
            self.error = error.localizedDescription
            return
        }
        let enter = due
        let today = today
        let isNew = original == nil
        let guarded = original.map { (collection: "schedules", record: $0) }
        let id = id
        let entered = enteredMessage(schedule["transaction"])
        let scheduled = scheduledMessage(frequency, from: Money.date(nextDate))
        saving = true
        error = nil
        Task {
            defer { saving = false }
            do {
                // A due schedule is entered with the save, as one change: every occurrence of it up
                // to today, each on its own date. Only this one: others that are due wait for
                // their own entering.
                let entering: [(String, JSON)] = enter ? [("applySchedules", ["through": .string(today), "only": .string(id)])] : []
                try await store.committing([("workflow", ["action": ScheduleActions.save(schedule)])] + entering, original: guarded)
                if enter {
                    store.showToast(entered, undo: true)
                } else if isNew {
                    store.showToast(scheduled, undo: true)
                }
                dismiss()
            } catch {
                self.error = error.localizedDescription
            }
        }
    }

    private func delete() {
        guard let original else { return }
        let guarded = (collection: "schedules", record: original)
        let id = id
        saving = true
        Task {
            defer { saving = false }
            do {
                try await store.committingWorkflow(ScheduleActions.delete(id: id), original: guarded)
                store.showToast(String(localized: "Deleted the schedule."), undo: true)
                dismiss()
            } catch {
                self.error = error.localizedDescription
            }
        }
    }

    /// "Entered Rent. It repeats monthly.", once a due schedule is saved and entered.
    private func enteredMessage(_ t: JSON) -> String {
        let entered: String
        if !t.text("payee").isEmpty {
            entered = String(localized: "Entered \(t.text("payee")).")
        } else if let other = accountName(t.text("transferAccountId")) {
            entered = String(localized: "Entered the transfer to \(other).")
        } else {
            entered = String(localized: "Entered the transfer to another account.")
        }
        return Self.repeats(frequency).map { entered + " " + $0 } ?? entered
    }

    /// "It repeats monthly.", in a sentence of its own for each frequency.
    private static func repeats(_ frequency: String) -> String? {
        switch frequency {
        case "daily": return String(localized: "It repeats daily.")
        case "weekly": return String(localized: "It repeats weekly.")
        case "everyOtherWeek": return String(localized: "It repeats every other week.")
        case "every4Weeks": return String(localized: "It repeats every 4 weeks.")
        case "twiceAMonth": return String(localized: "It repeats twice a month.")
        case "monthly": return String(localized: "It repeats monthly.")
        case "everyOtherMonth": return String(localized: "It repeats every other month.")
        case "every3Months": return String(localized: "It repeats every 3 months.")
        case "every4Months": return String(localized: "It repeats every 4 months.")
        case "twiceAYear": return String(localized: "It repeats twice a year.")
        case "yearly": return String(localized: "It repeats yearly.")
        case "everyOtherYear": return String(localized: "It repeats every other year.")
        default: return nil
        }
    }

    /// "Scheduled monthly from 21/10/2026.", or a one-time schedule's date, once a new schedule is saved.
    private func scheduledMessage(_ frequency: String, from date: String) -> String {
        switch frequency {
        case "daily": return String(localized: "Scheduled daily from \(date).")
        case "weekly": return String(localized: "Scheduled weekly from \(date).")
        case "everyOtherWeek": return String(localized: "Scheduled every other week from \(date).")
        case "every4Weeks": return String(localized: "Scheduled every 4 weeks from \(date).")
        case "twiceAMonth": return String(localized: "Scheduled twice a month from \(date).")
        case "monthly": return String(localized: "Scheduled monthly from \(date).")
        case "everyOtherMonth": return String(localized: "Scheduled every other month from \(date).")
        case "every3Months": return String(localized: "Scheduled every 3 months from \(date).")
        case "every4Months": return String(localized: "Scheduled every 4 months from \(date).")
        case "twiceAYear": return String(localized: "Scheduled twice a year from \(date).")
        case "yearly": return String(localized: "Scheduled yearly from \(date).")
        case "everyOtherYear": return String(localized: "Scheduled every other year from \(date).")
        default: return String(localized: "Scheduled for \(date). It's entered on that day.")
        }
    }
}
