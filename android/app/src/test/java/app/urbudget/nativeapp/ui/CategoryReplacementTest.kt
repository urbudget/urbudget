package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.BudgetEditGuard
import app.urbudget.nativeapp.EngineCodes
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

/**
 * Brief 03b on the phone: the delete sheet's request and action (category_replace.rs reads them),
 * the engine's coded refusals, and the guards on the payee rule actions.
 */
class CategoryReplacementTest {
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

    @Test fun codedRefusalsAreReadAndNeverShown() {
        assertEquals(EngineCodes.STALE, EngineCodes.of("STALE_PREVIEW: The category changed."))
        assertEquals(EngineCodes.REDUCED, EngineCodes.of("CONFIRM_REDUCED_DETAIL: This deposit can only take 100 lines."))
        assertNull(EngineCodes.of("Category not found."))
        assertEquals("The category changed.", EngineCodes.readable("STALE_PREVIEW: The category changed."))
        assertEquals("Category not found.", EngineCodes.readable("Category not found."))
    }

    @Test fun ruleActionsGuardTheRuleAloneUnlessTheyApply() {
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
        // Applied, it changes transactions too: the whole budget must be as it was.
        val applied = guard(JSONObject().put("type", "savePayeeRule").put("apply", true).put("rule", JSONObject().put("id", "r")))
        try { applied.verify(moved, null); fail("Expected a budget conflict") } catch (_: IllegalArgumentException) {}
    }
}
