import SwiftUI

// MARK: Payees & rules

/// A payee row, prepared off the main thread.
private struct PayeeLine: Identifiable {
    var name: String
    var subtitle: String
    var id: String { name }
}

/// An import rule row.
private struct PayeeRuleLine: Identifiable {
    var id: String
    var rule: JSON
    var title: String
    var subtitle: String
}

private func payeeLines(_ budget: JSON, _ payees: [PayeeInfo]) -> [PayeeLine] {
    var categories: [String: String] = [:]
    for c in budget.rows("categories") { categories[c.text("id")] = c.text("name") }
    return payees.map { info in
        let usage = info.count > 0 ? "\(transactionCount(info.count)) · \(Money.date(info.last))" : String(localized: "Not used in transactions yet")
        let fixed = info.defaultCategory.map { id -> String in
            let name = id == Unassigned ? String(localized: "Unassigned") : categories[id] ?? String(localized: "Deleted category")
            return String(localized: "Default: \(name)")
        }
        return PayeeLine(name: info.name, subtitle: [usage, fixed].compactMap { $0 }.joined(separator: " · "))
    }
}

private func ruleLines(_ budget: JSON) -> [PayeeRuleLine] {
    budget.rows("payeeRules").enumerated().map { index, rule in
        let rename = rule.text("payee").trimmingCharacters(in: .whitespaces)
        let category = rule.text("categoryId").isEmpty ? nil : planningPairName(budget, rule)
        let subtitle = [rename.isEmpty ? nil : String(localized: "Rename to \(rename)"), category].compactMap { $0 }.joined(separator: " · ")
        let match = rule.text("match")
        return PayeeRuleLine(id: rule.text("id").isEmpty ? "rule:\(index)" : rule.text("id"), rule: rule, title: String(localized: "Contains “\(match)”"),
                             subtitle: subtitle.isEmpty ? String(localized: "Keep payee name") : subtitle)
    }
}

/// What the payee editor opens with: a payee's name, or nil to add one.
private struct PayeeEditorRequest: Identifiable {
    let id = UUID()
    var name: String?
}

/// What the rule editor opens with: a rule, or nil (with a name to rename to) to add one.
private struct PayeeRuleRequest: Identifiable {
    let id = UUID()
    var rule: JSON?
    var payee = ""
}

/// Payees & rules: the payees with how often they're used and their default category, each opening
/// for its details, renaming or merging; then the import rules that rename and categorize bank
/// transactions, with how many existing transactions they'd change (PayeeScreen.kt, PayeesPage.tsx).
struct PayeesView: View {
    @Environment(BudgetStore.self) private var store
    @State private var tab = "payees"
    @State private var search = ""
    /// The payees as last listed, kept so the page opens on them; a payee renamed, merged or added
    /// moves the others along.
    @State private var listed = Loaded<[PayeeLine]>()
    /// How many transactions the rules would change, worked out after the payees are listed.
    @State private var changes = Loaded<PayeeRulePreview.Result?>()
    /// Bumped when an apply was refused as stale (brief 03b): the count is read afresh.
    @State private var changesAttempt = 0
    private var lines: [PayeeLine]? { listed.value }
    private var pending: Int? { (changes.value ?? nil)?.count }
    @State private var editingPayee: PayeeEditorRequest?
    @State private var editingRule: PayeeRuleRequest?
    @State private var deletingRule: PayeeRuleLine?

    init() {}

    var body: some View {
        let rules = store.budget.map(ruleLines) ?? []
        AppList {
            Section {
                Picker("Show", selection: $tab) {
                    Text(lines.map { String(localized: "Payees (\($0.count))", locale: .app) } ?? String(localized: "Payees")).tag("payees")
                    Text("Import rules (\(rules.count))").tag("rules")
                }
                .pickerStyle(.segmented)
            }
            .listRowBackground(Color.clear)
            .listRowInsets(EdgeInsets())
            if tab == "payees" { payeeSections } else { ruleSections(rules) }
        }
        .groupedList()
        .navigationTitle("Payees & rules")
        .inlineTitle()
        .searchable(text: $search, prompt: tab == "payees" ? "Search payees" : "Search rules")
        .toolbar {
            ToolbarItem(placement: .trailingBar) {
                Button {
                    if tab == "payees" { editingPayee = PayeeEditorRequest() } else { editingRule = PayeeRuleRequest() }
                } label: {
                    Image(systemName: "plus")
                }
                .accessibilityLabel(tab == "payees" ? "Add payee" : "Add import rule")
            }
        }
        .pageProgress(listed)
        .loadPage("payees", version: store.version, into: $listed) {
            guard let budget = store.budget else { throw CancellationError() }
            let payees = try await PayeeList.load(store)
            return await Task.detached(priority: .userInitiated) { payeeLines(budget, payees) }.value
        }
        // Worked out after the payees are listed, at a lower priority.
        .loadPage("payees.rules", version: listed.current ? store.version : -1, attempt: changesAttempt, into: $changes) {
            guard listed.current, store.budget != nil else { throw CancellationError() }
            return try? await PayeeRulePreview.read(store)
        }
        .sheet(item: $editingPayee) { PayeeEditor(name: $0.name, category: defaultCategory($0.name), child: defaultChild($0.name)) }
        .sheet(item: $editingRule) { PayeeRuleEditor(rule: $0.rule, payee: $0.payee) }
        .confirmationDialog("Delete this rule?", isPresented: Binding(get: { deletingRule != nil }, set: { if !$0 { deletingRule = nil } }),
                            titleVisibility: .visible, presenting: deletingRule) { line in
            Button("Delete", role: .destructive) {
                store.workflow(["type": "deletePayeeRule", "id": .string(line.rule.text("id"))]) {
                    store.showToast(String(localized: "Deleted the rule."), undo: true)
                }
            }
        } message: { line in
            Text("\(line.title) won't rename or categorize imported transactions any more. Transactions it already changed stay as they are.")
        }
    }

