import Foundation
#if canImport(UIKit)
import UIKit
#endif

/// A page whose rows reference a whole snapshot. Keep multiple scopes for the current
/// version only, including when the value comes from a type-erased background load.
protocol SnapshotBackedPage {}

/// What each page last showed, so going back to one opens on its content rather than on a blank
/// or a spinner (UI/PageLoading.swift). A value is kept under the page's name and its scope (the
/// month, the account, the filters it was worked out for) with the snapshot it came from:
///
/// - It's only ever given back for the same scope. Another month's or account's never stands in.
/// - It belongs to the open budget, as it has been since it was opened or last replaced whole
///   (`BudgetStore.pageOwner`). Another owner forgets everything, and a value that arrives for an
///   owner no longer current is dropped.
/// - A value from an earlier snapshot is still given back: the page shows it, held, while it works
///   out the new one in place.
///
/// The app's language is fixed while it runs (iOS starts the app again when it changes), so what's
/// kept needn't be told apart by language. Whatever depends on the day names it in its version
/// (`DayVersion`).
@MainActor final class PageKeep {
    static let shared = PageKeep()

    /// A value kept for a scope, and the snapshot (`version`) it was worked out from.
    struct Kept<Value> {
        var value: Value
        var version: AnyHashable
    }

    private struct Entry {
        var scope: AnyHashable
        var version: AnyHashable
        var value: Any
    }

    private struct Mark: Hashable {
        var name: String
        var scope: AnyHashable
    }

    /// The open budget (`BudgetStore.pageOwner`) everything kept belongs to.
    private(set) var owner: String?
    /// The most recent scopes of each page, newest first.
    private var entries: [String: [Entry]] = [:]
    private var warmed: Set<Mark> = []
    private var open: [String: Int] = [:]
    /// The pages that have been on screen for this owner.
    private var visited: Set<String> = []
    /// How many scopes of one page are kept: a few months, accounts or filters to step back to.
    private let depth: Int
    private var memoryWarnings: NSObjectProtocol?

    init(depth: Int = 8) {
        self.depth = depth
        #if canImport(UIKit)
        // What's kept is only a head start: when memory runs short it all goes, and pages work
        // their values out again as they open.
        memoryWarnings = NotificationCenter.default.addObserver(forName: UIApplication.didReceiveMemoryWarningNotification, object: nil,
                                                                queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.purge() }
        }
        #endif
    }

    /// Another budget was opened, the open one was replaced whole, or none is open: nothing kept
    /// for the last owner may show for this one.
    func follow(_ owner: String?) {
        guard owner != self.owner else { return }
        self.owner = owner
        entries = [:]
        warmed = []
        visited = []
    }

    /// Lets everything kept go, for the same owner (memory is short).
    func purge() {
        entries = [:]
    }

    /// The value kept for exactly this page and scope of the open budget, if any.
    func kept<Value>(_ name: String, scope: AnyHashable, owner: String?, as type: Value.Type = Value.self) -> Kept<Value>? {
        guard owner == self.owner, let entry = entries[name]?.first(where: { $0.scope == scope }),
              let value = entry.value as? Value else { return nil }
        return Kept(value: value, version: entry.version)
    }

    /// Keeps a page's value for its scope, unless it was worked out for an owner that's no longer
    /// current. `onlyThisVersion` lets the page's values from other snapshots go: work that's only
    /// ever reused for its own snapshot (a register's index) and holds a copy of the whole budget.
    func keep<Value>(_ name: String, scope: AnyHashable, version: AnyHashable, owner: String?, _ value: Value,
                     onlyThisVersion: Bool = false) {
        guard owner == self.owner else { return }
        var list = entries[name] ?? []
        let dropOlder = onlyThisVersion || value is any SnapshotBackedPage
        list.removeAll { $0.scope == scope || dropOlder && $0.version != version }
        list.insert(Entry(scope: scope, version: version, value: value), at: 0)
        entries[name] = Array(list.prefix(depth))
    }

    /// How many values a page has kept, for tests.
    func count(_ name: String) -> Int { entries[name]?.count ?? 0 }

    // MARK: Pages on screen, and working ahead

    /// A page that loads is on screen (`opened`) until it goes (`closed`); nothing works ahead for it meanwhile.
    func opened(_ name: String) {
        open[name, default: 0] += 1
        visited.insert(name)
    }
    func closed(_ name: String) { open[name] = max(0, (open[name] ?? 1) - 1) }
    func isOpen(_ name: String) -> Bool { (open[name] ?? 0) > 0 }

    /// Whether a page's scope is worth working out ahead: it isn't on screen, nothing is kept for
    /// it, and it hasn't been tried before for this owner. Once per scope: a later edit is caught
    /// up with when the page opens, over what's kept.
    func wantsWarming(_ name: String, scope: AnyHashable, owner: String?) -> Bool {
        owner == self.owner && !isOpen(name) && !warmed.contains(Mark(name: name, scope: scope))
            && !(entries[name]?.contains { $0.scope == scope } ?? false)
    }

    /// Whether a page that has been on screen, and isn't now, has fallen behind: what's kept for
    /// its scope is from another snapshot than `version`. It waits while it's away
    /// (`PageLoad.asked`); worked out again a moment after the budget settles (`PageWarm`), it
    /// comes back on the budget as it stands, with nothing left to catch up on in front of anyone.
    func isBehind(_ name: String, scope: AnyHashable, version: AnyHashable, owner: String?) -> Bool {
        owner == self.owner && visited.contains(name) && !isOpen(name)
            && (entries[name]?.contains { $0.scope == scope && $0.version != version } ?? false)
    }

    /// Notes that a scope was worked out ahead (or tried), so it isn't again for this owner.
    func warmedUp(_ name: String, scope: AnyHashable, owner: String?) {
        guard owner == self.owner else { return }
        warmed.insert(Mark(name: name, scope: scope))
    }

    /// Whether anything is kept for this page and scope, whatever its type.
    func holds(_ name: String, scope: AnyHashable, owner: String?) -> Bool {
        kept(name, scope: scope, owner: owner, as: Any.self) != nil
    }
}

