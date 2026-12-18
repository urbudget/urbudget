import CoreText
import SwiftUI
import UIKit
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
    func testWholeCurrenciesKeepExactAmountsAcrossFormatsAndKeypad() throws {
        defer { Money.configure(budget: ["currency": "SAR"]) }
        Money.configure(budget: ["currency": "VND", "numberFormat": ["decimal": ",", "group": ".", "symbol": "after"]])
        let dong = Money.currencySymbol("VND")
        // A6-F15: a no-break space keeps the symbol with its amount.
        XCTAssertEqual(money(-2_500_000, "VND"), "-25.000\u{00A0}\(dong)")
        XCTAssertEqual(money(0, "VND"), "0\u{00A0}\(dong)")
        XCTAssertEqual(money(2_500_050, "VND"), "25.000,50\u{00A0}\(dong)")
        XCTAssertEqual(money(2_500_000, "USD"), "25.000,00\u{00A0}$")
        XCTAssertEqual(Money.editable(-2_500_000), "-25000")
        XCTAssertEqual(Money.editable(500, isRate: true), "5,00")
        for amount: Int64 in [0, 1, -5, -2_500_000, 2_500_050, 1_000_000_000_000] {
            XCTAssertEqual(try Money.parse(Money.editable(amount)), amount)
        }
        let pad = PadState(2_500_000)
        for key in ["+", "1", "5", "0"] { pad.press(key) }
        XCTAssertEqual(pad.display, "25000 + 1,50")
        XCTAssertEqual(pad.cents, 2_500_150)
        Money.configure(budget: ["currency": "USD", "numberFormat": ["symbol": "none"]])
        XCTAssertEqual(money(123_400, "JPY"), "1,234")
        XCTAssertEqual(money(-100, "KRW"), "-1")
        XCTAssertEqual(money(123_400, "USD"), "1,234.00")
        XCTAssertEqual(Money.editable(123_400), "1234.00")
        XCTAssertEqual(money(Int64.min, "VND"), "-92,233,720,368,547,758.08")
    }

    func testFormatsAndParsesInTheBudgetsFormat() throws {
        Money.configure(budget: ["currency": "USD"])
        XCTAssertEqual(money(123_456, "USD"), "$1,234.56")
        // A6-F59: a word joiner keeps the minus with the symbol after it.
        XCTAssertEqual(money(-5, "USD"), "-\u{2060}$0.05")
        Money.configure(budget: ["currency": "SAR"])
        XCTAssertEqual(money(123_456, "SAR"), "1,234.56\u{00A0}SAR")
        XCTAssertEqual(try Money.parse("1,234.5"), 123_450)
        XCTAssertEqual(try Money.parse("-12"), -1200)
        XCTAssertThrowsError(try Money.parse("12.345"))
        XCTAssertEqual(Money.editable(-1234), "-12.34")
        XCTAssertEqual(Money.editable(5), "0.05")
    }

    func testDecimalCommaBudgets() throws {
        Money.configure(budget: ["currency": "EUR", "numberFormat": ["decimal": ",", "group": ".", "symbol": "after"]])
        XCTAssertEqual(money(123_456, "EUR"), "1.234,56\u{00A0}€")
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

    /// Days are read and written from their digits, not by a date formatter: every day must come
    /// out as the formatter has it, and nothing but a day written exactly so is one.
    func testDaysAreReadAndWrittenAsADateFormatterDoes() {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.calendar = Calendar(identifier: .gregorian)
        formatter.timeZone = TimeZone(identifier: "UTC")
        formatter.dateFormat = "yyyy-MM-dd"
        // Every day of 1896 to 2104 (leap centuries and not), and a day in each month of years far off.
        var date = formatter.date(from: "1896-01-01")!
        let end = formatter.date(from: "2105-01-01")!
        while date < end {
            let iso = formatter.string(from: date)
            XCTAssertEqual(Dates.day(iso), date, iso)
            XCTAssertEqual(Dates.iso(date), iso)
            XCTAssertEqual(Dates.iso(date.addingTimeInterval(86_399.5)), iso, "The day's last moment is still that day")
            date.addTimeInterval(86_400)
        }
        for year in [1600, 1601, 1700, 1899, 2400, 9999] {
            for month in 1...12 {
                for day in [1, 28] {
                    let iso = String(format: "%04d-%02d-%02d", year, month, day)
                    XCTAssertEqual(Dates.day(iso), formatter.date(from: iso), iso)
                    XCTAssertEqual(Dates.day(iso).map(Dates.iso), iso)
                }
            }
        }
        // Before 1600 the formatter still answers.
        XCTAssertEqual(Dates.day("1500-03-01"), formatter.date(from: "1500-03-01"))
        XCTAssertEqual(Dates.iso(formatter.date(from: "1500-03-01")!), "1500-03-01")
        XCTAssertEqual(Dates.day("2024-02-29").map(Dates.iso), "2024-02-29")
        for wrong in ["", "2026-02-29", "2100-02-29", "2026-13-01", "2026-00-10", "2026-04-31", "2026-10-00", "2026-1-05",
                      "2026/10/21", "2026-10-21T", " 2026-10-2", "٢٠٢٦-١٠-٢١", "2026-10-2a", "20261021", "2026-10"] {
            XCTAssertNil(Dates.day(wrong), wrong)
        }
        XCTAssertFalse(Dates.isMonth("2026-13"))
        XCTAssertEqual(Dates.addDays("2024-02-28", 2), "2024-03-01")
        XCTAssertEqual(Dates.addMonths("2026-12", 1), "2027-01")
    }
}

