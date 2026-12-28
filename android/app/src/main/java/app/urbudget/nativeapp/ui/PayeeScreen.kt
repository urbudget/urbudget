package app.urbudget.nativeapp.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.EngineCodes
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.PayeeInfo
import app.urbudget.nativeapp.SubcategoryIndex
import app.urbudget.nativeapp.payees
import app.urbudget.nativeapp.payeesRead
import app.urbudget.nativeapp.sameJson
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Words
import androidx.compose.ui.res.stringResource
import java.util.Locale
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import org.json.JSONObject
import java.time.YearMonth
import java.util.UUID

/** "1,234 transactions": a plural from the resources, the count grouped and in Western digits. */
private fun counted(id: Int, n: Int, vararg more: Any) = Words.countAs(id, n.toLong(), "%,d".format(Locale.ROOT, n), *more)

/** A payee row, prepared away from composition. */
private data class PayeeLine(val name: String, val record: JSONObject, val subtitle: String)

/** An import rule row. */
private data class RuleLine(val rule: JSONObject, val title: String, val subtitle: String)

/**
 * What Payees & rules shows: the payees, the rules, and the engine's `payeeRulePreview` of what
 * they'd change (payee_rules.rs, brief 03b): its count, and the key Apply carries.
 */
private class PayeesContent(val payees: List<PayeeLine>, val rules: List<RuleLine>, val preview: JSONObject?) {
    val pending: Int get() = preview?.optInt("count") ?: 0
}

/** A rule's or a payee default's category with its subcategory, "Food › Coffee"; `names` are the categories'. */
internal fun pairName(budget: JSONObject, record: JSONObject, names: Map<String, String>, index: SubcategoryIndex? = null): String? {
    val category = record.text("categoryId").ifBlank { return null }
    val parent = if (category == Unassigned) Words[R.string.category_unassigned] else names[category] ?: Words[R.string.category_deleted]
    val child = record.text("subcategoryId").ifBlank { return parent }
    val name = (index ?: SubcategoryIndex(budget)).get(child)?.name ?: return parent
    return "$parent › $name"
}

private suspend fun payeeLines(budget: JSONObject, payees: List<PayeeInfo>): List<PayeeLine> {
    val categories = budget.rows("categories").associate { it.text("id") to it.text("name") }
    val context = currentCoroutineContext()
    return payees.mapIndexed { index, info ->
        if (index % 256 == 0) context.ensureActive()
        PayeeLine(info.name, info.record, Money.joined(listOfNotNull(
            if (info.count > 0) "${counted(R.plurals.payee_transactions, info.count)} · ${Money.date(info.last)}" else Words[R.string.payee_not_used],
            info.default?.let { Words[R.string.payee_default_named, if (it == Unassigned) Words[R.string.category_unassigned] else categories[it] ?: Words[R.string.category_deleted]] })))
    }
}

private fun ruleLines(budget: JSONObject): List<RuleLine> {
    val categories = budget.rows("categories").associate { it.text("id") to it.text("name") }
    val index = SubcategoryIndex(budget)
    return budget.rows("payeeRules").map { rule ->
        RuleLine(rule, Words[R.string.rule_contains, rule.text("match")], Money.joined(listOfNotNull(rule.text("payee").ifBlank { null }?.let { Words[R.string.rule_rename_to_named, it] },
            pairName(budget, rule, categories, index)))
            .ifBlank { Words[R.string.rule_keep_name] })
    }
}

