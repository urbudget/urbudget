import XCTest
@testable import UrBudget

/// The pieces every page loads with (Core/PageKeep.swift, UI/PageLoading.swift): what's kept and
/// for which owner and scope, what a page holds while it loads, the loader's decisions, and the
/// pages worked out ahead.
@MainActor final class PageLoadingTests: XCTestCase {
    private func ask(_ scope: String = "", _ version: AnyHashable = AnyHashable(1), owner: String? = "a") -> PageAsk {
        PageAsk(owner: owner, scope: scope, version: version)
    }

    private func keep(owner: String? = "a") -> PageKeep {
        let keep = PageKeep()
        keep.follow(owner)
        return keep
    }

    // MARK: PageKeep

    func testSnapshotBackedRegisterDoesNotKeepAnIndexPerPastFilter() {
        let pages = keep()
        let register = RegisterShown(sections: [], awaiting: 0, schedules: [])
        pages.keep("register", scope: "all", version: 1, owner: "a", register)
        pages.keep("register", scope: "filtered", version: 1, owner: "a", register)
        XCTAssertEqual(pages.count("register"), 2)
        pages.keep("register", scope: "all", version: 2, owner: "a", register as Any)
        XCTAssertEqual(pages.count("register"), 1)
    }

    func testKeepsAValuePerScope() {
        let keep = keep()
        keep.keep("reports", scope: "2026-10", version: 3, owner: "a", "October")
        keep.keep("reports", scope: "2026-11", version: 4, owner: "a", "November")
        XCTAssertEqual(keep.kept("reports", scope: "2026-10", owner: "a", as: String.self)?.value, "October")
        XCTAssertEqual(keep.kept("reports", scope: "2026-10", owner: "a", as: String.self)?.version, 3)
        XCTAssertEqual(keep.kept("reports", scope: "2026-11", owner: "a", as: String.self)?.value, "November")
    }

    func testNeverGivesAnotherScopesValue() {
        let keep = keep()
        keep.keep("register", scope: "checking", version: 1, owner: "a", ["coffee"])
        XCTAssertNil(keep.kept("register", scope: "savings", owner: "a", as: [String].self))
        // Nor another page's under the same scope, nor a value of another type.
        XCTAssertNil(keep.kept("accounts", scope: "checking", owner: "a", as: [String].self))
        XCTAssertNil(keep.kept("register", scope: "checking", owner: "a", as: Int.self))
    }

    func testForgetsEverythingWhenAnotherOwnerComes() {
        let keep = keep()
        keep.keep("accounts", scope: "", version: 1, owner: "a", 42)
        keep.follow("b")
        XCTAssertNil(keep.kept("accounts", scope: "", owner: "b", as: Int.self))
        // Back to the first budget: what it had is gone too, not brought back.
        keep.follow("a")
        XCTAssertNil(keep.kept("accounts", scope: "", owner: "a", as: Int.self))
        // Closing the budget forgets as well.
        keep.keep("accounts", scope: "", version: 2, owner: "a", 7)
        keep.follow(nil)
        XCTAssertNil(keep.kept("accounts", scope: "", owner: nil, as: Int.self))
    }

    func testDropsAValueForAnOwnerNoLongerCurrent() {
        let keep = keep(owner: "b")
        // Worked out while "a" was open, arriving after "b" opened.
        keep.keep("accounts", scope: "", version: 1, owner: "a", 42)
        XCTAssertNil(keep.kept("accounts", scope: "", owner: "b", as: Int.self))
        XCTAssertNil(keep.kept("accounts", scope: "", owner: "a", as: Int.self))
    }

