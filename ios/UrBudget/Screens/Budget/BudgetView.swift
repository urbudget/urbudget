import SwiftUI

/// Where a budget figure leads in the register: a category or an account, optionally for a month.
struct RegisterTarget: Hashable {
    var category = ""
    var account = ""
    var from = ""
    var through = ""
    /// Only these transactions, when a card of the assistant asks to see the ones it names.
    var only: [String] = []
    /// Words the register starts searching for: a report's payee.
    var search = ""
    /// A saved view the register starts on, opened from another register (SavedViews).
    var view: SavedViews.Opening?
    /// Which of `category`'s lines a report's drill was on (`SubcategoryChoice.key`): all, plain or one child's.
    var subcategory = ""
    /// Search's exact focus (Request 57): the receipt scrolled to and highlighted, with its lines
    /// expanded and these line keys (`{id}:{ordinal}`) marked. Inspection only: never a selection,
    /// an editor or an approval.
    var focus = ""
    var focusLines: [String] = []
    /// Search's temporary view: exactly these transactions (`[]` an empty view), separate from the
    /// assistant's `only`. Never restored, and never saved as a view.
    var scope: [String]?
    /// A view of search's: its words and ids aren't kept with the scene.
    var transient = false
    /// A status (`RegisterIndex.Filter.status`) or flag (`__any`) the register starts on.
    var status = ""
    var flag = ""
    /// Search's saved view to repair (Request 57): the register opens with its Repair alert; empty
    /// for the first one this build can repair (the Saved views to repair count).
    var repair: String?
    /// See all's chips this register has no control of its own for (an exact payee, a kind, an
    /// account, a second category): only the shared matcher reads them (Request 57). Never saved.
    var chips: [SearchChip] = []

    /// Exactly what a Needs-a-category count counts on `day` (the engine's set): the chip, dated
    /// through the day. Searching for it without a date still finds what's dated later.
    static func needsCategory(on day: String) -> RegisterTarget {
        RegisterTarget(category: NeedsCategory, through: day.isEmpty ? Dates.today : day)
    }
}

/// A request to move money: the category it starts from, and whether money goes to or comes from another.
struct MoveRequest: Hashable {
    var category: String
    var direction: String
    /// Where the money comes from and how much, when a widget's link says (Assign from Unassigned
    /// what a bill is short).
    var from: String?
    var amount: Int64?
}

enum BudgetSheet: Identifiable {
    case category(String, assign: Bool)
    case categoryPage(String, CategoryRoute)
    case move(MoveRequest)
    case unassigned
    case planning
    case newCategory(group: String?)
    case newGroup
    case renameGroup(String)
    case deleteGroup(String)
    case month
    /// Opened by the guide (the first month's Add an account), or not.
    case addAccount(guided: Bool)
    case moveToGroup(String)
    case quickAssign(group: String)
    case arrange(ArrangeStart)
    case checkin
    case reconcile(String)
    case importFile
    case practiceTasks
    /// What the budget can spend and what certificates lock (Liquidity.swift).
    case liquidity
    /// Add subcategory, from a category's menu or the row at the end of its subcategories (Request 35).
    case addSubcategory(String)

    var id: String {
        switch self {
        case .category(let id, let assign): return "category:\(id):\(assign)"
        case .categoryPage(let id, let route): return "categoryPage:\(id):\(route)"
        case .move(let request): return "move:\(request.category):\(request.direction)"
        case .unassigned: return "unassigned"
        case .planning: return "planning"
        case .newCategory(let group): return "new:\(group ?? "")"
        case .newGroup: return "newGroup"
        case .renameGroup(let group): return "rename:\(group)"
        case .deleteGroup(let group): return "delete:\(group)"
        case .month: return "month"
        case .addAccount(let guided): return "addAccount:\(guided)"
        case .moveToGroup(let id): return "moveToGroup:\(id)"
        case .quickAssign(let group): return "quickAssign:\(group)"
        case .arrange(let start): return "arrange:\(start.tab):\(start.focus ?? "")"
        case .checkin: return "checkin"
        case .reconcile(let account): return "reconcile:\(account)"
        case .importFile: return "importFile"
        case .practiceTasks: return "practiceTasks"
        case .liquidity: return "liquidity"
        case .addSubcategory(let id): return "addSubcategory:\(id)"
        }
    }
}

extension PageWarm {
    /// Budget for the budget's month, made while another tab is open: after an edit made there,
    /// Budget comes back on its new figures.
    static func budget(_ store: BudgetStore) -> Page? {
        guard let budget = store.budget, let summary = store.summary else { return nil }
        let month = store.month
        let counted = NeedsCategoryKeep.key(store)
        return Page(name: BudgetView.page, scope: month, version: store.pageVersion) {
            await loadBudgetModel(store, budget: budget, summary: summary, month: month, counted: counted)
        }
    }
}

/// A month's list worked out off the main thread, from the budget as it was when asked for. What
/// needs a category is the engine's set kept for that snapshot; where there's none yet, it's read
/// with this list and kept, so the next month opened has it.
@MainActor private func loadBudgetModel(_ store: BudgetStore, budget: JSON, summary: JSON, month: String,
                                        counted key: NeedsCategoryKeep.Key) async -> BudgetModel {
    // Read for the snapshot this list is of: one that has moved on since keeps its own.
    let known = key == NeedsCategoryKeep.key(store) ? await NeedsCategoryKeep.load(store) : NeedsCategoryKeep.counts(key)
    return await Task.detached(priority: .userInitiated) {
        buildBudgetModel(budget: budget, summary: summary, month: month, needsCategory: known)
    }.value
}

/// The budget, as YNAB's app lays it out on a phone: Unassigned as a solid banner, then each group a
/// band with its Assigned and Available totals, and each category a row with both, Available as a
/// solid pill. A tap on a category opens its details; on Assigned, the keypad; on the pill, Move money.
struct BudgetView: View {
    @Environment(BudgetStore.self) private var store
    @Environment(SyncCoordinator.self) private var sync
    @State private var filter = "all"
    @State private var showHidden = false
    // Hidden categories start folded, as on the desktop; folds are kept per budget.
    @State private var collapsed: Set<String> = [HiddenGroup]
    @State private var foldsLoaded = false
    /// Categories whose subcategory rows are closed on this device (Request 35): open by default.
    @State private var subFolds: Set<String> = []
    /// This month's spending by subcategory for the categories that show it, and the reads it's made of.
    @State private var subSpending = Loaded<SubcategorySpending>()
    /// What certificates lock and whether cash runs short meanwhile, while they back the budget.
    @State private var liquidity = Loaded<LiquidityModel>()
    /// A subcategory row's Rename….
    @State private var renamingSub: Subcategory?
    @State private var sheet: BudgetSheet?
    @State private var path: [RegisterTarget] = []
    /// The list for the budget's month. Another month's opens on its own figures, so the last
    /// month's never show under the new one's name; an edit's is worked out off the main thread
    /// and settles in.
    @State private var model = Loaded<BudgetModel>()
    @State private var launchEditor: TransactionEditorRequest?
    /// The Budget calendar, or a category's plan, over the page.
    @State private var planning: PlannerRequest?
    @State private var search = ""
    @State private var addShrink = AddButtonShrink()
    /// A phone's search field, opened from the Views menu.
    @State private var searching = false
    /// The assistant, opened from the overspent notice with its request ready.
    @State private var asking: AssistantRequest?
    @State private var span = WindowSpan()
    /// The category open beside the budget on a wide window, where a phone shows it as a sheet.
    @State private var docked: DockedCategory?
    /// How far the list was scrolled, for the list made in its place when a category opens or closes
    /// beside it under the iPad's floating tab bar (`madeBesideTopTabs`).
    @State private var listScroll = KeptScroll()
    /// Categories an assistant's card named ("Show in the budget"): marked until one is opened or
    /// the tab is left.
    @State private var marked: Set<String> = []
    /// What a row asks of this page (a tap on its Assigned, its pill, a group's chevron or menu).
    @State private var asks = BudgetRowAsks()
    /// Settings can hide what targets still need. Read here for every row, not by each row.
    @AppStorage("showNeeded") private var showNeeded = true
    @AppStorage("showTargetBars") private var showTargetBars = true
    /// The tip this budget is at today (Guide.swift), and what's kept about tips on this device.
    @State private var tip: GuideTip?
    @AppStorage(Guide.seenKey) private var guideSeen = ""
    @AppStorage(Guide.tipsKey) private var guideTips = "on"
    /// The lessons finished on this device: How budgeting works done changes the welcome tip.
    @AppStorage(Guide.lessonsKey) private var lessonsDone = ""
    /// A lesson opened from a tip, the first month or How it adds up. The minute lesson from the
    /// welcome tip ends with the tour.
    @State private var lesson: GuideLessonRequest?
    /// Your first month, while this new budget has one and it isn't hidden (GuideJourney.swift).
    @State private var journey: GuideJourney?
    /// The first month in numbers, once all of it is done: shown this once. Kept as the engine's
    /// phrase and written out as it's drawn, so its figures follow Hide amounts (AmountPrivacy).
    @State private var journeySummary: GuidePhrase?
    /// What the budget still lacks of its setup; nil until it's been read.
    @State private var setup: SetupStatus?
    /// The budget it was read of: another one's says nothing about this one.
    @State private var setupOf: String?
    @State private var journeyDone = false
    /// Counts the ticks recorded here ("That's all of them"), so the first month is read again.
    @State private var ticked = 0

    static let page = "budget"
    /// The first row of the list, which the tour starts scrolled to.
    private static let top = "guide.top"

    /// When Budget asks the engine for a tip again: the budget or its month changed, or the switch.
    private struct TipQuery: Equatable {
        var identity: String?
        var version: Int
        var month: String
        var asks: Bool
        var minuteDone: Bool
        /// The tips the page says already, once its figures are this snapshot's.
        var covered: [String]?
    }

    /// When Budget asks for the first month again: the budget or its month changed, or a tick.
    private struct JourneyQuery: Equatable {
        var identity: String?
        var version: Int
        var month: String
        var ticked: Int
    }

    /// The practice budget is open: its task bar shows in place of the tips and the first month.
    private var practice: Bool { GuidePractice.isPractice(store.budget) }

    /// A category beside the budget: the one asked for (which the pane is made for), and the one
    /// it's on now, as its arrows step through them.
    private struct DockedCategory {
        var opened: String
        var shown: String
        var assign = false
        var route: CategoryRoute?
        var count: Int
    }

