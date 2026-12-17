import SwiftUI
import XCTest
@testable import UrBudget

/// Hide amounts in the app (F16, Request 54): the setting, the formatters under it, what
/// VoiceOver reads, and that toggling it changes nothing in the budget.
final class AmountPrivacyTests: XCTestCase {
    override func setUp() {
        super.setUp()
        AmountPrivacy.shared.setHidden(false)
    }

    override func tearDown() {
        AmountPrivacy.shared.setHidden(false)
        super.tearDown()
    }

    func testTheSettingIsThisDevicesAloneAndOffUntilChosen() throws {
        let defaults = try XCTUnwrap(UserDefaults(suiteName: "AmountPrivacyTests"))
        defaults.removePersistentDomain(forName: "AmountPrivacyTests")
        let privacy = AmountPrivacy(defaults: defaults)
        XCTAssertFalse(privacy.hidden)
        let epoch = privacy.epoch
        privacy.setHidden(true)
        XCTAssertTrue(defaults.bool(forKey: AmountPrivacy.key))
        XCTAssertGreaterThan(privacy.epoch, epoch, "Changing it ends every reveal")
        // Read before the first frame: a new launch starts hidden.
        XCTAssertTrue(AmountPrivacy(defaults: defaults).hidden)
        // Leaving the screen ends reveals, and leaves the setting.
        let before = privacy.epoch
        privacy.remask()
        XCTAssertEqual(privacy.epoch, before + 1)
        XCTAssertTrue(privacy.hidden)
        defaults.removePersistentDomain(forName: "AmountPrivacyTests")
    }

    func testOneConstantMaskForEveryFigureAndTheExactFormsUnchanged() {
        let values: [Int64] = [0, 5, -5, 123_456, -98_765_432, 100_000_000_000]
        let shown = values.map { money($0, "USD") }
        let plain = values.map { Money.plain($0, currency: "USD") }
        AmountPrivacy.shared.setHidden(true)
        for value in values {
            XCTAssertEqual(money(value, "USD"), AmountPrivacy.mask)
            XCTAssertEqual(Money.plain(value, currency: "SAR"), AmountPrivacy.mask)
            XCTAssertEqual(Money.plus(value, currency: "USD"), AmountPrivacy.mask, "No sign before the mask")
            XCTAssertEqual(ReportMath.compactMoney(Double(value)), AmountPrivacy.mask)
        }
        XCTAssertEqual(values.map { exactMoney($0, "USD") }, shown)
        XCTAssertEqual(values.map { Money.plainExact($0, currency: "USD") }, plain)
        XCTAssertEqual(HoldingsPage.ownText("61476.5", code: "USD"), AmountPrivacy.mask)
        AmountPrivacy.shared.setHidden(false)
        XCTAssertEqual(money(123_456, "USD"), shown[3])
        XCTAssertTrue(Money.plus(1_200, currency: "USD").contains("+"))
    }

    func testVoiceOverReadsAmountHiddenAndARevealReadsTheFigure() {
        AmountPrivacy.shared.setHidden(true)
        XCTAssertEqual(AmountText.shown(4_200, "USD"), AmountPrivacy.mask)
        XCTAssertEqual(AmountText.spoken(4_200, "USD"), String(localized: "Amount hidden"))
        XCTAssertFalse(AmountText.spoken(4_200, "USD").contains("42"))
        XCTAssertEqual(AmountText.shown(4_200, "USD", revealed: true), exactMoney(4_200, "USD"))
        XCTAssertEqual(AmountText.spoken(4_200, "USD", revealed: true), exactMoney(4_200, "USD"))
        AmountPrivacy.shared.setHidden(false)
        XCTAssertEqual(AmountText.spoken(4_200, "USD"), exactMoney(4_200, "USD"))
    }

    func testAPageNeverShowsWhatWasWorkedOutWithTheOtherSetting() {
        XCTAssertEqual(AmountPrivacy.scope("2026-12", hidden: false), AnyHashable("2026-12"))
        XCTAssertNotEqual(AmountPrivacy.scope("2026-12", hidden: true), AnyHashable("2026-12"))
        XCTAssertEqual(AmountPrivacy.scope("2026-12", hidden: true), AmountPrivacy.scope("2026-12", hidden: true))
    }

