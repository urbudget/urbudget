package app.urbudget.nativeapp.ui

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ArrowForward
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material.icons.outlined.UnfoldMore
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.DepositAsk
import app.urbudget.nativeapp.DepositDraft
import app.urbudget.nativeapp.Deposits
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import org.json.JSONObject
import java.time.LocalDate

/**
 * Opens the forms of an account's card or page: it reads one, then the sheet comes up filled in
 * ([DepositFormSheet]). The page holds it, outside its lazy rows, so a form outlasts the row it was
 * opened from. A form that can't be had says so as the app's messages do, and nothing opens.
 */
@Stable
internal class DepositDesk(private val vm: BudgetViewModel, private val scope: CoroutineScope) {
    var open by mutableStateOf<OpenDeposit?>(null)
        private set
    /** Its form is being read: the buttons that open one wait. */
    var busy by mutableStateOf(false)
        private set

    fun begin(ask: DepositAsk, account: String) {
        if (busy || open != null) return
        val budget = vm.state.value.budget ?: return
        busy = true
        scope.launch {
            vm.await(ask.form, ask.params(account, LocalDate.now().toString()))
                .onSuccess { open = OpenDeposit(DepositDraft(ask, it), account, budget) }
                .onFailure { vm.notifyError(it.message.orEmpty()) }
            busy = false
        }
    }

    fun close() { open = null }
}

/** A form as it was opened: what it asked for, the account it's about and the budget it was read from. */
internal class OpenDeposit(val draft: DepositDraft, val account: String, val budget: JSONObject)

@Composable
internal fun rememberDepositDesk(vm: BudgetViewModel): DepositDesk {
    val scope = rememberCoroutineScope()
    return remember(vm) { DepositDesk(vm, scope) }
}

/** The desk's form, while one is open. */
@Composable
internal fun DepositForms(desk: DepositDesk, vm: BudgetViewModel, viewOnly: Boolean) {
    desk.open?.let { opened -> key(opened) { DepositFormSheet(opened, vm, viewOnly, desk::close) } }
}

/**
 * Everything done to a certificate or a savings account goes through this one sheet. The engine says
 * what it asks, with its defaults, and checks it; saving is one change, which Undo takes back.
 */
@Composable
internal fun DepositFormSheet(opened: OpenDeposit, vm: BudgetViewModel, viewOnly: Boolean, close: () -> Unit) {
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val currency = opened.budget.text("currency")
    var draft by remember { mutableStateOf(opened.draft) }
    // Few need them: open from the start only when one already says something.
    var more by remember { mutableStateOf(opened.draft.startsOpen) }
    var saving by remember { mutableStateOf(false) }
    // The renewal's other form is being read.
    var switching by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    fun renew(mode: String) {
        if (mode == draft.ask.mode || switching) return
        switching = true
        error = null
        scope.launch {
            vm.await(draft.ask.form, draft.ask.copy(mode = mode).params(opened.account, LocalDate.now().toString()))
                .onSuccess { draft = draft.renewed(mode, it) }.onFailure { error = it.message }
            switching = false
        }
    }
    fun save() = withCurrentBudget(opened.budget, vm) {
        val sent = draft
        saving = true
        vm.runCommand(sent.ask.command, sent.args(), onFailure = { saving = false }) {
            Deposits.done(sent.ask, sent.name.ifEmpty { sent.value("reference") })?.let { toast(it, true) }
            close()
        }
    }

    // Keep the draft visible if an editor becomes a viewer while this form is open.
    val blocked = viewOnly || saving || switching
    FormDialog(draft.title, rememberLeave(changed(draft.values)) { if (!saving) close() }, confirm = draft.form.text("save"), enabled = !blocked, messages = true, onConfirm = ::save) {
        DepositFields(draft, currency, vm, Modifier.heldBack(blocked), more, { more = it }, ::renew) { name, value -> error = null; draft = draft.with(name, value) }
        FormError(if (viewOnly) stringResource(R.string.household_view_only_detail) else error)
    }
}

