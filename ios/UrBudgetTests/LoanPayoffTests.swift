import XCTest
@testable import UrBudget

/// Brief 06 (Request 36) on the engine the phone runs: the payoff fixture's quotes, plans and
/// comparison replayed through NativeCore with their exact cents (shared/fixtures/loan-payoff.json,
/// which Rust, the desktop and Android read too), the sentences the screens build from a quote, and
/// one plan saved the way LoanPlanForm saves it.
final class LoanPayoffTests: XCTestCase {
    private func fixture() throws -> JSON {
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "loan-payoff", withExtension: "json"))
        return try JSON.parse(Data(contentsOf: url))
    }

    override func setUp() {
        super.setUp()
        Money.configure(budget: ["currency": "USD", "dateFormat": "iso", "numberFormat": ["decimal": ".", "group": ",", "symbol": "none"]])
    }

    override func tearDown() {
        Money.configure(budget: ["currency": "SAR"])
        super.tearDown()
    }

    /// A case's budget: the fixture's, with the case's plan merged in, its schedules and transactions.
    private func budget(_ f: JSON, _ c: JSON) -> JSON {
        var b = f["budget"]
        if c["plan"].isObject {
            var loans = b["loans"].array
            var plan = loans[0]["payoffPlan"]
            for (key, value) in c["plan"].object { plan[key] = value }
            plan = .object(plan.object.filter { !$0.value.isNull })
            loans[0]["payoffPlan"] = plan
            b["loans"] = .array(loans)
        }
        if !c["schedules"].array.isEmpty { b["schedules"] = .array(c["schedules"].array.map { f["schedules"][$0.string] }) }
        if !c["transactions"].array.isEmpty { b["transactions"] = .array(b["transactions"].array + c["transactions"].array) }
        return b
    }

    /// The value at a JSON pointer ("/quote/estimate/payoffDate"), null when it's absent.
    private func pointer(_ value: JSON, _ path: String) -> JSON {
        path.split(separator: "/", omittingEmptySubsequences: true).reduce(value) { node, part in
            if case .array(let list) = node { return Int(part).flatMap { $0 < list.count ? list[$0] : nil } ?? .null }
            return node.isObject && node.has(String(part)) ? node[String(part)] : .null
        }
    }

    private func check(_ name: String, _ what: String, _ value: JSON, _ expect: JSON) {
        for (path, want) in expect.object {
            let got = pointer(value, path)
            // Whole numbers may come back as either; compare the money as integers.
            if case .int = want { XCTAssertEqual(got.int, want.int, "\(name): \(what) \(path)") } else { XCTAssertEqual(got, want, "\(name): \(what) \(path)") }
        }
    }

    func testEveryPayoffCaseGivesItsExactCentsOnThePhone() throws {
        let f = try fixture()
        let cases = f["cases"].array
        XCTAssertEqual(cases.count, 14)
        for c in cases {
            let name = c.text("name")
            var b = budget(f, c)
            for step in c["steps"].array {
                let method = step.text("method")
                if step.flag("fails") {
                    XCTAssertThrowsError(try NativeCore.engine(method, budget: b, params: step["params"]), "\(name): \(method) should be refused")
                } else {
                    b = try NativeCore.engine(method, budget: b, params: step["params"])
                }
            }
            let read = try NativeCore.engine(c.text("method"), budget: b, params: c["params"])
            check(name, c.text("method"), read, c["expect"])
            check(name, "budget", b, c["expectBudget"])
        }
    }

    /// What the register card, the editor and Budget say from a quote: "Paid off" only for a
    /// confirmed payoff, the estimate's month otherwise, "—" without one.
    func testTheScreensWordTheQuoteAndNeverGuessAPayoff() throws {
        let f = try fixture()
        let minimum = try NativeCore.engine("loanSummary", budget: f["budget"], params: ["accountId": "car", "asOfDate": "2026-12-17"])
        XCTAssertEqual(LoanQuote.payoff(minimum), Dates.shortMonthLabel("2030-02"))
        XCTAssertEqual(LoanQuote.interest(minimum, "USD"), money(119_675, "USD"))
        XCTAssertEqual(LoanQuote.payment(minimum, terms: nil, plan: nil), 35_000)
        XCTAssertEqual(LoanQuote.installment(minimum["firstOpen"], "USD"), "Next: \(money(35_000, "USD")) due \(Money.date("2027-01-20")).")

        let credit = try XCTUnwrap(f["cases"].array.first { $0.text("name").hasPrefix("Payoff with a balance credit") })
        let paid = try NativeCore.engine("loanSummary", budget: budget(f, credit), params: ["accountId": "car", "asOfDate": "2026-12-17"])
        XCTAssertEqual(LoanQuote.payoff(paid), String(localized: "Paid off"))
        XCTAssertEqual(paid.long("owed"), -50_000)

        // Without an estimate and not paid off: nothing is guessed.
        XCTAssertEqual(LoanQuote.payoff(["unavailable": "notAmortizing"]), "—")
        XCTAssertEqual(LoanQuote.interest(["unavailable": "notAmortizing"], "USD"), "—")
        XCTAssertEqual(LoanQuote.unavailable("infeasible"), "No payment pays it off by that date.")

        // Late, part paid and waived are each said apart.
        let open: JSON = ["dueDate": "2027-01-20", "required": 35_000, "waived": 0, "creditedRequired": 10_000, "status": "partial", "overdue": false]
        XCTAssertEqual(LoanQuote.installment(open, "USD"), "\(money(25_000, "USD")) still to pay by \(Money.date("2027-01-20")).")
        XCTAssertEqual(LoanQuote.installment(open.with("overdue", true), "USD"), "Late: \(money(25_000, "USD")) was due \(Money.date("2027-01-20")).")
        XCTAssertEqual(LoanQuote.installment(open.with("status", "skipped"), "USD"), "The installment due \(Money.date("2027-01-20")) is waived.")
        XCTAssertEqual(LoanQuote.installment(open.with("status", "covered"), "USD"), "The installment due \(Money.date("2027-01-20")) is paid.")

        // Brief 07's funding: shown only once the engine fills it.
        XCTAssertNil(LoanQuote.funding(["funded": .null, "remaining": .null], "USD"))
        XCTAssertEqual(LoanQuote.funding(["funded": 20_000, "remaining": 15_000], "USD"), "\(money(20_000, "USD")) set aside · \(money(15_000, "USD")) still needed")
    }

    /// A6-F8: the visual review's Auto Loan on December 17 (loan_reads.rs `review_auto_loan`), on the
    /// phone's engine: 9,600.00 at 5.49%, 320.00 paid on the 5th from July to November, a plan from
    /// October's installment and November's lender row of 43.92. Every screen's "Owed" is the
    /// quote's 8,083.45, not the register's 8,043.92, and says what's in it; Pay's preview says what
    /// the payment brings with it, so its "Owed after" follows from its "Owed".
    func testOwedIsTheQuotesWithTheEstimateItIncludesNamed() throws {
        var b = try fixture()["budget"]
        var accounts = b["accounts"].array
        accounts[1]["openingBalance"] = -960_000
        b["accounts"] = .array(accounts)
        var loans = b["loans"].array
        loans[0]["annualRateBasisPoints"] = 549
        loans[0]["monthlyPayment"] = 32_000
        loans[0]["payoffPlan"] = ["version": 1, "effectiveMonth": "2026-10", "firstDueDate": "2026-10-05", "dueDay": 5, "mode": "required",
                                  "acceptedMonthly": 32_000, "fundFromCategory": true, "sourceAccountId": "cash"]
        b["loans"] = .array(loans)
        var rows: [JSON] = ["07", "08", "09", "10", "11"].map { month -> JSON in
            ["id": .string("pay-\(month)"), "date": .string("2026-\(month)-05"), "accountId": "cash", "payee": "", "memo": "", "amount": -32_000,
             "status": "uncleared", "splits": [["categoryId": "auto", "amount": -32_000]], "transferAccountId": "car", "transferStatus": "uncleared"]
        }
        rows.append(["id": "lender-nov", "date": "2026-11-05", "accountId": "car", "payee": "", "memo": "", "amount": -4_392, "status": "uncleared",
                     "splits": [["amount": -4_392]],
                     "loanCharge": ["version": 1, "loanAccountId": "car", "dueDate": "2026-11-05", "source": "statement", "interest": 4_392]])
        b["transactions"] = .array(rows)

        let quote = try NativeCore.engine("loanSummary", budget: b, params: ["accountId": "car", "asOfDate": "2026-12-17"])
        XCTAssertEqual([quote.long("balance"), quote.long("estimatedCharges"), quote.long("owed")], [804_392, 3_953, 808_345])
        // The loan card, the loan's details, Pay, the category sheet and the planner take it from here.
        XCTAssertEqual(LoanQuote.owed(quote, balance: -804_392), 808_345)
        XCTAssertEqual(LoanQuote.owedIncludes(quote, "USD"), "Includes \(money(3_953, "USD")) of estimated interest and fees.")
        // The register's balance only until the quote is in, and nothing to say without an estimate.
        XCTAssertEqual(LoanQuote.owed(nil, balance: -804_392), 804_392)
        XCTAssertNil(LoanQuote.owedIncludes(quote.with("estimatedCharges", 0), "USD"))
        // The loan list's rows and total take the same figure, with the same note.
        let line = LoanListQuote(quote, currency: "USD")
        XCTAssertEqual(line.owed, 808_345)
        XCTAssertEqual(line.includes, LoanQuote.owedIncludes(quote, "USD"))
        // The planner's total cost, 8,609.70: what's owed and the 526.25 of interest still to pay.
        XCTAssertEqual(quote["estimate"].long("remainingInterest"), 52_625)

        let preview = try NativeCore.engine("loanPaymentPreview", budget: b, params: LoanQuote.ask("car", today: "2026-12-17",
            ["amount": 32_000, "date": "2026-12-17", "id": "dec", "from": "cash"]))
        let payment = preview["payment"]
        XCTAssertEqual(LoanQuote.chargesAdded(payment, "USD"), "Interest and fees added: \(money(3_698, "USD"))")
        XCTAssertEqual(preview.long("owed"), 780_043)
        XCTAssertEqual(preview.long("owed"), quote.long("owed") - payment.long("amount") + payment.long("charges"))
        XCTAssertNil(LoanQuote.chargesAdded(payment.with("charges", 0), "USD"))
    }

    /// The reservations a loan shows are its installments' and its linked transfer's, and no other loan's.
    func testALoanShowsOnlyItsOwnReservations() {
        let reply: JSON = ["items": [
            ["key": ["kind": "loan", "loanAccountId": "car", "dueDate": "2027-01-20"], "dueDate": "2027-01-20", "remaining": 35_000, "reserved": 35_000, "status": "funded"],
            ["key": ["kind": "loan", "loanAccountId": "bike", "dueDate": "2027-01-05"], "dueDate": "2027-01-05", "remaining": 15_000, "reserved": 0, "status": "short"],
            ["key": ["kind": "schedule", "scheduleId": "car-transfer", "dueDate": "2027-01-18"], "dueDate": "2027-01-18", "remaining": 35_000, "reserved": 10_000, "status": "short", "shortfall": 25_000],
        ]]
        let plan: JSON = ["linkedScheduleId": "car-transfer"]
        let mine = LoanQuote.reservations(reply, accountId: "car", plan: plan)
        XCTAssertEqual(mine.map { $0.text("dueDate") }, ["2027-01-20", "2027-01-18"])
        XCTAssertEqual(LoanQuote.reservation(mine[1], "USD"), "\(Money.date("2027-01-18")): \(money(25_000, "USD")) short of \(money(35_000, "USD"))")
        XCTAssertEqual(LoanQuote.reservations(reply, accountId: "car", plan: nil).count, 1)
        XCTAssertEqual(LoanQuote.reservationsThrough("2026-12-17"), "2027-02-28")
    }

    /// A reservation line is in the warning colour only when it says it's short (A6-F44, as on
    /// desktop and Android): a later transfer that pays a late installment carries its `overdue`,
    /// but two lines that both say "not known yet" look the same.
    func testOnlyAShortReservationWarns() {
        let later: JSON = ["key": ["kind": "schedule", "scheduleId": "car-transfer", "dueDate": "2027-01-05"], "dueDate": "2027-01-05",
                           "remaining": 32_000, "reserved": 0, "status": "unknown", "overdue": false]
        let payingLate = later.with("dueDate", "2027-02-05").with("overdue", true)
        XCTAssertFalse(LoanQuote.reservationWarns(later))
        XCTAssertFalse(LoanQuote.reservationWarns(payingLate))
        XCTAssertTrue(LoanQuote.reservationWarns(later.with("status", "short").with("shortfall", 2_000)))
        XCTAssertFalse(LoanQuote.reservationWarns(later.with("status", "funded")))
    }

    /// The plan form's save, as LoanPlanForm sends it: the setup's suggested date, the draft, and
    /// the exact funding set the setup read showed. Without that set the engine refuses it.
    func testAPlanIsSavedWithTheFundingSetItsSetupShowed() throws {
        let f = try fixture()
        var b = f["budget"]
        let setup = try NativeCore.engine("loanPlanSetup", budget: b, params: ["accountId": "bike", "asOfDate": "2026-12-17"])
        let suggestion = setup["suggestion"]
        XCTAssertEqual(suggestion.text("firstDueDate"), "2027-01-01")
        XCTAssertTrue(suggestion.flag("approximate"))
        let draft = LoanQuote.draft(base: nil, firstDueDate: suggestion.text("firstDueDate"), dueDay: suggestion.long("dueDay"), mode: "required",
                                    acceptedMonthly: setup.long("monthlyPayment"), payoffBy: "2029-01-01", fund: true, source: "cash",
                                    linkedScheduleId: nil, firstScheduleDate: nil)
        XCTAssertEqual(draft, ["version": 1, "effectiveMonth": "2027-01", "firstDueDate": "2027-01-01", "dueDay": 1, "mode": "required",
                               "acceptedMonthly": 15_000, "fundFromCategory": true, "sourceAccountId": "cash"], "a payoff date only for a deadline")
        let changes = try NativeCore.engine("loanPlanSetup", budget: b, params: ["accountId": "bike", "asOfDate": "2026-12-17", "plan": draft])
        let funding = changes.rows("funding")
        XCTAssertEqual(funding.map { $0["after"] }, [["bike", "car"]])
        XCTAssertEqual(funding[0].rows("members").map { $0.text("name") }, ["Bike loan", "Car loan"], "each loan the shared category funds, by name")

        XCTAssertThrowsError(try NativeCore.engine("loanSavePlan", budget: b, params: LoanQuote.saveParams(accountId: "bike", plan: draft, funding: [])))
        b = try NativeCore.engine("loanSavePlan", budget: b, params: LoanQuote.saveParams(accountId: "bike", plan: draft, funding: funding))
        XCTAssertEqual(LoanQuote.plan(b, "bike"), draft)
        XCTAssertEqual(b.row("categories", id: "auto")?["goal"]["loanAccountIds"], ["bike", "car"])

        // Removing it releases the funding the same way: the set with this loan taken out.
        var released = draft
        released["fundFromCategory"] = false
        let release = try NativeCore.engine("loanPlanSetup", budget: b, params: ["accountId": "bike", "asOfDate": "2026-12-17", "plan": released])
        b = try NativeCore.engine("loanSavePlan", budget: b, params: LoanQuote.saveParams(accountId: "bike", plan: nil, funding: release.rows("funding")))
        XCTAssertNil(LoanQuote.plan(b, "bike"))
        XCTAssertEqual(b.row("categories", id: "auto")?["goal"]["loanAccountIds"], ["car"])

        // An edited plan keeps what this app doesn't know of, and never moves its first month later.
        let edited = LoanQuote.draft(base: ["effectiveMonth": "2027-01", "note": "kept", "payoffBy": "2029-01-01"], firstDueDate: "2027-03-31", dueDay: 31,
                                     mode: "monthly", acceptedMonthly: 20_000, payoffBy: "2029-01-01", fund: false, source: nil, linkedScheduleId: nil, firstScheduleDate: nil)
        XCTAssertEqual(edited["effectiveMonth"], "2027-01")
        XCTAssertEqual(edited["dueDay"], 31)
        XCTAssertEqual(edited["note"], "kept")
        XCTAssertFalse(edited.has("payoffBy"))
    }

    /// A planned payment goes through loanRecordPayment with its choices; its category is for the
    /// payment only, and the register offers its lines for review.
    func testAPlannedPaymentIsRecordedWithItsChoicesAndItsLinesCanBeReviewed() throws {
        let f = try fixture()
        var b = f["budget"]
        // A matched or itemized payment is entered when it's paid (loan_writes.rs): today, not ahead.
        let params = LoanPayment.params(id: "pay-1", loan: "car", from: "cash", amount: 40_000, date: "2026-12-17", today: "2026-12-17",
                                        category: "fun", match: "principal")
        XCTAssertEqual(params["match"], "principal")
        XCTAssertFalse(params.has("costs"))
        let preview = try NativeCore.engine("loanPaymentPreview", budget: b, params: LoanQuote.ask("car", today: "2026-12-17",
            ["amount": 40_000, "date": "2026-12-17", "id": "pay-1", "from": "cash", "match": "principal"]))
        XCTAssertEqual(preview["payment"]["applied"].long("principal"), 40_000)
        b = try NativeCore.engine("loanRecordPayment", budget: b, params: params)
        let paid = try XCTUnwrap(b.row("transactions", id: "pay-1"))
        XCTAssertEqual(LoanQuote.entry(b, "car")?.text("categoryId"), "auto", "the plan keeps its own category")
        XCTAssertEqual(LoanQuote.plannedLoanPaid(b, paid), "car")
        XCTAssertNil(LoanQuote.plannedLoanPaid(b, paid.with("transferAccountId", "bike")), "the bike has no plan")

        // A payment for an installment: its lines, as the payment-lines sheet asks for them. (Extra
        // principal only has no installment, so the engine refuses its lines.)
        b = try NativeCore.engine("loanRecordPayment", budget: b, params: LoanPayment.params(id: "pay-3", loan: "car", from: "cash", amount: 35_000,
                                                                                             date: "2027-01-20", today: "2027-01-20", category: "auto"))
        let sheet = try NativeCore.engine("loanReshapeSetup", budget: b, params: ["loanAccountId": "car", "transactionId": "pay-3", "asOfDate": "2027-01-20"])
        XCTAssertEqual(sheet.text("shape"), "split")
        XCTAssertEqual(sheet.long("gross"), 35_000)
        XCTAssertThrowsError(try NativeCore.engine("loanReshapeSetup", budget: b, params: ["loanAccountId": "car", "transactionId": "pay-1", "asOfDate": "2027-01-20"]))

        // Costs paid with it are their own line.
        let costs = LoanPayment.params(id: "pay-2", loan: "car", from: "cash", amount: 35_000, date: "2026-12-17", today: "2026-12-17",
                                       category: "auto", cost: 6_000, component: "interest")
        XCTAssertEqual(costs["costs"], [["component": "interest", "amount": 6_000]])
    }

    /// The comparison reads only: the same two debts in both orders, with the minimums-only total.
    func testTheComparisonOrdersTheDebtsAndChangesNothing() throws {
        let f = try fixture()
        let b = f["budget"]
        let read = try NativeCore.engine("loanCompare", budget: b, params: ["asOfDate": "2026-12-17", "limit": 60_000, "strategy": "highestRate"])
        XCTAssertEqual(read["order"], ["car", "bike"])
        XCTAssertEqual(read["total"].long("interest"), 103_344)
        XCTAssertEqual(read["minimumsOnly"].long("interest"), 133_570)
        let smallest = try NativeCore.engine("loanCompare", budget: b, params: ["asOfDate": "2026-12-17", "limit": 60_000, "strategy": "smallestBalance"])
        XCTAssertEqual(smallest["order"], ["bike", "car"])
    }
}