    func testSearchAndWhatsSentKeepTheFigures() throws {
        AmountPrivacy.shared.setHidden(true)
        // A conversation saved or copied keeps its figures.
        let thread: JSON = ["title": "Cover", "entries": [["kind": "proposal", "proposal": [
            "title": "Cover dining", "status": "proposed",
            "card": ["rows": [["label": "Dining out", "detail": "", "amount": 24_000]], "stats": []],
        ]]]]
        XCTAssertTrue(AssistantExport.conversationMarkdown(thread, currency: "USD").contains(exactMoney(24_000, "USD")))
    }

    @MainActor
    func testTogglingChangesNothingInTheBudget() async throws {
        let store = BudgetStore(repository: try await TestLibrary.repository())
        store.createBudget(name: "Hidden", currency: "USD", sample: true)
        await withCheckedContinuation { done in store.afterPending { done.resume() } }
        var changes = 0
        store.onChange = { changes += 1 }
        let (version, revision, budget) = (store.version, store.revision, store.budget)
        AmountPrivacy.shared.setHidden(true)
        AmountPrivacy.shared.remask()
        AmountPrivacy.shared.setHidden(false)
        await withCheckedContinuation { done in store.afterPending { done.resume() } }
        XCTAssertEqual(store.version, version)
        XCTAssertEqual(store.revision, revision)
        XCTAssertEqual(store.budget, budget)
        XCTAssertEqual(changes, 0, "Nothing saved, nothing for sync to send")
        XCTAssertFalse(store.budget?.has("hideAmounts") ?? true, "The setting is never in the budget")
    }

    /// Review 5, A5-01 (plan 8.7, X07): while amounts are hidden an export waits for the person's
    /// answer; without hidden amounts it goes at once.
    @MainActor
    func testAnExportWaitsForItsQuestionWhileAmountsAreHidden() {
        var request: RealValuesRequest?
        var exported = 0
        let binding = Binding(get: { request }, set: { request = $0 })
        RealValuesRequest.ask(.export, into: binding) { exported += 1 }
        XCTAssertNil(request)
        XCTAssertEqual(exported, 1, "Nothing hidden: nothing to ask")
        AmountPrivacy.shared.setHidden(true)
        RealValuesRequest.ask(.export, into: binding) { exported += 1 }
        XCTAssertEqual(exported, 1, "Asked first")
        let asked = try? XCTUnwrap(request)
        XCTAssertEqual(asked?.kind, .export)
        asked?.run()
        XCTAssertEqual(exported, 2, "Export answers it")
    }

    /// Review 5, A5-01: every file the app saves (a `.fileExporter`) is presented only from
    /// `RealValuesRequest.ask`, and the view hosts the question. The report drill's subcategory CSV
    /// once opened the save dialog straight away.
    func testEveryFileExportAsksFirstWhileAmountsAreHidden() throws {
        let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("UrBudget")
        let files = try XCTUnwrap(FileManager.default.enumerator(at: root, includingPropertiesForKeys: nil), "No sources at \(root.path)")
            .compactMap { $0 as? URL }.filter { $0.pathExtension == "swift" }
        XCTAssertGreaterThan(files.count, 50, "The app's sources weren't found at \(root.path)")
        let presented = try NSRegularExpression(pattern: #"\.fileExporter\(isPresented: \$(\w+)"#)
        var exporters = 0
        var unasked: [String] = []
        for file in files {
            let text = try String(contentsOf: file, encoding: .utf8)
            let lines = text.components(separatedBy: "\n").map { $0.trimmingCharacters(in: .whitespaces).hasPrefix("//") ? "" : $0 }
            let names = Set(presented.matches(in: text, range: NSRange(text.startIndex..., in: text)).compactMap { match in
                Range(match.range(at: 1), in: text).map { String(text[$0]) }
            })
            guard !names.isEmpty else { continue }
            let found = lines.filter { $0.contains(".fileExporter(") }.count
            exporters += found
            if lines.filter({ $0.contains(".realValuesConfirmation(") }).count < found { unasked.append("\(file.lastPathComponent): no question hosted") }
            for (number, line) in lines.enumerated() {
                for name in names {
                    guard let at = line.range(of: "\(name) = true") else { continue }
                    if !line[..<at.lowerBound].contains("RealValuesRequest.ask(.export") { unasked.append("\(file.lastPathComponent):\(number + 1)") }
                }
            }
        }
        XCTAssertGreaterThanOrEqual(exporters, 6, "Found the app's file exports")
        XCTAssertEqual(unasked, [], "Saved without asking about real amounts")
    }
}
