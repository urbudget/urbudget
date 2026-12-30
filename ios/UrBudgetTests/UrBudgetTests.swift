import CoreText
import SwiftUI
import UIKit
import XCTest
@testable import UrBudget

final class JSONTests: XCTestCase {
    func testRoundTripKeepsIntegersBooleansAndUnknownFields() throws {
        let parsed = try JSON.parse(#"{"a":9007199254740993,"b":true,"c":1.5,"d":null,"e":[1,"x"],"f":{"g":"h"}}"#)
        XCTAssertEqual(parsed["a"], .int(9_007_199_254_740_993))
        XCTAssertEqual(parsed["b"], .bool(true))
        XCTAssertEqual(parsed["c"], .double(1.5))
        XCTAssertTrue(parsed["d"].isNull && parsed.has("d"))
        XCTAssertEqual(try JSON.parse(parsed.serialized()), parsed)
    }
}

final class CreditLimitTests: XCTestCase {
    func testACardsLimitIsKeptInCents() {
        let card: JSON = ["id": "visa", "kind": "credit", "accountType": "creditCard", "creditLimit": 1_000_000]
        XCTAssertEqual(AccountTypes.creditLimit(card), 1_000_000)
        XCTAssertNil(AccountTypes.creditLimit(["id": "visa", "kind": "credit"]), "No limit")
    }

    func testATypedLimitIsOptionalAndAboveZero() throws {
        Money.configure(budget: ["currency": "SAR"])
        XCTAssertEqual(try AccountTypes.parseCreditLimit("10,000"), 1_000_000)
        XCTAssertNil(try AccountTypes.parseCreditLimit(" "))
        XCTAssertThrowsError(try AccountTypes.parseCreditLimit("-500"))
        XCTAssertThrowsError(try AccountTypes.parseCreditLimit("0"))
    }

    func testTheLimitSurvivesSavingAndAnEditThatDoesNotKnowIt() throws {
        var budget = try JSON.parse(#"{"accounts":[{"id":"visa","name":"Visa","kind":"credit","accountType":"creditCard","openingBalance":0,"creditLimit":1000000,"futureField":"kept"}]}"#)
        budget = try JSON.parse(budget.serialized())
        XCTAssertEqual(budget.row("accounts", id: "visa")?["creditLimit"], .int(1_000_000))
        // The edit form's fields merge into the record, as Edit account saves them.
        try budget.upsertRecord("accounts", ["id": "visa", "name": "Visa card", "accountType": "creditCard", "note": "",
                                             "openingBalance": 0, "archived": false, "netWorth": true])
        budget = try JSON.parse(budget.serialized())
        let visa = try XCTUnwrap(budget.row("accounts", id: "visa"))
        XCTAssertEqual(visa.text("name"), "Visa card")
        XCTAssertEqual(AccountTypes.creditLimit(visa), 1_000_000)
        XCTAssertEqual(visa.text("futureField"), "kept")
    }
}

final class MoneyTests: XCTestCase {
    func testWholeCurrenciesKeepExactAmountsAcrossFormatsAndKeypad() throws {
        defer { Money.configure(budget: ["currency": "SAR"]) }
        Money.configure(budget: ["currency": "VND", "numberFormat": ["decimal": ",", "group": ".", "symbol": "after"]])
        let dong = Money.currencySymbol("VND")
        // A6-F15: a no-break space keeps the symbol with its amount.
        XCTAssertEqual(money(-2_500_000, "VND"), "-25.000\u{00A0}\(dong)")
        XCTAssertEqual(money(0, "VND"), "0\u{00A0}\(dong)")
        XCTAssertEqual(money(2_500_050, "VND"), "25.000,50\u{00A0}\(dong)")
        XCTAssertEqual(money(2_500_000, "USD"), "25.000,00\u{00A0}$")
        XCTAssertEqual(Money.editable(-2_500_000), "-25000")
        XCTAssertEqual(Money.editable(500, isRate: true), "5,00")
        for amount: Int64 in [0, 1, -5, -2_500_000, 2_500_050, 1_000_000_000_000] {
            XCTAssertEqual(try Money.parse(Money.editable(amount)), amount)
        }
        let pad = PadState(2_500_000)
        for key in ["+", "1", "5", "0"] { pad.press(key) }
        XCTAssertEqual(pad.display, "25000 + 150")
        XCTAssertEqual(pad.cents, 2_515_000)
        Money.configure(budget: ["currency": "USD", "numberFormat": ["symbol": "none"]])
        XCTAssertEqual(money(123_400, "JPY"), "1,234")
        XCTAssertEqual(money(-100, "KRW"), "-1")
        XCTAssertEqual(money(123_400, "USD"), "1,234.00")
        XCTAssertEqual(Money.editable(123_400), "1234.00")
        XCTAssertEqual(money(Int64.min, "VND"), "-92,233,720,368,547,758.08")
    }

    func testWholeUnitEntryMatchesTextFieldsAndBackspace() throws {
        defer { Money.configure(budget: ["currency": "SAR"]) }
        for code in CurrencyText.wholeCurrencies {
            Money.configure(budget: ["currency": .string(code)])
            let pad = PadState(1250)
            XCTAssertEqual(pad.cents, 1250)
            var prefix = ""
            for digit in "12005600" {
                prefix.append(digit)
                pad.press(String(digit))
                XCTAssertEqual(pad.cents, try Money.parse(prefix), code)
                XCTAssertEqual(pad.display, prefix)
            }
            for _ in 0..<2 { pad.press("⌫") }
            XCTAssertEqual(pad.cents, 12_005_600)
            pad.press("00")
            XCTAssertEqual(pad.cents, 1_200_560_000)
            pad.set(1250)
            for key in ["+", "2", "×", "3", "="] { pad.press(key) }
            XCTAssertEqual(pad.cents, 1850)
            for key in ["+", "1", "÷", "4", "="] { pad.press(key) }
            XCTAssertEqual(pad.cents, 1875)
        }
        XCTAssertEqual(AmountPad.press("123456789.00", "00", currency: "VND"), "123456789.00")
        XCTAssertEqual(AmountPad.press("1234567890.00", "5", currency: "VND"), "1234567890.00")
    }

    func testFormatsAndParsesInTheBudgetsFormat() throws {
        Money.configure(budget: ["currency": "USD"])
        XCTAssertEqual(money(123_456, "USD"), "$1,234.56")
        // A6-F59: a word joiner keeps the minus with the symbol after it.
        XCTAssertEqual(money(-5, "USD"), "-\u{2060}$0.05")
        Money.configure(budget: ["currency": "SAR"])
        XCTAssertEqual(money(123_456, "SAR"), "1,234.56\u{00A0}SAR")
        XCTAssertEqual(try Money.parse("1,234.5"), 123_450)
        XCTAssertEqual(try Money.parse("-12"), -1200)
        XCTAssertThrowsError(try Money.parse("12.345"))
        XCTAssertEqual(Money.editable(-1234), "-12.34")
        XCTAssertEqual(Money.editable(5), "0.05")
    }

    func testDecimalCommaBudgets() throws {
        Money.configure(budget: ["currency": "EUR", "numberFormat": ["decimal": ",", "group": ".", "symbol": "after"]])
        XCTAssertEqual(money(123_456, "EUR"), "1.234,56\u{00A0}€")
        XCTAssertEqual(try Money.parse("1.234,56"), 123_456)
        Money.configure(budget: ["currency": "SAR"])
    }

    func testDoubleZeroTypesTwoZeros() {
        XCTAssertEqual(AmountPad.press(AmountPad.press("", "5"), "00"), "5.00")
        XCTAssertEqual(AmountPad.press("", "00"), "0.00")
        XCTAssertEqual(AmountPad.press("1.00 +", "00"), "1.00 + 0.00")
        let pad = PadState(1_250)
        pad.press("00")
        XCTAssertEqual(pad.cents, 0, "A seeded amount is replaced by the first digits, as by a single zero")
    }

    func testKeypadWorksSumsInCents() {
        var text = ""
        for key in ["1", "2", "3", "4", "+", "5", "0", "0", "×", "2"] { text = AmountPad.press(text, key) }
        XCTAssertEqual(text, "12.34 + 5.00 × 0.02")
        XCTAssertEqual(AmountPad.value(text), 1244)
        XCTAssertEqual(AmountPad.press("12.34", "⌫"), "1.23")
        XCTAssertEqual(AmountPad.value("10.00 ÷ 3.00"), 333)
        XCTAssertNil(AmountPad.value("10.00 ÷ 0.00"))
        XCTAssertNil(AmountPad.value("10.00 +"))
    }

    func testDates() {
        XCTAssertEqual(Dates.addMonths("2026-01", -1), "2025-12")
        XCTAssertEqual(Dates.monthBounds("2026-02").1, "2026-02-28")
        XCTAssertEqual(Dates.dayLabel("2026-10-21", monthFirst: true), "Wednesday, October 21, 2026")
        XCTAssertEqual(Dates.dayLabel("2026-10-21", monthFirst: false), "Wednesday, 21 October 2026")
    }

    /// Days are read and written from their digits, not by a date formatter: every day must come
    /// out as the formatter has it, and nothing but a day written exactly so is one.
    func testDaysAreReadAndWrittenAsADateFormatterDoes() {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.calendar = Calendar(identifier: .gregorian)
        formatter.timeZone = TimeZone(identifier: "UTC")
        formatter.dateFormat = "yyyy-MM-dd"
        // Every day of 1896 to 2104 (leap centuries and not), and a day in each month of years far off.
        var date = formatter.date(from: "1896-01-01")!
        let end = formatter.date(from: "2105-01-01")!
        while date < end {
            let iso = formatter.string(from: date)
            XCTAssertEqual(Dates.day(iso), date, iso)
            XCTAssertEqual(Dates.iso(date), iso)
            XCTAssertEqual(Dates.iso(date.addingTimeInterval(86_399.5)), iso, "The day's last moment is still that day")
            date.addTimeInterval(86_400)
        }
        for year in [1600, 1601, 1700, 1899, 2400, 9999] {
            for month in 1...12 {
                for day in [1, 28] {
                    let iso = String(format: "%04d-%02d-%02d", year, month, day)
                    XCTAssertEqual(Dates.day(iso), formatter.date(from: iso), iso)
                    XCTAssertEqual(Dates.day(iso).map(Dates.iso), iso)
                }
            }
        }
        // Before 1600 the formatter still answers.
        XCTAssertEqual(Dates.day("1500-03-01"), formatter.date(from: "1500-03-01"))
        XCTAssertEqual(Dates.iso(formatter.date(from: "1500-03-01")!), "1500-03-01")
        XCTAssertEqual(Dates.day("2024-02-29").map(Dates.iso), "2024-02-29")
        for wrong in ["", "2026-02-29", "2100-02-29", "2026-13-01", "2026-00-10", "2026-04-31", "2026-10-00", "2026-1-05",
                      "2026/10/21", "2026-10-21T", " 2026-10-2", "٢٠٢٦-١٠-٢١", "2026-10-2a", "20261021", "2026-10"] {
            XCTAssertNil(Dates.day(wrong), wrong)
        }
        XCTAssertFalse(Dates.isMonth("2026-13"))
        XCTAssertEqual(Dates.addDays("2024-02-28", 2), "2024-03-01")
        XCTAssertEqual(Dates.addMonths("2026-12", 1), "2027-01")
    }