    func testKeepsOnlyTheMostRecentScopes() {
        let keep = PageKeep(depth: 2)
        keep.follow("a")
        for month in ["2026-09", "2026-10", "2026-11"] { keep.keep("budget", scope: month, version: 1, owner: "a", month) }
        XCTAssertNil(keep.kept("budget", scope: "2026-09", owner: "a", as: String.self))
        XCTAssertNotNil(keep.kept("budget", scope: "2026-10", owner: "a", as: String.self))
        // Keeping a scope again makes it the newest.
        keep.keep("budget", scope: "2026-10", version: 2, owner: "a", "again")
        keep.keep("budget", scope: "2026-12", version: 2, owner: "a", "2026-12")
        XCTAssertEqual(keep.kept("budget", scope: "2026-10", owner: "a", as: String.self)?.value, "again")
        XCTAssertNil(keep.kept("budget", scope: "2026-11", owner: "a", as: String.self))
    }

    /// Finding 10: work that's only reused at its own snapshot (a register's index, holding a copy
    /// of the whole budget) doesn't pile up, and a memory warning lets everything go.
    func testKeepsOnlyOneSnapshotsBasesAndPurges() {
        let keep = keep()
        keep.keep("register.base", scope: "checking", version: 1, owner: "a", "checking 1", onlyThisVersion: true)
        keep.keep("register.base", scope: "savings", version: 1, owner: "a", "savings 1", onlyThisVersion: true)
        keep.keep("register.base", scope: "checking", version: 2, owner: "a", "checking 2", onlyThisVersion: true)
        XCTAssertEqual(keep.count("register.base"), 1)
        XCTAssertNil(keep.kept("register.base", scope: "savings", owner: "a", as: String.self))
        keep.purge()
        XCTAssertEqual(keep.count("register.base"), 0)
        XCTAssertEqual(keep.owner, "a")
    }

    // MARK: Loaded

    func testAnotherScopeStartsFromNothingOrWhatsKeptForIt() {
        var loaded = Loaded<String>()
        loaded.ask(ask("checking"), kept: nil)
        loaded.finished("checking's rows", for: ask("checking"))
        XCTAssertEqual(loaded.value, "checking's rows")
        loaded.ask(ask("savings"), kept: nil)
        XCTAssertNil(loaded.value, "Checking's rows must not stand in for savings'")
        XCTAssertFalse(loaded.current)
        XCTAssertTrue(loaded.waiting)
        loaded.ask(ask("cash"), kept: PageKeep.Kept(value: "cash's rows", version: AnyHashable(1)))
        XCTAssertEqual(loaded.value, "cash's rows")
        XCTAssertTrue(loaded.current)
        XCTAssertFalse(loaded.running)
    }

    func testANewSnapshotHoldsTheValueUntilItsOwnArrives() {
        var loaded = Loaded<String>()
        loaded.ask(ask("", 1), kept: nil)
        XCTAssertFalse(loaded.finished("first", for: ask("", 1)), "A page's first value just shows")
        loaded.ask(ask("", 2), kept: nil)
        XCTAssertEqual(loaded.value, "first")
        XCTAssertFalse(loaded.current, "Held while the new snapshot's is worked out")
        loaded.began()
        XCTAssertTrue(loaded.held)
        XCTAssertTrue(loaded.finished("second", for: ask("", 2)), "A later value moves into place")
        XCTAssertTrue(loaded.current)
        XCTAssertFalse(loaded.held)
    }

    func testALateValueForAnotherScopeIsDropped() {
        var loaded = Loaded<String>()
        loaded.ask(ask("october"), kept: nil)
        loaded.ask(ask("november"), kept: nil)
        loaded.finished("october's", for: ask("october"))
        XCTAssertNil(loaded.value)
        loaded.finished("november's, old snapshot", for: ask("november", 0))
        XCTAssertNil(loaded.value)
    }