/** Payees & rules: search the payees, open one for its details; then the import rules. */
@Composable
internal fun PayeesPage(budget: JSONObject, vm: BudgetViewModel, edit: (String, JSONObject?) -> Unit) {
    var search by rememberSaveable { mutableStateOf("") }
    val language = languageKey()
    // The payees and rules are one page's content, so coming back opens on them whole rather than on
    // a loading bar and then a notice of rules to apply arriving over them. With no search the list is
    // all of them as they are, not a search worked out a moment later.
    val page = rememberPage(vm, "payees", language, budget) {
        PayeesContent(payeeLines(budget, payees(vm.read("payees", payeesRead()), budget).list), ruleLines(budget),
            if (budget.rows("payeeRules").isEmpty()) null else vm.read("payeeRulePreview", JSONObject()))
    }
    val all = page.value?.payees
    val found = rememberPrepared(all, search) {
        val query = search.trim()
        if (query.isEmpty()) all else all?.filter { it.name.contains(query, ignoreCase = true) }
    }
    val shown = if (search.isBlank()) all else found
    val rules = page.value?.rules
    val pending = page.value?.pending
    // With the key of the count shown: the engine refuses it (STALE_PREVIEW) when the transactions moved on.
    val reapply = { withCurrentBudget(budget, vm) {
        val action = JSONObject().put("type", "reapplyPayeeRules")
        page.value?.preview?.optString("previewKey")?.ifBlank { null }?.let { action.put("confirmedPreviewKey", it) }
        val failures = vm.operationFailureEpoch
        vm.runCommand("workflow", JSONObject().put("action", action))
        // Refused as stale: nothing was changed, and the engine's words say why. The count is read afresh, never sent again by itself.
        vm.afterPending { if (vm.operationFailureEpoch != failures && vm.operationFailureCode == EngineCodes.STALE) page.retry() }
    } }
    PageContent(page) { PageList(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = Gutter, end = Gutter, top = 4.dp, bottom = DockRoom)) {
        // Under the page's bar: where a slow update says so, the same height whether it shows or not.
        item(key = "payees:progress") { PageProgress(page) }
        item(key = "payees:title") {
            SectionTitle(stringResource(R.string.payees_title), stringResource(R.string.payees_detail)) { IconButton({ edit("payee", null) }) { Icon(Icons.Outlined.Add, stringResource(R.string.payee_add), tint = ur.accent) } }
        }
        item(key = "payees:search") { SearchField(search, { search = it }, stringResource(R.string.payees_search), Modifier.padding(top = 4.dp, bottom = 10.dp)) }
        // The field filters this page; its words, and only them, can search all of UrBudget (Request 57).
        if (search.isNotBlank()) item(key = "payees:everywhere") { SearchEverywhereButton(search) }
        if (shown != null) page.error?.let { message -> item(key = "payees:error") { PageError(message, page.retry, Modifier.padding(bottom = 10.dp)) } }
        when {
            shown == null -> item(key = "payees:loading") { page.error?.let { PageError(it, page.retry) } ?: DelayedSpinner(Modifier.fillMaxWidth().height(160.dp)) }
            shown.isEmpty() -> item(key = "payees:empty") {
                Text(if (search.isBlank()) stringResource(R.string.payees_empty) else stringResource(R.string.reports_no_payees_match), Modifier.padding(4.dp), color = ur.muted)
            }
            else -> itemsIndexed(shown, key = { _, line -> "payee:${line.name}" }, contentType = { _, _ -> "payee" }) { index, line ->
                // A row opens the payee as drawn: not while that's being replaced. The search and the add buttons stay live.
                ListRow(line.name, Modifier.cardSegment(index, shown.size, cardFill()).heldBack(page), subtitle = line.subtitle, onClick = { edit("payee", line.record) }, divider = index < shown.lastIndex)
            }
        }
        // The rules once they're read, so "no rules yet" is never said of rules still being read.
        if (page.value != null) item(key = "rules:title") {
            Box(Modifier.padding(top = 16.dp)) {
                SectionTitle(stringResource(R.string.rules_title), stringResource(R.string.rules_detail)) { IconButton({ edit("rule", null) }) { Icon(Icons.Outlined.Add, stringResource(R.string.rule_add), tint = ur.accent) } }
            }
        }
        // Nothing here fades or slides: the payees above change with each letter of a search, and the
        // rules under them would be sent sliding up and down the page with every one.
        if ((pending ?: 0) > 0) item(key = "rules:pending") {
            Notice(counted(R.plurals.rules_pending, pending ?: 0), Modifier.padding(bottom = 10.dp),
                tone = "info", action = stringResource(R.string.common_apply), onAction = reapply, icon = Icons.Outlined.AutoFixHigh)
        }
        val ruleList = rules.orEmpty()
        if (rules != null && ruleList.isEmpty()) item(key = "rules:empty") {
            Text(stringResource(R.string.rules_empty), Modifier.padding(4.dp), color = ur.muted, style = MaterialTheme.typography.bodyMedium)
        } else itemsIndexed(ruleList, key = { _, line -> "rule:${line.rule.text("id")}" }, contentType = { _, _ -> "rule" }) { index, line ->
            ListRow(line.title, Modifier.cardSegment(index, ruleList.size, cardFill()).heldBack(page), subtitle = line.subtitle, onClick = { edit("rule", line.rule) }, divider = index < ruleList.lastIndex)
        }
        if (ruleList.isNotEmpty()) item(key = "rules:apply") {
            TextButton(reapply, Modifier.padding(top = 4.dp)) { Text(stringResource(R.string.rules_apply_existing), color = ur.accent) }
        }
    } }
}

