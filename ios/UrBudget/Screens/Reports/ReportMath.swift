import Foundation

/*
 * The reports' figures, ported from Android's ReportMath.kt (itself from the desktop's React
 * reports). The shared engine (crates/urbudget-core/src/reports.rs) does the accounting; this file
 * and ReportModels.swift shape its JSON into value models with every label and amount already
 * formatted, so lists and charts only lay out and draw.
 */

/// Chart colours: 0 to 7 are the report series (series-1..8 in reports.css); the rest are roles.
enum ReportColors {
    static let other = -1
    static let ink = -2
    /// A line laid over columns (surplus, net flow, net worth): a series colour of its own, so it
    /// reads as a series beside the bars it sums, in the chart and in its legend.
    static let line = 6
    static let positive = -3
    static let negative = -4
    static let divergingPositive = 0
    static let divergingNegative = 7
}

enum ReportTone: Hashable, Sendable { case none, positive, negative }

/// Amounts by key in a fixed order: key order as the engine's BTreeMap writes them, or the order
/// keys were first added in.
struct ReportAmounts: Equatable, Sendable {
    private(set) var keys: [String] = []
    private var values: [String: Int64] = [:]

    init() {}

    /// Amounts in key order.
    init(_ amounts: [String: Int64]) {
        values = amounts
        keys = amounts.keys.sorted()
    }

    init(json: JSON) {
        var amounts: [String: Int64] = [:]
        for (key, value) in json.object { amounts[key] = value.int }
        self.init(amounts)
    }

    subscript(key: String) -> Int64? { values[key] }
    var isEmpty: Bool { keys.isEmpty }
    var count: Int { keys.count }
    var entries: [(key: String, value: Int64)] { keys.map { ($0, values[$0] ?? 0) } }
    func contains(_ key: String) -> Bool { values[key] != nil }

    /// Adds to a key's amount; a new key goes last.
    mutating func add(_ key: String, _ amount: Int64) {
        if let existing = values[key] {
            values[key] = existing &+ amount
        } else {
            keys.append(key)
            values[key] = amount
        }
    }
}

extension Sequence where Element == Int64 {
    /// The total, wrapping rather than trapping (the engine keeps totals in the safe range).
    var reportSum: Int64 { reduce(0, &+) }
}

extension Sequence {
    /// Highest first; ties keep their order, as Kotlin's sortedByDescending.
    func reportSorted<T: Comparable>(descending key: (Element) -> T) -> [Element] {
        enumerated().map { (offset: $0.offset, element: $0.element, key: key($0.element)) }
            .sorted { $0.key != $1.key ? $0.key > $1.key : $0.offset < $1.offset }
            .map(\.element)
    }

    /// Lowest first; ties keep their order, as Kotlin's sortedBy.
    func reportSorted<T: Comparable>(ascending key: (Element) -> T) -> [Element] {
        enumerated().map { (offset: $0.offset, element: $0.element, key: key($0.element)) }
            .sorted { $0.key != $1.key ? $0.key < $1.key : $0.offset < $1.offset }
            .map(\.element)
    }
}

/// A result that belongs to one request: a figure from an older range or snapshot never reads as current.
struct ReportScoped<Scope: Equatable, Value> {
    var scope: Scope
    var value: Value

    func forScope(_ scope: Scope) -> Value? { self.scope == scope ? value : nil }
}

enum ReportMath {
    /// The report-only bucket for spending without a category, as the engine names it.
    static let uncategorized = "__uncategorized"
    /// The bucket's name in the app's language; reports use it as that bucket's group and name throughout.
    static let needsCategory = String(localized: "Needs a category")

    // MARK: Text

    /// "2026-10" as "October 2026", or "Oct 2026" when short.
    static func monthName(_ month: String, short: Bool = false) -> String {
        short ? Dates.shortMonthLabel(month) : Dates.monthLabel(month)
    }

    /// "2026-10" (or a day in it) as "Oct".
    static func monthAbbrev(_ month: String) -> String { Dates.shortMonthName(String(month.prefix(7))) }

    static func shiftMonth(_ month: String, _ delta: Int) -> String { Dates.addMonths(month, delta) }
    static func firstDay(_ month: String) -> String { "\(month)-01" }

    static func lastDay(_ month: String) -> String {
        let last = Dates.monthBounds(month).1
        return last.isEmpty ? "\(month)-28" : last
    }

    /// A day's parts, or nil when it isn't a real date.
    static func dayParts(_ iso: String) -> (year: Int, month: Int, day: Int)? {
        let parts = iso.split(separator: "-", omittingEmptySubsequences: false)
        guard iso.count == 10, parts.count == 3, let year = Int(parts[0]), let month = Int(parts[1]), let day = Int(parts[2]),
              (1...12).contains(month), day >= 1, day <= daysIn(year, month) else { return nil }
        return (year, month, day)
    }

    static func daysIn(_ year: Int, _ month: Int) -> Int {
        switch month {
        case 2: return (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 ? 29 : 28
        case 4, 6, 9, 11: return 30
        default: return 31
        }
    }

    static func dayText(_ year: Int, _ month: Int, _ day: Int) -> String {
        String(format: "%04d-%02d-%02d", year, month, day)
    }

    private static func nextDay(_ day: (year: Int, month: Int, day: Int)) -> (year: Int, month: Int, day: Int) {
        if day.day < daysIn(day.year, day.month) { return (day.year, day.month, day.day + 1) }
        return day.month == 12 ? (day.year + 1, 1, 1) : (day.year, day.month + 1, 1)
    }

    /// Every day from `start` through `end`, at most `limit` of them.
    static func days(from start: String, through end: String, limit: Int) -> [String] {
        guard var day = dayParts(start), dayParts(end) != nil else { return [] }
        var out: [String] = []
        var text = dayText(day.year, day.month, day.day)
        while text <= end && out.count < limit {
            out.append(text)
            day = nextDay(day)
            text = dayText(day.year, day.month, day.day)
        }
        return out
    }

    /// The day `count` days before another; the day itself when it isn't a real date.
    static func day(_ iso: String, back count: Int) -> String {
        guard var day = dayParts(iso) else { return iso }
        for _ in 0..<Swift.max(0, count) {
            if day.day > 1 {
                day.day -= 1
            } else if day.month > 1 {
                day.month -= 1
                day.day = daysIn(day.year, day.month)
            } else {
                day = (day.year - 1, 12, 31)
            }
        }
        return dayText(day.year, day.month, day.day)
    }

    /// Months added to a day, the day kept within the month (java.time's plusMonths).
    static func addMonths(day iso: String, _ count: Int) -> String {
        guard let parts = dayParts(iso) else { return iso }
        let total = parts.year * 12 + parts.month - 1 + count
        let year = total >= 0 ? total / 12 : (total - 11) / 12
        let month = total - year * 12 + 1
        return dayText(year, month, min(parts.day, daysIn(year, month)))
    }

    /// JavaScript's weekday numbering (0 is Sunday), which the desktop's calendar uses.
    static func jsWeekday(_ iso: String) -> Int {
        guard let parts = dayParts(iso) else { return 0 }
        // Sakamoto's method.
        let offsets = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4]
        let year = parts.month < 3 ? parts.year - 1 : parts.year
        let value = year + year / 4 - year / 100 + year / 400 + offsets[parts.month - 1] + parts.day
        return ((value % 7) + 7) % 7
    }

    private static let weekdayNames = [
        String(localized: "Sunday"), String(localized: "Monday"), String(localized: "Tuesday"), String(localized: "Wednesday"),
        String(localized: "Thursday"), String(localized: "Friday"), String(localized: "Saturday"),
    ]
    private static let shortWeekdayNames = [
        String(localized: "Sun"), String(localized: "Mon"), String(localized: "Tue"), String(localized: "Wed"),
        String(localized: "Thu"), String(localized: "Fri"), String(localized: "Sat"),
    ]

    static func weekdayName(_ day: Int, short: Bool = false) -> String {
        let names = short ? shortWeekdayNames : weekdayNames
        return names[((day % 7) + 7) % 7]
    }

    /// The first day of the week where the phone is set, in JavaScript's numbering.
    static func localeWeekStart(_ calendar: Calendar = .current) -> Int { (calendar.firstWeekday - 1 + 7) % 7 }

    /// Kotlin's Math.round: the nearest whole number, halves up.
    static func jround(_ value: Double) -> Int64 {
        guard value.isFinite else { return 0 }
        let rounded = (value + 0.5).rounded(.down)
        if rounded >= 9.2e18 { return Int64.max }
        if rounded <= -9.2e18 { return Int64.min }
        return Int64(rounded)
    }

    static func roundDiv(_ total: Int64, _ count: Int) -> Int64 { jround(Double(total) / Double(max(1, count))) }

