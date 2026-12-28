package app.urbudget.nativeapp.ui

import androidx.compose.animation.*
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.outlined.AutoAwesome
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material.icons.outlined.UnfoldMore
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.urbudget.nativeapp.BankReviewRow
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.Filing
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.SubcategoryIndex
import app.urbudget.nativeapp.Words
import app.urbudget.nativeapp.workflowStep
import org.json.JSONObject
import java.time.LocalDate

/** The categories of a budget by name, for the chips. */
internal class FilingNames(budget: JSONObject) {
    private val categories = budget.rows("categories").associate { it.text("id") to it.text("name") }
    private val index = SubcategoryIndex.of(budget)
    /** The category's name, or its subcategory's path; null with none. */
    fun of(category: String, child: String?): String? = child?.let(index::get)?.let(index::pathText) ?: categories[category]
}

/** Whether reviews suggest categories from past purchases: "rules" once it's off, kept on this device. */
@Stable
internal class FilingPreference(initial: String, private val save: (String) -> Unit) {
    var mode by mutableStateOf(initial)
        private set
    val suggests get() = mode != "rules"
    fun change(on: Boolean) { mode = if (on) "smart" else "rules"; save(mode) }
}

@Composable
internal fun rememberFilingPreference(): FilingPreference {
    val app = LocalContext.current.applicationContext
    return filingPreference ?: remember(app) {
        val prefs = app.getSharedPreferences("bankReview", 0)
        FilingPreference(prefs.getString("mode", "smart") ?: "smart") { prefs.edit().putString("mode", it).apply() }.also { filingPreference = it }
    }
}

/** One for the app, so a page follows a change made in the sheet over it. */
private var filingPreference: FilingPreference? = null

/** The categories chosen in a review of a bank's rows, by each row's place in it. */
@Stable
internal class FilingEditor(val entries: List<BankReviewRow>, val names: FilingNames?, val preference: FilingPreference) {
    val mode get() = preference.mode
    val picks = mutableStateMapOf<Int, JSONObject>()
    /** The row whose category is being chosen. */
    var asking by mutableStateOf<Int?>(null)
    val available = entries.any { it.source.has("filing") }
    private val groups = entries.indices.filter {
        val row = entries[it].source
        row.optJSONObject("filing")?.text("group") == row.text("payee") && row.text("categoryId").isBlank() && row.text("payee").isNotBlank()
    }.groupBy { entries[it].source.text("payee") }

    /** The purchases of a payee with no choice of their own yet, for one choice to reach. */
    fun remaining(payee: String, decisions: Map<Int, String>) = groups[payee].orEmpty().filter {
        it !in picks && entries[it].decision(decisions[it]) == "new"
    }

    fun at(index: Int): Filing = entries[index].source.let { Filing.of(it, it.optJSONObject("filing")?.optJSONObject("suggestion"), picks[index], preference.suggests) }
}

@Composable
internal fun rememberFiling(budget: JSONObject, rows: List<BankReviewRow>?): FilingEditor {
    val preference = rememberFilingPreference()
    return remember(budget, rows) { FilingEditor(rows.orEmpty(), rows?.let { FilingNames(budget) }, preference) }
}

/** Suggest categories, with what that means under it. */
@Composable
internal fun SuggestCategories(preference: FilingPreference, modifier: Modifier = Modifier, enabled: Boolean = true) = ListCard(modifier) {
    SwitchRow(stringResource(R.string.filing_suggest), preference.suggests, preference::change, subtitle = stringResource(R.string.filing_suggest_help), enabled = enabled)
}

