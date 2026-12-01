import XCTest
@testable import UrBudget

final class JSONTests: XCTestCase {
    func testRoundTripKeepsIntegersBooleansAndUnknownFields() throws {
        let parsed = try JSON.parse(#"{"a":9007199254740993,"b":true,"c":1.5,"d":null,"e":[1,"x"],"f":{"g":"h"}}"#)
        XCTAssertEqual(parsed["a"], .int(9_007_199_254_740_993))
        XCTAssertEqual(parsed["b"], .bool(true))
        XCTAssertEqual(parsed["c"], .double(1.5))
        XCTAssertTrue(parsed["d"].isNull && parsed.has("d"))
        XCTAssertEqual(try JSON.parse(parsed.serialized()), parsed)
    }

    func testUpsertMergesFieldsIntoTheRecord() throws {
        var budget: JSON = ["accounts": [["id": "a", "name": "Old", "futureField": "kept"]]]
        try budget.upsertRecord("accounts", ["id": "a", "name": "New"])
        XCTAssertEqual(budget.rows("accounts").first?.text("name"), "New")
        XCTAssertEqual(budget.rows("accounts").first?.text("futureField"), "kept")
        XCTAssertThrowsError(try budget.upsertRecord("unknown", ["id": "x"]))
    }
}

final class CreditLimitTests: XCTestCase {
    /// A new card or loan starts with what's owed as debt, typed with a minus sign or without; an
    /// account being edited, or one that isn't a debt, keeps the sign typed.
    func testANewCardOrLoanStartsInDebtWhateverTheSign() {
        XCTAssertEqual(AccountTypes.openingBalance(30_000, type: "creditCard", new: true), -30_000)
        XCTAssertEqual(AccountTypes.openingBalance(-30_000, type: "creditCard", new: true), -30_000)
        XCTAssertEqual(AccountTypes.openingBalance(500_000, type: "mortgage", new: true), -500_000)
        XCTAssertEqual(AccountTypes.openingBalance(0, type: "creditCard", new: true), 0)
        XCTAssertEqual(AccountTypes.openingBalance(30_000, type: "creditCard", new: false), 30_000)
        XCTAssertEqual(AccountTypes.openingBalance(-30_000, type: "checking", new: true), -30_000)
        XCTAssertEqual(AccountTypes.openingBalance(30_000, type: "checking", new: true), 30_000)
    }

    func testCreditLeftIsTheLimitPlusTheBalance() {
        let card: JSON = ["id": "visa", "kind": "credit", "accountType": "creditCard", "creditLimit": 1_000_000]
        XCTAssertEqual(AccountTypes.creditLimit(card), 1_000_000)
        XCTAssertEqual(AccountTypes.creditLeft(card, balance: -154_500), 845_500)
        XCTAssertEqual(AccountTypes.creditLeft(card, balance: -1_100_000), -100_000, "Over the limit")
        XCTAssertNil(AccountTypes.creditLeft(["id": "visa", "kind": "credit"], balance: -154_500), "No limit, no credit left")
        XCTAssertNil(AccountTypes.creditLeft(["id": "checking", "kind": "cash", "creditLimit": 1_000_000], balance: 0), "Only credit accounts")
    }

    func testATypedLimitIsOptionalAndAboveZero() throws {
        Money.configure(budget: ["currency": "SAR"])
        XCTAssertEqual(try AccountTypes.parseCreditLimit("10,000"), 1_000_000)
        XCTAssertNil(try AccountTypes.parseCreditLimit(" "))
        XCTAssertThrowsError(try AccountTypes.parseCreditLimit("-500"))
        XCTAssertThrowsError(try AccountTypes.parseCreditLimit("0"))
    }