    /// Finding 2: held content is the page's again once the refresh fails or gives up.
    func testAFailedRefreshKeepsTheLastGoodValueAndLetsItGo() {
        var loaded = Loaded<String>()
        loaded.ask(ask("", 1), kept: nil)
        loaded.finished("good", for: ask("", 1))
        loaded.ask(ask("", 2), kept: nil)
        loaded.began()
        XCTAssertTrue(loaded.held)
        loaded.failed("Offline", for: ask("", 2))
        XCTAssertEqual(loaded.value, "good")
        XCTAssertEqual(loaded.error, "Offline")
        XCTAssertFalse(loaded.held, "Held content must take taps again after a failure")
        // Trying again with a value on screen keeps both until it's known how it went.
        loaded.ask(ask("", 3), kept: nil)
        loaded.began()
        XCTAssertEqual(loaded.error, "Offline")
        loaded.gaveUp(for: ask("", 3))
        XCTAssertFalse(loaded.held, "Nor after a load that had nothing to give")
        loaded.ask(ask("", 4), kept: nil)
        loaded.began()
        loaded.finished("better", for: ask("", 4))
        XCTAssertNil(loaded.error)
    }

    /// Finding 5: trying again with nothing on screen shows that something's happening.
    func testRetryingWithNothingOnScreenIsWaitingAgain() {
        var loaded = Loaded<String>()
        loaded.ask(ask(), kept: nil)
        loaded.began()
        loaded.failed("No figures", for: ask())
        XCTAssertFalse(loaded.waiting)
        loaded.began()
        XCTAssertNil(loaded.error)
        XCTAssertTrue(loaded.waiting, "The spinner's place while it's tried again")
        XCTAssertTrue(loaded.running)
    }

    func testAnErrorBelongsToItsScope() {
        var loaded = Loaded<String>()
        loaded.ask(ask("a"), kept: nil)
        loaded.failed("No figures", for: ask("a"))
        loaded.ask(ask("b"), kept: nil)
        XCTAssertNil(loaded.error)
        XCTAssertTrue(loaded.waiting)
    }

    /// Finding 13: a scope kept for its very snapshot shows no progress left from the last one.
    func testSlowIsResetForAnotherScope() {
        var loaded = Loaded<String>()
        loaded.ask(ask("a"), kept: nil)
        loaded.began()
        loaded.slow = true
        loaded.ask(ask("b"), kept: PageKeep.Kept(value: "b", version: AnyHashable(1)))
        XCTAssertFalse(loaded.slow)
        XCTAssertFalse(loaded.running)
        loaded.ask(ask("c"), kept: nil)
        XCTAssertFalse(loaded.slow, "Another scope's wait is measured afresh")
    }

    func testAPutValueIsCurrentAndCountsToBeKept() {
        var loaded = Loaded<String>()
        loaded.ask(ask(), kept: nil)
        let before = loaded.stamp
        loaded.put("connected")
        XCTAssertEqual(loaded.value, "connected")
        XCTAssertTrue(loaded.current)
        XCTAssertGreaterThan(loaded.stamp, before)
    }

    // MARK: The loader's decisions

    /// Finding 1: a page whose value a service answers reads it again on each visit, opening on
    /// what was kept meanwhile; a page whose version names its data doesn't.
    func testAServiceReadIsReadAgainEachVisit() {
        let keep = keep()
        let first = UUID(), second = UUID()
        let visit1 = PageLoad.version(AnyHashable(0), refresh: .everyVisit, instance: first, visits: 1)
        var shown = Loaded<String>()
        PageLoad.take(&shown, ask("", visit1), name: "bank.status", keep: keep)
        guard case .load = PageLoad.start(shown, ask("", visit1), name: "bank.status", keep: keep) else { return XCTFail("First visit loads") }
        shown.finished("connected", for: ask("", visit1))
        PageLoad.keepShown(shown, ask("", visit1), name: "bank.status", keep: keep)

        // The screen opened again: another page, its counter starting where the last one's did.
        let visit2 = PageLoad.version(AnyHashable(0), refresh: .everyVisit, instance: second, visits: 1)
        var reopened = Loaded<String>()
        PageLoad.take(&reopened, ask("", visit2), name: "bank.status", keep: keep)
        XCTAssertEqual(reopened.value, "connected", "Opens on what was kept")
        XCTAssertFalse(reopened.current, "…held, as it's read again")
        guard case .load = PageLoad.start(reopened, ask("", visit2), name: "bank.status", keep: keep) else { return XCTFail("Reads it again") }
        // The same page appearing again reads it again too.
        let again = PageLoad.version(AnyHashable(0), refresh: .everyVisit, instance: second, visits: 2)
        XCTAssertNotEqual(again, visit2)

        // A snapshot's value kept for its very version is simply shown.
        let snapshot = PageLoad.version(AnyHashable(7), refresh: .snapshot, instance: first, visits: 1)
        keep.keep("accounts", scope: "", version: snapshot, owner: "a", "balances")
        var accounts = Loaded<String>()
        PageLoad.take(&accounts, ask("", PageLoad.version(AnyHashable(7), refresh: .snapshot, instance: second, visits: 3)), name: "accounts", keep: keep)
        XCTAssertTrue(accounts.current)
    }

