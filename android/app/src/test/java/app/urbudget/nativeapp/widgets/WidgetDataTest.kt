package app.urbudget.nativeapp.widgets

import app.urbudget.nativeapp.EnglishWords
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZonedDateTime

/** The widget file read back, what each widget picks from it, its links, and the weekly note's timing. */
class WidgetDataTest {
    private val today = LocalDate.parse("2026-12-17")

    private fun category(id: String, status: String, available: Long, assigned: Long = 10000, spent: Long = 0, week: Long = 0, needed: Long = 0,
                         group: String = "Everyday", hidden: Boolean = false, payment: Boolean = false) =
        JSONObject().put("id", id).put("name", id.replaceFirstChar { it.uppercase() }).put("group", group).put("hidden", hidden).put("payment", payment)
            .put("assigned", assigned).put("activity", -spent).put("available", available).put("status", status).put("needed", needed)
            .put("spent", spent).put("spentWeek", week).put("purchases", 3)

    private fun file(settings: WidgetSettings = WidgetSettings(), assistant: JSONObject = JSONObject().put("connected", false),
                     bank: JSONObject? = null, month: String = "2026-12"): JSONObject {
        val snapshot = JSONObject().put("today", "2026-12-17").put("month", month).put("daysInMonth", 31).put("daysLeft", 15).put("name", "Home")
            .put("currency", "USD").put("readyToAssign", 24000).put("needsCategory", 2).put("assigned", 96000).put("activity", -50000).put("available", 46000)
            .put("spending", JSONObject().put("assigned", 96000).put("spent", 50000).put("days", JSONArray(listOf(0, 1000, 2000))))
            .put("categories", JSONArray()
                .put(category("groceries", "positive", 18765, 60000, 41235, 10235))
                .put(category("dining", "positive", 9600, 25000, 15400, 15400))
                .put(category("coffee", "negative", -2240, 6000, 8240, 2840))
                .put(category("phone", "underfunded", 5000, 5000, needed = 1500, group = "Bills"))
                .put(category("rent", "zero", 0, 145000, 145000, 145000))
                .put(category("gifts", "negative", -5000, 0, 5000, 5000, hidden = true))
                .put(category("card", "positive", 30000, 0, payment = true, group = "Credit Card Payments")))
            // The engine's order for these (widgets.rs `attention_order`).
            .put("attention", JSONArray(listOf("coffee", "phone", "dining", "groceries", "rent")))
            .put("upcoming", JSONArray()).put("payees", JSONArray())
            .put("nudges", JSONArray()
                .put(JSONObject().put("kind", "overspent").put("categoryId", "coffee").put("name", "Coffee").put("amount", 2240).put("coverable", true))
                .put(JSONObject().put("kind", "billShort").put("categoryId", "phone").put("payee", "Mobile plan").put("date", "2026-12-20").put("amount", 1500))
                .put(JSONObject().put("kind", "needsCategory").put("count", 2).put("payees", JSONArray().put("Fuel stop").put("Hardware store")))
                .put(JSONObject().put("kind", "runningOut").put("categoryId", "groceries").put("name", "Groceries").put("date", "2026-12-24").put("pace", 2425).put("daily", 1251)))
        return composeFile(snapshot, WidgetFormat(symbol = "$", currency = "USD", placement = "before"), settings, assistant, bank, 1L, "en")
    }

    private fun data(settings: WidgetSettings = WidgetSettings(), assistant: JSONObject = JSONObject().put("connected", false), bank: JSONObject? = null) =
        WidgetData.parse(file(settings, assistant, bank))!!

    @Test fun amountsAreWrittenTheBudgetsWay() {
        val dollars = WidgetFormat(symbol = "$", currency = "USD", placement = "before")
        assertEquals("$1,234.50", dollars.money(123450))
        assertEquals("−$12.40", dollars.money(-1240))
        assertEquals("+$0.05", dollars.money(5, plus = true))
        assertEquals("$96", dollars.whole(9600))
        val dong = WidgetFormat(decimal = ",", group = ".", placement = "after", symbol = "₫", currency = "VND")
        assertEquals("−25.000 ₫", dong.money(-2_500_000))
        assertEquals("+25.000,50 ₫", dong.money(2_500_050, plus = true))
        assertEquals("25.000 ₫", dong.whole(2_500_000))
        val riyals = WidgetFormat(decimal = ",", group = ".", placement = "after", symbol = "SAR", currency = "SAR")
        assertEquals("1.234,50 SAR", riyals.money(123450))
        assertEquals("1.234 SAR", riyals.whole(123450))
        assertEquals("1234.50", WidgetFormat(group = "", placement = "none").money(123450))
        // A budget's own settings, as Money.configure reads them; a code-only currency goes after.
        val saved = JSONObject().put("currency", "EUR").put("numberFormat", JSONObject().put("decimal", ",").put("group", " ").put("symbol", "after"))
        assertEquals("1 234,50 €", WidgetFormat.ofBudget(saved) { "€" }.money(123450))
        assertEquals("12.00 SAR", WidgetFormat.ofBudget(JSONObject().put("currency", "SAR")) { it }.money(1200))
    }

    @Test fun theSnapshotsOwnFormatComesFirst() {
        val cached = WidgetFormat(decimal = ",", group = ".", placement = "after", symbol = "€", currency = "EUR")
        // The engine sends the budget's format: it decides, even before the app has shown the budget.
        val sent = JSONObject().put("currency", "USD").put("numberFormat", JSONObject.NULL).put("dateFormat", "mdy")
        assertEquals(WidgetFormat(symbol = "$", currency = "USD", placement = "before", dateFormat = "mdy"), formatFor(sent, null) { "$" })
        val saved = JSONObject().put("currency", "EUR").put("numberFormat", JSONObject().put("decimal", ",").put("group", " ").put("symbol", "after")).put("dateFormat", "iso")
        assertEquals("1 234,50 €", formatFor(saved, cached) { "€" }.money(123450))
        // An older snapshot without it: the kept format for that currency, else the currency's defaults.
        assertEquals(cached, formatFor(JSONObject().put("currency", "EUR"), cached) { "€" })
        assertEquals("12.00 SAR", formatFor(JSONObject().put("currency", "SAR"), cached) { it }.money(1200))
    }

