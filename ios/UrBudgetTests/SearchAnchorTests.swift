import XCTest
@testable import UrBudget

/// A page opened from search scrolls to the thing that was found (Request 57): Settings to the
/// setting, Scheduled to the schedule.
@MainActor
final class SearchAnchorTests: XCTestCase {
    private func source(_ path: String) throws -> String {
        let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../UrBudget")
        return try String(contentsOf: root.appendingPathComponent(path), encoding: .utf8)
    }

    func testEverySettingSearchFindsHasARowToScrollTo() throws {
        let pages: [SearchPage: String] = [.settings: "Screens/Library/SettingsView.swift", .widgets: "Widgets/WidgetSettingsView.swift"]
        var checked = 0
        for handler in SearchRoutes.handlers where handler.key.hasPrefix("settings.") {
            guard case .page(let page, let anchor?) = handler.target else { continue }
            let file = try XCTUnwrap(pages[page], "\(handler.key) opens \(page), which doesn't scroll to an anchor")
            XCTAssertTrue(try source(file).contains(".id(\"\(anchor)\")"), "\(handler.key): no row has the id \(anchor) in \(file)")
            checked += 1
        }
        XCTAssertGreaterThanOrEqual(checked, 6)
    }

    func testDueWithinIsTheWidgetsSetting() throws {
        let handler = try XCTUnwrap(SearchRoutes.handler("settings.dueWithin"))
        XCTAssertEqual(handler.target, .page(.widgets, anchor: "dueWithin"))
    }

    func testAScheduleIsScrolledToByItsId() {
        var args = SearchDestinationArgs()
        args.scheduleId = "s7"
        XCTAssertEqual(SearchResultPage.anchor(.schedule, anchor: "date", args: args), "schedule:s7")
        XCTAssertEqual(SearchResultPage.anchor(.schedules, anchor: "missed", args: args), "schedule:s7")
        XCTAssertEqual(SearchResultPage.anchor(.schedules, anchor: "missed", args: SearchDestinationArgs()), "missed")
        args.anchor = "theme"
        XCTAssertEqual(SearchResultPage.anchor(.settings, anchor: nil, args: args), "theme", "only schedules use the id")
    }

    func testScheduledFindsTheRowForEachAnchor() {
        let due = ["d1", "d2"], coming = ["c1"], all = ["d1", "d2", "c1", "p1"]
        XCTAssertEqual(SchedulesView.searchRow("schedule:p1", due: due, coming: coming, all: all), "schedule:p1")
        XCTAssertNil(SchedulesView.searchRow("schedule:gone", due: due, coming: coming, all: all), "a deleted schedule stays at the top")
        XCTAssertEqual(SchedulesView.searchRow("missed", due: due, coming: coming, all: all), "schedule:d1")
        XCTAssertEqual(SchedulesView.searchRow("funding", due: due, coming: coming, all: all), "schedule:c1")
        XCTAssertNil(SchedulesView.searchRow("missed", due: [], coming: coming, all: all))
        XCTAssertNil(SchedulesView.searchRow("date", due: due, coming: coming, all: all))
    }
}
