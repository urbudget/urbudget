import SwiftUI

private enum EditorRoute: Hashable { case payee, category, account, splitCategory(Int) }

/// One split line being edited: its share of the total, entered without a sign, as on the desktop.
private struct SplitDraft: Identifiable {
    let id = UUID()
    var original: JSON = [:]
    var category = ""
    var amount = ""
    var memo = ""
    var transfer = ""
    var payee = ""
    var transferStatus = "uncleared"
    /// The line's subcategory, chosen with its category (its saved line's own until changed).
    var subcategory: String?
}

/// How often a new transaction repeats; "never" saves it once.
private let frequencies: [(id: String, label: String)] = [
    ("never", String(localized: "Never")), ("daily", String(localized: "Daily")), ("weekly", String(localized: "Weekly")),
    ("everyOtherWeek", String(localized: "Every other week")), ("twiceAMonth", String(localized: "Twice a month")),
    ("every4Weeks", String(localized: "Every 4 weeks")), ("monthly", String(localized: "Monthly")),
    ("everyOtherMonth", String(localized: "Every other month")), ("every3Months", String(localized: "Every 3 months")),
    ("every4Months", String(localized: "Every 4 months")), ("twiceAYear", String(localized: "Twice a year")),
    ("yearly", String(localized: "Yearly")), ("everyOtherYear", String(localized: "Every other year")),
]