    @Test fun theFileKeepsTheSnapshotAndAddsThePhonesPart() {
        val written = file(bank = JSONObject().put("waiting", 3))
        assertEquals("2026-12", written.getString("month"))
        assertEquals("before", written.getJSONObject("format").getString("placement"))
        assertEquals("urbudget", written.getJSONObject("prefs").getString("colours"))
        assertEquals(3, written.getJSONObject("bankTexts").getInt("waiting"))
        assertEquals("en", written.getString("language"))
        assertNull(WidgetData.parse(JSONObject().put("empty", true)))
        assertNull(WidgetData.parse("not json"))
    }

    @Test fun daysAndADaysShareAreForTheDayDrawn() {
        val d = data()
        val dining = d.category("dining")!!
        assertEquals(15, d.daysLeft(today))
        assertEquals(640L, d.daily(dining, today))
        // The next day, without the app: one day fewer to share it over.
        assertEquals(685L, d.daily(dining, today.plusDays(1)))
        assertNull(d.daily(d.category("coffee")!!, today))
        // A card's payment isn't spending money: no day's share.
        assertNull(d.daily(d.category("card")!!, today))
        assertFalse(d.stale(today))
        assertTrue(d.stale(LocalDate.parse("2027-01-01")))
    }

    @Test fun leftToSpendKeepsItsChoiceOrPicksTheOneSpentFromMost() {
        val d = data()
        assertEquals("groceries", d.leftToSpend("groceries")!!.id)
        // Automatic: spent from most this week, never a hidden category or a card's payment.
        assertEquals("dining", d.leftToSpend(null)!!.id)
        assertEquals("dining", d.leftToSpend("gifts")!!.id)
        assertEquals("dining", d.leftToSpend("gone")!!.id)
    }

    @Test fun envelopesPutWhatNeedsAttentionFirst() {
        val d = data()
        // Rent was spent this week more than any, but it's spent to nothing: below the ones with money left.
        assertEquals(listOf("coffee", "phone", "dining", "groceries", "rent"), d.envelopes(EnvelopeChoice(), 6).map { it.id })
        assertEquals(listOf("phone", "dining"), d.envelopes(EnvelopeChoice(EnvelopeChoice.PINNED, listOf("phone", "gifts", "dining")), 6).map { it.id })
        assertEquals(listOf("phone"), d.envelopes(EnvelopeChoice(EnvelopeChoice.GROUP, group = "Bills"), 6).map { it.id })
        // A group that's gone falls back to what needs attention.
        assertEquals("coffee", d.envelopes(EnvelopeChoice(EnvelopeChoice.GROUP, group = "Gone"), 6).first().id)
        assertEquals(listOf("Everyday", "Bills"), d.groups)
    }

    @Test fun nudgesFollowTheSettings() {
        assertEquals(listOf("overspent", "billShort", "needsCategory", "runningOut"), data().nudges().map { it.kind })
        assertEquals(listOf("needsCategory"), data(WidgetSettings(overspent = false, bills = false, runningOut = false)).nudges().map { it.kind })
        // Bank texts come after the transactions that need a category.
        val texts = data(bank = JSONObject().put("waiting", 3).put("out", 2).put("in", 1)).nudges()
        assertEquals(listOf("overspent", "billShort", "needsCategory", "bankTexts", "runningOut"), texts.map { it.kind })
        assertEquals(2, texts[3].out)
        assertTrue(data(WidgetSettings(bankTexts = false), bank = JSONObject().put("waiting", 3)).nudges().none { it.kind == "bankTexts" })
    }

    @Test fun theAssistantJoinsOnlyWhenConnectedAndSwitchedOn() {
        val assistant = JSONObject().put("connected", true)
            .put("waiting", JSONObject().put("count", 2).put("threadId", "t1").put("titles", JSONArray().put("Cover Coffee")))
            .put("note", JSONObject().put("text", "You spent less this week.").put("threadId", "t2"))
        assertTrue(data(assistant = assistant).nudges().none { it.kind == "assistantWaiting" || it.kind == "weeklyNote" })
        val on = data(WidgetSettings(waiting = true, weeklyNote = true, askAboutNudges = true), assistant)
        assertEquals(listOf("assistantWaiting", "weeklyNote"), on.nudges().takeLast(2).map { it.kind })
        assertEquals("t1", on.nudges().first { it.kind == "assistantWaiting" }.threadId)
        assertTrue(on.askable(on.nudges().first()))
        assertFalse(on.askable(on.nudges().first { it.kind == "needsCategory" }))
        // Switched on but not connected: nothing of the assistant's.
        val away = data(WidgetSettings(waiting = true, weeklyNote = true, askAboutNudges = true), JSONObject(assistant.toString()).put("connected", false))
        assertFalse(away.askable(away.nudges().first()))
        assertTrue(away.nudges().none { it.kind == "weeklyNote" })
    }

    @Test fun linksGoBothWays() {
        val links = listOf(AppLink.Budget, AppLink.Category("dining"), AppLink.Cover("coffee", 2240), AppLink.Assign("phone", 1500), AppLink.Unassigned,
            AppLink.NewTransaction("Corner Café & Co", "coffee", "checking"), AppLink.NewTransaction(), AppLink.Scheduled, AppLink.Uncategorized,
            AppLink.Reports, AppLink.Assistant(ask = "Where is my money going this month?"), AppLink.Assistant(thread = "t1"), AppLink.Assistant(receipt = true),
            AppLink.BankTexts, AppLink.WidgetSettings, AppLink.ShoppingRun(end = true), AppLink.ShoppingRun(end = false),
            // The later widgets' places: the keypad's amount, a usual purchase filled in, Accounts, one account, one transaction.
            AppLink.NewTransaction(amount = 1250), AppLink.NewTransaction("Corner Café", "coffee", "checking", 475), AppLink.Accounts,
            AppLink.Account("checking"), AppLink.Transaction("t1"))
        links.forEach { assertEquals(it, AppLink.parse(it.uri())) }
        assertEquals("urbudget://open/cover?id=coffee&amount=2240", AppLink.Cover("coffee", 2240).uri())
        assertEquals("urbudget://open/new?amount=1250", AppLink.NewTransaction(amount = 1250).uri())
        assertEquals(AppLink.NewTransaction(), AppLink.parse("urbudget://open/new?amount=0"))
        assertNull(AppLink.parse("urbudget://open/account"))
        assertNull(AppLink.parse("urbudget://open/transaction?id="))
        // Sync codes and other places aren't widget links.
        assertNull(AppLink.parse("urbudget://pair?code=ABC"))
        assertNull(AppLink.parse("urbudget://open/nowhere"))
        assertNull(AppLink.parse("https://urbudget.app/open/budget"))
        assertNull(AppLink.parse("urbudget://open/category"))
        assertEquals(AppLink.Cover("coffee", null), AppLink.parse("urbudget://open/cover?id=coffee&amount=-5"))
    }