/**
 * A purchase's category in a review, as its row in the register shows one: the chip, yellow while it
 * needs a category, and why it's that one beside it. The chip opens the picker; what past purchases
 * suggest but aren't sure of is a second chip that takes it with a tap. [more]: how many others of the
 * same payee have no choice of their own, once one was made here.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun FilingLine(filing: Filing, payee: String, names: FilingNames?, more: Int, enabled: Boolean, choose: () -> Unit, take: (Filing.Suggestion) -> Unit, useForMore: () -> Unit) {
    val name = names?.of(filing.category, filing.child)
    val needed = stringResource(R.string.category_needed)
    val spoken = stringResource(R.string.assistant_category_for, payee)
    Column(Modifier.animateContentSize()) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
            if (name == null) FilingChip(needed, if (ur.dark) ur.attention.copy(alpha = .25f) else ur.attention, if (ur.dark) ur.attention else ur.onAttention, enabled,
                Modifier.semantics { contentDescription = "$spoken, $needed" }, end = Icons.Outlined.UnfoldMore, onClick = choose)
            else FilingChip(name, ur.zeroSoft, ur.text, enabled, Modifier.semantics { contentDescription = "$spoken, $name" }, end = Icons.Outlined.UnfoldMore, onClick = choose)
            filing.offer?.let { offer -> names?.of(offer.category, offer.child)?.let { FilingChip(it, ur.accentSoft, ur.accent, enabled, start = Icons.Outlined.Check) { take(offer) } } }
            filing.reason?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = ur.muted) }
        }
        filing.offer?.let { Text(it.reason, style = MaterialTheme.typography.bodySmall, color = ur.muted) }
        if (more > 0) Text(countText(R.plurals.filing_use_more, more), Modifier.clip(RoundedCornerShape(8.dp)).clickable(enabled, role = Role.Button, onClick = useForMore).padding(vertical = 8.dp),
            style = MaterialTheme.typography.bodySmall, color = ur.accent, fontWeight = FontWeight.SemiBold)
    }
}

/** [TagChip]'s shape as a button: the chip 32 dp, its touch the full 44. */
@Composable
private fun FilingChip(text: String, fill: Color, color: Color, enabled: Boolean, modifier: Modifier = Modifier, start: ImageVector? = null, end: ImageVector? = null, onClick: () -> Unit) {
    Box(Modifier.clip(RoundedCornerShape(10.dp)).clickable(enabled, role = Role.Button, onClick = onClick).then(modifier).padding(vertical = 6.dp)) {
        Row(Modifier.heightIn(min = 32.dp).clip(RoundedCornerShape(8.dp)).background(fill).padding(start = 9.dp, end = if (end != null) 5.dp else 9.dp), verticalAlignment = Alignment.CenterVertically) {
            if (start != null) { Icon(start, null, Modifier.size(16.dp), tint = color); Spacer(Modifier.width(5.dp)) }
            Text(Money.own(text), Modifier.weight(1f, fill = false), color = color, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (end != null) Icon(end, null, Modifier.padding(start = 3.dp).size(16.dp), tint = color.copy(alpha = .6f))
        }
    }
}

/** The category line of the row at [index], under what will be done with it. */
@Composable
internal fun FilingRow(editor: FilingEditor, index: Int, decisions: Map<Int, String>, enabled: Boolean) {
    val row = editor.entries[index]
    val filing = editor.at(index)
    val others = if (filing.origin == Filing.Origin.Chosen) editor.remaining(row.source.text("payee"), decisions) else emptyList()
    FilingLine(filing, row.payee, editor.names, others.size, enabled, choose = { editor.asking = index }, take = { editor.picks[index] = it.pick },
        useForMore = { editor.picks[index]?.let { pick -> others.forEach { editor.picks[it] = pick } } })
}

/** The category picker for a review's purchase, over the review. */
@Composable
internal fun FilingPicker(editor: FilingEditor, budget: JSONObject, vm: BudgetViewModel) {
    val index = editor.asking ?: return
    FilingPickerSheet(editor.entries[index].payee, editor.at(index), budget, vm, { editor.asking = null }) { editor.picks[index] = it }
}

@Composable
private fun FilingPickerSheet(payee: String, filing: Filing, budget: JSONObject, vm: BudgetViewModel, close: () -> Unit, pick: (JSONObject) -> Unit) {
    val state by vm.state.collectAsStateWithLifecycle()
    // Only where there's something to leave out does the list offer none; the engine takes no hidden category here.
    CategoryPickerSheet(budget, state.summary, LocalDate.now().toString().take(7), filing.category, stringResource(R.string.assistant_category_for, payee),
        includeUncategorized = filing.category.isNotEmpty(), includePayment = false, includeHidden = false, onPick = { pick(Filing.pick(it)); close() },
        children = ChildOffer(filing.child, true) { category, child -> pick(Filing.pick(category, child)); close() }, onDismiss = close)
}

// ---------- Purchases already here ----------

/** How many purchases need a category, and how many have one suggested: for the places that lead to [NeedsCategorySheet]. */
internal data class FilingCounts(val total: Int = 0, val suggested: Int = 0)

/** Reads nothing, and counts none, while [wanted] is false. */
@Composable
internal fun rememberFilingCounts(vm: BudgetViewModel, budget: JSONObject, wanted: Boolean): FilingCounts {
    val preference = rememberFilingPreference()
    val page = rememberPage(vm, "filing:review", wanted, budget) { if (wanted) vm.await("categoryReview", JSONObject()).getOrThrow() else null }
    val answer = page.value?.takeIf { wanted } ?: return FilingCounts()
    return remember(answer, preference.suggests) {
        FilingCounts(answer.optInt("total"), answer.rows("items").count { it.text("categoryId").isNotEmpty() || preference.suggests && !it.isNull("suggestion") })
    }
}

/** A purchase that needs a category, as the page shows it. [suggested]: something was when it opened, so its place stays as it's filed. */
@Immutable
private data class NeededRow(val id: String, val payee: String, /** Shared by the purchases one choice may reach; empty for a payment processor's. */ val group: String, val date: String, val amount: Long, val filing: Filing, val suggested: Boolean, val on: Boolean)

/**
 * Purchases that need a category (the engine's `categoryReview`): each with the one its payee's rule
 * or past purchases suggest, ticked when that's sure. One button gives those ticked their categories,
 * as one change that Undo takes back.
 */
@Composable
internal fun NeedsCategorySheet(budget: JSONObject, vm: BudgetViewModel, close: () -> Unit) {
    val currency = budget.text("currency")
    val preference = rememberFilingPreference()
    val toast = LocalToast.current
    val assistant = LocalAssistantAsk.current
    val page = rememberPage(vm, "filing:review", true, budget) { vm.await("categoryReview", JSONObject()).getOrThrow() }
    val names = remember(budget) { FilingNames(budget) }
    val picks = remember { mutableStateMapOf<String, JSONObject>() }
    // Ticked or not by hand; a row with a category is ticked until then.
    val ticks = remember { mutableStateMapOf<String, Boolean>() }
    var asking by remember { mutableStateOf<NeededRow?>(null) }
    var saving by remember { mutableStateOf(false) }
    val rows = page.value?.rows("items").orEmpty().map { item ->
        val id = item.text("id"); val suggestion = item.optJSONObject("suggestion")
        val filing = Filing.of(item, suggestion, picks[id], preference.suggests)
        val first = Filing.of(item, suggestion, null, preference.suggests)
        NeededRow(id, item.text("payee"), item.text("group"), item.text("date"), item.optLong("amount"), filing, first.origin != Filing.Origin.None || first.offer != null, filing.origin != Filing.Origin.None && ticks[id] != false)
    }
    val (suggested, others) = rows.partition { it.suggested }
    val chosen = rows.filter { it.on }
    val left = rows.filter { it.filing.origin == Filing.Origin.None }
    fun set(id: String, pick: JSONObject) { picks[id] = pick; ticks.remove(id) }
    // Ticks a row that has a category; one that doesn't takes what's offered, or asks for one.
    fun tick(row: NeededRow) {
        if (saving) return
        val offer = row.filing.offer
        if (row.filing.origin != Filing.Origin.None) ticks[row.id] = !row.on else if (offer != null) set(row.id, offer.pick) else asking = row
    }
    fun save() {
        if (saving || !page.current || budget !== vm.state.value.budget) return
        saving = true
        val said = Words[R.string.categorized_transactions, Words.count(R.plurals.report_transactions_count, chosen.size.toLong())]
        vm.runCommands(Filing.edits(chosen.map { it.id to it.filing }).map(::workflowStep), onFailure = { saving = false }) { toast(said, true); close() }
    }
    UrSheet({ if (!saving) close() }) {
        SheetHeader(stringResource(R.string.category_needed), close, null, null)
        PageProgress(page.slow || heldFor(saving))
        LazyColumn(Modifier.fillMaxWidth().weight(1f, fill = false).heightIn(max = screenHeight() * .8f).testTag("needs-category"),
            contentPadding = PaddingValues(start = Gutter, end = Gutter, bottom = 16.dp)) {
            page.error?.let { item(key = "error") { PageError(it, page.retry) } }
            if (page.value != null && rows.isEmpty()) item(key = "none") {
                Column(Modifier.fillMaxWidth().padding(vertical = 40.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(14.dp)) {
                    Icon(Icons.Filled.CheckCircle, null, Modifier.size(44.dp), tint = ur.positive)
                    Text(stringResource(R.string.filing_all_done), color = ur.text, style = MaterialTheme.typography.titleLarge, textAlign = TextAlign.Center)
                }
            }
            for ((key, title, group) in listOf(Triple("suggested", R.string.filing_suggested, suggested), Triple("others", if (suggested.isEmpty()) R.string.category_needed else R.string.filing_none, others))) {
                if (group.isEmpty()) continue
                item(key = "$key:title") { NeededTitle(stringResource(title), group) { on -> group.forEach { if (it.filing.origin != Filing.Origin.None) ticks[it.id] = on } } }
                itemsIndexed(group, key = { _, row -> row.id }, contentType = { _, _ -> "purchase" }) { index, row ->
                    val same = if (picks[row.id] == null || row.filing.origin == Filing.Origin.None || row.group.isEmpty()) emptyList() else rows.filter { it.id != row.id && it.group == row.group && it.id !in picks }
                    Column(pageItem().cardSegment(index, group.size, cardFill()).heldBack(page)) {
                        Row(Modifier.fillMaxWidth().clickable { tick(row) }.semantics { toggleableState = if (row.on) ToggleableState.On else ToggleableState.Off }
                            .padding(start = 14.dp, end = 16.dp, top = 12.dp, bottom = 6.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            ChoiceMark(row.on)
                            Column(Modifier.weight(1f)) {
                                Row {
                                    Text(Money.own(row.payee), Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.SemiBold, color = ur.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
                                    val amount = money(row.amount, currency)
                                    Text(amount, Modifier.padding(start = 10.dp).spokenAmounts(amount), style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = FontWeight.SemiBold, color = ur.text, maxLines = 1)
                                }
                                Text(Money.date(row.date), style = MaterialTheme.typography.bodySmall, color = ur.muted)
                                FilingLine(row.filing, row.payee, names, same.size, !saving, choose = { asking = row }, take = { set(row.id, it.pick) },
                                    useForMore = { picks[row.id]?.let { pick -> same.forEach { set(it.id, pick) } } })
                            }
                        }
                        if (index < group.lastIndex) Hairline(start = 50.dp)
                    }
                }
            }
            val total = page.value?.optInt("total") ?: 0
            if (total > rows.size) item(key = "newest") {
                Text(stringResource(R.string.filing_newest, Money.count(rows.size.toLong()), Money.count(total.toLong())), Modifier.padding(start = 4.dp, top = 10.dp), style = MaterialTheme.typography.bodySmall, color = ur.muted)
            }
            if (left.isNotEmpty() && assistant != null) item(key = "assistant") {
                val request = stringResource(R.string.filing_ask)
                ListCard(pageItem().padding(top = 16.dp)) {
                    ListRow(stringResource(R.string.assistant_categorize), subtitle = stringResource(R.string.filing_ask_help), icon = Icons.Outlined.AutoAwesome,
                        onClick = { if (!saving) { close(); assistant.request(request, left.map { it.id }) } })
                }
            }
            if (page.value != null) item(key = "suggest") { SuggestCategories(preference, pageItem().padding(top = 16.dp), !saving) }
        }
        if (rows.isNotEmpty()) PrimaryButton(if (chosen.isEmpty()) stringResource(R.string.category_choose_a) else countText(R.plurals.filing_save, chosen.size), ::save,
            Modifier.fillMaxWidth().padding(horizontal = Gutter).padding(top = 8.dp, bottom = 16.dp).testTag("needs-category-save"), enabled = chosen.isNotEmpty() && page.current && !saving)
    }
    asking?.let { row -> FilingPickerSheet(row.payee, row.filing, budget, vm, { asking = null }) { set(row.id, it) } }
}

@Composable
private fun NeededTitle(title: String, rows: List<NeededRow>, tickAll: (Boolean) -> Unit) {
    val able = rows.filter { it.filing.origin != Filing.Origin.None }
    val all = able.isNotEmpty() && able.all { it.on }
    Box(Modifier.padding(top = 14.dp, bottom = 8.dp)) {
        SectionTitle(title, action = if (able.size > 1) ({
            Text(stringResource(if (all) R.string.selection_none else R.string.selection_all), Modifier.clip(RoundedCornerShape(8.dp)).clickable(role = Role.Button) { tickAll(!all) }.padding(horizontal = 6.dp, vertical = 6.dp),
                style = MaterialTheme.typography.bodyMedium, color = ur.accent, fontWeight = FontWeight.SemiBold)
        }) else null)
    }
}
