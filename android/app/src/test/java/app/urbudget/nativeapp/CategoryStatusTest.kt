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
    private fun summary(available: Long, assigned: Long = 0, activity: Long = 0, needed: Long = 0, required: Long = 0, funded: Long = 0) =
        JSONObject().put("id", "c").put("available", available).put("assigned", assigned).put("activity", activity).put("needed", needed)
            .put("targetFundingRequired", required).put("targetFundingFunded", funded).put("carried", 0)

    @Test fun statusFollowsTheDesktopsPillRules() {
        assertEquals("positive", CategoryStatuses.of(category(), summary(500), month).status)
        assertEquals("zero", CategoryStatuses.of(category(), summary(0), month).status)
        assertEquals("negative", CategoryStatuses.of(category(), summary(-100), month).status)
        assertEquals("underfunded", CategoryStatuses.of(category(10000), summary(2000, assigned = 2000, needed = 8000, required = 10000, funded = 2000), month).status)
        assertEquals("credit", CategoryStatuses.of(category(), summary(-300).put("creditOverspending", 300), month).status)
    }

    @Test fun progressComparesFundingWithWhatTheTargetRequires() {
        assertEquals(25, CategoryStatuses.of(category(8000), summary(2000, assigned = 2000, needed = 6000, required = 8000, funded = 2000), month).progress)
        assertEquals(100, CategoryStatuses.of(category(8000), summary(8000, assigned = 8000, required = 8000, funded = 8000), month).progress)
        assertNull(CategoryStatuses.of(category(), summary(10), month).progress)
    }

    @Test fun targetWordsMatchYnab() {
        val c = category(8000)
        val short = summary(2000, assigned = 2000, needed = 6000, required = 8000, funded = 2000).put("targetDue", JSONObject().put("date", "2026-10-31").put("monthly", true))
        val words = CategoryStatuses.targetWords(c, short, CategoryStatuses.of(c, short, month), false)!!
        assertEquals(6000L, words.amount)
        assertEquals("more needed by the 31st", words.words)
        val dated = summary(0, needed = 6000, required = 6000).put("targetDue", JSONObject().put("date", "2026-11-01").put("monthly", false))
        assertEquals("needed by November 1st", CategoryStatuses.targetWords(c, dated, CategoryStatuses.of(c, dated, month), true)!!.words)
        val funded = summary(8000, assigned = 8000, required = 8000, funded = 8000)
        assertEquals("Funded", CategoryStatuses.targetWords(c, funded, CategoryStatuses.of(c, funded, month), false)!!.words)
        val spent = summary(0, assigned = 8000, activity = -8000, required = 8000, funded = 8000)
        assertEquals("Fully spent", CategoryStatuses.targetWords(c, spent, CategoryStatuses.of(c, spent, month), false)!!.words)
    }

    /** Review 6 (A6-F12): a linked loan target whose earliest installment's date has gone by is past due, not a deadline ahead. */
    @Test fun anOverdueLinkedTargetIsPastDue() {
        val c = category(8000)
        val late = summary(0, needed = 23000, required = 23000).put("targetDue", JSONObject().put("date", "2026-11-28").put("monthly", false))
            .put("effectiveTarget", JSONObject().put("amount", 23000).put("overdue", true))
        fun words(s: JSONObject, today: String = "2026-12-17") = CategoryStatuses.targetWords(c, s, CategoryStatuses.of(c, s, month), true, today)!!.words
        assertEquals("needed, past due since November 28th", words(late))
        assertEquals("needed by November 28th", words(late, today = "2026-11-20"))
        assertEquals("needed by November 28th", words(JSONObject(late.toString()).put("effectiveTarget", JSONObject().put("amount", 23000).put("overdue", false))))
    }

    @Test fun snoozedTargetsAskOnlyForCommitments() {
        val c = category(8000, JSONObject().put("goal_type", "NEED").put("goal_snoozed_at", "2026-10-01"))
        val state = CategoryStatuses.of(c, summary(0, needed = 8000, required = 8000), month)
        assertEquals(true, state.snoozed)
        assertEquals("zero", state.status)
        assertEquals("snoozed", state.indicator)
        assertNull(state.progress)
    }

    @Test fun onTrackIsNotCompletedAndARealBillTakesPriority() {
        val c = category(10000, JSONObject().put("goal_type", "TBD"))
        val s = summary(2500, assigned = 2500, required = 2500, funded = 2500)
            .put("targetProgress", 25).put("availableIndicator", "progress")
        val state = CategoryStatuses.of(c, s, month)
        assertEquals(25, state.progress)
        assertEquals("On track", CategoryStatuses.targetWords(c, s, state, false)?.words)
        s.put("availableIndicator", "scheduled").put("upcoming", 3000)
        val short = CategoryStatuses.of(c, s, month)
        assertEquals("scheduled", short.indicator)
        assertEquals(500L, short.needed)
        assertEquals(25, short.progress)
    }

    @Test fun compactRowsCanHideTargetTextButRetainProgressAndWarnings() {
        val c = category(10000, JSONObject().put("goal_type", "TBD")).put("id", "save").put("name", "Savings").put("group", "Home")
        val s = summary(2500, assigned = 2500).put("id", "save").put("targetProgress", 25).put("availableIndicator", "progress")
        fun row() = buildBudgetModel(
            JSONObject().put("currency", "USD").put("categories", JSONArray().put(c)),
            JSONObject().put("categories", JSONArray().put(s)), month
        ).groups.flatMap { it.rows }.single()
        val partial = row()
        assertEquals("On track", partial.detail)
        assertEquals(25, partial.progress)
        assertEquals(true, partial.needs)
        s.put("available", -300).put("availableIndicator", "cash")
        val overspent = row()
        assertEquals("Overspent", overspent.detail)
        assertEquals(false, overspent.needs)
        assertEquals("cash", overspent.indicator)
    }

    @Test fun aSnoozedRowSaysSoEvenWithWhatsNeededHidden() {
        val c = category(8000, JSONObject().put("goal_type", "NEED").put("goal_snoozed_at", "2026-10-01"))
        val s = summary(0, needed = 8000, required = 8000)
        val row = buildBudgetModel(JSONObject().put("currency", "USD").put("categories", JSONArray().put(c)),
            JSONObject().put("categories", JSONArray().put(s)), month).groups.flatMap { it.rows }.single()
        assertEquals("Snoozed", row.detail)
        // Not a target's words: Settings' "Show what's needed" leaves it showing.
        assertEquals(false, row.needs)
    }
}
