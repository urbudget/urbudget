import SwiftUI
import UniformTypeIdentifiers

/// Settings & data: appearance and device preferences, the open budget's name, currency and formats,
/// flag names, JSON backups that work with desktop and Android, the engine's CSV exports, and the version.
struct SettingsView: View {
    @Environment(BudgetStore.self) private var store
    @AppStorage("theme") private var theme = "system"
    /// Read by the store when the app comes to the foreground.
    @AppStorage("automaticSchedules") private var automaticSchedules = true
    /// Read by the transaction editor, as the desktop's preference of the same name.
    @AppStorage("newCleared") private var newCleared = false
    @AppStorage("showNeeded") private var showNeeded = true
    @AppStorage("showTargetBars") private var showTargetBars = true
    @AppStorage("showUpcoming") private var showUpcoming = true
    @AppStorage("startPage") private var startPage = "budget"
    /// Read by UsageCounts each time the app comes to the front.
    @AppStorage(UsageCounts.key) private var usageCounts = true
    /// Read by Budget: its tips show unless this is "off" (Guide.swift).
    @AppStorage(Guide.tipsKey) private var guideTips = "on"
    @State private var name = ""
    @State private var namingIdentity: String?
    @FocusState private var naming: Bool
    @State private var nameError: String?
    /// The budget's own settings being saved, by a name for each. A picker shows its new value
    /// meanwhile: showing the saved one until the budget was published again, it sprang back and
    /// then over.
    @State private var saving: [String: String] = [:]
    @State private var editingFlags = false
    @State private var export: LibraryExport?
    @State private var exporting = false
    /// Asks before the file leaves while amounts are hidden (AmountPrivacy).
    @State private var realValues: RealValuesRequest?
    @State private var importing = false
    @State private var pendingImport: Data?
    @State private var reportFrom = Dates.addMonths(Dates.currentMonth, -11)
    @State private var reportThrough = Dates.currentMonth
    /// Which export is being prepared, for its progress indicator.
    @State private var preparing: String?
    @State private var error: String?
    /// A bank file or YNAB being brought in, from Imports.
    @State private var importSheet: ImportSheet?

    private enum ImportSheet: String, Identifiable {
        case bankFile, ynab
        var id: String { rawValue }
    }

    init() {}

    var body: some View {
        // Opened from search (Request 57), it scrolls to the setting: each one's `.id` is its anchor.
        ScrollViewReader { proxy in
            settings.scrollsToSearchAnchor(proxy)
        }
    }

