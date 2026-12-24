import SwiftUI

/// The same engine projection backs the register's certificate list and the
/// cross-bank ladder. Only the register offers posting actions.
struct TermDepositEntry: View {
    @Environment(BudgetStore.self) private var store
    var account = ""
    @State private var open = false
    @State private var alerts = Loaded<JSON>()
    private var due: Int64 { alerts.value?.long("due") ?? 0 }

    var body: some View {
        Button { open = true } label: {
            HStack {
                Label("Term deposits", systemImage: "calendar.badge.clock")
                Spacer()
                if due > 0 { Text("\(String(due)) due").foregroundStyle(.secondary) }
                else if let date = alerts.value?.rows("reminders").first?.text("date") { Text(date).foregroundStyle(.secondary) }
                Image(systemName: "chevron.forward").font(.caption)
            }
        }
        .loadPage("termDepositAlerts", scope: [account, Dates.today], version: store.version, into: $alerts) {
            try await store.query("termDepositAlerts", ["accountId": .string(account), "today": .string(Dates.today)])
        }
        .sheet(isPresented: $open) {
            NavigationStack { DepositList(account: account, month: store.month) }
        }
    }
}

private struct DepositList: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let account: String
    @State private var bank: String
    @State private var from: String
    @State private var to: String
    @State private var loaded = Loaded<JSON>()
    @State private var form: JSON?
    @State private var loading = false
    @State private var error: String?

    init(account: String, month: String) {
        self.account = account
        _bank = State(initialValue: account)
        _from = State(initialValue: account.isEmpty ? month : String(Dates.today.prefix(4)) + "-01")
        _to = State(initialValue: account.isEmpty ? month : String(Dates.today.prefix(7)))
    }

    var body: some View {
        List {
            if account.isEmpty {
                Section {
                    Picker("Account", selection: $bank) {
                        Text("All banks").tag("")
                        let banks = store.budget?.rows("accounts").filter { $0.text("accountType") == "termDeposit" } ?? []
                        ForEach(banks.indices, id: \.self) { i in
                            Text(banks[i].text("name")).tag(banks[i].text("id"))
                        }
                    }
                    monthPicker(String(localized: "From"), $from)
                    monthPicker(String(localized: "To"), $to)
                }
            }
            if let error { Text(error).foregroundStyle(.red) }
            if let problem = loaded.error { Text(problem).foregroundStyle(.red) }
            if let page = loaded.value {
                ForEach(page.rows("sections").indices, id: \.self) { i in
                    let section = page["sections"][i]
                    Section(section.text("title")) {
                        ForEach(section.rows("rows").indices, id: \.self) { j in
                            line(section["rows"][j])
                        }
                    }
                }
            }
        }
        .navigationTitle("Term deposits")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } } }
        .pageProgress(loaded)
        .loadPage("termDepositPage", scope: [bank, from, to, Dates.today], version: store.version, into: $loaded) {
            try await store.query("termDepositPage", [
                "accountId": .string(bank), "from": .string(from), "to": .string(to), "today": .string(Dates.today)
            ])
        }
        .sheet(isPresented: Binding(get: { form != nil }, set: { if !$0 { form = nil } })) {
            if let form { NavigationStack { DepositEditor(form: form) } }
        }
    }

    private func monthPicker(_ label: String, _ month: Binding<String>) -> some View {
        DayPicker(title: label, iso: Binding(get: { month.wrappedValue + "-01" }, set: { month.wrappedValue = String($0.prefix(7)) }))
    }

    private func line(_ row: JSON) -> some View {
        VStack(alignment: .leading, spacing: 7) {
            HStack {
                Text(row.text("title")).fontWeight(.medium)
                Spacer()
                Text(amounts: money(row.long("amount"), store.currency)).monospacedDigit()
            }
            if !row.text("detail").isEmpty {
                Text(AmountPrivacy.shared.hidden ? AmountPrivacy.mask : row.text("detail")).font(.footnote).foregroundStyle(.secondary)
            }
            if !account.isEmpty {
                let actions = row.rows("actions")
                if let first = actions.first {
                    HStack {
                        Button(first.text("label")) { begin(first) }
                        if actions.count > 1 {
                            Spacer()
                            Menu("More") {
                                ForEach(actions.indices.dropFirst(), id: \.self) { i in
                                    Button(actions[i].text("label")) { begin(actions[i]) }
                                }
                            }
                        }
                    }.buttonStyle(.borderless).disabled(loading || !loaded.current)
                }
            }
        }.padding(.vertical, 4)
    }

    private func begin(_ action: JSON) {
        loading = true
        Task {
            defer { loading = false }
            do {
                var params = action["params"]
                params["today"] = .string(Dates.today)
                form = try await store.query("termDepositForm", params)
            } catch { self.error = error.localizedDescription }
        }
    }
}