    @Environment(\.fold) private var fold
    /// A new transaction opened from here on a fold: it takes the far side, where a category would.
    @State private var pane = EditorPane()

    /// How the budget shares the screen with an open category: by the window's width, or by the
    /// fold, whose far side is the category's (and waits for one while none is open).
    private var split: WideLayout.Split? { WideLayout.split(.budget, span: span, fold: fold) }
    private var wide: Bool { split != nil }
    @Environment(\.horizontalSizeClass) private var widthClass
    /// A phone held upright: its bar has room for the month and two buttons beside it.
    private var phone: Bool { widthClass == .compact }
    /// A category open beside the budget under the iPad's floating tab bar, which the budget's
    /// navigation is made for (`madeBesideTopTabs`).
    private var besideTopTabs: Bool {
        WideLayout.besideTopTabs(split: wide && split?.hinge != true && docked != nil, pad: UIDevice.current.userInterfaceIdiom == .pad)
    }

    /// Opens a category: beside the budget where there's room, else as a sheet. Everything else
    /// (Move money, Unassigned, the forms) is a sheet either way.
    private func show(_ request: BudgetSheet) {
        // The marks are for finding the rows: once a category is opened they've done that.
        switch request { case .category, .categoryPage: marked = []; default: break }
        guard wide else { sheet = request; return }
        switch request {
        case .category(let id, let assign):
            docked = DockedCategory(opened: id, shown: id, assign: assign, count: (docked?.count ?? 0) + 1)
            listScroll.row = id
        case .categoryPage(let id, let route):
            docked = DockedCategory(opened: id, shown: id, route: route, count: (docked?.count ?? 0) + 1)
            listScroll.row = id
        default:
            sheet = request
        }
    }

    var body: some View {
        let split = split
        let onFold = split?.hinge == true
        return ListDetail(split: onFold || docked != nil ? split : nil) {
            stack.environment(\.editorPane, onFold ? pane : nil)
        } detail: {
            FarSide(pane: pane) {
                if let docked {
                    CategorySheet(categoryId: docked.opened, assigning: docked.assign ? assigned(docked.opened) : nil,
                                  move: { sheet = .move(MoveRequest(category: $0, direction: $1)) },
                                  transactions: { target in self.docked = nil; path.append(target) },
                                  startRoute: docked.route,
                                  close: { self.docked = nil }, shows: { self.docked?.shown = $0; listScroll.row = $0 })
                        .id(docked.count)
                } else {
                    FoldSideHint()
                }
            }
        }
        .measuringSpan($span)
        .belowTopTabs(wide && !onFold && docked != nil)
        .guarding(pane, shown: onFold)
        // The window narrowed with a category beside the budget: it carries on as a sheet.
        .onChange(of: wide) { _, wide in
            if !wide, let open = docked {
                docked = nil
                sheet = .category(open.shown, assign: false)
            }
        }
        // Another month opens on its own figures, as another page would: kept for it, else worked
        // out on the spot (a few milliseconds for a month's categories), never sliding out of the
        // last month's.
        .loadPage(Self.page, scope: store.month, version: store.pageVersion, into: $model, instant: { Self.model(store) }) {
            guard let budget = store.budget, let summary = store.summary else { throw CancellationError() }
            return await loadBudgetModel(store, budget: budget, summary: summary, month: store.month, counted: NeedsCategoryKeep.key(store))
        }
        .sheet(item: $sheet) { sheetContent($0) }
        .sheet(item: $lesson) { request in
            GuideLesson(lesson: request.lesson, ending: request.ending, practice: request.practice, amount: { money($0, store.currency) }) {
                GuideTour.shared.ask()
            }
        }
        .task(id: TipQuery(identity: store.identity, version: store.version, month: store.month,
                           asks: Guide.asksForTip(month: store.month, currentMonth: Dates.currentMonth, tipsOn: Guide.tipsOn(guideTips)),
                           minuteDone: Guide.seen(lessonsDone).contains("minute"), covered: covered)) {
            await loadTip()
        }
        .task(id: JourneyQuery(identity: store.identity, version: store.version, month: store.month, ticked: ticked)) {
            await loadJourney()
        }
        .task(id: JourneyQuery(identity: store.identity, version: store.version, month: store.month, ticked: SetupMarks.shared.version)) {
            await loadSetup()
        }
        // The weekly check-in, asked for by its reminder or by Help.
        .onChange(of: AppActions.shared.checkin, initial: true) { _, request in
            guard request != nil else { return }
            AppActions.shared.checkin = nil
            openCheckin()
        }
        .onChange(of: AppActions.shared.plan, initial: true) { _, request in
            guard request != nil else { return }
            AppActions.shared.plan = nil
            planning = PlannerRequest()
        }
        .assistant($asking)
        .cover(item: $launchEditor) { TransactionEditor(request: $0) }
        .planner($planning)
        .onAppear(perform: loadFolds)
        .background { subcategoryReads }
        .background { if store.budget?.backsBudget == true { liquidityRead } }
        .modifier(SubcategoryRenameAlert(renaming: $renamingSub))
        // A widget's link: a category, Cover overspending or Assign for one, or Unassigned.
        .onChange(of: AppActions.shared.budgetRequest, initial: true) { _, request in takeWidgetRequest(request) }
        // One that came with another month showing waits there until this month's figures are in.
        .onChange(of: store.month) { _, _ in takeWidgetRequest(AppActions.shared.budgetRequest) }
        .onChange(of: collapsed) { _, folds in
            guard foldsLoaded, let key = store.budgetKey else { return }
            UserDefaults.standard.set(Array(folds), forKey: "folds.\(key)")
        }
        .onAppear {
            // Debug builds can open a sheet at launch (`-open unassigned`), for device screenshots.
            switch LaunchRoute.open {
            case "unassigned": sheet = .unassigned
            case "transaction": launchEditor = TransactionEditorRequest()
            case "planner": planning = PlannerRequest()
            // The plan of a category whose target adds up, or `-plan <name>`'s.
            case "plan":
                let ordinary = store.budget?.rows("categories").filter(TargetChanges.ordinary) ?? []
                let asked = UserDefaults.standard.string(forKey: "plan")
                if let first = ordinary.first(where: { $0.text("name") == asked }) ?? ordinary.first { planning = PlannerRequest(category: first.text("id")) }
            case "category":
                if let first = store.budget?.rows("categories").first { show(.category(first.text("id"), assign: false)) }
            // A category with a target that still needs money, and its pages.
            case "needs", "assign", "target", "categoryDetails":
                let totals = store.summary?.rows("categories") ?? []
                let ordinary = store.budget?.rows("categories").filter { $0.text("paymentAccountId").isEmpty && !$0.flag("hidden") } ?? []
                let short = ordinary.first { c in
                    CategoryStatus(summary: totals.first { $0.text("id") == c.text("id") }).needed > 0
                } ?? ordinary.first
                if let id = short?.text("id") {
                    switch LaunchRoute.open {
                    case "target": show(.categoryPage(id, .target))
                    case "categoryDetails": show(.categoryPage(id, .details))
                    default: show(.category(id, assign: LaunchRoute.open == "assign"))
                    }
                }
            case "move":
                if let first = store.budget?.rows("categories").first(where: { $0.text("paymentAccountId").isEmpty }) {
                    sheet = .move(MoveRequest(category: first.text("id"), direction: "to"))
                }
            case "newCategory": sheet = .newCategory(group: nil)
            case "arrange": sheet = .arrange(ArrangeStart())
            case "arrangeGroups": sheet = .arrange(ArrangeStart(tab: .groups))
            case "moveToGroup":
                if let first = store.budget?.rows("categories").first(where: { $0.text("paymentAccountId").isEmpty }) { sheet = .moveToGroup(first.text("id")) }
            case "month": sheet = .month
            case "planning": sheet = .planning
            // The guide: How budgeting works as a tip opens it, and the tour of this page.
            case "lesson": lesson = GuideLessonRequest(lesson: "minute", ending: .tour)
            case "tour": GuideTour.shared.ask()
            case "edit":
                if let last = store.budget?.rows("transactions").last { launchEditor = TransactionEditorRequest(transaction: last) }
            // The form on one of its pickers: the form consumes what's left of the route.
            case "payeePicker", "categoryPicker", "accountPicker":
                launchEditor = TransactionEditorRequest()
                return
            default: return
            }
            LaunchRoute.open = nil
        }
    }

    private var stack: some View {
        NavigationStack(path: $path) {
            content
                .navigationTitle(Dates.shortMonthLabel(store.month))
                .inlineTitle()
                .toolbar {
                    // A phone's bar is Android's: the views and the page's help on the start side,
                    // the month in the middle, the assistant and ⋯ on the end side, each its own
                    // button. Search UrBudget is off the bar (Request 70): More has its field.
                    ToolbarItem(placement: .leadingBar) { viewsMenu }
                    if phone {
                        BarGap(placement: .leadingBar)
                        ToolbarItem(placement: .leadingBar) { GuidePageHelpButton(page: "budget") }
                    }
                    ToolbarItem(placement: .principal) { monthSwitcher }
                    if !phone { ToolbarItem(placement: .trailingBar) { GuidePageHelpButton(page: "budget") } }
                    ToolbarItem(placement: .trailingBar) { AssistantBarButton(page: "budget") }
                    if phone { BarGap(placement: .trailingBar) }
                    ToolbarItem(placement: .trailingBar) { BudgetActionsMenu(checkin: openCheckin, calendar: { planning = PlannerRequest() }) }
                }
                .searchResults(.budget)
                .navigationDestination(for: RegisterTarget.self) { TransactionsList(target: $0) }
                .overlay(alignment: .bottomTrailing) { AddTransactionButton(shrink: addShrink, guide: .add) }
                .startPaneContent()
        }
        .madeBesideTopTabs(besideTopTabs)
    }

    private func takeWidgetRequest(_ request: AppActions.Link?) {
        guard let request else { return }
        // A widget's figures are this month's, and the app asks for this month as it hands the
        // link over. Until the store is on it the request stays where it is, to be taken when the
        // month lands: a sheet opened now would start from the month Budget was left on.
        guard store.month == Dates.currentMonth else { return }
        AppActions.shared.budgetRequest = nil
        let known = { (id: String) in store.budget?.row("categories", id: id) != nil }
        switch request.route {
        case .category(let id) where known(id):
            show(.category(id, assign: false))
        case .cover(let id, _) where known(id):
            sheet = .move(MoveRequest(category: id, direction: "from"))
        case .assign(let id, let amount) where known(id):
            sheet = .move(MoveRequest(category: id, direction: "from", from: Unassigned, amount: amount > 0 ? amount : nil))
        case .unassigned:
            sheet = .unassigned
        default:
            break
        }
    }

