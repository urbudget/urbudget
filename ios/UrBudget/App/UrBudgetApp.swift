import StoreKit
import SwiftUI

@main
struct UrBudgetApp: App {
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var appDelegate
    @State private var store = BudgetStore.live
    @State private var sync = SyncCoordinator()
    @State private var appStore = AppStoreSubscription()
    /// Taps that land away from a chart let go of what's picked on it (UI/Platform.swift).
    @State private var tapAway = TapAway()
    @AppStorage("theme") private var theme = "system"
    /// Unit tests open their own temporary library; the app's must stay closed.
    private let testing = ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] != nil

    init() {
        #if DEBUG
        DebugServer.restore()
        PerfLog.startIfAsked()
        #endif
        // What this device is called in the account's list of devices (Account & sync). The engine
        // takes a device's name from here, as it takes a computer's from its system.
        setenv("COMPUTERNAME", UIDevice.current.name, 1)
    }

    var body: some Scene {
        WindowGroup {
            RootView()
                // The iPhone Duo's fold, for every screen and sheet (UI/Fold.swift).
                .modifier(FoldReader())
                // No scroll bars anywhere, as on Android. A list that's a column down a wide window,
                // or a pane beside the bar an unfolded Duo stands at its side, put its bar over
                // its own figures rather than at the window's edge.
                .scrollIndicators(.hidden)
                // Text a step under iOS's own size, the scale Android's screens use (UI/Theme.swift).
                .onAppear { AppTypeScale.apply() }
                .onReceive(NotificationCenter.default.publisher(for: UIContentSizeCategory.didChangeNotification)) { _ in AppTypeScale.apply() }
                .onReceive(NotificationCenter.default.publisher(for: UIScene.didActivateNotification)) { _ in AppTypeScale.apply() }
                // While amounts are hidden, a plain cover over every window as the app stops being the
                // one in front: the app switcher's picture and Control Center show nothing of the budget.
                .onReceive(NotificationCenter.default.publisher(for: UIScene.willDeactivateNotification)) { _ in AmountPrivacyCover.show() }
                .onReceive(NotificationCenter.default.publisher(for: UIScene.didActivateNotification)) { _ in AmountPrivacyCover.hide() }
                .environment(store)
                .environment(sync)
                .environment(appStore)
                .environment(\.tapAway, tapAway)
                .background(TapAwayWatcher(taps: tapAway))
                // The app's language, with Western digits in counts and other numbers, as budgets write them.
                .environment(\.locale, .app)
                .environment(\.calendar, .app)
                .tint(.urAccent)
                .preferredColorScheme(theme == "dark" ? .dark : theme == "light" ? .light : nil)
                .task {
                    guard !testing else { return }
                    sync.attach(store)
                    appStore.attach(store)
                    store.start()
                }
        }
    }
}

/// The welcome screen until there is a budget, then the tabs. Errors and toasts show over both.
struct RootView: View {
    @Environment(BudgetStore.self) private var store
    @Environment(SyncCoordinator.self) private var sync
    @Environment(AppStoreSubscription.self) private var appStore
    @Environment(\.scenePhase) private var phase
    @Environment(\.undoManager) private var undoManager
    @Environment(\.requestReview) private var requestReview

    private struct History: Equatable { var revision: String; var undo: Bool }
    @State private var showingLibrary = false
    @State private var opened: OpenedFile?
    @State private var backup: OpenedFile?
    /// Debug builds show the welcome screen over a budget with `-open welcome`, for screenshots.
    @State private var welcomePreview = LaunchRoute.open == "welcome"
    @State private var newTransaction: TransactionEditorRequest?
    /// Account & sync, over whatever is on screen, for a sync code the Camera opened the app with.
    @State private var showingSyncLink = false
    /// The library has taken a moment to open: only then is there a spinner.
    @State private var slowStart = false
    /// This window's search (Request 57): above Welcome and the tabs, one session per window.
    @State private var search = SearchHost(service: SearchHost.makeService())
    /// Ends a covered search left in the background past its minute.
    @State private var searchExpiry: Task<Void, Never>?

    /// What search needs of the scene: read each time it's asked.
    private func setUpSearch() {
        search.environment = { [store, sync] in
            let access: SearchAccess = store.budget == nil ? .noBudget : .open
            return SearchEnvironment(scene: "main", profile: SavedViews.profile(of: sync.status) ?? "local", budgetId: store.budgetKey,
                                     token: store.revision, access: access, language: AppLanguage.code,
                                     hideAmounts: AmountPrivacy.shared.hidden, viewMonth: store.month, today: Dates.today,
                                     dateFormat: store.budget?.text("dateFormat"),
                                     capabilities: SearchRoutes.capabilities(signedIn: sync.status?.text("email").isEmpty == false))
        }
        // This app's own sources: the budget's saved views and its attention groups (Request 57).
        search.session.sources = { [store, sync] in
            guard let budgetId = store.budgetKey, store.budget != nil else { return nil }
            let profile = SavedViews.profile(of: sync.status)
            let views = profile.map { SavedViews.load(.standard, SavedViews.Scope(profile: $0, budget: budgetId)) } ?? []
            return SearchClientSourcesReader.make(profile: profile, budgetId: budgetId, sync: sync.status, views: views,
                                                  problems: SavedViews.problems(views))
        }
        search.wrap = { [store, sync, appStore] view in
            AnyView(view.environment(store).environment(sync).environment(appStore).environment(\.searchHost, search)
                .environment(\.locale, .app).environment(\.calendar, .app).tint(.urAccent))
        }
    }

    /// Search is covered before the app leaves the front (the app switcher's picture), whatever
    /// the masking; back within a minute it's checked against the scene and refreshed before the
    /// cover comes off, and past that it ends.
    private func coverSearch(_ phase: ScenePhase) {
        switch phase {
        case .active:
            searchExpiry?.cancel()
            if search.session.phase != .closed, !search.session.uncover(environment: search.environment()) { search.close() }
        default:
            guard search.session.phase != .closed else { return }
            search.session.cover()
            searchExpiry?.cancel()
            searchExpiry = Task { @MainActor in
                try? await Task.sleep(for: .seconds(SearchSession.backgroundLimit + 1))
                guard !Task.isCancelled, search.session.expired() else { return }
                search.close()
            }
        }
    }

