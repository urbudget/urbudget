import XCTest
@testable import UrBudget

/// Android's ReportMathTest and ReportScopeTest, against the Swift port of the report presentation maths.
final class ReportsTests: XCTestCase {
    /// Date presets are the engine's (`date_presets`), asked of the runtime.
    override class func setUp() { TestLibrary.runtime() }

    private let today = "2026-10-21"

    override func setUp() {
        super.setUp()
        Money.configure(budget: ["currency": "USD", "dateFormat": "iso", "numberFormat": ["decimal": ".", "group": ",", "symbol": "none"]])
    }

    override func tearDown() {
        Money.configure(budget: ["currency": "SAR"])
        super.tearDown()
    }

    // MARK: Fixtures

    private func account(_ id: String, _ name: String, _ kind: String, type: String = "", archived: Bool = false, netWorth: Bool = true) -> JSON {
        ["id": .string(id), "name": .string(name), "kind": .string(kind), "accountType": .string(type), "archived": .bool(archived),
         "netWorth": .bool(netWorth), "openingBalance": 0]
    }

    private func split(_ amount: Int64, _ category: String? = nil, unassigned: Bool? = nil) -> JSON {
        var split: JSON = ["amount": .int(amount), "categoryId": category.map(JSON.string) ?? .null]
        if let unassigned { split["unassigned"] = .bool(unassigned) }
        return split
    }

    private func transaction(_ id: String, _ date: String, _ accountId: String, _ payee: String, _ splits: JSON..., transferTo: String? = nil) -> JSON {
        var transaction: JSON = ["id": .string(id), "date": .string(date), "accountId": .string(accountId), "payee": .string(payee), "splits": .array(splits)]
        if let transferTo { transaction["transferAccountId"] = .string(transferTo) }
        return transaction
    }

    private func budget(_ categories: [(String, String, String)] = [], accounts: [JSON] = [], transactions: [JSON] = [], groupOrder: [String] = []) -> JSON {
        ["currency": "USD",
         "categories": .array(categories.map { ["id": .string($0.0), "name": .string($0.1), "group": .string($0.2)] }),
         "accounts": .array(accounts), "transactions": .array(transactions), "groupOrder": JSON(groupOrder)]
    }

    /// `budget` with the fields the engine needs to read it: a schema, no targets, a payment
    /// category for each credit account, and each transaction's memo, status and amount (its lines
    /// added up).
    private func engineBudget(_ budget: JSON) -> JSON {
        var full = budget
        full["schemaVersion"] = 2
        full["name"] = "Reports"
        full["assignments"] = []
        let payments: [JSON] = budget["accounts"].array.filter { $0.text("kind") == "credit" }.map { card in
            ["id": .string("pay-" + card.text("id")), "name": .string(card.text("name")), "group": "Credit Card Payments",
             "paymentAccountId": card["id"]]
        }
        full["categories"] = .array((budget["categories"].array + payments).map { var c = $0; if !c.has("target") { c["target"] = 0 }; return c })
        full["transactions"] = .array(budget["transactions"].array.map { t in
            var t = t
            t["memo"] = .string(t.text("memo"))
            t["status"] = .string(t.text("status", "uncleared"))
            t["amount"] = .int(t["splits"].array.map { $0.long("amount") }.reduce(0, +))
            return t
        })
        return full
    }

    /// A month as the engine writes it; `groups` is its spending by group, as the engine adds it up.
    private func month(_ m: String, income: Int64 = 0, spending: Int64 = 0, categories: [String: Int64] = [:], accounts: [String: Int64] = [:],
                       assets: Int64 = 0, debt: Int64 = 0, sources: [String: Int64] = [:], groups: [String: Int64] = [:]) -> ReportMonth {
        ReportMonth(month: m, income: income, spending: spending, netIncome: income - spending, assets: assets, debt: debt, netWorth: assets - debt,
                    inflow: 0, outflow: 0, categories: ReportAmounts(categories), incomeSources: ReportAmounts(sources), accounts: ReportAmounts(accounts),
                    groups: ReportAmounts(groups))
    }

    /// A report of `months`; `figures` are the engine's figures for the range, as a test gives them.
    private func data(_ months: [ReportMonth], opening: [String: Int64]? = nil, days: [String: Int64] = [:], age: Int64? = nil,
                      figures: ReportFigures = ReportFigures()) -> ReportData {
        var categories: [String: Int64] = [:]
        var sources: [String: Int64] = [:]
        for m in months {
            for (key, value) in m.categories.entries { categories[key, default: 0] += value }
            for (key, value) in m.incomeSources.entries { sources[key, default: 0] += value }
        }
        var ages: [String: Int64?] = [:]
        for m in months { ages[m.month] = .some(nil) }
        return ReportData(months: months, categories: ReportAmounts(categories), incomeSources: ReportAmounts(sources), payees: [],
                          days: ReportAmounts(days), income: months.map(\.income).reduce(0, +), spending: months.map(\.spending).reduce(0, +),
                          transactionCount: 0, ageOfMoney: age, openingAccounts: opening.map { ReportAmounts($0) } ?? months.first?.accounts ?? ReportAmounts(),
                          ageOfMoneyByMonth: ages, figures: figures)
    }

    /// A part of the engine's `folds`, as a test gives it: its amount is its months added up.
    private func part(_ key: String, _ slot: Int?, _ months: [Int64], average: Int64 = 0) -> ReportPartFold.Part {
        ReportPartFold.Part(key: key, slot: slot, amount: months.reduce(0, +), months: months, average: average)
    }

    // MARK: ReportMathTest

    /// A preset's months are the engine's (`date_presets`, the register's days by month), asked on
    /// this month; all dates run from the first month with anything in it.
    func testPresetsCoverTheDesktopsMonths() {
        let now = "2026-10"
        XCTAssertEqual(ReportMath.rangeFor(.last3, today: now, earliest: ""), ReportRange(preset: .last3, from: "2026-08", to: "2026-10"))
        XCTAssertEqual(ReportMath.rangeFor(.all, today: now, earliest: "2024-03-15"), ReportRange(preset: .all, from: "2024-03", to: "2026-10"))
        XCTAssertEqual(ReportMath.customRange(from: "2026-09", to: "2026-01"), ReportRange(preset: .custom, from: "2026-01", to: "2026-09"))
        XCTAssertEqual(ReportMath.defaultRange(month: "2026-10", today: now), ReportMath.rangeFor(.last12, today: now, earliest: ""))
        XCTAssertEqual(ReportMath.defaultRange(month: "2026-03", today: now), ReportRange(preset: .custom, from: "2025-04", to: "2026-03"))
    }

    /// A report's months are a period the arrows step: a month, a calendar quarter or year, or a
    /// run of months that slides one month at a time.
    func testPeriodsStepByTheirOwnLength() {
        let now = "2026-11"
        let november = ReportMath.period(.month, containing: now, today: now)
        XCTAssertEqual(november, ReportRange(preset: .month, from: "2026-11", to: "2026-11"))
        XCTAssertEqual(ReportMath.periodLabel(november), "November 2026")
        XCTAssertEqual(ReportMath.stepPeriod(november, by: -1, today: now, earliest: "2024-03"), ReportRange(preset: .month, from: "2026-10", to: "2026-10"))
        // Nothing comes after this month.
        XCTAssertNil(ReportMath.stepPeriod(november, by: 1, today: now, earliest: "2024-03"))
        // A year's first month steps back into the year before.
        XCTAssertEqual(ReportMath.stepPeriod(ReportMath.period(.month, containing: "2026-01", today: now), by: -1, today: now, earliest: "")?.from, "2025-12")

        // A quarter or year under way ends at this month, and is still that quarter or year.
        let quarter = ReportMath.period(.quarter, containing: now, today: now)
        XCTAssertEqual(quarter, ReportRange(preset: .quarter, from: "2026-10", to: "2026-11"))
        XCTAssertEqual(ReportMath.periodLabel(quarter), "Q4 2026")
        XCTAssertEqual(ReportMath.periodKind(quarter), .quarter)
        let third = ReportMath.stepPeriod(quarter, by: -1, today: now, earliest: "")
        XCTAssertEqual(third, ReportRange(preset: .quarter, from: "2026-07", to: "2026-09"))
        XCTAssertEqual(third.flatMap { ReportMath.stepPeriod($0, by: 1, today: now, earliest: "") }, quarter)
        XCTAssertNil(ReportMath.stepPeriod(quarter, by: 1, today: now, earliest: ""))
        let year = ReportMath.period(.year, containing: now, today: now)
        XCTAssertEqual(year, ReportRange(preset: .year, from: "2026-01", to: "2026-11"))
        XCTAssertEqual(ReportMath.periodLabel(year), "2026")
        XCTAssertEqual(ReportMath.stepPeriod(year, by: -1, today: now, earliest: ""), ReportRange(preset: .year, from: "2025-01", to: "2025-12"))
        // In January a year is one month long, and still a year: it steps by years.
        let january = ReportMath.period(.year, containing: "2026-01", today: "2026-01")
        XCTAssertEqual(january, ReportRange(preset: .year, from: "2026-01", to: "2026-01"))
        XCTAssertEqual(ReportMath.periodKind(january), .year)
        XCTAssertEqual(ReportMath.stepPeriod(january, by: -1, today: "2026-01", earliest: "")?.from, "2025-01")

        // A run of months slides by one, and is named by its ends.
        let twelve = ReportMath.period(.months(12), containing: now, today: now)
        XCTAssertEqual(twelve, ReportRange(preset: .last12, from: "2025-12", to: "2026-11"))
        XCTAssertEqual(ReportMath.periodKind(twelve), .months(12))
        XCTAssertEqual(ReportMath.periodLabel(twelve), "Dec 2025 – Nov 2026")
        XCTAssertEqual(ReportMath.stepPeriod(twelve, by: -1, today: now, earliest: ""), ReportRange(preset: .custom, from: "2025-11", to: "2026-10"))
        XCTAssertNil(ReportMath.stepPeriod(twelve, by: 1, today: now, earliest: ""))
        XCTAssertEqual(ReportMath.periodKind(ReportMath.customRange(from: "2026-03", to: "2026-03")), .month)
        XCTAssertEqual(ReportMath.periodKind(ReportMath.rangeFor(.ytd, today: now, earliest: "")), .year)

        // All dates has no before or after; nothing steps back past the first month with anything in it.
        let all = ReportMath.rangeFor(.all, today: now, earliest: "2024-03-15")
        XCTAssertEqual(ReportMath.periodKind(all), .all)
        XCTAssertEqual(ReportMath.periodLabel(all), "All dates")
        XCTAssertNil(ReportMath.stepPeriod(all, by: -1, today: now, earliest: "2024-03"))
        let first = ReportMath.period(.month, containing: "2024-03", today: now)
        XCTAssertNil(ReportMath.stepPeriod(first, by: -1, today: now, earliest: "2024-03-15"))
        XCTAssertNotNil(ReportMath.stepPeriod(first, by: 1, today: now, earliest: "2024-03-15"))

        // A month chosen by name keeps the period's length: the quarter or year that holds it, or as many months ending with it.
        XCTAssertEqual(ReportMath.periodAt(november, month: "2026-03", today: now), ReportRange(preset: .month, from: "2026-03", to: "2026-03"))
        XCTAssertEqual(ReportMath.periodAt(quarter, month: "2026-02", today: now), ReportRange(preset: .quarter, from: "2026-01", to: "2026-03"))
        XCTAssertEqual(ReportMath.periodAt(year, month: "2025-06", today: now), ReportRange(preset: .year, from: "2025-01", to: "2025-12"))
        XCTAssertEqual(ReportMath.periodAt(twelve, month: "2026-03", today: now), ReportRange(preset: .custom, from: "2025-04", to: "2026-03"))
        XCTAssertEqual(ReportMath.periodAt(twelve, month: "2027-02", today: now), twelve)
        XCTAssertEqual(ReportMath.periodAt(all, month: "2025-01", today: now), ReportRange(preset: .month, from: "2025-01", to: "2025-01"))

        // The views that say where a period's spending went open on the budget's month; the rest on twelve.
        XCTAssertEqual(ReportMath.defaultRange(month: "2026-09", today: now, single: true), ReportRange(preset: .month, from: "2026-09", to: "2026-09"))
        XCTAssertEqual(ReportInfo.all.map(\.id).filter(ReportMath.showsStrip), ["categories", "payees", "calendar"])
    }

    /// All dates is kept without months of its own: they are read each time its figures are asked
    /// for, so it covers the budget as it stands, not as it stood when the period was chosen.
    func testAllDatesCoversTheBudgetAsItStands() {
        let all = ReportMath.allDates
        XCTAssertEqual(ReportMath.periodKind(all), .all)
        XCTAssertEqual(ReportMath.periodLabel(all), "All dates")
        var months = ReportMath.months(of: all, earliest: "2024-03", today: "2026-10")
        XCTAssertEqual(months.from, "2024-03")
        XCTAssertEqual(months.to, "2026-10")
        // A transaction entered before the first one, and a new month begun, are covered.
        months = ReportMath.months(of: all, earliest: "2023-11-20", today: "2026-11")
        XCTAssertEqual(months.from, "2023-11")
        XCTAssertEqual(months.to, "2026-11")
        // So are they by all dates that came with months of its own.
        months = ReportMath.months(of: ReportMath.rangeFor(.all, today: "2026-10", earliest: "2024-03-15"), earliest: "2023-11", today: "2026-11")
        XCTAssertEqual(months.from, "2023-11")
        XCTAssertEqual(months.to, "2026-11")
        // Any other period keeps its months; an end left open is read as all dates' ends are.
        months = ReportMath.months(of: ReportMath.customRange(from: "2025-04", to: "2026-03"), earliest: "2023-11", today: "2026-11")
        XCTAssertEqual(months.from, "2025-04")
        XCTAssertEqual(months.to, "2026-03")
        months = ReportMath.months(of: ReportMath.customRange(from: "", to: "2026-03"), earliest: "2023-11", today: "2026-11")
        XCTAssertEqual(months.from, "2023-11")
        XCTAssertEqual(months.to, "2026-03")
        // With its months read, it is still all dates by name, with no period before or after.
        let shown = ReportRange(preset: all.preset, from: "2024-03", to: "2026-10")
        XCTAssertEqual(ReportMath.periodLabel(shown), "All dates")
        XCTAssertNil(ReportMath.stepPeriod(shown, by: -1, today: "2026-10", earliest: "2024-03"))
        XCTAssertNil(ReportMath.stepPeriod(shown, by: 1, today: "2026-10", earliest: "2024-03"))
    }

    func testTheStripShowsTwelveMonthsAndMarksTheReportsOwn() {
        let now = "2026-11"
        // Pages of twelve counted back from this month: every month of a page shows the same twelve.
        func window(_ from: String, _ to: String) -> [String] {
            let w = ReportMath.stripWindow(from: from, to: to, today: now)
            return [w.from, w.to]
        }
        XCTAssertEqual(window("2026-11", "2026-11"), ["2025-12", "2026-11"])
        XCTAssertEqual(window("2025-12", "2025-12"), ["2025-12", "2026-11"])
        XCTAssertEqual(window("2026-03", "2026-03")[1], "2026-11")
        // An older month turns to the page it's on, and stays there while stepping inside it.
        XCTAssertEqual(window("2025-11", "2025-11"), ["2024-12", "2025-11"])
        XCTAssertEqual(window("2025-02", "2025-02"), ["2024-12", "2025-11"])
        XCTAssertEqual(window("2024-12", "2024-12"), ["2024-12", "2025-11"])
        XCTAssertEqual(window("2024-11", "2024-11"), ["2023-12", "2024-11"])
        // A period across two pages ends the strip with it; a longer one shows its last twelve.
        XCTAssertEqual(window("2025-09", "2025-11"), ["2024-12", "2025-11"])
        XCTAssertEqual(window("2025-10", "2025-12"), ["2025-01", "2025-12"])
        XCTAssertEqual(window("2024-01", "2026-06"), ["2025-07", "2026-06"])

        let ctx = ReportMath.parseBudget(budget([("c1", "Groceries", "Food")]), today: today)
        let months = [month("2026-08", spending: 40_000), month("2026-09", spending: 52_000), month("2026-10", spending: 50_000), month("2026-11", spending: 20_000)]
        let october = ReportMath.stripModel(months, ctx, from: "2026-10", to: "2026-10", today: now)
        XCTAssertEqual(october.labels, ["Aug", "Sep", "Oct", "Nov"])
        XCTAssertEqual(october.selected, 2...2)
        XCTAssertEqual(october.texts[2], "October 2026, 500.00")
        XCTAssertEqual(october.note, "20.00 less than September 2026")
        XCTAssertEqual(october.labelStep, 1)
        XCTAssertEqual(ReportMath.stripModel(months, ctx, from: "2026-09", to: "2026-09", today: now).note, "120.00 more than August 2026")
        // The month under way says so; a longer period has no single month to compare.
        XCTAssertEqual(ReportMath.stripModel(months, ctx, from: now, to: now, today: now).note, "300.00 less than October 2026 so far")
        let quarter = ReportMath.stripModel(months, ctx, from: "2026-10", to: "2026-11", today: now)
        XCTAssertEqual(quarter.selected, 2...3)
        XCTAssertNil(quarter.note)
        // The first column has no month before it, and a period off the strip marks nothing.
        XCTAssertNil(ReportMath.stripModel(months, ctx, from: "2026-08", to: "2026-08", today: now).note)
        XCTAssertNil(ReportMath.stripModel(months, ctx, from: "2025-01", to: "2025-01", today: now).selected)
        // While a group is open, its columns are that group's spending.
        let food = ReportMath.parseBudget(budget([("c1", "Groceries", "Food"), ("c2", "Rent", "Bills")]), today: today)
        let grouped = [month("2026-10", spending: 1_500, categories: ["c1": 400, "c2": 1_100], groups: ["Food": 400, "Bills": 1_100]),
                       month("2026-11", spending: 700, categories: ["c1": 700], groups: ["Food": 700])]
        let inFood = ReportMath.stripModel(grouped, food, from: now, to: now, today: now, group: "Food")
        XCTAssertEqual(inFood.values, [400, 700])
        XCTAssertEqual(inFood.note, "3.00 more than October 2026 so far")
        XCTAssertEqual(ReportMath.stripModel(grouped, food, from: now, to: now, today: now, group: "Bills").values, [1_100, 0])
        // Long month names are written under every second column, the last among them.
        var wide = october
        wide.labelStep = 2
        XCTAssertEqual(wide.months.indices.filter(wide.labelled), [1, 3])
    }

    /// Every category on one ring: the ring keeps each group's categories together, in tints of
    /// the group's colour; the list ranks them all, each with its group.
    func testCategoriesShareOneRingInTheirGroupsColours() {
        let ctx = ReportMath.parseBudget(budget([("c1", "Groceries", "Food"), ("c2", "Takeaway", "Food"), ("c3", "Rent", "Bills"), ("c4", "Power", "Bills")],
                                                groupOrder: ["Bills", "Food"]), today: today)
        // October against September, as the engine compares them.
        let changes = ReportChangesFigures(month: "2026-10", months: 1, groups: ["Bills": ReportChange(change: -250, average: 1000)],
                                           categories: ["c1": ReportChange(change: -100, average: 400), "c2": ReportChange(change: 150, average: 50),
                                                        "c4": ReportChange(change: -250, average: 100)])
        let report = data([
            month("2026-09", spending: 1450, categories: ["c1": 400, "c2": 50, "c3": 900, "c4": 100]),
            month("2026-10", spending: 1250, categories: ["c1": 300, "c2": 200, "c3": 900, "c4": -150]),
        ], figures: ReportFigures(groups: ReportAmounts(["Bills": 1750, "Food": 950]), categoriesWithSpending: 3, biggestCategory: "c3", changes: changes,
                                  folds: ReportFolds(groups: ReportPartFold(parts: [part("Bills", 0, [1000, 750]), part("Food", 1, [450, 500]),
                                                                                part(ReportMath.uncategorized, 2, [0, 0])]))))
        let view = ReportMath.flatCategoryView(report, ctx, today: today)
        XCTAssertTrue(view.flat)
        XCTAssertNil(view.group)
        // The ring: Bills then Food, each largest first; a refund's net isn't a slice.
        XCTAssertEqual(view.slices.map(\.label), ["Rent", "Groceries", "Takeaway"])
        XCTAssertEqual(view.slices.map(\.color), [0, 1, 1])
        XCTAssertEqual(view.slices.map(\.tint), [0, 0, 0.4])
        // The list: every category by amount, with its group and its tint.
        XCTAssertEqual(view.rows.map(\.label), ["Rent", "Groceries", "Takeaway", "Power"])
        XCTAssertEqual(view.rows.map(\.note), ["Bills", "Food", "Food", "Bills"])
        XCTAssertEqual(view.rows.map(\.valueText), ["18.00", "7.00", "2.50", "-0.50"])
        XCTAssertEqual(view.rows[0].detail, "66.7%")
        XCTAssertEqual(view.rows.map(\.tint), [0, 0, 0.4, 0.4])
        XCTAssertEqual(view.centerValue, "27.00")
        XCTAssertEqual(view.tiles.map(\.label), ["Spending", "Monthly Average", "Top Category", "Categories With Spending"])
        XCTAssertEqual(view.tiles[2].value, "Rent")
        XCTAssertEqual(view.tiles[3].value, "3")
        // Down a group they alternate lighter and darker, evenly, the first in the group's own colour.
        XCTAssertEqual((0...4).map { ReportMath.categoryTint($0, count: 5) }, [0, 0.2, -0.15, 0.4, -0.3])
        XCTAssertEqual(ReportMath.categoryTint(0, count: 1), 0)
        // The month against the average is by category too.
        XCTAssertEqual(ReportMath.changesView(report, ctx, group: nil, flat: true, todayMonth: "2026-11")?.rows.map(\.label), ["Power", "Takeaway", "Groceries"])
        // The report asks for it only where no group is open.
        let scope = ReportScope(from: "2026-09", to: "2026-10", accounts: [], someCategories: false, today: today, weekStart: 1)
        guard case .categories(let flat)? = ReportMath.reportView("categories", report, ctx, scope, ReportOptions(flat: true)),
              case .categories(let grouped)? = ReportMath.reportView("categories", report, ctx, scope, ReportOptions(group: "Food", flat: true)) else {
            return XCTFail("the category view")
        }
        XCTAssertTrue(flat.flat)
        XCTAssertFalse(grouped.flat)
        XCTAssertEqual(grouped.rows.map(\.label), ["Groceries", "Takeaway"])
    }

    func testEarliestMonthIsTheFirstTransactionOrThisMonth() {
        let ctx = ReportMath.parseBudget(budget(transactions: [transaction("t", "2024-02-29", "a", "x", split(1))]), today: today)
        XCTAssertEqual(ctx.earliestMonth, "2024-02")
        XCTAssertEqual(ReportMath.parseBudget(budget(), today: today).earliestMonth, "2026-10")
    }

    func testPayeesFoldIntoTilesTheWayTheDesktopDoes() {
        let same = [Int64](repeating: 100, count: 20)
        XCTAssertEqual(ReportMath.foldPayees(same) { $0 }.big.count, 14)
        let eightAndTwoSmall = [Int64](repeating: 1000, count: 8) + [10, 10]
        let folded = ReportMath.foldPayees(eightAndTwoSmall) { $0 }
        XCTAssertEqual(folded.big.count, 8)
        XCTAssertEqual(folded.rest.count, 2)
        let eightAndOneSmall = [Int64](repeating: 1000, count: 8) + [10]
        let kept = ReportMath.foldPayees(eightAndOneSmall) { $0 }
        XCTAssertEqual(kept.big.count, 9)
        XCTAssertEqual(kept.rest.count, 0)
        XCTAssertEqual(ReportMath.foldPayees([5, 3, 1] as [Int64]) { $0 }.big.count, 3)
    }

