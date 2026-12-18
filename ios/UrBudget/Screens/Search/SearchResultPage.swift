import SwiftUI

/// What a result pushes on the tab in use (Request 57): a register, a page or Learn. Its Back
/// brings the same search back (`SearchHost.returnFromResult`).
struct SearchResultPage: View {
    var item: SearchResultItem
    @Environment(BudgetStore.self) private var store

    var body: some View {
        switch item.target {
        case .register(let opening):
            TransactionsList(target: SearchResultPage.register(opening, args: item.args, budget: store.budget))
        case .page(let page, let anchor):
            Self.page(page).environment(\.searchAnchor, Self.anchor(page, anchor: anchor, args: item.args))
        case .learn:
            GuideLearnView(opening: SearchResultPage.learnOpening(item.target, args: item.args))
        default:
            EmptyView()
        }
    }

    @ViewBuilder static func page(_ page: SearchPage) -> some View {
        switch page {
        case .settings: SettingsView()
        case .widgets: WidgetSettingsView()
        case .schedules, .schedule: SchedulesView()
        case .loans, .loan: LoanPlannerView()
        case .payees: PayeesView()
        case .banks: BankConnectionsView()
        case .brokers, .holding, .currencies, .pending: InvestmentsHomeView()
        case .sync, .syncConflicts: AccountSyncView()
        case .library: LibraryView()
        case .assistantSettings: AssistantSettingsView()
        case .accounts: AccountsView()
        }
    }

    /// The register a destination opens. Ids, when the destination has them, are the whole
    /// membership: `[]` is an empty view, never the whole register.
    static func register(_ opening: RegisterOpening, args: SearchDestinationArgs, budget: JSON?) -> RegisterTarget {
        var target = RegisterTarget()
        let account = args.accountId ?? ""
        if !account.isEmpty, budget?.row("accounts", id: account) != nil { target.account = account }
        target.from = args.from ?? ""
        target.through = args.to ?? ""
        switch opening {
        case .account:
            break
        case .focus:
            target.focus = args.transactionId ?? ""
            target.focusLines = args.lineKeys
        case .query:
            target.scope = args.transactionIds
            target.transient = true
            seeAll(text: args.text ?? "", chips: args.filters, into: &target)
        case .needsCategory:
            target.category = NeedsCategory
        case .categoryActivity:
            target.category = args.categoryId ?? ""
            target.subcategory = args.subcategoryId ?? ""
        case .payee:
            target.search = args.payee ?? ""
        case .unapproved:
            target.status = "approval"
        case .flagged:
            target.flag = "__any"
        case .savedViewRepair:
            target.repair = args.savedViewId ?? ""
        case .splits, .inflow, .outflow, .transfers, .savedView:
            // Kinds and saved views come from the engine as ids (`transactionIds`) or the view's
            // own id; the register opens on all of them and the view list.
            break
        }
        if let ids = args.transactionIds, opening != .query { target.scope = ids; target.transient = true }
        return target
    }

    /// See all's words and chips as this register's own filters (Request 57; the engine resolves
    /// them on All accounts): the ones it has a control for become that control, the rest ride along
    /// for the matcher (`RegisterTarget.chips`). The words go to its search field as typed: the
    /// matcher reads `payee:`, quotes and amounts in them. With no ids, words or chips it is an empty
    /// view, never the whole register.
    static func seeAll(text: String, chips: [SearchChip], into target: inout RegisterTarget) {
        target.search = text
        for chip in chips {
            switch chip {
            case .dateRange(let from, let to):
                target.from = from
                target.through = to
            case .category(let id, let child, let plain) where target.category.isEmpty:
                target.category = id
                target.subcategory = plain ? SubcategoryChoice.plainKey : child ?? ""
            case .needsCategory where target.category.isEmpty: target.category = NeedsCategory
            case .unapproved where target.status.isEmpty: target.status = "approval"
            case .flagged where target.flag.isEmpty: target.flag = "__any"
            default: target.chips.append(chip)
            }
        }
        if target.scope == nil, text.trimmingCharacters(in: .whitespaces).isEmpty, chips.isEmpty { target.scope = [] }
    }

    static func learnOpening(_ target: SearchTarget, args: SearchDestinationArgs) -> GuideLearnOpening? {
        guard case .learn(let opening) = target else { return nil }
        switch opening {
        case .home: return nil
        case .startHere: return GuideLearnOpening(kind: "lesson", id: "minute")
        case .item: return args.learnKind.map { GuideLearnOpening(kind: $0, id: args.learnId ?? "") }
        case .milestones: return GuideLearnOpening(kind: "milestones", id: "")
        case .checkinReminder: return GuideLearnOpening(kind: "checkinReminder", id: "")
        }
    }
}

/// Where Learn opens from search: the item scrolled to and marked, never started. A preview
/// records no progress, reveals no quiz answer and starts no practice.
struct GuideLearnOpening: Hashable {
    var kind: String
    var id: String
}

private struct SearchAnchorKey: EnvironmentKey {
    static let defaultValue: String? = nil
}

extension SearchResultPage {
    /// The row a page opened from search scrolls to: a schedule's own (`schedule:<id>`) when the
    /// destination names one, otherwise the handler's section, or the destination's `anchor`.
    static func anchor(_ page: SearchPage, anchor: String?, args: SearchDestinationArgs) -> String? {
        if page == .schedule || page == .schedules, let id = args.scheduleId, !id.isEmpty { return "schedule:\(id)" }
        return anchor ?? args.anchor
    }
}

