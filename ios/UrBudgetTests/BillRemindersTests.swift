import UserNotifications
import XCTest
@testable import UrBudget

/// Bill reminders (Scheduled): what each day's notification says and when it comes, what's kept
/// on the phone, and never two for one day.
@MainActor
final class BillRemindersTests: XCTestCase {
    private let suite = "BillRemindersTests"
    private var defaults: UserDefaults { UserDefaults(suiteName: suite)! }
    private let calendar: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "Europe/Berlin")!
        return calendar
    }()

    override func setUp() async throws {
        Money.configure(budget: ["currency": "USD"])
        defaults.removePersistentDomain(forName: suite)
    }

    override func tearDown() async throws { defaults.removePersistentDomain(forName: suite) }

    private func at(_ day: String, _ hour: Int) -> Date {
        let parts = day.split(separator: "-").map { Int($0)! }
        return calendar.date(from: DateComponents(year: parts[0], month: parts[1], day: parts[2], hour: hour))!
    }

    private func day(_ day: String, due: String, _ bills: [JSON]) -> JSON {
        ["day": .string(day), "due": .string(due), "total": .int(bills.reduce(0) { $0 + $1.long("amount") }), "short": 0, "bills": .array(bills)]
    }

    private let rent: JSON = ["payee": "Rent", "amount": 180_000, "short": 20_000]
    private let internet: JSON = ["payee": "Internet", "amount": 9_500, "short": 0]
    private let phone: JSON = ["payee": "Phone", "amount": 6_000, "short": .null]

    private func notices(_ days: [JSON], _ setting: BillReminders.Setting = .init(choice: .dayBefore, hour: 9, minute: 0), hidden: Bool = false, shown: String = "",
                         now: Date? = nil) -> [BillReminders.Notice] {
        BillReminders.notices(["days": .array(days)], setting, currency: "USD", hidden: hidden, shown: shown, now: now ?? at("2026-12-28", 8), calendar: calendar)
    }

    func testOneBillSaysWhatItStillNeeds() throws {
        let notice = try XCTUnwrap(notices([day("2026-12-31", due: "2027-01-01", [rent])]).first)
        XCTAssertEqual(notice.title, "Rent is due tomorrow")
        XCTAssertEqual(notice.body, "$1,800.00. It still needs $200.00.")
        XCTAssertEqual(notice.id, "bills.2026-12-31")
        let trigger = try XCTUnwrap(notice.request.trigger as? UNCalendarNotificationTrigger)
        XCTAssertFalse(trigger.repeats)
        XCTAssertEqual(trigger.dateComponents.calendar?.identifier, .gregorian, "2026 is no Hijri year, on a phone that writes those")
        XCTAssertEqual([trigger.dateComponents.year, trigger.dateComponents.month, trigger.dateComponents.day, trigger.dateComponents.hour, trigger.dateComponents.minute],
                       [2026, 12, 31, 9, 0])
        // With its money there, or when that isn't known, the amount is all there is to say.
        XCTAssertEqual(notices([day("2026-12-31", due: "2027-01-01", [internet])]).first?.body, "$95.00")
        XCTAssertEqual(notices([day("2026-12-31", due: "2027-01-01", [phone])]).first?.body, "$60.00")
    }

    func testSeveralBillsAreOneNotification() throws {
        let all = notices([day("2026-12-31", due: "2027-01-01", [rent, internet, phone])])
        XCTAssertEqual(all.count, 1)
        XCTAssertEqual(all.first?.title, "3 bills due tomorrow")
        XCTAssertEqual(all.first?.body, "\(AppLanguage.list(["Rent", "Internet", "Phone"])). $1,955.00 in all.")
        // A payee with two bills that day is named once.
        XCTAssertEqual(notices([day("2026-12-31", due: "2027-01-01", [phone, phone])]).first?.body, "Phone. $120.00 in all.")
    }

    func testTheTitleSaysHowFarAheadItIs() {
        let onTheDay = BillReminders.Setting(choice: .day, hour: 9, minute: 0), ahead = BillReminders.Setting(choice: .threeDaysBefore, hour: 9, minute: 0)
        XCTAssertEqual(notices([day("2027-01-01", due: "2027-01-01", [rent])], onTheDay).first?.title, "Rent is due today")
        XCTAssertEqual(notices([day("2027-01-01", due: "2027-01-01", [rent, phone])], onTheDay).first?.title, "2 bills due today")
        XCTAssertEqual(notices([day("2026-12-29", due: "2027-01-01", [rent])], ahead).first?.title, "Rent is due in 3 days")
        XCTAssertEqual(notices([day("2026-12-29", due: "2027-01-01", [rent, phone])], ahead).first?.title, "2 bills due in 3 days")
        XCTAssertEqual(BillReminders.Choice.allCases.map(\.lead), [nil, 0, 1, 3])
    }

    func testHiddenAmountsLeaveNoFigureOnTheLockScreen() {
        let one = notices([day("2026-12-31", due: "2027-01-01", [rent])], hidden: true).first
        XCTAssertEqual(one?.title, "Rent is due tomorrow")
        XCTAssertEqual(one?.body, "It still needs money.")
        XCTAssertEqual(notices([day("2026-12-31", due: "2027-01-01", [internet])], hidden: true).first?.body, "")
        XCTAssertEqual(notices([day("2026-12-31", due: "2027-01-01", [rent, internet])], hidden: true).first?.body, "Rent and Internet")
    }

    func testNeverTwoForOneDayNorOneForATimeGoneBy() {
        let days = [day("2026-12-28", due: "2026-12-29", [phone]), day("2026-12-28", due: "2026-12-29", [internet]), day("2026-12-31", due: "2027-01-01", [rent])]
        XCTAssertEqual(notices(days).map(\.day), ["2026-12-28", "2026-12-31"], "A day has one, whatever is asked")
        XCTAssertEqual(notices(days, now: at("2026-12-28", 10)).map(\.day), ["2026-12-31"], "09:00 has gone by today")
        // One came at 09:00 today: a later time chosen since doesn't bring a second.
        XCTAssertEqual(notices(days, .init(choice: .dayBefore, hour: 18, minute: 0), shown: "2026-12-28", now: at("2026-12-28", 10)).map(\.day), ["2026-12-31"])
        XCTAssertTrue(notices([day("2026-12-31", due: "2027-01-01", [])]).isEmpty)
        XCTAssertTrue(BillReminders.notices(.null, .standard, currency: "USD", hidden: false).isEmpty, "An engine that can't say")
    }

    /// The engine's own days, worded: a rent whose category has 1,600.00 of it.
    func testTheEnginesDaysAreWorded() throws {
        let budget: JSON = [
            "name": "Home", "currency": "USD", "schemaVersion": 3,
            "accounts": [["id": "a", "name": "Checking", "kind": "cash", "openingBalance": 500_000, "archived": false]],
            "categories": [["id": "rent", "group": "Bills", "name": "Rent", "target": 0]],
            "assignments": [["month": "2026-12", "categoryId": "rent", "amount": 160_000]], "transactions": [],
            "schedules": [["id": "s", "nextDate": "2026-12-20", "anchorDate": "2026-12-20", "frequency": "monthly",
                           "transaction": ["id": "s-t", "date": "2026-12-20", "accountId": "a", "payee": "Landlord", "memo": "", "amount": -180_000,
                                           "status": "uncleared", "splits": [["amount": -180_000, "categoryId": "rent"]]]]],
        ]
        let read = { (lead: Int64) in try NativeCore.engine("billReminders", budget: budget, params: ["today": "2026-12-17", "lead": .int(lead)]) }
        let morning = at("2026-12-17", 8)
        let first = try XCTUnwrap(notices(try read(1)["days"].array, now: morning).first)
        XCTAssertEqual([first.day, first.title, first.body], ["2026-12-19", "Landlord is due tomorrow", "$1,800.00. It still needs $200.00."])
        let ahead = BillReminders.Setting(choice: .threeDaysBefore, hour: 9, minute: 0)
        XCTAssertEqual(notices(try read(3)["days"].array, ahead, now: morning).first?.title, "Landlord is due in 3 days")
        XCTAssertEqual(notices(try read(3)["days"].array, ahead, now: morning).first?.day, "2026-12-17")
    }

    func testARequestThatAlreadySaysItIsLeftAlone() throws {
        let notice = try XCTUnwrap(notices([day("2026-12-31", due: "2027-01-01", [rent])]).first)
        XCTAssertTrue(notice.matches(notice.request))
        var later = notice
        later.when.hour = 18
        XCTAssertFalse(later.matches(notice.request))
        var other = notice
        other.body = "$1,800.00"
        XCTAssertFalse(other.matches(notice.request))
    }

    func testTheChoiceIsKeptOnThePhone() {
        typealias Setting = BillReminders.Setting
        XCTAssertEqual(Setting.load(defaults), .standard)
        XCTAssertEqual(Setting.standard.choice, .off, "Off until chosen")
        XCTAssertEqual(Setting.standard.summary(calendar), "Off")
        let chosen = Setting(choice: .threeDaysBefore, hour: 18, minute: 30)
        chosen.save(defaults)
        XCTAssertEqual(Setting.load(defaults), chosen)
        XCTAssertTrue(chosen.summary(calendar).hasPrefix("3 days before, "), chosen.summary(calendar))
        defaults.set("2", forKey: Setting.choiceKey)
        defaults.set(25, forKey: Setting.hourKey)
        XCTAssertEqual(Setting.load(defaults), Setting(choice: .off, hour: 9, minute: 30))
    }

    /// The last day one came is worked out from the times asked for, and outlives them.
    func testTheLastDayOneCameIsRemembered() async {
        defaults.set(["2026-12-28": at("2026-12-28", 9).timeIntervalSince1970, "2026-12-31": at("2026-12-31", 9).timeIntervalSince1970], forKey: "bills.reminder.times")
        XCTAssertEqual(BillReminders.lastShown(defaults, now: at("2026-12-28", 8)), "")
        XCTAssertEqual(BillReminders.lastShown(defaults, now: at("2026-12-28", 10)), "2026-12-28")
        defaults.removeObject(forKey: "bills.reminder.times")
        XCTAssertEqual(BillReminders.lastShown(defaults, now: at("2026-12-29", 10)), "2026-12-28")
    }
}

