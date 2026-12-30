import SwiftUI
import UniformTypeIdentifiers

/// The first screen: one button into the setup walkthrough, in the money and date formats this
/// device suggests, with quiet ways around it: the sample, or a budget you already have. No budget
/// is made until the walkthrough is skipped or assigns the money. The sample's banner opens it
/// again, to leave the sample for a budget of your own.
struct WelcomeView: View {
    @AppStorage(UsageCounts.key) private var counts = true
    /// Set when leaving the sample budget (see `SampleBanner`).
    var leaving: SampleExit?
    /// With no budget open: the budgets this device has (kept copies, the trash, ones in the
    /// account), from the top bar's trailing end.
    var openLibrary: (() -> Void)?
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @Environment(\.isPresented) private var presented
    /// Answers from an earlier sitting, offered again; else a new draft's guesses.
    @State private var draft = SetupDraft.load() ?? SetupDraft()
    @State private var kept = SetupDraft.load() != nil
    @State private var formatting = false
    @State private var importing = false
    @State private var fileError: String?
    /// How budgeting works, for anyone new to the method; its last button starts the walkthrough.
    @State private var learning = false

    init(leaving: SampleExit? = nil, openLibrary: (() -> Void)? = nil) {
        self.leaving = leaving
        self.openLibrary = openLibrary
    }

    var body: some View {
        NavigationStack {
            CompactForm {
                Section {
                    VStack(alignment: .leading, spacing: 14) {
                        // The app's own mark, as on the Home Screen and on Android's welcome.
                        Image("Logo").resizable().interpolation(.high)
                            .frame(width: 64, height: 64)
                            .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
                            .accessibilityHidden(true)
                        Text("Make room for\nwhat matters.").font(.largeTitle.bold()).fixedSize(horizontal: false, vertical: true)
                        // The walkthrough teaches the method by doing it, so nothing explains it here.
                        Text("Five short steps to a budget where all your money has a job. Skip any time.")
                            .foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                    .padding(.vertical, 8)
                    .listRowBackground(Color.clear)
                    .listRowInsets(EdgeInsets(top: 8, leading: 4, bottom: 8, trailing: 4))
                }
                Section {
                    VStack(spacing: 14) {
                        // The one thing this screen is for, so it's the one filled button on it.
                        Button(action: start) {
                            Text(kept ? "Continue setup" : "Create my budget").fontWeight(.semibold).frame(maxWidth: .infinity, minHeight: 34)
                        }
                        .buttonStyle(.borderedProminent)
                        .buttonBorderShape(.capsule)
                        .disabled(store.busy)
                        // What it starts in, guessed from the device.
                        ViewThatFits(in: .horizontal) {
                            HStack(spacing: 8) { guess; change }
                            VStack(spacing: 4) { guess; change }
                        }
                        .font(.subheadline)
                        // The method in a minute, for anyone new to it, before starting. (The
                        // website's guide is in Settings' Help.)
                        Button { learning = true } label: {
                            HStack(spacing: 5) {
                                Text("New to budgeting? See how it works").fontWeight(.medium)
                                Text(verbatim: "·").foregroundStyle(Color.secondary).accessibilityHidden(true)
                                Text("1 min").foregroundStyle(Color.secondary)
                            }
                            .font(.subheadline)
                        }
                        .buttonStyle(.borderless)
                    }
                    .frame(maxWidth: .infinity)
                    .listRowBackground(Color.clear)
                    .listRowInsets(EdgeInsets(top: 0, leading: 4, bottom: 8, trailing: 4))
                } footer: {
                    if leaving?.delete == true {
                        Text("The sample budget is deleted once yours opens.")
                    }
                }
                if leaving == nil {
                    Section {
                        Button { store.createBudget(name: String(localized: "Sample budget"), currency: draft.format.currency, sample: true) } label: {
                            Label { rowText("Explore with sample money", "A filled-in budget to try things on") } icon: { Image(systemName: "sparkles") }
                        }
                    }
                    .disabled(store.busy)
                }
                Section {
                    Button { importing = true } label: {
                        Label { rowText("Import UrBudget backup", "A JSON backup from UrBudget on another device") } icon: { Image(systemName: "square.and.arrow.down") }
                    }
                    NavigationLink { AccountSyncView() } label: {
                        Label { rowText("Sign in", "Sign in to sync with your other devices") } icon: { Image(systemName: "icloud.and.arrow.down") }
                    }
                } header: {
                    Text("I already have a budget")
                }
                .disabled(store.busy)
                if leaving == nil { Section { OptionalReports(usage: $counts, welcome: true) } }
                FormErrorView(message: fileError)
            }
            .readableWidth(600)
            .background(Color.groupedBackground.ignoresSafeArea())
            .sheet(isPresented: $learning) {
                let format = draft.format
                GuideLesson(ending: .create, amount: format.exact, finish: start)
            }
            .sheet(isPresented: $formatting) { SetupFormatSheet(draft: $draft) }
            .fileImporter(isPresented: $importing, allowedContentTypes: [.json, .plainText, .data]) { result in
                // Leaving the sample, a backup is a budget of its own rather than the sample's replacement.
                readBackup(result) { leaving == nil ? store.importBudget($0) : store.importAsNewBudget($0, then: leaveSample) }
            }
            .toolbar {
                if leaving != nil {
                    ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                } else if let openLibrary {
                    ToolbarItem(placement: .topBarTrailing) {
                        // Named as well as drawn: a bar button's label alone would show only the folder.
                        Button(action: openLibrary) {
                            HStack(spacing: 6) {
                                Image(systemName: "folder")
                                Text("Budget library")
                            }
                        }
                    }
                }
            }
            .toolbar {
                // Search UrBudget with no budget open (Request 57, plan section 3): setup, the app's
                // own pages and Learn, from the bar's outermost trailing item. With a budget open,
                // it's More's field (Request 70).
                if leaving == nil, openLibrary != nil {
                    SearchBarButton(page: "welcome")
                }
            }
        }
        // The walkthrough left at its first step: its answers are offered again.
        .onChange(of: SetupSession.shared.request == nil) { _, closed in
            guard closed, let saved = SetupDraft.load() else { return }
            draft = saved
            kept = true
        }
    }

    /// "US Dollar · 12/22/2026"
    private var guess: some View {
        let format = draft.format
        let currency = Locale.app.localizedString(forCurrencyCode: format.currency) ?? format.currency
        return Text(verbatim: currency + " · " + AppLanguage.leftToRight(LibrarySettings.dateExample(format.date, day: Dates.today)))
            .foregroundStyle(Color.secondary).multilineTextAlignment(.center)
    }
    private var change: some View {
        // Its own key: the older "Change" is a report's difference, a noun in most languages.
        Button(String(localized: "change.command", defaultValue: "Change", comment: "A button that changes what's beside it.")) { formatting = true }
            .buttonStyle(.borderless).fontWeight(.medium)
            .accessibilityLabel(Text("Name, currency & formats"))
    }

    /// Opens the walkthrough on this device's draft, once whatever this screen is in has gone.
    private func start() {
        guard !store.busy else { return }
        NativeCore.reportingSignal("setup")
        draft.save()
        let request = SetupSession.Request(leaving: leaving)
        guard presented else { SetupSession.shared.request = request; return }
        SetupSession.shared.waiting = request
        dismiss()
    }

    /// Once a backup has opened in place of the sample: closes this, and deletes the sample if asked.
    private func leaveSample() {
        guard let leaving else { return }
        dismiss()
        guard leaving.delete else { return }
        let store = store
        Task {
            do {
                _ = try await store.deleteBudget(id: leaving.id)
                store.showToast(String(localized: "Deleted the sample budget."))
            } catch {
                store.error = error.localizedDescription
            }
        }
    }

    private func rowText(_ title: LocalizedStringKey, _ detail: LocalizedStringKey) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title).foregroundStyle(Color.primary)
            Text(detail).font(.footnote).foregroundStyle(Color.secondary)
        }
    }

    private func readBackup(_ result: Result<URL, Error>, _ use: (Data) -> Void) {
        attempt($fileError) { use(try readPickedFile(result)) }
    }
}