    private var settings: some View {
        CompactForm {
            Section("Appearance") {
                Picker("Theme", selection: $theme) {
                    Text("System").tag("system")
                    Text("Light").tag("light")
                    Text("Dark").tag("dark")
                }
                .pickerStyle(.segmented)
                .id("theme")
                languageRow
            }
            if let budget = store.budget {
                budgetSection(budget)
                formatSection(budget)
            }
            preferencesSection
            Section {
                NavigationLink { WidgetSettingsView() } label: {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Widgets")
                        Text("Nudges, the assistant and privacy on your Home Screen and Lock Screen").font(.footnote).foregroundStyle(Color.secondary)
                    }
                }
            }
            helpSection
            if store.budget != nil {
                Section("History") {
                    Button { store.undo() } label: { Label("Undo last change", systemImage: "arrow.uturn.backward") }.disabled(!store.undoAvailable)
                    Button { store.redo() } label: { Label("Redo", systemImage: "arrow.uturn.forward") }.disabled(!store.redoAvailable)
                }
            }
            backupsSection
            if store.budget != nil { importsSection }
            if store.budget != nil { exportSections }
            if let error { Section { FormErrorView(message: error) } }
            privacySection
            aboutSection
        }
        .navigationTitle("Settings & data")
        .inlineTitle()
        .onAppear { namingIdentity = store.identity; name = store.budget?.text("name") ?? "" }
        .retainingEditorDraft("budgetName", values: ["name": .string(name)], enabled: naming)
        .onChange(of: store.version) { if !naming { name = store.budget?.text("name") ?? "" } }
        // A change that couldn't be saved: the pickers go back to what's saved.
        .onChange(of: store.error) { _, error in if error != nil { saving = [:] } }
        .onChange(of: naming) { _, focused in if !focused { commitName() } }
        .onDisappear { commitName() }
        .sheet(isPresented: $editingFlags) { FlagNamesForm(saved: store.budget?["flagNames"] ?? .null) }
        .sheet(item: $importSheet) { sheet in
            switch sheet {
            case .bankFile: BankFileImportView()
            case .ynab: YnabImportView()
            }
        }
        .realValuesConfirmation($realValues)
        .fileExporter(isPresented: $exporting, document: export?.file, contentType: export?.type ?? .json, defaultFilename: export?.name) { result in
            switch result {
            case .success: store.showToast(export?.done ?? String(localized: "Exported"))
            case .failure(let failure): error = failure.localizedDescription
            }
        }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.json, .plainText, .data]) { result in
            attempt($error) {
                let data = try readPickedFile(result)
                if store.budget == nil { store.importBudget(data) } else { pendingImport = data }
            }
        }
        .confirmationDialog("Replace the open budget?", isPresented: Binding(get: { pendingImport != nil }, set: { if !$0 { pendingImport = nil } }),
                            titleVisibility: .visible) {
            Button("Import backup", role: .destructive) {
                if let data = pendingImport { store.importBudget(data) }
                pendingImport = nil
            }
        } message: {
            Text("Import replaces the budget on this device. A copy of it is kept with its backups in the budget library, and you can undo the import.")
        }
    }

    // MARK: Sections

    /// The app's language, as iOS keeps it (Settings → UrBudget → Language): System by default.
    private var languageRow: some View {
        Button { openAppSettings() } label: {
            HStack {
                Text("Language").foregroundStyle(Color.primary)
                Spacer(minLength: 8)
                Text(AppLanguage.name).foregroundStyle(Color.secondary)
                Image(systemName: "arrow.up.forward.app").foregroundStyle(Color.secondary).accessibilityHidden(true)
            }
        }
        .accessibilityHint("Opens UrBudget in the Settings app, where you can choose its language")
    }

    private func budgetSection(_ budget: JSON) -> some View {
        Section {
            TextField("Budget name", text: $name)
                .wordsCapitalized()
                .focused($naming)
                .submitLabel(.done)
                .onSubmit(commitName)
            LibraryCurrencyPicker(selection: setting("currency", budget.text("currency", "SAR")) { code in
                LibrarySettings.currency(code, budget: budget)
            })
            .id("currency")
            if let nameError { FormErrorView(message: nameError) }
        } header: {
            Text("Budget")
        } footer: {
            Text("Changing the currency changes labels. It does not convert amounts.")
        }
    }

    private func formatSection(_ budget: JSON) -> some View {
        let currency = budget.text("currency", "SAR")
        let format = LibraryNumberFormat(budget: budget)
        let example: Int64 = CurrencyText.wholeCurrencies.contains(currency) ? 123_400 : 123_456
        let dateFormat = budget.text("dateFormat", "iso")
        return Section {
            LabeledContent("Example") {
                Text("\(format.format(example, currency: currency)) · \(format.format(-5_000, currency: currency))")
                    .monospacedDigit()
            }
            .accessibilityElement(children: .combine)
            .id("numberFormat")
            Picker("Decimal separator", selection: setting("decimal", format.decimal) { format.with(decimal: $0).settings(changedFrom: format) }) {
                ForEach(LibraryNumberFormat.decimalChoices, id: \.id) { Text($0.label).tag($0.id) }
            }
            Picker("Thousands separator", selection: setting("group", format.group) { ["numberFormat": ["group": .string($0)]] }) {
                ForEach(format.groups, id: \.id) { Text($0.label).tag($0.id) }
            }
            Picker("Currency placement", selection: setting("symbol", format.symbol) { ["numberFormat": ["symbol": .string($0)]] }) {
                ForEach(LibraryNumberFormat.placementChoices, id: \.id) { Text($0.label).tag($0.id) }
            }
            Picker("Date format", selection: setting("dateFormat", dateFormat) { ["dateFormat": .string($0)] }) {
                ForEach(LibrarySettings.dateFormats, id: \.self) { Text(LibrarySettings.dateExample($0, day: Dates.today)).tag($0) }
            }
            .id("dateFormat")
        } header: {
            Text("Numbers and dates")
        } footer: {
            Text("How this budget writes amounts and dates, on this device and wherever else it opens.")
        }
    }

    private var preferencesSection: some View {
        // The same preferences, in the same order, as Android's Settings.
        Section {
            Toggle(isOn: $showTargetBars) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Show target progress bars")
                    Text("Status icons stay visible in Available.").font(.footnote).foregroundStyle(Color.secondary)
                }
            }
            Toggle(isOn: $showNeeded) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Show what targets still need")
                    Text("The amount under each category's name, such as “120.00 needed”").font(.footnote).foregroundStyle(Color.secondary)
                }
            }
            Toggle(isOn: $newCleared) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("New transactions start cleared")
                    Text("Useful if you enter transactions once they've reached your bank").font(.footnote).foregroundStyle(Color.secondary)
                }
            }
            Toggle(isOn: $showUpcoming) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Open scheduled transactions")
                    Text("Whether the schedules atop each register start unfolded").font(.footnote).foregroundStyle(Color.secondary)
                }
            }
            Toggle(isOn: $automaticSchedules) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Enter due schedules on opening")
                    Text("Scheduled transactions that are due are added when the app opens").font(.footnote).foregroundStyle(Color.secondary)
                }
            }
            // Its words and its choice side by side, like the switches above it.
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Open on")
                    Text("The page you see when the app starts or you switch budgets.").font(.footnote).foregroundStyle(Color.secondary)
                }
                Spacer(minLength: 4)
                Picker("Open on", selection: $startPage) {
                    Text("Budget").tag("budget")
                    Text("All transactions").tag("transactions")
                }
                .labelsHidden()
                .fixedSize()
            }
            if let budget = store.budget {
                Button { editingFlags = true } label: {
                    HStack(spacing: 12) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Flag names").foregroundStyle(Color.primary)
                            Text(flagSummary(budget)).font(.footnote).foregroundStyle(Color.secondary).lineLimit(2)
                        }
                        Spacer(minLength: 8)
                        HStack(spacing: 3) { ForEach(flagColors, id: \.self) { FlagDot(color: $0, size: 8) } }
                            .accessibilityHidden(true)
                    }
                }
            }
        } header: {
            Text("Preferences")
        } footer: {
            Text("These apply on this device, to every budget.")
        }
    }

    private var backupsSection: some View {
        Section {
            if store.budget != nil {
                Button { exportBackup() } label: {
                    rowLabel(String(localized: "Export full backup"), String(localized: "A portable JSON file with every desktop field"), "square.and.arrow.up")
                }
            }
            Button { importing = true } label: {
                rowLabel(String(localized: "Import full backup"), String(localized: "A UrBudget JSON budget from another device"), "square.and.arrow.down")
            }
            .disabled(store.busy)
        } header: {
            Text("Backups")
        } footer: {
            Text("Backups are portable: the same JSON opens in UrBudget on your other devices, and fields this app doesn't know are kept. Automatic backups and restores are in the budget library.")
        }
    }

    /// Transactions from a bank's file or from YNAB, each reviewed before it's added.
    private var importsSection: some View {
        Section {
            Button { importSheet = .bankFile } label: {
                rowLabel(String(localized: "Import bank file"), String(localized: "CSV, Excel, OFX, QIF and more, reviewed first"), "doc.badge.arrow.up")
            }
            Button { importSheet = .ynab } label: {
                rowLabel(String(localized: "Import from YNAB"), String(localized: "From YNAB's API or its export files"), "square.and.arrow.down.on.square")
            }
        } header: {
            Text("Imports")
        }
    }

    @ViewBuilder
    private var exportSections: some View {
        Section {
            exportButton(String(localized: "Register"), String(localized: "Every transaction, in YNAB's register columns"), "tablecells", key: "register") {
                try await store.query("exportRegister")
            } file: { ("urbudget-register.csv", String(localized: "Register exported")) }
            exportButton(String(localized: "Plan"), String(localized: "Assigned, activity and available for each category and month"), "square.grid.3x3", key: "plan") {
                try await store.query("exportPlan")
            } file: { ("urbudget-plan.csv", String(localized: "Plan exported")) }
        } header: {
            Text("CSV exports")
        } footer: {
            Text("Spreadsheets and YNAB can read both files.")
        }
        Section {
            // From on or before Through (Request 65).
            MonthRow(title: String(localized: "From"), month: $reportFrom, limits: MonthLimits(latest: reportThrough))
            MonthRow(title: String(localized: "Through"), month: $reportThrough, limits: MonthLimits(earliest: reportFrom))
            let from = reportFrom, through = reportThrough
            exportButton(String(localized: "Export report"), String(localized: "Income, spending and net worth by month, then each category and income source"),
                         "chart.bar.doc.horizontal", key: "report", enabled: from <= through) {
                try await store.query("reportCsv", ["from": .string(from), "to": .string(through)])
            } file: { ("urbudget-report-\(from)-\(through).csv", String(localized: "Report exported")) }
            if from > through { FormErrorView(message: String(localized: "Choose a From month on or before the Through month.")) }
        } header: {
            Text("Report CSV")
        }
    }

    /// The desktop's and Android's switch of the same name, for the anonymous usage counts, with the
    /// app's privacy page, as Android's Privacy & data card has them.
    private var privacySection: some View {
        Section {
            Button {
                Task {
                    do { _ = try await store.service("account_open", ["next": "/privacy/app/"]) } catch { self.error = error.localizedDescription }
                }
            } label: {
                // An iPad isn't a phone (A6-F56); the phone keeps its words.
                rowLabel(String(localized: "Privacy & your data"),
                         UIDevice.current.userInterfaceIdiom == .pad
                             ? String(localized: "What stays on this device and what sync, bank links and the assistant share")
                             : String(localized: "What stays on this phone and what sync, bank links and the assistant share"), "hand.raised")
            }
            // On this device alone (AmountPrivacy): never in the budget, a backup or sync.
            Toggle(isOn: Binding(get: { AmountPrivacy.shared.hidden }, set: { store.setAmountsHidden($0, say: false) })) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Hide amounts in the app")
                    Text("Shows ••• in place of amounts on this device, for sharing your screen or using the app in public. An amount you can edit shows once you tap it, and a review before a change, such as Quick assign's, has an eye that shows its amounts until it closes. Text you type yourself, such as memos, names and messages to the assistant, can still show amounts, and exports and shared files keep the real figures. The widgets have their own setting.")
                        .font(.footnote).foregroundStyle(Color.secondary)
                }
            }
            .id("hideAmounts")
            Toggle(isOn: $usageCounts) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Count this copy as in use")
                    Text("Once a day, tells urbudget.app that a copy of UrBudget was opened, and whether that's its first time, or its first this week or month, with its version, system, where it was installed from and the week it was first opened. Nothing identifies you, this device or your budgets.")
                        .font(.footnote).foregroundStyle(Color.secondary)
                }
            }
            OptionalReports(usage: $usageCounts)
        } header: {
            Text("Privacy & data")
        }
    }

    /// The tips' switch. The rest of the guide (lessons, practice, the weekly check-in and its
    /// reminder, the tours and the website's guide) is on Learn, from More.
    private var helpSection: some View {
        Section {
            Toggle(isOn: Binding(get: { Guide.tipsOn(guideTips) }, set: { guideTips = $0 ? "on" : "off" })) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Tips for new budgets")
                    Text("A short tip on Budget at moments that matter, like your first overspending or a new month.")
                        .font(.footnote).foregroundStyle(Color.secondary)
                }
            }
        } header: {
            Text("Help")
        } footer: {
            Text("Lessons, practice, the weekly check-in and tours are on Learn, in More.")
        }
    }

    private var aboutSection: some View {
        Section {
            // A new email in the phone's mail app; the row shows the address for anyone without one set up.
            Link(destination: AppFeedback.mail()) {
                rowLabel(String(localized: "Send feedback"), String(localized: "Email \(AppFeedback.address)"), "envelope")
            }
            // Straight to the App Store's review page; the system's own prompt comes by itself after real use (AppRating).
            Link(destination: AppRating.writeReview) {
                rowLabel(String(localized: "Rate UrBudget"), String(localized: "Write a review on the App Store"), "star")
            }
            LabeledContent("Version", value: version)
        } footer: {
            if let budget = store.budget {
                Text("\(budget.text("name")) · \(budget.text("currency")) · Stored on this device. Envelope math, targets, reports and imports use the same engine as the desktop app.")
            }
        }
    }

    // MARK: Parts

    private func rowLabel(_ title: String, _ detail: String, _ symbol: String) -> some View {
        Label {
            VStack(alignment: .leading, spacing: 2) {
                Text(title).foregroundStyle(Color.primary)
                Text(detail).font(.footnote).foregroundStyle(Color.secondary)
            }
        } icon: {
            Image(systemName: symbol)
        }
    }

    private func exportButton(_ title: String, _ detail: String, _ symbol: String, key: String, enabled: Bool = true,
                              _ make: @escaping @MainActor () async throws -> JSON, file: @escaping () -> (String, String)) -> some View {
        Button {
            exportCSV(key, make, file)
        } label: {
            HStack {
                rowLabel(title, detail, symbol)
                Spacer(minLength: 8)
                ProgressMark(busy: preparing == key, label: "Preparing \(title)")
            }
        }
        .disabled(!enabled || preparing != nil)
    }

    private func flagSummary(_ budget: JSON) -> String {
        let named = flagColors.compactMap { color -> String? in
            let name = budget["flagNames"].text(color)
            return name.isEmpty ? nil : name
        }
        return named.isEmpty ? String(localized: "Name colors such as Reimburse or Tax") : planningList(named)
    }

    private var version: String {
        let info = Bundle.main.infoDictionary
        let short = info?["CFBundleShortVersionString"] as? String ?? "—"
        guard let build = info?["CFBundleVersion"] as? String, build != short else { return short }
        return "\(short) (\(build))"
    }

    /// One of the budget's own settings (`saved` is its value in the budget): it shows what was
    /// just chosen while that's being saved (`saving`), and `change` says what to save
    /// (`setBudgetSettings`). Only the settings given change, so quick changes don't undo each other.
    private func setting(_ key: String, _ saved: String, _ change: @escaping (String) -> JSON) -> Binding<String> {
        Binding(get: { saving[key] ?? saved }, set: { next in
            guard next != (saving[key] ?? saved) else { return }
            saving[key] = next
            var action = change(next)
            action["type"] = "setBudgetSettings"
            store.workflow(action) { if saving[key] == next { saving[key] = nil } }
        })
    }

    // MARK: Actions

    private func commitName() {
        guard namingIdentity == store.identity, let saved = store.budget?.text("name") else { return }
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed != saved else { nameError = nil; return }
        guard LibrarySettings.validName(trimmed) else {
            nameError = trimmed.isEmpty ? String(localized: "Enter a budget name.") : String(localized: "Use a shorter budget name.")
            return
        }
        nameError = nil
        store.workflow(["type": "setBudgetSettings", "name": .string(trimmed)])
    }

    private func exportBackup() {
        error = nil
        Task {
            do {
                let data = try await store.exportData()
                export = LibraryExport(file: TextFile(data: data), type: .json, name: "UrBudget-\(Dates.today).json", done: String(localized: "Backup exported"))
                RealValuesRequest.ask(.export, into: $realValues) { exporting = true }
            } catch {
                // A backup that can't be made says why, as the other exports do.
                self.error = error.localizedDescription
            }
        }
    }

    private func exportCSV(_ key: String, _ make: @escaping @MainActor () async throws -> JSON, _ file: @escaping () -> (String, String)) {
        preparing = key
        error = nil
        Task {
            do {
                let csv = try await make()
                let (name, done) = file()
                export = LibraryExport(file: TextFile(data: Data(csv.string.utf8)), type: .commaSeparatedText, name: name, done: done)
                RealValuesRequest.ask(.export, into: $realValues) { exporting = true }
            } catch {
                self.error = error.localizedDescription
            }
            preparing = nil
        }
    }
}

