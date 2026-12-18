import XCTest
@testable import UrBudget

/// The engine's services open one library folder per process, so every test that needs the real
/// store shares this one (and each creates the budgets it works on).
enum TestLibrary {
    static let folder: URL = {
        let temporary = FileManager.default.temporaryDirectory
        // What earlier runs on this simulator left behind.
        for old in (try? FileManager.default.contentsOfDirectory(at: temporary, includingPropertiesForKeys: nil)) ?? []
            where old.lastPathComponent.hasPrefix("urbudget-tests-") { try? FileManager.default.removeItem(at: old) }
        return temporary.appendingPathComponent("urbudget-tests-\(UUID().uuidString)")
    }()

    static func repository() async throws -> BudgetRepository {
        let repository = BudgetRepository(folder: folder)
        _ = try await repository.start()
        return repository
    }

    /// The sample as it was before it had subcategories (Request 35): schema 2, no subcategories and
    /// no labels, for the tests of a budget's first newer-format change, which asks nothing since
    /// 19 Dec 2026. Today's sample is made at schema 3.
    static let olderSample: @Sendable (inout JSON) -> Void = { budget in
        budget["schemaVersion"] = 2
        budget.remove("subcategories")
        budget["transactions"] = .array(budget.rows("transactions").map { transaction in
            var transaction = transaction
            transaction["splits"] = .array(transaction.rows("splits").map { split in
                var split = split
                split.remove("subcategoryId")
                return split
            })
            return transaction
        })
    }
    /// New budgets start in the newer format (budget schema 3), the owner's decision of 19 Dec 2026.
    static let newerFormat: @Sendable (inout JSON) -> Void = { $0["schemaVersion"] = 3 }
}

/// What sync does to the open budget behind the app's back: a commit the repository hasn't seen.
enum EngineEdits {
    static func elsewhere(_ patch: JSON, at snapshot: BudgetSnapshot) throws {
        _ = try NativeCore.service("edit_budget", ["steps": [["patch": patch]], "expectedToken": .string(snapshot.revision),
                                                   "month": .string(snapshot.month), "asOfMonth": .string(Dates.currentMonth)])
    }

    /// The rows as stored, heavy extras and all.
    static func stored() throws -> JSON { try NativeCore.service("saved_budget")["budget"] }
}

final class BudgetPatchTests: XCTestCase {
    private func cases() throws -> [JSON] {
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "patch-cases", withExtension: "json"))
        return try JSON.parse(Data(contentsOf: url)).array
    }

    /// shared/fixtures/patch-cases.json, the cases Rust, Kotlin and TypeScript apply too.
    func testTheCasesEveryClientShares() throws {
        let cases = try cases()
        XCTAssertGreaterThan(cases.count, 10)
        for item in cases {
            XCTAssertEqual(BudgetPatch.apply(item["patch"], to: item["before"]), item["after"], item.text("name"))
        }
    }

    func testAnEmptyPatchGivesTheBudgetBack() throws {
        let before = try XCTUnwrap(cases().first)["before"]
        XCTAssertEqual(BudgetPatch.apply([:], to: before), before)
        XCTAssertEqual(BudgetPatch.diff(from: before, to: before), [:])
    }

    /// A diff made here, applied here, gives the edited budget, for every shared case.
    func testADiffAppliedIsTheEditedBudget() throws {
        for item in try cases() {
            let (before, after) = (item["before"], item["after"])
            let patch = BudgetPatch.diff(from: before, to: after)
            XCTAssertTrue(BudgetPatch.same(BudgetPatch.apply(patch, to: before), after), item.text("name"))
        }
    }

    func testADiffNamesOnlyWhatChanged() throws {
        let before: JSON = ["schemaVersion": 2, "name": "Home", "currency": "SAR",
                            "accounts": [["id": "cash", "name": "Cash"]],
                            "categories": [["id": "food", "name": "Food"], ["id": "rent", "name": "Rent"]],
                            "transactions": [["id": "t1", "memo": ""], ["id": "t2", "memo": ""], ["id": "t3", "memo": ""]],
                            "assignments": [["month": "2026-10", "categoryId": "food", "amount": 100]],
                            "payees": [["id": "p1", "name": "Shop"]], "dateFormat": "dmy", "sample": [:]]
        var after = before
        try after.upsertRecord("transactions", ["id": "t2", "memo": "Changed"])
        try after.upsertRecord("transactions", ["id": "t4", "memo": "New"])
        try after.removeRecord("transactions", id: "t1")
        after["categories"] = [["id": "rent", "name": "Rent"], ["id": "food", "name": "Food"]]
        after["assignments"] = [["month": "2026-10", "categoryId": "food", "amount": 250], ["month": "2026-11", "categoryId": "rent", "amount": 5]]
        after["dateFormat"] = "mdy"
        after.remove("sample")

        let patch = BudgetPatch.diff(from: before, to: after)
        XCTAssertEqual(Set(patch.keys), ["transactions", "categories", "assignments", "extras"], "Accounts and the budget's own fields didn't change")
        XCTAssertEqual(patch["transactions"]["upsert"].array.map { $0.text("id") }, ["t2", "t4"])
        XCTAssertEqual(patch["transactions"]["delete"], ["t1"])
        XCTAssertFalse(patch["transactions"].has("order"), "Survivors in place and a new record last need no order")
        XCTAssertEqual(patch["categories"]["upsert"], [])
        XCTAssertEqual(patch["categories"]["order"], ["rent", "food"])
        XCTAssertEqual(patch["assignments"]["upsert"].array.count, 2)
        XCTAssertEqual(patch["extras"]["set"], ["dateFormat": "mdy"], "Payees are untouched, so they don't travel")
        XCTAssertEqual(patch["extras"]["delete"], ["sample"])
        XCTAssertEqual(BudgetPatch.apply(patch, to: before), after)
    }

    func testSameIgnoresTheOrderOfAssignmentsOnly() throws {
        let before = try XCTUnwrap(cases().first)["before"]
        var shuffled = before
        shuffled["assignments"] = .array(before["assignments"].array.reversed())
        XCTAssertTrue(BudgetPatch.same(before, shuffled))
        var moved = before
        moved["transactions"] = .array(before["transactions"].array.reversed())
        XCTAssertFalse(BudgetPatch.same(before, moved))
    }
}