/// A snapshot and the day it was worked out on, for what changes at midnight as well as with
/// the budget (what's due, what's in the future, a forecast from today).
struct DayVersion: Hashable {
    var version: AnyHashable
    var today: String

    init(_ version: some Hashable, today: String = Dates.today) {
        self.version = AnyHashable(version)
        self.today = today
    }
}

/// What a page asks for: whose (the open budget, `BudgetStore.pageOwner`), about what (`scope`),
/// and of which snapshot (`version`).
struct PageAsk: Hashable {
    var owner: String?
    var scope: AnyHashable
    var version: AnyHashable

    init(owner: String? = nil, scope: some Hashable, version: some Hashable) {
        self.owner = owner
        self.scope = AnyHashable(scope)
        self.version = AnyHashable(version)
    }

    /// The owner and scope together: what a value on screen must belong to.
    fileprivate var place: Place { Place(owner: owner, scope: scope) }

    fileprivate struct Place: Hashable {
        var owner: String?
        var scope: AnyHashable
    }
}

/// What a page shows of something it loads (`loadPage`, UI/PageLoading.swift): the value for its
/// scope, perhaps held from an earlier snapshot while the new one is worked out, and how that's going.
struct Loaded<Value> {
    /// What the page shows. Only ever for the owner and scope it asked for; perhaps from an
    /// earlier snapshot (`current` is false) while the new one is worked out.
    private(set) var value: Value?
    /// `value` is for the very snapshot asked for.
    private(set) var current = false
    /// The work has lasted long enough to show it (`pageProgress`, a spinner): quick work never does.
    var slow = false
    /// Why the last attempt for this scope failed. The last good value, if any, stays with it.
    private(set) var error: String?
    /// Work for what's asked is under way.
    private(set) var running = false
    /// Counts the values put here, so each is kept once it's shown.
    private(set) var stamp = 0
    private var place: PageAsk.Place?
    private(set) var version: AnyHashable?

    init() {}

    /// Nothing to show yet, nor a reason why: a first load, for the page's spinner.
    var waiting: Bool { value == nil && error == nil }

    /// A value from an earlier snapshot is on screen while the new one is worked out: it takes no
    /// taps (`heldStill`), as a tap would act on figures about to change. Once that work fails or
    /// gives up, the value is the page's again, with the error beside it.
    var held: Bool { value != nil && !current && running }

    /// The scope (without its owner) that the value on screen is for.
    var scope: AnyHashable? { place?.scope }

    /// What the page asks for now. Another owner or scope starts from what's kept for it, or
    /// from nothing, never from this one's value. The same scope at a new snapshot holds the
    /// value it has.
    mutating func ask(_ ask: PageAsk, kept: PageKeep.Kept<Value>?) {
        if ask.place != place {
            place = ask.place
            value = kept?.value
            error = nil
            current = kept != nil && kept?.version == ask.version
            // Whatever was under way, and how long it had taken, was for something else.
            running = false
            slow = false
            if current { stamp += 1 }
        } else if ask.version != version {
            current = false
        }
        version = ask.version
        if current {
            running = false
            slow = false
        }
    }

    /// Work for what's asked has started. With nothing on screen, an earlier failure's message
    /// gives way to the spinner meanwhile, so trying again shows that something's happening.
    mutating func began() {
        running = true
        if value == nil { error = nil }
    }

    /// A value worked out for what's asked. Returns whether it replaces one already on screen
    /// (and so should move into place, where a page's first value just shows).
    @discardableResult
    mutating func finished(_ value: Value, for ask: PageAsk) -> Bool {
        guard ask.place == place, ask.version == version else { return false }
        let replaces = self.value != nil
        self.value = value
        current = true
        error = nil
        running = false
        stamp += 1
        return replaces
    }

