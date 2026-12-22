import XCTest
@testable import UrBudget

/// The setup walkthrough's answers, what the device keeps of them, and what its steps say
/// (Core/Setup.swift). What a budget holds and what it lacks are the engine's (setup.rs, open.rs).
final class SetupTests: XCTestCase {
    private let dollars = SetupFormat(currency: "USD", number: LibraryNumberFormat(decimal: ".", group: ",", symbol: "before"), date: "mdy")
    private let euros = SetupFormat(currency: "EUR", number: LibraryNumberFormat(decimal: ",", group: ".", symbol: "after"), date: "dmy")
    private var defaults: UserDefaults!

    override func setUp() {
        defaults = UserDefaults(suiteName: "setup-tests")
        defaults.removePersistentDomain(forName: "setup-tests")
    }

    private func draft(_ format: SetupFormat? = nil) -> SetupDraft {
        var draft = SetupDraft(name: " Home ", format: format ?? dollars)
        draft.accounts = [
            SetupAccount(name: " Checking ", type: "checking", balance: "3,200.00"),
            SetupAccount(name: "Visa", type: "creditCard", balance: "420"),
            SetupAccount(name: "  ", type: "savings", balance: "9.99"),
        ]
        draft.leftOut = ["1.2"]
        draft.added = ["", "Dog"]
        draft.amounts = ["0.0": SetupAmount(text: "1500"), "1.3": SetupAmount(text: "900", yearly: true), "+1": SetupAmount(text: "-40"), "1.0": SetupAmount(text: "x")]
        draft.income = "5000"
        return draft
    }

    /// Typed accounts always count; the categories and what they cost, only once someone has been
    /// through the second step. A card's balance is its size, with whether it's owed.
    func testAnswersHoldWhatWasAnsweredUpToAStep() {
        let early = draft().answers(at: 2)
        XCTAssertEqual(early.text("name"), "Home")
        XCTAssertEqual(early["accounts"], [["name": "Checking", "type": "checking", "balance": 320_000, "balanceMode": "signed"],
                                           ["name": "Visa", "type": "creditCard", "balance": 42_000, "balanceMode": "owed"]])
        XCTAssertFalse(early.has("template"))
        XCTAssertFalse(early.has("expectedIncome"))
        let answers = draft().answers(at: 3)
        XCTAssertEqual(answers.text("template"), "everyday")
        XCTAssertEqual(answers["leftOut"], ["1.2"])
        XCTAssertEqual(answers["added"], ["", "Dog"])
        // One that doesn't read counts as blank; a minus means the same.
        XCTAssertEqual(answers["amounts"], [["category": "+1", "amount": 4_000, "period": "month"], ["category": "0.0", "amount": 150_000, "period": "month"],
                                            ["category": "1.3", "amount": 90_000, "period": "year"]])
        XCTAssertEqual(answers.long("expectedIncome"), 500_000)
    }

    /// The engine takes the answers as they're sent, and the budget holds what was typed.
    func testTheEngineBuildsTheBudgetFromTheAnswers() throws {
        let reply = try NativeCore.engine("setupDraft", params: ["answers": draft().answers(at: 4), "month": .string(Dates.currentMonth)])
        let budget = reply["budget"]
        XCTAssertEqual(budget.text("name"), "Home")
        XCTAssertEqual(budget.rows("accounts").map { $0.long("openingBalance") }, [320_000, -42_000])
        XCTAssertEqual(budget.long("expectedIncome"), 500_000)
        XCTAssertTrue(budget.rows("categories").contains { $0.text("name") == "Dog" && $0.long("target") == 4_000 })
        let plan = SetupPlan(reply["plan"])
        XCTAssertEqual(plan.have, 320_000)
        // Rent 1500, 900 a year is 75 a month, the dog 40, and what's owed on the card.
        XCTAssertEqual([plan.total, plan.toCards, plan.short, plan.left], [150_000 + 7_500 + 4_000 + 42_000, 42_000, 0, 320_000 - 203_500])
        XCTAssertEqual(plan.card, "Visa")
        XCTAssertNotNil(plan.spare)
    }