    @ViewBuilder private var payeeSections: some View {
        let query = search.trimmingCharacters(in: .whitespaces)
        if let lines {
            let shown = query.isEmpty ? lines : lines.filter { $0.name.localizedCaseInsensitiveContains(query) }
            if lines.isEmpty {
                EmptyState(title: String(localized: "No payees yet"), detail: String(localized: "Payees appear here as you enter transactions."),
                           symbol: "person.2", action: String(localized: "Add payee")) {
                    editingPayee = PayeeEditorRequest()
                }
                .listRowBackground(Color.clear)
            } else if shown.isEmpty {
                ContentUnavailableView.search(text: query).listRowBackground(Color.clear)
            } else {
                Section {
                    ForEach(shown) { line in
                        Button { editingPayee = PayeeEditorRequest(name: line.name) } label: {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(line.name).foregroundStyle(Color.primary)
                                Text(line.subtitle).font(.footnote).foregroundStyle(Color.secondary).lineLimit(2)
                            }
                        }
                        .contextMenu {
                            Button { editingPayee = PayeeEditorRequest(name: line.name) } label: { Label("Edit payee", systemImage: "pencil") }
                            Button { editingRule = PayeeRuleRequest(payee: line.name) } label: { Label("Add an import rule for it", systemImage: "wand.and.stars") }
                        }
                    }
                } footer: {
                    Text("Tidy names, and give payees a default category for new transactions.")
                }
            }
        }
    }

    @ViewBuilder private func ruleSections(_ all: [PayeeRuleLine]) -> some View {
        let query = search.trimmingCharacters(in: .whitespaces)
        let shown = query.isEmpty ? all : all.filter { "\($0.rule.text("match")) \($0.rule.text("payee"))".localizedCaseInsensitiveContains(query) }
        if let pending, pending > 0 {
            Section {
                Notice(text: String(localized: "The rules would rename or categorize \(transactionCount(pending)) you already have."), tone: "info",
                       icon: "wand.and.stars", action: String(localized: "Apply")) { reapply(pending) }
            }
            // The card's own width, as the cards under it and the bank review's notices.
            .listRowInsets(EdgeInsets())
            .listRowBackground(Color.clear)
        }
        if all.isEmpty {
            EmptyState(title: String(localized: "No import rules"),
                       detail: String(localized: "Rules rename and categorize transactions as they come in from bank files and bank sync."),
                       symbol: "wand.and.stars", action: String(localized: "Add import rule")) { editingRule = PayeeRuleRequest() }
                .listRowBackground(Color.clear)
        } else if shown.isEmpty {
            ContentUnavailableView.search(text: query).listRowBackground(Color.clear)
        } else {
            Section {
                ForEach(shown) { line in
                    let index = all.firstIndex { $0.id == line.id } ?? 0
                    Button { editingRule = PayeeRuleRequest(rule: line.rule) } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(line.title).foregroundStyle(Color.primary)
                            Text(line.subtitle).font(.footnote).foregroundStyle(Color.secondary)
                        }
                    }
                    .swipeActions {
                        Button { deletingRule = line } label: { Label("Delete", systemImage: "trash") }.tint(.urNegative)
                    }
                    .contextMenu {
                        Button { editingRule = PayeeRuleRequest(rule: line.rule) } label: { Label("Edit rule", systemImage: "pencil") }
                        Button { move(line, "up") } label: { Label("Move earlier", systemImage: "arrow.up") }.disabled(index == 0)
                        Button { move(line, "down") } label: { Label("Move later", systemImage: "arrow.down") }.disabled(index == all.count - 1)
                        Button { apply(line) } label: { Label("Apply to existing transactions", systemImage: "wand.and.stars") }
                        Divider()
                        Button(role: .destructive) { deletingRule = line } label: { Label("Delete rule", systemImage: "trash") }
                    }
                }
            } footer: {
                Text("A rule matches when the bank's payee contains its text, ignoring case and punctuation. The longest pattern wins; list order breaks ties.")
            }
            Section {
                Button { reapply(pending) } label: { Label("Apply rules to existing transactions", systemImage: "wand.and.stars") }
                    .disabled(store.busy)
            }
        }
    }

    /// A payee's saved default category, which its editor opens on; none for a new payee.
    private func defaultCategory(_ name: String?) -> String {
        name.flatMap { name in store.budget.flatMap { planningPayeeRecord($0, name: name) } }?.text("categoryId") ?? ""
    }

    /// Its saved default's subcategory, as stored: the editor says when it can't be chosen any more.
    private func defaultChild(_ name: String?) -> String {
        name.flatMap { name in store.budget.flatMap { planningPayeeRecord($0, name: name) } }?.text("subcategoryId") ?? ""
    }

    private func reapply(_ count: Int?) {
        // With the key of the count shown: the engine refuses it when the transactions moved on.
        var action: JSON = ["type": "reapplyPayeeRules"]
        if let shown = changes.value ?? nil, shown.count == count { action["confirmedPreviewKey"] = .string(shown.key) }
        Task { @MainActor in
            do {
                try await store.committingWorkflow(action)
                store.showToast(count.map { String(localized: "Updated \(transactionCount($0)).") } ?? String(localized: "Applied the rules."), undo: true)
            } catch is ReviewDeclined {
                // Later or Cancel at its review: nothing was saved, nothing to say.
            } catch {
                // Refused as stale: nothing changed, the engine's words say why, and the count is read afresh. Never sent again by itself.
                if error.serviceCode == EngineCodes.stale { changesAttempt += 1 }
                store.error = error.localizedDescription
            }
        }
    }

    private func apply(_ line: PayeeRuleLine) {
        store.workflow(["type": "reapplyPayeeRules", "ruleIds": JSON([line.rule.text("id")])]) {
            store.showToast(String(localized: "Applied \(line.title) to existing transactions."), undo: true)
        }
    }

    private func move(_ line: PayeeRuleLine, _ direction: String) {
        store.workflow(["type": "reorderPayeeRule", "id": .string(line.rule.text("id")), "direction": .string(direction)])
    }
}

