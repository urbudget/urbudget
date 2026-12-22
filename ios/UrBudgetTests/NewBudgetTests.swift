import XCTest
@testable import UrBudget

final class NewBudgetTests: XCTestCase {
    func testLocalFormatsFollowTheDevicesRegion() {
        let us = StarterBudget.localFormats(currency: "USD", locale: Locale(identifier: "en_US"))
        XCTAssertEqual([us.number.decimal, us.number.group, us.number.symbol, us.date], [".", ",", "before", "mdy"])
        let germany = StarterBudget.localFormats(currency: "EUR", locale: Locale(identifier: "de_DE"))
        XCTAssertEqual([germany.number.decimal, germany.number.group, germany.date], [",", ".", "dmy"])
        // A no-break space groups as a plain space; Swedish dates are written year first.
        let sweden = StarterBudget.localFormats(currency: "SEK", locale: Locale(identifier: "sv_SE"))
        XCTAssertEqual([sweden.number.decimal, sweden.number.group, sweden.date], [",", " ", "iso"])
        XCTAssertEqual(StarterBudget.localFormats(currency: "SAR", locale: Locale(identifier: "en_US")).number.symbol, "after")
    }

    /// The templates are the engine's (budget_templates.rs), the same list desktop and Android offer.
    func testNewBudgetsStartFromTheEnginesTemplates() throws {
        let templates = BudgetTemplate.all()
        XCTAssertEqual(templates.map(\.id), ["everyday", "simple", "family", "student", "self-employed", "empty"])
        XCTAssertEqual(templates.first?.id, BudgetTemplate.defaultID)
        XCTAssertEqual(templates.last?.hasCategories, false)
        let everyday = try NativeCore.engine("defaultBudget", params: ["name": "Test", "currency": "SAR", "template": "everyday"])
        let categories = everyday.rows("categories")
        XCTAssertEqual(categories.count, 16)
        XCTAssertEqual(everyday["groupOrder"].array.map(\.string), ["Bills", "Needs", "Wants", "Savings"])
        XCTAssertEqual(Set(categories.map { $0.text("id") }).count, 16)
        XCTAssertTrue(categories.allSatisfy { $0.long("target") == 0 })
        // Without one there are none: the sample, imports and tests start from that.
        XCTAssertTrue(try NativeCore.engine("defaultBudget", params: ["name": "Test", "currency": "SAR"]).rows("categories").isEmpty)
    }

    func testSamplesAreKnownByTheirMarkOrTheEngineSamplesRecords() {
        XCTAssertTrue(StarterBudget.isSample(["sample": [:]]))
        XCTAssertTrue(StarterBudget.isSample(["sample": ["from": "b1"]]))
        // One made before samples were marked.
        XCTAssertTrue(StarterBudget.isSample(["accounts": [["id": "sample-checking"]], "transactions": [["id": "sample-market"]]]))
        // A fresh start from it keeps the account but not the cleared purchase.
        XCTAssertFalse(StarterBudget.isSample(["accounts": [["id": "sample-checking"]], "transactions": []]))
        XCTAssertFalse(StarterBudget.isSample(["name": "My budget", "accounts": [["id": "checking"]]]))
    }

    func testLeavingASampleGoesToTheBudgetItCameFromElseTheLastOpened() {
        let library: [JSON] = [
            ["id": "sample", "current": true],
            ["id": "missing", "missing": true],
            // The library lists these too; neither is a budget to go back to.
            ["id": "binned", "lifecycle": "trashed"],
            ["id": "kept", "lifecycle": "recovery"],
            ["id": "recent", "lifecycle": "active"],
            ["id": "home"],
        ]
        XCTAssertEqual(StarterBudget.sampleExit(from: ["sample": ["from": "home"]], library: library)?.text("id"), "home")
        XCTAssertEqual(StarterBudget.sampleExit(from: ["sample": [:]], library: library)?.text("id"), "recent")
        XCTAssertEqual(StarterBudget.sampleExit(from: ["sample": ["from": "gone"]], library: library)?.text("id"), "recent")
        XCTAssertNil(StarterBudget.sampleExit(from: ["sample": [:]], library: [["id": "sample", "current": true]]))
    }

    func testFilesFromOtherAppsOpenByWhatTheyHold() {
        func kind(_ name: String) -> OpenedFile.Kind? { OpenedFile(URL(fileURLWithPath: "/tmp/\(name)"))?.kind }
        XCTAssertEqual(kind("backup.json"), .backup)
        XCTAssertEqual(kind("YNAB Export.ZIP"), .ynab)
        XCTAssertEqual(kind("statement.csv"), .statement)
        XCTAssertEqual(kind("bank.OFX"), .statement)
        XCTAssertEqual(kind("bank.qif"), .statement)
        XCTAssertNil(kind("receipt.pdf"))
        XCTAssertNil(OpenedFile(URL(string: "https://urbudget.app/backup.json")!))
    }
}

/// A renamed bank payee's rule: which edits offer one, and the engine's rule text for it.
final class BankNamesTests: XCTestCase {
    func testLearningNeedsAnImportedTransactionGivenANewName() {
        let imported: JSON = ["id": "1", "payee": "SQ *BLUE BOTTLE 0042", "importedPayee": "SQ *BLUE BOTTLE 0042"]
        XCTAssertEqual(BankNames.renamed(original: imported, payee: "Blue Bottle", transfer: false), "SQ *BLUE BOTTLE 0042")
        XCTAssertNil(BankNames.renamed(original: imported, payee: "SQ *BLUE BOTTLE 0042", transfer: false))
        XCTAssertNil(BankNames.renamed(original: ["id": "2", "payee": "Cafe"], payee: "Blue Bottle", transfer: false))
        XCTAssertNil(BankNames.renamed(original: nil, payee: "Blue Bottle", transfer: false))
        XCTAssertNil(BankNames.renamed(original: imported, payee: "Blue Bottle", transfer: true))
    }
}
