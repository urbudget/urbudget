package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.supportsPlans

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.CategoryStatuses
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Subcategory
import app.urbudget.nativeapp.SubcategoryIndex
import app.urbudget.nativeapp.Words
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.util.UUID

/*
 * Subcategories on Android (Request 35): the category list that offers them, a category's own list
 * to manage them, and the review-only choice brief 04's bank text review puts in a transaction
 * form's extra fields.
 */

/**
 * A category list's subcategories, for a spending line: [selected] is the line's child as it is
 * (kept and shown, archived too, while its category stays chosen); [eligible] whether the line can
 * carry one. Choosing a child calls [pick] with its category; the category alone is the list's own
 * `onPick`, which clears the detail.
 */
internal class ChildOffer(val selected: String?, val eligible: Boolean, val pick: (category: String, subcategory: String) -> Unit)

private data class ChildEntry(val sub: Subcategory, val name: String, val path: String, val search: String)
private data class ParentEntry(val id: String, val name: String, val available: Long?, val status: String, val search: String, val children: List<ChildEntry>)
private data class ParentGroup(val name: String, val hidden: Boolean, val entries: List<ParentEntry>)

/**
 * [CategoryPickerSheet] with [ChildOffer]: each category stays a choice of its own, and its active
 * subcategories list under it once its own button opens them. A search finds a child by its name
 * or its whole path, shown with its category's Available named as the category's.
 */
@Composable
internal fun CategoryAndChildrenSheet(budget: JSONObject, summary: JSONObject?, month: String, selected: String, title: String,
                                      includeUnassigned: Boolean, includeUncategorized: Boolean, includePayment: Boolean,
                                      top: (@Composable () -> Unit)?, onPick: (String) -> Unit, children: ChildOffer, onDismiss: () -> Unit, includeHidden: Boolean = true) {
    val currency = budget.text("currency")
    var search by remember { mutableStateOf("") }
    val index = remember(budget) { SubcategoryIndex.of(budget) }
    val own = children.selected?.let(index::get)
    // The line's own child shows as chosen while it holds under the category.
    val holds = own != null && own.categoryId == selected && children.eligible
    var opened by remember { mutableStateOf(if (holds) setOf(own!!.categoryId) else emptySet()) }
    val language = languageKey()
    val groups by produceState(emptyList<ParentGroup>(), budget, summary, month, includePayment, includeHidden, children.eligible, holds, language) {
        value = withContext(Dispatchers.Default) {
            val totals = summary?.rows("categories")?.associateBy { it.text("id") }.orEmpty()
            orderedGroups(budget) { (includePayment || it.text("paymentAccountId").isBlank()) && (includeHidden || !it.optBoolean("hidden")) }.map { group ->
                ParentGroup(group.name, group.hidden, group.categories.map { c ->
                    val id = c.text("id")
                    val list = if (!children.eligible) emptyList() else index.activeChildren(id) + listOfNotNull(own?.takeIf { holds && it.archived && it.categoryId == id })
                    ParentEntry(id, c.text("name"), totals[id]?.optLong("available"), CategoryStatuses.of(totals[id]).status,
                        "${c.text("name")} ${group.name}".lowercase(),
                        list.map { s -> val path = index.pathText(s); ChildEntry(s, index.displayName(s), path, "${s.name} ${c.text("name")} › ${s.name}".lowercase()) })
                })
            }
        }
    }
    val q = search.trim().lowercase()
    // While any row can list its subcategories, every row keeps the room of that button, so the
    // pills and ticks stay in one column (A6-F18).
    val slot = q.isEmpty() && groups.any { g -> g.entries.any { it.children.isNotEmpty() } }
    UrSheet(onDismiss) {
        SheetHeader(title, onDismiss, null, null)
        SearchField(search, { search = it }, stringResource(R.string.category_search), Modifier.padding(horizontal = Gutter))
        LazyColumn(Modifier.fillMaxWidth().height(screenHeight() * .66f).testTag("category-picker"), contentPadding = PaddingValues(top = 8.dp, bottom = 24.dp)) {
            if (top != null && q.isEmpty()) item(key = "top") { top() }
            if (includeUnassigned && q.isEmpty()) item(key = "unassigned") {
                ChoiceRow(stringResource(R.string.category_unassigned), stringResource(R.string.unassigned_available_to_assign), summary?.optLong("readyToAssign"), null, currency, selected == Unassigned, slot = slot) { onPick(Unassigned) }
            }
            if (includeUncategorized && q.isEmpty()) item(key = "uncategorized") { ChoiceRow(stringResource(R.string.category_uncategorized), null, null, null, currency, selected == "", slot = slot) { onPick("") } }
            var any = false
            groups.forEach { group ->
                val shown = if (q.isEmpty()) group.entries else group.entries.filter { q in it.search || it.children.any { c -> q in c.search } }
                if (shown.isEmpty()) return@forEach
                any = true
                item(key = if (group.hidden) "hidden" else "g:${group.name}", contentType = "group") {
                    Text((if (group.hidden) groupTitle(HiddenGroup) else group.name).uppercase(), Modifier.fillMaxWidth().background(ur.surface2).padding(horizontal = 20.dp, vertical = 8.dp),
                        style = MaterialTheme.typography.labelSmall, color = ur.muted, letterSpacing = headerTracking)
                }
                shown.forEach { entry ->
                    val searching = q.isNotEmpty()
                    if (!searching || q in entry.search) item(key = "c:${entry.id}", contentType = "category") {
                        val open = entry.id in opened
                        ChoiceRow(entry.name, null, entry.available, entry.status, currency, selected == entry.id && !holds,
                            count = if (searching) 0 else entry.children.size, open = open, toggle = { opened = if (open) opened - entry.id else opened + entry.id }, slot = slot) { onPick(entry.id) }
                    }
                    val listed = when {
                        searching -> entry.children.filter { q in it.search }
                        entry.id in opened -> entry.children
                        else -> emptyList()
                    }
                    items(listed, key = { "s:${it.sub.id}" }, contentType = { "subcategory" }) { child ->
                        // Under its category it's named alone (TalkBack hears the path); found by search, by its path, with
                        // its category's Available as the category's.
                        ChoiceRow(if (searching) child.path else child.name, if (child.sub.archived) stringResource(R.string.subcategory_archived) else null,
                            if (searching) entry.available else null, entry.status, currency, holds && child.sub.id == own?.id,
                            nested = !searching, spoken = child.path, amountOwner = entry.name, slot = slot) { children.pick(entry.id, child.sub.id) }
                    }
                }
            }
            if (!any && q.isNotEmpty()) item(key = "none") { Text(stringResource(R.string.category_search_none, search), Modifier.padding(24.dp), color = ur.muted) }
        }
    }
}

