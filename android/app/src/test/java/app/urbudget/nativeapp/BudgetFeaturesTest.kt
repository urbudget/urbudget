package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.editableAccountTypes
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class BudgetFeaturesTest {
    @Test fun permissionBelongsToTheWindowAndSurvivesOrdinaryEdits() {
        val budget = JSONObject().put("schemaVersion", 2)
        assertFalse(budget.supportsPlans)
        val open = budget.withPolicy(JSONObject().put("authoringLimit", 5))
        assertTrue(open.supportsDeposits)
        assertTrue(editableAccountTypes(open).any { it.first == "termDeposit" })
        assertFalse(editableAccountTypes(budget).any { it.first == "termDeposit" })
        assertTrue(open.shallowCopy().supportsPlans)
        assertEquals(budget.toString(), open.toString())
        assertFalse(JSONObject(open.toString()).put("authoringLimit", 5).supportsDeposits)
        assertFalse(open.withPolicy(JSONObject().put("authoringLimit", 2)).supportsPlans)
        assertTrue(JSONObject().put("schemaVersion", 5).supportsDeposits)
    }
}
