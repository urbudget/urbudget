import SwiftUI

/// The pages More leads to.
enum MoreRoute: Hashable {
    case library, sync, schedules, loans, payees, banks, brokers, settings, assistantSettings, widgets, learn

    /// The page as the assistant knows it (Android's names for them); nil for the assistant's own settings.
    var place: String? {
        switch self {
        case .library: return "Budget library"
        case .sync: return "Account & sync"
        case .schedules: return "scheduled"
        case .loans: return "loans"
        case .payees: return "payees"
        case .banks: return "bankConnections"
        case .brokers: return "Investments"
        case .settings, .widgets: return "settings"
        case .assistantSettings: return nil
        case .learn: return "learn"
        }
    }
}

/// A More page's bar has the Assistant button and the ⋯ menu, as every page's has on Android.
/// On a phone, a page with a + of its own (Scheduled, Payees & rules) keeps its title's room as an
/// account's register does: its Assistant is in the ⋯ menu.
private struct MorePageBar: ViewModifier {
    var place: String?
    var ownButton: Bool
    @Environment(\.horizontalSizeClass) private var widthClass

    func body(content: Content) -> some View {
        if let place {
            content.toolbar {
                ToolbarItemGroup(placement: .trailingBar) {
                    if !(ownButton && widthClass == .compact) { AssistantBarButton(page: place) }
                    BudgetActionsMenu(place: place)
                }
            }
        } else {
            content
        }
    }
}

/// More: the pages the tabs don't cover, in Android's order. On a phone they're on a sheet over the
/// page (`MoreDrawer`), as Android's drawer has them, and the page picked there opens on this tab
/// with a way back to the tab it was picked over. Elsewhere this tab lists them.
struct MoreView: View {
    /// Back from a page picked on the phone's sheet, to the tab it was picked over.
    var leave: () -> Void = {}
    @Environment(BudgetStore.self) private var store
    @Environment(SyncCoordinator.self) private var sync
    @Environment(\.horizontalSizeClass) private var widthClass
    @State private var path: [MoreRoute] = []
    /// On a phone, the page picked on More's sheet, which this tab shows.
    @State private var root: MoreRoute?
    @State private var sheet: MoreSheet?

    enum MoreSheet: String, Identifiable {
        case assistant, bankImport, ynabImport
        var id: String { rawValue }
    }

    private var phone: Bool { widthClass == .compact }

    var body: some View {
        NavigationStack(path: $path) {
            Group {
                if phone, let root {
                    page(root).toolbar {
                        ToolbarItem(placement: .topBarLeading) {
                            Button(action: leave) { Image(systemName: "chevron.backward") }
                                .accessibilityLabel("Back")
                        }
                    }
                } else {
                    list
                }
            }
            .navigationDestination(for: MoreRoute.self) { page($0) }
            // The page open, for the assistant beside the app.
            .onChange(of: path) { _, _ in notePlace() }
            .onChange(of: root) { _, _ in notePlace() }
            .onAppear(perform: notePlace)
            .onDisappear { AppActions.shared.morePlace = nil }
            .navigationDestination(for: RegisterTarget.self) { TransactionsList(target: $0) }
            .sheet(item: $sheet) { sheet in
                switch sheet {
                case .assistant: AssistantView()
                case .bankImport: BankFileImportView()
                case .ynabImport: YnabImportView()
                }
            }
            .onAppear(perform: openLaunchRoute)
            // A page a card of the assistant asked for, whether More was showing or not.
            .onAppear(perform: openRequested)
            .onChange(of: AppActions.shared.moreRequest) { _, _ in openRequested() }
        }
    }

    private var list: some View {
        AppList {
            Section {
                link(.learn, String(localized: "Learn"), String(localized: "Lessons, practice, the weekly check-in and tours"), "graduationcap")
                link(.schedules, String(localized: "Scheduled"), String(localized: "Bills, income and repeating transactions"), "calendar.badge.clock")
                link(.payees, String(localized: "Payees & rules"), String(localized: "Default categories and import rules"), "person.2")
                link(.banks, String(localized: "Bank connections"), String(localized: "Link accounts and review downloads"), "building.columns")
                // What the investment accounts hold and are worth: from Interactive Brokers' own
                // statements, a bank connection, a positions file or a typed value (HoldingsSetup.swift).
                link(.brokers, String(localized: "Investments"), String(localized: "What your investments hold and what they're worth"), "chart.pie")
                link(.sync, String(localized: "Account & sync"), moreSyncDetail(sync), "arrow.triangle.2.circlepath.icloud", badge: sync.conflicts)
                link(.library, String(localized: "Budget library"), String(localized: "Budgets, backups and fresh starts"), "folder")
                link(.settings, String(localized: "Settings & data"), String(localized: "Backups, imports, formats and appearance"), "gearshape")
            }
        }
        .groupedList()
        .startPaneContent()
        .barTitle(Text("More"))
    }

