import SwiftUI

/// A step on a certificate or a savings account: what its form is asked for.
struct DepositAsk: Equatable {
    enum Command: String { case certificate = "termDeposit", savings }
    var command: Command
    var mode: String
    /// The certificate, category or dated entry it's about.
    var id = ""
    var category = ""
    /// The bank entry it settles.
    var match = ""

    fileprivate func params(account: String) -> JSON {
        var params: JSON = ["mode": .string(mode), "accountId": .string(account), "today": .string(Dates.today)]
        if !id.isEmpty { params["id"] = .string(id) }
        if !category.isEmpty { params["categoryId"] = .string(category) }
        if !match.isEmpty { params["match"] = .string(match) }
        return params
    }
}

/// A form as the engine asks it (deposits/views.rs, savings/views.rs), open for one step.
struct DepositFormRequest: Identifiable {
    let id = UUID()
    var ask: DepositAsk
    var account: String
    var form: JSON
}

/// Opens the forms of a page or card: it reads one, then the sheet comes up filled in. A form
/// that can't be had is said in a toast, and nothing opens.
@MainActor @Observable final class DepositDesk {
    var form: DepositFormRequest?
    private(set) var busy = false

    func begin(_ ask: DepositAsk, account: String, store: BudgetStore) {
        guard !busy else { return }
        busy = true
        Task {
            do {
                let form = try await store.query(ask.command.rawValue + "Form", ask.params(account: account))
                self.form = DepositFormRequest(ask: ask, account: account, form: form)
            } catch {
                store.showToast(error.localizedDescription)
            }
            busy = false
        }
    }
}

