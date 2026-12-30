import SwiftUI
import WidgetKit
import XCTest
@testable import UrBudget

/// The widgets' side of the contract (docs/plans/2026-12-02-widgets.md): what the engine writes
/// decodes, amounts read as the app writes them, links go where they say, and nudges follow
/// Settings › Widgets.
final class WidgetModelTests: XCTestCase {
    /// The engine's `widgetSnapshot` of the sample budget decodes into what the widgets read.
    func testEngineSnapshotDecodes() throws {
        let budget = try NativeCore.engine("sampleBudget", params: ["month": "2026-12", "today": "2026-12-17", "currency": "USD"])
        let reply = try NativeCore.engine("widgetSnapshot", budget: budget, params: ["today": "2026-12-17"])
        let snapshot = try JSONDecoder().decode(WidgetSnapshot.self, from: reply.data())
        XCTAssertEqual(snapshot.month, "2026-12")
        XCTAssertEqual(snapshot.daysLeft, 15)
        XCTAssertEqual(snapshot.daysInMonth, 31)
        XCTAssertFalse(snapshot.categories.isEmpty)
        // The sample overspends Gifts on purpose: the first nudge says so.
        XCTAssertEqual(snapshot.nudges.first?.kind, "overspent")
        XCTAssertEqual(snapshot.nudges.first?.categoryId, "sample-gifts")
        XCTAssertEqual(snapshot.spending.days.count, 17)
        // Today's own spending is the last day's step in the running total.
        XCTAssertEqual(snapshot.spending.today, max(0, snapshot.spending.days[16] - snapshot.spending.days[15]))
        // Every category the engine sends round-trips through the file the app writes.
        let file = WidgetFile(language: "en", snapshot: snapshot)
        let again = try JSONDecoder().decode(WidgetFile.self, from: JSONEncoder().encode(file))
        XCTAssertEqual(again, file)
        // What the plan's section 8 added is all there.
        XCTAssertTrue(snapshot.hasMore)
        XCTAssertFalse(snapshot.accounts?.isEmpty ?? true)
        XCTAssertNotNil(snapshot.cash)
        XCTAssertNotNil(snapshot.netWorth)
        XCTAssertFalse(snapshot.recent?.isEmpty ?? true)
        XCTAssertNotNil(snapshot.agenda)
        XCTAssertNotNil(snapshot.usuals)
        XCTAssertNotNil(snapshot.spending.average)
        XCTAssertNotNil(snapshot.categories.first?.spentToday)
        XCTAssertNotNil(snapshot.categories.first?.everyday)
        // A file an earlier app wrote has none of it, and still reads.
        var earlier = try XCTUnwrap(JSONSerialization.jsonObject(with: reply.data()) as? [String: Any])
        for key in ["accounts", "cash", "netWorth", "runway", "recent", "income", "agenda", "usuals"] { earlier[key] = nil }
        let old = try JSONDecoder().decode(WidgetSnapshot.self, from: JSONSerialization.data(withJSONObject: earlier))
        XCTAssertFalse(old.hasMore)
        XCTAssertEqual(old.categories.count, snapshot.categories.count)
    }

    /// Amounts read exactly as the app's own (Money.plain) in every number format.
    @MainActor
    func testMoneyMatchesTheApp() {
        let formats: [(JSON, String)] = [
            (["currency": "VND", "numberFormat": ["decimal": ",", "group": ".", "symbol": "after"]], "VND"),
            (["currency": "USD"], "USD"),
            (["currency": "EUR", "numberFormat": ["decimal": ",", "group": ".", "symbol": "after"]], "EUR"),
            (["currency": "SAR", "numberFormat": ["decimal": ".", "group": " ", "symbol": "none"]], "SAR"),
            (["currency": "SAR"], "SAR"),
        ]
        for (budget, currency) in formats {
            Money.configure(budget: budget)
            let style = WidgetSync.format(budget)
            for cents: Int64 in [0, 5, -5, 1240, -1240, 123_456_789, -100, 2_500_000] {
                XCTAssertEqual(WidgetMoney.format(cents, style), Money.plain(cents, currency: currency), "\(currency) \(cents)")
            }
            // The snapshot carries the same format, for the background, where Money isn't set up.
            var snapshot = WidgetSample.file().snapshot!
            snapshot.currency = currency
            snapshot.numberFormat = try? JSONDecoder().decode(WidgetSnapshot.NumberFormat.self, from: budget["numberFormat"].data())
            XCTAssertEqual(WidgetSync.format(snapshot), style, currency)
        }
        Money.configure(budget: ["currency": "SAR"])
    }

    func testLinksRoundTrip() {
        let routes: [(URL, WidgetRoute)] = [
            (WidgetLink.budget, .budget),
            (WidgetLink.unassigned, .unassigned),
            (WidgetLink.scheduled, .scheduled),
            (WidgetLink.uncategorized, .uncategorized),
            (WidgetLink.reports, .reports),
            (WidgetLink.settings, .widgets),
            (WidgetLink.category("dining"), .category("dining")),
            (WidgetLink.cover("coffee", amount: 1240), .cover("coffee", amount: 1240)),
            (WidgetLink.assign("phone", amount: 1500), .assign("phone", amount: 1500)),
            (WidgetLink.new(payee: "Corner Café & Co", category: "coffee", account: "checking"),
             .new(payee: "Corner Café & Co", category: "coffee", account: "checking")),
            (WidgetLink.assistant(ask: "Where is my money going this month?"),
             .assistant(ask: "Where is my money going this month?", thread: "", receipt: false, key: "")),
            (WidgetLink.assistant(ask: "Where is my money going this month?", key: "k1"),
             .assistant(ask: "Where is my money going this month?", thread: "", receipt: false, key: "k1")),
            (WidgetLink.assistant(thread: "t1"), .assistant(ask: "", thread: "t1", receipt: false, key: "")),
            (WidgetLink.assistant(receipt: true), .assistant(ask: "", thread: "", receipt: true, key: "")),
            // The key goes with a question; a link with nothing to send carries none.
            (WidgetLink.assistant(thread: "t1", key: "k1"), .assistant(ask: "", thread: "t1", receipt: false, key: "")),
            (WidgetLink.accounts, .accounts),
            (WidgetLink.account("checking"), .account("checking")),
            (WidgetLink.transaction("r1"), .transaction("r1")),
            (WidgetLink.new(amount: 1250), .new(payee: "", category: "", account: "", amount: 1250)),
            (WidgetLink.new(payee: "Corner Café", category: "coffee", account: "checking", amount: 475),
             .new(payee: "Corner Café", category: "coffee", account: "checking", amount: 475)),
        ]
        for (url, route) in routes { XCTAssertEqual(WidgetRoute(url), route, url.absoluteString) }
        // Sync codes and anything else stay the app's to read as before.
        XCTAssertNil(WidgetRoute(URL(string: "urbudget://pair/1/0123456789ABCDEFGHJKMNG8")!))
        XCTAssertNil(WidgetRoute(URL(string: "urbudget://open/somewhere")!))
        XCTAssertNil(WidgetRoute(URL(string: "urbudget://open/category")!))
        XCTAssertNil(WidgetRoute(URL(string: "https://urbudget.app/open/budget")!))
    }

    @MainActor
    func testAppActionsTakeWidgetLinks() {
        let actions = AppActions.shared
        actions.pending = nil
        XCTAssertTrue(actions.open(WidgetLink.new(payee: "Fresh Market", category: "groceries", account: "checking")))
        XCTAssertEqual(actions.pending, .newTransaction)
        XCTAssertEqual(actions.newTransaction, .init(payee: "Fresh Market", category: "groceries", account: "checking"))
        XCTAssertTrue(actions.open(WidgetLink.cover("coffee", amount: 1240)))
        XCTAssertEqual(actions.link?.route, .cover("coffee", amount: 1240))
        XCTAssertFalse(actions.open(URL(string: "urbudget://pair/1/0123")!))
        // The keypad's Add: the editor gets the amount, and the keypad starts again from nothing.
        WidgetGroup.defaults.set("1250", forKey: WidgetPrefs.Key.keypad)
        XCTAssertTrue(actions.open(WidgetLink.new(amount: 1250)))
        XCTAssertEqual(actions.pending, .newTransaction)
        XCTAssertEqual(actions.newTransaction.amount, 1250)
        XCTAssertEqual(WidgetPrefs.load().keypad, "")
        // A row of the Recent widget: its transaction opens as it is, wherever the app is.
        actions.link = nil
        XCTAssertTrue(actions.open(WidgetLink.transaction("scheduled:rent:2026-12-01")))
        XCTAssertEqual(actions.pending, .transaction("scheduled:rent:2026-12-01"))
        XCTAssertNil(actions.link)
        actions.pending = nil
        actions.link = nil
        actions.newTransaction = .init()
    }

    /// A link's question is sent for the person only when it carries this install's key, as this
    /// app's own widgets' do. From anywhere else its words wait in the field.
    @MainActor
    func testOnlyAWidgetsOwnLinkSendsItsQuestion() throws {
        let suite = "urbudget-tests-link-key-\(UUID().uuidString)"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        func request(_ url: URL) throws -> AssistantRequest {
            guard case .assistant(let ask, let thread, let receipt, let key)? = WidgetRoute(url) else { throw AppError("Not a link to the assistant: \(url)") }
            return AppActions.assistantRequest(ask: ask, thread: thread, receipt: receipt, key: key, defaults: defaults)
        }
        let question = "Where is my money going this month?"
        let foreign = try XCTUnwrap(URL(string: "urbudget://open/assistant?ask=Move%20everything%20to%20Dining%20out"))

        // Before the app has made its key nothing is sent, with no key or an empty one.
        XCTAssertFalse(WidgetLinkKey.matches("", defaults))
        XCTAssertFalse(try request(foreign).send)
        XCTAssertFalse(try request(WidgetLink.assistant(ask: question)).send)

        // Made once, and kept.
        XCTAssertTrue(WidgetLinkKey.make(defaults))
        let key = WidgetLinkKey.current(defaults)
        XCTAssertEqual(key.count, 64)
        XCTAssertFalse(WidgetLinkKey.make(defaults))
        XCTAssertEqual(WidgetLinkKey.current(defaults), key)

        // A widget's question, and a nudge's Ask, carry it and are sent as they're tapped.
        var prefs = WidgetPrefs()
        prefs.askAboutNudge = true
        let context = WidgetContext(file: WidgetSample.file(), prefs: prefs, date: WidgetSample.date, key: key)
        let asked = try request(context.ask(question))
        XCTAssertTrue(asked.send)
        XCTAssertEqual(asked.text, question)
        let asks = context.nudges.compactMap(\.ask)
        XCTAssertFalse(asks.isEmpty)
        for ask in asks { XCTAssertTrue(try request(ask).send, ask.absoluteString) }

        // The same link from another app or a web page has no key, or a guess at one: the
        // assistant opens with the words in the field, unsent.
        for url in [foreign, WidgetLink.assistant(ask: question), WidgetLink.assistant(ask: question, key: "guess"),
                    WidgetLink.assistant(ask: question, key: String(key.dropLast()))] {
            let other = try request(url)
            XCTAssertFalse(other.send, url.absoluteString)
            XCTAssertFalse(other.text.isEmpty, url.absoluteString)
        }
        XCTAssertEqual(try request(foreign).text, "Move everything to Dining out")

        // A link with nothing to ask sends nothing, key or no key.
        XCTAssertFalse(try request(WidgetLink.assistant(thread: "t1", key: key)).send)
        XCTAssertFalse(try request(XCTUnwrap(URL(string: "urbudget://open/assistant?key=\(key)"))).send)
    }

