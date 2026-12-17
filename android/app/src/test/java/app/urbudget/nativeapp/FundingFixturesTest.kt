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
        val through = LocalDate.parse(fixture.getString("through"))
        val data = parseForecast(fixture.getJSONObject("forecast"))
        val whole = forecastPlan(data, emptySet(), today, through)
        assertEquals(listOf(e.getLong("opening"), e.getLong("opening"), e.getLong("firstFuturePoint"), e.getLong("knownClosing")),
            listOf(whole.opening, whole.knownLine[0], whole.knownLine[1], whole.knownLine.last()))
        assertEquals(e.getLong("opening"), forecastLine(whole)[0])
        assertEquals(e.getLong("forecastClosing"), forecastLine(whole).last())
        // Each side of a due transfer stays with its own account.
        for ((id, key) in listOf("cash" to "cashOnly", "savings" to "savingsOnly")) {
            val figures = e.getJSONObject(key)
            val one = forecastPlan(data, setOf(id), today, through)
            assertEquals(key, listOf(figures.getLong("opening"), figures.getLong("firstFuturePoint"), figures.getLong("knownClosing")),
                listOf(one.knownLine[0], one.knownLine[1], one.knownLine.last()))
        }
        // The planned loan payments beyond the 350 schedule, once each.
        assertEquals(listOf("2026-12-20" to -10000L, "2027-01-20" to -10000L),
            whole.items.mapNotNull { it.planned?.takeIf { p -> p.kind == "loan" } }.map { it.date to it.amount })

        val ctx = parseReportBudget(fixture.getJSONObject("budget"), today)
        val view = forecastView(data, ctx, setOf("cash", "savings"), 1, today)
        val due = view.dueNow.associateBy { it.title }
        assertEquals("3 due since 2026-10-10", due.getValue("Phone Co").due)
        assertEquals("Counted on 2026-12-18", due.getValue("Phone Co").counted)
        assertEquals("Not counted until it's entered", due.getValue("Employer").counted)
        // A row counted tomorrow keeps its original due date.
        val rent = view.rows.first { it.title == "Landlord" }
        assertEquals("due 2026-12-17", rent.due)
        assertTrue(view.rows.any { it.title.endsWith("· planned loan payment") })
        assertFalse(view.incomplete)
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
            assertTrue(name, EffectiveTargets.has(category, row))
            val state = CategoryStatuses.of(category, row, "2027-02")
            assertEquals(name, expected.getLong("needed"), state.needed)
            assertEquals(name, "underfunded", state.status)
            assertNotNull(name, state.progress)
            assertEquals(name, expected.getLong("arrears"), EffectiveTargets.of(row)!!.getLong("arrears"))
            assertFalse(name, EffectiveTargets.overfunded(category, row))
            seen += name to state.needed
        }
        assertEquals(listOf("unscheduled" to 60000L, "schedule350" to 60000L, "openSchedule450" to 70000L, "skipped450" to 60000L), seen)
    }

    @Test fun aLinkedGoalSnoozesOnlyItsExtraAndIsOverfundedOnlyByWhatIsRemovable() {
        val category = JSONObject().put("id", "auto").put("target", 0)
            .put("goal", JSONObject().put("goal_type", "LOAN").put("goal_snoozed_at", "2027-01-05"))
        fun row(snoozed: Boolean, unmetRequired: Long, removable: Long) = JSONObject().put("available", 50000)
            .put("effectiveTarget", JSONObject().put("amount", 45000).put("snoozed", snoozed).put("unmetRequired", unmetRequired).put("removableSurplus", removable))
        assertTrue(EffectiveTargets.snoozed(category, row(true, 0, 0), "2027-01"))
        assertFalse("an uncovered minimum stays visible", EffectiveTargets.snoozed(category, row(true, 15000, 0), "2027-01"))
        assertTrue(EffectiveTargets.overfunded(category, row(false, 0, 5000)))
        assertFalse("pure carry kept for the plan", EffectiveTargets.overfunded(category, row(false, 0, 0)))
        assertEquals(45000L, EffectiveTargets.amount(category, row(false, 0, 0)))
    }
}