    /// An empty day field (`DayField`, a payoff plan's first due date before its suggestion) takes
    /// today when its calendar opens, as the calendar shows it chosen, kept inside the days the
    /// field allows; the calendar shows it at its local midnight, the moment a tap on a day gives,
    /// not the time it was opened. A day already set starts on itself.
    func testAnEmptyDaysCalendarStartsOnTodaysLocalMidnight() {
        XCTAssertEqual(Dates.pickerStart("", today: "2026-12-20"), "2026-12-20")
        XCTAssertEqual(Dates.pickerStart("", earliest: "2027-01-05", today: "2026-12-20"), "2027-01-05")
        XCTAssertEqual(Dates.pickerStart("", latest: "2026-12-01", today: "2026-12-20"), "2026-12-01")
        XCTAssertEqual(Dates.pickerStart("", earliest: "2026-11-20", latest: "2026-12-31", today: "2026-12-20"), "2026-12-20")
        XCTAssertEqual(Dates.pickerStart("", earliest: "", latest: "", today: "2026-12-20"), "2026-12-20")
        XCTAssertEqual(Dates.pickerStart("2026-03-04", earliest: "2026-12-01", today: "2026-12-20"), "2026-03-04")
        // By default today on this device, as the picker shows it: its local midnight, and back.
        let start = Dates.pickerDate(Dates.pickerStart(""))
        XCTAssertEqual(start, Calendar.current.startOfDay(for: Date()))
        XCTAssertEqual(Dates.fromPicker(start), Dates.today)
    }
}

final class CategoryStatusTests: XCTestCase {
    func testCompactCategoryKeepsProgressAndOverspending() {
        let budget: JSON = ["currency": "USD", "categories": [
            ["id": "a", "group": "Home", "name": "Savings", "target": 10_000, "goal": ["goal_type": "TBD"]],
            ["id": "b", "group": "Home", "name": "Repairs"]
        ]]
        let summary: JSON = ["categories": [
            ["id": "a", "assigned": 2500, "available": 2500, "needed": 0, "targetProgress": 25, "availableIndicator": "progress",
             "hasTarget": true, "targetLine": ["kind": "onTrack", "text": "On track"]],
            ["id": "b", "available": -300, "availableIndicator": "cash", "status": "negative"]
        ]]
        let rows = buildBudgetModel(budget: budget, summary: summary, month: "2026-10").groups.flatMap(\.rows)
        let partial = rows.first { $0.id == "a" }
        XCTAssertEqual(partial?.detail, "On track")
        XCTAssertEqual(partial?.progress, 25)
        XCTAssertEqual(partial?.needs, true)
        let overspent = rows.first { $0.id == "b" }
        XCTAssertEqual(overspent?.indicator, "cash")
        XCTAssertEqual(overspent?.needs, false)
    }

    /// A balance by a date, its month's share set aside: on track, with more left to save. The
    /// progress and the words are the engine's row's.
    func testMonthlyShareCanBeFundedWithMoreLeftToSave() throws {
        let budget: JSON = ["schemaVersion": 2, "name": "Share", "currency": "USD", "transactions": [], "accounts": [],
                            "assignments": [["month": "2026-10", "categoryId": "trip", "amount": 2500]],
                            "categories": [["id": "trip", "name": "Trip", "group": "Saving", "target": 10_000,
                                            "goal": ["goal_type": "TBD", "goal_target_date": "2027-01-31", "goal_creation_month": "2026-10-01"]]]]
        let summary = try NativeCore.engine("calculate", budget: budget, params: ["month": "2026-10", "asOfMonth": "2026-10"])
        let state = CategoryStatus(summary: try XCTUnwrap(summary.rows("categories").first { $0.text("id") == "trip" }))
        XCTAssertEqual(state.progress, 25)
        XCTAssertEqual(state.line?.kind, "onTrack")
        XCTAssertEqual(state.line?.words(currency: "USD", monthFirst: false), "On track")
        let inactive = CategoryStatus(summary: ["availableIndicator": "none", "needed": 0])
        XCTAssertNil(inactive.progress)
        XCTAssertNil(inactive.line)
    }

    /// The pill's state, what's needed and the words are the engine's (domain.rs `CategoryStatus`,
    /// funding/row_words.rs); the app fills in the amount in its money format.
    func testTheStateAndTheWordsAreTheEngines() throws {
        let budget: JSON = ["schemaVersion": 2, "name": "States", "currency": "USD", "transactions": [], "accounts": [],
                            "assignments": [["month": "2026-10", "categoryId": "food", "amount": 2000]],
                            "categories": [["id": "food", "name": "Food", "group": "Everyday", "target": 10_000]]]
        let summary = try NativeCore.engine("calculate", budget: budget, params: ["month": "2026-10"])
        let row = try XCTUnwrap(summary.rows("categories").first { $0.text("id") == "food" })
        let short = CategoryStatus(summary: row)
        XCTAssertEqual(short.status, "underfunded")
        XCTAssertEqual(short.needed, 8000)
        XCTAssertEqual(short.line?.words(currency: "USD", monthFirst: false),
                       "\(money(8000, "USD")) more needed by the 31st", "a monthly target is due on the month's last day")
    }

    /// The Assign keypad's "Needed": a card payment category's too, the engine's figure for what
    /// the card needs, as its Budget row says it.
    func testTheAssignKeypadsNeededForACardIsTheEngines() throws {
        let budget: JSON = ["schemaVersion": 2, "name": "Card", "currency": "USD", "transactions": [], "assignments": [
            ["month": "2026-12", "categoryId": "pay-card", "amount": 10_000],
        ], "accounts": [
            ["id": "card", "name": "Card", "kind": "credit", "accountType": "creditCard", "onBudget": true, "openingBalance": -30_000, "archived": false],
            ["id": "checking", "name": "Checking", "kind": "cash", "accountType": "checking", "onBudget": true, "openingBalance": 100_000, "archived": false],
        ], "categories": [
            ["id": "pay-card", "name": "Card", "group": "Credit Card Payments", "target": 0, "paymentAccountId": "card"],
        ]]
        let summary = try NativeCore.engine("calculate", budget: budget, params: ["month": "2026-12"])
        let row = try XCTUnwrap(summary.rows("categories").first { $0.text("id") == "pay-card" })
        let state = CategoryStatus(summary: row)
        XCTAssertEqual(row.long("needed"), 20_000, "what the card owes beyond what's set aside")
        XCTAssertEqual(state.needed, 20_000, "the same Needed the Budget row shows")
    }

    /// Reduce overfunding leaves what earlier months' bills not entered yet (`earlierScheduled`)
    /// will take: the engine's removable surplus says so, and the row reads it.
    func testEarlierMonthsBillsCountWithTheMonthsSchedules() {
        let food: JSON = ["id": "food", "target": 10_000]
        var over: JSON = ["removableSurplus": 2_000, "assigned": 12_000, "available": 17_000, "targetFundingRequired": 10_000, "upcoming": 0,
                          "targetPeriod": ["funded": 10_000, "total": 10_000]]
        XCTAssertTrue(EffectiveTarget.overfunded(category: food, summary: over))
        over["earlierScheduled"] = 18_000
        over["removableSurplus"] = 0
        XCTAssertFalse(EffectiveTarget.overfunded(category: food, summary: over), "the bills take 13,000 of this month's 12,000")
        // A card payment's too.
        let card: JSON = ["id": "pay-card", "target": 0, "paymentAccountId": "card"]
        var paid: JSON = ["removableSurplus": 2_000, "assigned": 5_000, "available": 5_000, "targetFundingRequired": 3_000, "upcoming": 0]
        XCTAssertTrue(EffectiveTarget.overfunded(category: card, summary: paid))
        paid["earlierScheduled"] = 6_000
        paid["removableSurplus"] = 0
        XCTAssertFalse(EffectiveTarget.overfunded(category: card, summary: paid))
    }