    /// The attempt for what's asked failed: the last good value, if any, stays, and is the
    /// page's again.
    mutating func failed(_ message: String, for ask: PageAsk) {
        guard ask.place == place, ask.version == version else { return }
        error = message
        running = false
    }

    /// The load had nothing to give this time (the budget isn't ready yet): what's shown stays,
    /// and nothing is said.
    mutating func gaveUp(for ask: PageAsk) {
        guard ask.place == place, ask.version == version else { return }
        running = false
    }

    /// A value an action brought back (a connection's new status), for the snapshot on screen.
    mutating func put(_ value: Value) {
        self.value = value
        current = true
        error = nil
        running = false
        stamp += 1
    }
}

/// The loader's decisions (`loadPage`), apart from SwiftUI so they can be tested.
@MainActor enum PageLoad {
    private struct Visit: Hashable {
        var version: AnyHashable
        var instance: UUID
        var visits: Int
    }

    /// The version a page asks for. With `.everyVisit` it also names the page (`instance`) and
    /// its visit, so what another page or an earlier visit kept is never this visit's: it shows,
    /// held, while it's read again.
    static func version(_ version: AnyHashable, refresh: PageRefresh, instance: UUID, visits: Int) -> AnyHashable {
        refresh == .everyVisit ? AnyHashable(Visit(version: version, instance: instance, visits: visits)) : version
    }

    /// What a page asks for: on screen, `live`. Off screen (`away` is what it asked for as it
    /// went), it waits with that while only the snapshot moves on: each edit made elsewhere would
    /// otherwise have it work its figures out and lay its whole list out again behind the page in
    /// use. Another budget or scope it still follows at once, so what it holds is never another's.
    static func asked(_ live: PageAsk, away: PageAsk?) -> PageAsk {
        guard let away, away.place == live.place else { return live }
        return away
    }

    /// A page back on screen, its budget changed behind it, catches up as one opening would: on
    /// what was worked out for this very snapshot while it was away (`PageWarm`), which just
    /// shows; else it holds what it showed while its load works out the rest.
    static func comeBack<Value>(_ loaded: inout Loaded<Value>, _ ask: PageAsk, name: String, keep: PageKeep,
                                instant: (@MainActor () -> Value?)? = nil) {
        take(&loaded, ask, name: name, keep: keep, instant: instant)
        if case .kept(let value) = start(loaded, ask, name: name, keep: keep) { loaded.finished(value, for: ask) }
    }

    /// What a page shows when it asks: kept for this very snapshot; else held from an earlier
    /// one; else worked out on the spot where that's cheap (`instant`); else nothing yet. Returns
    /// whether a value already on screen was replaced by another scope's.
    @discardableResult
    static func take<Value>(_ loaded: inout Loaded<Value>, _ ask: PageAsk, name: String, keep: PageKeep,
                            instant: (@MainActor () -> Value?)? = nil) -> Bool {
        let replacing = loaded.value != nil
        let sameScope = loaded.version != nil && loaded.scope == ask.scope && loaded.belongs(to: ask.owner)
        guard !sameScope else {
            loaded.ask(ask, kept: nil)
            return false
        }
        let kept: PageKeep.Kept<Value>? = keep.kept(name, scope: ask.scope, owner: ask.owner)
        if kept == nil, let instant, let value = instant() {
            loaded.ask(ask, kept: nil)
            loaded.finished(value, for: ask)
        } else {
            loaded.ask(ask, kept: kept)
        }
        return replacing && loaded.value != nil
    }

    /// How a page's load for what it asks starts.
    enum Start<Value> {
        /// What's on screen is already for this snapshot.
        case done
        /// Kept for this very snapshot (worked out ahead, or by this page in another place).
        case kept(Value)
        /// It has to be worked out.
        case load
    }

    static func start<Value>(_ loaded: Loaded<Value>, _ ask: PageAsk, name: String, keep: PageKeep) -> Start<Value> {
        guard loaded.scope == ask.scope, loaded.belongs(to: ask.owner), loaded.version == ask.version, !loaded.current else { return .done }
        if let kept: PageKeep.Kept<Value> = keep.kept(name, scope: ask.scope, owner: ask.owner), kept.version == ask.version {
            return .kept(kept.value)
        }
        return .load
    }

    /// Keeps what's on screen, when it's current, for the next time the page asks the same.
    static func keepShown<Value>(_ loaded: Loaded<Value>, _ ask: PageAsk, name: String, keep: PageKeep) {
        guard loaded.current, let value = loaded.value, loaded.scope == ask.scope, loaded.belongs(to: ask.owner),
              let version = loaded.version else { return }
        keep.keep(name, scope: ask.scope, version: version, owner: ask.owner, value)
    }
}

private extension Loaded {
    func belongs(to owner: String?) -> Bool { place?.owner == owner }
}
