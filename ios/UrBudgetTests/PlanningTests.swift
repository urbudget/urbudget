import XCTest
@testable import UrBudget

final class ScheduleMathTests: XCTestCase {
    func testUpcomingListsSoonestFirstWithPausedOnesAfter() {
        let schedules: [JSON] = [
            ["id": "rent", "nextDate": "2026-11-01", "paused": false, "transaction": ["amount": -150_000]],
            ["id": "salary", "nextDate": "2026-10-25", "paused": false, "transaction": ["amount": 400_000]],
            ["id": "gym", "nextDate": "2026-10-22", "paused": true, "transaction": ["amount": -5_000]],
            ["id": "later", "nextDate": "2027-01-01", "paused": false, "transaction": ["amount": -1_000]],
            ["id": "done", "nextDate": .null, "paused": false, "transaction": ["amount": -1]],
        ]
        let upcoming = ScheduleMath.upcoming(schedules)
        XCTAssertEqual(upcoming.map { $0.text("id") }, ["salary", "rent", "later", "gym"])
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

    /// The Add account form's loan details: none typed saves none, and a rate alone asks for the payment.
    func testANewLoansDetailsAreSavedOnlyWhenTyped() throws {
        var draft = LoanDraft()
        XCTAssertNil(try draft.newTerms(accountId: "car"))
        draft.payment = "  "
        draft.category = "transport"
        XCTAssertNil(try draft.newTerms(accountId: "car"), "A category alone is no loan detail")
        draft.rate = "6.5"
        XCTAssertThrowsError(try draft.newTerms(accountId: "car")) { XCTAssertEqual($0.localizedDescription, "Enter the loan's monthly payment as a positive amount.") }
        draft.payment = "300"
        XCTAssertEqual(try draft.newTerms(accountId: "car"),
                       ["categoryId": "transport", "annualRateBasisPoints": 650, "monthlyPayment": 30_000, "monthlyFees": 0, "rateHistory": []])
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
        XCTAssertEqual(try LoanMath.parseRate("٥٫٢٥٪"), 525)
        XCTAssertEqual(try LoanMath.parseRate("5,25", decimal: ","), 525)
        XCTAssertEqual(try LoanMath.parseRateChange("٥٫١٢٥٪"), 5125)
        XCTAssertEqual(try LoanMath.parseRateChange("٥,١٢٥", decimal: ","), 5125)
        XCTAssertEqual(try LoanMath.parseRate("5.25"), 525)
        XCTAssertEqual(try LoanMath.parseRate("6 %"), 600)
        XCTAssertEqual(try LoanMath.parseRate(""), 0)
        XCTAssertThrowsError(try LoanMath.parseRate("1001"))
        XCTAssertThrowsError(try LoanMath.parseRate("five"))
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

    /// Request 65: Add rate change takes the first month no other rate change has. It tried only
    /// the next month, so a third one with this month and the next taken was refused on save.
    func testANewRateChangeTakesAFreeMonth() throws {
        var draft = LoanDraft(saved: ["accountId": "loan", "annualRateBasisPoints": 500, "monthlyPayment": 50_000,
                                      "rateHistory": [["month": "2027-01", "annualRateMilliPercent": 5000],
                                                      ["month": "2027-02", "annualRateMilliPercent": 5500]]])
        XCTAssertEqual(LoanDraft.freeMonth(from: "2027-01", besides: draft.rates), "2027-03")
        XCTAssertEqual(LoanDraft.freeMonth(from: "2026-12", besides: draft.rates), "2026-12")
        XCTAssertEqual(LoanDraft.freeMonth(from: "2027-02", besides: []), "2027-02")
        draft.rates.append(LoanRateDraft(month: LoanDraft.freeMonth(from: "2027-01", besides: draft.rates), rate: "6"))
        XCTAssertNoThrow(try draft.terms(accountId: "loan", saved: nil, requireCategory: false))
        // Each one's month grid leaves out the others' months, which the save refuses.
        let first = draft.rates[0]
        let limits = MonthLimits(taken: Set(draft.rates.filter { $0.id != first.id }.map(\.month)))
        XCTAssertTrue(limits.allows("2027-01"), "its own month")
        XCTAssertFalse(limits.allows("2027-02"))
        XCTAssertFalse(limits.allows("2027-03"))
        XCTAssertTrue(limits.allows("2027-04"))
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

    /// The card payment's form opens on the card's figures and the amount it offers, worked out
    /// before the form is made: what's set aside, else the whole balance, else the keypad.
    func testACardPaymentOpensOnWhatItCanOffer() {
        let budget: JSON = [
            "accounts": [["id": "card", "kind": "credit"], ["id": "checking", "kind": "cash", "accountType": "checking"]],
            "categories": [["id": "food", "name": "Food"], ["id": "card-payment", "name": "Card", "paymentAccountId": "card"]],
        ]
        var summary: JSON = ["accounts": [["id": "card", "balance": -30_000], ["id": "checking", "balance": 900_000]],
                             "categories": [["id": "food", "available": 70_000], ["id": "card-payment", "available": 20_000]]]
        XCTAssertEqual(PlanningCardMath.opening(budget, summary: summary, cardId: "card"),
                       PlanningCardMath.Opening(owed: 30_000, aside: 20_000, choice: "aside"))
        // Nothing set aside (or less than nothing): the whole balance.
        summary["categories"] = [["id": "card-payment", "available": -500]]
        XCTAssertEqual(PlanningCardMath.opening(budget, summary: summary, cardId: "card"),
                       PlanningCardMath.Opening(owed: 30_000, aside: 0, choice: "balance"))
        // Nothing owed either, or no figures at all: another amount, on the keypad.
        summary["accounts"] = [["id": "card", "balance": 1_200]]
        XCTAssertEqual(PlanningCardMath.opening(budget, summary: summary, cardId: "card"),
                       PlanningCardMath.Opening(owed: 0, aside: 0, choice: "other"))
        XCTAssertEqual(PlanningCardMath.opening(budget, summary: [:], cardId: "card").choice, "other")
        // A card with no payment category has nothing set aside.
        let bare = PlanningCardMath.opening(["accounts": [["id": "card", "kind": "credit"]]], summary: ["accounts": [["id": "card", "balance": -100]]], cardId: "card")
        XCTAssertEqual(bare, PlanningCardMath.Opening(owed: 100, aside: 0, choice: "balance"))
    }
}

/// A payee's page and the payee pickers read the engine's `payees` and `payeeRuleSuggestion`.
final class PayeePlanningTests: XCTestCase {
    private func line(_ category: String?, _ amount: Int64, _ more: JSON = [:]) -> JSON {
        var line: JSON = ["categoryId": category.map(JSON.string) ?? .null, "amount": .int(amount)]
        for (key, value) in more.object { line[key] = value }
        return line
    }

    private func entry(_ id: String, _ date: String, _ payee: String, _ amount: Int64, _ lines: [JSON], bank: String? = nil) -> JSON {
        var t: JSON = ["id": .string(id), "date": .string(date), "accountId": "checking", "payee": .string(payee), "memo": "",
                       "amount": .int(amount), "status": "uncleared", "transferAccountId": .null, "transferStatus": .null, "splits": .array(lines)]
        if let bank { t["importedPayee"] = .string(bank) }
        return t
    }

    private func budget(_ transactions: [JSON], rules: [JSON] = [], schedules: [JSON] = [], payees: [JSON] = []) throws -> JSON {
        var budget = try NativeCore.engine("defaultBudget", params: ["name": "Test", "currency": "SAR"])
        budget["accounts"] = [["id": "checking", "name": "Checking", "kind": "cash", "openingBalance": 0, "archived": false]]
        budget["categories"] = [["id": "food", "name": "Groceries", "group": "Everyday", "target": 0],
                                ["id": "home", "name": "Home", "group": "Everyday", "target": 0]]
        budget["subcategories"] = [["id": "produce", "categoryId": "food", "name": "Produce"]]
        budget["transactions"] = .array(transactions)
        budget["payeeRules"] = .array(rules)
        budget["schedules"] = .array(schedules)
        budget["payees"] = .array(payees)
        return budget
    }

    func testPayeeDetailUsageAndDifferences() throws {
        let scheduled = entry("s", "2026-11-01", "Grocer", -100, [line("food", -100)])
        let budget = try budget([
            entry("a", "2026-10-01", "Grocer", -1_000, [line("food", -1_000, ["subcategoryId": "produce"])]),
            entry("b", "2026-10-05", "Grocer", -500, [line("food", -250), line("home", -250)]),
            entry("c", "2026-10-03", "Other", -1, [line(nil, -1, ["payee": "Grocer"])]),
        ], rules: [["id": "r", "match": "GROC", "payee": "Grocer", "categoryId": .null]],
           schedules: [["id": "s", "nextDate": "2026-11-01", "anchorDate": "2026-11-01", "frequency": "monthly", "paused": false, "transaction": scheduled]])
        let read = try NativeCore.engine("payees", budget: budget, params: ["payee": "Grocer"])
        let detail = PayeeDetail(read: read["detail"], budget: budget)
        XCTAssertEqual(detail.count, 2)
        XCTAssertEqual(detail.total, -1_500)
        XCTAssertEqual(detail.recent.map(\.id), ["b", "a"])
        XCTAssertEqual(detail.recent.first?.splits, 2)
        XCTAssertEqual(detail.recent.first?.transaction.text("payee"), "Grocer", "Each line opens its saved transaction")
        // A line with a subcategory is named by its path, as the register names it (A6-F71).
        XCTAssertEqual(detail.recent.last?.categoryPath, subcategoryPath("Groceries", "Produce"))
        XCTAssertNil(detail.recent.first?.categoryPath)
        let usage = PayeeUsage(read: read["detail"]["usage"])
        XCTAssertEqual([usage.transactions, usage.schedules, usage.rules], [3, 1, 1])
        XCTAssertEqual(usage.description, "3 transactions, 1 schedule, 1 rule")
        // Without a payee there's no detail, and the list is the same.
        let listed = try NativeCore.engine("payees", budget: budget)
        XCTAssertTrue(listed["detail"].isNull)
        XCTAssertEqual(PayeeInfo.list(listed), PayeeInfo.list(read))
    }

    /// The pickers' list: most used first, then by name ignoring case; names only in split lines,
    /// schedules or rules last; the saved default and the category used last.
    func testPayeeListOrderDefaultsAndLastUsed() throws {
        let budget = try budget([
            entry("1", "2026-10-01", "cafe", -100, [line("food", -100)]),
            entry("2", "2026-10-02", "Bakery", -100, [line("food", -100)]),
            entry("3", "2026-10-03", "Bakery", -100, [line(nil, -100)]),
            entry("4", "2026-10-04", "Shop", -200, [line("food", -100), line("home", -100, ["payee": "Split Only"])]),
            entry("5", "2026-10-01", "Shop", -100, [line("home", -100)]),
        ], rules: [["id": "r", "match": "rule", "payee": "Rule Only", "categoryId": .null]],
           payees: [["id": "p1", "name": "Shop", "categoryId": "food"], ["id": "p2", "name": "Shop", "categoryId": "home"],
                    ["id": "p3", "name": "Saved", "categoryId": "gone"]])
        let list = PayeeInfo.list(try NativeCore.engine("payees", budget: budget))
        XCTAssertEqual(list.map(\.name), ["Bakery", "Shop", "cafe", "Saved", "Rule Only", "Split Only"])
        XCTAssertEqual(list.map(\.count), [2, 2, 1, 0, 0, 0])
        let bakery = list[0], shop = list[1], saved = list[3]
        XCTAssertEqual(bakery.last, "2026-10-03")
        XCTAssertEqual(bakery.lastUsed, "", "Spending still waiting for a category")
        // The latest one-line transaction, even with a later split.
        XCTAssertEqual(shop.lastUsed, "home")
        XCTAssertEqual(shop.defaultCategory, "food", "The first saved default")
        XCTAssertNil(saved.defaultCategory, "A deleted category isn't a default")
        XCTAssertEqual(saved.last, "")
        XCTAssertNil(saved.lastUsed)
    }

    /// The bank text a payee's editor offers as bank names: what its transactions carry that the
    /// rules would name otherwise, each text once, in the transactions' order, up to the limit.
    func testBankTextSeenOnAPayeesTransactionsIsOfferedOnce() throws {
        func bank(_ id: String, _ payee: String, _ raw: String) -> JSON { entry(id, "2026-10-01", payee, -100, [line("food", -100)], bank: raw) }
        let budget = try budget([
            bank("1", "Amazon", "AMZN Mktp US*2K4AB"),    // A rule already names it Amazon.
            bank("2", "Amazon", "Amazon.com*1A2B3"),
            bank("3", "Amazon", "AMAZON.COM*1a2b3"),      // The same text, written another way.
            bank("4", "Other", "PRIME VIDEO 4455"),       // Another payee's.
            bank("5", "Amazon", "  "),                    // Typed by hand: no bank text.
            bank("6", "Amazon", "SQ *BLUE BOTTLE 0042"),  // A rule names it Cafe.
            bank("7", "Amazon", "Prime Video 8891"),
            bank("8", "Amazon", "AMZN Mktp US*9Z9Z9"),
        ], rules: [["id": "r1", "match": "AMZN Mktp", "payee": "Amazon", "categoryId": .null],
                   ["id": "r2", "match": "blue bottle", "payee": "Cafe", "categoryId": .null]])
        let seen = BankNames.seen(try NativeCore.engine("payeeRuleSuggestion", budget: budget, params: ["payee": "Amazon"]))
        XCTAssertEqual(seen.map(\.raw), ["Amazon.com*1A2B3", "SQ *BLUE BOTTLE 0042", "Prime Video 8891"])
        // Each comes with the text that would name it Amazon over every rule there is.
        XCTAssertEqual(seen.map(\.match), ["amazon com", "sq blue bottle 0042", "prime video"])
        // It stops at as many as are wanted.
        let two = try NativeCore.engine("payeeRuleSuggestion", budget: budget, params: ["payee": "Amazon", "limit": 2])
        XCTAssertEqual(BankNames.seen(two).map(\.raw), ["Amazon.com*1A2B3", "SQ *BLUE BOTTLE 0042"])
        XCTAssertTrue(BankNames.seen(try NativeCore.engine("payeeRuleSuggestion", budget: budget, params: ["payee": "Nobody"])).isEmpty)
    }
}

/// The planning screens' engine replies, as they read them.
final class PlanningEngineTests: XCTestCase {
    /// What the payee rule editor reads of the engine's `payeeRulePreview`; what it counts, and
    /// saving with its key, are Rust's (payee_rules/tests.rs).
    func testARulePreviewIsReadAsTheEngineGivesIt() {
        let found = PayeeRulePreview.Result(read: ["count": 1, "renamed": 1, "filled": 0, "transactionIds": ["t1"], "previewKey": "k1"])
        XCTAssertEqual(found.count, 1)
        XCTAssertEqual(found.transactionIds, ["t1"])
        XCTAssertEqual(found.key, "k1")
    }
}

private extension JSON {
    func merging(_ fields: JSON) -> JSON {
        var copy = self
        for (key, value) in fields.object { copy[key] = value }
        return copy
    }
}

final class LoanPaymentTests: XCTestCase {
    func testPaymentQuotesBindAccountAndCategory() {
        let request = LoanPayment.params(id: "p", loan: "car", from: "cash", amount: 125,
            date: "2027-01-02", today: "2027-01-03", category: "new-category", match: "principal")
        let ask = LoanPayment.preview(request)
        XCTAssertEqual(ask.text("from"), "cash")
        XCTAssertEqual(ask.text("accountId"), "car")
        for key in ["id", "categoryId", "amount", "match", "date", "asOfDate"] {
            XCTAssertEqual(ask[key], request[key])
        }
        let read: JSON = ["cardId": "cc", "cardEligible": true, "defaultSource": "cash",
                          "sources": ["cash", "other"], "revision": "bound"]
        let quote = CardQuote(read: read, requested: nil)
        XCTAssertEqual(quote.revision(card: "cc", from: "cash"), "bound")
        XCTAssertNil(quote.revision(card: "cc", from: "other"))
        XCTAssertNil(quote.revision(card: "another", from: "cash"))
        XCTAssertNil(CardQuote(read: [:], requested: "cash").revision(card: "cc", from: "cash"))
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
        let before = snapshot
        // As LoanPaymentSheet sends it (loanRecordPayment, brief 06), relinking a loan without a category.
        var params = LoanPayment.params(id: "first-payment", loan: "car", from: "sample-checking", amount: 50_000, date: Dates.today, today: Dates.today,
                                        category: category)
        params["relink"] = true
        snapshot = try await repository.command("loanRecordPayment", params)
        XCTAssertEqual(snapshot.budget?.rows("loans").first { $0.text("accountId") == "car" }?.text("categoryId"), category)
        XCTAssertNotNil(snapshot.budget?.row("transactions", id: "first-payment"))
        snapshot = try await repository.undo()
        XCTAssertNil(snapshot.budget?.row("transactions", id: "first-payment"), "One undo takes the payment back")
        XCTAssertEqual(snapshot.budget?.rows("loans").first { $0.text("accountId") == "car" }?.text("categoryId"), "", "and the category with it")
        XCTAssertTrue(BudgetPatch.same(try XCTUnwrap(snapshot.budget), try XCTUnwrap(before.budget)))
    }

    /// The editor's draft saved through the engine (loanSavePlan, `LoanDraft.termsEdit`). What the
    /// list and the payment target make of saved details is Rust's (loan_views and loan_writes tests).
    func testADraftsDetailsSaveThroughTheEngine() async throws {
        let repository = try await TestLibrary.repository()
        var snapshot = try await repository.create(name: "Loan target", currency: "USD", sample: true)
        // A new category, with no target yet.
        let category = "car-payment"
        let group = try XCTUnwrap(snapshot.budget?.rows("categories").first { $0.text("paymentAccountId").isEmpty }).text("group")
        snapshot = try await repository.command("workflow", ["action": CategoryActions.save(id: category, name: "Car payment", group: group)])
        snapshot = try await repository.edit { budget in
            try budget.upsertRecord("accounts", ["id": "car", "name": "Car loan", "kind": "tracking", "accountType": "autoLoan", "openingBalance": -1_000_000, "archived": false])
        }
        var draft = LoanDraft()
        draft.rate = "5"
        draft.payment = "500"
        draft.category = category
        draft.rates = [LoanRateDraft(month: Dates.addMonths(Dates.currentMonth, -1), rate: "4.25", source: ["note": "kept by another app"])]
        let record = try draft.terms(accountId: "car", saved: nil, requireCategory: false)
        snapshot = try await repository.command("loanSavePlan", ["accountId": "car", "terms": LoanDraft.termsEdit(record)])
        XCTAssertEqual(snapshot.budget?.rows("loans").first { $0.text("accountId") == "car" }?.long("monthlyPayment"), 50_000)
    }

    /// The Add account form's loan: the account and its details are one change.
    func testANewLoanAccountIsSavedWithItsDetails() async throws {
        let repository = try await TestLibrary.repository()
        var snapshot = try await repository.create(name: "New loan", currency: "USD", sample: false)
        var draft = LoanDraft()
        draft.rate = "6.5"
        draft.payment = "300"
        let terms = try XCTUnwrap(try draft.newTerms(accountId: "car"))
        snapshot = try await repository.commands([
            ("accountCreate", ["id": "car", "name": "Car loan", "accountType": "autoLoan", "balance": 900_000, "balanceMode": "owed"]),
            ("loanSavePlan", ["accountId": "car", "terms": terms]),
        ])
        let loan = try XCTUnwrap(snapshot.budget?.rows("loans").first { $0.text("accountId") == "car" })
        XCTAssertEqual([loan.long("annualRateBasisPoints"), loan.long("monthlyPayment")], [650, 30_000])
        XCTAssertEqual(snapshot.budget?.row("accounts", id: "car")?.long("openingBalance"), -900_000)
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
