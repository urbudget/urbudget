import XCTest
@testable import UrBudget

/// Savings and certificates on the iPhone: the words their cards and pages use, what needs an
/// answer, and the report's figures, from what the engine really says about a small budget.
final class DepositsTests: XCTestCase {
    func testWholeAmountFieldsKeepFractionsAndRates() {
        defer { Money.configure(budget: ["currency": "SAR"]) }
        Money.configure(budget: ["currency": "VND", "numberFormat": ["decimal": ",", "group": "."]])
        XCTAssertEqual(Deposits.shown(["kind": "money"], "120056.00"), "120056")
        XCTAssertEqual(Deposits.shown(["kind": "money"], "120056.50"), "120056,50")
        XCTAssertEqual(Deposits.shown(["kind": "percent"], "5.00"), "5,00")
        XCTAssertEqual(Deposits.plain("120056"), "120056.00")
    }
    /// Checking and savings, with one certificate at a bank: 2,500.00 at 4.50% through October.
    private func budget(plan: String = "redeem", interval: Int64 = 0, extra: [JSON] = []) -> JSON {
        var budget = AccountsReadFixture.budget([
            ["id": "bank", "kind": "cash", "openingBalance": 100_000],
            ["id": "save", "kind": "cash", "accountType": "savings", "openingBalance": 3_650_000],
            ["id": "cd", "kind": "tracking", "accountType": "termDeposit", "openingBalance": 250_000],
        ])
        budget["schemaVersion"] = 5
        budget["termDeposits"] = .array([["id": "t", "accountId": "cd", "reference": "0007", "start": "2026-01-02", "maturity": "2026-10-20",
                                          "principal": 250_000, "quoted": 8_325, "rate": 450, "interval": .int(interval), "destination": "bank",
                                          "plan": .string(plan)]] + extra)
        budget["savingsPlans"] = [["id": "save", "terms": [["id": "2026-01-01", "ratePpm": 41_375, "method": "daily365", "frequency": 3,
                                                          "payDay": 0, "destination": "bank"]]]]
        return budget
    }

    private func report(_ budget: JSON, today: String) throws -> JSON {
        try NativeCore.engine("termDepositReport", budget: budget, params: ["accountId": "cd", "from": "2025-11", "to": "2026-10", "today": .string(today)])
    }

    func testRatesKeepTheDecimalsTheyHave() {
        XCTAssertEqual(Deposits.certificateRate(["rate": 450, "ratePpm": 45_000]), AppLanguage.leftToRight("4.50%"))
        XCTAssertEqual(Deposits.certificateRate(["rate": 413, "ratePpm": 41_250]), AppLanguage.leftToRight("4.125%"), "As the bank quotes it")
        XCTAssertNil(Deposits.certificateRate(["rate": .null, "ratePpm": .null]), "A certificate with no rate")
        XCTAssertEqual(Deposits.savingsRate(42_000), AppLanguage.leftToRight("4.20%"))
        XCTAssertEqual(Deposits.savingsRate(41_375), AppLanguage.leftToRight("4.1375%"))
        XCTAssertEqual(Deposits.yield(.double(3.1)), AppLanguage.leftToRight("3.10%"))
        XCTAssertEqual(Deposits.yield(.null), "—")
    }

    func testDaysArePlainWords() {
        XCTAssertEqual(Deposits.days(4), "4 days left")
        XCTAssertEqual(Deposits.days(1), "1 day left")
        XCTAssertEqual(Deposits.days(0), "Today")
    }

    func testAccountsWithAPageOfTheirOwn() {
        let accounts = budget()["accounts"].array
        XCTAssertEqual(accounts.map(\.keepsDeposits), [false, true, true])
        XCTAssertTrue(SavingsReportModel.has(budget()))
        XCTAssertFalse(SavingsReportModel.has(AccountsReadFixture.budget([["id": "bank", "kind": "cash"]])))
        XCTAssertEqual(SavingsReportModel.filterGroups(budget()).map { $0.items.map(\.id) }, [["save"], ["cd"]])
    }