// MARK: Payee

private enum PayeeRoute: Hashable { case category, merge }

/// A payee: how often it's used, its latest transactions, its default category (or the one used
/// last), and renaming or merging it into another payee (PayeeScreen.kt's PayeeDialog). Saving runs
/// the engine's savePayee, which updates transactions, split payees, schedules and rules.
private struct PayeeEditor: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var original: String?

    /// `category` is the payee's saved default category, which whoever opens the editor reads
    /// from the budget: the name and it are there from the form's first frame.
    init(name: String?, category: String, child: String = "") {
        original = name
        _name = State(initialValue: name ?? "")
        _category = State(initialValue: category)
        _child = State(initialValue: child)
    }

    @State private var name: String
    @State private var category: String
    /// The default's subcategory under `category`, or empty (brief 03b).
    @State private var child: String
    @State private var info: PayeeInfo?
    @State private var names: [String] = []
    @State private var detail: PayeeDetail?
    @State private var usage: PayeeUsage?
    /// Bank text on this payee's transactions that could be one of its bank names, read with
    /// the figures above.
    @State private var seen: [BankNames.Seen] = []
    @State private var error: String?
    @State private var saving = false
    @State private var route: [PayeeRoute] = []
    @State private var edits = FormEdits()
    @State private var editing: TransactionEditorRequest?

    private var trimmed: String { name.trimmingCharacters(in: .whitespaces) }
    private var merging: Bool { !trimmed.isEmpty && trimmed != original && names.contains(trimmed) }
    private var stored: JSON? { original.flatMap { name in store.budget.flatMap { planningPayeeRecord($0, name: name) } } }

    var body: some View {
        let currency = store.currency
        NavigationStack(path: $route) {
            ScrollViewReader { proxy in
                CompactForm {
                    if let original {
                        Section {
                            VStack(alignment: .leading, spacing: 4) {
                                Text(original).font(.title2.bold())
                                Text(amounts: usageLine(currency))
                                    .font(.subheadline).foregroundStyle(Color.secondary).monospacedDigit()
                            }
                            .listRowBackground(Color.clear)
                            .listRowInsets(EdgeInsets(top: 4, leading: 4, bottom: 4, trailing: 4))
                            .accessibilityElement(children: .combine)
                        }
                    }
                    Section {
                        TextField(original == nil ? "Payee name" : "Name", text: $name).wordsCapitalized()
                    } footer: {
                        if merging {
                            mergeNote.foregroundStyle(Color.urWarning)
                        } else if original != nil {
                            Text("Renaming or merging updates saved transactions, split payees, schedules and import rules.")
                        }
                    }
                    Section {
                        NavigationLink(value: PayeeRoute.category) {
                            PlanningPickerRow(icon: "tag", label: String(localized: "Default category"), value: planningCategoryName(store.budget, category),
                                              placeholder: placeholder)
                        }
                        ChildChoice(budget: store.budget, category: category, child: $child, label: String(localized: "Default subcategory"))
                        if !category.isEmpty {
                            Button { category = "" } label: { Label("Clear default category", systemImage: "xmark.circle") }
                        }
                    } footer: {
                        Text("Filled in when you enter a transaction for this payee. Without one, the category you used last time is suggested.")
                    }
                    if let original { PayeeBankNames(payee: original, seen: seen) { proxy.scrollTo($0, anchor: .center) } }
                    if original != nil && names.count > 1 {
                        Section {
                            NavigationLink(value: PayeeRoute.merge) { Label("Merge into another payee", systemImage: "arrow.triangle.merge") }
                        }
                    }
                    if let detail, !detail.recent.isEmpty {
                        Section("Recent transactions") {
                            ForEach(detail.recent) { line in
                                Button { editing = TransactionEditorRequest(transaction: line.transaction, account: line.accountId) } label: { recentRow(line, currency) }
                                    .accessibilityHint("Opens the transaction")
                            }
                        }
                    }
                    if let error { FormErrorView(message: error) }
                }
            }
            .navigationTitle(original == nil ? "Add payee" : "Payee")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { CancelButton(edits: edits, saving: saving) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    SlowSpinner(busy: saving) {
                        Button(merging ? "Merge" : "Save", action: save).fontWeight(.semibold).disabled(trimmed.isEmpty)
                    }
                }
            }
            .navigationDestination(for: PayeeRoute.self) { destination($0) }
        }
        .asksBeforeDiscarding(edits, saving: saving)
        .retainingEditorDraft("payee", values: ["name": .string(name), "category": .string(category), "child": .string(child)], edits: edits)
        // A subcategory belongs to its category: another category starts without one.
        .onChange(of: category) { old, new in if old != new { child = "" } }
        .task(id: store.version) {
            guard let budget = store.budget else { return }
            // The payees with this one's figures, and the bank text its transactions carry, read
            // from the engine once for each state of the budget.
            let read: (payees: [PayeeInfo], detail: JSON?, seen: [BankNames.Seen])
            do {
                if let original {
                    let found = try await store.query("payees", ["payee": .string(original)])
                    let suggested = try await store.query("payeeRuleSuggestion", ["payee": .string(original)])
                    read = (PayeeInfo.list(found), found["detail"], BankNames.seen(suggested))
                } else {
                    read = (try await PayeeList.load(store), nil, [])
                }
            } catch {
                if !Task.isCancelled { self.error = error.localizedDescription }
                return
            }
            guard !Task.isCancelled else { return }
            // After an edit (a transaction changed from the list below) the payee's figures and
            // recent lines move to their new state; the first reading just shows.
            withAnimation(detail == nil ? nil : .snappy) {
                names = read.payees.map(\.name)
                info = read.payees.first { $0.name == original }
                detail = read.detail.flatMap { $0.isObject ? PayeeDetail(read: $0, budget: store.budget ?? budget) : nil }
                usage = read.detail.flatMap { $0.isObject ? PayeeUsage(read: $0["usage"]) : nil }
                seen = read.seen
            }
        }
        .cover(item: $editing) { TransactionEditor(request: $0) }
    }

    private var placeholder: String {
        guard let lastUsed = info?.lastUsed else { return String(localized: "No default") }
        let name = (lastUsed.isEmpty ? nil : planningCategoryName(store.budget, lastUsed)) ?? String(localized: "no category")
        return String(localized: "Last used: \(name)")
    }

    /// "12 transactions · total -480.00 SAR", or that there are none yet.
    private func usageLine(_ currency: String) -> String {
        guard let detail else { return " " }
        if detail.count == 0 { return String(localized: "No transactions yet") }
        return String(localized: "\(transactionCount(detail.count)) · total \(money(detail.total, currency))")
    }

    /// Typing another payee's name merges into it: says so, with what that payee has.
    private var mergeNote: Text {
        if let described = usage?.description {
            return Text("\(trimmed) already exists, so saving merges the two (\(described)).")
        }
        return Text("\(trimmed) already exists, so saving merges the two.")
    }

    private func recentRow(_ line: PayeeRecent, _ currency: String) -> some View {
        let account = store.budget?.row("accounts", id: line.accountId)?.text("name")
        let category: String? = line.splits > 1 ? String(localized: "Split (\(line.splits))", locale: .app)
            : line.unassigned ? String(localized: "Unassigned")
            : line.categoryId.isEmpty ? String(localized: "No category") : line.categoryPath ?? planningCategoryName(store.budget, line.categoryId)
        return HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text(Money.date(line.date)).foregroundStyle(Color.primary)
                Text([account, category].compactMap { $0 }.joined(separator: " · ")).font(.footnote).foregroundStyle(Color.secondary).lineLimit(1)
            }
            Spacer()
            Text(amounts: money(line.amount, currency)).monospacedDigit().lineLimit(1).layoutPriority(1).foregroundStyle(line.amount > 0 ? Color.urPositive : .primary)
        }
    }

    @ViewBuilder private func destination(_ route: PayeeRoute) -> some View {
        switch route {
        case .category:
            CategoryPicker(title: String(localized: "Default category"), selected: category, includeUnassigned: true,
                           includePayment: false) { picked in
                category = picked
                self.route = []
            }
        case .merge:
            PayeeNameList(title: String(localized: "Merge into"), names: names.filter { $0 != original }, selected: merging ? trimmed : "") { picked in
                name = picked
                self.route = []
            }
        }
    }

    private func save() {
        guard !trimmed.isEmpty else { return }
        var record = stored ?? ["id": .string(UUID().uuidString.lowercased())]
        record["name"] = .string(trimmed)
        record["categoryId"] = JSON.text(orNull: category)
        record["subcategoryId"] = JSON.text(orNull: category.isEmpty ? "" : child)
        let action: JSON = ["type": "savePayee", "from": JSON.text(orNull: original), "record": record]
        let guarded = stored.map { (collection: "payees", record: $0) }
        let (from, to, merged) = (original, trimmed, merging)
        let described = usage?.description
        saving = true
        error = nil
        Task {
            defer { saving = false }
            do {
                try await store.committing("workflow", ["action": action], original: guarded)
                if let from, merged {
                    store.showToast(described.map { String(localized: "Merged \(from) into \(to) (\($0)).") } ?? String(localized: "Merged \(from) into \(to)."),
                                    undo: true)
                } else if let from, from != to {
                    store.showToast(String(localized: "Renamed \(from) to \(to)."), undo: true)
                } else {
                    store.showToast(from == nil ? String(localized: "Added \(to).") : String(localized: "Saved \(to)."), undo: true)
                }
                dismiss()
            } catch {
                self.error = error.localizedDescription
            }
        }
    }
}

