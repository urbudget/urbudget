import XCTest
@testable import UrBudget

final class ScheduleMathTests: XCTestCase {
    func testNextDatesFollowTheEngineRules() {
        // Monthly keeps the anchor's day, clamped to short months.
        XCTAssertEqual(ScheduleMath.next("2026-01-31", anchor: "2026-01-31", frequency: "monthly"), "2026-02-28")
        XCTAssertEqual(ScheduleMath.next("2026-02-28", anchor: "2026-01-31", frequency: "monthly"), "2026-03-31")
        XCTAssertEqual(ScheduleMath.next("2024-02-29", anchor: "2024-02-29", frequency: "yearly"), "2025-02-28")
        XCTAssertEqual(ScheduleMath.next("2026-11-15", anchor: "2026-11-15", frequency: "every3Months"), "2027-02-15")
        XCTAssertEqual(ScheduleMath.next("2026-10-21", anchor: "2026-10-21", frequency: "everyOtherYear"), "2028-10-21")
        // Twice a month: the anchor's day within the first half, and fifteen days on.
        XCTAssertEqual(ScheduleMath.next("2026-01-05", anchor: "2026-01-05", frequency: "twiceAMonth"), "2026-01-20")
        XCTAssertEqual(ScheduleMath.next("2026-01-20", anchor: "2026-01-20", frequency: "twiceAMonth"), "2026-02-05")
        XCTAssertEqual(ScheduleMath.next("2026-01-31", anchor: "2026-01-31", frequency: "twiceAMonth"), "2026-02-01")
        XCTAssertEqual(ScheduleMath.next("2026-02-15", anchor: "2026-01-15", frequency: "twiceAMonth"), "2026-02-28")
        XCTAssertEqual(ScheduleMath.next("2026-02-28", anchor: "2026-01-15", frequency: "twiceAMonth"), "2026-03-15")
        // Days.
        XCTAssertEqual(ScheduleMath.next("2026-12-31", anchor: "2026-12-31", frequency: "daily"), "2027-01-01")
        XCTAssertEqual(ScheduleMath.next("2026-10-21", anchor: "2026-10-21", frequency: "weekly"), "2026-10-28")
        XCTAssertEqual(ScheduleMath.next("2026-10-21", anchor: "2026-10-21", frequency: "every4Weeks"), "2026-11-18")
        // Once, unknown frequencies and bad dates have nothing after.
        XCTAssertNil(ScheduleMath.next("2026-10-21", anchor: "2026-10-21", frequency: "never"))
        XCTAssertNil(ScheduleMath.next("2026-10-21", anchor: "2026-10-21", frequency: "fortnightly"))
        XCTAssertNil(ScheduleMath.next("2026-02-30", anchor: "2026-02-01", frequency: "monthly"))
        XCTAssertEqual(ScheduleMath.dates(from: "2026-01-31", anchor: "2026-01-31", frequency: "monthly", count: 4),
                       ["2026-01-31", "2026-02-28", "2026-03-31", "2026-04-30"])
        XCTAssertEqual(ScheduleMath.dates(from: "2026-01-31", anchor: "2026-01-31", frequency: "never", count: 4), ["2026-01-31"])
    }

    func testUpcomingAndSummaryCountTheNext30Days() {
        let schedules: [JSON] = [
            ["id": "rent", "nextDate": "2026-11-01", "paused": false, "transaction": ["amount": -150_000]],
            ["id": "salary", "nextDate": "2026-10-25", "paused": false, "transaction": ["amount": 400_000]],
            ["id": "gym", "nextDate": "2026-10-22", "paused": true, "transaction": ["amount": -5_000]],
            ["id": "later", "nextDate": "2027-01-01", "paused": false, "transaction": ["amount": -1_000]],
            ["id": "done", "nextDate": .null, "paused": false, "transaction": ["amount": -1]],
        ]
        let upcoming = ScheduleMath.upcoming(schedules)
        XCTAssertEqual(upcoming.map { $0.text("id") }, ["salary", "rent", "later", "gym"])
        let summary = ScheduleMath.summary(upcoming, today: "2026-10-21")
        XCTAssertEqual(summary, ScheduleSummary(active: 3, paused: 1, dueSoon: 2, goingOut: 150_000, comingIn: 400_000))
        XCTAssertEqual(ScheduleFrequency.label("every4Weeks"), "Every 4 weeks")
        XCTAssertEqual(ScheduleFrequency.label(""), "Once")
        XCTAssertFalse(ScheduleFrequency.repeats("never"))
    }
}

/// What the schedule editor opens on is worked out before the form is made, so its first frame
/// is the one it stays on.
final class ScheduleOpeningTests: XCTestCase {
    private let budget: JSON = [
        "accounts": [["id": "closed", "kind": "cash", "archived": true], ["id": "brokerage", "kind": "tracking"], ["id": "checking", "kind": "cash"]],
        "categories": [["id": "food", "name": "Food"]],
    ]

    override func setUp() {
        Money.configure(budget: ["currency": "USD"])
    }

