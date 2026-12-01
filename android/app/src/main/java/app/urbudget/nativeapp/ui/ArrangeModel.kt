package app.urbudget.nativeapp.ui

import androidx.compose.runtime.Immutable
import org.json.JSONArray
import org.json.JSONObject

/** A category as the Arrange screen moves it. */
@Immutable
internal data class ArrangeCategory(val id: String, val name: String)

/** A group as the Arrange screen holds it: its name and its shown categories, in order. */
@Immutable
internal data class ArrangeGroup(val name: String, val categories: List<ArrangeCategory>)

/** The Categories list's lines: a group's heading, then its categories under it. */
@Immutable
internal sealed interface ArrangeLine {
    val key: String
    data class Heading(val name: String) : ArrangeLine { override val key get() = "group:$name" }
    data class Item(val category: ArrangeCategory) : ArrangeLine { override val key get() = "category:${category.id}" }
}

/**
 * The budget's groups in order, each with its shown categories in order, empty groups included,
 * as the budget lists them. Hidden categories aren't arranged here: they keep their group and place.
 */
internal fun arrangement(budget: JSONObject): List<ArrangeGroup> {
    val order = budget.optJSONArray("categoryOrder") ?: JSONArray()
    val ranks = (0 until order.length()).associate { order.optString(it) to it }
    val shown = budget.rows("categories").filter { !it.optBoolean("hidden") }.withIndex()
        .sortedWith(compareBy({ ranks[it.value.text("id")] ?: Int.MAX_VALUE }, { it.index })).map { it.value }
        .groupBy { it.text("group", "Everyday") }
    return groupNames(budget).map { name -> ArrangeGroup(name, shown[name].orEmpty().map { ArrangeCategory(it.text("id"), it.text("name")) }) }
}

internal fun List<ArrangeGroup>.lines(): List<ArrangeLine> =
    flatMap { group -> listOf<ArrangeLine>(ArrangeLine.Heading(group.name)) + group.categories.map { ArrangeLine.Item(it) } }

/** The groups the lines spell out: each category belongs to the heading above it. */
internal fun List<ArrangeLine>.groups(): List<ArrangeGroup> {
    val out = mutableListOf<ArrangeGroup>()
    for (line in this) when (line) {
        is ArrangeLine.Heading -> out += ArrangeGroup(line.name, emptyList())
        is ArrangeLine.Item -> if (out.isNotEmpty()) out[out.lastIndex] = out.last().let { it.copy(categories = it.categories + line.category) }
    }
    return out
}

/**
 * The lines with the category at [from] taken to [to], or null when it can't go there: only a
 * category moves, and never above the first heading, where it would have no group.
 */
internal fun List<ArrangeLine>.movedLine(from: Int, to: Int): List<ArrangeLine>? {
    if (from == to || getOrNull(from) !is ArrangeLine.Item || to !in indices || to == 0) return null
    return toMutableList().apply { add(to, removeAt(from)) }
}

/** The categories [ids] taken out of their groups and put at the end of [target], in the order they were; a new [target] is added last. */
internal fun List<ArrangeGroup>.movedTo(ids: Collection<String>, target: String): List<ArrangeGroup> {
    val wanted = ids.toSet()
    val moving = flatMap { it.categories }.filter { it.id in wanted }
    val kept = map { group -> group.copy(categories = group.categories.filter { it.id !in wanted }) }
    val withTarget = if (kept.any { it.name == target }) kept else kept + ArrangeGroup(target, emptyList())
    return withTarget.map { if (it.name == target) it.copy(categories = it.categories + moving) else it }
}

internal fun <T> List<T>.movedItem(from: Int, to: Int): List<T> =
    if (from == to || from !in indices || to !in indices) this else toMutableList().apply { add(to, removeAt(from)) }

/** What saves an arrangement: every group in order with its categories in theirs. */
internal fun arrangeAction(groups: List<ArrangeGroup>): JSONObject = JSONObject().put("type", "arrangeCategories").put("groups",
    JSONArray(groups.map { group -> JSONObject().put("name", group.name).put("categories", JSONArray(group.categories.map { it.id })) }))