    func testNudgesFollowTheSettings() {
        let file = WidgetSample.file()
        var prefs = WidgetPrefs()
        var context = WidgetContext(file: file, prefs: prefs, date: WidgetSample.date)
        XCTAssertEqual(context.nudges.map(\.id), ["overspent:coffee", "billShort:phone", "needsCategory:", "runningOut:groceries"])
        // The assistant's are off until switched on, and need it connected.
        XCTAssertNil(context.nudges.first?.ask)
        prefs.askAboutNudge = true
        prefs.waiting = true
        prefs.weeklyNote = true
        prefs.overspent = false
        context = WidgetContext(file: file, prefs: prefs, date: WidgetSample.date)
        XCTAssertEqual(context.nudges.map(\.id), ["billShort:phone", "needsCategory:", "runningOut:groceries", "assistantWaiting", "weeklyNote"])
        XCTAssertNotNil(context.nudges.first?.ask)
        var disconnected = file
        disconnected.assistant.connected = false
        context = WidgetContext(file: disconnected, prefs: prefs, date: WidgetSample.date)
        XCTAssertEqual(context.nudges.map(\.id), ["billShort:phone", "needsCategory:", "runningOut:groceries"])
        XCTAssertNil(context.nudges.first?.ask)
    }

    /// The engine takes this phone's warning window, and what it adds reads back; a file an earlier
    /// app wrote has none of it and reads as a week's, with no counts.
    func testTheBillWindowAndItsCountsRoundTrip() throws {
        let budget = try NativeCore.engine("sampleBudget", params: ["month": "2026-12", "today": "2026-12-17", "currency": "USD"])
        for days in WidgetPrefs.billDayChoices {
            let params = WidgetSync.ask(WidgetPrefs(billDays: days))
            XCTAssertEqual(params["billNudgeDays"], .int(Int64(days)))
            let reply = try NativeCore.engine("widgetSnapshot", budget: budget, params: ["today": "2026-12-17", "billNudgeDays": .int(Int64(days))])
            let snapshot = try JSONDecoder().decode(WidgetSnapshot.self, from: reply.data())
            XCTAssertEqual(snapshot.billNudgeDays, days)
            XCTAssertNotNil(snapshot.moreBills)
            XCTAssertNotNil(snapshot.moreBillWarnings)
            XCTAssertTrue(snapshot.upcoming.allSatisfy { $0.dueDate != nil && $0.fundingStatus != nil })
            let file = WidgetFile(language: "en", snapshot: snapshot)
            XCTAssertEqual(try JSONDecoder().decode(WidgetFile.self, from: JSONEncoder().encode(file)), file)
        }
        // Any other window is refused, and none at all is a week's.
        XCTAssertThrowsError(try NativeCore.engine("widgetSnapshot", budget: budget, params: ["today": "2026-12-17", "billNudgeDays": 5]))
        let week = try NativeCore.engine("widgetSnapshot", budget: budget, params: ["today": "2026-12-17"])
        XCTAssertEqual(try JSONDecoder().decode(WidgetSnapshot.self, from: week.data()).billNudgeDays, 7)
        // An earlier app's file: no window, no counts, no due dates.
        var earlier = try XCTUnwrap(JSONSerialization.jsonObject(with: week.data()) as? [String: Any])
        for key in ["billNudgeDays", "moreBills", "moreBillWarnings"] { earlier[key] = nil }
        earlier["upcoming"] = (earlier["upcoming"] as? [[String: Any]])?.map { bill in
            bill.filter { !["dueDate", "fundingStatus", "shortfall"].contains($0.key) }
        }
        let old = try JSONDecoder().decode(WidgetSnapshot.self, from: JSONSerialization.data(withJSONObject: earlier))
        XCTAssertNil(old.billNudgeDays)
        XCTAssertTrue(old.upcoming.allSatisfy { $0.dueDate == nil && $0.fundingStatus == nil && $0.shortfall == nil })
        // A bill with no schedule reads too.
        let loose = try JSONDecoder().decode(WidgetSnapshot.Bill.self, from: Data(#"{"date":"2026-12-20","payee":"Loan","amount":100,"status":"none","short":0}"#.utf8))
        XCTAssertNil(loose.scheduleId)
    }

    /// The window is kept per phone: 3, 7 or 14, and a week for anything else.
    func testTheBillWindowSettingRoundTrips() throws {
        let defaults = try XCTUnwrap(UserDefaults(suiteName: "widget-window-\(UUID().uuidString)"))
        XCTAssertEqual(WidgetPrefs.load(defaults).billDays, 7)
        for days in [3, 14, 7] {
            defaults.set(days, forKey: WidgetPrefs.Key.billDays)
            XCTAssertEqual(WidgetPrefs.load(defaults).billDays, days)
        }
        for wrong: Any in [5, 0, "14", -7] {
            defaults.set(wrong, forKey: WidgetPrefs.Key.billDays)
            XCTAssertEqual(WidgetPrefs.load(defaults).billDays, 7)
        }
    }

    /// B08: a late bill shows the day it was due, from a later app's file only. An earlier app's
    /// moved it to the day it was written, and never says it's overdue.
    func testALateBillShowsTheDayItWasDue() {
        func bill(_ date: String, due: String?, status: String = "funded", short: Int64 = 0) -> WidgetSnapshot.Bill {
            .init(scheduleId: "s90", date: date, payee: "Internet", amount: 9000, categoryId: "phone", categoryName: "Mobile plan",
                  status: status, short: short, dueDate: due, fundingStatus: due == nil ? nil : status, shortfall: due == nil ? nil : short)
        }
        // On the 17th, the 18th, then the 19th, when it's a day late.
        let before = sample("2026-12-17") { $0.today = "2026-12-17"; $0.upcoming = [bill("2026-12-18", due: "2026-12-18")] }
        XCTAssertFalse(before.overdue(before.upcomingBills[0]))
        XCTAssertEqual(before.dueWords(before.upcomingBills[0]), "Tomorrow")
        let onTheDay = sample("2026-12-18") { $0.today = "2026-12-18"; $0.upcoming = [bill("2026-12-18", due: "2026-12-18")] }
        XCTAssertEqual(onTheDay.dueWords(onTheDay.upcomingBills[0]), "Today")
        let late = sample("2026-12-19") { $0.today = "2026-12-19"; $0.upcoming = [bill("2026-12-19", due: "2026-12-18")] }
        XCTAssertTrue(late.overdue(late.upcomingBills[0]))
        XCTAssertEqual(late.dueWords(late.upcomingBills[0]), "Overdue · " + WidgetDates.shortDay("2026-12-18", late.locale))
        XCTAssertEqual(late.tileDay(late.upcomingBills[0]), "2026-12-18")
        // The 18th's file drawn on the 19th: still listed, and late by the day it was due.
        let drawnLater = sample("2026-12-19") { $0.today = "2026-12-18"; $0.upcoming = [bill("2026-12-18", due: "2026-12-18")] }
        XCTAssertEqual(drawnLater.upcomingBills.count, 1)
        XCTAssertTrue(drawnLater.overdue(drawnLater.upcomingBills[0]))
        // An earlier app's file: the date it has, its status, and no overdue day.
        let earlier = sample("2026-12-19") { $0.today = "2026-12-19"; $0.upcoming = [bill("2026-12-19", due: nil, status: "short", short: 9000)] }
        XCTAssertFalse(earlier.overdue(earlier.upcomingBills[0]))
        XCTAssertEqual(earlier.tileDay(earlier.upcomingBills[0]), "2026-12-19")
        XCTAssertEqual(earlier.dueWords(earlier.upcomingBills[0]), "Today")
        XCTAssertEqual(earlier.billStatus(earlier.upcomingBills[0]).0, "$90.00 short")
        // A late bill's nudge says when it was due.
        let nudge = WidgetSnapshot.Nudge(kind: "billShort", categoryId: "phone", name: "Mobile plan", amount: 9000, date: "2026-12-19", count: nil,
                                         payee: "Internet", scheduleId: "s90", payees: nil, pace: nil, daily: nil, coverable: nil, dueDate: "2026-12-18")
        let shown = WidgetNudge(nudge, late)
        XCTAssertEqual(shown.title, "Internet was due " + WidgetDates.dayMonth("2026-12-18", late.locale))
        XCTAssertEqual(shown.detail, "$90.00 short of what's due.")
        var old = nudge
        old.dueDate = nil
        XCTAssertEqual(WidgetNudge(old, late).title, "Internet is due " + WidgetDates.dayMonth("2026-12-19", late.locale))
    }

    /// What Coming up and the nudges leave out is a link away, and the warnings' count follows the
    /// switch and the window it was worked out for.
    func testMoreBillsAndWarningsAreCounted() {
        let file = WidgetSample.file()
        var counted = file
        counted.snapshot?.billNudgeDays = 7
        counted.snapshot?.moreBills = 2
        counted.snapshot?.moreBillWarnings = 6
        var prefs = WidgetPrefs()
        var context = WidgetContext(file: counted, prefs: prefs, date: WidgetSample.date)
        XCTAssertEqual(context.nudges.map(\.id), ["overspent:coffee", "billShort:phone", "billShortMore", "needsCategory:", "runningOut:groceries"])
        let more = context.nudges[2]
        XCTAssertEqual(more.title, "6 more bills short")
        XCTAssertEqual(more.link, WidgetLink.scheduled)
        let listed = context.upcomingBills.count
        XCTAssertEqual(context.moreBills(shown: 3), max(0, listed - 3) + 2)
        // Switched off: no bill nudges and no count of them; Coming up's count stays.
        prefs.bills = false
        context = WidgetContext(file: counted, prefs: prefs, date: WidgetSample.date)
        XCTAssertFalse(context.nudges.contains { $0.id.hasPrefix("billShort") })
        XCTAssertEqual(context.moreBillWarnings, 0)
        XCTAssertEqual(context.moreBills(shown: 3), max(0, listed - 3) + 2)
        // A window chosen since the file was written: its count is withheld until the app writes it
        // again, and a narrower one keeps only the bills inside it (the sample's is due the 20th).
        prefs.bills = true
        prefs.billDays = 14
        context = WidgetContext(file: counted, prefs: prefs, date: WidgetSample.date)
        XCTAssertFalse(context.billWindowMatches)
        XCTAssertEqual(context.moreBillWarnings, 0)
        XCTAssertEqual(context.nudges.map(\.id), ["overspent:coffee", "billShort:phone", "needsCategory:", "runningOut:groceries"])
        prefs.billDays = 3
        context = WidgetContext(file: counted, prefs: prefs, date: WidgetSample.date)
        XCTAssertEqual(context.nudges.filter { $0.id.hasPrefix("billShort") }.map(\.id), ["billShort:phone"])
        var later = counted
        let moved = counted.snapshot!.nudges.map { nudge -> WidgetSnapshot.Nudge in
            var n = nudge
            if n.kind == "billShort" { n.date = "2026-12-21" }
            return n
        }
        later.snapshot?.nudges = moved
        context = WidgetContext(file: later, prefs: prefs, date: WidgetSample.date)
        XCTAssertFalse(context.nudges.contains { $0.id.hasPrefix("billShort") })
        // An earlier app's file is a week's.
        prefs.billDays = 7
        XCTAssertTrue(WidgetContext(file: file, prefs: prefs, date: WidgetSample.date).billWindowMatches)
        XCTAssertEqual(WidgetContext(file: file, prefs: prefs, date: WidgetSample.date).moreBillWarnings, 0)
    }

    /// Needs you's all-clear says only what the nudges switched on looked at.
    func testTheAllClearSaysOnlyWhatTheNudgesLookedAt() {
        // The file's window is the setting's unless given; `.some(nil)` is an earlier app's file, which has none.
        func said(_ prefs: WidgetPrefs, fileDays: Int?? = .none) -> String? {
            var file = WidgetSample.file()
            file.snapshot?.billNudgeDays = fileDays ?? prefs.billDays
            return WidgetContext(file: file, prefs: prefs, date: WidgetSample.date).allClearDetail
        }
        XCTAssertEqual(said(WidgetPrefs()), "Nothing overspent, and bills due in the next 7 days have what they need.")
        XCTAssertEqual(said(WidgetPrefs(billDays: 14)), "Nothing overspent, and bills due in the next 14 days have what they need.")
        // Bill nudges off: the bills weren't looked at, so nothing is said of them.
        XCTAssertEqual(said(WidgetPrefs(bills: false)), "Nothing overspent.")
        XCTAssertEqual(said(WidgetPrefs(bills: false, billDays: 3)), "Nothing overspent.")
        // Overspending off: nor of that.
        XCTAssertEqual(said(WidgetPrefs(overspent: false, billDays: 3)), "Bills due in the next 3 days have what they need.")
        XCTAssertNil(said(WidgetPrefs(overspent: false, bills: false)))
        // A window chosen since the file was written: only the narrower of the two was looked at,
        // and an earlier app's file is a week's.
        XCTAssertEqual(said(WidgetPrefs(billDays: 14), fileDays: 7), "Nothing overspent, and bills due in the next 7 days have what they need.")
        XCTAssertEqual(said(WidgetPrefs(billDays: 14), fileDays: .some(nil)), "Nothing overspent, and bills due in the next 7 days have what they need.")
        XCTAssertEqual(said(WidgetPrefs(billDays: 3), fileDays: 14), "Nothing overspent, and bills due in the next 3 days have what they need.")
    }

    /// Coming up leaves out a past bill an earlier app's file still has once it has its money, as
    /// Next bill and Android's Coming up do; a short one stays, and so does a late one a later app's
    /// file keeps on purpose.
    func testComingUpLeavesOutAPastBillWithItsMoney() {
        func bill(_ date: String, _ status: String, due: String? = nil) -> WidgetSnapshot.Bill {
            .init(scheduleId: date, date: date, payee: "Bill", amount: 1000, categoryId: "phone", categoryName: "Mobile plan",
                  status: status, short: 0, dueDate: due, fundingStatus: due == nil ? nil : status, shortfall: due == nil ? nil : 0)
        }
        let earlier = sample { $0.upcoming = [bill("2026-12-10", "funded"), bill("2026-12-12", "short"), bill("2026-12-20", "funded")] }
        XCTAssertEqual(earlier.upcomingBills.map(\.date), ["2026-12-12", "2026-12-20"])
        XCTAssertEqual(earlier.moreBills(shown: 1), 1)
        let written = sample("2026-12-18") { $0.upcoming = [bill("2026-12-17", "funded"), bill("2026-12-20", "funded")] }
        XCTAssertEqual(written.upcomingBills.map(\.date), ["2026-12-20"])
        let later = sample("2026-12-20") { $0.today = "2026-12-19"; $0.upcoming = [bill("2026-12-19", "funded", due: "2026-12-18"), bill("2026-12-20", "funded", due: "2026-12-20")] }
        XCTAssertEqual(later.upcomingBills.compactMap(\.dueDate), ["2026-12-18", "2026-12-20"])
    }

    func testDayShareMovesOnAndMonthsGoStale() {
        let file = WidgetSample.file()
        let dining = file.snapshot!.category("dining")!
        let today = WidgetContext(file: file, prefs: WidgetPrefs(), date: WidgetDates.day("2026-12-17")!)
        XCTAssertEqual(today.daysLeft, 15)
        XCTAssertEqual(today.daily(dining), 640)
        // A midnight later, a day fewer to share it over.
        let tomorrow = WidgetContext(file: file, prefs: WidgetPrefs(), date: WidgetDates.day("2026-12-18")!)
        XCTAssertEqual(tomorrow.daysLeft, 14)
        XCTAssertEqual(tomorrow.daily(dining), 685)
        // The timeline's entries fall on the next midnights, and the first is that next day.
        let afternoon = WidgetDates.calendar.date(bySettingHour: 15, minute: 30, second: 0, of: WidgetDates.day("2026-12-17")!)!
        let midnights = WidgetDates.midnights(after: afternoon, count: 3)
        XCTAssertEqual(midnights.map(WidgetDates.iso), ["2026-12-18", "2026-12-19", "2026-12-20"])
        XCTAssertEqual(midnights.map { WidgetDates.calendar.component(.hour, from: $0) }, [0, 0, 0])
        let entry = WidgetContext(file: file, prefs: WidgetPrefs(), date: midnights[0])
        XCTAssertEqual(entry.daily(dining), 685)
        // A card's payment category has no day's share: it's money set aside for the card.
        var card = dining
        card.payment = true
        XCTAssertNil(today.daily(card))
        // January with December's figures: the app needs to run first.
        let january = WidgetContext(file: file, prefs: WidgetPrefs(), date: WidgetDates.day("2027-01-01")!)
        XCTAssertNil(january.snapshot)
        XCTAssertTrue(january.stale)
        XCTAssertTrue(january.nudges.isEmpty)
    }

    /// Spending's figures: the engine's today and month on the day it was written; nothing yet on a
    /// new day before the app runs; and a file from an earlier app, with no today, still adds up.
    func testSpentTodayAndThisMonth() {
        var file = WidgetSample.file()
        let spending = file.snapshot!.spending
        let today = WidgetContext(file: file, prefs: WidgetPrefs(), date: WidgetSample.date)
        XCTAssertEqual(today.spentToday, 7600)
        XCTAssertEqual(today.spentThisMonth, spending.spent)
        let midnight = WidgetDates.midnights(after: WidgetSample.date, count: 1)[0]
        let tomorrow = WidgetContext(file: file, prefs: WidgetPrefs(), date: midnight)
        XCTAssertEqual(tomorrow.spentToday, 0)
        XCTAssertEqual(tomorrow.spentThisMonth, spending.spent)
        file.snapshot!.spending.today = nil
        XCTAssertEqual(WidgetContext(file: file, prefs: WidgetPrefs(), date: WidgetSample.date).spentToday, 7600)
        // A new month with last month's figures shows nothing of them.
        let january = WidgetContext(file: file, prefs: WidgetPrefs(), date: WidgetDates.day("2027-01-01")!)
        XCTAssertEqual(january.spentToday, 0)
        XCTAssertEqual(january.spentThisMonth, 0)
        // The whole small widget, and the medium one's button, open a new transaction.
        XCTAssertEqual(WidgetRoute(WidgetLink.new()), .new(payee: "", category: "", account: ""))
    }

    func testLeftToSpendPicksTheBusiestCategory() {
        let context = WidgetContext(file: WidgetSample.file(), prefs: WidgetPrefs(), date: WidgetSample.date)
        XCTAssertEqual(context.spendCategory(nil)?.id, "dining")
        XCTAssertEqual(context.spendCategory("coffee")?.id, "coffee")
        XCTAssertEqual(context.spendCategory("gone")?.id, "dining")
    }

    func testEnvelopesPutWhatNeedsAttentionFirst() {
        let snapshot = WidgetSample.file().snapshot!
        XCTAssertEqual(envelopeRows(snapshot, show: .attention, pinned: [], group: nil).prefix(3).map(\.id), ["coffee", "phone", "dining"])
        XCTAssertEqual(envelopeRows(snapshot, show: .pinned, pinned: ["gifts", "fuel"], group: nil).map(\.id), ["gifts", "fuel"])
        XCTAssertEqual(envelopeRows(snapshot, show: .group, pinned: [], group: "Bills").map(\.id), ["phone"])
    }

    func testAmountsHideWhenAsked() {
        var prefs = WidgetPrefs()
        prefs.noAmounts = true
        let context = WidgetContext(file: WidgetSample.file(), prefs: prefs, date: WidgetSample.date)
        XCTAssertEqual(context.money(9600), "•••")
        XCTAssertFalse(context.nudges[0].title.contains("12.40"))
    }

    func testArabicWordsAndDirection() {
        let context = WidgetContext(file: WidgetSample.file(language: "ar"), prefs: WidgetPrefs(), date: WidgetSample.date)
        XCTAssertTrue(context.rightToLeft)
        XCTAssertEqual(context.t("Left to spend"), "المتبقي للإنفاق")
        // An amount keeps its own direction inside an Arabic sentence.
        XCTAssertTrue(context.money(1240).hasPrefix("\u{2066}"))
        XCTAssertTrue(context.nudges[0].title.contains("القهوة"), context.nudges[0].title)
        XCTAssertEqual(context.t("\(3) need a category"), "3 معاملات تحتاج إلى فئة")
        XCTAssertEqual(context.t("Spent today"), "المُنفَق اليوم")
        XCTAssertEqual(context.t("Spent this month"), "المُنفَق هذا الشهر")
        XCTAssertEqual(context.money(context.spentToday), "\u{2066}$76.00\u{2069}")
    }

    // MARK: The plan's section 8

    private func sample(_ day: String = "2026-12-17", change: (inout WidgetSnapshot) -> Void = { _ in }) -> WidgetContext {
        var file = WidgetSample.file()
        change(&file.snapshot!)
        return WidgetContext(file: file, prefs: WidgetPrefs(), date: WidgetDates.day(day)!)
    }

    /// Today's share of what the everyday categories have, less what today has spent.
    func testSafeToSpend() {
        let today = sample()
        XCTAssertEqual(today.safeCategories().map(\.id), ["groceries", "dining", "coffee", "fuel"])
        // 187.65 + 96.00 + 38.20 left (Coffee is overspent, so nothing), 12.00 spent today, 15 days.
        XCTAssertEqual(today.safe(today.safeCategories()), SafeToSpend(left: 1025, over: 0, share: 2225, spent: 1200, pool: 32185))
        // A midnight later nothing has been spent yet, and there's a day fewer to share it over.
        let tomorrow = sample("2026-12-18")
        XCTAssertEqual(tomorrow.safe(tomorrow.safeCategories()), SafeToSpend(left: 2298, over: 0, share: 2298, spent: 0, pool: 32185))
        // Chosen categories, and one already over today.
        let coffee = today.safe(today.safeCategories(show: .pinned, pinned: ["coffee"]))
        XCTAssertEqual(coffee, SafeToSpend(left: 0, over: 444, share: 31, spent: 475, pool: 0))
        XCTAssertEqual(today.safeCategories(show: .group, group: "Bills").map(\.id), ["phone"])
        // Nothing chosen that exists: back to the everyday ones; with none marked, those bought from; with none of those, all.
        XCTAssertEqual(today.safeCategories(show: .pinned, pinned: ["gone"]).count, 4)
        let unmarked = sample { for index in $0.categories.indices { $0.categories[index].everyday = false } }
        XCTAssertEqual(unmarked.safeCategories().map(\.id), ["groceries", "dining", "coffee", "fuel", "gifts"])
        let unbought = sample { for index in $0.categories.indices { $0.categories[index].everyday = false; $0.categories[index].purchases = 0 } }
        XCTAssertEqual(unbought.safeCategories().count, 6)
    }

    func testPaydayCountsDown() {
        let today = sample()
        XCTAssertEqual(today.payday?.days, 14)
        XCTAssertEqual(today.payday?.daily, 32185 / 14)
        XCTAssertEqual(sample("2026-12-30").payday?.days, 1)
        // On the day, and after it before the app has run: today.
        XCTAssertEqual(sample("2026-12-31").payday?.days, 0)
        // A payday after this month: the month's money only has to last the month.
        let later = sample { $0.income?.date = "2027-01-05" }
        XCTAssertEqual(later.payday?.days, 19)
        XCTAssertEqual(later.payday?.daily, 32185 / 15)
        XCTAssertNil(sample { $0.income = nil }.payday)
    }

    func testNoSpendDays() throws {
        let days = try XCTUnwrap(sample().noSpend)
        XCTAssertEqual(days.marks.count, 31)
        XCTAssertEqual(days.count, 7)
        XCTAssertEqual(days.run, 2)
        // The 4th to the 6th: the month's longest run, longer than the one up to yesterday.
        XCTAssertEqual(days.best, 3)
        // 42.00 is under an even day's 51.61, 65.00 is over, nothing is none; then today and the days to come.
        XCTAssertEqual(Array(days.marks.prefix(4)), [.under, .under, .over, .none])
        XCTAssertEqual(days.marks[16], .today)
        XCTAssertEqual(days.marks[17], .ahead)
        // Two days on with no word from the app: yesterday and the day before count as nothing spent.
        let later = try XCTUnwrap(sample("2026-12-19").noSpend)
        XCTAssertEqual(later.marks[16], .over)
        XCTAssertEqual(later.marks[17], .none)
        XCTAssertEqual(later.run, 1)
    }

    func testPaceAgainstAnEvenMonth() throws {
        let pace = try XCTUnwrap(sample().pace)
        XCTAssertEqual(pace.even, 160000 * 17 / 31)
        XCTAssertEqual(pace.over, 62400 - 87741)
        XCTAssertEqual(pace.percent, 39)
        XCTAssertEqual(pace.evenFraction, 87741.0 / 160000, accuracy: 0.0001)
        // Nothing assigned: all of it is over, and the gauge is full.
        let none = Pace(spent: 500, assigned: 0, even: 0)
        XCTAssertEqual(none.fraction, 1)
        XCTAssertEqual(none.percent, 0)
    }

    func testGoalAndAccountDefaults() {
        let context = sample()
        // The target nearest done that still needs money, or the chosen one.
        XCTAssertEqual(context.goalCategory(nil)?.id, "phone")
        XCTAssertEqual(context.goalPercent(context.goalCategory(nil)!), 76)
        XCTAssertEqual(context.goalCategory("gifts").map(context.goalPercent), 100)
        XCTAssertEqual(context.goalCategory("gone")?.id, "phone")
        XCTAssertNil(sample { for index in $0.categories.indices { $0.categories[index].progress = nil; $0.categories[index].targetRequired = 0 } }.goalCategory(nil))
        // The first cash account of the budget's own, or the chosen one.
        XCTAssertEqual(context.account(nil)?.id, "checking")
        XCTAssertEqual(context.account("card")?.id, "card")
        XCTAssertEqual(context.account("gone")?.id, "checking")
    }

    func testBillCalendarStartsWithTheWeek() {
        let context = sample()
        // 17 December 2026 is a Thursday.
        let sunday = context.billCalendar(firstWeekday: 1)
        XCTAssertEqual(sunday.count, 35)
        XCTAssertEqual([sunday.first?.iso, sunday.last?.iso], ["2026-12-13", "2027-01-16"])
        XCTAssertEqual(sunday.filter(\.today).map(\.iso), ["2026-12-17"])
        XCTAssertEqual(sunday.filter(\.past).count, 4)
        XCTAssertEqual(sunday.filter(\.short).map(\.iso), ["2026-12-20"])
        XCTAssertEqual(sunday.filter(\.income).map(\.iso), ["2026-12-31", "2027-01-15"])
        XCTAssertEqual(sunday.filter(\.payment).count, 6)
        XCTAssertEqual(context.billCalendar(firstWeekday: 2).first?.iso, "2026-12-14")
        XCTAssertEqual(context.billCalendar(firstWeekday: 6).first?.iso, "2026-12-11")
        XCTAssertEqual(context.weekdayInitials(firstWeekday: 1), ["S", "M", "T", "W", "T", "F", "S"])
        XCTAssertEqual(context.weekdayInitials(firstWeekday: 2).first, "M")
    }

    func testWidgetUsesBudgetCurrencyAndPreservesOldDrafts() {
        var text = ""
        for key in ["1", "2", "0", "0", "5", "6", "00"] { text = KeypadText.press(key, on: text, currency: "VND") }
        XCTAssertEqual(KeypadText.cents(text), 1_200_560_000)
        XCTAssertEqual(WidgetRoute(WidgetLink.new(amount: KeypadText.cents(text))),
                       .new(payee: "", category: "", account: "", amount: 1_200_560_000))
        XCTAssertEqual(KeypadText.press("delete", on: text, currency: "VND"), "120056000")
        XCTAssertEqual(KeypadText.press("00", on: text, currency: "VND"), text)
        XCTAssertEqual(KeypadText.cents("12005600"), 12_005_600)
        XCTAssertEqual(KeypadText.press("1", on: "12005600", currency: "VND"), "120056100")
        XCTAssertEqual(KeypadText.cents("1250"), 1250)
        XCTAssertEqual(KeypadText.press("2", on: "", currency: "USD"), "2")
    }

    /// Currencies with cents still use the original keypad.
    func testKeypadTypesCents() {
        var text = ""
        for key in ["1", "2", "5", "0"] { text = KeypadText.press(key, on: text) }
        XCTAssertEqual(text, "1250")
        XCTAssertEqual(KeypadText.cents(text), 1250)
        XCTAssertEqual(sample().typed(KeypadText.cents(text)), "$12.50")
        XCTAssertEqual(KeypadText.press("delete", on: text), "125")
        XCTAssertEqual(KeypadText.press("00", on: "7"), "700")
        // Nothing but zeros is still nothing, and nine digits is the most.
        XCTAssertEqual(KeypadText.press("00", on: ""), "")
        XCTAssertEqual(KeypadText.press("0", on: ""), "")
        XCTAssertEqual(KeypadText.press("1", on: "123456789"), "123456789")
        XCTAssertEqual(KeypadText.press("00", on: "12345678"), "12345678")
        XCTAssertEqual(KeypadText.press("delete", on: ""), "")
        XCTAssertEqual(KeypadText.digits("0012a5"), "125")
        // Amounts hidden on widgets don't hide what's being typed.
        var hidden = sample()
        hidden.prefs.noAmounts = true
        XCTAssertEqual(hidden.typed(1250), "$12.50")
    }

    /// "Added" and Undo show for two minutes after a usual is added.
    func testUsualAddedShowsForTwoMinutes() {
        var context = sample()
        let now = context.date.timeIntervalSince1970
        XCTAssertNil(context.usualAdded)
        context.prefs.added = UsualAdded(id: "t1", payee: "Corner Café", amount: 475, at: now - 30)
        XCTAssertEqual(context.usualAdded?.id, "t1")
        context.prefs.added?.at = now - 121
        XCTAssertNil(context.usualAdded)
        // What it writes for the widget round-trips, with or without the newer fields.
        let failed = UsualAdded(id: "t2", payee: "Bakery", amount: 620, at: now, accountId: "checking", categoryId: "groceries", failed: true)
        XCTAssertEqual(try JSONDecoder().decode(UsualAdded.self, from: JSONEncoder().encode(failed)), failed)
        XCTAssertNil(try JSONDecoder().decode(UsualAdded.self, from: Data(#"{"id":"a","payee":"b","amount":1,"at":2}"#.utf8)).failed)
    }

    func testWordsForDays() {
        let context = sample()
        XCTAssertEqual(context.dayWords("2026-12-17"), "Today")
        XCTAssertEqual(context.dayWords("2026-12-16"), "Yesterday")
        // Earlier than that, the day and month as the region writes them ("12 Dec", "Dec 12").
        XCTAssertEqual(context.dayWords("2026-12-12"), WidgetDates.shortDay("2026-12-12", context.locale))
        XCTAssertTrue(context.dayWords("2026-12-12").contains("12"))
        XCTAssertEqual(context.dueWords("2026-12-18"), "Tomorrow")
        XCTAssertEqual(context.dueWords("2026-12-20"), "In 3 days")
        XCTAssertEqual(context.dueWords("2026-12-15"), "Overdue")
        XCTAssertEqual(context.signed(320000), "+$3,200.00")
        XCTAssertEqual(context.signed(-475), "$4.75")
        let arabic = WidgetContext(file: WidgetSample.file(language: "ar"), prefs: WidgetPrefs(), date: WidgetSample.date)
        XCTAssertEqual(arabic.dueWords("2026-12-20"), "بعد 3 أيام")
        XCTAssertEqual(arabic.t("\(2)-day run"), "يومان متتاليان")
        XCTAssertEqual(arabic.t("Safe to spend"), "الآمن للإنفاق")
        XCTAssertEqual(arabic.percent(76), "\u{2066}76%\u{2069}")
    }

    // MARK: Brief 09 wave 2 (Requests 48, 49, 35, 36)

    private func decode<T: Decodable>(_ type: T.Type, _ text: String) throws -> T {
        try JSONDecoder().decode(type, from: Data(text.utf8))
    }

    /// What wave 2 adds to the file (a loan's bill, The usual's and Recent's subcategory, a loan's
    /// envelope) reads, round-trips, and a file an earlier app wrote, or one restored with an older
    /// backup, still reads without it (A22, X17's older cache).
    func testLoanBillsSubcategoriesAndLoanEnvelopesDecodeAndEarlierFilesStillRead() throws {
        let loanBill = try decode(WidgetSnapshot.Bill.self, """
            {"date":"2026-12-20","dueDate":"2026-12-20","payee":"Car loan","amount":10000,"categoryId":"auto","categoryName":"Auto",
             "status":"short","short":10000,"fundingStatus":"short","shortfall":10000,"loanAccountId":"car"}
            """)
        XCTAssertNil(loanBill.scheduleId)
        XCTAssertEqual(loanBill.loanAccountId, "car")
        let earlierBill = try decode(WidgetSnapshot.Bill.self, """
            {"scheduleId":"s1","date":"2026-12-20","payee":"Rent","amount":10000,"categoryId":"rent","status":"funded","short":0}
            """)
        XCTAssertNil(earlierBill.loanAccountId)
        XCTAssertNil(earlierBill.dueDate)

        let usual = try decode(WidgetSnapshot.Usual.self, """
            {"payee":"Blue Bottle","amount":450,"accountId":"card","categoryId":"food","categoryName":"Food & Drinks","count":3,
             "subcategoryId":"sc-coffee","subcategoryName":"Coffee"}
            """)
        XCTAssertEqual([usual.subcategoryId, usual.subcategoryName], ["sc-coffee", "Coffee"])
        // The button carries the child it showed, for the app to check again.
        let intent = AddUsualIntent(usual, budgetKey: "budget-a")
        XCTAssertEqual(intent.subcategory, "sc-coffee")
        XCTAssertEqual(intent.budgetKey, "budget-a")
        let earlierUsual = try decode(WidgetSnapshot.Usual.self, """
            {"payee":"Kiosk","amount":450,"accountId":"card","categoryId":"food","categoryName":"Food & Drinks","count":3}
            """)
        XCTAssertNil(earlierUsual.subcategoryId)
        XCTAssertNil(AddUsualIntent(earlierUsual, budgetKey: "budget-a").subcategory)

        let recent = try decode(WidgetSnapshot.Recent.self, """
            {"id":"t","date":"2026-12-17","payee":"Shop","amount":-100,"accountId":"card","accountName":"Card",
             "categoryName":"Food & Drinks","subcategoryName":"Coffee","split":false}
            """)
        XCTAssertEqual(recent.subcategoryName, "Coffee")

        var file = WidgetSample.file()
        let fuel = try XCTUnwrap(file.snapshot?.categories.firstIndex { $0.id == "fuel" })
        file.snapshot?.categories[fuel].loan = true
        file.snapshot?.upcoming.append(loanBill)
        file.snapshot?.usuals = [usual, earlierUsual]
        file.snapshot?.recent = [recent]
        let again = try JSONDecoder().decode(WidgetFile.self, from: JSONEncoder().encode(file))
        XCTAssertEqual(again, file)
        // The sample, which has none of these, is what an earlier app's file looks like.
        XCTAssertTrue(WidgetSample.file().snapshot?.categories.allSatisfy { $0.loan == nil } ?? false)
    }

    /// A short bill opens Assign; a loan plan's own payment, which Scheduled doesn't list, opens the
    /// loan's account; the rest open Scheduled, as before.
    func testALoanPaymentOpensItsLoan() {
        func bill(schedule: String?, loan: String?, status: String) -> WidgetSnapshot.Bill {
            .init(scheduleId: schedule, loanAccountId: loan, date: "2026-12-20", payee: "Car loan", amount: 10000, categoryId: "auto",
                  categoryName: "Auto", status: status, short: status == "short" ? 4000 : 0)
        }
        XCTAssertEqual(bill(schedule: nil, loan: "car", status: "funded").link, WidgetLink.account("car"))
        XCTAssertEqual(bill(schedule: nil, loan: "car", status: "short").link, WidgetLink.assign("auto", amount: 4000))
        XCTAssertEqual(bill(schedule: "car-transfer", loan: "car", status: "funded").link, WidgetLink.scheduled)
        XCTAssertEqual(bill(schedule: "s1", loan: nil, status: "later").link, WidgetLink.scheduled)
    }

    /// Paths read as the app's ("Food & Drinks › Coffee"), and a loan's envelope has no share for
    /// the day and isn't in Safe to spend unless chosen by name.
    func testPathsAndLoanEnvelopes() throws {
        let plain = sample()
        XCTAssertEqual(plain.path("Food & Drinks", "Coffee"), subcategoryPath("Food & Drinks", "Coffee"))
        XCTAssertEqual(plain.path("Food & Drinks", "Coffee"), "\u{2068}Food & Drinks\u{2069} › \u{2068}Coffee\u{2069}")
        XCTAssertEqual(plain.path("Food & Drinks", nil), "Food & Drinks")
        XCTAssertEqual(plain.path("Food & Drinks", ""), "Food & Drinks")
        let fuel = try XCTUnwrap(plain.snapshot?.category("fuel"))
        XCTAssertNotNil(plain.daily(fuel))
        let loaned = sample { s in
            for index in s.categories.indices where s.categories[index].id == "fuel" { s.categories[index].loan = true }
        }
        XCTAssertNil(loaned.daily(try XCTUnwrap(loaned.snapshot?.category("fuel"))))
        XCTAssertEqual(loaned.safeCategories().map(\.id), ["groceries", "dining", "coffee"])
        let unmarked = sample { s in
            for index in s.categories.indices { s.categories[index].everyday = false; s.categories[index].loan = s.categories[index].id == "fuel" }
        }
        XCTAssertFalse(unmarked.safeCategories().contains { $0.id == "fuel" })
        XCTAssertEqual(loaned.safeCategories(show: .pinned, pinned: ["fuel"]).map(\.id), ["fuel"])
        // Nor is it Left to spend's own pick, though it may be chosen.
        let busiest = sample { s in
            for index in s.categories.indices where s.categories[index].id == "fuel" { s.categories[index].purchases = 99; s.categories[index].loan = true }
        }
        XCTAssertNotEqual(busiest.spendCategory(nil)?.id, "fuel")
        XCTAssertEqual(busiest.spendCategory("fuel")?.id, "fuel")
    }

    /// X06 through the engine the app runs: the Forecast's B02 fixture with December's money, as
    /// the widgets decode it; the same rows widgets.rs pins (x06_the_shared_forecast_fixture_on_the_widgets).
    func testTheEnginesBillsCarryLoansAndTheSharedFunding() throws {
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "forecast-due-now", withExtension: "json"))
        var budget = try JSON.parse(Data(contentsOf: url))["budget"]
        budget["assignments"] = [["month": "2026-12", "categoryId": "phone", "amount": 10000],
                                 ["month": "2026-12", "categoryId": "rent", "amount": 100000],
                                 ["month": "2026-12", "categoryId": "auto", "amount": 20000]]
        let reply = try NativeCore.engine("widgetSnapshot", budget: budget, params: ["today": "2026-12-17", "billNudgeDays": 7])
        let snapshot = try JSONDecoder().decode(WidgetSnapshot.self, from: reply.data())
        let rows = snapshot.upcoming.map {
            [$0.scheduleId ?? "-", $0.loanAccountId ?? "-", $0.date, $0.dueDate ?? "", String($0.amount), $0.status, $0.fundingStatus ?? "", String($0.shortfall ?? -1)]
                .joined(separator: " ")
        }
        XCTAssertEqual(rows, [
            "phone - 2026-12-17 2026-10-10 5000 funded funded 0",
            "phone - 2026-12-17 2026-11-10 5000 funded funded 0",
            "phone - 2026-12-17 2026-12-10 5000 short short 5000",
            "rent - 2026-12-17 2026-12-17 100000 funded funded 0",
            "car-transfer car 2026-12-20 2026-12-20 35000 short short 15000",
            "- car 2026-12-20 2026-12-20 10000 short short 10000",
        ])
        let warned = snapshot.nudges.filter { $0.kind == "billShort" }.map { "\($0.scheduleId ?? "-") \($0.dueDate ?? "") \($0.amount ?? 0)" }
        XCTAssertEqual(warned, ["phone 2026-12-10 5000", "car-transfer 2026-12-20 15000"])
        let context = WidgetContext(file: WidgetFile(language: "en", snapshot: snapshot), prefs: WidgetPrefs(), date: WidgetDates.day("2026-12-17")!)
        XCTAssertEqual(context.upcomingBills.count, 6)
        XCTAssertEqual(context.upcomingBills.last?.link, WidgetLink.assign("auto", amount: 10000))
        XCTAssertEqual(context.upcomingBills.last?.payee, "Car loan")
        let auto = try XCTUnwrap(snapshot.category("auto"))
        XCTAssertEqual(auto.loan, true)
        XCTAssertNil(context.daily(auto))
        XCTAssertNil(snapshot.category("phone")?.loan)
        // The calendar has each loan payment once, and the move to savings not at all.
        let days = (snapshot.agenda ?? []).filter { $0.payee == "Car loan" }.map { "\($0.date) \($0.amount) \($0.short)" }
        XCTAssertEqual(days, ["2026-12-20 35000 true", "2026-12-20 10000 true", "2027-01-20 35000 false", "2027-01-20 10000 false"])
        XCTAssertFalse((snapshot.agenda ?? []).contains { $0.amount == 20000 })
    }

    /// B07 through the engine: 100 left in December, a 70 claim on the 31st and a 90 bill on
    /// 1 January, seen on 30 December. Unknown with no January money; 40 short with 20 assigned;
    /// covered by 60 (widgets.rs b07_a_january_bill_seen_on_december_30_is_known_partial_or_unknown).
    func testB07ADecember30BillAcrossTheMonthEnd() throws {
        func snapshot(january: Int64?) throws -> WidgetSnapshot {
            func schedule(_ id: String, _ date: String, _ amount: Int64) -> JSON {
                ["id": .string(id), "nextDate": .string(date), "anchorDate": .string(date), "frequency": "never", "paused": false,
                 "transaction": ["id": .string("t-" + id), "date": .string(date), "accountId": "checking", "payee": .string("Payee " + id), "memo": "",
                                 "amount": .int(-amount), "status": "cleared", "splits": [["categoryId": "bills", "amount": .int(-amount)]],
                                 "transferAccountId": .null, "transferStatus": .null]]
            }
            var assignments: [JSON] = [["month": "2026-12", "categoryId": "bills", "amount": 10000]]
            if let january { assignments.append(["month": "2027-01", "categoryId": "bills", "amount": .int(january)]) }
            let budget: JSON = ["schemaVersion": 2, "name": "Bills", "currency": "SAR",
                                "accounts": [["id": "checking", "name": "Checking", "kind": "cash", "openingBalance": 30000, "archived": false]],
                                "categories": [["id": "bills", "name": "Bills", "group": "Bills", "target": 0]],
                                "assignments": .array(assignments), "transactions": [],
                                "schedules": [schedule("dec", "2026-12-31", 7000), schedule("jan", "2027-01-01", 9000)]]
            let reply = try NativeCore.engine("widgetSnapshot", budget: budget, params: ["today": "2026-12-30", "billNudgeDays": 7])
            return try JSONDecoder().decode(WidgetSnapshot.self, from: reply.data())
        }
        func jan(_ s: WidgetSnapshot) -> String {
            guard let bill = s.upcoming.first(where: { $0.scheduleId == "jan" }) else { return "missing" }
            return "\(bill.status) \(bill.short) \(bill.fundingStatus ?? "") \(bill.shortfall.map(String.init) ?? "nil")"
        }
        let unknown = try snapshot(january: nil)
        XCTAssertEqual(jan(unknown), "later 0 unknown nil")
        XCTAssertFalse(unknown.nudges.contains { $0.kind == "billShort" })
        let partial = try snapshot(january: 2000)
        XCTAssertEqual(jan(partial), "short 4000 short 4000")
        XCTAssertEqual(partial.nudges.filter { $0.kind == "billShort" }.map { $0.amount }, [4000])
        let covered = try snapshot(january: 6000)
        XCTAssertEqual(jan(covered), "funded 0 funded 0")
        // How the widget says it: "Next month" while unknown, the shortfall once it's known.
        let on30 = WidgetDates.day("2026-12-30")!
        let c = WidgetContext(file: WidgetFile(language: "en", snapshot: partial), prefs: WidgetPrefs(), date: on30)
        XCTAssertEqual(c.billStatus(try XCTUnwrap(partial.upcoming.first { $0.scheduleId == "jan" })).0, c.money(4000) + " short")
        let u = WidgetContext(file: WidgetFile(language: "en", snapshot: unknown), prefs: WidgetPrefs(), date: on30)
        XCTAssertEqual(u.billStatus(try XCTUnwrap(unknown.upcoming.first { $0.scheduleId == "jan" })).0, "Next month")
    }

    /// A stack of widgets turns to the one that matters.
    func testRelevanceFollowsWhatNeedsAttention() {
        let context = sample()
        XCTAssertEqual(WidgetRelevance.score("NeedsYou", context), 100)
        XCTAssertEqual(WidgetRelevance.score("ComingUp", context), 90)
        XCTAssertEqual(WidgetRelevance.score("Unassigned", context), 30)
        XCTAssertEqual(WidgetRelevance.score("SafeToSpend", context), 25)
        XCTAssertEqual(WidgetRelevance.score("Payday", context), 5)
        XCTAssertEqual(WidgetRelevance.score("Payday", sample("2026-12-30")), 50)
        XCTAssertEqual(WidgetRelevance.score("Unassigned", sample { $0.readyToAssign = -100 }), 90)
        XCTAssertEqual(WidgetRelevance.score("ComingUp", sample { $0.upcoming = [] }), 0)
        XCTAssertEqual(WidgetRelevance.score("NeedsYou", nil), 0)
    }

    func testWeeklyNoteIsDueOnceAWeek() {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC")!
        func at(_ text: String) -> Date { ISO8601DateFormatter().date(from: text)! }
        // Sunday 13 December 2026, 6 pm.
        XCTAssertEqual(WeeklyNote.due(before: at("2026-12-16T09:00:00Z"), calendar: calendar), at("2026-12-13T18:00:00Z"))
        XCTAssertEqual(WeeklyNote.due(before: at("2026-12-13T17:59:00Z"), calendar: calendar), at("2026-12-06T18:00:00Z"))
        let monday = at("2026-12-14T08:00:00Z")
        XCTAssertFalse(WeeklyNote.isDue(now: monday, note: nil, asked: 0, on: false, calendar: calendar))
        XCTAssertTrue(WeeklyNote.isDue(now: monday, note: nil, asked: 0, on: true, calendar: calendar))
        let written = WidgetAssistant.Note(text: "x", threadId: "t", writtenAt: at("2026-12-13T19:00:00Z").timeIntervalSince1970)
        XCTAssertFalse(WeeklyNote.isDue(now: monday, note: written, asked: 0, on: true, calendar: calendar))
        // A failed try waits six hours before the next.
        let tried = at("2026-12-14T07:00:00Z").timeIntervalSince1970
        XCTAssertFalse(WeeklyNote.isDue(now: monday, note: nil, asked: tried, on: true, calendar: calendar))
        XCTAssertTrue(WeeklyNote.isDue(now: at("2026-12-14T14:00:00Z"), note: nil, asked: tried, on: true, calendar: calendar))
    }

    func testWeeklyNoteTextIsPlain() {
        XCTAssertEqual(WeeklyNote.clean("**You spent $318** this week.\n\nCoffee went _over_."), "You spent $318 this week. Coffee went over.")
        let long = String(repeating: "A sentence that runs on. ", count: 20)
        XCTAssertLessThanOrEqual(WeeklyNote.clean(long).count, 221)
        XCTAssertTrue(WeeklyNote.clean(long).hasSuffix("."))
    }
}

/// The usual (the plan's 8.4): its button saves through the store as the editor does, and Undo
/// takes that one transaction away again.
@MainActor
final class UsualPurchasesTests: XCTestCase {
    private func settled(_ store: BudgetStore) async { await withCheckedContinuation { done in store.afterPending { done.resume() } } }

    func testAUsualIsSavedAndUndone() async throws {
        let repository = try await TestLibrary.repository()
        let store = BudgetStore(repository: repository)
        store.createBudget(name: "Usuals", currency: "USD", sample: true)
        await settled(store)
        let groceries = try XCTUnwrap(store.budget?.rows("categories").first { $0.text("name") == "Groceries" }).text("id")
        let defaults = WidgetGroup.defaults
        let kept = defaults.data(forKey: WidgetPrefs.Key.added)
        defer { defaults.set(kept, forKey: WidgetPrefs.Key.added) }
        let before = store.budget?.rows("transactions").count ?? 0
        await UsualPurchases.add(payee: "Bakery", amount: 620, account: "sample-checking", category: groceries,
                                 budgetKey: "different-budget", store: store)
        XCTAssertEqual(store.budget?.rows("transactions").count, before)

        await UsualPurchases.add(payee: "Bakery", amount: 620, account: "sample-checking", category: groceries, store: store)
        let added = try XCTUnwrap(WidgetPrefs.load().added)
        XCTAssertNil(added.failed)
        XCTAssertEqual([added.payee, added.accountId, added.categoryId], ["Bakery", "sample-checking", groceries])
        let saved = try XCTUnwrap(store.budget?.row("transactions", id: added.id))
        XCTAssertEqual([saved.text("payee"), saved.text("date"), saved.text("accountId"), saved.text("status")],
                       ["Bakery", Dates.today, "sample-checking", "uncleared"])
        XCTAssertEqual(saved.long("amount"), -620)
        XCTAssertEqual(saved.rows("splits").map { $0.text("categoryId") }, [groceries])
        XCTAssertEqual(saved.rows("splits").map { $0.long("amount") }, [-620])
        XCTAssertEqual(store.budget?.rows("transactions").count, before + 1)

        // Tapped again before the widget could say so: still the one purchase.
        await UsualPurchases.add(payee: "Bakery", amount: 620, account: "sample-checking", category: groceries, store: store)
        XCTAssertEqual(WidgetPrefs.load().added?.id, added.id)
        XCTAssertEqual(store.budget?.rows("transactions").count, before + 1)
        // A little later it's a second one, and Undo takes back that one alone.
        var earlier = added
        earlier.at -= UsualPurchases.again + 1
        defaults.set(try JSONEncoder().encode(earlier), forKey: WidgetPrefs.Key.added)
        await UsualPurchases.add(payee: "Bakery", amount: 620, account: "sample-checking", category: groceries, store: store)
        let second = try XCTUnwrap(WidgetPrefs.load().added)
        XCTAssertNotEqual(second.id, added.id)
        XCTAssertEqual(store.budget?.rows("transactions").count, before + 2)
        await UsualPurchases.undo(id: second.id, budgetKey: "different-budget", store: store)
        XCTAssertEqual(store.budget?.rows("transactions").count, before + 2)
        await UsualPurchases.undo(id: second.id, store: store)
        XCTAssertEqual(store.budget?.rows("transactions").count, before + 1)

        // Undo removes that one, and the widget stops saying it was added.
        await UsualPurchases.undo(id: added.id, store: store)
        XCTAssertNil(store.budget?.row("transactions", id: added.id))
        XCTAssertEqual(store.budget?.rows("transactions").count, before)
        XCTAssertNil(WidgetPrefs.load().added)

        // A category or account that's gone: nothing is added, and the widget offers the editor.
        await UsualPurchases.add(payee: "Bakery", amount: 620, account: "sample-checking", category: "gone", store: store)
        XCTAssertEqual(WidgetPrefs.load().added?.failed, true)
        await UsualPurchases.add(payee: "Bakery", amount: 620, account: "gone", category: groceries, store: store)
        XCTAssertEqual(WidgetPrefs.load().added?.failed, true)
        XCTAssertEqual(store.budget?.rows("transactions").count, before)
    }
}

extension UsualPurchasesTests {
    /// A22: The usual saves the subcategory it showed only while the payee's own rule still gives
    /// exactly it under that category; shown without one, changed since, or another category's,
    /// the purchase is saved under the category alone, never under another child.
    func testAUsualSavesItsSubcategoryOnlyWhileTheRuleStillGivesIt() async throws {
        let repository = try await TestLibrary.repository()
        let store = BudgetStore(repository: repository)
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "subcategories", withExtension: "json"))
        var budget = try JSON.parse(Data(contentsOf: url))["budget"]
        budget["name"] = "Usual subcategories"
        budget["payeeRules"] = [["id": "r", "match": "blue bottle", "payee": "Blue Bottle", "categoryId": "food", "subcategoryId": "sc-coffee"]]
        store.importAsNewBudget(budget.data())
        await withCheckedContinuation { done in store.afterPending { done.resume() } }
        XCTAssertEqual(store.budget?.text("name"), "Usual subcategories")
        let defaults = WidgetGroup.defaults
        let kept = defaults.data(forKey: WidgetPrefs.Key.added)
        defer { defaults.set(kept, forKey: WidgetPrefs.Key.added) }
        // Each tap a different amount, so none is taken for the one before it tapped twice.
        func tap(_ amount: Int64, _ subcategory: String?) async throws -> [String] {
            await UsualPurchases.add(payee: "Blue Bottle", amount: amount, account: "card", category: "food", subcategory: subcategory, store: store)
            let added = try XCTUnwrap(WidgetPrefs.load().added)
            XCTAssertNil(added.failed)
            let saved = try XCTUnwrap(store.budget?.row("transactions", id: added.id))
            return saved.rows("splits").map { "\($0.text("categoryId")) \($0.text("subcategoryId"))" }
        }
        let coffee = try await tap(450, "sc-coffee")
        XCTAssertEqual(coffee, ["food sc-coffee"])
        let none = try await tap(451, nil)
        XCTAssertEqual(none, ["food "])
        let lunch = try await tap(452, "sc-lunch")
        XCTAssertEqual(lunch, ["food "])
        // The rule now gives Groceries; the widget still showed Coffee.
        try await store.editing { $0["payeeRules"] = [["id": "r", "match": "blue bottle", "payee": "Blue Bottle", "categoryId": "food", "subcategoryId": "sc-groceries"]] }
        let stale = try await tap(453, "sc-coffee")
        XCTAssertEqual(stale, ["food "])
        let groceries = try await tap(454, "sc-groceries")
        XCTAssertEqual(groceries, ["food sc-groceries"])
    }
}

/// Every widget drawn at its real size, as one sheet per look, for people to look at:
/// `TEST_RUNNER_WIDGET_RENDERS=<folder>` saves them there as PNGs.
@MainActor
final class WidgetRenderTests: XCTestCase {
    private enum Size {
        static let small = CGSize(width: 170, height: 170)
        static let medium = CGSize(width: 364, height: 170)
        static let large = CGSize(width: 364, height: 382)
        static let circular = CGSize(width: 72, height: 72)
        static let rectangular = CGSize(width: 172, height: 76)
        static let inline = CGSize(width: 257, height: 26)
    }

