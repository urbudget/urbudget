package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.buildBudgetModel
import app.urbudget.nativeapp.ui.targetChangeSummary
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
import java.time.YearMonth

/** Request 59: a target that changes from a later month, as the Android app reads, checks and sends it. */
class TargetChangesTest {
    @Before fun english() = EnglishWords.install()

    @Before fun plainAmounts() {
        Money.configure(JSONObject().put("currency", "USD").put("dateFormat", "iso")
            .put("numberFormat", JSONObject().put("decimal", ".").put("group", ",").put("symbol", "none")))
    }

    @After fun resetFormat() { Money.configure(JSONObject().put("currency", "SAR")) }

    private val today = YearMonth.parse("2026-12")

    private fun monthly(amount: Long, from: String, snoozed: String? = null) = JSONObject().put("goal_type", "NEED").put("goal_cadence", 1)
        .put("goal_cadence_frequency", 1).put("goal_needs_whole_amount", true).put("goal_target", amount * 10).put("goal_creation_month", "$from-01")
        .apply { if (snoozed != null) put("goal_snoozed_at", snoozed) }

    private fun change(from: String, amount: Long, goal: JSONObject? = monthly(amount, from)) =
        JSONObject().put("from", from).put("target", amount).apply { if (goal != null) put("goal", goal) }

    /** Rent: $1,500.00 a month from October 2026, $1,650.00 from January, $1,700.00 from July. */
    private fun rent(vararg changes: JSONObject = arrayOf(change("2027-07", 170000), change("2027-01", 165000))) =
        JSONObject().put("id", "rent").put("name", "Rent").put("group", "Bills").put("target", 150000).put("goal", monthly(150000, "2026-10"))
            .put("targetChanges", JSONArray(changes.toList()))

    private fun row(available: Long, assigned: Long = 0, needed: Long = 0, change: TargetChange? = null) = JSONObject().put("id", "rent")
        .put("available", available).put("assigned", assigned).put("activity", 0).put("needed", needed).put("carried", 0)
        .apply { if (change != null) put("targetChange", JSONObject().put("from", change.from).put("target", change.target).put("goal", change.goal ?: JSONObject.NULL)) }

    @Test fun changesReadInMonthOrderAndTheMonthsVersionIsTheLastOneStarted() {
        val c = rent()
        assertEquals(listOf("2027-01" to 165000L, "2027-07" to 170000L), TargetChanges.of(c).map { it.from to it.target })
        assertNull(TargetChanges.inEffect(c, "2026-12"))
        assertEquals("2027-01", TargetChanges.inEffect(c, "2027-01")!!.from)
        assertEquals("2027-01", TargetChanges.inEffect(c, "2027-06")!!.from)
        assertEquals("2027-07", TargetChanges.inEffect(c, "2028-02")!!.from)
        assertEquals(listOf("2027-07"), TargetChanges.after(c, "2027-01").map { it.from })
        assertEquals(listOf("2027-01", "2027-07"), TargetChanges.after(c, "2026-12").map { it.from })
    }

    @Test fun aMalformedChangeIsLeftOutOnItsOwnAndTheRestApply() {
        val c = rent(change("2027-13", 1000), change("2027-1", 1000), change("2027-02-01", 1000), change("2027-03", -5),
            JSONObject().put("from", "2027-04"), change("2027-05", 1000, JSONObject().put("goal_type", "WISH")),
            change("2027-06", 160000), change("2027-06", 999), change("2027-08", 180000, null), JSONObject().put("from", "2027-09").put("target", 1000).put("goal", "NEED"),
            change("2027-10", 1000, JSONObject().put("goal_type", "LOAN")), JSONObject().put("from", "2027-11").put("target", 1000.5),
            JSONObject().put("from", "2027-12").put("target", 1_000_000_000_001L), change("2028-01", 20000, JSONObject().put("goal_creation_month", "2028-01-01")))
        assertEquals(listOf("2027-06" to 160000L, "2027-08" to 180000L, "2028-01" to 20000L), TargetChanges.of(c).map { it.from to it.target })
        // A change without a goal is a plain amount each month, as a category without one is.
        assertNull(TargetChanges.of(c)[1].goal)
    }

