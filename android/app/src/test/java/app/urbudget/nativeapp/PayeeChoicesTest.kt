package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

/**
 * B01 and B04 (Requests 42, 45) on Android: the transaction form's category follows the engine's
 * payeeChoices as the desktop's and the iPhone's do, step for step through the shared scenarios
 * (shared/fixtures/payee-choices.json).
 */
class PayeeChoicesTest {
    private val fixture = JSONObject(java.io.File("../../shared/fixtures/payee-choices.json").readText())
    private val projection = PayeeChoices.Projection(fixture.getJSONObject("projection"))

    @Test fun groupsPayeesAsTheEngineDoes() {
        val vectors = fixture.getJSONArray("normalize")
        for (i in 0 until vectors.length()) {
            val pair = vectors.getJSONArray(i)
            assertEquals(pair.getString(1), PayeeChoices.normalize(pair.getString(0)))
        }
    }

    @Test fun looksPayeesUpInTheEnginesAnswer() {
        fun find(direction: String, payee: String) = projection.find(PayeeChoices.key(PayeeChoices.BUDGET, direction, payee))?.optString("categoryId")
        assertEquals("bills", find("outflow", "  ELECTRICITY "))
        assertEquals("groceries", find("outflow", "corner market!"))
        assertNull(find("outflow", "Brand new shop"))
        assertNull(find("outflow", "Employer"))
        assertEquals("__rta", find("inflow", "Employer"))
        assertNull(projection.find(PayeeChoices.key("offBudget", "outflow", "Electricity")))
    }

    @Test fun anAccountOffTheBudgetOrATransferHasItsOwnContext() {
        // Whether an account's money is in the budget is the engine's (accountView's onBudget).
        val view = AccountView.of(JSONObject("""{"accounts":[{"id":"checking","onBudget":true},{"id":"house","onBudget":false},{"id":"broker","onBudget":false}]}"""))
        assertEquals("budget", PayeeChoices.context(view, "checking", ""))
        assertEquals("offBudget", PayeeChoices.context(view, "house", ""))
        assertEquals("offBudget", PayeeChoices.context(view, "broker", ""))
        assertEquals("transfer", PayeeChoices.context(view, "checking", "card"))
        // Until the engine's read is in, the budget's.
        assertEquals("budget", PayeeChoices.context(null, "house", ""))
    }

    private fun choiceOf(json: JSONObject) = PayeeChoices.Choice(json.optString("categoryId").takeUnless { json.isNull("categoryId") }.orEmpty(), json.getString("provenance"))

    @Test fun everySharedScenarioRunsTheSame() {
        val scenarios = fixture.getJSONArray("scenarios")
        assertTrue(scenarios.length() > 20)
        for (i in 0 until scenarios.length()) {
            val scenario = scenarios.getJSONObject(i)
            var c = choiceOf(scenario.getJSONObject("opening"))
            val steps: JSONArray = scenario.getJSONArray("steps")
            for (j in 0 until steps.length()) {
                val step = steps.getJSONObject(j)
                val key = if (step.has("payee")) PayeeChoices.key(step.getString("context"), step.getString("direction"), step.getString("payee")) else ""
                val answer = if (step.optBoolean("loaded", true)) projection else null
                c = when (step.getString("do")) {
                    "commit" -> PayeeChoices.committed(c, key, answer)
                    "answer" -> PayeeChoices.answered(c, key, projection)
                    "type" -> PayeeChoices.typed(c)
                    "pick" -> PayeeChoices.picked(step.optString("categoryId"))
                    "clear" -> PayeeChoices.picked("")
                    "reevaluate" -> PayeeChoices.reevaluated(c, key, answer)
                    "save" -> PayeeChoices.saving(c, key, answer)
                    "reset" -> PayeeChoices.reset()
                    "restore" -> PayeeChoices.restored(step.getJSONObject("draft"))
                    else -> error("unknown step $step")
                }
                val expect = step.getJSONObject("expect")
                val where = "${scenario.getString("name")}: $step"
                assertEquals(where, if (expect.isNull("categoryId")) "" else expect.getString("categoryId"), c.category)
                assertEquals(where, expect.getString("provenance"), c.provenance)
                if (expect.has("subcategoryId")) assertEquals(where, if (expect.isNull("subcategoryId")) null else expect.getString("subcategoryId"), c.subcategory)
            }
        }
    }

    @Test fun aCheckpointKeepsWhereTheCategoryCameFrom() {
        val suggested = PayeeChoices.committed(PayeeChoices.reset(), PayeeChoices.key("budget", "outflow", "Electricity"), projection)
        val draft = suggested.draft()
        assertEquals("bills", draft.getString("categoryId"))
        assertEquals("suggested", draft.getString("provenance"))
        assertEquals("budget|outflow|electricity", draft.getString("key"))
        // Restored, it waits to be checked against the engine's answer, then still follows the payee.
        val restored = PayeeChoices.restored(draft)
        assertEquals("budget|outflow|electricity", restored.pending)
        assertEquals("groceries", PayeeChoices.committed(PayeeChoices.answered(restored, restored.pending!!, projection), PayeeChoices.key("budget", "outflow", "Corner Market"), projection).category)
        // One kept before choices had a source, with a category, was chosen on purpose.
        assertEquals("manual", PayeeChoices.restored(JSONObject().put("categoryId", "bills")).provenance)
    }

    @Test fun anOpeningSaysWhatTheFormStartsWith() {
        assertEquals(PayeeChoices.Choice("groceries", "preset"), PayeeChoices.opening(true, 0, "", "groceries"))
        assertEquals(PayeeChoices.Choice(), PayeeChoices.opening(true, 0, ""))
        assertEquals(PayeeChoices.Choice("", "existing"), PayeeChoices.opening(false, 1, ""))
        assertEquals("split", PayeeChoices.opening(false, 2, "bills").provenance)
        assertEquals(PayeeChoices.Choice("gifts", "existing"), PayeeChoices.collapsed(false, "gifts"))
        assertEquals(PayeeChoices.Choice("gifts", "manual"), PayeeChoices.collapsed(true, "gifts"))
        assertEquals(PayeeChoices.Choice(), PayeeChoices.collapsed(true, ""))
    }
}
