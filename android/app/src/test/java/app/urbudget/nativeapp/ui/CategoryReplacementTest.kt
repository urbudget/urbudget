package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.BudgetEditGuard
import app.urbudget.nativeapp.EngineCodes
import app.urbudget.nativeapp.ServiceError
import app.urbudget.nativeapp.EnglishWords
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.StringFile
import app.urbudget.nativeapp.WordSource
import app.urbudget.nativeapp.Words
import java.io.File
import java.util.Locale
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test

/**
 * Brief 03b on the phone: the delete sheet's request and action (category_replace.rs reads them),
 * the engine's coded refusals, and the guards on the payee rule actions.
 */
class CategoryReplacementTest {
    // The English words, whichever test class runs first.
    @Before fun english() { EnglishWords.install() }

    private fun shown(vararg same: JSONObject, used: Boolean = true) = JSONObject().put("used", used).put("previewKey", "key-1").put("sameName", JSONArray(same.toList()))

    @Test fun keepingIsANewSubcategoryUnlessTheReplacementHasOneOfThatName() {
        val created = replacementRequest("coffee", "food", true, shown(), "sc-new", "Coffee", "", relink = false, shared = false)
        assertEquals("food", created.getString("replacement"))
        val keep = created.getJSONObject("keepAsSubcategory")
        assertEquals(listOf("create", "sc-new", "Coffee"), listOf(keep.getString("mode"), keep.getString("id"), keep.getString("name")))
        // An active one of the same name is used; an archived one is restored.
        val reused = replacementRequest("coffee", "food", true, shown(JSONObject().put("id", "sc-c").put("name", "coffee")), "sc-new", "Coffee", "", false, false)
        assertEquals("reuse", reused.getJSONObject("keepAsSubcategory").getString("mode"))
        assertEquals("sc-c", reused.getJSONObject("keepAsSubcategory").getString("id"))
        val restored = replacementRequest("coffee", "food", true, shown(JSONObject().put("id", "sc-a").put("name", "Coffee").put("archived", true)), "sc-new", "Coffee", "", false, false)
        assertEquals("restore", restored.getJSONObject("keepAsSubcategory").getString("mode"))
        // Unassigned can't keep one, and loan choices go only with a category.
        val unassigned = replacementRequest("coffee", Unassigned, true, shown(), "sc-new", "Coffee", "move", false, false)
        assertFalse(unassigned.has("keepAsSubcategory"))
        assertFalse(unassigned.has("loans"))
        val loan = replacementRequest("car", "food", false, shown(), "sc-new", "Car", "move", relink = true, shared = false)
        assertEquals("move", loan.getString("loans"))
        assertTrue(loan.getBoolean("relinkTarget"))
        assertFalse(loan.has("confirmSharedLoans"))
    }

    @Test fun aSavingsGoalThatUsesTheCategoryIsNamedAmongItsUses() {
        assertEquals("Savings goals", usageText(JSONObject().put("savingsGoals", 1)))
        assertEquals("1 transaction, Savings goals", usageText(JSONObject().put("transactions", 1).put("savingsGoals", 2)))
        assertEquals("", usageText(JSONObject().put("savingsGoals", 0)))
    }

    @Test fun aUsedCategoryIsDeletedWithThePreviewsKeyAndAnUnusedOneByIdAlone() {
        val request = replacementRequest("coffee", "food", false, shown(), "sc-new", "Coffee", "", false, false)
        val used = deleteAction(request, shown(), keep = false)
        assertEquals("deleteCategory", used.getString("type"))
        assertEquals("food", used.getString("replacement"))
        assertEquals("key-1", used.getString("confirmedPreviewKey"))
        // The request itself is untouched, so the preview it keys stays the one shown.
        assertFalse(request.has("confirmedPreviewKey"))
        val unused = deleteAction(request, shown(used = false), keep = false)
        assertEquals(setOf("type", "id"), unused.keys().asSequence().toSet())
        // Nothing uses it, but keeping it as a subcategory is still a confirmed replacement.
        assertTrue(deleteAction(request, shown(used = false), keep = true).has("confirmedPreviewKey"))
    }

    /**
     * V-ios-month: the figures are the engine's summary month, December on 17 December, never the
     * last of `months`, which is the rollover after it (January).
     */
    @Test fun theFiguresAreTheSummaryMonthNotTheRolloverAfterIt() {
        fun month(m: String) = JSONObject().put("month", m)
        val months = JSONArray().put(month("2026-11")).put(month("2026-12")).put(month("2027-01"))
        assertEquals("2026-12", replacementSummary(JSONObject().put("summaryMonth", "2026-12").put("months", months))?.text("month"))
        // Nothing moves, so the engine names no month: no figures.
        assertNull(replacementSummary(JSONObject().put("summaryMonth", JSONObject.NULL).put("months", JSONArray())))
        assertNull(replacementSummary(JSONObject().put("months", months)))
    }