    private func loadFolds() {
        guard !foldsLoaded else { return }
        foldsLoaded = true
        guard let key = store.budgetKey else { return }
        if let saved = UserDefaults.standard.stringArray(forKey: "folds.\(key)") { collapsed = Set(saved) }
        subFolds = SubcategoryFolds.closed(key)
    }

    /// The month's spending by subcategory (Request 35), read beside the list: one read for the
    /// month and revision, whichever categories are open, and none while no category shown has any
    /// (hidden ones count only while Hidden shows, and those of a folded group don't).
    private var subcategoryReads: some View {
        let index = store.subcategories
        let unseen: Set<String> = index.list.isEmpty ? []
            : SubcategoryRows.unseen(store.budget?.rows("categories") ?? [], showHidden: showHidden, folded: collapsed)
        let wanted = SubcategoryRows.wanted(index, skip: unseen.contains)
        let month = store.month
        let version = SubcategoryReadVersion(owner: store.pageOwner, version: store.pageVersion, wanted: wanted)
        return Color.clear
            .loadPage("budget.subcategories", scope: month, version: version, into: $subSpending) {
                guard wanted else { return SubcategorySpending() }
                do {
                    let json = try await store.query("subcategoryActivity", ["month": .string(month)])
                    return SubcategorySpending(byCategory: ReportMath.activitySpending(json))
                } catch {
                    // A read that fails shows no rows, never guessed ones.
                    if error is CancellationError || Task.isCancelled { throw CancellationError() }
                    return SubcategorySpending(byCategory: [:])
                }
            }
            .onChange(of: subFolds) { _, closed in
                guard foldsLoaded else { return }
                SubcategoryFolds.save(closed, store.budgetKey)
            }
            .accessibilityHidden(true)
    }

    /// What certificates lock, for the row under Unassigned and what needs the person.
    private var liquidityRead: some View {
        Color.clear
            .loadPage("budget.liquidity", version: DayVersion(store.version), into: $liquidity) { try await LiquidityModel.load(store) }
            .accessibilityHidden(true)
    }

    /// What the budget asks of the person, from the page's own figures.
    private func needs(_ model: BudgetModel) -> [BudgetNeed] {
        BudgetNeed.list(model, showHidden: showHidden, cash: store.budget?.backsBudget == true ? liquidity.value?.warning : nil)
    }

    /// The tips the page says already, in its rows of what needs the person or its line about later
    /// months; nil until its figures are the budget's as it stands, so no tip shows for a moment
    /// ahead of the row that says the same.
    private var covered: [String]? {
        guard model.current, let shown = model.value else { return nil }
        return BudgetNeed.covers(needs(shown), later: shown.laterNote(store.currency) != nil)
    }

    /// Asks the engine which tip this budget is at today, if any; none on another month, with the
    /// switch off, or in practice (its tasks have the top of the page). A tip the page says already
    /// is passed over without being marked seen.
    private func loadTip() async {
        let month = store.month
        guard store.budget != nil, !practice, Guide.asksForTip(month: month, currentMonth: Dates.currentMonth, tipsOn: Guide.tipsOn(guideTips)) else {
            tip = nil
            return
        }
        guard let covered else { return }
        let params = Guide.tipParams(month: month, today: Dates.today, seen: Guide.tipSeen(Guide.seen(guideSeen), lessons: Guide.seen(lessonsDone)) + covered)
        let reply = try? await store.query("guideTip", params)
        guard !Task.isCancelled, month == store.month else { return }
        let next = reply.flatMap(Guide.tip)
        if next != tip { withAnimation(.snappy) { tip = next } }
    }

    /// A tip's button or close: marks it seen, puts it away, and does what the button says.
    private func act(_ action: GuideTip.Action?, on shown: GuideTip) {
        guideSeen = Guide.marking(shown.id, seen: guideSeen)
        withAnimation(.snappy) { tip = nil }
        guard let action else { return }
        if action.kind == "guide" {
            let path = Guide.sitePath(shown.path)
            Task {
                do { _ = try await store.service("account_open", ["next": .string(path)]) } catch { store.error = error.localizedDescription }
            }
        } else {
            perform(action.kind, category: shown.categoryId, account: shown.accountId, lesson: shown.lesson)
        }
    }

    /// What a guide's button does (a tip's, the first month's, How it adds up's), as this app's own
    /// flow for it (guide.rs `TipAction`).
    private func perform(_ kind: String, category: String? = nil, account: String? = nil, lesson about: String? = nil, milestone: Bool = false) {
        switch kind {
        case "lesson": lesson = GuideLessonRequest(lesson: "minute", ending: .tour)
        case "learn": lesson = GuideLessonRequest(lesson: about ?? "minute", practice: !milestone)
        case "tour": GuideTour.shared.ask()
        case "cover":
            if let category { sheet = .move(MoveRequest(category: category, direction: "from")) }
        case "assign": sheet = .unassigned
        case "fund":
            if let category { show(.category(category, assign: true)) } else { sheet = .unassigned }
        case "target":
            if let category { show(.categoryPage(category, .target)) }
        case "categorize": path.append(.needsCategory(on: Dates.today))
        case "reconcile":
            if let account { sheet = .reconcile(account) }
        // The first month's adds: the form's tour starts by itself the first time.
        case "add": launchEditor = TransactionEditorRequest(guided: true)
        case "import": sheet = .importFile
        case "addAccount": sheet = .addAccount(guided: true)
        default: break
        }
    }

    /// Asks the engine for this budget's first month, keeping every milestone done that ever was;
    /// none on another month, on a sample or in practice, or once hidden. With all five done, the summary shows
    /// this once and the card is hidden from then on.
    private func loadJourney() async {
        // A sample is for looking around, not a first month (its banner has the way out of it).
        guard let key = store.budgetKey, let budget = store.budget, !practice, !StarterBudget.isSample(budget), store.month == Dates.currentMonth else {
            if journey != nil { journey = nil }
            return
        }
        let defaults = UserDefaults.standard
        guard defaults.string(forKey: Guide.journeyHiddenKey(key)) != "on" || journeySummary != nil else {
            journey = nil
            return
        }
        // A move between categories made anywhere bends the plan: the engine reads that from the
        // budget's moves itself, besides the "moved" tick the Move money sheet sends.
        let ticks = Guide.seen(defaults.string(forKey: Guide.ticksKey(key)))
        let params = Guide.journeyParams(today: Dates.today, ticks: ticks, kept: defaults.string(forKey: Guide.milestonesKey(key)))
        let reply = try? await store.query("guideJourney", params)
        guard !Task.isCancelled, key == store.budgetKey else { return }
        guard let reply, let found = GuideJourney(reply) else {
            if journey != nil { withAnimation(.snappy) { journey = nil } }
            return
        }
        let (kept, stored) = Guide.sticky(found, done: defaults.string(forKey: Guide.milestonesKey(key)))
        defaults.set(stored, forKey: Guide.milestonesKey(key))
        if kept.milestones.allSatisfy(\.done), !journeyDone {
            journeyDone = true
            defaults.set("on", forKey: Guide.journeyHiddenKey(key))
            withAnimation(.snappy) { journeySummary = kept.summary ?? GuidePhrase(text: "") }
        }
        if kept != journey { withAnimation(.snappy) { journey = kept } }
    }

    /// Asks the engine what this budget still lacks of its setup. One this device has no mark for is
    /// taken in while it isn't in use yet: made from a template or empty, come from another device,
    /// or a start that was left. The figures are this month's, so on another month it waits.
    private func loadSetup() async {
        guard let key = store.budgetKey, !practice, store.month == Dates.currentMonth, let summary = store.summary else { return }
        let mark = SetupMarks.shared.mark(key)
        let reply = try? await store.query("setupStatus", SetupStatus.params(unassigned: summary.long("readyToAssign"), mark: mark))
        guard !Task.isCancelled, key == store.budgetKey else { return }
        let status = reply.map(SetupStatus.init) ?? SetupStatus(left: [], offered: false)
        if mark == nil, status.takeIn { SetupMarks.shared.set(key, SetupMark()) }
        if status != setup || key != setupOf {
            withAnimation(.snappy) {
                setup = status
                setupOf = key
            }
        }
    }

    /// The setup card's close: hidden for good while there are steps left; the finished line, said once.
    private func hideSetup() {
        withAnimation(.snappy) {
            SetupMarks.shared.update(store.budgetKey) { if $0.ready { $0.ready = false } else { $0.card = false } }
        }
    }

    /// The finished line's button: the first thing to do for the way chosen on the last step.
    private func keepUp(_ route: SetupRoute) {
        hideSetup()
        switch route {
        case .type: launchEditor = TransactionEditorRequest()
        case .file: sheet = .importFile
        case .bank: AppActions.shared.destination = AppActions.Destination(page: "bankConnections")
        }
    }

    /// A milestone's button: its tick, or its flow.
    private func act(_ action: GuideTip.Action, on milestone: GuideMilestone) {
        if action.kind == "tick" {
            if let key = store.budgetKey { Guide.mark(milestone.id, in: Guide.ticksKey(key)) }
            ticked += 1
        } else {
            perform(action.kind, lesson: milestone.lesson, milestone: true)
        }
    }

    private func hideJourney() {
        if let key = store.budgetKey { UserDefaults.standard.set("on", forKey: Guide.journeyHiddenKey(key)) }
        withAnimation(.snappy) {
            journey = nil
            journeySummary = nil
        }
    }

    /// The weekly check-in, once whatever was over the page (Help, a sheet) has gone.
    private func openCheckin() {
        sheet = nil
        lesson = nil
        Task {
            try? await Task.sleep(for: .milliseconds(450))
            sheet = .checkin
        }
    }