private data class RecentLine(val key: String, val title: String, val detail: String, val amount: String, val positive: Boolean)

/** A payee's page, prepared away from composition. */
private data class PayeeSheet(val info: PayeeInfo?, val count: Int, val total: Long, val totalText: String, val recent: List<RecentLine>,
                              val names: Set<String>, val merge: List<Pair<String, String>>,
                              /** Bank text on its transactions that the rules would name otherwise (BankNames). */
                              val seen: List<BankNames.Seen>)

private suspend fun payeeSheet(vm: BudgetViewModel, budget: JSONObject, name: String?): PayeeSheet {
    val currency = budget.text("currency")
    val read = payees(vm.read("payees", payeesRead(name)), budget)
    val index = read.list
    val accounts = budget.rows("accounts").associate { it.text("id") to it.text("name") }
    val categories = budget.rows("categories").associate { it.text("id") to it.text("name") }
    val detail = read.detail
    val recent = detail?.recent.orEmpty().map { t ->
        // Unassigned only for what is: income, or money out taken from it on purpose. Spending with
        // no category needs one, and a move between budget accounts has none to name.
        val category = when {
            t.splits > 1 -> Words[R.string.category_split_count, "${t.splits}"]
            t.unassigned -> Words[R.string.category_unassigned]
            t.categoryId.isBlank() -> if (t.needsCategory) Words[R.string.category_needed] else null
            // The path when a subcategory holds, as the register shows the same line.
            else -> t.categoryName ?: categories[t.categoryId] ?: Words[R.string.category_fallback]
        }
        RecentLine(t.id.ifBlank { "${t.date}:${t.amount}" }, Money.date(t.date), Money.joined(listOfNotNull(accounts[t.accountId], category)), money(t.amount, currency), t.amount > 0)
    }
    return PayeeSheet(index.firstOrNull { it.name == name }, detail?.count ?: 0, detail?.total ?: 0L, money(detail?.total ?: 0L, currency), recent,
        index.map { it.name }.toSet(), listOf("" to Words[R.string.payee_choose_a]) + index.filter { it.name != name }.map { it.name to it.name },
        if (name == null) emptyList() else BankNames.seen(vm.read("payeeRuleSuggestion", JSONObject().put("payee", name))))
}

/**
 * A payee: how often it's used, its latest transactions, its default category (or the one used
 * last), renaming or merging it into another payee, and the names banks give it (PayeesPage.tsx).
 */
