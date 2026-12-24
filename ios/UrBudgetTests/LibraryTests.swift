import XCTest
@testable import UrBudget

final class LibraryTests: XCTestCase {
    func testOnlyTheOpenBudgetControlsBackupAvailability() {
        let personal: JSON = ["current": true]
        let owner: JSON = ["current": true, "access": ["canManage": true]]
        let other: JSON = ["current": false, "access": ["canManage": true]]
        XCTAssertFalse(LibraryAccess.canManageOpenBudget([]))
        XCTAssertTrue(LibraryAccess.canManageOpenBudget([personal]))
        XCTAssertTrue(LibraryAccess.canManageOpenBudget([owner]))
        for role in ["viewer", "editor"] {
            let shared: JSON = ["current": true, "access": ["role": .string(role), "canManage": false]]
            XCTAssertFalse(LibraryAccess.canManageOpenBudget([other, shared]))
        }
    }

    /// Account & sync offers the move to the new sync from sync.rs's status (`sync_upgrade`).
    func testOnlyASignedInV1AccountTheServerWillMoveIsOffered() throws {
        var status = try JSON.parse(#"{"email":"qa@example.test","sync":{"protocol":1,"unlocked":true,"upgradeAvailable":true,"upgradeNeedsPassphrase":false}}"#)
        XCTAssertTrue(SyncMove.offered(status))
        XCTAssertFalse(SyncMove.needsPassphrase(status))
        XCTAssertEqual(SyncMove.parameters(status, passphrase: "typed"), [:], "the saved key moves it")
        status = try JSON.parse(#"{"email":"qa@example.test","sync":{"protocol":1,"unlocked":false,"upgradeAvailable":true,"upgradeNeedsPassphrase":true}}"#)
        XCTAssertEqual(SyncMove.parameters(status, passphrase: "typed passphrase"), ["passphrase": "typed passphrase"])
        XCTAssertFalse(SyncMove.offered(try JSON.parse(#"{"email":"qa@example.test","sync":{"protocol":2,"upgradeAvailable":true}}"#)), "already moved")
        XCTAssertFalse(SyncMove.offered(try JSON.parse(#"{"email":"qa@example.test","sync":{"protocol":1}}"#)), "an older engine or a server that refuses moves")
        XCTAssertFalse(SyncMove.offered(try JSON.parse(#"{"email":null,"sync":{"protocol":1,"upgradeAvailable":true}}"#)))
        XCTAssertFalse(SyncMove.offered([:]))
    }

    func testNumberFormatResolvesAsMoneyReadsIt() {
        XCTAssertEqual(LibraryNumberFormat(budget: ["currency": "USD"]), LibraryNumberFormat(decimal: ".", group: ",", symbol: "before"))
        // A currency whose English symbol is its code goes after the amount.
        XCTAssertEqual(LibraryNumberFormat(budget: ["currency": "CHF"]), LibraryNumberFormat(decimal: ".", group: ",", symbol: "after"))
        let saved: JSON = ["currency": "EUR", "numberFormat": ["decimal": ",", "group": "", "symbol": "none"]]
        XCTAssertEqual(LibraryNumberFormat(budget: saved), LibraryNumberFormat(decimal: ",", group: "", symbol: "none"))
        let invalid: JSON = ["currency": "USD", "numberFormat": ["decimal": "x", "group": "-", "symbol": "left"]]
        XCTAssertEqual(LibraryNumberFormat(budget: invalid), LibraryNumberFormat(decimal: ".", group: ",", symbol: "before"))
    }

    func testExampleMatchesTheAppsMoneyFormat() {
        let budgets: [JSON] = [
            ["currency": "VND", "numberFormat": ["decimal": ",", "group": ".", "symbol": "after"]],
            ["currency": "USD"],
            ["currency": "SAR"],
            ["currency": "EUR", "numberFormat": ["decimal": ",", "group": ".", "symbol": "after"]],
            ["currency": "CHF", "numberFormat": ["decimal": ".", "group": "'", "symbol": "before"]],
            ["currency": "SAR", "numberFormat": ["decimal": ",", "group": " ", "symbol": "none"]],
        ]
        for budget in budgets {
            Money.configure(budget: budget)
            let format = LibraryNumberFormat(budget: budget)
            let currency = budget.text("currency")
            for amount: Int64 in [0, 5, -5, 99, 123_456, -123_456_789, 100_000_000_000] {
                XCTAssertEqual(format.format(amount, currency: currency), money(amount, currency), "\(budget.serialized()) \(amount)")
            }
        }
        Money.configure(budget: ["currency": "SAR"])
    }

    func testDecimalMarkMovesAClashingThousandsSeparator() {
        let format = LibraryNumberFormat(decimal: ".", group: ",", symbol: "after")
        XCTAssertEqual(format.with(decimal: ","), LibraryNumberFormat(decimal: ",", group: ".", symbol: "after"))
        XCTAssertEqual(LibraryNumberFormat(decimal: ".", group: " ").with(decimal: ",").group, " ")
        XCTAssertFalse(format.with(decimal: ",").groups.contains { $0.id == "," })
    }

    /// What Settings saves (`setBudgetSettings`), as the engine saves it in a budget.
    private func saved(_ budget: JSON, _ settings: JSON) throws -> JSON {
        var whole: JSON = ["schemaVersion": 2, "name": "Home", "currency": "USD", "accounts": [], "categories": [], "transactions": [], "assignments": []]
        for (key, value) in budget.object { whole[key] = value }
        var action = settings
        action["type"] = "setBudgetSettings"
        return try EngineEdits.applying("workflow", to: whole, ["action": action])
    }

    /// A format choice saves only what it changes; the engine keeps the rest, and fields this app doesn't know.
    func testAFormatChoiceSavesWhatItChangesAndKeepsUnknownFields() throws {
        let budget: JSON = ["numberFormat": ["decimal": ".", "futureField": "kept"]]
        let format = LibraryNumberFormat(budget: budget)
        let settings = format.with(decimal: ",").settings(changedFrom: format)
        XCTAssertEqual(settings, ["numberFormat": ["decimal": ",", "group": "."]], "the thousands separator can't be the decimal mark")
        XCTAssertEqual(try saved(budget, settings)["numberFormat"], ["decimal": ",", "group": ".", "futureField": "kept"])
    }

    func testCurrencyChangeMovesASymbolLeftWhereTheOldCurrencyPutsIt() throws {
        let moved: JSON = ["currency": "USD", "numberFormat": ["decimal": ".", "group": ",", "symbol": "before"]]
        let after = try saved(moved, LibrarySettings.currency("CHF", budget: moved))
        XCTAssertEqual(after.text("currency"), "CHF")
        XCTAssertEqual(after["numberFormat"].text("symbol"), "after")

        let chosen: JSON = ["currency": "USD", "numberFormat": ["symbol": "none"]]
        XCTAssertEqual(try saved(chosen, LibrarySettings.currency("SAR", budget: chosen))["numberFormat"].text("symbol"), "none")

        let unsaved: JSON = ["currency": "USD"]
        XCTAssertFalse(try saved(unsaved, LibrarySettings.currency("EUR", budget: unsaved)).has("numberFormat"))
    }

    func testBudgetNames() {
        XCTAssertTrue(LibrarySettings.validName("Home"))
        XCTAssertFalse(LibrarySettings.validName("   "))
        XCTAssertFalse(LibrarySettings.validName(String(repeating: "é", count: 101)))
    }

    func testDateExamples() {
        XCTAssertEqual(LibrarySettings.dateExample("iso", day: "2026-10-05"), "2026-10-05")
        XCTAssertEqual(LibrarySettings.dateExample("dmy", day: "2026-10-05"), "05/10/2026")
        XCTAssertEqual(LibrarySettings.dateExample("mdy", day: "2026-10-05"), "10/05/2026")
        XCTAssertEqual(LibrarySettings.dateExample("dmmmy", day: "2026-10-05"), "5 Oct 2026")
    }

    func testLastOpenedTimes() {
        let utc = Date(timeIntervalSince1970: 1_792_593_005) // 2026-10-21T14:30:05Z
        XCTAssertEqual(LibraryDates.instant("2026-10-21T14:30:05.123456789+00:00"), utc)
        XCTAssertEqual(LibraryDates.instant("2026-10-21T14:30:05Z"), utc)
        XCTAssertEqual(LibraryDates.instant("2026-10-21T17:30:05+03:00"), utc)
        XCTAssertEqual(LibraryDates.instant("2026-10-21T09:30:05.5-05:00"), utc)
        XCTAssertNil(LibraryDates.instant(""))
        XCTAssertNil(LibraryDates.instant("2026-10-21T14:30:05+0300"))
        XCTAssertNil(LibraryDates.instant("yesterday"))
    }

    func testBackupNames() {
        let backup = LibraryBackup(["name": "budget-20261021-143005-123456789.sqlite3", "path": "/x/backups/budget-20261021-143005-123456789.sqlite3", "bytes": 2048])
        XCTAssertEqual(backup.date, Date(timeIntervalSince1970: 1_792_593_005))
        XCTAssertFalse(backup.portable)
        XCTAssertTrue(backup.detail.hasPrefix("Safety copy · "))
        XCTAssertTrue(LibraryBackup(["name": "budget-20261021-143005-000000001.json"]).portable)
        XCTAssertNil(LibraryDates.backupDate("budget-20261321-143005.json"))
        XCTAssertNil(LibraryDates.backupDate("notes.json"))
        XCTAssertEqual(LibraryBackup(["name": "budget-old.json"]).title, "budget-old.json")
    }

    func testBackupsToRemove() {
        XCTAssertEqual(LibraryBackup.excess(12, keep: 0), 0)
        XCTAssertEqual(LibraryBackup.excess(12, keep: 10), 2)
        XCTAssertEqual(LibraryBackup.excess(3, keep: 5), 0)
    }

    func testCurrencyList() {
        XCTAssertTrue(LibraryCurrencies.all.contains { $0.code == "SAR" })
        XCTAssertTrue(LibraryCurrencies.all.allSatisfy { LibraryCurrencies.valid($0.code) })
        XCTAssertEqual(LibraryCurrencies.entry("USD").symbol, "$")
        XCTAssertEqual(LibraryCurrencies.entry("CHF").symbol, "")
        XCTAssertFalse(LibraryCurrencies.valid("usd"))
        XCTAssertFalse(LibraryCurrencies.valid("US"))
    }
}

final class LibraryTrashTests: XCTestCase {
    func testTrashIsListedApartAndOnlyThisDevicesCanBeDeletedForGood() {
        let open: JSON = ["id": "a", "lifecycle": "active", "scope": "local"]
        let binned: JSON = ["id": "b", "lifecycle": "trashed", "scope": "local"]
        let synced: JSON = ["id": "c", "lifecycle": "trashed", "scope": "account"]
        let purged: JSON = ["id": "d", "lifecycle": "purged", "scope": "account"]
        let kept: JSON = ["id": "e", "lifecycle": "recovery"]
        XCTAssertEqual([open, binned, synced, purged, kept].filter(LibraryTrash.holds).map { $0.text("id") }, ["b", "c", "d"])
        // An account's budget stays until its deletion has synced; one being purged is already going.
        // A copy kept after a reset or a deletion elsewhere was never in Trash and belongs to no
        // account, so it can be deleted for good where it is.
        XCTAssertEqual([open, binned, synced, purged, kept].filter(LibraryTrash.onDeviceOnly).map { $0.text("id") }, ["b", "e"])
    }

    /// Through the real library: a budget in Trash is deleted for good, and Trash is emptied.
    func testABudgetInTrashIsDeletedForGoodAndTrashEmptied() async throws {
        let repository = try await TestLibrary.repository()
        func entries() async throws -> [JSON] { try await repository.listBudgets() }
        func id(_ name: String) async throws -> String {
            let listed = try await entries()
            return try XCTUnwrap(listed.first { $0.text("name") == name }).text("id")
        }
        for name in ["Trash one", "Trash two", "Trash three", "Stays open"] {
            _ = try await repository.create(name: name, currency: "USD", sample: false, localOnly: true)
        }
        // The open budget can't be purged, and neither can one that isn't in Trash.
        let first = try await id("Trash one")
        XCTAssertThrowsError(try NativeCore.service("library_purge", ["id": .string(first)]))
        for name in ["Trash one", "Trash two", "Trash three"] { _ = try await repository.deleteBudget(id: try await id(name)) }
        var listed = try await entries()
        XCTAssertEqual(Set(listed.filter(LibraryTrash.onDeviceOnly).map { $0.text("name") }).intersection(["Trash one", "Trash two", "Trash three"]).count, 3)

        _ = try NativeCore.service("library_purge", ["id": .string(first)])
        listed = try await entries()
        XCTAssertNil(listed.first { $0.text("name") == "Trash one" })
        XCTAssertNotNil(listed.first { $0.text("name") == "Trash two" })

        let emptied = try NativeCore.service("library_empty_trash")
        XCTAssertGreaterThanOrEqual(emptied.long("deleted"), 2)
        XCTAssertTrue(emptied.rows("failed").isEmpty)
        listed = try await entries()
        XCTAssertFalse(listed.contains(where: LibraryTrash.onDeviceOnly))
        XCTAssertNotNil(listed.first { $0.text("name") == "Stays open" && $0.flag("current") })
    }
}