    @Test fun bankTextsCountTheReviewsRowsAboutMoney() {
        val draft = JSONObject().put("v", 2).put("analysis", JSONObject().put("items", JSONArray()
            .put(JSONObject().put("disposition", "transaction").put("transaction", JSONObject().put("amount", "-12.50")))
            .put(JSONObject().put("disposition", "ignore"))
            .put(JSONObject().put("disposition", "transaction").put("transaction", JSONObject().put("amount", "40.00")))
            .put(JSONObject().put("disposition", "pending").put("transaction", JSONObject().put("amount", "-3.00")))))
            .put("dismissed", JSONArray().put(3))
        val counts = bankTextCounts(draft.toString())!!
        assertEquals(2, counts.getInt("waiting"))
        assertEquals(1, counts.getInt("out"))
        assertEquals(1, counts.getInt("in"))
        assertNull(bankTextCounts(null))
        assertNull(bankTextCounts("{}"))
    }

    @Test fun bankMessagesIsSetUpBySendersAndAccessNotByReadingAsTheyArrive() {
        // Senders chosen, with SMS access, reading as they arrive off: set up, and what came since waits unread.
        val byHand = bankTextsState(null, canRead = true, senders = true, auto = false, unread = 4)
        assertTrue(byHand.getBoolean("setUp"))
        assertFalse(byHand.getBoolean("reading"))
        assertEquals(4, byHand.getInt("unread"))
        assertEquals(0, byHand.getInt("waiting"))
        assertTrue(bankTextsState(null, canRead = true, senders = true, auto = true, unread = 0).getBoolean("reading"))
        // No senders, or SMS access taken back: not set up, and nothing counted as new.
        assertFalse(bankTextsState(null, canRead = true, senders = false, auto = true, unread = 3).getBoolean("setUp"))
        val revoked = bankTextsState(null, canRead = false, senders = true, auto = true, unread = 3)
        assertFalse(revoked.getBoolean("setUp"))
        assertFalse(revoked.getBoolean("reading"))
        assertEquals(0, revoked.getInt("unread"))
        assertEquals(0, bankTextsState(null, canRead = true, senders = true, auto = false, unread = -2).getInt("unread"))
        assertEquals(listOf("a", "b"), reviewIds(JSONObject().put("v", 2).put("ids", JSONArray().put("a").put("b")).toString()))
        assertEquals(emptyList<String>(), reviewIds(null))
        assertEquals(emptyList<String>(), reviewIds("not json"))
    }

    @Test fun bankTextsOfferWhatsMostPressingFirst() {
        // Read and waiting for review comes before anything else, even with new ones behind it.
        assertEquals(TextsState.REVIEW, WidgetBankTexts(waiting = 2, setUp = true, unread = 5).state)
        assertEquals(TextsState.NEW, WidgetBankTexts(setUp = true, unread = 5).state)
        assertEquals(TextsState.NONE, WidgetBankTexts(setUp = true).state)
        assertEquals(TextsState.SET_UP, WidgetBankTexts(setUp = false, unread = 5).state)
        assertEquals(TextsState.UNKNOWN, WidgetBankTexts(known = false).state)
        // Without SMS access Bank messages shows no review, so a saved one isn't counted either.
        val draft = JSONObject().put("v", 2).put("analysis", JSONObject().put("items", JSONArray()
            .put(JSONObject().put("disposition", "transaction").put("transaction", JSONObject().put("amount", "-12.50"))))).toString()
        assertEquals(1, bankTextsState(draft, canRead = true, senders = true, auto = false, unread = 0).getInt("waiting"))
        assertEquals(TextsState.SET_UP, data(bank = bankTextsState(draft, canRead = false, senders = true, auto = false, unread = 0)).bankTexts.state)
    }

    @Test fun theBankMessagesWidgetOnlyAsksToSetUpWhenItKnowsItIsnt() {
        val byHand = data(bank = bankTextsState(null, canRead = true, senders = true, auto = false, unread = 2)).bankTexts
        assertTrue(byHand.setUp)
        assertFalse(byHand.reading)
        assertEquals(2, byHand.unread)
        assertTrue(byHand.known)
        assertFalse(data(bank = bankTextsState(null, canRead = true, senders = false, auto = false, unread = 0)).bankTexts.setUp)
        // Couldn't be told (no bankTexts in the file): not known, so not "not set up".
        assertFalse(data(bank = null).bankTexts.known)
        // A file written before "setUp": reading as they arrive was what counted.
        assertTrue(data(bank = JSONObject().put("waiting", 0).put("reading", true)).bankTexts.setUp)
        assertFalse(data(bank = JSONObject().put("waiting", 0).put("reading", false)).bankTexts.setUp)
    }

    @Test fun theWeeklyNoteIsDueFromSundayEvening() {
        val zone = ZoneId.of("Asia/Riyadh")
        val thursday = ZonedDateTime.of(2026, 12, 17, 9, 0, 0, 0, zone)
        assertEquals(ZonedDateTime.of(2026, 12, 13, 18, 0, 0, 0, zone), WeeklyNote.due(thursday))
        val sundayMorning = ZonedDateTime.of(2026, 12, 20, 10, 0, 0, 0, zone)
        assertEquals(ZonedDateTime.of(2026, 12, 13, 18, 0, 0, 0, zone), WeeklyNote.due(sundayMorning))
        val sundayEvening = ZonedDateTime.of(2026, 12, 20, 18, 30, 0, 0, zone)
        assertEquals(ZonedDateTime.of(2026, 12, 20, 18, 0, 0, 0, zone), WeeklyNote.due(sundayEvening))
        val due = WeeklyNote.due(sundayEvening).toInstant().toEpochMilli()
        assertTrue(WeeklyNote.wanted(sundayEvening, writtenAt = due - 1, askedAt = 0))
        assertFalse(WeeklyNote.wanted(sundayEvening, writtenAt = due + 1, askedAt = 0))
        // Asked a few minutes ago and nothing came back yet: not asked again within the hour.
        val now = sundayEvening.toInstant().toEpochMilli()
        assertFalse(WeeklyNote.wanted(sundayEvening, writtenAt = 0, askedAt = now - 60_000))
        assertTrue(WeeklyNote.wanted(sundayEvening.plusHours(2), writtenAt = 0, askedAt = now - 60_000))
    }

