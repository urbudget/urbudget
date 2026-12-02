package app.urbudget.nativeapp.widgets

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
            AppLink.BankTexts, AppLink.WidgetSettings, AppLink.ShoppingRun(end = true), AppLink.ShoppingRun(end = false))
        links.forEach { assertEquals(it, AppLink.parse(it.uri())) }
        assertEquals("urbudget://open/cover?id=coffee&amount=2240", AppLink.Cover("coffee", 2240).uri())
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
    }
}