final class CategoryStatusTests: XCTestCase {
    func testCompactCategoryKeepsProgressAndOverspending() {
        let budget: JSON = ["currency": "USD", "categories": [
            ["id": "a", "group": "Home", "name": "Savings", "target": 10_000, "goal": ["goal_type": "TBD"]],
            ["id": "b", "group": "Home", "name": "Repairs"]
        ]]
        let summary: JSON = ["categories": [
            ["id": "a", "assigned": 2500, "available": 2500, "needed": 0, "targetProgress": 25, "availableIndicator": "progress"],
            ["id": "b", "available": -300, "availableIndicator": "cash"]
        ]]
        let rows = buildBudgetModel(budget: budget, summary: summary, month: "2026-10").groups.flatMap(\.rows)
        let partial = rows.first { $0.id == "a" }
        XCTAssertEqual(partial?.detail, "On track")
        XCTAssertEqual(partial?.progress, 25)
        XCTAssertEqual(partial?.needs, true)
        let overspent = rows.first { $0.id == "b" }
        XCTAssertEqual(overspent?.indicator, "cash")
        XCTAssertEqual(overspent?.needs, false)
    }

    func testMonthlyShareCanBeFundedWithMoreLeftToSave() {
        let category: JSON = ["target": 10_000, "goal": ["goal_type": "TBD"]]
        let s: JSON = ["assigned": 2500, "available": 2500, "needed": 0, "targetFundingRequired": 2500,
                       "targetFundingFunded": 2500, "targetProgress": 25, "availableIndicator": "progress"]
        let state = CategoryStatus(category: category, summary: s, month: "2026-10")
        XCTAssertEqual(state.progress, 25)
        XCTAssertEqual(state.status, "positive")
        XCTAssertEqual(state.targetWords(category: category, summary: s, monthFirst: false)?.words, "On track")
        let inactive = CategoryStatus(category: category, summary: ["availableIndicator": "none", "needed": 0], month: "2026-09")
        XCTAssertNil(inactive.progress)
        XCTAssertNil(inactive.targetWords(category: category, summary: nil, monthFirst: false))
    }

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
        // Request 35: Groceries and Dining out have subcategories, so it's made at schema 3, with no
        // upgrade to ask about.
        XCTAssertEqual(budget.long("schemaVersion"), 3)
        XCTAssertEqual(budget.rows("subcategories").map { $0.text("name") }, ["Fresh food", "Pantry", "Dinners", "Lunches"])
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
        let exported = try await repository.exportData()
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

/// When the app asks for a rating (AppRating): after real use, four months apart, as a saved form closes.
@MainActor
final class AppRatingTests: XCTestCase {
    func testItWaitsForRealUseAndFourMonthsBetweenAsks() {
        let ready = { (days: Int, saves: Int, asked: String?) in
            AppRating.ready(days: days, saves: saves, askedDay: asked, today: "2026-12-01")
        }
        XCTAssertTrue(ready(3, 5, nil))
        XCTAssertFalse(ready(2, 5, nil), "fewer than three days of use")
        XCTAssertFalse(ready(3, 4, nil), "fewer than five transactions saved")
        XCTAssertFalse(ready(3, 5, "2026-08-04"), "asked 119 days ago")
        XCTAssertTrue(ready(3, 5, "2026-08-03"), "asked 120 days ago")
        XCTAssertFalse(ready(3, 5, "soon"), "a day it can't read never asks")
    }

    func testItCountsDaysOnceEachAndAsksOnlyAsTheFormCloses() throws {
        let suite = "AppRatingTests"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defaults.removePersistentDomain(forName: suite)
        defer { defaults.removePersistentDomain(forName: suite) }
        let rating = AppRating(defaults: defaults)
        for day in ["2026-11-01", "2026-11-01", "2026-11-02", "2026-11-05"] { rating.opened(today: day) }
        XCTAssertEqual(defaults.integer(forKey: AppRating.Key.days), 3)
        for _ in 0..<4 { rating.saved(closing: true, today: "2026-11-05") }
        XCTAssertFalse(rating.due)
        rating.saved(closing: false, today: "2026-11-05")
        XCTAssertFalse(rating.due, "Save & add another keeps the form open")
        rating.saved(closing: true, today: "2026-11-05")
        XCTAssertTrue(rating.due)
        XCTAssertEqual(defaults.string(forKey: AppRating.Key.askedDay), "2026-11-05")
        rating.due = false
        rating.saved(closing: true, today: "2026-11-06")
        XCTAssertFalse(rating.due, "asked yesterday")
        rating.saved(closing: true, today: "2027-03-05")
        XCTAssertTrue(rating.due, "120 days on")
    }