    @Test fun changesAreIgnoredAsAWholeWithoutAnOrdinaryTarget() {
        val changes = JSONArray().put(change("2027-01", 165000))
        // Removed by an older app: no goal and 0, its changes left behind.
        val removed = JSONObject().put("id", "a").put("target", 0).put("targetChanges", changes)
        assertFalse(TargetChanges.ordinary(removed))
        assertEquals(emptyList<TargetChange>(), TargetChanges.of(removed))
        val loan = JSONObject().put("id", "b").put("target", 0).put("goal", JSONObject().put("goal_type", "LOAN")).put("targetChanges", changes)
        assertEquals(emptyList<TargetChange>(), TargetChanges.of(loan))
        val card = JSONObject().put("id", "c").put("target", 30000).put("paymentAccountId", "visa").put("goal", JSONObject().put("goal_type", "DEBT")).put("targetChanges", changes)
        assertEquals(emptyList<TargetChange>(), TargetChanges.of(card))
        // A card payment category's target of any kind.
        assertFalse(TargetChanges.ordinary(JSONObject().put("target", 30000).put("paymentAccountId", "visa").put("goal", monthly(30000, "2026-01"))))
        // A goal of no amount is still a target.
        assertTrue(TargetChanges.ordinary(JSONObject().put("target", 0).put("goal", JSONObject().put("goal_type", "MF"))))
        // A plain amount with no goal is an ordinary target.
        assertTrue(TargetChanges.ordinary(JSONObject().put("target", 5000)))
    }

