import XCTest
@testable import UrBudget

/// Brief 02: account sections, budget membership, payment and loan eligibility, opening balance
/// signs, moves within a section and the first purchase account, as the iPhone reads and makes
/// them through the engine, checked against the cases in shared/fixtures/accounts.json that the
/// engine (accounts.rs), the desktop and Android check too.
final class AccountRulesTests: XCTestCase {
    private func fixture() throws -> JSON {
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "accounts", withExtension: "json"))
        return try JSON.parse(Data(contentsOf: url))
    }

    /// The fixture's move and purchase cases' accounts (an id, a kind, archived, and onBudget when
    /// false) as a budget of their own.
    private func bare(_ rows: [JSON]) -> JSON { AccountsReadFixture.budget(rows) }

    private func view(_ budget: JSON, purchase: JSON? = nil) throws -> JSON {
        try NativeCore.engine("accountView", budget: budget, params: purchase.map { ["purchase": $0] } ?? [:])
    }

    func testSavingsInterestIsForecastToCheckingAndStaysOutOfPostedEarnings() throws {
        var budget = bare([["id": "bank", "kind": "cash"], ["id": "save", "kind": "cash", "accountType": "savings", "openingBalance": 3_650_000]])
        budget["schemaVersion"] = 5
        budget["savingsPlans"] = [["id": "save", "terms": [["id": "2024-01-01", "ratePpm": 10_000, "method": "daily365",
            "frequency": 1, "payDay": 0, "destination": "bank"]]]]
        let params: JSON = ["today": "2024-01-15"]
        let data = try NativeCore.engine("savingsReport", budget: budget, params: params)
        XCTAssertEqual(data["combined"].long("liquid"), 3_650_000)
        XCTAssertEqual(data["estimates"][0].text("destination"), "bank")
        XCTAssertEqual(data["estimates"][0].long("amount"), 3_100)
        XCTAssertEqual(data["savings"].long("earned"), 0)
        XCTAssertEqual(data["accounts"][0]["current"].long("ratePpm"), 10_000)
        let form = try NativeCore.engine("savingsForm", budget: budget, params: ["accountId": "save", "mode": "credit", "today": "2024-01-15"])
        XCTAssertFalse(form.rows("fields").isEmpty)
    }

    func testBudgetedCDIsLockedUntilRedemption() throws {
        var budget = bare([["id": "bank", "kind": "cash", "openingBalance": 100_000],
                           ["id": "cd", "kind": "tracking", "accountType": "termDeposit", "onBudget": true, "openingBalance": 250_000]])
        budget["schemaVersion"] = 5
        budget["termDeposits"] = [["id": "t", "accountId": "cd", "reference": "0007", "start": "2026-01-02",
            "maturity": "2026-10-20", "principal": 250_000, "quoted": 8_325, "interval": 0, "destination": "bank", "plan": "redeem"]]
        let params: JSON = ["today": "2026-10-16", "through": "2026-10-24"]
        let data = try NativeCore.engine("liquidityReport", budget: budget, params: params)
        XCTAssertTrue(AccountTypes.onBudget(budget["accounts"][1]))
        XCTAssertEqual(data.long("liquid"), 100_000)
        XCTAssertEqual(data.long("locked"), 250_000)
        XCTAssertEqual(data.long("budgetFunds"), 350_000)
        XCTAssertEqual(data.long("inflow"), 258_325)
        let form = try NativeCore.engine("termDepositForm", budget: budget, params: ["mode": "excludeBudget", "accountId": "cd", "today": "2026-10-16"])
        XCTAssertEqual(form["review"][0].long("before") - form["review"][0].long("after"), 250_000)
    }

    func testTermDepositCashAndProfitUseTheCorrectCheckingAccounts() throws {
        var budget = bare([["id": "principal", "kind": "cash"], ["id": "profit", "kind": "cash"],
                           ["id": "cd", "kind": "tracking", "accountType": "termDeposit", "openingBalance": 250_000]])
        budget["schemaVersion"] = 5
        budget["termDeposits"] = [["id": "t", "accountId": "cd", "reference": "0007", "start": "2026-01-02",
                                   "maturity": "2026-10-20", "principal": 250_000, "quoted": 8_325, "interval": 0,
                                   "destination": "principal", "profitDestination": "profit", "plan": "redeem"]]
        let params: JSON = ["from": "2026-10", "to": "2026-10", "today": "2026-10-16"]
        let data = try NativeCore.engine("termDepositReport", budget: budget, params: params)
        let receipts = data["upcoming"][0].rows("receipts")
        XCTAssertEqual(receipts.map { $0.text("accountId") }, ["principal", "profit"])
        XCTAssertEqual(receipts.map { $0.long("amount") }, [250_000, 8_325])
        XCTAssertEqual(data["totals"].long("earned"), 0)
        let next = data["certificates"][0]["next"]
        XCTAssertTrue(next.flag("maturity"))
        XCTAssertTrue(next.flag("soon"))
        XCTAssertFalse(next.flag("due"))
        let form = try NativeCore.engine("termDepositForm", budget: budget, params: ["accountId": "cd", "id": "t", "mode": "redeem"])
        XCTAssertEqual(form.rows("fields").first { $0.text("name") == "profitDestination" }?.text("value"), "profit")
    }

    func testC01SectionsMembershipAndTotalsMatchTheSharedFixture() throws {
        let c01 = try fixture()["c01"]
        let seen = try view(c01["budget"]), expected = c01["expected"]
        // What the fixture leaves out: each account's kind, whether it's closed, its form's type, its
        // terms and its reports' group (accounts/tests.rs checks that).
        let accounts = seen["accounts"].array.map { row in
            var row = row
            for key in ["kind", "archived", "editingType", "hasTerms", "reportGroup"] { row.remove(key) }
            return row
        }
        XCTAssertEqual(accounts, expected["accounts"].array)
        XCTAssertEqual(seen["sections"], expected["sections"])
        XCTAssertEqual(seen["includedTotal"], expected["includedTotal"])
        XCTAssertEqual(seen["purchaseDefault"], expected["purchaseDefault"])

        // The app reads it as it came.
        let read = AccountsRead(seen)
        XCTAssertEqual(read.sections.map(\.id), expected["sections"].array.map { $0.text("section") })
        XCTAssertEqual(read.sections.map(\.accountIds), expected["sections"].array.map { $0["accountIds"].array.map(\.string) })
        XCTAssertEqual(read.purchaseDefault, expected.text("purchaseDefault"))
        for want in expected["accounts"].array {
            let account = try XCTUnwrap(read.account(want.text("id")))
            XCTAssertEqual([account.type, account.section], [want.text("accountType"), want.text("section")])
            XCTAssertEqual([account.onBudget, account.inNetWorth, account.paymentSource, account.cardDestination, account.purchaseEligible, account.loanCapable],
                           ["onBudget", "inNetWorth", "paymentSource", "cardDestination", "purchaseEligible", "loanCapable"].map { want.flag($0) }, want.text("id"))
        }
        XCTAssertEqual(read.types.count, 18)
        XCTAssertEqual(read.types["checking"], AccountsRead.TypeRule(kind: "cash", liability: false, loan: false))
        XCTAssertEqual(read.types["creditCard"], AccountsRead.TypeRule(kind: "credit", liability: true, loan: false))
        XCTAssertEqual(read.types["mortgage"], AccountsRead.TypeRule(kind: "tracking", liability: true, loan: true))
        XCTAssertEqual(read.types["lineOfCredit"]?.loan, false)
    }

    func testX20AnImportedTrackingCardKeepsItsTypeAndHasNoLoanDetails() throws {
        let x20 = try fixture()["x20"]
        let budget = x20["budget"], expected = x20["expected"]
        let seen = try view(budget)
        for want in expected["accounts"].array {
            let row = try XCTUnwrap(seen["accounts"].array.first { $0.text("id") == want.text("id") })
            for (key, value) in want.object { XCTAssertEqual(row[key], value, "\(want.text("id")) \(key)") }
        }
        XCTAssertEqual(seen["purchaseDefault"], expected["purchaseDefault"])
        // Its form keeps it a tracking account: named a credit card, it opens on a tracking type.
        let read = AccountsRead(seen)
        let card = try XCTUnwrap(read.account("trackedCard"))
        XCTAssertEqual([card.type, card.editingType], ["creditCard", "otherDebt"])
        XCTAssertEqual(read.types[card.editingType]?.kind, "tracking")

        // After a fresh start the engine has written the imported type down and dropped the source.
        var after = budget
        after["accounts"] = .array(budget.rows("accounts").map { row in
            guard row.text("id") == "trackedCard" else { return row }
            var row = row
            row.remove("source")
            return row.with("accountType", "creditCard")
        })
        var fresh = try XCTUnwrap(AccountsRead(try view(after)).account("trackedCard"))
        XCTAssertEqual([fresh.type, fresh.kind], ["creditCard", "tracking"])
        XCTAssertFalse(fresh.loanCapable)
        // Details saved for it still show.
        after["loans"] = [["accountId": "trackedCard", "categoryId": "", "annualRateBasisPoints": 400, "monthlyPayment": 90_000, "monthlyFees": 0]]
        fresh = try XCTUnwrap(AccountsRead(try view(after)).account("trackedCard"))
        XCTAssertTrue(fresh.loanCapable)
        XCTAssertTrue(fresh.hasTerms)
    }

    func testB05AnOrdinaryPurchaseStartsInTheFirstBudgetAccountCashThenCredit() throws {
        for item in try fixture()["b05"].array {
            let seen = try view(bare(item["accounts"].array), purchase: item["context"] == .null ? nil : item["context"])
            XCTAssertEqual(AccountsRead(seen).purchaseDefault, item["expected"] == .null ? nil : item.text("expected"), item.text("name"))
        }
    }

    func testC06OnlyATrackedDebtOffersNewLoanDetails() throws {
        let read = AccountsRead(try view(AccountsReadFixture.budget([
            ["id": "t", "name": "Store card", "kind": "tracking", "openingBalance": -2000, "source": ["type": "creditCard"]],
            ["id": "l", "name": "Line", "kind": "tracking", "openingBalance": -2000, "accountType": "lineOfCredit"],
            ["id": "m", "name": "Mortgage", "kind": "tracking", "openingBalance": -2000, "accountType": "mortgage"],
        ])))
        XCTAssertEqual(["t", "l", "m"].map { read.account($0)?.loanCapable }, [false, false, true])
    }
}

