import XCTest
@testable import UrBudget

/// An iPad's search panel stands over the pane in use (Request 57): beside the assistant, over the
/// app's side and clear of the assistant's.
@MainActor
final class SearchPanelTests: XCTestCase {
    private let window = CGRect(x: 0, y: 0, width: 1366, height: 1024)

    private func frame(_ panel: (size: CGSize, source: CGRect)) -> CGRect {
        CGRect(x: panel.source.midX - panel.size.width / 2, y: panel.source.midY - panel.size.height / 2,
               width: panel.size.width, height: panel.size.height)
    }

    func testBesideTheAssistantItStandsOverTheApp() {
        let pane = CGRect(x: 0, y: 0, width: 866, height: 1024)
        let panel = SearchHost.panel(pane: pane, window: window)
        XCTAssertEqual(panel.source.midX, 433, accuracy: 1)
        XCTAssertEqual(panel.size.width, 620)
        XCTAssertTrue(pane.contains(frame(panel)), "\(frame(panel)) leaves the pane")
    }

    func testRightToLeftTheAppIsOnTheRight() {
        let pane = CGRect(x: 500, y: 0, width: 866, height: 1024)
        let panel = SearchHost.panel(pane: pane, window: window)
        XCTAssertEqual(panel.source.midX, 933, accuracy: 1)
        XCTAssertTrue(pane.contains(frame(panel)))
    }

    func testANarrowPaneKeepsAMarginEachSide() {
        let pane = CGRect(x: 0, y: 0, width: 600, height: 1024)
        let panel = SearchHost.panel(pane: pane, window: window)
        XCTAssertEqual(panel.size.width, 552)
        XCTAssertEqual(frame(panel).minX, 24, accuracy: 1)
        XCTAssertEqual(frame(panel).maxX, 576, accuracy: 1)
    }

    func testUnmeasuredItUsesTheWindow() {
        let panel = SearchHost.panel(pane: .zero, window: window)
        XCTAssertEqual(panel.source.midX, 683, accuracy: 1)
        XCTAssertEqual(panel.source.midY, 512, accuracy: 1)
        XCTAssertEqual(panel.size, CGSize(width: 620, height: 720))
    }

    func testItsHeightKeepsClearOfTheWindowsEdges() {
        let short = CGRect(x: 0, y: 0, width: 1024, height: 700)
        let panel = SearchHost.panel(pane: short, window: short)
        XCTAssertEqual(panel.size.height, 580)
        XCTAssertTrue(short.contains(frame(panel)))
    }
}