/// Adding or editing a transaction takes the whole screen, as YNAB's app does: Outflow or Inflow, the
/// amount large on the keypad (digits fill in as cents and it does sums), then the payee, category,
/// account and date, and the rest below.
struct TransactionEditor: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    /// Set when this form is open beside the register on a wide window, not over the screen.
    @Environment(\.editorPane) private var pane
    var request: TransactionEditorRequest
    /// The pane this form was opened in: beside the register, or over the screen while the window
    /// has no room for the pane. The form closes through it, and leaves what's typed with it for
    /// the move from one place to the other. Nil for a form that opens over the screen only.
    var host: EditorPane?

    @State private var checkpoint: EditorDraftCheckpoint?
    @State private var nextPurchaseID: String?
    private var purchaseID: String { nextPurchaseID ?? request.id.uuidString.lowercased() }
    /// The form as it opened, to know when something has been typed since.
    @State private var opening: JSON?
    @State private var edits = FormEdits()
    // Save & add another defers the review until this editor actually closes.
    @State private var addedTransaction = false
    @State private var loaded = false
    @State private var account = ""
    @State private var payee = ""
    @State private var date = Dates.today
    @State private var memo = ""
    @State private var pad = PadState(nil)
    @State private var keypad: Bool
    @FocusState private var typing: Bool
    @State private var direction = "out"
    @State private var status = "uncleared"
    @State private var transfer = ""
    @State private var peerStatus = "uncleared"
    @State private var flag = ""
    @State private var approved = true
    @State private var splitMode = false
    /// The category ("" for none, Unassigned) and where it came from (PayeeChoices): a new
    /// transaction's suggestion follows its payee until a category is chosen by hand.
    @State private var choice = PayeeChoices.Choice()
    /// The engine's suggestions for the budget on screen; nil until it answers.
    @State private var choices: PayeeChoices.Projection?
    /// The payee chosen last, which a change of direction, account or transfer looks up again.
    @State private var committedPayee = ""
    /// Each line's own saved line: a split's first line is the one there was, and one category
    /// again is the line left.
    @State private var splits: [SplitDraft] = []
    @State private var repeatEvery = "never"
    @State private var error: String?
    @State private var confirmDelete = false
    @State private var removingEstimate: LoanEstimateRequest?
    @State private var route: [EditorRoute] = []
    @State private var payees: [PayeeInfo] = []
    @State private var saving = false
    /// What Save & add another just saved, shown over the next one.
    @State private var lastSaved: String?
    @State private var addedAnother = 0
    /// Whether the cleared switch was set by hand, so a date change no longer sets it.
    @State private var statusTouched = false
    /// The desktop's "New transactions start cleared" (Settings).
    @AppStorage("newCleared") private var newCleared = false
    /// The saved transaction's money back: how much of it has come back, or what it pays back.
    @State private var moneyBack: Reimbursements.Links?
    /// The spending whose Reimburse sheet is open.
    @State private var reimbursing: String?
    /// What each field is for, from the ? or by itself the first time the guide opens the form.
    @State private var tour = GuideFormTour("transaction")
    /// The keypad was up as the tour started: it comes back when the tour ends.
    @State private var keypadAfterTour = false

    init(request: TransactionEditorRequest, in host: EditorPane? = nil) {
        self.request = request
        self.host = host
        // A new transaction opens on its keypad, which rises with the form: opened once the form
        // was up, it slid in over the form as that rose, and the list was laid out again at each
        // frame of the two. A form carrying on from another place has its amount already.
        _keypad = State(initialValue: request.transaction == nil && host?.carried(for: request.id) == nil)
    }

    private var original: JSON? { request.transaction }
    private var budget: JSON { store.budget ?? [:] }
    private var today: String { Dates.today }
    private var repeatable: Bool { original == nil }
    /// A future, uncleared transaction is a schedule entered on its day.
    private var scheduled: Bool { date > today && status == "uncleared" && (transfer.isEmpty || peerStatus == "uncleared") }
    /// A transfer between two budget accounts (or two tracking ones) moves money without a category.
    private var needsCategory: Bool {
        transfer.isEmpty || budget.row("accounts", id: account).map(AccountTypes.onBudget) != budget.row("accounts", id: transfer).map(AccountTypes.onBudget)
    }
    /// A new transaction's status: cleared when Settings says so, unless it's in the future.
    private var newStatus: String { date <= today && newCleared ? "cleared" : "uncleared" }
    private var accounts: [JSON] {
        let used = Set(original?.rows("splits").map { $0.text("transferAccountId") } ?? [])
        return budget.rows("accounts").filter {
            !$0.flag("archived") || $0.text("id") == original?.text("accountId") || $0.text("id") == original?.text("transferAccountId") || used.contains($0.text("id"))
        }
    }

    private var category: String { choice.category }

    /// Where a payee's suggestion is looked up: this account's context, money in or out.
    private func choiceKey(_ name: String, transfer: String) -> String {
        PayeeChoices.key(PayeeChoices.context(AccountsKeep.shared.latest(store), account: account, transfer: transfer), direction == "in" ? "inflow" : "outflow", name)
    }

    private func accountName(_ id: String) -> String? { budget.row("accounts", id: id)?.text("name") }
    private var accountSymbol: String {
        guard let chosen = budget.row("accounts", id: account) else { return "building.columns" }
        return AccountTypes.symbol(type: AccountsKeep.shared.latest(store)?.account(account)?.type ?? "", kind: chosen.text("kind"))
    }
    private func categoryName(_ id: String) -> String? {
        switch id {
        case "": return nil
        case Unassigned: return String(localized: "Unassigned")
        default: return budget.row("categories", id: id)?.text("name")
        }
    }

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
        held(category, child, lineTransfer).map(store.subcategories.pathText) ?? categoryName(category)
    }
    /// A saved subcategory that no longer holds here: it counts as the category's own spending and stays until cleared or replaced.
    private var staleChild: Bool {
        choice.subcategory != nil && !category.isEmpty && category != Unassigned && held(category, choice.subcategory) == nil
    }

    /// The payee row's value: the payee, or the account a transfer goes to or comes from.
    private var payeeValue: String? {
        guard !transfer.isEmpty else { return payee.isEmpty ? nil : payee }
        let name = accountName(transfer) ?? String(localized: "account")
        return direction == "out" ? String(localized: "Transfer to \(name)") : String(localized: "Transfer from \(name)")
    }

    /// A repeat choice's name; "never" reads "Once" for a transaction dated ahead.
    private func frequencyLabel(_ choice: (id: String, label: String)) -> String {
        guard choice.id == "never" else { return choice.label }
        return date > today ? String(localized: "Once") : String(localized: "Never")
    }

    /// The tour's stops as the form stands: a transfer's Cleared is either side's switch.
    private var tourStops: [String] {
        Guide.transactionStops(splitting: splitMode, needsCategory: needsCategory,
                               clearable: status != "reconciled" || !transfer.isEmpty && peerStatus != "reconciled")
    }

    /// Starts the form's tour; by itself, once the cover is up and settled.
    private func startTour(auto: Bool = false) {
        tour.start(after: .milliseconds(auto ? 700 : 350)) { tourStops }
    }

    /// The keypad steps aside while the tour runs, as for the pickers, and comes back after it.
    private func touring(_ active: Bool) {
        if active {
            if keypad { keypadAfterTour = true }
            typing = false
            keypad = false
        } else {
            if keypadAfterTour && route.isEmpty { keypad = true }
            keypadAfterTour = false
        }
    }

    /// The draft's fields but the amount, which is on the keypad and changes with every key: the
    /// form's body reads these, and only `PadReader`s read the keypad.
    private var fields: JSON {
        ["account": .string(account), "payee": .string(payee), "date": .string(date), "memo": .string(memo),
         "direction": .string(direction), "status": .string(status),
         "transfer": .string(transfer), "peerStatus": .string(peerStatus), "flag": .string(flag),
         "approved": .bool(approved), "splitMode": .bool(splitMode), "category": .string(category),
         "categoryChoice": choiceDraft,
         "repeat": .string(repeatEvery), "splits": .array(splits.map { part in
             var line: JSON = ["category": .string(part.category), "amount": .string(part.amount), "memo": .string(part.memo),
                               "transfer": .string(part.transfer), "payee": .string(part.payee), "transferStatus": .string(part.transferStatus)]
             if !part.original.text("id").isEmpty { line["line"] = .string(part.original.text("id")) }
             if let child = part.subcategory { line["subcategory"] = .string(child) }
             return line
         })]
    }

    /// Where the category came from, with the payee it was looked up for.
    private var choiceDraft: JSON {
        var d = choice.draft
        d["payee"] = .string(committedPayee)
        return d
    }

    private var rawDraft: JSON {
        var draft = fields
        draft["amountExpression"] = .string(pad.text)
        if original == nil {
            draft["draftVersion"] = .int(1)
            draft["purchaseId"] = .string(purchaseID)
            draft["cents"] = pad.cents.map(JSON.int) ?? .null
            draft["child"] = .string(choice.subcategory ?? "")
            draft["unassigned"] = .bool(category == Unassigned)
        }
        return draft
    }

    /// The draft without a category that only follows its payee: the engine's suggestion can come
    /// after the form has opened, and isn't a change of the person's.
    static func typed(_ draft: JSON) -> JSON {
        guard ["none", "suggested"].contains(draft["categoryChoice"].text("provenance", "none")) else { return draft }
        var typed = draft
        for key in ["categoryChoice", "category", "child", "unassigned"] { typed.remove(key) }
        return typed
    }

    /// The form changed, by a field or a key of the keypad: the draft checkpoint has it, the form
    /// knows whether there's something to lose, and the pane what to carry on from if it moves.
    private func drafted() {
        let value = rawDraft
        checkpoint?.save(value)
        // Save & add another starts a new form, which opens as it's first laid out.
        if opening == nil { opening = value }
        let dirty = Self.typed(value) != opening.map(Self.typed)
        edits.mark(dirty)
        // A form another row has taken the place of says nothing for that row's.
        guard let host, host.request?.id == request.id else { return }
        if host.dirty != dirty { host.dirty = dirty }
        host.carry(EditorCarry(request: request.id, draft: value, lines: splits.map(\.original), opening: opening,
                               statusTouched: statusTouched, checkpoint: checkpoint))
    }

    /// Takes up the form as it stood where it was last shown, beside the register or over the
    /// screen (`EditorCarry`): its fields as they were typed, and the one draft checkpoint.
    private func restore(_ carried: EditorCarry) {
        let draft = carried.draft
        account = draft.text("account")
        payee = draft.text("payee")
        date = draft.text("date", Dates.today)
        memo = draft.text("memo")
        let typed = PadState(nil)
        typed.text = draft.text("amountExpression")
        pad = typed
        direction = draft.text("direction", "out")
        status = draft.text("status", "uncleared")
        transfer = draft.text("transfer")
        peerStatus = draft.text("peerStatus", "uncleared")
        flag = draft.text("flag")
        approved = draft.flag("approved", true)
        splitMode = draft.flag("splitMode")
        // An untouched suggestion is checked against the engine again once it answers.
        let kept = draft["categoryChoice"]
        choice = PayeeChoices.restored(kept.isObject ? kept : ["categoryId": .string(draft.text("category"))])
        committedPayee = kept.isObject ? kept.text("payee") : draft.text("payee")
        repeatEvery = draft.text("repeat", "never")
        splits = draft.rows("splits").enumerated().map { (index, part) -> SplitDraft in
            // The line as it's stored goes with it: the draft has only what the form shows.
            let stored: JSON = carried.lines.indices.contains(index) ? carried.lines[index] : [:]
            return SplitDraft(original: stored, category: part.text("category"), amount: part.text("amount"), memo: part.text("memo"),
                              transfer: part.text("transfer"), payee: part.text("payee"), transferStatus: part.text("transferStatus", "uncleared"),
                              subcategory: part.text("subcategory").isEmpty ? nil : part.text("subcategory"))
        }
        statusTouched = carried.statusTouched
        opening = carried.opening
        checkpoint = carried.checkpoint
    }

    var body: some View {
        let currency = store.currency
        NavigationStack(path: $route) {
            ScrollViewReader { scroll in
            CompactForm {
                if let lastSaved {
                    Label(lastSaved, systemImage: "checkmark.circle.fill")
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(Color.urPositive)
                        .listRowBackground(Color.clear)
                        .listRowInsets(EdgeInsets(top: 0, leading: 4, bottom: 0, trailing: 4))
                        .id("saved")
                }
                Section {
                    Picker("Direction", selection: $direction) {
                        Text("Outflow").tag("out")
                        Text("Inflow").tag("in")
                    }
                    .pickerStyle(.segmented)
                    .guideField("amount", part: 0)
                    .listRowBackground(Color.clear)
                    .listRowInsets(EdgeInsets())
                }
                Section {
                    // What VoiceOver says of the amount follows the keypad, a key at a time.
                    PadReader {
                        Button {
                            typing = false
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
                        .accessibilityLabel(Text("Amount, \(pad.spoken(currency)). Edit amount"))
                    }
                    .guideField("amount", part: 1, scrollsHere: false)
                    .listRowBackground(keypad ? Color.urAccent.opacity(0.12) : Color.cardBackground)
                }
                if accounts.isEmpty {
                    Notice(text: String(localized: "Create an account in Accounts before adding your first transaction."), tone: "info")
                }
                if original?.text("status") == "reconciled" || original?.text("transferStatus") == "reconciled" {
                    Notice(text: String(localized: "This transaction is reconciled. Changing its amount, date, or account changes previously reconciled history."),
                           icon: "lock.fill")
                }
                Section {
                    NavigationLink(value: EditorRoute.payee) {
                        formRow("storefront", String(localized: "Payee"), payeeValue, placeholder: String(localized: "Choose payee"))
                    }
                    .guideField("payee")
                    if !splitMode && needsCategory {
                        NavigationLink(value: EditorRoute.category) {
                            formRow("tag", String(localized: "Category"), lineLabel(category, choice.subcategory), placeholder: String(localized: "Choose category"),
                                    attention: category.isEmpty, note: categoryNote, lines: 2)
                        }
                        .guideField("category")
                        if staleChild {
                            HStack {
                                Label("Subcategory unavailable", systemImage: "exclamationmark.triangle").font(.footnote).foregroundStyle(Color.urWarning)
                                Spacer()
                                Button("Clear") { choice = PayeeChoices.picked(category) }.accessibilityIdentifier("subcategory-clear")
                            }
                        }
                    }
                    NavigationLink(value: EditorRoute.account) {
                        // The account's own symbol (a card for a card), as the account list and picker show it.
                        formRow(accountSymbol, String(localized: "Account"), accountName(account), placeholder: String(localized: "Choose account"))
                    }
                    DayField(iso: $date) {
                        Label { Text(scheduled ? "Date · Scheduled" : date == today ? "Date · Today" : "Date") } icon: { Image(systemName: "calendar") }
                    }
                    if repeatable {
                        Picker(selection: $repeatEvery) {
                            ForEach(frequencies, id: \.id) { Text(frequencyLabel($0)).tag($0.id) }
                        } label: {
                            Label("Repeat", systemImage: "repeat")
                        }
                    }
                }
                if splitMode && needsCategory { splitSection(currency) }
                Section {
                    TextField("Memo", text: $memo, axis: .vertical).lineLimit(1...4).focused($typing)
                    clearedRow(transfer.isEmpty ? nil : accountName(account) ?? String(localized: "this account"),
                               Binding(get: { status }, set: { status = $0; statusTouched = true }))
                        .guideField(status != "reconciled" ? "cleared" : nil)
                    if !transfer.isEmpty {
                        clearedRow(accountName(transfer) ?? String(localized: "the other account"), $peerStatus)
                            .guideField(status == "reconciled" && peerStatus != "reconciled" ? "cleared" : nil)
                    }
                    Picker(selection: $flag) {
                        Text("No flag").tag("")
                        ForEach(flagChoices(budget), id: \.id) { choice in
                            Label { Text(choice.name) } icon: { Image(systemName: "flag.fill").foregroundStyle(Color.flag(choice.id)) }.tag(choice.id)
                        }
                    } label: {
                        Label { Text("Flag") } icon: { Image(systemName: flag.isEmpty ? "flag" : "flag.fill").foregroundStyle(flag.isEmpty ? Color.secondary : Color.flag(flag)) }
                    }
                    if !approved {
                        HStack {
                            Label("Imported, not yet approved", systemImage: "sparkle")
                            Spacer()
                            Button("Approve") { approved = true }.fontWeight(.semibold).buttonStyle(.borderless)
                        }
                    }
                    if !splitMode && needsCategory {
                        Button { startSplit() } label: { Label("Split between categories", systemImage: "arrow.triangle.branch") }
                            .guideField("split")
                    }
                }
                if let moneyBack, original != nil { reimburseSection(moneyBack, currency) }
                if let error { FormErrorView(message: error) }
                if original == nil && repeatEvery == "never" {
                    Section {
                        Button { save(another: true) } label: {
                            Label(scheduled ? "Schedule & add another" : "Save & add another", systemImage: "plus.circle").frame(maxWidth: .infinity)
                        }
                        .disabled(accounts.isEmpty)
                        .keyboardShortcut(.return, modifiers: [.command, .shift])
                    }
                }
                if original != nil {
                    Section {
                        Button("Delete transaction", role: .destructive) {
                            // A planned loan's estimate is asked about first, and waived when still needed.
                            if let id = original?.text("id"), let request = LoanEstimateRequest.of(id, in: store.budget) {
                                removingEstimate = request
                            } else {
                                confirmDelete = true
                            }
                        }
                        .frame(maxWidth: .infinity)
                    }
                }
            }
            // The next transaction after Save & add another starts back at the top, on its amount.
            .onChange(of: addedAnother) { _, _ in withAnimation { scroll.scrollTo("saved", anchor: .top) } }
            .scrollsToGuideField(scroll)
            }
            .lockedWhileSaving(saving)
            .navigationTitle(original == nil ? "New transaction" : "Edit transaction")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { CancelButton(edits: edits, saving: saving, action: leave) }
                ToolbarItem(placement: .trailingBar) { GuideFormHelpButton { startTour() }.lockedWhileSaving(saving) }
                ToolbarItem(placement: .confirmationAction) {
                    SaveButton(title: scheduled || repeatable && repeatEvery != "never" && date > today ? String(localized: "Schedule") : String(localized: "Save"),
                               saving: saving) { save() }
                        .disabled(accounts.isEmpty)
                        .keyboardShortcut(.return, modifiers: .command)
                }
            }
            .navigationDestination(for: EditorRoute.self) { destination($0) }
            // It works on the saved budget: what's typed here and not saved yet stays as it is.
            .sheet(item: $removingEstimate) { request in
                LoanEstimateSheet(request: request) {
                    checkpoint?.discard()
                    close()
                }
            }
            .sheet(item: Binding(get: { reimbursing.map { IdentifiedText(value: $0) } }, set: { reimbursing = $0?.value })) { item in
                ReimburseSheet(expenseId: item.value) { deleted in
                    if original?.text("id") == deleted {
                        reimbursing = nil
                        checkpoint?.discard()
                        close()
                    }
                }
            }
            .tightTop()
            .safeAreaInset(edge: .bottom) {
                if keypad {
                    AmountKeypad(pad: pad) {
                        keypad = false
                        // A new transaction goes on to its payee, as YNAB's keypad does.
                        if original == nil && payee.isEmpty && transfer.isEmpty { route = [.payee] }
                    }
                    // Half open on a table the keypad has the flat half, and the form stays above the fold.
                    .onFlatHalf(enabled: pane == nil)
                    .transition(.move(edge: .bottom))
                }
            }
            .animation(.snappy(duration: 0.25), value: keypad)
            // The form and its keypad together have the far side to its edge.
            .awayFromSideBar()
            // The keypad steps aside for the keyboard and for the pickers.
            .onChange(of: typing) { _, typing in if typing { keypad = false } }
            .onChange(of: route) { _, route in if !route.isEmpty { keypad = false } }
            // A new transaction dated in the future starts uncleared (it's scheduled), as on the desktop.
            .onChange(of: date) { _, _ in if original == nil && !statusTouched { status = newStatus } }
            .onChange(of: tour.active) { _, active in touring(active) }
            .confirmationDialog("Delete transaction?", isPresented: $confirmDelete, titleVisibility: .visible) {
                Button("Delete", role: .destructive) {
                    guard let id = original?.text("id") else { return }
                    attempt($error, saving: $saving) {
                        try await store.committingWorkflow(["type": "bulk", "operation": "delete", "ids": [.string(id)]])
                        store.showToast(String(localized: "Deleted the transaction."), undo: true)
                        checkpoint?.discard()
                        close()
                    }
                }
            } message: {
                // Transfers only: a purchase has no other side to mention.
                let saved = original ?? [:]
                if !saved.text("transferAccountId").isEmpty || saved.rows("splits").contains(where: { !$0.text("transferAccountId").isEmpty }) {
                    Text("Both sides of a transfer will be removed. You can undo the change.")
                } else {
                    Text("You can undo the change.")
                }
            }
        }
        // The tour is the form's, drawn over it and its bar inside the cover.
        .environment(tour)
        .overlay { GuideFormTourLayer(tour: tour) }
        .asksBeforeDiscarding(edits, saving: saving, close: leave)
        .onDisappear {
            tour.end()
            // Gone without Cancel, Save or Delete (another row opened beside the register): its
            // draft is let go of, or changes from other devices would wait for it until the app
            // next starts. A form only out of sight, behind another tab, keeps it. So does one
            // whose pane still has it open: the window's split went or came back, and the form
            // made in the other place carries on with this draft.
            if host?.request?.id != request.id {
                if addedTransaction {
                    addedTransaction = false
                    if host?.request == nil { AppRating.shared.editorClosed() }
                }
                if !store.viewOnly { checkpoint?.discard(onlyIfActive: true) }
                checkpoint = nil
            }
        }
        .onChange(of: store.viewOnly, initial: true) { _, readOnly in
            if readOnly { store.showToast(store.accessExplanation); close() }
        }
        .onAppear {
            guard !store.viewOnly else { return }
            // A form carrying on from another place has been seen already.
            let first = !loaded && host?.carried(for: request.id) == nil
            load()
            if checkpoint == nil { checkpoint = EditorDraftCheckpoint(store: store, target: "transaction", baseline: original ?? [:]) }
            drafted()
            if first && Guide.formTourStartsItself("transaction", guided: request.guided, practice: GuidePractice.isPractice(store.budget)) {
                startTour(auto: true)
            }
            // Debug builds can open the form on a picker (`-open payeePicker`), for screenshots.
            switch LaunchRoute.open {
            case "payeePicker": route = [.payee]
            case "categoryPicker": route = [.category]
            case "accountPicker": route = [.account]
            default: return
            }
            LaunchRoute.open = nil
            keypad = false
        }
        .onChange(of: fields) { _, _ in drafted() }
        // The amount changes with every key of the keypad. The one view that reads it for the
        // draft is behind the form, so a key draws that again and not the form.
        .background { PadReader { Color.clear.onChange(of: pad.text) { _, _ in drafted() } } }
        .task(id: store.version) {
            if let found = try? await PayeeList.load(store), !Task.isCancelled { payees = found }
        }
        // The accounts' types, for the account's symbol, and whether its money is in the budget.
        .task(id: store.version) { await AccountsKeep.shared.load(store) }
        .task(id: loaded) { await fillDefaultAccount() }
        // A new transaction's category comes from the engine's suggestions for the budget on
        // screen; a lookup waiting for them takes its answer when they come.
        .task(id: store.version) {
            choices = nil
            guard original == nil, let found = await PayeeChoices.fetch(store) else { return }
            choices = found
            if let pending = choice.pending { choice = PayeeChoices.answered(choice, pending, found) }
        }
        // Money in or out, another account or a transfer: the payee chosen last is looked up again.
        .onChange(of: choiceKey(committedPayee, transfer: transfer)) { _, key in choice = PayeeChoices.reevaluated(choice, key, choices) }
        .task(id: store.version) {
            guard let id = original?.text("id") else { return }
            let links = await Reimbursements.Links.load(store, budget: budget, transaction: id)
            if !Task.isCancelled { moneyBack = links }
        }
    }

    /// Reimburse for spending, with how much has come back; for money back, the spending it pays
    /// back, each opening its Reimburse sheet.
    @ViewBuilder private func reimburseSection(_ links: Reimbursements.Links, _ currency: String) -> some View {
        if links.status != nil || !links.pays.isEmpty {
            Section {
                if let status = links.status {
                    Button { reimbursing = original?.text("id") } label: {
                        HStack(spacing: 8) {
                            Label("Reimburse", systemImage: "arrow.uturn.backward.circle")
                            Spacer(minLength: 8)
                            switch status {
                            case .full: Text("Reimbursed").font(.subheadline).foregroundStyle(Color.urPositive).lineLimit(1)
                            case .partial(let back):
                                Text(amounts: String(localized: "\(money(back, currency)) of \(money(links.spent, currency)) reimbursed"))
                                    .font(.subheadline).monospacedDigit().foregroundStyle(Color.urPositive).lineLimit(1).minimumScaleFactor(0.8)
                            case .none: EmptyView()
                            }
                        }
                    }
                }
                ForEach(links.pays) { paid in
                    Button { reimbursing = paid.id } label: {
                        Label {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(paidTitle(paid)).lineLimit(1)
                                Text(amounts: [Money.date(paid.expense.text("date")), money(paid.expense.long("amount"), currency)].joined(separator: " · "))
                                    .font(.footnote).monospacedDigit().foregroundStyle(Color.secondary).lineLimit(1)
                            }
                        } icon: {
                            Image(systemName: "arrow.uturn.backward.circle")
                        }
                    }
                }
            }
        }
    }

    /// "Reimbursement for Dinner"; "Reimbursement" for spending with no payee.
    private func paidTitle(_ paid: Reimbursements.Links.Paid) -> String {
        let payee = paid.expense.text("payee")
        return payee.isEmpty ? String(localized: "Reimbursement") : String(localized: "Reimbursement for \(payee)")
    }

    /// Leaves the form: its pane lets go of it, beside the register or over the screen; a form
    /// with no pane is a cover, which dismisses.
    private func close() {
        guard let host else { dismiss(); return }
        // A form another row has taken the place of leaves that row's open.
        if host.request?.id == request.id { host.close() }
    }

    /// Cancel: closes the form and lets go of its draft.
    private func leave() {
        checkpoint?.discard()
        close()
    }

    private func load() {
        guard !loaded else { return }
        loaded = true
        // The window's split went or came back with this form open: it carries on as it stood.
        if let carried = host?.carried(for: request.id) { restore(carried); return }
        // An open register's or widget's account, else the first budget account, Cash then Credit,
        // as the engine picks it (`purchaseDefault`): at once when the form names no account and the
        // accounts are read for this budget, else as soon as they are (`fillDefaultAccount`). With
        // none, the person chooses.
        let known = request.account.isEmpty ? AccountsKeep.shared.current(store)?.purchaseDefault : nil
        guard let original else {
            account = known ?? ""
            status = newStatus
            // Quick add on a widget: a payee used often, with its category.
            payee = request.payee
            committedPayee = request.payee
            choice = PayeeChoices.opening(isNew: true, splits: 0, own: "", preset: request.category)
            // The keypad widget's amount is already typed: the form opens on the rest.
            if request.amount > 0 { pad = PadState(request.amount) }
            keypad = request.amount <= 0
            return
        }
        account = original.text("accountId")
        payee = original.text("payee")
        date = original.text("date", Dates.today)
        memo = original.text("memo")
        pad = PadState(Int64(original.long("amount").magnitude))
        direction = original.long("amount") >= 0 ? "in" : "out"
        status = original.text("status", "uncleared")
        transfer = original.text("transferAccountId")
        peerStatus = original.text("transferStatus", "uncleared")
        flag = original.text("flag")
        approved = original.flag("approved", true)
        let parts = original.rows("splits")
        splitMode = parts.count > 1
        // Income with no category opens on Unassigned, marked or not, as the money counts it.
        let uncategorized = Uncategorized(budget: budget)
        // A category wins over a mark left from before it was given one: saving keeps the category.
        let unassigned = { (part: JSON) in uncategorized.unassigned(original, part) }
        choice = PayeeChoices.opening(isNew: false, splits: parts.count, own: parts.first.map { unassigned($0) ? Unassigned : $0.text("categoryId") } ?? "",
                                      ownChild: parts.first?.text("subcategoryId"))
        let sign: Int64 = original.long("amount") < 0 ? -1 : 1
        splits = parts.map { part in
            SplitDraft(original: part, category: unassigned(part) ? Unassigned : part.text("categoryId"),
                       amount: Money.editable(part.long("amount") * sign), memo: part.text("memo"),
                       transfer: part.text("transferAccountId"), payee: part.text("payee"), transferStatus: part.text("transferStatus", "uncleared"),
                       subcategory: part.text("subcategoryId").isEmpty ? nil : part.text("subcategoryId"))
        }
    }

    /// A new transaction's account when it wasn't known as the form opened: the engine's pick for
    /// the account the form was opened for, unless one was chosen meanwhile. It's part of the form
    /// as it opened, so closing it untouched asks nothing.
    private func fillDefaultAccount() async {
        guard loaded, original == nil, account.isEmpty else { return }
        guard let picked = await AccountsKeep.shared.purchaseDefault(store, scope: request.account), account.isEmpty else { return }
        if opening?.text("account") == "" { opening?["account"] = .string(picked) }
        account = picked
    }

    @ViewBuilder private func destination(_ route: EditorRoute) -> some View {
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
            }, onTransfer: { id in
                transfer = id
                self.route = []
            })
        case .category:
            CategoryPicker(title: String(localized: "Category"), selected: category, includeUnassigned: true,
                           includeUncategorized: true, includePayment: false, allowsCreate: true, onSplit: { self.route = []; startSplit() },
                           children: ChildOffer(selected: choice.subcategory, eligible: carries()) { parent, child in
                choice = PayeeChoices.picked(parent, subcategory: child)
                self.route = []
            }) { id in
                choice = PayeeChoices.picked(id)
                self.route = []
            }
        case .account:
            AccountPicker(selected: account) { id in
                account = id
                if transfer == id { transfer = "" }
                self.route = []
            }
        case .splitCategory(let index):
            CategoryPicker(title: String(localized: "Split category"), selected: splits.indices.contains(index) ? splits[index].category : "",
                           includeUnassigned: true, includeUncategorized: true, includePayment: false, allowsCreate: true,
                           children: splits.indices.contains(index) ? ChildOffer(selected: splits[index].subcategory, eligible: carries(splits[index].transfer)) { parent, child in
                if splits.indices.contains(index) { splits[index].category = parent; splits[index].subcategory = child }
                self.route = []
            } : nil) { id in
                if splits.indices.contains(index) { splits[index].category = id; splits[index].subcategory = nil }
                self.route = []
            }
        }
    }

    /// What the category means here, said as it's chosen (learn-the-method-2.md): money coming in
    /// with a category is a refund to it, and money leaving the budget for a tracking account is
    /// spending.
    private var categoryNote: String? {
        let tracking = { (id: String) in budget.row("accounts", id: id).map(AccountTypes.onBudget) == false }
        if !transfer.isEmpty {
            // Out of a budget account into a tracking one, from whichever side it's entered.
            let leaves = direction == "out" ? !tracking(account) && tracking(transfer) : tracking(account) && !tracking(transfer)
            return leaves ? String(localized: "This leaves your budget, so it needs a category, like spending.") : nil
        }
        let refund = direction == "in" && !category.isEmpty && category != Unassigned
            && budget.row("categories", id: category)?.text("paymentAccountId").isEmpty != false
        return refund ? String(localized: "Money in with a category is a refund to it. Pay and other income go to Unassigned.") : nil
    }

    /// `lines`: the category's path takes two ("Coffee & Cafés › Espresso bar"), so the
    /// subcategory isn't cut away at large text or in a longer language.
    private func formRow(_ icon: String, _ label: String, _ value: String?, placeholder: String, attention: Bool = false,
                         note: String? = nil, lines: Int = 1) -> some View {
        EditorRowLabel {
            VStack(alignment: .leading, spacing: 1) {
                if value != nil { Text(label).font(.caption).foregroundStyle(Color.secondary) }
                Text(value ?? placeholder).foregroundStyle(value != nil ? .primary : attention ? Color.urWarning : .secondary).lineLimit(lines)
                if let note {
                    Text(note).font(.footnote).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
                        .padding(.top, 3)
                        .transition(.opacity)
                }
            }
        } icon: {
            Image(systemName: icon).foregroundStyle(attention ? Color.urWarning : .secondary)
        }
    }

    /// Cleared as a switch, or locked once reconciled. `account` names the side of a transfer it's for.
    @ViewBuilder private func clearedRow(_ account: String?, _ value: Binding<String>) -> some View {
        if value.wrappedValue == "reconciled" {
            Label { Text(account.map { String(localized: "Reconciled in \($0)") } ?? String(localized: "Reconciled")) } icon: { Image(systemName: "lock.fill") }
                .foregroundStyle(Color.secondary)
        } else {
            Toggle(isOn: Binding(get: { value.wrappedValue == "cleared" }, set: { value.wrappedValue = $0 ? "cleared" : "uncleared" })) {
                Label { Text(account.map { String(localized: "Cleared in \($0)") } ?? String(localized: "Cleared")).lineLimit(1) } icon: {
                    ClearedMark(status: value.wrappedValue).frame(width: 22, height: 22)
                }
            }
            .tint(.urPositive)
        }
    }

    /// A split line's heading: Transfer, its category, or the prompt to choose one.
    private func splitName(_ part: SplitDraft) -> String {
        if !part.transfer.isEmpty { return String(localized: "Transfer") }
        return lineLabel(part.category, part.subcategory, part.transfer) ?? String(localized: "Choose category")
    }

    /// The category row gives way to the split's lines in place, as a line added or taken away does.
    private func startSplit() {
        withAnimation(.snappy) {
            splitMode = true
            if splits.count < 2 {
                // The one line it has stays the first, with what is stored on it (the expense it
                // reimburses, for one); the second starts empty.
                var first = splits.first ?? SplitDraft()
                first.category = category
                first.subcategory = choice.subcategory
                first.amount = Money.editable(pad.cents ?? 0)
                splits = [first, SplitDraft(amount: Money.editable(0))]
            }
            choice = PayeeChoices.Choice(provenance: "split")
        }
    }

    private func splitSection(_ currency: String) -> some View {
        // What's left to split follows the keypad, so only what shows it reads the total.
        let assigned = splits.reduce(Int64(0)) { $0 + ((try? Money.parse($1.amount)) ?? 0) }
        return Section {
            ForEach($splits) { $part in
                let index = splits.firstIndex { $0.id == part.id } ?? 0
                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        Button { route.append(.splitCategory(index)) } label: {
                            HStack {
                                Text(splitName(part))
                                    .fontWeight(.semibold)
                                    // A path that wraps keeps to the line's start, not centred under it.
                                    .multilineTextAlignment(.leading)
                                    .foregroundStyle(part.category.isEmpty && part.transfer.isEmpty ? Color.urWarning : .primary)
                                Image(systemName: "chevron.forward").font(.caption.weight(.bold)).foregroundStyle(Color.urTertiary)
                            }
                        }
                        .buttonStyle(.borderless)
                        Spacer()
                        Button { withAnimation(.snappy) { splits.removeAll { $0.id == part.id } } } label: { Image(systemName: "xmark.circle.fill").foregroundStyle(Color.urTertiary) }
                            .buttonStyle(.borderless)
                            .accessibilityLabel("Remove split line \(index + 1)")
                    }
                    HStack {
                        AmountField(title: String(localized: "Amount"), text: $part.amount, labeled: false).frame(maxWidth: 130)
                        TextField("Memo", text: $part.memo)
                    }
                    .textFieldStyle(.filled)
                    if ((try? Money.parse(part.amount)) ?? 0) == 0 {
                        PadReader {
                            let left = (pad.cents ?? 0) - assigned
                            if left != 0 {
                                Button(amounts: String(localized: "Use the \(money(Int64(left.magnitude), currency)) left")) { part.amount = Money.editable(left) }
                                    .font(.subheadline).buttonStyle(.borderless)
                            }
                        }
                    }
                }
                .padding(.vertical, 4)
                // The split's lines and Add line together are its stop on the form's tour.
                .guideField(index == 0 ? "split" : nil, part: 0, scrollsHere: false)
            }
            Button { withAnimation(.snappy) { splits.append(SplitDraft(amount: Money.editable(0))) } } label: { Label("Add line", systemImage: "plus") }
                .guideField("split", part: 1)
            if splits.count <= 1 {
                Button("Undo split") {
                    withAnimation(.snappy) {
                        // The line left is the one kept, even when the first was taken away.
                        splitMode = false
                        choice = PayeeChoices.collapsed(isNew: original == nil, splits.first?.category ?? "", subcategory: splits.first?.subcategory)
                    }
                }
            }
        } header: {
            HStack {
                Text("Split").textCase(nil).font(.headline).foregroundStyle(Color.primary)
                Spacer()
                PadReader {
                    let total = pad.cents ?? 0
                    let left = total - assigned
                    Text(amounts: left == 0 ? String(localized: "Fully split") : (total < 0) == (left < 0) ? String(localized: "\(money(Int64(left.magnitude), currency)) left to split")
                         : String(localized: "\(money(Int64(left.magnitude), currency)) over the total"))
                        .textCase(nil)
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(left == 0 ? Color.urPositive : Color.urWarning)
                }
            }
        } footer: {
            Text("Each line is its share of the total.")
        }
    }

    private func save(another: Bool = false) {
        typing = false
        attempt($error, saving: $saving) {
            guard !account.isEmpty else { throw AppError(String(localized: "Choose an account.")) }
            guard Dates.day(date) != nil else { throw AppError(String(localized: "Choose a valid date.")) }
            guard let parsed = pad.cents else { throw AppError(String(localized: "Finish the sum first.")) }
            guard parsed >= 0 else { throw AppError(String(localized: "Use Outflow or Inflow to choose the direction.")) }
            guard transfer != account else { throw AppError(String(localized: "Choose a different transfer account.")) }
            let sign: Int64 = direction == "out" ? -1 : 1
            let cents = parsed * sign
            var record = original ?? ["id": .string(purchaseID)]
            record["date"] = .string(date)
            record["accountId"] = .string(account)
            record["payee"] = .string(payee)
            record["memo"] = .string(memo)
            record["amount"] = .int(cents)
            record["status"] = .string(status)
            record["approved"] = .bool(approved)
            record["flag"] = JSON.text(orNull: flag)
            record["transferAccountId"] = JSON.text(orNull: transfer)
            record["transferStatus"] = transfer.isEmpty ? .null : .string(peerStatus)
            // The one line is the line the form kept (the saved one, or the one a split was taken
            // back to), never another line's records.
            let kept = splits.count == 1 ? SplitIdentity.surviving(original: splits[0].original, memo: splits[0].memo) : nil
            // An untouched suggestion answers the payee as it is now.
            let final = PayeeChoices.saving(choice, choiceKey(payee, transfer: transfer), choices)
            choice = final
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
                    part["transferStatus"] = draft.transfer.isEmpty ? .null : .string(draft.transferStatus)
                    return SplitIdentity.withChild(part, draft.category.isEmpty || draft.category == Unassigned ? nil : draft.subcategory)
                }
                guard parts.reduce(Int64(0), { $0 + $1.long("amount") }) == cents else {
                    throw AppError(String(localized: "The split amounts must equal the transaction total."))
                }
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
                parts[i] = SplitIdentity.withChild(parts[i], index.childToSave(transaction: record, line: parts[i], saved: saved,
                                                                                activeOnly: !splitMode && final.provenance == "suggested"))
            }
            for i in parts.indices where !transfer.isEmpty || parts[i].long("amount") <= 0 || !parts[i].text("transferAccountId").isEmpty {
                parts[i].remove(Reimbursements.link)
                parts[i].remove("reimbursementDeposit")
            }
            record["splits"] = .array(parts)
            if repeatable && repeatEvery != "never" {
                // One schedule from this date: entered now when it's due, and repeating from there.
                let schedule: JSON = ["id": record["id"], "transaction": record, "nextDate": .string(date), "anchorDate": .string(date),
                                      "frequency": .string(repeatEvery), "paused": false]
                try await store.saveRepeating(schedule: schedule, entered: date <= today ? record : nil)
                if date <= today { addedTransaction = true }
                let often = frequencies.first { $0.id == repeatEvery }?.label.lowercased() ?? repeatEvery
                store.showToast(date <= today ? String(localized: "Saved. It repeats \(often).")
                                : String(localized: "Scheduled \(often) from \(Money.date(date))."))
            } else {
                // A new entry's category cleared on purpose stays cleared: no payee rule fills it in (brief 03b).
                if needsCategory && !splitMode && PayeeChoices.clearedOnPurpose(final, isNew: original == nil) { record[PayeeChoices.keepCategory] = true }
                try await store.saveTransaction(record, original: original)
                if original == nil && !scheduled { addedTransaction = true }
                // A bank payee renamed by hand: offer to name that bank text the same way from now on.
                if let bankText = BankNames.renamed(original: original, payee: payee, transfer: !transfer.isEmpty) {
                    await store.offerPayeeRule(payee: payee, bankText: bankText)
                }
                if another {
                    let name = transfer.isEmpty ? (payee.isEmpty ? String(localized: "the transaction") : payee) : String(localized: "the transfer")
                    startAnother(saved: String(localized: "Saved \(name), \(money(cents, store.currency)). Add the next one."))
                    return
                }
                if scheduled { store.showToast(String(localized: "Scheduled for \(Money.date(date)). It's entered on that day.")) }
            }
            checkpoint?.discard()
            close()
        }
    }

    /// After Save & add another: a fresh transaction in the same account on the same date, as the desktop's.
    private func startAnother(saved: String) {
        nextPurchaseID = UUID().uuidString.lowercased()
        payee = ""; memo = ""; transfer = ""; flag = ""
        choice = PayeeChoices.reset(); committedPayee = ""
        pad = PadState(nil)
        splits = []; splitMode = false
        approved = true; peerStatus = "uncleared"
        statusTouched = false
        status = newStatus
        lastSaved = saved
        opening = nil
        addedAnother += 1
        route = []
        keypad = true
    }
}