    @Test fun theSamplesParse() {
        val sample = WidgetData.parse(WidgetSamples.json("en", today))!!
        assertEquals(6, sample.categories.size)
        assertEquals(17, sample.spendingDays.size)
        assertFalse(sample.stale(today))
        assertEquals("ar", WidgetData.parse(WidgetSamples.json("ar", today))!!.language)
        // The pickers' previews draw every widget from it, the later ones too.
        assertTrue(sample.extended)
        assertEquals(4, sample.accounts.size)
        assertEquals(8, sample.recent.size)
        assertEquals(4, sample.usuals.size)
        assertEquals(sample.spendingDays.last() - sample.spendingDays[sample.spendingDays.size - 2], sample.spentToday(today))
        assertTrue(sample.safeToSpend(SafeChoice(), today).left > 0)
        assertEquals("phone", sample.goal(null)!!.id)
        assertEquals(9, sample.payday(today)!!.days)
    }

    // --- The later widgets (docs/plans/2026-12-02-widgets.md §8) ---------------------------------

    /** The file with what §8.1 adds, for the 17th of a 31-day month (15 days left, today included). */
    private fun more(day: String = "2026-12-17", change: (JSONObject) -> Unit = {}): WidgetData {
        val json = file().put("today", day)
        json.getJSONObject("spending").put("assigned", 93000).put("days", JSONArray(listOf(1000, 1000, 5000, 5000, 5500))).put("today", 500).put("average", 2500)
        val categories = json.getJSONArray("categories")
        fun mark(id: String, change: JSONObject.() -> Unit) = (0 until categories.length()).map(categories::getJSONObject).first { it.getString("id") == id }.change()
        mark("groceries") { put("everyday", true).put("spentToday", 1500) }
        mark("dining") { put("everyday", true) }
        mark("coffee") { put("everyday", true).put("spentToday", 500) }
        mark("phone") { put("targetRequired", 6500).put("targetFunded", 5000).put("progress", 76) }
        mark("rent") { put("targetRequired", 145000).put("targetFunded", 145000).put("progress", 100) }
        json.put("accounts", JSONArray()
            .put(JSONObject().put("id", "card").put("name", "Card").put("kind", "credit").put("onBudget", true).put("balance", -45210))
            .put(JSONObject().put("id", "fund").put("name", "Fund").put("kind", "tracking").put("onBudget", false).put("balance", 2310000))
            .put(JSONObject().put("id", "checking").put("name", "Checking").put("kind", "cash").put("onBudget", true).put("balance", 384250)))
            .put("cash", 339040).put("netWorth", 2649040).put("runway", 135)
            .put("recent", JSONArray()
                .put(JSONObject().put("id", "t1").put("date", "2026-12-17").put("payee", "Corner Café").put("amount", -475).put("accountId", "checking")
                    .put("accountName", "Checking").put("categoryName", "Coffee").put("split", false))
                .put(JSONObject().put("id", "t2").put("date", "2026-12-16").put("payee", "").put("amount", -50000).put("accountId", "checking")
                    .put("accountName", "Checking").put("transferAccount", "Savings").put("split", false)))
            .put("income", JSONObject().put("date", "2026-12-25").put("payee", "Salary").put("amount", 420000).put("scheduleId", "s1").put("estimated", false))
            .put("agenda", JSONArray()
                .put(JSONObject().put("date", "2026-12-16").put("payee", "Gym").put("amount", 3000).put("income", false).put("short", true))
                .put(JSONObject().put("date", "2026-12-17").put("payee", "Mobile plan").put("amount", 6500).put("income", false).put("short", true))
                .put(JSONObject().put("date", "2026-12-25").put("payee", "Salary").put("amount", 420000).put("income", true).put("short", false))
                .put(JSONObject().put("date", "2026-12-25").put("payee", "Rent").put("amount", 145000).put("income", false).put("short", false)))
            .put("usuals", JSONArray()
                .put(JSONObject().put("payee", "Corner Café").put("amount", 475).put("accountId", "checking").put("categoryId", "coffee").put("categoryName", "Coffee").put("count", 9))
                .put(JSONObject().put("payee", "Nothing").put("amount", 0).put("accountId", "checking").put("categoryId", "coffee").put("categoryName", "Coffee").put("count", 3))
                .put(JSONObject().put("payee", "Nowhere").put("amount", 100).put("accountId", "").put("categoryId", "coffee").put("categoryName", "Coffee").put("count", 3)))
        change(json)
        return WidgetData.parse(json)!!
    }

    @Test fun aFileFromAnEarlierAppLacksWhatTheLaterWidgetsNeed() {
        val earlier = data()
        assertFalse(earlier.extended)
        assertTrue(earlier.accounts.isEmpty() && earlier.recent.isEmpty() && earlier.usuals.isEmpty() && earlier.agenda.isEmpty())
        assertNull(earlier.income)
        assertNull(earlier.runway)
        // Spending, No-spend days, Pace and Next bill draw from what it always had.
        assertEquals(1000, earlier.spentToday(today))
        assertEquals(31, earlier.noSpend(today).marks.size)
        assertTrue(more().extended)
    }

    @Test fun theLaterFiguresAreReadBack() {
        val d = more()
        assertEquals(listOf("card", "fund", "checking"), d.accounts.map { it.id })
        assertEquals(WidgetAccount("fund", "Fund", "tracking", false, 2310000), d.accounts[1])
        assertEquals(339040, d.cash)
        assertEquals(2649040, d.netWorth)
        assertEquals(135, d.runway)
        assertEquals(2500, d.spendingAverage)
        assertEquals(WidgetRecent("t1", "2026-12-17", "Corner Café", -475, "checking", "Checking", "Coffee", null, false), d.recent[0])
        assertEquals("Savings", d.recent[1].transferAccount)
        assertNull(d.recent[1].categoryName)
        assertEquals(WidgetIncome("2026-12-25", "Salary", 420000, "s1", false), d.income)
        assertEquals(4, d.agenda.size)
        // A usual with no amount or no account can't be added in one tap: it isn't offered.
        assertEquals(listOf(WidgetUsual("Corner Café", 475, "checking", "coffee", "Coffee", 9)), d.usuals)
        val groceries = d.category("groceries")!!
        assertTrue(groceries.everyday)
        assertEquals(1500, groceries.spentToday)
        assertEquals(6500, d.category("phone")!!.targetRequired)
        assertEquals(5000, d.category("phone")!!.targetFunded)
        assertTrue(d.category("phone")!!.hasTarget)
        assertFalse(groceries.hasTarget)
    }