/// Everything done to a certificate or a savings account goes through this one sheet. The engine
/// says what it asks, with its defaults, and checks it; saving is one change, which Undo takes back.
struct DepositFormSheet: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var request: DepositFormRequest

    @State private var ask: DepositAsk
    @State private var form: JSON
    @State private var values: [String: String]
    /// Few need them: open from the start only when one already says something, so nothing is
    /// saved out of sight.
    @State private var more: Bool
    @State private var saving = false
    /// The renewal's other form is being read.
    @State private var switching = false
    @State private var error: String?
    @State private var route: [String] = []
    @State private var edits = FormEdits()

    init(request: DepositFormRequest) {
        self.request = request
        let values = Self.values(request.form)
        _ask = State(initialValue: request.ask)
        _form = State(initialValue: request.form)
        _values = State(initialValue: values)
        _more = State(initialValue: request.form.flag("expanded"))
    }

    private static func values(_ form: JSON) -> [String: String] {
        Dictionary(form.rows("fields").map { ($0.text("name"), Deposits.shown($0, $0.text("value"))) }, uniquingKeysWith: { _, last in last })
    }

    private var renewing: Bool { ask.mode == "renewAll" || ask.mode == "renewPrincipal" }

    private var title: String {
        [renewing ? String(localized: "Renew") : form.text("title"), form["term"].text("reference")].filter { !$0.isEmpty }.joined(separator: " ")
    }

    var body: some View {
        let fields = form.rows("fields")
        let entries = fields.filter { $0.text("role") == "entry" && !$0.flag("more") }
        let certificates = fields.filter { $0["term"].isObject }
        let main = fields.filter { field in !field.flag("more") && !field["term"].isObject && field.text("role") != "entry" }
        let extra = fields.filter { $0.flag("more") }
        NavigationStack(path: $route) {
            CompactForm {
                if renewing {
                    Section {
                        Picker("Profit", selection: Binding(get: { ask.mode }, set: renew)) {
                            Text("Keep the profit in").tag("renewAll")
                            Text("Pay the profit out").tag("renewPrincipal")
                        }
                        .pickerStyle(.segmented)
                        .listRowInsets(EdgeInsets())
                        .listRowBackground(Color.clear)
                    }
                }
                if form["term"].isObject || !form.rows("review").isEmpty || !form.text("message").isEmpty {
                    Section {
                        if form["term"].isObject { ValueRow(title: Deposits.locked, value: money(form["term"].long("principal"), store.currency)) }
                        if let total = Deposits.total(form, values, currency: store.currency) {
                            LabeledContent(total.label) {
                                Text(amounts: total.value).monospacedDigit().fontWeight(.semibold).foregroundStyle(Color.primary).contentTransition(.numericText())
                            }
                            .animation(.snappy(duration: 0.25), value: total)
                        }
                        ForEach(Array(form.rows("review").enumerated()), id: \.offset) { _, line in review(line) }
                    } footer: {
                        if !form.text("message").isEmpty { Text(form.text("message")) }
                    }
                }
                if !entries.isEmpty { Section { ForEach(entries, id: \.fieldName) { control($0) } } }
                if !main.isEmpty { Section { ForEach(main, id: \.fieldName) { control($0) } } }
                if !certificates.isEmpty {
                    Section {
                        ForEach(certificates, id: \.fieldName) { field in
                            VStack(alignment: .leading, spacing: 2) {
                                AmountField(title: field["term"].text("name"), text: value(field), prompt: "")
                                Text(amounts: money(field["term"].long("principal"), store.currency)).font(.footnote).monospacedDigit().foregroundStyle(Color.secondary)
                            }
                        }
                    } header: {
                        Text("Profit paid on each").textCase(nil)
                    } footer: {
                        Text("Leave out the ones this credit doesn't cover.")
                    }
                }
                if !extra.isEmpty {
                    Section {
                        DisclosureGroup("More options", isExpanded: $more) { ForEach(extra, id: \.fieldName) { control($0) } }
                    }
                }
                if let error { FormErrorView(message: error) }
            }
            .lockedWhileSaving(saving || switching)
            .navigationTitle(title)
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { CancelButton(edits: edits, saving: saving) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) { SaveButton(title: form.text("save"), saving: saving, action: save).disabled(switching) }
            }
            .navigationDestination(for: String.self) { name in
                if let field = fields.first(where: { $0.text("name") == name }) {
                    DepositChoiceList(field: field, chosen: values[name] ?? "") { id in
                        choose(field, id)
                        route = []
                    }
                }
            }
        }
        .notingEdits(edits, .object(values.mapValues(JSON.string)))
        .asksBeforeDiscarding(edits, saving: saving)
    }

    /// Takes a value, and with a choice what comes with it (a bank entry's date, account and amount).
    private func choose(_ field: JSON, _ value: String) {
        let name = field.text("name")
        // Interest usually covers everything up to the day it was paid.
        if name == "date", let through = values["through"], through == values["date"] { values["through"] = value }
        values[name] = value
        if let choice = field.rows("options").first(where: { $0.text("id") == value }) {
            let fields = form.rows("fields")
            for (key, given) in choice["defaults"].object { values[key] = Deposits.shown(fields.first { $0.text("name") == key } ?? .null, given.string) }
        }
    }

    private func value(_ field: JSON) -> Binding<String> {
        let name = field.text("name")
        return Binding(get: { values[name] ?? "" }, set: { choose(field, $0) })
    }

    /// A renewal keeps the profit in or pays it out: one form, with what's typed carried across.
    private func renew(_ mode: String) {
        guard mode != ask.mode, !switching else { return }
        var next = ask
        next.mode = mode
        switching = true
        error = nil
        Task {
            do {
                let other = try await store.query(next.command.rawValue + "Form", next.params(account: request.account))
                let start = Self.values(other)
                withAnimation(.snappy(duration: 0.3)) {
                    values = start.merging(values.filter { start[$0.key] != nil }) { _, typed in typed }
                    form = other
                    ask = next
                }
            } catch { self.error = error.localizedDescription }
            switching = false
        }
    }

    private func save() {
        attempt($error, saving: $saving) {
            var params = form["params"]
            let amounts = Set(form.rows("fields").filter { $0.text("kind") == "money" }.map { $0.text("name") })
            for (name, value) in values { params[name] = .string(amounts.contains(name) ? Deposits.plain(value) : value) }
            try await store.committing(ask.command.rawValue, params)
            if let done { store.showToast(done, undo: true) }
            dismiss()
        }
    }

    /// What was recorded ("Certificate 0007 · Renewed"), with Undo beside it; a change to settings says nothing.
    private var done: String? {
        if ask.command == .savings { return ask.mode == "credit" ? String(localized: "Interest Received") : nil }
        switch ask.mode {
        case "open", "existing", "payout", "partial", "redeem", "renewPrincipal", "renewAll":
            let name = form["term"].text("name")
            return [name.isEmpty ? values["reference"] ?? "" : name, Deposits.step(ask.mode)].filter { !$0.isEmpty }.joined(separator: " · ")
        case "batch": return String(localized: "One payment for several")
        default: return nil
        }
    }

    // MARK: Rows

    /// What the change does to a figure: as it is, then as it will be.
    private func review(_ line: JSON) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(line.text("label")).font(.footnote).foregroundStyle(Color.secondary)
            HStack(spacing: 8) {
                Text(amounts: money(line.long("before"), store.currency)).foregroundStyle(Color.secondary)
                Image(systemName: "arrow.forward").font(.footnote.weight(.semibold)).foregroundStyle(Color.secondary).accessibilityHidden(true)
                Text(amounts: money(line.long("after"), store.currency)).fontWeight(.semibold)
            }
            .monospacedDigit()
        }
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder private func control(_ field: JSON) -> some View {
        let label = field.text("label")
        switch field.text("kind") {
        case "choice" where !field.text("role").isEmpty: picker(field)
        case "choice":
            Picker(label, selection: value(field)) {
                ForEach(field.rows("options"), id: \.idText) { Text($0.text("name")).tag($0.text("id")) }
            }
        case "date": DayPicker(title: label, iso: value(field))
        case "money": AmountField(title: label, text: value(field))
        case "percent":
            LabeledContent(label) {
                TextField("0", text: value(field)).decimalKeyboard().monospacedDigit().multilineTextAlignment(AmountField.endAlignment).amountDirection()
                    .accessibilityLabel(Text(verbatim: label))
            }
        default:
            LabeledContent(label) {
                TextField("", text: value(field)).multilineTextAlignment(.trailing).autocorrectionDisabled().accessibilityLabel(Text(verbatim: label))
            }
        }
    }

    /// An account, a category or a bank entry: what's chosen, and its list a tap away.
    private func picker(_ field: JSON) -> some View {
        let chosen = field.rows("options").first { $0.text("id") == (values[field.text("name")] ?? "") }
        let entry = chosen?["entry"] ?? .null
        return NavigationLink(value: field.text("name")) {
            VStack(alignment: .leading, spacing: 2) {
                Text(field.text("label")).font(entry.isObject ? .footnote : .body).foregroundStyle(entry.isObject ? Color.secondary : Color.primary)
                if entry.isObject {
                    HStack {
                        Text(entry.text("payee")).lineLimit(1)
                        Spacer(minLength: 12)
                        Text(amounts: money(entry.long("amount"), store.currency)).monospacedDigit()
                    }
                }
            }
            .badge(entry.isObject ? nil : Text(chosen.map { $0.text("label").isEmpty ? $0.text("name") : $0.text("label") } ?? ""))
        }
    }
}

