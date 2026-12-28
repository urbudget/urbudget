package app.urbudget.nativeapp.ui

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowRight
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.collapse
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.expand
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.onLongClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.ActivitySpending
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Subcategory
import app.urbudget.nativeapp.SubcategoryChoice
import app.urbudget.nativeapp.SubcategoryIndex
import app.urbudget.nativeapp.Words
import org.json.JSONObject
import java.lang.ref.WeakReference

/*
 * Request 35, the owner's decision of 18 December 2026 (docs/plans/2026-12-17-implementation/
 * subcategory-budget-rows.md): a category's subcategories show as rows under it on the budget, on
 * phones, tablets and folds. Only the parent is funded: a row says what was spent on it this month
 * and nothing else (no pill, target, status or warning). The rows come from the engine's
 * subcategoryActivity for the month, the read a category's sheet makes (ActivityByChild); whether a
 * category's rows are open is this device's own (SubcategoryFolds).
 */

/** A category's spending by subcategory for a month, as the budget has it: being read, read, or not to be had. */
internal sealed interface SubcategoryRead {
    object Pending : SubcategoryRead
    object Failed : SubcategoryRead
    data class Done(val spending: ActivitySpending) : SubcategoryRead
}

/**
 * One row under an open category: a subcategory ([Kind.Child]) with what it spent, the category's
 * spending with none ([Kind.Plain], "No subcategory"), or the way to add one ([Kind.Add]). [spent] is
 * Spending (spent positive, refunds negative), null while the month is still being read: a figure
 * is never guessed. [choice] is the register's for the row ([SubcategoryChoice]).
 */
@Immutable
internal data class SubcategoryBudgetRow(
    val kind: Kind, val categoryId: String, val choice: String, val subcategory: Subcategory?, val name: String,
    val archived: Boolean = false, val spent: Long? = null,
) {
    enum class Kind { Child, Plain, Add }
    /** Its place in the budget's list, beside its category's id. */
    val key: String get() = if (kind == Kind.Add) "subadd:$categoryId" else "sub:$categoryId:$choice"
    /** Its figure as Activity signs it: spending negative, a refund positive. */
    val activity: Long? get() = spent?.let { -it }
}

/**
 * What a category shows of its subcategories on the budget: its chevron ([open] or folded), how many
 * rows it has ([count], said after the name while folded: "Dining Out · 2"), and while open its [rows].
 */
@Immutable
internal data class SubcategoryFold(val open: Boolean, val count: Int, val rows: List<SubcategoryBudgetRow>)

internal object SubcategoryRows {
    /**
     * Whether [id]'s month is read: it can have subcategories and has some, and it's open, or all of
     * its subcategories are archived (whose spending this month decides whether it has a chevron).
     */
    fun needsRead(index: SubcategoryIndex, id: String, open: Boolean): Boolean {
        if (!index.canHaveChildren(id)) return false
        val all = index.children(id)
        return all.isNotEmpty() && (open || all.all { it.archived })
    }

    /**
     * Whether the month is read at all: a category the list shows needs it ([needsRead]). A hidden one
     * counts only while hidden categories show, and none in a group that's folded ([folded], by its
     * key: GroupModel.key).
     */
    fun wanted(budget: JSONObject, index: SubcategoryIndex, showHidden: Boolean, folded: Collection<String> = emptyList(), isOpen: (String) -> Boolean): Boolean =
        budget.rows("categories").any { c ->
            val hidden = c.optBoolean("hidden")
            (showHidden || !hidden) && (if (hidden) HiddenGroup else "group:${c.text("group", "Everyday")}") !in folded &&
                c.text("id").let { needsRead(index, it, isOpen(it)) }
        }