/// Names for the flag colours, such as Reimburse or Tax, saved in the budget for every device.
private struct FlagNamesForm: View {
    @Environment(BudgetStore.self) private var store
    @State private var names: [String: String]
    @State private var edits = FormEdits()

    /// `saved` is the budget's flag names (`flagNames`), which the fields start on, so the
    /// sheet's first frame has them.
    init(saved: JSON) {
        _names = State(initialValue: Dictionary(uniqueKeysWithValues: flagColors.map { ($0, saved.text($0)) }))
    }

    var body: some View {
        FormSheet(title: String(localized: "Flag names"), edits: edits) {
            // Every colour: an empty name gives the colour back its own.
            try await store.committingWorkflow(["type": "setBudgetSettings", "flagNames": .object(names.mapValues(JSON.string))])
        } content: {
            Section {
                ForEach(flagColors, id: \.self) { color in
                    HStack(spacing: 12) {
                        FlagDot(color: color, size: 12).accessibilityHidden(true)
                        TextField(Self.placeholder(color), text: Binding(
                            get: { names[color] ?? "" },
                            set: { names[color] = String($0.prefix(40)) }))
                    }
                }
            } footer: {
                Text("Use names such as Reimburse or Tax. Leave a name empty to use its color.")
            }
        }
        .sheetDetents([.medium, .large])
        .retainingEditorDraft("flagNames", values: .object(names.mapValues(JSON.string)), edits: edits)
    }

