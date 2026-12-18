package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.buildBudgetModel
import app.urbudget.nativeapp.ui.targetChangeSummary
import app.urbudget.nativeapp.ui.withTargetChangesStop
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
            change("2027-06", 160000), change("2027-06", 999), change("2027-08", 180000, null), JSONObject().put("from", "2027-09").put("target", 1000).put("goal", "NEED"))
        assertEquals(listOf("2027-06" to 160000L, "2027-08" to 180000L), TargetChanges.of(c).map { it.from to it.target })
        // A change without a goal is a plain amount each month, as a category without one is.
        assertNull(TargetChanges.of(c).last().goal)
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

        assertEquals("Choose a month after December 2026.", TargetChanges.refusal(c, "2026-12", "2026-12", today))
        assertEquals("Choose a month after December 2026.", TargetChanges.refusal(c, "2026-12", "2026-08", today))
        assertEquals("Choose a month after December 2026.", TargetChanges.refusal(c, "2026-12", "not a month", today))
        assertEquals("Choose a month after March 2027.", TargetChanges.refusal(c, "2027-03", "2027-02", today))
        assertEquals("Choose a month after May 2027.", TargetChanges.refusal(later, "2026-12", "2027-05", today))
        assertEquals("There's already a change from January 2027.", TargetChanges.refusal(c, "2026-12", "2027-01", today))
        assertNull(TargetChanges.refusal(c, "2026-12", "2027-02", today))
        assertNull(TargetChanges.refusal(c, "2027-03", "2027-04", today))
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

    @Test fun theTargetFormsTourStopsAtItsChanges() {
        val engine = listOf("behavior", "amount", "repeat", "due").map { TourStop(it, formTarget(FormTours.TARGET, it), "Words for $it") }
        val tour = withTargetChangesStop(FormTours.TARGET, engine)
        assertEquals(engine, tour.dropLast(1))
        assertEquals(TourStop("changes", "target:changes", "A change sets the target from its month on, and earlier months keep the target they had. " +
            "An older UrBudget shows the earlier target in these months."), tour.last())
        // An engine with a stop of its own there keeps its words; no tour, or another form's, is left as it is.
        val own = engine + TourStop("changes", "target:changes", "The engine's")
        assertEquals(own, withTargetChangesStop(FormTours.TARGET, own))
        assertEquals(emptyList<TourStop>(), withTargetChangesStop(FormTours.TARGET, emptyList()))
        assertEquals(engine, withTargetChangesStop(FormTours.ACCOUNT, engine))
    }

    @Test fun aChangeAheadReadsAsTheTargetsUsualSummary() {
        val c = rent()
        assertEquals("Set aside each month", targetChangeSummary(TargetChanges.of(c).first()))
        assertEquals("Set aside", targetChangeSummary(TargetChange("2027-02", 5000, null)))
        val refill = monthly(20000, "2027-02").put("goal_needs_whole_amount", false).put("goal_cadence", 2).put("goal_cadence_frequency", 2)
        assertEquals("Refill up to every 2 weeks", targetChangeSummary(TargetChange("2027-02", 20000, refill)))
    }
}
