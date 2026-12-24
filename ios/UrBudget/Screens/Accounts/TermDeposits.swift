import SwiftUI
import UniformTypeIdentifiers

extension JSON {
    var isSavingsAccount: Bool {
        let chosen = text("accountType")
        let type = chosen.isEmpty ? self["source"].text("type") : chosen
        return text("kind") == "cash" && flag("onBudget", true) && type == "savings"
    }
}

/// The same engine projection backs the register's certificate list and the
/// cross-bank ladder. Only the register offers posting actions.
struct TermDepositEntry: View {
    @Environment(BudgetStore.self) private var store
    var account = ""
    var savings = false
    private var title: String {
        if savings { return account.isEmpty ? String(localized: "Savings & Deposits") : String(localized: "Savings") }
        return String(localized: "Term deposits")
    }
    @State private var open = false
    @State private var alerts = Loaded<JSON>()
    private var due: Int64 { alerts.value?.long("due") ?? 0 }

    var body: some View {
        Button { open = true } label: {
            HStack {
                Label(title, systemImage: savings ? "banknote" : "calendar.badge.clock")
                Spacer()
                if due > 0 { Text("\(String(due)) due").foregroundStyle(.secondary) }
                else if let date = alerts.value?.rows("reminders").first?.text("date") { Text(date).foregroundStyle(.secondary) }
                Image(systemName: "chevron.forward").font(.caption)
            }
        }
        .loadPage("termDepositAlerts", scope: [account, Dates.today, savings ? "savings" : "termDeposit"], version: store.version, into: $alerts) {
            if savings { return [:] }
            return try await store.query("termDepositAlerts", ["accountId": .string(account), "today": .string(Dates.today)])
        }
        .sheet(isPresented: $open) {
            NavigationStack { DepositList(account: account, month: store.month, title: title, savings: savings) }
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

    let title: String
    let savings: Bool
    private var command: String { savings ? "savings" : "termDeposit" }
    @State private var realValues: RealValuesRequest?
    @State private var file: TextFile?
    @State private var exporting = false

    private var filter: JSON {
        var p: JSON = ["from": .string(from), "to": .string(to), "today": .string(Dates.today)]
        if !account.isEmpty { p["accountId"] = .string(account) }
        else if !bank.isEmpty { p["accountIds"] = [.string(bank)] }
        return p
    }

    init(account: String, month: String, title: String, savings: Bool) {
        self.title = title
        self.savings = savings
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
                        let banks = store.budget?.rows("accounts").filter { $0.text("accountType") == "termDeposit" || (savings && $0.isSavingsAccount) } ?? []
                        ForEach(banks.indices, id: \.self) { i in
                            Text(banks[i].text("name")).tag(banks[i].text("id"))
                        }
                    }
                    monthPicker(String(localized: "From"), $from)
                    monthPicker(String(localized: "To"), $to)
                    if savings {
                        Button { exportReport() } label: { Label("Export CSV", systemImage: "square.and.arrow.up") }
                            .disabled(loading || !loaded.current)
                    }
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
        .navigationTitle(title)
        .fileExporter(isPresented: $exporting, document: file, contentType: .commaSeparatedText, defaultFilename: "urbudget-savings-\(from)-\(to).csv") { result in
            if case .failure(let problem) = result { error = problem.localizedDescription }
        }
        .realValuesConfirmation($realValues)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } } }
        .pageProgress(loaded)
        .loadPage(command + "Page", scope: [account, bank, from, to, Dates.today], version: store.version, into: $loaded) {
            try await store.query(command + "Page", filter)
        }
        .sheet(isPresented: Binding(get: { form != nil }, set: { if !$0 { form = nil } })) {
            if let form { NavigationStack { DepositEditor(form: form, command: command) } }
        }
    }

    private func exportReport() {
        let requested = filter
        loading = true
        Task {
            defer { loading = false }
            do {
                let csv = try await store.query("savingsCsv", requested)
                guard requested == filter else { return }
                file = TextFile(data: Data(csv.string.utf8))
                RealValuesRequest.ask(.export, into: $realValues) { exporting = true }
            } catch { self.error = error.localizedDescription }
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
                if row["hideAmount"] != true {
                    Text(amounts: money(row.long("amount"), store.currency)).monospacedDigit()
                }
            }
            if !row.text("detail").isEmpty {
                Text(AmountPrivacy.shared.hidden ? AmountPrivacy.mask : row.text("detail")).font(.footnote).foregroundStyle(.secondary)
            }
            if case .int(let percent) = row["barPercent"], !AmountPrivacy.shared.hidden {
                GeometryReader { proxy in
                    Capsule().fill(Color.accentColor.opacity(0.14)).overlay(alignment: .leading) {
                        Capsule().fill(Color.accentColor).frame(width: proxy.size.width * CGFloat(percent) / 100)
                    }
                }.frame(height: 5).accessibilityHidden(true)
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
                form = try await store.query(command + "Form", params)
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

    let command: String

    init(form: JSON, command: String) {
        self.command = command
        self.form = form
        var inputs = form["params"]
        for field in form.rows("fields") { inputs[field.text("name")] = field["value"] }
        _params = State(initialValue: inputs)
    }

    var body: some View {
        Form {
            if !form.text("message").isEmpty { Text(form.text("message")).foregroundStyle(.secondary) }
            ForEach(form.rows("review").indices, id: \.self) { i in
                let review = form["review"][i]
                LabeledContent(review.text("label")) {
                    Text(amounts: money(review.long("before"), store.currency) + " → " + money(review.long("after"), store.currency))
                        .monospacedDigit()
                }
            }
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
                        do { try await store.committing(command, params); dismiss() }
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
        case "date":
            DayPicker(title: label, iso: Binding(get: { binding.wrappedValue }, set: { value in
                if name == "date" && params.text("through") == binding.wrappedValue { params["through"] = .string(value) }
                binding.wrappedValue = value
            }))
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

/// Uses today's full-budget projection independently of the month being edited.
struct LiquidityEntry: View {
    @Environment(BudgetStore.self) private var store
    @State private var page = Loaded<JSON>()
    @State private var open = false

    var body: some View {
        Button { open = true } label: {
            HStack {
                Label("Liquidity", systemImage: "banknote")
                Spacer()
                if let badge = page.value?["badge"] {
                    VStack(alignment: .trailing) {
                        Text(amounts: badge.text("label") + " " + money(badge.long("amount"), store.currency))
                            .foregroundStyle(badge.flag("warning") ? Color.urNegative : Color.primary)
                        Text(amounts: badge.text("lockedLabel") + " " + money(badge.long("locked"), store.currency))
                            .foregroundStyle(.secondary)
                    }.font(.footnote).monospacedDigit()
                }
                Image(systemName: "chevron.forward").font(.caption)
            }
        }.buttonStyle(.borderless)
        .loadPage("liquidityPage", scope: Dates.today, version: store.version, into: $page) {
            try await store.query("liquidityPage", ["today": .string(Dates.today)])
        }
        .sheet(isPresented: $open) {
            NavigationStack {
                List {
                    if let problem = page.error { Text(problem).foregroundStyle(.red) }
                    if let data = page.value {
                        ForEach(data.rows("sections").indices, id: \.self) { i in
                            let group = data["sections"][i]
                            Section(group.text("title")) {
                                ForEach(group.rows("rows").indices, id: \.self) { j in
                                    let row = group["rows"][j]
                                    VStack(alignment: .leading, spacing: 5) {
                                        HStack {
                                            Text(row.text("title"))
                                            Spacer()
                                            if !row.flag("hideAmount") {
                                                Text(amounts: money(row.long("amount"), store.currency)).monospacedDigit()
                                            }
                                        }
                                        Text(AmountPrivacy.shared.hidden ? AmountPrivacy.mask : row.text("detail"))
                                            .font(.footnote).foregroundStyle(.secondary)
                                    }
                                }
                            }
                        }
                    }
                }.pageProgress(page)
                .navigationTitle("Liquidity")
                .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { open = false } } }
            }
        }
    }
}
