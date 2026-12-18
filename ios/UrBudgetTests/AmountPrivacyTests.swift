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
        // The file writes the figure with ordinary spaces, as typed ("240.00 $"): the screen's
        // no-break space between number and symbol is for wrapping (`CurrencyText.plain`).
        let written = AssistantExport.conversationMarkdown(thread, currency: "USD")
        XCTAssertTrue(written.contains(CurrencyText.plain(exactMoney(24_000, "USD"))), written)
        XCTAssertFalse(written.contains(AmountPrivacy.mask), "never the mask")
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

/// Brief 10's sweep (X07, Requests 35, 36): December's surfaces with amounts hidden. Two figures
/// that can't turn up by chance, 7,341.29 and 86.17, must be in nothing shown or read, a reveal
/// brings them back where the brief allows one, and what the person types stays as typed.
final class AmountPrivacySweepTests: XCTestCase {
    private let big: Int64 = 734_129
    private let small: Int64 = 8_617

    override func setUp() {
        super.setUp()
        AmountPrivacy.shared.setHidden(true)
    }

    override func tearDown() {
        AmountPrivacy.shared.setHidden(false)
        super.tearDown()
    }

    /// Neither figure, in any number format: its digits are looked for with everything else dropped.
    private func assertNoFigure(_ text: String, _ what: String = "", file: StaticString = #filePath, line: UInt = #line) {
        let digits = text.filter(\.isNumber)
        XCTAssertFalse(digits.contains("734129"), "\(what) shows 7,341.29: \(text)", file: file, line: line)
        XCTAssertFalse(digits.contains("8617"), "\(what) shows 86.17: \(text)", file: file, line: line)
    }

    /// What VoiceOver reads for a text with masked figures: "Amount hidden" for each, never bullets.
    private func assertSpokenHidden(_ text: String, count: Int = 1, file: StaticString = #filePath, line: UInt = #line) {
        let spoken = AmountPrivacy.spoken(text)
        assertNoFigure(spoken, "Spoken", file: file, line: line)
        XCTAssertFalse(spoken.contains(AmountPrivacy.mask), "Reads bullets: \(spoken)", file: file, line: line)
        XCTAssertEqual(spoken.components(separatedBy: String(localized: "Amount hidden")).count - 1, count, spoken, file: file, line: line)
    }

    func testASentencesFiguresAreEachReadAsAmountHidden() {
        let sentence = String(localized: "\(money(big, "USD")) set aside · \(money(small, "USD")) still needed")
        assertNoFigure(sentence)
        assertSpokenHidden(sentence, count: 2)
        XCTAssertTrue(AmountPrivacy.spoken(sentence).contains("set aside"), "The words stay")
        XCTAssertEqual(spokenMoney(big, "USD"), String(localized: "Amount hidden"))
        XCTAssertEqual(spokenMoney(big, "USD", revealed: true), exactMoney(big, "USD"), "A reveal reads the figure")
        // The person's own words that happen to hold a bullet aren't touched while shown.
        AmountPrivacy.shared.setHidden(false)
        let shown = String(localized: "\(money(big, "USD")) set aside · \(money(small, "USD")) still needed")
        XCTAssertEqual(AmountPrivacy.spoken(shown), shown)
        XCTAssertEqual(AmountPrivacy.spoken("Notes \(AmountPrivacy.mask) kept"), "Notes \(AmountPrivacy.mask) kept")
        XCTAssertEqual(spokenMoney(big, "USD"), exactMoney(big, "USD"))
    }

    /// The loan page, the register's loan card and the planner (brief 07): installments, funding,
    /// reservations, interest and repairs.
    func testLoanSentencesShowNoFigure() {
        let open: JSON = ["dueDate": "2027-01-20", "required": .int(big), "waived": 0, "creditedRequired": 0, "status": "open", "overdue": false]
        var late = open, part = open
        late["overdue"] = true
        part["creditedRequired"] = .int(small)
        let lines = [
            LoanQuote.installment(open, "USD"),
            LoanQuote.installment(late, "USD"),
            LoanQuote.installment(part, "USD"),
            LoanQuote.funding(["funded": .int(big), "remaining": .int(small)], "USD") ?? "",
            LoanQuote.reservation(["dueDate": "2027-01-20", "status": "funded", "remaining": .int(big)], "USD"),
            LoanQuote.reservation(["dueDate": "2027-01-20", "status": "short", "remaining": .int(big), "shortfall": .int(small)], "USD"),
            LoanQuote.reservation(["dueDate": "2027-01-20", "status": "unknown", "remaining": .int(small)], "USD"),
            LoanQuote.repair(["kind": "missingCharge", "dueDate": "2027-01-20", "estimate": .int(small)], "USD"),
            LoanQuote.interest(["estimate": ["remainingInterest": .int(big)]], "USD"),
        ]
        for line in lines {
            assertNoFigure(line, "Loan line")
            XCTAssertTrue(line.contains(AmountPrivacy.mask), line)
            XCTAssertFalse(line.contains("+\(AmountPrivacy.mask)") || line.contains("-\(AmountPrivacy.mask)"), "A sign before the mask: \(line)")
        }
        assertSpokenHidden(lines[5], count: 2)
    }