/** The form's fields, in the order they're answered: what's being settled, what it changes, the certificates one credit covers, and what few need. */
@Composable
internal fun DepositFields(draft: DepositDraft, currency: String, vm: BudgetViewModel, modifier: Modifier = Modifier, more: Boolean = false, onMore: (Boolean) -> Unit = {},
                           renew: (String) -> Unit = {}, set: (String, String) -> Unit) {
    Column(modifier.fillMaxWidth().animateContentSize(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        draft.form.text("message").takeIf(String::isNotEmpty)?.let { HelpText(it, Modifier.padding(horizontal = 4.dp)) }
        if (draft.renewing) Segmented(listOf("renewAll" to stringResource(R.string.deposit_keep_the_profit_in), "renewPrincipal" to stringResource(R.string.deposit_pay_the_profit_out)),
            draft.ask.mode, renew)
        val term = draft.form.optJSONObject("term")
        val review = draft.form.rows("review")
        val total = draft.total(currency)
        if (term != null || review.isNotEmpty()) ListCard {
            term?.let { ListRow(stringResource(R.string.deposit_locked), value = money(it.optLong("principal"), currency), divider = total != null || review.isNotEmpty()) }
            total?.let { (label, amount) -> ListRow(label, value = amount, divider = review.isNotEmpty(), stackable = true, total = true) }
            review.forEachIndexed { i, line -> ReviewLine(line.text("label"), money(line.optLong("before"), currency), money(line.optLong("after"), currency), i < review.lastIndex) }
        }
        draft.entries.forEach { DepositField(draft, it, currency, vm, set) }
        draft.main.forEach { DepositField(draft, it, currency, vm, set) }
        if (draft.certificates.isNotEmpty()) {
            Column(Modifier.padding(start = 4.dp, end = 4.dp, top = 6.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(stringResource(R.string.deposit_profit_paid_on_each), style = MaterialTheme.typography.titleSmall, color = ur.text)
                HelpText(stringResource(R.string.deposit_leave_out_the_ones_this_credit_doesnt_cover))
            }
            draft.certificates.forEach { field ->
                val certificate = field.getJSONObject("term")
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    PrivateAmountField(draft.value(field.text("name")), { set(field.text("name"), it) }, certificate.text("name"))
                    HelpText(stringResource(R.string.deposit_amount_locked, money(certificate.optLong("principal"), currency)), Modifier.padding(horizontal = 16.dp))
                }
            }
        }
        if (draft.extra.isNotEmpty()) Disclosure(stringResource(R.string.more_options), Fold(more) { onMore(!more) }) {
            draft.extra.forEach { DepositField(draft, it, currency, vm, set) }
        }
    }
}

/** What the change does to a figure: as it is, then as it will be. */
@Composable
private fun ReviewLine(label: String, before: String, after: String, divider: Boolean) {
    Column(Modifier.semantics(mergeDescendants = true) {}) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(label, style = MaterialTheme.typography.bodySmall, color = ur.muted)
            EvenOrStacked(gap = 12.dp, fill = false) {
                listOf(R.string.loan_now to before, R.string.after to after).forEach { (name, amount) ->
                    val last = name == R.string.after
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        if (last) Icon(Icons.AutoMirrored.Outlined.ArrowForward, null, Modifier.padding(end = 10.dp).size(16.dp), tint = ur.muted)
                        Column {
                            Text(stringResource(name), style = MaterialTheme.typography.labelSmall, color = ur.muted)
                            Text(amount, Modifier.spokenAmounts(amount), style = MaterialTheme.typography.bodyLarge.merge(Tabular), color = if (last) ur.text else ur.text2,
                                fontWeight = if (last) FontWeight.SemiBold else FontWeight.Normal, maxLines = 1)
                        }
                    }
                }
            }
        }
        if (divider) CardLine()
    }
}

@Composable
private fun DepositField(draft: DepositDraft, field: JSONObject, currency: String, vm: BudgetViewModel, set: (String, String) -> Unit) {
    val name = field.text("name")
    val label = field.text("label")
    val value = draft.value(name)
    val change: (String) -> Unit = { set(name, it) }
    when (field.text("kind")) {
        "choice" -> if (field.text("role").isEmpty()) Choice(label, value, field.rows("options").map { it.text("id") to it.text("name") }, change)
            else {
                var picking by remember(name) { mutableStateOf(false) }
                PickedField(label, draft.option(field), currency) { picking = true }
                if (picking) DepositPicker(field, value, currency, vm, { picking = false }) { picking = false; change(it) }
            }
        "date" -> DateField(value, change, label)
        "money" -> PrivateAmountField(value, change, label)
        "percent" -> Field(value, change, label, numeric = true, ltr = true)
        else -> Field(value, change, label)
    }
}

