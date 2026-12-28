package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.supportsPlans

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.EngineCodes
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Words
import org.json.JSONObject
import java.util.Locale
import java.util.UUID

/**
 * The request a category's delete sends, and its preview reads (category_replace.rs, brief 03b):
 * where its history goes, keeping it as a subcategory there (reusing or restoring one of the same
 * name, or a new one), and the choices a loan it funds needs. `shown` is the latest preview, whose
 * same-named subcategories decide between reuse, restore and create.
 */
internal fun replacementRequest(id: String, replacement: String, keep: Boolean, shown: JSONObject?, childId: String, childName: String,
                                loans: String, relink: Boolean, shared: Boolean): JSONObject {
    val request = JSONObject().put("id", id).put("replacement", replacement)
    if (keep && replacement != Unassigned) {
        val same = shown?.optJSONArray("sameName")?.let { a -> (0 until a.length()).mapNotNull(a::optJSONObject) }.orEmpty()
        val active = same.firstOrNull { !it.optBoolean("archived") }
        val archived = same.firstOrNull { it.optBoolean("archived") }
        request.put("keepAsSubcategory", when {
            active != null -> JSONObject().put("mode", "reuse").put("id", active.optString("id"))
            archived != null -> JSONObject().put("mode", "restore").put("id", archived.optString("id"))
            else -> JSONObject().put("mode", "create").put("id", childId).put("name", childName)
        })
    }
    if (replacement != Unassigned && loans.isNotBlank()) request.put("loans", loans)
    if (relink) request.put("relinkTarget", true)
    if (shared) request.put("confirmSharedLoans", true)
    return request
}

/** The delete action for [request] as [shown] previewed it: confirmed by its key, or, for a category nothing uses, the id alone. */
internal fun deleteAction(request: JSONObject, shown: JSONObject, keep: Boolean): JSONObject =
    if (shown.optBoolean("used") || keep) JSONObject(request.toString()).put("type", "deleteCategory").put("confirmedPreviewKey", shown.optString("previewKey"))
    else JSONObject().put("type", "deleteCategory").put("id", request.optString("id"))

/**
 * The month of [shown] whose figures the sheet shows: the engine's `summaryMonth` (this month, or a
 * later one the delete moves). Not the last of `months`: that's the rollover after it, January on 17
 * December (CategoryReplacement.tsx, CategorySheet.swift).
 */
internal fun replacementSummary(shown: JSONObject): JSONObject? {
    val month = shown.text("summaryMonth").ifEmpty { return null }
    return shown.rows("months").firstOrNull { it.text("month") == month }
}

/**
 * Deleting a category: its history moves to another category or to Unassigned, and it can stay on as
 * a subcategory of the one it moves to. The engine's `categoryReplacementPreview` says what uses it,
 * what moves and the month's figures before and after; the delete carries that preview's key, so a
 * budget that changed meanwhile is read again and asked again, never sent again by itself.
 */