    /// 1.0.8 and earlier kept the version they asked in, not the day.
    func testAnAskByAnEarlierVersionWaitsFourMonthsFromTheUpdate() throws {
        let suite = "AppRatingUpdateTests"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defaults.removePersistentDomain(forName: suite)
        defer { defaults.removePersistentDomain(forName: suite) }
        defaults.set("1.0.8", forKey: AppRating.Key.askedVersion)
        defaults.set(6, forKey: AppRating.Key.days)
        defaults.set(12, forKey: AppRating.Key.saves)
        let rating = AppRating(defaults: defaults)
        rating.opened(today: "2026-12-10")
        rating.saved(closing: true, today: "2026-12-10")
        XCTAssertFalse(rating.due)
        rating.opened(today: "2027-04-09")
        rating.saved(closing: true, today: "2027-04-09")
        XCTAssertTrue(rating.due, "120 days after the update")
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

/// Money back for spending, as the register and the editor read it from the budget
/// (crates/urbudget-core/src/reimburse.rs decides the same things for the engine).
final class ReimbursementsTests: XCTestCase {
    private func line(_ category: String?, _ amount: Int64, reimburses: String? = nil, transfer: String? = nil) -> JSON {
        var line: JSON = ["categoryId": JSON.text(orNull: category), "amount": .int(amount)]
        if let reimburses { line["reimburses"] = .string(reimburses) }
        if let transfer { line["transferAccountId"] = .string(transfer) }
        return line
    }

    private func transaction(_ id: String, _ account: String, _ amount: Int64, _ lines: [JSON], extra: JSON = [:]) -> JSON {
        var t: JSON = ["id": .string(id), "date": "2026-10-15", "accountId": .string(account), "payee": .string(id.capitalized),
                       "amount": .int(amount), "transferAccountId": .null, "splits": .array(lines)]
        for (key, value) in extra.object { t[key] = value }
        return t
    }

    private var budget: JSON {
        ["accounts": [["id": "cash", "name": "Cash", "kind": "cash"], ["id": "card", "name": "Card", "kind": "credit"],
                      ["id": "house", "name": "House", "kind": "tracking"], ["id": "aside", "name": "Aside", "kind": "cash", "onBudget": false]],
         "categories": [["id": "food", "name": "Food"], ["id": "travel", "name": "Travel"], ["id": "home", "name": "Home"]],
         "transactions": [
            transaction("dinner", "card", -12_000, [line("food", -12_000)]),
            transaction("taxi", "cash", -8_000, [line("travel", -8_000)]),
            transaction("lunch", "cash", -1_500, [line("food", -1_500)]),
            // Sam's share of dinner, then a payday that pays the taxi back in full in one of its lines.
            transaction("sam", "cash", 4_000, [line("food", 4_000, reimburses: "dinner")]),
            transaction("payday", "cash", 20_000, [line(nil, 12_000), line("travel", 8_000, reimburses: "taxi")]),
            // A line naming a transaction that's gone, and one naming its own transaction.
            transaction("orphan", "cash", 500, [line("food", 500, reimburses: "deleted")]),
            transaction("itself", "cash", -700, [line("food", -1_000), line("food", 300, reimburses: "itself")]),
            transaction("move", "cash", -2_000, [line(nil, -2_000)], extra: ["transferAccountId": "card"]),
            transaction("valuation", "house", -5_000, [line("home", -5_000)]),
            transaction("outside", "aside", -900, [line("food", -900)]),
            transaction("broker", "cash", -300, [line("food", -300)], extra: ["investment": ["kind": "fee"]]),
            transaction("opening", "card", -45_000, [line(nil, -45_000)], extra: ["startingBalance": true, "payee": "Starting Balance"]),
            transaction("pay", "cash", 9_000, [line(nil, 9_000)]),
         ]]
    }

    private func row(_ id: String) throws -> JSON { try XCTUnwrap(budget.row("transactions", id: id)) }

    func testStaleLinksOnOutflowsAndTransfersAreIgnored() {
        let expense = transaction("meal", "cash", -4000, [line("food", -4000)])
        let out = transaction("out", "cash", -4000, [line("food", -4000, reimburses: "meal")])
        let move = transaction("move", "cash", 4000, [line(nil, 4000, reimburses: "meal")],
                               extra: ["transferAccountId": "card"])
        var b = budget
        b["transactions"] = .array([expense, out, move])
        let index = Reimbursements(budget: b)
        XCTAssertNil(index.returned["meal"])
        XCTAssertFalse(index.isReimbursement(move))
        XCTAssertFalse(index.isReimbursement(out))
    }

    func testWhatHasComeBackIsTheSumOfTheLinesNamingIt() throws {
        let all = Reimbursements(budget: budget)
        XCTAssertEqual(all.returned["dinner"], 4_000)
        XCTAssertEqual(all.returned["taxi"], 8_000)
        XCTAssertNil(all.returned["deleted"], "A line naming spending that's gone counts for nothing")
        XCTAssertNil(all.returned["itself"], "A transaction's own line doesn't pay it back")
        XCTAssertNil(all.returned["lunch"])

        XCTAssertEqual(all.status(try row("dinner")), .partial(4_000), "Part of it, on a card: a card is a budget account")
        XCTAssertEqual(all.status(try row("taxi")), .full)
        XCTAssertEqual(all.status(try row("lunch")), Reimbursements.Status.none)
    }

    func testOnlySpendingFromABudgetAccountByThePersonCanComeBack() throws {
        let all = Reimbursements(budget: budget)
        for id in ["move", "valuation", "outside", "broker", "opening", "pay", "sam", "payday"] {
            XCTAssertNil(all.status(try row(id)), id)
            XCTAssertFalse(all.eligible(try row(id)), id)
        }
        // Money out that's only transfer lines spent nothing that can come back.
        let lines = transaction("split-move", "cash", -500, [line(nil, -500, transfer: "card")])
        XCTAssertEqual(Reimbursements.spent(lines), 0)
        XCTAssertFalse(all.eligible(lines))
        // A starting balance is the app's only when it's marked and named so.
        var named = try row("opening")
        named["startingBalance"] = false
        XCTAssertTrue(all.eligible(named))
        XCTAssertTrue(Reimbursements.writtenByApp(try row("opening")))
    }

    func testSpentIsTheMoneyOutLinesThatArentTransfers() throws {
        let mixed = transaction("mixed", "cash", -7_000, [line("food", -5_000), line(nil, -3_000, transfer: "card"), line("home", 1_000)])
        XCTAssertEqual(Reimbursements.spent(mixed), 5_000)
        XCTAssertEqual(Reimbursements.spent(try row("itself")), 1_000)
        XCTAssertEqual(Reimbursements.categories(mixed), ["food"])
        let split = transaction("split", "cash", -3_000, [line("food", -1_000), line("home", -1_000), line("food", -500), line(nil, -500)])
        XCTAssertEqual(Reimbursements.categories(split), ["food", "home", nil])
    }

    func testStatusByWhatCameBack() {
        XCTAssertEqual(Reimbursements.Status(spent: 100, reimbursed: 0), Reimbursements.Status.none)
        XCTAssertEqual(Reimbursements.Status(spent: 100, reimbursed: -5), Reimbursements.Status.none)
        XCTAssertEqual(Reimbursements.Status(spent: 100, reimbursed: 1), .partial(1))
        XCTAssertEqual(Reimbursements.Status(spent: 100, reimbursed: 99), .partial(99))
        XCTAssertEqual(Reimbursements.Status(spent: 100, reimbursed: 100), .full)
        XCTAssertEqual(Reimbursements.Status(spent: 100, reimbursed: 150), .full)
    }

    func testWhatADepositPaysBack() throws {
        let all = Reimbursements(budget: budget)
        let claim = transaction("claim", "cash", 9_000, [line("food", 3_000, reimburses: "dinner"), line("travel", 2_000, reimburses: "taxi"),
                                                         line("food", 1_000, reimburses: "dinner"), line(nil, 3_000), line("food", 0, reimburses: ""),
                                                         line("food", 500, reimburses: "deleted"), line("food", 500, reimburses: "move")])
        XCTAssertEqual(all.paysBack(claim), ["dinner", "taxi"], "Only spending that's there and can be paid back")
        XCTAssertTrue(all.isReimbursement(claim))
        XCTAssertFalse(all.isReimbursement(try row("pay")))
        XCTAssertFalse(all.isReimbursement(transaction("blank", "cash", 10, [line(nil, 10, reimburses: "")])))
        XCTAssertFalse(all.isReimbursement(try row("orphan")), "A link to spending that's gone is no reimbursement")
        XCTAssertFalse(all.isReimbursement(try row("itself")), "Nor is a link to its own transaction")
    }

    /// A link counts only while the spending it names is there and can be paid back: deleting it, or
    /// making it a transfer, leaves the deposit plain money in, and undoing that brings the link back.
    func testLinksToSpendingThatsGoneOrNoLongerPayableAreInert() throws {
        var deleted = budget
        try deleted.removeRecord("transactions", id: "dinner")
        let sam = try row("sam")
        XCTAssertFalse(Reimbursements(budget: deleted).isReimbursement(sam))
        XCTAssertTrue(Reimbursements(budget: budget).isReimbursement(sam), "The dinner back, the link counts again")
        XCTAssertEqual(RegisterIndex(budget: deleted).entries.first { $0.id == "sam" }?.reimbursement, false)
        XCTAssertTrue(Reimbursements.Links(budget: deleted, transaction: "sam").pays.isEmpty)

        var moved = budget
        var rows = moved["transactions"].array
        let taxi = try XCTUnwrap(rows.firstIndex { $0.text("id") == "taxi" })
        rows[taxi]["transferAccountId"] = "card"
        moved["transactions"] = .array(rows)
        let all = Reimbursements(budget: moved)
        let payday = try row("payday")
        XCTAssertEqual(all.paysBack(payday), [])
        XCTAssertFalse(all.isReimbursement(payday))
        XCTAssertNil(all.returned["taxi"])
        XCTAssertNil(all.status(rows[taxi]), "A transfer can't be reimbursed")
        XCTAssertEqual(RegisterIndex(budget: moved).entries.first { $0.id == "payday" }?.reimbursement, false)
        XCTAssertTrue(Reimbursements.Links(budget: moved, transaction: "payday").pays.isEmpty)
    }

    /// The register's index carries each row's money back, worked out once with it.
    func testTheRegisterIndexCarriesIt() {
        let index = RegisterIndex(budget: budget)
        let entries = Dictionary(uniqueKeysWithValues: index.entries.map { ($0.id, $0) })
        XCTAssertEqual(entries["dinner"]?.reimbursed, .partial(4_000))
        XCTAssertEqual(entries["taxi"]?.reimbursed, .full)
        XCTAssertEqual(entries["lunch"]?.reimbursed, Reimbursements.Status.none)
        XCTAssertNil(entries["move"]?.reimbursed)
        XCTAssertEqual(entries["sam"]?.reimbursement, true)
        XCTAssertEqual(entries["payday"]?.reimbursement, true)
        XCTAssertEqual(entries["pay"]?.reimbursement, false)
        XCTAssertEqual(entries["orphan"]?.reimbursement, false)
    }

    /// What the transaction editor shows: spending's status, a deposit's expenses.
    func testTheEditorsLinks() throws {
        let dinner = Reimbursements.Links(budget: budget, transaction: "dinner")
        XCTAssertEqual(dinner.status, .partial(4_000))
        XCTAssertEqual(dinner.spent, 12_000)
        XCTAssertTrue(dinner.pays.isEmpty)
        let payday = Reimbursements.Links(budget: budget, transaction: "payday")
        XCTAssertNil(payday.status)
        XCTAssertEqual(payday.pays.map(\.id), ["taxi"])
        XCTAssertEqual(payday.pays.first?.expense.text("payee"), "Taxi")
        XCTAssertTrue(Reimbursements.Links(budget: budget, transaction: "orphan").pays.isEmpty, "No row for spending that's gone")
        XCTAssertTrue(Reimbursements.Links(budget: budget, transaction: "itself").pays.isEmpty, "Its own line isn't another expense")
        XCTAssertNil(Reimbursements.Links(budget: budget, transaction: "gone").status)
    }
}

/// An account's register shows a transaction from that account's side. Its flag there is the one
/// Flag writes for that side, and the selection keeps to the rows the register lists.
final class RegisterSidesTests: XCTestCase {
    /// Spending, flagged in its own account.
    private let shop: JSON = ["id": "shop", "date": "2026-10-10", "accountId": "checking", "amount": .int(-500), "payee": "Shop", "flag": "red",
                              "transferAccountId": .null, "splits": [["amount": .int(-500), "categoryId": "food"]]]
    /// A transfer flagged from the account it goes to: its own side has none.
    private let move: JSON = ["id": "move", "date": "2026-10-11", "accountId": "checking", "amount": .int(-2_000), "payee": "", "flag": .null,
                              "transferAccountId": "savings", "transferSource": ["flag_color": "blue", "memo": "Rainyday"],
                              "splits": [["amount": .int(-2_000), "categoryId": .null]]]
    /// A split flagged in its own account, with a line that transfers to the card and was flagged
    /// from the card's register.
    private let split: JSON = ["id": "split", "date": "2026-10-12", "accountId": "checking", "amount": .int(-3_000), "payee": "Mixed", "flag": "green",
                               "transferAccountId": .null,
                               "splits": [["amount": .int(-1_000), "categoryId": "food"],
                                          ["amount": .int(-2_000), "categoryId": .null, "transferAccountId": "card",
                                           "transferSource": ["flag_color": "purple", "memo": "Vault"]]]]

    private var budget: JSON {
        ["accounts": [["id": "checking", "kind": "cash"], ["id": "savings", "kind": "cash"], ["id": "card", "kind": "credit"]],
         "categories": [["id": "food", "name": "Groceries"]],
         "transactions": .array([shop, move, split])]
    }

    func testAFlagIsReadFromTheSideFlagWritesItOn() {
        // Its own account, and the register of every account, show the transaction's own flag.
        XCTAssertEqual(registerFlag(shop, account: "checking"), "red")
        XCTAssertEqual(registerFlag(shop, account: ""), "red")
        XCTAssertEqual(registerFlag(move, account: "checking"), "")
        XCTAssertEqual(registerFlag(move, account: ""), "")
        // The account a transfer goes to has its own.
        XCTAssertEqual(registerFlag(move, account: "savings"), "blue")
        // So does the account a split's line transfers to.
        XCTAssertEqual(registerFlag(split, account: "checking"), "green")
        XCTAssertEqual(registerFlag(split, account: "card"), "purple")
        XCTAssertEqual(registerFlag(shop, account: "card"), "", "An account it isn't in has none")
    }

    func testSearchUsesTheVisibleMemoAndAmount() {
        let index = RegisterIndex(budget: budget)
        func found(_ account: String, _ text: String) -> [String] {
            index.matching(.init(account: account, search: text)).map(\.id)
        }
        XCTAssertEqual(found("savings", "Rainyday"), ["move"])
        XCTAssertEqual(found("card", "Vault \(Money.editable(2000))"), ["split"])
        XCTAssertEqual(found("card", Money.editable(3000)), [])
        XCTAssertEqual(found("checking", "Rainyday"), [])
    }

    func testAnAccountsFlagFilterFindsWhatItsRowsShow() {
        let index = RegisterIndex(budget: budget)
        func found(_ account: String, _ flag: String) -> Set<String> { Set(index.matching(.init(account: account, flag: flag)).map(\.id)) }
        let entries = Dictionary(uniqueKeysWithValues: index.entries.map { ($0.id, $0) })
        XCTAssertEqual(entries["move"]?.flag(for: "savings"), "blue")
        XCTAssertEqual(entries["move"]?.flag(for: "checking"), "")
        XCTAssertEqual(entries["split"]?.flag(for: "card"), "purple")
        XCTAssertEqual(entries["split"]?.flag(for: ""), "green")

        XCTAssertEqual(found("savings", "blue"), ["move"])
        XCTAssertEqual(found("savings", "__any"), ["move"])
        XCTAssertEqual(found("savings", "__none"), [])
        XCTAssertEqual(found("card", "purple"), ["split"])
        XCTAssertEqual(found("card", "green"), [], "The split's own flag is its own account's")
        XCTAssertEqual(found("checking", "__any"), ["shop", "split"])
        XCTAssertEqual(found("checking", "__none"), ["move"])
        XCTAssertEqual(found("checking", "blue"), [])
        // Every account's register goes by the transaction's own flag.
        XCTAssertEqual(found("", "__any"), ["shop", "split"])
        XCTAssertEqual(found("", "blue"), [])
    }

    func testASelectionKeepsToTheRowsListed() {
        let listed = ["a", "b", "c", "d"]
        XCTAssertEqual(TransactionsList.selection(["a", "c"], among: listed), ["a", "c"])
        // A search or a filter took a row out of the list: it's no longer picked.
        XCTAssertEqual(TransactionsList.selection(["a", "x", "d"], among: listed), ["a", "d"])
        XCTAssertEqual(TransactionsList.selection(["x", "y"], among: listed), [])
        XCTAssertEqual(TransactionsList.selection([], among: listed), [])
        XCTAssertEqual(TransactionsList.selection(["a"], among: [String]()), [])
    }

    /// A filter change picks its rows at once on a register of a few thousand, and a very long
    /// one works them out off the main thread.
    func testOnlyAVeryLongRegisterWaitsForItsRows() {
        XCTAssertTrue(TransactionsList.picksAtOnce(rows: 0))
        XCTAssertTrue(TransactionsList.picksAtOnce(rows: 3_000))
        XCTAssertTrue(TransactionsList.picksAtOnce(rows: TransactionsList.mostRowsPickedAtOnce))
        XCTAssertFalse(TransactionsList.picksAtOnce(rows: TransactionsList.mostRowsPickedAtOnce + 1))
        XCTAssertFalse(TransactionsList.picksAtOnce(rows: 20_000))
    }
}

/// Needs a category is the engine's one set (attention.rs `needsCategory`): the count Budget's
/// notice, the account badges and the register's drill-down all take. The search review's seven
/// measured cases, read through the same command the app calls, and the row label's line rule
/// agreeing with the set on every entered transaction (S04).
final class NeedsCategorySetTests: XCTestCase {
    private let today = "2026-12-17"

    private func budget(_ transactions: [JSON], savings: String = "cash", foodName: String = "Groceries") -> JSON {
        ["schemaVersion": 2, "name": "Test", "currency": "USD", "assignments": [],
         "accounts": [["id": "checking", "name": "Checking", "kind": "cash", "openingBalance": 100000, "archived": false],
                      ["id": "savings", "name": "Savings", "kind": .string(savings), "openingBalance": 0, "archived": false]],
         "categories": [["id": "food", "name": .string(foodName), "group": "Everyday", "target": 0]],
         "transactions": .array(transactions)]
    }

    private func small(date: String? = nil, category: JSON = .null, unassigned: Bool? = nil) -> JSON {
        var split: JSON = ["categoryId": category, "amount": -2000]
        if let unassigned { split["unassigned"] = .bool(unassigned) }
        return ["id": "small", "date": .string(date ?? today), "accountId": "checking", "payee": "Maple Market", "memo": "",
                "amount": -2000, "status": "cleared", "splits": [split]]
    }

    private let legs: JSON = ["id": "legs", "date": "2026-12-14", "accountId": "checking", "payee": "Move funds", "memo": "", "amount": -5000,
                              "status": "cleared", "splits": [["categoryId": .null, "amount": -2000, "transferAccountId": "savings", "transferStatus": "cleared"],
                                                              ["categoryId": .null, "amount": -3000, "transferAccountId": "savings", "transferStatus": "uncleared"]]]

    private func read(_ b: JSON) throws -> Uncategorized.Counts {
        Uncategorized.Counts(read: try NativeCore.engine("needsCategory", budget: b, params: ["asOfDate": .string(today)]))
    }

    func testTheSevenMeasuredCasesCountTheSameAsTheEngine() throws {
        var tracked = small()
        tracked["accountId"] = "savings"; tracked["amount"] = 2000; tracked["transferAccountId"] = "checking"; tracked["transferStatus"] = "cleared"
        tracked["splits"] = [["categoryId": .null, "amount": 2000]]
        let cases: [(String, JSON, Int)] = [
            ("the two-leg Checking → Savings move with a categorized purchase", budget([legs, small(date: "2026-12-05", category: "food")]), 0),
            ("only the two-leg move", budget([legs]), 0),
            ("an outflow from Checking recorded on a tracking account", budget([tracked], savings: "tracking"), 1),
            ("a placeholder named Uncategorized", budget([small(category: "food")], foodName: "Uncategorized"), 1),
            ("missing a category tomorrow", budget([small(date: "2026-12-18")]), 0),
            ("missing a category today", budget([small()]), 1),
            ("left for Unassigned on purpose", budget([small(unassigned: true)]), 0),
        ]
        for (name, b, expected) in cases {
            let set = try read(b)
            XCTAssertEqual(set.total, expected, name)
            XCTAssertEqual(set.day, today, name)
            // The row's label says so for exactly the transactions in the set.
            let rule = Uncategorized(budget: b, today: today)
            let labelled = b.rows("transactions").filter { rule.needs($0) }.map { $0.text("id") }
            XCTAssertEqual(labelled, set.ids, name)
            // What the drill-down opens: the chip, dated through the day.
            XCTAssertEqual(RegisterTarget.needsCategory(on: set.day), RegisterTarget(category: NeedsCategory, through: today), name)
        }
        // The tracking account's entry spends Checking: Checking's row carries the badge.
        let badges = AccountBadges(budget: cases[2].1, needs: try read(cases[2].1))
        XCTAssertEqual(badges.uncategorized, ["checking": 1])
        XCTAssertEqual(try read(cases[5].1).amount, 2000)
    }

    /// Every case of shared/fixtures/needs-category.json: the engine still gives its answer, and the
    /// row label's rule marks exactly its transactions and lines.
    func testTheRowLabelMarksExactlyTheEnginesSetInTheSharedCases() throws {
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "needs-category", withExtension: "json"))
        let fixture = try JSON.parse(Data(contentsOf: url))
        let day = fixture.text("asOfDate")
        var counts: [Int] = []
        for c in fixture.rows("cases") {
            let name = c.text("name"), b = c["budget"]
            let answer = try NativeCore.engine("needsCategory", budget: b, params: ["asOfDate": .string(day)])
            XCTAssertEqual(answer, c["read"], name)
            let set = Uncategorized.Counts(read: c["read"])
            counts.append(set.total)
            let rule = Uncategorized(budget: b, today: day)
            XCTAssertEqual(b.rows("transactions").filter { rule.needs($0) }.map { $0.text("id") }.sorted(), set.ids.sorted(), name)
            for t in b.rows("transactions") {
                let lines = c["read"].rows("transactions").first { $0.text("transactionId") == t.text("id") }?.rows("lines").map { Int($0.long("ordinal")) } ?? []
                XCTAssertEqual(t.rows("splits").enumerated().filter { rule.needs(t, $0.element) }.map(\.offset), lines, name)
            }
        }
        XCTAssertEqual(Array(counts.prefix(7)), [0, 0, 1, 1, 0, 1, 0])
    }