/// Edits run in the store (`edit_budget`), and the app patches its own light copy with the reply.
final class EngineEditTests: XCTestCase {
    private var repository: BudgetRepository!

    override func setUp() async throws { repository = try await TestLibrary.repository() }

    private var category = ""

    /// A sample budget of this test's own, opened.
    private func sample(_ name: String) async throws -> BudgetSnapshot {
        let snapshot = try await repository.create(name: name, currency: "USD", sample: true)
        category = try XCTUnwrap(snapshot.budget?.rows("categories").first { $0.text("name") == "Groceries" }).text("id")
        return snapshot
    }

    private func transaction(_ id: String, memo: String = "", amount: Int64 = -450) -> JSON {
        ["id": .string(id), "date": .string(Dates.today), "accountId": "sample-checking", "payee": "Corner Cafe", "memo": .string(memo),
         "amount": .int(amount), "status": "uncleared", "transferAccountId": .null, "transferStatus": .null,
         "splits": [["categoryId": .string(category), "amount": .int(amount)]]]
    }

    /// The app's copy after every kind of change is what a fresh load of the store gives.
    func testThePatchedCopyIsWhatTheStoreHolds() async throws {
        var snapshot = try await sample("Edits")
        let groceries = category
        let created = snapshot.revision

        // A command.
        snapshot = try await repository.command("saveTransaction", ["transaction": transaction("e1"), "through": .string(Dates.today)])
        XCTAssertNotEqual(snapshot.revision, created)
        XCTAssertNotNil(snapshot.budget?.row("transactions", id: "e1"))
        XCTAssertTrue(snapshot.undoAvailable)
        // A record edited here, an extra set, and an extra removed.
        snapshot = try await repository.edit { budget in
            try budget.upsertRecord("transactions", ["id": "e1", "memo": "Edited here"])
            budget["dateFormat"] = "mdy"
            budget.remove("sample")
        }
        XCTAssertEqual(snapshot.budget?.row("transactions", id: "e1")?.text("memo"), "Edited here")
        XCTAssertEqual(snapshot.budget?.text("dateFormat"), "mdy")
        XCTAssertEqual(snapshot.budget?.has("sample"), false)
        // An edit and commands as one change.
        let before = snapshot
        snapshot = try await repository.edit({ try $0.upsertRecord("categories", ["id": "pets", "name": "Pets", "group": "Essentials", "target": 0]) },
                                             then: [("workflow", ["action": ["type": "assignAmount", "month": .string(snapshot.month), "categoryId": "pets", "amount": 1_500]]),
                                                    ("saveTransaction", ["transaction": transaction("e2", memo: "Second"), "through": .string(Dates.today)])])
        XCTAssertEqual(snapshot.summary?.rows("categories").first { $0.text("id") == "pets" }?.long("assigned"), 1_500)
        XCTAssertNotNil(snapshot.budget?.row("transactions", id: "e2"))
        // The totals that came with the edit are the store's own.
        let asked = try NativeCore.service("query_budget", ["method": "calculate", "params": ["month": .string(snapshot.month), "asOfMonth": .string(Dates.currentMonth)]])
        XCTAssertEqual(snapshot.summary, asked)
        XCTAssertEqual(snapshot.summary?.rows("categories").first { $0.text("id") == groceries }?.long("assigned"), 180_000)

        let shown = try XCTUnwrap(snapshot.budget)
        let loaded = try await repository.load()
        XCTAssertTrue(BudgetPatch.same(shown, try XCTUnwrap(loaded.budget)), "The patched copy drifted from the store")
        XCTAssertEqual(loaded.revision, snapshot.revision, "A load is not a change")

        // One undo takes the edit and both its commands back; redo brings them again.
        snapshot = try await repository.undo()
        XCTAssertNil(snapshot.budget?.row("categories", id: "pets"))
        XCTAssertNil(snapshot.budget?.row("transactions", id: "e2"))
        XCTAssertTrue(BudgetPatch.same(try XCTUnwrap(snapshot.budget), try XCTUnwrap(before.budget)))
        XCTAssertEqual(snapshot.summary, before.summary)
        XCTAssertTrue(snapshot.redoAvailable)
        snapshot = try await repository.redo()
        XCTAssertTrue(BudgetPatch.same(try XCTUnwrap(snapshot.budget), shown))
        XCTAssertFalse(snapshot.redoAvailable)
        let again = try await repository.load()
        XCTAssertTrue(BudgetPatch.same(try XCTUnwrap(snapshot.budget), try XCTUnwrap(again.budget)))
    }

    func testAnEditThatChangesNothingSavesNothing() async throws {
        var snapshot = try await sample("Nothing")
        snapshot = try await repository.command("saveTransaction", ["transaction": transaction("n1"), "through": .string(Dates.today)])
        let (revision, version) = (snapshot.revision, snapshot.version)
        snapshot = try await repository.edit { _ in }
        XCTAssertEqual(snapshot.revision, revision)
        XCTAssertEqual(snapshot.version, version)
        // The same record written again is no change either: no new revision, and nothing more to undo.
        let memo = try XCTUnwrap(snapshot.budget?.row("transactions", id: "n1")).text("memo")
        snapshot = try await repository.edit { try $0.upsertRecord("transactions", ["id": "n1", "memo": .string(memo)]) }
        XCTAssertEqual(snapshot.revision, revision)
        snapshot = try await repository.undo()
        XCTAssertNil(snapshot.budget?.row("transactions", id: "n1"), "The one undo is the transaction itself")
        XCTAssertFalse(snapshot.undoAvailable)
    }