    /**
     * [id]'s chevron and rows, or null for none: it can't have subcategories (a card payment, a
     * placeholder), or it has no active one and no archived one that spent this month. Open, its
     * rows are its active subcategories in their saved order, then archived ones that spent this
     * month, then No subcategory when the category spent without one, then Add. Together they're its
     * Activity: what Activity counts beyond Spending (money moved to or from investments) is the
     * category's own, with no subcategory. While [read] is [SubcategoryRead.Pending] the active ones
     * show with no figure; a read that failed shows none.
     */
    fun fold(index: SubcategoryIndex, id: String, open: Boolean, read: SubcategoryRead): SubcategoryFold? {
        if (!index.canHaveChildren(id)) return null
        val all = index.children(id)
        val spending = (read as? SubcategoryRead.Done)?.spending
        val spent = spending?.rows.orEmpty().associate { it.choice to it.amount }
        val active = all.filter { !it.archived }
        val archived = all.filter { it.archived && it.id in spent }
        if (active.isEmpty() && archived.isEmpty()) return null
        val count = active.size + archived.size
        if (!open || read is SubcategoryRead.Failed) return SubcategoryFold(open, count, emptyList())
        val children = active.map { child(index, id, it, spending?.let { _ -> spent[it.id] ?: 0L }) } +
            archived.map { child(index, id, it, spent.getValue(it.id)) }
        val rows = buildList {
            addAll(children)
            if (spending != null) {
                // The category's own, as the engine works it out: its Activity less what the subcategories spent.
                val own = spending.own
                if (SubcategoryChoice.PLAIN in spent || own != 0L)
                    add(SubcategoryBudgetRow(SubcategoryBudgetRow.Kind.Plain, id, SubcategoryChoice.PLAIN, null, Words[R.string.subcategory_none], spent = own))
            }
            add(SubcategoryBudgetRow(SubcategoryBudgetRow.Kind.Add, id, "", null, Words[R.string.subcategory_add]))
        }
        return SubcategoryFold(true, count, rows)
    }

    private fun child(index: SubcategoryIndex, parent: String, s: Subcategory, spent: Long?) =
        SubcategoryBudgetRow(SubcategoryBudgetRow.Kind.Child, parent, s.id, s, index.displayName(s), s.archived, spent)

    /** A row's figure: "Spent $95.00", masked as Activity is while amounts are hidden. */
    fun figure(spent: Long, currency: String): String = Words[R.string.subcategory_row_spent, Money.format(spent, currency)]

    /**
     * What TalkBack says for a row: its name (and Archived), then its spending with the month, then
     * whose subcategory it is: "Produce, spent $95.00 in December 2026, subcategory of Groceries".
     * "Amount hidden" for the figure while amounts are hidden.
     */
    fun spoken(row: SubcategoryBudgetRow, parent: String, month: String, currency: String): String = spokenAmounts(listOfNotNull(
        row.name,
        Words[R.string.subcategory_archived].takeIf { row.archived },
        row.spent?.let { Words[R.string.subcategory_row_spent_in, Money.format(it, currency), monthLabel(month)] },
        Words[R.string.subcategory_of, parent],
    ).joinToString(", "))
}

/** An item of a group's part of the budget's table: a category, or one of the rows under it. */
internal sealed interface TableLine {
    val key: String
    /** The group's last item: it draws no line under it. */
    val last: Boolean
    data class Category(val row: CategoryRowModel, val fold: SubcategoryFold?, override val last: Boolean) : TableLine {
        override val key: String get() = row.id
    }
    /** [closes]: its category's last row, whose line under it runs from the gutter, as a category's own does, so the next category doesn't read as one of them. */
    data class Child(val parent: CategoryRowModel, val row: SubcategoryBudgetRow, override val last: Boolean, val closes: Boolean = false) : TableLine {
        override val key: String get() = row.key
    }
}

/**
 * A group's items in the list's order, from the categories the budget's view shows ([rows], already
 * filtered): each category, then its rows while it's open. A category the view leaves out, or that's
 * hidden, takes its rows with it.
 */
internal fun tableLines(rows: List<CategoryRowModel>, fold: (CategoryRowModel) -> SubcategoryFold?): List<TableLine> {
    val lines = ArrayList<TableLine>(rows.size)
    rows.forEach { row ->
        val f = fold(row)
        lines += TableLine.Category(row, f, false)
        f?.rows?.let { children -> children.forEachIndexed { i, child -> lines += TableLine.Child(row, child, false, closes = i == children.lastIndex) } }
    }
    if (lines.isNotEmpty()) lines[lines.lastIndex] = when (val end = lines.last()) {
        is TableLine.Category -> end.copy(last = true)
        is TableLine.Child -> end.copy(last = true)
    }
    return lines
}

/**
 * The budget's reads of spending by subcategory, kept for the budget that's open (BudgetScreen keeps
 * it in the view model's pages): one per month and revision, with every category's rows
 * (`subcategoryActivity`). A month's last answer stands in while a later revision's is read, so rows
 * keep their place after an edit; another month's never does. Read while composing, the list follows it.
 */
internal class SubcategoryReads {
    /** [categories]: each category's rows, by its id; null when the read failed. */
    private class Entry(val revision: WeakReference<Any>, val categories: Map<String, ActivitySpending>?)
    private val months = mutableStateMapOf<String, Entry>()