    @Test fun spentTodayIsTodaysOnly() {
        assertEquals(500, more().spentToday(today))
        // After midnight, before the app has run: the file's "today" was yesterday.
        assertEquals(0, more().spentToday(today.plusDays(1)))
        // Without the engine's figure, the last day's step of the running total.
        assertEquals(500, more { it.getJSONObject("spending").remove("today") }.spentToday(today))
    }

    @Test fun safeToSpendIsTodaysShareLessWhatTodaySpent() {
        val d = more()
        // Everyday: groceries 187.65, dining 96.00 and coffee (overspent, so nothing) hold 283.65; 20.00 spent today; 15 days left.
        assertEquals(listOf("groceries", "dining", "coffee"), d.safeCategories().map { it.id })
        assertEquals(SafeToSpend(pool = 28365, spentToday = 2000, share = 2024, left = 24, over = 0, daysLeft = 15), d.safeToSpend(SafeChoice(), today))
        // Chosen categories, in the order chosen; ones that are gone or hidden are left out.
        assertEquals(SafeToSpend(0, 500, 33, 0, 467, 15), d.safeToSpend(SafeChoice(SafeChoice.CHOSEN, listOf("coffee", "gifts", "gone")), today))
        assertEquals(SafeToSpend(5000, 0, 333, 333, 0, 15), d.safeToSpend(SafeChoice(SafeChoice.GROUP, group = "Bills"), today))
        // A choice that names nothing still there falls back to everyday spending.
        assertEquals(28365, d.safeToSpend(SafeChoice(SafeChoice.GROUP, group = "Gone"), today).pool)
        assertEquals(28365, d.safeToSpend(SafeChoice(SafeChoice.CHOSEN, listOf("gone")), today).pool)
        // The file is yesterday's: nothing is known of today's spending yet.
        assertEquals(SafeToSpend(28365, 0, 2026, 2026, 0, 14), d.safeToSpend(SafeChoice(), today.plusDays(1)))
        // No category marked everyday: those bought from this month, then every ordinary one.
        val bought = data()
        assertEquals(listOf("groceries", "dining", "coffee", "phone", "rent"), bought.safeCategories().map { it.id })
        assertEquals(33365, bought.safeToSpend(SafeChoice(), today).pool)
        val none = more { json ->
            val categories = json.getJSONArray("categories")
            (0 until categories.length()).forEach { categories.getJSONObject(it).put("everyday", false).put("purchases", 0) }
        }
        assertEquals(listOf("groceries", "dining", "coffee", "phone", "rent"), none.safeCategories().map { it.id })
    }

    @Test fun paydayCountsTheDaysAndADaysMoneyUntilThen() {
        val d = more()
        val payday = d.payday(today)!!
        assertEquals(8, payday.days)
        assertEquals(28365L / 8, payday.perDay)
        // On the day, and once it's late: no days left, and the pool isn't shared over none.
        assertEquals(Payday(d.income!!, 0, 28365), d.payday(LocalDate.parse("2026-12-25")))
        assertEquals(0, d.payday(LocalDate.parse("2026-12-28"))!!.days)
        // A payday after this month: the month's money only has to last the month.
        val later = more { it.getJSONObject("income").put("date", "2027-01-05") }.payday(today)!!
        assertEquals(19, later.days)
        assertEquals(28365L / 15, later.perDay)
        assertNull(data().payday(today))
    }

    @Test fun noSpendDaysCountTheDaysBeforeTodayWithNothingSpent() {
        // Spent by day: 10.00, 0, 40.00, 0, 5.00, then nothing entered; an even day's share is 930.00 / 31 = 30.00.
        val days = more().noSpend(today)
        assertEquals(31, days.marks.size)
        assertEquals(listOf(DayMark.UNDER, DayMark.NONE, DayMark.OVER, DayMark.NONE, DayMark.UNDER), days.marks.take(5))
        assertTrue(days.marks.subList(5, 16).all { it == DayMark.NONE })
        assertEquals(DayMark.TODAY, days.marks[16])
        assertTrue(days.marks.drop(17).all { it == DayMark.AHEAD })
        assertEquals(13, days.count)
        assertEquals(11, days.run)
        assertEquals(11, days.best)
        // On the 4th the run is broken by the 3rd, and the best run so far is the 2nd alone; on the 1st there's nothing before today.
        assertEquals(NoSpend(1, 0, days.marks.take(3) + DayMark.TODAY + List(27) { DayMark.AHEAD }, 1), more().noSpend(LocalDate.parse("2026-12-04")))
        assertEquals(Triple(0, 0, 0), more().noSpend(LocalDate.parse("2026-12-01")).let { Triple(it.count, it.run, it.best) })
        // A run that ended earlier in the month is still the best one: on the 6th the 4th's is over (the 5th spent), and it's one day against the 2nd's one.
        assertEquals(1 to 0, more().noSpend(LocalDate.parse("2026-12-06")).let { it.best to it.run })
    }

    @Test fun paceIsSpendingAgainstAnEvenShareOfTheMonth() {
        val pace = more().paceOn(today)
        assertEquals(Pace(assigned = 93000, spent = 50000, even = 51000), pace)
        assertEquals(1000, pace.under)
        assertEquals(93000, more().paceOn(LocalDate.parse("2026-12-31")).even)
    }

    @Test fun targetPicksTheOneNearestDoneThatStillNeedsMoney() {
        val d = more()
        assertEquals("phone", d.goal(null)!!.id)
        assertEquals("dining", d.goal("dining")!!.id)
        // A hidden or missing choice goes back to Automatic; with every target met, the first of them.
        assertEquals("phone", d.goal("gifts")!!.id)
        assertEquals("phone", more { json -> json.getJSONArray("categories").getJSONObject(3).put("needed", 0) }.goal(null)!!.id)
        assertNull(data().goal(null))
        assertEquals(76, d.goalPercent(d.category("phone")!!))
        assertEquals(100, d.goalPercent(d.category("rent")!!))
        assertEquals(0, d.goalPercent(d.category("dining")!!))
        // Without the engine's percentage, what the target has of what it asks for.
        assertEquals(25, d.goalPercent(d.category("dining")!!.copy(targetRequired = 20000, targetFunded = 5000)))
    }

    @Test fun accountsPicksTheFirstCashAccountOfTheBudgetsOwn() {
        val d = more()
        assertEquals("checking", d.account(null)!!.id)
        assertEquals("fund", d.account("fund")!!.id)
        assertEquals("checking", d.account("gone")!!.id)
        assertEquals("card", more { it.getJSONArray("accounts").remove(2) }.account(null)!!.id)
        assertNull(data().account(null))
    }