    /// A failed command leaves the store and the app's copy as they were.
    func testARefusedEditChangesNothing() async throws {
        var snapshot = try await sample("Refused")
        let (revision, budget) = (snapshot.revision, snapshot.budget)
        do {
            _ = try await repository.command("saveTransaction", ["transaction": ["id": "bad", "date": "not a date", "accountId": "nowhere", "amount": 1]])
            XCTFail("An invalid transaction must not save")
        } catch {}
        do {
            // The first step is fine and the second isn't: neither is saved.
            _ = try await repository.edit({ try $0.upsertRecord("categories", ["id": "half", "name": "Half", "group": "Essentials", "target": 0]) },
                                          then: [("saveTransaction", ["transaction": ["id": "bad", "date": "not a date", "accountId": "nowhere", "amount": 1]])])
            XCTFail("One bad step must stop the whole edit")
        } catch {}
        snapshot = try await repository.load()
        XCTAssertEqual(snapshot.revision, revision)
        XCTAssertEqual(snapshot.budget, budget)
        XCTAssertNil(try EngineEdits.stored().row("categories", id: "half"))
    }

    /// What an import keeps of each transaction (YNAB's own copy) and of the whole export stays in
    /// the store through edits here, and comes back in a backup.
    func testImportMetadataSurvivesEditsOnTheLightCopy() async throws {
        var snapshot = try await sample("Imported")
        let exported = try await repository.exportData()
        var whole = try JSON.parse(try XCTUnwrap(exported))
        var imported = transaction("y1", memo: "From YNAB")
        imported["source"] = ["id": "ynab-1", "import_id": "YNAB:-450:2026-10-01:1", "category_name": "Groceries"]
        imported["futureField"] = "kept"
        whole["transactions"] = .array(whole["transactions"].array + [imported, transaction("y2")])
        whole["sourceExport"] = ["budget": ["id": "ynab-budget", "payees": [["id": "p", "name": "Corner Cafe"]]]]
        snapshot = try await repository.importBudget(whole.data())

        // The app's copy is the light one.
        let light = try XCTUnwrap(snapshot.budget?.row("transactions", id: "y1"))
        XCTAssertFalse(light.has("source"))
        XCTAssertTrue(light.flag("hasImportSource"))
        XCTAssertEqual(light.text("futureField"), "kept")
        XCTAssertEqual(snapshot.budget?.row("transactions", id: "y2")?.has("hasImportSource"), false)
        XCTAssertEqual(snapshot.budget?.has("sourceExport"), false)

        // Edit that very record, another one, an extra, then a command, an undo and a redo.
        snapshot = try await repository.edit { try $0.upsertRecord("transactions", ["id": "y1", "memo": "Edited on the phone"]) }
        XCTAssertFalse(try XCTUnwrap(snapshot.budget?.row("transactions", id: "y1")).has("source"))
        snapshot = try await repository.edit { budget in
            try budget.upsertRecord("transactions", ["id": "y2", "memo": "Also edited"])
            budget["dateFormat"] = "mdy"
        }
        var cleared = try XCTUnwrap(snapshot.budget?.row("transactions", id: "y1"))
        cleared["status"] = "cleared"
        snapshot = try await repository.command("saveTransaction", ["transaction": cleared, "through": .string(Dates.today)], original: ("transactions", cleared.with("status", "uncleared")))
        snapshot = try await repository.undo()
        snapshot = try await repository.redo()
        XCTAssertEqual(snapshot.budget?.row("transactions", id: "y1")?.text("status"), "cleared")

        let backup = try await repository.exportData()
        for (name, budget) in [("store", try EngineEdits.stored()), ("backup", try JSON.parse(try XCTUnwrap(backup)))] {
            let row = try XCTUnwrap(budget.row("transactions", id: "y1"), name)
            XCTAssertEqual(row["source"], imported["source"], name)
            XCTAssertEqual(row.text("memo"), "Edited on the phone", name)
            XCTAssertEqual(row.text("status"), "cleared", name)
            XCTAssertEqual(row.text("futureField"), "kept", name)
            XCTAssertFalse(row.has("hasImportSource"), "The hint is the app's alone (\(name))")
            XCTAssertEqual(budget["sourceExport"], whole["sourceExport"], name)
            XCTAssertEqual(budget.text("dateFormat"), "mdy", name)
        }

        // Another budget and back: opening never brings the heavy copy into the app.
        snapshot = try await repository.create(name: "Other", currency: "EUR", sample: false)
        let entries = try await repository.listBudgets()
        snapshot = try await repository.open(id: try XCTUnwrap(entries.first { $0.text("name") == "Imported" }).text("id"))
        XCTAssertEqual(snapshot.budget?.row("transactions", id: "y1")?.has("source"), false)
        snapshot = try await repository.edit { try $0.upsertRecord("transactions", ["id": "y1", "memo": "After reopening"]) }
        XCTAssertEqual(try EngineEdits.stored().row("transactions", id: "y1")?["source"], imported["source"])
        XCTAssertEqual(try EngineEdits.stored()["sourceExport"], whole["sourceExport"])
    }

    /// Sync commits first: the edit is built again on what's stored, and a second refusal shows it.
    func testAnEditAfterSyncIsMadeAgainOnTheNewVersion() async throws {
        var snapshot = try await sample("Synced")
        snapshot = try await repository.command("saveTransaction", ["transaction": transaction("s1"), "through": .string(Dates.today)])
        var synced = try XCTUnwrap(snapshot.budget?.row("transactions", id: "s1"))
        synced["payee"] = "Renamed by sync"
        try EngineEdits.elsewhere(["transactions": ["upsert": [synced], "delete": []]], at: snapshot)

        // The patch is rebuilt on the synced record, so sync's payee isn't overwritten by the copy from before it.
        snapshot = try await repository.edit { try $0.upsertRecord("transactions", ["id": "s1", "memo": "Mine"]) }
        let row = try XCTUnwrap(snapshot.budget?.row("transactions", id: "s1"))
        XCTAssertEqual(row.text("payee"), "Renamed by sync")
        XCTAssertEqual(row.text("memo"), "Mine")
        XCTAssertEqual(try EngineEdits.stored().row("transactions", id: "s1")?.text("payee"), "Renamed by sync")

        // Undo after a sync is refused, and what's stored is shown.
        try EngineEdits.elsewhere(["name": "Renamed elsewhere"], at: snapshot)
        do {
            _ = try await repository.undo()
            XCTFail("Undo must not run over a change it hasn't seen")
        } catch let conflict as BudgetRepository.Conflict {
            XCTAssertEqual(conflict.snapshot.budget?.text("name"), "Renamed elsewhere")
            XCTAssertNil(conflict.message)
        }

        // An editor's record that sync changed: refused with the editor's own message, on the fresh budget.
        snapshot = try await repository.load()
        let opened = try XCTUnwrap(snapshot.budget?.row("transactions", id: "s1"))
        var again = opened
        again["memo"] = "Changed by sync"
        try EngineEdits.elsewhere(["transactions": ["upsert": [again], "delete": []]], at: snapshot)
        do {
            _ = try await repository.command("saveTransaction", ["transaction": opened.with("memo", "Stale save"), "through": .string(Dates.today)], original: ("transactions", opened))
            XCTFail("A stale editor must not save")
        } catch let conflict as BudgetRepository.Conflict {
            XCTAssertEqual(conflict.snapshot.budget?.row("transactions", id: "s1")?.text("memo"), "Changed by sync")
            XCTAssertEqual(conflict.message?.contains("editor was open"), true)
        }
        XCTAssertEqual(try EngineEdits.stored().row("transactions", id: "s1")?.text("memo"), "Changed by sync")
    }