    /// What Reduce overfunding would take (Request 69), as desktop's effectiveTarget.test.ts has
    /// it: the budget's Overfunded view counts exactly the categories with some.
    func testOverfundedBySaysWhatReduceOverfundingWouldTake() {
        func check(_ category: JSON, _ row: JSON, _ amount: Int64, _ why: String) {
            XCTAssertEqual(EffectiveTarget.overfundedBy(category: category, summary: row), amount, why)
            XCTAssertEqual(EffectiveTarget.overfunded(category: category, summary: row), amount > 0, why)
        }
        // 100.00 a month, 150.00 assigned: 50.00 more than needed.
        let food: JSON = ["id": "food", "target": 10_000, "goal": ["goal_type": "NEED", "goal_cadence": 1]]
        let funded: JSON = ["removableSurplus": 5_000, "assigned": 15_000, "available": 15_000, "targetFundingRequired": 10_000, "upcoming": 0,
                            "targetPeriod": ["funded": 15_000, "total": 10_000]]
        check(food, funded, 5_000, "a monthly target funded beyond its amount")
        check(food, ["assigned": 10_000, "available": 10_000, "targetFundingRequired": 10_000, "targetPeriod": ["funded": 10_000, "total": 10_000]],
              0, "funded to the target exactly")
        // 1,200.00 a year is 100.00 this month: 500.00 assigned, 300.00 of it spent, leaves 200.00 to take.
        let yearly: JSON = ["id": "gifts", "target": 120_000, "goal": ["goal_type": "NEED", "goal_cadence": 13]]
        check(yearly, ["removableSurplus": 20_000, "assigned": 50_000, "activity": -30_000, "available": 20_000, "targetFundingRequired": 10_000,
                       "targetPeriod": ["funded": 50_000, "total": 120_000]], 20_000, "never more than is available")
        // A balance of 1,000.00 with 200.00 carried in needs 800.00 assigned: 1,000.00 is 200.00 over.
        let balance: JSON = ["id": "fund", "target": 100_000, "goal": ["goal_type": "TB"]]
        check(balance, ["removableSurplus": 20_000, "assigned": 100_000, "carried": 20_000, "available": 120_000, "targetFundingRequired": 100_000,
                        "targetPeriod": ["funded": 120_000, "total": 100_000]], 20_000, "a balance target")
        // A linked loan goal: its removable surplus, which the engine puts on the row as well.
        let loan: JSON = ["id": "auto", "target": 0, "goal": ["goal_type": "LOAN"]]
        check(loan, ["assigned": 60_000, "available": 50_000, "removableSurplus": 5_000, "effectiveTarget": ["amount": 45_000, "removableSurplus": 5_000]],
              5_000, "a linked loan goal")
        check(loan, ["assigned": 60_000, "available": 50_000, "effectiveTarget": ["amount": 45_000, "removableSurplus": 0]], 0, "a loan's plan kept whole")
        // No target: nothing to take, however much it holds.
        check(["id": "fun", "target": 0], ["assigned": 30_000, "available": 30_000], 0, "a category without a target")
        // Snoozed targets can still have a surplus.
        let snoozed: JSON = ["id": "food", "target": 10_000, "goal": ["goal_type": "NEED", "goal_cadence": 1, "goal_snoozed_at": "2026-12-01"]]
        check(snoozed, ["assigned": 30_000, "available": 30_000, "targetFundingRequired": 0, "availableIndicator": "snoozed", "removableSurplus": 20_000], 20_000, "a snoozed target")
        // A card payment without a target of its own holds 300.00 for 100.00 owed; with one, nothing.
        let card: JSON = ["id": "pay", "target": 0, "paymentAccountId": "visa"]
        check(card, ["removableSurplus": 20_000, "assigned": 0, "available": 30_000, "targetFundingRequired": 10_000], 20_000, "a card payment without a target")
        var targeted = card
        targeted["target"] = 10_000
        check(targeted, ["assigned": 30_000, "available": 30_000, "targetFundingRequired": 10_000, "targetPeriod": ["funded": 30_000, "total": 10_000]],
              0, "a card payment with its own target")
    }

    /// A category with a target that holds more than it needs says so under its name, in the
    /// secondary colour and whatever Settings hides of what targets need (Request 69); a card
    /// payment without a target of its own is counted by the view but not labelled.
    func testABudgetRowSaysHowMuchMoreThanNeededItHolds() {
        let budget: JSON = ["currency": "USD", "categories": [
            ["id": "food", "group": "Home", "name": "Groceries", "target": 10_000, "goal": ["goal_type": "NEED", "goal_cadence": 1]],
            ["id": "rent", "group": "Home", "name": "Rent", "target": 50_000, "goal": ["goal_type": "NEED", "goal_cadence": 1]],
            ["id": "pay", "group": "Credit Card Payments", "name": "Visa", "paymentAccountId": "visa"],
        ]]
        let more: JSON = ["kind": "moreThanNeeded", "text": "{amount} more than needed", "amount": 5_000]
        let summary: JSON = ["categories": [
            ["id": "food", "removableSurplus": 5_000, "assigned": 15_000, "available": 15_000, "targetFundingRequired": 10_000, "targetFundingFunded": 10_000,
             "targetProgress": 100, "targetPeriod": ["funded": 15_000, "total": 10_000], "availableIndicator": "met", "status": "positive",
             "hasTarget": true, "targetLine": more],
            ["id": "rent", "assigned": 20_000, "available": 20_000, "needed": 30_000, "targetFundingRequired": 50_000, "targetFundingFunded": 20_000,
             "targetProgress": 40, "targetPeriod": ["funded": 20_000, "total": 50_000], "availableIndicator": "progress", "status": "underfunded",
             "hasTarget": true, "targetLine": ["kind": "needed", "text": "{amount} more needed this month", "amount": 30_000]],
            ["id": "pay", "removableSurplus": 20_000, "assigned": 0, "available": 30_000, "targetFundingRequired": 10_000, "availableIndicator": "none",
             "status": "positive"],
        ]]
        let rows = buildBudgetModel(budget: budget, summary: summary, month: "2026-12").groups.flatMap(\.rows)
        let food = rows.first { $0.id == "food" }
        XCTAssertEqual(food?.detail, String(localized: "\(money(5_000, "USD")) more than needed"))
        XCTAssertEqual(food?.tone, .muted)
        XCTAssertEqual(food?.needs, false, "not hidden with what targets still need")
        XCTAssertEqual(food?.inView("overfunded"), true)
        // Still short: what it needs is said, not what's over.
        let rent = rows.first { $0.id == "rent" }
        XCTAssertEqual(rent?.inView("overfunded"), false)
        XCTAssertEqual(rent?.detail?.contains("more than needed"), false)
        let card = rows.first { $0.id == "pay" }
        XCTAssertEqual(card?.inView("overfunded"), true)
        XCTAssertNil(card?.detail)
    }