    /// Gets the page ready for the tour, then starts it once the list has settled: every category
    /// in view, the list at its top, nothing open over it.
    private func startTour(_ proxy: ScrollViewProxy) {
        sheet = nil
        lesson = nil
        path = []
        marked = []
        if filter != "all" || !search.isEmpty {
            filter = "all"
            search = ""
        }
        withAnimation { proxy.scrollTo(Self.top, anchor: .top) }
        Task {
            try? await Task.sleep(for: .milliseconds(450))
            withAnimation(.easeInOut(duration: 0.2)) { GuideTour.shared.begin() }
        }
    }

    /// The month's list as the budget stands, worked out here and now: quick enough for a month's
    /// categories, so a new month opens on its own figures. What needs a category isn't the
    /// month's: it's the engine's set kept for the snapshot (`NeedsCategoryKeep`). Before it has
    /// been read for this snapshot, the list is the load's, which reads it.
    private static func model(_ store: BudgetStore) -> BudgetModel? {
        guard let budget = store.budget, let summary = store.summary,
              let known = NeedsCategoryKeep.counts(NeedsCategoryKeep.key(store)) else { return nil }
        return buildBudgetModel(budget: budget, summary: summary, month: store.month, needsCategory: known)
    }

    @ViewBuilder private var content: some View {
        if let error = store.calculationError {
            EmptyState(title: String(localized: "Budget calculation unavailable"),
                       detail: String(localized: "\(error) Your saved data remains available to export in Settings & data."), symbol: "exclamationmark.triangle")
        } else if let shown = model.value {
            list(shown)
                .pageProgress(model)
        } else {
            Color.clear.pageProgress(model)
        }
    }

    private func visibleGroups(_ model: BudgetModel) -> [(group: GroupModel, rows: [CategoryRowModel])] {
        let query = search.trimmingCharacters(in: .whitespaces)
        return model.groups.filter { showHidden || $0.name != HiddenGroup || !query.isEmpty }
            .map { group in
                (group, group.rows.filter { $0.inView(filter) && (query.isEmpty || $0.name.localizedCaseInsensitiveContains(query)
                                                                  || group.name.localizedCaseInsensitiveContains(query)) })
            }
            .filter { !$0.rows.isEmpty || filter == "all" && query.isEmpty && $0.group.name != HiddenGroup }
    }

    private func counts(_ model: BudgetModel) -> [String: Int] {
        let rows = model.groups.filter { showHidden || $0.name != HiddenGroup }.flatMap(\.rows)
        var counts: [String: Int] = [:]
        for view in budgetViews { counts[view.id] = rows.count { $0.inView(view.id) } }
        return counts
    }

    private func list(_ model: BudgetModel) -> some View {
        let currency = store.currency
        let visible = visibleGroups(model)
        let needs = needs(model)
        let later = model.laterNote(currency)
        let covered = BudgetNeed.covers(needs, later: later != nil)
        // Columns as wide as the widest figure: with tabular digits only the longest strings matter.
        // A row's Assigned has its "moved" marker beside it, and its Available is in a pill.
        let assignedWidth = max(68, figureWidth(model.widestAssigned, size: 14, bold: false) + 12, figureWidth(model.widestAssignedTotal, size: 14, bold: true) + 2)
        let availableWidth = max(80, figureWidth(model.widestAvailable, size: 14, bold: true) + 44, figureWidth(model.widestAvailableTotal, size: 14, bold: true) + 2)
        let current = Dates.currentMonth
        let sample = store.budget.map(StarterBudget.isSample) ?? false
        let practice = practice
        // The tour points at the first category in view, its Assigned and its Available: the first
        // spending category, a card's payment category only when there's nothing else.
        let shownRows = visible.filter { !collapsed.contains($0.group.name) }.flatMap(\.rows)
        let firstRow = (shownRows.first { !$0.payment } ?? shownRows.first)?.id
        // Subcategories show as rows under their open category (Request 35).
        let subs = SubcategoryShown(index: store.subcategories, closed: subFolds, spending: subSpending.value, currency: currency, month: store.month)
        // Nothing is ever selected the list's way: the binding only lets the list tell which
        // category a tap or a hold is on (`openCategory`, `categoryMenu`).
        return ScrollViewReader { proxy in AppList(selection: .constant([])) {
            Section {
                if sample { SampleBanner().id(Self.top) }
                if practice { GuidePracticeBar { sheet = .practiceTasks }.id(Self.top) }
                if sync.shared.open(store.identity)?.canWrite == false { ViewOnlyChip() }
                // With the figures it's about, not ahead of them.
                if store.month != current {
                    Button { store.selectMonth(current) } label: {
                        Label("Back to \(Dates.shortMonthLabel(current))", systemImage: "calendar")
                            .font(.subheadline.weight(.semibold))
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.bordered)
                    .buttonBorderShape(.capsule)
                }
                UnassignedBanner(amount: model.readyToAssign, currency: currency, empty: store.budget?.rows("accounts").isEmpty == true, later: later) { sheet = .unassigned }
                    .guideTarget(.unassigned)
                    .id(sample || practice ? "unassigned" : Self.top)
                // In the Overspent view its rows are the page itself.
                let rows = filter == "all" ? needs : needs.filter { $0.id != "overspent" }
                if !rows.isEmpty {
                    NeedsYouCard(needs: rows, currency: currency, open: open) {
                        // The assistant opens with the request in its field, for the person to send.
                        asking = AssistantRequest(page: "budget", text: AssistantStart.cover)
                    }
                    .transition(.opacity)
                }
                if store.budget?.backsBudget == true { LiquidityRow(locked: liquidity.value?.locked) { sheet = .liquidity } }
                // One guide card at a time, on today's month only: what's left of setting up, else
                // a tip that's due, else the first month, else the note to add an account (the
                // first month says that too). They wait for what's left of setting up to be read,
                // so none shows for a moment ahead of it.
                let today = store.month == current
                let noAccounts = store.budget?.rows("accounts").isEmpty == true
                let setup = setupOf == store.budgetKey ? self.setup : nil
                let setupCard = today ? setup?.card(SetupMarks.shared.mark(store.budgetKey)) : nil
                let card = Guide.budgetCard(practice: practice, setup: setupCard != nil, tip: tip.map { !covered.contains($0.id) } == true && today && setup != nil,
                                            firstMonth: (journeySummary != nil || journey != nil) && today && setup != nil,
                                            noAccounts: noAccounts && (!today || setup != nil))
                if card == .setup, let setupCard {
                    SetupCard(card: setupCard, noAccounts: noAccounts, proceed: { SetupSession.shared.request = SetupSession.Request(step: $0) },
                              addAccount: { sheet = .addAccount(guided: false) }, keepUp: keepUp, hide: hideSetup)
                        .transition(.opacity)
                } else if card == .tip, let tip {
                    GuideTipCard(tip: tip, text: Guide.phrase(tip.text, amounts: tip.amounts, months: tip.months, shown: store.month,
                                                              money: { money($0, currency) }, monthName: Dates.monthName),
                                 act: { act($0, on: tip) }, hide: { act(nil, on: tip) })
                        .transition(.opacity.combined(with: .move(edge: .top)))
                } else if card == .firstMonth, let journeySummary {
                    GuideJourneySummary(summary: journeySummary.text.isEmpty ? nil
                                            : Guide.phrase(journeySummary.text, amounts: journeySummary.amounts, months: journeySummary.months,
                                                           money: { money($0, currency) }, monthName: Dates.monthName),
                                        hide: hideJourney)
                        .transition(.opacity)
                } else if card == .firstMonth, let journey {
                    GuideJourneyCard(journey: journey, act: { act($1, on: $0) },
                                     checkin: Guide.offersCheckin(journey) ? openCheckin : nil, hide: hideJourney)
                        .transition(.opacity)
                } else if card == .account {
                    Notice(text: String(localized: "Add the account your money is in. Its balance becomes money to assign."), tone: "info",
                           icon: "building.columns.fill", action: String(localized: "Add account")) { sheet = .addAccount(guided: false) }
                }
                if filter != "all" {
                    HStack {
                        showingText(budgetViews.first { $0.id == filter }?.label ?? "")
                        Spacer()
                        Button("Show all") { withAnimation(.snappy) { filter = "all" } }.buttonStyle(.borderless)
                    }
                    .font(.subheadline)
                }
                if let note = model.monthNote, filter == "all" {
                    Button { sheet = .planning } label: {
                        Label { Text(note).lineLimit(4).foregroundStyle(Color.secondary) } icon: { Image(systemName: "note.text").foregroundStyle(Color.secondary) }
                            .font(.subheadline)
                    }
                }
            }
            .listRowSeparator(.hidden)
            .listRowInsets(EdgeInsets(top: 5, leading: 16, bottom: 5, trailing: 16))
            // What stands above the categories is on the page, as on Android; only they are white.
            .listRowBackground(Color.groupedBackground)

            if model.uncategorized < 0 && (filter == "all" || filter == "overspent") {
                Section {
                    // Card debt only when cards spent all of it beyond their cash; with any cash in it,
                    // it's overspending, as a category's (desktop uncategorizedStatus). It opens the
                    // month's spending it adds up.
                    UncategorizedLine(activity: model.uncategorized,
                                      credit: model.uncategorizedCredit > 0 && model.uncategorizedCredit >= -model.uncategorized, currency: currency,
                                      assignedWidth: assignedWidth, availableWidth: availableWidth) {
                        let (from, through) = Dates.monthBounds(store.month)
                        path.append(RegisterTarget(category: NeedsCategory, from: from, through: through))
                    }
                }
                .plainRow()
            }
            if visible.isEmpty {
                Section {
                    if filter == "all" {
                        EmptyState(title: String(localized: "Start your plan"),
                                   detail: String(localized: "Create categories for bills, everyday spending, and the things you’re saving for."),
                                   action: String(localized: "Add category")) { sheet = .newCategory(group: nil) }
                    } else {
                        EmptyState(title: String(localized: "Nothing to show"), detail: String(localized: "No categories match this view this month."),
                                   action: String(localized: "Show all")) { withAnimation(.snappy) { filter = "all" } }
                    }
                }
                .listRowSeparator(.hidden)
                .plainRow()
                .listRowBackground(Color.groupedBackground)
            }
            ForEach(visible, id: \.group.name) { group, rows in
                let open = !collapsed.contains(group.name)
                Section {
                    if open {
                        ForEach(subs.items(rows)) { item in self.item(item, assignedWidth, availableWidth, firstRow: firstRow) }
                        if rows.isEmpty && group.name != HiddenGroup {
                            Button { sheet = .newCategory(group: group.name) } label: { Label("Add a category", systemImage: "plus") }.plainRow()
                                .selectionDisabled()
                        }
                    }
                } header: {
                    GroupHeader(name: group.name, open: open, rows: rows, assigned: group.assigned, available: group.available, currency: currency,
                                assignedWidth: assignedWidth, availableWidth: availableWidth, actions: group.name != HiddenGroup, asks: asks)
                }
                .heldStill(self.model.held)
            }
            // Room for the last row to scroll clear of the add button.
            if filter == "all" && search.isEmpty {
                Section {
                    HStack(spacing: 12) {
                        Button { sheet = .newCategory(group: nil) } label: {
                            Label(String(localized: "budget.addCategory", defaultValue: "Category", comment: "Button that adds a category."),
                                  systemImage: "plus").frame(maxWidth: .infinity)
                        }
                        Button { sheet = .newGroup } label: {
                            Label("Category group", systemImage: "folder.badge.plus").frame(maxWidth: .infinity)
                        }
                    }
                    .buttonStyle(.bordered)
                    .font(.subheadline.weight(.semibold))
                    .padding(.vertical, 8)
                }
                .listRowSeparator(.hidden)
                .plainRow(vertical: 4)
                .listRowBackground(Color.groupedBackground)
            }
            Color.clear.frame(height: AddTransactionButton.listClearance).listRowSeparator(.hidden).listRowBackground(Color.clear)
        }
        // "Show in the budget" on an assistant's card: its categories are marked, with whatever
        // hid them out of the way (a view, a search, a folded group, Hidden), and the first of
        // them comes into view. Each request is taken once.
        .onChange(of: AppActions.shared.marking, initial: true) { _, marking in
            guard let marking else { return }
            AppActions.shared.marking = nil
            mark(marking.categories, in: model, proxy: proxy)
        }
        .onDisappear { marked = [] }
        // Made anew as a category opens or closes beside it, the list starts at the top: if it had
        // been scrolled, the category comes back into view (`KeptScroll`).
        .onAppear {
            if let row = listScroll.start(beside: besideTopTabs) { proxy.scrollTo(row, anchor: .center) }
        }
        .onChange(of: asks.count) { _, _ in
            if let ask = asks.last { answer(ask, model) }
        }
        // The tour, asked for here or from elsewhere (a tip, the lesson, Help): this page gets
        // ready for it and starts it.
        .onChange(of: GuideTour.shared.request, initial: true) { _, request in
            if request != nil, GuideTour.shared.page == "budget" { startTour(proxy) }
        }
        .listStyle(.plain)
        .contextMenu(forSelectionType: String.self) { categoryMenu($0, model) } primaryAction: { openCategory($0, model) }
        .pageGround()
        .shrinksAddButton(addShrink)
        .notingScroll(listScroll, beside: besideTopTabs)
        // A phone's bar keeps its room for the month's arrows: finding a category is in the Views menu.
        .modifier(MenuSearch(text: $search, searching: $searching, inMenu: phone, prompt: "Find a category"))
        .refreshable {
            store.foreground(force: true)
            await sync.syncAutomatically()
        }
        }
    }