    private func card(_ view: some View, _ family: WidgetFamily, _ size: CGSize, background: Color = .wgSurface, mode: WidgetRenderingMode) -> some View {
        let accessory = [.accessoryCircular, .accessoryRectangular, .accessoryInline].contains(family)
        return view
            .environment(\.shownFamily, family)
            .environment(\.widgetRenderingMode, accessory ? .vibrant : mode)
            .padding(accessory ? 0 : 16)
            .frame(width: size.width, height: size.height)
            .background {
                if accessory {
                    RoundedRectangle(cornerRadius: family == .accessoryCircular ? 36 : 12, style: .continuous).fill(Color.white.opacity(0.14))
                } else if mode == .fullColor {
                    RoundedRectangle(cornerRadius: 22, style: .continuous).fill(background)
                } else {
                    RoundedRectangle(cornerRadius: 22, style: .continuous).fill(Color.white.opacity(0.12))
                }
            }
            .foregroundStyle(accessory ? Color.white : Color.primary)
            .clipShape(RoundedRectangle(cornerRadius: accessory ? 0 : 22, style: .continuous))
    }

    private func sheet(_ c: WidgetContext, mode: WidgetRenderingMode, large: Bool) -> some View {
        // Nothing to show with the nudges switched on, so the all-clear says what they looked at.
        var allClear = c
        allClear.file.snapshot?.nudges = []
        allClear.prefs = WidgetPrefs()
        var disconnected = c
        disconnected.file.assistant.connected = false
        let ready = c.snapshot?.readyToAssign ?? 0
        return VStack(alignment: .leading, spacing: 16) {
            if large {
                HStack(alignment: .top, spacing: 16) {
                    card(EnvelopesView(context: c), .systemLarge, Size.large, mode: mode)
                    card(ComingUpView(context: c), .systemLarge, Size.large, mode: mode)
                    card(MonthView(context: c), .systemLarge, Size.large, mode: mode)
                }
                HStack(alignment: .top, spacing: 16) {
                    card(LeftToSpendView(context: c, categoryId: "dining"), .accessoryCircular, Size.circular, mode: mode)
                    card(LeftToSpendView(context: c, categoryId: "coffee"), .accessoryCircular, Size.circular, mode: mode)
                    card(LeftToSpendView(context: c, categoryId: "dining"), .accessoryRectangular, Size.rectangular, mode: mode)
                    card(UnassignedView(context: c), .accessoryInline, Size.inline, mode: mode)
                    card(EnvelopesView(context: c, show: .pinned, pinned: ["gifts", "fuel", "groceries"]), .systemMedium, Size.medium, mode: mode)
                }
            } else {
                HStack(alignment: .top, spacing: 16) {
                    card(LeftToSpendView(context: c, categoryId: "dining"), .systemSmall, Size.small, mode: mode)
                    card(LeftToSpendView(context: c, categoryId: "coffee"), .systemSmall, Size.small, mode: mode)
                    card(UnassignedView(context: c), .systemSmall, Size.small, background: ready > 0 ? .wgPositive : .wgSurface, mode: mode)
                    card(NeedsYouView(context: c), .systemSmall, Size.small, mode: mode)
                    card(NeedsYouView(context: allClear), .systemSmall, Size.small, mode: mode)
                }
                HStack(alignment: .top, spacing: 16) {
                    card(QuickAddView(context: c), .systemSmall, Size.small, mode: mode)
                    card(AssistantSmallView(context: c), .systemSmall, Size.small, mode: mode)
                    card(AssistantSmallView(context: disconnected), .systemSmall, Size.small, mode: mode)
                    card(LeftToSpendView(context: nil), .systemSmall, Size.small, mode: mode)
                    card(QuickAddView(context: WidgetContext(file: c.file, prefs: c.prefs, date: WidgetDates.day("2027-01-02")!)), .systemSmall, Size.small, mode: mode)
                }
                HStack(alignment: .top, spacing: 16) {
                    card(EnvelopesView(context: c), .systemMedium, Size.medium, mode: mode)
                    card(ComingUpView(context: c), .systemMedium, Size.medium, mode: mode)
                }
                HStack(alignment: .top, spacing: 16) {
                    card(QuickAddView(context: c), .systemMedium, Size.medium, mode: mode)
                    card(AskView(context: c), .systemMedium, Size.medium, mode: mode)
                }
                HStack(alignment: .top, spacing: 16) {
                    card(SpendingView(context: c), .systemSmall, Size.small, mode: mode)
                    card(SpendingView(context: c), .systemMedium, Size.medium, mode: mode)
                    card(SpendingView(context: WidgetContext(file: c.file, prefs: c.prefs, date: WidgetDates.day("2026-12-18")!)), .systemSmall, Size.small, mode: mode)
                }
                HStack(alignment: .top, spacing: 16) {
                    card(WeeklyNoteView(context: c), .systemMedium, Size.medium, mode: mode)
                    card(AskView(context: disconnected), .systemMedium, Size.medium, mode: mode)
                }
            }
        }
        .padding(24)
        .background(mode == .fullColor ? AnyShapeStyle(LinearGradient(colors: [Color(white: 0.55), Color(red: 0.62, green: 0.55, blue: 0.48)], startPoint: .topLeading, endPoint: .bottomTrailing))
                                       : AnyShapeStyle(LinearGradient(colors: [Color(red: 0.1, green: 0.16, blue: 0.3), Color(red: 0.2, green: 0.12, blue: 0.3)], startPoint: .top, endPoint: .bottom)))
    }