    /// Decision 2: a snoozed target with money beyond it says how much more than needed, as the
    /// desktop's row does; one with nothing over says it's snoozed. "Funded" and "Fully spent"
    /// are the category sheet's, never a row's (the engine's words, each app's own gating).
    func testASnoozedRowSaysMoreThanNeededAndRowsLeaveFundedToTheSheet() {
        let budget: JSON = ["currency": "USD", "categories": [
            ["id": "over", "group": "Home", "name": "Gifts"], ["id": "asleep", "group": "Home", "name": "Trips"],
            ["id": "done", "group": "Home", "name": "Rent"], ["id": "spent", "group": "Home", "name": "Phone"],
        ]]
        let summary: JSON = ["categories": [
            ["id": "over", "available": 7_000, "status": "positive", "snoozed": true, "hasTarget": true, "removableSurplus": 2_000,
             "targetLine": ["kind": "moreThanNeeded", "text": "{amount} more than needed", "amount": 2_000]],
            ["id": "asleep", "available": 0, "status": "zero", "snoozed": true, "hasTarget": true],
            ["id": "done", "available": 50_000, "status": "positive", "hasTarget": true, "targetProgress": 100, "targetLine": ["kind": "funded", "text": "Funded"]],
            ["id": "spent", "available": 0, "status": "zero", "hasTarget": true, "targetProgress": 100, "targetLine": ["kind": "fullySpent", "text": "Fully spent"]],
        ]]
        let rows = Dictionary(uniqueKeysWithValues: buildBudgetModel(budget: budget, summary: summary, month: "2026-12").groups.flatMap(\.rows).map { ($0.id, $0) })
        XCTAssertEqual(rows["over"]?.detail, "\(money(2_000, "USD")) more than needed")
        XCTAssertEqual(rows["over"]?.snoozed, true)
        XCTAssertEqual(rows["asleep"]?.detail, String(localized: "Snoozed"))
        XCTAssertNil(rows["done"]?.detail)
        XCTAssertNil(rows["spent"]?.detail)
        XCTAssertEqual(CategoryStatus(summary: summary.rows("categories")[2]).line?.text, "Funded", "the sheet shows it")
    }
}

/// The Rust services are one per process, so every storage check shares one temporary library.
final class RepositoryTests: XCTestCase {
    func testBudgetsAreCalculatedSavedUndoneAndSearchedThroughTheSharedEngine() async throws {
        let repository = try await TestLibrary.repository()
        // Other tests share this library.
        let already = try await repository.listBudgets().count
        var snapshot = try await repository.create(name: "Tests", currency: "USD", sample: true)
        // A sample is marked as the desktop marks its own, so Budget offers the way back out of it.
        XCTAssertEqual(snapshot.budget?["sample"].isObject, true)
        let budget = try XCTUnwrap(snapshot.budget)
        let summary = try XCTUnwrap(snapshot.summary)
        let model = buildBudgetModel(budget: budget, summary: summary, month: snapshot.month)
        // The sample is the desktop's: a card's payment category, then three groups.
        XCTAssertEqual(model.groups.map(\.name), ["Credit Card Payments", "Essentials", "Everyday joys", "Saving for later"])
        XCTAssertEqual(model.groups[0].rows.map(\.payment), [true])
        XCTAssertEqual(model.groups.flatMap(\.rows).filter { $0.available < 0 }.map(\.name), ["Gifts"], "One category is overspent, to try covering")
        // Request 35: Groceries and Dining out have subcategories, so it's made at schema 3, with no
        // upgrade to ask about.
        XCTAssertEqual(budget.long("schemaVersion"), 3)
        XCTAssertEqual(budget.rows("subcategories").map { $0.text("name") }, ["Fresh food", "Pantry", "Dinners", "Lunches"])
        let groceries = try XCTUnwrap(model.groups[1].rows.first { $0.name == "Groceries" })

        snapshot = try await repository.command("workflow", ["action": ["type": "assignAmount", "month": .string(snapshot.month),
                                                                        "categoryId": .string(groceries.id), "amount": 70_000]])
        XCTAssertEqual(snapshot.summary?.rows("categories").first { $0.text("id") == groceries.id }?.long("assigned"), 70_000)
        snapshot = try await repository.undo()
        XCTAssertEqual(snapshot.summary?.rows("categories").first { $0.text("id") == groceries.id }?.long("assigned"), 180_000)

        let transaction: JSON = ["id": "tx", "date": .string(Dates.today), "accountId": "sample-checking", "payee": "Corner Cafe", "memo": "",
                                 "amount": -450, "status": "uncleared", "transferAccountId": .null, "transferStatus": .null,
                                 "splits": [["categoryId": .string(groceries.id), "amount": -450]]]
        snapshot = try await repository.command("saveTransaction", ["transaction": transaction, "through": .string(Dates.today)])
        XCTAssertEqual(RegisterIndex(budget: try XCTUnwrap(snapshot.budget)).entries.first { $0.id == "tx" }?.transaction.text("payee"), "Corner Cafe")

        // An editor can't save over a record that changed after it opened.
        let opened = try XCTUnwrap(snapshot.budget?.row("transactions", id: "tx"))
        _ = try await repository.edit { try $0.upsertRecord("transactions", ["id": "tx", "memo": "changed elsewhere"]) }
        do {
            _ = try await repository.command("saveTransaction", ["transaction": transaction, "through": .string(Dates.today)], original: ("transactions", opened))
            XCTFail("A stale editor must not save")
        } catch {}

        // A record deleted after the form opened must not be resurrected by its stale Save.
        _ = try await repository.edit { $0["transactions"] = .array($0.rows("transactions").filter { $0.text("id") != "tx" }) }
        do {
            _ = try await repository.command("saveTransaction", ["transaction": transaction, "through": .string(Dates.today)], original: ("transactions", opened))
            XCTFail("A deleted transaction must stay deleted")
        } catch {}

        snapshot = try await repository.create(name: "Second", currency: "EUR", sample: false)
        let budgets = try await repository.listBudgets()
        XCTAssertEqual(budgets.count, already + 2)
        XCTAssertEqual(snapshot.budget?.has("sample"), false)
        snapshot = try await repository.open(id: try XCTUnwrap(budgets.first { $0.text("name") == "Tests" }).text("id"))
        XCTAssertEqual(snapshot.budget?.text("name"), "Tests")

        // A budget from the welcome screen starts in the chosen formats with its template's categories.
        // (The native runtime is one per process, so these share this test's library.)
        snapshot = try await repository.create(name: "Fresh", currency: "EUR", sample: false, template: BudgetTemplate.defaultID) { budget in
            budget["dateFormat"] = "dmy"
        }
        XCTAssertEqual(snapshot.budget?.text("dateFormat"), "dmy")
        XCTAssertEqual(snapshot.budget?.rows("categories").count, 16)

        // A backup opened from Files is added beside the open budget, not over it.
        let exported = try await repository.exportData()
        snapshot = try await repository.importAsNew(try XCTUnwrap(exported))
        XCTAssertEqual(snapshot.budget?.text("name"), "Fresh")
        XCTAssertEqual(snapshot.budget?.rows("categories").count, 16)
        let library = try await repository.listBudgets()
        XCTAssertEqual(library.count, already + 4)
        do {
            _ = try await repository.importAsNew(Data(#"{"name":"not a backup"}"#.utf8))
            XCTFail("Only portable UrBudget backups open")
        } catch {}

        // Sync saves a downloaded change a moment before an edit: the edit is made again on that
        // version instead of failing with "Your budget changed while saving".
        try EngineEdits.elsewhere(["name": "Renamed on the desktop"], at: snapshot)
        snapshot = try await repository.edit { try $0.upsertRecord("categories", ["id": "after-sync", "name": "Added on the phone", "group": "Everyday", "target": 0]) }
        XCTAssertEqual(snapshot.budget?.text("name"), "Renamed on the desktop")
        XCTAssertNotNil(snapshot.budget?.row("categories", id: "after-sync"))
        // An editor that showed a record sync has since changed still refuses.
        let shown = try XCTUnwrap(snapshot.budget?.row("categories", id: "after-sync"))
        var renamed = shown
        renamed["name"] = "Renamed by sync"
        try EngineEdits.elsewhere(["categories": ["upsert": [renamed], "delete": []]], at: snapshot)
        do {
            _ = try await repository.command("workflow", ["action": ["type": "assignAmount", "month": .string(snapshot.month), "categoryId": "after-sync", "amount": 100]],
                                             original: ("categories", shown))
            XCTFail("An editor's record changed by sync must not be saved over")
        } catch {}

        // Everything works signed out: the status has the account and sync, and nothing to unlock.
        let status = try NativeCore.service("cloud_status")
        XCTAssertTrue(status.text("email").isEmpty)
        XCTAssertFalse(status["sync"]["unlocked"].bool)
        XCTAssertFalse(status.has("license"))
    }
}

final class SyncStandingTests: XCTestCase {
    private func standing(unlocked: Bool = true, enabled: Bool = true, syncing: Bool = false, pending: Bool = false, _ report: JSON?) -> SyncCoordinator.Standing {
        SyncCoordinator.standing(unlocked: unlocked, enabled: enabled, syncing: syncing, pending: pending, report: report)
    }

    /// What the ⋯ menu's sync line says, and when its button carries a dot (paused, or needing a decision).
    func testSyncSaysWhereItStands() {
        let synced: JSON = ["state": "ok", "budgets": [["state": "synced"]]]
        XCTAssertEqual(standing(synced), .synced)
        XCTAssertEqual(standing(nil), .idle)
        XCTAssertEqual(standing(syncing: true, synced), .syncing)
        XCTAssertEqual(standing(pending: true, synced), .waiting)
        XCTAssertEqual(standing(["state": "offline", "budgets": []]), .offline)
        XCTAssertEqual(standing(["state": "ok", "budgets": []]), .onDevice)
        XCTAssertEqual(standing(["state": "ok", "budgets": [["state": "local_only"]]]), .onDevice)
        XCTAssertEqual(standing(["state": "waiting", "budgets": []]), .waiting)
        // Paused: locked on this device, or the report says so.
        XCTAssertEqual(standing(unlocked: false, synced), .paused)
        XCTAssertEqual(standing(unlocked: false, enabled: true, nil), .paused)
        XCTAssertEqual(standing(unlocked: false, enabled: false, nil), .idle, "Sync never set up isn't paused")
        XCTAssertEqual(standing(["state": "ok", "budgets": [["state": "synced"], ["state": "locked"]]]), .paused)
        // Needing a decision comes before everything but a pause and a run under way.
        XCTAssertEqual(standing(["state": "ok", "budgets": [["state": "synced"], ["state": "queued"]]]), .waiting)
        XCTAssertEqual(standing(["state": "offline", "budgets": [["state": "recovery"]]]), .attention)
        XCTAssertEqual(standing(["state": "failed", "budgets": []]), .attention)
        XCTAssertEqual(standing(syncing: true, ["state": "ok", "budgets": [["state": "error"]]]), .syncing)
    }
}

final class SyncInvalidationTests: XCTestCase {
    private let library: JSON = ["activeId": "current", "entries": [["id": "former", "path": "/former"], ["id": "current", "path": "/current"]]]
    func testTargetedChangesRespectTheIdentityAtCompletion() {
        let report: JSON = ["openChanged": true, "changedBudgets": [["id": "former", "revision": "next"]]]
        XCTAssertFalse(syncInvalidatesActive(report, library: library, identity: "/current", revision: "old"))
    }
    func testRevisionAndDeletionInvalidations() {
        let report: JSON = ["openChanged": false, "changedBudgets": [["id": "current", "revision": "next"]]]
        XCTAssertTrue(syncInvalidatesActive(report, library: library, identity: "/current", revision: "old"))
        XCTAssertFalse(syncInvalidatesActive(report, library: library, identity: "/current", revision: "next"))
        XCTAssertTrue(syncInvalidatesActive(["changedBudgets": [], "accessChanges": [["id": "current", "canWrite": false]]], library: library, identity: "/current", revision: "next"))
        var empty = library
        empty["activeId"] = .null
        XCTAssertTrue(syncInvalidatesActive(["openChanged": false, "changedBudgets": []], library: empty, identity: "/current", revision: "next"))
    }
    func testLegacyFlagRequiresAbsentTargetedChanges() {
        XCTAssertTrue(syncInvalidatesActive(["openChanged": true], library: library, identity: "/current", revision: "old"))
        XCTAssertFalse(syncInvalidatesActive(["openChanged": true, "changedBudgets": []], library: library, identity: "/current", revision: "old"))
    }
    func testPersistentSyncRequiresAnEnabledV2Account() {
        var status: JSON = ["email": "qa@example.test", "sync": ["protocol": 2, "enabled": true, "unlocked": false]]
        XCTAssertTrue(syncBackgroundEligible(status))
        status["sync"]["enabled"] = false
        XCTAssertFalse(syncBackgroundEligible(status))
        status["sync"]["enabled"] = true
        status["sync"]["protocol"] = 1
        status["sync"]["unlocked"] = true
        XCTAssertFalse(syncBackgroundEligible(status))
        status["sync"]["protocol"] = 2
        status["email"] = .null
        XCTAssertFalse(syncBackgroundEligible(status))
    }
}

/// When the app asks the engine to count it as in use, and what it says it is (UsageCounts).
final class UsageCountsTests: XCTestCase {
    private let receipts = URL(fileURLWithPath: "/private/var/containers/Bundle/Application/Copy/UrBudget.app/StoreKit")

    func testItSaysWhereItCameFromAndNothingWhileOff() {
        let appStore = receipts.appendingPathComponent("receipt"), testFlight = receipts.appendingPathComponent("sandboxReceipt")
        XCTAssertEqual(UsageCounts.request(enabled: true, receipt: appStore, version: "1.0.1"), ["platform": "ios", "channel": "appstore", "version": "1.0.1"])
        XCTAssertEqual(UsageCounts.request(enabled: true, receipt: testFlight, version: "1.0.1")?["channel"], "testflight")
        XCTAssertEqual(UsageCounts.request(enabled: true, receipt: nil, version: "1.0.1")?["channel"], "appstore")
        XCTAssertNil(UsageCounts.request(enabled: false, receipt: appStore, version: "1.0.1"))
        XCTAssertNil(UsageCounts.request(enabled: false, receipt: testFlight, version: "1.0.1"))
    }

    /// The switch in Settings & data keeps its choice under this key, and is on until it's turned off.
    func testTheSwitchIsOnUntilItIsTurnedOff() throws {
        let suite = "UsageCountsTests"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defaults.removePersistentDomain(forName: suite)
        defer { defaults.removePersistentDomain(forName: suite) }
        XCTAssertTrue(UsageCounts.enabled(defaults))
        defaults.set(false, forKey: "usageCounts")
        XCTAssertFalse(UsageCounts.enabled(defaults))
        defaults.set(true, forKey: "usageCounts")
        XCTAssertTrue(UsageCounts.enabled(defaults))
    }
}

@MainActor
final class AppRatingTests: XCTestCase {
    func testFirstTransactionCanAskOnDayOneAndReopeningHonorsTheCooldown() throws {
        let suite = "AppRatingTests"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defaults.removePersistentDomain(forName: suite)
        defer { defaults.removePersistentDomain(forName: suite) }
        let rating = AppRating(defaults: defaults)
        rating.opened(today: "2026-12-01")
        XCTAssertFalse(rating.due)
        rating.editorClosed(today: "2026-12-01")
        XCTAssertTrue(rating.due)
        XCTAssertTrue(rating.takeRequest(canPresent: true, today: "2026-12-01"))
        XCTAssertFalse(rating.takeRequest(canPresent: true, today: "2026-12-01"))
        let restarted = AppRating(defaults: defaults)
        restarted.editorClosed(today: "2027-03-30")
        XCTAssertFalse(restarted.due)
        restarted.editorClosed(today: "2027-03-31")
        XCTAssertTrue(restarted.due)
        XCTAssertFalse(AppRating.ready(askedDay: "malformed", today: "2026-12-01"))
    }

    func testInterruptedPresentationDoesNotStartTheCooldown() throws {
        let suite = "AppRatingInterruptedTests"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defaults.removePersistentDomain(forName: suite)
        defer { defaults.removePersistentDomain(forName: suite) }
        let rating = AppRating(defaults: defaults)
        rating.editorClosed(today: "2026-12-01")
        XCTAssertFalse(rating.takeRequest(canPresent: false, today: "2026-12-01"))
        XCTAssertNil(defaults.string(forKey: AppRating.Key.askedDay))
        rating.editorClosed(today: "2026-12-01")
        XCTAssertTrue(rating.takeRequest(canPresent: true, today: "2026-12-01"))
    }

    /// 1.0.8 and earlier kept the version they asked in, not the day.
    func testAnAskByAnEarlierVersionWaitsFourMonthsFromTheUpdate() throws {
        let suite = "AppRatingUpdateTests"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defaults.removePersistentDomain(forName: suite)
        defer { defaults.removePersistentDomain(forName: suite) }
        defaults.set("1.0.8", forKey: AppRating.Key.askedVersion)
        let rating = AppRating(defaults: defaults)
        rating.opened(today: "2026-12-10")
        rating.editorClosed(today: "2026-12-10")
        XCTAssertFalse(rating.due)
        rating.opened(today: "2027-04-09")
        rating.editorClosed(today: "2027-04-09")
        XCTAssertTrue(rating.due, "120 days after the update")
    }
}

/// Settings' Send feedback row (AppFeedback): an email to support that names only the app and its version.
final class AppFeedbackTests: XCTestCase {
    func testItStartsAnEmailToSupportWithTheVersionInItsSubject() throws {
        let mail = AppFeedback.mail(version: "1.0.2")
        XCTAssertEqual(mail.scheme, "mailto")
        let parts = try XCTUnwrap(URLComponents(url: mail, resolvingAgainstBaseURL: false))
        XCTAssertEqual(parts.path, "support@urbudget.app")
        XCTAssertEqual(parts.queryItems, [URLQueryItem(name: "subject", value: "UrBudget feedback (iOS 1.0.2)")])
    }
}

/// The Arrange screen's model, as Android's (ArrangeModelTest): what it lists, what a drag or Move to group does, what Done saves.
final class ArrangementTests: XCTestCase {
    private let budget: JSON = [
        "categories": [
            ["id": "rent", "name": "Rent", "group": "Bills"], ["id": "gym", "name": "Gym", "group": "Bills", "hidden": true],
            ["id": "phone", "name": "Phone", "group": "Bills"], ["id": "food", "name": "Food", "group": "Everyday"], ["id": "fun", "name": "Fun", "group": "Wants"],
        ],
        "categoryOrder": ["phone", "rent", "gym", "fun", "food"],
        "groupOrder": ["Everyday", "Bills", "Kids", "Wants"],
    ]

    private func names(_ groups: [ArrangeGroup]) -> [String] { groups.map { "\($0.name): \($0.categories.map(\.id).joined(separator: ","))" } }

    func testItListsGroupsInOrderWithShownCategoriesAndEmptyGroups() {
        XCTAssertEqual(names(Arrangement.of(budget)), ["Everyday: food", "Bills: phone,rent", "Kids: ", "Wants: fun"])
    }

    func testACategoryDraggedPastAHeadingJoinsThatGroup() throws {
        let lines = Arrangement.lines(Arrangement.of(budget))
        XCTAssertEqual(lines.map(\.id), ["group:Everyday", "category:food", "group:Bills", "category:phone", "category:rent", "group:Kids", "group:Wants", "category:fun"])
        // A list's move puts rows before the destination: rent to just under Kids's heading.
        let down = try XCTUnwrap(Arrangement.moving(lines, from: [4], to: 6))
        XCTAssertEqual(names(Arrangement.groups(down)), ["Everyday: food", "Bills: phone", "Kids: rent", "Wants: fun"])
        let up = try XCTUnwrap(Arrangement.moving(lines, from: [7], to: 6))
        XCTAssertEqual(names(Arrangement.groups(up))[2], "Kids: fun")
    }

    func testOnlyCategoriesMoveAndNeverAboveTheFirstHeading() {
        let lines = Arrangement.lines(Arrangement.of(budget))
        XCTAssertNil(Arrangement.moving(lines, from: [1], to: 0))
        XCTAssertNil(Arrangement.moving(lines, from: [2], to: 5))
        XCTAssertNil(Arrangement.moving(lines, from: [3], to: 3))
    }

    func testMoveToGroupPutsTheSelectionAtTheEndAndCanMakeAGroup() {
        let groups = Arrangement.of(budget)
        XCTAssertEqual(names(Arrangement.moved(groups, ids: ["fun", "phone"], to: "Everyday")), ["Everyday: food,phone,fun", "Bills: rent", "Kids: ", "Wants: "])
        XCTAssertEqual(names(Arrangement.moved(groups, ids: ["rent"], to: "Subscriptions")).last, "Subscriptions: rent")
    }

    func testDoneSavesEveryGroupInOrder() {
        let action = Arrangement.action([ArrangeGroup(name: "Bills", categories: [ArrangeCategory(id: "rent", name: "Rent")]), ArrangeGroup(name: "Kids", categories: [])])
        XCTAssertEqual(action, ["type": "arrangeCategories", "groups": [["name": "Bills", "categories": ["rent"]], ["name": "Kids", "categories": []]]])
    }
}

/// Unassigned is decided by the money, as ledger::classify does: what comes in with no category is
/// income, marked or not. The SMS reader, the assistant and bank imports leave income unmarked.
final class UnassignedLineTests: XCTestCase {
    private let budget: JSON = [
        "accounts": [["id": "checking", "kind": "cash"], ["id": "card", "kind": "credit"], ["id": "loan", "kind": "tracking"]],
        "categories": [["id": "food", "name": "Groceries"]],
    ]

    private func tx(_ id: String, _ account: String, _ amount: Int64, category: String? = nil, transfer: String? = nil, unassigned: Bool? = nil) -> JSON {
        var split: JSON = ["amount": .int(amount), "categoryId": category.map { .string($0) } ?? .null]
        if let unassigned { split["unassigned"] = .bool(unassigned) }
        return ["id": .string(id), "date": "2026-10-10", "accountId": .string(account), "amount": .int(amount), "payee": "Shop",
                "transferAccountId": transfer.map { .string($0) } ?? .null, "splits": [split]]
    }

    private func unassigned(_ t: JSON) -> Bool { Uncategorized(budget: budget).unassigned(t, t.rows("splits")[0]) }

    func testIncomeWithNoCategoryIsUnassignedMarkedOrNot() {
        XCTAssertTrue(unassigned(tx("a", "checking", 500)))
        XCTAssertTrue(unassigned(tx("a", "checking", 500, unassigned: false)))
        XCTAssertTrue(unassigned(tx("a", "checking", -500, unassigned: true)), "money out taken from Unassigned on purpose")
        XCTAssertFalse(unassigned(tx("a", "checking", -500)), "spending that needs a category")
        XCTAssertFalse(unassigned(tx("a", "checking", 500, category: "food")))
        XCTAssertFalse(unassigned(tx("a", "checking", 500, transfer: "card")), "a move between budget accounts")
        XCTAssertFalse(unassigned(tx("a", "loan", 500)), "a tracking account's own line")
        XCTAssertTrue(unassigned(tx("a", "loan", -500, transfer: "checking")), "into the budget from tracking")
    }

    /// Which lines need a category is the engine's (`needsCategory`; ledger.rs
    /// `needs_category_follows_the_budget_side_and_unassigned_on_purpose`).
    func testACategoryWinsOverAStaleMark() {
        // Categorized after being left to Unassigned by an older build: Groceries, not Unassigned.
        XCTAssertFalse(unassigned(tx("stale", "checking", -500, category: "food", unassigned: true)))
    }
}

/// Money back for spending, as the register and the editor read it: the engine's `reimbursements`
/// (crates/urbudget-core/src/reimburse.rs decides what counts; its tests cover which spending can
/// come back, what an expense spent, stale links on money out and transfers, partial and full
/// amounts, and links to spending that's gone).
final class ReimbursementsTests: XCTestCase {
    private func line(_ category: String?, _ amount: Int64, reimburses: String? = nil, transfer: String? = nil) -> JSON {
        var line: JSON = ["categoryId": JSON.text(orNull: category), "amount": .int(amount)]
        if let reimburses { line["reimburses"] = .string(reimburses) }
        if let transfer { line["transferAccountId"] = .string(transfer) }
        return line
    }

    private func transaction(_ id: String, _ account: String, _ amount: Int64, _ lines: [JSON], extra: JSON = [:]) -> JSON {
        var t: JSON = ["id": .string(id), "date": "2026-10-15", "accountId": .string(account), "payee": .string(id.capitalized), "memo": "",
                       "amount": .int(amount), "status": "cleared", "transferAccountId": .null, "transferStatus": .null, "splits": .array(lines)]
        for (key, value) in extra.object { t[key] = value }
        if !t.text("transferAccountId").isEmpty { t["transferStatus"] = "uncleared" }
        return t
    }

    private func with(_ budget: JSON, _ more: [JSON]) -> JSON {
        var b = budget
        b["transactions"] = .array(budget["transactions"].array + more)
        return b
    }

    private var budget: JSON {
        ["schemaVersion": 2, "name": "Money back", "currency": "USD", "assignments": [],
         "accounts": [["id": "cash", "name": "Cash", "kind": "cash", "openingBalance": 0, "archived": false],
                      ["id": "card", "name": "Card", "kind": "credit", "openingBalance": 0, "archived": false],
                      ["id": "house", "name": "House", "kind": "tracking", "openingBalance": 0, "archived": false],
                      ["id": "aside", "name": "Aside", "kind": "cash", "openingBalance": 0, "archived": false, "onBudget": false]],
         "categories": [["id": "food", "name": "Food", "group": "Everyday", "target": 0], ["id": "travel", "name": "Travel", "group": "Everyday", "target": 0],
                        ["id": "home", "name": "Home", "group": "Everyday", "target": 0],
                        ["id": "card-pay", "name": "Card", "group": "Credit Card Payments", "target": 0, "paymentAccountId": "card"]],
         "transactions": [
            transaction("dinner", "card", -12_000, [line("food", -12_000)]),
            transaction("taxi", "cash", -8_000, [line("travel", -8_000)]),
            transaction("lunch", "cash", -1_500, [line("food", -1_500)]),
            // Sam's share of dinner, then a payday that pays the taxi back in full in one of its lines.
            transaction("sam", "cash", 4_000, [line("food", 4_000, reimburses: "dinner")]),
            transaction("payday", "cash", 20_000, [line(nil, 12_000), line("travel", 8_000, reimburses: "taxi")]),
            // A line naming a transaction that's gone, and one naming its own transaction.
            transaction("orphan", "cash", 500, [line("food", 500, reimburses: "deleted")]),
            transaction("itself", "cash", -700, [line("food", -1_000), line("food", 300, reimburses: "itself")]),
            transaction("move", "cash", -2_000, [line(nil, -2_000)], extra: ["transferAccountId": "card"]),
            transaction("valuation", "house", -5_000, [line("home", -5_000)]),
            transaction("outside", "aside", -900, [line("food", -900)]),
            transaction("broker", "cash", -300, [line("food", -300)], extra: ["investment": ["kind": "fee"]]),
            transaction("opening", "card", -45_000, [line(nil, -45_000)], extra: ["startingBalance": true, "payee": "Starting Balance"]),
            transaction("pay", "cash", 9_000, [line(nil, 9_000)]),
         ]]
    }

    private func row(_ id: String) throws -> JSON { try XCTUnwrap(budget.row("transactions", id: id)) }

    /// The engine's read as the app takes it: each expense's state, with what came back for part of it.
    func testTheReadsStates() {
        let read = Reimbursements(read: ["expenses": ["a": ["spent": 100, "reimbursed": 0, "state": "none"],
                                                      "b": ["spent": 100, "reimbursed": 40, "state": "partial"],
                                                      "c": ["spent": 100, "reimbursed": 150, "state": "full"]],
                                         "deposits": ["d"]])
        XCTAssertEqual(read.status("a"), Reimbursements.Status.none)
        XCTAssertEqual(read.status("b"), .partial(40))
        XCTAssertEqual(read.status("c"), .full)
        XCTAssertNil(read.status("d"))
        XCTAssertTrue(read.isReimbursement("d"))
        XCTAssertFalse(read.isReimbursement("a"))
    }

    func testWhatADepositPaysBack() throws {
        let claim = transaction("claim", "cash", 10_000, [line("food", 3_000, reimburses: "dinner"), line("travel", 2_000, reimburses: "taxi"),
                                                         line("food", 1_000, reimburses: "dinner"), line(nil, 3_000), line("food", 0, reimburses: ""),
                                                         line("food", 500, reimburses: "deleted"), line("food", 500, reimburses: "move")])
        let blank = transaction("blank", "cash", 10, [line(nil, 10, reimburses: "")])
        let b = with(budget, [claim, blank])
        let all = Reimbursements(budget: b)
        XCTAssertEqual(Reimbursements.Links(budget: b, transaction: "claim").pays.map(\.id), ["dinner", "taxi"],
                       "Only spending that's there and can be paid back")
        XCTAssertTrue(all.isReimbursement(claim))
        XCTAssertFalse(all.isReimbursement(try row("pay")))
        XCTAssertFalse(all.isReimbursement(blank))
        XCTAssertFalse(all.isReimbursement(try row("orphan")), "A link to spending that's gone is no reimbursement")
        XCTAssertFalse(all.isReimbursement(try row("itself")), "Nor is a link to its own transaction")
    }

    /// The register's index carries each row's money back, worked out once with it.
    func testTheRegisterIndexCarriesIt() {
        let index = RegisterIndex(budget: budget)
        let entries = Dictionary(uniqueKeysWithValues: index.entries.map { ($0.id, $0) })
        XCTAssertEqual(entries["dinner"]?.reimbursed, .partial(4_000))
        XCTAssertEqual(entries["taxi"]?.reimbursed, .full)
        XCTAssertEqual(entries["lunch"]?.reimbursed, Reimbursements.Status.none)
        XCTAssertNil(entries["move"]?.reimbursed)
        XCTAssertEqual(entries["sam"]?.reimbursement, true)
        XCTAssertEqual(entries["payday"]?.reimbursement, true)
        XCTAssertEqual(entries["pay"]?.reimbursement, false)
        XCTAssertEqual(entries["orphan"]?.reimbursement, false)
    }

    /// What the transaction editor shows: spending's status, a deposit's expenses.
    func testTheEditorsLinks() throws {
        let dinner = Reimbursements.Links(budget: budget, transaction: "dinner")
        XCTAssertEqual(dinner.status, .partial(4_000))
        XCTAssertEqual(dinner.spent, 12_000)
        XCTAssertTrue(dinner.pays.isEmpty)
        let payday = Reimbursements.Links(budget: budget, transaction: "payday")
        XCTAssertNil(payday.status)
        XCTAssertEqual(payday.pays.map(\.id), ["taxi"])
        XCTAssertEqual(payday.pays.first?.expense.text("payee"), "Taxi")
        XCTAssertTrue(Reimbursements.Links(budget: budget, transaction: "orphan").pays.isEmpty, "No row for spending that's gone")
        XCTAssertTrue(Reimbursements.Links(budget: budget, transaction: "itself").pays.isEmpty, "Its own line isn't another expense")
        XCTAssertNil(Reimbursements.Links(budget: budget, transaction: "gone").status)
    }
}

/// An account's register shows a transaction from that account's side. Its flag there is the one
/// Flag writes for that side, and the selection keeps to the rows the register lists.
final class RegisterSidesTests: XCTestCase {
    /// Spending, flagged in its own account.
    private let shop: JSON = ["id": "shop", "date": "2026-10-10", "accountId": "checking", "amount": .int(-500), "payee": "Shop", "flag": "red",
                              "transferAccountId": .null, "splits": [["amount": .int(-500), "categoryId": "food"]]]
    /// A transfer flagged from the account it goes to: its own side has none.
    private let move: JSON = ["id": "move", "date": "2026-10-11", "accountId": "checking", "amount": .int(-2_000), "payee": "", "flag": .null,
                              "transferAccountId": "savings", "transferSource": ["flag_color": "blue", "memo": "Rainyday"],
                              "splits": [["amount": .int(-2_000), "categoryId": .null]]]
    /// A split flagged in its own account, with a line that transfers to the card and was flagged
    /// from the card's register.
    private let split: JSON = ["id": "split", "date": "2026-10-12", "accountId": "checking", "amount": .int(-3_000), "payee": "Mixed", "flag": "green",
                               "transferAccountId": .null,
                               "splits": [["amount": .int(-1_000), "categoryId": "food"],
                                          ["amount": .int(-2_000), "categoryId": .null, "transferAccountId": "card",
                                           "transferSource": ["flag_color": "purple", "memo": "Vault"]]]]

    private var budget: JSON {
        ["accounts": [["id": "checking", "kind": "cash"], ["id": "savings", "kind": "cash"], ["id": "card", "kind": "credit"]],
         "categories": [["id": "food", "name": "Groceries"]],
         "transactions": .array([shop, move, split])]
    }

    func testAFlagIsReadFromTheSideFlagWritesItOn() {
        // Its own account, and the register of every account, show the transaction's own flag.
        XCTAssertEqual(registerFlag(shop, account: "checking"), "red")
        XCTAssertEqual(registerFlag(shop, account: ""), "red")
        XCTAssertEqual(registerFlag(move, account: "checking"), "")
        XCTAssertEqual(registerFlag(move, account: ""), "")
        // The account a transfer goes to has its own.
        XCTAssertEqual(registerFlag(move, account: "savings"), "blue")
        // So does the account a split's line transfers to.
        XCTAssertEqual(registerFlag(split, account: "checking"), "green")
        XCTAssertEqual(registerFlag(split, account: "card"), "purple")
        XCTAssertEqual(registerFlag(shop, account: "card"), "", "An account it isn't in has none")
    }

    func testAnAccountsRowsShowItsSideOfTheFlag() {
        let entries = Dictionary(uniqueKeysWithValues: RegisterIndex(budget: budget).entries.map { ($0.id, $0) })
        XCTAssertEqual(entries["move"]?.flag(for: "savings"), "blue")
        XCTAssertEqual(entries["move"]?.flag(for: "checking"), "")
        XCTAssertEqual(entries["split"]?.flag(for: "card"), "purple")
        // Every account's register goes by the transaction's own flag.
        XCTAssertEqual(entries["split"]?.flag(for: ""), "green")
    }

    func testASelectionKeepsToTheRowsListed() {
        let listed = ["a", "b", "c", "d"]
        XCTAssertEqual(TransactionsList.selection(["a", "c"], among: listed), ["a", "c"])
        // A search or a filter took a row out of the list: it's no longer picked.
        XCTAssertEqual(TransactionsList.selection(["a", "x", "d"], among: listed), ["a", "d"])
        XCTAssertEqual(TransactionsList.selection(["x", "y"], among: listed), [])
        XCTAssertEqual(TransactionsList.selection([], among: listed), [])
        XCTAssertEqual(TransactionsList.selection(["a"], among: [String]()), [])
    }

    /// A filter change picks its rows at once on a register of a few thousand, and a very long
    /// one works them out off the main thread.
    func testOnlyAVeryLongRegisterWaitsForItsRows() {
        XCTAssertTrue(TransactionsList.picksAtOnce(rows: 0))
        XCTAssertTrue(TransactionsList.picksAtOnce(rows: 3_000))
        XCTAssertTrue(TransactionsList.picksAtOnce(rows: TransactionsList.mostRowsPickedAtOnce))
        XCTAssertFalse(TransactionsList.picksAtOnce(rows: TransactionsList.mostRowsPickedAtOnce + 1))
        XCTAssertFalse(TransactionsList.picksAtOnce(rows: 20_000))
    }
}

/// Needs a category is the engine's one set (attention.rs `needsCategory`, whose tests hold the
/// search review's seven measured cases and shared/fixtures/needs-category.json): the count
/// Budget's notice, the account badges, the register's drill-down and its line chips all take it.
final class NeedsCategorySetTests: XCTestCase {
    /// The read as the app takes it: the count, the badges by the budget account a line spends (a
    /// tracking account's entry spends Checking), and the drill-down through the day.
    func testTheReadGivesTheCountBadgesAndDrillDown() {
        let read: JSON = ["asOfDate": "2026-12-17", "count": 1, "amount": 2000, "byAccount": ["checking": 1],
                          "transactions": [["transactionId": "small", "date": "2026-12-17", "accountId": "savings", "budgetAccountIds": ["checking"],
                                            "amount": 2000, "lines": [["ordinal": 0, "lineKey": "small:0", "accountId": "checking", "amount": 2000]]]]]
        let set = Uncategorized.Counts(read: read)
        XCTAssertEqual(set, Uncategorized.Counts(total: 1, amount: 2000, byAccount: ["checking": 1], ids: ["small"], day: "2026-12-17"))
        XCTAssertEqual(RegisterTarget.needsCategory(on: set.day), RegisterTarget(category: NeedsCategory, through: "2026-12-17"))
        let transfers: JSON = ["transactions": [
            ["approved": false, "accountId": "a", "transferAccountId": "b"],
            ["approved": false, "accountId": "a", "splits": [["transferAccountId": "b"], ["transferAccountId": "b"]]]
        ]]
        XCTAssertEqual(AccountBadges(budget: transfers, needs: nil).approvals, ["a": 2, "b": 2])
        XCTAssertEqual(AccountBadges(budget: ["transactions": []], needs: set).uncategorized, ["checking": 1])
        XCTAssertEqual(Uncategorized.lines(read), ["small": [0]])
    }

    /// Every case of shared/fixtures/needs-category.json: the register marks exactly the lines the
    /// engine's read names, and no others.
    func testTheRegisterMarksTheLinesTheReadNames() throws {
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "needs-category", withExtension: "json"))
        let fixture = try JSON.parse(Data(contentsOf: url))
        for c in fixture.rows("cases") {
            let index = RegisterIndex(budget: c["budget"], reads: .init(needs: Uncategorized.lines(c["read"])))
            for entry in index.entries {
                let lines = c["read"].rows("transactions").first { $0.text("transactionId") == entry.id }?.rows("lines").map { Int($0.long("ordinal")) } ?? []
                XCTAssertEqual(entry.needsCategory, Set(lines), c.text("name"))
            }
        }
    }
}

/// Review area 6's iPhone and iPad fixes (Requests 35, 36): what can be checked without a screen.
final class VisualReviewFixesTests: XCTestCase {
    override func tearDown() {
        AmountPrivacy.shared.setHidden(false)
        super.tearDown()
    }

