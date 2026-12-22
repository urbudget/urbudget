package app.urbudget.nativeapp

import org.json.JSONObject
import java.time.YearMonth

/**
 * Request 59: one of a category's target changes, a version of its target that applies from [from]
 * (a month, "2027-01") until the next change. [target] and [goal] mean what the category's own
 * `target` and `goal` do; a change without a goal is a plain amount each month, as a category is.
 */
data class TargetChange(val from: String, val target: Long, val goal: JSONObject?)

/**
 * A category's target changing from a later month (docs/plans/2026-12-17-implementation/target-changes.md,
 * the engine's targets.rs). The category's own `target` and `goal` are the base, from its start until
 * the first change; `targetChanges` holds the rest, each from its month until the next. The engine
 * works out each month's version and says so on the month row (`CategorySummary.targetChange`), and
 * sends the list as it reads it on the shown month's row (`targetVersions`), which the editor shows. The
 * app never reads the stored list itself.
 */
object TargetChanges {
    private val monthText = Regex("\\d{4}-\\d{2}")
    private fun JSONObject.long(key: String) = if (isNull(key)) 0L else optLong(key)

    /** "2027-01" as a month, or null for anything else (a day, "2027-1", text). */
    fun month(value: String?): YearMonth? =
        value?.takeIf { monthText.matches(it) }?.let { runCatching { YearMonth.parse(it) }.getOrNull() }

    /**
     * Whether [category]'s target is one that changes apply to, as the engine's target_changes.rs has it:
     * an amount or a goal, not a linked loan goal (its plan is its target), not a card payment category's.
     * Changes stored on any other are ignored as a whole.
     */
    fun ordinary(category: JSONObject): Boolean {
        if (category.opt("paymentAccountId") is String) return false
        val goal = category.optJSONObject("goal")
        if (goal?.optString("goal_type") == "LOAN") return false
        return goal != null || category.long("target") != 0L
    }

    private fun version(entry: JSONObject) =
        TargetChange(entry.getString("from"), entry.getLong("target"), entry.optJSONObject("goal"))

    /**
     * The category's changes, in month order, as the engine reads them (target_changes.rs `changes`): the
     * list on [row], its row of the shown month's figures (`targetVersions`), each with its goal counted
     * from its month. None until the figures come, and none when it has none.
     */
    fun of(row: JSONObject?): List<TargetChange> =
        row?.optJSONArray("targetVersions")?.let { versions -> (0 until versions.length()).map { version(versions.getJSONObject(it)) } } ?: emptyList()

    /** The change [month]'s row says is in effect (`targetChange`), or null when the month has the base. */
    fun inRow(summary: JSONObject?): TargetChange? = summary?.optJSONObject("targetChange")?.let(::version)

    /** [category] with its `target` and `goal` replaced by [change]'s; a copy that shares the rest, so read it, never change it. */
    fun applied(category: JSONObject, change: TargetChange): JSONObject {
        val copy = JSONObject()
        category.keys().forEach { copy.put(it, category.opt(it)) }
        copy.put("target", change.target)
        if (change.goal == null) copy.remove("goal") else copy.put("goal", change.goal)
        return copy
    }

    /**
     * [category] as [summary], its month's row, has it: with the month's target and goal when they come
     * from a change, else the category itself. Every read of a category's target for a month goes
     * through this: budget rows, the category sheet, snooze and Reduce Overfunding's view.
     */
    fun inMonth(category: JSONObject, summary: JSONObject?): JSONObject = inRow(summary)?.let { applied(category, it) } ?: category

    /** The engine's `setTargetChange` for the target editor's [form]: adds the change at its month, or replaces the one there, with the goal the engine builds. */
    fun setAction(categoryId: String, form: JSONObject): JSONObject = JSONObject().put("action", JSONObject()
        .put("type", "setTargetChange").put("categoryId", categoryId).put("form", form))

    /** The engine's `removeTargetChange`: takes away the change at [from] alone. */
    fun removeAction(categoryId: String, from: String): JSONObject = JSONObject().put("action", JSONObject()
        .put("type", "removeTargetChange").put("categoryId", categoryId).put("from", from))

}
