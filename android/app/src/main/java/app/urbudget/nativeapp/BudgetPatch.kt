package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject

/*
 * The Kotlin twin of crates/urbudget-core/src/patch.rs, for the patches `edit_budget` replies with.
 * Nothing here may change `base` or `put` into an existing array: published snapshots, guards and
 * query workers all read them.
 */

internal fun JSONObject.shallowCopy(): JSONObject {
    val copy = if (this is BudgetWindow) BudgetWindow(authoringLimit) else JSONObject()
    keys().forEach { copy.put(it, get(it)) }
    return copy
}

private fun JSONArray?.objects(): List<JSONObject> =
    if (this == null) emptyList() else (0 until length()).mapNotNull { optJSONObject(it) }
private fun JSONArray?.strings(): List<String> =
    if (this == null) emptyList() else (0 until length()).map { optString(it) }

/** `base` with `patch` applied. Untouched records stay the same objects; an empty patch returns `base`. */
internal fun applyBudgetPatch(base: JSONObject, patch: JSONObject): JSONObject {
    if (patch.length() == 0) return base
    val next = base.shallowCopy()
    // The schema is a floor (format.rs): a patch never lowers it.
    if (patch.has("schemaVersion") && patch.optLong("schemaVersion") > base.optLong("schemaVersion")) next.put("schemaVersion", patch.get("schemaVersion"))
    for (key in listOf("name", "currency")) if (patch.has(key)) next.put(key, patch.get(key))
    for (key in listOf("accounts", "categories", "transactions")) {
        patch.optJSONObject(key)?.let { next.put(key, applyCollection(base.optJSONArray(key), it)) }
    }
    patch.optJSONObject("assignments")?.let { next.put("assignments", applyAssignments(base.optJSONArray("assignments"), it)) }
    patch.optJSONObject("extras")?.let { extras ->
        extras.optJSONArray("delete").strings().forEach(next::remove)
        extras.optJSONObject("set")?.let { set -> set.keys().forEach { next.put(it, set.get(it)) } }
        // A list that only grows comes as its new rows, after the first `from` (edit_history.rs).
        extras.optJSONObject("append")?.let { append ->
            append.keys().forEach { key ->
                val tail = append.getJSONObject(key)
                val (kept, rows, list) = Triple(next.optJSONArray(key), tail.getJSONArray("rows"), JSONArray())
                for (i in 0 until minOf(tail.getInt("from"), kept?.length() ?: 0)) list.put(kept!!.get(i))
                for (i in 0 until rows.length()) list.put(rows.get(i))
                next.put(key, list)
            }
        }
    }
    return next
}

private fun applyCollection(base: JSONArray?, change: JSONObject): JSONArray {
    // A status edit replaces a single object. Copy references without building
    // a map of every transaction, keeping the previous published array intact.
    val upsert = change.optJSONArray("upsert")
    if (base != null && upsert?.length() == 1 && change.optJSONArray("delete").let { it == null || it.length() == 0 }
        && change.optJSONArray("order") == null) {
        val replacement = upsert.getJSONObject(0)
        val id = replacement.getString("id")
        val next = JSONArray()
        var found = false
        for (i in 0 until base.length()) {
            val row = base.getJSONObject(i)
            if (!found && row.optString("id") == id) {
                next.put(replacement)
                found = true
            } else next.put(row)
        }
        if (!found) next.put(replacement)
        return next
    }
    val gone = change.optJSONArray("delete").strings().toHashSet()
    val rows = base.objects().filterTo(ArrayList()) { it.optString("id") !in gone }
    val index = HashMap<String, Int>()
    rows.forEachIndexed { i, row -> index[row.optString("id")] = i }
    for (row in change.optJSONArray("upsert").objects()) {
        val id = row.optString("id")
        val at = index[id]
        if (at != null) rows[at] = row else { index[id] = rows.size; rows.add(row) }
    }
    change.optJSONArray("order")?.let { order ->
        val rank = HashMap<String, Int>()
        order.strings().forEachIndexed { i, id -> rank[id] = i }
        rows.sortBy { rank[it.optString("id")] ?: Int.MAX_VALUE } // Stable: unknown ids last, in place.
    }
    return JSONArray(rows)
}

private fun assignmentKey(row: JSONObject) = row.optString("month") to row.optString("categoryId")

private fun applyAssignments(base: JSONArray?, change: JSONObject): JSONArray {
    val gone = change.optJSONArray("delete").objects().mapTo(HashSet(), ::assignmentKey)
    val rows = base.objects().filterTo(ArrayList()) { assignmentKey(it) !in gone }
    val index = HashMap<Pair<String, String>, Int>()
    rows.forEachIndexed { i, row -> index[assignmentKey(row)] = i }
    for (row in change.optJSONArray("upsert").objects()) {
        val key = assignmentKey(row)
        val at = index[key]
        if (at != null) rows[at] = row else { index[key] = rows.size; rows.add(row) }
    }
    return JSONArray(rows)
}

/** Whether two copies hold the same budget. A reload sorts assignments; a patched copy keeps them where they were added. */
internal fun sameBudget(left: JSONObject, right: JSONObject): Boolean {
    fun sorted(budget: JSONObject) = budget.shallowCopy().put("assignments",
        JSONArray(budget.optJSONArray("assignments").objects().sortedBy { "${it.optString("month")}\u0000${it.optString("categoryId")}" }))
    return sameJson(sorted(left), sorted(right))
}
