package app.urbudget.nativeapp.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.PayeeChoices
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Words
import org.json.JSONArray
import org.json.JSONObject
import java.util.UUID

/**
 * The bank names a payee goes by are its import rules: a bank payee containing a rule's `match` is the
 * rule's payee. The rules run in the shared engine, which also works out the rule text to offer for
 * some bank text (`payeeRuleSuggestion`, payee_rules/suggestion.rs), as on the desktop and the iPhone.
 */
internal object BankNames {
    /** Bank text seen on a payee's transactions, with the rule text that would name it that payee. */
    data class Seen(val raw: String, val match: String)

    /** The bank texts a `payeeRuleSuggestion` read without `text` found on the payee's transactions. */
    fun seen(read: JSONObject): List<Seen> = read.rows("seen").map { Seen(it.text("text"), it.text("match")) }

    /**
     * The bank text of a transaction from a bank file that was saved under a new payee, for a rule that
     * would remember it: null for a transfer, a transaction typed by hand, or an unchanged name.
     */
    fun renamed(original: JSONObject?, payee: String, transfer: Boolean): String? {
        if (original == null || transfer || payee.isBlank()) return null
        return original.text("importedPayee").takeIf { it.isNotBlank() && original.text("payee") != payee }
    }

    /** A new rule naming bank payees with [match] as [payee], keeping whatever category they're given. */
    fun rule(match: String, payee: String): JSONObject = JSONObject().put("id", UUID.randomUUID().toString()).put("match", match).put("payee", payee).put("categoryId", JSONObject.NULL)

    /** Why [match] can't be another bank name of [payee]: it's already a rule, its own or someone else's. Null when it's free. */
    fun taken(rules: List<JSONObject>, match: String, payee: String): String? {
        val key = PayeeChoices.normalize(match)
        val owner = (rules.firstOrNull { PayeeChoices.normalize(it.text("match")) == key } ?: return null).text("payee")
        return when {
            owner == payee -> Words[R.string.match_is_already_one_of_payee_s_bank_names, match, payee]
            owner.isBlank() -> Words[R.string.match_is_already_a_rule_change_it_on_the_import, match]
            else -> Words[R.string.match_is_already_a_rule_for_payee_change_it_on, match, owner]
        }
    }

    /**
     * Offers to remember a renamed bank payee as a rule, when the engine finds rule text that would give
     * [bankText] this payee from now on, then to rename earlier transactions with that bank text too.
     * The form it follows has closed, so it's asked and answered in messages over the page.
     */
    fun offerRule(vm: BudgetViewModel, toasts: Toasts, toast: (String, Boolean) -> Unit, payee: String, bankText: String) {
        val name = payee.trim()
        vm.query("payeeRuleSuggestion", JSONObject().put("payee", name).put("text", bankText), onError = {}) { read ->
            val match = read.text("match").ifBlank { return@query }
            val rule = rule(match, name)
            toasts.show(Words[R.string.always_use_payee_for_bank_payees_with_match, name, match], ToastAction(Words[R.string.add_rule]) {
                vm.saveRule(rule) {
                    // The engine's count, with the key Apply carries: a budget that moved on asks again.
                    val ids = JSONArray().put(rule.text("id"))
                    vm.query("payeeRulePreview", JSONObject().put("ruleIds", ids), onError = { toast(Words[R.string.rule_added], true) }) { found ->
                        val count = found.optLong("count")
                        if (count > 0) toasts.show(Words.count(R.plurals.rule_added_apply_it_to_count_earlier, count),
                            ToastAction(Words[R.string.common_apply]) { apply(vm, ids, found.text("previewKey")) { toast(Words.count(R.plurals.updated_count_transactions, count), true) } })
                        else toast(Words[R.string.rule_added], true)
                    }
                }
            })
        }
    }

    /** Names the transactions already here as these rules would, for the count whose key is [key]. */
    fun apply(vm: BudgetViewModel, ruleIds: JSONArray, key: String, onSuccess: () -> Unit) =
        vm.runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "reapplyPayeeRules").put("ruleIds", ruleIds).put("confirmedPreviewKey", key)), onSuccess = onSuccess)
}

/**
 * The bank names a payee goes by, as the desktop's payee page and the iPhone list them: its rules, text
 * its bank files used that the rules would name otherwise ([seen]), and Apply for earlier transactions.
 * Each change saves at once, with Undo; [changed] is told once it has, since the editor around this
 * stands on the budget it opened on.
 */