    /// JavaScript's `toFixed`: half away from zero on the exact value, the sign kept for small negatives.
    static func fixed(_ value: Double, _ digits: Int) -> String {
        guard value.isFinite else { return value.isNaN ? "NaN" : (value < 0 ? "-Infinity" : "Infinity") }
        // Sixty places hold every double used here exactly, far past where a tie could hide.
        let exact = String(format: "%.60f", abs(value))
        let parts = exact.split(separator: ".", omittingEmptySubsequences: false)
        let whole = Array(parts[0])
        let fraction = parts.count > 1 ? Array(parts[1]) : []
        var kept = whole + fraction.prefix(digits)
        while kept.count < whole.count + digits { kept.append("0") }
        if digits < fraction.count, fraction[digits] >= "5" {
            var index = kept.count - 1
            var carry = true
            while carry && index >= 0 {
                if kept[index] == "9" {
                    kept[index] = "0"
                    index -= 1
                } else {
                    kept[index] = Character(String((kept[index].wholeNumberValue ?? 0) + 1))
                    carry = false
                }
            }
            if carry { kept.insert("1", at: 0) }
        }
        let wholeCount = kept.count - digits
        let text = String(kept.prefix(wholeCount)) + (digits > 0 ? "." + String(kept.suffix(digits)) : "")
        return value < 0 ? "-" + text : text
    }

    /// A number as JavaScript prints it in a template string: 12 not 12.0.
    static func jsNumber(_ value: Double) -> String {
        if value.isFinite && value == value.rounded(.down) && abs(value) < 1e15 { return String(Int64(value + 0.0)) }
        return String(value)
    }

    /// "12.5%" of a positive total, else a dash. A negative share keeps its sign in front in Arabic.
    static func share(_ part: Int64, _ total: Int64) -> String {
        total > 0 ? AppLanguage.leftToRight("\(fixed(Double(part) / Double(total) * 100, 1))%") : "—"
    }

    static func daysText(_ days: Int64?) -> String {
        guard let days else { return "—" }
        return String(localized: "\(days) days", locale: .app)
    }