/// A budget of just these accounts, for the engine's accounts read: each named by its id, open
/// and at 0 unless it says otherwise, and a credit account with its payment category.
enum AccountsReadFixture {
    static func budget(_ accounts: [JSON]) -> JSON {
        let rows = accounts.map { row in
            var row = row
            for (key, value) in ["name": row["id"], "openingBalance": 0, "archived": false] as [String: JSON] where row[key] == .null { row[key] = value }
            return row
        }
        let payments: [JSON] = rows.filter { $0.text("kind") == "credit" }.map {
            ["id": .string("pay-" + $0.text("id")), "name": $0["name"], "group": "Credit Card Payments", "target": 0, "paymentAccountId": $0["id"]]
        }
        return ["schemaVersion": 2, "name": "Accounts", "currency": "USD", "accounts": .array(rows), "categories": .array(payments),
                "transactions": [], "assignments": []]
    }

    static func read(_ accounts: [JSON]) throws -> AccountsRead {
        AccountsRead(try NativeCore.engine("accountView", budget: budget(accounts)))
    }
}

/// The same operations through the engine as the iPhone runs them: one change each, undone as one.
final class AccountEngineTests: XCTestCase {
    private var repository: BudgetRepository!

    override func setUp() async throws { repository = try await TestLibrary.repository() }

