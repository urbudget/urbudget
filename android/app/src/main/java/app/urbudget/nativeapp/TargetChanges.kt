package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.monthLabel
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
 * works out each month's version and says so on the month row (`CategorySummary.targetChange`); the
 * app reads that for a month's figures, and the stored list only for what the editor lists and checks.
 */
object TargetChanges {
    /** The kinds a change's goal can be: an ordinary target's. */
    private val goalTypes = setOf("NEED", "TB", "TBD", "MF", "DEBT")

    private val monthText = Regex("\\d{4}-\\d{2}")

    private fun JSONObject.long(key: String) = if (isNull(key)) 0L else optLong(key)

    /** "2027-01" as a month, or null for anything else (a day, "2027-1", text). */
    fun month(value: String?): YearMonth? =
        value?.takeIf { monthText.matches(it) }?.let { runCatching { YearMonth.parse(it) }.getOrNull() }

    /**
     * Whether [category]'s target is one that changes apply to. Not without a target (no goal and 0),
     * not a linked loan goal (its plan is its target), not a card payment category's debt target:
     * changes stored on those are ignored as a whole, as the engine ignores them.
     */
    fun ordinary(category: JSONObject): Boolean {
        val goal = category.optJSONObject("goal")
        if (goal == null && category.long("target") <= 0) return false
        val type = goal?.optString("goal_type")
        if (type == "LOAN") return false
        if (type == "DEBT" && category.optString("paymentAccountId").isNotBlank()) return false
        return true
    }

    /** One stored change, or null when it's malformed: a bad month, a negative or missing amount, a goal of a kind no target has. */
    private fun parse(entry: JSONObject): TargetChange? {
        val from = month(entry.optString("from"))?.toString() ?: return null
        if (!entry.has("target") || entry.isNull("target")) return null
        val target = entry.opt("target").let { it as? Number }?.toLong() ?: return null
        if (target < 0) return null
        val goal = if (entry.isNull("goal")) null else entry.optJSONObject("goal") ?: return null
        if (goal != null && goal.optString("goal_type") !in goalTypes) return null
        return TargetChange(from, target, goal)
    }

    /**
     * [category]'s changes that count, in month order: none unless its target is ordinary. A malformed
     * entry is left out on its own, and of two for the same month only the first counts.
     */
    fun of(category: JSONObject): List<TargetChange> {
        if (!ordinary(category)) return emptyList()
        val stored = category.optJSONArray("targetChanges") ?: return emptyList()
        val seen = HashSet<String>()
        return (0 until stored.length()).mapNotNull { stored.optJSONObject(it)?.let(::parse) }
            .filter { seen.add(it.from) }.sortedBy { it.from }
    }

    /** The change [month]'s row says is in effect (`targetChange`), or null when the month has the base. */
    fun inRow(summary: JSONObject?): TargetChange? = summary?.optJSONObject("targetChange")?.let(::parse)

    /** The change in effect in [month] by the stored list: the last one from [month] or earlier. */
    fun inEffect(category: JSONObject, month: String): TargetChange? = of(category).lastOrNull { it.from <= month }

    /** The changes after [month], which the editor lists as ahead. */
    fun after(category: JSONObject, month: String): List<TargetChange> = of(category).filter { it.from > month }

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

    /** The month the base starts in, when its goal says (`goal_creation_month`). */
    fun baseStart(category: JSONObject): YearMonth? = category.optJSONObject("goal")?.optString("goal_creation_month")?.take(7)?.let(::month)

    /**
     * The last month a new change can't start in, from the editor opened on [shown] [today]: the later
     * of the two, or the base's start when that's later. A change is from a later month than the one
     * shown, and the engine adds one only after this month and the base's start.
     */
    fun floor(category: JSONObject, shown: String, today: YearMonth = YearMonth.now()): YearMonth =
        listOfNotNull(month(shown), today, baseStart(category)).max()

    /** The month a new change's From starts at: the first after [floor] that has no change yet. */
    fun firstFree(category: JSONObject, shown: String, today: YearMonth = YearMonth.now()): YearMonth {
        val taken = of(category).map { it.from }.toSet()
        var from = floor(category, shown, today).plusMonths(1)
        while (from.toString() in taken) from = from.plusMonths(1)
        return from
    }

    /** Why [from] can't be a new change's month, in a plain sentence, or null when it can. */
    fun refusal(category: JSONObject, shown: String, from: String, today: YearMonth = YearMonth.now()): String? {
        val floor = floor(category, shown, today)
        val picked = month(from)
        if (picked == null || picked <= floor) return Words[R.string.target_change_from_after, monthLabel(floor.toString())]
        if (of(category).any { it.from == picked.toString() }) return Words[R.string.target_change_from_taken, monthLabel(picked.toString())]
        return null
    }

    /** The engine's `setTargetChange`: adds the change at [from], or replaces the one there. It sets the goal's start month itself. */
    fun setAction(categoryId: String, from: String, target: Long, goal: JSONObject?): JSONObject = JSONObject().put("action", JSONObject()
        .put("type", "setTargetChange").put("categoryId", categoryId).put("from", from).put("target", target).put("goal", goal ?: JSONObject.NULL))

    /** The engine's `removeTargetChange`: takes away the change at [from] alone. */
    fun removeAction(categoryId: String, from: String): JSONObject = JSONObject().put("action", JSONObject()
        .put("type", "removeTargetChange").put("categoryId", categoryId).put("from", from))

    /** [record] with no target: its goal and amount gone, and its changes with them (an older app's leftovers would be ignored anyway). */
    fun withoutTarget(record: JSONObject): JSONObject = record.apply { remove("goal"); put("target", 0); remove("targetChanges") }
}
