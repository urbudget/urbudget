package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.CategoryStatuses
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The target editor's form (targetForm) and the Assign keypad's Needed chip. "Use this payment as target" is the engine's (`setTarget` with `loanPayment`). */
class TargetGoalTest {
    /**
     * The form the editor sends is the one the engine's cases send (shared/fixtures/target-form.json,
     * target_changes/form.rs): the goal each makes is the engine's to check, there.
     */
    @Test fun theEditorsFormIsTheOneTheEnginesCasesSend() {
        val cases = JSONObject(java.io.File("../../shared/fixtures/target-form.json").readText()).getJSONArray("cases")
        fun fields(json: JSONObject) = TargetFields(json.getString("behaviour"), json.get("cadence").toString(), json.get("interval").toString(),
            json.get("weekday").toString(), json.get("monthDay").toString(), json.getString("due"), json.getString("start"))
        val keys = listOf("behaviour", "cadence", "interval", "weekday", "monthDay", "due", "start")
        // The editor sends every field; a case that leaves one out is the engine's own default.
        val sent = (0 until cases.length()).map(cases::getJSONObject).filter { case ->
            listOf("fields", "opened").all { case.getJSONObject("form").optJSONObject(it)?.let { f -> keys.all(f::has) } ?: true }
        }
        assertTrue(sent.size > 50)
        for (case in sent) {
            val form = case.getJSONObject("form")
            val built = targetForm(fields(form.getJSONObject("fields")), form.optJSONObject("opened")?.let(::fields), form.getLong("amount"),
                form.getString("month"), form.optString("from").takeUnless { form.isNull("from") }, form.getBoolean("newChange"),
                if (form.has("snoozed")) form.getBoolean("snoozed") else null)
            assertTrue("${case.getString("name")}: $built", app.urbudget.nativeapp.sameJson(form, built))
        }
        // A blank interval is none, which the engine reads as every one.
        assertFalse(TargetFields("set", "1", "", "0", "0", "2027-01-28", "2027-01").json().has("interval"))
    }

    @Test fun theNeededChipShowsForACardWhenTheEngineSaysItNeedsMoney() {
        val card = JSONObject().put("id", "visa-pay").put("name", "Visa").put("paymentAccountId", "visa").put("target", 0)
        fun row(needed: Long, available: Long = 0) = JSONObject().put("id", "visa-pay").put("assigned", 0).put("activity", 0)
            .put("available", available).put("needed", needed).put("stillNeeded", needed).put("upcoming", 0)
        val owing = row(45000, available = 5000)
        assertEquals(45000L, assignNeeded(CategoryStatuses.of(owing), owing, payment = true))
        val clear = row(0, available = 5000)
        assertNull(assignNeeded(CategoryStatuses.of(clear), clear, payment = true))
        // Any other category, as before.
        val rent = JSONObject().put("id", "rent").put("name", "Rent").put("target", 150000)
        val short = row(100000).put("id", "rent")
        assertEquals(100000L, assignNeeded(CategoryStatuses.of(short), short, payment = false))
    }
}