    func testNothingNeedsAnAnswerBeforeItsDay() throws {
        let early = try report(budget(), today: "2026-10-16")
        XCTAssertEqual(Deposits.issues(early, currency: "USD"), [])
        XCTAssertEqual(Deposits.nextMaturity(early)?.text("reference"), "0007")
        XCTAssertEqual(Deposits.nextMaturity(early)?.long("daysLeft"), 4)
    }

    func testAMaturedCertificateAsksWhatTheBankDid() throws {
        let late = try report(budget(), today: "2026-10-23")
        let issues = Deposits.issues(late, currency: "USD")
        XCTAssertEqual(issues.count, 1)
        XCTAssertTrue(issues[0].text.contains("Certificate 0007 matured on"), issues[0].text)
        // Its own card says which one it is already.
        XCTAssertEqual(issues[0].brief, "What did the bank do with the money?")
        // Its own plan's answer comes first, and every answer is about that certificate.
        XCTAssertEqual(issues[0].answers.first?.ask, DepositAsk(command: .certificate, mode: "redeem", id: "t"))
        XCTAssertEqual(issues[0].answers.first?.label, "Cash out")
        XCTAssertTrue(issues[0].answers.allSatisfy { $0.ask.id == "t" })
        XCTAssertNil(Deposits.nextMaturity(late))
    }

    func testAPaymentThatsDueIsSaidInsteadOfTheDaysToMaturity() throws {
        let waiting = try report(budget(interval: 1), today: "2026-03-10")
        XCTAssertEqual(Deposits.standing(waiting.rows("certificates")[0]), "Payment due")
        // Matured is the certificate's own day, however its profit is paid.
        let late = try report(budget(), today: "2026-10-23")
        XCTAssertEqual(Deposits.standing(late.rows("certificates")[0]), "Matured")
        XCTAssertFalse(Deposits.ends(late.rows("certificates")[0]).contains("Matures"))
        let read = try NativeCore.engine("savingsReport", budget: budget(interval: 1), params: ["from": "2026-01", "to": "2026-03", "accountIds": [], "today": "2026-03-10"])
        let row = SavingsReportModel(read, currency: "USD", names: ["save": "save", "bank": "bank"]).certificates[0]
        XCTAssertTrue(row.due)
        XCTAssertEqual(row.standing, "Payment due")
        XCTAssertTrue(Deposits.issues(waiting, currency: "USD")[0].brief?.hasPrefix("About ") == true)
    }

    func testWhatHappensAtMaturity() throws {
        func outcome(_ plan: String) throws -> [String?] {
            let figure = Deposits.outcome(try report(budget(plan: plan), today: "2026-10-16").rows("certificates")[0]) { $0 == "bank" ? "Checking" : "" }
            return [figure.value, figure.note]
        }
        XCTAssertEqual(try outcome("redeem"), ["Cash out", "Into Checking"])
        XCTAssertEqual(try outcome("renewPrincipal"), ["Renew", "Profit paid out"])
        XCTAssertEqual(try outcome("renewAll"), ["Renew", "With the profit"])
        XCTAssertEqual(try outcome("review"), ["Decide then", nil])
    }

    func testAFormSaysWhatItComesTo() throws {
        func form(_ mode: String) throws -> JSON {
            try NativeCore.engine("termDepositForm", budget: budget(), params: ["accountId": "cd", "mode": .string(mode), "id": "t", "today": "2026-10-23"])
        }
        let out = try form("redeem"), typed = ["profit": Money.editable(8_325), "fee": Money.editable(1_000)]
        XCTAssertEqual(Deposits.total(out, typed, currency: "USD")?.label, "Total paid out")
        XCTAssertEqual(Deposits.total(out, typed, currency: "USD")?.value, money(257_325, "USD"))
        // A figure still being typed counts for nothing.
        XCTAssertEqual(Deposits.total(out, ["profit": "x"], currency: "USD")?.value, money(250_000, "USD"))
        let again = Deposits.total(try form("renewAll"), typed, currency: "USD")
        XCTAssertEqual([again?.label, again?.value], ["New certificate", money(257_325, "USD")])
        XCTAssertEqual(Deposits.total(try form("renewPrincipal"), typed, currency: "USD")?.value, money(7_325, "USD"))
        XCTAssertNil(Deposits.total(try form("edit"), typed, currency: "USD"))
    }