/// "Found in your transactions" on Scheduled: payments that repeat with no schedule yet.
final class RepeatingPaymentsTests: XCTestCase {
    private let read: JSON = ["found": [
        ["key": "stream", "payee": "Streaming", "accountId": "checking", "categoryId": "fun", "subcategoryId": "tv", "amount": 1_299, "frequency": "monthly",
         "nextDate": "2027-01-05", "previousAmount": 999],
        ["key": "gym", "payee": "Gym", "accountId": "checking", "categoryId": .null, "subcategoryId": .null, "amount": 4_000, "frequency": "weekly",
         "nextDate": "2027-01-02", "previousAmount": .null],
        ["payee": "No key"],
    ], "monthlyTotal": 18_619]

    func testTheOnesFoundWithoutThoseNotWanted() {
        let found = RepeatingPayment.list(read)
        XCTAssertEqual(found.map(\.id), ["stream", "gym"])
        XCTAssertEqual([found[0].previous, found[1].previous], [999, nil])
        XCTAssertEqual([found[0].subcategory, found[1].subcategory], ["tv", nil])
        XCTAssertEqual(found[1].category, "")
        XCTAssertEqual(RepeatingPayment.list(read, dismissed: ["stream"]).map(\.id), ["gym"])
        XCTAssertTrue(RepeatingPayment.list(.null).isEmpty)
    }