    /// Axis label for an amount in cents: 0, 950, 1.5K, 12K, 1.2M.
    static func compactMoney(_ cents: Double, decimal: String = Money.decimalMark()) -> String {
        if AmountPrivacy.shared.hidden { return AmountPrivacy.mask }
        let value = cents / 100 + 0.0
        let size = abs(value)
        func part(_ number: Double, _ digits: Int) -> String {
            fixed(number, digits).replacingOccurrences(of: #"\.0+$"#, with: "", options: .regularExpression)
                .replacingOccurrences(of: ".", with: decimal)
        }
        if size >= 1e6 {
            let millions = part(value / 1e6, size >= 1e7 ? 0 : 1)
            return String(localized: "\(millions)M", comment: "An axis amount in millions, as 1.2M")
        }
        if size >= 1e3 {
            let thousands = part(value / 1e3, size >= 1e4 ? 0 : 1)
            return String(localized: "\(thousands)K", comment: "An axis amount in thousands, as 1.5K")
        }
        return AppLanguage.leftToRight(part(value, 0))
    }

    // MARK: Scales

    /// Round tick values (in the data's units) covering [low, high], always including 0.
    static func niceTicks(_ low: Double, _ high: Double, count: Int = 5) -> [Double] {
        let lo = Swift.min(0, low)
        let hi = Swift.max(0, high)
        if lo == hi || lo.isNaN || hi.isNaN { return [0, 1] }
        let raw = (hi - lo) / Double(count)
        let power = pow(10, (log10(raw)).rounded(.down))
        let step = [1.0, 2.0, 2.5, 5.0, 10.0].map { $0 * power }.first { raw <= $0 } ?? 10 * power
        var ticks: [Double] = []
        var value = (lo / step).rounded(.down) * step
        while value <= hi + step / 2 && ticks.count < 64 {
            ticks.append(abs(value) < 1e12 ? Double(jround(value * 1e6)) / 1e6 : value)
            value += step
        }
        if let last = ticks.last, last < hi { ticks.append(last + step) }
        return ticks
    }

    /// Five steps of magnitude: each positive value gets 1 to 5 by its quintile among the others.
    static func heatLevels(_ values: [Int64]) -> ReportHeatScale {
        let sorted = values.filter { $0 > 0 }.sorted()
        guard !sorted.isEmpty else { return ReportHeatScale(cuts: nil) }
        func at(_ q: Double) -> Int64 { sorted[Swift.min(sorted.count - 1, Int((q * Double(sorted.count)).rounded(.down)))] }
        return ReportHeatScale(cuts: [at(0.2), at(0.4), at(0.6), at(0.8)])
    }

    /// Squarified treemap: areas in proportion to values, rows kept as square as possible. Largest first.
    static func squarify<T>(_ items: [T], value: (T) -> Double, width: Double, height: Double) -> [ReportTileBox<T>] {
        let values = items.map(value)
        let total = values.reduce(0, +)
        guard total > 0, width > 0, height > 0 else { return [] }
        let scale = width * height / total
        let areas = values.map { $0 * scale }
        var out: [ReportTileBox<T>] = []
        out.reserveCapacity(items.count)
        var rx = 0.0, ry = 0.0, rw = width, rh = height
        func worst(_ row: [Int], _ side: Double) -> Double {
            let sum = row.reduce(0) { $0 + areas[$1] }
            let most = row.map { areas[$0] }.max() ?? 0
            let least = row.map { areas[$0] }.min() ?? 0
            return Swift.max(side * side * most / (sum * sum), sum * sum / (side * side * least))
        }
        func place(_ row: [Int]) {
            let sum = row.reduce(0) { $0 + areas[$1] }
            if rw >= rh {
                let w = sum / rh
                var y = ry
                for index in row {
                    let h = areas[index] / w
                    out.append(ReportTileBox(item: items[index], x: rx, y: y, w: w, h: h))
                    y += h
                }
                rx += w
                rw -= w
            } else {
                let h = sum / rw
                var x = rx
                for index in row {
                    let w = areas[index] / h
                    out.append(ReportTileBox(item: items[index], x: x, y: ry, w: w, h: h))
                    x += w
                }
                ry += h
                rh -= h
            }
        }
        var row: [Int] = []
        for index in items.indices {
            let side = Swift.min(rw, rh)
            if row.isEmpty || worst(row + [index], side) <= worst(row, side) {
                row.append(index)
            } else {
                place(row)
                row = [index]
            }
        }
        if !row.isEmpty { place(row) }
        return out
    }

    // MARK: The engine's report

    static func parseReport(_ json: JSON) -> ReportData {
        let months = json.rows("months").map { m in
            ReportMonth(month: m.text("month"), income: m.long("income"), spending: m.long("spending"), netIncome: m.long("netIncome"),
                        assets: m.long("assets"), debt: m.long("debt"), netWorth: m.long("netWorth"), inflow: m.long("inflow"),
                        outflow: m.long("outflow"), categories: ReportAmounts(json: m["categories"]),
                        incomeSources: ReportAmounts(json: m["incomeSources"]), accounts: ReportAmounts(json: m["accounts"]),
                        market: m.long("market"), invested: m.long("invested"), margin: ReportAmounts(json: m["margin"]))
        }
        let payees = json["payees"].object.filter { $0.value.isObject }.sorted { $0.key < $1.key }
            .map { ReportPayeeSpend(name: $0.key, amount: $0.value.long("amount"), count: $0.value.long("count"),
                                    category: $0.value.text("category").isEmpty ? nil : $0.value.text("category")) }
            .reportSorted(descending: { $0.amount })
        var ages: [String: Int64?] = [:]
        for (key, value) in json["ageOfMoneyByMonth"].object { ages[key] = value.isNull ? nil : value.int }
        return ReportData(months: months, categories: ReportAmounts(json: json["categories"]), incomeSources: ReportAmounts(json: json["incomeSources"]),
                          payees: payees, days: ReportAmounts(json: json["days"]), income: json.long("income"), spending: json.long("spending"),
                          transactionCount: json.has("transactionCount") ? json.long("transactionCount") : nil,
                          ageOfMoney: json["ageOfMoney"].isNull ? nil : json.long("ageOfMoney"),
                          openingAccounts: json["openingAccounts"].isObject ? ReportAmounts(json: json["openingAccounts"]) : nil,
                          ageOfMoneyByMonth: ages, invested: json.long("invested"), openingMargin: ReportAmounts(json: json["openingMargin"]))
    }

    // MARK: The engine's investments report

    /// An amount the engine may leave out.
    private static func optionalAmount(_ json: JSON, _ key: String) -> Int64? {
        json[key].isNull ? nil : json.long(key)
    }

    /// A rate or share the engine may leave out.
    private static func optionalNumber(_ json: JSON, _ key: String) -> Double? {
        switch json[key] {
        case .double(let value): return value.isFinite ? value : nil
        case .int(let value): return Double(value)
        default: return nil
        }
    }

    /// A figure in its own currency, as the decimal text the engine writes it, or nil where it isn't known.
    private static func optionalDecimal(_ json: JSON, _ key: String) -> String? {
        let text = json.text(key)
        return text.isEmpty ? nil : text
    }

    private static func parseShares(_ rows: [JSON]) -> [PortfolioPart] {
        rows.map { PortfolioPart(key: $0.text("key"), parent: $0.text("parent").isEmpty ? nil : $0.text("parent"), value: $0.long("value"), share: optionalNumber($0, "share") ?? 0, amount: optionalDecimal($0, "amount")) }
    }

    /// An account's cash today, by currency.
    private static func parseCash(_ rows: [JSON]) -> [PortfolioCash] {
        rows.map { PortfolioCash(currency: $0.text("currency"), amount: optionalDecimal($0, "amount"), value: $0.long("value")) }
    }

    /// What an account's balance was in at a month's end, or nil where that isn't kept.
    private static func parseParts(_ json: JSON) -> PortfolioParts? {
        guard json.isObject else { return nil }
        return PortfolioParts(month: json.text("month"), asOf: json.text("asOf"), byKind: parseShares(json.rows("byKind")),
                              cash: json.long("cash"), accrued: json.long("accrued"), rest: json.long("rest"), funds: json.flag("funds"), moved: json.long("moved"))
    }

    /// The engine's `investmentsReport`: the accounts with holdings over a range, and what they hold today.
    static func parsePortfolio(_ json: JSON) -> Portfolio {
        let sum = json["total"]
        let total = PortfolioTotal(start: sum.long("start"), end: sum.long("end"), put: sum.long("put"), gain: sum.long("gain"),
                                   rate: optionalNumber(sum, "rate"), yearly: optionalNumber(sum, "yearly"), days: Int(sum.long("days")),
                                   realised: optionalAmount(sum, "realised"))
        let months = json.rows("months").map { m in
            PortfolioMonth(month: m.text("month"), value: m.long("value"), gain: m.long("gain"), put: m.long("put"),
                           byAccount: ReportAmounts(json: m["byAccount"]), realised: optionalAmount(m, "realised"),
                           split: m["split"].object.mapValues { ReportMonthSplit(start: $0.long("start"), put: $0.long("put"), gain: $0.long("gain")) },
                           rate: optionalNumber(m, "rate"))
        }
        let accounts = json.rows("accounts").map { a in
            PortfolioAccount(accountId: a.text("accountId"), source: a.text("source"), sourceAccount: a.text("sourceAccount"), asOf: a.text("asOf"),
                             joined: a.text("joined"), start: a.long("start"), end: a.long("end"), put: a.long("put"), gain: a.long("gain"),
                             rate: optionalNumber(a, "rate"), estimatedDays: Int(a.long("estimatedDays")), missing: a["missing"].array.map(\.string),
                             sparse: a.flag("sparse"), startParts: parseParts(a["startParts"]), endParts: parseParts(a["endParts"]),
                             realised: optionalAmount(a, "realised"), cash: parseCash(a.rows("cash")))
        }
        let held = json["allocation"]
        let allocation = PortfolioAllocation(
            asOf: held.text("asOf"), total: held.long("total"), count: Int(held.long("count")), cash: held.long("cash"), accrued: held.long("accrued"),
            cost: optionalAmount(held, "cost"), unrealised: optionalAmount(held, "unrealised"), unrealisedRate: optionalNumber(held, "unrealisedRate"),
            largestShare: optionalNumber(held, "largestShare"), topFiveShare: optionalNumber(held, "topFiveShare"),
            byKind: parseShares(held.rows("byKind")), byAccount: parseShares(held.rows("byAccount")), byCurrency: parseShares(held.rows("byCurrency")),
            byInstrument: parseShares(held.rows("byInstrument")), net: optionalAmount(held, "net"),
            balance: optionalAmount(held, "balance"), positiveTotal: optionalAmount(held, "positiveTotal"),
            balanceOn: held.text("balanceOn"), reconcile: held.rows("reconcile").map { r in
                ReportReconciliation(account: r.text("accountId"), asOf: r.text("asOf"), statement: r.long("statement"),
                                     ledger: r.long("ledger"), moved: r.long("moved"))
            },
            components: held.rows("components").map { c in
                AllocationComponent(account: c.text("accountId"), kind: c.text("kind"), instrument: c.text("instrument"),
                                    currency: c.text("currency"), value: c.long("value"))
            })
        let holdings = json.rows("holdings").map { h in
            PortfolioHolding(positions: h.rows("byAccount").map { r in
                ReportPosition(account: r.text("accountId"), date: r.text("asOf"), value: r.long("value"), currency: r.text("currency"),
                               amount: optionalDecimal(r, "amount"), cost: optionalAmount(r, "cost"), gain: optionalAmount(r, "gain"))
            }, key: h.text("key"), symbol: h.text("symbol"), name: h.text("name"), group: h.text("group"), one: h.text("one"),
                             currency: h.text("currency"), value: h.long("value"), cost: optionalAmount(h, "cost"), gain: optionalAmount(h, "gain"),
                             rate: optionalNumber(h, "rate"), share: optionalNumber(h, "share") ?? 0, accounts: h["accounts"].array.map(\.string),
                             instrument: h.text("instrument"), amount: optionalDecimal(h, "amount"))
        }
        let paid = json["income"]
        let incomeMonths = paid.rows("months").map { m in
            PortfolioIncomeMonth(month: m.text("month"), dividends: m.long("dividends"), interest: m.long("interest"), tax: m.long("tax"),
                                 fees: m.long("fees"), other: m.long("other"), commissions: optionalAmount(m, "commissions"))
        }
        let commissions = paid.rows("commissions").map { c in
            PortfolioCommission(accountId: c.text("accountId"), from: c.text("from"), to: c.text("to"), amount: c.long("amount"))
        }
        let incomeAccounts = paid.rows("byAccount").map { a in
            PortfolioIncomeAccount(untied: optionalAmount(a, "untied"), accountId: a.text("accountId"), dividends: a.long("dividends"), interest: a.long("interest"), tax: a.long("tax"),
                                   fees: a.long("fees"), other: a.long("other"), commissions: optionalAmount(a, "commissions"))
        }
        let incomeHoldings = paid.rows("byHolding").map { h in
            PortfolioIncomeHolding(payments: h.rows("payments").map { ReportPayment(account: $0.text("accountId"), month: $0.text("month"), dividends: $0.long("dividends"), tax: $0.long("tax")) }, key: h.text("key"), symbol: h.text("symbol"), name: h.text("name"), dividends: h.long("dividends"), tax: h.long("tax"),
                                   value: optionalAmount(h, "value"), yieldRate: optionalNumber(h, "yield"))
        }
        let income = PortfolioIncome(
            months: incomeMonths, byAccount: incomeAccounts, byHolding: incomeHoldings, dividends: paid.long("dividends"), interest: paid.long("interest"), tax: paid.long("tax"), fees: paid.long("fees"),
            other: paid.long("other"), yieldRate: optionalNumber(paid, "yield"), commissions: commissions,
            reporting: paid["reporting"].array.map(\.string), silent: paid["silent"].array.map(\.string))
        return Portfolio(from: json.text("from"), to: json.text("to"), total: total, months: months, accounts: accounts, allocation: allocation,
                         holdings: holdings, income: income, unfilled: json["unfilled"].array.map(\.string))
    }

    // MARK: The budget, as reports read it

    /// The balance sheet's sections, named in the app's language; a section's name is also its key.
    enum SheetSection {
        static let cash = String(localized: "Cash and bank")
        /// Holdings no source gave a kind for, and an investment account nothing breaks down.
        static let otherInvestments = String(localized: "Other investments")
        static let property = String(localized: "reports.section.property", defaultValue: "Property", comment: "Balance sheet section: houses and land.")
        static let vehicles = String(localized: "Vehicles")
        static let receivables = String(localized: "Receivables")
        static let otherAssets = String(localized: "Other assets")
        static let creditCards = String(localized: "Credit cards")
        static let linesOfCredit = String(localized: "Lines of credit")
        static let mortgages = String(localized: "Mortgages")
        static let loans = String(localized: "Loans")
        static let otherDebts = String(localized: "Other debts")
        static let inCredit = String(localized: "Accounts in credit")
        static let overdrawn = String(localized: "Overdrawn accounts")
    }

    private static let sections: [String: String] = [
        "checking": SheetSection.cash, "savings": SheetSection.cash, "cash": SheetSection.cash,
        "investment": SheetSection.otherInvestments, "retirement": SheetSection.otherInvestments, "property": SheetSection.property,
        "vehicle": SheetSection.vehicles, "receivable": SheetSection.receivables, "otherAsset": SheetSection.otherAssets,
        "creditCard": SheetSection.creditCards, "lineOfCredit": SheetSection.linesOfCredit, "mortgage": SheetSection.mortgages,
        "autoLoan": SheetSection.loans, "studentLoan": SheetSection.loans, "personalLoan": SheetSection.loans,
        "medicalDebt": SheetSection.otherDebts, "otherDebt": SheetSection.otherDebts,
    ]
    private static let liabilities: Set<String> = ["creditCard", "lineOfCredit", "mortgage", "autoLoan", "studentLoan", "personalLoan", "medicalDebt", "otherDebt"]

    /// The kinds of holding with a section of their own on the balance sheet, as the engine names them, in the statement's order.
    static let sheetKinds = ["Stocks", "Funds", "Bonds", "Options", "Futures", "Currencies", "Crypto", "Commodities", "CFDs"]

    /// The section a kind of holding goes under: its own, or Other investments where a source gave no kind.
    static func sectionOf(kind: String) -> String {
        sheetKinds.contains(kind) ? HoldingsPage.kindName(kind) : SheetSection.otherInvestments
    }

    static func isLiability(_ type: String) -> Bool { liabilities.contains(type) }
    static func sectionOf(_ type: String) -> String { sections[type] ?? (isLiability(type) ? SheetSection.otherDebts : SheetSection.otherAssets) }

    /// An account's type: the one chosen, else the imported one, else a guess from its kind and balance.
    static func accountType(chosen: String, imported: String, kind: String, balance: Int64) -> String {
        if sections[chosen] != nil { return chosen }
        if imported == "otherLiability" { return "otherDebt" }
        if sections[imported] != nil { return imported }
        if kind == "credit" { return "creditCard" }
        if kind == "cash" { return "checking" }
        return balance < 0 ? "otherDebt" : "otherAsset"
    }

    /// Groups in the budget's order, then in the order their first category appears.
    static func groupNames(_ categories: [ReportCategory], order: [String]) -> [String] {
        var rank: [String: Int] = [:]
        for (index, group) in order.enumerated() where rank[group] == nil { rank[group] = index }
        var names: [String] = []
        var seen = Set<String>()
        for category in categories where seen.insert(category.group).inserted { names.append(category.group) }
        return names.enumerated()
            .sorted { (rank[$0.element] ?? Int.max, $0.offset) < (rank[$1.element] ?? Int.max, $1.offset) }
            .map(\.element)
    }

    /// Names, groups, accounts and the first month with data, read once per budget snapshot.
    static func parseBudget(_ budget: JSON, today: String) -> ReportBudget {
        let accounts = budget.rows("accounts").map { a -> ReportAccount in
            let kind = a.text("kind")
            var imported = ""
            if case .string(let type) = a["source"]["type"] { imported = type }
            return ReportAccount(id: a.text("id"), name: a.text("name"), kind: kind, archived: a.flag("archived"),
                                 onBudget: kind != "tracking" && a.flag("onBudget", true), inNetWorth: a.flag("netWorth", true),
                                 chosenType: a.text("accountType"), importedType: imported, openingBalance: a.long("openingBalance"))
        }
        let categories = budget.rows("categories").map {
            ReportCategory(id: $0.text("id"), name: $0.text("name"), group: $0.text("group"),
                           payment: !$0.text("paymentAccountId").trimmingCharacters(in: .whitespaces).isEmpty)
        }
        let order = budget["groupOrder"].array.map(\.string)
        var groupOf: [String: String] = [:]
        var nameOf: [String: String] = [:]
        for category in categories {
            groupOf[category.id] = category.group
            nameOf[category.id] = category.name
        }
        groupOf[uncategorized] = needsCategory
        nameOf[uncategorized] = needsCategory
        var spending = groupNames(categories, order: order).filter { group in categories.contains { $0.group == group && !$0.payment } }
        if !spending.contains(needsCategory) { spending.append(needsCategory) }
        var earliest = today
        for transaction in budget["transactions"].array {
            let date = transaction.text("date")
            if !date.isEmpty && date < earliest { earliest = date }
        }
        var context = ReportBudget(currency: budget.text("currency"), accounts: accounts, categories: categories, groupOf: groupOf, nameOf: nameOf,
                                   spendingGroups: spending, earliestMonth: String(earliest.prefix(7)))
        context.held = Set(budget.rows(Investments.key).map { $0.text("accountId") })
        for schedule in budget.rows("schedules") {
            let t = schedule["transaction"]
            if !t.text("transferAccountId").isEmpty { context.scheduleEnds[schedule.text("id")] = [t.text("accountId"), t.text("transferAccountId")] }
        }
        return context
    }

    // MARK: Ranges and filters

    /// The months a preset covers, counted from this month (desktop rangeFor at month granularity).
    static func rangeFor(_ preset: ReportRangePreset, today: String, earliest: String) -> ReportRange {
        let year = Dates.year(today)
        let from: String?
        let to: String
        switch preset {
        case .month: return period(.month, containing: today, today: today)
        case .quarter: return period(.quarter, containing: today, today: today)
        case .year: return period(.year, containing: today, today: today)
        case .thisMonth: (from, to) = (today, today)
        case .lastMonth: (from, to) = (shiftMonth(today, -1), shiftMonth(today, -1))
        case .last3: (from, to) = (shiftMonth(today, -2), today)
        case .last6: (from, to) = (shiftMonth(today, -5), today)
        case .last12: (from, to) = (shiftMonth(today, -11), today)
        case .ytd: (from, to) = (Dates.month(year: year, number: 1), today)
        case .lastYear: (from, to) = (Dates.month(year: year - 1, number: 1), Dates.month(year: year - 1, number: 12))
        case .all, .custom: (from, to) = (nil, today)
        }
        return ReportRange(preset: preset, from: from ?? String(earliest.prefix(7)), to: to)
    }

    /// All dates, as a report keeps it once chosen: with no months of its own. Its ends are read
    /// when the figures are asked for (`months(of:earliest:today:)`), so a transaction entered
    /// before the first one, or a new month begun, is covered without choosing the period again.
    static let allDates = ReportRange(preset: .all, from: "", to: "")

    /// The months a range covers, both ends known. All dates, and an end left open, are read as
    /// things stand now: from the first month with anything in it (`earliest`) to this month.
    static func months(of range: ReportRange, earliest: String, today: String) -> (from: String, to: String) {
        let all = range.preset == .all
        return (all || range.from.isEmpty ? String(earliest.prefix(7)) : range.from, all || range.to.isEmpty ? today : range.to)
    }

    /// A custom range, its ends swapped when they come the wrong way round.
    static func customRange(from: String, to: String) -> ReportRange {
        if !from.isEmpty && !to.isEmpty && from > to { return ReportRange(preset: .custom, from: to, to: from) }
        return ReportRange(preset: .custom, from: from, to: to)
    }

    /// The last twelve months when the budget shows this month, else the twelve ending at the
    /// budget's month. With `single`, the budget's month alone: the views that answer "where did
    /// this month go" open on it.
    static func defaultRange(month: String, today: String, single: Bool = false) -> ReportRange {
        if single { return period(.month, containing: month, today: today) }
        return month == today ? rangeFor(.last12, today: today, earliest: "") : ReportRange(preset: .custom, from: shiftMonth(month, -11), to: month)
    }

    static func describeRange(_ range: ReportRange) -> String {
        if range.preset != .custom { return range.preset.label }
        func show(_ month: String) -> String { month.isEmpty ? "…" : monthName(month, short: true) }
        return "\(show(range.from)) – \(show(range.to))"
    }

    // MARK: Periods

    /// A month as a count of months, so months add and compare as numbers.
    static func monthIndex(_ month: String) -> Int { Dates.year(month) * 12 + Dates.monthNumber(month) - 1 }
    static func month(at index: Int) -> String { Dates.month(year: index / 12, number: index % 12 + 1) }

    /// What a range is: as it was chosen, or for a custom one, a single month or a run of months.
    static func periodKind(_ range: ReportRange) -> ReportPeriodKind {
        guard !range.from.isEmpty, !range.to.isEmpty else { return .all }
        let count = monthIndex(range.to) - monthIndex(range.from) + 1
        switch range.preset {
        case .all: return .all
        case .month, .thisMonth, .lastMonth: return .month
        case .quarter: return .quarter
        case .year, .ytd, .lastYear: return .year
        case .last3, .last6, .last12, .custom: return count == 1 ? .month : .months(Swift.max(1, count))
        }
    }

    /// The period of a kind that holds a month: the month, its calendar quarter or its calendar
    /// year, or the run of months ending with it. A quarter or year still under way ends at this
    /// month, so its averages count only months that have begun.
    static func period(_ kind: ReportPeriodKind, containing month: String, today: String) -> ReportRange {
        let at = monthIndex(month), now = monthIndex(today)
        func calendar(_ preset: ReportRangePreset, _ length: Int) -> ReportRange {
            let start = at - at % length
            let end = start + length - 1
            return ReportRange(preset: preset, from: self.month(at: start), to: self.month(at: start <= now ? Swift.min(end, now) : end))
        }
        switch kind {
        case .month: return ReportRange(preset: .month, from: month, to: month)
        case .quarter: return calendar(.quarter, 3)
        case .year: return calendar(.year, 12)
        case .months(let count):
            let preset: ReportRangePreset = at != now ? .custom : count == 12 ? .last12 : count == 6 ? .last6 : count == 3 ? .last3 : .custom
            return ReportRange(preset: preset, from: self.month(at: at - Swift.max(1, count) + 1), to: month)
        case .all: return ReportRange(preset: .all, from: "", to: today)
        }
    }

    /// The period before or after (`delta` of -1 or 1): the next month, quarter or year, or a run
    /// of months moved by one. Nil where there is none: past this month, before the first month
    /// with anything in it, or for all dates.
    static func stepPeriod(_ range: ReportRange, by delta: Int, today: String, earliest: String) -> ReportRange? {
        let kind = periodKind(range)
        let from = monthIndex(range.from)
        let next: ReportRange
        switch kind {
        case .all: return nil
        case .month: next = period(.month, containing: month(at: from + delta), today: today)
        case .quarter: next = period(.quarter, containing: month(at: from - from % 3 + 3 * delta), today: today)
        case .year: next = period(.year, containing: month(at: from - from % 12 + 12 * delta), today: today)
        case .months(let count): next = period(.months(count), containing: month(at: monthIndex(range.to) + delta), today: today)
        }
        // A calendar period under way is cut at this month; a run of months may not reach past it.
        if delta > 0 && (next.from > today || (kind != .quarter && kind != .year && next.to > today)) { return nil }
        if delta < 0 && !earliest.isEmpty && next.to < String(earliest.prefix(7)) { return nil }
        return next
    }

    /// Where a month chosen by the period's name goes: the quarter or year that holds it while
    /// the report is by quarters or years, as many months ending with it for a run of months
    /// (never past this month), and otherwise the month alone.
    static func periodAt(_ range: ReportRange, month: String, today: String) -> ReportRange {
        switch periodKind(range) {
        case .quarter: return period(.quarter, containing: month, today: today)
        case .year: return period(.year, containing: month, today: today)
        case .months(let count): return period(.months(count), containing: month > today ? today : month, today: today)
        case .month, .all: return period(.month, containing: month, today: today)
        }
    }

    /// The days a month's spending is averaged over: all of them, or for this month (`today` a
    /// date, "2026-11-30"), those so far.
    static func daysSoFar(_ month: String, today: String) -> Int {
        let year = Dates.year(month), number = Dates.monthNumber(month)
        let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
        let days = number == 2 ? (leap ? 29 : 28) : [4, 6, 9, 11].contains(number) ? 30 : 31
        guard today.prefix(7) == month.prefix(7), let day = Int(today.dropFirst(8).prefix(2)) else { return days }
        return Swift.min(days, Swift.max(1, day))
    }

    /// A period by name: "October 2026", "Q4 2026", "2026", "Dec 2025 – Nov 2026" or "All dates".
    static func periodLabel(_ range: ReportRange) -> String {
        switch periodKind(range) {
        case .all: return ReportRangePreset.all.label
        case .month: return monthName(range.from)
        case .quarter:
            let quarter = (Dates.monthNumber(range.from) - 1) / 3 + 1
            let year = String(Dates.year(range.from))
            return String(localized: "Q\(quarter) \(year)")
        case .year: return String(Dates.year(range.from))
        case .months: return "\(monthName(range.from, short: true)) – \(monthName(range.to, short: true))"
        }
    }

    /// The views with the strip of months over them: the ones that say where a period's spending went.
    static func showsStrip(_ view: String) -> Bool { view == "categories" || view == "payees" || view == "calendar" }

    /// The twelve months the strip shows for a report's months. They are pages of twelve counted
    /// back from this month, so stepping through the months of one page leaves the strip where it
    /// is and only crossing into the page before turns it. A period across two pages ends the strip
    /// with it, and one longer than twelve months shows its last twelve.
    static func stripWindow(from: String, to: String, today: String) -> (from: String, to: String) {
        let now = monthIndex(today), start = monthIndex(from)
        let last = Swift.min(monthIndex(to), now)
        if last - start + 1 > 12 { return (month(at: last - 11), month(at: last)) }
        let end = now - 12 * ((now - last) / 12)
        return start >= end - 11 ? (month(at: end - 11), month(at: end)) : (month(at: last - 11), month(at: last))
    }

    /// The strip over a report: each month's spending (or, while a group is open, that group's),
    /// the report's own months marked, and for a single month how it compares with the one before.
    static func stripModel(_ months: [ReportMonth], _ ctx: ReportBudget, from: String, to: String, today: String,
                           group: String? = nil) -> ReportStripModel {
        let keys = months.map(\.month)
        let values = months.map { month in
            guard let group else { return month.spending }
            return month.categories.entries.filter { ctx.groupOf[$0.key] == group }.map(\.value).reportSum
        }
        let labels = keys.map(monthAbbrev)
        let inside = keys.indices.filter { keys[$0] >= from && keys[$0] <= to }
        var note: String?
        if from == to, let at = keys.firstIndex(of: from), at > 0, values[at] != 0 || values[at - 1] != 0 {
            let change = values[at] &- values[at - 1]
            let amount = ctx.money(Int64(clamping: change.magnitude))
            let before = monthName(keys[at - 1])
            let partial = from == today
            if change == 0 {
                note = String(localized: "The same as \(before)")
            } else if change > 0 {
                note = partial ? String(localized: "\(amount) more than \(before) so far") : String(localized: "\(amount) more than \(before)")
            } else {
                note = partial ? String(localized: "\(amount) less than \(before) so far") : String(localized: "\(amount) less than \(before)")
            }
        }
        return ReportStripModel(
            months: keys, labels: labels, values: values,
            texts: keys.indices.map { "\(monthName(keys[$0])), \(ctx.money(values[$0]))" },
            selected: inside.first.flatMap { first in inside.last.map { first...$0 } },
            labelStep: (labels.map(\.count).max() ?? 0) <= 3 ? 1 : 2, note: note)
    }

    /// An empty selection means all; a selection of only unknown ids (the empty id) means none.
    static func filterIsOn(_ selected: Set<String>, _ id: String) -> Bool { selected.isEmpty || selected.contains(id) }

    /// What a filter has chosen: `allLabel`, one item's name, `several(count)` ("3 accounts"), or None.
    static func filterSummary(_ groups: [ReportFilterGroup], _ selected: Set<String>, allLabel: String, several: (Int) -> String) -> String {
        if selected.isEmpty { return allLabel }
        let chosen = groups.flatMap(\.items).filter { selected.contains($0.id) }
        switch chosen.count {
        case 0: return String(localized: "None")
        case 1: return chosen[0].label
        default: return several(chosen.count)
        }
    }

    /// What a report's one filter chip says is in force: "Last 12 months · All accounts", with the
    /// categories when they're narrowed, and without the months for a view that takes none.
    static func filterLabel(range: String?, accounts: String, categories: String?) -> String {
        [range, accounts, categories].compactMap { $0 }.joined(separator: " · ")
    }

    /// How many rows a report's list shows before the rest fold behind "Show all".
    static let foldAt = 6

    /// Whether a list is long enough to fold: nine rows or more, so the fold hides at least three
    /// ("Show all 7" over one hidden row is more to read than the row).
    static func folds(_ count: Int) -> Bool { count >= foldAt + 3 }

    /// A list's rows as a report first shows them: all of a short list, else the first six until it's opened.
    static func folded<Row>(_ rows: [Row], open: Bool) -> [Row] {
        open || !folds(rows.count) ? rows : Array(rows.prefix(foldAt))
    }

    /// The points of one stretch of line, at evenly spaced keys, that draw it to within
    /// `tolerance` of every value: its ends and the days it bends. Charts lays out each point it's
    /// given, and a forecast's day-by-day line was 730 of them for a year, about 300 ms on every
    /// tap of its pills; its bends are a few dozen. The kept indexes come in order.
    static func bends(_ values: [Double], tolerance: Double) -> [Int] {
        guard values.count > 2 else { return Array(values.indices) }
        var keep = [Bool](repeating: false, count: values.count)
        keep[0] = true
        keep[values.count - 1] = true
        // Douglas–Peucker: the point furthest above or below the straight line between two kept
        // points is kept too, and each side is looked at again, until every point is near its line.
        var spans = [(0, values.count - 1)]
        while let (from, to) = spans.popLast() {
            guard to - from > 1 else { continue }
            let slope = (values[to] - values[from]) / Double(to - from)
            var furthest = from, distance = 0.0
            for index in (from + 1)..<to {
                let off = abs(values[index] - (values[from] + slope * Double(index - from)))
                if off > distance { distance = off; furthest = index }
            }
            guard distance > tolerance else { continue }
            keep[furthest] = true
            spans.append((from, furthest))
            spans.append((furthest, to))
        }
        return values.indices.filter { keep[$0] }
    }

    /// The line under the filter chip in Spending and Income when money moved into or out of
    /// investment accounts in the range: it counts as neither, so the line says how much is left out.
    /// Nil when nothing moved.
    static func investedNote(_ invested: Int64, currency: String) -> String? {
        guard invested != 0 else { return nil }
        let amount = Money.format(Int64(clamping: invested.magnitude), currency: currency)
        return invested > 0 ? String(localized: "\(amount) moved into investments isn't counted here.")
            : String(localized: "\(amount) taken out of investments isn't counted here.")
    }

    /// Rows that stay in view under a folded list: its totals, and a sentence about them.
    static func staysInView(_ style: ReportRowStyle) -> Bool {
        style == .total || style == .net || style == .note
    }

    static func filterToggle(_ groups: [ReportFilterGroup], _ selected: Set<String>, _ ids: [String], on: Bool) -> Set<String> {
        let all = groups.flatMap(\.items).map(\.id)
        var next = Set(selected.isEmpty ? all : all.filter { selected.contains($0) })
        for id in ids {
            if on { next.insert(id) } else { next.remove(id) }
        }
        if next.count == Set(all).count { return [] }
        if next.isEmpty { return [""] }
        return next
    }

    /// The accounts filter: budget, tracking and closed accounts (only budget accounts for the forecast).
    static func accountFilterGroups(_ ctx: ReportBudget, budgetOnly: Bool) -> [ReportFilterGroup] {
        let groups: [(name: String, budget: Bool, accounts: [ReportAccount])] = [
            (String(localized: "Budget"), true, ctx.accounts.filter { !$0.archived && $0.kind != "tracking" }),
            (String(localized: "Tracking"), false, ctx.accounts.filter { !$0.archived && $0.kind == "tracking" }),
            (String(localized: "Closed"), false, ctx.accounts.filter(\.archived)),
        ]
        return groups.filter { !$0.accounts.isEmpty && (!budgetOnly || $0.budget) }
            .map { ReportFilterGroup(name: $0.name, items: $0.accounts.map { ReportFilterItem(id: $0.id, label: $0.name) }) }
    }

    /// The investments reports' accounts filter: only accounts with holdings, the open ones then the closed.
    static func holdingsFilterGroups(_ ctx: ReportBudget) -> [ReportFilterGroup] {
        let held = ctx.accounts.filter { ctx.held.contains($0.id) }
        let groups: [(name: String, accounts: [ReportAccount])] = [
            (String(localized: "Investments"), held.filter { !$0.archived }),
            (String(localized: "Closed"), held.filter(\.archived)),
        ]
        return groups.filter { !$0.accounts.isEmpty }
            .map { ReportFilterGroup(name: $0.name, items: $0.accounts.map { ReportFilterItem(id: $0.id, label: $0.name) }) }
    }

    /// Names in a sentence: "Broker, Pension".
    static func nameList(_ names: [String]) -> String {
        let separator: String = switch AppLanguage.code {
        case "ar": "، "
        case "ja", "zh-Hans", "zh-Hant": "、"
        default: ", "
        }
        return names.joined(separator: separator)
    }

    /// The categories filter: categories that can hold spending, by group, "Needs a category" last.
    static func categoryFilterGroups(_ ctx: ReportBudget) -> [ReportFilterGroup] {
        ctx.spendingGroups.map { group in
            let items = ctx.categories.filter { $0.group == group && !$0.payment }.map { ReportFilterItem(id: $0.id, label: $0.name) }
            return ReportFilterGroup(name: group, items: group == needsCategory ? items + [ReportFilterItem(id: uncategorized, label: needsCategory)] : items)
        }
    }

    // MARK: Chart models

    static func monthXTick(_ month: String) -> ReportXTick? {
        guard Dates.isMonth(month) else { return nil }
        let name = Dates.shortMonthName(month)
        return ReportXTick(short: name, long: "\(name) \(Dates.year(month))", year: Dates.year(month))
    }

    static func monthTitle(_ month: String) -> String { monthName(month) }
    /// A title for the month still under way: "November 2026 so far".
    static func soFar(_ title: String) -> String { String(localized: "\(title) so far") }
    /// Which of `keys` is this month, still under way, or -1.
    static func partialIndex(_ keys: [String], current: String?) -> Int { current.flatMap { keys.firstIndex(of: $0) } ?? -1 }
    static func plainTick(_ text: String) -> ReportXTick { ReportXTick(short: text, long: text, year: 0) }

    static func columnModel(
        label: String, keys: [String], series: [ReportColumnSeries], format: (Double) -> String, axis: @escaping (Double) -> String, unit: String?,
        grouped: Bool = false, line: ReportLineOverlay? = nil, average: (label: String, value: Double)? = nil,
        xTick: (String, Int) -> ReportXTick? = { key, _ in ReportMath.monthXTick(key) }, title: (String) -> String = { ReportMath.monthTitle($0) },
        current: String? = Dates.currentMonth
    ) -> ReportColumnModel {
        func at(_ s: ReportColumnSeries, _ i: Int) -> Double { i < s.values.count ? s.values[i] : 0 }
        let ticks = columnTicks(count: keys.count, series: series, grouped: grouped, line: line, average: average?.value)
        let partial = partialIndex(keys, current: current)
        let readouts = keys.indices.map { i -> [ReportReadout] in
            var rows = series.filter { at($0, i) != 0 }.map { ReportReadout(label: $0.label, value: format(at($0, i)), color: $0.color) }
            let total = series.reduce(0) { $0 + at($1, i) }
            let overlay: Double? = line.flatMap { i < $0.values.count ? $0.values[i] : nil }
            // A line that is the stack's total (net worth) is its total already.
            if series.count > 1 && !grouped && (overlay == nil || abs((overlay ?? 0) - total) >= 0.005) {
                rows.append(ReportReadout(label: String(localized: "Total"), value: format(total), color: nil))
            }
            if let overlay, let line { rows.append(ReportReadout(label: line.label, value: format(overlay), color: line.color, line: true)) }
            return rows
        }
        let texts = series.map { s in keys.indices.map { format(at(s, $0)) } }
        let lineTexts = line.map { line in keys.indices.map { i -> String? in (i < line.values.count ? line.values[i] : nil).map(format) } }
        return ReportColumnModel(label: label, keys: keys, series: series, grouped: grouped, line: line, average: average?.value,
                                 averageText: average.map { "\($0.label) \(format($0.value))" }, ticks: ticks, tickLabels: ticks.map(axis), unit: unit,
                                 xTicks: keys.enumerated().map { xTick($0.element, $0.offset) },
                                 titles: keys.enumerated().map { $0.offset == partial ? soFar(title($0.element)) : title($0.element) }, readouts: readouts,
                                 texts: texts, lineTexts: lineTexts ?? [], partial: partial, axis: ReportAxisFormat(write: axis))
    }

    /// A column chart's scale: its stacks (or tallest bars, grouped) and line, with zero.
    static func columnTicks(count: Int, series: [ReportColumnSeries], grouped: Bool, line: ReportLineOverlay?, average: Double?) -> [Double] {
        func at(_ s: ReportColumnSeries, _ i: Int) -> Double { i < s.values.count ? s.values[i] : 0 }
        let ups = (0..<count).map { i in grouped ? Swift.max(0, series.map { at($0, i) }.max() ?? 0) : series.reduce(0) { $0 + Swift.max(0, at($1, i)) } }
        let downs = (0..<count).map { i in grouped ? Swift.min(0, series.map { at($0, i) }.min() ?? 0) : series.reduce(0) { $0 + Swift.min(0, at($1, i)) } }
        let lineValues = line?.values.compactMap { $0 } ?? []
        return niceTicks(Swift.min(0, downs.min() ?? 0, lineValues.min() ?? 0),
                         Swift.max(0, ups.max() ?? 0, lineValues.max() ?? 0, average ?? 0))
    }

    static func linesModel(
        label: String, keys: [String], series: [ReportLineSeries], format: (Double) -> String, axis: @escaping (Double) -> String, unit: String?,
        xTick: (String, Int) -> ReportXTick? = { key, _ in ReportMath.monthXTick(key) }, title: (String) -> String = { ReportMath.monthTitle($0) },
        wash: Bool? = nil, current: String? = Dates.currentMonth
    ) -> ReportLinesModel {
        let partial = partialIndex(keys, current: current)
        let known = series.flatMap { $0.values.compactMap { $0 } }
        let ticks = niceTicks(Swift.min(0, known.min() ?? 0), Swift.max(1, known.max() ?? 1))
        func at(_ s: ReportLineSeries, _ i: Int) -> Double? { i < s.values.count ? s.values[i] : nil }
        let readouts = keys.indices.map { i in
            series.compactMap { s in at(s, i).map { ReportReadout(label: s.label, value: format($0), color: s.color, line: true, dashed: s.dashed) } }
        }
        let ends = series.map { s -> String? in
            guard series.count <= 4, let last = s.values.last(where: { $0 != nil }) ?? nil else { return nil }
            return format(last)
        }
        let texts = series.map { s in keys.indices.map { at(s, $0).map(format) } }
        return ReportLinesModel(label: label, keys: keys, series: series, wash: wash ?? (series.count == 1), ticks: ticks, tickLabels: ticks.map(axis),
                                unit: unit, xTicks: keys.enumerated().map { xTick($0.element, $0.offset) },
                                titles: keys.enumerated().map { $0.offset == partial ? soFar(title($0.element)) : title($0.element) },
                                readouts: readouts, endLabels: ends, texts: texts, partial: partial, axis: ReportAxisFormat(write: axis))
    }
}

/// Five steps of magnitude for a heat calendar or treemap.
struct ReportHeatScale: Sendable {
    var cuts: [Int64]?