    @Test fun codedRefusalsAreReadAndNeverShown() {
        assertEquals(EngineCodes.STALE, EngineCodes.of(ServiceError("STALE_PREVIEW", "The category changed.")))
        assertEquals(EngineCodes.REDUCED, EngineCodes.of(ServiceError("CONFIRM_REDUCED_DETAIL", "This deposit can only take 100 lines.")))
        assertNull(EngineCodes.of(ServiceError(null, "Category not found.")))
        assertEquals("The category changed.", EngineCodes.readable("STALE_PREVIEW: The category changed."))
        assertEquals("Category not found.", EngineCodes.readable("Category not found."))
    }

    @Test fun ruleActionsGuardTheRuleAlone() {
        val budget = JSONObject().put("payeeRules", JSONArray().put(JSONObject().put("id", "r").put("match", "bean")))
            .put("transactions", JSONArray().put(JSONObject().put("id", "t").put("payee", "Bean")))
        fun guard(action: JSONObject) = BudgetEditGuard.command(budget, null, "workflow", JSONObject().put("action", action))
        val saved = guard(JSONObject().put("type", "savePayeeRule").put("rule", JSONObject().put("id", "r")))
        val moved = JSONObject(budget.toString())
        moved.getJSONArray("transactions").getJSONObject(0).put("payee", "Other")
        saved.verify(moved, null)
        val changedRule = JSONObject(budget.toString())
        changedRule.getJSONArray("payeeRules").getJSONObject(0).put("match", "beans")
        try { saved.verify(changedRule, null); fail("A rule changed meanwhile must be refused") } catch (_: IllegalArgumentException) {}
        try { guard(JSONObject().put("type", "deletePayeeRule").put("id", "r")).verify(changedRule, null); fail("Expected a rule conflict") } catch (_: IllegalArgumentException) {}
        // Applied too: the key of the count shown is the engine's check on the transactions.
        val applied = guard(JSONObject().put("type", "savePayeeRule").put("apply", true).put("rule", JSONObject().put("id", "r")))
        applied.verify(moved, null)
        try { applied.verify(changedRule, null); fail("A rule changed meanwhile must be refused") } catch (_: IllegalArgumentException) {}
    }

    /**
     * Review 5, A5-09 (section 10): a month's figures before and after the delete are worded by the
     * catalog's `change_from_to`, as the other before-and-after lines are, so in Arabic the arrow
     * points from the old figure to the new one, right to left, and translators own it. Never a
     * literal → in code.
     */
    @Test fun beforeAndAfterAreTheLanguagesOwnSoArabicPointsFromTheOldFigure() {
        EnglishWords.install()
        val (before, after) = money(50_000, "SAR") to money(52_500, "SAR")
        assertEquals("$before → $after", beforeAndAfter(50_000, 52_500, "SAR"))
        Words.source = Catalog("values-ar")
        try {
            // A right-to-left mark leads, so the line reads from the right even though it starts with a figure.
            assertEquals("\u200f\u2068$before\u2069 ← \u2068$after\u2069", beforeAndAfter(50_000, 52_500, "SAR"))
        } finally {
            EnglishWords.install()
        }
        val code = File("src/main/java/app/urbudget/nativeapp/ui/CategoryReplacement.kt").readText()
        assertFalse("no arrow written in code", code.lines().any { !it.trimStart().startsWith("*") && !it.trimStart().startsWith("//") && "→" in it })
    }

    /** One language's strings by the ids in R, formatted as Android formats them. */
    private class Catalog(folder: String) : WordSource {
        private val file = StringFile.of(folder)
        private val names: Map<Int, String> = listOf("string", "plurals")
            .mapNotNull { runCatching { Class.forName("${R::class.java.name}\$$it") }.getOrNull() }
            .flatMap { it.fields.toList() }.associate { it.getInt(null) to it.name }
        override fun text(id: Int, args: Array<out Any>): String = String.format(Locale.ROOT, file.strings.getValue(names.getValue(id)), *args)
        override fun plural(id: Int, count: Int, args: Array<out Any>): String =
            String.format(Locale.ROOT, file.plurals.getValue(names.getValue(id)).let { it[if (count == 1) "one" else "other"] ?: it.getValue("other") }, *args)
    }
}