@Composable
internal fun PayeeDialog(original: JSONObject?, budget: JSONObject, vm: BudgetViewModel, openTransaction: (JSONObject) -> Unit, close: () -> Unit) {
    // The budget the editor stands on: the one it opened on until a bank name is changed in it, which
    // saves at once; from then on (its Undo included) each one that leaves this payee's record as it was.
    var openedBudget by remember { mutableStateOf(budget) }
    var following by remember { mutableStateOf(false) }
    val savedRecord = remember { original?.text("id")?.let { id -> budget.row("payees", id) } }
    LaunchedEffect(budget, following) {
        if (following && sameJson(budget.row("payees", original?.text("id").orEmpty()), savedRecord)) openedBudget = budget
    }
    val originalName = original?.text("name")?.ifBlank { null }
    var name by remember { mutableStateOf(originalName ?: "") }
    var category by remember { mutableStateOf(original?.text("categoryId") ?: "") }
    // The default's subcategory under it, or none (brief 03b); another category starts without one.
    var child by remember { mutableStateOf(original?.text("subcategoryId") ?: "") }
    var picking by remember { mutableStateOf(false) }
    // The categories' available amounts as the picker opens.
    var pickerSummary by remember { mutableStateOf<JSONObject?>(null) }
    val sheet = rememberPrepared(openedBudget, originalName, languageKey(), AmountPrivacy.hidden) { runCatching { payeeSheet(vm, openedBudget, originalName) }.getOrNull() }
    val categories = remember(budget) { budget.rows("categories").associate { it.text("id") to it.text("name") } }
    val unassignedName = stringResource(R.string.category_unassigned)
    val deletedName = stringResource(R.string.category_deleted)
    fun categoryName(id: String) = when (id) { "" -> null; Unassigned -> unassignedName; else -> categories[id] ?: deletedName }
    val lastUsed = sheet?.info?.lastUsed
    val placeholder = if (lastUsed != null) stringResource(R.string.payee_last_used, if (lastUsed.isBlank()) stringResource(R.string.payee_no_category) else categoryName(lastUsed).orEmpty())
        else stringResource(R.string.payee_no_default)
    val merging = name.trim().let { it.isNotEmpty() && it != originalName && sheet?.names?.contains(it) == true }
    retainEditorDraft(vm, "payee", openedBudget, JSONObject().put("name", name).put("category", category).put("child", child))
    val leave = rememberLeave(changed(name, category, child), close)
    FormDialog(if (original == null) stringResource(R.string.payee_add) else stringResource(R.string.payee_label), leave, onConfirm = {
        withCurrentBudget(openedBudget, vm) {
            vm.runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "savePayee").put("from", originalName ?: JSONObject.NULL)
                .put("record", (original?.copyJson() ?: JSONObject().put("id", UUID.randomUUID().toString())).put("name", name.trim()).put("categoryId", category.ifBlank { null } ?: JSONObject.NULL)
                    .put("subcategoryId", child.takeIf { category.isNotBlank() }?.ifBlank { null } ?: JSONObject.NULL))))
            close()
        }
    }, enabled = name.isNotBlank(), messages = originalName != null) {
        if (originalName != null) Column {
            Text(originalName, style = MaterialTheme.typography.titleLarge, color = ur.text)
            val total = if (sheet == null) "…" else if (sheet.count == 0) stringResource(R.string.payee_no_transactions) else counted(R.plurals.payee_count_total, sheet.count, sheet.totalText)
            Text(total, Modifier.spokenAmounts(total), style = MaterialTheme.typography.bodyMedium, color = ur.muted)
        }
        PickerField(stringResource(R.string.payee_default_category), categoryName(category), placeholder, { pickerSummary = vm.state.value.summary; picking = true }, onClear = { category = ""; child = "" })
        ChildChoice(budget, category, child, stringResource(R.string.payee_default_subcategory)) { child = it }
        Text(stringResource(R.string.payee_default_category_help),
            style = MaterialTheme.typography.bodySmall, color = ur.muted)
        Field(name, { name = it }, if (original == null) stringResource(R.string.payee_name) else stringResource(R.string.name_label))
        if (originalName != null) {
            Choice(stringResource(R.string.payee_merge), "", sheet?.merge ?: listOf("" to stringResource(R.string.payee_choose_a))) { if (it.isNotBlank()) name = it }
            Text(if (merging) stringResource(R.string.payee_merge_exists, name.trim()) else stringResource(R.string.payee_rename_help),
                style = MaterialTheme.typography.bodySmall, color = if (merging) ur.warning else ur.muted)
            PayeeBankNames(originalName, sheet?.seen.orEmpty(), budget, vm) { following = true }
        }
        if (sheet != null && sheet.recent.isNotEmpty()) {
            Text(stringResource(R.string.payee_recent), style = MaterialTheme.typography.titleSmall, color = ur.text)
            ListCard {
                sheet.recent.forEachIndexed { index, line ->
                    val transaction = remember(budget, line.key) { budget.row("transactions", line.key) }
                    ListRow(line.title, subtitle = line.detail, value = line.amount, valueColor = if (line.positive) ur.positive else ur.text,
                        onClick = transaction?.let { { leave.to { openTransaction(it) } } }, divider = index < sheet.recent.lastIndex)
                }
            }
        }
    }
    if (picking) CategoryPickerSheet(budget, pickerSummary, YearMonth.now().toString(), category, stringResource(R.string.payee_default_category), includeUnassigned = true, includePayment = false,
        onPick = { if (it != category) child = ""; category = it; picking = false }) { picking = false }
}