    /// Amounts are typed in the draft's own format, whatever budget (or none) is open.
    func testAmountsReadInTheDraftsFormat() throws {
        XCTAssertEqual(try euros.cents("1.234,50"), 123_450)
        XCTAssertEqual(try dollars.cents("1,234.50"), 123_450)
        XCTAssertNil(try dollars.cents("  "))
        XCTAssertThrowsError(try dollars.cents("12.345"))
        XCTAssertEqual(euros.loose("12.345x"), 0)
        XCTAssertEqual(euros.editable(123_450), "1234,50")
        XCTAssertEqual(dollars.exact(123_450), "$1,234.50")
        XCTAssertEqual(dollars.with(currency: "SAR").number.symbol, "after")
        // A year's amount covers itself in twelve months.
        XCTAssertEqual(SetupAmount.monthly(100, yearly: true), 9)
        XCTAssertEqual(SetupAmount.monthly(1_200, yearly: true), 100)
    }

    func testACardsMinusMeansOwed() {
        var card = SetupAccount(name: "Visa", type: "creditCard", positive: true)
        card.type(balance: " −420.00")
        XCTAssertEqual([card.balance, "\(card.positive)"], ["420.00", "false"])
        var cash = SetupAccount(name: "Checking")
        cash.type(balance: "-20")
        XCTAssertEqual(cash.answer(dollars).long("balance"), -2_000)
    }

    /// Another set has other categories in the same places: what was left out and typed goes with
    /// the old one, and what was added stays.
    func testChoosingAnotherTemplateKeepsOnlyWhatWasAdded() throws {
        var draft = draft()
        draft.choose(template: "everyday")
        XCTAssertEqual(draft.leftOut, ["1.2"])
        draft.choose(template: "student")
        XCTAssertEqual(draft.leftOut, [])
        XCTAssertEqual(Array(draft.amounts.keys), ["+1"])
        let student = try XCTUnwrap(BudgetTemplate.all().first { $0.id == "student" })
        let categories = draft.categories(student, own: "Other")
        XCTAssertEqual(categories.count, student.places.count + 1)
        XCTAssertEqual(categories.last, SetupCategory(id: "+1", name: "Dog", group: "Other"))
        XCTAssertEqual(categories.first?.id, "0.0")
    }