    /// Restore a budget only at startup. If sync closes the active file while
    /// editing, the library must stay visible until the user chooses a budget.
    private func restoreLastBudget() async {
        guard !store.loading, store.budget == nil, !welcomePreview,
              let library = try? await store.service("library_snapshot"),
              !Task.isCancelled, store.budget == nil, !library.flag("hasSavedWork") else { return }
        let usable = library.rows("entries").filter {
            ["", "active"].contains($0.text("lifecycle")) && $0.text("closed").isEmpty
                && !$0.flag("updateRequired") && !$0.flag("missing")
        }
        #if DEBUG
        // `-sample` on a fresh Simulator starts on the sample budget, so a `-open` route has a budget to show.
        if usable.isEmpty, ProcessInfo.processInfo.arguments.contains("-sample") {
            store.createBudget(name: String(localized: "Sample budget"), currency: "USD", sample: true)
            return
        }
        if usable.isEmpty, let name = LaunchRoute.seed,
           let documents = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first,
           let data = try? Data(contentsOf: documents.appendingPathComponent(name)) {
            store.importAsNewBudget(data)
            return
        }
        #endif
        guard let next = usable.max(by: { $0.text("lastOpened") < $1.text("lastOpened") }) else { return }
        store.openBudget(id: next.text("id"))
    }

    // The root's modifiers come in four parts, each built on the one before and in this order: the
    // screen, its search, what it follows, and what it presents (`body`). As one chain, the older
    // Swift compiler that CI builds with (Xcode 26.6) gave up type-checking it.

    /// Welcome or the budget's tabs, with errors and messages over them.
    private var screen: some View {
        Group {
            if store.loading {
                Color.clear.pageProgress(updating: false, starting: slowStart).whenSlow(store.loading, $slowStart)
            } else if store.budget == nil && sync.hasLibrary {
                NavigationStack { LibraryView() }
            } else if store.budget == nil {
                WelcomeView(openLibrary: { showingLibrary = true })
            } else {
                // Every form, picker and report belongs to one library entry.
                MainTabs().id(store.identity ?? "")
                    // Another budget ends every reveal (AmountPrivacy).
                    .onChange(of: store.identity) { _, _ in AmountPrivacy.shared.remask() }
                    // Its Interactive Brokers accounts sync by themselves once a day, where this device has the token.
                    .task(id: Investments.filled(store.budget)) { await Investments.dailySync(store) }
            }
        }
        .background { ErrorAlert(message: store.error) { store.error = nil } }
        .overlay { ToastStack() }
    }

    /// This window's search (Request 57), over the screen and following the budget it searches.
    private var searching: some View {
        screen
        .environment(\.searchHost, search)
        .onAppear { setUpSearch() }
        #if DEBUG
        // Screenshots of search (Request 57): `-searchOpen maple` opens it with those words once a
        // budget is open, `-searchScope transactions` picks a scope, `-searchRelated YES` opens a
        // row's Related links. Debug builds only; nothing is kept.
        .task(id: store.budget != nil) {
            let defaults = UserDefaults.standard
            guard store.budget != nil else { return }
            // `-searchGo <key>` follows a destination as a result row would (Close then returns).
            if let key = defaults.string(forKey: "searchGo") {
                try? await Task.sleep(for: .seconds(3))
                search.open(page: "budget")
                try? await Task.sleep(for: .seconds(2))
                search.open(SearchDestinationWire(key: key))
                return
            }
            guard let text = defaults.string(forKey: "searchOpen") else { return }
            try? await Task.sleep(for: .seconds(3))
            search.open(page: "budget", text: text == "-" ? "" : text)
            if let scope = defaults.string(forKey: "searchScope").flatMap(SearchScope.init(rawValue:)) { search.session.scope = scope }
            try? await Task.sleep(for: .seconds(2))
            // The keyboard goes, so a capture shows the results.
            UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
            guard defaults.bool(forKey: "searchRelated") else { return }
            let rows = [search.session.page?.best].compactMap { $0 } + (search.session.page?.groups.flatMap(\.hits) ?? [])
            if let row = rows.first(where: { !$0.related.isEmpty }) { search.session.toggleRelated(row.key) }
        }
        #endif
        // Search follows the budget: an edit, undo, import or sync refreshes it; another budget,
        // profile or a closed one ends it; hiding amounts or another day refreshes what it may show.
        .onChange(of: "\(store.identity ?? "")|\(store.revision)|\(AmountPrivacy.shared.hidden)|\(store.month)|\(sync.status?.text("email") ?? "")") { _, _ in
            if let environment = search.environment() { search.session.update(environment) } else { search.close() }
        }
        // A sync that leaves this budget for review, or settles it: the attention group follows.
        .onChange(of: "\(sync.lastReport != nil)|\(sync.conflicts)") { _, _ in search.session.sendSources() }
    }