    @Test fun theMonthsRowSaysWhichVersionItsFiguresComeFrom() {
        val c = rent()
        val january = TargetChanges.of(c).first()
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

    @Test fun overfundedAndTheAmountFollowTheMonthsVersion() {
        val c = rent()
        val january = TargetChanges.of(c).first()
        // $1,600.00 is over December's $1,500.00 but short of January's $1,650.00.
        assertTrue(EffectiveTargets.overfunded(c, row(160000, assigned = 160000)))
        assertFalse(EffectiveTargets.overfunded(c, row(160000, assigned = 160000, change = january)))
        assertEquals(150000L, EffectiveTargets.amount(c, row(0)))
        assertEquals(165000L, EffectiveTargets.amount(c, row(0, change = january)))
    }

    @Test fun aChangeSnoozedInItsMonthIsSnoozedThereAndOnItsRow() {
        val snoozed = TargetChange("2027-01", 165000, monthly(165000, "2027-01", snoozed = "2027-01-01"))
        val c = rent(change("2027-01", 165000, snoozed.goal))
        val january = row(0, change = snoozed)
        val state = CategoryStatuses.of(c, january, "2027-01")
        assertTrue(state.snoozed)
        assertEquals(0L, state.needed)
        assertNull(state.progress)
        // December has the base, which isn't snoozed.
        assertFalse(CategoryStatuses.of(c, row(0, needed = 150000), "2026-12").snoozed)
        val model = buildBudgetModel(JSONObject().put("currency", "USD").put("categories", JSONArray().put(c)),
            JSONObject().put("categories", JSONArray().put(january)), "2027-01")
        val line = model.groups.flatMap { it.rows }.single()
        assertTrue(line.snoozed)
        assertEquals("Snoozed", line.detail)
    }

    @Test fun aBalanceChangeAsksForNothingThisMonth() {
        val balance = TargetChange("2027-01", 300000, JSONObject().put("goal_type", "TB").put("goal_target", 3000000))
        val c = rent(change("2027-01", 300000, balance.goal))
        val state = CategoryStatuses.of(c, row(100000, needed = 0, change = balance).put("targetFundingRequired", 300000).put("targetFundingFunded", 100000), "2027-01")
        assertEquals(200000L, state.eventually)
        assertEquals(0L, state.needed)
    }

    @Test fun aNewChangesMonthIsAfterTheMonthShownThisMonthAndTheBasesStart() {
        val c = rent()
        // Opened on December, this month: after it, and January has a change already, so February.
        assertEquals(YearMonth.parse("2026-12"), TargetChanges.floor(c, "2026-12", today))
        assertEquals(YearMonth.parse("2027-02"), TargetChanges.firstFree(c, "2026-12", today))
        assertEquals(YearMonth.parse("2027-01"), TargetChanges.firstFree(rent(change("2027-07", 170000)), "2026-12", today))
        // Opened on a later month: the month after it.
        assertEquals(YearMonth.parse("2027-04"), TargetChanges.firstFree(c, "2027-03", today))
        // Opened on an earlier month: after this one still.
        assertEquals(YearMonth.parse("2026-12"), TargetChanges.floor(c, "2026-10", today))
        // A base that starts later: after its start.
        val later = rent().put("goal", monthly(150000, "2027-05"))
        assertEquals(YearMonth.parse("2027-06"), TargetChanges.firstFree(later, "2026-12", today))

        // The editor refuses a month not after the one shown, and one that has a change (the engine would replace it).
        assertEquals("Choose a month after December 2026.", TargetChanges.refusal(c, "2026-12", "2026-12"))
        assertEquals("Choose a month after December 2026.", TargetChanges.refusal(c, "2026-12", "2026-08"))
        assertEquals("Choose a month after December 2026.", TargetChanges.refusal(c, "2026-12", "not a month"))
        assertEquals("Choose a month after March 2027.", TargetChanges.refusal(c, "2027-03", "2027-02"))
        assertEquals("There's already a change from January 2027.", TargetChanges.refusal(c, "2026-12", "2027-01"))
        assertNull(TargetChanges.refusal(c, "2026-12", "2027-02"))
        assertNull(TargetChanges.refusal(c, "2027-03", "2027-04"))
        // This month or the base's start, from a month shown before them, is the engine's to refuse, in its words.
        assertNull(TargetChanges.refusal(c, "2026-10", "2026-12"))
        assertNull(TargetChanges.refusal(later, "2026-12", "2027-05"))
    }

    @Test fun addingAndRemovingAChangeSendTheEnginesActions() {
        val goal = monthly(165000, "2027-01")
        val set = TargetChanges.setAction("rent", "2027-01", 165000, goal).getJSONObject("action")
        assertEquals("setTargetChange", set.getString("type"))
        assertEquals("rent", set.getString("categoryId"))
        assertEquals("2027-01", set.getString("from"))
        assertEquals(165000L, set.getLong("target"))
        assertEquals("NEED", set.getJSONObject("goal").getString("goal_type"))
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

    @Test fun removingTheWholeTargetTakesItsChangesWithIt() {
        val record = TargetChanges.withoutTarget(rent())
        assertEquals(0L, record.getLong("target"))
        assertFalse(record.has("goal"))
        assertFalse(record.has("targetChanges"))
        assertEquals("rent", record.getString("id"))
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

    @Test fun aChangeAheadReadsAsTheTargetsUsualSummary() {
        val c = rent()
        assertEquals("Set aside each month", targetChangeSummary(TargetChanges.of(c).first()))
        assertEquals("Set aside", targetChangeSummary(TargetChange("2027-02", 5000, null)))
        val refill = monthly(20000, "2027-02").put("goal_needs_whole_amount", false).put("goal_cadence", 2).put("goal_cadence_frequency", 2)
        assertEquals("Refill up to every 2 weeks", targetChangeSummary(TargetChange("2027-02", 20000, refill)))
    }

    /**
     * shared/fixtures/target-changes.json, the engine's own replay (target_changes/tests.rs): each case's
     * category read through the app's model month by month. The stored list gives the change the engine
     * names on the row, malformed, untyped and loan entries alike; and a row as the engine sends it (its
     * `targetChange`, `needed`, funding and indicator) gives the target and status the app shows.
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
            for (month in expected.keys()) {
                val e = expected.getJSONObject(month)
                val at = "$name $month"
                val from = if (e.isNull("from")) null else e.getString("from")
                val change = TargetChanges.inEffect(category, month)
                assertEquals("$at: from", from, change?.from)
                // The row as the engine sends it: the change in effect, its goal starting in its month.
                val row = JSONObject().put("id", category.getString("id")).put("needed", e.getLong("needed"))
                    .put("targetFundingFunded", e.getLong("funded")).put("availableIndicator", e.getString("indicator"))
                    .apply { change?.let { c -> put("targetChange", JSONObject().put("from", c.from).put("target", c.target)
                        .apply { c.goal?.let { put("goal", JSONObject(it.toString()).put("goal_creation_month", "${c.from}-01")) } }) } }
                assertEquals("$at: from on the row", from, TargetChanges.inRow(row)?.from)
                assertEquals("$at: target", e.getLong("target"), TargetChanges.inMonth(category, row).optLong("target"))
                assertEquals("$at: amount", e.getLong("target"), EffectiveTargets.amount(category, row))
                val status = CategoryStatuses.of(category, row, month)
                assertEquals("$at: snoozed", e.getString("indicator") == "snoozed", status.snoozed)
                assertEquals("$at: needed", e.getLong("needed"), status.needed)
                assertEquals("$at: has a target", e.getLong("target") > 0, EffectiveTargets.has(category, row))
            }
            // The editor opened on December, the fixture's month, lists ahead the changes the engine's later rows name.
            val named = expected.keys().asSequence().map(expected::getJSONObject).filter { !it.isNull("from") }.map { it.getString("from") }.toSortedSet().toList()
            assertEquals("$name: ahead", named, TargetChanges.after(category, fixture.getString("asOfMonth")).map { it.from })
        }
    }
}
