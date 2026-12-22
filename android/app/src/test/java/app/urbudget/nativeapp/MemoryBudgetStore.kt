package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject
import java.io.IOException

/**
 * A store kept as text, for tests whose engine is a stand-in. An edit's patches are applied here
 * and its commands go to [engine] with the whole budget, as the store's engine runs them on its own
 * copy; questions go the same way.
 */
internal class MemoryBudgetStore(var saved: String?, private val engine: BudgetEngine) : BudgetStorage {
    override var identity: String? = "first-budget"
    /** Writes and edits fail, as on a full disk. */
    var fail = false
    /** The budget and bytes `open` last gave, so the same again is `Unchanged`. */
    private var seen: String? = null

    override fun read() = saved
    /** As the store does (`create_budget`, `restore_budget`), a budget is checked before anything is written. */
    override fun create(json: String) {
        if (fail) throw IOException("Disk full")
        call("validate", JSONObject(json), JSONObject())
        saved = json
    }
    /** Nothing else writes here, so the token is never stale. */
    override fun restore(json: String, expectedToken: String): StoredBudget {
        create(json)
        seen = "$identity\u0000$saved"
        return StoredBudget.Parsed(JSONObject(json))
    }

    override fun open(): StoredBudget {
        val now = "$identity\u0000$saved"
        if (now == seen) return StoredBudget.Unchanged
        seen = now
        return saved?.let { StoredBudget.Parsed(JSONObject(it)) } ?: StoredBudget.Empty
    }
    override fun invalidate() { seen = null }

    override fun edit(steps: JSONArray, month: String, asOfMonth: String): BudgetEdit {
        if (fail) throw IOException("Disk full")
        val before = JSONObject(saved ?: error("No budget is open"))
        var after = before
        for (i in 0 until steps.length()) {
            val step = steps.getJSONObject(i)
            after = step.optJSONObject("patch")?.let { applyBudgetPatch(after, it) }
                ?: (call(step.getString("method"), after, step.getJSONObject("params")) as JSONObject).let { it.optJSONObject("budget") ?: it }
        }
        saved = after.toString()
        seen = "$identity\u0000$saved"
        return BudgetEdit(budgetPatch(before, after), null)
    }

    override fun query(method: String, params: JSONObject, revision: String?): Any? =
        call(method, JSONObject(saved ?: error("No budget is open")), params)

    private fun call(method: String, budget: JSONObject, params: JSONObject): Any? {
        val request = JSONObject().put("version", 1).put("method", method).put("budget", budget).put("params", params)
        val response = JSONObject(engine.invoke(request.toString()))
        if (!response.optBoolean("ok")) throw IllegalArgumentException(response.optString("error"))
        return response.opt("value").takeUnless { it == JSONObject.NULL }
    }
}