    /// What the app does as the budget changes, as it comes to the front and leaves it, and as
    /// files and links arrive.
    private var following: some View {
        searching
        #if DEBUG
        .task { await showSampleToasts() }
        #endif
        .onChange(of: History(revision: store.revision, undo: store.undoAvailable)) { _, _ in offerUndo() }
        .task(id: AppRating.shared.due) {
            guard AppRating.shared.due else { return }
            // Let the editor dismiss. A canceled task never consumes the next review opportunity.
            do { try await Task.sleep(for: .seconds(1.5)) } catch { return }
            let setup = SetupSession.shared
            let canPresent = phase == .active && setup.request == nil && setup.waiting == nil
                && !store.loading && !store.busy && store.error == nil && !showingLibrary
                && !GuidePractice.isPractice(store.budget)
                && store.budget.map({ !StarterBudget.isSample($0) }) == true
            if AppRating.shared.takeRequest(canPresent: canPresent) { requestReview() }
        }
        .onChange(of: phase) { _, phase in
            // Hidden amounts (AmountPrivacy): every reveal ends as the app leaves the screen.
            if phase != .active { AmountPrivacy.shared.remask() }
            coverSearch(phase)
            switch phase {
            case .active:
                store.foreground()
                startForegroundWork()
                AssistantController.shared.enterForeground()
                WidgetSync.schedule(store, after: .seconds(2))
                WeeklyNote.runIfDue(store)
                // The check-in's reminder waits once, for the time chosen (after an update, a restore, or leave given in Settings).
                Task { await GuideReminder.ensure() }
                BillReminders.schedule(store)
            case .background:
                // The widgets get the budget as it's left.
                WidgetSync.flush(store)
                BillReminders.flush(store)
                // A reply still being written keeps its events coming for the time iOS grants
                // it; the assistant stops them itself when the reply ends or that time is up.
                if !AssistantController.shared.enterBackground() { HostEvents.shared.stop() }
                sync.enterBackground()
            default:
                break
            }
        }
        // Background services start once the library is open, and schedules that came due while
        // the app was closed are entered: the app became active before there was a budget to enter them in.
        .onChange(of: store.loading) { _, loading in
            if !loading && phase == .active {
                store.foreground()
                startForegroundWork()
            }
        }
        // The widgets draw every change, a moment after the last (Widgets/WidgetSync.swift).
        .onChange(of: "\(store.identity ?? "")|\(store.version)|\(store.loading)") { _, _ in
            WidgetSync.schedule(store)
            BillReminders.schedule(store)
        }
        // A bill's reminder has no figures in it while amounts are hidden.
        .onChange(of: AmountPrivacy.shared.hidden) { _, _ in BillReminders.schedule(store) }
        .onReceive(NotificationCenter.default.publisher(for: .urbudgetHostEvent)) { notification in
            guard let event = notification.hostEvent else { return }
            switch event.name {
            case "host://open-url":
                if let url = URL(string: event.payload.text("url")), ["https", "http"].contains(url.scheme?.lowercased() ?? "") {
                    WebPresenter.open(url)
                }
            case "host://open-file":
                let path = event.payload.text("path")
                if !path.isEmpty { WebPresenter.share(URL(fileURLWithPath: path)) }
            default:
                break
            }
        }
        // Files shared to UrBudget from Files, Mail or AirDrop: statements and YNAB exports open their
        // imports; a backup asks whether it's a budget of its own or replaces this one.
        .onOpenURL(perform: open)
        .onChange(of: store.loading) { _, loading in
            guard !loading, let name = LaunchRoute.file,
                  let documents = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first else { return }
            LaunchRoute.file = nil
            open(documents.appendingPathComponent(name))
        }
        #if DEBUG
        .task(id: store.loading) { if !store.loading { await SyncQA.run(store: store, sync: sync) } }
        #endif
    }