    /// Finding 3: another budget (or this one replaced whole) never shows the last one's value,
    /// even on a page that stays on screen.
    func testAnotherOwnerStartsFromNothing() {
        let keep = keep()
        var library = Loaded<String>()
        PageLoad.take(&library, ask("", 1, owner: "a"), name: "library", keep: keep)
        library.finished("A's backups", for: ask("", 1, owner: "a"))
        keep.follow("b")
        PageLoad.take(&library, ask("", 1, owner: "b"), name: "library", keep: keep)
        XCTAssertNil(library.value, "A's backups under B")
        guard case .load = PageLoad.start(library, ask("", 1, owner: "b"), name: "library", keep: keep) else { return XCTFail("B's are read") }
        // A's answer arriving late doesn't land on B's page.
        library.finished("A's, late", for: ask("", 1, owner: "a"))
        XCTAssertNil(library.value)
    }

    /// Finding 6: work done on the spot is only for a scope with nothing kept; one kept from an
    /// earlier snapshot is held instead, and worked out off the main thread.
    func testKeptBeatsWorkingItOutOnTheSpot() {
        let keep = keep()
        keep.keep("budget", scope: "2026-10", version: 1, owner: "a", "October, earlier")
        var instantRan = 0
        var shown = Loaded<String>()
        PageLoad.take(&shown, ask("2026-10", 2), name: "budget", keep: keep) { instantRan += 1; return "October, now" }
        XCTAssertEqual(shown.value, "October, earlier")
        XCTAssertEqual(instantRan, 0)
        PageLoad.take(&shown, ask("2026-11", 2), name: "budget", keep: keep) { instantRan += 1; return "November" }
        XCTAssertEqual(shown.value, "November")
        XCTAssertTrue(shown.current)
        XCTAssertEqual(instantRan, 1)
    }

    /// Finding 9: what depends on the day is another version tomorrow, held and worked out again.
    func testTheNextDayIsAnotherVersion() {
        XCTAssertNotEqual(DayVersion(5, today: "2026-11-30"), DayVersion(5, today: "2026-12-01"))
        let keep = keep()
        keep.keep("register", scope: "", version: DayVersion(5, today: "2026-11-30"), owner: "a", "yesterday's rows")
        var rows = Loaded<String>()
        let today = ask("", DayVersion(5, today: "2026-12-01"))
        PageLoad.take(&rows, today, name: "register", keep: keep)
        XCTAssertEqual(rows.value, "yesterday's rows")
        XCTAssertFalse(rows.current)
        guard case .load = PageLoad.start(rows, today, name: "register", keep: keep) else { return XCTFail("Worked out again for today") }
    }