    func testAmountsAreWrittenAsTheBudgetWritesThem() {
        let mark = Money.decimalMark()
        XCTAssertEqual(Deposits.shown(["kind": "money"], "1234.50"), "1234\(mark)50")
        XCTAssertEqual(Deposits.shown(["kind": "text"], "A.1"), "A.1")
        XCTAssertEqual(Deposits.plain("1234\(mark)50"), "1234.50")
        XCTAssertEqual(Deposits.plain("twelve"), "twelve")
    }

    func testMoneyOutsideACertificateIsPointedOut() throws {
        var held = budget()
        held["accounts"] = .array(held["accounts"].array.map { row in
            var row = row
            if row.text("id") == "cd" { row["openingBalance"] = 300_000 }
            return row
        })
        let issues = Deposits.issues(try report(held, today: "2026-10-16"), currency: "USD")
        XCTAssertEqual(issues.map(\.id), ["difference"])
        XCTAssertNil(issues[0].brief, "it isn't about one certificate, so no card can ask it")
        XCTAssertEqual(issues[0].answers.map(\.ask.mode), ["existing"])
    }

    func testSavingsWithoutInterestTrackingShowBalancesAndChange() throws {
        var plain = AccountsReadFixture.budget([
            ["id": "save", "kind": "cash", "accountType": "savings", "openingBalance": 50_000],
        ])
        plain["schemaVersion"] = 2
        let read = try NativeCore.engine("savingsReport", budget: plain, params: ["from": "2026-05", "to": "2026-10", "today": "2026-10-16"])
        let model = SavingsReportModel(read, currency: "USD", names: [:])
        XCTAssertTrue(model.balancesOnly)
        XCTAssertEqual(model.tiles.map(\.label), ["Total Balance", "Change"])
        XCTAssertNil(model.earnings)
        XCTAssertEqual(model.accounts.first?.figure, money(50_000, "USD"))
    }

    func testTheReportAddsSavingsAndCertificates() throws {
        let read = try NativeCore.engine("savingsReport", budget: budget(), params: ["from": "2026-05", "to": "2026-10", "accountIds": [], "today": "2026-10-16"])
        let model = SavingsReportModel(read, currency: "USD", names: ["save": "save", "bank": "bank"])
        XCTAssertFalse(model.empty)
        XCTAssertEqual(model.tiles.map(\.label), ["Total Balance", "Savings", "Term deposits", "Net Earnings", "Change"])
        XCTAssertEqual(model.tiles.prefix(3).map(\.value), [money(3_900_000, "USD"), money(3_650_000, "USD"), money(250_000, "USD")])
        // Savings and certificates are one stack each month, with a key to tell them apart.
        XCTAssertEqual(model.balance.keys, ["2026-05", "2026-06", "2026-07", "2026-08", "2026-09", "2026-10"])
        XCTAssertEqual(model.balanceLegend?.map(\.label), ["Savings", "Term deposits"])
        XCTAssertEqual(model.accounts.map(\.id), ["save"])
        XCTAssertNil(model.savings, "one account needs no total")
        XCTAssertEqual(model.certificates.map(\.name), ["Certificate 0007"])
        XCTAssertEqual(model.certificates[0].account, "cd")
        XCTAssertFalse(model.certificates[0].due)

        // Its card on the overview is the last month's, for savings and certificates together.
        let card = try XCTUnwrap(SavingsReportModel.card(read, currency: "USD", current: "2026-10"))
        XCTAssertEqual(card.id, ReportTopic.savings)
        XCTAssertEqual(card.figure, money(3_900_000, "USD"))
        XCTAssertEqual(card.bars?.series.first?.values.count, 6)
        XCTAssertEqual(card.bars?.partial, 5)
    }

    func testABudgetWithNeitherHasNothingToReport() throws {
        let plain = AccountsReadFixture.budget([["id": "bank", "kind": "cash", "openingBalance": 100_000]])
        let read = try NativeCore.engine("savingsReport", budget: plain, params: ["from": "2026-05", "to": "2026-10", "accountIds": [], "today": "2026-10-16"])
        XCTAssertTrue(SavingsReportModel(read, currency: "USD", names: [:]).empty)
        XCTAssertNil(SavingsReportModel.card(read, currency: "USD", current: "2026-10"))
    }