    @Test fun nextBillIsTheFirstDueOrStillShort() {
        fun bill(date: String, status: String) = JSONObject().put("scheduleId", date).put("date", date).put("payee", "Bill").put("amount", 1000).put("status", status).put("short", 0)
        val d = more { it.put("upcoming", JSONArray().put(bill("2026-12-10", "funded")).put(bill("2026-12-12", "short")).put(bill("2026-12-20", "funded"))) }
        assertEquals("2026-12-12", d.nextBill(today)!!.date)
        // One that's past and has its money isn't waited for.
        val funded = more { it.put("upcoming", JSONArray().put(bill("2026-12-10", "funded")).put(bill("2026-12-20", "funded"))) }
        assertEquals("2026-12-20", funded.nextBill(today)!!.date)
        assertNull(more().nextBill(today))
    }

    /** A bill as a later app writes it: with the day it was due, and its funding in the newer words. */
    private fun dueBill(date: String, due: String, status: String = "funded", short: Long = 0) = JSONObject().put("scheduleId", "s90").put("date", date)
        .put("dueDate", due).put("payee", "Internet").put("amount", 9000).put("categoryId", "phone").put("status", status).put("short", short)
        .put("fundingStatus", status).put("shortfall", short)

    @Test fun theWarningWindowGoesToTheEngineAndRoundTrips() {
        // Every window the phone offers is asked for as it is; anything else kept is a week.
        for (days in WidgetSettings.BILL_DAYS) {
            val params = snapshotParams(today, WidgetSettings(billDays = days))
            assertEquals(days, params.getInt("billNudgeDays"))
            assertEquals("2026-12-17", params.getString("today"))
            assertEquals(days, WidgetSettings.from(WidgetSettings(billDays = days).json()).billDays)
        }
        assertEquals(7, snapshotParams(today, WidgetSettings(billDays = 5)).getInt("billNudgeDays"))
        assertEquals(7, WidgetSettings.from(JSONObject().put("bills", true)).billDays)
        assertEquals(7, WidgetSettings.from(JSONObject().put("billDays", 30)).billDays)
        assertEquals(7, WidgetSettings.from(null).billDays)
    }

    @Test fun aNewFileReadsItsWindowCountsAndDueDates() {
        val d = more {
            it.put("billNudgeDays", 7).put("moreBills", 2).put("moreBillWarnings", 6)
            it.put("upcoming", JSONArray().put(dueBill("2026-12-17", "2026-12-15", "short", 9000)))
            it.getJSONArray("nudges").getJSONObject(1).put("dueDate", "2026-12-20")
        }
        assertEquals(7, d.billNudgeDays)
        val bill = d.upcoming.single()
        assertEquals(Triple("2026-12-15", "short", 9000L), Triple(bill.dueDate, bill.fundingStatus, bill.shortfall))
        assertEquals("2026-12-20", d.nudges().first { it.kind == "billShort" }.dueDate)
        // An earlier app's file: no window (a week's), no counts, no due dates.
        val earlier = data()
        assertNull(earlier.billNudgeDays)
        assertTrue(earlier.billWindowMatches)
        assertEquals(0, earlier.moreBillWarnings)
        assertEquals(0, earlier.moreBills(today, 0))
        val old = more { it.put("upcoming", JSONArray().put(JSONObject().put("date", "2026-12-20").put("payee", "Loan").put("amount", 100).put("status", "none").put("short", 0))) }
        assertNull(old.upcoming.single().dueDate)
        assertNull(old.upcoming.single().shortfall)
        assertEquals("", old.upcoming.single().scheduleId)
    }

    @Test fun aLateBillShowsTheDayItWasDue() {
        // The 90 SAR bill due on the 18th: before, on the day, and the day after.
        val before = more("2026-12-17") { it.put("upcoming", JSONArray().put(dueBill("2026-12-18", "2026-12-18"))) }
        assertFalse(before.overdue(before.upcoming[0], LocalDate.parse("2026-12-17")))
        val onTheDay = more("2026-12-18") { it.put("upcoming", JSONArray().put(dueBill("2026-12-18", "2026-12-18"))) }
        assertFalse(onTheDay.overdue(onTheDay.upcoming[0], LocalDate.parse("2026-12-18")))
        val late = more("2026-12-19") { it.put("upcoming", JSONArray().put(dueBill("2026-12-19", "2026-12-18"))) }
        assertTrue(late.overdue(late.upcoming[0], LocalDate.parse("2026-12-19")))
        // The 18th's file drawn on the 19th: still the next bill, and late by the day it was due.
        val drawnLater = more("2026-12-18") { it.put("upcoming", JSONArray().put(dueBill("2026-12-18", "2026-12-18"))) }
        val nineteenth = LocalDate.parse("2026-12-19")
        assertEquals("2026-12-18", drawnLater.nextBill(nineteenth)!!.dueDate)
        assertTrue(drawnLater.overdue(drawnLater.upcoming[0], nineteenth))
        // An earlier app's file: its date and status, and never an overdue day from it.
        val earlier = more("2026-12-19") {
            it.put("upcoming", JSONArray().put(JSONObject().put("scheduleId", "s90").put("date", "2026-12-19").put("payee", "Internet").put("amount", 9000).put("status", "short").put("short", 9000)))
        }
        assertFalse(earlier.overdue(earlier.upcoming[0], nineteenth))
        assertEquals("short", earlier.nextBill(nineteenth)!!.status)
    }

    @Test fun moreBillsAndWarningsAreCountedAndFollowTheSwitch() {
        fun counted(settings: WidgetSettings = WidgetSettings(), nudgeDate: String = "2026-12-20", days: Int? = 7) = WidgetData.parse(file(settings).apply {
            if (days != null) put("billNudgeDays", days)
            put("moreBills", 2).put("moreBillWarnings", 6)
            put("upcoming", JSONArray().put(dueBill("2026-12-18", "2026-12-18")).put(dueBill("2026-12-19", "2026-12-19")))
            getJSONArray("nudges").getJSONObject(1).put("date", nudgeDate)
        })!!
        val d = counted()
        assertEquals(listOf("overspent", "billShort", "billShortMore", "needsCategory", "runningOut"), d.nudges().map { it.kind })
        assertEquals(6, d.nudges()[2].count)
        // Coming up with room for one: the other listed, and the two the file counted past its eight.
        assertEquals(3, d.moreBills(today, 1))
        assertEquals(2, d.moreBills(today, 2))
        // Switched off: no bill nudges and no count of them; Coming up's count stays.
        val off = counted(WidgetSettings(bills = false))
        assertTrue(off.nudges().none { it.kind.startsWith("billShort") })
        assertEquals(0, off.moreBillWarnings)
        assertEquals(2, off.moreBills(today, 2))
        // Worked out for another window than the settings say: the count waits, and a narrower window keeps its own bills.
        val wider = counted(WidgetSettings(billDays = 14))
        assertFalse(wider.billWindowMatches)
        assertEquals(listOf("overspent", "billShort", "needsCategory", "runningOut"), wider.nudges().map { it.kind })
        assertEquals(listOf("overspent", "billShort", "needsCategory", "runningOut"), counted(WidgetSettings(billDays = 3)).nudges().map { it.kind })
        assertEquals(listOf("overspent", "needsCategory", "runningOut"), counted(WidgetSettings(billDays = 3), nudgeDate = "2026-12-21").nudges().map { it.kind })
    }

