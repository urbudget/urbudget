package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.buildBudgetModel
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** Request 59: a target that changes from a later month, as the Android app reads, checks and sends it. */
class TargetChangesTest {
    @Test fun editorUsesEngineVersionsAndTotalsEvenWhenTheStoredListDiffers() {
        val category = JSONObject().put("target", 10000)
        val version = JSONObject().put("from", "2027-02").put("target", 17500)
            .put("goal", JSONObject().put("goal_snoozed_at", "2027-02-03t09:30:00z"))
        val row = JSONObject().put("targetVersions", JSONArray().put(version))
        assertEquals(17500L, TargetChanges.of(row).single().target)
        assertEquals(emptyList<TargetChange>(), TargetChanges.of(null))
        val summary = JSONObject("""{"monthFunding":{"required":17500,"funded":2000,"targets":1,"met":0,"needed":15500,
            "overspent":0,"overspentCount":0,"extra":0,"extraCount":0,"monthTargets":17500}}""")
        val funding = app.urbudget.nativeapp.ui.monthFunding(summary)
        assertEquals(15500L, funding.needed)
        assertEquals(17500L, funding.monthTargets)
    }

    @Before fun english() = EnglishWords.install()

    @Before fun plainAmounts() {
        Money.configure(JSONObject().put("currency", "USD").put("dateFormat", "iso")
            .put("numberFormat", JSONObject().put("decimal", ".").put("group", ",").put("symbol", "none")))
    }

    @After fun resetFormat() { Money.configure(JSONObject().put("currency", "SAR")) }

    private fun monthly(amount: Long, from: String, snoozed: String? = null) = JSONObject().put("goal_type", "NEED").put("goal_cadence", 1)
        .put("goal_cadence_frequency", 1).put("goal_needs_whole_amount", true).put("goal_target", amount * 10).put("goal_creation_month", "$from-01")
        .apply { if (snoozed != null) put("goal_snoozed_at", snoozed) }

    private fun change(from: String, amount: Long, goal: JSONObject? = monthly(amount, from)) =
        JSONObject().put("from", from).put("target", amount).apply { if (goal != null) put("goal", goal) }

    /** Rent: $1,500.00 a month from October 2026, $1,650.00 from January, $1,700.00 from July. */
    private fun rent(vararg changes: JSONObject = arrayOf(change("2027-01", 165000), change("2027-07", 170000))) =
        JSONObject().put("id", "rent").put("name", "Rent").put("group", "Bills").put("target", 150000).put("goal", monthly(150000, "2026-10"))
            .put("targetChanges", JSONArray(changes.toList()))

    /**
     * [category]'s changes as the editor reads them, from its row (`targetVersions`). The lists here are
     * well formed and in month order, so the engine's list is the stored one.
     */
    private fun versions(category: JSONObject) = TargetChanges.of(JSONObject().put("targetVersions", category.getJSONArray("targetChanges")))

    private fun row(available: Long, assigned: Long = 0, needed: Long = 0, change: TargetChange? = null) = JSONObject().put("id", "rent")
        .put("available", available).put("assigned", assigned).put("activity", 0).put("needed", needed).put("carried", 0)
        .apply { if (change != null) put("targetChange", JSONObject().put("from", change.from).put("target", change.target).put("goal", change.goal ?: JSONObject.NULL)) }

    @Test fun onlyAnOrdinaryTargetHasChanges() {
        // Removed by an older app: no goal and 0, its changes left behind.
        assertFalse(TargetChanges.ordinary(JSONObject().put("id", "a").put("target", 0)))
        assertFalse(TargetChanges.ordinary(JSONObject().put("id", "b").put("target", 0).put("goal", JSONObject().put("goal_type", "LOAN"))))
        // A card payment category's target of any kind.
        assertFalse(TargetChanges.ordinary(JSONObject().put("target", 30000).put("paymentAccountId", "visa").put("goal", monthly(30000, "2026-01"))))
        // A goal of no amount is still a target.
        assertTrue(TargetChanges.ordinary(JSONObject().put("target", 0).put("goal", JSONObject().put("goal_type", "MF"))))
        // A plain amount with no goal is an ordinary target.
        assertTrue(TargetChanges.ordinary(JSONObject().put("target", 5000)))
    }

    @Test fun theMonthsRowSaysWhichVersionItsFiguresComeFrom() {
        val c = rent()
        val january = versions(c).first()
        val shown = TargetChanges.inMonth(c, row(0, change = january))
        assertEquals(165000L, shown.optLong("target"))
        assertEquals("2027-01-01", shown.getJSONObject("goal").getString("goal_creation_month"))
        // The category itself is left as it was, and a month with the base is the category.
        assertEquals(150000L, c.optLong("target"))
        val december = row(0)
        assertSame(c, TargetChanges.inMonth(c, december))
        assertSame(c, TargetChanges.inMonth(c, null))
        // A change without a goal has none in its month.
        assertFalse(TargetChanges.inMonth(c, row(0, change = TargetChange("2027-01", 165000, null))).has("goal"))
    }

    @Test fun aChangeSnoozedInItsMonthIsSnoozedThereAndOnItsRow() {
        val snoozed = TargetChange("2027-01", 165000, monthly(165000, "2027-01", snoozed = "2027-01-01"))
        val c = rent(change("2027-01", 165000, snoozed.goal))
        // The engine's row says the month's version is snoozed (domain.rs `CategorySummary.snoozed`).
        val january = row(0, change = snoozed).put("snoozed", true).put("hasTarget", true)
        val state = CategoryStatuses.of(january)
        assertTrue(state.snoozed)
        assertEquals(0L, state.needed)
        assertNull(state.progress)
        // December has the base, which isn't snoozed: its row doesn't say so.
        assertFalse(CategoryStatuses.of(row(0, needed = 150000)).snoozed)
        val model = buildBudgetModel(JSONObject().put("currency", "USD").put("categories", JSONArray().put(c)),
            JSONObject().put("categories", JSONArray().put(january)), "2027-01")
        val line = model.groups.flatMap { it.rows }.single()
        assertTrue(line.snoozed)
        assertEquals("Snoozed", line.detail)
    }