    func testTheLimitSurvivesSavingAndAnEditThatDoesNotKnowIt() throws {
        var budget = try JSON.parse(#"{"accounts":[{"id":"visa","name":"Visa","kind":"credit","accountType":"creditCard","openingBalance":0,"creditLimit":1000000,"futureField":"kept"}]}"#)
        budget = try JSON.parse(budget.serialized())
        XCTAssertEqual(budget.row("accounts", id: "visa")?["creditLimit"], .int(1_000_000))
        // The edit form's fields merge into the record, as Edit account saves them.
        try budget.upsertRecord("accounts", ["id": "visa", "name": "Visa card", "accountType": "creditCard", "note": "",
                                             "openingBalance": 0, "archived": false, "netWorth": true])
        budget = try JSON.parse(budget.serialized())
        let visa = try XCTUnwrap(budget.row("accounts", id: "visa"))
        XCTAssertEqual(visa.text("name"), "Visa card")
        XCTAssertEqual(AccountTypes.creditLimit(visa), 1_000_000)
        XCTAssertEqual(visa.text("futureField"), "kept")
        // A new limit replaces it; clearing the field removes the key and nothing else.
        AccountTypes.setCreditLimit(500_000, account: "visa", in: &budget)
        XCTAssertEqual(budget.row("accounts", id: "visa")?["creditLimit"], .int(500_000))
        AccountTypes.setCreditLimit(nil, account: "visa", in: &budget)
        XCTAssertEqual(budget.row("accounts", id: "visa")?.has("creditLimit"), false)
        XCTAssertEqual(budget.row("accounts", id: "visa")?.text("futureField"), "kept")
    }
}

final class MoneyTests: XCTestCase {
    func testFormatsAndParsesInTheBudgetsFormat() throws {
        Money.configure(budget: ["currency": "USD"])
        XCTAssertEqual(money(123_456, "USD"), "$1,234.56")
        XCTAssertEqual(money(-5, "USD"), "-$0.05")
        Money.configure(budget: ["currency": "SAR"])
        XCTAssertEqual(money(123_456, "SAR"), "1,234.56 SAR")
        XCTAssertEqual(try Money.parse("1,234.5"), 123_450)
        XCTAssertEqual(try Money.parse("-12"), -1200)
        XCTAssertThrowsError(try Money.parse("12.345"))
        XCTAssertEqual(Money.editable(-1234), "-12.34")
        XCTAssertEqual(Money.editable(5), "0.05")
    }

    func testDecimalCommaBudgets() throws {
        Money.configure(budget: ["currency": "EUR", "numberFormat": ["decimal": ",", "group": ".", "symbol": "after"]])
        XCTAssertEqual(money(123_456, "EUR"), "1.234,56 €")
        XCTAssertEqual(try Money.parse("1.234,56"), 123_456)
        Money.configure(budget: ["currency": "SAR"])
    }

    func testDoubleZeroTypesTwoZeros() {
        XCTAssertEqual(AmountPad.press(AmountPad.press("", "5"), "00"), "5.00")
        XCTAssertEqual(AmountPad.press("", "00"), "0.00")
        XCTAssertEqual(AmountPad.press("1.00 +", "00"), "1.00 + 0.00")
        let pad = PadState(1_250)
        pad.press("00")
        XCTAssertEqual(pad.cents, 0, "A seeded amount is replaced by the first digits, as by a single zero")
    }

    func testKeypadWorksSumsInCents() {
        var text = ""
        for key in ["1", "2", "3", "4", "+", "5", "0", "0", "×", "2"] { text = AmountPad.press(text, key) }
        XCTAssertEqual(text, "12.34 + 5.00 × 0.02")
        XCTAssertEqual(AmountPad.value(text), 1244)
        XCTAssertEqual(AmountPad.press("12.34", "⌫"), "1.23")
        XCTAssertEqual(AmountPad.value("10.00 ÷ 3.00"), 333)
        XCTAssertNil(AmountPad.value("10.00 ÷ 0.00"))
        XCTAssertNil(AmountPad.value("10.00 +"))
    }