    func testANewScheduleStartsOnTheFirstBudgetAccountDatedTomorrow() {
        let opening = ScheduleOpening(schedule: nil, budget: budget, today: "2026-10-31")
        XCTAssertEqual(opening.account, "checking")
        XCTAssertEqual(opening.nextDate, "2026-11-01")
        XCTAssertNil(opening.amount, "Nothing on the keypad yet")
        XCTAssertEqual([opening.frequency, opening.direction, opening.category, opening.payee, opening.transfer], ["monthly", "out", "", "", ""])
        XCTAssertFalse(opening.paused)
        XCTAssertFalse(opening.splitMode)
        XCTAssertTrue(opening.splits.isEmpty)
        XCTAssertEqual(opening.id.count, 36, "An id of its own, which the save and the entering both use")
        // With only tracking accounts it's the first of those; with none, there's none to start on.
        XCTAssertEqual(ScheduleOpening(schedule: nil, budget: ["accounts": [["id": "brokerage", "kind": "tracking"]]], today: "2026-10-31").account, "brokerage")
        XCTAssertEqual(ScheduleOpening(schedule: nil, budget: [:], today: "2026-10-31").account, "")
    }

    func testASavedScheduleOpensOnItsOwnFields() {
        let rent: JSON = ["id": "rent", "nextDate": "2026-11-05", "frequency": "monthly", "paused": true,
                          "transaction": ["accountId": "checking", "payee": "Landlord", "memo": "Flat", "flag": "red", "amount": -150_000,
                                          "transferAccountId": .null,
                                          "splits": [["categoryId": "food", "amount": -100_000, "memo": "Half"],
                                                     ["categoryId": .null, "unassigned": true, "amount": -50_000]]]]
        let opening = ScheduleOpening(schedule: rent, budget: budget, today: "2026-10-31")
        XCTAssertEqual([opening.id, opening.account, opening.payee, opening.transfer, opening.memo, opening.flag], ["rent", "checking", "Landlord", "", "Flat", "red"])
        XCTAssertEqual([opening.nextDate, opening.frequency, opening.direction, opening.category], ["2026-11-05", "monthly", "out", "food"])
        XCTAssertTrue(opening.paused)
        XCTAssertEqual(opening.amount, 150_000, "The keypad has the amount without its sign")
        XCTAssertTrue(opening.splitMode)
        XCTAssertEqual(opening.splits.map(\.category), ["food", Unassigned])
        XCTAssertEqual(opening.splits.map(\.amount), ["1000.00", "500.00"])
        XCTAssertEqual(opening.splits.map(\.memo), ["Half", ""])

        // Income with no category opens on Unassigned, marked or not; a frequency this app doesn't
        // know reads as once, and a schedule with no next date gets tomorrow's.
        let salary: JSON = ["id": "salary", "nextDate": .null, "frequency": "fortnightly",
                            "transaction": ["accountId": "checking", "payee": "Work", "amount": 400_000, "splits": [["categoryId": .null, "amount": 400_000]]]]
        let income = ScheduleOpening(schedule: salary, budget: budget, today: "2026-10-31")
        XCTAssertEqual([income.direction, income.category, income.frequency, income.nextDate], ["in", Unassigned, "never", "2026-11-01"])
        XCTAssertEqual(income.amount, 400_000)
        XCTAssertFalse(income.splitMode)
    }
}

final class LoanMathTests: XCTestCase {
    override func setUp() {
        Money.configure(budget: ["currency": "USD"])
    }

    func testRatesReadAndWriteAsTyped() throws {
        XCTAssertEqual(LoanMath.rateText(5125), "5.125")
        XCTAssertEqual(LoanMath.rateText(5000), "5")
        XCTAssertEqual(LoanMath.rateText(5250), "5.25")
        XCTAssertEqual(LoanMath.rateText(0), "0")
        XCTAssertEqual(LoanMath.rateText(5125, decimal: ","), "5,125")
        XCTAssertEqual(try LoanMath.parseRateChange("5.125"), 5125)
        XCTAssertEqual(try LoanMath.parseRateChange("  4.5 % "), 4500)
        XCTAssertEqual(try LoanMath.parseRateChange("5,5", decimal: ","), 5500)
        XCTAssertEqual(try LoanMath.parseRateChange("1000"), 1_000_000)
        for bad in ["1000.001", "abc", "5.1234", "-1", "", "99999999999999999999"] {
            XCTAssertThrowsError(try LoanMath.parseRateChange(bad), bad)
        }
        XCTAssertEqual(try LoanMath.parseRate("5.25"), 525)
        XCTAssertEqual(try LoanMath.parseRate("6 %"), 600)
        XCTAssertEqual(try LoanMath.parseRate(""), 0)
        XCTAssertThrowsError(try LoanMath.parseRate("1001"))
        XCTAssertThrowsError(try LoanMath.parseRate("five"))
        let terms: JSON = ["annualRateBasisPoints": 500, "rateHistory": [["month": "2027-01", "annualRateMilliPercent": 4250], ["month": "2026-06", "annualRateMilliPercent": 5500]]]
        XCTAssertEqual(LoanMath.rateIn(terms, month: "2026-05"), 5000)
        XCTAssertEqual(LoanMath.rateIn(terms, month: "2026-10"), 5500)
        XCTAssertEqual(LoanMath.rateIn(terms, month: "2027-03"), 4250)
    }