@Composable
internal fun DeleteCategorySheet(category: JSONObject, budget: JSONObject, vm: BudgetViewModel, back: () -> Unit, close: () -> Unit) {
    val toast = LocalToast.current
    val currency = budget.text("currency")
    val id = category.text("id")
    val name = category.text("name")
    val unassignedName = stringResource(R.string.category_unassigned)
    val replacements = remember(budget, unassignedName) {
        listOf(Unassigned to unassignedName) + budget.rows("categories").filter { it.text("id") != id && it.text("paymentAccountId").isBlank() }.map { it.text("id") to it.text("name") }
    }
    var replacement by remember { mutableStateOf(Unassigned) }
    var keep by remember { mutableStateOf(false) }
    var childName by remember { mutableStateOf(name) }
    // One id for the sheet, so a retry after a save that landed isn't a second subcategory.
    val childId = remember { "sc-" + UUID.randomUUID().toString() }
    var loans by remember { mutableStateOf("") }
    var relink by remember { mutableStateOf(false) }
    var shared by remember { mutableStateOf(false) }
    var confirmed by remember { mutableStateOf(false) }
    var preview by remember { mutableStateOf<Pair<String, JSONObject>?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var changed by remember { mutableStateOf(false) }
    var saving by remember { mutableStateOf(false) }
    val onScreen = rememberShown()
    var reread by remember { mutableIntStateOf(0) }
    val request = replacementRequest(id, replacement, keep, preview?.second, childId, childName.trim().ifEmpty { name }, loans, relink, shared)
    val asked = request.toString()
    DisposableEffect(asked, budget, reread) {
        val job = vm.query("categoryReplacementPreview", JSONObject(asked), onError = { if (vm.state.value.budget === budget) error = it }) { reply -> preview = asked to reply; error = null }
        onDispose { job.cancel() }
    }
    // What was confirmed belongs to the request: another destination or choice asks again.
    LaunchedEffect(asked) { confirmed = false; changed = false }
    // The preview of this exact request: Delete waits for it. The kept subcategory's name is part of
    // the request (the engine's key covers the subcategory it makes), so each letter typed asks again;
    // meanwhile the form is drawn from the last preview, and the field being typed in stays.
    val shown = preview?.takeIf { it.first == asked }?.second
    val form = shown ?: preview?.second
    val used = form?.optBoolean("used") == true
    val failed = form?.text("error")?.ifBlank { null }
    val destination = replacements.firstOrNull { it.first == replacement }?.second.orEmpty()
    retainEditorDraft(vm, "category:delete", budget, JSONObject().put("categoryId", id).put("replacement", replacement).put("keep", keep).put("childName", childName))

    fun delete() {
        val s = shown ?: return
        if (saving) return
        val action = deleteAction(request, s, keep)
        val kept = keep && replacement != Unassigned
        saving = true
        error = null
        changed = false
        val failures = vm.operationFailureEpoch
        // A refusal is answered here (said under the fields, or read afresh), not by the app-wide error too.
        vm.showingOwnFailure(onScreen) {
            vm.runCommand("workflow", JSONObject().put("action", action), onSuccess = {
                close()
                toast(when {
                    kept -> Words[R.string.category_kept_as_subcategory, name, destination]
                    used -> Words[R.string.category_deleted_moved, name, destination]
                    else -> Words[R.string.deleted_named, name]
                }, true)
            })
        }
        vm.afterPending {
            if (vm.operationFailureEpoch == failures) return@afterPending
            saving = false
            if (vm.operationFailureCode == EngineCodes.STALE) { changed = true; confirmed = false; reread++ }
            else error = vm.operationFailureMessage ?: Words[R.string.model_action_not_saved]
        }
    }

    UrSheet(close) {
        SheetHeader(stringResource(R.string.category_delete), close, stringResource(R.string.common_delete), { delete() },
            enabled = shown != null && failed == null && !saving && (!used || confirmed) && !(keep && childName.isBlank()), onBack = back)
        LazyColumn(Modifier.fillMaxWidth().heightIn(max = screenHeight() * .8f).testTag("category-replacement"),
            contentPadding = PaddingValues(start = 18.dp, end = 18.dp, bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            item {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    when {
                        form == null -> if (error == null) DelayedSpinner(Modifier.fillMaxWidth().height(120.dp))
                        !used -> Text(stringResource(R.string.category_delete_unused), color = ur.text2, style = MaterialTheme.typography.bodyMedium)
                        else -> {
                            Text(stringResource(R.string.category_delete_has, usageText(form.optJSONObject("usage") ?: JSONObject())), color = ur.text2, style = MaterialTheme.typography.bodyMedium)
                            Choice(stringResource(R.string.category_delete_move_history), replacement, replacements) {
                                if (it != replacement) { keep = false; loans = ""; relink = false; shared = false }
                                replacement = it
                            }
                            if (budget.supportsPlans && replacement != Unassigned && form.optBoolean("keepOffered")) KeepChoice(form, name, destination, keep, { keep = it }, childName, { childName = it })
                            if (replacement != Unassigned && (form.optJSONArray("fundedLoans")?.length() ?: 0) > 0) {
                                Choice(stringResource(R.string.category_delete_loan_plan), loans, listOf("move" to Words[R.string.category_delete_loan_move, destination],
                                    "unlink" to Words[R.string.category_delete_loan_unlink])) { loans = it; relink = false; shared = false }
                                val target = form.text("replacementTarget")
                                if (loans == "move" && target == "other") CheckRow(stringResource(R.string.category_delete_loan_relink, destination), relink, { relink = it })
                                if (loans == "move" && target == "loan") CheckRow(stringResource(R.string.category_delete_loan_shared, destination), shared, { shared = it })
                            }
                            replacementSummary(form)?.takeIf { failed == null }?.let { month ->
                                Figures(month, destination.takeIf { replacement != Unassigned }, currency)
                            }
                            Text(stringResource(R.string.category_delete_help), color = ur.text2, style = MaterialTheme.typography.bodyMedium)
                            CheckRow(stringResource(R.string.category_delete_confirm), confirmed, { confirmed = it })
                        }
                    }
                    if (changed) FormError(stringResource(R.string.category_delete_stale))
                    else FormError(error ?: failed)
                }
            }
        }
    }
}

@Composable
private fun KeepChoice(shown: JSONObject, name: String, destination: String, keep: Boolean, onKeep: (Boolean) -> Unit, childName: String, onName: (String) -> Unit) {
    val same = shown.optJSONArray("sameName")?.let { a -> (0 until a.length()).mapNotNull(a::optJSONObject) }.orEmpty()
    ListCard { SwitchRow(stringResource(R.string.category_delete_keep, name, destination), keep, onKeep) }
    if (!keep) return
    val active = same.firstOrNull { !it.optBoolean("archived") }
    val archived = same.firstOrNull { it.optBoolean("archived") }
    when {
        active != null -> Text(stringResource(R.string.category_delete_keep_reuse, destination, active.text("name")), color = ur.muted, style = MaterialTheme.typography.bodySmall)
        archived != null -> Text(stringResource(R.string.category_delete_keep_restore, destination, archived.text("name")), color = ur.muted, style = MaterialTheme.typography.bodySmall)
        else -> Field(childName, onName, stringResource(R.string.subcategory_name))
    }
    shown.optJSONObject("counts")?.let { counts ->
        val labeled = counts.optInt("labeled")
        val plain = counts.optInt("keptPlain")
        val labeledText = Words.countAs(R.plurals.category_delete_keep_lines, labeled.toLong(), grouped(labeled))
        val text = if (plain > 0) "$labeledText ${Words.countAs(R.plurals.category_delete_keep_lines_plain, plain.toLong(), grouped(plain), destination)}" else labeledText
        Text(text, color = ur.muted, style = MaterialTheme.typography.bodySmall)
    }
}

/** The month's figures before and after, as the engine worked them out with the delete applied. */
@Composable
private fun Figures(month: JSONObject, destination: String?, currency: String) {
    val before = month.optJSONObject("before") ?: JSONObject()
    val after = month.optJSONObject("after") ?: JSONObject()
    // Unassigned, as the picker above and the budget's banner name it.
    val rows = listOfNotNull(
        stringResource(R.string.category_unassigned) to "readyToAssign",
        destination?.let { it to "replacement" },
        stringResource(R.string.category_delete_overspending) to "overspending",
        stringResource(R.string.category_delete_reserved) to "reserved",
    )
    Text(stringResource(R.string.category_delete_figures, monthLabel(month.text("month"))), style = MaterialTheme.typography.titleSmall, color = ur.text)
    ListCard {
        rows.forEachIndexed { index, (label, key) ->
            val value = beforeAndAfter(before.optLong(key), after.optLong(key), currency)
            // The label beside its figures while it fits in two lines unbroken; at large text it takes
            // the line and the figures go whole under it.
            BesideOrUnder(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(horizontal = 16.dp, vertical = 10.dp),
                start = { Text(Money.own(label), style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, color = ur.text) },
                end = { Text(maskArrows(value), Modifier.spokenAmounts(value), style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = FontWeight.SemiBold, color = ur.text) })
            if (index < rows.lastIndex) Hairline(start = 16.dp)
        }
    }
}

/**
 * One figure before and after, through the catalog's `change_from_to` as the other before-and-after
 * lines say it: its direction and arrow are the language's ("before ← after" in Arabic), never a
 * literal → in code.
 */
internal fun beforeAndAfter(before: Long, after: Long, currency: String): String =
    Words[R.string.change_from_to, money(before, currency), money(after, currency)]

private fun grouped(n: Int) = "%,d".format(Locale.ROOT, n)

/** "3 transactions, 1 schedule, its assigned money", from the engine's usage. */
internal fun usageText(usage: JSONObject): String = listOfNotNull(
    usage.optInt("transactions").takeIf { it > 0 }?.let { Words.countAs(R.plurals.payee_transactions, it.toLong(), grouped(it)) },
    usage.optInt("schedules").takeIf { it > 0 }?.let { Words.countAs(R.plurals.category_usage_schedules, it.toLong(), grouped(it)) },
    usage.optInt("payees").takeIf { it > 0 }?.let { Words.countAs(R.plurals.category_usage_payees, it.toLong(), grouped(it)) },
    usage.optInt("rules").takeIf { it > 0 }?.let { Words.countAs(R.plurals.category_usage_rules, it.toLong(), grouped(it)) },
    usage.optInt("loans").takeIf { it > 0 }?.let { Words.countAs(R.plurals.category_usage_loans, it.toLong(), grouped(it)) },
    if (usage.optInt("termDeposits") > 0) Words[R.string.account_type_term_deposit] else null,
    if (usage.optInt("savingsGoals") > 0) Words[R.string.category_usage_savings_goals] else null,
    if (usage.optInt("assignments") > 0) Words[R.string.category_usage_assigned] else null,
).joinToString(Words[R.string.list_separator])
