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
    }

    /// Amounts read exactly as the app's own (Money.plain) in every number format.
    @MainActor
    func testMoneyMatchesTheApp() {
        let formats: [(JSON, String)] = [
            (["currency": "USD"], "USD"),
            (["currency": "EUR", "numberFormat": ["decimal": ",", "group": ".", "symbol": "after"]], "EUR"),
            (["currency": "SAR", "numberFormat": ["decimal": ".", "group": " ", "symbol": "none"]], "SAR"),
            (["currency": "SAR"], "SAR"),
        ]
        for (budget, currency) in formats {
            Money.configure(budget: budget)
            let style = WidgetSync.format(budget)
            for cents: Int64 in [0, 5, -5, 1240, -1240, 123_456_789, -100] {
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
        var allClear = c
        allClear.prefs = WidgetPrefs(overspent: false, bills: false, needsCategory: false, runningOut: false, newMonth: false)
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
    }
}