/// Payee names to choose one from, with search.
/// The bank names a payee goes by, as the desktop's payee page lists them: its rules, text its bank
/// files used that the rules would name otherwise, and Apply for earlier transactions. Changes save
/// at once, with Undo.
private struct PayeeBankNames: View {
    @Environment(BudgetStore.self) private var store
    var payee: String
    /// Bank text on this payee's transactions that the rules would name something else, up to
    /// five (the engine's `payeeRuleSuggestion`). The payee's editor reads it with its other
    /// figures, so typing a bank name here doesn't read it again.
    var seen: [BankNames.Seen]
    /// Brings a row of the form into view, by its id.
    var scroll: (String) -> Void
    @State private var text = ""
    @FocusState private var typing: Bool
    @State private var error: String?
    @State private var pending: PayeeRulePreview.Result?

    var body: some View {
        let budget = store.budget ?? [:]
        let rules = budget.rows("payeeRules").filter { $0.text("payee") == payee }
        // One just added as a bank name goes at once, before the transactions are read again.
        let offered = seen.filter { item in !rules.contains { $0.text("match") == item.match } }
        Section {
            ForEach(Array(rules.enumerated()), id: \.offset) { _, rule in
                HStack {
                    Text("“\(rule.text("match"))”")
                    Spacer()
                    if !rule.text("categoryId").isEmpty {
                        Text(planningPairName(budget, rule) ?? String(localized: "Deleted category"))
                            .font(.footnote).foregroundStyle(Color.secondary)
                    }
                }
                .swipeActions { Button("Remove", role: .destructive) { remove(rule) } }
                .contextMenu { Button("Remove", systemImage: "trash", role: .destructive) { remove(rule) } }
            }
            HStack {
                TextField("Text the bank uses, e.g. AMZN MKTP", text: $text)
                    .autocorrectionDisabled()
                    .plainTextEntry()
                    .submitLabel(.done)
                    .focused($typing)
                    .onSubmit { add(text) }
                Button("Add") { add(text) }
                    .buttonStyle(.borderless)
                    .disabled(text.trimmingCharacters(in: .whitespaces).isEmpty)
            }
            .id("payee:bankName")
            // The name just added is a row above the field: it would push it behind the keyboard.
            .onChange(of: rules.count) { old, new in if typing, new > old { withAnimation { scroll("payee:bankName") } } }
            if let error { FormErrorView(message: error) }
            ForEach(offered, id: \.self) { item in
                Button { add(item.match) } label: {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Add “\(item.match)”")
                        Text(item.raw).font(.footnote).foregroundStyle(Color.secondary)
                    }
                }
                .accessibilityHint("Seen in a bank file")
            }
            if let pending, pending.count > 0 {
                Button("Apply to \(pending.count) earlier transactions") { apply(rules) }
            }
        } header: {
            Text("Bank names")
        } footer: {
            Text("Bank files name the same place in different ways. A bank payee that contains one of these, ignoring case and punctuation, is named \(payee).")
        }
        .task(id: store.version) {
            let ids = rules.map { $0.text("id") }
            guard !ids.isEmpty, store.budget != nil else { pending = nil; return }
            pending = try? await PayeeRulePreview.read(store, only: ids)
        }
    }

    private func add(_ typed: String) {
        let match = typed.trimmingCharacters(in: .whitespaces)
        guard !match.isEmpty else { return }
        let rules = store.budget?.rows("payeeRules") ?? []
        if let taken = rules.first(where: { PayeeChoices.normalize($0.text("match")) == PayeeChoices.normalize(match) }) {
            error = takenMessage(match, owner: taken.text("payee"))
            return
        }
        let rule: JSON = ["id": .string(UUID().uuidString.lowercased()), "match": .string(match), "payee": .string(payee), "categoryId": .null]
        let name = payee
        store.workflow(["type": "savePayeeRule", "rule": rule]) {
            store.showToast(String(localized: "Bank payees with “\(match)” are now named \(name)."), undo: true)
        }
        text = ""
        error = nil
    }

    /// Why a bank name can't be added: it's already this payee's, or another rule has it.
    private func takenMessage(_ match: String, owner: String) -> String {
        if owner == payee { return String(localized: "“\(match)” is already one of \(payee)'s bank names.") }
        if owner.isEmpty { return String(localized: "“\(match)” is already a rule. Change it on the Import rules tab.") }
        return String(localized: "“\(match)” is already a rule for \(owner). Change it on the Import rules tab.")
    }

    private func remove(_ rule: JSON) {
        let match = rule.text("match")
        let id = rule.text("id")
        let name = payee
        store.workflow(["type": "deletePayeeRule", "id": .string(id)]) {
            store.showToast(String(localized: "Removed “\(match)” from \(name)."), undo: true)
        }
    }

    private func apply(_ rules: [JSON]) {
        guard let pending else { return }
        let count = pending.count
        store.workflow(["type": "reapplyPayeeRules", "ruleIds": JSON(rules.map { $0.text("id") }), "confirmedPreviewKey": .string(pending.key)]) {
            store.showToast(String(localized: "Updated \(transactionCount(count))."), undo: true)
        }
    }
}