    func testKeepsOnlyWhatsCurrentForItsOwner() {
        let keep = keep()
        var shown = Loaded<String>()
        PageLoad.take(&shown, ask("", 1), name: "payees", keep: keep)
        PageLoad.keepShown(shown, ask("", 1), name: "payees", keep: keep)
        XCTAssertFalse(keep.holds("payees", scope: "", owner: "a"), "Nothing to keep yet")
        shown.finished("payees", for: ask("", 1))
        PageLoad.keepShown(shown, ask("", 1, owner: "b"), name: "payees", keep: keep)
        XCTAssertFalse(keep.holds("payees", scope: "", owner: "a"), "Not under another owner's ask")
        PageLoad.keepShown(shown, ask("", 1), name: "payees", keep: keep)
        XCTAssertTrue(keep.holds("payees", scope: "", owner: "a"))
    }

    // MARK: What needs a category

    /// Counted once for a snapshot and its day, not again with each month's list: an edit, the
    /// next day and another budget are each counted afresh.
    func testWhatNeedsACategoryIsKeptForItsSnapshotAndDay() {
        let keep = keep()
        let key = NeedsCategoryKeep.Key(owner: "a", version: DayVersion(4, today: "2026-12-06"))
        XCTAssertNil(NeedsCategoryKeep.counts(key, keep: keep))
        NeedsCategoryKeep.keep(Uncategorized.Counts(total: 2, amount: 4_500), for: key, in: keep)
        XCTAssertEqual(NeedsCategoryKeep.counts(key, keep: keep), Uncategorized.Counts(total: 2, amount: 4_500))
        XCTAssertNil(NeedsCategoryKeep.counts(NeedsCategoryKeep.Key(owner: "a", version: DayVersion(5, today: "2026-12-06")), keep: keep), "An edit")
        XCTAssertNil(NeedsCategoryKeep.counts(NeedsCategoryKeep.Key(owner: "a", version: DayVersion(4, today: "2026-12-07")), keep: keep), "The next day")
        XCTAssertNil(NeedsCategoryKeep.counts(NeedsCategoryKeep.Key(owner: "b", version: DayVersion(4, today: "2026-12-06")), keep: keep), "Another budget")
        // The count after an edit takes the last one's place.
        let edited = NeedsCategoryKeep.Key(owner: "a", version: DayVersion(5, today: "2026-12-06"))
        NeedsCategoryKeep.keep(Uncategorized.Counts(total: 1, amount: 2_000), for: edited, in: keep)
        XCTAssertEqual(NeedsCategoryKeep.counts(edited, keep: keep)?.total, 1)
        XCTAssertNil(NeedsCategoryKeep.counts(key, keep: keep))
    }

    /// A month's list takes the engine's count it's given, and never counts the transactions
    /// itself: without one, it says nothing rather than a count of its own.
    func testAMonthsListTakesTheCountItIsGiven() {
        let budget: JSON = ["currency": "USD", "accounts": [["id": "checking", "kind": "cash"]],
                            "transactions": [["id": "t", "date": "2020-01-15", "accountId": "checking", "amount": -500, "splits": [["amount": -500]]]]]
        XCTAssertNil(buildBudgetModel(budget: budget, summary: [:], month: "2020-01").needsCategory)
        XCTAssertEqual(buildBudgetModel(budget: budget, summary: [:], month: "2020-01", needsCategory: Uncategorized.Counts(total: 7)).needsCategory?.total, 7)
    }

    // MARK: Approving what waits

    /// Finding 7: Approve all approves what waits in the budget as it stands, with transfers into
    /// the account counted in its register.
    func testWhatWaitsForApprovalIsReadFromTheBudget() {
        let budget: JSON = ["transactions": [
            ["id": "a", "accountId": "checking", "approved": false],
            ["id": "b", "accountId": "checking", "approved": true],
            ["id": "c", "accountId": "savings", "transferAccountId": "checking", "approved": false],
            ["id": "d", "accountId": "savings", "approved": false],
            ["id": "e", "accountId": "checking"],
        ]]
        XCTAssertEqual(RegisterIndex.awaitingApproval(in: budget, account: "checking"), ["a", "c"])
        XCTAssertEqual(RegisterIndex.awaitingApproval(in: budget), ["a", "c", "d"])
    }