    /// Totals follow the month, and catch up when the store has moved past what's shown.
    func testTotalsAreOfTheShownRevision() async throws {
        var snapshot = try await sample("Totals")
        let groceries = category
        let next = Dates.addMonths(snapshot.month, 1)
        snapshot = try await repository.selectMonth(next)
        snapshot = try await repository.command("workflow", ["action": ["type": "assignAmount", "month": .string(next), "categoryId": .string(groceries), "amount": 12_300]])
        XCTAssertEqual(snapshot.summary?.rows("categories").first { $0.text("id") == groceries }?.long("assigned"), 12_300)

        // Sync changes an assignment; a month change then asks for totals at a revision that's gone.
        try EngineEdits.elsewhere(["assignments": ["upsert": [["month": .string(next), "categoryId": .string(groceries), "amount": 99_900]], "delete": []]], at: snapshot)
        snapshot = try await repository.selectMonth(next)
        // Same month: the cached totals are still the shown revision's.
        XCTAssertEqual(snapshot.summary?.rows("categories").first { $0.text("id") == groceries }?.long("assigned"), 12_300)
        snapshot = try await repository.selectMonth(Dates.addMonths(next, 1))
        snapshot = try await repository.selectMonth(next)
        XCTAssertEqual(snapshot.summary?.rows("categories").first { $0.text("id") == groceries }?.long("assigned"), 99_900, "Rows and totals moved together")
        XCTAssertEqual(snapshot.budget?.rows("assignments").first { $0.text("month") == next && $0.text("categoryId") == groceries }?.long("amount"), 99_900)
    }

    /// A dry run replies with totals and the transactions it would change, and saves nothing.
    func testADryRunSavesNothing() async throws {
        let snapshot = try await sample("Dry")
        let groceries = category
        let action: JSON = ["type": "assignAmount", "month": .string(snapshot.month), "categoryId": .string(groceries), "amount": 77_700]
        let preview = try NativeCore.service("query_budget", ["method": "workflow", "params": ["action": action, "previewMonth": .string(snapshot.month)],
                                                               "expectedToken": .string(snapshot.revision)])
        XCTAssertEqual(preview["summary"].rows("categories").first { $0.text("id") == groceries }?.long("assigned"), 77_700)
        let account = try XCTUnwrap(snapshot.budget?.rows("accounts").first).text("id")
        let reconcile = try NativeCore.service("query_budget", ["method": "reconcile", "params": ["accountId": .string(account), "balance": 123_456, "date": .string(Dates.today), "adjustmentId": "adjust"],
                                                                 "expectedToken": .string(snapshot.revision)])
        XCTAssertNotNil(reconcile.row("transactions", id: "adjust"), "The reconcile sheet reads its adjustment from the reply")
        let after = try await repository.load()
        XCTAssertEqual(after.revision, snapshot.revision)
        XCTAssertEqual(after.summary?.rows("categories").first { $0.text("id") == groceries }?.long("assigned"), 180_000)
    }