    func testTheCertificatesPartOfAnInvestmentReport() throws {
        let read = try NativeCore.engine("investmentsReport", budget: budget(), params: ["from": "2026-05", "to": "2026-10", "accountIds": [], "today": "2026-10-16"])
        let deposits = try XCTUnwrap(ReportMath.parsePortfolio(read).deposits)
        let allocation = try XCTUnwrap(DepositsPartModel(deposits, view: "allocation", currency: "USD"))
        XCTAssertEqual(allocation.rows.map(\.value), [money(250_000, "USD")])
        XCTAssertNil(allocation.rows[0].subtitle, "today's allocation says only what they hold")
        XCTAssertNil(allocation.total, "one bank needs no total under it")
        XCTAssertFalse(allocation.beside, "no investment account for the rest of the report to cover")
        let performance = try XCTUnwrap(DepositsPartModel(deposits, view: "performance", currency: "USD"))
        XCTAssertEqual(performance.rows[0].subtitle, "Net Earnings \(Investments.signed(0, "USD"))")
        XCTAssertNil(ReportMath.parsePortfolio(["months": []]).deposits)
        XCTAssertNil(DepositsPartModel(.null, view: "performance", currency: "USD"))
    }

    func testLiquidityReadsAsTheForecastDoes() throws {
        let short: JSON = ["today": "2026-10-30", "through": "2026-11-02", "liquid": 100_000, "locked": 250_000, "unlinked": 50_000,
                           "lowest": ["amount": -40_000, "date": "2026-11-01"], "gap": ["amount": 40_000, "date": "2026-11-01"],
                           "nextMaturity": "2026-11-03", "nextName": "Certificate 0007",
                           "line": [100_000, 100_000, -40_000, -30_000], "known": [100_000, 100_000, -40_000, -40_000],
                           "categories": [["categoryId": "fund", "name": "Emergency", "available": 90_000, "locked": 100_000, "accessible": 0, "fundingGap": 10_000]]]
        let model = LiquidityModel(short, currency: "USD")
        XCTAssertEqual(model.warning, "Cash could run \(money(40_000, "USD")) short from \(Money.date("2026-11-01"))")
        XCTAssertEqual(model.tiles.map(\.label), ["Cash you can spend now", "Locked in Certificates", "Lowest Balance", "Next Maturity"])
        XCTAssertEqual(model.tiles[2].value, money(-40_000, "USD"))
        XCTAssertEqual(model.tiles[2].tone, .negative)
        XCTAssertEqual(model.tiles[3].note, "Certificate 0007 · 4 days left")
        // A balance a day from today, named at today and at each month's first day.
        let chart = try XCTUnwrap(model.chart)
        XCTAssertEqual(chart.keys, ["2026-10-30", "2026-10-31", "2026-11-01", "2026-11-02"])
        XCTAssertEqual(chart.xTicks.compactMap { $0?.short }, ["Today", "Nov"])
        XCTAssertEqual(model.legend.map(\.dashed), [false, true])
        XCTAssertEqual(model.categories[0].row.subtitle, "Available \(money(90_000, "USD")) · \(money(100_000, "USD")) locked")
        XCTAssertEqual(model.categories[0].gap, "\(money(10_000, "USD")) short of what's locked")

        var fine = short
        fine["gap"] = .null
        XCTAssertNil(LiquidityModel(fine, currency: "USD").warning)
    }

    func testLiquidityIsThereOnlyWhileCertificatesBackTheBudget() {
        func budget(_ onBudget: Bool) -> JSON {
            ["accounts": [["id": "cd", "kind": "tracking", "accountType": "termDeposit", "onBudget": .bool(onBudget)], ["id": "bank", "kind": "cash", "accountType": "checking"]]]
        }
        XCTAssertTrue(budget(true).backsBudget)
        XCTAssertFalse(budget(false).backsBudget)
    }
}