/** An account, a category or a bank entry as chosen: its list opens at a tap. */
@Composable
private fun PickedField(label: String, chosen: JSONObject?, currency: String, open: () -> Unit) {
    val entry = chosen?.optJSONObject("entry") ?: return PickerField(label, chosen?.shownName(), stringResource(R.string.common_choose), open)
    val amount = money(entry.optLong("amount"), currency)
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(fieldFill()).clickable(onClickLabel = stringResource(R.string.choose_field, label), onClick = open)
        .padding(start = 16.dp, end = 10.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(label, style = MaterialTheme.typography.bodySmall, color = ur.muted)
            Text(Money.own(entry.text("payee")), style = MaterialTheme.typography.bodyLarge, color = ur.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(Money.joined(listOf(Money.date(entry.text("date")), entry.text("account"))), style = MaterialTheme.typography.bodySmall, color = ur.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Text(amount, Modifier.padding(horizontal = 8.dp).spokenAmounts(amount), style = MaterialTheme.typography.bodyLarge.merge(Tabular), color = ur.text, fontWeight = FontWeight.SemiBold, maxLines = 1)
        Icon(Icons.Outlined.UnfoldMore, null, tint = ur.muted)
    }
}

private fun JSONObject.shownName() = text("label").ifEmpty { text("name") }

/** The choices whose words hold every word looked for: a name and its group, or an entry's payee, account, day and (when visible) amount. */
internal fun matchingOptions(options: List<JSONObject>, search: String, currency: String, hidden: Boolean = AmountPrivacy.hidden): List<JSONObject> {
    val locale = Money.interfaceLocale
    val words = search.trim().lowercase(locale).split(' ').filter(String::isNotEmpty)
    if (words.isEmpty()) return options
    return options.filter { option ->
        val entry = option.optJSONObject("entry")
        val parts = if (entry != null) {
            listOf(entry.text("payee"), entry.text("account"), Money.date(entry.text("date"))) +
                if (hidden) emptyList() else listOf(money(entry.optLong("amount"), currency))
        } else {
            listOf(option.shownName(), option.text("name"), option.text("group"))
        }
        val text = parts.joinToString(" ").lowercase(locale)
        words.all { it in text }
    }
}

/** The list behind an account, a category or a bank entry, drawn as the app's own pickers are, with only what this form can take. */
@Composable
private fun DepositPicker(field: JSONObject, selected: String, currency: String, vm: BudgetViewModel, onDismiss: () -> Unit, pick: (String) -> Unit) {
    val state by vm.state.collectAsStateWithLifecycle()
    val options = remember(field) { field.rows("options") }
    val role = field.text("role")
    var search by remember { mutableStateOf("") }
    val hidden = AmountPrivacy.hidden
    val shown = remember(options, search, hidden) { matchingOptions(options, search, currency, hidden).groupBy { it.text("group") }.toList() }
    val accounts = remember(state.budget) { state.budget?.rows("accounts")?.associateBy { it.text("id") }.orEmpty() }
    val balances = remember(state.summary) { state.summary?.rows("accounts")?.associate { it.text("id") to it.optLong("balance") }.orEmpty() }
    val available = remember(state.summary) { state.summary?.rows("categories")?.associate { it.text("id") to it.optLong("available") }.orEmpty() }
    val long = options.size > 10
    val height = screenHeight()
    UrSheet(onDismiss) {
        SheetHeader(field.text("label"), onDismiss, null, null)
        if (long) SearchField(search, { search = it }, stringResource(if (role == "category") R.string.category_search else R.string.common_search), Modifier.padding(horizontal = Gutter))
        // A list that's searched keeps its height as it narrows; a short one is as tall as its rows.
        LazyColumn(Modifier.fillMaxWidth().then(if (long) Modifier.height(height * .66f) else Modifier.heightIn(max = height * .7f)).testTag("deposit-picker"),
            contentPadding = PaddingValues(top = 8.dp, bottom = 24.dp)) {
            shown.forEach { (group, rows) ->
                if (group.isNotEmpty()) item(key = "g:$group", contentType = "group") {
                    Text(group.uppercase(Money.interfaceLocale), Modifier.fillMaxWidth().background(ur.surface2).padding(horizontal = 20.dp, vertical = 8.dp),
                        style = MaterialTheme.typography.labelSmall, color = ur.muted, letterSpacing = headerTracking)
                }
                items(rows, key = { "o:${it.text("id")}" }, contentType = { role }) { option ->
                    val id = option.text("id")
                    val chosen = id == selected
                    val entry = option.optJSONObject("entry")
                    val account = if (role == "account") accounts[id] else null
                    val tick: (@Composable () -> Unit)? = if (chosen) ({ Icon(Icons.Outlined.Check, null, tint = ur.accent) }) else null
                    when {
                        entry != null -> ListRow(entry.text("payee"), subtitle = Money.joined(listOf(Money.date(entry.text("date")), entry.text("account"))),
                            value = money(entry.optLong("amount"), currency), onClick = { pick(id) }, chevron = false, trailing = tick, divider = true)
                        account != null -> ListRow(option.shownName(), subtitle = accountTypeLabel(account), value = balances[id]?.let { money(it, currency) },
                            valueColor = if ((balances[id] ?: 0) < 0) ur.negative else ur.text, icon = accountIcon(account), onClick = { pick(id) }, chevron = false, trailing = tick, divider = true)
                        else -> PickerRow(option.shownName(), null, if (role == "category" && id.isNotEmpty()) available[id] else null, currency, chosen) { pick(id) }
                    }
                }
            }
            if (shown.isEmpty()) item(key = "none") { Text(stringResource(R.string.common_no_matching_options), Modifier.padding(24.dp), color = ur.muted) }
        }
    }
}