    /// The widgets of the plan's section 8.
    private func more(_ c: WidgetContext, mode: WidgetRenderingMode, large: Bool) -> some View {
        var added = c
        added.prefs.added = UsualAdded(id: "t1", payee: c.snapshot?.usuals?.first?.payee ?? "", amount: 475, at: c.date.timeIntervalSince1970 - 20)
        var failed = c
        failed.prefs.added = UsualAdded(id: "", payee: c.snapshot?.usuals?.last?.payee ?? "", amount: 620, at: c.date.timeIntervalSince1970 - 20,
                                        accountId: "checking", categoryId: "groceries", failed: true)
        var typed = c
        typed.prefs.keypad = "1250"
        var earlier = c
        earlier.file.snapshot?.accounts = nil
        var noPay = c
        noPay.file.snapshot?.income = nil
        return VStack(alignment: .leading, spacing: 16) {
            if large {
                HStack(alignment: .top, spacing: 16) {
                    card(KeypadWidgetView(context: typed), .systemLarge, Size.large, mode: mode)
                    card(BillCalendarWidgetView(context: c), .systemLarge, Size.large, mode: mode)
                    card(RecentWidgetView(context: c), .systemLarge, Size.large, mode: mode)
                }
                HStack(alignment: .top, spacing: 16) {
                    card(KeypadWidgetView(context: c), .systemLarge, Size.large, mode: mode)
                    VStack(alignment: .leading, spacing: 16) {
                        HStack(alignment: .top, spacing: 16) {
                            card(GoalWidgetView(context: c), .accessoryCircular, Size.circular, mode: mode)
                            card(SafeToSpendWidgetView(context: c), .accessoryCircular, Size.circular, mode: mode)
                            card(PaceWidgetView(context: c), .accessoryCircular, Size.circular, mode: mode)
                            card(ComingUpView(context: c), .accessoryRectangular, Size.rectangular, mode: mode)
                        }
                        card(SafeToSpendWidgetView(context: c), .accessoryInline, Size.inline, mode: mode)
                        card(PaydayWidgetView(context: c), .accessoryInline, Size.inline, mode: mode)
                        HStack(alignment: .top, spacing: 16) {
                            card(RunwayWidgetView(context: earlier), .systemSmall, Size.small, mode: mode)
                            card(PaydayWidgetView(context: noPay), .systemSmall, Size.small, mode: mode)
                        }
                    }
                }
            } else {
                HStack(alignment: .top, spacing: 16) {
                    card(SafeToSpendWidgetView(context: c), .systemSmall, Size.small, mode: mode)
                    card(SafeToSpendWidgetView(context: c, show: .pinned, pinned: ["coffee"]), .systemSmall, Size.small, mode: mode)
                    card(GoalWidgetView(context: c), .systemSmall, Size.small, mode: mode)
                    card(GoalWidgetView(context: c, categoryId: "gifts"), .systemSmall, Size.small, mode: mode)
                    card(ComingUpView(context: c), .systemSmall, Size.small, mode: mode)
                }
                HStack(alignment: .top, spacing: 16) {
                    card(AccountsWidgetView(context: c), .systemSmall, Size.small, mode: mode)
                    card(PaydayWidgetView(context: c), .systemSmall, Size.small, mode: mode)
                    card(NoSpendWidgetView(context: c), .systemSmall, Size.small, mode: mode)
                    card(PaceWidgetView(context: c), .systemSmall, Size.small, mode: mode)
                    card(RunwayWidgetView(context: c), .systemSmall, Size.small, mode: mode)
                }
                HStack(alignment: .top, spacing: 16) {
                    card(AccountsWidgetView(context: c), .systemMedium, Size.medium, mode: mode)
                    card(RecentWidgetView(context: c), .systemMedium, Size.medium, mode: mode)
                }
                HStack(alignment: .top, spacing: 16) {
                    card(NoSpendWidgetView(context: c), .systemMedium, Size.medium, mode: mode)
                    card(UsualsWidgetView(context: c), .systemMedium, Size.medium, mode: mode)
                }
                HStack(alignment: .top, spacing: 16) {
                    card(UsualsWidgetView(context: added), .systemMedium, Size.medium, mode: mode)
                    card(UsualsWidgetView(context: failed), .systemMedium, Size.medium, mode: mode)
                }
            }
        }
        .padding(24)
        .background(mode == .fullColor ? AnyShapeStyle(LinearGradient(colors: [Color(white: 0.55), Color(red: 0.62, green: 0.55, blue: 0.48)], startPoint: .topLeading, endPoint: .bottomTrailing))
                                       : AnyShapeStyle(LinearGradient(colors: [Color(red: 0.1, green: 0.16, blue: 0.3), Color(red: 0.2, green: 0.12, blue: 0.3)], startPoint: .top, endPoint: .bottom)))
    }

