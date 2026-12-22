package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.buildBudgetModel
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test

class CategoryStatusTest {
    @Before fun english() = EnglishWords.install()
    private val month = "2026-10"
    private fun category(target: Long = 0, goal: JSONObject? = null) = JSONObject().put("id", "c").put("name", "Rent").put("target", target).apply { if (goal != null) put("goal", goal) }
    /** A row as the engine sends it (domain.rs `CategorySummary`): what it still needs, and the pill's state when it says one. */
    private fun summary(available: Long, assigned: Long = 0, activity: Long = 0, needed: Long = 0, required: Long = 0, funded: Long = 0, status: String? = null) =
        JSONObject().put("id", "c").put("available", available).put("assigned", assigned).put("activity", activity).put("needed", needed)
            .put("stillNeeded", needed).put("targetFundingRequired", required).put("targetFundingFunded", funded).put("carried", 0).put("status", status)

    @Test fun theRowsStateIsTheEngines() {
        val state = CategoryStatuses.of(summary(-300, needed = 6000, status = "credit").put("stillNeeded", 6300)
            .put("eventually", 2000).put("availableIndicator", "credit"))
        assertEquals(listOf("credit", 6300L, 2000L, true), listOf(state.status, state.needed, state.eventually, state.credit))
        // No row (a category the month doesn't list): nothing to say.
        assertEquals(listOf("zero", 0L, 0L), CategoryStatuses.of(null).let { listOf(it.status, it.needed, it.eventually) })
    }

    @Test fun progressIsTheEngines() {
        assertEquals(25, CategoryStatuses.of(summary(2000, assigned = 2000, needed = 6000, required = 8000, funded = 2000).put("targetProgress", 25)).progress)
        assertEquals(100, CategoryStatuses.of(summary(8000, assigned = 8000, required = 8000, funded = 8000).put("targetProgress", 100)).progress)
        assertNull(CategoryStatuses.of(summary(10)).progress)
    }

    /** The engine words the row's target (domain.rs `TargetLine`); the app writes its amount and date its own way. */
    @Test fun theTargetLineIsTheEnginesWithTheAmountAndDateWrittenHere() {
        fun line(kind: String, text: String, amount: Long? = null, date: String? = null) = summary(0).put("targetLine",
            JSONObject().put("kind", kind).put("text", text).put("amount", amount ?: JSONObject.NULL).put("date", date ?: JSONObject.NULL))
        val short = CategoryStatuses.line(line("needed", "{amount} more needed by the 31st", 6000))!!
        assertEquals(listOf("needed", 6000L), listOf(short.kind, short.amount))
        assertEquals("<6000> more needed by the 31st", short.text({ "<$it>" }, false))
        val dated = CategoryStatuses.line(line("needed", "{amount} needed by {date}", 6000, "2026-11-01"))!!
        assertEquals("<6000> needed by November 1st", dated.text({ "<$it>" }, true))
        assertEquals("<6000> needed by 1 November", dated.text({ "<$it>" }, false))
        assertEquals("Funded", CategoryStatuses.line(line("funded", "Funded"))!!.text({ "" }, false))
        assertNull("No target, nothing to say", CategoryStatuses.line(summary(0)))
        assertNull(CategoryStatuses.line(null))
    }

    @Test fun snoozedTargetsAskOnlyForCommitments() {
        // The engine's row for a snoozed target: it asks nothing and has no period this month.
        val state = CategoryStatuses.of(summary(0).put("availableIndicator", "snoozed").put("snoozed", true))
        assertEquals(true, state.snoozed)
        assertEquals("zero", state.status)
        assertEquals("snoozed", state.indicator)
        assertNull(state.progress)
    }

    @Test fun onTrackIsNotCompletedAndARealBillTakesPriority() {
        val s = summary(2500, assigned = 2500, required = 2500, funded = 2500)
            .put("targetProgress", 25).put("availableIndicator", "progress")
        val state = CategoryStatuses.of(s)
        assertEquals(25, state.progress)
        // A bill still to come: the engine's Needed is what it takes beyond what's available.
        s.put("availableIndicator", "scheduled").put("upcoming", 3000).put("needed", 500).put("stillNeeded", 500).put("status", "underfunded")
        val short = CategoryStatuses.of(s)
        assertEquals("scheduled", short.indicator)
        assertEquals(500L, short.needed)
        assertEquals(25, short.progress)
    }

    @Test fun compactRowsCanHideTargetTextButRetainProgressAndWarnings() {
        val c = category(10000, JSONObject().put("goal_type", "TBD")).put("id", "save").put("name", "Savings").put("group", "Home")
        val s = summary(2500, assigned = 2500).put("id", "save").put("targetProgress", 25).put("availableIndicator", "progress")
            .put("hasTarget", true).put("targetLine", JSONObject().put("kind", "onTrack").put("text", "On track"))
        fun row() = buildBudgetModel(
            JSONObject().put("currency", "USD").put("categories", JSONArray().put(c)),
            JSONObject().put("categories", JSONArray().put(s)), month
        ).groups.flatMap { it.rows }.single()
        val partial = row()
        assertEquals("On track", partial.detail)
        assertEquals(25, partial.progress)
        assertEquals(true, partial.needs)
        s.put("available", -300).put("availableIndicator", "cash").put("status", "negative")
        val overspent = row()
        assertEquals("Overspent", overspent.detail)
        assertEquals(false, overspent.needs)
        assertEquals("cash", overspent.indicator)
    }

    @Test fun aSnoozedRowSaysSoEvenWithWhatsNeededHidden() {
        val c = category(8000, JSONObject().put("goal_type", "NEED").put("goal_snoozed_at", "2026-10-01"))
        val s = summary(0).put("availableIndicator", "snoozed").put("snoozed", true).put("hasTarget", true)
        val row = buildBudgetModel(JSONObject().put("currency", "USD").put("categories", JSONArray().put(c)),
            JSONObject().put("categories", JSONArray().put(s)), month).groups.flatMap { it.rows }.single()
        assertEquals("Snoozed", row.detail)
        // Not a target's words: Settings' "Show what's needed" leaves it showing.
        assertEquals(false, row.needs)
    }
}
