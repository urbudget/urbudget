package app.urbudget.nativeapp

import org.json.JSONObject
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import java.time.LocalDate

/**
 * The engine's funding and Forecast output that the desktop and iOS read too (brief 07, Requests
 * 36, 43, 52): shared/fixtures/forecast-due-now.json (B02) and loan-funding-x14.json (X14).
 */
class FundingFixturesTest {
    private fun resource(name: String) = javaClass.classLoader!!.getResourceAsStream(name)!!.bufferedReader().use { it.readText() }

    @Test fun confirmationKeepsTheSharedFutureGap() {
        val data = JSONObject(resource("assignment-confirmation.json"))
        // The Underfunded preview (`autoAssignPreview`) has the month's figures after, and what could be assigned safely before.
        val after = app.urbudget.nativeapp.ui.fundingConfirmation(JSONObject(data.getJSONObject("summary").toString()).put("capacity", 11000))
        val expected = data.getJSONObject("expectedFunding")
        assertEquals(11000L, after.getLong("capacity"))
        assertEquals(expected.getLong("futureReadyToAssign"), after.getLong("futureReadyToAssign"))
        val gap = after.getJSONArray("futureShortfalls")
        val shown = expected.getJSONArray("futureShortfalls")
        assertEquals(shown.length(), gap.length())
        assertEquals(shown.getJSONObject(0).getString("month"), gap.getJSONObject(0).getString("month"))
        assertEquals(shown.getJSONObject(0).getLong("amount"), gap.getJSONObject(0).getLong("amount"))
    }

    @Before fun english() = EnglishWords.install()

    @Before fun plainAmounts() {
        Money.configure(JSONObject().put("currency", "USD").put("dateFormat", "iso")
            .put("numberFormat", JSONObject().put("decimal", ".").put("group", ",").put("symbol", "none")))
    }

    @After fun resetFormat() { Money.configure(JSONObject().put("currency", "SAR")) }

    @Test fun theForecastCountsWhatIsDueNowOnceFromTodaysActualBalance() {
        val fixture = JSONObject(resource("forecast-due-now.json"))
        val e = fixture.getJSONObject("expected")
        val today = LocalDate.parse(fixture.getString("today"))
        // The balances are the engine's (`forecast`'s figures, each account's own checked in ahead.rs): read as it sends them.
        val data = parseForecast(fixture.getJSONObject("forecast"))
        assertEquals(listOf(e.getLong("opening"), e.getLong("opening"), e.getLong("firstFuturePoint"), e.getLong("knownClosing")),
            listOf(data.opening, data.known[0], data.known[1], data.known.last()))
        assertEquals(e.getLong("opening"), data.line[0])
        assertEquals(e.getLong("forecastClosing"), data.line.last())
        // The planned loan payments beyond the 350 schedule, once each, in Coming up.
        assertEquals(listOf("2026-12-20" to -10000L, "2027-01-20" to -10000L),
            data.comingUp.mapNotNull { it.planned?.takeIf { p -> p.kind == "loan" } }.map { it.date to it.amount })

        val ctx = parseReportBudget(fixture.getJSONObject("budget"), today)
        val view = forecastView(data, ctx, 1, today)
        val due = view.dueNow.associateBy { it.title }
        assertEquals("3 due since 2026-10-10", due.getValue("Phone Co").due)
        assertEquals("Counted on 2026-12-18", due.getValue("Phone Co").counted)
        assertEquals("Not counted until it's entered", due.getValue("Employer").counted)
        // A row counted tomorrow keeps its original due date.
        val rent = view.rows.first { it.title == "Landlord" }
        assertEquals("due 2026-12-17", rent.due)
        assertTrue(view.rows.any { it.title.endsWith("· planned loan payment") })
        assertTrue(view.missing.isEmpty())
    }

    @Test fun x14AMissedJanuaryNeeds600600And700AndKeepsArrearsAt350() {
        val variants = JSONObject(resource("loan-funding-x14.json")).getJSONArray("variants")
        val seen = mutableListOf<Pair<String, Long>>()
        for (i in 0 until variants.length()) {
            val v = variants.getJSONObject(i)
            val expected = v.getJSONObject("expected")
            val category = v.getJSONObject("budget").getJSONArray("categories").let { a -> (0 until a.length()).map(a::getJSONObject) }.first { it.getString("id") == "auto" }
            val row = v.getJSONObject("row")
            val name = v.getString("name")
            // The stored target is 0; the linked goal's target is its plan.
            assertEquals(name, 0L, category.optLong("target"))
            assertTrue(name, EffectiveTargets.linked(category, row))
            val state = CategoryStatuses.of(row)
            assertEquals(name, expected.getLong("needed"), state.needed)
            assertEquals(name, "underfunded", state.status)
            assertNotNull(name, state.progress)
            val e = EffectiveTargets.of(row)!!
            assertEquals(name, expected.getLong("arrears"), e.getLong("arrears"))
            // A6-F74: the rows under the plan add up to it; earlier months come on top.
            assertEquals(name, e.getLong("amount"), EffectiveTargets.planParts(e).sumOf { it.second })
            assertEquals(name, e.getLong("arrears") + e.getLong("earlierScheduledExtra"), EffectiveTargets.earlier(e))
            assertTrue(name, row.optLong("removableSurplus") <= 0)
            seen += name to state.needed
        }
        assertEquals(listOf("unscheduled" to 60000L, "schedule350" to 60000L, "openSchedule450" to 70000L, "skipped450" to 60000L), seen)
    }

    /**
     * A6-F74: the review's shared category on December 17 (funding/tests.rs a6_f74_…): a 400.00
     * plan of 335.00 minimums and 65.00 scheduled extra, and November's missed 150.00 on top. The
     * openSchedule450 variant of X14 asks January's open 100 on top as well.
     */
    @Test fun aLinkedGoalsPlanPartsAddUpToItAndEarlierMonthsComeOnTop() {
        val shared = JSONObject().put("amount", 40_000).put("paid", 0).put("required", 33_500).put("scheduledExtra", 6_500)
            .put("unscheduledExtra", 0).put("arrears", 15_000).put("earlierScheduledExtra", 0)
        assertEquals(listOf("required" to 33_500L, "scheduledExtra" to 6_500L), EffectiveTargets.planParts(shared))
        assertEquals(15_000L, EffectiveTargets.earlier(shared))
        val partPaid = JSONObject(shared.toString()).put("paid", 10_000).put("required", 23_500)
        assertEquals(listOf("paid" to 10_000L, "required" to 23_500L, "scheduledExtra" to 6_500L), EffectiveTargets.planParts(partPaid))

        val variants = JSONObject(resource("loan-funding-x14.json")).getJSONArray("variants")
        val open450 = (0 until variants.length()).map(variants::getJSONObject).first { it.getString("name") == "openSchedule450" }
        val e = EffectiveTargets.of(open450.getJSONObject("row"))!!
        assertEquals(listOf("required" to 35_000L, "scheduledExtra" to 10_000L), EffectiveTargets.planParts(e))
        assertEquals(45_000L, EffectiveTargets.earlier(e))
    }
}