    func level(_ value: Int64) -> Int {
        guard value > 0, let cuts else { return 0 }
        return 1 + cuts.filter { value > $0 }.count
    }
}

/// A tile placed by `squarify`.
struct ReportTileBox<T> {
    var item: T
    var x: Double
    var y: Double
    var w: Double
    var h: Double
}

// MARK: Engine figures

struct ReportMonth: Sendable {
    var month: String
    var income: Int64
    var spending: Int64
    var netIncome: Int64
    var assets: Int64
    var debt: Int64
    var netWorth: Int64
    var inflow: Int64
    var outflow: Int64
    var categories: ReportAmounts
    var incomeSources: ReportAmounts
    var accounts: ReportAmounts
    /// The month's market changes in the accounts counted: what investments gained or lost by themselves.
    var market: Int64 = 0
    /// Money moved from budget accounts into investment accounts less what came back, left out of spending and income.
    var invested: Int64 = 0
    /// What each investment account owed its broker at the month's end (cash below zero there, a margin
    /// loan). It is in `debt`, and in `assets` on top of the account's balance, which is net of it.
    var margin = ReportAmounts()
}

/// A part of the holdings: a kind, an account or a currency, with its share of what they're worth.
struct PortfolioPart: Equatable, Sendable {
    var key: String
    var parent: String? = nil
    var value: Int64
    var share: Double
    /// For a currency: what is held in it, in that currency, as the engine writes the decimal; nil where any of it isn't known.
    var amount: String? = nil
}

/// An account's cash in one currency: the amount in that currency, and its value in the budget's.
struct PortfolioCash: Equatable, Sendable {
    var currency: String
    var amount: String?
    var value: Int64
}

/// What an account's balance was in at a month's end: its holdings by kind, cash, income still to
/// be paid, and what the balance has moved since the prices. Together they are the balance.
struct PortfolioParts: Equatable, Sendable {
    var month: String
    var asOf: String
    var byKind: [PortfolioPart]
    var cash: Int64
    var accrued: Int64
    var rest: Int64
    var funds = false
    var moved: Int64 = 0
}

/// How the accounts did over the range, together.
struct PortfolioTotal: Equatable, Sendable {
    var start: Int64
    var end: Int64
    var put: Int64
    var gain: Int64
    var rate: Double?
    /// The yearly rate, for a range over twelve months.
    var yearly: Double?
    var days: Int
    /// The gains realised by trades in the range; nil where no account has its trades on record.
    var realised: Int64?
}

struct ReportMonthSplit: Equatable, Sendable {
    var start: Int64
    var put: Int64
    var gain: Int64
}

struct PortfolioMonth: Equatable, Sendable {
    var month: String
    var value: Int64
    var gain: Int64
    var put: Int64
    /// Each account's value at the month's end, from the month it joins.
    var byAccount: ReportAmounts
    var realised: Int64?
    var split: [String: ReportMonthSplit] = [:]
    var rate: Double? = nil
}

/// One account with holdings over the range.
struct PortfolioAccount: Equatable, Sendable {
    var accountId: String
    /// "ibkr", "simplefin", "file" or "manual".
    var source: String
    var sourceAccount: String
    var asOf: String
    /// The first day it was valued.
    var joined: String
    var start: Int64
    var end: Int64
    var put: Int64
    var gain: Int64
    var rate: Double?
    var estimatedDays: Int
    var missing: [String]
    /// Valued only when it's updated, so a gain lands in the month of the next update.
    var sparse: Bool
    /// What its balance was in just before the range and at its end, where that is known.
    var startParts: PortfolioParts?
    var endParts: PortfolioParts?
    var realised: Int64?
    /// Its cash today, by currency; empty for an account nothing keeps holdings for, or from an engine that doesn't say.
    var cash: [PortfolioCash] = []
}

/// Today's holdings across the accounts.
struct AllocationComponent: Equatable, Sendable {
    var account: String
    var kind: String
    var instrument: String
    var currency: String
    var value: Int64
}

struct ReportReconciliation: Equatable, Sendable {
    var account: String
    var asOf: String
    var statement, ledger, moved: Int64
}

struct PortfolioAllocation: Equatable, Sendable {
    var asOf: String
    var total: Int64
    var count: Int
    var cash: Int64
    var accrued: Int64
    var cost: Int64?
    var unrealised: Int64?
    var unrealisedRate: Double?
    var largestShare: Double?
    var topFiveShare: Double?
    var byKind: [PortfolioPart]
    var byAccount: [PortfolioPart]
    var byCurrency: [PortfolioPart]
    var byInstrument: [PortfolioPart] = []
    var net: Int64? = nil
    var balance: Int64? = nil
    var positiveTotal: Int64? = nil
    var balanceOn = ""
    var reconcile: [ReportReconciliation] = []
    var components: [AllocationComponent] = []
}

struct ReportPosition: Hashable, Sendable {
    var account: String
    var date: String
    var value: Int64
    var currency: String
    var amount: String?
    var cost: Int64?
    var gain: Int64?
}

/// A holding, merged across the accounts that have it.
struct PortfolioHolding: Equatable, Sendable {
    var positions: [ReportPosition] = []
    var key: String
    var symbol: String
    var name: String
    var group: String
    var one: String
    var currency: String
    var value: Int64
    var cost: Int64?
    var gain: Int64?
    var rate: Double?
    var share: Double
    var accounts: [String]
    /// What it is, as the engine names it in English ("ETF", "Call option", "Stock"); empty from an engine that doesn't say.
    var instrument: String = ""
    /// What it is worth in its own currency, as the engine writes the decimal; nil where that isn't known.
    var amount: String? = nil
}

struct PortfolioIncomeMonth: Equatable, Sendable {
    var month: String
    var dividends: Int64
    var interest: Int64
    var tax: Int64
    var fees: Int64
    var other: Int64
    /// The month's commissions on trades; nil where they aren't known by the month.
    var commissions: Int64?
}

/// What one account earned and was charged over the range.
struct PortfolioIncomeAccount: Equatable, Sendable {
    var untied: Int64? = nil
    var accountId: String
    var dividends: Int64
    var interest: Int64
    var tax: Int64
    var fees: Int64
    var other: Int64
    /// The commissions on its trades in the range: by the month where known, else its statement's total, else nil.
    var commissions: Int64?
}

/// The dividends a holding paid over the range, and the tax withheld from them.
struct ReportPayment: Equatable, Sendable {
    var account: String
    var month: String
    var dividends: Int64
    var tax: Int64
}
struct PortfolioIncomeHolding: Equatable, Sendable {
    var payments: [ReportPayment] = []
    var key: String
    var symbol: String
    var name: String
    var dividends: Int64
    var tax: Int64
    /// What it is worth today, where it's still held, and the dividends over that (the engine's `yield`).
    var value: Int64?
    var yieldRate: Double?
}

/// The commissions on an account's trades over its statement, for an account whose trades aren't known by the month.
struct PortfolioCommission: Equatable, Sendable {
    var accountId: String
    var from: String
    var to: String
    var amount: Int64
}

/// What the accounts earned and were charged over the range.
struct PortfolioIncome: Equatable, Sendable {
    var months: [PortfolioIncomeMonth]
    /// Each account with income on record, in the order of `reporting`; together they are the totals.
    var byAccount: [PortfolioIncomeAccount]
    /// Dividends by holding, largest first.
    var byHolding: [PortfolioIncomeHolding]
    var dividends: Int64
    var interest: Int64
    var tax: Int64
    var fees: Int64
    var other: Int64
    /// Dividends and interest over the average value of the accounts that report them (the engine's `yield`).
    var yieldRate: Double?
    var commissions: [PortfolioCommission]
    /// The accounts with income on record, and the ones without.
    var reporting: [String]
    var silent: [String]
}

/// The engine's `investmentsReport` (crates/urbudget-core investment_stats.rs).
struct Portfolio: Equatable, Sendable {
    var from: String
    var to: String
    var total: PortfolioTotal
    var months: [PortfolioMonth]
    var accounts: [PortfolioAccount]
    var allocation: PortfolioAllocation
    var holdings: [PortfolioHolding]
    var income: PortfolioIncome
    /// Open investment accounts nothing keeps holdings for.
    var unfilled: [String]
}

struct ReportPayeeSpend: Equatable, Sendable {
    var name: String
    var amount: Int64
    var count: Int64
    /// The category most of its spending went to; none for a payee with refunds alone.
    var category: String? = nil
}

struct ReportData: Sendable {
    var months: [ReportMonth]
    var categories: ReportAmounts
    var incomeSources: ReportAmounts
    /// Spending by payee, most first.
    var payees: [ReportPayeeSpend]
    var days: ReportAmounts
    var income: Int64
    var spending: Int64
    var transactionCount: Int64?
    var ageOfMoney: Int64?
    var openingAccounts: ReportAmounts?
    var ageOfMoneyByMonth: [String: Int64?]
    /// The range's money moved into investment accounts less what came back: positive when more went in.
    /// It counts as neither spending nor income.
    var invested: Int64 = 0
    /// What each investment account owed its broker just before the range starts.
    var openingMargin = ReportAmounts()
}

struct ReportAccount: Equatable, Sendable {
    var id: String
    var name: String
    var kind: String
    var archived: Bool
    var onBudget: Bool
    var inNetWorth: Bool
    var chosenType: String
    var importedType: String
    var openingBalance: Int64