@Composable
internal fun PayeeBankNames(payee: String, seen: List<BankNames.Seen>, budget: JSONObject, vm: BudgetViewModel, changed: () -> Unit) {
    val toast = LocalToast.current
    val rules = remember(budget, payee) { budget.rows("payeeRules").filter { it.text("payee") == payee } }
    // One just added as a bank name goes at once, before the transactions are read again.
    val offered = remember(seen, rules) { val matches = rules.map { it.text("match") }.toSet(); seen.filter { it.match !in matches } }
    val categories = remember(budget) { budget.rows("categories").associate { it.text("id") to it.text("name") } }
    var text by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    // Held from a tap until its change has had its turn: a second tap would find the budget moving.
    var busy by remember { mutableStateOf(false) }
    val pending = rememberPrepared(budget, payee) {
        if (rules.isEmpty()) null else runCatching { vm.read("payeeRulePreview", JSONObject().put("ruleIds", JSONArray(rules.map { it.text("id") }))) }.getOrNull()
    }
    fun change(run: () -> Unit) { if (!busy) { busy = true; error = null; run(); vm.afterPending { busy = false } } }
    fun add(typed: String) {
        val match = typed.trim()
        if (match.isEmpty()) return
        BankNames.taken(budget.rows("payeeRules"), match, payee)?.let { error = it; return }
        change {
            vm.saveRule(BankNames.rule(match, payee)) { changed(); toast(Words[R.string.bank_payees_with_match_are_now_named_payee, match, payee], true) }
            text = ""
        }
    }
    fun remove(rule: JSONObject) = change {
        vm.runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "deletePayeeRule").put("id", rule.text("id")))) {
            changed(); toast(Words[R.string.removed_match_from_payee, rule.text("match"), payee], true)
        }
    }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(stringResource(R.string.bank_names), style = MaterialTheme.typography.titleSmall, color = ur.text)
        if (rules.isNotEmpty()) ListCard {
            rules.forEachIndexed { index, rule ->
                ListRow("“${rule.text("match")}”", subtitle = pairName(budget, rule, categories), divider = index < rules.lastIndex) {
                    IconButton({ remove(rule) }, enabled = !busy) { Icon(Icons.Outlined.Close, stringResource(R.string.remove_name, rule.text("match")), tint = ur.muted) }
                }
            }
        }
        // Each one added is a row above the field, and what's said about it opens under it: while it's typed in,
        // both stay clear of the keyboard, with room for the message over the form's foot.
        val inView = remember { BringIntoViewRequester() }
        var size by remember { mutableStateOf(IntSize.Zero) }
        var typing by remember { mutableStateOf(false) }
        val foot = with(LocalDensity.current) { 84.dp.toPx() }
        LaunchedEffect(rules.size, size) {
            if (!typing) return@LaunchedEffect
            withFrameNanos { }; withFrameNanos { }
            inView.bringIntoView(Rect(0f, 0f, size.width.toFloat(), size.height + foot))
        }
        Column(Modifier.bringIntoViewRequester(inView).onSizeChanged { size = it }.onFocusChanged { typing = it.hasFocus }) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Field(text, { text = it; error = null }, stringResource(R.string.text_the_bank_uses_e_g_amzn_mktp), modifier = Modifier.weight(1f).testTag("bank-name"))
                TextButton({ add(text) }, enabled = text.isNotBlank() && !busy) { Text(stringResource(R.string.common_add), fontWeight = FontWeight.SemiBold) }
            }
            Box(if (error != null) Modifier.padding(top = 10.dp) else Modifier) { FormError(error) }
        }
        if (offered.isNotEmpty()) ListCard {
            offered.forEachIndexed { index, item ->
                ListRow(stringResource(R.string.payee_add_named, item.match), subtitle = Money.joined(listOf(stringResource(R.string.seen_in_a_bank_file), item.raw)), icon = Icons.Outlined.Add,
                    onClick = { add(item.match) }, chevron = false, divider = index < offered.lastIndex)
            }
        }
        val count = pending?.optLong("count") ?: 0
        if (count > 0) TextButton({
            change {
                BankNames.apply(vm, JSONArray(rules.map { it.text("id") }), pending!!.text("previewKey")) { changed(); toast(Words.count(R.plurals.updated_count_transactions, count), true) }
            }
        }, enabled = !busy) { Text(Words.count(R.plurals.apply_to_count_earlier_transactions, count), color = ur.accent, fontWeight = FontWeight.SemiBold) }
        Text(stringResource(R.string.bank_files_name_the_same_place_in_different_ways, payee), style = MaterialTheme.typography.bodySmall, color = ur.muted)
    }
}