private struct PayeeNameList: View {
    var title: String
    var names: [String]
    var selected: String
    var onPick: (String) -> Void
    @State private var search = ""

    var body: some View {
        let query = search.trimmingCharacters(in: .whitespaces)
        let shown = query.isEmpty ? names : names.filter { $0.localizedCaseInsensitiveContains(query) }
        AppList {
            ForEach(shown, id: \.self) { name in
                Button { onPick(name) } label: {
                    HStack {
                        Text(name).foregroundStyle(Color.primary)
                        Spacer()
                        if name == selected { Image(systemName: "checkmark").foregroundStyle(Color.urAccent).fontWeight(.semibold) }
                    }
                }
            }
            if shown.isEmpty && !query.isEmpty { ContentUnavailableView.search(text: query) }
        }
        .groupedList()
        .searchable(text: $search, prompt: "Search payees")
        .navigationTitle(title)
        .inlineTitle()
    }
}

// MARK: Import rule

private enum PayeeRuleRoute: Hashable { case category, payee }

/// What a rule's preview was worked out from.
private struct PayeeRuleKey: Hashable {
    var match: String
    var payee: String
    var category: String
    var child: String
    var version: Int
    /// Save & apply refused as stale (brief 03b): read again even on the same budget.
    var asked = 0
}

