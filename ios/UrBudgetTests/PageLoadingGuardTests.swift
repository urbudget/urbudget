import XCTest

/// Keeps loading in one place (UI/PageLoading.swift): a page shows that it's working through the
/// shared pieces (`pageProgress`, `ProgressRow`, `ProgressMark`, `SlowSpinner`), which say nothing
/// for quick work and keep their place, and waits through `whenSlow`. A spinner or a delay of a
/// page's own is how a flashing spinner, or a page pushed about, gets back in.
final class PageLoadingGuardTests: XCTestCase {
    /// The places allowed a spinner, by file and declaration (`Type.member`), each with why.
    /// Determinate progress (`ProgressView(value: done, total: all)`) isn't a spinner and needs none.
    private static let spinners: [String: String] = [
        "UI/PageLoading.swift:View.pageProgress": "The page's own spinner, in the middle while it has nothing to show yet, once that's slow.",
        "UI/PageLoading.swift:ProgressRow.body": "The shared row with what it waits for, shown by its caller once slow.",
        "UI/PageLoading.swift:ProgressMark.body": "The shared small spinner that waits a moment and keeps its place.",
        "UI/Components.swift:SlowSpinner.body": "The shared spinner a button gives way to once its work is slow.",
    ]

    /// The places allowed a delay in milliseconds of their own, each with why. Loading states
    /// wait through `whenSlow` instead.
    private static let delays: [String: String] = [
        "Screens/Budget/SetupWalkthrough.swift:SetupWalkthrough.answers": "Return's next field is brought to the middle once iOS has brought it in at the keyboard's edge.",
        "UI/Pickers.swift:PickedAfterSearch.body": "Waits out the search field's closing animation before going back.",
        "UI/FoldingHead.swift:FoldingHead.moved": "Waits for a page to stop scrolling before the pages beside it take its place under the head.",
        "Core/HostEvents.swift:HostEvents.start": "How often the engine's events are asked for.",
        "Core/SyncCoordinator.swift:SyncCoordinator.syncNow": "The sync state's one 'syncing' flag, shared by every screen that shows it, lives in the coordinator, not a view.",
        "App/DebugSyncQA.swift:SyncQA.run": "A debug build's sync check waiting for the budget to open.",
        "Screens/Assistant/AssistantController.swift:AssistantController.reloadThread": "Gathers a burst of the assistant's events into one read.",
        "Screens/Assistant/AssistantController.swift:AssistantController.scheduleStreamPublish": "How often a reply being written is drawn.",
        "Screens/Assistant/AssistantController.swift:AssistantController.choose": "Gathers quick choices on a card into one request.",
        "Screens/Assistant/AssistantView.swift:AssistantView.body": "How often a running reply catches up on events it missed.",
        "Screens/Assistant/AssistantView.swift:AssistantView.toEnd": "Keeps a reply's end in view while its last lines are laid out.",
        "Screens/Assistant/AssistantView.swift:AssistantReplyActions.body": "How long a reply's Copy shows its checkmark once it has copied.",
        "Screens/Assistant/AssistantView.swift:AssistantView.fromWidget": "A widget's question waits for the assistant's status to arrive before it's sent.",
        "Screens/Planning/LoanPlannerView.swift:LoanEditor.project": "Typing settles before the payoff plan is worked out.",
        "Screens/Planning/LoanPlannerView.swift:LoanEditor.solve": "Typing settles before the payment needed is worked out.",
        "Screens/Planning/LoanPlannerView.swift:LoanPaymentSheet.plannedSection": "Typing settles before a planned payment's preview is asked for.",
        "Screens/Planning/LoanPayoffViews.swift:LoanCompareView.load": "Typing the monthly amount settles before the comparison is worked out.",
        "Screens/Planning/LoanPayoffViews.swift:LoanPlanForm.loadChanges": "Typing settles before the plan's preview and the categories it changes are asked for.",
        "Screens/Planning/LoanPayoffViews.swift:LoanReshapeSheet.loadPreview": "Typing settles before the payment lines' preview is asked for.",
        "Screens/Planning/LoanPayoffViews.swift:LoanStatementSheet.body": "Typing settles before the lender's charge's preview is asked for.",
        "Screens/Planning/PayeesView.swift:PayeeRuleEditor.preview": "Typing settles before the rule is tried on every transaction.",
        "Screens/Imports/BankFileImportView.swift:BankFileImportView.applyFix": "Waits for a change made by hand to finish before a card's fixes go on top of it.",
        "Screens/Imports/YnabImportView.swift:YnabImportView.loadPlans": "A pasted token settles before YNAB is asked for its plans.",
        "Screens/Transactions/TransactionsList.swift:TransactionsList.decorated": "Typing settles before the register searches.",
        "Screens/Reports/ReportsView.swift:ReportPage.loadData": "Filters ticked in quick succession ask the engine once.",
        "Screens/Reports/ReportsView.swift:ReportPage.loadPortfolio": "Filters ticked in quick succession ask the engine once.",
        "Screens/Reports/ReportsView.swift:ReportPage.loadSheet": "Filters ticked in quick succession ask the engine once.",
        "Screens/Budget/BudgetView.swift:BudgetView.mark": "Lets the list take the rows it just unfolded before scrolling to them.",
        "Screens/Budget/ArrangeCategories.swift:ArrangeCategoriesView.body": "Lets the sheet finish rising before scrolling to the category it was opened on.",
        "Screens/Budget/BudgetView.swift:BudgetView.startTour": "Lets the list finish scrolling to its top, and a sheet or page that asked for the tour go, before the tour reads where its controls are.",
        "Screens/Budget/GuideOnBudget.swift:GuideTourOverlay.body": "Lets the bubble finish moving to the next stop before VoiceOver reads it.",
        "Screens/Budget/GuideOnBudget.swift:GuideTourStarter.start": "Lets the page's help (or a lesson) finish closing, and the tab come in, before a page's tour reads where its controls are.",
        "Screens/Budget/GuideJourney.swift:GuideCheckinSheet.body": "Lets the transaction form over the register finish closing before the check-in comes back once everything has a category.",
        "Screens/Budget/GuideLearn.swift:GuideLearnView.body": "Lets Learn lay out its lessons and terms before scrolling to the one search opened it on.",
        "Screens/Transactions/TransactionsList.swift:TransactionsList.focus": "Lets the register take the rows it just reached before scrolling to the transaction search opened it on.",
        "Screens/Budget/PlanAheadView.swift:PlanPager.body": "A finger sliding along the planner's bars passes many months: the page shows the one it rests on, rather than building each.",
        "Screens/Budget/PlanAheadView.swift:PlanPager.prepare": "The planner's pages either side are made ready once the swipe or the fade before them is over, one at a time, so none is built while one moves.",
        "Screens/Budget/PlanAheadParts.swift:LitWhenChanged.body": "How long a figure that just changed stays lit.",
        "Screens/Budget/BudgetView.swift:BudgetView.openCheckin": "Lets Settings (Help) or a sheet over Budget finish closing before the weekly check-in's sheet rises in its place.",
    ]