    func testAStartingBalanceNeverNeedsACategory() throws {
        var opening = small()
        opening["payee"] = "Starting Balance"; opening["startingBalance"] = true
        let b = budget([opening])
        XCTAssertEqual(try read(b).total, 0)
        XCTAssertFalse(Uncategorized(budget: b, today: today).needs(opening))
    }
}

/// Review area 6's iPhone and iPad fixes (Requests 35, 36): what can be checked without a screen.
final class VisualReviewFixesTests: XCTestCase {
    override func tearDown() {
        AmountPrivacy.shared.setHidden(false)
        super.tearDown()
    }

    /// A6-F1: in Arabic a path starts with a right-to-left mark, so the parent is drawn on the
    /// right and the path reads parent first, Latin names too; elsewhere it has none.
    func testAnArabicPathIsDrawnParentFirstFromTheRight() {
        XCTAssertFalse(subcategoryPath("Groceries", "Produce", rightToLeft: false).hasPrefix("\u{200F}"))
        XCTAssertFalse(subcategoryPath("Groceries", "Produce").hasPrefix("\u{200F}"), "The tests run in English")
        for (parent, child) in [("بقالة", "خضار"), ("Groceries", "Produce")] {
            let path = subcategoryPath(parent, child, rightToLeft: true)
            XCTAssertTrue(path.hasPrefix("\u{200F}"))
            let text = path as NSString
            let line = CTLineCreateWithAttributedString(NSAttributedString(string: path))
            let parentAt = CTLineGetOffsetForStringIndex(line, text.range(of: parent).location, nil)
            let childAt = CTLineGetOffsetForStringIndex(line, text.range(of: child).location, nil)
            XCTAssertGreaterThan(parentAt, childAt, "\(parent) is drawn right of \(child)")
        }
        XCTAssertTrue(pathIsRightToLeft(bundle: .main, locale: Locale(identifier: "ar")))
        XCTAssertFalse(pathIsRightToLeft(bundle: .main, locale: Locale(identifier: "en")))
    }