    /// The engine's trend, its rate in thousandths of a percent, shown whole.
    func testTrendComparesTheLaterHalfWithTheEarlier() {
        let up = ReportMath.trendTile(ReportTrend(months: 2, recent: 200, earlier: 100, change: 100_000, direction: "up"))
        XCTAssertEqual(up.value, "+100%")
        XCTAssertEqual(up.tone, .negative)
        XCTAssertEqual(up.note, "last 2 months against the 2 before")
        let down = ReportMath.trendTile(ReportTrend(months: 1, recent: 100, earlier: 300, change: -66_667, direction: "down"))
        XCTAssertEqual(down.value, "-67%")
        XCTAssertEqual(down.tone, .positive)
        // The tone is the engine's direction, never the rate's sign: more spent after a month of
        // refunds is a negative rate, and still the red tone.
        XCTAssertEqual(ReportMath.trendTile(ReportTrend(months: 1, recent: 100, earlier: -100, change: -200_000, direction: "up")).tone, .negative)
        XCTAssertEqual(ReportMath.trendTile(ReportTrend(months: 1, recent: 100, earlier: 100, change: 0, direction: "same")).tone, .none)
        let single = ReportMath.trendTile(nil)
        XCTAssertEqual(single.value, "—")
        XCTAssertEqual(single.note, "needs two months or more")
        let unknown = ReportMath.trendTile(ReportTrend(months: 2, recent: 50, earlier: 0, change: nil, direction: "up"))
        XCTAssertEqual(unknown.value, "—")
        XCTAssertEqual(unknown.tone, .none, "no tone without a rate")
    }

    func testChangesSetTheLastFullMonthAgainstTheAverageBefore() throws {
        let ctx = ReportMath.parseBudget(budget([("c1", "Groceries", "Food"), ("c2", "Takeaway", "Food"), ("c3", "Rent", "Bills")],
                                                groupOrder: ["Bills", "Food"]), today: today)
        XCTAssertEqual(ctx.spendingGroups, ["Bills", "Food", ReportMath.uncategorized])
        // September (October is still going) against July and August, as the engine compares them.
        let report = data([month("2026-07"), month("2026-08"), month("2026-09"), month("2026-10")], figures: ReportFigures(changes: ReportChangesFigures(
            month: "2026-09", months: 2, groups: ["Food": ReportChange(change: 500, average: 150)],
            categories: ["c1": ReportChange(change: 450, average: 150), "c2": ReportChange(change: 50, average: 0)])))
        let groups = try XCTUnwrap(ReportMath.changesView(report, ctx, group: nil, todayMonth: "2026-10"))
        XCTAssertEqual(groups.title, "September 2026 against your average")
        XCTAssertEqual(groups.aside, "the 2-month average before it")
        XCTAssertEqual(groups.rows.map(\.label), ["Food"])
        XCTAssertEqual(groups.rows[0].valueText, "+5.00")
        XCTAssertEqual(groups.rows[0].detail, "avg 1.50")
        XCTAssertEqual(groups.rows[0].color, ReportColors.divergingNegative)
        let food = try XCTUnwrap(ReportMath.changesView(report, ctx, group: "Food", todayMonth: "2026-10"))
        XCTAssertEqual(food.rows.map(\.label), ["Groceries", "Takeaway"])
        XCTAssertEqual(food.rows.map(\.valueText), ["+4.50", "+0.50"])
        XCTAssertEqual(ReportMath.changesView(report, ctx, group: "Bills", todayMonth: "2026-10")?.rows.count, 0)
        let partial = try XCTUnwrap(ReportMath.changesView(data([month("2026-09"), month("2026-10")], figures: ReportFigures(changes: ReportChangesFigures(
            month: "2026-10", months: 1, groups: ["Food": ReportChange(change: -60, average: 100)], categories: [:]))), ctx, group: nil, todayMonth: "2026-10"))
        XCTAssertEqual(partial.title, "October 2026 so far against your average")
        XCTAssertEqual(partial.rows.map(\.valueText), ["-0.60"])
        XCTAssertEqual(partial.rows.first?.color, ReportColors.divergingPositive)
        XCTAssertNil(ReportMath.changesView(data([month("2026-10")]), ctx, group: nil, todayMonth: "2026-10"))
    }