    /**
     * What [category] spent in [month] by subcategory, as last read: [SubcategoryRead.Pending] if it
     * never was, or got its first subcategory since.
     */
    fun read(category: String, month: String): SubcategoryRead {
        val entry = months[month] ?: return SubcategoryRead.Pending
        val categories = entry.categories ?: return SubcategoryRead.Failed
        return categories[category]?.let(SubcategoryRead::Done) ?: SubcategoryRead.Pending
    }
    /** Whether [month] has been read for this [revision] (the budget snapshot): it's read once. */
    fun isCurrent(month: String, revision: Any): Boolean = months[month]?.revision?.get() === revision
    fun put(month: String, revision: Any, categories: Map<String, ActivitySpending>?) { months[month] = Entry(WeakReference(revision), categories) }
}

/**
 * How far a subcategory's row is set in: one level deeper than its category's name, which starts at
 * the gutter as its siblings' do, to the edge the group names start at (a group's chevron and gap).
 */
private val SubcategoryIndent = Gutter + 26.dp

/**
 * The small chevron after a category's name and count that opens and folds its subcategory rows
 * (Request 67): down while they show, to the side (mirrored right to left) while they're folded. A
 * button with its expanded state, "Show subcategories of Groceries" or "Hide …". It's drawn no taller
 * than the name's line, so the row keeps its siblings' height; a touch near it still reaches it, as
 * Compose widens a small control's touch area to 48dp where nothing else takes the touch.
 */
@Composable
internal fun SubcategoryChevron(open: Boolean, name: String, count: Int, toggle: () -> Unit) {
    val label = stringResource(if (open) R.string.subcategory_hide else R.string.subcategory_show, name)
    val counted = Words.count(R.plurals.subcategory_count, count.toLong())
    Box(Modifier.padding(start = 2.dp).size(width = 28.dp, height = 24.dp).clip(RoundedCornerShape(8.dp)).testTag("subcategory-fold")
        .clickable(role = Role.Button, onClickLabel = label, onClick = toggle)
        .semantics {
            contentDescription = label
            stateDescription = counted
            if (open) collapse { toggle(); true } else expand { toggle(); true }
        }, contentAlignment = Alignment.Center) {
        Icon(if (open) Icons.Outlined.KeyboardArrowDown else Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.size(20.dp), tint = ur.text2)
    }
}