/// An import rule: the text to look for in the bank's payee, the name to rename it to and the
/// category to fill in, with how many transactions you already have it would change, worked out
/// by the engine (PayeeScreen.kt's RuleDialog).
private struct PayeeRuleEditor: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var original: JSON?

    /// The form starts on the rule's own fields, so its first frame has them. A new rule gets an
    /// id of its own, and `payee` as the name to rename to.
    init(rule: JSON?, payee: String = "") {
        original = rule
        let saved = rule?.text("id") ?? ""
        _id = State(initialValue: saved.isEmpty ? UUID().uuidString.lowercased() : saved)
        _match = State(initialValue: rule?.text("match") ?? "")
        _payee = State(initialValue: rule?.text("payee") ?? payee)
        _category = State(initialValue: rule?.text("categoryId") ?? "")
        _child = State(initialValue: rule?.text("subcategoryId") ?? "")
    }

    @State private var id: String
    @State private var match: String
    @State private var payee: String
    @State private var category: String
    /// The subcategory the rule fills in with its category, or empty (brief 03b).
    @State private var child: String
    /// The engine's preview for the rule as typed; nil when it couldn't work it out.
    @State private var changes: (key: PayeeRuleKey, found: PayeeRulePreview.Result?)?
    @State private var asked = 0
    @State private var names: [String] = []
    @State private var error: String?
    @State private var saving = false
    @State private var confirmDelete = false
    @State private var route: [PayeeRuleRoute] = []
    @State private var edits = FormEdits()

    private var ready: Bool { !match.trimmingCharacters(in: .whitespaces).isEmpty && (!payee.trimmingCharacters(in: .whitespaces).isEmpty || !category.isEmpty) }
    private var key: PayeeRuleKey { PayeeRuleKey(match: match, payee: payee, category: category, child: child, version: store.version, asked: asked) }
    /// The rule as typed has been tried a moment without an answer: only then does it say so.
    @State private var checkingSlow = false
    private var previewed: Bool { changes?.key == key }
    private var found: PayeeRulePreview.Result? { previewed ? changes?.found : nil }
    private var count: Int? { found?.count }
    private var rules: [JSON] { store.budget?.rows("payeeRules") ?? [] }
    private var index: Int? { rules.firstIndex { $0.text("id") == id } }

    var body: some View {
        NavigationStack(path: $route) {
            CompactForm {
                Section {
                    TextField("Bank payee contains", text: $match)
                        .autocorrectionDisabled()
                    HStack {
                        TextField("Rename to", text: $payee).wordsCapitalized()
                        if !names.isEmpty {
                            Button { route.append(.payee) } label: { Image(systemName: "list.bullet") }
                                .buttonStyle(.borderless)
                                .accessibilityLabel("Choose a payee")
                        }
                    }
                    NavigationLink(value: PayeeRuleRoute.category) {
                        PlanningPickerRow(icon: "tag", label: String(localized: "Category"), value: planningCategoryName(store.budget, category),
                                          placeholder: String(localized: "Keep category"))
                    }
                    ChildChoice(budget: store.budget, category: category, child: $child, label: String(localized: "Subcategory"))
                    if !category.isEmpty {
                        Button { category = "" } label: { Label("Keep the category instead", systemImage: "xmark.circle") }
                    }
                } footer: {
                    status
                }
                if ready, let count, count > 0 {
                    Section {
                        Button(action: { save(apply: true) }) {
                            Label("Save & apply to \(count) transactions", systemImage: "wand.and.stars")
                        }
                        .disabled(saving)
                    } footer: {
                        Text("Renames and categorizes the transactions you already have that this rule matches, as one change you can undo.")
                    }
                }
                if original != nil, let index {
                    Section {
                        Button { reorder("up") } label: { Label("Move earlier", systemImage: "arrow.up") }.disabled(index == 0 || saving)
                        Button { reorder("down") } label: { Label("Move later", systemImage: "arrow.down") }.disabled(index == rules.count - 1 || saving)
                    } footer: {
                        Text("The longest pattern wins; list order breaks ties.")
                    }
                    Section {
                        Button("Delete rule", role: .destructive) { confirmDelete = true }.frame(maxWidth: .infinity)
                    }
                }
                if let error { FormErrorView(message: error) }
            }
            .navigationTitle(original == nil ? "Add import rule" : "Import rule")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { CancelButton(edits: edits, saving: saving) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    SlowSpinner(busy: saving) {
                        Button("Save") { save(apply: false) }.fontWeight(.semibold).disabled(!ready)
                    }
                }
            }
            .navigationDestination(for: PayeeRuleRoute.self) { destination($0) }
            .confirmationDialog("Delete this rule?", isPresented: $confirmDelete, titleVisibility: .visible) {
                Button("Delete", role: .destructive, action: delete)
            } message: {
                Text("It won't rename or categorize imported transactions any more. Transactions it already changed stay as they are.")
            }
        }
        .sheetDetents([.medium, .large])
        .asksBeforeDiscarding(edits, saving: saving)
        .retainingEditorDraft("payeeRule", values: ["match": .string(match), "payee": .string(payee), "category": .string(category), "child": .string(child)], edits: edits)
        .onChange(of: category) { old, new in if old != new { child = "" } }
        .task(id: key) { await preview() }
        .whenSlow(ready && !previewed, $checkingSlow)
        .task(id: store.version) {
            if let found = try? await PayeeList.load(store), !Task.isCancelled { names = found.map(\.name) }
        }
    }

    @ViewBuilder private var status: some View {
        VStack(alignment: .leading, spacing: 6) {
            if match.trimmingCharacters(in: .whitespaces).isEmpty {
                Text("Enter the text to look for in the bank's payee, e.g. CARREFOUR.")
            } else if !ready {
                Text("Choose a new name, a category, or both.").foregroundStyle(Color.urWarning)
            } else if previewed {
                if let count, count > 0 {
                    Text("Applied to existing transactions, it would rename or categorize \(count) transactions.")
                } else if count != nil {
                    Text("It wouldn't change any transactions you already have.")
                }
            } else {
                // Its line's room is kept while the rule is tried, so the words under it don't move;
                // what it's doing shows only once that takes a moment.
                HStack(spacing: 6) {
                    ProgressMark(busy: true)
                    Text("Checking your transactions…")
                }
                .opacity(checkingSlow ? 1 : 0)
            }
            Text("A rule matches when the bank's payee contains its text from the start of a word, ignoring case and punctuation; the longest match wins. It renames the payee and fills in the category if there's none.")
        }
    }

    /// The rule as typed, keeping any fields this editor doesn't show.
    private var record: JSON {
        var rule = original ?? [:]
        rule["id"] = .string(id)
        rule["match"] = .string(match.trimmingCharacters(in: .whitespaces))
        rule["payee"] = .string(payee.trimmingCharacters(in: .whitespaces))
        rule["categoryId"] = JSON.text(orNull: category)
        rule["subcategoryId"] = JSON.text(orNull: category.isEmpty ? "" : child)
        return rule
    }

    private func preview() async {
        let key = key
        guard ready, store.budget != nil else { return }
        try? await Task.sleep(for: .milliseconds(300))
        if Task.isCancelled { return }
        let found = try? await PayeeRulePreview.read(store, rule: record, only: [id])
        if !Task.isCancelled { changes = (key, found) }
    }

    @ViewBuilder private func destination(_ route: PayeeRuleRoute) -> some View {
        switch route {
        case .category:
            CategoryPicker(title: String(localized: "Category"), selected: category, includePayment: false) { picked in
                category = picked
                self.route = []
            }
        case .payee:
            PayeeNameList(title: String(localized: "Rename to"), names: names, selected: payee.trimmingCharacters(in: .whitespaces)) { picked in
                payee = picked
                self.route = []
            }
        }
    }

    private func save(apply: Bool) {
        guard ready else { return }
        let rule = record
        let guarded = original.map { (collection: "payeeRules", record: $0) }
        let count = count
        // Saved through the engine, which keeps fields this editor doesn't show and checks the pair;
        // applied, with the key of the count shown (STALE_PREVIEW when the transactions moved on).
        var action: JSON = ["type": "savePayeeRule", "rule": rule]
        if apply {
            action["apply"] = true
            if let found { action["confirmedPreviewKey"] = .string(found.key) }
        }
        saving = true
        error = nil
        Task {
            defer { saving = false }
            do {
                try await store.committing("workflow", ["action": action], original: guarded)
                if apply {
                    store.showToast(String(localized: "Saved the rule and updated \(transactionCount(count ?? 0))."), undo: true)
                } else {
                    store.showToast(guarded == nil ? String(localized: "Added the rule.") : String(localized: "Saved the rule."), undo: true)
                }
                dismiss()
            } catch {
                // Refused as stale: the editor stays open on what's typed, says why in the engine's words,
                // and reads the count again. Never sent again by itself.
                if apply && error.serviceCode == EngineCodes.stale { asked += 1 }
                self.error = error.localizedDescription
            }
        }
    }

    private func reorder(_ direction: String) {
        let id = id
        saving = true
        error = nil
        Task {
            defer { saving = false }
            do {
                try await store.committing("workflow", ["action": ["type": "reorderPayeeRule", "id": .string(id), "direction": .string(direction)]])
            } catch {
                self.error = error.localizedDescription
            }
        }
    }

    private func delete() {
        guard let original else { return }
        let id = id
        saving = true
        Task {
            defer { saving = false }
            do {
                try await store.committing("workflow", ["action": ["type": "deletePayeeRule", "id": .string(id)]],
                                                original: (collection: "payeeRules", record: original))
                store.showToast(String(localized: "Deleted the rule."), undo: true)
                dismiss()
            } catch {
                self.error = error.localizedDescription
            }
        }
    }
}