    func type(_ balance: Int64? = nil) -> String {
        ReportMath.accountType(chosen: chosenType, imported: importedType, kind: kind, balance: balance ?? openingBalance)
    }
}

struct ReportCategory: Equatable, Sendable {
    var id: String
    var name: String
    var group: String
    var payment: Bool
}

/// What reports need from a budget snapshot: names, groups in order, accounts and the first month with data.
struct ReportBudget: Sendable {
    var currency: String
    var accounts: [ReportAccount]
    /// The budget's own categories, in their saved order (no report-only bucket).
    var categories: [ReportCategory]
    /// Group and name of every category, the "Needs a category" bucket included.
    var groupOf: [String: String]
    var nameOf: [String: String]
    /// Groups that can hold spending, in budget order, "Needs a category" last.
    var spendingGroups: [String]
    var earliestMonth: String
    var accountsById: [String: ReportAccount]
    /// The currency over a money axis, unless amounts are shown without one.
    var axisUnit: String?
    /// The accounts something keeps holdings for.
    var held: Set<String> = []
    /// A transfer schedule's two accounts (its own, then the one it moves money to or from), by
    /// schedule id: Forecast names a transfer with no payee after its other end, as the register does.
    var scheduleEnds: [String: [String]] = [:]

    init(currency: String, accounts: [ReportAccount], categories: [ReportCategory], groupOf: [String: String], nameOf: [String: String],
         spendingGroups: [String], earliestMonth: String) {
        self.currency = currency
        self.accounts = accounts
        self.categories = categories
        self.groupOf = groupOf
        self.nameOf = nameOf
        self.spendingGroups = spendingGroups
        self.earliestMonth = earliestMonth
        accountsById = Dictionary(accounts.map { ($0.id, $0) }, uniquingKeysWith: { _, last in last })
        // Without the direction marks Arabic adds around an amount, which aren't a currency sign.
        let zero = Money.plainExact(0, currency: currency)
        axisUnit = zero.contains { !("0"..."9").contains($0) && !".,' -".contains($0) } ? currency : nil
    }