    /// A6-F1: in Arabic a path starts with a right-to-left mark, so the parent is drawn on the
    /// right and the path reads parent first, Latin names too; elsewhere it has none.
    func testAnArabicPathIsDrawnParentFirstFromTheRight() {
        XCTAssertFalse(subcategoryPath("Groceries", "Produce", rightToLeft: false).hasPrefix("\u{200F}"))
        XCTAssertFalse(subcategoryPath("Groceries", "Produce").hasPrefix("\u{200F}"), "The tests run in English")
        for (parent, child) in [("بقالة", "خضار"), ("Groceries", "Produce")] {
            let path = subcategoryPath(parent, child, rightToLeft: true)
            XCTAssertTrue(path.hasPrefix("\u{200F}"))
            let text = path as NSString
            let line = CTLineCreateWithAttributedString(NSAttributedString(string: path))
            let parentAt = CTLineGetOffsetForStringIndex(line, text.range(of: parent).location, nil)
            let childAt = CTLineGetOffsetForStringIndex(line, text.range(of: child).location, nil)
            XCTAssertGreaterThan(parentAt, childAt, "\(parent) is drawn right of \(child)")
        }
        XCTAssertTrue(pathIsRightToLeft(bundle: .main, locale: Locale(identifier: "ar")))
        XCTAssertFalse(pathIsRightToLeft(bundle: .main, locale: Locale(identifier: "en")))
    }

