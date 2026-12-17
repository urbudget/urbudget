import XCTest
@testable import UrBudget

/// Brief 02: account sections, budget membership, payment and loan eligibility, opening balance
/// signs, moves within a section and the first purchase account, checked against the cases in
/// shared/fixtures/accounts.json that the engine (accounts.rs), the desktop and Android check too.
final class AccountRulesTests: XCTestCase {
    private func fixture() throws -> JSON {
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "accounts", withExtension: "json"))
        return try JSON.parse(Data(contentsOf: url))
    }

    /// The fixture's move and purchase cases' accounts: an id, a kind, archived, and onBudget when false.
    private func accounts(_ rows: [JSON]) -> [JSON] {
        rows.map { row in row.with("name", row["id"]).with("openingBalance", 0) }
    }

    /// One account as every client projects it (accounts.rs AccountView); the fixtures' balances are opening balances.
    private func projection(_ budget: JSON, _ account: JSON) -> JSON {
        let balance = account.long("openingBalance")
        let loans = Set(budget.rows("loans").map { $0.text("accountId") })
        return ["id": account["id"], "accountType": .string(AccountTypes.infer(account, balance: balance)),
                "section": .string(AccountTypes.section(account)), "onBudget": .bool(AccountTypes.onBudget(account)),
                "inNetWorth": .bool(AccountTypes.inNetWorth(account)), "paymentSource": .bool(AccountTypes.paymentSource(account)),
                "cardDestination": .bool(AccountTypes.cardDestination(account, paymentAccounts: AccountTypes.paymentAccounts(budget))),
                "purchaseEligible": .bool(AccountTypes.purchaseEligible(account)),
                "loanCapable": .bool(LoanMath.hasLoan(account, balance: balance, saved: loans)), "balance": .int(balance)]
    }

    func testC01SectionsMembershipAndTotalsMatchTheSharedFixture() throws {
        let c01 = try fixture()["c01"]
        let budget = c01["budget"], expected = c01["expected"]
        let all = budget.rows("accounts")
        XCTAssertEqual(all.map { projection(budget, $0) }, expected["accounts"].array)
        let sections: [JSON] = ["cash", "credit", "tracking", "closed"].compactMap { key in
            let rows = all.filter { AccountTypes.section($0) == key }
            guard !rows.isEmpty else { return nil }
            let total = rows.reduce(Int64(0)) { $0 + (AccountTypes.inNetWorth($1) ? $1.long("openingBalance") : 0) }
            return ["section": .string(key), "total": .int(total), "accountIds": .array(rows.map { $0["id"] })]
        }
        XCTAssertEqual(sections, expected["sections"].array)
        XCTAssertEqual(sections.reduce(Int64(0)) { $0 + $1.long("total") }, expected.long("includedTotal"))
        XCTAssertEqual(AccountTypes.purchaseAccount(all), expected.text("purchaseDefault"))
        for (card, sources) in expected["cardSources"].object {
            let account = try XCTUnwrap(all.first { $0.text("id") == card })
            XCTAssertEqual(AccountTypes.paymentSources(budget, card: account).map { $0.text("id") }, sources.array.map(\.string), card)
        }
    }

    func testX20AnImportedTrackingCardKeepsItsTypeAndHasNoLoanDetails() throws {
        let x20 = try fixture()["x20"]
        let budget = x20["budget"], expected = x20["expected"]
        let all = budget.rows("accounts")
        for want in expected["accounts"].array {
            let seen = projection(budget, try XCTUnwrap(all.first { $0.text("id") == want.text("id") }))
            for (key, value) in want.object { XCTAssertEqual(seen[key], value, "\(want.text("id")) \(key)") }
        }
        XCTAssertEqual(AccountTypes.purchaseAccount(all), expected.text("purchaseDefault"))
        // After a fresh start the engine has written the imported type down and dropped the source.
        var card = try XCTUnwrap(all.first { $0.text("id") == "trackedCard" })
        card.remove("source")
        card["accountType"] = "creditCard"
        XCTAssertEqual(AccountTypes.infer(card, balance: -40_000), "creditCard")
        XCTAssertFalse(LoanMath.hasLoan(card, balance: -40_000, saved: []))
        XCTAssertTrue(LoanMath.hasLoan(card, balance: -40_000, saved: ["trackedCard"]))
        // Its form keeps it a tracking account.
        XCTAssertEqual(AccountTypes.kind(for: AccountTypes.forEditing(card, balance: -40_000)), "tracking")
    }

    func testC02TheSignedOpeningMatchesTheEngineForTheSharedCases() throws {
        for item in try fixture()["c02"].array where item.text("route") == "create" && item["mode"] != .null {
            XCTAssertEqual(AccountTypes.signedOpening(item.long("balance"), mode: item.text("mode")), item.long("expected"), "\(item)")
        }
        XCTAssertEqual(AccountTypes.signedOpening(.min, mode: "positive"), .max)
    }

    func testC03OnlyOpenBudgetCashPaysAnOpenBudgetCardWithItsPaymentCategory() throws {
        let budget = try fixture()["x20"]["budget"]
        let all = budget.rows("accounts")
        let visa = try XCTUnwrap(all.first { $0.text("id") == "visa" })
        // Joint checking is cash but outside the budget; savings is the only source.
        XCTAssertEqual(AccountTypes.paymentSources(budget, card: visa).map { $0.text("id") }, ["savings"])
        XCTAssertEqual(PlanningCardMath.opening(budget, summary: [:], cardId: "visa").from, "savings")
        XCTAssertTrue(AccountTypes.paymentSources(budget, card: try XCTUnwrap(all.first { $0.text("id") == "trackedCard" })).isEmpty)
        XCTAssertTrue(AccountTypes.paymentSources(budget.with("categories", .array([])), card: visa).isEmpty)
        XCTAssertTrue(AccountTypes.paymentSources(budget, card: visa.with("archived", true)).isEmpty)
    }

    func testC04MovesStayWithinASectionAndKeepEveryOtherPlace() throws {
        for item in try fixture()["c04"].array {
            let move = item["move"]
            let shown = move["expectedSection"] == .null ? nil : move["expectedSection"].array.map(\.string)
            let moved = AccountTypes.moveWithinSection(accounts(item["accounts"].array), id: move.text("id"), neighbour: move.text("neighbour"),
                                                       after: move.flag("after"), shown: shown)
            XCTAssertEqual(moved?.map { $0.text("id") }, item["expected"] == .null ? nil : item["expected"].array.map(\.string), item.text("name"))
        }
    }

    func testB05AnOrdinaryPurchaseStartsInTheFirstBudgetAccountCashThenCredit() throws {
        for item in try fixture()["b05"].array {
            let context = item["context"]
            let chosen = AccountTypes.purchaseAccount(accounts(item["accounts"].array), existing: context.text("existing"), draft: context.text("draft"),
                                                      scope: context.text("scope"), previous: context.text("previous"))
            XCTAssertEqual(chosen, item["expected"] == .null ? nil : item.text("expected"), item.text("name"))
        }
    }

    func testC06OnlyATrackedDebtOffersNewLoanDetails() {
        let trackedCard: JSON = ["id": "t", "kind": "tracking", "openingBalance": -2000, "source": ["type": "creditCard"]]
        let loc: JSON = ["id": "l", "kind": "tracking", "openingBalance": -2000, "accountType": "lineOfCredit"]
        let mortgage: JSON = ["id": "m", "kind": "tracking", "openingBalance": -2000, "accountType": "mortgage"]
        XCTAssertFalse(LoanMath.hasLoan(trackedCard, balance: -2000, saved: []))
        XCTAssertFalse(LoanMath.hasLoan(loc, balance: -2000, saved: []))
        XCTAssertTrue(LoanMath.hasLoan(mortgage, balance: -2000, saved: []))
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
        snapshot = try await repository.edit { try $0.upsertRecord("accounts", joint) }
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