// MARK: Subcategory of a default or a rule

/// A payee's default or a rule's subcategory under its category (brief 03b): none, or one of the
/// category's active subcategories. A saved one that can't be chosen any more says so: the
/// category alone is filled in until it's changed.
private struct ChildChoice: View {
    var budget: JSON?
    var category: String
    @Binding var child: String
    var label: String

    var body: some View {
        let index = SubcategoryIndex(budget: budget ?? [:])
        let active = index.canHaveChildren(category) ? index.children(category).filter { !$0.archived } : []
        let saved = child.isEmpty ? nil : index.get(child)
        let available = child.isEmpty || active.contains { $0.id == child }
        if !active.isEmpty || !available {
            // In the icon column, as the Category row above it (A6-F96).
            Picker(selection: $child) {
                Text("No subcategory").tag("")
                ForEach(active, id: \.id) { Text($0.name).tag($0.id) }
                if !available { Text(saved?.name ?? String(localized: "Deleted subcategory")).tag(child) }
            } label: {
                Label { Text(label) } icon: { Image(systemName: "arrow.turn.down.right").foregroundStyle(.secondary) }
            }
            if !available {
                let parent = planningCategoryName(budget, category) ?? ""
                Label {
                    if let saved {
                        Text("Needs updating: \(saved.name) can't be chosen any more, so \(parent) alone is filled in.")
                    } else {
                        Text("Needs updating: its subcategory no longer exists, so \(parent) alone is filled in.")
                    }
                } icon: {
                    Image(systemName: "exclamationmark.triangle")
                }
                .font(.footnote).foregroundStyle(Color.urWarning)
            }
        }
    }
}

/// A rule's or a payee default's category, with its subcategory when it has one: "Food › Coffee".
func planningPairName(_ budget: JSON?, _ record: JSON) -> String? {
    guard let parent = planningCategoryName(budget, record.text("categoryId")) else { return nil }
    let child = record.text("subcategoryId")
    guard !child.isEmpty, let budget, let name = SubcategoryIndex(budget: budget).get(child)?.name else { return parent }
    return subcategoryPath(parent, name)
}