    /// A6-F15, A6-F59: an amount never breaks from its code or symbol, inside its digits, or after its sign.
    func testAnAmountKeepsItsPartsTogether() throws {
        XCTAssertEqual(CurrencyText.format(10_706, currency: "SAR", decimal: ".", group: ",", placement: "after", symbol: "SAR"), "107.06\u{00A0}SAR")
        XCTAssertEqual(CurrencyText.format(-188_300, currency: "USD", decimal: ".", group: ",", placement: "before", symbol: "$"), "-\u{2060}$1,883.00")
        XCTAssertEqual(CurrencyText.format(188_300, currency: "USD", decimal: ".", group: ",", placement: "before", symbol: "$"), "$1,883.00")
        XCTAssertEqual(CurrencyText.format(-5, currency: "CHF", decimal: ".", group: "'", placement: "before", symbol: "CHF"), "-\u{2060}CHF\u{00A0}0.05")
        XCTAssertEqual(CurrencyText.format(123_456, currency: "EUR", decimal: ",", group: " ", placement: "after", symbol: "€"), "1\u{00A0}234,56\u{00A0}€")
        XCTAssertEqual(CurrencyText.format(-123_456, currency: "", decimal: ".", group: ","), "-1,234.56")
        // A figure copied from the app reads back.
        Money.configure(budget: ["currency": "USD"])
        XCTAssertEqual(try Money.parse("-\u{2060}1,883.00"), -188_300)
    }