    func testSpansAndPlannerAmounts() {
        XCTAssertEqual(LoanMath.span(0), "0 months")
        XCTAssertEqual(LoanMath.span(1), "1 month")
        XCTAssertEqual(LoanMath.span(12), "1 year")
        XCTAssertEqual(LoanMath.span(27), "2 years 3 months")
        XCTAssertEqual(LoanMath.plannerAmount(""), 0)
        XCTAssertEqual(LoanMath.plannerAmount("25.50"), 2550)
        XCTAssertEqual(LoanMath.plannerAmount("-5"), 0)
        XCTAssertNil(LoanMath.plannerAmount("lots"))
    }

    func testDraftsRoundTripAndKeepUnknownFields() throws {
        let saved: JSON = ["accountId": "loan", "categoryId": "c", "annualRateBasisPoints": 525, "monthlyPayment": 50_000, "monthlyFees": 0,
                           "rateHistory": [["month": "2027-01", "annualRateMilliPercent": 4875, "note": "kept"]], "futureField": 1]
        let draft = LoanDraft(saved: saved)
        XCTAssertEqual(draft.rate, "5.25")
        XCTAssertEqual(draft.payment, "500.00")
        XCTAssertEqual(draft.fees, "")
        XCTAssertEqual(draft.rates.map(\.rate), ["4.875"])
        let terms = try draft.terms(accountId: "loan", saved: saved, requireCategory: true)
        XCTAssertEqual(terms, saved.merging(["monthlyFees": 0]))

        var changed = draft
        changed.rates.append(LoanRateDraft(month: "2027-01", rate: "4"))
        XCTAssertThrowsError(try changed.terms(accountId: "loan", saved: saved, requireCategory: false))
        changed = draft
        changed.payment = ""
        XCTAssertThrowsError(try changed.terms(accountId: "loan", saved: saved, requireCategory: false))
        changed = draft
        changed.category = ""
        XCTAssertNoThrow(try changed.terms(accountId: "loan", saved: saved, requireCategory: false))
        XCTAssertThrowsError(try changed.terms(accountId: "loan", saved: saved, requireCategory: true))
        XCTAssertNotEqual(changed, draft)
    }

    func testLoanAccountsPaymentsAndSources() {
        let car: JSON = ["id": "car", "kind": "tracking", "accountType": "autoLoan", "openingBalance": -100_000]
        let house: JSON = ["id": "house", "kind": "tracking", "openingBalance": 300_000]
        let card: JSON = ["id": "card", "kind": "credit", "openingBalance": -5_000]
        XCTAssertTrue(LoanMath.hasLoan(car, balance: -100_000, saved: []))
        XCTAssertFalse(LoanMath.hasLoan(house, balance: 300_000, saved: []))
        XCTAssertFalse(LoanMath.hasLoan(card, balance: -5_000, saved: []))
        XCTAssertTrue(LoanMath.hasLoan(card, balance: -5_000, saved: ["card"]))

        // When the next payment falls and which payments came without interest are the engine's
        // (loanSummary, loanUncharged: PlanningEngineTests and LoanPayoffTests), not worked out here.
        let payment: JSON = ["id": "p", "date": "2026-10-03", "accountId": "checking", "amount": -20_000, "transferAccountId": "car", "splits": []]
        let budget: JSON = ["transactions": [payment, ["id": "x", "date": "2026-10-04", "accountId": "checking", "amount": -100, "splits": []]]]

        let checking: JSON = ["id": "checking", "kind": "cash", "accountType": "checking"]
        let savings: JSON = ["id": "savings", "kind": "cash", "accountType": "savings", "name": "Savings"]
        let spending: JSON = ["id": "spending", "kind": "cash"]
        XCTAssertEqual(LoanMath.defaultSource(budget, loanId: "car", sources: [savings, checking], balances: [:]), "checking")
        // An account without a type reads as checking, so it comes before savings with more in it.
        XCTAssertEqual(LoanMath.defaultSource(["transactions": []], loanId: "car", sources: [savings, spending], balances: ["savings": 9, "spending": 5]), "spending")
        XCTAssertEqual(LoanMath.defaultSource(["transactions": []], loanId: "car", sources: [savings, savings.with("id", "more")], balances: ["savings": 9, "more": 50]), "more")
        XCTAssertEqual(PlanningCardMath.defaultSource(["transactions": []], cardId: "card", sources: [savings, spending], balances: ["savings": 9, "spending": 5]), "spending")
        let paidCard: JSON = ["transactions": [["date": "2026-09-01", "accountId": "savings", "amount": -10, "transferAccountId": "card"]]]
        XCTAssertEqual(PlanningCardMath.defaultSource(paidCard, cardId: "card", sources: [checking, savings], balances: [:]), "savings")
        // Before the transactions are read for who paid it last, the form is on the usual account.
        XCTAssertEqual(PlanningCardMath.usualSource([savings, checking], balances: ["savings": 900]), "checking")
        XCTAssertEqual(PlanningCardMath.usualSource([], balances: [:]), "")
    }