/**
 * A payee default's or a rule's subcategory under [category] (brief 03b): none, or one of its active
 * subcategories. A saved one that can't be chosen any more says so: the category alone is filled in.
 */
@Composable
private fun ChildChoice(budget: JSONObject, category: String, child: String, label: String, onChange: (String) -> Unit) {
    val index = remember(budget) { SubcategoryIndex(budget) }
    val active = remember(index, category) { if (index.canHaveChildren(category)) index.children(category).filter { !it.archived } else emptyList() }
    val available = child.isBlank() || active.any { it.id == child }
    if (active.isEmpty() && available) return
    val saved = if (available) null else index.get(child)
    val none = stringResource(R.string.subcategory_none)
    val gone = stringResource(R.string.subcategory_gone)
    Choice(label, child, listOf("" to none) + active.map { it.id to it.name } + if (available) emptyList() else listOf(child to (saved?.name ?: gone)), onChange)
    if (!available) {
        val parent = budget.rows("categories").firstOrNull { it.text("id") == category }?.text("name").orEmpty()
        Text(if (saved != null) stringResource(R.string.subcategory_needs_updating, saved.name, parent) else stringResource(R.string.subcategory_needs_updating_gone, parent),
            style = MaterialTheme.typography.bodySmall, color = ur.warning)
    }
}

