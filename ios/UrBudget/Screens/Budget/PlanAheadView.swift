import SwiftUI

// The months ahead on a phone (Requests 72 and 73), made for one: a sentence that says how they
// stand, a bar for what each month leaves, and under them only what's different this year. Sliding
// along the bars, or swiping the page, opens a month. An open fold has the year on one side and the
// month on the other.

/// How the planner is laid out in the window it has.
enum PlanLayout: Equatable {
    /// A phone's: one page under the bars.
    case page
    /// A phone's, on both sides of a fold.
    case sides(WideLayout.Split)
    /// A wide window's: the grid, and what's opened from it beside it.
    case grid(WideLayout.Split)

    static func of(span: WindowSpan, fold: FoldState) -> PlanLayout {
        // Standing on a table: the bars on the half to look at, the page on the half to touch.
        if fold.stacked { return .page }
        let split = WideLayout.split(.budget, span: span, fold: fold)
        if let split, split.hinge { return .sides(split) }
        // Unfolded and lying flat, the two sides still meet at the crease.
        if let crease = fold.flatCrease, crease - span.start >= WideLayout.leastFoldSide, span.end - crease >= WideLayout.leastFoldSide {
            return .sides(WideLayout.Split(list: crease - span.start))
        }
        return split.map(PlanLayout.grid) ?? .page
    }

    /// A phone's, rather than the grid.
    var pocket: Bool { if case .grid = self { false } else { true } }
}