    // MARK: Off screen

    func testAPageOffScreenWaitsWithTheSnapshotItAskedFor() {
        let away = ask("", 1)
        XCTAssertEqual(PageLoad.asked(ask("", 2), away: nil), ask("", 2), "On screen it asks for the budget as it stands")
        XCTAssertEqual(PageLoad.asked(ask("", 2), away: away), away, "An edit made elsewhere waits until the page is back")
        XCTAssertEqual(PageLoad.asked(ask("2026-12", 2), away: ask("2026-11", 1)), ask("2026-12", 2), "Another scope is followed at once")
        XCTAssertEqual(PageLoad.asked(ask("", 1, owner: "b"), away: away), ask("", 1, owner: "b"), "So is another budget")
    }

    func testAPageBackOnScreenShowsWhatWasWorkedOutMeanwhile() {
        let keep = keep()
        var shown = Loaded<String>()
        PageLoad.take(&shown, ask("", 1), name: "accounts", keep: keep)
        shown.finished("before", for: ask("", 1))
        // Worked out ahead, for the edit made while another tab was in front.
        keep.keep("accounts", scope: "", version: 2, owner: "a", "after")
        PageLoad.comeBack(&shown, ask("", 2), name: "accounts", keep: keep)
        XCTAssertEqual(shown.value, "after")
        XCTAssertTrue(shown.current)
        if case .done = PageLoad.start(shown, ask("", 2), name: "accounts", keep: keep) {} else { XCTFail("Nothing is left to load") }
    }

    func testAPageBackOnScreenWithNothingWorkedOutHoldsWhatItShowed() {
        let keep = keep()
        var instantRan = 0
        var shown = Loaded<String>()
        PageLoad.take(&shown, ask("", 1), name: "budget", keep: keep)
        shown.finished("before", for: ask("", 1))
        PageLoad.keepShown(shown, ask("", 1), name: "budget", keep: keep)
        PageLoad.comeBack(&shown, ask("", 2), name: "budget", keep: keep) { instantRan += 1; return "on the spot" }
        XCTAssertEqual(shown.value, "before")
        XCTAssertFalse(shown.current)
        XCTAssertEqual(instantRan, 0, "Held, and worked out off the main thread")
        if case .load = PageLoad.start(shown, ask("", 2), name: "budget", keep: keep) {} else { XCTFail("Its load works out the rest") }
    }

    // MARK: Working ahead

    private func page(_ name: String, scope: String, version: Int = 1, value: String, count: Counter,
                      during: (@MainActor () -> Void)? = nil) -> PageWarm.Page {
        PageWarm.Page(name: name, scope: scope, version: version) {
            count.calls += 1
            during?()
            return value
        }
    }

    @MainActor private final class Counter { var calls = 0 }

    func testWarmsOncePerScopeForThePagesVersion() async {
        let keep = keep()
        let count = Counter()
        await PageWarm.run([page("accounts", scope: "", version: 3, value: "warm", count: count)], owner: "a", keep: keep, after: .zero)
        XCTAssertEqual(keep.kept("accounts", scope: "", owner: "a", as: String.self)?.value, "warm")
        XCTAssertEqual(keep.kept("accounts", scope: "", owner: "a", as: String.self)?.version, 3, "Kept for the version the page asks for")
        await PageWarm.run([page("accounts", scope: "", version: 4, value: "again", count: count)], owner: "a", keep: keep, after: .zero)
        XCTAssertEqual(count.calls, 1)
        // Another scope of it is worked out in its turn.
        await PageWarm.run([page("accounts", scope: "other", value: "other", count: count)], owner: "a", keep: keep, after: .zero)
        XCTAssertEqual(count.calls, 2)
    }