/** One choice in the list: a category (with the button that lists its subcategories when it has any) or a subcategory. */
@Composable
private fun ChoiceRow(name: String, detail: String?, available: Long?, status: String?, currency: String, chosen: Boolean, count: Int = 0, open: Boolean = false,
                      toggle: (() -> Unit)? = null, nested: Boolean = false, spoken: String? = null, amountOwner: String? = null, slot: Boolean = false, pick: () -> Unit) {
    val expands = toggle != null && count > 0
    val countText = if (count > 0) Words.count(R.plurals.subcategory_count, count.toLong()) else null
    // A subcategory says all of itself in one description (its pill's figure is its category's).
    val description = spoken?.let { childSpoken(it, detail, amountOwner, available, currency) }
    Row(Modifier.fillMaxWidth().heightIn(min = 54.dp), verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.weight(1f).clickable(onClick = pick).heightIn(min = 54.dp)
            .padding(start = if (nested) 40.dp else 20.dp, end = if (expands || slot) 0.dp else 20.dp, top = 8.dp, bottom = 8.dp)
            .semantics(mergeDescendants = true) {
                description?.let { contentDescription = it }
                if (countText != null) stateDescription = countText
                if (chosen) selected = true
            }, verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                // Whole, on as many lines as it takes, as the subcategory manager shows it: a long
                // name cut at two lines at a large font left the choice unreadable.
                Text(Money.own(name), style = MaterialTheme.typography.bodyLarge,
                    fontWeight = if (chosen) FontWeight.Bold else FontWeight.Medium, color = ur.text)
                detail?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = ur.muted) }
            }
            if (chosen) Icon(Icons.Outlined.Check, null, Modifier.padding(end = 8.dp), tint = ur.accent)
            if (available != null) {
                // Said in the row's description for a subcategory, so the pill adds nothing of its own there.
                val pill = if (description != null) Modifier.clearAndSetSemantics { } else Modifier
                AvailablePill(available, currency, status ?: if (available < 0) "negative" else if (available > 0) "positive" else "zero", pill)
            }
        }
        if (expands) {
            val label = stringResource(if (open) R.string.subcategory_hide else R.string.subcategory_show, name)
            IconButton(toggle!!, Modifier.padding(end = 4.dp).size(48.dp).testTag("subcategories-toggle")) {
                Icon(if (open) Icons.Outlined.ExpandLess else Icons.Outlined.ExpandMore, label, tint = ur.muted)
            }
        } else if (slot) Spacer(Modifier.width(52.dp))
    }
}