    /// The card payment's form opens on the card's figures and the amount it offers, worked out
    /// before the form is made: what's set aside, else the whole balance, else the keypad.
    func testACardPaymentOpensOnWhatItCanOffer() {
        let budget: JSON = [
            "accounts": [["id": "card", "kind": "credit"], ["id": "savings", "kind": "cash", "accountType": "savings", "name": "Savings"],
                         ["id": "checking", "kind": "cash", "accountType": "checking"],
                         ["id": "closed", "kind": "cash", "accountType": "checking", "archived": true]],
            "categories": [["id": "food", "name": "Food"], ["id": "card-payment", "name": "Card", "paymentAccountId": "card"]],
        ]
        var summary: JSON = ["accounts": [["id": "card", "balance": -30_000], ["id": "savings", "balance": 900_000], ["id": "closed", "balance": 5_000_000]],
                             "categories": [["id": "food", "available": 70_000], ["id": "card-payment", "available": 20_000]]]
        XCTAssertEqual(PlanningCardMath.opening(budget, summary: summary, cardId: "card"),
                       PlanningCardMath.Opening(owed: 30_000, aside: 20_000, from: "checking", choice: "aside"))
        // Nothing set aside (or less than nothing): the whole balance.
        summary["categories"] = [["id": "card-payment", "available": -500]]
        XCTAssertEqual(PlanningCardMath.opening(budget, summary: summary, cardId: "card"),
                       PlanningCardMath.Opening(owed: 30_000, aside: 0, from: "checking", choice: "balance"))
        // Nothing owed either, or no figures at all: another amount, on the keypad.
        summary["accounts"] = [["id": "card", "balance": 1_200]]
        XCTAssertEqual(PlanningCardMath.opening(budget, summary: summary, cardId: "card"),
                       PlanningCardMath.Opening(owed: 0, aside: 0, from: "checking", choice: "other"))
        XCTAssertEqual(PlanningCardMath.opening(budget, summary: [:], cardId: "card").choice, "other")
        // A card with no payment category has nothing set aside, and no cash account leaves none to pay from.
        let bare = PlanningCardMath.opening(["accounts": [["id": "card", "kind": "credit"]]], summary: ["accounts": [["id": "card", "balance": -100]]], cardId: "card")
        XCTAssertEqual(bare, PlanningCardMath.Opening(owed: 100, aside: 0, from: "", choice: "balance"))
    }
}

final class PayeePlanningTests: XCTestCase {
    func testPayeeDetailUsageAndDifferences() {
        let budget: JSON = [
            "transactions": [
                ["id": "a", "date": "2026-10-01", "payee": "Grocer", "accountId": "checking", "amount": -1_000, "splits": [["categoryId": "food", "amount": -1_000]]],
                ["id": "b", "date": "2026-10-05", "payee": "Grocer", "accountId": "checking", "amount": -500, "splits": [["categoryId": "food", "amount": -250], ["categoryId": "home", "amount": -250]]],
                ["id": "c", "date": "2026-10-03", "payee": "Other", "accountId": "checking", "amount": -1, "splits": [["payee": "Grocer", "amount": -1]]],
            ],
            "schedules": [["id": "s", "transaction": ["payee": "Grocer", "splits": []]]],
            "payeeRules": [["id": "r", "match": "GROC", "payee": "Grocer"]],
        ]
        let detail = PayeeDetail(budget: budget, name: "Grocer")
        XCTAssertEqual(detail.count, 2)
        XCTAssertEqual(detail.total, -1_500)
        XCTAssertEqual(detail.recent.map(\.id), ["b", "a"])
        XCTAssertEqual(detail.recent.first?.splits, 2)
        // A line with a subcategory is named by its path, as the register names it (A6-F71).
        var withChild = budget
        withChild["accounts"] = [["id": "checking", "name": "Checking", "kind": "checking", "onBudget": true]]
        withChild["categories"] = [["id": "food", "name": "Groceries"]]
        withChild["subcategories"] = [["id": "produce", "categoryId": "food", "name": "Produce"]]
        withChild["transactions"] = [["id": "a", "date": "2026-10-01", "payee": "Grocer", "accountId": "checking", "amount": -1_000,
                                      "splits": [["categoryId": "food", "subcategoryId": "produce", "amount": -1_000]]]]
        XCTAssertEqual(PayeeDetail(budget: withChild, name: "Grocer").recent.first?.categoryPath, subcategoryPath("Groceries", "Produce"))
        let usage = PayeeUsage(budget: budget, name: "Grocer")
        XCTAssertEqual([usage.transactions, usage.schedules, usage.rules], [3, 1, 1])
        XCTAssertEqual(usage.description, "3 transactions, 1 schedule, 1 rule")
    }