    /// A6-F14, A6-F95: names are listed as a sentence lists them; a change reads before, then after.
    func testListsAndChangesReadInTheAppsLanguage() {
        XCTAssertEqual(AppLanguage.list(["Rent"]), "Rent")
        XCTAssertEqual(AppLanguage.list(["Rent", "Salary"]), "Rent and Salary")
        XCTAssertTrue(AppLanguage.list(["Rent", "Salary", "Insurance"]).hasSuffix("Salary, and Insurance"))
        XCTAssertEqual(AppLanguage.change("$10.00", "$25.00"), "$10.00 → $25.00")
    }

    /// A6-F6, A6-F13, A6-F14: the close-account question names three schedules and counts the
    /// rest, and says how many loan plans use the account in a sentence, not "Loans: 2".
    func testAnAccountsImpactNamesAFewSchedulesAndCountsItsLoanPlans() {
        let names = ["Rent", "Salary", "Insurance", "Phone", "Gym"]
        XCTAssertEqual(EditReview.firstNames(names), ["Rent", "Salary", "Insurance", "2 more"])
        XCTAssertEqual(EditReview.firstNames(Array(names.prefix(4))), Array(names.prefix(4)), "One more is named, not counted")
        let budget: JSON = ["schedules": .array(names.enumerated().map { i, name in ["id": .string("s\(i)"), "transaction": ["payee": .string(name)]] })]
        let impact: JSON = ["schedules": .array((0..<5).map { .string("s\($0)") }),
                            "loans": [["loanAccountId": "car", "role": "source"], ["loanAccountId": "home", "role": "source"]]]
        let lines = EditReview.impactLines(impact, budget: budget)
        XCTAssertEqual(lines, [
            "Scheduled transactions that use this account stay as they are: \(AppLanguage.list(["Rent", "Salary", "Insurance", "2 more"])).",
            "2 loan payoff plans use this account.",
        ])
        XCTAssertFalse(lines.contains { $0.hasPrefix("Loans") })
        XCTAssertEqual(EditReview.impactLines(["loans": [["loanAccountId": "car", "role": "loan"]]], budget: budget),
                       ["1 loan payoff plan uses this account."])
    }

    /// A6-F12: a linked loan target whose date has passed says it's past due (the engine's words);
    /// the app fills in the amount and the date as its deadlines read.
    func testAPassedLoanDateIsWordedAsPastDue() throws {
        let line = try XCTUnwrap(TargetLine(["kind": "needed", "text": "{amount} more needed, past due since {date}", "amount": 15_000, "date": "2026-11-28"]))
        XCTAssertEqual(line.words(currency: "USD", monthFirst: false),
                       "\(money(15_000, "USD")) more needed, past due since \(Dates.deadline("2026-11-28", monthFirst: false))")
        XCTAssertTrue(line.onRow)
        XCTAssertTrue(line.needs)
    }

    /// A6-F50, A6-F51: a transfer with no payee is named after the account at its other end from
    /// where it's seen, in Forecast as in the register.
    func testATransferIsNamedAfterItsOtherEnd() {
        let budget: JSON = ["accounts": [["id": "checking", "name": "Everyday Checking"], ["id": "car", "name": "Auto Loan", "kind": "tracking"]],
                            "schedules": [["id": "plan", "transaction": ["accountId": "checking", "transferAccountId": "car", "amount": -32_000]],
                                          ["id": "rent", "transaction": ["accountId": "checking", "payee": "Rent", "amount": -100_000]]]]
        let ctx = ReportMath.parseBudget(budget, today: "2026-12-17")
        XCTAssertEqual(ctx.transferTitle(schedule: "plan", from: "checking", amount: -32_000), transferLabel(amount: -32_000, "Auto Loan"))
        XCTAssertEqual(ctx.transferTitle(schedule: "plan", from: "car", amount: 32_000), transferLabel(amount: 32_000, "Everyday Checking"))
        XCTAssertEqual(ctx.transferTitle(schedule: "plan", from: "checking", amount: -32_000), "To: Auto Loan")
        XCTAssertNil(ctx.transferTitle(schedule: "rent", from: "checking", amount: -100_000))
        XCTAssertEqual(ctx.transferTitle(schedule: nil, peer: "car", from: "checking", amount: -500), "To: Auto Loan")
    }

