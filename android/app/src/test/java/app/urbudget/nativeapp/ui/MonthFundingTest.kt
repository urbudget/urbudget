package app.urbudget.nativeapp.ui

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * Request 68: Unassigned's Targets card shows the engine's count of the month's targets (its own tests
 * check how it counts them), and each Quick assign option says what it would do.
 */
class MonthFundingTest {
    /** The engine's `monthFunding` as the month's summary carries it (domain.rs `MonthFunding`). */
    private fun summary(required: Long, funded: Long, targets: Int, met: Int, needed: Long) = JSONObject().put("monthFunding", JSONObject()
        .put("required", required).put("funded", funded).put("targets", targets).put("met", met).put("needed", needed)
        .put("overspent", 5000).put("overspentCount", 1).put("extra", 30000).put("extraCount", 1).put("monthTargets", 150000).put("percent", 73))

    @Test fun theCardShowsTheEnginesFigures() {
        val f = monthFunding(summary(150000, 110000, 3, 2, 40000).apply {
            getJSONObject("monthFunding").put("expectedIncome", 140000).put("leftAfterTargets", -10000)
        })
        assertEquals(MonthFunding(150000, 110000, 3, 2, 40000, 5000, 1, 30000, 1, 150000, 73, 140000, -10000), f)
        // No expected income: nothing to compare the targets with.
        val none = monthFunding(summary(0, 0, 0, 0, 0).apply { getJSONObject("monthFunding").put("expectedIncome", JSONObject.NULL) })
        assertEquals(null to null, none.expectedIncome to none.leftAfterTargets)
    }

    @Test fun anOptionSaysWhetherItsWorkedOutAndWhatItWouldDo() {
        fun effect(net: Long, count: Int) = JSONObject().put("net", net).put("count", count)
        // The engine's `autoAssignOptions`: each option's effect, null for one that can't run.
        val options = JSONObject().put("averageSpent", effect(0, 0)).put("resetAvailable", effect(0, 2))
            .put("reduceOverfunding", effect(-35000, 1)).put("underfunded", JSONObject.NULL)
        assertEquals(QuickEffect.Pending, quickEffect(null, "averageSpent", failed = false))
        assertEquals(QuickEffect.Failed, quickEffect(null, "averageSpent", failed = true))
        assertEquals(QuickEffect.None, quickEffect(options, "averageSpent", failed = false))
        // Changes that net to nothing still change categories (H-16).
        assertEquals(QuickEffect.Moves(0), quickEffect(options, "resetAvailable", failed = false))
        assertEquals(QuickEffect.Moves(-35000), quickEffect(options, "reduceOverfunding", failed = false))
        assertEquals(QuickEffect.Failed, quickEffect(options, "underfunded", failed = false))
    }

    /** As FundingTests.swift testUnassignedSaysHowFarItGoes. */
    @Test fun unassignedSaysHowFarItGoes() {
        fun of(unassigned: Long, needed: Long, targets: Int, covers: Long?) = UnassignedStanding.of(unassigned, needed, targets, covers)
        assertEquals(UnassignedStanding.Over, of(-25000, 144800, 10, 0))
        assertEquals(UnassignedStanding.AllAssigned, of(0, 144800, 10, 0))
        assertEquals("Nothing needs it", UnassignedStanding.Ready, of(60000, 0, 10, 0))
        assertEquals("Not worked out yet", UnassignedStanding.Ready, of(60000, 144800, 10, null))
        assertEquals("Held for later months", UnassignedStanding.Ready, of(60000, 144800, 10, 0))
        assertEquals("Only overspending, no targets", UnassignedStanding.Ready, of(60000, 6800, 0, 6800))
        assertEquals(UnassignedStanding.Part(60000, 144800), of(60000, 144800, 10, 60000))
        assertEquals(UnassignedStanding.Enough(0), of(144800, 144800, 10, 144800))
        assertEquals(UnassignedStanding.Enough(689164), of(833964, 144800, 10, 144800))
    }

    @Test fun fundTargetsCoversWhatTheEngineSaysItAssigns() {
        assertEquals(null, fundCovers(QuickEffect.Pending))
        assertEquals(null, fundCovers(QuickEffect.Failed))
        assertEquals(0L, fundCovers(QuickEffect.None))
        assertEquals("It only moves money between categories", 0L, fundCovers(QuickEffect.Moves(-500)))
        assertEquals(144800L, fundCovers(QuickEffect.Moves(144800)))
    }
}