    /// Money back for spending, as the Reimburse sheet records it: through the store's edit
    /// commands (`reimburse`, `unreimburse`) and its read (`reimbursement`), with no wiring of its own.
    func testReimbursingRoundTripsThroughTheStore() async throws {
        var snapshot = try await sample("Reimburse")
        let groceries = category
        snapshot = try await repository.command("saveTransaction", ["transaction": transaction("dinner", amount: -12_000), "through": .string(Dates.today)])
        func details() throws -> JSON {
            try NativeCore.service("query_budget", ["method": "reimbursement", "params": ["expenseId": "dinner"], "expectedToken": .string(snapshot.revision)])
        }
        var read = try details()
        XCTAssertEqual([read.long("spent"), read.long("reimbursed"), read.long("remaining")], [12_000, 0, 12_000])
        let account = read.text("accountId")
        XCTAssertEqual(account, "sample-checking")

        // Part of it comes back as a new deposit, in the category it was spent from.
        let deposit: JSON = ["id": "back-1", "accountId": .string(account), "date": .string(Dates.today), "payee": " Sam ", "memo": "", "status": "uncleared"]
        snapshot = try await repository.command("reimburse", ["expenseId": "dinner", "amount": 4_000, "deposit": deposit])
        let back = try XCTUnwrap(snapshot.budget?.row("transactions", id: "back-1"))
        XCTAssertEqual(back.long("amount"), 4_000)
        XCTAssertEqual(back.text("payee"), "Sam")
        XCTAssertEqual(back.rows("splits").map { $0.text("reimburses") }, ["dinner"])
        XCTAssertEqual(back.rows("splits").map { $0.text("categoryId") }, [groceries])
        read = try details()
        XCTAssertEqual([read.long("reimbursed"), read.long("remaining")], [4_000, 8_000])
        XCTAssertEqual(read.rows("reimbursements").map { $0.text("transactionId") }, ["back-1"])
        XCTAssertEqual(read.rows("reimbursements").first?.text("reversal"), "delete")
        // The register reads the same from the budget it's shown.
        let shown = try XCTUnwrap(snapshot.budget)
        let dinner = try XCTUnwrap(shown.row("transactions", id: "dinner"))
        XCTAssertEqual(Reimbursements(budget: shown).status(dinner), .partial(4_000))
        let loaded = try await repository.load()
        XCTAssertTrue(BudgetPatch.same(shown, try XCTUnwrap(loaded.budget)), "The patched copy drifted from the store")

        // The sheet keeps its deposit's id across retries, so the same one again records nothing more.
        do {
            _ = try await repository.command("reimburse", ["expenseId": "dinner", "amount": 1_000, "deposit": deposit])
            XCTFail("The same deposit must not be recorded twice")
        } catch {}

        // Reversing a new deposit removes the transaction and can be undone in one step.
        snapshot = try await repository.command("unreimburse", ["transactionId": "back-1", "expenseId": "dinner"])
        XCTAssertNil(snapshot.budget?.row("transactions", id: "back-1"))
        XCTAssertEqual(try details().long("remaining"), 12_000)
        snapshot = try await repository.undo()
        XCTAssertEqual(snapshot.budget?.row("transactions", id: "back-1"), back)

        // A deposit already in the register is only unlinked.
        snapshot = try await repository.command("unreimburse", ["transactionId": "back-1", "expenseId": "dinner", "deleteTransaction": .bool(false)])
        let kept = try XCTUnwrap(snapshot.budget?.row("transactions", id: "back-1"))
        XCTAssertEqual(kept.long("amount"), 4_000)
        XCTAssertFalse(Reimbursements(budget: try XCTUnwrap(snapshot.budget)).isReimbursement(kept))
        XCTAssertEqual(Reimbursements(budget: try XCTUnwrap(snapshot.budget)).status(dinner), Reimbursements.Status.none)
        read = try details()
        let candidate = try XCTUnwrap(read.rows("candidates").first { $0.text("transactionId") == "back-1" })
        XCTAssertEqual(candidate.long("free"), 4_000)
        snapshot = try await repository.command("reimburse", ["expenseId": "dinner", "amount": 4_000, "existingId": "back-1"])
        XCTAssertEqual(try details().rows("reimbursements").first?.text("reversal"), "unlink")
        XCTAssertEqual(Reimbursements(budget: try XCTUnwrap(snapshot.budget)).status(dinner), .partial(4_000))

        // One undo takes the last one back.
        snapshot = try await repository.undo()
        XCTAssertEqual(Reimbursements(budget: try XCTUnwrap(snapshot.budget)).status(dinner), Reimbursements.Status.none)
    }
}

/// The published store: what the screens call.
@MainActor
final class BudgetStoreEditTests: XCTestCase {
    private func settled(_ store: BudgetStore) async { await withCheckedContinuation { done in store.afterPending { done.resume() } } }

    func testChangesPreviewsAndReadsGoThroughTheStore() async throws {
        let repository = try await TestLibrary.repository()
        let store = BudgetStore(repository: repository)
        store.createBudget(name: "Published", currency: "USD", sample: true)
        await settled(store)
        let groceries = try XCTUnwrap(store.budget?.rows("categories").first { $0.text("name") == "Groceries" }).text("id")
        var changes = 0
        store.onChange = { changes += 1 }

        // A queued change publishes the patched budget and the totals that came with it.
        let version = store.version
        store.assign(category: groceries, amount: 45_600)
        await settled(store)
        XCTAssertEqual(store.summary?.rows("categories").first { $0.text("id") == groceries }?.long("assigned"), 45_600)
        XCTAssertEqual(store.budget?.rows("assignments").first { $0.text("month") == store.month && $0.text("categoryId") == groceries }?.long("amount"), 45_600)
        XCTAssertGreaterThan(store.version, version)
        XCTAssertEqual(changes, 1, "One saved revision, one nudge to sync")
        XCTAssertTrue(store.undoAvailable)

        // An awaited one, as sheets make them.
        try await store.saveTransaction(["date": .string(Dates.today), "accountId": "sample-checking", "payee": "Bakery", "amount": -1_250,
                                         "splits": [["categoryId": .string(groceries), "amount": -1_250]]])
        let bakery = try XCTUnwrap(store.budget?.rows("transactions").first { $0.text("payee") == "Bakery" })
        XCTAssertEqual(changes, 2)

        // A preview is a dry run on the store's copy: totals come back, nothing is saved.
        let action: JSON = ["type": "assignAmount", "month": .string(store.month), "categoryId": .string(groceries), "amount": 99_900]
        let revision = store.revision
        let preview = try await store.query("workflow", ["action": action, "previewMonth": .string(store.month)])
        XCTAssertEqual(preview["summary"].rows("categories").first { $0.text("id") == groceries }?.long("assigned"), 99_900)
        XCTAssertEqual(store.revision, revision)
        XCTAssertEqual(store.summary?.rows("categories").first { $0.text("id") == groceries }?.long("assigned"), 45_600)

        // Reads: a report and an export, of the budget that's shown.
        let (from, to) = (Dates.addMonths(store.month, -1), store.month)
        let report = try await store.query("reports", ["from": .string(from), "to": .string(to), "accountIds": [], "categoryIds": []])
        XCTAssertTrue(report.isObject)
        let csv = try await store.query("exportRegister").string
        XCTAssertTrue(csv.contains("Bakery"))
        // The engine answers these from their parameters alone, budget or no budget.
        let terms: JSON = ["accountId": "loan", "rate": .double(5.0), "payment": 50_000, "paymentDay": 1]
        _ = try? await store.query("loanProjection", ["balance": 100_000, "terms": terms, "start": "2026-01-31"])

        // Sync commits behind the app's back: a read catches up first, so its answer and the
        // shown budget are of one revision.
        var synced = bakery
        synced["payee"] = "Bakery (renamed by sync)"
        _ = try NativeCore.service("edit_budget", ["steps": [["patch": ["transactions": ["upsert": [synced], "delete": []]]]], "expectedToken": .string(store.revision),
                                                   "month": .string(store.month), "asOfMonth": .string(Dates.currentMonth)])
        let stale = store.revision
        let after = try await store.query("exportRegister").string
        XCTAssertTrue(after.contains("renamed by sync"))
        XCTAssertNotEqual(store.revision, stale)
        XCTAssertEqual(store.budget?.row("transactions", id: bakery.text("id"))?.text("payee"), "Bakery (renamed by sync)")

        // Undo and redo publish patches too.
        store.assign(category: groceries, amount: 100)
        await settled(store)
        store.undo()
        await settled(store)
        XCTAssertEqual(store.summary?.rows("categories").first { $0.text("id") == groceries }?.long("assigned"), 45_600)
        XCTAssertTrue(store.redoAvailable)
        store.redo()
        await settled(store)
        XCTAssertEqual(store.summary?.rows("categories").first { $0.text("id") == groceries }?.long("assigned"), 100)
        XCTAssertNil(store.error)

        // A backup is the whole budget from the store.
        let exported = try await store.exportData()
        let backup = try JSON.parse(try XCTUnwrap(exported))
        XCTAssertEqual(backup.rows("transactions").count, store.budget?.rows("transactions").count)
        XCTAssertEqual(backup.text("name"), "Published")
    }

