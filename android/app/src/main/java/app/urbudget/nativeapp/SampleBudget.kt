package app.urbudget.nativeapp

import org.json.JSONObject

/**
 * Whether a budget is a sample to try things on: marked when it's made, as the desktop marks its
 * sample. Samples made before they were marked are known by the engine sample's account and
 * purchase (a fresh start from one doesn't carry the purchase).
 */
internal fun isSampleBudget(budget: JSONObject): Boolean = !isPracticeBudget(budget) && (budget.optJSONObject("sample") != null ||
    (budget.records("accounts").any { it.optString("id") == "sample-checking" } &&
        budget.records("transactions").any { it.optString("id") == "sample-market" }))

/**
 * Whether a budget is Learn's practice budget (guide/practice.rs): the sample's content under the name
 * Practice, marked when it's made. It has practice's task bar in place of the sample's banner.
 */
internal fun isPracticeBudget(budget: JSONObject): Boolean = budget.optJSONObject("practice") != null

/** The budget leaving a sample goes to: the one it was opened from, else the one opened most recently. */
internal fun sampleExit(sample: JSONObject, library: List<JSONObject>): JSONObject? {
    val others = library.filter { !it.optBoolean("current") && !it.optBoolean("missing") }
    val from = sample.optJSONObject("sample")?.optString("from").orEmpty()
    return others.firstOrNull { it.optString("id") == from } ?: others.firstOrNull()
}

/** Whether a library entry can be opened here as it is: on this device, not missing, not in the trash or a kept copy. */
/** The budgets in the library (`library_snapshot`'s entries) that aren't in the trash or on their way out of it. */
internal fun libraryBudgets(snapshot: JSONObject): List<JSONObject> {
    val entries = snapshot.optJSONArray("entries") ?: return emptyList()
    return (0 until entries.length()).mapNotNull(entries::optJSONObject).filter { it.optString("lifecycle") == "active" }
}

internal fun opensFromLibrary(entry: JSONObject): Boolean = !entry.optBoolean("missing") &&
    entry.optString("lifecycle") !in setOf("trashed", "purged", "recovery") && entry.optString("availability") !in setOf("remote", "evicted")

/**
 * The budget Leave practice goes back to: the one practice was opened from, else the one opened most
 * recently, never the practice budget ([practice]) itself.
 */
internal fun practiceReturn(from: String, practice: String, library: List<JSONObject>): JSONObject? {
    val others = library.filter { !it.optBoolean("current") && it.optString("id") != practice && opensFromLibrary(it) }
    return others.firstOrNull { it.optString("id") == from } ?: others.firstOrNull()
}