    func testANewCardOwesWhatWasTypedAndAPaymentIsNotIncome() async throws {
        var snapshot = try await repository.create(name: "Accounts", currency: "USD", sample: false)
        // C02: 300 owed is -300, once; a positive balance stays above zero.
        snapshot = try await repository.command("accountCreate", ["id": "visa", "name": "Visa", "accountType": "creditCard", "balance": 30_000, "balanceMode": "owed"])
        snapshot = try await repository.command("accountCreate", ["id": "amex", "name": "Amex", "accountType": "creditCard", "balance": -2_500, "balanceMode": "positive"])
        snapshot = try await repository.command("accountCreate", ["id": "joint", "name": "Joint", "accountType": "checking", "balance": 50_000, "balanceMode": "signed"])
        snapshot = try await repository.command("accountCreate", ["id": "savings", "name": "Savings", "accountType": "savings", "balance": 200_000, "balanceMode": "signed"])
        var budget = try XCTUnwrap(snapshot.budget)
        XCTAssertEqual(budget.row("accounts", id: "visa")?.long("openingBalance"), -30_000)
        XCTAssertEqual(budget.row("accounts", id: "amex")?.long("openingBalance"), 2_500)
        let payment = try XCTUnwrap(budget.rows("categories").first { $0.text("paymentAccountId") == "visa" })
        XCTAssertEqual(payment.text("name"), "Visa")

        // C03: joint checking is set outside the budget, so it can't pay the card; nothing changes.
        var joint = try XCTUnwrap(budget.row("accounts", id: "joint"))
        joint["onBudget"] = false
        snapshot = try await repository.edit { [joint] in try $0.upsertRecord("accounts", joint) }
        let before = snapshot.revision
        do {
            _ = try await repository.command("cardPayment", ["id": "p1", "cardId": "visa", "fromId": "joint", "amount": 30_000, "date": .string(Dates.today)])
            XCTFail("An off-budget account paid the card")
        } catch {}
        let unchanged = try await repository.load()
        XCTAssertEqual(unchanged.revision, before)
        let ready = try XCTUnwrap(snapshot.summary).long("readyToAssign")
        let income = try XCTUnwrap(snapshot.summary).long("income")
        snapshot = try await repository.command("cardPayment", ["id": "p1", "cardId": "visa", "fromId": "savings", "amount": 30_000,
                                                                "date": .string(Dates.today), "through": .string(Dates.today)])
        budget = try XCTUnwrap(snapshot.budget)
        let paid = try XCTUnwrap(budget.row("transactions", id: "p1"))
        XCTAssertEqual(paid.rows("splits").count, 0)
        XCTAssertEqual(paid.text("transferAccountId"), "visa")
        // Not income: Ready to Assign is what it was.
        XCTAssertEqual(snapshot.summary?.long("readyToAssign"), ready)
        XCTAssertEqual(snapshot.summary?.long("income"), income)

        // C05: a rename that clears the limit renames the payment category by id, in one change.
        snapshot = try await repository.command("accountUpdate", ["id": "visa", "creditLimit": 500_000])
        snapshot = try await repository.command("accountUpdate", ["id": "visa", "name": "Travel", "creditLimit": .null])
        budget = try XCTUnwrap(snapshot.budget)
        XCTAssertEqual(budget.row("accounts", id: "visa")?.has("creditLimit"), false)
        XCTAssertEqual(budget.row("categories", id: payment.text("id"))?.text("name"), "Travel")
        snapshot = try await repository.undo()
        budget = try XCTUnwrap(snapshot.budget)
        XCTAssertEqual(budget.row("accounts", id: "visa")?.long("creditLimit"), 500_000)
        XCTAssertEqual(budget.row("categories", id: payment.text("id"))?.text("name"), "Visa")
    }
}

private extension JSON {
    func with(_ key: String, _ value: JSON) -> JSON {
        var copy = self
        copy[key] = value
        return copy
    }
}