    /// What the app opens over everything: the library, sync, a new transaction, an import or a
    /// backup, and another budget when the open one goes.
    var body: some View {
        following
        .onChange(of: AppActions.shared.openedBudget) { showingLibrary = false; showingSyncLink = false }
        .sheet(isPresented: $showingLibrary) { NavigationStack { LibraryView() } }
        .sheet(isPresented: $showingSyncLink) {
            NavigationStack {
                AccountSyncView()
                    .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { showingSyncLink = false } } }
            }
        }
        .sheet(isPresented: $welcomePreview, onDismiss: SetupSession.shared.begin) { WelcomeView() }
        // The setup walkthrough, over the first screen and the budget it makes.
        .fullScreenCover(item: Binding(get: { SetupSession.shared.request }, set: { SetupSession.shared.request = $0 })) { request in
            SetupWalkthrough(request: request, store: store).scrollIndicators(.hidden)
        }
        #if DEBUG
        // `-open setup` opens it: on the open budget at `-setupStep`, or on the draft with none.
        .task(id: store.loading || store.busy) {
            guard LaunchRoute.open == "setup", !store.loading, !store.busy,
                  store.budget != nil || !ProcessInfo.processInfo.arguments.contains("-sample") else { return }
            LaunchRoute.open = nil
            SetupSession.shared.request = SetupSession.Request(step: store.budget == nil ? nil : max(1, UserDefaults.standard.integer(forKey: "setupStep")))
        }
        #endif
        // The quick action and the Add a transaction shortcut, once a budget is open.
        .onChange(of: AppActions.shared.pending, initial: true) { _, _ in takeAction() }
        .onChange(of: store.budget == nil) { _, _ in takeAction() }
        .task(id: store.loading) { await restoreLastBudget() }
        .cover(item: $newTransaction) { TransactionEditor(request: $0) }
        .sheet(item: $opened) { file in
            if file.kind == .ynab { YnabImportView(files: [file.url]) } else { BankFileImportView(file: file.url) }
        }
        .confirmationDialog(backupTitle,
                            isPresented: Binding(get: { backup != nil }, set: { if !$0 { backup = nil } }), titleVisibility: .visible) {
            Button("Add as a new budget") { openBackup(replace: false) }
            if store.budget != nil { Button("Replace this budget", role: .destructive) { openBackup(replace: true) } }
        } message: {
            Text("A new budget leaves this one as it is. Replacing keeps a copy of this budget with its backups, and you can undo it.")
        }
        // A finished ChatGPT sign-in closes its callback page; closing the page early stops the sign-in.
        .onReceive(NotificationCenter.default.publisher(for: .assistantSignInFinished)) { _ in WebPresenter.closePage() }
        .onReceive(NotificationCenter.default.publisher(for: .urbudgetWebPageClosed)) { _ in
            if AssistantController.shared.signingIn { AssistantController.shared.cancelSignIn() }
        }
    }

    /// Shaking the phone undoes the last budget change, as it undoes elsewhere in iOS: the system's
    /// undo manager holds one action standing for the budget's history, renewed whenever it changes.
    /// (Typing in a field registers its own undo, which a shake offers first.)
    private func offerUndo() {
        guard let undoManager else { return }
        undoManager.removeAllActions(withTarget: store)
        guard store.undoAvailable else { return }
        undoManager.registerUndo(withTarget: store) { store in
            MainActor.assumeIsolated {
                // The message offering Undo for that change has nothing left to offer.
                store.toasts.removeAll { $0.undo }
                store.undo()
            }
        }
    }

    /// "Open UrBudget-2026-10-21.json?"
    private var backupTitle: Text {
        if let name = backup?.url.lastPathComponent { return Text("Open \(name)?") }
        return Text("Open this backup?")
    }

    #if DEBUG
    /// `-toasts` shows a few messages one after another, to see how they stack.
    private func showSampleToasts() async {
        guard ProcessInfo.processInfo.arguments.contains("-toasts"),
              (try? await Task.sleep(for: .seconds(1.5))) != nil else { return }
        store.showToast("Moved 50.00 SAR from Groceries to Dining out.", undo: true)
        try? await Task.sleep(for: .seconds(0.7))
        store.showToast("Always use Starbucks for bank payees with “STARBUCKS 0412”?",
                        action: ToastAction(label: "Add rule") {})
        try? await Task.sleep(for: .seconds(0.7))
        store.showToast("Imported 12 transactions into Checking. They're waiting for your approval.", undo: true,
                        offer: ToastAction(label: "Categorize with the assistant") {})
    }
    #endif

    private func takeAction() {
        guard let action = AppActions.shared.pending, !store.loading, let budget = store.budget else { return }
        AppActions.shared.pending = nil
        if case .transaction(let id) = action {
            // A row of the Recent widget opens its transaction; one removed since, every transaction.
            if let transaction = budget.row("transactions", id: id) {
                newTransaction = TransactionEditorRequest(transaction: transaction)
            } else {
                AppActions.shared.link = .init(route: .transaction(id))
            }
            return
        }
        // A widget's payee comes with its category and account, where they're still in the budget.
        let asked = AppActions.shared.newTransaction
        AppActions.shared.newTransaction = .init()
        guard store.requireEditAccess() else { return }
        newTransaction = TransactionEditorRequest(account: budget.row("accounts", id: asked.account) != nil ? asked.account : "",
                                                  payee: asked.payee,
                                                  category: budget.row("categories", id: asked.category) != nil ? asked.category : "",
                                                  amount: asked.amount)
    }

    private func open(_ url: URL) {
        // A widget's link: where its tap goes.
        if AppActions.shared.open(url) { return }
        // The code that adds a device to sync, scanned with the phone's own Camera.
        if url.scheme?.lowercased() == "urbudget" {
            sync.scannedLink = url.absoluteString
            // An Account & sync page already on screen takes it, and shows what comes of it. Only
            // with none is one brought up: a second, over the first, would leave the code to the
            // page underneath.
            if SyncPages.shared.front == nil { showingSyncLink = true }
            return
        }
        guard let file = OpenedFile(url) else {
            if url.isFileURL { store.error = String(localized: "UrBudget opens JSON backups, bank statements (CSV, OFX, QFX, QIF or MT940) and YNAB exports.") }
            return
        }
        let name = url.lastPathComponent
        if file.kind == .backup { backup = file }
        else if store.budget == nil { store.error = String(localized: "Create or open a budget first, then import \(name).") }
        else { opened = file }
    }

    private func openBackup(replace: Bool) {
        guard let file = backup else { return }
        backup = nil
        Task {
            do {
                let data = try await Task.detached(priority: .userInitiated) {
                    try ImportFiles.read(file.url, limit: 32 * 1024 * 1024, tooLarge: String(localized: "Choose a JSON backup smaller than 32 MB.")).data
                }.value
                if replace { store.importBudget(data) }
                else { store.importAsNewBudget(data) { store.showToast(openedAsNew(store.budget?.text("name"))) } }
            } catch {
                store.error = error.localizedDescription
            }
        }
    }

    private func openedAsNew(_ name: String?) -> String {
        guard let name else { return String(localized: "Opened the backup as a new budget.") }
        return String(localized: "Opened \(name) as a new budget.")
    }

    private func startForegroundWork() {
        guard !store.loading else { return }
        // The engine writes its messages in the app's language; it's told again on each return.
        Task.detached(priority: .utility) { AppLanguage.tellEngine() }
        HostEvents.shared.start()
        sync.start()
        appStore.start()
        // Counted as in use, at most once a day, each time the app comes to the front.
        Task.detached(priority: .utility) {
            // A profiling build can link an optimized Rust library.
            #if !DEBUG
            if Bundle.main.bundleIdentifier == "app.urbudget", let receipt = Bundle.main.appStoreReceiptURL {
                let channel = UsageCounts.channel(receipt: receipt)
                _ = try? NativeCore.service("reporting", ["action":"tick","channel":.string(channel)])
            }
            #endif
            UsageCounts.report()
        }
        AppRating.shared.opened()
    }

}

/// The first successful manual entry can request a review when its editor closes.
/// Only an actual StoreKit request starts the cooldown. StoreKit decides whether to show it.
@MainActor @Observable
final class AppRating {
    static let shared = AppRating()
    private(set) var due = false

    private let defaults: UserDefaults
    init(defaults: UserDefaults = .standard) { self.defaults = defaults }

    enum Key {
        static let askedDay = "rating.askedDay"
        static let askedVersion = "rating.askedVersion"
    }

    func opened(today: String = Dates.today) {
        // Versions through 1.0.8 kept the version but no date. Preserve their waiting period.
        if defaults.string(forKey: Key.askedDay) == nil, defaults.string(forKey: Key.askedVersion) != nil {
            defaults.set(today, forKey: Key.askedDay)
        }
    }

    func editorClosed(today: String = Dates.today) {
        opened(today: today)
        due = Self.ready(askedDay: defaults.string(forKey: Key.askedDay), today: today)
    }

    func takeRequest(canPresent: Bool, today: String = Dates.today) -> Bool {
        guard due else { return false }
        due = false
        guard canPresent, Self.ready(askedDay: defaults.string(forKey: Key.askedDay), today: today) else { return false }
        defaults.set(today, forKey: Key.askedDay)
        return true
    }

    nonisolated static func ready(askedDay: String?, today: String) -> Bool {
        guard let askedDay else { return true }
        guard let asked = Dates.day(askedDay), let now = Dates.day(today) else { return false }
        return now.timeIntervalSince(asked) >= 120 * 86_400
    }

    nonisolated static var version: String { Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "" }

    /// The App Store's page for writing a review of UrBudget.
    static let writeReview = URL(string: "https://apps.apple.com/app/id6825535486?action=write-review")!
}

/// Feedback goes by email to support, written in the phone's own mail app.
enum AppFeedback {
    static let address = "support@urbudget.app"