    func testTheDraftIsKeptAsTyped() {
        var typed = draft(euros)
        typed.step = 3
        typed.accounts[1].positive = true
        XCTAssertNil(SetupDraft.load(defaults))
        typed.save(defaults)
        let back = SetupDraft.load(defaults)
        XCTAssertEqual(back?.answers(at: 4), typed.answers(at: 4))
        XCTAssertEqual(back?.step, 3)
        XCTAssertEqual(back?.format, euros)
        XCTAssertEqual(back?.amounts, typed.amounts)
        XCTAssertEqual(back?.accounts.map(\.balance), typed.accounts.map(\.balance))
        SetupDraft.clear(defaults)
        XCTAssertNil(SetupDraft.load(defaults))
        // One that lost parts is a new draft where they were.
        defaults.set(#"{"currency":"USD","step":9,"accounts":[{"type":"boat"}],"amounts":[]}"#, forKey: SetupDraft.key)
        let partial = SetupDraft.load(defaults)
        XCTAssertEqual(partial?.step, 4)
        XCTAssertEqual(partial?.accounts.map(\.type), ["checking"])
        XCTAssertEqual(partial?.template, "everyday")
        defaults.set("not json", forKey: SetupDraft.key)
        XCTAssertNil(SetupDraft.load(defaults))
    }

    func testABudgetsMarkIsKeptAndSaysWhatItsCardShows() {
        XCTAssertNil(SetupMark.load("a", defaults))
        let mark = SetupMark(card: false, assigned: true, keep: .file, ready: true)
        mark.save("a", defaults)
        XCTAssertEqual(SetupMark.load("a", defaults), mark)
        XCTAssertNil(SetupMark.load("b", defaults))

        let left = SetupStatus(left: [3, 5])
        XCTAssertNil(left.card(nil))
        XCTAssertEqual(left.card(SetupMark()), .steps([3, 5]))
        XCTAssertNil(left.card(SetupMark(card: false)))
        XCTAssertEqual(left.card(SetupMark(keep: .bank, ready: true)), .ready(.bank))
        XCTAssertNil(SetupStatus(left: []).card(SetupMark()))
        // A sample or an import was set up somewhere else.
        XCTAssertNil(SetupStatus(left: [1], offered: false).card(SetupMark(keep: .type, ready: true)))
    }

    /// The engine's answers about a budget (shared/fixtures/setup-status.json, which holds the
    /// desktop to the same), read as the app reads them.
    func testTheStatusIsTheEngines() throws {
        let budget = try NativeCore.engine("defaultBudget", params: ["name": "New", "currency": "USD", "template": "everyday"])
        let status = SetupStatus(try NativeCore.engine("setupStatus", budget: budget, params: SetupStatus.params(unassigned: 0, mark: nil)))
        XCTAssertEqual(status, SetupStatus(left: [1, 3, 5], offered: true, takeIn: true))
        let page = SetupPage(try NativeCore.engine("setupPage", budget: budget))
        XCTAssertEqual(page.groups.map(\.name), ["Bills", "Needs", "Wants", "Savings"])
        XCTAssertTrue(page.categories.allSatisfy { $0.unused && $0.plain && $0.target == 0 })
        XCTAssertEqual(page.costed.count, 16)
    }

    // MARK: What the steps say

    private func shown(_ cents: Int64) -> String { "$\(cents / 100)" }

    func testWhatTheMoneyComesTo() {
        let rows = draft().accounts
        let cash = SetupNotes.cash(nil, rows, dollars), cards = SetupNotes.cards(nil, rows, dollars)
        // The one without a name isn't an account yet.
        XCTAssertEqual(cash, 320_000)
        XCTAssertEqual(cards, [SetupNotes.Card(name: "Visa", owed: 42_000)])
        XCTAssertEqual(SetupNotes.accounts(cash: cash, cards: cards, shown).text, "You have $3200 to plan with, and owe $420 on cards.")
        XCTAssertEqual(SetupNotes.accounts(cash: cash, cards: [], shown).text, "You have $3200 to plan with.")
        XCTAssertEqual(SetupNotes.cost(100_000, cash: cash, cards: cards, shown).text, "Your month costs $1000, plus $420 owed on Visa. You have $3200.")
        XCTAssertEqual(SetupNotes.cost(100_000, cash: cash, cards: cards + cards, shown).text, "Your month costs $1000, plus $840 owed on your cards. You have $3200.")
        XCTAssertEqual(SetupNotes.cost(100_000, cash: cash, cards: [], shown).text, "Your month costs $1000. You have $3200.")
    }

    func testWhyAStepCantGoOn() {
        XCTAssertEqual(SetupNotes.accountsProblem([SetupAccount()], existing: 0, dollars), "Add one account with a name to go on.")
        XCTAssertNil(SetupNotes.accountsProblem([SetupAccount()], existing: 1, dollars))
        XCTAssertEqual(SetupNotes.accountsProblem([SetupAccount(balance: "5")], existing: 1, dollars), "Give the account a name, or clear its balance.")
        XCTAssertNotNil(SetupNotes.accountsProblem([SetupAccount(name: "A", balance: "5.555")], existing: 0, dollars))
        XCTAssertNil(SetupNotes.amountsProblem(["", "12", "3.50"], dollars))
        XCTAssertNotNil(SetupNotes.amountsProblem(["", "12 apples"], dollars))
    }

    func testThePlanSaysTheMonthThenTheCards() {
        var plan = SetupPlan()
        XCTAssertTrue(plan.month(false, shown).text.hasPrefix("There's nothing to assign yet."))
        XCTAssertEqual(plan.tone(false), .plain)
        plan.total = 10_000
        XCTAssertEqual(plan.month(false, shown).text, "All of it has a job.")
        plan.left = 5_000
        XCTAssertEqual(plan.month(false, shown).text, "$50 is left over. It stays in Unassigned for next month.")
        plan.spare = "Emergency fund"
        XCTAssertEqual(plan.month(false, shown).text, "$50 is left over. Put it in Emergency fund, or keep it for next month.")
        XCTAssertEqual(plan.month(true, shown).text, "All of it has a job.")
        XCTAssertEqual([plan.spared(true), plan.spared(false)], [5_000, 0])
        plan.short = 2_000
        XCTAssertTrue(plan.month(false, shown).text.hasPrefix("Your month costs $20 more than you have right now."))
        XCTAssertEqual(plan.tone(false), .warning)
        XCTAssertNil(plan.cards(shown))

        plan = SetupPlan()
        (plan.cards, plan.card, plan.toCards, plan.owed, plan.cardsShort) = (1, "Visa", 10_000, 42_000, 32_000)
        XCTAssertEqual(plan.month(false, shown).text, "Everything this month is covered.")
        XCTAssertEqual(plan.cards(shown)?.text, "$100 of the $420 you owe on Visa is set aside; the other $320 waits for payday.")
        plan.toCards = 0
        XCTAssertEqual(plan.cards(shown)?.text, "The $420 you owe on Visa waits for payday.")
        (plan.cards, plan.card) = (2, nil)
        XCTAssertEqual(plan.cards(shown)?.text, "The $420 you owe on your cards waits for payday.")
        (plan.toCards, plan.cardsShort) = (42_000, 0)
        XCTAssertEqual(plan.cards(shown)?.text, "$420 is set aside to pay your cards.")
        plan.cards = 1
        XCTAssertEqual(plan.cards(shown)?.text, "$420 is set aside to pay your card.")
    }

    /// Only the figures are bold, even one that reads like another part of the sentence.
    func testOnlyFiguresAreBold() {
        let line = SetupLine(["12", "Visa 12"]) { "Visa 12: \($0[0]) of \($0[1])." }
        XCTAssertEqual(line.parts.map(\.text), ["Visa 12: ", "12", " of ", "Visa 12", "."])
        XCTAssertEqual(line.parts.map(\.figure), [false, true, false, true, false])
        XCTAssertEqual(String(line.styled.characters), "Visa 12: 12 of Visa 12.")
    }
}

/// The walkthrough end to end on a real library: a draft made into a budget and funded, and an
/// open budget's steps saved as edits.
@MainActor
final class SetupFlowTests: XCTestCase {
    private func wait(_ what: String, _ done: @escaping () -> Bool) async throws {
        for _ in 0..<400 where !done() { try await Task.sleep(for: .milliseconds(25)) }
        XCTAssertTrue(done(), what)
    }

