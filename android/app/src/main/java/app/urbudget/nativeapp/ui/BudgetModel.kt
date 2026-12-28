package app.urbudget.nativeapp.ui

import androidx.compose.runtime.Immutable
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.CategoryStatuses
import app.urbudget.nativeapp.Snooze
import app.urbudget.nativeapp.isPlaceholder
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Words
import app.urbudget.nativeapp.Uncategorized
import org.json.JSONArray
import org.json.JSONObject

/** How a category's line under its name reads: muted, amber, red or green. */
internal enum class Tone { Muted, Warning, Negative, Positive, Snoozed }

/**
 * One category as the budget list draws it. Plain values with value equality, so after an edit
 * only the rows whose figures changed recompose; nothing here is parsed or formatted while drawing.
 */
@Immutable
internal data class CategoryRowModel(
    val id: String, val name: String, val group: String, val hidden: Boolean, val payment: Boolean,
    val detail: String?, val tone: Tone, val snoozed: Boolean, val progress: Int?, val status: String,
    val assigned: Long, val assignedText: String, val available: Long, val availableText: String,
    val underfunded: Boolean, val overfunded: Boolean, val moved: Boolean,
    /** The detail is what a target still needs (Settings can hide it). */
    val needs: Boolean = false,
    val indicator: String = "none",
    val optionalBalance: Boolean = false,
    /**
     * "20.00 more than needed" for a category with a target of its own that holds more than it needs
     * (Request 69): its detail when nothing else is, and in place of what it needs when Settings hides that.
     */
    val spare: String? = null,
    /** It has a target (a linked loan goal too): its long press offers Edit target, else Create target (Request 71). */
    val hasTarget: Boolean = false,
    /** What its long press does for the month: true to end its snooze, false to snooze it, null for neither; and whether that's a linked loan's extra payment. */
    val snooze: Boolean? = null,
    val loan: Boolean = false,
    /** A bank import's place for spending with no category yet ([isPlaceholder]): Needs a category counts what it holds. */
    val placeholder: Boolean = false,
)

/**
 * A group as the budget list draws it. [hidden] is the hidden categories' place at the list's end,
 * which is no group of the budget's: a group the person has given the same name is another one.
 */
@Immutable
internal data class GroupModel(val name: String, val rows: List<CategoryRowModel>, val hidden: Boolean = false,
                               /** The group's month totals as the engine adds them up (domain.rs `GroupSummary`), whichever of its rows a view shows. */
                               val assigned: Long = 0, val available: Long = 0) {
    /** What the list knows the group by (its band, whether it's folded): never the same for the hidden categories as for a named group. */
    val key: String get() = if (hidden) HiddenGroup else "group:$name"
}

@Immutable
internal data class BudgetModel(
    val rta: Long,
    val groups: List<GroupModel>,
    val uncategorized: Long,
    val uncategorizedCredit: Long,
    /** The engine's Needs-a-category set through today, or null when it couldn't be read. */
    val needsCategory: Uncategorized.Counts?,
    val shortfalls: List<Pair<String, Long>>,
    val futureAssigned: Long,
    val futureReadyToAssign: Long,
    val monthNote: String?,
    /** The longest figures each column must fit, for measuring its width once. */
    val widestAssigned: List<String>,
    /** The widest figures in the Available pills, and in the groups' totals over them, which have no pill round them. */
    val widestAvailable: List<String>, val widestAvailableTotal: List<String>,
)

/** The budget's groups in budget order, empty ones included (desktop's groupNames with empty). */
internal fun groupNames(budget: JSONObject): List<String> {
    val order = budget.optJSONArray("groupOrder") ?: JSONArray()
    val names = LinkedHashSet<String>()
    for (i in 0 until order.length()) order.optString(i).takeIf { it.isNotBlank() }?.let(names::add)
    budget.rows("categories").forEach { if (!it.optBoolean("hidden")) names.add(it.text("group", "Everyday")) }
    return names.toList()
}