    /// A new email to support that says only which app and version it's from. Its subject stays in
    /// English for whoever reads it.
    static func mail(version: String = AppRating.version) -> URL {
        var parts = URLComponents()
        parts.scheme = "mailto"
        parts.path = address
        parts.queryItems = [URLQueryItem(name: "subject", value: "UrBudget feedback (iOS \(version))")]
        return parts.url ?? URL(string: "mailto:\(address)")!
    }
}

/// Anonymous usage counts, as the desktop and Android keep them (crates/urbudget-services/src/usage.rs):
/// the engine counts this copy as in use on urbudget.app when the day, week or month is new since it
/// was last counted, saying only what's new, with the app's version and where it came from. Nothing
/// identifies the copy, the device or the person. Settings & data → Privacy & data → Count this copy
/// as in use turns it off. Debug builds' engine counts only on the local server URBUDGET_API names.
enum UsageCounts {
    /// The switch's UserDefaults key, on by default.
    static let key = "usageCounts"

    /// Where this copy came from: TestFlight, whose builds carry a sandbox receipt, or the App Store.
    static func channel(receipt: URL?) -> String {
        receipt?.lastPathComponent == "sandboxReceipt" ? "testflight" : "appstore"
    }

    /// What to ask the engine's `usage_report` with, or nil while the switch is off.
    static func request(enabled: Bool, receipt: URL?, version: String) -> JSON? {
        guard enabled else { return nil }
        return ["platform": "ios", "channel": .string(channel(receipt: receipt)), "version": .string(version)]
    }

    /// Whether the switch is on.
    static func enabled(_ defaults: UserDefaults = .standard) -> Bool {
        defaults.object(forKey: key) as? Bool ?? true
    }

    /// Asks the engine to count this copy. Waits for the network, so call it off the main thread;
    /// offline, nothing is marked counted and the next return to the app tries again.
    static func report(_ defaults: UserDefaults = .standard) {
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? ""
        guard let request = request(enabled: enabled(defaults), receipt: Bundle.main.appStoreReceiptURL, version: version) else { return }
        _ = try? NativeCore.service("usage_report", request)
    }
}

/// A file another app opened in UrBudget, by what it holds.
struct OpenedFile: Identifiable {
    enum Kind { case backup, ynab, statement }
    let id = UUID()
    var url: URL
    var kind: Kind

    init?(_ url: URL) {
        guard url.isFileURL else { return nil }
        switch url.pathExtension.lowercased() {
        case "json": kind = .backup
        case "zip", "tsv": kind = .ynab
        case "csv", "ofx", "qfx", "qif", "sta", "940", "mt940", "txt": kind = .statement
        default: return nil
        }
        self.url = url
    }
}

enum AppTab: Hashable { case budget, transactions, accounts, reports, more }