    /// The bank review (brief 03): the refund it may be and the lender's statement charge.
    func testBankReviewLinesShowNoFigure() throws {
        let refund = try JSON.parse(#"{"id":"t1","date":"2026-10-07","payee":"Hardware Co","amount":-734129,"categoryId":"home","purchases":1}"#)
        let refundLine = BankStatementText.refund(refund, categories: ["home": "Home"], currency: "USD")
        assertNoFigure(refundLine, "Refund")
        XCTAssertTrue(refundLine.contains("Hardware Co"), "The payee stays")
        let charge: JSON = ["dueDate": "2027-01-20", "replaces": ["e1"], "estimated": .int(small)]
        let chargeLine = BankStatementText.statementCharge(charge, currency: "USD")
        assertNoFigure(chargeLine, "Statement charge")
        assertSpokenHidden(chargeLine)
    }

    /// Budget's rows (the busiest page): assigned, available and what a target needs.
    func testBudgetRowsShowNoFigure() {
        let budget: JSON = ["currency": "USD", "categories": [
            ["id": "a", "group": "Home", "name": "Rent", "target": .int(big), "goal": ["goal_type": "MF"]],
            ["id": "b", "group": "Home", "name": "Repairs"],
        ]]
        let summary: JSON = ["categories": [
            ["id": "a", "assigned": .int(big), "available": .int(big), "needed": .int(small), "targetFundingRequired": .int(big),
             "targetFundingFunded": .int(big - small), "availableIndicator": "progress"],
            ["id": "b", "assigned": .int(small), "available": .int(-small), "availableIndicator": "cash"],
        ], "readyToAssign": .int(big)]
        let model = buildBudgetModel(budget: budget, summary: summary, month: "2026-12")
        let rows = model.groups.flatMap(\.rows)
        XCTAssertEqual(rows.count, 2)
        for row in rows {
            assertNoFigure(row.assignedText, "Assigned")
            assertNoFigure(row.availableText, "Available")
            assertNoFigure(row.detail ?? "", "Detail")
        }
        assertNoFigure(model.widestAssigned + model.widestAvailable, "Column width")
        XCTAssertEqual(rows.first { $0.id == "a" }?.assigned, big, "The figures themselves are unchanged")
    }

    /// The guide, Explain this number and the journey summary (brief 08): each `{amount}` is masked
    /// on its own, the words stay, and a sentence phrased after hiding never keeps the figure.
    func testAGuideSentenceMasksEachFigureWhenItsPhrased() {
        let template = GuidePhrase(text: "Move {amount} to cover {amount2} in {month}.", amounts: [big, small], months: ["2027-01"])
        func phrased() -> String {
            String(Guide.phrase(template.text, amounts: template.amounts, months: template.months, money: { money($0, "USD") },
                                monthName: Dates.monthName).characters)
        }
        let hidden = phrased()
        assertNoFigure(hidden, "Guide")
        XCTAssertTrue(hidden.hasPrefix("Move "), hidden)
        assertSpokenHidden(hidden, count: 2)
        AmountPrivacy.shared.setHidden(false)
        XCTAssertTrue(phrased().contains(money(big, "USD")), "Shown again once amounts are shown")
    }

    /// An amount field opens on the saved figure: masked until tapped or focused, and its placeholder
    /// never suggests a real figure. What the person types is theirs and shows.
    func testAnAmountFieldOpensMaskedAndWhatsTypedShows() {
        let saved = Money.editable(big)
        XCTAssertTrue(PrivateAmount.masked(saved, revealed: false))
        XCTAssertFalse(PrivateAmount.masked(saved, revealed: true), "A tap or focus reveals it")
        XCTAssertFalse(PrivateAmount.masked("", revealed: false), "Nothing to hide in an empty field")
        XCTAssertFalse(PrivateAmount.masked("  ", revealed: false))
        assertNoFigure(PrivateAmount.prompt(big), "Placeholder")
        XCTAssertEqual(PrivateAmount.prompt(big), Money.editable(0))
        AmountPrivacy.shared.setHidden(false)
        XCTAssertFalse(PrivateAmount.masked(saved, revealed: false))
        XCTAssertEqual(PrivateAmount.prompt(big), Money.editable(big))
    }

    /// The keypad's amount button reads its seeded figure as hidden, and a typed one as typed.
    func testTheKeypadReadsItsSeededFigureAsAmountHidden() {
        let pad = PadState(big)
        XCTAssertEqual(pad.spoken("USD"), String(localized: "Amount hidden"))
        pad.press("8")
        XCTAssertFalse(pad.fresh)
        XCTAssertEqual(pad.spoken("USD"), Money.exact(pad.cents ?? 0, currency: "USD"), "Typed: read as it is")
        XCTAssertEqual(PadState(0).spoken("USD"), Money.exact(0, currency: "USD"))
        AmountPrivacy.shared.setHidden(false)
        XCTAssertEqual(PadState(big).spoken("USD"), Money.exact(big, currency: "USD"))
    }

    /// A toast that names an amount ("Moved 86.17 to Rent") is announced with it hidden.
    func testAToastIsAnnouncedWithItsFigureHidden() {
        let message = String(localized: "Closed Visa. It still has a balance of \(money(-big, "USD")).")
        assertNoFigure(message, "Toast")
        assertSpokenHidden(message)
        XCTAssertTrue(AmountPrivacy.spoken(message).hasPrefix("Closed Visa."))
    }

    /// No figure is drawn as plain text (which VoiceOver reads as bullets while hidden), worded into
    /// a plain Text, put in a LabeledContent's value or read by an accessibility label unmasked:
    /// each goes through `Text(amounts:)`, `AmountText`, `spokenMoney` or `AmountPrivacy.spoken`.
    /// The widgets follow their own setting and aren't scanned.
    func testNoFigureIsDrawnOrReadOutsideTheMaskedForms() throws {
        let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("UrBudget")
        let files = try XCTUnwrap(FileManager.default.enumerator(at: root, includingPropertiesForKeys: nil), "No sources at \(root.path)")
            .compactMap { $0 as? URL }
            .filter { $0.pathExtension == "swift" && !$0.path.contains("/Widgets/") && $0.lastPathComponent != "AmountPrivacy.swift" }
        XCTAssertGreaterThan(files.count, 50, "The app's sources weren't found at \(root.path)")
        let figure = #"(money|Money\.(format|plain|plus))\("#
        let patterns = [
            #"(^|[^.\w])Text\("# + figure,
            #"(^|[^.\w])Text\("[^"]*\\\("# + figure,
            #"LabeledContent\([^)]*value: *"# + figure,
            #"\.accessibility(Label|Value)\(.*[^\w.]"# + figure,
        ].map { try! NSRegularExpression(pattern: $0) }
        var found: [String] = []
        for file in files {
            let lines = try String(contentsOf: file, encoding: .utf8).components(separatedBy: "\n")
            for (number, line) in lines.enumerated() {
                let code = line.trimmingCharacters(in: .whitespaces)
                guard !code.hasPrefix("//"), !code.contains("AmountPrivacy.spoken(") else { continue }
                let range = NSRange(line.startIndex..., in: line)
                if patterns.contains(where: { $0.firstMatch(in: line, range: range) != nil }) {
                    found.append("\(file.lastPathComponent):\(number + 1)")
                }
            }
        }
        XCTAssertEqual(found, [], "A figure drawn or read outside the masked forms")
    }

    /// The assistant's conversation file and a card's spreadsheet or CSV are shared only once the
    /// person has said yes to real figures leaving (plan 8.7).
    func testTheAssistantsFilesAreSharedOnlyOnceAsked() throws {
        let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("UrBudget")
        let text = try String(contentsOf: root.appendingPathComponent("Screens/Assistant/AssistantView.swift"), encoding: .utf8)
        let sharing = text.components(separatedBy: "\n").filter { $0.range(of: #"\bshare = "#, options: .regularExpression) != nil && !$0.contains("share = nil") }
        XCTAssertGreaterThanOrEqual(sharing.count, 2, "Found the conversation and card shares")
        for line in sharing { XCTAssertTrue(line.contains("RealValuesRequest.ask(.share"), "Shared without asking: \(line)") }
        XCTAssertTrue(text.contains(".realValuesConfirmation($realValues)"))
    }
}
