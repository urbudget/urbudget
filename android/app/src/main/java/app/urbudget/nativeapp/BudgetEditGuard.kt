package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject

/**
 * What an edit checks on the worker before it's saved: that the budget is still the one open, and that the
 * records it edits are as shown (an editor's, as the iPhone's `original`). The rest of the budget may have
 * moved on (an earlier edit still saving, sync): the engine applies the edit to it as it is, and its
 * revision check refuses only a write in between. Expectations retain the read-only published snapshot.
 */
class BudgetEditGuard private constructor(
    private val identity: String?,
    private val source: JSONObject?,
    private val selected: List<Pair<String, Map<String, String>>>,
    private val fields: List<String>,
) {
    internal fun transactionInput(patch: JSONObject): JSONObject {
        val params = JSONObject().put("transaction", patch)
        val old = source?.records("transactions")?.firstOrNull { it.optString("id") == patch.optString("id") }
            ?: return params
        val fields = JSONObject()
        for (key in patch.keys()) {
            if (key == "id" || !old.has(key) || !sameJson(old.opt(key), patch.opt(key))) fields.put(key, patch.get(key))
        }
        val removed = JSONArray()
        for (key in old.keys()) if (!patch.has(key)) removed.put(key)
        return params.put("transaction", fields).put("removeFields", removed)
    }

    internal fun verify(current: JSONObject, currentIdentity: String?) {
        require(identity == currentIdentity) { Words[R.string.guard_budget_switched] }
        if (source === current) return
        for ((collection, keys) in selected) {
            val before = source?.records(collection)?.firstOrNull { row -> matches(row, collection, keys) }
            val actual = current.records(collection).firstOrNull { row -> matches(row, collection, keys) }
            require(if (before == null) actual == null else actual != null && sameJson(before, actual)) { STALE }
        }
        for (key in fields) {
            require((source?.has(key) == true) == current.has(key) && sameJson(source?.opt(key), current.opt(key))) { STALE }
        }
    }

    companion object {
        private val STALE get() = Words[R.string.guard_values_changed]
        private fun matches(row: JSONObject, collection: String, keys: Map<String, String>) = keys.all { (key, value) ->
            if (collection == "ynabMonths" && key == "month") row.optString(key).take(7) == value.take(7) else row.optString(key) == value
        }
        /** Only that the budget is still the one open. */
        fun budget(budget: JSONObject?, identity: String?) = records(budget, identity, emptyList())
        fun record(budget: JSONObject?, identity: String?, collection: String, id: String): BudgetEditGuard = records(budget, identity, listOf(collection to mapOf((if (collection == "loans") "accountId" else "id") to id)))
        fun recordSet(budget: JSONObject?, identity: String?, collection: String, ids: List<String>): BudgetEditGuard = records(budget, identity, ids.map { collection to mapOf((if (collection == "loans") "accountId" else "id") to it) })
        /** Records of several collections, each by its id (a loan's by its account), such as an account and its loan. */
        fun rows(budget: JSONObject?, identity: String?, vararg rows: Pair<String, String>): BudgetEditGuard =
            records(budget, identity, rows.map { (collection, id) -> collection to mapOf((if (collection == "loans") "accountId" else "id") to id) })
        private fun records(budget: JSONObject?, identity: String?, selected: List<Pair<String, Map<String, String>>>, fields: List<String> = emptyList()): BudgetEditGuard = BudgetEditGuard(identity, budget, selected, fields)
        fun command(budget: JSONObject?, identity: String?, method: String, params: JSONObject): BudgetEditGuard {
            if (method == "saveTransaction") return record(budget, identity, "transactions", params.optJSONObject("transaction")?.optString("id").orEmpty())
            val action = params.optJSONObject("action")?.takeIf { method == "workflow" } ?: return budget(budget, identity)
            return when (action.optString("type")) {
                "bulk" -> { val ids = action.optJSONArray("ids") ?: JSONArray(); records(budget, identity, (0 until ids.length()).map { "transactions" to mapOf("id" to ids.optString(it)) }) }
                "savePayee" -> record(budget, identity, "payees", action.optJSONObject("record")?.optString("id").orEmpty())
                "assignAmount" -> records(budget, identity, listOf("assignments" to mapOf("month" to action.optString("month"), "categoryId" to action.optString("categoryId"))))
                "setBudgetPlanning" -> records(budget, identity, listOf("ynabMonths" to mapOf("month" to action.optString("month"))), listOf("expectedIncome"))
                // Each of the Forecast's assumptions it changes must be as it was.
                "setForecast" -> records(budget, identity, emptyList(), listOf("everyday" to "forecastEveryday", "expectedIncome" to "expectedIncome", "payday" to "payday")
                    .filter { action.has(it.first) }.map { it.second })
                "organizeCategory" -> records(budget, identity, listOf("categories" to mapOf("id" to action.optString("id"))), listOf("categoryOrder", "groupOrder"))
                "reorderPayeeRule" -> records(budget, identity, emptyList(), listOf("payeeRules"))
                // Applied, it changes transactions too: the key of the count shown refuses it when they moved on (brief 03b).
                "savePayeeRule" -> record(budget, identity, "payeeRules", action.optJSONObject("rule")?.optString("id").orEmpty())
                "deletePayeeRule" -> record(budget, identity, "payeeRules", action.optString("id"))
                // Request 59: a target change is its category's own; only that record must be as shown.
                "setTarget", "removeTarget", "setTargetChange", "removeTargetChange" -> record(budget, identity, "categories", action.optString("categoryId"))
                // A category's or a schedule's own fields: only that record must be as shown. One moved
                // to another group goes last in it, wherever the rest are.
                "saveCategory" -> record(budget, identity, "categories", action.optString("id"))
                "saveSchedule" -> record(budget, identity, "schedules", action.optJSONObject("schedule")?.optString("id").orEmpty())
                "changeSchedule", "setSchedulePaused", "deleteSchedule" -> record(budget, identity, "schedules", action.optString("id"))
                else -> budget(budget, identity)
            }
        }
    }
}

/** JSONObject key order is not a revision; arrays and scalar values remain significant. */
internal fun sameJson(left: Any?, right: Any?): Boolean = when {
    left === right -> true
    left is JSONObject && right is JSONObject -> {
        val keys = left.keys().asSequence().toSet()
        keys == right.keys().asSequence().toSet() && keys.all { sameJson(left.opt(it), right.opt(it)) }
    }
    left is JSONArray && right is JSONArray -> left.length() == right.length() && (0 until left.length()).all { sameJson(left.opt(it), right.opt(it)) }
    left is Number && right is Number -> {
        val a = left.toString().toBigDecimalOrNull(); val b = right.toString().toBigDecimalOrNull()
        a != null && b != null && a.compareTo(b) == 0
    }
    else -> left == right
}
