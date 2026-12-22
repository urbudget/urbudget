package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject

/*
 * What a stand-in store replies with after an edit: the patch from the budget before to the one
 * after, as the engine's `edit_budget` diffs them (crates/urbudget-core/src/patch.rs).
 */

private fun JSONArray?.objects(): List<JSONObject> =
    if (this == null) emptyList() else (0 until length()).mapNotNull { optJSONObject(it) }

private fun assignmentKey(row: JSONObject) = row.optString("month") to row.optString("categoryId")

private val TYPED = setOf("schemaVersion", "name", "currency", "accounts", "categories", "transactions", "assignments")

/**
 * What a transform changed on a shallow copy of `base`: a `Patch` with whole records, or empty. It
 * goes by identity, so a rebuilt but equal array or record comes along: the engine diffs what it
 * ends up with, so that costs nothing. A record changed where it lies wouldn't be seen at all.
 */
internal fun budgetPatch(base: JSONObject, edited: JSONObject): JSONObject {
    val patch = JSONObject()
    if (edited.optLong("schemaVersion") > base.optLong("schemaVersion")) patch.put("schemaVersion", edited.get("schemaVersion"))
    for (key in listOf("name", "currency")) {
        if (edited.has(key) && base.opt(key) != edited.opt(key)) patch.put(key, edited.get(key))
    }
    for (key in listOf("accounts", "categories", "transactions")) {
        if (base.opt(key) !== edited.opt(key)) {
            collectionChange(base.optJSONArray(key).objects(), edited.optJSONArray(key).objects())?.let { patch.put(key, it) }
        }
    }
    if (base.opt("assignments") !== edited.opt("assignments")) {
        assignmentChange(base.optJSONArray("assignments").objects(), edited.optJSONArray("assignments").objects())?.let { patch.put("assignments", it) }
    }
    val set = JSONObject()
    val delete = JSONArray()
    edited.keys().forEach { key -> if (key !in TYPED && (!base.has(key) || base.opt(key) !== edited.opt(key))) set.put(key, edited.get(key)) }
    base.keys().forEach { key -> if (key !in TYPED && !edited.has(key)) delete.put(key) }
    if (set.length() > 0 || delete.length() > 0) patch.put("extras", JSONObject().put("set", set).put("delete", delete))
    return patch
}

private fun collectionChange(before: List<JSONObject>, after: List<JSONObject>): JSONObject? {
    val previous = before.associateBy { it.optString("id") }
    val present = after.mapTo(HashSet()) { it.optString("id") }
    val upsert = after.filter { previous[it.optString("id")] !== it }
    val delete = before.map { it.optString("id") }.filter { it !in present }
    // Without an order, survivors keep their place and new records go last.
    val implied = before.map { it.optString("id") }.filter { it in present } + after.map { it.optString("id") }.filter { it !in previous }
    val order = after.map { it.optString("id") }
    if (upsert.isEmpty() && delete.isEmpty() && implied == order) return null
    val change = JSONObject().put("upsert", JSONArray(upsert)).put("delete", JSONArray(delete))
    if (implied != order) change.put("order", JSONArray(order))
    return change
}

private fun assignmentChange(before: List<JSONObject>, after: List<JSONObject>): JSONObject? {
    val previous = before.associateBy(::assignmentKey)
    val present = after.mapTo(HashSet(), ::assignmentKey)
    val upsert = after.filter { previous[assignmentKey(it)] !== it }
    val delete = before.filter { assignmentKey(it) !in present }
        .map { JSONObject().put("month", it.optString("month")).put("categoryId", it.optString("categoryId")) }
    if (upsert.isEmpty() && delete.isEmpty()) return null
    return JSONObject().put("upsert", JSONArray(upsert)).put("delete", JSONArray(delete))
}