    private func page(_ route: MoreRoute) -> some View {
        Group {
            switch route {
            case .library: LibraryView()
            case .sync: AccountSyncView()
            case .schedules: SchedulesView()
            case .loans: LoanPlannerView()
            case .payees: PayeesView()
            case .banks: BankConnectionsView()
            case .brokers: InvestmentsHomeView()
            case .settings: SettingsView()
            case .assistantSettings: AssistantSettingsView()
            case .widgets: WidgetSettingsView()
            case .learn: GuideLearnView()
            }
        }
        .modifier(MorePageBar(place: route.place, ownButton: route == .schedules || route == .payees))
    }

    private func notePlace() {
        AppActions.shared.morePlace = (path.last ?? (phone ? root : nil))?.place
    }

    /// Opens pages, the first under the rest: on a phone the first is the one this tab shows.
    private func show(_ routes: [MoreRoute]) {
        if phone, let first = routes.first {
            root = first
            path = Array(routes.dropFirst())
        } else {
            path = routes
        }
    }

    /// Opens the page asked for (on More's sheet, or by a card of the assistant), in place of
    /// whatever page was open.
    private func openRequested() {
        guard let request = AppActions.shared.moreRequest else { return }
        AppActions.shared.moreRequest = nil
        switch request.page {
        case "library": show([.library])
        case "sync": show([.sync])
        case "schedules": show([.schedules])
        case "loans": show([.loans])
        case "payees": show([.payees])
        case "banks": show([.banks])
        case "brokers": show([.brokers])
        case "settings": show([.settings])
        case "widgets": show([.settings, .widgets])
        case "learn": show([.learn])
        default: break
        }
    }

    /// A page of More, as a row of its card.
    private func link(_ route: MoreRoute, _ title: String, _ detail: String, _ symbol: String, badge: Int = 0) -> some View {
        NavigationLink(value: route) { MoreRow(title: title, detail: detail, symbol: symbol, badge: badge) }
    }

    /// Debug builds can open a page at launch (`-open sync`), for screenshots on a device.
    private func openLaunchRoute() {
        guard path.isEmpty, root == nil, sheet == nil, let route = LaunchRoute.open else { return }
        LaunchRoute.open = nil
        switch route {
        case "library": show([.library])
        case "sync": show([.sync])
        case "schedules": show([.schedules])
        case "loans": show([.loans])
        case "payees": show([.payees])
        case "banks": show([.banks])
        case "brokers": show([.brokers])
        case "settings": show([.settings])
        case "assistantSettings": show([.assistantSettings])
        case "learn": show([.learn])
        case "widgets": show([.settings, .widgets])
        case "assistant": if !AppActions.shared.openBeside(nil) { sheet = .assistant }
        case "bankImport": sheet = .bankImport
        case "ynab": sheet = .ynabImport
        default: LaunchRoute.open = route
        }
    }
}

/// What Account & sync's row says of it.
@MainActor func moreSyncDetail(_ sync: SyncCoordinator) -> String {
    guard sync.signedIn else { return String(localized: "Sign in to sync with your other devices") }
    if sync.conflicts > 0 { return String(localized: "\(sync.conflicts) budgets need review", locale: .app) }
    return sync.unlocked ? String(localized: "Encrypted sync is on") : String(localized: "Signed in · sync is locked")
}

/// More on a phone, as Android's drawer: the budget (to switch or manage budgets), the pages the
/// tabs don't cover and the assistant, the imports, then Settings & data, on a sheet over the page.
struct MoreDrawer: View {
    enum Pick: Equatable {
        /// A page under More, by the name `AppActions.MoreRequest` knows it by.
        case page(String)
        case assistant, bankImport, ynabImport
    }

    var pick: (Pick) -> Void
    @Environment(BudgetStore.self) private var store
    @Environment(SyncCoordinator.self) private var sync

    var body: some View {
        AppList {
            Section { budgetCard }
            Section {
                row(.page("learn"), String(localized: "Learn"), String(localized: "Lessons, practice, the weekly check-in and tours"), "graduationcap")
                row(.page("schedules"), String(localized: "Scheduled"), String(localized: "Bills, income and repeating transactions"), "calendar.badge.clock")
                row(.page("payees"), String(localized: "Payees & rules"), String(localized: "Default categories and import rules"), "person.2")
                row(.page("banks"), String(localized: "Bank connections"), String(localized: "Link accounts and review downloads"), "building.columns")
                row(.page("brokers"), String(localized: "Investments"), String(localized: "What your investments hold and what they're worth"), "chart.pie")
                row(.page("sync"), String(localized: "Account & sync"), moreSyncDetail(sync), "arrow.triangle.2.circlepath.icloud", badge: sync.conflicts)
                row(.assistant, String(localized: "Assistant"), String(localized: "Ask about your budget and review its changes"), "sparkles")
            }
            Section {
                row(.bankImport, String(localized: "Import bank file"), String(localized: "CSV, Excel, OFX, QIF and more, reviewed first"), "doc.badge.arrow.up")
                row(.ynabImport, String(localized: "Import from YNAB"), String(localized: "From YNAB's API or its export files"), "square.and.arrow.down.on.square")
            }
            Section {
                row(.page("settings"), String(localized: "Settings & data"), nil, "gearshape", tint: .secondary)
            }
        }
        .groupedList()
        .presentationDetents([.large])
        .presentationDragIndicator(.visible)
    }