    /// What the engine finds in a register, as the section lists it, and its "Not now".
    func testTheEnginesOwnFindings() throws {
        let days: [(String, Int64)] = [("2026-08-05", 999), ("2026-09-05", 999), ("2026-10-05", 999), ("2026-11-05", 1_299), ("2026-12-05", 1_299)]
        let rows: [JSON] = days.map { day, amount in
            ["id": .string("t" + day), "accountId": "card", "date": .string(day), "payee": "Streaming", "memo": "", "amount": .int(-amount), "status": "cleared",
             "splits": [["amount": .int(-amount), "categoryId": "fun"]]]
        }
        let budget: JSON = ["name": "Home", "currency": "USD", "schemaVersion": 3, "assignments": [], "transactions": .array(rows),
                            "accounts": [["id": "card", "name": "Card", "kind": "cash", "openingBalance": 0, "archived": false]],
                            "categories": [["id": "fun", "group": "Life", "name": "Fun", "target": 0]]]
        let read = { (dismissed: [String]) in
            try NativeCore.engine("repeatingPayments", budget: budget, params: ["today": "2026-12-28", "dismissed": .array(dismissed.map { .string($0) })])
        }
        let found = RepeatingPayment.list(try read([]))
        XCTAssertEqual(found.count, 1)
        let payment = try XCTUnwrap(found.first)
        XCTAssertEqual([payment.payee, payment.account, payment.category, payment.frequency, payment.next, payment.anchor], ["Streaming", "card", "fun", "monthly", "2027-01-05", "2027-01-05"])
        XCTAssertEqual([payment.amount, payment.previous], [1_299, 999])
        XCTAssertNil(payment.subcategory)
        XCTAssertTrue(ScheduleFrequency.all.contains { $0.id == payment.frequency })
        XCTAssertTrue(RepeatingPayment.list(try read([payment.id])).isEmpty)
    }

