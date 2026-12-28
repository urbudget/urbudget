package app.urbudget.nativeapp

import org.json.JSONObject

// Local window policy travels with a shallow copy, outside its JSON data.
// A budget file cannot enable editing by supplying an authoringLimit key.
internal class BudgetWindow(val authoringLimit: Int) : JSONObject()

internal fun JSONObject.withPolicy(reply: JSONObject, base: JSONObject? = null): JSONObject {
    val limit = reply.optInt("authoringLimit", (base as? BudgetWindow)?.authoringLimit ?: 0)
    if (this is BudgetWindow && authoringLimit == limit) return this
    return BudgetWindow(limit).also { copy -> keys().forEach { copy.put(it, get(it)) } }
}

private val JSONObject?.writableSchema: Int get() =
    maxOf(this?.optInt("schemaVersion") ?: 0, (this as? BudgetWindow)?.authoringLimit ?: 0)
internal val JSONObject?.supportsPlans: Boolean get() = writableSchema >= 3
internal val JSONObject?.supportsDeposits: Boolean get() = writableSchema >= 5