    /// The budget open: its initials, name and currency; it leads to the budget library.
    private var budgetCard: some View {
        let name = store.budget?.text("name") ?? ""
        return Button { pick(.page("library")) } label: {
            HStack(spacing: 12) {
                Text(Self.initials(name))
                    .font(.headline).foregroundStyle(Color.urOnSolid)
                    .frame(width: 44, height: 44)
                    .background(Color.urAccent, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                VStack(alignment: .leading, spacing: 2) {
                    Text(name).font(.headline).foregroundStyle(Color(uiColor: .label))
                    Text("\(store.currency) · Switch or manage budgets").font(.footnote).foregroundStyle(Color.secondary)
                }
                Spacer(minLength: 0)
                Image(systemName: "chevron.up.chevron.down").font(.footnote.weight(.semibold)).foregroundStyle(Color.secondary)
            }
            .padding(.vertical, 4)
            .contentShape(Rectangle())
        }
        .accessibilityElement(children: .combine)
    }

    private func row(_ choice: Pick, _ title: String, _ detail: String?, _ symbol: String, badge: Int = 0, tint: Color = .urAccent) -> some View {
        Button { pick(choice) } label: {
            MoreRow(title: title, detail: detail, symbol: symbol, badge: badge, tint: tint, chevron: true)
        }
    }

    /// A budget's first two letters or digits, as Android's card has them.
    static func initials(_ name: String) -> String {
        let letters = String(name.filter { $0.isLetter || $0.isNumber }.prefix(2)).uppercased()
        return letters.isEmpty ? "UB" : letters
    }
}

/// A row of More, as Android's: the page's symbol in a soft circle of its colour, its name over
/// what it's for, and a count when something there needs attention.
struct MoreRow: View {
    var title: String
    var detail: String?
    var symbol: String
    var badge = 0
    var tint: Color = .urAccent
    /// A row that's a button, not a link, draws the chevron a link gets from its list.
    var chevron = false

    var body: some View {
        HStack(spacing: 14) {
            Image(systemName: symbol)
                .font(.system(size: 16, weight: .medium))
                .foregroundStyle(tint)
                .frame(width: 38, height: 38)
                .background(tint.opacity(0.13), in: Circle())
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.body.weight(.medium)).foregroundStyle(Color(uiColor: .label))
                if let detail {
                    Text(detail).font(.footnote).foregroundStyle(Color.secondary).lineLimit(3)
                }
            }
            Spacer(minLength: 0)
            if badge > 0 {
                Text("\(badge)").font(.caption.bold()).foregroundStyle(.white)
                    .padding(.horizontal, 7).frame(minHeight: 20)
                    .background(Color.urWarning, in: Capsule())
            }
            if chevron {
                Image(systemName: "chevron.forward").font(.footnote.weight(.semibold)).foregroundStyle(Color.urTertiary)
            }
        }
        .padding(.vertical, 2)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }
}

/// Where a debug build opens at launch: `-tab accounts`, `-open sync`. Release builds ignore it.
enum LaunchRoute {
    static let morePages: Set<String> = ["library", "sync", "schedules", "loans", "payees", "banks", "brokers", "settings",
                                         "assistantSettings", "assistant", "bankImport", "ynab", "learn", "widgets"]
    static let accountPages: Set<String> = ["register", "networth", "loanRegister", "cardRegister"]
    static var initialTab: AppTab {
        tab ?? (open.map(morePages.contains) == true ? .more : open.map(accountPages.contains) == true ? .accounts : startTab)
    }

    /// The page the app starts on, and a budget opens on: Budget, or all transactions (Settings).
    static var startTab: AppTab {
        open == nil && UserDefaults.standard.string(forKey: "startPage") == "transactions" ? .transactions : .budget
    }

    #if DEBUG
    nonisolated(unsafe) static var tab: AppTab? = {
        switch value(after: "-tab") {
        case "budget": return .budget
        case "transactions": return .transactions
        case "accounts": return .accounts
        case "reports": return .reports
        case "more": return .more
        default: return nil
        }
    }()
    nonisolated(unsafe) static var open: String? = value(after: "-open")
    /// A file in the app's Documents folder, opened as if another app had shared it (`-openFile statement.csv`).
    nonisolated(unsafe) static var file: String? = value(after: "-openFile")
    /// A JSON backup in the app's Documents folder that an empty library starts on, with no
    /// questions (`-seed budget.json`): a real-sized budget on a device, for profiling.
    static let seed: String? = value(after: "-seed")
    #else
    static var tab: AppTab? { nil }
    nonisolated(unsafe) static var open: String? = nil
    nonisolated(unsafe) static var file: String? = nil
    #endif

    private static func value(after flag: String) -> String? {
        let arguments = ProcessInfo.processInfo.arguments
        guard let index = arguments.firstIndex(of: flag), arguments.indices.contains(index + 1) else { return nil }
        return arguments[index + 1]
    }
}