/**
 * Whether [name] is the one the lists keep for the hidden categories' heading ([HiddenGroup]). No group
 * is given it: the desktop and iPhone apps would list a group so named under that heading.
 */
internal fun reservedGroupName(name: String): Boolean = name.trim() == HiddenGroup

/** Groups a new spending category can go in: every group but the credit card payments one
 *  (desktop's spendingGroups). A group asked for by name is kept even so. */
internal fun spendingGroupNames(budget: JSONObject, keeping: String? = null): List<String> {
    val ordinary = HashSet<String>()
    val payment = HashSet<String>()
    budget.rows("categories").forEach { (if (it.text("paymentAccountId").isEmpty()) ordinary else payment).add(it.text("group", "Everyday")) }
    return groupNames(budget).filter { it in ordinary || it !in payment || it == keeping }
}

/**
 * The engine's one Needs-a-category set through [today] (`needsCategory`, attention.rs), or null when
 * it couldn't be read: what needs a category is never counted any other way.
 */
internal suspend fun BudgetViewModel.needsCategory(today: String = java.time.LocalDate.now().toString()): Uncategorized.Counts? {
    // Budget and Accounts use the same engine result. The register requests a different
    // date range and keeps its own lines. A stale-query retry can move to a newer snapshot.
    val snapshot = state.value.budget ?: return null
    return pages.updating<Uncategorized.Counts?>("needsCategoryThrough", snapshot, today) {
        await("needsCategory", JSONObject().put("asOfDate", today)).getOrNull()
            ?.takeIf { state.value.budget === snapshot }?.let(Uncategorized.Counts::of)
    }
}

/**
 * Builds the list's model off the main thread, once per budget snapshot and month. [needsCategory] is
 * the engine's set read for the snapshot (`BudgetViewModel.needsCategory`); the list never counts it.
 */
