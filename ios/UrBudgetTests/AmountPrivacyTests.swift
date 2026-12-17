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
}