    /// A6-F77: the Scheduled band says which masked figure comes in and which goes out.
    @MainActor
    func testTheScheduledBandLabelsItsMaskedFigures() {
        AmountPrivacy.shared.setHidden(false)
        XCTAssertEqual(TransactionsList.bandFigures(incoming: 540_000, outgoing: -38_700, currency: "USD"),
                       [Money.plus(540_000, currency: "USD"), AppLanguage.leftToRight(money(-38_700, "USD"))])
        AmountPrivacy.shared.setHidden(true)
        let hidden = TransactionsList.bandFigures(incoming: 540_000, outgoing: -38_700, currency: "USD")
        XCTAssertEqual(hidden, ["\(AmountPrivacy.mask) in", "\(AmountPrivacy.mask) out"])
        XCTAssertFalse(hidden.joined().contains { $0.isNumber }, "No figure shows while hidden")
        XCTAssertEqual(TransactionsList.bandFigures(incoming: 0, outgoing: -38_700, currency: "USD"), ["\(AmountPrivacy.mask) out"])
    }

    /// A6-F36: Compare debts left empty compares at the minimums together.
    @MainActor
    func testAnEmptyCompareAmountMeansTheMinimums() {
        XCTAssertTrue(LoanCompareView.atMinimums(""))
        XCTAssertTrue(LoanCompareView.atMinimums("  "))
        XCTAssertFalse(LoanCompareView.atMinimums("500"))
        XCTAssertEqual(LoanMath.plannerAmount(""), 0)
    }

    /// A6-F53: the Scheduled band's figures wrap at the largest text only between them, never
    /// inside one: not after a sign, nor between a mask and its "in" or "out".
    @MainActor
    func testTheScheduledBandWrapsBetweenItsFiguresOnly() {
        let font = UIFont.preferredFont(forTextStyle: .subheadline, compatibleWith: UITraitCollection(preferredContentSizeCategory: .accessibilityExtraLarge))
        AmountPrivacy.shared.setHidden(false)
        let shown = TransactionsList.bandFigures(incoming: 540_000, outgoing: -271_708, currency: "USD")
        AmountPrivacy.shared.setHidden(true)
        let masked = TransactionsList.bandFigures(incoming: 540_000, outgoing: -271_708, currency: "USD")
        AmountPrivacy.shared.setHidden(false)
        for figures in [shown, masked] {
            let line = "30 days: " + TransactionsList.bandLine(figures)
            let widest = figures.map { ($0 as NSString).size(withAttributes: [.font: font]).width }.max() ?? 0
            // From a column just wide enough for the widest figure to the whole line.
            for width in stride(from: widest + 12, through: widest * 3, by: 9) {
                let lines = Self.wrapped(line, width: width, font: font)
                for figure in figures {
                    let kept = TransactionsList.bandLine([figure])
                    XCTAssertTrue(lines.contains { $0.contains(kept) }, "\(figure) broken at \(width): \(lines)")
                }
            }
        }
    }

    /// The lines `text` wraps into at `width`, as Core Text breaks them.
    private static func wrapped(_ text: String, width: CGFloat, font: UIFont) -> [String] {
        let typesetter = CTTypesetterCreateWithAttributedString(NSAttributedString(string: text, attributes: [.font: font]))
        let string = text as NSString
        var lines: [String] = [], start = 0
        while start < string.length {
            let count = max(1, CTTypesetterSuggestLineBreak(typesetter, start, Double(width)))
            lines.append(string.substring(with: NSRange(location: start, length: count)))
            start += count
        }
        return lines
    }

    /// A6-F26: the bank review's menu shows the scheduled choice with its occurrence as the item's
    /// subtitle ("Rent · due 5 Jan 2027"), and ticks the choice made. A picker's items had no
    /// subtitle, so the name and date never showed in the menu.
    @MainActor
    func testTheScheduledChoiceNamesItsOccurrenceInTheMenu() throws {
        guard #available(iOS 17.4, *) else { throw XCTSkip("Opening a menu from code needs iOS 17.4") }
        let preview = try JSON.parse(#"""
        {"items":[{"id":"a","date":"2027-01-06","payee":"ACME","memo":"","amount":-9000,"duplicate":false,"candidateSet":0,
                   "suggestedAction":"new","matchReason":"noCandidates",
                   "scheduleLink":{"scheduleId":"rent","scheduledDate":"2027-01-05","payee":"Rent"}}],
         "candidateSets":[{"candidates":[],"previouslyMatchedCandidates":[],"candidateDetails":[],"transferCandidates":[],"transferSure":false}]}
        """#)
        let row = try XCTUnwrap(BankReview.prepare(rows: preview.rows("items"), budget: ["currency": "USD"], allowIdlessDuplicate: false,
                                                   candidateSets: preview["candidateSets"].array).first)
        let option = try XCTUnwrap(row.options.first { $0.id == "schedule" })
        var chosen: [String] = []
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 402, height: 874))
        let host = UIHostingController(rootView: BankReviewItem(row: row, decision: "new", enabled: true, choose: { chosen.append($0) }, under: { EmptyView() }))
        window.rootViewController = host
        window.makeKeyAndVisible()
        defer { window.isHidden = true }
        host.view.layoutIfNeeded()
        func views(_ view: UIView) -> [UIView] { [view] + view.subviews.flatMap(views) }
        let button = try XCTUnwrap(views(host.view).compactMap { $0 as? UIButton }.first { $0.menu != nil }, "The choice is a menu")
        button.performPrimaryAction()
        defer { button.contextMenuInteraction?.dismissMenu() }
        func actions(_ element: UIMenuElement) -> [UIAction] {
            (element as? UIAction).map { [$0] } ?? (element as? UIMenu)?.children.flatMap(actions) ?? []
        }
        // The menu's items are made as it opens.
        let until = Date().addingTimeInterval(5)
        while actions(button.menu!).isEmpty && Date() < until { RunLoop.main.run(until: Date().addingTimeInterval(0.1)) }
        let items = actions(button.menu!)
        let schedule = try XCTUnwrap(items.first { $0.title == option.label }, "\(items.map(\.title))")
        XCTAssertEqual(schedule.subtitle, "Rent · due \(Money.date("2027-01-05"))")
        XCTAssertEqual(schedule.state, .off)
        XCTAssertEqual(items.filter { $0.state == .on }.map(\.title), [row.options.first { $0.id == "new" }?.label])
        XCTAssertEqual(items.map(\.title), row.options.map(\.label), "Every choice, in order")
        button.sendAction(schedule)
        XCTAssertEqual(chosen, ["schedule"])
    }
}

/// Month fields (Request 65): what they show for each date format, and which months their grid
/// offers and opens on.
final class MonthFieldTests: XCTestCase {
    override func tearDown() {
        Money.configure(budget: ["currency": "SAR"])
        super.tearDown()
    }

    /// They showed "January 2027" whatever the setting; a day's field showed it the budget's way.
    func testAMonthIsWrittenAsTheBudgetWritesDates() {
        for (format, written) in ["iso": "2027-01", "dmy": "01/2027", "mdy": "01/2027", "dmmmy": "Jan 2027"] {
            Money.configure(budget: ["currency": "USD", "dateFormat": .string(format)])
            XCTAssertEqual(Money.month("2027-01"), written, format)
        }
        Money.configure(budget: ["currency": "USD", "dateFormat": "dmmmy"])
        XCTAssertTrue(Money.date("2027-12-21").hasSuffix(Money.month("2027-12")), "as a day writes its month")
        Money.configure(budget: ["currency": "USD", "dateFormat": "dmy"])
        XCTAssertEqual(Money.month("2027-12"), "12/2027")
        XCTAssertTrue(Money.date("2027-12-21").hasSuffix(Money.month("2027-12")))
        XCTAssertEqual(Money.month(""), "", "no month yet")
        Money.configure(budget: ["currency": "USD"])
        XCTAssertEqual(Money.month("2027-01"), "2027-01", "ISO unless another is chosen")
    }

    /// A report's From after its To was swapped without a word, and Settings' report CSV refused
    /// it; a loan's rate change could take another's month, which its save refuses.
    func testTheGridOffersOnlyTheMonthsAFieldCanTake() {
        let from = MonthLimits(latest: "2027-03")
        XCTAssertTrue(from.allows("2027-03"))
        XCTAssertFalse(from.allows("2027-04"))
        XCTAssertTrue(from.allows("2019-04"))
        XCTAssertTrue(from.reaches(2027))
        XCTAssertFalse(from.reaches(2028))
        let to = MonthLimits(earliest: "2027-03")
        XCTAssertFalse(to.allows("2027-02"))
        XCTAssertTrue(to.allows("2031-11"))
        XCTAssertFalse(to.reaches(2026))
        let rate = MonthLimits(taken: ["2027-01", "2027-02"])
        XCTAssertFalse(rate.allows("2027-02"))
        XCTAssertTrue(rate.allows("2027-03"))
        XCTAssertTrue(rate.reaches(2027))
        // Only months a budget can store: the year arrows went on past four digits.
        XCTAssertFalse(MonthLimits().allows("2027-13"))
        XCTAssertFalse(MonthLimits().allows(""))
        XCTAssertFalse(MonthLimits().reaches(10_000))
        XCTAssertFalse(MonthLimits().reaches(1599))
    }

    /// It opens on the field's month; with none yet it opened on 2026 whatever the year.
    func testTheGridOpensOnTheFieldsMonth() {
        XCTAssertEqual(MonthLimits().openingYear("2031-05", current: "2026-12"), 2031)
        XCTAssertEqual(MonthLimits().openingYear("", current: "2028-02"), 2028)
        // A year with nothing to choose: the nearest one that has.
        XCTAssertEqual(MonthLimits(earliest: "2029-04").openingYear("", current: "2026-12"), 2029)
        XCTAssertEqual(MonthLimits(latest: "2024-04").openingYear("2026-01", current: "2026-12"), 2024)
        XCTAssertEqual(MonthLimits(earliest: "2027-01").openingYear("2027-06", current: "2026-12"), 2027)
    }
}