    /** Needs you's and Month's all-clear line says only what the nudges switched on looked at. */
    @Test fun theAllClearSaysOnlyWhatTheNudgesLookedAt() {
        fun said(settings: WidgetSettings, fileDays: Int? = settings.billDays) =
            allClearLine(WidgetData.parse(file(settings).apply { if (fileDays != null) put("billNudgeDays", fileDays) })!!,
                { EnglishWords.text(it, emptyArray()) }, { id, n -> EnglishWords.plural(id, n, arrayOf(n.toString())) })
        assertEquals("Nothing overspent, and bills due in the next 7 days have what they need.", said(WidgetSettings()))
        assertEquals("Nothing overspent, and bills due in the next 14 days have what they need.", said(WidgetSettings(billDays = 14)))
        // Bill nudges off: the bills weren't looked at, so nothing is said of them.
        assertEquals("Nothing overspent.", said(WidgetSettings(bills = false)))
        assertEquals("Nothing overspent.", said(WidgetSettings(bills = false, billDays = 3)))
        // Overspending off: nor of that.
        assertEquals("Bills due in the next 3 days have what they need.", said(WidgetSettings(overspent = false, billDays = 3)))
        assertNull(said(WidgetSettings(overspent = false, bills = false)))
        // A window chosen since the file was written: only the narrower of the two was looked at, and an earlier app's file is a week's.
        assertEquals("Nothing overspent, and bills due in the next 7 days have what they need.", said(WidgetSettings(billDays = 14), fileDays = 7))
        assertEquals("Nothing overspent, and bills due in the next 7 days have what they need.", said(WidgetSettings(billDays = 14), fileDays = null))
        assertEquals("Nothing overspent, and bills due in the next 3 days have what they need.", said(WidgetSettings(billDays = 3), fileDays = 14))
    }

    /**
     * Coming up lists what Next bill and iPhone's Coming up do: a past bill an earlier app's file still has is left out once
     * it has its money, while a short one stays, and so does a late bill a later app's file keeps on purpose.
     */
    @Test fun comingUpLeavesOutAPastBillWithItsMoney() {
        fun bill(date: String, status: String) = JSONObject().put("scheduleId", date).put("date", date).put("payee", "Bill").put("amount", 1000).put("status", status).put("short", 0)
        val earlier = more { it.put("upcoming", JSONArray().put(bill("2026-12-10", "funded")).put(bill("2026-12-12", "short")).put(bill("2026-12-20", "funded"))) }
        assertEquals(listOf("2026-12-12", "2026-12-20"), earlier.comingUp(today).map { it.date })
        assertEquals(earlier.comingUp(today).first(), earlier.nextBill(today))
        // Its count of more is of what it lists.
        assertEquals(1, earlier.moreBills(today, 1))
        assertEquals(0, earlier.moreBills(today, 2))
        // The 17th's file drawn on the 18th: that day's funded bill has gone by, and may have been entered since.
        val written = more { it.put("upcoming", JSONArray().put(bill("2026-12-17", "funded")).put(bill("2026-12-20", "funded"))) }
        val eighteenth = LocalDate.parse("2026-12-18")
        assertEquals(listOf("2026-12-17", "2026-12-20"), written.comingUp(today).map { it.date })
        assertEquals(listOf("2026-12-20"), written.comingUp(eighteenth).map { it.date })
        // A later app's file keeps a late bill, funded or short, until it's entered; drawn a day later, it's still listed.
        val later = more("2026-12-19") {
            it.put("billNudgeDays", 7).put("moreBills", 2)
            it.put("upcoming", JSONArray().put(dueBill("2026-12-19", "2026-12-18")).put(dueBill("2026-12-19", "2026-12-15", "short", 9000)).put(dueBill("2026-12-20", "2026-12-20")))
        }
        val twentieth = LocalDate.parse("2026-12-20")
        assertEquals(listOf("2026-12-18", "2026-12-15", "2026-12-20"), later.comingUp(twentieth).map { it.dueDate })
        // Its count: the two it has no room for, and the two the file counted past its eight.
        assertEquals(4, later.moreBills(twentieth, 1))
    }

    @Test fun theBillCalendarIsFiveWeeksFromThisWeeksFirstDay() {
        // The 17th is a Thursday.
        val weeks = more().calendar(today, java.time.DayOfWeek.MONDAY)
        assertEquals(5, weeks.size)
        assertTrue(weeks.all { it.size == 7 })
        assertEquals(LocalDate.parse("2026-12-14"), weeks[0][0].date)
        assertEquals(LocalDate.parse("2027-01-17"), weeks[4][6].date)
        assertTrue(weeks[0][0].before)
        // The 16th's payment is past: only what's due from today on is marked.
        assertEquals(CalendarDay(LocalDate.parse("2026-12-16"), before = true, today = false, payment = false, short = false, income = false), weeks[0][2])
        assertEquals(CalendarDay(today, before = false, today = true, payment = true, short = true, income = false), weeks[0][3])
        assertEquals(CalendarDay(LocalDate.parse("2026-12-25"), before = false, today = false, payment = true, short = false, income = true), weeks[1][4])
        assertEquals(LocalDate.parse("2026-12-13"), more().calendar(today, java.time.DayOfWeek.SUNDAY)[0][0].date)
        assertEquals(LocalDate.parse("2026-12-17"), more().calendar(today, java.time.DayOfWeek.THURSDAY)[0][0].date)
        assertEquals(listOf("Mobile plan", "Salary", "Rent"), more().due(today).map { it.payee })
    }

    // Brief 09 wave 2 (Requests 48, 49, 35, 36)