    /// A message's Undo is for the change it names. It stays through what isn't a change made
    /// here, and goes once another change is saved, with a message of its own or without.
    func testAMessagesUndoGoesWithTheNextChange() async throws {
        let repository = try await TestLibrary.repository()
        let store = BudgetStore(repository: repository)
        store.createBudget(name: "Messages", currency: "USD", sample: true)
        await settled(store)
        let groceries = try XCTUnwrap(store.budget?.rows("categories").first { $0.text("name") == "Groceries" }).text("id")
        func offersUndo(_ message: String) -> Bool? { store.toasts.first { $0.message == message }?.undo }

        store.assign(category: groceries, amount: 11_100)
        await settled(store)
        store.showToast("First", undo: true)
        let counted = store.edits

        // Another month, a reload (what sync asks for as it finishes) and an edit that changes
        // nothing: Undo still takes back the same change.
        let month = store.month
        store.selectMonth(Dates.addMonths(month, 1))
        store.selectMonth(month)
        store.reload()
        store.edit { _ in }
        await settled(store)
        XCTAssertEqual(store.edits, counted)
        XCTAssertEqual(offersUndo("First"), true)

        // A change that shows no message.
        store.assign(category: groceries, amount: 22_200)
        await settled(store)
        XCTAssertEqual(store.edits, counted + 1)
        XCTAssertEqual(offersUndo("First"), false, "Undo would take back the later change")

        // Undo and redo are changes too.
        store.showToast("Second", undo: true)
        store.undo()
        await settled(store)
        XCTAssertEqual(offersUndo("Second"), false)
        store.showToast("Third", undo: true)
        store.redo()
        await settled(store)
        XCTAssertEqual(offersUndo("Third"), false)

        // A message with nothing to undo is left alone.
        XCTAssertEqual(store.toasts.map(\.message), ["First", "Second", "Third"])

        // Another budget has its own history.
        store.showToast("Fourth", undo: true)
        store.createBudget(name: "Messages, another", currency: "USD", sample: true)
        await settled(store)
        XCTAssertEqual(offersUndo("Fourth"), false)
        XCTAssertNil(store.error)
    }
}

/// The requests a mocked engine answered, in order. The repository sends them one at a time.
private final class MockedAnswers: @unchecked Sendable {
    var sent: [(method: String, approval: JSON)] = []
}

private extension JSON {
    func with(_ key: String, _ value: JSON) -> JSON {
        var copy = self
        copy[key] = value
        return copy
    }
}

/// Brief 01 (Request 50, F05): an edit, Undo or Redo that needs the person's approval is reviewed
/// first (EditReview.swift); declined, nothing is saved or moved (checks X18, X23). F05's example: a
/// reconciled 90 outflow edited to 112. Requests 35 and 36: a budget's move to the newer format asks
/// nothing (the owner's decision of 19 Dec 2026).
@MainActor
final class EditReviewStoreTests: XCTestCase {
    private func settled(_ store: BudgetStore) async { await withCheckedContinuation { done in store.afterPending { done.resume() } } }