    func testDates() {
        XCTAssertEqual(Dates.addMonths("2026-01", -1), "2025-12")
        XCTAssertEqual(Dates.monthBounds("2026-02").1, "2026-02-28")
        XCTAssertEqual(Dates.dayLabel("2026-10-21", monthFirst: true), "Wednesday, October 21, 2026")
        XCTAssertEqual(Dates.dayLabel("2026-10-21", monthFirst: false), "Wednesday, 21 October 2026")
    }
}

final class CategoryStatusTests: XCTestCase {
    func testStatusesFollowTheDesktopRules() {
        let category: JSON = ["id": "food", "target": 10_000]
        XCTAssertEqual(CategoryStatus(category: category, summary: ["available": -500, "assigned": 0], month: "2026-10").status, "negative")
        let short = CategoryStatus(category: category, summary: ["available": 2000, "assigned": 2000, "needed": 8000], month: "2026-10")
        XCTAssertEqual(short.status, "underfunded")
        XCTAssertEqual(short.targetWords(category: category, summary: ["available": 2000, "assigned": 2000], monthFirst: false)?.words, "more needed this month")
        XCTAssertEqual(CategoryStatus(category: [:], summary: ["available": 100], month: "2026-10").status, "positive")
        XCTAssertEqual(CategoryStatus(category: [:], summary: ["available": -100, "creditOverspending": 100], month: "2026-10").status, "credit")
    }
}

/// The Rust services are one per process, so every storage check shares one temporary library.
final class RepositoryTests: XCTestCase {
    func testBudgetsAreCalculatedSavedUndoneAndSearchedThroughTheSharedEngine() async throws {
        let repository = try await TestLibrary.repository()
        // Other tests share this library.
        let already = try await repository.listBudgets().count
        var snapshot = try await repository.create(name: "Tests", currency: "USD", sample: true)
        // A sample is marked as the desktop marks its own, so Budget offers the way back out of it.
        XCTAssertEqual(snapshot.budget?["sample"].isObject, true)
        let budget = try XCTUnwrap(snapshot.budget)
        let summary = try XCTUnwrap(snapshot.summary)
        let model = buildBudgetModel(budget: budget, summary: summary, month: snapshot.month)
        // The sample is the desktop's: a card's payment category, then three groups.
        XCTAssertEqual(model.groups.map(\.name), ["Credit Card Payments", "Essentials", "Everyday joys", "Saving for later"])
        XCTAssertEqual(model.groups[0].rows.map(\.payment), [true])
        XCTAssertEqual(model.groups.flatMap(\.rows).filter { $0.available < 0 }.map(\.name), ["Gifts"], "One category is overspent, to try covering")
        let groceries = try XCTUnwrap(model.groups[1].rows.first { $0.name == "Groceries" })

        snapshot = try await repository.command("workflow", ["action": ["type": "assignAmount", "month": .string(snapshot.month),
                                                                        "categoryId": .string(groceries.id), "amount": 70_000]])
        XCTAssertEqual(snapshot.summary?.rows("categories").first { $0.text("id") == groceries.id }?.long("assigned"), 70_000)
        snapshot = try await repository.undo()
        XCTAssertEqual(snapshot.summary?.rows("categories").first { $0.text("id") == groceries.id }?.long("assigned"), 180_000)

        let transaction: JSON = ["id": "tx", "date": .string(Dates.today), "accountId": "sample-checking", "payee": "Corner Cafe", "memo": "",
                                 "amount": -450, "status": "uncleared", "transferAccountId": .null, "transferStatus": .null,
                                 "splits": [["categoryId": .string(groceries.id), "amount": -450]]]
        snapshot = try await repository.command("saveTransaction", ["transaction": transaction, "through": .string(Dates.today)])
        XCTAssertEqual(RegisterIndex(budget: try XCTUnwrap(snapshot.budget)).matching(.init(search: "corner")).map(\.id), ["tx"])

        // An editor can't save over a record that changed after it opened.
        let opened = try XCTUnwrap(snapshot.budget?.row("transactions", id: "tx"))
        _ = try await repository.edit { try $0.upsertRecord("transactions", ["id": "tx", "memo": "changed elsewhere"]) }
        do {
            _ = try await repository.command("saveTransaction", ["transaction": transaction, "through": .string(Dates.today)], original: ("transactions", opened))
            XCTFail("A stale editor must not save")
        } catch {}

        // A record deleted after the form opened must not be resurrected by its stale Save.
        _ = try await repository.edit { $0["transactions"] = .array($0.rows("transactions").filter { $0.text("id") != "tx" }) }
        do {
            _ = try await repository.command("saveTransaction", ["transaction": transaction, "through": .string(Dates.today)], original: ("transactions", opened))
            XCTFail("A deleted transaction must stay deleted")
        } catch {}

        snapshot = try await repository.create(name: "Second", currency: "EUR", sample: false)
        let budgets = try await repository.listBudgets()
        XCTAssertEqual(budgets.count, already + 2)
        XCTAssertEqual(snapshot.budget?.has("sample"), false)
        snapshot = try await repository.open(id: try XCTUnwrap(budgets.first { $0.text("name") == "Tests" }).text("id"))
        XCTAssertEqual(snapshot.budget?.text("name"), "Tests")

        // A budget from the welcome screen starts in the chosen formats with its template's categories.
        // (The native runtime is one per process, so these share this test's library.)
        snapshot = try await repository.create(name: "Fresh", currency: "EUR", sample: false, template: BudgetTemplate.defaultID) { budget in
            budget["dateFormat"] = "dmy"
        }
        XCTAssertEqual(snapshot.budget?.text("dateFormat"), "dmy")
        XCTAssertEqual(snapshot.budget?.rows("categories").count, 16)

        // A backup opened from Files is added beside the open budget, not over it.
        let exported = await repository.exportData()
        snapshot = try await repository.importAsNew(try XCTUnwrap(exported))
        XCTAssertEqual(snapshot.budget?.text("name"), "Fresh")
        XCTAssertEqual(snapshot.budget?.rows("categories").count, 16)
        let library = try await repository.listBudgets()
        XCTAssertEqual(library.count, already + 4)
        do {
            _ = try await repository.importAsNew(Data(#"{"name":"not a backup"}"#.utf8))
            XCTFail("Only portable UrBudget backups open")
        } catch {}

        // Sync saves a downloaded change a moment before an edit: the edit is made again on that
        // version instead of failing with "Your budget changed while saving".
        try EngineEdits.elsewhere(["name": "Renamed on the desktop"], at: snapshot)
        snapshot = try await repository.edit { try $0.upsertRecord("categories", ["id": "after-sync", "name": "Added on the phone", "group": "Everyday", "target": 0]) }
        XCTAssertEqual(snapshot.budget?.text("name"), "Renamed on the desktop")
        XCTAssertNotNil(snapshot.budget?.row("categories", id: "after-sync"))
        // An editor that showed a record sync has since changed still refuses.
        let shown = try XCTUnwrap(snapshot.budget?.row("categories", id: "after-sync"))
        var renamed = shown
        renamed["name"] = "Renamed by sync"
        try EngineEdits.elsewhere(["categories": ["upsert": [renamed], "delete": []]], at: snapshot)
        do {
            _ = try await repository.command("workflow", ["action": ["type": "assignAmount", "month": .string(snapshot.month), "categoryId": "after-sync", "amount": 100]],
                                             original: ("categories", shown))
            XCTFail("An editor's record changed by sync must not be saved over")
        } catch {}

        // Everything works signed out: the status has the account and sync, and nothing to unlock.
        let status = try NativeCore.service("cloud_status")
        XCTAssertTrue(status.text("email").isEmpty)
        XCTAssertFalse(status["sync"]["unlocked"].bool)
        XCTAssertFalse(status.has("license"))
    }
}

final class SyncStandingTests: XCTestCase {
    private func standing(unlocked: Bool = true, enabled: Bool = true, syncing: Bool = false, pending: Bool = false, _ report: JSON?) -> SyncCoordinator.Standing {
        SyncCoordinator.standing(unlocked: unlocked, enabled: enabled, syncing: syncing, pending: pending, report: report)
    }

    /// What the ⋯ menu's sync line says, and when its button carries a dot (paused, or needing a decision).
    func testSyncSaysWhereItStands() {
        let synced: JSON = ["state": "ok", "budgets": [["state": "synced"]]]
        XCTAssertEqual(standing(synced), .synced)
        XCTAssertEqual(standing(nil), .idle)
        XCTAssertEqual(standing(syncing: true, synced), .syncing)
        XCTAssertEqual(standing(pending: true, synced), .waiting)
        XCTAssertEqual(standing(["state": "offline", "budgets": []]), .offline)
        XCTAssertEqual(standing(["state": "ok", "budgets": []]), .onDevice)
        XCTAssertEqual(standing(["state": "ok", "budgets": [["state": "local_only"]]]), .onDevice)
        XCTAssertEqual(standing(["state": "waiting", "budgets": []]), .waiting)
        // Paused: locked on this device, or the report says so.
        XCTAssertEqual(standing(unlocked: false, synced), .paused)
        XCTAssertEqual(standing(unlocked: false, enabled: true, nil), .paused)
        XCTAssertEqual(standing(unlocked: false, enabled: false, nil), .idle, "Sync never set up isn't paused")
        XCTAssertEqual(standing(["state": "ok", "budgets": [["state": "synced"], ["state": "locked"]]]), .paused)
        // Needing a decision comes before everything but a pause and a run under way.
        XCTAssertEqual(standing(["state": "ok", "budgets": [["state": "synced"], ["state": "conflict"]]]), .attention)
        XCTAssertEqual(standing(["state": "offline", "budgets": [["state": "deletion_conflict"]]]), .attention)
        XCTAssertEqual(standing(["state": "failed", "budgets": []]), .attention)
        XCTAssertEqual(standing(syncing: true, ["state": "ok", "budgets": [["state": "conflict"]]]), .syncing)
    }
}

final class SyncInvalidationTests: XCTestCase {
    func testLockedV2StillReconcilesButLegacyRequiresKey() {
        var status: JSON = ["email": "qa@example.test", "sync": ["protocol": 2, "unlocked": false]]
        XCTAssertTrue(syncCanReconcile(status))
        status["sync"]["protocol"] = 1
        XCTAssertFalse(syncCanReconcile(status))
        status["sync"]["unlocked"] = true
        XCTAssertTrue(syncCanReconcile(status))
        status["email"] = .null
        XCTAssertFalse(syncCanReconcile(status))
    }
    private let library: JSON = ["activeId": "current", "entries": [["id": "former", "path": "/former"], ["id": "current", "path": "/current"]]]
    func testTargetedChangesRespectTheIdentityAtCompletion() {
        let report: JSON = ["openChanged": true, "changedBudgets": [["id": "former", "revision": "next"]]]
        XCTAssertFalse(syncInvalidatesActive(report, library: library, identity: "/current", revision: "old"))
    }
    func testRevisionAndDeletionInvalidations() {
        let report: JSON = ["openChanged": false, "changedBudgets": [["id": "current", "revision": "next"]]]
        XCTAssertTrue(syncInvalidatesActive(report, library: library, identity: "/current", revision: "old"))
        XCTAssertFalse(syncInvalidatesActive(report, library: library, identity: "/current", revision: "next"))
        var empty = library
        empty["activeId"] = .null
        XCTAssertTrue(syncInvalidatesActive(["openChanged": false, "changedBudgets": []], library: empty, identity: "/current", revision: "next"))
    }
    func testLegacyFlagRequiresAbsentTargetedChanges() {
        XCTAssertTrue(syncInvalidatesActive(["openChanged": true], library: library, identity: "/current", revision: "old"))
        XCTAssertFalse(syncInvalidatesActive(["openChanged": true, "changedBudgets": []], library: library, identity: "/current", revision: "old"))
    }
    func testPersistentSyncRequiresAnEnabledV2Account() {
        var status: JSON = ["email": "qa@example.test", "sync": ["protocol": 2, "enabled": true, "unlocked": false]]
        XCTAssertTrue(syncBackgroundEligible(status))
        status["sync"]["enabled"] = false
        XCTAssertFalse(syncBackgroundEligible(status))
        status["sync"]["enabled"] = true
        status["sync"]["protocol"] = 1
        status["sync"]["unlocked"] = true
        XCTAssertFalse(syncBackgroundEligible(status))
        status["sync"]["protocol"] = 2
        status["email"] = .null
        XCTAssertFalse(syncBackgroundEligible(status))
    }
}

/// When the app asks the engine to count it as in use, and what it says it is (UsageCounts).
final class UsageCountsTests: XCTestCase {
    private let receipts = URL(fileURLWithPath: "/private/var/containers/Bundle/Application/Copy/UrBudget.app/StoreKit")

    func testItSaysWhereItCameFromAndNothingWhileOff() {
        let appStore = receipts.appendingPathComponent("receipt"), testFlight = receipts.appendingPathComponent("sandboxReceipt")
        XCTAssertEqual(UsageCounts.request(enabled: true, receipt: appStore, version: "1.0.1"), ["platform": "ios", "channel": "appstore", "version": "1.0.1"])
        XCTAssertEqual(UsageCounts.request(enabled: true, receipt: testFlight, version: "1.0.1")?["channel"], "testflight")
        XCTAssertEqual(UsageCounts.request(enabled: true, receipt: nil, version: "1.0.1")?["channel"], "appstore")
        XCTAssertNil(UsageCounts.request(enabled: false, receipt: appStore, version: "1.0.1"))
        XCTAssertNil(UsageCounts.request(enabled: false, receipt: testFlight, version: "1.0.1"))
    }

    /// The switch in Settings & data keeps its choice under this key, and is on until it's turned off.
    func testTheSwitchIsOnUntilItIsTurnedOff() throws {
        let suite = "UsageCountsTests"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defaults.removePersistentDomain(forName: suite)
        defer { defaults.removePersistentDomain(forName: suite) }
        XCTAssertTrue(UsageCounts.enabled(defaults))
        defaults.set(false, forKey: "usageCounts")
        XCTAssertFalse(UsageCounts.enabled(defaults))
        defaults.set(true, forKey: "usageCounts")
        XCTAssertTrue(UsageCounts.enabled(defaults))
    }
}

/// When the app asks for a rating (AppRating): after real use, once per version, as a saved form closes.
@MainActor
final class AppRatingTests: XCTestCase {
    func testItWaitsForRealUse() {
        let ready = { (days: Int, saves: Int, first: String?, asked: String?) in
            AppRating.ready(days: days, saves: saves, firstDay: first, today: "2026-12-01", askedVersion: asked, version: "1.0.1")
        }
        XCTAssertTrue(ready(5, 10, "2026-11-24", nil))
        XCTAssertFalse(ready(4, 10, "2026-11-24", nil), "fewer than five days of use")
        XCTAssertFalse(ready(5, 9, "2026-11-24", nil), "fewer than ten transactions saved")
        XCTAssertFalse(ready(5, 10, "2026-11-25", nil), "first opened under a week ago")
        XCTAssertFalse(ready(5, 10, nil, nil), "never opened")
        XCTAssertFalse(ready(5, 10, "2026-11-24", "1.0.1"), "already asked in this version")
        XCTAssertTrue(ready(5, 10, "2026-11-24", "1.0.0"), "asked in an earlier version")
    }

    func testItCountsDaysOnceEachAndAsksOnlyAsTheFormCloses() throws {
        let suite = "AppRatingTests"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defaults.removePersistentDomain(forName: suite)
        defer { defaults.removePersistentDomain(forName: suite) }
        let rating = AppRating(defaults: defaults)
        for day in ["2026-11-01", "2026-11-01", "2026-11-02", "2026-11-03", "2026-11-05", "2026-11-09"] { rating.opened(today: day) }
        XCTAssertEqual(defaults.integer(forKey: AppRating.Key.days), 5)
        XCTAssertEqual(defaults.string(forKey: AppRating.Key.firstDay), "2026-11-01")
        for _ in 0..<9 { rating.saved(closing: true, today: "2026-11-09", version: "1.0.1") }
        XCTAssertFalse(rating.due)
        rating.saved(closing: false, today: "2026-11-09", version: "1.0.1")
        XCTAssertFalse(rating.due, "Save & add another keeps the form open")
        rating.saved(closing: true, today: "2026-11-09", version: "1.0.1")
        XCTAssertTrue(rating.due)
        rating.due = false
        rating.saved(closing: true, today: "2026-11-10", version: "1.0.1")
        XCTAssertFalse(rating.due, "once per version")
    }
}

/// Settings' Send feedback row (AppFeedback): an email to support that names only the app and its version.
final class AppFeedbackTests: XCTestCase {
    func testItStartsAnEmailToSupportWithTheVersionInItsSubject() throws {
        let mail = AppFeedback.mail(version: "1.0.2")
        XCTAssertEqual(mail.scheme, "mailto")
        let parts = try XCTUnwrap(URLComponents(url: mail, resolvingAgainstBaseURL: false))
        XCTAssertEqual(parts.path, "support@urbudget.app")
        XCTAssertEqual(parts.queryItems, [URLQueryItem(name: "subject", value: "UrBudget feedback (iOS 1.0.2)")])
    }
}

/// The Arrange screen's model, as Android's (ArrangeModelTest): what it lists, what a drag or Move to group does, what Done saves.
final class ArrangementTests: XCTestCase {
    private let budget: JSON = [
        "categories": [
            ["id": "rent", "name": "Rent", "group": "Bills"], ["id": "gym", "name": "Gym", "group": "Bills", "hidden": true],
            ["id": "phone", "name": "Phone", "group": "Bills"], ["id": "food", "name": "Food", "group": "Everyday"], ["id": "fun", "name": "Fun", "group": "Wants"],
        ],
        "categoryOrder": ["phone", "rent", "gym", "fun", "food"],
        "groupOrder": ["Everyday", "Bills", "Kids", "Wants"],
    ]

    private func names(_ groups: [ArrangeGroup]) -> [String] { groups.map { "\($0.name): \($0.categories.map(\.id).joined(separator: ","))" } }

    func testItListsGroupsInOrderWithShownCategoriesAndEmptyGroups() {
        XCTAssertEqual(names(Arrangement.of(budget)), ["Everyday: food", "Bills: phone,rent", "Kids: ", "Wants: fun"])
    }

    func testACategoryDraggedPastAHeadingJoinsThatGroup() throws {
        let lines = Arrangement.lines(Arrangement.of(budget))
        XCTAssertEqual(lines.map(\.id), ["group:Everyday", "category:food", "group:Bills", "category:phone", "category:rent", "group:Kids", "group:Wants", "category:fun"])
        // A list's move puts rows before the destination: rent to just under Kids's heading.
        let down = try XCTUnwrap(Arrangement.moving(lines, from: [4], to: 6))
        XCTAssertEqual(names(Arrangement.groups(down)), ["Everyday: food", "Bills: phone", "Kids: rent", "Wants: fun"])
        let up = try XCTUnwrap(Arrangement.moving(lines, from: [7], to: 6))
        XCTAssertEqual(names(Arrangement.groups(up))[2], "Kids: fun")
    }

    func testOnlyCategoriesMoveAndNeverAboveTheFirstHeading() {
        let lines = Arrangement.lines(Arrangement.of(budget))
        XCTAssertNil(Arrangement.moving(lines, from: [1], to: 0))
        XCTAssertNil(Arrangement.moving(lines, from: [2], to: 5))
        XCTAssertNil(Arrangement.moving(lines, from: [3], to: 3))
    }

    func testMoveToGroupPutsTheSelectionAtTheEndAndCanMakeAGroup() {
        let groups = Arrangement.of(budget)
        XCTAssertEqual(names(Arrangement.moved(groups, ids: ["fun", "phone"], to: "Everyday")), ["Everyday: food,phone,fun", "Bills: rent", "Kids: ", "Wants: "])
        XCTAssertEqual(names(Arrangement.moved(groups, ids: ["rent"], to: "Subscriptions")).last, "Subscriptions: rent")
    }

    func testDoneSavesEveryGroupInOrder() {
        let action = Arrangement.action([ArrangeGroup(name: "Bills", categories: [ArrangeCategory(id: "rent", name: "Rent")]), ArrangeGroup(name: "Kids", categories: [])])
        XCTAssertEqual(action, ["type": "arrangeCategories", "groups": [["name": "Bills", "categories": ["rent"]], ["name": "Kids", "categories": []]]])
    }
}

/// Unassigned is decided by the money, as ledger::classify does: what comes in with no category is
/// income, marked or not. The SMS reader, the assistant and bank imports leave income unmarked.
final class UnassignedLineTests: XCTestCase {
    private let budget: JSON = [
        "accounts": [["id": "checking", "kind": "cash"], ["id": "card", "kind": "credit"], ["id": "loan", "kind": "tracking"]],
        "categories": [["id": "food", "name": "Groceries"]],
    ]

    private func tx(_ id: String, _ account: String, _ amount: Int64, category: String? = nil, transfer: String? = nil, unassigned: Bool? = nil) -> JSON {
        var split: JSON = ["amount": .int(amount), "categoryId": category.map { .string($0) } ?? .null]
        if let unassigned { split["unassigned"] = .bool(unassigned) }
        return ["id": .string(id), "date": "2026-10-10", "accountId": .string(account), "amount": .int(amount), "payee": "Shop",
                "transferAccountId": transfer.map { .string($0) } ?? .null, "splits": [split]]
    }

    private func unassigned(_ t: JSON) -> Bool { Uncategorized(budget: budget, today: "2026-10-21").unassigned(t, t.rows("splits")[0]) }

    func testIncomeWithNoCategoryIsUnassignedMarkedOrNot() {
        XCTAssertTrue(unassigned(tx("a", "checking", 500)))
        XCTAssertTrue(unassigned(tx("a", "checking", 500, unassigned: false)))
        XCTAssertTrue(unassigned(tx("a", "checking", -500, unassigned: true)), "money out taken from Unassigned on purpose")
        XCTAssertFalse(unassigned(tx("a", "checking", -500)), "spending that needs a category")
        XCTAssertFalse(unassigned(tx("a", "checking", 500, category: "food")))
        XCTAssertFalse(unassigned(tx("a", "checking", 500, transfer: "card")), "a move between budget accounts")
        XCTAssertFalse(unassigned(tx("a", "loan", 500)), "a tracking account's own line")
        XCTAssertTrue(unassigned(tx("a", "loan", -500, transfer: "checking")), "into the budget from tracking")
    }

    func testTheRegistersUnassignedFilterFindsUnmarkedIncome() {
        var b = budget
        b["transactions"] = [tx("salary", "checking", 300_000), tx("rta", "checking", -500, unassigned: true), tx("spent", "checking", -500)]
        let index = RegisterIndex(budget: b)
        XCTAssertEqual(Set(index.matching(.init(category: Unassigned)).map(\.id)), ["salary", "rta"])
        XCTAssertEqual(index.matching(.init(category: NeedsCategory)).map(\.id), ["spent"])
    }

    func testACategoryWinsOverAStaleMarkAndLaterSpendingNeedsOne() {
        var b = budget
        var later = tx("later", "checking", -500)
        later["date"] = "2999-01-01"
        // Categorized after being left to Unassigned by an older build: Groceries, not Unassigned.
        b["transactions"] = [tx("stale", "checking", -500, category: "food", unassigned: true), later]
        let index = RegisterIndex(budget: b)
        XCTAssertEqual(index.matching(.init(category: "food")).map(\.id), ["stale"])
        XCTAssertTrue(index.matching(.init(category: Unassigned)).isEmpty)
        // Dated later, it still needs a category, as the engine and the desktop say.
        XCTAssertEqual(index.matching(.init(category: NeedsCategory)).map(\.id), ["later"])
    }
}
