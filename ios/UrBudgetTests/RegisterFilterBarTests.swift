import XCTest
@testable import UrBudget

/// The inline search-and-filter bar's chips (Request 57): each names its filter until something
/// is chosen, then says what is, and only then is marked as on.
final class RegisterFilterBarTests: XCTestCase {
    private let presets: [(id: String, label: String)] = [("thisMonth", "This month"), ("lastMonth", "Last month")]

    func testDatesNameThePresetByItsRule() {
        let none = RegisterFilterWords.dates(preset: "all", from: "", through: "", presets: presets)
        XCTAssertFalse(none.active)
        XCTAssertEqual(none.title, String(localized: "Dates"))
        // Dates that happen to be last month's, picked by hand, are a range, not "Last month".
        let custom = RegisterFilterWords.dates(preset: "custom", from: "2026-11-01", through: "2026-11-30", presets: presets)
        XCTAssertTrue(custom.active)
        XCTAssertNotEqual(custom.title, "Last month")
        XCTAssertTrue(custom.title.contains("–"))
        let named = RegisterFilterWords.dates(preset: "lastMonth", from: "2026-11-01", through: "2026-11-30", presets: presets)
        XCTAssertEqual(named, .init(title: "Last month", active: true))
        XCTAssertTrue(RegisterFilterWords.dates(preset: "custom", from: "2026-11-01", through: "", presets: presets).active)
    }

    /// A custom range is written in the budget's date format, as reports write it, never "1 Dec
    /// 2026" beside a report's "12/01/2026" (phone screenshot fixes, item 1).
    func testACustomRangeUsesTheBudgetsDateFormat() {
        Money.configure(budget: ["currency": "USD", "dateFormat": "mdy"])
        defer { Money.configure(budget: ["currency": "SAR"]) }
        let custom = RegisterFilterWords.dates(preset: "custom", from: "2026-12-01", through: "2026-12-31", presets: presets)
        XCTAssertEqual(custom.title, "12/01/2026 – 12/31/2026")
        XCTAssertEqual(RegisterFilterWords.range("2026-12-01", ""), String(localized: "From \("12/01/2026")"))
        XCTAssertEqual(RegisterFilterWords.range("", "2026-12-31"), String(localized: "Through \("12/31/2026")"))
        Money.configure(budget: ["currency": "EUR", "dateFormat": "dmy"])
        XCTAssertEqual(RegisterFilterWords.range("2026-12-01", "2026-12-31"), "01/12/2026 – 31/12/2026")
    }

    func testStatusAndFlagSayWhatsChosen() {
        XCTAssertFalse(RegisterFilterWords.status("").active)
        XCTAssertEqual(RegisterFilterWords.status("approval"), .init(title: String(localized: "Needs approval"), active: true))
        XCTAssertFalse(RegisterFilterWords.flag("", choices: []).active)
        XCTAssertEqual(RegisterFilterWords.flag("__any", choices: []).title, String(localized: "Flagged"))
        XCTAssertEqual(RegisterFilterWords.flag("__none", choices: []).title, String(localized: "Not flagged"))
        // A custom flag name is shown as the budget names it.
        XCTAssertEqual(RegisterFilterWords.flag("red", choices: [("red", "Reimbursable")]).title, "Reimbursable")
    }

    func testTheRegistersOwnCategoryIsNotAFilter() {
        let name: (String) -> String = { $0 == "food" ? "Groceries" : $0 }
        XCTAssertFalse(RegisterFilterWords.category("", own: "", name: name).active)
        XCTAssertFalse(RegisterFilterWords.category("food", own: "food", name: name).active, "a category's own register")
        XCTAssertEqual(RegisterFilterWords.category("food", own: "", name: name), .init(title: "Groceries", active: true))
        XCTAssertEqual(RegisterFilterWords.category(NeedsCategory, own: "", name: name).title, String(localized: "Needs a category"))
    }

    func testMoreIsOnForAmountsOrAnotherOrder() {
        XCTAssertFalse(RegisterFilterWords.more(minimum: "", maximum: "", order: "newest").active)
        XCTAssertTrue(RegisterFilterWords.more(minimum: "10", maximum: "", order: "newest").active)
        XCTAssertTrue(RegisterFilterWords.more(minimum: "", maximum: "", order: "payee").active)
    }
}