private struct DepositEditor: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let form: JSON
    @State private var params: JSON
    @State private var saving = false
    @State private var error: String?

    init(form: JSON) {
        self.form = form
        var inputs = form["params"]
        for field in form.rows("fields") { inputs[field.text("name")] = field["value"] }
        _params = State(initialValue: inputs)
    }

    var body: some View {
        Form {
            ForEach(form.rows("fields").indices, id: \.self) { index in
                control(form["fields"][index])
            }
            if let error { Text(error).foregroundStyle(.red) }
        }
        .navigationTitle(form.text("title"))
        .navigationBarTitleDisplayMode(.inline)
        .interactiveDismissDisabled(saving)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button(form.text("cancel")) { dismiss() }.disabled(saving) }
            ToolbarItem(placement: .confirmationAction) {
                Button(form.text("save")) {
                    saving = true
                    Task {
                        defer { saving = false }
                        do { try await store.committing("termDeposit", params); dismiss() }
                        catch { self.error = error.localizedDescription }
                    }
                }.disabled(saving)
            }
        }
    }

    @ViewBuilder private func control(_ field: JSON) -> some View {
        let name = field.text("name")
        let label = AmountPrivacy.shared.hidden && name.hasPrefix("profit_") ? field.text("label").components(separatedBy: " · ").first ?? "" : field.text("label")
        let values = field.rows("options")
        let binding = Binding<String>(get: { params.text(name) }, set: { value in
            params[name] = .string(value)
            if let choice = values.first(where: { $0.text("id") == value }), case .object(let defaults) = choice["defaults"] {
                for (key, v) in defaults { params[key] = v }
            }
        })
        switch field.text("kind") {
        case "choice":
            Picker(label, selection: binding) {
                ForEach(values.indices, id: \.self) { i in
                    let text = values[i].text("name")
                    let hide = AmountPrivacy.shared.hidden && name.lowercased().hasSuffix("transactionid") && !values[i].text("id").isEmpty
                    Text(hide ? text.components(separatedBy: " · ").dropLast().joined(separator: " · ") : text).tag(values[i].text("id"))
                }
            }
        case "date": DayPicker(title: label, iso: binding)
        case "money": AmountField(title: label, text: binding)
        default: TextField(label, text: binding).autocorrectionDisabled()
        }
    }
}

/// Scoped exactly like the selected investment view. The engine keeps broker
/// performance and deposit earnings separate and combines only like figures.
struct DepositReportSection: View {
    @Environment(BudgetStore.self) private var store
    let focus: String
    let filter: JSON
    @State private var loaded = Loaded<JSON>()

    var body: some View {
        Section {
            if let problem = loaded.error { Text(problem).foregroundStyle(.red) }
            if let page = loaded.value {
                let rows = page["sections"][0].rows("rows")
                ForEach(rows.indices, id: \.self) { i in
                    HStack {
                        Text(rows[i].text("title"))
                        Spacer()
                        Text(amounts: money(rows[i].long("amount"), store.currency)).monospacedDigit()
                    }
                }
                if !page.text("note").isEmpty { Text(page.text("note")).font(.footnote).foregroundStyle(.secondary) }
            }
        } header: { Text("Term deposits") }
        .pageProgress(loaded)
        .loadPage("termDepositPage", scope: [focus, filter.text("from"), filter.text("to"), filter.text("today")] + filter["accountIds"].array.map(\.string), version: store.version, into: $loaded) {
            var params = filter
            params["focus"] = .string(focus)
            return try await store.query("termDepositPage", params)
        }
    }
}