@Composable
internal fun RuleDialog(original: JSONObject?, budget: JSONObject, vm: BudgetViewModel, close: () -> Unit) {
    // The budget the editor stands on: the one it opened on, or the one a move of its own rule has left.
    var openedBudget by remember { mutableStateOf(budget) }
    val id = remember { original?.text("id")?.ifBlank { null } ?: UUID.randomUUID().toString() }
    var match by remember { mutableStateOf(original?.text("match") ?: "") }
    var payee by remember { mutableStateOf(original?.text("payee") ?: "") }
    var category by remember { mutableStateOf(original?.text("categoryId") ?: "") }
    var child by remember { mutableStateOf(original?.text("subcategoryId") ?: "") }
    val categories = remember(budget, languageKey()) { listOf("" to Words[R.string.rule_keep_category], Unassigned to Words[R.string.category_unassigned]) + budget.rows("categories").filter { it.text("paymentAccountId").isBlank() }.map { it.text("id") to it.text("name") } }
    val ready = match.isNotBlank() && (payee.isNotBlank() || category.isNotBlank())
    // The rule as typed, keeping any fields this editor doesn't show.
    fun record() = (original?.copyJson() ?: JSONObject().put("id", id)).put("match", match.trim()).put("payee", payee.trim())
        .put("categoryId", category.ifBlank { null } ?: JSONObject.NULL)
        .put("subcategoryId", child.takeIf { category.isNotBlank() }?.ifBlank { null } ?: JSONObject.NULL)
    // Where the saved rule stands among the rules, and whether a move of it is still on its way.
    val saved = remember(budget) { budget.rows("payeeRules").map { it.text("id") } }
    val place = saved.indexOf(id)
    var moving by remember { mutableStateOf(false) }
    // What this rule, as typed, would change in the transactions you already have: the engine's
    // `payeeRulePreview` with the rule saved first, whose key Save & apply carries.
    // Save & apply refused as stale (brief 03b): what it says, and a fresh read of the count it carries.
    var applyError by remember { mutableStateOf<String?>(null) }
    // While it's open, why applying wasn't saved is said under its button alone, not by the app-wide error too.
    val onScreen = rememberShown()
    var applying by remember { mutableStateOf(false) }
    var asked by remember { mutableIntStateOf(0) }
    val preview = rememberPrepared(openedBudget, match, payee, category, child, asked) {
        if (!ready) null else runCatching { vm.read("payeeRulePreview", JSONObject().put("rule", record()).put("ruleIds", org.json.JSONArray().put(id))) }.getOrNull()
    }
    val changes = preview?.optInt("count")
    retainEditorDraft(vm, "payeeRule", openedBudget, JSONObject().put("match", match).put("payee", payee).put("category", category).put("child", child))
    FormDialog(if (original == null) stringResource(R.string.rule_add) else stringResource(R.string.rule_title), rememberLeave(changed(match, payee, category, child), close), onConfirm = {
        withCurrentBudget(openedBudget, vm) { vm.saveRule(record()); close() }
    }, enabled = ready && !moving) {
        Field(match, { match = it }, stringResource(R.string.rule_match_field))
        Field(payee, { payee = it }, stringResource(R.string.rule_rename_to))
        Choice(stringResource(R.string.category_label), category, categories, { if (it != category) child = ""; category = it })
        ChildChoice(budget, category, child, stringResource(R.string.rule_subcategory)) { child = it }
        when {
            match.isBlank() -> Text(stringResource(R.string.rule_match_help), style = MaterialTheme.typography.bodySmall, color = ur.muted)
            !ready -> Text(stringResource(R.string.rule_choose_something), style = MaterialTheme.typography.bodySmall, color = ur.warning)
            (changes ?: 0) > 0 -> Text(counted(R.plurals.rule_would_change, changes ?: 0),
                style = MaterialTheme.typography.bodySmall, color = ur.muted)
        }
        Text(stringResource(R.string.rule_how_it_matches),
            style = MaterialTheme.typography.bodySmall, color = ur.muted)
        // Saves the rule as typed and applies it to the transactions already here, as one change, for a
        // new rule as for a saved one: offered when it would change some.
        if (ready && !moving && (changes ?: 0) > 0) Row(verticalAlignment = Alignment.CenterVertically) {
            TextButton({ if (!applying) withCurrentBudget(openedBudget, vm) {
                // Closed once it's made; refused, the editor stays open on what's typed.
                applying = true
                applyError = null
                val failures = vm.operationFailureEpoch
                vm.showingOwnFailure(onScreen) { vm.saveRule(record(), preview?.optString("previewKey")?.ifBlank { null }) { close() } }
                vm.afterPending {
                    if (vm.operationFailureEpoch == failures) return@afterPending
                    applying = false
                    applyError = vm.operationFailureMessage ?: Words[R.string.model_action_not_saved]
                    if (vm.operationFailureCode == EngineCodes.STALE) asked++
                }
            } }, enabled = !applying) {
                Text(stringResource(R.string.rule_apply_existing), color = ur.accent, fontWeight = FontWeight.SemiBold)
            }
        }
        applyError?.let { FormError(it) }
        if (original != null) {
            // A move changes only where the saved rule stands. The editor stays open on what's typed,
            // and from then on stands on the budget the move left, so it can still be saved.
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                listOf("up" to stringResource(R.string.rule_move_earlier), "down" to stringResource(R.string.rule_move_later)).forEach { (direction, label) ->
                    SecondaryButton(label, {
                        withCurrentBudget(openedBudget, vm) {
                            moving = true
                            vm.runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "reorderPayeeRule").put("id", id).put("direction", direction))) {
                                vm.state.value.budget?.let { openedBudget = it }
                            }
                            // Moved or not, the buttons come back once the move has had its turn.
                            vm.afterPending { moving = false }
                        }
                    }, Modifier.weight(1f), enabled = !moving && (if (direction == "up") place > 0 else place in 0 until saved.lastIndex))
                }
            }
            Text(stringResource(R.string.rule_order_help), style = MaterialTheme.typography.bodySmall, color = ur.muted)
            TextButton({ withCurrentBudget(openedBudget, vm) { vm.runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "deletePayeeRule").put("id", id))); close() } }) {
                Text(stringResource(R.string.rule_delete), color = ur.negative)
            }
        }
    }
}