    /// The bank text a payee's editor offers as bank names: what its transactions carry that the
    /// rules would name otherwise, each text once, in the transactions' order, up to the limit.
    func testBankTextSeenOnAPayeesTransactionsIsOfferedOnce() {
        func bank(_ id: String, _ payee: String, _ raw: String) -> JSON { ["id": .string(id), "payee": .string(payee), "importedPayee": .string(raw)] }
        let rules: [JSON] = [["id": "r1", "match": "AMZN Mktp", "payee": "Amazon"], ["id": "r2", "match": "blue bottle", "payee": "Cafe"]]
        let budget: JSON = [
            "payeeRules": .array(rules),
            "transactions": [
                bank("1", "Amazon", "AMZN Mktp US*2K4AB"),    // A rule already names it Amazon.
                bank("2", "Amazon", "Amazon.com*1A2B3"),
                bank("3", "Amazon", "AMAZON.COM*1a2b3"),      // The same text, written another way.
                bank("4", "Other", "PRIME VIDEO 4455"),       // Another payee's.
                bank("5", "Amazon", "  "),                    // Typed by hand: no bank text.
                bank("6", "Amazon", "SQ *BLUE BOTTLE 0042"),  // A rule names it Cafe.
                bank("7", "Amazon", "Prime Video 8891"),
                bank("8", "Amazon", "AMZN Mktp US*9Z9Z9"),
            ],
        ]
        let seen = BankNames.seen(budget, payee: "Amazon")
        XCTAssertEqual(seen.map(\.raw), ["Amazon.com*1A2B3", "SQ *BLUE BOTTLE 0042", "Prime Video 8891"])
        // Each comes with the text that would name it Amazon over every rule there is.
        XCTAssertEqual(seen.map(\.match), ["amazon com", "sq blue bottle 0042", "prime video"])
        XCTAssertEqual(seen.map(\.match), seen.map { BankNames.ruleFor(rules, raw: $0.raw, payee: "Amazon")?.text("match") ?? "" })
        // It stops at as many as are wanted.
        XCTAssertEqual(BankNames.seen(budget, payee: "Amazon", limit: 2).map(\.raw), ["Amazon.com*1A2B3", "SQ *BLUE BOTTLE 0042"])
        XCTAssertTrue(BankNames.seen(budget, payee: "Nobody").isEmpty)
        // Rules whose text is read once for many bank texts match as they do one at a time.
        let patterns = BankNames.patterns(rules)
        XCTAssertEqual(patterns, ["amzn mktp", "blue bottle"])
        for raw in ["AMZN Mktp US*2K4AB", "SQ *BLUE BOTTLE 0042", "Prime Video 8891", ""] {
            XCTAssertEqual(BankNames.rule(rules, patterns: patterns, for: raw), BankNames.rule(rules, for: raw), raw)
        }
    }
}

/// The planning screens' engine requests, through the real Rust engine.
final class PlanningEngineTests: XCTestCase {
    private func budget() throws -> JSON {
        Money.configure(budget: ["currency": "USD"])
        var budget = try NativeCore.engine("sampleBudget", params: ["name": "Planning", "currency": "USD", "month": .string(Dates.currentMonth)])
        try budget.upsertRecord("accounts", ["id": "loan", "name": "Car loan", "kind": "tracking", "accountType": "autoLoan",
                                             "openingBalance": -1_000_000, "archived": false])
        return budget
    }

    func testProjectionsAcceptDraftTermsAndThePayoffSolverReturnsAnAmount() throws {
        var draft = LoanDraft()
        draft.rate = "12"
        draft.payment = "100"
        let terms = try draft.terms(accountId: "loan", saved: nil, requireCategory: false)
        let projection = try NativeCore.engine("loanProjection", params: ["balance": 100_000, "terms": terms, "start": "2026-01-31"])
        XCTAssertEqual(projection.rows("schedule").first?.long("interest"), 1_000)
        XCTAssertEqual(projection.rows("schedule").last?.long("balance"), 0)
        XCTAssertEqual(projection.text("payoffDate"), projection.rows("schedule").last?.text("date"))
        let faster = try NativeCore.engine("loanProjection", params: ["balance": 100_000, "terms": terms, "start": "2026-01-31", "extra": 5_000, "lump": 0])
        XCTAssertLessThan(faster.long("totalInterest"), projection.long("totalInterest"))
        draft.rate = "0"
        let free = try draft.terms(accountId: "loan", saved: nil, requireCategory: false)
        let needed = try NativeCore.engine("loanPaymentByDate", params: ["balance": 100_000, "terms": free, "start": "2026-01-01", "due": "2026-10-01", "lump": 0])
        XCTAssertEqual(needed.isObject ? needed.long("items") : needed.int, 10_000)
    }

    func testInterestIsAddedForAPaymentEnteredBeforeTheLoanHadDetails() throws {
        var budget = try budget()
        let today = Dates.today
        let typed: JSON = ["id": "typed", "date": .string(today), "accountId": "sample-checking", "payee": "", "memo": "", "amount": -5_000,
                           "status": "uncleared", "transferAccountId": "loan", "transferStatus": "uncleared",
                           "splits": [["categoryId": "sample-transport", "amount": -5_000]]]
        budget = try NativeCore.engine("saveTransaction", budget: budget, params: ["transaction": typed])
        try budget.upsertRecord("loans", ["accountId": "loan", "categoryId": "sample-transport", "annualRateBasisPoints": 1200,
                                          "monthlyPayment": 20_000, "monthlyFees": 0, "rateHistory": []])
        // Found by the engine's classifier (loanUncharged), as the loan editor asks.
        let uncharged = { (b: JSON) in try NativeCore.engine("loanUncharged", budget: b, params: ["accountId": "loan", "asOfDate": .string(today)])["transactionIds"] }
        XCTAssertEqual(try uncharged(budget), ["typed"])
        budget = try NativeCore.engine("applyLoanPayments", budget: budget, params: ["ids": ["typed"]])
        XCTAssertEqual(try uncharged(budget), [])
        XCTAssertEqual(budget.row("transactions", id: "loan-interest:loan:\(today.prefix(7))")?.long("amount"), -10_000)

        // Recording the next payment adds no second interest charge for the month.
        let terms = try XCTUnwrap(budget.rows("loans").first)
        budget = try NativeCore.engine("loanRecord", budget: budget, params: ["terms": terms, "from": "sample-checking", "amount": 20_000,
                                                                               "date": .string(today), "id": "recorded"])
        XCTAssertNotNil(budget.row("transactions", id: "recorded"))
        XCTAssertEqual(budget.rows("transactions").count { $0.text("id").hasPrefix("loan-interest:") }, 1)
    }