    /// A category's row, as close to its neighbours as Android's. The category open beside the
    /// budget is marked in it, as are those an assistant's card showed.
    private func line(_ row: CategoryRowModel, _ assignedWidth: CGFloat, _ availableWidth: CGFloat, guide: Bool = false,
                      subs: SubcategoryFold? = nil) -> some View {
        CategoryLine(row: row, assignedWidth: assignedWidth, availableWidth: availableWidth, guide: guide, showNeeded: showNeeded, showTargetBars: showTargetBars,
                     marked: wide && docked?.shown == row.id || marked.contains(row.id), subs: subs, asks: asks)
    }

    /// A row of a group: a category, or one of the subcategory rows under it. One view either way.
    @ViewBuilder private func item(_ item: BudgetItem, _ assignedWidth: CGFloat, _ availableWidth: CGFloat, firstRow: String?) -> some View {
        switch item {
        case .category(let row, let subs):
            line(row, assignedWidth, availableWidth, guide: row.id == firstRow, subs: subs)
        case .sub(let sub, let figure, let spoken):
            SubcategoryLine(line: sub, figure: figure, spoken: spoken, availableWidth: availableWidth)
        }
    }

    /// What a row asked for (`BudgetRowAsks`), answered with the page as it is now.
    private func answer(_ ask: BudgetRowAsks.Ask, _ model: BudgetModel) {
        switch ask {
        case .open(let id):
            show(.category(id, assign: false))
        case .assign(let id):
            show(.category(id, assign: true))
        case .move(let id):
            guard let row = categoryRow([id], model) else { return }
            sheet = .move(MoveRequest(category: id, direction: row.available < 0 ? "from" : "to"))
        case .fold(let group):
            withAnimation { if collapsed.contains(group) { collapsed.remove(group) } else { collapsed.insert(group) } }
        case .subcategories(let id):
            withAnimation(.snappy) { subFolds = SubcategoryFolds.toggled(subFolds, id) }
        case .group(let name, let action):
            if let group = model.groups.first(where: { $0.name == name }) { groupAction(action, group) }
        }
    }

    /// The category listed in the budget, by its id.
    private func categoryRow(_ ids: Set<String>, _ model: BudgetModel) -> CategoryRowModel? {
        guard ids.count == 1, let id = ids.first else { return nil }
        return model.groups.lazy.flatMap(\.rows).first { $0.id == id }
    }

    /// A tap on a category opens it.
    private func openCategory(_ ids: Set<String>, _ model: BudgetModel) {
        if let row = categoryRow(ids, model) { show(.category(row.id, assign: false)) }
        else if ids.count == 1, let sub = ids.first.flatMap(SubcategoryLineModel.parse) { openSubcategoryRow(sub.categoryId, sub.kind) }
    }

    /// A subcategory row's tap: its transactions this month (No subcategory: the category's own
    /// lines), as the category sheet opens them; Add subcategory's sheet.
    private func openSubcategoryRow(_ categoryId: String, _ kind: SubcategoryLineModel.Kind) {
        let choice: SubcategoryChoice
        switch kind {
        case .add:
            sheet = .addSubcategory(categoryId)
            return
        case .plain: choice = .plain
        case .child(let id): choice = .child(id)
        }
        let (from, through) = Dates.monthBounds(store.month)
        docked = nil
        path.append(RegisterTarget(category: categoryId, from: from, through: through, subcategory: choice.key))
    }

    /// A subcategory row held down: the Subcategories settings' own Rename… and Archive (Restore
    /// for an archived one). No subcategory and Add subcategory have none.
    @ViewBuilder private func subcategoryMenu(_ kind: SubcategoryLineModel.Kind) -> some View {
        // Settings' own actions, named as its buttons are: "Rename Produce", as on Android.
        if case .child(let id) = kind, let s = store.subcategories.get(id) {
            let name = store.subcategories.displayName(s)
            if s.archived {
                Button { SubcategoryActions.run(store, SubcategoryActions.archive(s, false), SubcategoryActions.archived(s, false)) } label: {
                    Label("Restore \(name)", systemImage: "arrow.uturn.backward")
                }
            } else {
                Button { renamingSub = s } label: { Label("Rename \(name)", systemImage: "pencil") }
                Button { SubcategoryActions.run(store, SubcategoryActions.archive(s, true), SubcategoryActions.archived(s, true)) } label: {
                    Label("Archive \(name)", systemImage: "archivebox")
                }
            }
        }
    }

    /// What can be done to a category held down, made only once it's held: a menu on every row
    /// was laid out with each row as it scrolled in.
    @ViewBuilder private func categoryMenu(_ ids: Set<String>, _ model: BudgetModel) -> some View {
        if ids.count == 1, let sub = ids.first.flatMap(SubcategoryLineModel.parse) {
            subcategoryMenu(sub.kind)
        } else if let row = categoryRow(ids, model) {
            Button { show(.category(row.id, assign: false)) } label: { Label("Details", systemImage: "info.circle") }
            Button { show(.category(row.id, assign: true)) } label: { Label("Assign", systemImage: "plus.forwardslash.minus") }
            Button { sheet = .move(MoveRequest(category: row.id, direction: row.available < 0 ? "from" : "to")) } label: {
                Label("Move money", systemImage: "arrow.left.arrow.right")
            }
            Button { show(.categoryPage(row.id, .target)) } label: { Label("Target…", systemImage: "target") }
            // Its month's Snooze, or End snooze: the category sheet's own.
            if let total = store.summary?.rows("categories").first(where: { $0.text("id") == row.id }), let on = Snooze.isOn(total),
               let category = store.budget?.row("categories", id: row.id) {
                Button { Snooze.toggle(store, category: category, row: total) } label: { Label(Snooze.label(total), systemImage: Snooze.symbol(on: on)) }
            }
            if !row.payment {
                Button { show(.categoryPage(row.id, .details)) } label: { Label("Name, group & note…", systemImage: "pencil") }
                Button { sheet = .moveToGroup(row.id) } label: { Label("Move to group…", systemImage: "folder") }
                if store.supportsPlans && store.subcategories.canHaveChildren(row.id) {
                    Button { sheet = .addSubcategory(row.id) } label: { Label("Add subcategory…", systemImage: "list.bullet.indent") }
                }
                Button { setHidden(row, !row.hidden) } label: {
                    Label(row.hidden ? "Show category" : "Hide category", systemImage: row.hidden ? "eye" : "eye.slash")
                }
            }
            // Putting the budget in order from where a category is held (Request 71): Arrange on
            // this category, the groups on its own. A card payment moves there too; a hidden
            // category isn't arranged, it keeps its place.
            if !row.hidden {
                Section {
                    Button { sheet = .arrange(ArrangeStart(tab: .categories, focus: "category:\(row.id)")) } label: {
                        Label("Arrange categories", systemImage: "arrow.up.arrow.down")
                    }
                    Button { sheet = .arrange(ArrangeStart(tab: .groups, focus: "group:\(row.group)")) } label: {
                        Label("Reorder groups", systemImage: "rectangle.stack")
                    }
                }
            }
            if !row.payment {
                Divider()
                Button(role: .destructive) { show(.categoryPage(row.id, .delete)) } label: { Label("Delete category…", systemImage: "trash") }
            }
        }
    }