/**
 * A subcategory's row under its category (or No subcategory): its name, Archived when it is, and
 * what it spent this month in the secondary style, where the category's figures sit. It never has a
 * pill, a target, a status or a warning. A tap opens its transactions for the month; a long press
 * offers Rename and Archive (Restore for an archived one), Settings' own actions. At large text the
 * name wraps and the figure goes under it rather than being cut.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun SubcategoryBudgetLine(row: SubcategoryBudgetRow, parent: String, month: String, currency: String, last: Boolean, open: () -> Unit,
                                   rename: (() -> Unit)?, archive: (() -> Unit)?, restore: (() -> Unit)?, closes: Boolean = false) {
    var menu by remember { mutableStateOf(false) }
    val hasMenu = rename != null || archive != null || restore != null
    val spoken = SubcategoryRows.spoken(row, parent, month, currency)
    val openLabel = stringResource(R.string.common_open_named, row.name)
    val menuLabel = stringResource(R.string.common_actions_for, row.name)
    Column(Modifier.background(ur.surface)) {
        Box {
            Row(Modifier.fillMaxWidth().testTag("subcategory-row:${row.key}")
                .combinedClickable(onClickLabel = openLabel, onClick = open, onLongClickLabel = if (hasMenu) menuLabel else null,
                    onLongClick = if (hasMenu) ({ menu = true }) else null)
                // The row says itself in one go; its tap and long press stay.
                .clearAndSetSemantics {
                    contentDescription = spoken
                    role = Role.Button
                    onClick(openLabel) { open(); true }
                    if (hasMenu) onLongClick(menuLabel) { menu = true; true }
                }
                .heightIn(min = 48.dp).padding(start = SubcategoryIndent, end = Gutter, top = 7.dp, bottom = 7.dp), verticalAlignment = Alignment.CenterVertically) {
                val measurer = rememberTextMeasurer()
                val nameStyle = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.Normal)
                val name = Money.own(row.name)
                val figure = row.spent?.let { SubcategoryRows.figure(it, currency) }
                BesideOrUnder(Modifier.weight(1f), underAtEnd = true, fits = { room -> measurer.keepsWords(name, nameStyle, room, 2) }, start = {
                    Column(verticalArrangement = Arrangement.spacedBy(1.dp)) {
                        Text(name, style = nameStyle, color = ur.text2, maxLines = 3, overflow = TextOverflow.Ellipsis)
                        if (row.archived) Text(stringResource(R.string.subcategory_archived), style = MaterialTheme.typography.bodySmall, color = ur.muted)
                    }
                }) {
                    if (figure != null) Text(figure, style = MaterialTheme.typography.bodyMedium.merge(Tabular), color = ur.muted, maxLines = 1)
                }
            }
            if (hasMenu) UrMenu(menu, { menu = false }) {
                rename?.let { act -> UrMenuItem(text = { Text(stringResource(R.string.subcategory_rename, row.name)) }, leadingIcon = { Icon(Icons.Outlined.Edit, null) },
                    onClick = { menu = false; act() }) }
                archive?.let { act -> UrMenuItem(text = { Text(stringResource(R.string.subcategory_archive, row.name)) }, leadingIcon = { Icon(Icons.Outlined.Archive, null) },
                    onClick = { menu = false; act() }) }
                restore?.let { act -> UrMenuItem(text = { Text(stringResource(R.string.subcategory_restore, row.name)) }, leadingIcon = { Icon(Icons.Outlined.Unarchive, null) },
                    onClick = { menu = false; act() }) }
            }
        }
        if (!last) Hairline(start = if (closes) Gutter else SubcategoryIndent)
    }
}

/** "+ Add subcategory" at the end of an open category's rows ([closes]: its line under it runs from the gutter). */
@Composable
internal fun AddSubcategoryLine(parent: String, last: Boolean, closes: Boolean = true, add: () -> Unit) {
    val label = stringResource(R.string.subcategory_add_to, parent)
    Column(Modifier.background(ur.surface)) {
        Row(Modifier.fillMaxWidth().clickable(role = Role.Button, onClickLabel = label, onClick = add).semantics { contentDescription = label }
            .heightIn(min = 48.dp).padding(start = SubcategoryIndent - 2.dp, end = Gutter, top = 6.dp, bottom = 6.dp).testTag("subcategory-add"),
            verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Outlined.Add, null, Modifier.size(18.dp), tint = ur.accent)
            Text(stringResource(R.string.subcategory_add), Modifier.padding(start = 6.dp), style = MaterialTheme.typography.bodyMedium, color = ur.accent,
                fontWeight = FontWeight.SemiBold)
        }
        if (!last) Hairline(start = if (closes) Gutter else SubcategoryIndent)
    }
}

/**
 * Adding a subcategory from the budget: a name and Add. It's Settings' own create action with its
 * rules (SubcategoriesEditor): the engine's name checks, one Undo step, and for a budget's first
 * subcategory the newer format's review (BudgetViewModel's reviewed change), never a write without
 * it. Declined or refused, the sheet stays with what was typed; added, [added] opens the category's rows.
 */
@Composable
internal fun AddSubcategoryDialog(category: JSONObject, budget: JSONObject, vm: BudgetViewModel, close: () -> Unit, added: () -> Unit) {
    val toast = LocalToast.current
    val id = category.text("id")
    val parent = category.text("name")
    var name by remember { mutableStateOf("") }
    // A new one's id, allocated once per name: a retry after a failure is the same subcategory, never a second.
    var pending by remember { mutableStateOf("" to newSubcategoryId()) }
    var sending by remember { mutableStateOf(false) }
    FormDialog(stringResource(R.string.subcategory_new), rememberLeave(changed(name), close), stringResource(R.string.common_add), enabled = name.isNotBlank() && !sending, onConfirm = {
        val trimmed = name.trim()
        if (trimmed.isNotEmpty() && !sending) {
            if (pending.first != trimmed) pending = trimmed to newSubcategoryId()
            val action = createSubcategoryAction(pending.second, id, trimmed)
            withCurrentBudget(budget, vm) {
                sending = true
                vm.runCommand("workflow", JSONObject().put("action", action), onFailure = { sending = false }) {
                    toast(Words[R.string.subcategory_added, trimmed, parent], false)
                    added(); close()
                }
            }
        }
    }) {
        Text(stringResource(R.string.subcategories_explain, parent), color = ur.text2, style = MaterialTheme.typography.bodyMedium)
        Field(name, { name = it }, stringResource(R.string.subcategory_name), modifier = Modifier.testTag("subcategory-budget-new"))
    }
}