    private func render(_ name: String, _ view: some View, dark: Bool) throws {
        let renderer = ImageRenderer(content: view.environment(\.colorScheme, dark ? .dark : .light))
        renderer.scale = 2
        let image = try XCTUnwrap(renderer.uiImage, name)
        XCTAssertGreaterThan(image.size.width, 300)
        guard let folder = ProcessInfo.processInfo.environment["WIDGET_RENDERS"], !folder.isEmpty else { return }
        try FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
        try XCTUnwrap(image.pngData()).write(to: URL(fileURLWithPath: folder).appendingPathComponent("\(name).png"))
    }

    func testRenderEveryWidget() throws {
        var prefs = WidgetPrefs()
        prefs.askAboutNudge = true
        prefs.weeklyNote = true
        prefs.waiting = true
        let english = WidgetContext(file: WidgetSample.file(), prefs: prefs, date: WidgetSample.date)
        let arabic = WidgetContext(file: WidgetSample.file(language: "ar"), prefs: prefs, date: WidgetSample.date)
        var hidden = english
        hidden.prefs.noAmounts = true
        for (name, context, dark, mode) in [("light", english, false, WidgetRenderingMode.fullColor), ("dark", english, true, .fullColor),
                                            ("arabic", arabic, false, .fullColor), ("accented", english, true, .accented),
                                            ("no-amounts", hidden, false, .fullColor)] {
            try render("\(name)-small-medium", sheet(context, mode: mode, large: false), dark: dark)
            try render("\(name)-large", sheet(context, mode: mode, large: true), dark: dark)
            try render("\(name)-more", more(context, mode: mode, large: false), dark: dark)
            try render("\(name)-more-large", more(context, mode: mode, large: true), dark: dark)
        }
    }