    func testRulePreviewsCountWhatReapplyingChanges() throws {
        var budget = try budget()
        for (id, payee) in [("t1", "AMZN Mktp US*2K4"), ("t2", "Corner Cafe")] {
            budget = try NativeCore.engine("saveTransaction", budget: budget, params: ["transaction": [
                "id": .string(id), "date": .string(Dates.today), "accountId": "sample-checking", "payee": .string(payee), "memo": "", "amount": -1_000,
                "status": "uncleared", "transferAccountId": .null, "transferStatus": .null, "splits": [["categoryId": .null, "amount": -1_000]]]])
        }
        let rule: JSON = ["id": "r", "match": "amzn", "payee": "Amazon", "categoryId": "sample-groceries"]
        XCTAssertEqual(try PayeeRulePreview.read(budget: budget).count, 0)
        let proposed = try PayeeRulePreview.read(budget: budget, rule: rule, only: ["r"])
        XCTAssertEqual(proposed.count, 1)
        XCTAssertEqual(proposed.transactionIds, ["t1"])
        XCTAssertEqual(try PayeeRulePreview.read(budget: budget, rule: rule, only: ["other"]).count, 0)
        // Saved and applied with the preview's key, it changes exactly the transactions it listed (A13).
        let saved = try NativeCore.engine("workflow", budget: budget, params: ["action": [
            "type": "savePayeeRule", "rule": rule, "apply": true, "confirmedPreviewKey": .string(proposed.key)]])
        XCTAssertEqual(saved.row("transactions", id: "t1")?.text("payee"), "Amazon")
        XCTAssertEqual(saved.row("transactions", id: "t1")?.rows("splits").first?.text("categoryId"), "sample-groceries")
        XCTAssertEqual(saved.row("transactions", id: "t2")?.text("payee"), "Corner Cafe")
        XCTAssertEqual(try PayeeRulePreview.read(budget: saved).count, 0)
        // A key from before the transactions changed is refused, with nothing changed.
        var moved = budget
        moved = try NativeCore.engine("saveTransaction", budget: moved, params: ["transaction": [
            "id": "t3", "date": .string(Dates.today), "accountId": "sample-checking", "payee": "AMZN Digital", "memo": "", "amount": -500,
            "status": "uncleared", "transferAccountId": .null, "transferStatus": .null, "splits": [["categoryId": .null, "amount": -500]]]])
        XCTAssertThrowsError(try NativeCore.engine("workflow", budget: moved, params: ["action": [
            "type": "savePayeeRule", "rule": rule, "apply": true, "confirmedPreviewKey": .string(proposed.key)]])) { error in
            XCTAssertTrue(error.localizedDescription.hasPrefix("STALE_PREVIEW:"))
        }
        XCTAssertEqual(try PayeeRulePreview.read(budget: moved, rule: rule, only: ["r"]).transactionIds.sorted(), ["t1", "t3"])
    }

    /// Save & enter asks the engine for the schedule being saved alone ("only"): every occurrence
    /// of it that's due, each on its own date, and no other schedule that's due.
    func testEnteringOnlyOneScheduleLeavesTheOthersThatAreDue() throws {
        var budget = try budget()
        func schedule(_ id: String, from date: String, _ frequency: String) -> JSON {
            ["id": .string(id), "nextDate": .string(date), "anchorDate": .string(date), "frequency": .string(frequency), "paused": false,
             "transaction": ["id": .string("schedule:\(id)"), "date": .string(date), "accountId": "sample-checking", "payee": .string(id), "memo": "",
                             "amount": -1_000, "status": "uncleared", "flag": .null, "transferAccountId": .null, "transferStatus": .null,
                             "splits": [["categoryId": "sample-groceries", "unassigned": false, "amount": -1_000]]]]
        }
        budget["schedules"] = [schedule("rent", from: "2026-08-05", "monthly"), schedule("gym", from: "2026-09-20", "weekly"),
                               schedule("once", from: "2026-10-01", "never")]
        let reply = try NativeCore.engine("applySchedules", budget: budget, params: ["through": "2026-10-10", "only": "rent"])
        XCTAssertEqual(reply.long("count"), 3)
        let after = reply["budget"]
        let entered = after.rows("transactions").filter { $0.text("id").hasPrefix("scheduled:") }
        XCTAssertEqual(entered.map { $0.text("id") }.sorted(), ["scheduled:rent:2026-08-05", "scheduled:rent:2026-09-05", "scheduled:rent:2026-10-05"])
        XCTAssertEqual(entered.map { $0.text("date") }.sorted(), ["2026-08-05", "2026-09-05", "2026-10-05"], "Each on its own date")
        XCTAssertEqual(after.row("schedules", id: "rent")?.text("nextDate"), "2026-11-05")
        XCTAssertEqual(after.row("schedules", id: "gym")?.text("nextDate"), "2026-09-20", "Due, and left for its own entering")
        XCTAssertEqual(after.row("schedules", id: "once")?.text("nextDate"), "2026-10-01")
        // Entering what's due, as the Scheduled page does, then takes the other two.
        let rest = try NativeCore.engine("applySchedules", budget: after, params: ["through": "2026-10-10"])
        XCTAssertEqual(rest.long("count"), 4)
    }
}