internal fun buildBudgetModel(budget: JSONObject, summary: JSONObject, month: String, needsCategory: Uncategorized.Counts? = null): BudgetModel {
    val currency = budget.text("currency")
    val monthFirst = budget.text("dateFormat") == "mdy"
    val totals = HashMap<String, JSONObject>()
    summary.rows("categories").forEach { totals[it.text("id")] = it }
    val order = budget.optJSONArray("categoryOrder") ?: JSONArray()
    val ranks = HashMap<String, Int>(order.length())
    for (i in 0 until order.length()) ranks[order.optString(i)] = i
    val rows = budget.rows("categories").sortedBy { ranks[it.text("id")] ?: Int.MAX_VALUE }.map { category ->
        val id = category.text("id")
        val total = totals[id]
        val state = CategoryStatuses.of(total)
        val available = total?.optLong("available") ?: 0
        val assigned = total?.optLong("assigned") ?: 0
        // The engine's sentence for the row. A phone row says what a target still needs, an undated
        // balance's rest, how one in progress stands and what it holds beyond its target, never "Funded"
        // or "Fully spent", which the category's sheet says.
        val line = CategoryStatuses.line(total)?.takeIf { it.kind in RowLineKinds && (it.kind != "onTrack" || state.indicator == "progress") }
        val said = line?.text({ money(it, currency) }, monthFirst)
        // Request 69: what Reduce overfunding would take, said for a target of the category's own even
        // while it's snoozed (a card payment without one is counted by the Overfunded view, but has no target to be beyond).
        val spare = said?.takeIf { line.kind == "moreThanNeeded" }
        val words = said?.takeIf { line.kind != "moreThanNeeded" }
        val detail = when {
            state.status == "credit" -> Words[R.string.category_overspent_card]
            state.status == "negative" -> Words[R.string.category_overspent]
            words != null -> words
            // Information, not a problem: muted.
            spare != null -> spare
            state.snoozed -> Words[R.string.category_snoozed]
            else -> null
        }
        CategoryRowModel(
            id = id, name = category.text("name"), group = category.text("group", "Everyday"), hidden = category.optBoolean("hidden"),
            payment = category.text("paymentAccountId").isNotBlank(), detail = detail,
            tone = when (state.status) {
                "negative", "credit" -> Tone.Negative
                "underfunded" -> Tone.Warning
                else -> if (line?.kind == "onTrack") Tone.Positive else if (state.snoozed && words == null && spare == null) Tone.Snoozed else Tone.Muted
            },
            snoozed = state.snoozed, progress = state.progress, status = state.status, indicator = state.indicator,
            optionalBalance = state.eventually > 0,
            assigned = assigned, assignedText = money(assigned, currency), available = available, availableText = money(available, currency),
            underfunded = state.status == "underfunded", overfunded = (total?.optLong("removableSurplus") ?: 0L) > 0, moved = total?.optBoolean("moved") == true,
            // Only what a target asks for hides with Settings' "Show what's needed": "Snoozed" is a state, and stays,
            // as "more than needed" does (Request 69).
            needs = state.status != "credit" && state.status != "negative" && words != null,
            spare = spare, hasTarget = total?.optBoolean("hasTarget") == true,
            snooze = Snooze.isOn(total), loan = Snooze.isLoan(total),
            placeholder = isPlaceholder(id, category.text("name")),
        )
    }
    val byGroup = rows.filterNot { it.hidden }.groupBy { it.group }
    // The engine's totals: each group's over its categories that aren't hidden, and one entry for the hidden ones.
    val groupSums = summary.rows("groups").associateBy { it.optBoolean("hidden") to (if (it.optBoolean("hidden")) "" else it.text("name")) }
    fun group(name: String, rows: List<CategoryRowModel>, hidden: Boolean) = (groupSums[hidden to (if (hidden) "" else name)] ?: JSONObject())
        .let { GroupModel(name, rows, hidden, it.optLong("assigned"), it.optLong("available")) }
    val groups = groupNames(budget).map { group(it, byGroup[it].orEmpty(), hidden = false) } +
        rows.filter { it.hidden }.takeIf { it.isNotEmpty() }.let { hidden -> if (hidden == null) emptyList() else listOf(group(HiddenGroup, hidden, hidden = true)) }
    val groupTotals = groups.map { g -> money(g.assigned, currency) to money(g.available, currency) }
    fun widest(values: List<String>) = values.sortedByDescending { it.length }.take(2)
    val note = budget.rows("ynabMonths").firstOrNull { it.text("month").startsWith(month) }?.text("note")?.takeIf { it.isNotBlank() }
    return BudgetModel(
        rta = summary.optLong("readyToAssign"), groups = groups,
        uncategorized = summary.optLong("uncategorized"), uncategorizedCredit = summary.optLong("uncategorizedCredit"),
        needsCategory = needsCategory,
        shortfalls = summary.rows("futureShortfalls").map { it.text("month") to it.optLong("amount") },
        futureAssigned = summary.optLong("futureAssigned"), futureReadyToAssign = summary.optLong("futureReadyToAssign"),
        monthNote = note,
        widestAssigned = widest(rows.map { it.assignedText } + groupTotals.map { it.first } + money(0, currency)),
        widestAvailable = widest(rows.map { it.availableText } + money(summary.optLong("uncategorized"), currency)),
        widestAvailableTotal = widest(groupTotals.map { it.second }),
    )
}

/** The engine's row sentences a phone's budget row says ([CategoryStatuses.line]). */
private val RowLineKinds = setOf("needed", "eventually", "onTrack", "moreThanNeeded")

/** The views a phone's filter button offers, with what each counts. */
internal val BudgetViews = listOf("all" to R.string.view_all, "underfunded" to R.string.view_underfunded, "overfunded" to R.string.view_overfunded,
    "available" to R.string.view_available, "overspent" to R.string.view_overspent, "snoozed" to R.string.view_snoozed)

internal fun CategoryRowModel.inView(view: String) = when (view) {
    "underfunded" -> underfunded
    "overfunded" -> overfunded
    "available" -> available > 0
    "overspent" -> available < 0
    "snoozed" -> snoozed
    else -> true
}