    private func makeStore() async throws -> BudgetStore { BudgetStore(repository: try await TestLibrary.repository()) }

    func testADraftBecomesAFundedBudgetOnce() async throws {
        let store = try await makeStore()
        SetupDraft.clear()
        let flow = SetupFlow(SetupSession.Request(), store: store)
        await flow.start()
        XCTAssertEqual(flow.step, 1)
        flow.next()
        XCTAssertEqual(flow.error, "Add one account with a name to go on.")
        flow.answers.format = SetupFormat(currency: "USD", number: LibraryNumberFormat(symbol: "before"), date: "mdy")
        flow.answers.accounts = [SetupAccount(name: "Checking", balance: "1000")]
        XCTAssertNil(flow.error)
        flow.next()
        XCTAssertEqual(flow.step, 2)
        flow.answers.leftOut = ["0.1"]
        flow.answers.added = ["Dog"]
        flow.next()
        XCTAssertEqual(flow.step, 3)
        XCTAssertEqual(flow.costed.last?.name, "Dog")
        flow.answers.amounts = ["0.0": SetupAmount(text: "600"), "+0": SetupAmount(text: "40")]
        XCTAssertEqual(flow.cost, 64_000)
        XCTAssertFalse(flow.noteWarns)
        // Left here, the answers are kept.
        XCTAssertEqual(SetupDraft.load()?.step, 3)
        flow.next()
        XCTAssertFalse(flow.ready)
        await flow.loadPlan()
        XCTAssertEqual(flow.plan?.total, 64_000)
        flow.toSpare = true
        flow.next()
        try await wait("the budget is made and funded") { flow.step == 5 }
        XCTAssertNil(SetupDraft.load())
        let month = Dates.currentMonth
        let budget = try XCTUnwrap(store.budget)
        XCTAssertEqual(budget.rows("accounts").map { $0.text("name") }, ["Checking"])
        XCTAssertEqual(store.summary?.long("readyToAssign"), 0)
        XCTAssertEqual(budget.rows("assignments").filter { $0.text("month") == month }.reduce(0) { $0 + $1.long("amount") }, 100_000)
        XCTAssertEqual(SetupMarks.shared.mark(store.budgetKey), SetupMark(card: true, assigned: true))
        flow.keep = .file
        flow.next()
        XCTAssertTrue(flow.closed)
        XCTAssertEqual(SetupMarks.shared.mark(store.budgetKey), SetupMark(card: true, assigned: true, keep: .file, ready: true))
        // The money's jobs are one change to take back.
        store.undo()
        try await wait("undone in one step") { store.summary?.long("readyToAssign") == 100_000 }
    }