    /// Marks the categories and brings the first of them, in the budget's order, into view.
    private func mark(_ wanted: Set<String>, in model: BudgetModel, proxy: ScrollViewProxy) {
        let groups = model.groups.filter { group in group.rows.contains { wanted.contains($0.id) } }
        guard let first = groups.lazy.flatMap(\.rows).first(where: { wanted.contains($0.id) }) else { return }
        filter = "all"
        search = ""
        if groups.contains(where: { $0.name == HiddenGroup }) { showHidden = true }
        collapsed.subtract(groups.map(\.name))
        marked = wanted
        // A moment for the list to have the rows the view, a fold or Hidden may just have kept from it.
        Task {
            try? await Task.sleep(for: .milliseconds(150))
            withAnimation { proxy.scrollTo(first.id, anchor: .center) }
        }
    }

    /// Where a row of what needs the person leads.
    private func open(_ need: BudgetNeed) {
        switch need.kind {
        case .overspent: withAnimation(.snappy) { filter = "overspent" }
        case .categorize(_, _, let day): path.append(.needsCategory(on: day))
        case .short(let month, _): store.selectMonth(month)
        case .cash: sheet = .liquidity
        }
    }

    /// "Showing Overspent", the view's name in bold.
    private func showingText(_ view: String) -> Text {
        Text("Showing \(Text(view).bold().foregroundStyle(Color.primary))").foregroundStyle(Color.secondary)
    }

    private var monthSwitcher: some View {
        // Each arrow is a full finger's width and the bar's height, so a tap near one isn't lost.
        // Beside a fold the bar's buttons leave room for the month alone: it still opens every month.
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 0) {
                Button { store.selectMonth(Dates.addMonths(store.month, -1)) } label: { monthArrow("chevron.backward") }
                    .accessibilityLabel("Previous month")
                monthButton
                Button { store.selectMonth(Dates.addMonths(store.month, 1)) } label: { monthArrow("chevron.forward") }
                    .accessibilityLabel("Next month")
            }
            monthButton
        }
        .guideTarget(.month)
    }

    private var monthButton: some View {
        Button { sheet = .month } label: {
            HStack(spacing: 3) {
                BudgetMonthLabel(month: store.month)
                Image(systemName: "chevron.down").font(.caption.weight(.bold)).foregroundStyle(Color.secondary)
            }
        }
        .accessibilityLabel("Choose month, \(Dates.monthLabel(store.month))")
    }

    private func monthArrow(_ symbol: String) -> some View {
        // Grey, as Android's are: the month is what the bar is about.
        Image(systemName: symbol).font(.body.weight(.semibold))
            .foregroundStyle(Color.secondary)
            .frame(width: phone ? 34 : 40, height: 44)
            .contentShape(Rectangle())
    }

    private var viewsMenu: some View {
        let counts = model.value.map(counts) ?? [:]
        let names = model.value.map(visibleGroups)?.map(\.group.name) ?? []
        let allCollapsed = !names.isEmpty && names.allSatisfy(collapsed.contains)
        return Menu {
            if phone {
                Button { searching = true } label: { Label("Find a category", systemImage: "magnifyingglass") }
                Divider()
            }
            // Another view's rows go and come in place, as an edit's do.
            Picker("View", selection: $filter.animation(.snappy)) {
                ForEach(budgetViews, id: \.id) { view in
                    Text(view.id == "all" ? view.label : "\(view.label) (\(counts[view.id] ?? 0))").tag(view.id)
                }
            }
            Divider()
            Toggle(isOn: $showHidden.animation(.snappy)) { Label("Show hidden categories", systemImage: "eye") }
            Button {
                // Expanding keeps Hidden folded; folding folds it too.
                withAnimation { collapsed = allCollapsed ? [HiddenGroup] : Set(names + [HiddenGroup]) }
            } label: {
                Label(allCollapsed ? "Expand all" : "Collapse all", systemImage: allCollapsed ? "arrow.up.left.and.arrow.down.right" : "arrow.down.right.and.arrow.up.left")
            }
            Divider()
            Button { sheet = .arrange(ArrangeStart()) } label: { Label("Arrange categories", systemImage: "arrow.up.arrow.down") }
            Button { sheet = .planning } label: { Label("Month note & income", systemImage: "note.text") }
        } label: {
            Image(systemName: filter == "all" ? "line.3.horizontal.decrease.circle" : "line.3.horizontal.decrease.circle.fill")
        }
        .accessibilityLabel("Views")
    }

    private func setHidden(_ row: CategoryRowModel, _ hidden: Bool) {
        store.workflow(CategoryActions.save(id: row.id, hidden: hidden)) {
            store.showToast(hidden ? String(localized: "Hid \(row.name). Find it under Hidden categories.")
                                   : String(localized: "\(row.name) is shown again."), undo: true)
        }
    }

    private func groupAction(_ action: String, _ group: GroupModel) {
        switch action {
        case "add": sheet = .newCategory(group: group.name)
        case "rename": sheet = .renameGroup(group.name)
        case "delete": sheet = .deleteGroup(group.name)
        case "quickAssign": sheet = .quickAssign(group: group.name)
        case "hide":
            store.workflows(group.rows.map { CategoryActions.save(id: $0.id, hidden: true) }) {
                store.showToast(String(localized: "Hid the categories in \(group.name). Find them under Hidden categories."), undo: true)
            }
        case "reorder": sheet = .arrange(ArrangeStart(tab: .groups, focus: "group:\(group.name)"))
        default: break
        }
    }

    /// What's assigned to a category this month, as its sheet reads it: the amount its keypad opens on.
    private func assigned(_ id: String) -> Int64 {
        store.summary?.rows("categories").first { $0.text("id") == id }?.long("assigned") ?? 0
    }

    @ViewBuilder private func sheetContent(_ request: BudgetSheet) -> some View {
        switch request {
        case .category(let id, let assign):
            CategorySheet(categoryId: id, assigning: assign ? assigned(id) : nil,
                          move: { sheet = .move(MoveRequest(category: $0, direction: $1)) },
                          transactions: { target in sheet = nil; path.append(target) })
        case .categoryPage(let id, let page):
            CategorySheet(categoryId: id,
                          move: { sheet = .move(MoveRequest(category: $0, direction: $1)) },
                          transactions: { target in sheet = nil; path.append(target) }, startRoute: page)
        case .move(let move):
            MoveMoneySheet(request: move, summary: store.summary)
        case .unassigned:
            UnassignedSheet(assignTo: {
                sheet = .move(MoveRequest(category: Unassigned, direction: (store.summary?.long("readyToAssign") ?? 0) < 0 ? "from" : "to"))
            }, editIncome: { sheet = .planning }, showView: { view in
                // The Targets' Show: the budget in that view, the sheet out of the way (Request 68).
                sheet = nil
                withAnimation(.snappy) { filter = view }
            })
        case .planning:
            BudgetPlanningForm(month: store.month)
        case .newCategory(let group):
            NewCategoryForm(presetGroup: group, groups: store.budget.map { spendingGroupNames($0, keeping: group) } ?? [])
        case .newGroup:
            NewGroupForm()
        case .renameGroup(let group):
            RenameGroupForm(group: group)
        case .deleteGroup(let group):
            DeleteGroupForm(group: group)
        case .month:
            MonthPickerSheet(month: store.month) { store.selectMonth($0); sheet = nil }
        case .addAccount(let guided):
            AccountForm(request: AccountFormRequest(guided: guided))
        case .moveToGroup(let id):
            MoveToGroupForm(categoryId: id) { sheet = .arrange(ArrangeStart(tab: .categories, focus: "category:\(id)")) }
        case .quickAssign(let group):
            GroupQuickAssignSheet(group: group)
        case .arrange(let start):
            ArrangeCategoriesView(start: start, budget: store.budget)
        case .checkin:
            GuideCheckinSheet()
        case .reconcile(let id):
            if let account = store.budget?.row("accounts", id: id) { ReconcileSheet(account: account) }
        case .importFile:
            BankFileImportView()
        case .practiceTasks:
            GuidePracticeTasks()
        case .liquidity:
            LiquidityPage()
        case .addSubcategory(let id):
            AddSubcategoryForm(categoryId: id) { subFolds.remove($0) }
        }
    }
}

/// The month's name in the bar: the next slides in from the side its arrow is on (mirrored in
/// Arabic), the last fading as it goes.
private struct BudgetMonthLabel: View {
    var month: String
    @Environment(\.layoutDirection) private var direction
    @State private var was: String

    init(month: String) {
        self.month = month
        _was = State(initialValue: month)
    }

    var body: some View {
        let shift: CGFloat = (month >= was ? 1 : -1) * (direction == .rightToLeft ? -18 : 18)
        ZStack {
            Text(Dates.shortMonthLabel(month)).font(.headline).foregroundStyle(Color.primary)
                .id(month)
                // The last month's name goes at once, as its figures do; the new one slides in.
                .transition(.asymmetric(insertion: .offset(x: shift).combined(with: .opacity), removal: .identity))
        }
        .animation(.smooth(duration: 0.28), value: month)
        .onChange(of: month) { _, now in was = now }
    }
}