    /// "Red flag": what an unnamed flag is called.
    private static func placeholder(_ color: String) -> String {
        switch color {
        case "red": return String(localized: "Red flag")
        case "orange": return String(localized: "Orange flag")
        case "yellow": return String(localized: "Yellow flag")
        case "green": return String(localized: "Green flag")
        case "blue": return String(localized: "Blue flag")
        case "purple": return String(localized: "Purple flag")
        default: return color.prefix(1).uppercased() + color.dropFirst() + " flag"
        }
    }
}

struct OptionalReports: View {
    @Binding var usage: Bool
    var welcome = false
    @State private var state: JSON = .null
    @State private var busy = false
    @State private var failed = false
    @State private var confirm = ""
    @State private var expanded = false
    private func label(_ name: String) -> String { state["labels"][name].string }

    private func submit(_ action: String, _ enabled: Bool = false) {
        guard !busy else { return }
        busy = true
        confirm = ""
        if action == "off" { usage = false }
        Task {
            defer { busy = false }
            do {
                state = try await Task.detached(priority: .utility) {
                    try NativeCore.service("reporting", ["action": .string(action), "enabled": .bool(enabled)])
                }.value
                failed = false
            } catch { failed = true }
        }
    }
    var body: some View {
        Group {
            if !state.isNull && !state["hidden"].bool && (!welcome || (usage && (!state["asked"].bool || state["product"].bool || state["diagnostics"].bool))) {
                DisclosureGroup(label("title"), isExpanded: $expanded) {
                    ForEach(["product", "diagnostics"], id: \.self) { key in
                        Toggle(isOn: Binding(get: { state[key].bool }, set: { submit(key, $0) })) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(label(key))
                                Text(label(key + "Help")).font(.footnote).foregroundStyle(.secondary)
                            }
                        }
                    }
                    if state["pendingDeletion"].bool {
                        Button(label("pending") + " · " + label("retry")) { submit("retry") }
                    }
                    if !state["collecting"].bool && (state["product"].bool || state["diagnostics"].bool) {
                        Text(label("paused")).foregroundStyle(.secondary)
                    }
                    DisclosureGroup(label("view")) {
                        Text(label("example") + " · reports × 1 · saveFast × 2")
                        Text(verbatim: state["queue"].array.isEmpty ? label("empty") : state["queue"].serialized())
                            .font(.caption.monospaced()).textSelection(.enabled)
                    }
                    if !state["asked"].bool && usage {
                        Button(label("decline")) { submit("decline") }
                    }
                    if !welcome {
                        Button(label("off")) { submit("off") }
                        Button(label("reset")) { confirm = "reset" }
                        Button(label("delete"), role: .destructive) { confirm = "delete" }
                    }
                }
            }
            if failed { Button("Try again") { submit("status") } }
        }
        .disabled(busy)
        .onAppear { submit("status") }
        .task(id: state["pendingDeletion"].bool || (!state["collecting"].bool && (state["product"].bool || state["diagnostics"].bool))) {
            guard state["pendingDeletion"].bool || (!state["collecting"].bool && (state["product"].bool || state["diagnostics"].bool)) else { return }
            do { try await Task.sleep(for: .seconds(5)) } catch { return }
            submit("status")
        }
        .confirmationDialog(label(confirm), isPresented: Binding(get: { !confirm.isEmpty }, set: { if !$0 { confirm = "" } }), presenting: confirm) { key in
            Button(label(key), role: .destructive) { submit(key) }
            Button("Cancel", role: .cancel) {}
        }
    }
}