    /// A6-F15, A6-F59: an amount never breaks from its code or symbol, inside its digits, or after its sign.
    func testAnAmountKeepsItsPartsTogether() throws {
        XCTAssertEqual(CurrencyText.format(10_706, currency: "SAR", decimal: ".", group: ",", placement: "after", symbol: "SAR"), "107.06\u{00A0}SAR")
        XCTAssertEqual(CurrencyText.format(-188_300, currency: "USD", decimal: ".", group: ",", placement: "before", symbol: "$"), "-\u{2060}$1,883.00")
        XCTAssertEqual(CurrencyText.format(188_300, currency: "USD", decimal: ".", group: ",", placement: "before", symbol: "$"), "$1,883.00")
        XCTAssertEqual(CurrencyText.format(-5, currency: "CHF", decimal: ".", group: "'", placement: "before", symbol: "CHF"), "-\u{2060}CHF\u{00A0}0.05")
        XCTAssertEqual(CurrencyText.format(123_456, currency: "EUR", decimal: ",", group: " ", placement: "after", symbol: "€"), "1\u{00A0}234,56\u{00A0}€")
        XCTAssertEqual(CurrencyText.format(-123_456, currency: "", decimal: ".", group: ","), "-1,234.56")
        // A figure copied from the app reads back.
        Money.configure(budget: ["currency": "USD"])
        XCTAssertEqual(try Money.parse("-\u{2060}1,883.00"), -188_300)
    }