struct PlanAheadView: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.fold) private var fold
    @Environment(\.dynamicTypeSize) private var typeSize
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Bindable var planner: Planner
    /// The two sides, where the window has them.
    var split: WideLayout.Split?
    var height: CGFloat
    var editTarget: (String) -> Void
    var close: () -> Void
    /// Where the page starts in the window, for the bars to end at a fold running across.
    @State private var top: CGFloat = 0
    /// How tall what's over the page is without its bars, which fill the rest of a half that stands up.
    @State private var words: CGFloat = 150
    /// What's over the page, and over the month beside it: smaller as it scrolls.
    @State private var folding = FoldingHead()
    @State private var foldingMonth = FoldingHead()

    /// The sentence and the bars go in the page, and scroll with it, where they'd leave it no room.
    private var scrolls: Bool { typeSize.isAccessibilitySize || height < 540 && !fold.stacked }

    var body: some View {
        ListDetail(split: split) {
            NavigationStack(path: Binding(get: { split == nil ? planner.path : [] }, set: { if split == nil { planner.path = $0 } })) {
                home.navigationDestination(for: PlannerPage.self) { page in
                    if case .category(let id) = page { category(id) }
                }
            }
        } detail: {
            // What's being changed stands over the page, which keeps its place and lights what the change did.
            NavigationStack {
                if case .category(let id) = planner.path.last {
                    category(id).toolbar { ToolbarItem(placement: .leadingBar) { back { planner.path = [] } } }
                } else {
                    months
                }
            }
            .accessibilityHidden(planner.panel != nil)
            .overlay {
                // Only the editor moves, not the months under it.
                ZStack {
                    if let panel = planner.panel {
                        ScrollView { PlanAheadEditor(planner: planner, panel: panel, editTarget: editTarget).id(panel.id).transition(.identity) }
                            .scrollBounceBehavior(.basedOnSize)
                            .background(Color.groupedBackground.ignoresSafeArea())
                            .transition(reduceMotion ? .opacity : .opacity.combined(with: .offset(y: 18)))
                    }
                }
                .animation(.snappy(duration: 0.25), value: planner.panel == nil)
            }
        }
    }

    private func category(_ id: String) -> some View {
        CategoryPlanView(planner: planner, categoryId: id, editTarget: editTarget)
            .id(id)
            .navigationTitle(store.budget?.row("categories", id: id)?.text("name") ?? "")
            .inlineTitle()
            .toolbar { ToolbarItem(placement: .principal) { PlannerCategoryMenu(planner: planner, category: id) } }
    }

    private var home: some View {
        let shown = split == nil ? planner.at : nil
        return VStack(spacing: 0) {
            if let plan = planner.plan {
                let lit = split == nil ? shown : month(plan)
                if scrolls {
                    pages(plan)
                } else if let half = fold.tableTop.map({ max(0, $0 - top) }) {
                    let bars = min(260, max(PlanBars.usual, half - words))
                    PlanHead(planner: planner, plan: plan, at: shown, lit: lit, bars: bars)
                        .padding(.horizontal, 16)
                        .padding(.bottom, 10)
                        .onGeometryChange(for: CGFloat.self) { $0.size.height - bars } action: { words = $0 }
                        .frame(height: half, alignment: .top)
                    pages(plan)
                } else {
                    UnderFoldingHead(head: folding) {
                        PlanHead(planner: planner, plan: plan, at: shown, lit: lit).padding(.horizontal, 16).padding(.bottom, 10)
                    } page: {
                        pages(plan)
                    }
                }
            } else if let problem = planner.problem {
                PlannerFailure(problem: problem) { planner.attempts += 1 }
            } else {
                Color.clear
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .onGeometryChange(for: CGFloat.self) { $0.frame(in: .global).minY } action: { top = $0 }
        .background(Color.groupedBackground.ignoresSafeArea())
        .overlay(alignment: .top) { PlannerProgress(planner: planner) }
        // Beside the year, the month its sentence is about, until one is picked.
        .onChange(of: [split == nil ? nil : "", planner.plan?.outlook.months.first?.month], initial: true) { _, now in
            planner.beside = split == nil ? nil : planner.plan?.outlook.month ?? now[1]
        }
        .navigationTitle(shown.map(Dates.monthLabel) ?? String(localized: "Plan ahead"))
        .inlineTitle()
        .toolbar {
            ToolbarItem(placement: .leadingBar) {
                if shown == nil {
                    Button(action: close) { Image(systemName: "xmark") }.accessibilityLabel(Text("Close"))
                } else {
                    back { planner.turn(to: nil) }
                }
            }
            ToolbarItem(placement: .trailingBar) {
                Button { planner.open(.save, category: "") } label: { Image(systemName: "plus") }.accessibilityLabel(Text("Save up for something"))
                    .disabled(planner.plan == nil)
            }
        }
    }

    /// What's under the bars: the year and its months a swipe apart, or the year alone beside a month.
    @ViewBuilder private func pages(_ plan: Plan) -> some View {
        if split == nil { PlanPager(planner: planner, plan: plan, year: true, head: scrolls) }
        else { PlanYearPage(planner: planner, plan: plan, head: scrolls, lit: month(plan)) }
    }

    /// Back to every month: the year.
    private func back(_ action: @escaping () -> Void) -> some View {
        Button { planner.cancel(); action() } label: { HStack(spacing: 4) { Image(systemName: "chevron.backward").fontWeight(.semibold); Text("Year") } }
    }

    /// The month beside the year.
    private func month(_ plan: Plan) -> String? {
        let months = plan.outlook.months
        return planner.at ?? months.first { $0.month == planner.beside ?? plan.outlook.month }?.month ?? months.first?.month
    }

    /// The far side: a month, and the ones either side of it.
    private var months: some View {
        let all = planner.plan?.outlook.months.map(\.month) ?? []
        let at = planner.plan.flatMap(month)
        let index = at.flatMap(all.firstIndex)
        return VStack(spacing: 0) {
            if let plan = planner.plan {
                let pages = PlanPager(planner: planner, plan: plan, year: false, head: scrolls, first: at)
                if scrolls { pages } else {
                    UnderFoldingHead(head: foldingMonth) {
                        PlanSentence(planner: planner, plan: plan, month: at).padding(.horizontal, 16).padding(.bottom, 10)
                    } page: { pages }
                }
            } else {
                Color.clear
            }
        }
        .background(Color.groupedBackground.ignoresSafeArea())
        .navigationTitle(at.map(Dates.monthLabel) ?? "")
        .inlineTitle()
        .toolbar {
            ToolbarItemGroup(placement: .trailingBar) {
                step("chevron.backward", "Previous month", index.flatMap { $0 > 0 ? all[$0 - 1] : nil })
                step("chevron.forward", "Next month", index.flatMap { $0 + 1 < all.count ? all[$0 + 1] : nil })
            }
        }
    }

    private func step(_ symbol: String, _ label: LocalizedStringKey, _ to: String?) -> some View {
        Button { planner.turn(to: to) } label: { Image(systemName: symbol) }
            .disabled(to == nil).accessibilityLabel(Text(label))
    }
}

// MARK: - The sentence and the bars

private struct PlanHead: View {
    @Environment(BudgetStore.self) private var store
    var planner: Planner
    var plan: Plan
    /// The month it speaks of; nil for them all.
    var at: String?
    /// The month its bars light.
    var lit: String?
    var bars = PlanBars.usual
    /// It's a row of the page's list.
    var row = false
    @State private var made = Made()

    /// The bars, worked out once for a plan rather than at every month a finger passes.
    private final class Made {
        struct Key: Equatable { var plan: UUID; var currency: String; var hidden: Bool; var version: Int }
        var key: Key?
        var bars: [PlanBar] = []
    }

    private var barsMade: [PlanBar] {
        let key = Made.Key(plan: plan.stamp, currency: store.currency, hidden: AmountPrivacy.shared.hidden, version: store.version)
        if made.key != key { made.bars = plan.outlook.months.map(bar); made.key = key }
        return made.bars
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            PlanSentence(planner: planner, plan: plan, month: at, inset: row)
            VStack(spacing: 0) {
                caption.padding(.bottom, 8).modifier(FoldsAway(part: .caption))
                let months = plan.outlook.months
                PlanBars(bars: barsMade, lit: lit.flatMap { month in months.firstIndex { $0.month == month } }.map { $0...$0 }, fades: at != nil, height: bars) { _, to, done in
                    pick(months[to].month, done)
                }
            }
            .padding(.horizontal, 12).padding(.top, 11).padding(.bottom, 8)
            .background(Color.cardBackground, in: RoundedRectangle(cornerRadius: 18, style: .continuous))
        }
        // As tall as it is, whatever the page under it asks for.
        .fixedSize(horizontal: false, vertical: true)
    }

    private func pick(_ month: String, _ done: Bool) {
        planner.go(to: month, sliding: !done) { store.budget?.row("categories", id: $0) }
    }

    private var caption: some View {
        let known = plan.outlook.usual.income != nil || plan.outlook.months.contains { $0.left != nil }
        let by = at ?? plan.months.last { $0.planned }?.month
        let free = by.flatMap { plan.month($0)?.unassigned }
        let title = Text(known ? "Left over each month" : "Planned each month").fontWeight(.semibold)
        let total = Group {
            if let by, let free {
                Text(amounts: String(localized: "\(Money.trimmed(free - free % 100, currency: store.currency)) unassigned by \(Dates.shortMonthName(by))")).monospacedDigit()
                    .foregroundStyle(free < 0 ? Color.urNegative : Color.secondary)
            }
        }
        return ViewThatFits(in: .horizontal) {
            HStack(alignment: .firstTextBaseline, spacing: 8) { title; Spacer(minLength: 4); total }.lineLimit(1)
            VStack(alignment: .leading, spacing: 2) { title; total }.frame(maxWidth: .infinity, alignment: .leading)
        }
        .font(.footnote)
    }

    private func bar(_ month: PlanOutlook.Month) -> PlanBar {
        let currency = store.currency, value = month.left ?? month.planned
        return PlanBar(id: month.month, value: value, color: month.left == nil ? .urAccent : value < 0 ? .urWarning : .urPositive,
                       label: PlanBar.label(value, currency), warns: month.verdict == .short,
                       words: AmountPrivacy.spoken(PlanSay(plan, month: month.month, currency: currency, name: names).title))
    }

    private var names: (String) -> String {
        let budget = store.budget
        return { budget?.row("categories", id: $0)?.text("name") ?? "" }
    }
}