    func testAnOpenBudgetsStepsAreEachOneChange() async throws {
        let store = try await makeStore()
        store.createBudget(name: "Empty", currency: "USD", template: "empty")
        try await wait("a budget") { store.budget != nil && !store.busy }
        let flow = SetupFlow(SetupSession.Request(step: 1), store: store)
        await flow.start()
        XCTAssertFalse(flow.canGoBack)
        flow.answers.accounts = [SetupAccount(name: "Checking", balance: "500"), SetupAccount(name: "Visa", type: "creditCard", balance: "200")]
        flow.next()
        try await wait("accounts saved") { flow.step == 2 && !flow.busy }
        XCTAssertEqual(flow.page?.accounts.map(\.balance), [50_000, -20_000])
        XCTAssertNil(flow.existing)
        flow.next()
        try await wait("categories saved") { flow.step == 3 && !flow.busy }
        XCTAssertEqual(store.budget?["groupOrder"].array.prefix(4).map(\.string), ["Bills", "Needs", "Wants", "Savings"])
        let first = try XCTUnwrap(flow.costed.first)
        flow.answers.amounts[first.id] = SetupAmount(text: "1200", yearly: true)
        flow.next()
        try await wait("amounts saved") { flow.step == 4 && !flow.busy }
        XCTAssertEqual(store.budget?.row("categories", id: first.id)?.long("target"), 10_000)
        // Back at the third step, it opens on what the budget says.
        flow.back()
        XCTAssertEqual(flow.answers.amounts[first.id], SetupAmount(text: "100.00"))
        // Leaving a category out from the second step takes it away.
        flow.back()
        flow.removed = [first.id]
        flow.next()
        try await wait("left out") { flow.step == 3 && !flow.busy }
        XCTAssertNil(store.budget?.row("categories", id: first.id))
        store.undo()
        try await wait("put back in one step") { store.budget?.row("categories", id: first.id) != nil }
        XCTAssertFalse(flow.closed)
        // Another budget opened under it ends it, before anything is saved to that one.
        store.createBudget(name: "Another", currency: "USD", template: "empty")
        try await wait("another budget") { store.budget?.text("name") == "Another" && !store.busy }
        await flow.read()
        XCTAssertTrue(flow.closed)
    }
}