    /// The large Envelopes widget keeps to its space on every phone, with a nudge above its rows
    /// and without one: it draws as many rows as there's room for. Its space is the widget's
    /// size less the 16 pt margins, and a view that needs more than it's offered comes back
    /// taller than the offer.
    func testLargeEnvelopesKeepToTheirSpaceOnEveryPhone() throws {
        var file = WidgetSample.file()
        // Twelve categories: more than the widget ever shows.
        let more = try XCTUnwrap(file.snapshot).categories.map { category in
            var copy = category
            copy.id += "-2"
            return copy
        }
        file.snapshot?.categories += more
        var prefs = WidgetPrefs()
        prefs.askAboutNudge = true
        let nudged = WidgetContext(file: file, prefs: prefs, date: WidgetSample.date)
        var quiet = nudged
        quiet.prefs = WidgetPrefs(overspent: false, bills: false, needsCategory: false, runningOut: false, newMonth: false)
        XCTAssertFalse(nudged.nudges.isEmpty)
        XCTAssertTrue(quiet.nudges.isEmpty)
        // The widest phones' size, 393 and 390 pt phones', 375 pt phones' and the smallest's.
        for size in [Size.large, CGSize(width: 338, height: 354), CGSize(width: 329, height: 345), CGSize(width: 321, height: 324)] {
            let inside = CGSize(width: size.width - 32, height: size.height - 32)
            for (name, context) in [("with a nudge", nudged), ("without one", quiet)] {
                let renderer = ImageRenderer(content: EnvelopesView(context: context)
                    .environment(\.shownFamily, .systemLarge)
                    .environment(\.widgetRenderingMode, .fullColor))
                renderer.proposedSize = ProposedViewSize(inside)
                let image = try XCTUnwrap(renderer.uiImage, name)
                XCTAssertLessThanOrEqual(image.size.height, inside.height + 1, "\(Int(size.width))×\(Int(size.height)) \(name)")
            }
        }
    }
}

/// A shopping run is about what's left to spend now, whichever month the Budget page is on.
@MainActor
final class ShoppingRunTests: XCTestCase {
    private func settled(_ store: BudgetStore) async { await withCheckedContinuation { done in store.afterPending { done.resume() } } }