    /// A6-F14, A6-F95: names are listed as a sentence lists them; a change reads before, then after.
    func testListsAndChangesReadInTheAppsLanguage() {
        XCTAssertEqual(AppLanguage.list(["Rent"]), "Rent")
        XCTAssertEqual(AppLanguage.list(["Rent", "Salary"]), "Rent and Salary")
        XCTAssertTrue(AppLanguage.list(["Rent", "Salary", "Insurance"]).hasSuffix("Salary, and Insurance"))
        XCTAssertEqual(AppLanguage.change("$10.00", "$25.00"), "$10.00 → $25.00")
    }

    /// A6-F6, A6-F13, A6-F14: the close-account question names three schedules and counts the
    /// rest, and says how many loan plans use the account in a sentence, not "Loans: 2".
    func testAnAccountsImpactNamesAFewSchedulesAndCountsItsLoanPlans() {
        let names = ["Rent", "Salary", "Insurance", "Phone", "Gym"]
        XCTAssertEqual(EditReview.firstNames(names), ["Rent", "Salary", "Insurance", "2 more"])
        XCTAssertEqual(EditReview.firstNames(Array(names.prefix(4))), Array(names.prefix(4)), "One more is named, not counted")
        let budget: JSON = ["schedules": .array(names.enumerated().map { i, name in ["id": .string("s\(i)"), "transaction": ["payee": .string(name)]] })]
        let impact: JSON = ["schedules": .array((0..<5).map { .string("s\($0)") }),
                            "loans": [["loanAccountId": "car", "role": "source"], ["loanAccountId": "home", "role": "source"]]]
        let lines = EditReview.impactLines(impact, budget: budget)
        XCTAssertEqual(lines, [
            "Scheduled transactions that use this account stay as they are: \(AppLanguage.list(["Rent", "Salary", "Insurance", "2 more"])).",
            "2 loan payoff plans use this account.",
        ])
        XCTAssertFalse(lines.contains { $0.hasPrefix("Loans") })
        XCTAssertEqual(EditReview.impactLines(["loans": [["loanAccountId": "car", "role": "loan"]]], budget: budget),
                       ["1 loan payoff plan uses this account."])
    }