    func testProtectedChangesAreReviewedFirstAndDeclinedOnesSaveNothing() async throws {
        let repository = try await TestLibrary.repository()
        let store = BudgetStore(repository: repository)
        store.createBudget(name: "Reviewed", currency: "SAR", sample: true, adjust: TestLibrary.olderSample)
        await settled(store)
        var asked: [JSON] = []
        var answer = EditReviewAnswer.later
        store.answerReview = { review in asked.append(review); return answer }
        let groceries = try XCTUnwrap(store.budget?.rows("categories").first { $0.text("name") == "Groceries" }).text("id")
        let entry: JSON = ["id": "rec-1", "date": .string(Dates.today), "accountId": "sample-checking", "payee": "Market", "memo": "",
                           "amount": -9_000, "status": "reconciled", "transferAccountId": .null, "transferStatus": .null,
                           "splits": [["categoryId": .string(groceries), "amount": -9_000]]]
        try await store.saveTransaction(entry)
        XCTAssertTrue(asked.isEmpty, "Nothing is protected yet")

        // Turning protection on is saved at once: nothing to review.
        let protect: [(String, JSON)] = [("workflow", ["action": ["type": "setReconciledProtection", "accountId": "sample-checking", "enabled": true]])]
        try await store.committing(protect)
        XCTAssertTrue(asked.isEmpty)
        XCTAssertEqual(store.budget?.long("schemaVersion"), 3)
        XCTAssertTrue(store.budget?.row("accounts", id: "sample-checking")?.flag("confirmReconciledChanges") ?? false)

        // 90 becomes 112: reviewed with the account's balance and cleared balance before and after.
        var edited = entry
        edited["amount"] = -11_200
        edited["splits"] = [["categoryId": .string(groceries), "amount": -11_200]]
        answer = .later
        let protected = store.revision
        do { try await store.saveTransaction(edited); XCTFail("Declined") } catch is ReviewDeclined {}
        let review = try XCTUnwrap(asked.last)
        XCTAssertEqual(review["approvals"], ["reconciled"])
        let account = try XCTUnwrap(review["reconciled"].rows("accounts").first)
        XCTAssertEqual(account.long("balanceBefore") - account.long("balanceAfter"), 2_200)
        XCTAssertEqual(account.long("clearedBefore") - account.long("clearedAfter"), 2_200)
        XCTAssertEqual(store.revision, protected)
        XCTAssertEqual(store.budget?.row("transactions", id: "rec-1")?.long("amount"), -9_000)
        answer = .approve
        try await store.saveTransaction(edited)
        XCTAssertEqual(store.budget?.row("transactions", id: "rec-1")?.long("amount"), -11_200)

        // Undo is reviewed first: Later moves nothing and says so, with Try again (review 5, as
        // Android says it); Try again is the same Undo, reviewed again, and approved it moves once.
        answer = .later
        let changed = store.revision
        let reviews = asked.count
        store.undo()
        await settled(store)
        XCTAssertEqual(asked.count, reviews + 1)
        XCTAssertEqual(store.revision, changed)
        XCTAssertNil(store.error)
        XCTAssertTrue(store.undoAvailable)
        XCTAssertEqual(store.budget?.row("transactions", id: "rec-1")?.long("amount"), -11_200)
        let notSaved = String(localized: "Not saved. Your change is still here to try again.")
        let undoMessage = try XCTUnwrap(store.toasts.last)
        XCTAssertEqual(undoMessage.message, notSaved)
        XCTAssertEqual(undoMessage.action?.label, String(localized: "Try again"))
        XCTAssertFalse(undoMessage.undo)
        answer = .approve
        undoMessage.action?.run()
        await settled(store)
        XCTAssertEqual(asked.count, reviews + 2, "Try again is reviewed again")
        XCTAssertEqual(store.budget?.row("transactions", id: "rec-1")?.long("amount"), -9_000)
        XCTAssertTrue(store.redoAvailable)
        // Once: the same message's Try again does nothing more.
        undoMessage.action?.run()
        await settled(store)
        XCTAssertEqual(asked.count, reviews + 2)
        XCTAssertEqual(store.budget?.row("transactions", id: "rec-1")?.long("amount"), -9_000)

        // Redo after that protected Undo is its own review (X18): Later moves nothing, keeps Redo
        // and says so; approved, it moves once and Undo is back.
        answer = .later
        let undone = store.revision
        let beforeRedo = asked.count
        store.redo()
        await settled(store)
        XCTAssertEqual(asked.count, beforeRedo + 1)
        XCTAssertEqual(asked.last?["approvals"], ["reconciled"])
        XCTAssertEqual(store.revision, undone)
        XCTAssertNil(store.error)
        XCTAssertTrue(store.redoAvailable)
        XCTAssertEqual(store.budget?.row("transactions", id: "rec-1")?.long("amount"), -9_000)
        let redoMessage = try XCTUnwrap(store.toasts.last)
        XCTAssertEqual(redoMessage.message, notSaved)
        XCTAssertEqual(redoMessage.action?.label, String(localized: "Try again"))
        answer = .approve
        store.redo()
        await settled(store)
        XCTAssertEqual(asked.count, beforeRedo + 2)
        XCTAssertEqual(store.budget?.row("transactions", id: "rec-1")?.long("amount"), -11_200)
        XCTAssertTrue(store.undoAvailable)
        XCTAssertFalse(store.redoAvailable)
        // The protected Undo declined once more; then an ordinary change, which stays immediate: no review.
        answer = .later
        store.undo()
        await settled(store)
        let staleMessage = try XCTUnwrap(store.toasts.last)
        XCTAssertEqual(staleMessage.message, notSaved)
        let quiet = asked.count
        try await store.committing("workflow", ["action": ["type": "assignAmount", "month": .string(store.month), "categoryId": .string(groceries), "amount": 1_000]])
        XCTAssertEqual(asked.count, quiet)
        // With that saved since, the message's Try again would take back the assignment: it does nothing.
        let assigned = store.revision
        answer = .approve
        staleMessage.action?.run()
        await settled(store)
        XCTAssertEqual(asked.count, quiet)
        XCTAssertEqual(store.revision, assigned)
        XCTAssertEqual(store.budget?.row("transactions", id: "rec-1")?.long("amount"), -11_200)
    }