/// How the months ahead stand, or one of them, and what to do about it.
private struct PlanSentence: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.foldingHead) private var folding
    var planner: Planner
    var plan: Plan
    var month: String?
    /// Clear of a list row's rounded corners.
    var inset = false

    var body: some View {
        let budget = store.budget
        let say = PlanSay(plan, month: month, currency: store.currency) { budget?.row("categories", id: $0)?.text("name") ?? "" }
        if folding != nil {
            Folding(room: room, title: title(say), rest: rest(say))
        } else {
            ZStack(alignment: .topLeading) {
                room
                VStack(alignment: .leading, spacing: 4) { title(say); rest(say) }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(inset ? EdgeInsets(top: 8, leading: 8, bottom: 0, trailing: 8) : EdgeInsets())
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    /// Folded, only the first of it is left, a size smaller. The words are made once, not at every step of it.
    private struct Folding<Room: View, First: View, Rest: View>: View {
        @Environment(\.foldingHead) private var head
        var room: Room
        var title: First
        var rest: Rest

        var body: some View {
            let amount = head?.amount ?? 0, first = head?.height(.title) ?? 0
            let size = 1 - (1 - FoldingHead.title) * amount, small = first * FoldingHead.title
            ZStack(alignment: .topLeading) {
                room.fixedSize().modifier(Measured(part: .room))
                title.modifier(Measured(part: .title)).scaleEffect(size, anchor: .topLeading)
                rest.fixedSize(horizontal: false, vertical: true).modifier(Measured(part: .rest))
                    .opacity(max(0, 1 - amount * 1.7)).offset(y: first * size + 4).allowsHitTesting(amount < 0.5)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .frame(height: head?.sentence.map { small + ($0 - small) * (1 - amount) }, alignment: .top)
            .clipped()
        }
    }

    /// Tells the head how tall this part of it is.
    private struct Measured: ViewModifier {
        @Environment(\.foldingHead) private var head
        var part: FoldingHead.Part

        func body(content: Content) -> some View { content.onGeometryChange(for: CGFloat.self) { $0.size.height } action: { head?.measured(part, $0) } }
    }

    /// Room for the usual sentence, so the bars stay where they are from month to month.
    private var room: some View {
        VStack(alignment: .leading, spacing: 4) { Text(verbatim: " ").font(.title2.weight(.bold)); Text(verbatim: " \n ").font(.subheadline) }.hidden()
    }

    private func title(_ say: PlanSay) -> some View {
        Text(amounts: say.title).font(.title2.weight(.bold)).contentTransition(.numericText())
            .fixedSize(horizontal: false, vertical: true).accessibilityAddTraits(.isHeader)
            .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func rest(_ say: PlanSay) -> some View {
        ViewThatFits(in: .horizontal) {
            HStack(alignment: .center, spacing: 12) { detail(say).frame(minWidth: 170, idealWidth: 170, maxWidth: .infinity, alignment: .leading); act(say) }
            VStack(alignment: .leading, spacing: 8) { detail(say); act(say) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func detail(_ say: PlanSay) -> some View {
        Text(amounts: Money.unbroken(say.detail)).font(.subheadline).foregroundStyle(Color.secondary)
            .fixedSize(horizontal: false, vertical: true)
    }

    @ViewBuilder private func act(_ say: PlanSay) -> some View {
        switch say.act {
        case .cover(let short):
            // While something's being tried, what covers it is worked out with that in the plan.
            button("Cover it") { planner.add([.raise(category: short.category, from: short.from, through: short.month, extra: short.perMonth)]) }.disabled(!planner.trial.isEmpty)
        case .income: button("Add income") { planner.openIncome(planner.current) }
        case nil: EmptyView()
        }
    }

    private func button(_ words: LocalizedStringKey, _ action: @escaping () -> Void) -> some View {
        Button(action: action) { Text(words).fontWeight(.semibold).lineLimit(1) }.buttonStyle(.borderedProminent).buttonBorderShape(.capsule).fixedSize()
    }
}

// MARK: - The pages

/// The year, then each month, a swipe apart. No page is built while one moves: those either side of the
/// one it's on are made ready once everything is still.
private struct PlanPager: View {
    @Environment(\.layoutDirection) private var direction
    @Environment(\.foldingHead) private var folding
    var planner: Planner
    var plan: Plan
    /// The first page is the year's; beside it, there are only the months.
    var year: Bool
    /// The sentence and the bars are in the page.
    var head: Bool
    /// The month it's on until one is picked.
    var first: String?
    /// The pages in view: two of them while one slides to the next.
    @State private var seen: ClosedRange<Int>?
    /// The pages made ready, and the plan they were made with.
    @State private var ready: Set<String> = []
    @State private var calm: Plan?
    /// The page a finger sliding along the bars last rested on.
    @State private var rested: String?
    @State private var veiled = false
    @State private var motion = Motion()

    /// Whether it has its place yet, and whether a page has slid since the ones beside it were last made ready; nothing is drawn from it.
    private final class Motion { var placed = false; var slid = false }

    private static let all = "year"

    private struct Slide: Equatable { var to: String; var sliding: Bool }
    private struct Still: Equatable { var page: String; var stamp: UUID; var still: Bool }

    var body: some View {
        let pages = (year ? [Self.all] : []) + plan.outlook.months.map(\.month)
        let to = planner.at ?? (year ? Self.all : first ?? pages.first ?? "")
        let on = planner.sliding ? rested ?? to : to
        let index = pages.firstIndex(of: on) ?? 0
        let shown = Binding<String?>(get: { on }, set: { page in
            guard let page, !planner.sliding else { return }
            let month = page == Self.all ? nil : page
            // Swiping away from what's being changed is being done with it.
            if month != planner.at, page != on { if planner.panel != nil, planner.page == nil { planner.cancel() }; planner.at = month }
        })
        ScrollViewReader { scroll in
            ScrollView(.horizontal) {
                HStack(spacing: 0) {
                    ForEach(Array(pages.enumerated()), id: \.element) { i, id in
                        let showing = i == index || seen?.contains(i) == true
                        ZStack { if showing || ready.contains(id) { page(id, showing ? plan : calm ?? plan) } }
                            .containerRelativeFrame(.horizontal)
                            .frame(maxHeight: .infinity)
                            .accessibilityHidden(i != index)
                            .id(id)
                    }
                }
                .scrollTargetLayout()
                .onGeometryChange(for: ClosedRange<Int>.self) { box in inView(box.frame(in: .scrollView), pages.count) } action: { now in
                    seen = now
                    if now.count > 1 { motion.slid = true }
                    // It appears on its month: a row of pages whose width wasn't known yet starts at the first.
                    if !motion.placed { motion.placed = true; if now != index...index { scroll.scrollTo(on, anchor: .center) } }
                }
            }
            .scrollTargetBehavior(.paging)
            .scrollPosition(id: shown)
            .scrollIndicators(.hidden)
            // The page a swipe away doesn't show in the window's own margin beside this one.
            .clipShape(BetweenSides())
            .opacity(veiled ? 0 : 1)
        }
        .onChange(of: on, initial: true) { _, now in folding?.show(now) }
        .onChange(of: index) { was, now in if !planner.sliding, abs(now - was) > 1 { fadeIn() } }
        .task(id: Slide(to: to, sliding: planner.sliding)) {
            if planner.sliding { try? await Task.sleep(for: .milliseconds(140)) }
            if !Task.isCancelled { rested = to }
        }
        .task(id: Still(page: on, stamp: plan.stamp, still: seen.map { $0.count == 1 } ?? true && !planner.sliding && planner.panel == nil)) {
            await prepare(pages, index)
        }
    }

    @ViewBuilder private func page(_ id: String, _ plan: Plan) -> some View {
        if id == Self.all { PlanYearPage(planner: planner, plan: plan, head: head) }
        else if let month = plan.outlook.months.first(where: { $0.month == id }) { PlanMonthPage(planner: planner, plan: plan, month: month, head: head, bars: year) }
    }

    /// The pages of `count` that a row of them as wide as `row` shows some of.
    private func inView(_ row: CGRect, _ count: Int) -> ClosedRange<Int> {
        let width = row.width / CGFloat(max(1, count))
        guard width > 0 else { return 0...0 }
        let past = (direction == .rightToLeft ? row.maxX - width : -row.minX) / width
        let low = min(max(0, Int((past + 0.01).rounded(.down))), count - 1)
        return low...min(max(low, Int((past - 0.01).rounded(.up))), count - 1)
    }

    /// Makes the pages either side ready, one at a time, and lets go of the others.
    private func prepare(_ pages: [String], _ index: Int) async {
        guard planner.panel == nil, !planner.sliding, seen.map({ $0.count == 1 }) ?? true else { return }
        // A page that slid here has only to come to rest, so the next is there for a quick second swipe; a fade, or what a change moves, takes longer.
        try? await Task.sleep(for: .milliseconds(motion.slid ? 120 : 420))
        guard !Task.isCancelled else { return }
        motion.slid = false
        calm = plan
        // This one stays as it is when the next slides in.
        ready.insert(pages[index])
        let sides = [index + 1, index - 1].filter(pages.indices.contains).map { pages[$0] }
        ready.formIntersection(sides + [pages[index]])
        for page in sides where !ready.contains(page) {
            ready.insert(page)
            try? await Task.sleep(for: .milliseconds(120))
            if Task.isCancelled { return }
        }
    }

    /// A page further along than the next shows in place of this one, a moment's fade.
    private func fadeIn() {
        veiled = true
        Task { @MainActor in withAnimation(.easeOut(duration: 0.2)) { veiled = false } }
    }
}

private extension View {
    /// A page of the plan: its cards stand as far in as the bars over it. It's said outright, as a closed
    /// iPhone Duo gives a list that swipes sideways no margins of its own.
    /// (The margin nearest the list is the one it takes: the head's comes before the usual one.)
    func planPage(_ page: String) -> some View { modifier(ScrollsUnderHead(page: page)).groupedList().contentMargins(.horizontal, 16, for: .scrollContent) }
}

/// Everything between a view's two sides, however far above and below it.
private struct BetweenSides: Shape {
    func path(in rect: CGRect) -> Path { Path(rect.insetBy(dx: 0, dy: -1000)) }
}

/// Every month: only what's different, and what a usual one comes to.
private struct PlanYearPage: View, Equatable {
    nonisolated static func == (a: PlanYearPage, b: PlanYearPage) -> Bool {
        a.planner === b.planner && a.plan.stamp == b.plan.stamp && a.head == b.head && a.lit == b.lit
    }


    @Environment(BudgetStore.self) private var store
    var planner: Planner
    var plan: Plan
    var head: Bool
    /// The month open beside it.
    var lit: String?
    /// The months whose every difference shows.
    @State private var unfolded: Set<String> = []

    private struct Line: Identifiable {
        var id: String
        var month: String
        var note: PlanOutlook.Note?
        var first: Bool
        /// This many more are folded away.
        var more = 0
    }

    private static let most = 4

    var body: some View {
        let budget = store.budget, currency = store.currency
        let usual = plan.outlook.usual
        AppList {
            if head { Section { PlanHead(planner: planner, plan: plan, at: nil, lit: lit, row: true).listRowInsets(EdgeInsets()).listRowBackground(Color.clear) } }
            Section("What's different") {
                let lines = lines
                if lines.isEmpty { Text("Every month looks the same.").foregroundStyle(Color.secondary) }
                ForEach(lines) { line in
                    Button {
                        if line.note == nil { withAnimation(.snappy) { _ = unfolded.insert(line.month) } }
                        else { planner.go(to: line.month) { store.budget?.row("categories", id: $0) } }
                    } label: {
                        if let note = line.note {
                            PlanNoteRow(note: note, month: line.month, first: line.first, name: note.named { budget?.row("categories", id: $0)?.text("name") ?? "" })
                        } else {
                            Text(String(localized: "\(line.more) more", locale: .app)).font(.subheadline).foregroundStyle(Color.urAccent).padding(.leading, 52)
                        }
                    }
                    .foregroundStyle(Color.primary)
                    .modifier(LitWhenChanged(value: line.note, on: lit != nil && lit == line.month))
                }
            }
            Section("A usual month") {
                PlanFigures(figures: [
                    .init(label: String(localized: "Coming in"), value: usual.income.map { money($0, currency) } ?? "–",
                          change: { planner.openIncome(planner.current) }),
                    .init(label: String(localized: "Planned"), value: money(usual.planned, currency)),
                ] + (usual.left.map { [.init(label: String(localized: "Left over"), value: money($0, currency), color: $0 < 0 ? .urWarning : .urPositive)] } ?? []))
                .animation(.snappy(duration: 0.3), value: usual)
            }
            if !plan.usual.isEmpty || planner.spending == "usual" {
                Section {
                    ViewThatFits(in: .horizontal) {
                        HStack { Text("Plan everyday spending"); Spacer(minLength: 10); SpendingChip(planner: planner) }
                        VStack(alignment: .leading, spacing: 8) { Text("Plan everyday spending"); SpendingChip(planner: planner) }
                    }
                    .font(.subheadline)
                }
            }
        }
        .planPage("year")
        .environment(\.defaultMinListRowHeight, 42)
        .animation(.snappy(duration: 0.35), value: plan.stamp)
    }

    private var lines: [Line] {
        plan.outlook.months.flatMap { month -> [Line] in
            let notes = month.notes.filter { !$0.told }
            let all = notes.count <= Self.most || unfolded.contains(month.month)
            let shown = all ? notes : Array(notes.prefix(Self.most - 1))
            return shown.enumerated().map { Line(id: "\(month.month) \($1.category ?? "income")", month: month.month, note: $1, first: $0 == 0) }
                + (all ? [] : [Line(id: "\(month.month) more", month: month.month, first: false, more: notes.count - shown.count)])
        }
    }
}

/// A month: what comes in and what's planned, then what's different and every category, or its days.
private struct PlanMonthPage: View, Equatable {
    nonisolated static func == (a: PlanMonthPage, b: PlanMonthPage) -> Bool {
        a.planner === b.planner && a.plan.stamp == b.plan.stamp && a.month.month == b.month.month && a.head == b.head && a.bars == b.bars
    }

    @Environment(BudgetStore.self) private var store
    var planner: Planner
    var plan: Plan
    var month: PlanOutlook.Month
    /// Its sentence is in the page, with the bars unless they're beside it.
    var head: Bool
    var bars: Bool
    @State private var days = Loaded<PlanDays>()
    @State private var attempts = 0

    private struct Ask: Hashable {
        var version: DayVersion
        var on: Bool
        var edits: [PlanEdit]
        var spending: String
        var hidden: Bool
    }

    var body: some View {
        @Bindable var planner = planner
        let currency = store.currency
        let ask = Ask(version: DayVersion(store.version), on: planner.byDay && near, edits: planner.edits, spending: planner.spending, hidden: AmountPrivacy.shared.hidden)
        AppList {
            if head {
                Section {
                    Group { if bars { PlanHead(planner: planner, plan: plan, at: month.month, lit: month.month, row: true) } else { PlanSentence(planner: planner, plan: plan, month: month.month, inset: true) } }
                        .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
                }
            }
            Section {
                PlanFigures(figures: [
                    .init(label: String(localized: "Coming in"), value: month.income.map { money($0, currency) } ?? "–",
                          change: { planner.openIncome(month.income == nil ? planner.current : month.month) }),
                    .init(label: String(localized: "Planned"), value: money(month.planned, currency)),
                ])
                .animation(.snappy(duration: 0.3), value: month)
            }
            Section {
                Picker("Show", selection: $planner.byDay.animation(.snappy(duration: 0.3))) {
                    Text("Categories").tag(false)
                    Text("Day by day").tag(true)
                }
                .pickerStyle(.segmented)
                .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
            }
            if planner.byDay { dayByDay } else { categories }
        }
        .planPage(month.month)
        .environment(\.defaultMinListRowHeight, 44)
        .animation(.snappy(duration: 0.35), value: plan.stamp)
        .loadPage("planner.month", scope: month.month, version: ask, attempt: attempts, into: $days) {
            guard ask.on else { throw CancellationError() }
            return try await PlanDays.read(store, month: month.month, current: planner.current, spending: ask.spending, edits: ask.edits)
        }
    }

    /// The month on screen, or one a swipe away.
    private var near: Bool { abs(Plan.months(planner.at ?? plan.outlook.months.first?.month ?? month.month, month.month) - 1) <= 1 }

    // MARK: Categories

    @ViewBuilder private var categories: some View {
        let rows = plan.month(month.month)?.rows ?? [:]
        let notes = Dictionary(month.notes.compactMap { note in note.category.map { ($0, note) } }, uniquingKeysWith: { first, _ in first })
        let budget = store.budget ?? .null
        let different = month.notes.compactMap { $0.category }.compactMap { budget.row("categories", id: $0) }
        // A category that asks for nothing and has nothing is left out until it's asked for.
        let quiet: (JSON) -> Bool = { category in
            let row = rows[category.text("id")]
            return row.map { $0.target == 0 && $0.assigned == 0 && $0.snoozedUntil == nil } ?? true
        }
        let groups = orderedGroups(budget) { !$0.flag("hidden") && rows[$0.text("id")] != nil && notes[$0.text("id")] == nil && (planner.untargeted || !quiet($0)) }
        let left = planner.untargeted ? 0 : orderedGroups(budget) { !$0.flag("hidden") && rows[$0.text("id")] != nil && notes[$0.text("id")] == nil && quiet($0) }.reduce(0) { $0 + $1.categories.count }
        let open: String? = if case .month(let edit) = planner.panel, edit.from == month.month { edit.category } else { nil }
        let row = { (category: JSON, note: PlanOutlook.Note?) in
            let id = category.text("id")
            return rows[id].map { PlanCategoryLine(planner: planner, id: id, name: category.text("name"), month: month.month, row: $0, note: note, open: open == id) }
        }
        if !different.isEmpty {
            Section(String(localized: "Different in \(Dates.monthName(month.month))")) {
                ForEach(different, id: \.planId) { row($0, notes[$0.text("id")]) }
            }
        }
        ForEach(groups, id: \.name) { group in
            Section(group.name) { ForEach(group.categories, id: \.planId) { row($0, nil) } }
        }
        if left > 0 || planner.untargeted {
            Section {
                Button { withAnimation(.snappy) { planner.untargeted.toggle() } } label: {
                    Text(planner.untargeted ? String(localized: "Hide categories without a target") : String(localized: "Show \(left) without a target", locale: .app)).font(.subheadline)
                }
            }
        }
    }

    // MARK: Day by day

    @ViewBuilder private var dayByDay: some View {
        let currency = store.currency
        if let days = days.value, days.month == month.month {
            if days.noIncome { PlanIncomeAsk(planner: planner) }
            if let end = days.days.last?.balance, let low = days.days.compactMap(\.balance).min() {
                Section {
                    PlanFigures(figures: [
                        .init(label: String(localized: "Lowest Balance"), value: money(low, currency), color: low < 0 ? .urNegative : .primary),
                        .init(label: String(localized: "Balance at the end"), value: money(end, currency), color: end < 0 ? .urNegative : .primary),
                    ])
                    if !AmountPrivacy.shared.hidden { PlanBalanceLine(days: days).padding(.vertical, 4).listRowSeparator(.hidden, edges: .top) }
                } footer: {
                    Text("Your budget accounts' balance, with what's scheduled, bills from targets, paydays and everyday spending.")
                }
            }
            let busy = days.days.filter { !$0.items.isEmpty }
            if !busy.isEmpty || days.spread != 0 {
                Section {
                    ForEach(busy) { day in ForEach(Array(day.items.enumerated()), id: \.offset) { PlanDayItem(day: day, item: $1, first: $0 == 0, last: $0 == day.items.count - 1) } }
                    if days.spread != 0 {
                        let spread = String(localized: "spread evenly over the days")
                        ValueRow(title: days.spreadLabel, value: money(days.spread, currency), subtitle: spread.prefix(1).uppercased(with: .app) + spread.dropFirst())
                    }
                }
            }
        } else if let error = days.error {
            PlannerFailure(problem: error) { attempts += 1 }.listRowBackground(Color.clear)
        }
    }
}

/// A category's row in a month, which opens it for changing. One that shows the same is left as it is
/// while the rest of the plan changes.
private struct PlanCategoryLine: View, Equatable {
    @Environment(BudgetStore.self) private var store
    var planner: Planner
    var id: String
    var name: String
    var month: String
    var row: PlanRow
    var note: PlanOutlook.Note?
    var open: Bool

    nonisolated static func == (a: PlanCategoryLine, b: PlanCategoryLine) -> Bool {
        a.id == b.id && a.name == b.name && a.month == b.month && a.row == b.row && a.note == b.note && a.open == b.open && a.planner === b.planner
    }

    var body: some View {
        Button { if let category = store.budget?.row("categories", id: id) { planner.open(category, from: month, through: month) } } label: {
            PlanCategoryRow(name: name, month: month, row: row, note: note)
        }
        .foregroundStyle(Color.primary)
        .modifier(LitWhenChanged(value: row, on: open))
    }
}

/// A category in a month: what differs or what it has, and what it's given.
private struct PlanCategoryRow: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dynamicTypeSize) private var typeSize
    var name: String
    var month: String
    var row: PlanRow
    var note: PlanOutlook.Note?

    var body: some View {
        let currency = store.currency
        let detail = note?.detail(month, currency: currency, row: true) ?? (row.available != 0 ? String(localized: "Available \(money(row.available, currency))") : nil)
        let color: Color = note.map { $0.kind == .short || $0.kind == .snoozed ? $0.color : .secondary } ?? (row.available < 0 ? .urNegative : .secondary)
        let words = VStack(alignment: .leading, spacing: 1) {
            Text(name).font(.subheadline.weight(.medium))
            if let detail { Text(amounts: detail).font(.footnote).foregroundStyle(color) }
        }
        let value = Group {
            if row.snoozedUntil != nil, row.assigned == 0 { Image(systemName: "moon.zzz.fill").foregroundStyle(Color.urSnooze).accessibilityLabel(Text("Snoozed")) }
            else { Text(amounts: money(row.assigned, currency)).monospacedDigit().foregroundStyle(row.assigned == 0 ? Color.secondary : Color.primary) }
        }
        .font(.subheadline.weight(.semibold))
        Group {
            if typeSize.isAccessibilitySize { VStack(alignment: .leading, spacing: 4) { words; value }.frame(maxWidth: .infinity, alignment: .leading) }
            else { HStack(spacing: 10) { words.lineLimit(2); Spacer(minLength: 8); value.lineLimit(1).layoutPriority(1) } }
        }
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }
}

/// Something dated in a month: its day, what it is, and the balance after it.
private struct PlanDayItem: View {
    @Environment(BudgetStore.self) private var store
    var day: PlanDays.Day
    var item: PlanDays.Item
    var first: Bool
    var last: Bool

    var body: some View {
        let currency = store.currency
        HStack(spacing: 12) {
            Text(verbatim: "\(day.number)").font(.title3.weight(.semibold)).monospacedDigit().foregroundStyle(Color.urAccent).frame(width: 32).opacity(first ? 1 : 0)
                .accessibilityLabel(Text(verbatim: Dates.dayAndMonth(day.date) ?? day.date))
            VStack(alignment: .leading, spacing: 1) {
                Text(item.label).font(.subheadline.weight(.medium)).lineLimit(2)
                if last, let balance = day.balance {
                    Text(amounts: String(localized: "Balance \(money(balance, currency))")).font(.footnote).foregroundStyle(balance < 0 ? Color.urNegative : Color.secondary)
                }
            }
            Spacer(minLength: 8)
            Text(amounts: item.amount > 0 ? Money.plus(item.amount, currency: currency) : money(item.amount, currency)).font(.subheadline.weight(.semibold)).monospacedDigit()
                .foregroundStyle(item.amount > 0 ? Color.urPositive : Color.primary).lineLimit(1).layoutPriority(1)
        }
        .accessibilityElement(children: .combine)
    }
}
