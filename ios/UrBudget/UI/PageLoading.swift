import SwiftUI

// One way for a page to load what it shows (docs: the page-loading plan of 30 Nov 2026):
//
// - It opens on what it showed last time for the same scope (`PageKeep`), and works the new
//   figures out in place. Another budget's, month's, account's or filter's never stand in.
// - Quick work shows nothing. Work that lasts shows one sign, in a fixed place: a line along the
//   top over what's held (`pageProgress`), or, with nothing to show yet, a spinner in the middle.
// - The first value just appears; later ones move into place.
// - A refresh that fails keeps the last good value, with the error beside it.
// - The main pages are worked out ahead (`PageWarm`), so the first visit opens on them too.
// - A page that's off screen (another tab in front, a page pushed over it) waits: an edit made
//   elsewhere isn't worked out, or laid out, behind the page in use. It catches up as it comes back.
//
// Pages don't hand-roll caching, delays or spinners: UrBudgetTests' PageLoadingGuardTests fails
// on a spinner or a delay of their own anywhere else.

/// When a page's value is read again.
enum PageRefresh {
    /// When its `version` changes: the version names the data (the budget's snapshot).
    case snapshot
    /// Each time the page appears as well: for what a service answers (a connection's status, an
    /// account's plan), which can change with nothing in the budget changing. What was kept
    /// shows meanwhile, held.
    case everyVisit
}

extension View {
    /// Loads what a page shows into `loaded`, kept in `PageKeep` under `name` and `scope`.
    ///
    /// - `scope`: what the value is about (a month, an account, filters). A new scope starts from
    ///   what's kept for it, never from the last scope's value. A budget opened or replaced whole
    ///   is a new scope too.
    /// - `version`: the snapshot it's for (the budget's version, with the day where that matters,
    ///   `DayVersion`). A new one holds the value on screen while `load` works out the next.
    /// - `refresh`: `.everyVisit` for what a service answers.
    /// - `attempt`: a count the page raises to try again after a failure (its Retry).
    /// - `instant`: for a value cheap enough to work out on the spot, so a scope with nothing
    ///   kept opens on it rather than on nothing. Only for work that takes a few milliseconds.
    func loadPage<Value>(_ name: String, scope: some Hashable = "", version: some Hashable, refresh: PageRefresh = .snapshot,
                         attempt: Int = 0, into loaded: Binding<Loaded<Value>>,
                         instant: (@MainActor () -> Value?)? = nil,
                         _ load: @escaping @MainActor () async throws -> Value) -> some View {
        modifier(PageLoader(name: name, scope: AnyHashable(scope), version: AnyHashable(version), refresh: refresh, attempt: attempt,
                            loaded: loaded, instant: instant, load: load))
    }

    /// Content held from an earlier snapshot while the new one is worked out takes no taps: a tap
    /// would act on figures about to change. It looks the same, so a quick refresh doesn't flicker.
    func heldStill(_ held: Bool) -> some View { allowsHitTesting(!held) }

    /// The one sign that a page is still working, once that has lasted a moment: a line along the
    /// top while it holds what it showed, or a spinner in the middle while it has nothing yet.
    func pageProgress<Value>(_ loaded: Loaded<Value>) -> some View {
        pageProgress(updating: loaded.slow && loaded.value != nil, starting: loaded.slow && loaded.waiting)
    }

    /// `pageProgress` for work a page tracks itself (a status read, an action): `updating` and
    /// `starting` are already slow, not merely busy.
    func pageProgress(updating: Bool, starting: Bool = false) -> some View {
        overlay(alignment: .top) { ProgressLine(active: updating) }
            .overlay {
                if starting {
                    ProgressView().accessibilityLabel(Text("Loading")).transition(.opacity)
                }
            }
            .animation(.easeOut(duration: 0.2), value: starting)
    }
}

/// A spinner with what it's waiting for ("Checking the connection…"), for a row of a page or a
/// sheet, or the middle of an empty one. The caller shows it only once the work is slow (a
/// `Loaded`'s `slow`, or `whenSlow`): a row that came and went for quick work would make the rows
/// under it jump.
struct ProgressRow: View {
    var label: Text?
    var small = false

    init(_ label: LocalizedStringKey, small: Bool = false) {
        self.label = Text(label)
        self.small = small
    }

    /// Words worked out by the caller (a stage of a sign-in), or none.
    init(text: Text? = nil, small: Bool = false) {
        self.label = text
        self.small = small
    }

    var body: some View {
        HStack(spacing: 10) {
            ProgressView().controlSize(small ? .small : .regular)
            if let label { label.font(small ? .footnote : .body).foregroundStyle(Color.secondary) }
        }
        .frame(maxWidth: label == nil ? .infinity : nil, alignment: label == nil ? .center : .leading)
        .accessibilityElement(children: .combine)
    }
}