/// Unassigned as a solid banner: green with money to give jobs to, red when more is assigned than there is.
struct UnassignedBanner: View {
    var amount: Int64
    var currency: String
    /// No accounts yet: there's no money in the budget to have assigned.
    var empty = false
    /// What later months already have of the budget's money, when they have any (`laterNote`).
    var later: String?
    var action: () -> Void
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let fill: Color = amount > 0 ? .urPositive : amount < 0 ? .urNegative : .urZero
        let ink: Color = amount == 0 ? .primary : .urOnSolid
        Button(action: action) {
            VStack(alignment: .leading, spacing: 2) {
                // At accessibility sizes the label goes under the figure, as the budget rows stack,
                // so neither the figure nor "Unassigned" is squeezed into breaking.
                if typeSize.isAccessibilitySize {
                    VStack(alignment: .leading, spacing: 4) {
                        figure
                        HStack {
                            Text("Unassigned").font(.headline)
                            Spacer(minLength: 8)
                            Image(systemName: "chevron.forward").font(.subheadline.weight(.bold))
                        }
                        note
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                } else {
                    HStack {
                        VStack(alignment: .leading, spacing: 2) {
                            figure
                            note
                        }
                        Spacer()
                        Text("Unassigned").font(.headline)
                        Image(systemName: "chevron.forward").font(.subheadline.weight(.bold))
                    }
                }
                if let later {
                    Text(amounts: later).font(.footnote).opacity(0.85).multilineTextAlignment(.leading)
                        .fixedSize(horizontal: false, vertical: true).contentTransition(.numericText())
                }
            }
            .foregroundStyle(ink)
            .padding(.horizontal, 18)
            .padding(.vertical, 12)
            .background(fill, in: RoundedRectangle(cornerRadius: 18, style: .continuous))
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Unassigned \(spokenMoney(amount, currency)). Assign money")
        .accessibilityValue(Text(verbatim: later.map(AmountPrivacy.spoken) ?? ""))
    }

    private var figure: some View {
        Text(amounts: money(amount, currency)).font(.system(.title, weight: .heavy)).monospacedDigit()
            .lineLimit(1).minimumScaleFactor(0.6)
            // Another month's figure, or an edit's, rolls in.
            .contentTransition(.numericText(value: Double(amount)))
    }

    private var note: some View {
        Text(amount > 0 ? "Tap to assign" : amount < 0 ? "More is assigned than you have" : empty ? "No money in yet" : "All of it is assigned")
            .font(.footnote).opacity(0.85)
    }
}

/// What a row of the budget asks of its page, said by the category's id or the group's name. A
/// row holds no closure of the page's, so it's told apart by what it shows alone, and isn't drawn
/// again each time the page is (a sheet opening, another row's figure changing). The page answers
/// with its values as they are when it's asked (`BudgetView.answer`).
@MainActor @Observable final class BudgetRowAsks {
    enum Ask: Equatable {
        /// A category's details, its Assign keypad, Move money.
        case open(String), assign(String), move(String)
        /// A group folded or unfolded, and an action of its menu.
        case fold(String), group(String, String)
        /// A category's subcategory rows opened or closed (Request 35).
        case subcategories(String)
    }

    private(set) var last: Ask?
    /// Counts the asks, so the same one twice running is asked twice.
    private(set) var count = 0

    func ask(_ ask: Ask) {
        last = ask
        count += 1
    }
}

/// A row of a group in the budget's list: a category, or a row under it (Request 35).
enum BudgetItem: Identifiable {
    case category(CategoryRowModel, SubcategoryFold?)
    case sub(SubcategoryLineModel, figure: String?, spoken: String)

    var id: String {
        switch self {
        case .category(let row, _): row.id
        case .sub(let line, _, _): line.id
        }
    }
}

/// What the month's read of subcategories is for: the snapshot (its budget, revision and day), and
/// whether anything shows it.
private struct SubcategoryReadVersion: Hashable {
    var owner: String?
    var version: DayVersion
    var wanted: Bool
}

/// Subcategories as the list is drawn: which categories open, and the rows under the open ones,
/// with their figures written as the budget writes them (masked while amounts are hidden).
struct SubcategoryShown {
    var index: SubcategoryIndex
    var closed: Set<String>
    var spending: SubcategorySpending?
    var currency: String
    var month: String

    func items(_ rows: [CategoryRowModel]) -> [BudgetItem] {
        guard !index.list.isEmpty else { return rows.map { .category($0, nil) } }
        var out: [BudgetItem] = []
        for row in rows {
            let read = spending?.read(row.id) ?? .pending
            let fold = SubcategoryRows.fold(index, categoryId: row.id, closed: closed, read: read)
            out.append(.category(row, fold))
            guard fold?.open == true else { continue }
            for line in SubcategoryRows.lines(index, categoryId: row.id, parentName: row.name, read: read) {
                out.append(.sub(line, figure: SubcategoryRows.figure(line, currency: currency),
                                spoken: SubcategoryRows.spoken(line, month: month, currency: currency)))
            }
        }
        return out
    }
}

/// A group as a band across the list, with its Assigned and Available totals for the rows shown.
private struct GroupHeader: View, Equatable {
    var name: String
    var open: Bool
    var rows: [CategoryRowModel]
    /// The whole group's Assigned and Available, the engine's, whatever rows a view or search shows.
    var assigned: Int64
    var available: Int64
    var currency: String
    var assignedWidth: CGFloat
    var availableWidth: CGFloat
    /// Whether it has a menu: the hidden categories' own group has none.
    var actions: Bool
    var asks: BudgetRowAsks
    @Environment(\.dynamicTypeSize) private var typeSize
    /// The menu's "···" box grows with its glyph, so the gap to the name stays as at the default
    /// size: a fixed 20 points at large text left the glyph spilling out against the name.
    @ScaledMetric(relativeTo: .footnote) private var menuWidth: CGFloat = 20
    @ScaledMetric(relativeTo: .footnote) private var menuHeight: CGFloat = 28

    nonisolated static func == (a: GroupHeader, b: GroupHeader) -> Bool {
        a.name == b.name && a.open == b.open && a.rows == b.rows && a.assigned == b.assigned && a.available == b.available
            && a.currency == b.currency && a.assignedWidth == b.assignedWidth
            && a.availableWidth == b.availableWidth && a.actions == b.actions && a.asks === b.asks
    }

    private func toggle() { asks.ask(.fold(name)) }
    private func action(_ id: String) { asks.ask(.group(name, id)) }

    var body: some View {
        let assignedColumn = column("Assigned", money(assigned, currency), .primary)
        let availableColumn = column("Available", money(available, currency), available < 0 ? .urNegative : .primary)
        ViewThatFits(in: .horizontal) {
            if !typeSize.isAccessibilitySize {
                // The figures end where the rows' columns do. Assigned takes only what it needs of
                // its column, which leaves the name the rest.
                HStack(spacing: BudgetRowLayout.gap) {
                    title(wraps: true).frame(minWidth: leastTitle, idealWidth: leastTitle, maxWidth: .infinity, alignment: .leading)
                    assignedColumn.fixedSize()
                    availableColumn.frame(width: availableWidth, alignment: .trailing)
                }
                // A name whose longest word has no room there takes a line of its own, over the same columns.
                VStack(alignment: .leading, spacing: 4) {
                    title(wraps: true)
                    HStack(spacing: BudgetRowLayout.gap) {
                        assignedColumn.fixedSize().frame(maxWidth: .infinity, alignment: .trailing)
                        availableColumn.frame(width: availableWidth, alignment: .trailing)
                    }
                }
                .frame(idealWidth: BudgetRowLayout.leastWidth(assignedWidth, availableWidth), maxWidth: .infinity)
            }
            // Under the rows stacked for want of room, or at large text.
            VStack(alignment: .leading, spacing: 4) {
                title(wraps: true)
                HStack {
                    column("Assigned", money(assigned, currency), .primary, alignment: .leading)
                    Spacer(minLength: 8)
                    availableColumn
                }
            }
        }
        .listBand(minHeight: 48)
    }

    /// The room the name asks for beside the figures: its longest word, a little shrunk, with the
    /// chevron and the menu either side of it.
    private var leastTitle: CGFloat {
        let word = displayName.split(whereSeparator: \.isWhitespace).map { figureWidth(String($0), size: 17, bold: true) }.max() ?? 0
        return max(BudgetRowLayout.leastName, min(word, 160) * 0.8 + 19 + (actions ? menuWidth + 2 : 0))
    }

    /// What can be done to the group: its ⋯ menu, and its name held down.
    @ViewBuilder private var menuItems: some View {
        Button { action("add") } label: { Label("Add category", systemImage: "plus") }
        if !rows.isEmpty {
            Button { action("quickAssign") } label: { Label("Quick assign…", systemImage: "wand.and.stars") }
        }
        Button { action("rename") } label: { Label("Rename group", systemImage: "pencil") }
        // The category menu's icon for it too; Arrange categories has the arrows.
        Button { action("reorder") } label: { Label("Reorder groups", systemImage: "rectangle.stack") }
        if !rows.isEmpty {
            Button { action("hide") } label: { Label("Hide all categories", systemImage: "eye.slash") }
        }
        Divider()
        Button(role: .destructive) { action("delete") } label: { Label("Delete group…", systemImage: "trash") }
    }

    /// The group's name; the hidden categories' own group is named in the app's language.
    private var displayName: String { name == HiddenGroup ? String(localized: "Hidden categories") : name }

    private func title(wraps: Bool) -> some View {
        let displayName = displayName
        let oneWord = displayName.isOneShortWord
        let face = HStack(spacing: 5) {
            // Points the way text reads while folded (mirrored right to left), down when open.
            Image(systemName: "chevron.right")
                .font(.footnote.weight(.bold))
                .rotationEffect(.degrees(open ? 90 : 0))
                .flipsForRightToLeftLayoutDirection(true)
                .foregroundStyle(Color.secondary)
            Text(displayName).font(.headline).foregroundStyle(Color.primary).lineLimit(!wraps || oneWord ? 1 : 3).multilineTextAlignment(.leading)
                .minimumScaleFactor(oneWord ? 0.75 : 0.85)
                .fixedSize(horizontal: !wraps, vertical: false)
        }
        return HStack(spacing: 2) {
            if actions {
                // A tap folds it; held down, it has the ⋯ menu's actions, as a category's row has its
                // own (Request 71). A list's section header takes no `contextMenu`, so it's a menu
                // whose tap is the fold.
                Menu { menuItems } label: { face } primaryAction: { toggle() }
                    .menuIndicator(.hidden)
                    .buttonStyle(.plain)
                    .accessibilityLabel(open ? "Collapse \(displayName)" : "Expand \(displayName)")
            } else {
                Button(action: toggle) { face }
                    .buttonStyle(.plain)
                    .accessibilityLabel(open ? "Collapse \(displayName)" : "Expand \(displayName)")
            }
            if actions {
                Menu { menuItems } label: {
                    Image(systemName: "ellipsis").font(.footnote.weight(.bold)).foregroundStyle(Color.secondary).frame(width: menuWidth, height: menuHeight)
                }
                .accessibilityLabel("Actions for group \(name)")
            }
        }
    }