    @Test fun addingAndRemovingAChangeSendTheEnginesActions() {
        // The editor's form, which carries the change's month: the engine builds the goal (target_changes/form.rs).
        val form = JSONObject().put("amount", 165000).put("month", "2026-12").put("from", "2027-01").put("newChange", true)
        val set = TargetChanges.setAction("rent", form).getJSONObject("action")
        assertEquals(setOf("type", "categoryId", "form"), set.keys().asSequence().toSet())
        assertEquals("setTargetChange", set.getString("type"))
        assertEquals("rent", set.getString("categoryId"))
        assertSame(form, set.getJSONObject("form"))
        val remove = TargetChanges.removeAction("rent", "2027-07").getJSONObject("action")
        assertEquals(JSONObject().put("type", "removeTargetChange").put("categoryId", "rent").put("from", "2027-07").toString(), remove.toString())
    }

    @Test fun aTargetChangeIsGuardedByItsCategoryAlone() {
        val before = JSONObject().put("categories", JSONArray().put(rent()).put(JSONObject().put("id", "food").put("target", 0)))
        val guard = BudgetEditGuard.command(before, "b", "workflow", TargetChanges.removeAction("rent", "2027-07"))
        // Another category changed meanwhile: still this change's to make.
        val other = JSONObject(before.toString()).also { it.getJSONArray("categories").getJSONObject(1).put("target", 5000) }
        guard.verify(other, "b")
        // This category changed meanwhile: refused.
        val same = JSONObject(before.toString()).also { it.getJSONArray("categories").getJSONObject(0).put("target", 1) }
        assertTrue(runCatching { guard.verify(same, "b") }.isFailure)
    }

    @Test fun theTargetFormsTourStopsAtItsChangesWhenTheyreOnTheForm() {
        val engine = listOf("behavior", "amount", "repeat", "due", "changes").map { TourStop(it, formTarget(FormTours.TARGET, it), "Words for $it") }
        val form = mapOf("target:amount" to Area(40f, 150f, 1040f, 300f), "target:behavior" to Area(40f, 320f, 1040f, 800f),
            "target:repeat" to Area(40f, 820f, 1040f, 900f))
        // The Changes ahead card, or a new change's From field, under the fields: the tour ends there.
        assertEquals("target:changes", formTarget(FormTours.TARGET, app.urbudget.nativeapp.ui.TARGET_CHANGES_STOP))
        assertEquals(listOf("amount", "behavior", "repeat", "changes"), formStops(engine, form + ("target:changes" to Area(40f, 1000f, 1040f, 1300f))).map { it.name })
        // Not drawn (a linked loan goal, a target not saved yet): no stop.
        assertEquals(listOf("amount", "behavior", "repeat"), formStops(engine, form).map { it.name })
    }

    /**
     * shared/fixtures/target-changes.json, the engine's own replay (target_changes/tests.rs): each case's
     * category read through the app's model month by month. The engine's list (`versions`, the row's
     * `targetVersions`) gives the change the engine names on each month's row, malformed, untyped and loan
     * entries alike; and a row as the engine sends it (its `targetChange`, `needed`, funding and indicator)
     * gives the target the app shows.
     */
    @Test fun theSharedFixtureReadsMonthByMonthAsTheEngineHasIt() {
        val fixture = JSONObject(java.io.File("../../shared/fixtures/target-changes.json").readText())
        val cases = fixture.getJSONArray("cases")
        assertEquals(9, cases.length())
        for (i in 0 until cases.length()) {
            val case = cases.getJSONObject(i)
            val name = case.getString("name")
            val category = case.getJSONObject("budget").getJSONArray("categories").let { list ->
                (0 until list.length()).map(list::getJSONObject).single { it.getString("id") == case.getString("categoryId") }
            }
            val expected = case.getJSONObject("expected")
            val listed = TargetChanges.of(JSONObject().put("targetVersions", case.getJSONArray("versions")))
            for (month in expected.keys()) {
                val e = expected.getJSONObject(month)
                val at = "$name $month"
                val from = if (e.isNull("from")) null else e.getString("from")
                val change = listed.lastOrNull { it.from <= month }
                assertEquals("$at: from", from, change?.from)
                // The row as the engine sends it: the change in effect, its goal starting in its month.
                val row = JSONObject().put("id", category.getString("id")).put("needed", e.getLong("needed"))
                    .put("targetFundingFunded", e.getLong("funded")).put("availableIndicator", e.getString("indicator"))
                    .apply { change?.let { c -> put("targetChange", JSONObject().put("from", c.from).put("target", c.target)
                        .apply { c.goal?.let { put("goal", JSONObject(it.toString()).put("goal_creation_month", "${c.from}-01")) } }) } }
                assertEquals("$at: from on the row", from, TargetChanges.inRow(row)?.from)
                assertEquals("$at: target", e.getLong("target"), TargetChanges.inMonth(category, row).optLong("target"))
            }
            // The editor opened on December, the fixture's month, lists ahead the changes the engine's later rows name.
            val named = expected.keys().asSequence().map(expected::getJSONObject).filter { !it.isNull("from") }.map { it.getString("from") }.toSortedSet().toList()
            assertEquals("$name: ahead", named, listed.filter { it.from > fixture.getString("asOfMonth") }.map { it.from })
        }
    }
}