/**
 * What TalkBack says for a subcategory row (plan section 10, as the desktop's option reads): its
 * [path]; its [detail] (Archived); and when a search lists it with its category's Available, that
 * the figure is [owner]'s, with the figure ("Amount hidden" while amounts are hidden). Whether it's
 * the line's own is the row's selected state.
 */
internal fun childSpoken(path: String, detail: String?, owner: String?, available: Long?, currency: String): String {
    val figure = if (owner == null || available == null) emptyList()
        else listOf(Words[R.string.subcategory_available_in, owner], if (AmountPrivacy.hidden) Words[R.string.privacy_amount_hidden] else Money.exact(available, currency))
    return (listOfNotNull(path, detail) + figure).joinToString(", ")
}

/** A category's sheet row that opens its subcategories, for an ordinary category. */
@Composable
internal fun SubcategoriesRow(category: JSONObject, budget: JSONObject, modifier: Modifier = Modifier, open: () -> Unit) {
    val index = remember(budget) { SubcategoryIndex.of(budget) }
    val id = category.text("id")
    if (!budget.supportsPlans || !index.canHaveChildren(id)) return
    val active = index.activeChildren(id)
    ListCard(modifier) {
        ListRow(stringResource(R.string.subcategories_title), subtitle = active.joinToString(", ") { index.displayName(it) }.ifBlank { null },
            icon = Icons.Outlined.AccountTree, iconTint = ur.text2, iconFill = ur.zeroSoft, onClick = open, subtitleLines = 2)
    }
}

/**
 * A category's subcategories: add, rename, archive and restore them (the engine's createSubcategory,
 * renameSubcategory and setSubcategoryArchived). They're labels on its spending: money, targets and
 * Available stay the category's, so there's no delete and no moving one to another category.
 * Active ones in their saved order, archived ones behind a disclosure.
 */
@Composable
internal fun SubcategoriesEditor(category: JSONObject, budget: JSONObject, vm: BudgetViewModel, back: () -> Unit, close: () -> Unit) {
    val toast = LocalToast.current
    val guide = LocalGuide.current
    val index = remember(budget) { SubcategoryIndex.of(budget) }
    val id = category.text("id")
    val all = index.children(id)
    val active = all.filter { !it.archived }
    val archived = all.filter { it.archived }
    var name by remember { mutableStateOf("") }
    // A new one's id, allocated once per name: a retry after a failure is the same subcategory, never a second.
    var pending by remember { mutableStateOf("" to newSubcategoryId()) }
    var renaming by remember { mutableStateOf<Subcategory?>(null) }
    var showArchived by remember { mutableStateOf(false) }
    // The engine's refusal (a name already used, say) shows as every change's does; what was typed stays.
    fun run(action: JSONObject, message: String, done: () -> Unit = {}) = withCurrentBudget(budget, vm) {
        vm.runCommand("workflow", JSONObject().put("action", action)) { toast(message, false); done() }
    }
    val leave = rememberLeave(name.isNotBlank(), close)
    UrSheet(leave) {
        SheetHeader(stringResource(R.string.subcategories_title), leave, null, null, onBack = { leave.to(back) })
        LazyColumn(Modifier.fillMaxWidth().heightIn(max = screenHeight() * .8f).testTag("subcategories"),
            contentPadding = PaddingValues(start = 18.dp, end = 18.dp, bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            item {
                Column {
                    Text(stringResource(R.string.subcategories_explain, category.text("name")), color = ur.text2, style = MaterialTheme.typography.bodyMedium)
                    // Learn's example of Food with Groceries and Coffee (guide/content.rs, Request 35).
                    if (guide != null) TextButton({ guide.openLearn("subcategories") }, Modifier.heightIn(min = 48.dp).testTag("subcategory-learn"),
                        contentPadding = PaddingValues(horizontal = 0.dp)) {
                        Text(stringResource(R.string.guide_learn_more), color = ur.accent, fontWeight = FontWeight.SemiBold)
                    }
                }
            }
            if (active.isNotEmpty()) item {
                ListCard {
                    active.forEachIndexed { i, s -> SubcategoryLine(index.displayName(s), s, divider = i < active.lastIndex, rename = { renaming = s }) {
                        run(archiveSubcategoryAction(s.id, true), Words[R.string.subcategory_archived_done, s.name])
                    } }
                }
            }
            item {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.weight(1f)) { Field(name, { name = it }, stringResource(R.string.subcategory_new), modifier = Modifier.testTag("subcategory-new")) }
                    Spacer(Modifier.width(8.dp))
                    SecondaryButton(stringResource(R.string.common_add), {
                        val trimmed = name.trim()
                        if (trimmed.isNotEmpty()) {
                            if (pending.first != trimmed) pending = trimmed to newSubcategoryId()
                            run(createSubcategoryAction(pending.second, id, trimmed),
                                Words[R.string.subcategory_added, trimmed, category.text("name")]) { name = ""; pending = "" to newSubcategoryId() }
                        }
                    }, enabled = name.isNotBlank(), icon = Icons.Outlined.Add)
                }
            }
            if (archived.isNotEmpty()) {
                item {
                    // At the sheet's edge, as Learn more above it is, not 12dp in.
                    TextButton({ showArchived = !showArchived }, Modifier.heightIn(min = 48.dp), contentPadding = PaddingValues(horizontal = 0.dp)) {
                        Icon(if (showArchived) Icons.Outlined.ExpandLess else Icons.Outlined.ExpandMore, null, tint = ur.muted)
                        Spacer(Modifier.width(6.dp))
                        Text(Words.count(R.plurals.subcategories_archived, archived.size.toLong()), color = ur.muted)
                    }
                }
                if (showArchived) item {
                    ListCard {
                        archived.forEachIndexed { i, s -> SubcategoryLine(index.displayName(s), s, divider = i < archived.lastIndex, rename = null) {
                            run(archiveSubcategoryAction(s.id, false), Words[R.string.subcategory_restored_done, s.name])
                        } }
                    }
                }
            }
        }
    }
    renaming?.let { s -> RenameSubcategoryDialog(s, budget, vm) { renaming = null } }
}