    func money(_ cents: Int64) -> String { Money.format(cents, currency: currency) }
    func money(rounding cents: Double) -> String { Money.format(ReportMath.jround(cents), currency: currency) }
    /// "+12.00" for a gain, kept whole left to right in Arabic.
    func signed(_ cents: Int64) -> String { Self.signed(cents, currency: currency) }

    /// The same, for a model that keeps amounts and words them later.
    static func signed(_ cents: Int64, currency: String) -> String {
        Money.plus(cents, currency: currency)
    }

    /// A group's colour: the first seven groups in budget order have their own.
    func colorOf(_ group: String) -> Int {
        if let index = spendingGroups.firstIndex(of: group), index <= 6 { return index }
        return ReportColors.other
    }

    func accountName(_ id: String?) -> String { id.flatMap { accountsById[$0]?.name } ?? "" }

    /// A transfer with no payee, named after the account at its other end from `account`'s side
    /// ("To: Auto Loan"): by its schedule, else by the budget account at the other end; nil when
    /// it isn't a transfer.
    func transferTitle(schedule: String?, peer: String? = nil, from account: String, amount: Int64) -> String? {
        if let schedule, let ends = scheduleEnds[schedule], ends.count == 2 {
            return transferLabel(amount: amount, accountName(ends[0] == account ? ends[1] : ends[0]))
        }
        return peer.map { transferLabel(amount: amount, accountName($0)) }
    }
}

// MARK: Ranges and filters

enum ReportRangePreset: String, CaseIterable, Hashable, Sendable {
    case thisMonth, lastMonth, last3, last6, last12, ytd, lastYear, all, custom
    /// A period stepped through with the arrows: one month, or a calendar quarter or year.
    case month, quarter, year