    func testNotNowIsKeptForEachBudget() {
        let defaults = UserDefaults(suiteName: "RepeatingPaymentsTests")!
        defaults.removePersistentDomain(forName: "RepeatingPaymentsTests")
        RepeatingDismissals.add("stream", "home", defaults)
        RepeatingDismissals.add("gym", "home", defaults)
        RepeatingDismissals.add("gym", "home", defaults)
        XCTAssertEqual(RepeatingDismissals.load("home", defaults), ["stream", "gym"])
        XCTAssertTrue(RepeatingDismissals.load("work", defaults).isEmpty)
        XCTAssertTrue(RepeatingDismissals.load(nil, defaults).isEmpty)
        defaults.removePersistentDomain(forName: "RepeatingPaymentsTests")
    }

    /// Schedule opens the schedule's own form on what the register says, to check and save.
    func testAScheduleOpensFilledIn() {
        let budget: JSON = ["accounts": [["id": "other", "kind": "cash"], ["id": "checking", "kind": "cash"]], "categories": [["id": "fun", "name": "Fun"]]]
        let found = RepeatingPayment.list(read)
        let opening = ScheduleOpening(schedule: nil, found: found[0], budget: budget, today: "2026-12-28")
        XCTAssertEqual([opening.account, opening.payee, opening.category, opening.frequency, opening.nextDate, opening.anchorDate, opening.direction],
                       ["checking", "Streaming", "fun", "monthly", "2027-01-05", "2027-01-05", "out"])
        XCTAssertEqual(opening.amount, 1_299)
        XCTAssertEqual(opening.choice, PayeeChoices.picked("fun", subcategory: "tv"), "Its own category stays when the payee has a usual one")
        var odd = found[1]
        odd.frequency = "sometimes"
        odd.next = ""
        let plain = ScheduleOpening(schedule: nil, found: odd, budget: budget, today: "2026-12-28")
        XCTAssertEqual([plain.frequency, plain.nextDate, plain.category], ["monthly", "2026-12-29", ""])
        XCTAssertEqual(plain.choice, PayeeChoices.Choice())
    }
}