/// What a new budget is called and how it writes money and dates, from the first screen's guess.
private struct SetupFormatSheet: View {
    @Binding var draft: SetupDraft
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            CompactForm {
                TextField("Budget name", text: $draft.name).wordsCapitalized()
                Picker("Currency", selection: Binding(get: { draft.format.currency }, set: { draft.format = draft.format.with(currency: $0) })) {
                    ForEach(currencyChoices(draft.format.currency), id: \.self) { Text($0).tag($0) }
                }
                Picker("Decimal separator", selection: Binding(get: { draft.format.number.decimal }, set: { draft.format.number = draft.format.number.with(decimal: $0) })) {
                    ForEach(LibraryNumberFormat.decimalChoices, id: \.id) { Text($0.label).tag($0.id) }
                }
                Picker("Date format", selection: $draft.format.date) {
                    ForEach(LibrarySettings.dateFormats, id: \.self) { Text(LibrarySettings.dateExample($0, day: Dates.today)).tag($0) }
                }
            }
            .navigationTitle("Name, currency & formats")
            .inlineTitle()
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() }.fontWeight(.semibold) } }
        }
        .sheetDetents([.medium, .large])
    }
}

/// The getting-started guide as the phone apps open it: urbudget.app's copy without site navigation,
/// checkout or account links. Settings' Help leads to it, and so does a tip about a page the
/// phones don't open (`Guide.sitePath`).
enum AppGuide {
    static let path = "/getting-started/app/"
}

/// The currencies offered when creating a budget, the device's first. It stays offered once
/// another is chosen, and the one chosen is always among them.
func currencyChoices(_ current: String) -> [String] {
    var seen: Set<String> = []
    let device = Locale.current.currency?.identifier
    return ([device, current, "SAR", "USD", "EUR", "GBP", "CAD", "AUD", "AED", "INR"]).compactMap { $0 }.filter { seen.insert($0).inserted }
}

/// Reads a file the person picked, within the 32 MB a backup may be.
func readPickedFile(_ result: Result<URL, Error>) throws -> Data {
    let url = try result.get()
    let scoped = url.startAccessingSecurityScopedResource()
    defer { if scoped { url.stopAccessingSecurityScopedResource() } }
    let size = (try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0
    guard size <= 32 * 1024 * 1024 else { throw AppError(String(localized: "Choose a JSON backup smaller than 32 MB.")) }
    return try Data(contentsOf: url)
}