/** A new subcategory's id. */
internal fun newSubcategoryId() = "sc-${UUID.randomUUID()}"

/** The engine's action that adds [name] under [categoryId] as subcategory [id]: Settings' and the budget's alike. */
internal fun createSubcategoryAction(id: String, categoryId: String, name: String): JSONObject =
    JSONObject().put("type", "createSubcategory").put("id", id).put("categoryId", categoryId).put("name", name)

/** The engine's action that archives subcategory [id] ([archived]) or restores it. */
internal fun archiveSubcategoryAction(id: String, archived: Boolean): JSONObject =
    JSONObject().put("type", "setSubcategoryArchived").put("id", id).put("archived", archived)

/** The engine's action that renames subcategory [id]. */
internal fun renameSubcategoryAction(id: String, name: String): JSONObject =
    JSONObject().put("type", "renameSubcategory").put("id", id).put("name", name)

/**
 * Archives or restores [s] from outside its category's settings (a budget row's menu), with Settings'
 * rule and message: archived, it stays on past lines and drops out of the entry pickers.
 */
internal fun setSubcategoryArchived(s: Subcategory, archived: Boolean, budget: JSONObject, vm: BudgetViewModel, toast: (String, Boolean) -> Unit) =
    withCurrentBudget(budget, vm) {
        vm.runCommand("workflow", JSONObject().put("action", archiveSubcategoryAction(s.id, archived))) {
            toast(Words[if (archived) R.string.subcategory_archived_done else R.string.subcategory_restored_done, s.name], false)
        }
    }

/** Renaming a subcategory, from its settings or its budget row's menu: the engine checks the name, and a refusal keeps what was typed. */
@Composable
internal fun RenameSubcategoryDialog(s: Subcategory, budget: JSONObject, vm: BudgetViewModel, close: () -> Unit) {
    val toast = LocalToast.current
    var text by remember(s.id) { mutableStateOf(s.name) }
    FormDialog(stringResource(R.string.subcategory_rename_title), rememberLeave(changed(text), close), onConfirm = {
        val trimmed = text.trim()
        if (trimmed.isEmpty() || trimmed == s.name) close()
        else withCurrentBudget(budget, vm) {
            vm.runCommand("workflow", JSONObject().put("action", renameSubcategoryAction(s.id, trimmed))) { toast(Words[R.string.subcategory_renamed, trimmed], false); close() }
        }
    }, enabled = text.isNotBlank()) {
        Field(text, { text = it }, stringResource(R.string.subcategory_name), modifier = Modifier.testTag("subcategory-rename"))
    }
}