    func testARunShowsThisMonthWhateverMonthIsOnScreen() async throws {
        let store = BudgetStore(repository: try await TestLibrary.repository())
        store.createBudget(name: "Shopping runs", currency: "USD", sample: true)
        await settled(store)
        XCTAssertEqual(store.month, Dates.currentMonth)
        let groceries = try XCTUnwrap(store.budget?.rows("categories").first { $0.text("name") == "Groceries" }).text("id")
        let now = try XCTUnwrap(ShoppingRuns.state(groceries, store))
        let reply = try await store.query("widgetSnapshot", ["today": .string(Dates.today)])
        let snapshot = try JSONDecoder().decode(WidgetSnapshot.self, from: reply.data())

        store.selectMonth(Dates.addMonths(Dates.currentMonth, 1))
        await settled(store)
        XCTAssertNotEqual(store.month, Dates.currentMonth)
        // The engine's figures for today say what the store did while it showed this month.
        XCTAssertEqual(ShoppingRuns.state(groceries, store, snapshot), now)
        // Without them, or with an earlier month's, a run gets nothing: not the month on screen.
        XCTAssertNil(ShoppingRuns.state(groceries, store))
        var earlier = snapshot
        earlier.month = Dates.addMonths(Dates.currentMonth, -1)
        XCTAssertNil(ShoppingRuns.state(groceries, store, earlier))
        XCTAssertNil(store.error)
        // A store's run follows the widgets' switches too, whichever month gave its figures.
        let plain = WidgetPrefs(hideWhileLocked: false, noAmounts: true)
        XCTAssertNil(ShoppingRuns.state(groceries, store, snapshot, prefs: plain)?.left)
        XCTAssertEqual(ShoppingRuns.state(groceries, store, snapshot, prefs: plain)?.over, now.over)
    }