/// A form row's symbol and its words, as a Label. At accessibility sizes a list's Label runs a
/// title's later lines on under the symbol, at the row's edge ("Coffee & Cafés ›" beside it,
/// "Espresso bar" under it); here the words keep their column, every line under the first, with
/// the symbol beside the first line as the list puts it.
private struct EditorRowLabel<Title: View, Icon: View>: View {
    @ViewBuilder var title: Title
    @ViewBuilder var icon: Icon
    @Environment(\.dynamicTypeSize) private var typeSize
    /// The symbol's column, about the width a list keeps for a Label's symbol.
    @ScaledMetric(relativeTo: .body) private var iconWidth: CGFloat = 24

    var body: some View {
        if typeSize.isAccessibilitySize {
            HStack(alignment: .firstTextBaseline, spacing: 16) {
                icon.frame(width: iconWidth)
                title.frame(maxWidth: .infinity, alignment: .leading)
            }
        } else {
            Label { title } icon: { icon }
        }
    }
}

/// What a form shows of the amount on its keypad (how much is left to split, whether Record can
/// be pressed), as a view of its own. The keypad's text changes with every key, and a form that
/// read it in its own body was worked out again, whole, at each one. Read in here, a key draws
/// only this again.
struct PadReader<Content: View>: View {
    @ViewBuilder var content: () -> Content

    var body: some View { content() }
}