    private struct Found {
        var spinners: [String: [String]] = [:]
        var delays: [String: [String]] = [:]
    }

    private var sources: URL {
        URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("UrBudget")
    }

    // Any way of making a spinner: `ProgressView()`, with a label, a closure, `.init`, or a value of nil.
    private static let spinner = try! NSRegularExpression(pattern: #"\bProgressView\s*(\.init\s*)?[\(\{]"#)
    // A value that's there: not `nil` (the spaces before it are taken whole, so they can't be
    // given back to let the check pass on a space).
    private static let determinate = try! NSRegularExpression(pattern: #"\bProgressView\s*(\.init\s*)?\(\s*value:\s*+(?!nil\b)"#)
    private static let delay = try! NSRegularExpression(pattern: #"Task\.sleep\(\s*for:\s*\.milliseconds\("#)
    private static let declaration = try! NSRegularExpression(
        pattern: #"^(\s*)(?:@\w+(?:\([^)]*\))?\s+)*(?:(?:private|fileprivate|public|internal|static|override|nonisolated|mutating|final|lazy)\s+)*(func|struct|class|enum|extension|var|init)\b\s*(\w*)"#)

    private static func matches(_ expression: NSRegularExpression, _ line: String) -> Bool {
        expression.firstMatch(in: line, range: NSRange(line.startIndex..., in: line)) != nil
    }

    /// Every spinner and delay in the app's sources, by the declaration they're in.
    private func scan() throws -> Found {
        // Ask for relative paths so symlinks in the checkout cannot change the allowlist keys.
        let root = sources
        let files = try FileManager.default.subpathsOfDirectory(atPath: root.path)
            .filter { $0.hasSuffix(".swift") }
        XCTAssertGreaterThan(files.count, 50, "The app's sources weren't found at \(root.path)")
        var found = Found()
        for path in files {
            let file = root.appendingPathComponent(path)
            var types: [(indent: Int, name: String)] = []
            var member = ""
            for line in try String(contentsOf: file, encoding: .utf8).components(separatedBy: "\n") {
                if line.trimmingCharacters(in: .whitespaces).hasPrefix("//") { continue }
                if let match = Self.declaration.firstMatch(in: line, range: NSRange(line.startIndex..., in: line)) {
                    let indent = Range(match.range(at: 1), in: line).map { line[$0].count } ?? 0
                    let kind = Range(match.range(at: 2), in: line).map { String(line[$0]) } ?? ""
                    let named = Range(match.range(at: 3), in: line).map { String(line[$0]) } ?? ""
                    let name = named.isEmpty ? kind : named
                    if ["struct", "class", "enum", "extension"].contains(kind) {
                        types.removeAll { $0.indent >= indent }
                        types.append((indent, name))
                        member = ""
                    } else if let owner = types.last(where: { $0.indent < indent }), indent == owner.indent + 4 {
                        // A member of the type around it; a local variable deeper in is not.
                        types.removeAll { $0.indent >= indent }
                        member = name
                    }
                }
                let place = "\(path):\(types.last?.name ?? "").\(member)"
                let code = line.trimmingCharacters(in: .whitespaces)
                if Self.matches(Self.spinner, line) && !Self.matches(Self.determinate, line) { found.spinners[place, default: []].append(code) }
                if Self.matches(Self.delay, line) { found.delays[place, default: []].append(code) }
            }
        }
        return found
    }

    func testNoSpinnersOutsideTheSharedPieces() throws {
        let stray = try scan().spinners.filter { Self.spinners[$0.key] == nil }
        XCTAssert(stray.isEmpty, """
            A spinner outside the shared loading pieces. Use loadPage and pageProgress for a page's data, ProgressRow \
            (once slow) for a row that says what it waits for, ProgressMark for a spinner in a fixed place, or SlowSpinner \
            for a button; or allow the place here with why:
            \(stray.sorted { $0.key < $1.key }.map { "\($0.key): \($0.value.joined(separator: " / "))" }.joined(separator: "\n"))
            """)
    }

    func testNoDelaysOfTheirOwn() throws {
        let stray = try scan().delays.filter { Self.delays[$0.key] == nil }
        XCTAssert(stray.isEmpty, """
            A delay in milliseconds outside the shared pieces. A loading state waits through whenSlow; anything else \
            (a debounce, a poll) is allowed here with why:
            \(stray.sorted { $0.key < $1.key }.map { "\($0.key): \($0.value.joined(separator: " / "))" }.joined(separator: "\n"))
            """)
    }

    func testTheAllowlistsAreStillNeeded() throws {
        let found = try scan()
        for (place, reason) in Self.spinners {
            XCTAssertFalse(reason.isEmpty, place)
            XCTAssertNotNil(found.spinners[place], "\(place) has no spinner any more: take it off the list")
        }
        for (place, reason) in Self.delays {
            XCTAssertFalse(reason.isEmpty, place)
            XCTAssertNotNil(found.delays[place], "\(place) has no delay any more: take it off the list")
        }
    }

    /// The guard itself sees every way of making a spinner, and lets determinate progress be.
    func testTheGuardSeesEverySpinner() {
        for line in ["ProgressView()", "ProgressView(\"Loading\")", "ProgressView { Text(\"x\") }", "ProgressView(label: { Text(\"x\") })",
                     "ProgressView(value: nil)", "ProgressView ()", "ProgressView.init()"] {
            XCTAssert(Self.matches(Self.spinner, line) && !Self.matches(Self.determinate, line), line)
        }
        XCTAssertTrue(Self.matches(Self.determinate, "ProgressView(value: Double(done), total: 4)"))
        XCTAssertTrue(Self.matches(Self.delay, "try? await Task.sleep(for: .milliseconds(250))"))
    }
}