private extension JSON {
    /// A copy with one key set.
    func with(_ key: String, _ value: JSON) -> JSON {
        var copy = self
        copy[key] = value
        return copy
    }
}

/// The questions imports raise, answered on the phone through 05's typed writes: a lender's row that
/// says no month becomes one installment's statement, split by the person.
final class LoanStatementTests: XCTestCase {
    func testALendersChargeBecomesOneInstallmentsStatement() throws {
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "loan-payoff", withExtension: "json"))
        var b = try JSON.parse(Data(contentsOf: url))["budget"]
        b = try NativeCore.engine("loanRecordPayment", budget: b, params: ["id": "pay", "loanAccountId": "car", "fromAccountId": "cash", "amount": 35_000,
                                                                          "date": "2027-01-20", "asOfDate": "2027-01-20"])
        var rows = b["transactions"].array
        rows.append(["id": "lender", "date": "2027-01-22", "accountId": "car", "payee": "Lender", "memo": "", "amount": -6_500, "status": "uncleared",
                     "splits": [["amount": -6_500]]])
        b["transactions"] = .array(rows)
        let ask: JSON = ["loanAccountId": "car", "transactionId": "lender", "asOfDate": "2027-01-25"]
        let setup = try NativeCore.engine("loanStatementSetup", budget: b, params: ask)
        XCTAssertEqual(setup.text("dueDate"), "2027-01-20")
        XCTAssertEqual(setup.long("amount"), 6_500)
        let estimate = setup.rows("estimates")[0].text("transactionId")
        var answered = ask
        answered["interest"] = 6_000; answered["fees"] = 500; answered["replaces"] = [.string(estimate)]
        let preview = try NativeCore.engine("loanStatementSetup", budget: b, params: answered)["preview"]
        XCTAssertEqual(preview.long("owedBefore") - preview.long("owedAfter"), 6_000)
        let saved = try NativeCore.engine("loanRepairCharge", budget: b, params: ["loanAccountId": "car", "dueDate": "2027-01-20", "action": "useStatement",
            "transactionId": "lender", "interest": 6_000, "fees": 500, "replaces": [.string(estimate)]])
        XCTAssertNil(saved.row("transactions", id: estimate))
    }
}