/// Budget, Transactions, Accounts and Reports are tabs; More holds everything else.
struct MainTabs: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.searchHost) private var search
    @State private var tab = LaunchRoute.initialTab
    /// What the Transactions tab opens on. A card of the assistant can ask to see some
    /// transactions, and the tab then starts again on those alone; `registerShown` counts the
    /// times, so asking for the same ones again shows them again.
    @State private var register = RegisterTarget()
    @State private var registerShown = 0
    /// The tabs' width, and the whole window's (which the assistant can share with them).
    @State private var width: CGFloat = 0
    @State private var window = WindowSpan()
    /// Where the tabs themselves lie, for the fold's dock to end at the fold.
    @State private var tabsSpan = WindowSpan()
    @Environment(\.fold) private var fold
    /// A screen has its foot in use (a selection's actions): the fold's dock steps aside, as the tab bar does.
    @State private var tabsHidden = false

    private static let tabs: [(tab: AppTab, title: String, symbol: String)] = [
        (.budget, String(localized: "Budget"), "square.grid.2x2"),
        (.transactions, String(localized: "Transactions"), "arrow.left.arrow.right"),
        (.accounts, String(localized: "Accounts"), "building.columns"),
        (.reports, String(localized: "Reports"), "chart.bar.xaxis"),
        (.more, String(localized: "More"), "line.3.horizontal"),
    ]

    /// The page the assistant is told the app is on while it's open beside it.
    private var place: String {
        switch tab {
        case .budget: return "budget"
        case .transactions: return "transactions"
        case .accounts: return "accounts"
        case .reports: return "reports"
        case .more: return AppActions.shared.morePlace ?? "assistant"
        }
    }

    var body: some View {
        let actions = AppActions.shared
        // The assistant's side: the far side of a fold, or a share of a wide window.
        let side = WideLayout.assistantSide(span: window, fold: fold)
        let beside = actions.panel != nil && side != nil
        return HStack(spacing: 0) {
            tabs
                // Beside the assistant the app is a screen of its own: it sees no fold, lays out
                // by the width it has, and keeps its tab bar.
                .environment(\.fold, beside ? FoldState() : fold)
                .measuringSpan($tabsSpan)
                // Search's panel on a wide window stands over the tabs, clear of the assistant.
                .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { search?.paneFrame = $0 }
                .overlay(alignment: .bottomLeading) {
                    // On the start side of a fold the tabs stand in a dock that keeps to that side.
                    if !beside, !tabsHidden, fold.docksTabs, let hinge = WideLayout.hinge(across: tabsSpan, fold: fold) {
                        FoldDock(tabs: Self.tabs, selection: $tab).frame(width: hinge.before).ignoresSafeArea(.keyboard)
                    }
                }
                .onPreferenceChange(TabsHiddenKey.self) { tabsHidden = $0 }
            // On a wide window, or across a fold, the assistant sits beside the app, and both stay in use.
            if let panel = actions.panel, let side {
                if side.gap > 0 { FoldGap(width: side.gap) } else { Divider().ignoresSafeArea() }
                AssistantView(request: panel.request, beside: true, place: place)
                    .id(panel.id)
                    .frame(width: side.width)
                    .transition(.move(edge: .trailing))
            }
        }
        .animation(.snappy(duration: 0.25), value: actions.panel?.id)
        // A page's tour, over the tabs and their bar; asked for from anywhere, it goes to the page.
        .overlay { GuideTourLayer() }
        .onChange(of: tab, initial: true) { _, current in
            if current == .reports { NativeCore.reportingSignal("reports") }
        }
        .onChange(of: GuideTour.shared.request) { _, request in if request != nil { tab = Self.tab(for: GuideTour.shared.page) } }
        // Another tab (a keyboard shortcut) ends it: its stops are its page's.
        .onChange(of: tab) { _, tab in if tab != Self.tab(for: GuideTour.shared.page) { GuideTour.shared.end() } }
        .onDisappear { GuideTour.shared.end() }
        // The weekly check-in (its reminder, or Help) opens on Budget.
        .onChange(of: AppActions.shared.checkin, initial: true) { _, request in if request != nil { tab = .budget } }
        .measuringSpan($window)
        .onChange(of: side != nil, initial: true) { _, fits in
            actions.besideFits = fits
            // The window narrowed (or the phone folded) with the assistant beside the app: it
            // closes, its conversation kept.
            if !fits { actions.panel = nil }
        }
    }

    /// The tab a page's tour is on.
    private static func tab(for page: String) -> AppTab {
        switch page {
        case "transactions": return .transactions
        case "accounts": return .accounts
        case "reports": return .reports
        default: return .budget
        }
    }

    private var tabs: some View {
        tabView
            .background { PageWarmer() }
            .measuringWidth($width)
            .environment(\.windowWidth, width)
            .background {
            // Hidden buttons carry ⌘1–⌘5, as the desktop's sidebar shortcuts do.
                ForEach(Array(Self.tabs.enumerated()), id: \.offset) { index, destination in
                    Button { tab = destination.tab } label: { Text(verbatim: "") }
                        .keyboardShortcut(KeyEquivalent(Character(String(index + 1))), modifiers: .command)
                        .hidden()
                }
            }
            // A card of the assistant asked to see something, as its sheet closed.
            .onChange(of: AppActions.shared.destination) { _, destination in go(destination) }
            .onChange(of: AppActions.shared.openedBudget) { tab = .budget }
            // A widget's link, at launch or while the app runs.
            .onChange(of: AppActions.shared.link, initial: true) { _, link in follow(link) }
            // Where a result of Search UrBudget goes (Request 57), and the tab in use for it.
            .onChange(of: search?.route?.id) { _, _ in followSearch(search?.route) }
            .onChange(of: tab, initial: true) { _, tab in search?.tabChanged(to: tab) }
            // ⌘K opens Search UrBudget from anywhere in the tabs.
            .background {
                Button { search?.open(page: place) } label: { Text(verbatim: "") }
                    .keyboardShortcut("k", modifiers: .command)
                    .hidden()
            }
            // The assistant, asked for by a message over the tabs (an import's "Categorize with
            // the assistant"), which no screen of its own could present.
            .assistant(Binding(get: { AppActions.shared.asking }, set: { AppActions.shared.asking = $0 }))
    }

    /// Goes where a card of the assistant asked: the Transactions tab showing its transactions
    /// alone; a page of the app (a page under More, an account's transactions, Accounts, Reports
    /// or Plan ahead); or else the Budget tab on its month, where its categories are marked.
    private func go(_ destination: AppActions.Destination?) {
        guard let destination else { return }
        AppActions.shared.destination = nil
        switch destination.part {
        case .transactions:
            // An account's own transactions, or all of them when it names none that's here.
            let known = store.budget?.row("accounts", id: destination.account) != nil
            register = destination.transactions.isEmpty ? RegisterTarget(account: known ? destination.account : "")
                : RegisterTarget(only: destination.transactions)
            registerShown += 1
            tab = .transactions
        case .more(let page):
            AppActions.shared.moreRequest = .init(page: page)
            tab = .more
        case .plan:
            AppActions.shared.plan = UUID()
            tab = .budget
        case .accounts:
            tab = .accounts
        case .reports:
            tab = .reports
        case .budget:
            if Dates.isMonth(destination.month) { store.selectMonth(destination.month) }
            if !destination.categories.isEmpty { AppActions.shared.marking = .init(categories: Set(destination.categories)) }
            tab = .budget
        }
    }

    /// Goes where a widget's link points: Budget on this month (with a category or a sheet
    /// open), a register, a page under More, Reports, or the assistant.
    private func follow(_ link: AppActions.Link?) {
        guard let link else { return }
        let actions = AppActions.shared
        actions.link = nil
        switch link.route {
        case .budget, .category, .cover, .assign, .unassigned:
            if store.month != Dates.currentMonth { store.selectMonth(Dates.currentMonth) }
            if link.route != .budget { actions.budgetRequest = link }
            tab = .budget
        case .uncategorized:
            register = .needsCategory(on: Dates.today)
            registerShown += 1
            tab = .transactions
        case .scheduled:
            actions.moreRequest = .init(page: "schedules")
            tab = .more
        case .widgets:
            actions.moreRequest = .init(page: "widgets")
            tab = .more
        case .reports:
            tab = .reports
        case .accounts:
            tab = .accounts
        case .account(let id):
            // An account that's gone shows every transaction.
            register = RegisterTarget(account: store.budget?.row("accounts", id: id) != nil ? id : "")
            registerShown += 1
            tab = .transactions
        case .transaction:
            // The transaction itself opens over the app (the root view's); one that's gone comes here.
            register = RegisterTarget()
            registerShown += 1
            tab = .transactions
        case .assistant(let ask, let thread, let receipt, let key):
            let request = AppActions.assistantRequest(ask: ask, thread: thread, receipt: receipt, key: key)
            if !actions.openBeside(request) { actions.asking = request }
        case .new:
            break
        }
    }

    /// Goes where a result of Search UrBudget points that's a tab, or something a tab opens:
    /// Budget's month, category or sheet, or a report with its period.
    private func followSearch(_ request: SearchRouteRequest?) {
        guard let request, let search else { return }
        search.route = nil
        let actions = AppActions.shared
        switch request.target {
        case .tab(let destination):
            tab = destination
        case .report:
            search.reportRequest = request
            tab = .reports
        case .budget(let opening):
            if let month = request.args.month, Dates.isMonth(month), month != store.month { store.selectMonth(month) }
            let category = request.args.categoryId ?? ""
            switch opening {
            case .category, .explain, .target, .snooze, .categoryNote, .group:
                if !category.isEmpty { actions.budgetRequest = .init(route: .category(category)) }
            case .unassigned:
                actions.budgetRequest = .init(route: .unassigned)
            case .checkin:
                actions.checkin = UUID()
            default:
                if !category.isEmpty { actions.marking = .init(categories: [category]) }
            }
            tab = .budget
        default:
            break
        }
    }

    /// On iPad (iOS 18 and later) the tabs can also open as a sidebar; on iPhone they're the tab bar.
    @ViewBuilder private var tabView: some View {
        if #available(iOS 18.0, *) {
            TabView(selection: $tab) {
                ForEach(Self.tabs, id: \.tab) { item in
                    Tab(item.title, systemImage: item.symbol, value: item.tab) { screen(item.tab) }
                }
            }
            .tabViewStyle(.sidebarAdaptable)
        } else {
            TabView(selection: $tab) {
                ForEach(Self.tabs, id: \.tab) { item in
                    screen(item.tab).tabItem { Label(item.title, systemImage: item.symbol) }.tag(item.tab)
                }
            }
        }
    }

    @ViewBuilder private func screen(_ tab: AppTab) -> some View {
        // Accounts and More have no detail of their own: on a fold they keep to its start side.
        Group {
            switch tab {
            case .budget: BudgetTab()
            case .transactions: RegisterTab(target: register).id(registerShown)
            case .accounts: FoldPage { AccountsView() }
            case .reports: ReportsView()
            case .more: FoldPage { MoreView() }
            }
        }
        .tabBarOffFold()
        // The messages over the tabs stand just above the tab bar.
        .toastFloor()
    }
}