    /// A6-F12: a linked loan target whose date has passed says it's overdue, not "needed by".
    func testAPassedLoanDateIsWordedAsOverdue() {
        let due: JSON = ["date": "2026-11-28"]
        let words = CategoryStatus.neededWords(due: due, more: true, overdue: true, monthFirst: false)
        XCTAssertTrue(words.hasPrefix("more needed, overdue since "), words)
        XCTAssertFalse(words.contains(" by "))
        XCTAssertTrue(CategoryStatus.neededWords(due: due, more: false, overdue: true, monthFirst: false).hasPrefix("needed, overdue since "))
        XCTAssertTrue(CategoryStatus.neededWords(due: due, more: true, monthFirst: false).hasPrefix("more needed by "))
    }

    /// A6-F50, A6-F51: a transfer with no payee is named after the account at its other end from
    /// where it's seen, in Forecast as in the register.
    func testATransferIsNamedAfterItsOtherEnd() {
        let budget: JSON = ["accounts": [["id": "checking", "name": "Everyday Checking"], ["id": "car", "name": "Auto Loan", "kind": "tracking"]],
                            "schedules": [["id": "plan", "transaction": ["accountId": "checking", "transferAccountId": "car", "amount": -32_000]],
                                          ["id": "rent", "transaction": ["accountId": "checking", "payee": "Rent", "amount": -100_000]]]]
        let ctx = ReportMath.parseBudget(budget, today: "2026-12-17")
        XCTAssertEqual(ctx.transferTitle(schedule: "plan", from: "checking", amount: -32_000), transferLabel(amount: -32_000, "Auto Loan"))
        XCTAssertEqual(ctx.transferTitle(schedule: "plan", from: "car", amount: 32_000), transferLabel(amount: 32_000, "Everyday Checking"))
        XCTAssertEqual(ctx.transferTitle(schedule: "plan", from: "checking", amount: -32_000), "To: Auto Loan")
        XCTAssertNil(ctx.transferTitle(schedule: "rent", from: "checking", amount: -100_000))
        XCTAssertEqual(ctx.transferTitle(schedule: nil, peer: "car", from: "checking", amount: -500), "To: Auto Loan")
    }

    /// A6-F77: the Scheduled band says which masked figure comes in and which goes out.
    @MainActor
    func testTheScheduledBandLabelsItsMaskedFigures() {
        AmountPrivacy.shared.setHidden(false)
        XCTAssertEqual(TransactionsList.bandFigures(incoming: 540_000, outgoing: -38_700, currency: "USD"),
                       [Money.plus(540_000, currency: "USD"), AppLanguage.leftToRight(money(-38_700, "USD"))])
        AmountPrivacy.shared.setHidden(true)
        let hidden = TransactionsList.bandFigures(incoming: 540_000, outgoing: -38_700, currency: "USD")
        XCTAssertEqual(hidden, ["\(AmountPrivacy.mask) in", "\(AmountPrivacy.mask) out"])
        XCTAssertFalse(hidden.joined().contains { $0.isNumber }, "No figure shows while hidden")
        XCTAssertEqual(TransactionsList.bandFigures(incoming: 0, outgoing: -38_700, currency: "USD"), ["\(AmountPrivacy.mask) out"])
    }