private extension JSON {
    func merging(_ fields: JSON) -> JSON {
        var copy = self
        for (key, value) in fields.object { copy[key] = value }
        return copy
    }

    func with(_ key: String, _ value: JSON) -> JSON {
        var copy = self
        copy[key] = value
        return copy
    }
}

final class LoanPaymentTests: XCTestCase {
    func testAPaymentsCategoryBecomesTheLoansWhenItHadNone() {
        let budget: JSON = ["categories": [["id": "debt", "name": "Car loan"]]]
        XCTAssertTrue(LoanPayment.remembersCategory(terms: ["accountId": "loan", "categoryId": ""], budget: budget))
        XCTAssertTrue(LoanPayment.remembersCategory(terms: ["accountId": "loan"], budget: budget))
        XCTAssertTrue(LoanPayment.remembersCategory(terms: ["accountId": "loan", "categoryId": "deleted"], budget: budget), "Its category is gone")
        XCTAssertFalse(LoanPayment.remembersCategory(terms: ["accountId": "loan", "categoryId": "debt"], budget: budget))
    }

    func testAPaymentStillToComeSaysItsDay() {
        XCTAssertEqual(LoanPayment.recorded("500.00", to: "Car loan", on: "2026-11-11", today: "2026-11-11"), "Recorded a payment of 500.00 to Car loan.")
        XCTAssertEqual(LoanPayment.recorded("500.00", to: "Car loan", on: "2026-10-01", today: "2026-11-11"), "Recorded a payment of 500.00 to Car loan.")
        XCTAssertEqual(LoanPayment.recorded("500.00", to: "Car loan", on: "2026-12-01", today: "2026-11-11"),
                       "Recorded a payment of 500.00 to Car loan for \(Money.date("2026-12-01")).")
    }

    /// A first payment keeps its category on the loan, in the one change the payment is.
    func testAFirstPaymentKeepsItsCategoryInOneChange() async throws {
        let repository = try await TestLibrary.repository()
        var snapshot = try await repository.create(name: "Loan payment", currency: "USD", sample: true)
        let category = try XCTUnwrap(snapshot.budget?.rows("categories").first { $0.text("name") == "Groceries" }).text("id")
        let terms: JSON = ["accountId": "car", "categoryId": "", "annualRateBasisPoints": 500, "monthlyPayment": 50_000, "monthlyFees": 0, "rateHistory": []]
        snapshot = try await repository.edit { budget in
            try budget.upsertRecord("accounts", ["id": "car", "name": "Car loan", "kind": "tracking", "accountType": "autoLoan", "openingBalance": -1_000_000, "archived": false])
            try budget.upsertRecord("loans", terms)
        }
        XCTAssertTrue(LoanPayment.remembersCategory(terms: terms, budget: try XCTUnwrap(snapshot.budget)))
        var chosen = terms
        chosen["categoryId"] = .string(category)
        let before = snapshot
        // As LoanPaymentSheet sends it (loanRecordPayment, brief 06).
        let params = LoanPayment.params(id: "first-payment", loan: "car", from: "sample-checking", amount: 50_000, date: Dates.today, today: Dates.today,
                                        category: chosen.text("categoryId"))
        snapshot = try await repository.edit({ try $0.upsertRecord("loans", ["accountId": "car", "categoryId": .string(category)]) },
                                             then: [("loanRecordPayment", params)])
        XCTAssertEqual(snapshot.budget?.rows("loans").first { $0.text("accountId") == "car" }?.text("categoryId"), category)
        XCTAssertNotNil(snapshot.budget?.row("transactions", id: "first-payment"))
        snapshot = try await repository.undo()
        XCTAssertNil(snapshot.budget?.row("transactions", id: "first-payment"), "One undo takes the payment back")
        XCTAssertEqual(snapshot.budget?.rows("loans").first { $0.text("accountId") == "car" }?.text("categoryId"), "", "and the category with it")
        XCTAssertTrue(BudgetPatch.same(try XCTUnwrap(snapshot.budget), try XCTUnwrap(before.budget)))
    }
}