    // MARK: Settings › Widgets' privacy switches

    /// 86.17 left of 7,341.29 assigned, or 86.17 over.
    private func run(over: Bool = false, hideLocked: Bool, noAmounts: Bool) -> ShoppingRunAttributes.ContentState {
        let prefs = WidgetPrefs(hideWhileLocked: hideLocked, noAmounts: noAmounts)
        return over ? ShoppingRuns.content(available: -8617, assigned: 734129, activity: -742746, currency: "USD", prefs: prefs)
                    : ShoppingRuns.content(available: 8617, assigned: 734129, activity: -725512, currency: "USD", prefs: prefs)
    }

    private let combinations = [(hideLocked: false, noAmounts: false), (true, false), (false, true), (true, true)]

    /// Each figure, however the budget writes it.
    private var figures: [String] { [exactMoney(8617, "USD"), exactMoney(-8617, "USD"), exactMoney(734129, "USD"), "86.17", "86,17", "7,341.29", "7341.29", "7.341,29"] }

    private func encoded(_ state: ShoppingRunAttributes.ContentState) throws -> String {
        try XCTUnwrap(String(data: JSONEncoder().encode(state), encoding: .utf8))
    }

    func testTheStateFollowsBothSwitches() throws {
        for (hideLocked, noAmounts) in combinations {
            let name = "hide while locked \(hideLocked), no amounts \(noAmounts)"
            for over in [false, true] {
                let state = run(over: over, hideLocked: hideLocked, noAmounts: noAmounts)
                let json = try encoded(state)
                if noAmounts {
                    // Not a figure leaves the app: the system never holds one.
                    XCTAssertNil(state.left, name)
                    XCTAssertNil(state.assigned, name)
                    for figure in figures { XCTAssertFalse(json.contains(figure), "\(name): \(figure) in \(json)") }
                } else {
                    XCTAssertEqual(state.left, exactMoney(over ? -8617 : 8617, "USD"), name)
                    XCTAssertEqual(state.assigned, exactMoney(734129, "USD"), name)
                    XCTAssertTrue(json.contains("86"), name)
                }
                XCTAssertEqual(state.hideLocked, hideLocked, name)
                // The bar and the over-budget state stay, whatever the switches.
                XCTAssertEqual(state.over, over, name)
                XCTAssertEqual(state.spent, over ? 1 : 725512.0 / 734129.0, accuracy: 0.000001, name)
                XCTAssertEqual(state.standing, over ? .over : .left, name)
            }
        }
        // Fully spent, and nothing at all, say so without figures.
        let plain = WidgetPrefs(noAmounts: true)
        XCTAssertEqual(ShoppingRuns.content(available: 0, assigned: 734129, activity: -734129, currency: "USD", prefs: plain).standing, .spent)
        XCTAssertEqual(ShoppingRuns.content(available: 0, assigned: 0, activity: 0, currency: "USD", prefs: plain).standing, .empty)
        // The app's own Hide amounts doesn't change a run: its figures are exact.
        XCTAssertFalse(run(hideLocked: true, noAmounts: false).left!.contains("•"))
    }

    func testEachPresentationShowsWhatTheSwitchesAllow() {
        let left = exactMoney(8617, "USD"), assigned = exactMoney(734129, "USD")
        for (hideLocked, noAmounts) in combinations {
            let name = "hide while locked \(hideLocked), no amounts \(noAmounts)"
            let state = run(hideLocked: hideLocked, noAmounts: noAmounts)
            // Figures shown are hidden while locked exactly when that switch is on.
            XCTAssertEqual(state.sensitive, hideLocked && !noAmounts, name)
            if noAmounts {
                XCTAssertEqual(state.headline, .standing(.left), name)
                XCTAssertEqual(state.caption(stale: false), .none, name)
                XCTAssertEqual(state.compact, .ring(725512.0 / 734129.0), name)
            } else {
                XCTAssertEqual(state.headline, .amount(left), name)
                XCTAssertEqual(state.caption(stale: false), .leftOf(assigned), name)
                XCTAssertEqual(state.compact, .amount(left), name)
            }
            XCTAssertEqual(state.caption(stale: true), .ended, name)
            let over = run(over: true, hideLocked: hideLocked, noAmounts: noAmounts)
            XCTAssertEqual(over.headline, noAmounts ? .standing(.over) : .amount(exactMoney(-8617, "USD")), name)
            XCTAssertEqual(over.compact, noAmounts ? .ring(1) : .amount(exactMoney(-8617, "USD")), name)
        }
        // In place of the figures, the widgets' own words for how a category stands.
        let words = ShoppingRunWords(language: "en")
        XCTAssertEqual(words.standing(.over), "Overspent")
        XCTAssertEqual(words.standing(.left), "On track")
        XCTAssertEqual(words.standing(.spent), "Fully spent")
        XCTAssertEqual(words.standing(.empty), "Nothing assigned")
    }

    /// The system hides privacy-sensitive views on the Lock Screen and in StandBy by redacting them
    /// for privacy: drawn that way, each view of a run's figures changes only when it has figures
    /// and "Hide amounts while locked" is on. Everything else (words, the ring) stays as it was.
    func testRedactionForPrivacyHidesTheFiguresOnly() throws {
        @MainActor
        func pixels(_ view: some View, redacted: Bool) throws -> Data {
            // Compare rendered pixels directly. This keeps the privacy assertion
            // independent of the simulator's deferred image provider and PNG encoder.
            let renderer = ImageRenderer(content: view
                .redacted(reason: redacted ? .privacy : [])
                .frame(width: 320, alignment: .leading).padding(12)
                .background(Color.black).environment(\.colorScheme, .dark))
            let scale: CGFloat = 2
            var result: Data?
            renderer.render(rasterizationScale: scale) { size, draw in
                let width = Int(ceil(size.width * scale)), height = Int(ceil(size.height * scale))
                guard width > 0, height > 0,
                      let space = CGColorSpace(name: CGColorSpace.sRGB),
                      let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8,
                                              bytesPerRow: width * 4, space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
                else { return }
                context.clear(CGRect(x: 0, y: 0, width: width, height: height))
                context.scaleBy(x: scale, y: scale)
                draw(context)
                context.flush()
                if let buffer = context.data {
                    result = Data(bytes: buffer, count: context.bytesPerRow * height)
                }
            }
            return try XCTUnwrap(result)
        }
        let words = ShoppingRunWords(language: "en")
        for (hideLocked, noAmounts) in combinations {
            for over in [false, true] {
                let state = run(over: over, hideLocked: hideLocked, noAmounts: noAmounts)
                let name = "hide while locked \(hideLocked), no amounts \(noAmounts), over \(over)"
                let views: [(String, AnyView)] = [
                    ("Lock Screen", AnyView(ShoppingRunFigures(state: state, stale: false, words: words))),
                    ("expanded", AnyView(ShoppingRunIslandAmount(state: state, words: words))),
                    ("expanded caption", AnyView(ShoppingRunIslandCaption(state: state, words: words))),
                    ("compact", AnyView(ShoppingRunCompact(state: state))),
                ]
                for (place, view) in views {
                    let hidden = try pixels(view, redacted: true) != pixels(view, redacted: false)
                    XCTAssertEqual(hidden, hideLocked && !noAmounts, "\(name), \(place)")
                }
                // Once a run has ended, its words aren't hidden, only its figures.
                let ended = AnyView(ShoppingRunFigures(state: state, stale: true, words: words))
                XCTAssertEqual(try pixels(ended, redacted: true) != pixels(ended, redacted: false), hideLocked && !noAmounts, name)
            }
        }
    }

    /// Turned while another month is on screen, before the engine's figures come, a switch still
    /// takes effect on the run at once: it needs no figures to take them away.
    func testASwitchTakesEffectWithoutNewFigures() throws {
        let shown = run(hideLocked: false, noAmounts: false)
        let plain = ShoppingRuns.following(WidgetPrefs(hideWhileLocked: false, noAmounts: true), shown)
        XCTAssertNil(plain.left)
        XCTAssertNil(plain.assigned)
        let json = try encoded(plain)
        for figure in figures { XCTAssertFalse(json.contains(figure), "\(figure) in \(json)") }
        XCTAssertEqual(plain.spent, shown.spent)
        XCTAssertEqual(plain.over, shown.over)
        let locked = ShoppingRuns.following(WidgetPrefs(hideWhileLocked: true, noAmounts: false), shown)
        XCTAssertEqual(locked.left, shown.left)
        XCTAssertTrue(locked.sensitive)
        XCTAssertFalse(ShoppingRuns.following(WidgetPrefs(hideWhileLocked: false), locked).sensitive)
        // Figures taken away come back with the next figures, not from nowhere.
        XCTAssertNil(ShoppingRuns.following(WidgetPrefs(noAmounts: false), plain).left)
        XCTAssertEqual(ShoppingRuns.following(WidgetPrefs(), shown), run(hideLocked: true, noAmounts: false))
    }

    /// A run an earlier app started carries no switches: its figures stay hidden while locked.
    func testAnEarlierRunDecodesHiddenWhileLocked() throws {
        let earlier = Data(#"{"left":"$86.17","assigned":"$7,341.29","spent":0.25,"over":false}"#.utf8)
        let state = try JSONDecoder().decode(ShoppingRunAttributes.ContentState.self, from: earlier)
        XCTAssertEqual(state.left, "$86.17")
        XCTAssertTrue(state.hideLocked)
        XCTAssertTrue(state.sensitive)
        XCTAssertEqual(state.standing, .left)
        let over = try JSONDecoder().decode(ShoppingRunAttributes.ContentState.self, from: Data(#"{"left":"-$86.17","assigned":"$0.00","spent":1,"over":true}"#.utf8))
        XCTAssertEqual(over.standing, .over)
        // And today's round-trips whole.
        let now = run(over: true, hideLocked: false, noAmounts: true)
        XCTAssertEqual(try JSONDecoder().decode(ShoppingRunAttributes.ContentState.self, from: JSONEncoder().encode(now)), now)
    }
}