private extension JSON {
    var fieldName: String { text("name") }
}

/// The list behind a form's account, category or bank entry, drawn as the app's own pickers are.
private struct DepositChoiceList: View {
    @Environment(BudgetStore.self) private var store
    var field: JSON
    var chosen: String
    var onPick: (String) -> Void
    @State private var search = ""

    private struct Group: Identifiable {
        var id: String
        var options: [JSON]
    }

    /// The choices under their groups, in the order they come.
    private var groups: [Group] {
        let query = search.trimmingCharacters(in: .whitespaces)
        var groups: [Group] = []
        for option in field.rows("options") where query.isEmpty || found(option, query) {
            let name = option.text("group")
            if groups.last?.id == name { groups[groups.count - 1].options.append(option) } else { groups.append(Group(id: name, options: [option])) }
        }
        return groups
    }

    private func found(_ option: JSON, _ query: String) -> Bool {
        let entry = option["entry"]
        let terms: [String] = entry.isObject
            ? [entry.text("payee"), entry.text("account"), Money.date(entry.text("date"))] + (AmountPrivacy.shared.hidden ? [] : [money(entry.long("amount"), store.currency)])
            : [option.text("label"), option.text("name"), option.text("group")]
        return terms.contains { $0.localizedCaseInsensitiveContains(query) }
    }

    var body: some View {
        let list = AppList {
            ForEach(groups) { group in
                Section {
                    ForEach(group.options, id: \.idText) { option in
                        Button { onPick(option.text("id")) } label: { row(option) }
                    }
                } header: {
                    if !group.id.isEmpty { Text(group.id).textCase(nil) }
                }
            }
        }
        .groupedList()
        .navigationTitle(field.text("label"))
        .inlineTitle()
        if field.rows("options").count > 10 {
            list.searchable(text: $search, placement: .navigationBarDrawer(displayMode: .always))
        } else {
            list
        }
    }

    private func row(_ option: JSON) -> some View {
        let entry = option["entry"]
        let account = field.text("role") == "account" ? store.budget?.row("accounts", id: option.text("id")) : nil
        return HStack(spacing: 12) {
            if let account { AccountIcon(account: account) }
            VStack(alignment: .leading, spacing: 2) {
                Text(entry.isObject ? entry.text("payee") : option.text("label").isEmpty ? option.text("name") : option.text("label")).foregroundStyle(Color.primary)
                if entry.isObject {
                    Text(verbatim: "\(Money.date(entry.text("date"))) · \(entry.text("account"))").font(.footnote).foregroundStyle(Color.secondary)
                }
            }
            Spacer()
            if entry.isObject {
                Text(amounts: money(entry.long("amount"), store.currency)).monospacedDigit().lineLimit(1).layoutPriority(1).foregroundStyle(Color.primary)
            }
            if option.text("id") == chosen { Image(systemName: "checkmark").foregroundStyle(Color.urAccent).fontWeight(.semibold) }
        }
        .contentShape(Rectangle())
    }
}