/// Covering an overspent category takes what the source can give of the overspending.
final class CoverAmountTests: XCTestCase {
    func testASourceGivesAllOfTheOverspendingOrAllItHas() {
        // Enough: all of the overspending.
        XCTAssertEqual(coverAmount(12_000, has: 50_000), 12_000)
        XCTAssertEqual(coverAmount(12_000, has: 12_000), 12_000)
        // Short of it: everything the source has.
        XCTAssertEqual(coverAmount(12_000, has: 5_000), 5_000)
        // Nothing to give, or no source yet: the amount still says what's needed.
        XCTAssertEqual(coverAmount(12_000, has: 0), 12_000)
        XCTAssertEqual(coverAmount(12_000, has: -3_000), 12_000)
        XCTAssertEqual(coverAmount(12_000, has: nil), 12_000)
    }

    func testAssigningFromUnassignedOpensWithNoAmount() {
        // Not all of Unassigned for one category.
        XCTAssertNil(moveStartAmount(fromUnassigned: true, start: 370_000, cover: nil))
        XCTAssertNil(moveStartAmount(fromUnassigned: true, start: 0, cover: nil))
        // More assigned than there is: taking it back still opens with what's short.
        XCTAssertEqual(moveStartAmount(fromUnassigned: true, start: -2_500, cover: nil), 2_500)
        // Moving from a category still opens with what it has, and covering with what the source gives.
        XCTAssertEqual(moveStartAmount(fromUnassigned: false, start: 8_000, cover: nil), 8_000)
        XCTAssertEqual(moveStartAmount(fromUnassigned: false, start: -12_000, cover: 5_000), 5_000)
    }

    /// The sheet's two ends, its amount and what it's called are worked out from the request and
    /// the month's figures before the sheet is made, so it opens as it will stay.
    func testTheSheetOpensOnItsEndsItsAmountAndItsTitle() {
        let summary: JSON = ["readyToAssign": 40_000, "categories": [
            ["id": "food", "available": 8_000], ["id": "fun", "available": -12_000], ["id": "rent", "available": 0],
        ]]
        // Out of a category with money: all it has, to somewhere still to be chosen.
        var start = MoveStart(MoveRequest(category: "food", direction: "to"), summary: summary)
        XCTAssertEqual([start.from, start.to], ["food", ""])
        XCTAssertEqual(start.amount, 8_000)
        XCTAssertEqual(start.overspent, 0)
        XCTAssertEqual(start.title, .move)

        // Covering an overspent category: from Unassigned while it has money, all of the overspending.
        start = MoveStart(MoveRequest(category: "fun", direction: "from"), summary: summary)
        XCTAssertEqual([start.from, start.to], [Unassigned, "fun"])
        XCTAssertEqual(start.amount, 12_000)
        XCTAssertEqual(start.overspent, 12_000)
        XCTAssertEqual(start.title, .cover)
        // Unassigned short of it: what it can give.
        var short = summary
        short["readyToAssign"] = .int(5_000)
        XCTAssertEqual(MoveStart(MoveRequest(category: "fun", direction: "from"), summary: short).amount, 5_000)
        // Unassigned with nothing: no source yet, and the amount still says what's needed.
        short["readyToAssign"] = .int(0)
        start = MoveStart(MoveRequest(category: "fun", direction: "from"), summary: short)
        XCTAssertEqual([start.from, start.to], ["", "fun"])
        XCTAssertEqual(start.amount, 12_000)
        XCTAssertEqual(start.title, .cover)

        // Assigning from Unassigned: no amount, so the keypad is up.
        start = MoveStart(MoveRequest(category: Unassigned, direction: "to"), summary: summary)
        XCTAssertEqual([start.from, start.to], [Unassigned, ""])
        XCTAssertNil(start.amount)
        XCTAssertEqual(start.title, .assign)
        // A widget's Assign: from Unassigned, the amount the bill is short.
        start = MoveStart(MoveRequest(category: "rent", direction: "from", from: Unassigned, amount: 30_000), summary: summary)
        XCTAssertEqual([start.from, start.to], [Unassigned, "rent"])
        XCTAssertEqual(start.amount, 30_000)
        XCTAssertEqual(start.title, .assign)

        // More assigned than there is: back into Unassigned, what's short, from somewhere to be chosen.
        short["readyToAssign"] = .int(-2_500)
        start = MoveStart(MoveRequest(category: Unassigned, direction: "from"), summary: short)
        XCTAssertEqual([start.from, start.to], ["", Unassigned])
        XCTAssertEqual(start.amount, 2_500)
        XCTAssertEqual(start.overspent, 0)
        XCTAssertEqual(start.title, .move)

        // With no figures at all (a calculation that failed), nothing is suggested.
        start = MoveStart(MoveRequest(category: "food", direction: "to"), summary: nil)
        XCTAssertEqual([start.from, start.to], ["food", ""])
        XCTAssertEqual(start.amount, 0)
    }

    /// A form with its amount on the keypad keeps the keypad's text in its draft, among its other fields.
    func testTheKeypadsTextIsKeptInTheDraft() {
        let fields: JSON = ["from": "food", "to": "fun", "month": "2026-12"]
        XCTAssertEqual(draftValues(fields, amount: "amountExpression", "12.50 + 3.00"),
                       ["from": "food", "to": "fun", "month": "2026-12", "amountExpression": "12.50 + 3.00"])
        // Nothing typed yet is kept as that.
        XCTAssertEqual(draftValues(fields, amount: "amountExpression", "")["amountExpression"], .string(""))
    }
}