/// A small spinner for a fixed place that's there either way (a button's end, a section header,
/// a bar's corner), shown once `busy` has lasted a moment. Its room is kept meanwhile, unseen, so
/// nothing beside it moves when it comes or goes.
struct ProgressMark: View {
    var busy: Bool
    var label: LocalizedStringKey = "Loading"
    /// How long `busy` lasts before it shows: none where the caller's `busy` is itself already slow.
    var after: Duration = .milliseconds(300)
    var tint: Color?
    @State private var slow = false

    var body: some View {
        let shown = busy && slow
        ProgressView().controlSize(.small).tint(tint)
            .opacity(shown ? 1 : 0)
            .animation(.easeOut(duration: 0.15), value: shown)
            .accessibilityLabel(Text(label))
            .accessibilityHidden(!shown)
            .whenSlow(busy, $slow, after: after)
    }
}

/// A thin line across the top of a page, a stretch of it running along while it works. It's
/// laid over the page, never in its flow, so nothing moves when it comes or goes.
struct ProgressLine: View {
    var active: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        GeometryReader { proxy in
            if active {
                if reduceMotion {
                    Rectangle().fill(Color.urAccent.opacity(0.6))
                } else {
                    TimelineView(.animation) { context in
                        let period = 1.3
                        let phase = context.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: period) / period
                        let run = proxy.size.width * 0.35
                        Capsule().fill(Color.urAccent)
                            .frame(width: run, height: 2)
                            .offset(x: -run + (proxy.size.width + run) * phase)
                    }
                }
            }
        }
        .frame(height: 2)
        .background(Color.urAccent.opacity(active ? 0.15 : 0))
        .clipped()
        // Along the way the text goes: right to left in Arabic.
        .flipsForRightToLeftLayoutDirection(true)
        .opacity(active ? 1 : 0)
        .animation(.easeOut(duration: 0.2), value: active)
        .allowsHitTesting(false)
        .accessibilityElement()
        .accessibilityLabel(Text("Updating"))
        .accessibilityHidden(!active)
    }
}

private struct PageLoader<Value>: ViewModifier {
    @Environment(BudgetStore.self) private var store
    var name: String
    var scope: AnyHashable
    var version: AnyHashable
    var refresh: PageRefresh
    var attempt: Int
    @Binding var loaded: Loaded<Value>
    var instant: (@MainActor () -> Value?)?
    var load: @MainActor () async throws -> Value

    /// This page, apart from any other showing the same thing, and how many times it has
    /// appeared: with `.everyVisit`, a visit's value is current for that visit alone.
    @State private var instance = UUID()
    @State private var visits = 0

    private struct Run: Hashable {
        var ask: PageAsk
        var attempt: Int
    }

    private var keep: PageKeep { .shared }

    /// No animation at all, not even one the change that led here was made with: a first value,
    /// or a new scope's, is a page appearing, not a change to one.
    private static var still: Transaction {
        var transaction = Transaction(animation: nil)
        transaction.disablesAnimations = true
        return transaction
    }

    /// What it asked for as it went off screen (another tab came in front, a page was pushed over
    /// it): it waits with that until it's back (`PageLoad.asked`). Nil on screen.
    @State private var away: PageAsk?

    /// What it asks for on screen, on its `visits`th visit.
    private func live(visits: Int) -> PageAsk {
        // Hidden amounts are part of the scope (AmountPrivacy.scope): what was worked out with the
        // other setting is never shown, not even held while the page works it out again.
        PageAsk(owner: store.pageOwner, scope: AmountPrivacy.scope(scope),
                version: PageLoad.version(version, refresh: refresh, instance: instance, visits: visits))
    }

    private var ask: PageAsk { PageLoad.asked(live(visits: visits), away: away) }

    func body(content: Content) -> some View {
        let ask = ask
        content
            // In the same update as the change that asks: a frame with the last scope's value
            // under the new scope's labels is never drawn.
            .onChange(of: ask, initial: true) { _, ask in
                take(ask)
                // Off screen it followed another scope or budget: that's what it waits with now.
                if away != nil { away = ask }
            }
            .task(id: Run(ask: ask, attempt: attempt)) { await run(ask) }
            .onChange(of: loaded.stamp) { _, _ in PageLoad.keepShown(loaded, self.ask, name: name, keep: keep) }
            .whenSlow(loaded.running, Binding(get: { loaded.slow }, set: { loaded.slow = $0 }))
            .onAppear {
                keep.opened(name)
                var visits = visits
                if refresh == .everyVisit {
                    visits += 1
                    self.visits = visits
                }
                guard let waited = away else { return }
                away = nil
                // Before its first frame back, so it's drawn caught up wherever that's to be had.
                let now = live(visits: visits)
                if now != waited { comeBack(now) }
            }
            .onDisappear {
                keep.closed(name)
                away = ask
            }
    }