    private func column(_ label: LocalizedStringKey, _ value: String, _ color: Color, alignment: HorizontalAlignment = .trailing) -> some View {
        VStack(alignment: alignment, spacing: 1) {
            Text(label).font(.caption2.weight(.medium)).foregroundStyle(Color.secondary)
            // Only Unassigned rolls: every figure of the list rolling at once after an edit was
            // drawn frame by frame on the main thread.
            Text(amounts: value).font(.sized(14, weight: .bold)).monospacedDigit().foregroundStyle(color).lineLimit(1).minimumScaleFactor(0.7)
        }
    }
}

/// A category: its name over what it needs (only when there's something to do), Assigned, and the pill.
private struct CategoryLine: View, Equatable {
    var row: CategoryRowModel
    var assignedWidth: CGFloat
    var availableWidth: CGFloat
    /// The first category in view, whose Assigned and Available the tour points at.
    var guide = false
    /// Settings can hide what targets still need.
    var showNeeded: Bool
    var showTargetBars: Bool
    /// Open beside the budget, or one an assistant's card showed.
    var marked: Bool
    /// Its subcategory rows' chevron, when it has some to show (Request 35).
    var subs: SubcategoryFold?
    var asks: BudgetRowAsks
    @Environment(\.dynamicTypeSize) private var typeSize
    /// The chevron's height: the name's first line, so it sits beside it.
    @ScaledMetric(relativeTo: .body) private var chevronHeight: CGFloat = 22
    /// The chevron's room for a finger beyond what's drawn, and the same taken back from its layout.
    private static let chevronRoom = EdgeInsets(top: 10, leading: 0, bottom: 10, trailing: 18)
    private static let chevronRoomBack = EdgeInsets(top: -10, leading: 0, bottom: -10, trailing: -18)

    nonisolated static func == (a: CategoryLine, b: CategoryLine) -> Bool {
        a.row == b.row && a.assignedWidth == b.assignedWidth && a.availableWidth == b.availableWidth && a.guide == b.guide
            && a.showNeeded == b.showNeeded && a.showTargetBars == b.showTargetBars && a.marked == b.marked && a.subs == b.subs && a.asks === b.asks
    }

    private func open() { asks.ask(.open(row.id)) }
    private func toggleSubcategories() { asks.ask(.subcategories(row.id)) }
    private func assign() { asks.ask(.assign(row.id)) }
    private func move() { asks.ask(.move(row.id)) }

    var body: some View {
        // One view at the root whichever way it's laid out, so the list can tell its rows apart
        // without laying each one out first.
        ViewThatFits(in: .horizontal) {
            if !typeSize.isAccessibilitySize {
                BudgetRowLayout(assigned: assignedWidth, available: availableWidth) {
                    nameLine.budgetCell(.name)
                    noteLine.budgetCell(.note)
                    targetBar.budgetCell(.bar)
                    assignedButton(width: assignedWidth).budgetCell(.assigned)
                    pillButton(width: availableWidth).budgetCell(.available)
                }
            }
            VStack(alignment: .leading, spacing: 6) {
                VStack(alignment: .leading, spacing: 3) {
                    nameLine
                    noteLine
                    targetBar.padding(.top, 3)
                }
                ViewThatFits(in: .horizontal) {
                    HStack {
                        assignedButton(width: nil)
                        Spacer(minLength: 8)
                        pillButton(width: nil)
                    }
                    VStack(alignment: .trailing, spacing: 2) {
                        assignedButton(width: nil)
                        pillButton(width: nil)
                    }.frame(maxWidth: .infinity, alignment: .trailing)
                }
            }
        }
        // A tap opens it and a hold shows its menu: the list's (`openCategory`, `categoryMenu`).
        .accessibilityAction(named: "Open \(row.name)", open)
        .swipeActions(edge: .leading) {
            Button(action: assign) { Label("Assign", systemImage: "plus.forwardslash.minus") }.tint(.urAccent)
        }
        .swipeActions(edge: .trailing) {
            Button(action: move) { Label("Move", systemImage: "arrow.left.arrow.right") }.tint(.urPositive)
        }
        .listRowBackground(marked ? Color.urAccent.opacity(0.12) : Color.cardBackground)
        .listRowInsets(EdgeInsets(top: 7, leading: 16, bottom: 7, trailing: 16))
    }

    /// The name starts at the row's edge; the chevron for its subcategory rows comes after it (Request 67).
    private var nameLine: some View {
        HStack(alignment: .firstTextBaseline, spacing: 5) {
            let oneWord = row.name.isOneShortWord
            Text(row.name).font(.body.weight(.medium)).lineLimit(oneWord ? 1 : 2).minimumScaleFactor(oneWord ? 0.75 : 1)
            // Closed, how many subcategory rows it folds away: "Dining Out · 2".
            if let subs, !subs.open {
                Text(verbatim: "· \(subs.count.formatted(.number.locale(.app)))").font(.subheadline).foregroundStyle(Color.secondary)
                    .fixedSize()
                    .accessibilityHidden(true)
            }
            if !row.note.isEmpty {
                Image(systemName: "note.text").font(.caption).foregroundStyle(Color.secondary)
                    .accessibilityLabel("Note: \(row.note)")
            }
            if let subs { chevron(subs) }
        }
    }

    /// What it needs, or how it stands. Settings can hide what targets still need; overspending
    /// always shows. It wraps as far as it needs, as the desktop's does: a loan's "…, overdue since
    /// November 28th" never loses its date.
    @ViewBuilder private var noteLine: some View {
        if let detail = row.needs && !showNeeded ? nil : row.detail {
            Text(amounts: detail).fixedSize(horizontal: false, vertical: true)
                .font(.footnote.weight(.semibold))
                .foregroundStyle(row.tone.color)
        }
    }

    /// The target's bar, as wide as the name's column whichever line it's on, as its siblings' are.
    @ViewBuilder private var targetBar: some View {
        if let progress = row.progress, showTargetBars {
            TargetBar(progress: progress, status: row.status, optionalBalance: row.optionalBalance).accessibilityHidden(true)
        }
    }

    /// After the name (and its count while closed), drawn as a group's: points the way text reads
    /// while closed (mirrored right to left), down when open. Its finger room reaches above and
    /// below it and into the space after it, never back over the name, which opens the category.
    private func chevron(_ subs: SubcategoryFold) -> some View {
        Button(action: toggleSubcategories) {
            Image(systemName: "chevron.right")
                .font(.footnote.weight(.bold))
                .rotationEffect(.degrees(subs.open ? 90 : 0))
                .flipsForRightToLeftLayoutDirection(true)
                .foregroundStyle(Color.secondary)
                .frame(width: 16, height: chevronHeight)
                .padding(Self.chevronRoom)
                .contentShape(Rectangle())
                .padding(Self.chevronRoomBack)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(subs.open ? Text("Hide subcategories of \(row.name)") : Text("Show subcategories of \(row.name)"))
        .accessibilityValue(Text("\(subs.count) subcategories"))
    }

    private func assignedButton(width: CGFloat?) -> some View {
        Button(action: assign) {
            HStack(spacing: 4) {
                if row.moved { Circle().fill(Color.urAccent).frame(width: 6, height: 6) }
                if width == nil { Text("Assigned").font(.footnote).foregroundStyle(Color.secondary) }
                Text(amounts: row.assignedText).font(.sized(14)).monospacedDigit().foregroundStyle(row.assigned == 0 ? .secondary : .primary)
                    .lineLimit(1).minimumScaleFactor(0.7)
                    .guideTarget(.assigned, guide)
            }
            .frame(width: width, alignment: .trailing)
            .padding(.vertical, 8)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Assign to \(row.name), \(AmountPrivacy.spoken(row.assignedText))")
    }

    private var pillDescription: String {
        let reason: String?
        switch row.indicator {
        case "scheduled": reason = String(localized: "Scheduled transaction")
        case "payment": reason = String(localized: "Set aside for the card")
        case "met": reason = String(localized: "Funded")
        default: reason = nil
        }
        let percent = row.progress.map { String(localized: "Target \($0)% funded", locale: .app) }
        return AmountPrivacy.spoken([reason, row.detail, percent].compactMap { $0 }.joined(separator: ", "))
    }

    private func pillButton(width: CGFloat?) -> some View {
        Button(action: move) {
            AvailablePill(text: row.availableText, status: row.status, size: 14, indicator: row.indicator, progress: row.progress)
                .guideTarget(.available, guide)
        }
            .buttonStyle(.plain)
            .frame(width: width, alignment: .trailing)
            .accessibilityLabel("Move money for \(row.name), \(AmountPrivacy.spoken(row.availableText)) available")
            .accessibilityValue(Text(pillDescription))
    }
}

/// YNAB's Uncategorized row: this month's spending with no category.
private struct UncategorizedLine: View {
    var activity: Int64
    var credit: Bool
    var currency: String
    var assignedWidth: CGFloat
    var availableWidth: CGFloat
    var review: () -> Void
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let name = Text("Uncategorized").font(.body.weight(.medium)).foregroundStyle(Color.primary)
        let note = Text("Needs a category").font(.footnote.weight(.semibold)).foregroundStyle(Color.urNegative)
        // Laid out as `CategoryLine` is, so its figures sit in the same columns, and at large text
        // the same stacked layout, with Assigned named.
        Button(action: review) {
            ViewThatFits(in: .horizontal) {
                if !typeSize.isAccessibilitySize {
                    BudgetRowLayout(assigned: assignedWidth, available: availableWidth) {
                        name.budgetCell(.name)
                        note.budgetCell(.note)
                        assigned(width: assignedWidth).budgetCell(.assigned)
                        pill.frame(width: availableWidth, alignment: .trailing).budgetCell(.available)
                    }
                }
                VStack(alignment: .leading, spacing: 6) {
                    VStack(alignment: .leading, spacing: 2) {
                        name
                        note
                    }
                    ViewThatFits(in: .horizontal) {
                        HStack {
                            assigned(width: nil)
                            Spacer(minLength: 8)
                            pill
                        }
                        VStack(alignment: .trailing, spacing: 2) {
                            assigned(width: nil)
                            pill
                        }.frame(maxWidth: .infinity, alignment: .trailing)
                    }
                }
            }
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Uncategorized spending, \(spokenMoney(activity, currency)). Show transactions")
    }

    /// Nothing is assigned to it: the zero in Assigned's column, named when it isn't in one.
    private func assigned(width: CGFloat?) -> some View {
        HStack(spacing: 4) {
            if width == nil { Text("Assigned").font(.footnote).foregroundStyle(Color.secondary) }
            Text(amounts: money(0, currency)).font(.sized(14)).monospacedDigit().foregroundStyle(Color.secondary)
                .lineLimit(1).minimumScaleFactor(0.7)
        }
        .frame(width: width, alignment: .trailing)
        .padding(.vertical, 8)
    }

    private var pill: some View {
        AvailablePill(text: money(activity, currency), status: credit ? "credit" : "negative", size: 14)
    }
}