/// Brief 06 wave 2: the answers the loan screens give (loanRepairChoices) as the commands one
/// change runs, the register's estimate removal, and what a payment counts toward at entry (L03).
final class LoanRepairChoicesTests: XCTestCase {
    private func paid() throws -> JSON {
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "loan-payoff", withExtension: "json"))
        let b = try JSON.parse(Data(contentsOf: url))["budget"]
        return try NativeCore.engine("loanRecordPayment", budget: b, params: ["id": "pay", "loanAccountId": "car", "fromAccountId": "cash", "amount": 35_000,
                                                                             "date": "2027-01-20", "asOfDate": "2027-01-20"])
    }

    private func run(_ commands: [(String, JSON)], on budget: JSON) throws -> JSON {
        try commands.reduce(budget) { b, c in try NativeCore.engine(c.0, budget: b, params: c.1) }
    }

    func testAMissingChargeIsWaivedInOneChangeAndTheWaiverRestored() throws {
        var b = try paid()
        // Another writer removed January's estimate: the missing-charge review.
        b["transactions"] = .array(b["transactions"].array.filter { !$0.text("id").hasPrefix("loan-charge:") })
        let ask: JSON = ["loanAccountId": "car", "asOfDate": "2027-01-21"]
        let choices = try NativeCore.engine("loanRepairChoices", budget: b, params: ask)
        let part = try XCTUnwrap(choices.rows("missing").first?.rows("components").first)
        XCTAssertEqual(part.text("component"), "interest")
        var made = 0
        let commands = LoanQuote.commands(part.rows("waive")) { made += 1; return "adj-test-\(made)" }
        XCTAssertEqual(commands.first?.0, "loanWaive")
        XCTAssertEqual(commands.first?.1.text("id"), "adj-test-1", "the waiver gets its fresh ID")
        let waived = try run(commands, on: b)
        let summary = try NativeCore.engine("loanSummary", budget: waived, params: ["accountId": "car", "asOfDate": "2027-01-21"])
        XCTAssertTrue(summary.rows("repairs").isEmpty)
        let after = try NativeCore.engine("loanRepairChoices", budget: waived, params: ask)
        let waiver = try XCTUnwrap(after.rows("waivers").first)
        XCTAssertEqual(waiver.text("id"), "adj-test-1")
        let restored = try run(LoanQuote.commands([waiver["restore"]]), on: waived)
        XCTAssertTrue(try NativeCore.engine("loanRepairChoices", budget: restored, params: ask).rows("waivers").isEmpty)
        // One whole sentence per part (Requests 35, 36), never a part's name placed into one.
        XCTAssertEqual(LoanQuote.waivedPart("unclassified", date: "1/20/27"), "Waived the other charges for 1/20/27.")
        XCTAssertEqual(LoanQuote.waived("installment", amount: "$350.00", date: "1/20/27"), "Waived: $350.00 of the installment due 1/20/27.")
        XCTAssertEqual(LoanQuote.estimateWaives("fees"), "That installment is paid, so removing its estimate waives the fees: the loan won't count them. Undo brings them back.")
    }

    func testRemovingAStillNeededEstimateWaivesItInTheSameChange() throws {
        let b = try paid()
        let estimate = try XCTUnwrap(b["transactions"].array.first { $0.text("id").hasPrefix("loan-charge:") })
        let request = try XCTUnwrap(LoanEstimateRequest.of(estimate.text("id"), in: b))
        XCTAssertEqual(request.loanAccountId, "car")
        XCTAssertNil(LoanEstimateRequest.of("pay", in: b), "a payment isn't an estimate")
        let read = try NativeCore.engine("loanRepairChoices", budget: b, params: ["loanAccountId": "car", "asOfDate": "2027-01-21",
                                                                                 "transactionId": .string(request.transactionId)])
        let e = read["estimate"]
        XCTAssertTrue(e.flag("required"))
        let removed = try run(LoanQuote.commands([e["remove"]]), on: b)
        XCTAssertNil(removed.row("transactions", id: request.transactionId))
        let summary = try NativeCore.engine("loanSummary", budget: removed, params: ["accountId": "car", "asOfDate": "2027-01-21"])
        XCTAssertTrue(summary.rows("repairs").isEmpty, "waived, so nothing is missing")
    }

    func testAPaymentAfterTheMonthsInstallmentIsExtraPrincipalUnlessThePersonPicksTheNextOne() {
        // L03's January 28: January is paid, February 20 is the first open installment.
        XCTAssertTrue(LoanQuote.early(nextDue: "2027-02-20", date: "2027-01-28"))
        XCTAssertEqual(LoanQuote.entryMatch("", nextDue: "2027-02-20", date: "2027-01-28"), "principal")
        XCTAssertEqual(LoanQuote.entryMatch("2027-02-20", nextDue: "2027-02-20", date: "2027-01-28"), "2027-02-20")
        // Before it's paid, the next installment due is the engine's own choice.
        XCTAssertFalse(LoanQuote.early(nextDue: "2027-01-20", date: "2027-01-18"))
        XCTAssertEqual(LoanQuote.entryMatch("", nextDue: "2027-01-20", date: "2027-01-18"), "")
        XCTAssertEqual(LoanQuote.entryMatch("principal", nextDue: "2027-01-20", date: "2027-01-18"), "principal")
        // A date picked on another day leaves no stale installment behind.
        XCTAssertEqual(LoanQuote.entryMatch("2027-02-20", nextDue: "2027-01-20", date: "2027-01-18"), "")
    }
}