    /// Brief 04 (Request 45, F05 in imports): a bank connection's import that changes protected
    /// reconciled entries is reviewed first; declined, nothing is saved; approved, it's saved with
    /// the review's key. Here the lender's interest row replaces a reconciled estimate on a
    /// protected, planned car loan.
    func testABankConnectionImportNeedingApprovalIsReviewedFirst() async throws {
        let repository = try await TestLibrary.repository()
        let store = BudgetStore(repository: repository)
        store.createBudget(name: "Loan import", currency: "USD", sample: true, adjust: TestLibrary.newerFormat)
        await settled(store)
        var asked: [JSON] = []
        var answer = EditReviewAnswer.approve
        store.answerReview = { review in asked.append(review); return answer }
        try await store.editing { b in
            try b.upsertRecord("accounts", ["id": "car", "name": "Car loan", "kind": "tracking", "openingBalance": -1_200_000,
                                            "archived": false, "simplefin": ["id": "sf-car"]])
            try b.upsertRecord("categories", ["id": "auto", "name": "Auto", "group": "Bills", "target": 0,
                                              "goal": ["goal_type": "LOAN", "loanAccountIds": ["car"]]])
            b["loans"] = [["accountId": "car", "categoryId": "auto", "annualRateBasisPoints": 600, "monthlyPayment": 35000,
                           "monthlyFees": 0, "rateHistory": [],
                           "payoffPlan": ["version": 1, "effectiveMonth": "2027-01", "firstDueDate": "2027-01-20", "dueDay": 20,
                                          "mode": "monthly", "acceptedMonthly": 45000, "fundFromCategory": true,
                                          "sourceAccountId": "sample-checking"]]]
        }
        try await store.committing("loanRecordPayment", ["id": "pay", "loanAccountId": "car", "fromAccountId": "sample-checking",
                                                         "amount": 45000, "date": "2027-01-20", "asOfDate": "2027-01-20"])
        let estimate = try XCTUnwrap(store.budget?.rows("transactions").first { $0.text("id").hasPrefix("loan-charge:") }).text("id")
        try await store.editing { b in
            for id in ["pay", estimate] {
                guard var t = b.row("transactions", id: id) else { continue }
                t["status"] = "reconciled"
                if t.text("transferAccountId") == "car" { t["transferStatus"] = "reconciled" }
                try b.upsertRecord("transactions", t)
            }
        }
        try await store.committing("workflow", ["action": ["type": "setReconciledProtection", "accountId": "car", "enabled": true]])
        let preview = try await store.query("bankPreview", ["accountId": "car", "content": "Date,Payee,Amount\n2027-01-21,INTEREST,-60.00", "format": "csv"])
        let row = try XCTUnwrap(preview["items"].array.first)
        XCTAssertTrue(row["statementCharge"].isObject)
        let request: JSON = ["account": "car", "through": "2027-01-21", "choices": [["row": row, "action": "new", "matchId": .null]]]
        // Later: nothing saved, the estimate stays.
        answer = .later
        let reviews = asked.count
        let protected = store.revision
        do { try await store.importService("simplefin_import", request); XCTFail("Declined") } catch is ReviewDeclined {}
        XCTAssertEqual(asked.count, reviews + 1)
        XCTAssertEqual(asked.last?["approvals"], ["reconciled"])
        XCTAssertEqual(store.revision, protected)
        XCTAssertNotNil(store.budget?.row("transactions", id: estimate))
        // Approved: saved with the review's key, the statement in the estimate's place.
        answer = .approve
        try await store.importService("simplefin_import", request)
        XCTAssertNotEqual(store.revision, protected)
        XCTAssertNil(store.budget?.row("transactions", id: estimate))
        let charge = try XCTUnwrap(store.budget?.rows("transactions").first { $0.text("accountId") == "car" && $0.long("amount") == -6000 })
        XCTAssertEqual(charge["loanCharge"].text("source"), "statement")
        XCTAssertEqual(store.budget?.row("accounts", id: "car")?["simplefin"].text("lastSync"), "2027-01-21")
    }

    /// Requests 35 and 36 (the owner's decision of 19 Dec 2026): an edit that moves a budget to the
    /// newer format is saved with no review. The engine's answer is mocked as it is now: the edit
    /// isn't refused, and its review would need no approval. The reply carries its totals, as a
    /// light edit's does, so nothing reads the real store, which hasn't changed.
    func testAnEditMovingTheBudgetToTheNewerFormatIsSavedWithNoReview() async throws {
        let repository = try await TestLibrary.repository()
        let store = BudgetStore(repository: repository)
        store.createBudget(name: "Older format", currency: "SAR", sample: true, adjust: TestLibrary.olderSample)
        await settled(store)
        XCTAssertEqual(store.budget?.long("schemaVersion"), 2)
        var asked: [JSON] = []
        store.answerReview = { review in asked.append(review); return .later }
        let groceries = try XCTUnwrap(store.budget?.rows("categories").first { $0.text("name") == "Groceries" }).text("id")
        let engine = MockedAnswers()
        NativeCore.answering = { @Sendable method, params in
            switch method {
            case "edit_budget":
                engine.sent.append((method, params["approval"]))
                let made: JSON = ["id": "sc-market", "categoryId": .string(groceries), "name": "Market", "archived": false]
                return ["token": "after-adoption", "isNew": false, "undoAvailable": true, "redoAvailable": false,
                        "patch": ["schemaVersion": 3, "extras": ["set": ["subcategories": [made]]]], "summary": [:]]
            case "edit_preview", "history_peek":
                engine.sent.append((method, .null))
                return ["revision": 1, "summary": [:], "approvals": [], "previewKey": "unused"]
            default:
                return nil
            }
        }
        defer { NativeCore.answering = nil }
        try await store.committingWorkflow(SubcategoryActions.create(id: "sc-market", categoryId: groceries, name: "Market"))
        XCTAssertTrue(asked.isEmpty, "No review is shown")
        XCTAssertEqual(engine.sent.map(\.method), ["edit_budget"], "Sent once, with no review read")
        XCTAssertTrue(engine.sent.first?.approval.isNull ?? false, "Sent with no review's key")
        XCTAssertEqual(store.revision, "after-adoption")
        XCTAssertEqual(store.budget?.long("schemaVersion"), 3)
        XCTAssertEqual(store.subcategories.activeChildren(groceries).map(\.name), ["Market"])
        XCTAssertNil(store.error)
    }

    func testAnAccountChangesImpactReadsAsSaid() {
        let budget: JSON = ["schedules": [["id": "s1", "transaction": ["payee": "Rent"]]]]
        let impact: JSON = ["paymentCategoryAdded": false, "loanCapableBefore": true, "loanCapableAfter": false, "loanTerms": true,
                            "schedules": ["s1"], "pausedPlans": ["p1", "p2"]]
        XCTAssertEqual(EditReview.impactLines(impact, budget: budget), [
            "Scheduled transactions that use this account stay as they are: Rent.",
            "Its loan details are kept.",
            "Loan details won't be offered for this account type.",
            "Paused plans: 2",
        ])
        XCTAssertTrue(EditReview.impactLines(["paymentCategoryAdded": false, "loanCapableBefore": false, "loanCapableAfter": false,
                                              "loanTerms": false, "schedules": []], budget: budget).isEmpty)
        XCTAssertTrue(EditReview.needsReview(AppError("CONFIRM_RECONCILED: Review it first.")))
        XCTAssertFalse(EditReview.needsReview(AppError("CONFLICT: The budget changed.")))
    }
}