/// Works the main pages out a moment after the budget or its month settles, while another is
/// open, so each opens on its content the first time too; and again after an edit, for the ones
/// waiting behind the page in use (`PageWarm`). A view of its own: read by the tabs, the budget's
/// version had them, and every tab's page with them, worked through again at each edit.
private struct PageWarmer: View {
    @Environment(BudgetStore.self) private var store

    var body: some View {
        Color.clear
            .task(id: "\(store.pageOwner ?? "")|\(store.month)|\(store.budget != nil)|\(store.version)|\(store.summary != nil)") {
                guard store.budget != nil else { return }
                await PageWarm.run(PageWarm.pages(store), owner: store.pageOwner)
            }
    }
}

/// Budget's tab. It has nothing of its own to compare, so the tabs drawn again (another tab picked)
/// leave it alone: `BudgetView` keeps settings (`@AppStorage`) that SwiftUI
/// can't see are unchanged, and made anew by the tabs it was drawn again, every row with it, at each
/// tap on the tab bar.
private struct BudgetTab: View {
    var body: some View { BudgetView() }
}

/// What the transaction editor opens with: a transaction to edit, or the account a new one goes in.
struct TransactionEditorRequest: Identifiable {
    let id = UUID()
    var transaction: JSON?
    var account = ""
    /// A new transaction's payee and category, from a widget's Quick add.
    var payee = ""
    var category = ""
    /// A new transaction's amount in cents, typed on the keypad widget.
    var amount: Int64 = 0
    /// Opened by the guide (the first month's or the check-in's Add a transaction): the form's
    /// tour starts by itself the first time.
    var guided = false
}

/// Whether a page's add button is shrunk. Kept apart from the page, so the button alone redraws
/// when a scroll turns, not the page and its list with it (which stalled a flick as it began).
@MainActor @Observable final class AddButtonShrink {
    var compact = false
}

/// "+ Transaction" floats above the tab bar on Liquid Glass, as Android's floats on its frosted
/// glass, and shrinks to its plus while a list scrolls down (see `shrinksAddButton`).
struct AddTransactionButton: View {
    /// Room a list it floats over keeps at its end, so the last row scrolls clear of it: its 48
    /// points and the 12 under it, the home indicator's 20 (the button keeps above it; a list's
    /// end can reach under it, as the budget's did beside an inspector on the 13-inch iPad, where
    /// the button covered "Category group") and 12 between.
    @Environment(BudgetStore.self) private var store
    static let listClearance: CGFloat = 12 + 48 + 20 + 12

    var account = ""
    /// Its page's scrolling, which shrinks it (`shrinksAddButton`).
    var shrink: AddButtonShrink?
    /// The tour stop it is (Budget's, or the Transactions tab's), when a tour points at it.
    var guide: GuideStop?
    @State private var editing: TransactionEditorRequest?
    /// On a wide window's Transactions tab the new transaction opens beside the register.
    @Environment(\.editorPane) private var pane
    /// On a fold the tabs stand in a dock at this screen's foot, which the button floats over.
    @Environment(\.dockRoom) private var dockRoom

    /// While messages show above the tab bar, the button rises over them.
    private var rise: CGFloat {
        let stack = ToastFloor.shared.stackHeight
        return stack > 0 ? stack + 8 : 0
    }

    var body: some View {
        let compact = shrink?.compact ?? false
        if !store.viewOnly {
        Button {
            guard store.requireEditAccess() else { return }
            let request = TransactionEditorRequest(account: account)
            if let pane { pane.open(request) } else { editing = request }
        } label: {
            HStack(spacing: 10) {
                Image(systemName: "plus")
                    .font(.system(size: 17, weight: .bold))
                    .foregroundStyle(.white)
                    .frame(width: 34, height: 34)
                    .background(Color.urAccent.gradient, in: Circle())
                if !compact {
                    Text("Transaction")
                        .font(.headline)
                        .foregroundStyle(Color.primary)
                        .fixedSize()
                        .transition(.opacity.combined(with: .scale(scale: 0.85, anchor: .leading)))
                }
            }
            .padding(.leading, 7)
            .padding(.trailing, compact ? 7 : 18)
            .frame(height: 48)
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .glassCapsule()
        .guideTarget(guide)
        .animation(.snappy(duration: 0.28), value: compact)
        .padding(.trailing, 16)
        .padding(.bottom, 12 + dockRoom + rise)
        .animation(.spring(duration: 0.42, bounce: 0.2), value: rise)
        .accessibilityLabel("Add transaction")
        .keyboardShortcut("n", modifiers: .command)
        .sensoryFeedback(.impact(weight: .light), trigger: editing != nil)
        .cover(item: $editing) { TransactionEditor(request: $0) }
        }
    }
}

extension View {
    /// Liquid Glass on iOS 26, a frosted capsule before it.
    @ViewBuilder func glassCapsule() -> some View {
        if #available(iOS 26.0, *) {
            glassEffect(.regular.interactive(), in: Capsule())
        } else {
            background(.regularMaterial, in: Capsule())
                .overlay(Capsule().strokeBorder(Color.white.opacity(0.22), lineWidth: 0.5))
                .shadow(color: .black.opacity(0.14), radius: 14, y: 5)
        }
    }