extension View {
    /// Scrolls to the row search opened this page on (`searchAnchor`), once, when `ready`: the
    /// row's `.id` is what `row` makes of the anchor (the anchor itself by default; nil: stay at the top).
    func scrollsToSearchAnchor(_ proxy: ScrollViewProxy, ready: Bool = true, row: @escaping (String) -> String? = { $0 }) -> some View {
        modifier(SearchAnchorScroll(proxy: proxy, ready: ready, row: row))
    }
}

private struct SearchAnchorScroll: ViewModifier {
    let proxy: ScrollViewProxy
    let ready: Bool
    let row: (String) -> String?
    @Environment(\.searchAnchor) private var anchor
    @State private var done = false

    func body(content: Content) -> some View {
        content.task(id: ready) {
            guard ready, !done, let anchor, let id = row(anchor) else { return }
            // The page lays out its rows first.
            await Task.yield()
            proxy.scrollTo(id, anchor: .center)
            done = true
        }
    }
}

extension EnvironmentValues {
    /// The section a page opened from search scrolls to (`SearchDestination.args.anchor`).
    var searchAnchor: String? {
        get { self[SearchAnchorKey.self] }
        set { self[SearchAnchorKey.self] = newValue }
    }
}

/// Puts the results of the window's search on this tab's stack: a result opened here is pushed,
/// and its Back brings the search back as it was left.
struct SearchResultsOnStack: ViewModifier {
    var tab: AppTab
    @Environment(\.searchHost) private var host

    func body(content: Content) -> some View {
        if let host {
            content.navigationDestination(item: Binding(
                get: { host.push?.tab == tab ? host.push : nil },
                set: { value in
                    guard value == nil, host.push?.tab == tab else { return }
                    host.push = nil
                    host.returnFromResult()
                })) { item in
                SearchResultPage(item: item)
            }
        } else {
            content
        }
    }
}

extension View {
    /// This tab's stack takes the results search pushes (`SearchResultsOnStack`).
    func searchResults(_ tab: AppTab) -> some View { modifier(SearchResultsOnStack(tab: tab)) }
}

/// A form or action search found: shown for review, never run. Adding a transaction opens the
/// editor; every other action names where it's done, and goes there only when asked.
struct SearchFormView: View {
    var form: SearchForm
    var args: SearchDestinationArgs
    @Environment(\.dismiss) private var dismiss
    @Environment(\.searchHost) private var host

    var body: some View {
        switch form {
        case .addTransaction, .addIncome, .transfer:
            TransactionEditor(request: TransactionEditorRequest(account: args.accountId ?? ""))
        default:
            NavigationStack {
                AppList {
                    Section {
                        Text("This opens where it's done. Nothing changes until you confirm there.")
                            .foregroundStyle(Color.secondary)
                    }
                    Section {
                        Button {
                            dismiss()
                            host?.goToPlace(of: form, args: args)
                        } label: {
                            Label(SearchFormView.placeTitle(form), systemImage: "arrow.forward.circle")
                        }
                    }
                }
                .groupedList()
                .navigationTitle(SearchRoutes.handlers.first { $0.target == .form(form) }?.title ?? "")
                .inlineTitle()
                .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Close") { dismiss() } } }
            }
        }
    }

    /// The page an action lives on.
    static func place(_ form: SearchForm) -> SearchTarget {
        switch form {
        case .addAccount, .closeReopen, .editAccount, .reconciledConfirm, .cardPayment, .payCard, .reconcile, .accountNote:
            return .tab(.accounts)
        case .importBankFile, .importYnab, .newBudget, .freshStart, .trash, .backups, .backupRetention:
            return .page(.library, anchor: nil)
        case .loanSetup, .loanEditPlan, .loanRecordPayment, .loanChangePayment, .loanScenario, .loanCompare:
            return .page(.loans, anchor: nil)
        case .flagNames, .exportReport, .exportYnabPlan, .exportYnab, .exportBudget, .language, .feedback:
            return .page(.settings, anchor: form.rawValue)
        case .exportRegister:
            return .tab(.transactions)
        case .practice:
            return .learn(.home)
        case .assistant:
            return .tab(.budget)
        case .addTransaction, .addIncome, .transfer:
            return .tab(.transactions)
        }
    }

    static func placeTitle(_ form: SearchForm) -> String {
        switch place(form) {
        case .tab(.accounts): return String(localized: "Open Accounts")
        case .tab(.transactions): return String(localized: "Open Transactions")
        case .page(.library, _): return String(localized: "Open the budget library")
        case .page(.loans, _): return String(localized: "Open Loans")
        case .page(.settings, _): return String(localized: "Open Settings & data")
        case .learn: return String(localized: "Open Learn")
        default: return String(localized: "Open")
        }
    }
}

extension SearchChip {
    /// The chip as the matcher's term, for one the register has no control of its own for.
    var registerTerm: RegisterTerm? {
        switch self {
        case .dateRange: nil
        case .account(let id): .account(value: "", id: id)
        case .category(let id, let child, let plain):
            .category(value: "", id: id, subcategory: plain ? RegisterTerm.Subcategory.none : child.map { .child($0) }, detail: nil)
        case .payeeIs(let payee): .payee(payee, exact: true)
        case .inflow: .kind("inflow", scope: nil)
        case .outflow: .kind("outflow", scope: nil)
        case .split: .kind("split", scope: nil)
        case .transfer: .kind("transfer", scope: nil)
        case .needsCategory: .categorization
        case .unapproved: .approval
        case .flagged: .flag("any")
        case .other: nil
        }
    }
}