    /// A category opened: its rows, colours, average, change and months are the engine's
    /// (`subcategories`, figures.rs), and each row opens that subcategory's transactions.
    func testACategoryOpensOnItsSubcategories() throws {
        let ctx = ReportMath.parseBudget(budget([("c1", "Groceries", "Food"), ("c2", "Takeaway", "Food")]), today: today)
        let subcategories = ReportSubcategories(try JSON.parse(#"""
        {"rows":[{"subcategoryId":"s-fresh","name":"Fresh food","slot":1,"amount":500,"months":[200,300],"average":250,"change":{"change":100,"average":200}},
          {"subcategoryId":"s-old","name":"Baby","archived":true,"slot":0,"amount":200,"months":[200,0],"average":100,"change":{"change":-200,"average":200}},
          {"subcategoryId":"s-many","name":"Snacks","ordinal":2,"slot":null,"amount":100,"months":[0,100],"average":50},
          {"subcategoryId":"s-back","name":"Household","slot":2,"amount":-50,"months":[0,-50],"average":-25},
          {"subcategoryId":null,"slot":null,"amount":50,"months":[0,50],"average":25}],
         "averagePerDay":13,"other":{"keys":["s-many"],"amount":100,"months":[0,100],"average":50}}
        """#))
        let months = [month("2026-09", spending: 400, categories: ["c1": 400]), month("2026-10", spending: 1_400, categories: ["c1": 400, "c2": 1_000])]
        let figures = ReportFigures(groups: ReportAmounts(["Food": 1_800]), averages: ReportAverages(categories: ReportAmounts(["c1": 400, "c2": 500])),
                                    changes: ReportChangesFigures(month: "2026-10", months: 1, groups: [:], categories: [:]),
                                    folds: ReportFolds(groups: ReportPartFold(parts: [part("Food", 0, [400, 1_400])])), subcategories: ["c1": subcategories])
        let report = data(months, figures: figures)
        // The group's list says which of its categories go deeper, and how they do.
        let food = ReportMath.categoryView(report, ctx, group: "Food", today: today)
        XCTAssertEqual(food.deeper, ["c1"])
        XCTAssertEqual(food.rows.map(\.note), [nil, "4 subcategories"])
        XCTAssertTrue(food.help.hasPrefix("Select a category to see its subcategories, or its transactions when it has none."))
        XCTAssertEqual(ReportMath.flatCategoryView(report, ctx, today: today).rows.map(\.note), ["Food", "Food · 4 subcategories"])

        let scope = ReportScope(from: "2026-09", to: "2026-10", accounts: [], someCategories: false, today: today, weekStart: 1)
        guard case .categories(let view)? = ReportMath.reportView("categories", report, ctx, scope, ReportOptions(group: "Food", category: "c1")) else {
            return XCTFail("the category's page")
        }
        XCTAssertEqual(view.category, "c1")
        XCTAssertEqual(view.tiles.map(\.label), ["Spent in Groceries", "Monthly Average", "Top Subcategory", "Subcategories With Spending"])
        XCTAssertEqual(view.tiles.map(\.value), ["8.00", "4.00", "Fresh food", "3"])
        XCTAssertEqual(view.tiles[0].note, "44.4% of all spending")
        // The list ranks them, No subcategory last; the ring keeps their own order, a refund's net left out.
        XCTAssertEqual(view.rows.map(\.label), ["Fresh food", "Baby", "Snacks (2)", "Household", "No subcategory"])
        XCTAssertEqual(view.rows.map(\.note), [nil, "Archived", nil, nil, nil])
        XCTAssertEqual(view.rows.map(\.color), [1, 0, ReportColors.other, 2, ReportColors.plain])
        XCTAssertEqual(view.slices.map(\.label), ["Baby", "Fresh food", "Other", "No subcategory"])
        XCTAssertEqual(view.changes?.rows.map(\.label), ["Baby", "Fresh food"])
        // The months stack them in the ring's order; a pinned one lists its own, each opening that month's lines.
        let chart = try XCTUnwrap(view.months)
        XCTAssertEqual(chart.chart.series.map(\.label), ["Baby", "Fresh food", "Household", "Other", "No subcategory"])
        let october = try XCTUnwrap(chart.picked["2026-10"])
        XCTAssertEqual(october.map(\.title), ["Fresh food", "Snacks (2)", "No subcategory", "Household"])
        XCTAssertNil(october[0].subtitle, "No shares beside a refund")
        XCTAssertEqual(chart.picked["2026-09"]?.map(\.subtitle), ["50.0%", "50.0%"])
        XCTAssertEqual(october[0].drill, ReportDrillTarget(title: "Groceries", dimension: "category", key: "c1", from: "2026-10-01", to: "2026-10-31",
                                                          subcategory: .child("s-fresh")))
        XCTAssertEqual(october[2].drill?.subcategory, .plain)
        // One month has an average a day, and no months to stack.
        let one = ReportMath.subcategoryView(data([months[1]], figures: figures), ctx, category: "c1", group: nil, today: today)
        XCTAssertEqual(one.tiles[1].value, "0.13")
        XCTAssertNil(one.months)
        // The strip is the category's own spending.
        XCTAssertEqual(ReportMath.stripModel(months, ctx, from: "2026-10", to: "2026-10", today: "2026-11", group: "Food", category: "c1").values, [400, 400])
    }

    /// The groups' colours and Other are the engine's (`folds`, figures.rs): the ring and the
    /// columns show the groups with a colour, then Other with what's folded into it.
    func testGroupsPastTheSeventhShareTheOtherColour() {
        let categories = (1...8).map { ("c\($0)", "Cat \($0)", "G\($0)") }
        let ctx = ReportMath.parseBudget(budget(categories), today: today)
        let september = month("2026-09", spending: 1500, categories: ["c8": 1000, "c1": 500], groups: ["G8": 1000, "G1": 500])
        let fold = ReportPartFold(parts: (1...8).map { part("G\($0)", $0 < 8 ? $0 - 1 : nil, [$0 == 1 ? 500 : $0 == 8 ? 1000 : 0]) }
                                  + [part(ReportMath.uncategorized, nil, [0])],
                              other: part("__other", nil, [1000]))
        let one = data([september], figures: ReportFigures(groups: ReportAmounts(["G8": 1000, "G1": 500]), spendingPerDay: 50, groupsWithSpending: 2,
                                                         biggestGroup: "G8", folds: ReportFolds(groups: fold)))
        let view = ReportMath.categoryView(one, ctx, group: nil, today: today)
        XCTAssertEqual(view.rows.map(\.label), ["G8", "G1"])
        XCTAssertEqual(view.rows.map(\.color), [ReportColors.other, 0])
        XCTAssertEqual(view.slices.map(\.label), ["G1", "Other"])
        XCTAssertEqual(view.slices.map(\.value), [500, 1000])
        XCTAssertEqual(view.tiles[2].value, "G8")
        XCTAssertEqual(view.tiles[2].note, "10.00 · 66.7%")
        // One month's average is a day's: September's 15.00 over its 30 days. Its total says nothing of how many months.
        XCTAssertNil(view.tiles[0].note)
        XCTAssertEqual(view.tiles[1].label, "Daily Average")
        XCTAssertEqual(view.tiles[1].value, "0.50")
        let trends = ReportMath.overTimeView(one, ctx, byGroup: true)
        XCTAssertEqual(trends.chart.series.map(\.label), ["G1", "Other"])
    }

    func testAPinnedMonthOnOverTimeListsItsCategoriesEachOpeningThatMonth() {
        // As the desktop's Over time: the pinned month's categories, largest first, each opening its transactions that month alone.
        let ctx = ReportMath.parseBudget(budget([("c1", "Groceries", "Food"), ("c2", "Takeaway", "Food"), ("c3", "Rent", "Bills")]), today: today)
        let trends = ReportMath.overTimeView(data([month("2026-09", spending: 1500, categories: ["c1": 500, "c3": 1000]),
                                                   month("2026-10", spending: 300, categories: ["c2": 400, "c1": -100, "c3": 0])]), ctx, byGroup: true)
        let september = trends.monthCategories["2026-09"] ?? []
        XCTAssertEqual(september.map(\.title), ["Rent", "Groceries"])
        XCTAssertEqual(september.map(\.value), ["10.00", "5.00"])
        XCTAssertEqual(september.first?.subtitle, "Bills · 66.7%")
        XCTAssertEqual(september.first?.drill, ReportDrillTarget(title: "Rent", dimension: "category", key: "c3", from: "2026-09-01", to: "2026-09-30"))
        // A refund makes the month's figures signed: no shares, and no zero rows.
        let october = trends.monthCategories["2026-10"] ?? []
        XCTAssertEqual(october.map(\.key), ["c2", "c1"])
        XCTAssertEqual(october.last?.subtitle, "Food")
        XCTAssertEqual(october.last?.tone, .positive)
    }

    /// The highest and lowest months are the engine's (the lowest a finished one), and a series'
    /// average is its groups' averages from the engine, Other's added up.
    func testOverTimeShowsTheEnginesHighestAndLowestMonthsAndAverages() throws {
        let ctx = ReportMath.parseBudget(budget([("c1", "Groceries", "Food"), ("c2", "Rent", "Bills")], groupOrder: ["Bills", "Food"]), today: today)
        let months = [month("2026-08", spending: 900, groups: ["Bills": 900]), month("2026-09", spending: 400, groups: ["Food": 400]),
                      month("2026-10", spending: 100, groups: [ReportMath.uncategorized: 100])]
        let fold = ReportPartFold(parts: [part("Bills", 0, [900, 0, 0], average: 300), part("Food", 1, [0, 400, 0], average: 133),
                                      part(ReportMath.uncategorized, 2, [0, 0, 100], average: 33)])
        let figures = ReportFigures(averages: ReportAverages(groups: ReportAmounts(["Bills": 300, "Food": 133, ReportMath.uncategorized: 33])),
                                    highestMonth: "2026-08", lowestMonth: "2026-09", spendingPerMonth: 467, folds: ReportFolds(groups: fold))
        let trends = ReportMath.overTimeView(data(months, figures: figures), ctx, byGroup: true)
        XCTAssertEqual(trends.tiles[0].value, "4.67")
        XCTAssertNil(trends.tiles[0].note, "Over the period's own months, there's nothing to add")
        // A budget younger than the period: its averages are over the months it was in use.
        var young = figures
        young.averageMonths = 2
        XCTAssertEqual(ReportMath.overTimeView(data(months, figures: young), ctx, byGroup: true).tiles[0].note, "over 2 months")
        young.averageMonths = 3
        XCTAssertNil(ReportMath.overTimeView(data(months, figures: young), ctx, byGroup: true).tiles[0].note)
        XCTAssertEqual(trends.tiles[1].value, "9.00")
        XCTAssertEqual(trends.tiles[1].note, ReportMath.monthName("2026-08"))
        XCTAssertEqual(trends.tiles[2].value, "4.00")
        XCTAssertEqual(trends.tiles[2].note, ReportMath.monthName("2026-09"))
        // Spending without a category is its own series, named as the reports name it.
        XCTAssertEqual(trends.chart.series.map(\.label), ["Bills", "Food", ReportMath.needsCategory])
        // What each month was made of is its row's bar, in the chart's colours, as long as the month beside the longest.
        XCTAssertTrue(trends.rows.allSatisfy { $0.subtitle == nil })
        let average = try XCTUnwrap(trends.splits["__average"])
        XCTAssertEqual(average.spoken, "Bills 3.00 · Food 1.33 · Needs a category 0.33")
        XCTAssertEqual(average.figures.map(\.value), ["3.00", "1.33", "0.33"])
        let september = try XCTUnwrap(trends.splits["2026-09"])
        XCTAssertEqual(september.parts, [ReportSpendingSplit.Part(color: 1, value: 400)])
        XCTAssertEqual(september.fraction, 400.0 / 900, accuracy: 0.0001)
        // Without the engine's months, nothing to say.
        let none = ReportMath.overTimeView(data(months), ctx, byGroup: false)
        XCTAssertEqual(none.tiles[1].value, "—")
        XCTAssertEqual(none.tiles[2].value, "—")
    }

    /// A group someone named "Needs a category" is a series of its own beside spending without a
    /// category: the same words, never one total (spec 2.12).
    func testOverTimeKeepsAGroupNamedNeedsACategoryApartFromTheBucket() {
        let ctx = ReportMath.parseBudget(budget([("c1", "Odds and ends", ReportMath.needsCategory)]), today: today)
        let months = [month("2026-09", spending: 300, groups: [ReportMath.needsCategory: 200, ReportMath.uncategorized: 100])]
        let fold = ReportPartFold(parts: [part(ReportMath.needsCategory, 0, [200], average: 200), part(ReportMath.uncategorized, 1, [100], average: 100)])
        let figures = ReportFigures(averages: ReportAverages(groups: ReportAmounts([ReportMath.needsCategory: 200, ReportMath.uncategorized: 100])),
                                    folds: ReportFolds(groups: fold))
        let trends = ReportMath.overTimeView(data(months, figures: figures), ctx, byGroup: true)
        XCTAssertEqual(trends.chart.series.map(\.key), [ReportMath.needsCategory, ReportMath.uncategorized])
        XCTAssertEqual(trends.chart.series.map(\.values), [[200], [100]])
        XCTAssertEqual(trends.splits["__average"]?.spoken, "Needs a category 2.00 · Needs a category 1.00")
    }

    func testCalendarCountsDaysUpToTodayAndAveragesWeekdays() {
        let days = ReportMath.calendarDays(ReportCalendarFigures(from: "2026-10-01", to: "2026-10-05"))
        XCTAssertEqual(days, ["2026-10-01", "2026-10-02", "2026-10-03", "2026-10-04", "2026-10-05"])
        // The engine's weekday averages come Sunday first; the week is read from its own first day.
        let weekdays: [Int64] = [0, 301, 0, 0, 1000, 0, 500]
        XCTAssertEqual(ReportMath.weekdayAverages(weekdays, weekStart: 1), [301, 0, 0, 1000, 0, 500, 0])
        XCTAssertEqual(ReportMath.weekdayAverages(weekdays, weekStart: 0), weekdays)
        let ctx = ReportMath.parseBudget(budget(), today: today)
        let scope = ReportScope(from: "2026-10", to: "2026-10", accounts: [], someCategories: false, today: "2026-10-05", weekStart: 1)
        let calendar = ReportCalendarFigures(days: 5, average: 360, noSpendDays: 2, biggestDay: ("2026-10-01", 1000), weekdays: weekdays,
                                             biggestDays: [("2026-10-01", 1000), ("2026-10-03", 500), ("2026-10-05", 301)], from: "2026-10-01", to: "2026-10-05")
        let view = ReportMath.calendarView(data([month("2026-10")], days: ["2026-10-01": 1000, "2026-10-03": 500, "2026-10-05": 301],
                                                figures: ReportFigures(calendar: calendar)), ctx, scope)
        XCTAssertEqual(view.tiles.map(\.value), ["3.60", "2", "10.00", "Thursday"])
        XCTAssertEqual(view.tiles[1].note, "of 5 days · 40.0%")
        XCTAssertEqual(view.tiles[2].note, "2026-10-01")
        XCTAssertEqual(view.tiles[3].note, "10.00 on average")
        let heat = try! XCTUnwrap(view.heat)
        XCTAssertEqual(heat.lead, 3)
        XCTAssertEqual(heat.weeks, 2)
        XCTAssertEqual(heat.levels, [4, 0, 2, 0, 1])
        XCTAssertEqual(heat.weekdayLabels, ["Tue", "Thu", "Sat"])
        XCTAssertEqual(view.biggest.map(\.key), ["2026-10-01", "2026-10-03", "2026-10-05"])
        XCTAssertEqual(view.biggest.map(\.value), ["10.00", "5.00", "3.01"])
        XCTAssertEqual(view.biggest[0].drill, ReportDrillTarget(title: "Thursday 2026-10-01", dimension: "day", key: "2026-10-01", from: "2026-10-01", to: "2026-10-01"))
    }

    /// The engine's balance sheet, as the app names it: the balance decides the side, as it does
    /// for net worth, and an account left out of net worth is listed apart.
    func testBalanceSheetSidesFollowTheBalance() throws {
        let json = budget([("f", "Food", "Everyday")], accounts: [
            account("a1", "Checking", "cash", type: "checking"), account("a2", "Savings", "cash", type: "savings"), account("a3", "Visa", "credit"),
            account("a4", "Amex", "credit"), account("a5", "Invest", "tracking", type: "investment", netWorth: false),
            account("a6", "Old", "tracking", archived: true), account("a7", "Spare", "tracking"),
        ], transactions: [
            // Where each stood before October, then October's money in and spending.
            transaction("t1", "2026-09-01", "a1", "Pay", split(4000, unassigned: true)),
            transaction("t2", "2026-09-01", "a2", "Pay", split(100, unassigned: true)),
            transaction("t3", "2026-09-01", "a3", "Shop", split(-1000, unassigned: true)),
            transaction("t4", "2026-09-01", "a5", "Fund", split(9000)),
            transaction("t5", "2026-10-02", "a1", "Pay", split(2700, unassigned: true)),
            transaction("t6", "2026-10-03", "a1", "Shop", split(-1700, "f")),
            transaction("t7", "2026-10-04", "a2", "Shop", split(-300, "f")),
            transaction("t8", "2026-10-05", "a3", "Fee", split(-500, unassigned: true)),
            transaction("t9", "2026-10-06", "a4", "Pay", split(300, unassigned: true)),
            transaction("t10", "2026-10-07", "a5", "Fund", split(1000)),
        ])
        let ctx = ReportMath.parseBudget(json, today: today)
        func sheet(_ accounts: [String]) throws -> ReportSheet {
            ReportMath.parseSheet(try NativeCore.engine("balanceSheet", budget: engineBudget(json), params: [
                "from": "2026-10", "to": "2026-10", "accountIds": JSON(accounts), "categoryIds": [], "today": .string(today)]))
        }
        let read = try sheet([])
        XCTAssertEqual(read.assets.map(\.accountId), ["a1", "a4", "a7"])
        XCTAssertEqual(read.assets.map(\.section), ["cash", "inCredit", "otherAssets"])
        XCTAssertEqual(read.debts.map(\.key), ["a2", "a3"])
        XCTAssertEqual(read.debts[0], ReportSheetLine(key: "a2", accountId: "a2", section: "overdrawn", part: "whole", start: -100, end: 200))
        XCTAssertEqual(read.apart.map(\.accountId), ["a5"])
        let view = ReportMath.balanceSheetView(read, ctx, current: "2026-10")
        // Net worth leads, over what is owned and what is owed; the debt to assets ratio is the debts' note.
        XCTAssertEqual(view.tiles.map(\.label), ["Net Worth", "Total Assets", "Total Debts"])
        XCTAssertEqual(view.tiles.map(\.value), ["36.00", "53.00", "17.00"])
        XCTAssertEqual(view.tiles[0].note, "+5.00 in this period")
        XCTAssertEqual(view.tiles[2].note, "32.1% of assets")
        // The cash on hand is a card of its own: with no broker and no other cash, a row for neither.
        let cash = try XCTUnwrap(view.cash)
        XCTAssertEqual(cash.title, "Cash")
        XCTAssertEqual(cash.figure, "50.00")
        XCTAssertEqual(cash.rows.map(\.title), ["Budget Cash"])
        XCTAssertEqual(cash.rows.map(\.value), ["50.00"])
        XCTAssertEqual(cash.footnote, "Budget cash covers 2.5 months of budget spending.")
        XCTAssertNil(view.investmentChange)
        XCTAssertEqual(view.own.map(\.label), ["Cash and bank", "Accounts in credit"])
        XCTAssertEqual(view.own.map(\.detail), ["94.3%", "5.7%"])
        XCTAssertEqual(view.owe.map(\.label), ["Credit cards", "Overdrawn accounts"])
        let card = view.statement.first { $0.title == "Credit cards" }
        XCTAssertEqual(card?.barColor, 1)
        XCTAssertEqual(card?.barOrigin, 0)
        XCTAssertEqual(view.statement.first { $0.key == "a2" }?.subtitle, "From -1.00 · Change 3.00 · 11.8%")
        let withoutCash = ReportMath.balanceSheetView(try sheet(["a3"]), ctx, current: "2026-10")
        XCTAssertNil(withoutCash.cash?.footnote)
        XCTAssertEqual(withoutCash.tiles[2].note, nil)
        XCTAssertTrue(view.statement.contains { $0.title == "Invest · other investments" })
        XCTAssertTrue(view.help.hasSuffix("whatever their type."))
        // By account: each account that owns something, its section under it, then what is owed as the statement has it.
        XCTAssertEqual(view.byAccount.prefix { $0.style != .total }.filter { $0.style == .group }.map(\.title), ["Checking", "Amex", "Spare"])
        XCTAssertEqual(Array(view.byAccount.drop { $0.style != .total }), Array(view.statement.drop { $0.style != .total }))
        XCTAssertEqual(view.byAccount.first { $0.key == "a1" }?.title, "Cash and bank")
    }

    /// How long the budget's cash lasts, as the engine counts it: a decimal under ten months, whole
    /// months to ten years, then no more; nothing where the engine has nothing to say.
    func testBudgetCashCoverageIsWordedByHowLongItLasts() throws {
        func covers(_ tenths: Int64, _ months: Int64, years: Bool = false) -> String? {
            ReportMath.coverageText(ReportSheetCoverage(tenths: tenths, months: months, moreThanTenYears: years))
        }
        XCTAssertNil(ReportMath.coverageText(nil))
        XCTAssertEqual(covers(4, 0), "Budget cash covers 0.4 months of budget spending.")
        XCTAssertEqual(covers(10, 1), "Budget cash covers 1 month of budget spending.")
        XCTAssertEqual(covers(20, 2), "Budget cash covers 2 months of budget spending.")
        XCTAssertEqual(covers(25, 3), "Budget cash covers 2.5 months of budget spending.")
        XCTAssertEqual(covers(100, 10), "Budget cash covers 10 months of budget spending.")
        XCTAssertEqual(covers(244, 24), "Budget cash covers 24 months of budget spending.")
        XCTAssertEqual(covers(1_200, 120), "Budget cash covers 120 months of budget spending.")
        XCTAssertEqual(covers(1_210, 121, years: true), "Budget cash covers more than 10 years of budget spending.")
        // Engine and app agree on the wording's thresholds: 9.96 months rounds to ten whole ones.
        let sheet = try NativeCore.engine("balanceSheet", budget: engineBudget(budget([("f", "Food", "Everyday")], accounts: [account("c", "Cash", "cash")], transactions: [
            transaction("in", "2026-09-01", "c", "Pay", split(996, unassigned: true)),
            transaction("out", "2026-10-02", "c", "Shop", split(-100, "f")),
            transaction("back", "2026-10-03", "c", "Pay", split(100, unassigned: true)),
        ])), params: ["from": "2026-10", "to": "2026-10", "accountIds": [], "categoryIds": [], "today": "2026-10-21"])
        XCTAssertEqual(ReportMath.coverageText(ReportMath.parseSheet(sheet).covered), "Budget cash covers 10 months of budget spending.")
    }

    /// An odd tile out stands across the page instead of beside a gap: the first when it leads.
    func testAnOddTileStandsAcrossThePage() {
        XCTAssertEqual(ReportTilesView.rows([1, 2, 3], columns: 2, lead: true), [[1], [2, 3]])
        XCTAssertEqual(ReportTilesView.rows([1, 2, 3, 4, 5], columns: 2, lead: false), [[1, 2], [3, 4], [5]])
        XCTAssertEqual(ReportTilesView.rows([1, 2, 3, 4], columns: 2, lead: true), [[1, 2], [3, 4]])
        XCTAssertEqual(ReportTilesView.rows([1, 2, 3], columns: 1, lead: true), [[1], [2], [3]])
        XCTAssertEqual(ReportTilesView.rows([1, 2, 3, 4, 5], columns: 3, lead: false), [[1, 2, 3], [4, 5]], "two left over share a row")
    }

    func testTheForecastListsTheBillsAndIncomeItPlansAndAddsWhatItAssumesToTheLine() {
        let forecast = ReportMath.parseForecast(try! JSON.parse("""
            {"balances":{"b1":100000},"recentSpending":30000,"events":[
            {"date":"2026-10-22","amount":-3000,"payee":"Gym","accountId":"b1","categoryId":"c1","scheduleId":"s1","spending":3000},
            {"date":"2026-10-25","amount":-60000,"payee":"Broker","accountId":"b1","categoryId":"c9","scheduleId":"s9","invested":true,"spending":0}],
            "ahead":{"everyday":36500,"suggested":36500,"everydaySource":"both","everydayTyped":false,"historyMonths":2,"historySpending":40000,"covered":0,
              "income":400000,"incomeMonthly":400000,"incomeSource":"expected","payday":22,"paydayTyped":true,"wholeBudget":true,
              "planned":[{"date":"2026-10-22","amount":400000},{"date":"2026-10-24","amount":-20000,"categoryId":"c1"}],
              "change":[0,398800,397600,376400,375200]},
             "opening":100000,"knownIn":0,"knownOut":63000,"known":[100000,97000,97000,97000,37000],
             "line":[100000,495800,494600,473400,412200],"lowest":{"date":"2026-10-21","balance":100000},"end":412200,
             "monthEnds":[{"date":"2026-10-25","balance":412200}],
             "comingUp":[{"date":"2026-10-22","amount":400000,"planned":0,"balance":500000},{"date":"2026-10-22","amount":-3000,"event":0,"balance":497000},
                         {"date":"2026-10-24","amount":-20000,"planned":1,"balance":477000},{"date":"2026-10-25","amount":-60000,"event":1,"balance":417000}]}
            """))
        XCTAssertEqual(forecast.events.map(\.invested), [false, true])
        XCTAssertEqual(forecast.ahead.payday, 22)
        // Coming up names its event or planned bill by its place in those lists.
        XCTAssertEqual(forecast.comingUp.map { $0.event?.payee ?? $0.planned?.categoryId ?? "income" }, ["income", "Gym", "c1", "Broker"])
        XCTAssertEqual(forecast.lowest, ReportForecastPoint(date: "2026-10-21", balance: 100_000))
        XCTAssertEqual(forecast.monthEnds, [ReportForecastPoint(date: "2026-10-25", balance: 412_200)])
        let view = ReportMath.forecastView(forecast, ReportMath.parseBudget(budget([("c1", "Rent", "Bills")]), today: today), accounts: [], months: 3, start: today)
        XCTAssertEqual(view.rows.prefix(4).map(\.title), ["Income · expected", "Gym", "Rent · target", "Broker"])
        XCTAssertEqual(view.rows.map(\.balance), ["5,000.00", "4,970.00", "4,770.00", "4,170.00"])
        XCTAssertEqual(view.chart.series.map(\.values), [[100_000, 495_800, 494_600, 473_400, 412_200], [100_000, 97000, 97000, 97000, 37000]])
        XCTAssertEqual(view.chart.keys, ["2026-10-21", "2026-10-22", "2026-10-23", "2026-10-24", "2026-10-25"])
        XCTAssertEqual(view.tiles.map(\.value), ["1,000.00", "1,000.00", "4,122.00", "0.00", "630.00"])
        XCTAssertEqual(view.tiles[1].note, "today")
        XCTAssertEqual(view.tiles[2].note, "+3,122.00 from today")
        XCTAssertTrue(view.rows[2].detail.hasSuffix("From your target"))
        XCTAssertEqual(view.everydayText, "365.00")
        XCTAssertEqual(view.help, "From your monthly targets and your last 2 months of spending (400.00 a month). Each month you record counts for more, until three.")
        XCTAssertEqual(view.incomeText, "4,000.00")
        XCTAssertEqual(view.incomeHelp, "Your expected income, less what's already scheduled. It arrives on the 22nd.")
        // The income sheet starts from the budget's expected income, the one it would change.
        XCTAssertEqual(view.expected, 400_000)
        XCTAssertEqual(view.footnote, "Balances here count known transactions, and bills and income from your plan; not everyday spending.")
        XCTAssertTrue(view.wholeBudget)
    }

    /// What the balances leave out is said: a loan with no projection, and money for a closed account.
    func testTheForecastSaysWhatItLeavesOut() {
        let asked = """
            {"balances":{},"events":[],"ahead":{},"known":[0],"line":[0],"lowest":{"date":"2026-10-21","balance":0},"incomplete":true,
             "closedPayouts":[{"accountId":"cd","name":"One-year certificate","destination":"Old checking"}]}
            """
        let forecast = ReportMath.parseForecast(try! JSON.parse(asked))
        XCTAssertEqual(forecast.closedPayouts, [ReportClosedPayout(accountId: "cd", name: "One-year certificate", destination: "Old checking")])
        XCTAssertEqual(ReportMath.forecastMissing(forecast), ["A planned loan couldn't be projected, so its payments are missing here.",
                                                              "One-year certificate pays into Old checking, which is closed, so its money is missing here."])
        // An engine that says nothing of it, or has nothing to say.
        XCTAssertEqual(ReportMath.forecastMissing(ReportMath.parseForecast(["balances": [:], "events": []])), [])
    }

    /// Search opens a view of Savings & Deposits only for a budget that has it.
    func testSavingsViewsAreForBudgetsThatHaveThem() {
        let plain: JSON = ["accounts": [["id": "a", "accountType": "checking"]]]
        let saving: JSON = ["accounts": [["id": "s", "accountType": "savings"]]]
        let certificates: JSON = ["accounts": [["id": "t", "accountType": "termDeposit", "onBudget": true]]]
        XCTAssertEqual([plain, saving, certificates].map { ReportTopic.has(ReportTopic.savings, $0) }, [false, SavingsReportModel.has(saving), true])
        XCTAssertEqual([plain, saving, certificates].map { ReportTopic.has(ReportTopic.liquidity, $0) }, [false, false, true])
        XCTAssertTrue(ReportTopic.has("networth", plain))
        XCTAssertEqual(SearchRoutes.handler("report.savings.liquidity")?.target, .report(ReportTopic.liquidity))
        XCTAssertEqual(SearchRoutes.handler("report.savings.balances")?.target, .report(ReportTopic.savings))
    }

    /// The overview's cards go two across on a wide page, never at the accessibility text sizes.
    func testTheOverviewsCardsPairOnAWidePage() {
        XCTAssertFalse(ReportOverviewCards.pairs(402, accessibility: false), "A phone")
        XCTAssertFalse(ReportOverviewCards.pairs(390, accessibility: false), "A side of an open Duo")
        XCTAssertFalse(ReportOverviewCards.pairs(525, accessibility: false), "Beside the list on an upright iPad")
        XCTAssertTrue(ReportOverviewCards.pairs(840, accessibility: false))
        XCTAssertFalse(ReportOverviewCards.pairs(840, accessibility: true))
    }

    func testScheduledSpendingWithNoCategoryNeedsOneAndMoneyInAndOutOfUnassignedIsItsOwn() {
        // The gym has no category: it needs one. The salary and a payment taken from Unassigned are Unassigned's.
        let forecast = ReportMath.parseForecast(try! JSON.parse("""
            {"balances":{"b1":100000},"recentSpending":30000,"events":[
            {"date":"2026-10-22","amount":-6000,"payee":"Gym","accountId":"b1","scheduleId":"s1","spending":6000,"needsCategory":true},
            {"date":"2026-10-23","amount":90000,"payee":"Employer","accountId":"b1","scheduleId":"s2","spending":0},
            {"date":"2026-10-24","amount":-2000,"payee":"Fix","accountId":"b1","scheduleId":"s3","spending":0}],
             "comingUp":[{"date":"2026-10-22","amount":-6000,"event":0,"balance":94000},{"date":"2026-10-23","amount":90000,"event":1,"balance":184000},
                         {"date":"2026-10-24","amount":-2000,"event":2,"balance":182000}]}
            """))
        let rows = ReportMath.forecastView(forecast, ReportMath.parseBudget(budget(), today: today), accounts: [], months: 3, start: today).rows
        XCTAssertEqual(rows.map { $0.detail.hasSuffix("Needs a category") }, [true, false, false])
        XCTAssertEqual(rows.map { $0.detail.hasSuffix("Unassigned") }, [false, true, true])
    }

    /// A certificate's payment that hasn't arrived isn't a transaction yet: it's expected, not entered.
    func testMoneyACertificateOwesIsExpectedNotEntered() {
        let forecast = ReportMath.parseForecast(try! JSON.parse("""
            {"balances":{"b1":100000},"events":[
            {"date":"2026-10-22","amount":4500,"payee":"One-year certificate","accountId":"b1","spending":0,"expected":true},
            {"date":"2026-10-23","amount":-2000,"payee":"Plumber","accountId":"b1","categoryId":"c1","spending":2000},
            {"date":"2026-10-24","amount":-3000,"payee":"Gym","accountId":"b1","categoryId":"c1","scheduleId":"s1","spending":3000}],
             "comingUp":[{"date":"2026-10-22","amount":4500,"event":0,"balance":104500},{"date":"2026-10-23","amount":-2000,"event":1,"balance":102500},
                         {"date":"2026-10-24","amount":-3000,"event":2,"balance":99500}]}
            """))
        let rows = ReportMath.forecastView(forecast, ReportMath.parseBudget(budget(), today: today), accounts: [], months: 3, start: today).rows
        XCTAssertEqual(rows.map(\.title), ["One-year certificate · expected", "Plumber · entered", "Gym"])
    }

    func testForecastTilesSayWhatTheAccountsHoldAndWhereEverydaySpendingComesFrom() {
        var forecast = ReportForecastData(balances: ReportAmounts(["b1": 100_000, "b2": 50000, "b3": 20000]), events: [
            ReportForecastEvent(date: "2026-10-22", amount: -3000, payee: "Rent", accountId: "b1", peerId: nil, categoryId: "c1", scheduleId: "s1", spending: 3000),
            ReportForecastEvent(date: "2026-10-23", amount: -1000, payee: "Shop", accountId: "b3", peerId: nil, categoryId: "c2", scheduleId: nil, spending: 1000),
            ReportForecastEvent(date: "2026-10-25", amount: -5000, payee: "Move", accountId: "b1", peerId: "b2", categoryId: nil, scheduleId: "s2"),
            ReportForecastEvent(date: "2026-10-25", amount: 5000, payee: "Move", accountId: "b2", peerId: "b1", categoryId: nil, scheduleId: "s2"),
            ReportForecastEvent(date: "2026-11-01", amount: 200_000, payee: "Salary", accountId: "b1", peerId: nil, categoryId: nil, scheduleId: "s3"),
        ], recentSpending: 30000, ahead: ReportForecastAhead(everyday: 29000, suggested: 29000, everydaySource: "history", historyMonths: 3))
        // The engine's figures for b1 and b2: the move between them changes nothing.
        forecast.opening = 150_000
        forecast.accountCount = 2
        XCTAssertEqual(ReportMath.addMonths(day: today, 3), "2027-01-21")
        let ctx = ReportMath.parseBudget(budget(), today: today)
        let view = ReportMath.forecastView(forecast, ctx, accounts: ["b1", "b2"], months: 3, start: today)
        XCTAssertEqual(view.tiles[0].value, "1,500.00")
        XCTAssertEqual(view.tiles[0].note, "in 2 budget accounts")
        XCTAssertEqual(view.everydayText, "290.00")
        XCTAssertNil(view.suggestion)
        XCTAssertEqual(view.footnote, "Balances here count known transactions only.")
        XCTAssertNil(view.expected, "it goes by what came in: nothing typed to change")
        var typed = forecast
        typed.ahead.everyday = 100
        typed.ahead.everydayTyped = true
        let edited = ReportMath.forecastView(typed, ctx, accounts: ["b1", "b2"], months: 3, start: today)
        XCTAssertEqual(edited.suggestion, "Use the suggested 290.00")
        XCTAssertEqual(edited.help, "Typed by you, and kept with the budget.")
    }

    func testIncomeAgainstExpenseMatchesTheDesktopTiles() {
        let ctx = ReportMath.parseBudget(budget([("c1", "Groceries", "Food")]), today: today)
        var september = month("2026-09", income: 100_000, spending: 80000, categories: ["c1": 80000], sources: ["Employer": 100_000], groups: ["Food": 80000])
        september.surplusRate = 20_000
        september.runningNetIncome = 20000
        var october = month("2026-10", spending: 30000, categories: ["c1": 30000], groups: ["Food": 30000])
        october.runningNetIncome = -10000
        var figures = ReportFigures(
            groups: ReportAmounts(["Food": 110_000]), netIncome: -10000, surplusRate: -10_000, surplusMonths: 1, bestMonth: "2026-09",
            averageMonths: 2, spendingPerMonth: 55000, incomePerMonth: 50000, surplusPerMonth: -5000,
            folds: ReportFolds(groups: ReportPartFold(parts: [part("Food", 0, [80000, 30000]), part(ReportMath.uncategorized, 1, [0, 0])])))
        let view = ReportMath.incomeExpenseView(data([september, october], figures: figures), ctx, someCategories: false)
        figures.averageMonths = 1
        XCTAssertEqual(ReportMath.incomeExpenseView(data([september, october], figures: figures), ctx, someCategories: false).tiles[0].note,
                       "500.00 a month · over 1 month", "Only the one month was in use")
        XCTAssertEqual(view.tiles.map(\.value), ["1,000.00", "1,100.00", "-100.00", "-10.0%", "1 of 2"])
        XCTAssertEqual(view.tiles[0].note, "500.00 a month")
        XCTAssertEqual(view.tiles[1].note, "550.00 a month")
        XCTAssertEqual(view.tiles[2].note, "-50.00 a month")
        XCTAssertEqual(view.tiles[2].tone, .negative)
        XCTAssertEqual(view.tiles[4].note, "best: September 2026")
        XCTAssertEqual(view.rate.series.first?.values, [20.0, nil])
        XCTAssertEqual(view.cumulative.series.first?.values, [20000.0, -10000.0])
        XCTAssertEqual(view.months[0].subtitle, "Income 1,000.00 · Spending 800.00 · Rate 20%")
        XCTAssertEqual(view.months[1].subtitle, "Income 0.00 · Spending 300.00 · Rate —")
        XCTAssertEqual(view.months[1].tone, .negative)
        XCTAssertEqual(view.table.map(\.title),
                       ["Income", "Employer", "Total Income", "Spending", "Food", "Total Spending", "Budget Surplus", "Surplus Rate"])
        XCTAssertEqual(view.children["Food"]?.map(\.title), ["Groceries"])
    }

    func testAxisLabelsAreShort() {
        XCTAssertEqual(ReportMath.compactMoney(0, decimal: "."), "0")
        XCTAssertEqual(ReportMath.compactMoney(95000, decimal: "."), "950")
        XCTAssertEqual(ReportMath.compactMoney(99999, decimal: "."), "1000")
        XCTAssertEqual(ReportMath.compactMoney(100_000, decimal: "."), "1K")
        XCTAssertEqual(ReportMath.compactMoney(150_000, decimal: "."), "1.5K")
        XCTAssertEqual(ReportMath.compactMoney(1_200_000, decimal: "."), "12K")
        XCTAssertEqual(ReportMath.compactMoney(120_000_000, decimal: "."), "1.2M")
        XCTAssertEqual(ReportMath.compactMoney(1_500_000_000, decimal: "."), "15M")
        XCTAssertEqual(ReportMath.compactMoney(-150_000, decimal: "."), "-1.5K")
        XCTAssertEqual(ReportMath.compactMoney(150_000, decimal: ","), "1,5K")
        XCTAssertEqual(ReportMath.monthXTick("2026-10"), ReportXTick(short: "Oct", long: "Oct 2026", year: 2026))
        XCTAssertEqual(ReportMath.monthAbbrev("2026-09-01"), "Sep")
        XCTAssertEqual(ReportMath.share(1, 3), "33.3%")
        XCTAssertEqual(ReportMath.share(5, 0), "—")
        XCTAssertEqual(ReportMath.share(-1, 4), "-25.0%")
        XCTAssertEqual(ReportMath.jsNumber(12.3), "12.3")
        XCTAssertEqual(ReportMath.jsNumber(20.0), "20")
    }

    func testFixedRoundsHalvesAwayFromZeroOnTheExactValue() {
        XCTAssertEqual(ReportMath.fixed(2.5, 0), "3")
        XCTAssertEqual(ReportMath.fixed(-2.5, 0), "-3")
        XCTAssertEqual(ReportMath.fixed(2.675, 2), "2.67")
        XCTAssertEqual(ReportMath.fixed(9.96, 1), "10.0")
        XCTAssertEqual(ReportMath.fixed(-0.04, 1), "-0.0")
        XCTAssertEqual(ReportMath.fixed(66.666_666, 1), "66.7")
    }

    func testTicksAreRoundAndIncludeZero() {
        XCTAssertEqual(ReportMath.niceTicks(0, 1234), [0, 250, 500, 750, 1000, 1250])
        XCTAssertEqual(ReportMath.niceTicks(-300, 900), [-500, -250, 0, 250, 500, 750, 1000])
        XCTAssertEqual(ReportMath.niceTicks(0, 0), [0, 1])
        XCTAssertEqual(ReportMath.niceTicks(0, 1), [0, 0.2, 0.4, 0.6, 0.8, 1.0])
    }

    func testHeatLevelsAreQuintiles() {
        let scale = ReportMath.heatLevels([0, 10, 20, 30, 40, 50])
        XCTAssertEqual([0, 10, 20, 25, 50, 60].map(scale.level), [0, 1, 1, 2, 4, 5])
        XCTAssertEqual(ReportMath.heatLevels([0, -5]).level(100), 0)
    }

    func testSquarifiedTilesFillTheBox() {
        let values: [Double] = [6, 6, 4, 3, 2, 2, 1]
        let tiles = ReportMath.squarify(values, value: { $0 }, width: 6, height: 4)
        XCTAssertEqual(tiles.count, values.count)
        for tile in tiles {
            XCTAssertEqual(tile.item, tile.w * tile.h, accuracy: 1e-9)
            XCTAssertTrue(tile.x >= -1e-9 && tile.y >= -1e-9 && tile.x + tile.w <= 6 + 1e-9 && tile.y + tile.h <= 4 + 1e-9)
        }
        XCTAssertEqual(tiles.reduce(0) { $0 + $1.w * $1.h }, 24, accuracy: 1e-9)
        XCTAssertTrue(ReportMath.squarify(values, value: { $0 }, width: 0, height: 4).isEmpty)
    }

    func testFiltersReadAsAllNoneOneOrACount() {
        let groups = [ReportFilterGroup(name: "Budget", items: [ReportFilterItem(id: "a", label: "Checking"), ReportFilterItem(id: "b", label: "Savings")]),
                      ReportFilterGroup(name: "Tracking", items: [ReportFilterItem(id: "c", label: "House")])]
        let several: (Int) -> String = { String(localized: "\($0) accounts", locale: .app) }
        XCTAssertEqual(ReportMath.filterSummary(groups, [], allLabel: "All accounts", several: several), "All accounts")
        XCTAssertEqual(ReportMath.filterSummary(groups, ["a"], allLabel: "All accounts", several: several), "Checking")
        XCTAssertEqual(ReportMath.filterSummary(groups, ["a", "c"], allLabel: "All accounts", several: several), "2 accounts")
        XCTAssertEqual(ReportMath.filterSummary(groups, [""], allLabel: "All accounts", several: several), "None")
        XCTAssertEqual(ReportMath.filterToggle(groups, [], ["a"], on: false), ["b", "c"])
        XCTAssertEqual(ReportMath.filterToggle(groups, ["b", "c"], ["a"], on: true), [])
        XCTAssertEqual(ReportMath.filterToggle(groups, ["a"], ["a"], on: false), [""])
        XCTAssertEqual(ReportMath.filterToggle(groups, [], ["a", "b"], on: false), ["c"])
        XCTAssertTrue(ReportMath.filterIsOn([], "x"))
        XCTAssertFalse(ReportMath.filterIsOn([""], "a"))
    }

    /// The engine keys the balance sheet's sections; the app names them, a kind of holding as the Holdings page does.
    func testBalanceSheetSectionsAreNamedFromTheEnginesKeys() {
        let assets = ["cash", "brokerCash", "accruedIncome", "Stocks", "Funds", "Bonds", "Options", "Futures", "Currencies", "Crypto", "Commodities", "CFDs", "Other investments",
                      "property", "vehicles", "receivables", "otherAssets", "inCredit"]
        XCTAssertEqual(assets.map(ReportMath.sectionName),
                       ["Cash and bank", "Cash at brokers", "Accrued income", "Stocks", "Funds", "Bonds", "Options", "Futures", "Currencies", "Crypto", "Commodities", "CFDs", "Other investments",
                        "Property", "Vehicles", "Receivables", "Other assets", "Accounts in credit"])
        XCTAssertEqual(["creditCards", "linesOfCredit", "mortgages", "loans", "otherDebts", "overdrawn"].map(ReportMath.sectionName),
                       ["Credit cards", "Lines of credit", "Mortgages", "Loans", "Other debts", "Overdrawn accounts"])
    }

    func testReportsParseInEngineOrder() throws {
        let json = try JSON.parse("""
        {"months":[{"month":"2026-10","income":5,"spending":3,"invested":-700,"categories":{"b":2,"a":1}}],
         "payees":{"B":{"amount":100,"count":2},"A":{"amount":300,"count":1}},
         "ageOfMoney":null,"ageOfMoneyByMonth":{"2026-10":null,"2026-09":12},
         "transactionCount":3,"income":5,"spending":3,"invested":-700}
        """)
        let report = ReportMath.parseReport(json)
        XCTAssertEqual(report.payees.map(\.name), ["A", "B"])
        XCTAssertEqual(report.months.first?.categories.keys, ["a", "b"])
        XCTAssertNil(report.ageOfMoney)
        XCTAssertEqual(report.ageOfMoneyByMonth["2026-09"], .some(12))
        XCTAssertEqual(report.ageOfMoneyByMonth["2026-10"], .some(nil))
        XCTAssertEqual(report.transactionCount, 3)
        XCTAssertTrue(report.openingAccounts.entries.isEmpty)
        // Money moved into or out of investments, left out of spending and income, by the month and over the range.
        XCTAssertEqual(report.invested, -700)
        XCTAssertEqual(report.months.first?.invested, -700)
        // An engine that doesn't send it moved nothing.
        let older = ReportMath.parseReport(["months": [["month": "2026-10", "spending": 3]], "spending": 3])
        XCTAssertEqual(older.invested, 0)
        XCTAssertEqual(older.months.first?.invested, 0)
    }

    /// The engine's figures beside the totals: spending that needs a category is its own group,
    /// under the engine's key, and rates are thousandths of a percent.
    func testReportFiguresParseAsTheEngineWritesThem() throws {
        let json = try JSON.parse("""
        {"months":[{"month":"2026-10","income":1000,"spending":750,"netIncome":250,"groups":{"Bills":500,"__uncategorized":250},
           "netFlow":40,"runningNetFlow":90,"runningNetIncome":300,"surplusRate":25000,"netWorthChange":-20,"otherChange":-5}],
         "payees":{"Shop":{"amount":300,"count":2,"average":150}},
         "groups":{"Bills":500,"__uncategorized":250},"netIncome":250,"surplusRate":25000,"surplusMonths":1,"bestMonth":"2026-10",
         "accountsRange":[{"accountId":"chk","start":10,"end":30,"change":20,"low":5,"high":30,"idle":false}],"biggestMover":"chk",
         "biggestGroup":"__uncategorized","spendingPerDay":null,"averagePerTransaction":150,
         "trend":{"months":1,"recent":750,"earlier":500,"change":50000,"direction":"up"},
         "folds":{"groups":{"parts":[{"key":"Bills","slot":0,"amount":500,"months":[500],"average":500},
                                     {"key":"__uncategorized","slot":null,"amount":250,"months":[250],"average":250}],
                            "other":{"keys":["__uncategorized"],"amount":250,"months":[250],"average":250}},
                  "incomeSources":{"parts":[{"key":"Employer","slot":0,"amount":1000,"months":[1000]}],"other":null}},
         "calendar":{"days":31,"average":24,"noSpendDays":20,"biggestDay":{"date":"2026-10-09","amount":300},"weekdays":[1,2,3,4,5,6,7],
           "biggestDays":[{"date":"2026-10-09","amount":300},{"date":"2026-10-02","amount":120}],"from":"2026-10-01","to":"2026-10-31"},
         "inflowPerMonth":1200,"outflowPerMonth":900,"highestMonth":"2026-10","lowestMonth":null,"netWorthChangeRate":-2500,"marketShare":null,
         "averages":{"groups":{"Bills":500,"__uncategorized":250},"categories":{"__uncategorized":250},"incomeSources":{"Employer":1000},
                     "groupsPerDay":{"Bills":16,"__uncategorized":8}},
         "changes":{"month":"2026-10","months":2,"groups":{"__uncategorized":{"change":40,"average":210}},"categories":{"__uncategorized":{"change":40,"average":210}}},
         "cashAge":{"change":null,"highest":12,"lowest":12},"incomeLead":"spendingLess"}
        """)
        let report = ReportMath.parseReport(json)
        let october = try XCTUnwrap(report.months.first)
        XCTAssertEqual(october.groups.entries.map(\.key), ["Bills", ReportMath.uncategorized])
        XCTAssertEqual([october.netFlow, october.runningNetFlow, october.runningNetIncome, october.netWorthChange, october.otherChange], [40, 90, 300, -20, -5])
        XCTAssertEqual(october.surplusRate, 25_000)
        XCTAssertEqual(report.payees.first?.average, 150)
        let f = report.figures
        XCTAssertEqual(f.groups[ReportMath.uncategorized], 250)
        XCTAssertEqual(f.biggestGroup, ReportMath.uncategorized)
        XCTAssertEqual(f.changes?.groups[ReportMath.uncategorized]?.change, 40)
        // A group of that name stays apart from the bucket; only its label is the same.
        XCTAssertNil(f.groups[ReportMath.needsCategory])
        XCTAssertEqual(ReportMath.groupLabel(ReportMath.uncategorized), ReportMath.needsCategory)
        XCTAssertEqual(ReportMath.groupLabel("Bills"), "Bills")
        XCTAssertEqual([f.inflowPerMonth, f.outflowPerMonth], [1200, 900])
        XCTAssertEqual(f.highestMonth, "2026-10")
        XCTAssertNil(f.lowestMonth)
        XCTAssertEqual(f.netWorthChangeRate, -2500)
        XCTAssertNil(f.marketShare)
        XCTAssertEqual(f.averages.groups[ReportMath.uncategorized], 250)
        XCTAssertEqual(f.averages.categories[ReportMath.uncategorized], 250)
        XCTAssertEqual(f.averages.incomeSources["Employer"], 1000)
        XCTAssertEqual(f.averages.groupsPerDay["Bills"], 16)
        XCTAssertEqual(f.calendar.biggestDays.map { $0.date }, ["2026-10-09", "2026-10-02"])
        XCTAssertEqual(f.calendar.biggestDays.map { $0.amount }, [300, 120])
        XCTAssertEqual([f.calendar.from, f.calendar.to], ["2026-10-01", "2026-10-31"])
        XCTAssertEqual(f.changes?.categories[ReportMath.uncategorized]?.average, 210)
        XCTAssertEqual([f.surplusRate, f.averagePerTransaction], [25_000, 150])
        XCTAssertNil(f.spendingPerDay)
        XCTAssertEqual(f.bestMonth, "2026-10")
        XCTAssertEqual(f.accountsRange, [ReportAccountRange(accountId: "chk", start: 10, end: 30, change: 20, low: 5, high: 30, idle: false)])
        XCTAssertEqual(f.trend, ReportTrend(months: 1, recent: 750, earlier: 500, change: 50_000, direction: "up"))
        XCTAssertEqual(f.folds.groups.parts, [part("Bills", 0, [500], average: 500), part(ReportMath.uncategorized, nil, [250], average: 250)])
        XCTAssertEqual(f.folds.groups.other, part("__other", nil, [250], average: 250))
        XCTAssertEqual(f.folds.groups.color(of: ReportMath.uncategorized), ReportColors.other)
        XCTAssertEqual(f.folds.incomeSources.parts, [part("Employer", 0, [1000])])
        XCTAssertNil(f.folds.incomeSources.other)
        XCTAssertEqual(f.calendar.biggestDay?.date, "2026-10-09")
        XCTAssertEqual(f.calendar.weekdays, [1, 2, 3, 4, 5, 6, 7])
        XCTAssertEqual(f.cashAge, ReportCashAge(change: nil, highest: 12, lowest: 12))
        XCTAssertEqual(f.incomeLead, .spendingLess)
    }

    /// The engine's drill (`reportDrill`) as lines: an income source's lines are money received, a
    /// transfer named by its other account; a category's are spending, shown as the register shows it.
    func testDrillLinesShowTheEnginesLinesAndFigures() throws {
        let budget = budget([("c1", "Food", "Everyday")], accounts: [account("chk", "Checking", "cash"), account("inv", "Investments", "tracking")], transactions: [
            transaction("t1", "2026-10-05", "chk", "Employer", split(500_000, unassigned: true)),
            transaction("t2", "2026-10-10", "chk", "Employer", split(100_000)),
            transaction("t3", "2026-10-12", "chk", "Employer", split(-2000, "c1")),
            transaction("t6", "2026-10-20", "inv", "Employer", split(-7000), transferTo: "chk"),
        ])
        let ctx = ReportMath.parseBudget(budget, today: today)
        func item(_ id: String, _ date: String, _ amount: Int64, category: String = "") -> JSON {
            ["transactionId": .string(id), "date": .string(date), "accountId": "chk", "categoryId": .string(category), "payee": "Employer", "memo": "",
             "amount": .int(amount), "lineKey": .string("\(id):0")]
        }
        let income = try JSON.parse("""
            {"items":[],"total":607000,"transactionCount":3,"average":202333}
            """)
        var received = income
        // The engine lists them newest first; the lines keep its order.
        received["items"] = [item("t6", "2026-10-20", 7000), item("t2", "2026-10-10", 100_000), item("t1", "2026-10-05", 500_000)]
        let model = ReportMath.drill(received, budget, ctx, income: true, from: "2026-10-01", to: "2026-10-31", accounts: [])
        XCTAssertEqual(model.lines.map(\.transactionId), ["t6", "t2", "t1"])
        var shuffled = received
        shuffled["items"] = [item("t2", "2026-10-10", 100_000), item("t6", "2026-10-20", 7000), item("t1", "2026-10-05", 500_000)]
        XCTAssertEqual(ReportMath.drill(shuffled, budget, ctx, income: true, from: "2026-10-01", to: "2026-10-31", accounts: []).lines.map(\.transactionId),
                       ["t2", "t6", "t1"])
        XCTAssertEqual(model.lines[0].payee, "Transfer: Investments")
        XCTAssertEqual(model.lines[0].amount, "70.00")
        XCTAssertTrue(model.lines[0].positive)
        XCTAssertEqual(model.figureLabel, "Received")
        XCTAssertEqual(model.figure, "6,070.00")
        XCTAssertEqual(model.count, "3")
        XCTAssertEqual(model.average, "2,023.33")
        XCTAssertEqual(model.range, "2026-10-01 – 2026-10-31")
        let none = ReportMath.drill(["items": [], "total": 0, "transactionCount": 0], budget, ctx, income: true, from: "2026-10-01", to: "2026-10-31",
                                    accounts: ["inv"])
        XCTAssertTrue(none.lines.isEmpty)
        XCTAssertEqual(none.average, "—")
        XCTAssertTrue(none.range.hasSuffix(" · chosen accounts"))

        let spent: JSON = ["items": [item("t3", "2026-10-12", 2000, category: "c1")], "total": 2000, "transactionCount": 1, "average": 2000]
        let details = ReportMath.drill(spent, budget, ctx, income: false, from: "2026-10-01", to: "2026-10-31", accounts: [])
        XCTAssertEqual(details.lines.map(\.amount), ["-20.00"])
        XCTAssertEqual(details.lines.first?.detail, "2026-10-12 · Checking · Food")
        XCTAssertEqual(details.figureLabel, "Spent")
        XCTAssertEqual(details.figure, "20.00")
        XCTAssertEqual(Array(details.records.keys), ["t3"])
        // A category's choice of lines goes to the engine as its selector.
        let params: JSON = ["from": "2026-10", "to": "2026-10", "dimension": "category", "key": "food"]
        XCTAssertEqual(ReportMath.drillRequest(params, choice: .child("sc-coffee"))["subcategory"], ["mode": "id", "id": "sc-coffee"])
        XCTAssertEqual(ReportMath.drillRequest(params, choice: .plain)["subcategory"], ["mode": "none"])
        XCTAssertTrue(ReportMath.drillRequest(params, choice: .all)["subcategory"].isNull)
    }

    func testIncomeCardSaysHowSpendingComparesWithIncome() {
        XCTAssertEqual(ReportMath.incomeLead(.nothing), "Nothing earned or spent in these months.")
        XCTAssertEqual(ReportMath.incomeLead(.about), "On average, you're spending about what you make.")
        XCTAssertEqual(ReportMath.incomeLead(.spendingLess), "On average, you're spending less than you make.")
        XCTAssertEqual(ReportMath.incomeLead(.spendingMore), "On average, you're spending more than you make.")
        // As the engine writes it.
        XCTAssertEqual(ReportMath.parseReport(["months": [], "incomeLead": "spendingMore"]).figures.incomeLead, .spendingMore)
    }

    /// The overview: a card for each report, with its headline, its note and its small chart.
    func testOverviewHasACardForEachReport() throws {
        let ctx = investingBudget()
        let months = [month("2026-09", income: 100_000, spending: 60_000, assets: 300_000, debt: 50_000),
                      month("2026-10", income: 100_000, spending: 90_000, assets: 400_000, debt: 80_000)]
        var forecast = ReportForecastData(balances: ReportAmounts(["chk": 100_000]), events: [
            ReportForecastEvent(date: "2026-10-25", amount: -30_000, payee: "Rent", accountId: "chk", peerId: nil, categoryId: "c1", scheduleId: "s1"),
            ReportForecastEvent(date: "2026-11-01", amount: 200_000, payee: "Salary", accountId: "chk", peerId: nil, categoryId: nil, scheduleId: "s2"),
        ], recentSpending: 0)
        // The engine's line, a day at a time from today through six months ahead, and its lowest day.
        let forecastDays = ReportMath.days(from: today, through: "2027-04-21", limit: 2000)
        forecast.line = forecastDays.map { $0 < "2026-10-25" ? 100_000 : $0 < "2026-11-01" ? 70_000 : 270_000 }
        forecast.known = forecast.line
        forecast.lowest = ReportForecastPoint(date: "2026-10-25", balance: 70_000)
        // Net worth was 2,500.00 before the range; the rest as the engine works them out.
        let figures = ReportFigures(netIncome: 50_000, openingNetWorth: 250_000, netWorthChange: 70_000, spendingPerMonth: 75_000, incomeLead: .spendingLess)
        let model = try XCTUnwrap(ReportMath.overviewModel(data(months, opening: ["chk": 300_000, "visa": -50_000], figures: figures), ctx, current: "2026-10",
                                                           portfolio: try portfolio(), forecast: forecast, today: today))
        // Six cards, in the reports' order; five without holdings; and none for figures that couldn't be had.
        XCTAssertEqual(model.cards.map(\.id), ["spending", "income", "networth", "balance", "investments", "forecast"])
        XCTAssertEqual(model.cards.map(\.id), ReportTopic.shown(holdings: true).map(\.id))
        let plain = try XCTUnwrap(ReportMath.overviewModel(data(months), ctx, current: "2026-10", forecast: forecast, today: today))
        XCTAssertEqual(plain.cards.count, 5)
        XCTAssertEqual(plain.cards.map(\.id), ReportTopic.shown(holdings: false).map(\.id))
        XCTAssertEqual(try XCTUnwrap(ReportMath.overviewModel(data(months), ctx)).cards.map(\.id), ["spending", "income", "networth", "balance"])
        XCTAssertNil(ReportMath.overviewModel(data([]), ctx))

        // Spending: this month's, with the monthly average, over spending by month.
        let spending = model.cards[0]
        XCTAssertEqual(spending.figure, "900.00")
        XCTAssertEqual(spending.note, "avg 750.00 a month")
        XCTAssertEqual(spending.bars?.series.map(\.values), [[60_000, 90_000]])
        XCTAssertEqual(spending.bars?.short, [["600", "900"]])
        // The month under way says so, and is the one drawn lighter.
        XCTAssertEqual(spending.bars?.titles, ["September 2026", "October 2026 so far"])
        XCTAssertEqual(spending.bars?.partial, 1)
        XCTAssertEqual(try XCTUnwrap(ReportMath.overviewModel(data(months), ctx, current: "2026-11")).cards[0].bars?.partial, -1)

        // Income: what was earned less what was spent, over the two side by side.
        let income = model.cards[1]
        XCTAssertEqual(income.figure, "+500.00")
        XCTAssertFalse(income.negative)
        XCTAssertEqual(income.note, "On average, you're spending less than you make.")
        XCTAssertEqual(income.bars?.series.map(\.label), ["Income", "Spending"])
        XCTAssertEqual(income.bars?.series.map(\.texts), [["1,000.00", "1,000.00"], ["600.00", "900.00"]])

        // Net worth: what it is now, with its change over the months.
        let worth = model.cards[2]
        XCTAssertEqual(worth.figure, "3,200.00")
        XCTAssertEqual(worth.note, "+700.00 in this period")
        XCTAssertEqual(worth.noteTone, .positive)
        XCTAssertEqual(worth.bars?.short, [["2.5K", "3.2K"]])

        // Balance sheet: what is owned, with what is owed, as one bar split between them.
        let sheet = model.cards[3]
        XCTAssertEqual(sheet.figure, "4,000.00")
        XCTAssertEqual(sheet.note, "Total Assets · Total Debts 800.00")
        XCTAssertEqual(sheet.parts?.map(\.label), ["Assets", "Debts"])
        XCTAssertEqual(sheet.parts?.map(\.weight), [400_000, 80_000])
        XCTAssertNil(sheet.bars)
        XCTAssertNil(try XCTUnwrap(ReportMath.overviewModel(data([month("2026-10")]), ctx)).cards[3].parts)

        // Investments: the value now, with the gain.
        let invested = model.cards[4]
        XCTAssertEqual(invested.figure, "11,000.00")
        XCTAssertEqual(invested.note, "Gain +500.00 · +5.0%")

        // Forecast: the lowest balance ahead and when, over the forecast's line alone.
        let ahead = model.cards[5]
        XCTAssertEqual(ahead.figure, "700.00")
        XCTAssertEqual(ahead.note, "Lowest Projected Balance · 2026-10-25")
        XCTAssertFalse(ahead.negative)
        XCTAssertEqual(ahead.line?.series.map(\.label), ["Forecast"])
        XCTAssertEqual(ahead.line?.keys.first, today)
        XCTAssertEqual(ahead.line?.keys.last, "2027-04-21")
        XCTAssertEqual(ReportLinesChart.stops(181), [0, 31, 62, 93, 124, 155, 180])
        XCTAssertEqual(ReportLinesChart.stops(1), [0])
        XCTAssertEqual(ReportLinesChart.stops(0), [])

        // Only a single series labels its highest and latest columns.
        let bars = try XCTUnwrap(worth.bars)
        XCTAssertEqual(ReportMiniBars.labelled(try XCTUnwrap(income.bars)), [])
        XCTAssertEqual(ReportMiniBars.labelled(bars), [1])
        var uneven = bars
        uneven.series[0].values = [900, 100, 500]
        uneven.short = [["9", "1", "5"]]
        XCTAssertEqual(ReportMiniBars.labelled(uneven), [0, 2])
        // VoiceOver reads a month's figures together, written out.
        XCTAssertEqual(ReportMiniBars.spoken(bars, 1), "Net Worth 3,200.00")
        let pair = try XCTUnwrap(income.bars)
        XCTAssertEqual(ReportMiniBars.spoken(pair, 1), "Income \(pair.series[0].texts[1]), Spending \(pair.series[1].texts[1])")
    }

    /// Android's chartsOpenOnTheLastCompleteMonthAndSayWhichIsUnderWay.
    func testAPartOnItsOwnIsItsOwnTotalAndAChartCanOpenElsewhere() {
        let whole: (Double) -> String = { "\(Int64($0))" }
        let chart = ReportMath.columnModel(label: "Chart", keys: ["2026-09", "2026-10"], series: [
            ReportColumnSeries(key: "a", label: "Bills", color: 0, values: [100, 50]), ReportColumnSeries(key: "b", label: "Food", color: 1, values: [20, 0]),
        ], format: whole, axis: whole, unit: nil, current: nil, opensOn: 0)
        XCTAssertEqual(chart.readouts[0].map(\.value), ["100", "20", "120"])
        XCTAssertEqual(chart.readouts[1].map(\.label), ["Bills"])
        XCTAssertEqual(chart.opening, 0)
    }

    func testChartsOpenOnTheLastCompleteMonthAndSayWhichIsUnderWay() {
        let keys = ["2026-08", "2026-09", "2026-10"]
        let series = [ReportColumnSeries(key: "in", label: "Income", color: 0, values: [100, 200, 50]),
                      ReportColumnSeries(key: "out", label: "Spending", color: 1, values: [-80, -120, -10])]
        let whole: (Double) -> String = { "\(Int64($0))" }
        let chart = ReportMath.columnModel(label: "Chart", keys: keys, series: series, format: whole, axis: whole, unit: nil, current: "2026-10")
        XCTAssertEqual(chart.partial, 2)
        XCTAssertEqual(chart.opening, 1)
        XCTAssertEqual(chart.titles[2], "October 2026 so far")
        XCTAssertEqual(chart.titles[1], "September 2026")
        // A finished range opens on its last month; a plan ahead has none under way.
        XCTAssertEqual(ReportMath.columnModel(label: "Chart", keys: keys, series: series, format: { _ in "" }, axis: { _ in "" }, unit: nil, current: "2026-11").opening, 2)
        let plan = ReportMath.linesModel(label: "Plan", keys: keys, series: [ReportLineSeries(key: "a", label: "A", color: 0, values: [1, 2, 3])],
                                         format: { _ in "" }, axis: { _ in "" }, unit: nil, current: nil)
        XCTAssertEqual(plan.partial, -1)
        XCTAssertEqual(plan.opening, 2)
        // One month alone is opened on even while it's under way.
        XCTAssertEqual(ReportMath.columnModel(label: "Chart", keys: ["2026-10"], series: series, format: whole, axis: whole, unit: nil, current: "2026-10").opening, 0)
    }

    /// Android's hidingASeriesRescalesTheRestAndDropsTheTotal.
    func testHidingASeriesRescalesTheRestAndDropsTheTotal() {
        let whole: (Double) -> String = { "\(Int64($0))" }
        let chart = ReportMath.columnModel(label: "Chart", keys: ["2026-09", "2026-10"], series: [
            ReportColumnSeries(key: "a", label: "Assets", color: 0, values: [90_000, 100_000]),
            ReportColumnSeries(key: "d", label: "Debts", color: 1, values: [-2_000, -3_000]),
        ], format: whole, axis: whole, unit: nil, line: ReportLineOverlay(label: "Net worth", color: ReportColors.line, values: [88_000, 97_000]), current: nil)
        XCTAssertEqual(chart.readouts[1].map(\.label), ["Assets", "Debts", "Net worth"], "The line is the stack's total already")
        let debts = chart.without(["Assets", "Net worth"])
        XCTAssertEqual(debts.series.map(\.key), ["d"])
        XCTAssertNil(debts.line)
        XCTAssertEqual(debts.texts, [["-2000", "-3000"]])
        // The scale is the debts' alone now, and says so.
        XCTAssertTrue((debts.ticks.last ?? 1) <= 0 && (debts.ticks.first ?? -9_999) >= -5_000)
        XCTAssertEqual(debts.tickLabels, debts.ticks.map(whole))
        XCTAssertEqual(debts.readouts[1].map(\.label), ["Debts"])
        // Hiding everything hides nothing.
        XCTAssertEqual(chart.without(["Assets", "Debts", "Net worth"]), chart)
        XCTAssertEqual(chart.without([]), chart)

        let lines = ReportMath.linesModel(label: "Lines", keys: ["2026-09", "2026-10"], series: [
            ReportLineSeries(key: "big", label: "Savings", color: 0, values: [900_000, 950_000]),
            ReportLineSeries(key: "small", label: "Wallet", color: 1, values: [40, 80]),
        ], format: whole, axis: whole, unit: nil, current: nil)
        let wallet = lines.without(["Savings"])
        XCTAssertEqual(wallet.series.map(\.key), ["small"])
        XCTAssertEqual(wallet.endLabels, ["80"])
        XCTAssertLessThanOrEqual(wallet.ticks.last ?? .infinity, 200)
        XCTAssertEqual(wallet.readouts[0].map(\.label), ["Wallet"])
        XCTAssertEqual(lines.without(["Savings", "Wallet"]), lines)

        // A legend's last name showing stays.
        let legend = [ReportLegendItem(label: "Savings", color: 0), ReportLegendItem(label: "Wallet", color: 1)]
        XCTAssertEqual(ReportLegendView.toggled([], "Savings", legend: legend), ["Savings"])
        XCTAssertEqual(ReportLegendView.toggled(["Savings"], "Wallet", legend: legend), ["Savings"])
        XCTAssertEqual(ReportLegendView.toggled(["Savings"], "Savings", legend: legend), [])
    }

    /// Android's payeeTilesTakeTheirGroupsColour.
    func testPayeeTilesTakeTheirGroupsColour() {
        let ctx = ReportMath.parseBudget(budget([("c1", "Groceries", "Food"), ("c2", "Rent", "Bills")], groupOrder: ["Bills", "Food"]), today: today)
        var report = data([month("2026-10", spending: 16_000)])
        report.figures.folds.groups = ReportPartFold(parts: [part("Bills", 0, [10_000]), part("Food", 1, [4_000]), part(ReportMath.uncategorized, 2, [2_000])])
        report.payees = [ReportPayeeSpend(name: "Landlord", amount: 10_000, count: 1, category: "c2"), ReportPayeeSpend(name: "Market", amount: 4_000, count: 6, category: "c1")]
            + (1...8).map { ReportPayeeSpend(name: "Shop \($0)", amount: 500, count: 1) }
        let view = ReportMath.payeeView(report, ctx)
        var colors: [String: Int] = [:]
        for tile in view.map { colors[tile.key] = tile.color }
        XCTAssertEqual(colors["Landlord"], 0, "Bills' colour")
        XCTAssertEqual(colors["Market"], 1, "Food's colour")
        XCTAssertEqual(colors["Shop 1"], ReportColors.other)
        XCTAssertEqual(view.legend.map(\.label), ["Bills", "Food"])
        // The engine names each payee's category; a payee with refunds alone has none.
        let parsed = ReportMath.parseReport(["months": [], "payees": ["Market": ["amount": 4_000, "count": 6, "category": "c1"], "Refunder": ["amount": -500, "count": 1]]])
        XCTAssertEqual(parsed.payees.first { $0.name == "Market" }?.category, "c1")
        XCTAssertNil(parsed.payees.first { $0.name == "Refunder" }?.category)
    }

    func testAxisLabelsStepBackFromTheLatestMonth() {
        let keys = (1...12).map { String(format: "2026-%02d", $0) } + ["2027-01"]
        let ticks = keys.map(ReportMath.monthXTick)
        // Room for every third label: the latest always shows, and the year where it's first said or changes.
        let labels = ReportAxis.xLabels(ticks, keys: keys, band: 20, spacing: 52)
        XCTAssertEqual(labels.keys.sorted(), ["2026-01", "2026-04", "2026-07", "2026-10", "2027-01"])
        XCTAssertEqual(labels["2026-01"], "Jan 2026")
        XCTAssertEqual(labels["2026-04"], "Apr")
        XCTAssertEqual(labels["2027-01"], "Jan 2027")
        // Room for all of them.
        XCTAssertEqual(ReportAxis.xLabels(ticks, keys: keys, band: 60, spacing: 52).count, 13)
        XCTAssertEqual(ReportAxis.xLabels([], keys: [], band: 60, spacing: 52), [:])
    }

    func testTheMonthCalendarLaysOutEachMonthOfTheRange() {
        // September to 5 November 2026, weeks starting on Sunday. 1 September 2026 is a Tuesday, two days in.
        let days = ReportMath.calendarDays(ReportCalendarFigures(from: "2026-09-01", to: "2026-11-05"))
        XCTAssertEqual(days.first, "2026-09-01")
        XCTAssertEqual(days.last, "2026-11-05")
        let heat = ReportHeatModel(days: days, levels: days.map { _ in 0 }, lead: 2, weeks: 10, months: [], weekdayLabels: [],
                                   titles: days, amounts: days.map { _ in "0.00" }, spent: days.map { _ in false })
        XCTAssertEqual(ReportMonthCalendar.months(heat), ["2026-09", "2026-10", "2026-11"])
        XCTAssertEqual(ReportMonthCalendar.weekStart(heat), 0)
        // October 2026 starts on a Thursday: four gaps, then its 31 days.
        let october = ReportMonthCalendar.cells("2026-10", weekStart: 0)
        XCTAssertEqual(october.prefix(5), [nil, nil, nil, nil, "2026-10-01"])
        XCTAssertEqual(october.count, 35)
        XCTAssertEqual(october.last, "2026-10-31")
        // A week starting on Monday moves the gaps; February in a leap year keeps its 29th.
        XCTAssertEqual(ReportMonthCalendar.cells("2026-10", weekStart: 1).prefix(4), [nil, nil, nil, "2026-10-01"])
        XCTAssertEqual(ReportMonthCalendar.cells("2028-02", weekStart: 0).last, "2028-02-29")
        // The report's week start is read back from its first day's place in the week.
        var monday = heat
        monday.lead = 1
        XCTAssertEqual(ReportMonthCalendar.weekStart(monday), 1)
    }

    func testChartAccountsTakeTheFirstFreeSlot() {
        let ctx = ReportMath.parseBudget(budget(accounts: (1...9).map { account("a\($0)", "A\($0)", "cash") }), today: today)
        var balances: [String: Int64] = [:]
        for i in 1...9 { balances["a\(i)"] = Int64(i) * 100 }
        // Each account over the range as the engine gives it; an idle one isn't offered.
        let ranges = (1...9).map { i in ReportAccountRange(accountId: "a\(i)", start: 0, end: Int64(i) * 100, change: Int64(i) * 100, low: 0,
                                                            high: Int64(i) * 100, idle: false) }
        let idle = ReportAccountRange(accountId: "a0", start: 0, end: 0, change: 0, low: 0, high: 0, idle: true)
        let report = data([month("2026-10", accounts: balances)], figures: ReportFigures(accountsRange: ranges + [idle], biggestMover: "a9"))
        let eligible = ReportMath.balanceAccounts(report, ctx, accounts: [])
        XCTAssertEqual(eligible.count, 9)
        let chosen = ReportMath.defaultChartAccounts(report, eligible: eligible)
        XCTAssertEqual(chosen, ["a5": 0, "a6": 1, "a7": 2, "a8": 3, "a9": 4])
        let fewer = ReportMath.toggleChartAccount(chosen, eligible: eligible, id: "a6")
        XCTAssertEqual(ReportMath.toggleChartAccount(fewer, eligible: eligible, id: "a1"), ["a5": 0, "a7": 2, "a8": 3, "a9": 4, "a1": 1])
        var full: [String: Int] = [:]
        for i in 1...8 { full["a\(i)"] = i - 1 }
        XCTAssertEqual(ReportMath.toggleChartAccount(full, eligible: eligible, id: "a9"), full)
        let view = ReportMath.balancesView(report, ctx, accounts: [], picked: nil)
        XCTAssertEqual(view.tiles[0].value, "5 of 9")
        XCTAssertEqual(view.chart?.series.count, 5)
        XCTAssertEqual(view.tiles[2].value, "A9")
        XCTAssertEqual(view.tiles[2].note, "+9.00 since October 2026 began")
        XCTAssertEqual(view.rows.first?.subtitle, "Start 0.00 · Change 1.00 · Lowest 0.00 · Highest 1.00")
    }

    func testDaysAndWeekdaysUseTheCalendar() {
        XCTAssertEqual(ReportMath.jsWeekday("2026-10-01"), 4)
        XCTAssertEqual(ReportMath.jsWeekday("2026-10-04"), 0)
        XCTAssertEqual(ReportMath.addMonths(day: "2026-01-31", 1), "2026-02-28")
        XCTAssertEqual(ReportMath.addMonths(day: "2024-01-31", 1), "2024-02-29")
        XCTAssertEqual(ReportMath.addMonths(day: "2026-11-15", 3), "2027-02-15")
        XCTAssertEqual(ReportMath.days(from: "2024-02-28", through: "2024-03-01", limit: 10), ["2024-02-28", "2024-02-29", "2024-03-01"])
        XCTAssertEqual(ReportMath.lastDay("2026-02"), "2026-02-28")
    }

    /// The calendar draws the engine's days: the range's through today, of more than it takes
    /// (about ten years) the earliest.
    func testALongRangesCalendarDrawsTheEnginesDays() throws {
        func calendar(_ from: String, _ to: String) throws -> ReportCalendarFigures {
            ReportMath.parseReport(try NativeCore.engine("reports", budget: engineBudget(budget()), params: [
                "from": .string(from), "to": .string(to), "accountIds": [], "categoryIds": [], "today": "2026-10-05"])).figures.calendar
        }
        // January 2010 to 5 October 2026 is 6,122 days: the first 3,700 of them are drawn.
        let long = try calendar("2010-01", "2026-10")
        let days = ReportMath.calendarDays(long)
        XCTAssertEqual(days.count, 3700)
        XCTAssertEqual(days.first, "2010-01-01")
        XCTAssertEqual(days.last, "2020-02-17")
        XCTAssertEqual(long.to, "2020-02-17")
        // A range that fits is whole, through today; one that hasn't begun has no days.
        let fits = ReportMath.calendarDays(try calendar("2026-01", "2026-10"))
        XCTAssertEqual([fits.first, fits.last], ["2026-01-01", "2026-10-05"])
        XCTAssertEqual(ReportMath.calendarDays(try calendar("2026-11", "2026-12")), [])
    }

    /// A slice picked on a ring is picked on those figures alone: another period's, or the same
    /// ones split another way, are drawn with nothing picked.
    func testAPickOnARingLastsOnlyForItsFigures() {
        let october = [ReportSlice(key: "food", label: "Food", value: 300, valueText: "3.00", color: 0),
                       ReportSlice(key: "home", label: "Home", value: 700, valueText: "7.00", color: 1)]
        let pick = ReportRingPick(key: "food", among: october)
        XCTAssertEqual(pick.slice(on: october), "food")
        var november = october
        november[0].value = 500
        XCTAssertNil(pick.slice(on: november))
        XCTAssertNil(pick.slice(on: []))
    }

    // MARK: Investments

    /// The engine's `investmentsReport` as docs/plans/holdings-in-reports.md, Appendix A, writes it:
    /// a broker's account with no snapshot of the start, and a pension valued by hand that joins in October.
    private func portfolio() throws -> Portfolio {
        ReportMath.parsePortfolio(try JSON.parse("""
        {
          "from": "2026-09", "to": "2026-10",
          "total": { "start": 900000, "end": 1100000, "put": 150000, "gain": 50000, "rate": 0.05, "yearly": null, "days": 61 },
          "months": [
            { "month": "2026-09", "value": 1000000, "gain": 20000, "put": 80000, "byAccount": { "inv": 1000000 },
              "start": 900000, "putIn": 980000, "cumulativeGain": 20000 },
            { "month": "2026-10", "value": 1100000, "gain": 30000, "put": 70000, "byAccount": { "inv": 1000000, "pen": 100000 },
              "start": 1000000, "putIn": 1050000, "cumulativeGain": 50000 }
          ],
          "accounts": [
            { "accountId": "inv", "source": "ibkr", "sourceAccount": "U123", "asOf": "2026-10-20", "joined": "2025-01-02",
              "start": 900000, "end": 1000000, "put": 60000, "gain": 40000, "rate": 0.043, "estimatedDays": 2, "missing": ["Transfers"], "sparse": false,
              "startParts": null,
              "endParts": { "month": "2026-10", "asOf": "2026-10-20",
                            "byKind": [ { "key": "Stocks", "value": 600000 }, { "key": "Bonds", "value": 250000 }, { "key": "Holdings", "value": 20000 },
                                        { "key": "Other holdings", "value": 10000 } ],
                            "cash": 100000, "accrued": 5000, "rest": 15000 } },
            { "accountId": "pen", "source": "manual", "sourceAccount": "", "asOf": "2026-10-01", "joined": "2026-10-01",
              "start": 0, "end": 100000, "put": 90000, "gain": 10000, "rate": null, "estimatedDays": 0, "missing": [], "sparse": true,
              "startParts": null, "endParts": null }
          ],
          "allocation": {
            "asOf": "2026-10-01", "total": 1100000, "count": 3, "cash": 100000, "accrued": 5000, "cost": 800000, "unrealised": 80000, "unrealisedRate": 0.1,
            "largestShare": 0.55, "topFiveShare": 0.8,
            "byKind": [ { "key": "Stocks", "value": 600000, "positive": 600000, "share": 0.55 }, { "key": "Bonds", "value": 250000, "positive": 250000, "share": 0.23 },
                        { "key": "Cash", "value": 100000, "positive": 100000, "share": 0.09 }, { "key": "Holdings", "value": 145000, "positive": 145000, "share": 0.13 },
                        { "key": "Accrued", "value": 5000, "positive": 5000, "share": 0.004 } ],
            "kinds": [ { "key": "Stocks", "value": 600000, "positive": 600000, "share": 0.55 }, { "key": "Bonds", "value": 250000, "positive": 250000, "share": 0.23 },
                       { "key": "Other investments", "value": 145000, "positive": 145000, "share": 0.13 },
                       { "key": "Cash", "value": 100000, "positive": 100000, "share": 0.09 }, { "key": "Accrued", "value": 5000, "positive": 5000, "share": 0.004 } ],
            "cashShare": 0.09,
            "byAccount": [ { "key": "inv", "value": 1000000, "positive": 1000000, "share": 0.91 }, { "key": "pen", "value": 100000, "positive": 100000, "share": 0.09 } ],
            "byCurrency": [ { "key": "USD", "value": 1100000, "positive": 1100000, "share": 1 } ]
          },
          "holdings": [
            { "key": "IE00B4L5Y983", "symbol": "IWDA", "name": "World Fund", "group": "Stocks", "one": "Stock", "currency": "USD", "value": 600000,
              "cost": 520000, "gain": 80000, "rate": 0.154, "share": 0.55, "accounts": ["inv", "pen"] },
            { "key": "912810", "symbol": "T 4 1/4", "name": "Treasury", "group": "Bonds", "one": "Bond", "currency": "USD", "value": 250000,
              "cost": null, "gain": null, "rate": null, "share": 0.23, "accounts": ["inv"] }
          ],
          "income": {
            "months": [ { "month": "2026-09", "dividends": 3000, "interest": 500, "tax": -450, "fees": -100, "other": 0, "earned": 3500, "costs": -550, "net": 2950 },
                        { "month": "2026-10", "dividends": 0, "interest": 700, "tax": 0, "fees": -100, "other": 0, "earned": 700, "costs": -100, "net": 600 } ],
            "byAccount": [ { "untied": 0, "accountId": "inv", "dividends": 3000, "interest": 1200, "tax": -450, "fees": -200, "other": 0, "commissions": -350,
                             "earned": 4200, "costs": -650, "net": 3550 } ],
            "dividends": 3000, "interest": 1200, "tax": -450, "fees": -200, "other": 0, "yield": 0.004,
            "earned": 4200, "commissionsByMonth": null, "costs": -650, "net": 3550,
            "commissions": [ { "accountId": "inv", "from": "2025-10-21", "to": "2026-10-20", "amount": -350 } ],
            "reporting": ["inv"], "silent": ["pen"]
          },
          "unfilled": ["old"]
        }
        """))
    }

    /// A budget with a bank account, the two accounts of `portfolio()`, an investment account nothing fills, a house and a card.
    private func investingBudget() -> ReportBudget {
        var json = budget(accounts: [
            account("chk", "Checking", "cash", type: "checking"), account("inv", "Broker", "tracking", type: "investment"),
            account("pen", "Pension", "tracking", type: "retirement"), account("old", "Old fund", "tracking", type: "investment"),
            account("house", "House", "tracking", type: "property"), account("visa", "Visa", "credit"),
        ])
        json["investments"] = [["accountId": "inv"], ["accountId": "pen"]]
        return ReportMath.parseBudget(json, today: today)
    }

    func testPortfolioParsesTheEnginesShape() throws {
        let held = try portfolio()
        XCTAssertEqual(held.months.map(\.putIn), [980_000, 1_050_000])
        XCTAssertEqual(held.months.map(\.cumulativeGain), [20_000, 50_000])
        XCTAssertEqual(held.allocation.kinds.map(\.key), ["Stocks", "Bonds", "Other investments", "Cash", "Accrued"])
        XCTAssertEqual(held.allocation.byAccount.map(\.positive), [1_000_000, 100_000])
        XCTAssertEqual(held.allocation.cashShare, 0.09)
        XCTAssertEqual([held.income.earned, held.income.costs, held.income.net], [4_200, -650, 3_550])
        XCTAssertNil(held.income.commissionsByMonth)
        XCTAssertEqual(held.income.months.map(\.net), [2_950, 600])
        XCTAssertEqual(held.income.byAccount.map(\.costs), [-650])
        // An engine before plan section 17 says nothing of what a holding is or its own currency's amount.
        XCTAssertEqual(held.holdings[0].instrument, "")
        XCTAssertNil(held.holdings[0].amount)
        XCTAssertNil(held.allocation.byCurrency[0].amount)
        XCTAssertTrue(held.accounts[0].cash.isEmpty)
        let named = ReportMath.parsePortfolio(try JSON.parse("""
        { "accounts": [ { "accountId": "inv", "cash": [ { "currency": "EUR", "amount": "796.50", "value": 90000 },
                                                        { "currency": "SAR", "amount": null, "value": 1000 } ] } ],
          "allocation": { "byCurrency": [ { "key": "EUR", "value": 690000, "share": 0.9, "amount": "6316.50" },
                                          { "key": "SAR", "value": 1000, "share": 0.1, "amount": null } ] },
          "holdings": [ { "key": "IE00B4L5Y983", "symbol": "IWDA", "name": "World Fund", "group": "Stocks", "one": "Stock", "currency": "EUR",
                          "value": 600000, "accounts": ["inv"], "instrument": "ETF", "amount": "5520.50" } ] }
        """))
        XCTAssertEqual(named.holdings[0].instrument, "ETF")
        XCTAssertEqual(named.holdings[0].amount, "5520.50")
        XCTAssertEqual(named.allocation.byCurrency.map(\.amount), ["6316.50", nil])
        XCTAssertEqual(named.accounts[0].cash, [PortfolioCash(currency: "EUR", amount: "796.50", value: 90_000),
                                                PortfolioCash(currency: "SAR", amount: nil, value: 1_000)])
        XCTAssertEqual(held.from, "2026-09")
        XCTAssertEqual(held.total, PortfolioTotal(start: 900_000, end: 1_100_000, put: 150_000, gain: 50_000, rate: 0.05, yearly: nil, days: 61))
        XCTAssertEqual(held.months.map(\.month), ["2026-09", "2026-10"])
        XCTAssertEqual(held.months[1].byAccount["pen"], 100_000)
        XCTAssertNil(held.months[0].byAccount["pen"])
        let broker = held.accounts[0]
        XCTAssertEqual(broker.source, "ibkr")
        XCTAssertEqual(broker.rate, 0.043)
        XCTAssertEqual(broker.estimatedDays, 2)
        XCTAssertEqual(broker.missing, ["Transfers"])
        XCTAssertNil(broker.startParts)
        XCTAssertEqual(broker.endParts?.byKind.map(\.key), ["Stocks", "Bonds", "Holdings", "Other holdings"])
        XCTAssertEqual(broker.endParts?.cash, 100_000)
        XCTAssertEqual(broker.endParts?.rest, 15_000)
        let pension = held.accounts[1]
        XCTAssertTrue(pension.sparse)
        XCTAssertNil(pension.rate)
        XCTAssertNil(pension.endParts)
        XCTAssertEqual(held.allocation.count, 3)
        XCTAssertEqual(held.allocation.unrealised, 80_000)
        XCTAssertEqual(held.allocation.byCurrency, [PortfolioPart(key: "USD", value: 1_100_000, share: 1, positive: 1_100_000)])
        XCTAssertEqual(held.holdings.map(\.name), ["World Fund", "Treasury"])
        XCTAssertEqual(held.holdings[0].accounts, ["inv", "pen"])
        XCTAssertNil(held.holdings[1].cost)
        XCTAssertNil(held.holdings[1].rate)
        XCTAssertEqual(held.income.yieldRate, 0.004)
        XCTAssertEqual(held.income.byAccount,
                       [PortfolioIncomeAccount(untied: 0, accountId: "inv", dividends: 3_000, interest: 1_200, tax: -450, fees: -200, other: 0, commissions: -350,
                                               earned: 4_200, costs: -650, net: 3_550)])
        XCTAssertEqual(held.income.commissions, [PortfolioCommission(accountId: "inv", from: "2025-10-21", to: "2026-10-20", amount: -350)])
        XCTAssertEqual(held.income.silent, ["pen"])
        XCTAssertEqual(held.unfilled, ["old"])
        // An engine that doesn't know of trades says nothing of them; one that does names what they realised and cost.
        XCTAssertNil(held.total.realised)
        XCTAssertNil(held.accounts[0].realised)
        XCTAssertNil(held.months[0].realised)
        XCTAssertNil(held.income.months[0].commissions)
        XCTAssertTrue(held.income.byHolding.isEmpty)
        let traded = ReportMath.parsePortfolio(try JSON.parse("""
        { "total": { "realised": 1200 },
          "months": [ { "month": "2026-09", "realised": null }, { "month": "2026-10", "realised": 1200 } ],
          "accounts": [ { "accountId": "inv", "realised": 1200 }, { "accountId": "pen", "realised": null } ],
          "income": { "months": [ { "month": "2026-09", "commissions": null }, { "month": "2026-10", "commissions": -420 } ],
                      "byAccount": [ { "accountId": "inv", "commissions": -420 }, { "accountId": "pen", "commissions": null } ],
                      "byHolding": [ { "key": "IE00B4L5Y983", "symbol": "IWDA", "name": "World Fund", "dividends": 3000, "tax": -450,
                                       "value": 600000, "yield": 0.005 },
                                     { "key": "OLD USD", "symbol": "OLD", "name": "Sold", "dividends": 500, "tax": 0, "value": null, "yield": null } ] } }
        """))
        XCTAssertEqual(traded.total.realised, 1_200)
        XCTAssertEqual(traded.months.map(\.realised), [nil, 1_200])
        XCTAssertEqual(traded.accounts.map(\.realised), [1_200, nil])
        XCTAssertEqual(traded.income.months.map(\.commissions), [nil, -420])
        XCTAssertEqual(traded.income.byAccount.map(\.commissions), [-420, nil])
        XCTAssertEqual(traded.income.byHolding, [
            PortfolioIncomeHolding(key: "IE00B4L5Y983", symbol: "IWDA", name: "World Fund", dividends: 3_000, tax: -450, value: 600_000, yieldRate: 0.005),
            PortfolioIncomeHolding(key: "OLD USD", symbol: "OLD", name: "Sold", dividends: 500, tax: 0, value: nil, yieldRate: nil),
        ])
        // An empty answer still reads: nothing held, nothing known.
        let nothing = ReportMath.parsePortfolio([:])
        XCTAssertTrue(nothing.accounts.isEmpty)
        XCTAssertNil(nothing.total.rate)
        XCTAssertNil(nothing.allocation.cost)
        XCTAssertTrue(nothing.income.byAccount.isEmpty)
        // A report's month says what markets did, and nothing where the engine doesn't.
        let report = ReportMath.parseReport(["months": [["month": "2026-09", "market": 500], ["month": "2026-10"]]])
        XCTAssertEqual(report.months.map(\.market), [500, 0])
    }

    func testSevenReportsHoldTheViews() {
        XCTAssertEqual(ReportTopic.all.map(\.id), ["spending", "income", "networth", "balance", "investments", "savingsDeposits", "forecast"])
        // Investments is listed only with holdings, Savings & Deposits only with an account for either.
        XCTAssertEqual(ReportTopic.shown(holdings: false).map(\.id), ["spending", "income", "networth", "balance", "forecast"])
        XCTAssertEqual(ReportTopic.shown(holdings: true).count, 6)
        XCTAssertEqual(ReportTopic.shown(holdings: false, savings: true).map(\.id), ["spending", "income", "networth", "balance", "savingsDeposits", "forecast"])
        XCTAssertEqual(ReportTopic.shown(holdings: true, savings: true), ReportTopic.all)
        // Each report's views, in the order of its switch, by the ids the reports always had.
        XCTAssertEqual(ReportTopic.find("spending").views.map(\.id), ["categories", "payees", "trends", "calendar"])
        XCTAssertEqual(ReportTopic.find("spending").views.map(\.label), ["Categories", "Payees", "Over Time", "Calendar"])
        XCTAssertEqual(ReportTopic.find("income").views.map(\.id), ["incomeExpense", "income", "cashflow"])
        XCTAssertEqual(ReportTopic.find("income").views.map(\.label), ["Income vs. Spending", "Sources", "Cash Flow"])
        XCTAssertEqual(ReportTopic.find("networth").views.map(\.id), ["networth", "balances"])
        XCTAssertEqual(ReportTopic.find("networth").views.map(\.label), ["Over Time", "By Account"])
        XCTAssertEqual(ReportTopic.find("balance").views.map(\.id), ["balance"])
        XCTAssertEqual(ReportTopic.find(ReportTopic.investments).views.map(\.id), ["performance", "allocation", "investmentIncome"])
        XCTAssertEqual(ReportTopic.find(ReportTopic.investments).views.map(\.label), ["Performance", "Allocation", "Income & Fees"])
        XCTAssertEqual(ReportTopic.find("forecast").views.map(\.id), ["forecast", "age"])
        XCTAssertEqual(ReportTopic.find("forecast").views.map(\.label), ["Projected Balances", "Cash Age"])
        XCTAssertEqual(ReportTopic.find(ReportTopic.savings).views.map(\.id), [ReportTopic.savings, ReportTopic.liquidity])
        XCTAssertEqual(ReportTopic.find(ReportTopic.savings).views.map(\.label), ["Balances", "Liquidity"])
        // Every one of the seventeen is a view of one of the seven.
        XCTAssertEqual(ReportInfo.all.count, 17)
        XCTAssertTrue(ReportInfo.all.allSatisfy { view in ReportTopic.all.contains { $0.id == view.report } })
        XCTAssertEqual(ReportTopic.find("spending").label, "Spending")
        XCTAssertEqual(ReportTopic.find("income").question, "Am I spending less than I earn?")
    }

    func testAnOldReportIdOpensItsReportAtThatView() {
        let old: [(id: String, report: String)] = [
            ("categories", "spending"), ("payees", "spending"), ("trends", "spending"), ("calendar", "spending"),
            ("incomeExpense", "income"), ("income", "income"), ("cashflow", "income"),
            ("networth", "networth"), ("balances", "networth"), ("balance", "balance"),
            ("performance", "investments"), ("allocation", "investments"), ("investmentIncome", "investments"),
            ("forecast", "forecast"), ("age", "forecast"),
        ]
        for entry in old {
            XCTAssertEqual(ReportTopic.resolve(entry.id), entry.id, entry.id)
            XCTAssertEqual(ReportInfo.find(ReportTopic.resolve(entry.id)).report, entry.report, entry.id)
        }
        // A report's own id opens it on its first view, or on the one last used this session.
        XCTAssertEqual(ReportTopic.resolve("spending"), "categories")
        XCTAssertEqual(ReportTopic.resolve("investments"), "performance")
        XCTAssertEqual(ReportTopic.resolve("spending", remembered: ["spending": "payees"]), "payees")
        XCTAssertEqual(ReportTopic.view(of: "forecast", remembered: ["forecast": "age"]), "age")
        XCTAssertEqual(ReportTopic.view(of: "networth"), "networth")
        // A view remembered for a report it isn't in is passed over, and an id that is nothing opens the first report.
        XCTAssertEqual(ReportTopic.view(of: "income", remembered: ["income": "payees"]), "incomeExpense")
        XCTAssertEqual(ReportTopic.resolve("nothing"), "categories")
    }

    func testTheFilterChipSaysWhatIsInForce() {
        XCTAssertEqual(ReportMath.filterLabel(range: "Last 12 months", accounts: "All accounts", categories: nil), "Last 12 months · All accounts")
        XCTAssertEqual(ReportMath.filterLabel(range: "Last 12 months", accounts: "2 accounts", categories: "3 categories"),
                       "Last 12 months · 2 accounts · 3 categories")
        // A view that takes no months leaves them out.
        XCTAssertEqual(ReportMath.filterLabel(range: nil, accounts: "All budget accounts", categories: nil), "All budget accounts")
        let several: (Int) -> String = { String(localized: "\($0) categories", locale: .app) }
        XCTAssertEqual(several(3), "3 categories")
    }

    /// Plan section 16.1: money moved into or out of investment accounts counts as neither spending
    /// nor income, and every view of the two reports says how much is left out, under its filter chip.
    func testSpendingAndIncomeSayWhatMovedIntoInvestments() {
        XCTAssertEqual(ReportMath.investedNote(250_000, currency: "USD"), "2,500.00 moved into investments isn't counted here.")
        // Taken out: the amount without its sign.
        XCTAssertEqual(ReportMath.investedNote(-40_050, currency: "USD"), "400.50 taken out of investments isn't counted here.")
        XCTAssertNil(ReportMath.investedNote(0, currency: "USD"))
        XCTAssertEqual(ReportTopic.all.filter(\.leavesOutInvested).map(\.id), ["spending", "income"])
        let views = ReportInfo.all.filter { ReportTopic.find($0.report).leavesOutInvested }.map(\.id)
        XCTAssertEqual(views, ["categories", "payees", "trends", "calendar", "incomeExpense", "income", "cashflow"])
    }

    func testListsShowSixRowsUntilTheyAreOpened() {
        XCTAssertEqual(ReportMath.foldAt, 6)
        XCTAssertEqual(ReportMath.folded(Array(1...9), open: false), [1, 2, 3, 4, 5, 6])
        XCTAssertEqual(ReportMath.folded(Array(1...9), open: true).count, 9)
        XCTAssertEqual(ReportMath.folded(Array(1...6), open: false).count, 6)
        // A fold that would hide only one or two rows isn't worth its button.
        XCTAssertEqual(ReportMath.folded(Array(1...8), open: false).count, 8)
        XCTAssertFalse(ReportMath.folds(8))
        XCTAssertTrue(ReportMath.folds(9))
        XCTAssertEqual(ReportMath.folded([Int](), open: false), [])
        // Totals, and a sentence about them, stay in view under a folded list.
        let styles: [ReportRowStyle] = [.plain, .child, .group, .total, .net, .note, .muted]
        XCTAssertEqual(styles.filter { ReportMath.staysInView($0) }, [.total, .net, .note])
    }

    func testDayByDayLinesAreDrawnThroughTheirBends() {
        // Straight stretches keep only their ends; a step keeps its corners.
        let steady: [Double] = (0..<365).map { (day: Int) -> Double in 1_000 - Double(day) * 2.5 }
        XCTAssertEqual(ReportMath.bends(steady, tolerance: 0.5), [0, 364])
        let steps: [Double] = (0..<90).map { (day: Int) -> Double in Double(day / 30) * 100 }
        XCTAssertEqual(ReportMath.bends(steps, tolerance: 0.5), [0, 29, 30, 59, 60, 89])
        // Nothing drawn through the kept points strays further than the tolerance from a day.
        // Typed step by step: CI's compiler gives up on these as one expression.
        let wavy: [Double] = (0..<200).map { (day: Int) -> Double in
            let wave: Double = 40 * sin(Double(day) / 9)
            let jitter: Double = Double(day % 7)
            return 500 + wave + jitter
        }
        let kept = ReportMath.bends(wavy, tolerance: 1)
        XCTAssertLessThan(kept.count, wavy.count)
        XCTAssertEqual(kept.first, 0)
        XCTAssertEqual(kept.last, 199)
        for (from, to) in zip(kept, kept.dropFirst()) {
            for index in from...to {
                let rise: Double = wavy[to] - wavy[from]
                let along: Double = Double(index - from) / Double(max(1, to - from))
                let line: Double = wavy[from] + rise * along
                XCTAssertLessThanOrEqual(abs(wavy[index] - line), 1)
            }
        }
        XCTAssertEqual(ReportMath.bends([3, 4], tolerance: 1), [0, 1])
        XCTAssertEqual(ReportMath.bends([], tolerance: 1), [])
    }

    func testInvestmentsFilterListsOnlyAccountsWithHoldings() {
        XCTAssertFalse(ReportInfo.hasHoldings(nil))
        XCTAssertFalse(ReportInfo.hasHoldings(budget(accounts: [account("inv", "Broker", "tracking", type: "investment")])))
        var filled = budget(accounts: [account("inv", "Broker", "tracking", type: "investment")])
        filled["investments"] = [["accountId": "inv"]]
        XCTAssertTrue(ReportInfo.hasHoldings(filled))
        let ctx = investingBudget()
        XCTAssertEqual(ctx.held, ["inv", "pen"])
        XCTAssertEqual(ReportMath.holdingsFilterGroups(ctx).flatMap(\.items).map(\.label), ["Broker", "Pension"])
        XCTAssertTrue(ReportMath.holdingsFilterGroups(ReportMath.parseBudget(budget(), today: today)).isEmpty)
    }

    func testNetWorthSplitsEachMonthsChangeIntoMarketsAndEverythingElse() throws {
        let ctx = ReportMath.parseBudget(budget(accounts: [account("a1", "Savings", "cash", type: "savings")]), today: today)
        // Net worth from 900.00 to 1,000.00 to 970.00, each month's change and the part markets didn't make as the engine gives them.
        var september = month("2026-09", accounts: ["a1": 100_000], assets: 100_000)
        var october = month("2026-10", accounts: ["a1": 97_000], assets: 97_000)
        (september.netWorthChange, september.otherChange, october.netWorthChange, october.otherChange) = (10_000, 10_000, -3_000, -3_000)
        let range = [ReportAccountRange(accountId: "a1", start: 90_000, end: 97_000, change: 7_000, low: 97_000, high: 100_000, idle: false)]
        var figures = ReportFigures(openingNetWorth: 90_000, netWorthChange: 7_000, accountsRange: range)
        let plain = ReportMath.netWorthView(data([september, october], opening: ["a1": 90_000], figures: figures), ctx, accounts: [])
        XCTAssertEqual(plain.accounts.map(\.value), ["70.00", "70.00"])
        XCTAssertEqual(plain.accounts.first?.subtitle, "900.00 → 970.00")
        XCTAssertEqual(plain.change.series.map(\.values), [[10_000, 0], [0, -3_000]])
        XCTAssertEqual(plain.change.series.map(\.label), ["Grew", "Shrank"])
        XCTAssertEqual(plain.tiles.count, 4)
        // The same months once markets have a figure: the two parts add up to what each month showed before.
        (september.market, september.otherChange, october.market, october.otherChange) = (4_000, 6_000, -5_000, 2_000)
        figures.market = -1_000
        figures.otherChange = 8_000
        let view = ReportMath.netWorthView(data([september, october], opening: ["a1": 90_000], figures: figures), ctx, accounts: [])
        XCTAssertEqual(view.change.series.map(\.label), ["Market Change", "Other Changes"])
        XCTAssertEqual(view.changeLegend.map(\.label), ["Market Change", "Other Changes"])
        XCTAssertEqual(view.change.series[0].values, [4_000, -5_000])
        XCTAssertEqual(view.change.series[1].values, [6_000, 2_000])
        for index in 0..<2 {
            let before = plain.change.series[0].values[index] + plain.change.series[1].values[index]
            XCTAssertEqual(view.change.series[0].values[index] + view.change.series[1].values[index], before)
        }
        XCTAssertEqual(view.tiles.count, 5)
        XCTAssertEqual(view.tiles[4].label, "Market Change")
        XCTAssertEqual(view.tiles[4].value, "-10.00")
        XCTAssertEqual(view.tiles[4].tone, .negative)
        // Markets fell while net worth rose: no share of the change to speak of.
        XCTAssertNil(view.tiles[4].note)
        // A month pinned is worded when it is asked for, from the amounts kept for it.
        let pinned = try XCTUnwrap(view.monthRows("2026-10"))
        XCTAssertEqual(pinned.map(\.key), ["__opening", "__market", "__rest", "__networth", "a1"])
        XCTAssertEqual(pinned.map(\.value), ["1,000.00", "-50.00", "+20.00", "970.00", "-30.00"])
        XCTAssertEqual(pinned[4].subtitle, "1,000.00 → 970.00")
        XCTAssertNil(view.monthRows("2026-08"))
        XCTAssertNil(view.performance)
        (october.market, october.otherChange) = (3_500, -6_500)
        figures.market = 7_500
        // The engine's share of the change markets made: 75.00 of 70.00, in thousandths of a percent.
        figures.marketShare = 107_143
        let up = ReportMath.netWorthView(data([september, october], opening: ["a1": 90_000], figures: figures), ctx, accounts: [])
        XCTAssertEqual(up.tiles[4].value, "+75.00")
        XCTAssertEqual(up.tiles[4].note, "107.1% of the change")
        XCTAssertEqual(up.tiles[4].tone, .positive)
    }

    /// The engine's balance sheet for `investingBudget()` over September and October 2026 with
    /// `portfolio()`: the broker's account spread over what it holds (its start not kept), the
    /// pension one line (it can't be spread), and the rest whole.
    private func investingSheet() throws -> ReportSheet {
        var sheet = ReportMath.parseSheet(try JSON.parse("""
        { "from": "2026-09", "to": "2026-10",
          "assets": [
            { "key": "chk", "accountId": "chk", "section": "cash", "part": "whole", "asOf": null, "start": 400000, "end": 500000 },
            { "key": "inv:kind:Stocks", "accountId": "inv", "section": "Stocks", "part": "kind", "asOf": "2026-10-20", "start": null, "end": 600000 },
            { "key": "inv:kind:Bonds", "accountId": "inv", "section": "Bonds", "part": "kind", "asOf": "2026-10-20", "start": null, "end": 250000 },
            { "key": "inv:kind:Other investments", "accountId": "inv", "section": "Other investments", "part": "kind", "asOf": "2026-10-20", "start": null, "end": 30000 },
            { "key": "inv:cash", "accountId": "inv", "section": "brokerCash", "part": "cash", "asOf": "2026-10-20", "start": null, "end": 100000 },
            { "key": "inv:accrued", "accountId": "inv", "section": "accruedIncome", "part": "accrued", "asOf": "2026-10-20", "start": null, "end": 5000 },
            { "key": "inv:rest", "accountId": "inv", "section": "Other investments", "part": "rest", "asOf": "2026-10-20", "start": null, "end": 15000 },
            { "key": "pen", "accountId": "pen", "section": "Other investments", "part": "whole", "asOf": null, "start": 0, "end": 100000 },
            { "key": "old", "accountId": "old", "section": "Other investments", "part": "whole", "asOf": null, "start": 0, "end": 0 },
            { "key": "house", "accountId": "house", "section": "property", "part": "whole", "asOf": null, "start": 30000000, "end": 30000000 } ],
          "debts": [ { "key": "visa", "accountId": "visa", "section": "creditCards", "part": "whole", "asOf": null, "start": 100000, "end": 200000 } ],
          "apart": [],
          "sections": {
            "assets": [ { "section": "cash", "start": 400000, "end": 500000 }, { "section": "brokerCash", "start": null, "end": 100000 },
                        { "section": "Stocks", "start": null, "end": 600000 }, { "section": "Bonds", "start": null, "end": 250000 },
                        { "section": "Other investments", "start": null, "end": 145000 }, { "section": "accruedIncome", "start": null, "end": 5000 },
                        { "section": "property", "start": 30000000, "end": 30000000 } ],
            "debts": [ { "section": "creditCards", "start": 100000, "end": 200000 } ] },
          "totals": { "assets": { "start": 31300000, "end": 31600000 }, "debts": { "start": 100000, "end": 200000 },
                      "netWorth": { "start": 31200000, "end": 31400000 } },
          "startUnknown": ["inv"], "unsplit": ["pen"], "mixed": [], "stocksAndFunds": null, "crossed": false,
          "cash": { "liquid": 600000, "budget": 500000, "broker": 100000, "other": 0, "showBroker": true,
                    "covered": { "tenths": 50, "months": 5, "moreThanTenYears": false } },
          "investments": { "start": 900000, "put": 150000, "gain": 50000, "end": 1100000,
                           "firstTracked": [ { "accountId": "pen", "joined": "2026-10-01" } ], "balances": 200000, "difference": 0 },
          "held": {}, "portfolio": null,
          "byAccount": [ { "accountId": "inv", "start": 900000, "end": 1000000, "change": 100000 } ] }
        """))
        sheet.portfolio = try portfolio()
        return sheet
    }

    func testBalanceSheetParsesTheEnginesSheet() throws {
        let sheet = try investingSheet()
        XCTAssertEqual(sheet.assets.count, 10)
        XCTAssertEqual(sheet.assets[1], ReportSheetLine(key: "inv:kind:Stocks", accountId: "inv", section: "Stocks", part: "kind", asOf: "2026-10-20", start: nil, end: 600_000))
        XCTAssertEqual(sheet.assetSections.map(\.section), ["cash", "brokerCash", "Stocks", "Bonds", "Other investments", "accruedIncome", "property"])
        XCTAssertEqual(sheet.assetSections[6], ReportSheetSection(section: "property", start: 30_000_000, end: 30_000_000))
        XCTAssertEqual([sheet.assetsStart, sheet.assetsEnd, sheet.debtsStart, sheet.debtsEnd, sheet.netStart, sheet.netEnd],
                       [31_300_000, 31_600_000, 100_000, 200_000, 31_200_000, 31_400_000])
        XCTAssertEqual([sheet.liquid, sheet.budgetCash, sheet.brokerCash, sheet.otherCash], [600_000, 500_000, 100_000, 0])
        XCTAssertTrue(sheet.showBroker)
        XCTAssertEqual(sheet.covered, ReportSheetCoverage(tenths: 50, months: 5, moreThanTenYears: false))
        XCTAssertEqual(sheet.investments, ReportSheetInvestments(start: 900_000, put: 150_000, gain: 50_000, end: 1_100_000, firstTracked: ["pen"],
                                                                 balances: 200_000, difference: 0))
        XCTAssertEqual(sheet.startUnknown, ["inv"])
        XCTAssertEqual(sheet.unsplit, ["pen"])
        XCTAssertNil(sheet.stocksAndFunds)
        // An engine with nothing to say leaves them out.
        let bare = ReportMath.parseSheet(["from": "2026-10", "to": "2026-10", "cash": ["covered": .null], "investments": .null, "portfolio": .null])
        XCTAssertNil(bare.covered)
        XCTAssertNil(bare.investments)
        XCTAssertNil(bare.portfolio)
        XCTAssertTrue(bare.assets.isEmpty && bare.held.isEmpty)
    }

    func testBalanceSheetNamesWhatIsOwnedByWhatItIsIn() throws {
        let ctx = investingBudget()
        let sheet = try investingSheet()
        // A range that ended before this month keeps the accounts' lines.
        let view = ReportMath.balanceSheetView(sheet, ctx, current: "2026-11")
        func row(_ key: String) -> ReportFigureRow? { view.statement.first { $0.key == key } }
        XCTAssertEqual(view.tiles.map(\.value), ["314,000.00", "316,000.00", "2,000.00"])
        XCTAssertEqual(view.tiles[2].note, "0.6% of assets")
        // Cash on hand counts the cash at the broker.
        XCTAssertEqual(view.cash?.figure, "6,000.00")
        XCTAssertEqual(view.cash?.rows.map(\.title), ["Budget Cash", "Broker Cash"])
        XCTAssertEqual(view.cash?.rows.map(\.value), ["5,000.00", "1,000.00"])
        XCTAssertEqual(view.cash?.footnote, "Budget cash covers 5 months of budget spending.")
        XCTAssertEqual(view.own.map(\.label), ["Cash and bank", "Cash at brokers", "Stocks", "Bonds", "Other investments", "Accrued income", "Property"])
        // The broker's account has a line in each section it has something in, each named for what it is.
        let broker = view.statement.filter { $0.key.hasPrefix("inv:") }
        XCTAssertEqual(broker.map(\.key), ["inv:cash", "inv:kind:Stocks", "inv:kind:Bonds", "inv:kind:Other investments", "inv:rest", "inv:accrued"])
        XCTAssertEqual(broker.map(\.title), ["Cash at Broker", "Broker", "Broker", "Broker", "Broker · Activity Since 2026-10-20", "Accrued income at Broker"])
        // A line whose start isn't known says only its share of what is owned, as does a section holding it.
        XCTAssertEqual(row("inv:kind:Stocks")?.subtitle, "1.9% of assets")
        XCTAssertEqual(row("s:Assets:Stocks")?.subtitle, "1.9% of assets")
        XCTAssertEqual(row("s:Assets:cash")?.title, "Cash and bank")
        // The bank's start is known, whatever isn't of the broker's cash.
        XCTAssertEqual(row("s:Assets:cash")?.subtitle, "From 4,000.00 · Change 1,000.00 · 1.6%")
        XCTAssertEqual(row("s:Assets:brokerCash")?.subtitle, "0.3% of assets")
        XCTAssertEqual(row("inv:cash")?.subtitle, "0.3% of assets")
        XCTAssertEqual(row("chk")?.subtitle, "From 4,000.00 · Change 1,000.00 · 1.6%")
        XCTAssertEqual(row("pen")?.subtitle, "From 0.00 · Change 1,000.00 · 0.3%")
        XCTAssertEqual(row("s:Assets:property")?.subtitle, "From 300,000.00 · Change 0.00 · 94.9%")
        XCTAssertEqual(row("t:Assets")?.subtitle, "From 313,000.00 · Change 3,000.00")
        XCTAssertEqual(row("t:Debts")?.subtitle, "From 1,000.00 · Change 1,000.00")
        // How the tracked investments changed is a card of its own, worded as Performance words it;
        // the pension, first tracked in these months, is its footnote.
        let change = try XCTUnwrap(view.investmentChange)
        XCTAssertEqual(change.title, "Investment Change")
        XCTAssertEqual(change.figure, "+2,000.00")
        XCTAssertEqual(change.tone, .positive)
        XCTAssertEqual(change.rows.map(\.title), ["Start", "Net Contributions", "Gain", "End"])
        XCTAssertEqual(change.rows.map(\.value), ["9,000.00", "+1,500.00", "+500.00", "11,000.00"])
        XCTAssertEqual(change.rows.map(\.tone), [.none, .none, .positive, .none])
        XCTAssertEqual(change.rows.last?.style, .total)
        XCTAssertEqual(change.footnote, "First valued in this period, with that value counted as net contributions: Pension.")
        XCTAssertFalse(view.statement.contains { $0.style == .note })
        XCTAssertEqual(view.performance, ReportPerformanceScope(from: "2026-09", to: "2026-10", accounts: ["inv", "old", "pen"]))
        XCTAssertTrue(view.help.contains("Start and change not shown by type, because what was held then isn't kept: Broker (9,000.00)."))
        XCTAssertTrue(view.help.hasSuffix("Not broken down, because what was held then isn't kept: Pension."))
        // By account: the broker's lines under it, each named for its section, its start unknown.
        let byBroker = view.byAccount.drop { $0.key != "group:inv" }.prefix(7)
        XCTAssertEqual(byBroker.map(\.title), ["Broker", "Stocks", "Bonds", "Other investments", "Cash at brokers", "Accrued income", "Other investments"])
        XCTAssertEqual(byBroker.first?.subtitle, "From 9,000.00 · Change 1,000.00 · 3.2%")
        XCTAssertNil(view.securities["IE00B4L5Y983"])

        // A difference between the balances' change and the money put in and gained is said too.
        var off = sheet
        off.investments?.balances = 220_000
        off.investments?.difference = 20_000
        XCTAssertEqual(ReportMath.balanceSheetView(off, ctx, current: "2026-11").investmentChange?.footnote,
                       "First valued in this period, with that value counted as net contributions: Pension. In the statement their balances changed by +2,200.00, a difference of +200.00.")
        // Without accounts with holdings: no card, no broker cash.
        var plain = sheet
        plain.portfolio = nil
        plain.investments = nil
        plain.showBroker = false
        let none = ReportMath.balanceSheetView(plain, ctx, current: "2026-11")
        XCTAssertNil(none.investmentChange)
        XCTAssertNil(none.performance)
        XCTAssertEqual(none.cash?.rows.map(\.title), ["Budget Cash"])
        // Where a source started telling funds from stocks, what they did together is said.
        plain.startUnknown = []
        plain.unsplit = []
        plain.stocksAndFunds = 3_124_000
        XCTAssertTrue(ReportMath.balanceSheetView(plain, ctx, current: "2026-11").help.hasSuffix("Stocks and funds together rose 31,240.00"))
        plain.stocksAndFunds = -500
        XCTAssertTrue(ReportMath.balanceSheetView(plain, ctx, current: "2026-11").help.hasSuffix("Stocks and funds together fell 5.00"))
    }

    /// Money borrowed from a broker is a line among the debts, named for the account.
    func testBalanceSheetCountsAMarginLoanAsADebt() throws {
        let ctx = investingBudget()
        var sheet = try investingSheet()
        sheet.debts.append(ReportSheetLine(key: "inv:margin", accountId: "inv", section: "linesOfCredit", part: "margin", start: nil, end: 100_000))
        sheet.debtSections.append(ReportSheetSection(section: "linesOfCredit", start: nil, end: 100_000))
        sheet.debtsEnd = 300_000
        let view = ReportMath.balanceSheetView(sheet, ctx, current: "2026-11")
        func row(_ key: String) -> ReportFigureRow? { view.statement.first { $0.key == key } }
        XCTAssertEqual(row("inv:margin")?.title, "Margin loan at Broker")
        XCTAssertEqual(row("inv:margin")?.value, "1,000.00")
        XCTAssertEqual(row("s:Debts:linesOfCredit")?.title, "Lines of credit")
        XCTAssertEqual(row("s:Debts:linesOfCredit")?.value, "1,000.00")
        XCTAssertEqual(view.owe.map(\.label), ["Credit cards", "Lines of credit"])
        // What it held at the start isn't kept, so neither is what it owed: the line says its share of what is owed.
        XCTAssertEqual(row("inv:margin")?.subtitle, "33.3% of debts")
        XCTAssertEqual(row("s:Debts:linesOfCredit")?.subtitle, "33.3% of debts")
        // Ending this month, the loan says what the cash is in.
        sheet.to = "2026-10"
        sheet.portfolio?.accounts[0].cash = [PortfolioCash(currency: "USD", amount: "200.00", value: 20_000), PortfolioCash(currency: "EUR", amount: "-1100.00", value: -120_000)]
        let now = ReportMath.balanceSheetView(sheet, ctx, current: "2026-10")
        XCTAssertEqual(now.statement.first { $0.key == "inv:margin" }?.subtitle?.components(separatedBy: "\n").first, "200.00 USD · -1,100.00 EUR")
    }

    /// Plan section 17.2: a Balance sheet ending this month lists what is held in each investment
    /// section, merged across accounts, and the cash at a broker by currency.
    func testBalanceSheetListsWhatIsHeldThisMonth() throws {
        let ctx = investingBudget()
        var sheet = try investingSheet()
        func holding(_ key: String, _ name: String, _ symbol: String, _ group: String, _ value: Int64, currency: String = "USD", instrument: String = "",
                     amount: String? = nil, accounts: [String] = ["inv"]) -> PortfolioHolding {
            PortfolioHolding(positions: accounts.map { ReportPosition(account: $0, date: "2026-10-20", value: value, currency: currency) },
                             key: key, symbol: symbol, name: name, group: group, one: "", currency: currency, value: value, cost: nil, gain: nil, rate: nil,
                             share: 0, accounts: accounts, instrument: instrument, amount: amount)
        }
        sheet.portfolio?.holdings = [
            holding("IE00B4L5Y983", "World Fund", "IWDA", "Stocks", 600_000, currency: "EUR", instrument: "ETF", amount: "5520.50"),
            holding("912810", "T 4 1/4", "T 4 1/4", "Bonds", 250_000, instrument: "Government bond", amount: "2500.00"),
            holding("X USD", "Private fund", "", "Holdings", 20_000),
            holding("Y USD", "Old note", "", "Other holdings", 10_000),
        ]
        sheet.portfolio?.accounts[0].cash = [PortfolioCash(currency: "EUR", amount: "796.50", value: 90_000), PortfolioCash(currency: "USD", amount: "100.00", value: 10_000)]
        let before = ReportMath.balanceSheetView(sheet, ctx, current: "2026-11")
        // The engine lists the holdings a section shows in place of its lines of a kind.
        sheet.held = ["Stocks": ["IE00B4L5Y983"], "Bonds": ["912810"], "Other investments": ["X USD", "Y USD"]]
        let view = ReportMath.balanceSheetView(sheet, ctx, current: "2026-10")
        func row(_ key: String) -> ReportFigureRow? { view.statement.first { $0.key == key } }

        // The holdings stand in for the broker's lines of their kinds; the sections and totals don't move.
        XCTAssertNil(row("inv:kind:Stocks"))
        XCTAssertNil(row("inv:kind:Bonds"))
        XCTAssertNil(row("inv:kind:Other investments"))
        XCTAssertEqual(row("h:0:IE00B4L5Y983")?.title, "World Fund")
        XCTAssertEqual(row("h:0:IE00B4L5Y983")?.value, "6,000.00")
        XCTAssertEqual(row("h:0:IE00B4L5Y983")?.subtitle, "ETF · IWDA · 5,520.50 EUR")
        // Its symbol is its name, and its currency is the budget's: what it is says it all.
        XCTAssertEqual(row("h:0:912810")?.subtitle, "Government bond")
        // Holdings no source gave a kind for sit in Other investments, which says what they are already.
        XCTAssertEqual(row("h:0:X USD")?.title, "Private fund")
        XCTAssertNil(row("h:0:X USD")?.subtitle)
        XCTAssertNotNil(row("h:1:Y USD"))
        // What the holdings don't explain stays one line, named for the account.
        XCTAssertNotNil(row("inv:rest"))
        XCTAssertNotNil(row("pen"))
        XCTAssertEqual(view.tiles.map(\.value), before.tiles.map(\.value))
        XCTAssertEqual(view.own, before.own)
        XCTAssertEqual(row("s:Assets:Stocks")?.value, "6,000.00")
        // The cash at the broker says what it is in, over its share.
        XCTAssertEqual(row("inv:cash")?.subtitle, "796.50 EUR · 100.00 USD\n0.3% of assets")
        XCTAssertEqual(before.statement.first { $0.key == "inv:cash" }?.subtitle, "0.3% of assets")
        // Each section's holdings are one list in the statement, which folds when it is long.
        let runs = ReportMath.foldRuns(view.statement)
        XCTAssertEqual(runs.filter(\.folds).map { $0.rows.map(\.key) }, [["h:0:IE00B4L5Y983"], ["h:0:912810"], ["h:0:X USD", "h:1:Y USD"]])
        XCTAssertEqual(runs.flatMap(\.rows).map(\.key), view.statement.map(\.key))
        XCTAssertTrue(ReportMath.foldRuns(before.statement).allSatisfy { !$0.folds })
        // By account, the broker's holdings stand in for its lines of their kinds; ending this month, each is a security to open.
        let byBroker = view.byAccount.drop { $0.key != "group:inv" }.prefix(7).map(\.title)
        XCTAssertEqual(byBroker, ["Broker", "World Fund", "T 4 1/4", "Private fund", "Old note", "Cash at brokers", "Accrued income"])
        XCTAssertNotNil(view.securities["IE00B4L5Y983"])

        // Ten holdings of one kind fold to six; with another account holding investments, each names its accounts.
        var many = sheet
        many.portfolio?.holdings = (0..<10).map { holding("S\($0)", "Share \($0)", "S\($0)", "Stocks", 60_000) } + Array(sheet.portfolio!.holdings.dropFirst())
            + [holding("P", "Pension fund", "", "Funds", 100_000, accounts: ["pen"])]
        many.held["Stocks"] = (0..<10).map { "S\($0)" }
        let long = ReportMath.balanceSheetView(many, ctx, current: "2026-10")
        let stocks = ReportMath.foldRuns(long.statement).filter(\.folds).first
        XCTAssertEqual(stocks?.rows.count, 10)
        XCTAssertTrue(ReportMath.folds(stocks?.rows.count ?? 0))
        XCTAssertEqual(ReportMath.folded(stocks?.rows ?? [], open: false).count, 6)
        XCTAssertEqual(long.statement.first { $0.key == "h:0:S0" }?.subtitle, "S0 · Broker")
        XCTAssertEqual(long.statement.first { $0.key == "h:0:912810" }?.subtitle, "Government bond · Broker")
    }

    /// Plan section 17.2: amounts in their own currency, and what a holding is, in words.
    func testOwnCurrencyAmountsAndInstrumentNames() {
        XCTAssertEqual(HoldingsPage.ownText("61476.00", code: "USD"), "61,476.00 USD")
        // The engine writes each currency's usual decimals, and they are kept as written.
        XCTAssertEqual(HoldingsPage.ownText("-1234567.50", code: "EUR"), "-1,234,567.50 EUR")
        XCTAssertEqual(Investments.cashLine(["amount": "1.255", "currency": "KWD"]), "1.255 KWD")
        XCTAssertEqual(HoldingsPage.ownText("1.250", code: "KWD"), "1.250 KWD")
        XCTAssertEqual(HoldingsPage.ownText("150000", code: "JPY"), "150,000 JPY")
        // A symbol shows where it adds to the title and is short enough to read, as on the Holdings page.
        XCTAssertEqual(ReportMath.shownSymbol("IWDA", title: "World Fund"), "IWDA")
        XCTAssertNil(ReportMath.shownSymbol("T 4 1/4", title: "T 4 1/4"))
        XCTAssertNil(ReportMath.shownSymbol("", title: "World Fund"))
        XCTAssertEqual(ReportMath.shownSymbol("ABCDEFGHIJKL", title: "x"), "ABCDEFGHIJKL")
        XCTAssertNil(ReportMath.shownSymbol("AAPL  261218C00250000", title: "AAPL 18DEC26 250 C"))
        XCTAssertEqual(HoldingsPage.ownText("n/a", code: "USD"), "n/a USD")
        // Only where the currency isn't the budget's, and only where it's known.
        XCTAssertEqual(HoldingsPage.ownAmount("796.50", code: "EUR", budget: "USD"), "796.50 EUR")
        XCTAssertNil(HoldingsPage.ownAmount("796.50", code: "usd", budget: "USD"))
        XCTAssertNil(HoldingsPage.ownAmount(nil, code: "EUR", budget: "USD"))
        XCTAssertNil(HoldingsPage.ownAmount("", code: "EUR", budget: "USD"))
        XCTAssertNil(ReportMath.cashByCurrency([PortfolioCash(currency: "USD", amount: "10.00", value: 1_000)], currency: "USD"))
        XCTAssertEqual(ReportMath.cashByCurrency([PortfolioCash(currency: "EUR", amount: nil, value: 9_000), PortfolioCash(currency: "USD", amount: "10.00", value: 1_000)],
                                                 currency: "USD"), "90.00 · 10.00 USD")
        XCTAssertEqual(["ETF", "Exchange-traded note", "REIT", "Depositary receipt", "Preferred share", "Right", "Closed-end fund", "Treasury bill",
                        "Government bond", "Corporate bond", "Call option", "Put option"].map { HoldingsPage.instrumentName($0) },
                       ["ETF", "Exchange-traded note", "REIT", "Depositary receipt", "Preferred share", "Right", "Closed-end fund", "Treasury bill",
                        "Government bond", "Corporate bond", "Call option", "Put option"])
        // The rest are the kinds' singulars, as before.
        XCTAssertEqual(["Stock", "Fund", "Option", "Crypto", "Other"].map { HoldingsPage.instrumentName($0) }, ["Stock", "Fund", "Option", "Crypto", "Other"])
    }

    /// Plan section 17.2: a Holdings page row says what the holding is, where it said its kind.
    func testHoldingsPageRowsSayWhatEachHoldingIs() throws {
        let page = try JSON.parse("""
        { "total": 1709930, "currency": "EUR", "cash": [{"currency": "USD", "value": 5000}], "accrued": 100, "holdings": [
          { "symbol": "VWRA", "name": "World", "quantity": "120.5", "price": "141.9087", "currency": "USD", "value": 1709930, "group": "Stocks",
            "one": "Stock", "instrument": "ETF", "amount": "17099.00" },
          { "symbol": "AAPL", "name": "Apple", "quantity": "10", "price": "250", "currency": "USD", "value": 250000, "group": "Stocks", "one": "Stock" },
          { "symbol": "X", "name": "Thing", "quantity": "1", "price": "1", "currency": "USD", "value": 100, "group": "Holdings" } ] }
        """)
        let model = HoldingsPage.model(page, period: "1y", sort: "value", currency: "USD")
        XCTAssertEqual(model.others.filter { $0.matches("EUR", grouping: "currency") }.map(\.id), ["accrued"])
        XCTAssertEqual(model.others.filter { $0.matches("Cash", grouping: "type") }.map(\.id), ["cash:USD"])
        XCTAssertTrue(model.others.filter { $0.matches("Stocks", grouping: "kind") }.isEmpty)
        XCTAssertEqual(model.holdings.map(\.line), ["ETF · VWRA · 120.5 × 141.9087 USD", "Stock · AAPL · 10 × 250 USD", "X · 1 × 1 USD"])
    }

    /// A Holdings page's shares and what it earned and was charged are the engine's, shown as they come.
    func testHoldingsPageSharesAndEarningsAreTheEngines() throws {
        let page = try JSON.parse("""
        { "total": 1000000, "currency": "USD", "positive": 1000000, "cashShare": 0.25, "accruedShare": null, "accrued": -100,
          "totals": { "cash": 250000, "byKind": [ { "key": "Cash", "value": 250000, "positive": 250000, "share": 0.25 } ] },
          "earned": { "from": "2025-12", "to": "2026-11", "dividends": 3000, "interest": 500, "tax": -450, "fees": -100, "other": 0,
                      "commissions": { "from": "2026-01-01", "to": "2026-11-30", "amount": -200 },
                      "income": 3500, "costs": -750, "incomeShare": 0.0035, "costsShare": -0.00075 } }
        """)
        let model = HoldingsPage.model(page, period: "all", sort: "value", currency: "USD")
        XCTAssertEqual(model.holdStats.first { $0.label == "Cash" }?.note, "25% of the account")
        // Accrued below zero has no share of the account.
        XCTAssertNotNil(model.others.first { $0.id == "accrued" })
        XCTAssertNil(model.others.first { $0.id == "accrued" }?.share)
        XCTAssertEqual(model.incomeStats.map(\.value), [Investments.signed(3_500, "USD"), Investments.signed(-750, "USD")])
        XCTAssertEqual(model.incomeStats.map(\.note), ["0.4% of the account", "0.1% of the account"])
        // With nothing above zero the engine gives no shares, and none are shown.
        let empty = HoldingsPage.model(try JSON.parse(#"{"total": 0, "totals": {"cash": 0}, "earned": {"income": 0, "costs": -100, "incomeShare": null, "costsShare": null}}"#),
                                       period: "all", sort: "value", currency: "USD")
        XCTAssertNil(empty.holdStats.first { $0.label == "Cash" }?.note)
        XCTAssertEqual(empty.incomeStats.map(\.note), [nil, nil])
    }

    func testPinsCountOnlyWhileAmongTheChartsKeys() {
        let months = ["2026-08", "2026-09", "2026-10"]
        XCTAssertEqual(ReportMath.validPin("2026-09", in: months), "2026-09")
        // A shorter range, or a forecast of fewer days, that leaves the point out shows the whole range.
        XCTAssertNil(ReportMath.validPin("2026-07", in: months))
        XCTAssertNil(ReportMath.validPin(nil, in: months))
        XCTAssertNil(ReportMath.validPin("2026-09", in: []))
    }

    func testWealthReportsLinkToPerformanceForTheAccountsTheyCount() throws {
        let ctx = investingBudget()
        let held = try portfolio()
        let report = data([month("2026-09", accounts: ["inv": 1_000_000]), month("2026-10", accounts: ["inv": 1_000_000, "pen": 100_000])])
        let view = ReportMath.netWorthView(report, ctx, accounts: [], portfolio: held)
        // The accounts counted, and the one nothing keeps up to date, so the page can say why.
        XCTAssertEqual(view.performance, ReportPerformanceScope(from: "2026-09", to: "2026-10", accounts: ["inv", "old", "pen"]))
        XCTAssertEqual(ReportMath.wealthAccounts(nil, chosen: []), [""])
    }

    func testScopedSecuritySummaryUsesPositionCostsAndTheOriginalBasis() throws {
        var p = try portfolio()
        let key = p.holdings[0].key
        p.allocation.positiveTotal = 1_000_000
        // Each position's return and share as the engine gives them.
        p.holdings[0].positions = [
            ReportPosition(account: "inv", date: today, value: 400_000, currency: "USD", amount: nil, cost: nil, gain: nil, rate: nil, share: 0.4),
            ReportPosition(account: "pen", date: today, value: 200_000, currency: "USD", amount: nil, cost: 160_000, gain: 40_000, rate: 0.25, share: 0.2),
        ]
        p.income.byHolding = [PortfolioIncomeHolding(payments: [
            ReportPayment(account: "pen", month: "2026-09", dividends: 500, tax: 0),
            ReportPayment(account: "inv", month: "2026-10", dividends: 300, tax: -20)
        ], key: key, symbol: "IWDA", name: "World Fund", dividends: 800, tax: -20, value: nil, yieldRate: nil)]
        let model = ReportMath.allocationView(p, investingBudget(), today: today)
        let detail = try XCTUnwrap(model.securities[key])
        let rows = detail.summary(for: ["pen"])
        XCTAssertEqual(rows.map(\.key), ["value", "weight", "cost", "gain", "rate"])
        XCTAssertEqual(rows.map(\.value), ["2,000.00", "20.0%", "1,600.00", "+400.00", "+25.0%"])
        // One account's are the engine's, as it gives them.
        p.holdings[0].positions[1].rate = 0.3
        p.holdings[0].positions[1].share = 0.21
        let engine = try XCTUnwrap(ReportMath.allocationView(p, investingBudget(), today: today).securities[key]).summary(for: ["pen"])
        XCTAssertEqual(engine.map(\.value), ["2,000.00", "21.0%", "1,600.00", "+400.00", "+30.0%"])
        XCTAssertEqual(detail.summary(for: ["inv", "pen"]).map(\.key), ["value", "weight", "coverage"])
        XCTAssertEqual(detail.summary(for: ["inv"]).map(\.key), ["value", "weight", "coverage"])
        XCTAssertTrue(detail.summary(for: ["old"]).isEmpty)
        XCTAssertEqual(detail.summary(for: nil), detail.rows)
        XCTAssertNil(detail.payments.first?.subtitle)
        XCTAssertEqual(detail.payments.last?.subtitle, "Tax Withheld -0.20")
    }

    func testLegacyHoldingUsesMembershipAndKeepsCombinedFiguresLabelled() throws {
        var p = try portfolio()
        p.holdings[0].symbol = ""
        let view = ReportMath.allocationView(p, investingBudget(), today: today)
        let fund = try XCTUnwrap(view.securities[p.holdings[0].key])
        XCTAssertTrue(fund.isHeld(in: ["pen"]))
        XCTAssertTrue(fund.isHeld(in: ["inv", "old"]))
        XCTAssertFalse(fund.isHeld(in: ["old"]))
        XCTAssertEqual(fund.summary(for: ["pen"]), fund.rows)
        XCTAssertEqual(fund.rows.first?.title, "Stock")
        XCTAssertTrue(fund.rows.first?.subtitle?.contains("Broker") == true)
        XCTAssertTrue(fund.rows.first?.subtitle?.contains("Pension") == true)
        XCTAssertTrue(fund.summary(for: ["old"]).isEmpty)

        let page: JSON = ["holdings": [["name": "World", "symbol": "", "instrument": "ETF", "value": 123]]]
        let model = HoldingsPage.model(page, period: "1y", sort: "value", currency: "USD")
        XCTAssertEqual(model.holdings.first?.detail?.rows.first?.title, "ETF")
    }

    func testPortfolioCacheAndRequestUseTheSameDay() {
        let key = ReportKey(version: 1, today: "2026-11-16", from: "2026-01", to: "2026-11",
                            accounts: ["inv", "pen"], categories: [], attempt: 0, wealthAccounts: ["inv"])
        var next = key
        next.today = "2026-11-17"
        XCTAssertNotEqual(key, next)
        XCTAssertEqual(next.portfolioFilter.text("today"), next.today)
        XCTAssertEqual(key.portfolioFilter.text("today"), key.today)
        XCTAssertEqual(key.portfolioFilter["accountIds"], ["inv"])
    }

    private func reportFixture(_ name: String) throws -> JSON {
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: name, withExtension: "json"))
        return try JSON.parse(Data(contentsOf: url))
    }

    func testSharedInvestmentReport() throws {
        let source = try reportFixture("investments-report")
        let expected = ReportMath.parsePortfolio(try reportFixture("investments-report-expected"))
        let day = "2026-11-17"
        let ctx = ReportMath.parseBudget(source["budget"], today: day)
        let raw = try NativeCore.engine("investmentsReport", budget: source["budget"], params: source["filter"])
        var p = ReportMath.parsePortfolio(raw)
        XCTAssertEqual(p.allocation.components, expected.allocation.components)
        XCTAssertEqual(p.allocation.byInstrument, expected.allocation.byInstrument)
        XCTAssertEqual(p.allocation.reconcile, expected.allocation.reconcile)
        // The figures the reports show as the engine works them out: Allocation's kinds and Cash share, the
        // balance's difference, each month's money put in and gain so far, and the income totals.
        XCTAssertEqual(p.allocation.kinds, expected.allocation.kinds)
        XCTAssertEqual(p.allocation.kinds.first?.key, "Funds")
        XCTAssertEqual(p.allocation.cashShare, expected.allocation.cashShare)
        XCTAssertNotNil(p.allocation.cashShare)
        XCTAssertEqual(p.allocation.difference, 20_000)
        XCTAssertEqual(p.months.map(\.putIn), expected.months.map(\.putIn))
        XCTAssertEqual(p.months.map(\.cumulativeGain), expected.months.map(\.cumulativeGain))
        XCTAssertEqual(p.months.last?.cumulativeGain, p.months.map(\.gain).reduce(0, +))
        XCTAssertEqual(p.income.months, expected.income.months)
        XCTAssertEqual(p.income.byAccount, expected.income.byAccount)
        XCTAssertEqual([p.income.earned, p.income.costs, p.income.net], [expected.income.earned, expected.income.costs, expected.income.net])
        XCTAssertEqual(p.income.commissionsByMonth, expected.income.commissionsByMonth)
        XCTAssertEqual(p.income.net, p.income.months.map(\.net).reduce(0, +))
        XCTAssertEqual(p.allocation.balanceOn, day)
        XCTAssertEqual(p.allocation.positiveTotal, 10_407_000)
        XCTAssertEqual(p.allocation.net, 10_357_000)
        XCTAssertEqual(p.allocation.balance, 10_377_000)
        XCTAssertEqual(p.accounts.first { $0.accountId == "euro" }?.endParts?.moved, 20_000)
        let view = ReportMath.allocationView(p, ctx, today: day)
        XCTAssertEqual(view.byAccount.amounts["broker"], 5_300_000)
        XCTAssertEqual(view.byKind.rows.map(\.key), p.allocation.kinds.map(\.key))
        // Every ring in the engine's order.
        XCTAssertEqual(view.byType?.rows.map(\.key), p.allocation.byInstrument.map(\.key))
        XCTAssertEqual(view.byAccount.rows.map(\.key), p.allocation.byAccount.map(\.key))
        XCTAssertEqual(view.byCurrency.rows.map(\.key), p.allocation.byCurrency.map(\.key))
        // Every holding is under a key of each ring, so picking a slice lists it.
        for (by, ring) in [("kind", view.byKind), ("type", try XCTUnwrap(view.byType)), ("currency", view.byCurrency)] {
            let keys = Set(ring.rows.map(\.key))
            for holding in p.holdings {
                let detail = try XCTUnwrap(view.securities[holding.key])
                XCTAssertTrue(keys.contains(ReportMath.allocationKey(by, kind: detail.kind, instrument: detail.instrument, currency: detail.currency)), "\(holding.key) by \(by)")
            }
        }
        XCTAssertTrue(view.byType?.rows.first { $0.key == "ETF" }?.note?.contains("Funds") == true)
        XCTAssertEqual(view.reconciliation.count, 2)
        XCTAssertTrue(view.reconciliation.last?.contains("+200.00") == true)

        // The balance sheet over the same filter: the engine's lines, named and drawn by the app.
        let read = ReportMath.parseSheet(try NativeCore.engine("balanceSheet", budget: source["budget"], params: source["filter"]))
        let sheet = ReportMath.balanceSheetView(read, ctx, current: "2026-11")
        let options = try XCTUnwrap(sheet.statement.first { $0.key == "s:Assets:Options" })
        XCTAssertLessThan(try XCTUnwrap(options.bar), 0)
        XCTAssertGreaterThan(options.barOrigin, 0)
        XCTAssertLessThan(options.barOrigin, 0.5)
        XCTAssertTrue(sheet.investmentChange?.footnote?.hasPrefix("First valued in this period") == true)
        XCTAssertTrue(sheet.help.contains("Stocks and funds together rose 31,240.00"))
        XCTAssertEqual(sheet.tiles[1].value, Money.format(read.assetsEnd, currency: "USD"))
        // Each section's figure is the engine's, and so is the order.
        XCTAssertEqual(sheet.statement.filter { $0.key.hasPrefix("s:Assets:") }.map(\.key), read.assetSections.map { "s:Assets:" + $0.section })
        // An instrument's share of its kind is the engine's.
        XCTAssertEqual(p.allocation.byInstrument.compactMap(\.parentShare), expected.allocation.byInstrument.compactMap(\.parentShare))
        XCTAssertFalse(p.allocation.byInstrument.compactMap(\.parentShare).isEmpty)
        // A position's return and share are the engine's.
        let positions = p.holdings.flatMap(\.positions)
        XCTAssertEqual(positions.map(\.rate), expected.holdings.flatMap(\.positions).map(\.rate))
        XCTAssertEqual(positions.map(\.share), expected.holdings.flatMap(\.positions).map(\.share))

        p.holdings = []
        let noPositions = ReportMath.allocationView(p, ctx, today: day)
        XCTAssertTrue(noPositions.holdings.isEmpty)
        XCTAssertEqual(noPositions.reconciliation, view.reconciliation)

        // Only a short option: nothing above zero, so no slices and no shares.
        p.allocation.kinds = [PortfolioPart(key: "Options", value: -50_000, share: 0)]
        p.allocation.cashShare = nil
        p.allocation.positiveTotal = 0
        p.allocation.total = 0
        p.allocation.net = -50_000
        p.allocation.largestShare = 0
        p.allocation.topFiveShare = 0
        let shorts = ReportMath.allocationView(p, ctx, today: day)
        XCTAssertTrue(shorts.byKind.slices.isEmpty)
        XCTAssertEqual(shorts.byKind.rows.first?.valueText, "-500.00")
        XCTAssertEqual(shorts.tiles[1...3].map(\.value), ["—", "—", "—"])
    }

    func testLegacyInvestmentReport() throws {
        let source = try reportFixture("investments-report-legacy")
        let day = "2026-11-17"
        var filter = source["filter"]
        filter["today"] = .string(day)
        let ctx = ReportMath.parseBudget(source["budget"], today: day)
        var raw = try NativeCore.engine("investmentsReport", budget: source["budget"], params: filter)
        // Older engines omitted both the instrument breakdown and the per-month rates.
        raw["allocation"]["byInstrument"] = []
        raw["allocation"]["components"] = []
        var p = ReportMath.parsePortfolio(raw)
        XCTAssertEqual(p.accounts.first?.startParts?.funds, false)
        XCTAssertEqual(p.accounts.first?.endParts?.funds, true)
        for i in p.months.indices { p.months[i].rate = nil }
        let view = ReportMath.allocationView(p, ctx, today: day)
        XCTAssertNil(view.byType)
        XCTAssertFalse(view.byKind.rows.isEmpty)
        XCTAssertNil(ReportMath.performanceView(p, ctx, today: day).returns)
    }

    func testSignedSheetScaleAndRepeatedPayouts() throws {
        XCTAssertEqual(ReportSheetScale([-25, 100]).zero, 0.2, accuracy: 0.0001)
        XCTAssertEqual(ReportSheetScale([-25]).zero, 1)
        XCTAssertEqual(ReportSheetScale([100]).zero, 0)
        XCTAssertEqual(ReportSheetScale([0]).span, 1)
        var p = ReportMath.parsePortfolio(try reportFixture("investments-report-expected"))
        let i = try XCTUnwrap(p.income.byHolding.firstIndex { !$0.payments.isEmpty && $0.value != nil })
        let key = p.income.byHolding[i].key
        var payment = try XCTUnwrap(p.income.byHolding[i].payments.first)
        payment.tax = 0
        p.income.byHolding[i].payments = [payment, payment]
        let rows = try XCTUnwrap(ReportMath.allocationView(p, investingBudget(), today: today).securities[key]?.payments)
        XCTAssertEqual(Set(rows.map(\.key)).count, 2)
        XCTAssertTrue(rows.allSatisfy { $0.subtitle == nil })
    }

    func testMixedCurrencyKeepsItsPositiveShareEvenWhenNetIsZero() throws {
        var p = try portfolio()
        p.allocation.positiveTotal = 1_000_000
        // USD: 2,000.00 of cash and a short put worth -2,000.00, as the engine adds them up.
        p.allocation.byCurrency = [PortfolioPart(key: "EUR", value: 800_000, share: 0.8, positive: 800_000),
                                   PortfolioPart(key: "USD", value: 0, share: 0.2, positive: 200_000)]
        let ring = ReportMath.allocationView(p, investingBudget(), today: today).byCurrency
        let usd = try XCTUnwrap(ring.rows.first { $0.key == "USD" })
        XCTAssertEqual(usd.detail, "20%")
        XCTAssertEqual(usd.valueText, "0.00")
        XCTAssertEqual(ring.slices.first { $0.key == "USD" }?.value, 200_000)
    }

    func testAllocationPicksListTheHoldingsOfTheirSlice() throws {
        let ctx = investingBudget()
        var held = try portfolio()
        // The bond came with no kind a source named and no instrument.
        held.holdings[1].group = "Other holdings"
        held.holdings[1].instrument = ""
        held.holdings[0].instrument = "ETF"
        // The engine's parts for them: the kind no source named is one part, Other investments, among the kinds.
        held.allocation.kinds = [PortfolioPart(key: "Stocks", value: 600_000, share: 0.71, positive: 600_000),
                                 PortfolioPart(key: ReportMath.otherInvestmentsKey, value: 250_000, share: 0.29, positive: 250_000)]
        held.allocation.byInstrument = [PortfolioPart(key: "ETF", parent: "Stocks", value: 600_000, share: 0.71, positive: 600_000),
                                        PortfolioPart(key: "Other holdings", parent: "Other holdings", value: 250_000, share: 0.29, positive: 250_000)]
        held.allocation.byCurrency = [PortfolioPart(key: "USD", value: 850_000, share: 1, positive: 850_000)]
        let view = ReportMath.allocationView(held, ctx, today: today)
        for (by, ring) in [("kind", view.byKind), ("type", try XCTUnwrap(view.byType)), ("currency", view.byCurrency)] {
            let keys = Set(ring.rows.map(\.key))
            for holding in held.holdings {
                let detail = try XCTUnwrap(view.securities[holding.key])
                let key = ReportMath.allocationKey(by, kind: detail.kind, instrument: detail.instrument, currency: detail.currency)
                XCTAssertTrue(keys.contains(key), "\(holding.symbol) is under \(key), not among the \(by) ring's \(keys)")
            }
        }
        XCTAssertEqual(ReportMath.allocationKey("kind", kind: "Other holdings", instrument: "", currency: "USD"), "Other investments")
        XCTAssertEqual(ReportMath.allocationKey("kind", kind: "Holdings", instrument: "", currency: "USD"), "Other investments")
        XCTAssertEqual(view.byKind.rows.first { $0.key == ReportMath.otherInvestmentsKey }?.label, "Other investments")
        // Its positions' values by account, to add up the ones picked.
        XCTAssertEqual(view.securities["IE00B4L5Y983"]?.values, [:])
        XCTAssertEqual(view.currency, ctx.currency)
    }

    func testPerformancePinPreservesFullPeriodAndDoesNotInventRates() throws {
        let ctx = investingBudget()
        var held = try portfolio()
        let original = ReportMath.performanceView(held, ctx, today: today)
        let month = held.months[0].month
        let account = try XCTUnwrap(held.months[0].byAccount.entries.first)
        held.months[0].split = [account.key: ReportMonthSplit(start: account.value - 20_000, put: 50_000, gain: -30_000)]
        held.months[0].rate = nil
        let view = ReportMath.performanceView(held, ctx, today: today)
        XCTAssertEqual(view.tiles, original.tiles)
        XCTAssertEqual(view.accounts, original.accounts)
        XCTAssertEqual(view.monthRows(month)?.first?.key, account.key)
        XCTAssertTrue(view.monthRows(month)?.first?.subtitle?.contains("-300.00") == true)
        XCTAssertNil(view.returns?.series.first?.values[0])
        XCTAssertTrue(original.splits.isEmpty)
        XCTAssertNil(original.monthRows(month))
    }

    func testInvestmentsReportsAreBuiltFromThePortfolio() throws {
        let ctx = investingBudget()
        let held = try portfolio()
        guard case .performance(let performance)? = ReportMath.investmentsView("performance", held, ctx, today: today) else {
            return XCTFail("No performance report")
        }
        XCTAssertEqual(performance.tiles.map(\.label), ["Current Value", "Gain", "Total Return", "Net Contributions"])
        XCTAssertEqual(performance.tiles.map(\.value), ["11,000.00", "+500.00", "+5.0%", "+1,500.00"])
        XCTAssertNil(performance.tiles[2].note)
        // Each month's value by account, under the money put in: the gap between them is the gain so far.
        XCTAssertEqual(performance.value.series.map(\.label), ["Broker", "Pension"])
        XCTAssertEqual(performance.value.series[1].values, [0, 100_000])
        XCTAssertEqual(performance.value.line?.values, [980_000, 1_050_000])
        XCTAssertEqual(performance.valueLegend.map(\.label), ["Broker", "Pension", "Net Contributions"])
        XCTAssertEqual(performance.gain.series.map(\.values), [[20_000, 30_000], [0, 0]])
        XCTAssertEqual(performance.gainNote, "Valued only when updated, so a gain shows in the month of the next update: Pension.")
        XCTAssertEqual(performance.accounts.map(\.title), ["Broker", "Pension"])
        XCTAssertEqual(performance.accounts.map(\.value), ["10,000.00", "1,000.00"])
        XCTAssertEqual(performance.accounts.map(\.subtitle), ["Gain +400.00 · Return +4.3%", "Gain +100.00 · Return —"])
        XCTAssertEqual(performance.details["inv"]?.map(\.title), ["Kept up to date by", "Start", "Net Contributions", "Gain", "End"])
        XCTAssertEqual(performance.details["inv"]?.map(\.value), ["Interactive Brokers", "9,000.00", "+600.00", "+400.00", "10,000.00"])
        XCTAssertEqual(performance.notes.count, 3)
        XCTAssertTrue(performance.notes[0].hasPrefix("Broker: On 2 days the value jumped"))
        XCTAssertEqual(performance.notes[1], "Pension: Prices from 2026-10-01 · These prices are a few days old.")
        XCTAssertTrue(performance.notes[2].hasPrefix("Not counted here, because nothing keeps them up to date: Old fund."))
        var longer = held
        longer.total.yearly = 0.031
        XCTAssertEqual(ReportMath.performanceView(longer, ctx, today: today).tiles[2].note, "+3.1% annualized")

        guard case .allocation(let allocation)? = ReportMath.investmentsView("allocation", held, ctx, today: today) else {
            return XCTFail("No allocation report")
        }
        XCTAssertEqual(allocation.tiles.map(\.label), ["Holdings", "Top Holding", "Top 5 Holdings", "Cash", "Unrealized Gain"])
        XCTAssertEqual(allocation.tiles.map(\.value), ["3", "55%", "80%", "9%", "+800.00"])
        XCTAssertEqual(allocation.tiles[1].note, "World Fund")
        XCTAssertEqual(allocation.tiles[4].note, "Return on Cost +10.0%")
        XCTAssertEqual(allocation.asOf, "Prices from 2026-10-01")
        // Each way of splitting is ranked, largest first.
        XCTAssertEqual(allocation.byKind.rows.map(\.label), ["Stocks", "Bonds", "Other investments", "Cash", "Accrued"])
        XCTAssertEqual(allocation.byKind.rows.prefix(3).map(\.detail), ["55%", "23%", "13%"])
        XCTAssertEqual(allocation.byKind.slices.map(\.color), [0, 1, 2, 3, 4])
        XCTAssertEqual(allocation.byAccount.rows.map(\.label), ["Broker", "Pension"])
        XCTAssertEqual(allocation.byCurrency.rows.map(\.label), ["USD"])
        // A holding in two accounts is one row naming both.
        XCTAssertEqual(allocation.holdings.map(\.title), ["World Fund", "Treasury"])
        // An engine before plan section 17 names the kind's singular, then the symbol where it isn't the name.
        XCTAssertEqual(allocation.holdings[0].subtitle, "Stock · IWDA · Broker, Pension · Weight 55% · Unrealized Gain +800.00 · Return on Cost +15.4%")
        XCTAssertEqual(allocation.holdings[1].subtitle, "Bond · T 4 1/4 · Broker · Weight 23%")
        XCTAssertTrue(allocation.byCurrency.rows.allSatisfy { $0.note == nil })
        XCTAssertEqual(allocation.notes, ["Broker: Prices from 2026-10-20", "Pension: Prices from 2026-10-01 · These prices are a few days old."])
        // Holdings no source gave a kind for are one part (the engine's), called what the balance sheet calls them.
        XCTAssertEqual(allocation.byKind.rows[2].key, ReportMath.otherInvestmentsKey)
        XCTAssertEqual(allocation.byKind.rows[2].valueText, "1,450.00")
        var unnamed = held
        unnamed.holdings[1].group = "Holdings"
        unnamed.holdings[1].one = ""
        let merged = ReportMath.allocationView(unnamed, ctx, today: today)
        XCTAssertEqual(merged.holdings[1].subtitle, "Other investments · T 4 1/4 · Broker · Weight 23%")
        // The Cash tile is the engine's share; with nothing above zero there is none.
        var noCash = held
        noCash.allocation.cashShare = nil
        XCTAssertEqual(ReportMath.allocationView(noCash, ctx, today: today).tiles[3].value, "—")

        // What each holding is, and its worth in its own currency where that isn't the budget's; a
        // currency's own amount under it, likewise.
        var named = held
        named.holdings[0].instrument = "ETF"
        named.holdings[0].currency = "EUR"
        named.holdings[0].amount = "5520.50"
        named.holdings[1].instrument = "Government bond"
        named.holdings[1].amount = "2500.00"
        // In the engine's order, which the ring keeps.
        named.allocation.byCurrency = [PortfolioPart(key: "USD", value: 1_000_000, share: 0.91, amount: "10000.00", positive: 1_000_000),
                                       PortfolioPart(key: "EUR", value: 100_000, share: 0.09, amount: "920.40", positive: 100_000),
                                       PortfolioPart(key: "GBP", value: 1_000, share: 0.001, positive: 1_000)]
        let instruments = ReportMath.allocationView(named, ctx, today: today)
        XCTAssertEqual(instruments.holdings[0].subtitle, "ETF · IWDA · 5,520.50 EUR · Broker, Pension · Weight 55% · Unrealized Gain +800.00 · Return on Cost +15.4%")
        XCTAssertEqual(instruments.holdings[1].subtitle, "Government bond · T 4 1/4 · Broker · Weight 23%")
        XCTAssertEqual(instruments.byCurrency.rows.map(\.label), ["USD", "EUR", "GBP"])
        XCTAssertEqual(instruments.byCurrency.rows.map(\.note), [nil, "920.40 EUR", nil])

        guard case .investmentIncome(let income)? = ReportMath.investmentsView("investmentIncome", held, ctx, today: today) else {
            return XCTFail("No income report")
        }
        XCTAssertEqual(income.tiles.map(\.label), ["Dividends & Interest", "Fees, Tax & Commissions", "Net", "Income Yield"])
        // A statement's commissions as one figure are shown beside the totals, not counted in them (its dates are the statement's).
        XCTAssertEqual(income.tiles.map(\.value), ["+42.00", "-6.50", "+35.50", "0.4%"])
        XCTAssertTrue(income.reporting)
        XCTAssertEqual(income.chart?.series.map(\.label), ["Dividends", "Interest", "Tax Withheld", "Account Fees"])
        XCTAssertEqual(income.months.map(\.value), ["+29.50", "+6.00"])
        XCTAssertEqual(income.months[0].subtitle, "Dividends +30.00 · Interest +5.00 · Tax Withheld -4.50 · Account Fees -1.00")
        XCTAssertEqual(income.lines.map(\.title), ["Dividends", "Interest", "Tax Withheld", "Account Fees", "Trade Commissions", "Net"])
        XCTAssertEqual(income.lines[4].subtitle, "Broker · 2025-10-21 to 2026-10-20")
        XCTAssertEqual(income.lines.last?.value, "+35.50")
        XCTAssertEqual(income.note, "No income or costs reported: Pension.")
        // One account reporting is the totals already; with two, each has its row, and the rows add up to the tiles.
        XCTAssertTrue(income.accounts.isEmpty)
        var two = held
        two.income.byAccount.append(PortfolioIncomeAccount(accountId: "pen", dividends: 500, interest: 0, tax: -75, fees: 0, other: 0,
                                                           earned: 500, costs: -75, net: 425))
        two.income.dividends += 500
        two.income.tax -= 75
        (two.income.earned, two.income.costs, two.income.net) = (4_700, -725, 3_975)
        let byAccount = ReportMath.investmentIncomeView(two, ctx)
        XCTAssertEqual(byAccount.accounts.map(\.title), ["Broker", "Pension"])
        // Each account's own figures, as the engine adds them up: -6.50 and -0.75 are the tile's -7.25.
        XCTAssertEqual(byAccount.accounts.map(\.value), ["+35.50", "+4.25"])
        XCTAssertEqual(byAccount.accounts.map(\.subtitle), ["Dividends & Interest +42.00 · Fees, Tax & Commissions -6.50",
                                                            "Dividends & Interest +5.00 · Fees, Tax & Commissions -0.75"])
        XCTAssertEqual(byAccount.tiles.prefix(3).map(\.value), ["+47.00", "-7.25", "+39.75"])

        // With trades on record, what they realized is under the gain, and their commissions are a
        // series and a line of their own, counted with the statement totals of the accounts still listed.
        XCTAssertNil(performance.tiles[1].note)
        XCTAssertTrue(income.holdings.isEmpty)
        var traded = held
        traded.total.realised = 1_200
        XCTAssertEqual(ReportMath.performanceView(traded, ctx, today: today).tiles[1].note, "Realized +12.00")
        traded.income.months[1].commissions = -420
        (traded.income.months[1].costs, traded.income.months[1].net) = (-520, 180)
        (traded.income.commissionsByMonth, traded.income.costs, traded.income.net) = (-420, -1_070, 3_130)
        traded.income.commissions = [PortfolioCommission(accountId: "pen", from: "2026-01-01", to: "2026-10-20", amount: -100)]
        traded.income.byHolding = [
            PortfolioIncomeHolding(key: "IE00B4L5Y983", symbol: "IWDA", name: "World Fund", dividends: 3_000, tax: -450, value: 600_000, yieldRate: 0.005),
            PortfolioIncomeHolding(key: "OLD USD", symbol: "OLD", name: "Sold", dividends: 500, tax: 0, value: nil, yieldRate: nil),
        ]
        let trades = ReportMath.investmentIncomeView(traded, ctx)
        XCTAssertEqual(trades.tiles.prefix(3).map(\.value), ["+42.00", "-10.70", "+31.30"])
        XCTAssertEqual(trades.chart?.series.map(\.label), ["Dividends", "Interest", "Tax Withheld", "Account Fees", "Trade Commissions"])
        XCTAssertEqual(trades.chart?.series.last?.values, [0, -420])
        XCTAssertEqual(trades.months.map(\.value), ["+29.50", "+1.80"])
        XCTAssertEqual(trades.months[1].subtitle, "Interest +7.00 · Account Fees -1.00 · Trade Commissions -4.20")
        XCTAssertEqual(trades.lines.map(\.title), ["Dividends", "Interest", "Tax Withheld", "Account Fees", "Trade Commissions", "Trade Commissions", "Net"])
        XCTAssertEqual(trades.lines.map(\.value), ["+30.00", "+12.00", "-4.50", "-2.00", "-4.20", "-1.00", "+31.30"])
        XCTAssertNil(trades.lines[4].subtitle)
        XCTAssertEqual(trades.lines[5].subtitle, "Pension · 2026-01-01 to 2026-10-20")
        // What each holding paid, with its symbol and the tax withheld beneath.
        XCTAssertEqual(trades.holdings.map(\.title), ["World Fund", "Sold"])
        XCTAssertEqual(trades.holdings.map(\.value), ["+30.00", "+5.00"])
        XCTAssertEqual(trades.holdings.map(\.subtitle), ["IWDA · Tax Withheld -4.50", "OLD"])

        // The overview's card: the value, and the gain over its months.
        let card = try XCTUnwrap(ReportMath.investmentsCard(held, ctx, current: "2026-10"))
        XCTAssertEqual(card.id, "investments")
        XCTAssertEqual(card.figure, "11,000.00")
        XCTAssertEqual(card.note, "Gain +500.00 · +5.0%")
        XCTAssertEqual(card.noteTone, .positive)
        XCTAssertEqual(card.bars?.series.first?.values, [1_000_000, 1_100_000])
        XCTAssertEqual(card.bars?.partial, 1)

        // With no account with holdings chosen there is nothing to show.
        var none = held
        none.accounts = []
        XCTAssertNil(ReportMath.investmentsView("performance", none, ctx, today: today))
        XCTAssertNil(ReportMath.investmentsCard(none, ctx))
        var mixed = held
        mixed.depositValues = [held.to: 500_000]
        mixed.depositGain = 2_500
        let combined = try XCTUnwrap(ReportMath.investmentsCard(mixed, ctx))
        XCTAssertEqual(combined.figure, "16,000.00")
        XCTAssertEqual(combined.bars?.series.first?.values, [1_000_000, 1_600_000])
        XCTAssertEqual(mixed.total.gain, held.total.gain)
        none.depositValues = [none.to: 500_000]
        none.depositGain = 2_500
        XCTAssertNotNil(ReportMath.investmentsCard(none, ctx))
        XCTAssertNil(ReportMath.investmentsView("networth", held, ctx, today: today))
    }

    // MARK: ReportScopeTest

    func testChangedFiltersHidePreviousFiguresBeforeReplacementArrives() {
        let previous = ReportScoped(scope: "budget-a/october/all", value: Int64(2500))
        XCTAssertEqual(previous.forScope("budget-a/october/all"), 2500)
        XCTAssertNil(previous.forScope("budget-a/november/all"))
        XCTAssertNil(previous.forScope("budget-a/october/cash"))
        XCTAssertNil(previous.forScope("budget-b/october/all"))
    }

    func testDelayedOldResponseCannotBecomeCurrentReportOrForecast() {
        let delayed = ReportScoped(scope: "old-request", value: [Int64(100)])
        XCTAssertNil(delayed.forScope("new-request"))
        XCTAssertEqual(ReportScoped(scope: "new-request", value: [Int64(200)]).forScope("new-request"), [200])
    }
}