    /// A6-F36: Compare debts left empty compares at the minimums together.
    @MainActor
    func testAnEmptyCompareAmountMeansTheMinimums() {
        XCTAssertTrue(LoanCompareView.atMinimums(""))
        XCTAssertTrue(LoanCompareView.atMinimums("  "))
        XCTAssertFalse(LoanCompareView.atMinimums("500"))
        XCTAssertEqual(LoanMath.plannerAmount(""), 0)
    }

    /// A6-F53: the Scheduled band's figures wrap at the largest text only between them, never
    /// inside one: not after a sign, nor between a mask and its "in" or "out".
    @MainActor
    func testTheScheduledBandWrapsBetweenItsFiguresOnly() {
        let font = UIFont.preferredFont(forTextStyle: .subheadline, compatibleWith: UITraitCollection(preferredContentSizeCategory: .accessibilityExtraLarge))
        AmountPrivacy.shared.setHidden(false)
        let shown = TransactionsList.bandFigures(incoming: 540_000, outgoing: -271_708, currency: "USD")
        AmountPrivacy.shared.setHidden(true)
        let masked = TransactionsList.bandFigures(incoming: 540_000, outgoing: -271_708, currency: "USD")
        AmountPrivacy.shared.setHidden(false)
        for figures in [shown, masked] {
            let line = "30 days: " + TransactionsList.bandLine(figures)
            let widest = figures.map { ($0 as NSString).size(withAttributes: [.font: font]).width }.max() ?? 0
            // From a column just wide enough for the widest figure to the whole line.
            for width in stride(from: widest + 12, through: widest * 3, by: 9) {
                let lines = Self.wrapped(line, width: width, font: font)
                for figure in figures {
                    let kept = TransactionsList.bandLine([figure])
                    XCTAssertTrue(lines.contains { $0.contains(kept) }, "\(figure) broken at \(width): \(lines)")
                }
            }
        }
    }

    /// The lines `text` wraps into at `width`, as Core Text breaks them.
    private static func wrapped(_ text: String, width: CGFloat, font: UIFont) -> [String] {
        let typesetter = CTTypesetterCreateWithAttributedString(NSAttributedString(string: text, attributes: [.font: font]))
        let string = text as NSString
        var lines: [String] = [], start = 0
        while start < string.length {
            let count = max(1, CTTypesetterSuggestLineBreak(typesetter, start, Double(width)))
            lines.append(string.substring(with: NSRange(location: start, length: count)))
            start += count
        }
        return lines
    }

    /// A6-F26: the bank review's menu shows the scheduled choice with its occurrence as the item's
    /// subtitle ("Rent · due 5 Jan 2027"), and ticks the choice made. A picker's items had no
    /// subtitle, so the name and date never showed in the menu.
    @MainActor
    func testTheScheduledChoiceNamesItsOccurrenceInTheMenu() throws {
        guard #available(iOS 17.4, *) else { throw XCTSkip("Opening a menu from code needs iOS 17.4") }
        let preview = try JSON.parse(#"""
        {"items":[{"id":"a","date":"2027-01-06","payee":"ACME","memo":"","amount":-9000,"duplicate":false,"candidateSet":0,
                   "suggestedAction":"new","matchReason":"noCandidates",
                   "scheduleLink":{"scheduleId":"rent","scheduledDate":"2027-01-05","payee":"Rent"}}],
         "candidateSets":[{"candidates":[],"previouslyMatchedCandidates":[],"candidateDetails":[],"transferCandidates":[],"transferSure":false}]}
        """#)
        let row = try XCTUnwrap(BankReview.prepare(rows: preview.rows("items"), budget: ["currency": "USD"], allowIdlessDuplicate: false,
                                                   candidateSets: preview["candidateSets"].array).first)
        let option = try XCTUnwrap(row.options.first { $0.id == "schedule" })
        var chosen: [String] = []
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 402, height: 874))
        let host = UIHostingController(rootView: BankReviewItem(row: row, decision: "new", enabled: true) { chosen.append($0) })
        window.rootViewController = host
        window.makeKeyAndVisible()
        defer { window.isHidden = true }
        host.view.layoutIfNeeded()
        func views(_ view: UIView) -> [UIView] { [view] + view.subviews.flatMap(views) }
        let button = try XCTUnwrap(views(host.view).compactMap { $0 as? UIButton }.first { $0.menu != nil }, "The choice is a menu")
        button.performPrimaryAction()
        defer { button.contextMenuInteraction?.dismissMenu() }
        func actions(_ element: UIMenuElement) -> [UIAction] {
            (element as? UIAction).map { [$0] } ?? (element as? UIMenu)?.children.flatMap(actions) ?? []
        }
        // The menu's items are made as it opens.
        let until = Date().addingTimeInterval(5)
        while actions(button.menu!).isEmpty && Date() < until { RunLoop.main.run(until: Date().addingTimeInterval(0.1)) }
        let items = actions(button.menu!)
        let schedule = try XCTUnwrap(items.first { $0.title == option.label }, "\(items.map(\.title))")
        XCTAssertEqual(schedule.subtitle, "Rent · due \(Money.date("2027-01-05"))")
        XCTAssertEqual(schedule.state, .off)
        XCTAssertEqual(items.filter { $0.state == .on }.map(\.title), [row.options.first { $0.id == "new" }?.label])
        XCTAssertEqual(items.map(\.title), row.options.map(\.label), "Every choice, in order")
        button.sendAction(schedule)
        XCTAssertEqual(chosen, ["schedule"])
    }
}