    func testNeverWarmsAPageOnScreenOrOneAlreadyKept() async {
        let keep = keep()
        let count = Counter()
        keep.opened("reports")
        await PageWarm.run([page("reports", scope: "2026-11", value: "x", count: count)], owner: "a", keep: keep, after: .zero)
        XCTAssertEqual(count.calls, 0)
        keep.closed("reports")
        keep.keep("reports", scope: "2026-11", version: 1, owner: "a", "shown")
        await PageWarm.run([page("reports", scope: "2026-11", value: "x", count: count)], owner: "a", keep: keep, after: .zero)
        XCTAssertEqual(count.calls, 0)
        XCTAssertEqual(keep.kept("reports", scope: "2026-11", owner: "a", as: String.self)?.value, "shown")
    }

    func testStopsWhenCancelled() async {
        let keep = keep()
        let count = Counter()
        let task = Task { @MainActor in
            await PageWarm.run([page("accounts", scope: "", value: "x", count: count)], owner: "a", keep: keep, after: .milliseconds(200))
        }
        task.cancel()
        await task.value
        XCTAssertEqual(count.calls, 0)
        XCTAssertFalse(keep.holds("accounts", scope: "", owner: "a"))
    }

    func testAValueWorkedOutForABudgetClosedMeanwhileIsDropped() async {
        let keep = keep()
        let count = Counter()
        // Another budget opens while the page is being worked out for this one.
        let switching = page("accounts", scope: "", value: "A's balances", count: count) { keep.follow("b") }
        await PageWarm.run([switching], owner: "a", keep: keep, after: .zero)
        XCTAssertEqual(count.calls, 1, "It was worked out…")
        XCTAssertFalse(keep.holds("accounts", scope: "", owner: "b"), "…and never kept under the budget that opened")
        XCTAssertFalse(keep.holds("accounts", scope: "", owner: "a"))
    }

    func testAPageThatHasBeenOnScreenIsWorkedOutAgainAfterAnEdit() async {
        let keep = keep()
        let count = Counter()
        keep.opened("accounts")
        keep.keep("accounts", scope: "", version: 1, owner: "a", "shown")
        // On screen, it works out its own.
        await PageWarm.run([page("accounts", scope: "", version: 2, value: "ahead", count: count)], owner: "a", keep: keep, after: .zero)
        XCTAssertEqual(count.calls, 0)
        keep.closed("accounts")
        await PageWarm.run([page("accounts", scope: "", version: 2, value: "ahead", count: count)], owner: "a", keep: keep, after: .zero)
        XCTAssertEqual(count.calls, 1)
        XCTAssertEqual(keep.kept("accounts", scope: "", owner: "a", as: String.self)?.value, "ahead")
        XCTAssertEqual(keep.kept("accounts", scope: "", owner: "a", as: String.self)?.version, 2)
        // Caught up: not again for the same snapshot.
        await PageWarm.run([page("accounts", scope: "", version: 2, value: "ahead", count: count)], owner: "a", keep: keep, after: .zero)
        XCTAssertEqual(count.calls, 1)
        // Nor a scope that's only a step away from what the page shows.
        var step = page("accounts", scope: "", version: 3, value: "a step away", count: count)
        step.catchesUp = false
        await PageWarm.run([step], owner: "a", keep: keep, after: .zero)
        XCTAssertEqual(count.calls, 1)
    }

    func testAPageThatCameBackWhileItWasWorkedOutAgainKeepsItsOwn() async {
        let keep = keep()
        let count = Counter()
        keep.opened("accounts")
        keep.closed("accounts")
        keep.keep("accounts", scope: "", version: 1, owner: "a", "shown")
        let returning = page("accounts", scope: "", version: 2, value: "ahead", count: count) { keep.opened("accounts") }
        await PageWarm.run([returning], owner: "a", keep: keep, after: .zero)
        XCTAssertEqual(count.calls, 1)
        XCTAssertEqual(keep.kept("accounts", scope: "", owner: "a", as: String.self)?.value, "shown", "The page is working out its own")
    }
}