    /** A loan's bills, The usual's and Recent's subcategory and a loan's envelope are read; an earlier app's file, or one restored from an older backup, still reads without them. */
    @Test fun loanBillsSubcategoriesAndLoanEnvelopesAreReadAndEarlierFilesStillAre() {
        fun loanBill(schedule: String?, status: String, short: Long) = JSONObject().put("date", "2026-12-20").put("dueDate", "2026-12-20").put("payee", "Car loan")
            .put("amount", 10000).put("categoryId", "auto").put("categoryName", "Auto").put("status", status).put("short", short)
            .put("fundingStatus", status).put("shortfall", short).put("loanAccountId", "car").apply { schedule?.let { put("scheduleId", it) } }
        val d = more { json ->
            json.put("upcoming", JSONArray().put(loanBill(null, "funded", 0)).put(loanBill("car-transfer", "short", 4000)).put(dueBill("2026-12-18", "2026-12-18")))
            json.getJSONArray("usuals").getJSONObject(0).put("subcategoryId", "sc-beans").put("subcategoryName", "Beans")
            json.getJSONArray("recent").getJSONObject(0).put("subcategoryName", "Beans")
            val categories = json.getJSONArray("categories")
            (0 until categories.length()).map(categories::getJSONObject).first { it.getString("id") == "dining" }.put("loan", true)
        }
        val (plan, linked, ordinary) = d.upcoming
        assertEquals(Pair("", "car"), Pair(plan.scheduleId, plan.loanAccountId))
        // A plan's own payment opens its loan, Scheduled doesn't list it; a short one opens Assign; the rest Scheduled.
        assertEquals(AppLink.Account("car"), plan.link)
        assertEquals(AppLink.Assign("auto", 4000), linked.link)
        assertNull(ordinary.loanAccountId)
        assertEquals(AppLink.Scheduled, ordinary.link)
        assertEquals(WidgetUsual("Corner Café", 475, "checking", "coffee", "Coffee", 9, "sc-beans", "Beans"), d.usuals.single())
        assertEquals("Beans", d.recent[0].subcategoryName)
        // The loan's envelope has no share for the day and isn't in Safe to spend unless chosen by name.
        val dining = d.category("dining")!!
        assertTrue(dining.loan)
        assertNull(d.daily(dining, today))
        assertEquals(listOf("groceries", "coffee"), d.safeCategories().map { it.id })
        assertEquals(listOf("dining"), d.safeCategories(SafeChoice(SafeChoice.CHOSEN, listOf("dining"))).map { it.id })
        assertFalse(d.safeCategories(SafeChoice(SafeChoice.GROUP, group = "Everyday")).any { it.id == "dining" })
        // Nor is it Left to spend's own pick (dining was spent from most this week), though it may be chosen.
        assertEquals("dining", more().leftToSpend(null)!!.id)
        assertEquals("groceries", d.leftToSpend(null)!!.id)
        assertEquals("dining", d.leftToSpend("dining")!!.id)
        // An earlier app's file: none of it, and what it had reads as before.
        val earlier = more()
        assertNull(earlier.usuals.single().subcategoryId)
        assertNull(earlier.recent[0].subcategoryName)
        assertFalse(earlier.categories.any { it.loan })
        assertEquals(9600L / 15, earlier.daily(earlier.category("dining")!!, today))
        assertEquals(listOf("groceries", "dining", "coffee"), earlier.safeCategories().map { it.id })
    }

    @Test fun theUsualsButtonCarriesTheSubcategoryItShowed() {
        val usual = WidgetUsual("Corner Café", 475, "checking", "coffee", "Coffee", 9, "sc-beans", "Beans")
        val shown = UsualAddAction.parameters(usual)
        assertEquals(listOf("Corner Café", "checking", "coffee", "sc-beans"),
            listOf(shown[UsualAddAction.Payee], shown[UsualAddAction.Account], shown[UsualAddAction.Category], shown[UsualAddAction.Subcategory]))
        assertEquals(475L, shown[UsualAddAction.Amount])
        assertNull(UsualAddAction.parameters(usual.copy(subcategoryId = null))[UsualAddAction.Subcategory])
    }

    @Test fun widgetUsesBudgetCurrencyAndPreservesOldDrafts() {
        val text = listOf("1", "2", "0", "0", "5", "6", "00").fold("") { s, key -> KeypadText.press(key, s, "VND") }
        assertEquals(1_200_560_000L, KeypadText.cents(text))
        val link = AppLink.NewTransaction(amount = KeypadText.cents(text))
        assertEquals(link, AppLink.parse(link.uri()))
        assertEquals("120056000", KeypadText.press(KeypadText.DELETE, text, "VND"))
        assertEquals(text, KeypadText.press("00", text, "VND"))
        assertEquals(12_005_600L, KeypadText.cents("12005600"))
        assertEquals("120056100", KeypadText.press("1", "12005600", "VND"))
        assertEquals(1250L, KeypadText.cents("1250"))
        assertEquals("2", KeypadText.press("2", "", "USD"))
    }

    @Test fun theKeypadsDigitsComeInFromTheRightAsCents() {
        var text = ""
        listOf("1", "2", "5", "0").forEach { text = KeypadText.press(it, text) }
        assertEquals("1250", text)
        assertEquals(1250, KeypadText.cents(text))
        assertEquals("125", KeypadText.press(KeypadText.DELETE, text))
        assertEquals("125000", KeypadText.press("00", text))
        // Nothing typed stays nothing: a zero first, or delete on an empty amount.
        assertEquals("", KeypadText.press("0", ""))
        assertEquals("", KeypadText.press("00", ""))
        assertEquals("", KeypadText.press(KeypadText.DELETE, ""))
        assertEquals(0, KeypadText.cents(""))
        // Nine digits at most. A double zero must fit in full.
        assertEquals("123456789", KeypadText.press("5", "123456789"))
        assertEquals("12345678", KeypadText.press("00", "12345678"))
        // What's kept is only ever digits.
        assertEquals("12", KeypadText.digits("0a1b2"))
        assertEquals("", KeypadText.press("x", ""))
    }

    @Test fun theUsualJustAddedIsSaidForTwoMinutes() {
        val added = UsualAdded("t9", "Corner Café", 475, at = 1_000_000)
        assertTrue(added.shown(1_000_000))
        assertTrue(added.shown(1_000_000 + UsualAdded.SHOWN - 1))
        assertFalse(added.shown(1_000_000 + UsualAdded.SHOWN))
        // A clock put back a little still shows it; a long way back doesn't.
        assertTrue(added.shown(1_000_000 - 30_000))
        assertFalse(added.shown(1_000_000 - 120_000))
    }
}