    /// Shrinks the page's add button while the list scrolls down and brings it back when it
    /// scrolls up, as Android's add button shrinks. iOS 17 keeps the button full size.
    @ViewBuilder func shrinksAddButton(_ shrink: AddButtonShrink) -> some View {
        if #available(iOS 18.0, *) {
            onScrollGeometryChange(for: CGFloat.self, of: { $0.contentOffset.y + $0.contentInsets.top }) { old, new in
                if new < 24 { shrink.compact = false }
                else if new > old + 6 { shrink.compact = true }
                else if new < old - 6 { shrink.compact = false }
            }
        } else {
            self
        }
    }
}

/// The ⋯ menu: undo, redo, the budget library and Settings.
/// The assistant, a tap away on every tab's bar, as on Android. It's told the page it was asked from.
struct AssistantBarButton: View {
    var page = "assistant"
    var account = ""
    @State private var asking: AssistantRequest?

    var body: some View {
        Button { asking = AssistantRequest(page: page, account: account) } label: { Image(systemName: "sparkles") }
            .accessibilityLabel("Assistant")
            .assistant($asking)
    }
}

struct BudgetActionsMenu: View {
    @Environment(BudgetStore.self) private var store
    @Environment(SyncCoordinator.self) private var sync
    /// Where the menu is, for its Assistant: the page (by the key the assistant knows it by), and
    /// the account or category a register shows.
    var place = "assistant"
    var account = ""
    var category = ""
    /// Budget's weekly check-in, in its menu.
    var checkin: (() -> Void)?
    /// Plan ahead, in Budget's menu.
    var calendar: (() -> Void)?
    /// The page whose help the menu offers, where the bar has no room for its own ? (Transactions).
    var help: String?
    @State private var page: Page?
    @State private var asking: AssistantRequest?

    enum Page: String, Identifiable {
        case library, settings, sync, sharing, assistant, help
        var id: String { rawValue }
    }

    var body: some View {
        Menu {
            Button { store.undo() } label: { Label("Undo", systemImage: "arrow.uturn.backward") }
                .keyboardShortcut("z", modifiers: .command)
                .disabled(!store.undoAvailable || store.busy)
            Button { store.redo() } label: { Label("Redo", systemImage: "arrow.uturn.forward") }
                .keyboardShortcut("z", modifiers: [.command, .shift])
                .disabled(!store.redoAvailable || store.busy)
            Divider()
            if checkin != nil || calendar != nil {
                if let calendar { Button(action: calendar) { Label("Plan ahead", systemImage: "calendar") } }
                if let checkin { Button(action: checkin) { Label("Weekly check-in", systemImage: "checklist") } }
                Divider()
            }
            if help != nil {
                Button { page = .help } label: { Label("Help with this page", systemImage: "questionmark.circle") }
                Divider()
            }
            // Hide amounts in the app (AmountPrivacy), from every page with this menu; hiding them
            // says so, with Show amounts (Request 64).
            Button { store.setAmountsHidden(!AmountPrivacy.shared.hidden) } label: {
                AmountPrivacy.shared.hidden ? Label("Show amounts", systemImage: "eye") : Label("Hide amounts", systemImage: "eye.slash")
            }
            Divider()
            if store.openAccess != nil {
                Button { page = .sharing } label: { Label("Shared budgets", systemImage: "person.2") }
            }
            if sync.hasSavedWork {
                Button { page = .library } label: { Label("Review saved work", systemImage: "tray.full") }
            }
            Button { page = .library } label: { Label("Budgets", systemImage: "books.vertical") }
            // Also a button on the bar; here too, for a bar too crowded to show it (an iPad's, with its tabs).
            Button {
                let request = AssistantRequest(page: place, account: account, category: category)
                if !AppActions.shared.openBeside(request) { asking = request; page = .assistant }
            } label: { Label("Assistant", systemImage: "sparkles") }
            if sync.signedIn && sync.unlocked {
                Button { Task { try? await sync.syncNow() } } label: { Label("Sync now", systemImage: "arrow.triangle.2.circlepath") }
                    .disabled(sync.syncing)
            }
            Button { page = .sync } label: { Label(sync.signedIn ? sync.statusLabel : String(localized: "Account & sync"), systemImage: sync.statusSymbol) }
            Button { page = .settings } label: { Label("Settings & data", systemImage: "gearshape") }
        } label: {
            Label(sync.signedIn ? sync.statusLabel : String(localized: "More actions"), systemImage: "ellipsis.circle")
                .font(.caption)
                .overlay(alignment: .topTrailing) {
                    // Sync that's paused or waiting for a decision shows here on every tab.
                    if sync.needsYou { Circle().fill(Color.urWarning).frame(width: 8, height: 8).offset(x: 2, y: -2) }
                }
        }
        .accessibilityLabel(sync.conflicts > 0 ? Text("More actions, a synced budget needs review") : sync.needsYou ? Text("More actions, sync is paused") : Text("More actions"))
        // Help's tour and weekly check-in go to their page: Settings, open from here, makes way.
        .onChange(of: GuideTour.shared.request) { _, request in if request != nil { page = nil } }
        .onChange(of: AppActions.shared.checkin) { _, request in if request != nil { page = nil } }
        .onChange(of: AppActions.shared.openedBudget) { page = nil }
        .sheet(item: $page) { page in
            switch page {
            case .assistant:
                AssistantView(request: asking)
            case .help:
                GuidePageHelp(page: help ?? "")
            case .library, .settings, .sync, .sharing:
                NavigationStack {
                    Group {
                        switch page {
                        case .library: LibraryView()
                        case .sharing: SharedBudgetsView(focus: store.openAccess?.id ?? "")
                        case .settings: SettingsView()
                        default: AccountSyncView()
                        }
                    }
                    .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { self.page = nil } } }
                }
            }
        }
    }
}
