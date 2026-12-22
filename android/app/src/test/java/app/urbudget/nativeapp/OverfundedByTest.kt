package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.CategoryRowModel
import app.urbudget.nativeapp.ui.buildBudgetModel
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/**
 * Request 69: what a category holds beyond what its target needs, which Reduce overfunding would
 * return: the engine's `removableSurplus`. The Overfunded view counts by it, and a budget row with a
 * target of its own says it under its name in the engine's words (`targetLine`).
 */
class OverfundedByTest {
    private val month = "2026-10"

    @Before fun english() = EnglishWords.install()

    @Before fun plainAmounts() {
        Money.configure(JSONObject().put("currency", "USD").put("dateFormat", "iso")
            .put("numberFormat", JSONObject().put("decimal", ".").put("group", ",").put("symbol", "none")))
    }

    @After fun resetFormat() { Money.configure(JSONObject().put("currency", "SAR")) }

    private fun category(target: Long, goal: JSONObject? = null) =
        JSONObject().put("id", "c").put("name", "Rent").put("group", "Home").put("target", target).apply { if (goal != null) put("goal", goal) }

    /**
     * A month's row as the engine sends it: a target active this month has its period, what it asks and
     * what's funded of that ([funded]: this month's assignment, or for a balance what's available of it).
     */
    private fun row(assigned: Long, available: Long, required: Long? = null, funded: Long = minOf(assigned, required ?: 0)) = JSONObject().put("id", "c")
        .put("assigned", assigned).put("available", available).put("activity", available - assigned).put("carried", 0).put("needed", 0)
        .apply { if (required != null) put("targetFundingRequired", required).put("targetFundingFunded", funded).put("targetPeriod", JSONObject().put("funded", funded).put("total", required)) }

    /** The row's target sentence as the engine words it (funding/row_words.rs): what Reduce overfunding would return. */
    private fun JSONObject.moreThanNeeded(amount: Long) = put("hasTarget", true)
        .put("targetLine", JSONObject().put("kind", "moreThanNeeded").put("text", "{amount} more than needed").put("amount", amount))

    private fun shown(category: JSONObject, total: JSONObject): CategoryRowModel =
        buildBudgetModel(JSONObject().put("currency", "USD").put("categories", JSONArray().put(category)),
            JSONObject().put("categories", JSONArray().put(total)), month).groups.flatMap { it.rows }.single()

    @Test fun aMonthlyTargetFundedBeyondItsAmountHoldsTheDifference() {
        val rent = category(80_000, JSONObject().put("goal_type", "MF"))
        val total = row(assigned = 100_000, available = 100_000, required = 80_000).put("removableSurplus", 20000).moreThanNeeded(20000)
        val line = shown(rent, total)
        assertTrue("the view and the label agree", line.overfunded)
        assertEquals("200.00 more than needed", line.detail)
        assertEquals(line.detail, line.spare)
        // Information, not a problem, and not what a target still needs: Settings' "Show what's needed" leaves it.
        assertEquals(app.urbudget.nativeapp.ui.Tone.Muted, line.tone)
        assertFalse(line.needs)
    }

    @Test fun exactlyFundedHoldsNothingBeyond() {
        val rent = category(80_000, JSONObject().put("goal_type", "MF"))
        val line = shown(rent, row(assigned = 80_000, available = 80_000, required = 80_000))
        assertFalse(line.overfunded)
        assertNull(line.detail)
    }

    @Test fun aBalanceTargetCountsWhatItAlreadyHolds() {
        // Save up to 500.00: 450.00 carried in and 100.00 assigned is 50.00 beyond it.
        val fund = category(50_000, JSONObject().put("goal_type", "TB"))
        val total = row(assigned = 10_000, available = 55_000, required = 50_000, funded = 50_000).put("removableSurplus", 5000).moreThanNeeded(5000)
        assertEquals("50.00 more than needed", shown(fund, total).detail)
        // Still short of the balance: nothing.
        assertFalse(shown(fund, row(assigned = 10_000, available = 40_000, required = 50_000, funded = 40_000)).overfunded)
    }

    @Test fun aLinkedLoanGoalHoldsItsRemovableSurplus() {
        val car = JSONObject().put("id", "c").put("name", "Car loan").put("group", "Home").put("target", 0).put("goal", JSONObject().put("goal_type", "LOAN"))
        // The row's removableSurplus is the linked loan's (funding.rs), as the engine writes it.
        fun linked(removable: Long) = JSONObject().put("id", "c").put("assigned", 52_500).put("available", 52_500).put("carried", 0).put("removableSurplus", removable)
            .put("effectiveTarget", JSONObject().put("amount", 45_000).put("snoozed", false).put("unmetRequired", 0).put("removableSurplus", removable))
        assertTrue(shown(car, linked(7_500)).overfunded)
        assertEquals("75.00 more than needed", shown(car, linked(7_500).moreThanNeeded(7_500)).detail)
        assertFalse(shown(car, linked(0)).overfunded)
        assertFalse("never less than nothing", shown(car, linked(-100)).overfunded)
    }

    @Test fun aCategoryWithoutATargetHasNoLabel() {
        val dining = category(0)
        val total = row(assigned = 30_000, available = 30_000)
        val line = shown(dining, total)
        assertNull(line.detail)
        assertNull(line.spare)
        assertFalse(line.overfunded)
        // A card payment without a target of its own: Reduce overfunding counts what's beyond the card's
        // debt, so the Overfunded view does, but there's no target for the row to be beyond.
        val visa = category(0).put("paymentAccountId", "visa")
        val card = row(assigned = 30_000, available = 30_000).put("targetFundingRequired", 20_000).put("removableSurplus", 10_000)
        val cardLine = shown(visa, card)
        assertTrue(cardLine.overfunded)
        assertNull(cardLine.detail)
    }

    @Test fun snoozingHidesTheNeedButKeepsTheActualSurplus() {
        // The engine gives a snoozed target no period this month: it asks for nothing. What Reduce
        // overfunding would return is still said, as the desktop says it, so the row and the view agree.
        val rent = category(80_000, JSONObject().put("goal_type", "NEED").put("goal_snoozed_at", "2026-10-01"))
        val total = row(assigned = 100_000, available = 100_000).put("removableSurplus", 20000).put("targetFundingRequired", 0)
            .put("snoozed", true).moreThanNeeded(20000)
        val line = shown(rent, total)
        assertTrue(line.overfunded)
        assertEquals("200.00 more than needed", line.detail)
        assertTrue(line.snoozed)
        // With nothing beyond it, a snoozed row says so.
        assertEquals("Snoozed", shown(rent, row(assigned = 0, available = 0).put("snoozed", true).put("hasTarget", true)).detail)
    }

    @Test fun anotherDetailComesFirst() {
        // A dated goal on track for the whole period, given more than this month asks: the engine says
        // "more than needed" over "On track", as the desktop does, and Settings' "Show what's needed" leaves it.
        val trip = category(120_000, JSONObject().put("goal_type", "TBD"))
        val total = row(assigned = 30_000, available = 30_000, required = 10_000).put("removableSurplus", 20000).put("targetProgress", 25).put("availableIndicator", "progress")
            .moreThanNeeded(20000)
        val line = shown(trip, total)
        assertEquals("200.00 more than needed", line.detail)
        assertFalse(line.needs)
        assertEquals("200.00 more than needed", line.spare)
        // Overspent says so instead.
        val rent = category(80_000, JSONObject().put("goal_type", "MF"))
        assertEquals("Overspent", shown(rent, row(assigned = 100_000, available = -2_000, required = 80_000).put("status", "negative")).detail)
    }
}