    var label: String {
        switch self {
        case .month: return String(localized: "Month")
        case .quarter: return String(localized: "Quarter")
        case .year: return String(localized: "Year")
        case .thisMonth: return String(localized: "This month")
        case .lastMonth: return String(localized: "Last month")
        case .last3: return String(localized: "Last 3 months")
        case .last6: return String(localized: "Last 6 months")
        case .last12: return String(localized: "Last 12 months")
        case .ytd: return String(localized: "Year to date")
        case .lastYear: return String(localized: "Last year")
        case .all: return String(localized: "All dates")
        case .custom: return String(localized: "Custom range")
        }
    }
}

/// Inclusive months ("YYYY-MM"); an empty end means unbounded.
struct ReportRange: Hashable, Sendable {
    var preset: ReportRangePreset
    var from: String
    var to: String
}

/// What a range is, for stepping it and naming it: one month, a calendar quarter or year, some
/// other run of months (which slides a month at a time), or everything.
enum ReportPeriodKind: Hashable, Sendable {
    case month, quarter, year
    case months(Int)
    case all
}

/// Twelve months of spending as small columns over a report, the months it covers marked: a tap
/// on a column goes to that month.
struct ReportStripModel: Hashable, Sendable {
    /// The months, oldest first, as "YYYY-MM".
    var months: [String]
    var labels: [String]
    var values: [Int64]
    /// Each column read out: "October 2026, 5,532.07".
    var texts: [String]
    /// The columns the report covers; nil when it covers none of them.
    var selected: ClosedRange<Int>?
    /// Every column is named, or every second one counted back from the last, where the names are long.
    var labelStep = 1
    /// How a single month compares with the one before it.
    var note: String? = nil