@Composable
private fun SubcategoryLine(name: String, s: Subcategory, divider: Boolean, rename: (() -> Unit)?, archive: () -> Unit) {
    Column {
        Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            // Every word of a long name, as the person wrote it.
            Text(Money.own(name), Modifier.weight(1f).padding(vertical = 10.dp), style = MaterialTheme.typography.bodyLarge, color = ur.text)
            if (rename != null) IconButton(rename, Modifier.size(48.dp)) { Icon(Icons.Outlined.Edit, stringResource(R.string.subcategory_rename, name), tint = ur.text2) }
            IconButton(archive, Modifier.size(48.dp)) {
                if (s.archived) Icon(Icons.Outlined.Unarchive, stringResource(R.string.subcategory_restore, name), tint = ur.text2)
                else Icon(Icons.Outlined.Archive, stringResource(R.string.subcategory_archive, name), tint = ur.text2)
            }
        }
        if (divider) Hairline(start = 16.dp)
    }
}

/**
 * Brief 04's review-only subcategory decision for a line under review: left [Untouched] (the
 * proposal's own stands, and may be refilled), the category alone on purpose ([ParentOnly], which
 * suppresses refilling even for the same category), or one active child chosen ([Child]).
 */
sealed interface ReviewSubcategory {
    object Untouched : ReviewSubcategory
    object ParentOnly : ReviewSubcategory
    data class Child(val id: String) : ReviewSubcategory
}

/** The line a [TransactionDialog] is editing, for another form's fields inside it (its `extraFields`):
 * its category, and whether a subcategory can go with it here. */
internal data class EditorLine(val budget: JSONObject, val categoryId: String, val eligible: Boolean)
internal val LocalEditorLine = compositionLocalOf<EditorLine?> { null }

/**
 * The review-only subcategory row for [TransactionDialog]'s `extraFields` (brief 04; the form itself
 * stays parent-only there, with `allowSubcategories = false`). It reads the form's category from
 * [LocalEditorLine] and offers No subcategory and that category's active children. [suggested] is
 * the proposal's child, shown while [value] is Untouched. A Child that no longer holds under the
 * category shows Subcategory unavailable; what to fall back to stays the review's.
 */
@Composable
internal fun SubcategoryReviewPicker(value: ReviewSubcategory, suggested: String?, onChange: (ReviewSubcategory) -> Unit) {
    val line = LocalEditorLine.current ?: return
    val index = remember(line.budget) { SubcategoryIndex.of(line.budget) }
    if (!line.eligible || !index.canHaveChildren(line.categoryId)) return
    val options = index.activeChildren(line.categoryId)
    val shownId = when (value) { is ReviewSubcategory.Child -> value.id; ReviewSubcategory.ParentOnly -> null; ReviewSubcategory.Untouched -> suggested }
    val shown = shownId?.let(index::get)?.takeIf { it.categoryId == line.categoryId && !it.archived }
    var picking by remember { mutableStateOf(false) }
    ListCard {
        FormRow(Icons.Outlined.AccountTree, stringResource(R.string.subcategory_label),
            when { shown != null -> index.displayName(shown); shownId != null -> stringResource(R.string.subcategory_unavailable); else -> stringResource(R.string.subcategory_none) },
            stringResource(R.string.subcategory_none), modifier = Modifier.testTag("review-subcategory")) { picking = true }
    }
    if (picking) UrSheet({ picking = false }) {
        SheetHeader(stringResource(R.string.subcategory_label), { picking = false }, null, null)
        LazyColumn(Modifier.fillMaxWidth().heightIn(max = screenHeight() * .6f), contentPadding = PaddingValues(bottom = 24.dp)) {
            item(key = "none") { ChoiceRow(stringResource(R.string.subcategory_none), null, null, null, "", shown == null && value != ReviewSubcategory.Untouched) { onChange(ReviewSubcategory.ParentOnly); picking = false } }
            items(options, key = { it.id }) { s ->
                ChoiceRow(index.displayName(s), null, null, null, "", shown?.id == s.id, spoken = index.pathText(s)) { onChange(ReviewSubcategory.Child(s.id)); picking = false }
            }
        }
    }
}