    private func take(_ ask: PageAsk) {
        // A value for another scope just shows, as a new page would; so does a page's first.
        withTransaction(Self.still) {
            PageLoad.take(&loaded, ask, name: name, keep: keep, instant: instant)
        }
    }

    private func comeBack(_ ask: PageAsk) {
        withTransaction(Self.still) {
            PageLoad.comeBack(&loaded, ask, name: name, keep: keep, instant: instant)
        }
    }

    private func run(_ ask: PageAsk) async {
        switch PageLoad.start(loaded, ask, name: name, keep: keep) {
        case .done:
            return
        case .kept(let value):
            settle(value, ask)
            return
        case .load:
            break
        }
        loaded.began()
        do {
            #if DEBUG
            // `-slowPages` makes every load take a while, to see what a slow one looks like.
            if PageWarm.slowForTesting { try await Task.sleep(for: .seconds(2)) }
            #endif
            let value = try await load()
            guard !Task.isCancelled, ask.owner == store.pageOwner else { return }
            settle(value, ask)
        } catch is CancellationError {
            // Thrown by the load itself when there's nothing to work from yet; a cancelled task
            // leaves things for the one that replaced it.
            if !Task.isCancelled { loaded.gaveUp(for: ask) }
        } catch {
            guard !Task.isCancelled else { return }
            withAnimation(.snappy) { loaded.failed(BudgetStore.readable(error), for: ask) }
        }
    }

    /// A new value moves into place over the one it replaces; a page's first value just shows.
    private func settle(_ value: Value, _ ask: PageAsk) {
        if loaded.value != nil {
            withAnimation(.snappy) { loaded.finished(value, for: ask) }
        } else {
            withTransaction(Self.still) { loaded.finished(value, for: ask) }
        }
    }
}

extension BudgetStore {
    /// The version of what's worked out from the budget as it stands: its snapshot, whether that
    /// snapshot's month figures are in (a calculation that failed has none), and the day.
    var pageVersion: DayVersion { DayVersion("\(version)|\(summary != nil)") }
}

// MARK: Working ahead

/// The main pages, worked out a moment after the budget or its month settles, so they open on
/// their content the first time too. Once per scope (`PageKeep.wantsWarming`), and again after an
/// edit for a page that has been on screen and waits behind another (`PageKeep.isBehind`), so it
/// comes back caught up. Never for a page that's on screen, and never in the way of the one that
/// is: it starts after a pause, one page at a time, and stops when the budget or month changes
/// (the tabs' `PageWarmer` starts it again).
@MainActor enum PageWarm {
    #if DEBUG
    static let slowForTesting = ProcessInfo.processInfo.arguments.contains("-slowPages")
    #endif

    struct Page {
        var name: String
        /// The scope and version the page asks for as the budget stands, so the page finds it
        /// kept for its very snapshot.
        var scope: AnyHashable
        var version: AnyHashable
        /// Worked out again after an edit once its page has been on screen. Not for a scope
        /// that's only a step away from the one the page shows.
        var catchesUp = true
        var load: @MainActor () async throws -> Any
    }

    /// The pages worth working out ahead, as the budget stands: Reports' overview, Accounts, the
    /// Transactions tab's register, Budget, then the overview's month before (its arrow back).
    /// Budget is there for after an edit made on another tab: another month's list is worked out
    /// on the spot as the month changes (BudgetView).
    static func pages(_ store: BudgetStore) -> [Page] {
        [reportsOverview(store), accounts(store), register(store), budget(store), reportsOverview(store, back: 1)].compactMap { $0 }
    }

    /// Waits `delay`, then works out each page in turn that wants it.
    static func run(_ pages: [Page], owner: String?, keep: PageKeep? = nil, after delay: Duration = .milliseconds(1500)) async {
        let keep = keep ?? .shared
        guard (try? await Task.sleep(for: delay)) != nil else { return }
        for var page in pages {
            guard !Task.isCancelled else { return }
            // Kept under the scope the page asks for, hidden amounts and all (AmountPrivacy.scope).
            let hidden = AmountPrivacy.shared.hidden
            page.scope = AmountPrivacy.scope(page.scope, hidden: hidden)
            let first = keep.wantsWarming(page.name, scope: page.scope, owner: owner)
            guard first || page.catchesUp && keep.isBehind(page.name, scope: page.scope, version: page.version, owner: owner) else { continue }
            if first { keep.warmedUp(page.name, scope: page.scope, owner: owner) }
            guard let value = try? await page.load(), !Task.isCancelled, hidden == AmountPrivacy.shared.hidden else { continue }
            // The page may have opened meanwhile and worked out its own.
            guard first ? !keep.holds(page.name, scope: page.scope, owner: owner) : !keep.isOpen(page.name) else { continue }
            keep.keep(page.name, scope: page.scope, version: page.version, owner: owner, value)
        }
    }
}