    func labelled(_ index: Int) -> Bool { (months.count - 1 - index) % Swift.max(1, labelStep) == 0 }
}

struct ReportFilterItem: Identifiable, Hashable, Sendable {
    var id: String
    var label: String
}

struct ReportFilterGroup: Identifiable, Hashable, Sendable {
    var name: String
    var items: [ReportFilterItem]
    var id: String { name }
}

// MARK: Chart models

/// An x-axis label: "Oct", or "Oct 26" when the year changes; `year` is 0 for labels that aren't months.
struct ReportXTick: Hashable, Sendable {
    var short: String
    var long: String
    var year: Int
}

/// One line of a chart's readout, the phone's stand-in for the desktop's hover tooltip.
struct ReportReadout: Hashable, Sendable {
    var label: String
    var value: String
    var color: Int?
    var line = false
    var dashed = false
}

struct ReportLegendItem: Hashable, Sendable {
    var label: String
    var color: Int
    var line = false
    var dashed = false
}

struct ReportColumnSeries: Hashable, Sendable {
    var key: String
    var label: String
    var color: Int
    var values: [Double]
}

struct ReportLineOverlay: Hashable, Sendable {
    var label: String
    var color: Int
    var values: [Double?]
}

struct ReportColumnModel: Hashable, Sendable {
    var label: String
    var keys: [String]
    var series: [ReportColumnSeries]
    var grouped: Bool
    var line: ReportLineOverlay?
    var average: Double?
    var averageText: String?
    var ticks: [Double]
    var tickLabels: [String]
    var unit: String?
    var xTicks: [ReportXTick?]
    var titles: [String]
    var readouts: [[ReportReadout]]
    /// Each series' value at each key, formatted, for VoiceOver.
    var texts: [[String]]
    var lineTexts: [String?]
    /// The month still under way (drawn lighter, never opened on), or -1.
    var partial = -1
    /// How the axis writes a value, to relabel it when series are hidden.
    var axis: ReportAxisFormat? = nil

    /// The column a chart opens on: the latest, unless it's the month still under way.
    var opening: Int { partial == keys.count - 1 && keys.count > 1 ? keys.count - 2 : keys.count - 1 }

    /// The chart with the series named in `hidden` taken out (by their legend label), rescaled to
    /// what's left. The total and the average are about every series, so they go too. Hiding
    /// everything hides nothing.
    func without(_ hidden: Set<String>) -> ReportColumnModel {
        if hidden.isEmpty { return self }
        let kept = series.indices.filter { !hidden.contains(series[$0].label) }
        let overlay = line.flatMap { hidden.contains($0.label) ? nil : $0 }
        if kept.isEmpty && overlay == nil { return self }
        var copy = self
        copy.series = kept.map { series[$0] }
        copy.texts = kept.map { $0 < texts.count ? texts[$0] : [] }
        copy.line = overlay
        if overlay == nil { copy.lineTexts = [] }
        copy.average = nil
        copy.averageText = nil
        if let axis {
            copy.ticks = ReportMath.columnTicks(count: keys.count, series: copy.series, grouped: grouped, line: overlay, average: nil)
            copy.tickLabels = copy.ticks.map(axis.write)
        }
        copy.readouts = readouts.map { row in row.filter { !hidden.contains($0.label) && $0.color != nil } }
        return copy
    }
}

/// How an axis writes a value, kept with a chart's model so its ticks can be written again. It takes
/// no part in telling two models apart: the ticks and their labels already do.
struct ReportAxisFormat: Hashable, @unchecked Sendable {
    var write: (Double) -> String
    static func == (a: ReportAxisFormat, b: ReportAxisFormat) -> Bool { true }
    func hash(into hasher: inout Hasher) {}
}

struct ReportLineSeries: Hashable, Sendable {
    var key: String
    var label: String
    var color: Int
    var values: [Double?]
    var dashed = false
}

struct ReportLinesModel: Hashable, Sendable {
    var label: String
    var keys: [String]
    var series: [ReportLineSeries]
    var wash: Bool
    var ticks: [Double]
    var tickLabels: [String]
    var unit: String?
    var xTicks: [ReportXTick?]
    var titles: [String]
    var readouts: [[ReportReadout]]
    var endLabels: [String?]
    /// Each series' value at each key, formatted, for VoiceOver.
    var texts: [[String?]]
    /// The month still under way (its stretch of line dashed), or -1.
    var partial = -1
    var axis: ReportAxisFormat? = nil

    /// The point a chart opens on: the latest, unless it's the month still under way.
    var opening: Int { partial == keys.count - 1 && keys.count > 1 ? keys.count - 2 : keys.count - 1 }

    /// The chart with the lines named in `hidden` taken out, rescaled to what's left. Hiding
    /// everything hides nothing.
    func without(_ hidden: Set<String>) -> ReportLinesModel {
        if hidden.isEmpty { return self }
        let kept = series.indices.filter { !hidden.contains(series[$0].label) }
        if kept.isEmpty { return self }
        var copy = self
        copy.series = kept.map { series[$0] }
        copy.texts = kept.map { $0 < texts.count ? texts[$0] : [] }
        copy.endLabels = kept.map { $0 < endLabels.count ? endLabels[$0] : nil }
        if let axis {
            let known = copy.series.flatMap { $0.values.compactMap { $0 } }
            copy.ticks = ReportMath.niceTicks(Swift.min(0, known.min() ?? 0), Swift.max(1, known.max() ?? 1))
            copy.tickLabels = copy.ticks.map(axis.write)
        }
        copy.readouts = readouts.map { row in row.filter { !hidden.contains($0.label) } }
        return copy
    }
}
