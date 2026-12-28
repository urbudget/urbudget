package app.urbudget.nativeapp.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.Notes
import androidx.compose.material.icons.outlined.AccountBalance
import androidx.compose.material.icons.outlined.CalendarToday
import androidx.compose.material.icons.outlined.CheckCircle
import androidx.compose.material.icons.outlined.CurrencyExchange
import androidx.compose.material.icons.outlined.Storefront
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.TextButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.EngineCodes
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.PayeeInfo
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Reimbursements
import app.urbudget.nativeapp.RegisterIndex
import app.urbudget.nativeapp.Uncategorized
import app.urbudget.nativeapp.Words
import app.urbudget.nativeapp.payees
import app.urbudget.nativeapp.payeesRead
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import java.util.UUID

/** Money coming back for something paid. */
internal val ReimburseIcon: ImageVector get() = Icons.Outlined.CurrencyExchange

/**
 * The register's money-back marks for [budget] (the engine's `reimbursements`), read once for the
 * snapshot. A read that fails marks nothing, and is tried again the next time.
 */
internal suspend fun reimbursementsOf(vm: BudgetViewModel, budget: JSONObject): Reimbursements {
    (vm.pages["reimbursements", budget]?.value as? Reimbursements)?.let { return it }
    val read = vm.await("reimbursements", JSONObject()).getOrNull() ?: return Reimbursements.None
    return vm.pages.derived("reimbursements", budget) { Reimbursements.of(budget, read) }
}

/**
 * The register's Needs-a-category marks for [budget]: the engine's set with no day limit, read once
 * for the snapshot. A read that fails marks nothing, and is tried again the next time.
 */
internal suspend fun needsCategoryLinesOf(vm: BudgetViewModel, budget: JSONObject): Uncategorized.Counts? {
    (vm.pages["needsCategoryLines", budget]?.value as? Uncategorized.Counts)?.let { return it }
    val read = vm.await("needsCategory", JSONObject().put("asOfDate", RegisterIndex.NEEDS_ALL_DAYS)).getOrNull() ?: return null
    return vm.pages.derived("needsCategoryLines", budget) { Uncategorized.Counts.of(read) }
}

/**
 * The engine's money-back figures for the transaction [id] in [budget], for its form: its own when
 * it can be paid back, though nothing has come back yet, and what it pays back. Null until read, and
 * the last snapshot's while the next is read.
 */
@Composable
internal fun rememberReimbursements(vm: BudgetViewModel, budget: JSONObject, id: String): Reimbursements? =
    rememberPage(vm, "reimbursements:of", id, budget) {
        Reimbursements.of(budget, vm.await("reimbursements", JSONObject().put("ids", JSONArray().put(id))).getOrThrow())
    }.value

/**
 * Recording money that came back for an expense (reimburse.rs): all that's left of it or a part, as
 * a new deposit or out of money in already recorded, put back into the categories it was spent from.
 * A dedicated deposit can be deleted. Money already in the register is unlinked instead.
 */
@Composable
internal fun ReimburseSheet(expenseId: String, budget: JSONObject, summary: JSONObject?, vm: BudgetViewModel,
                            onDeleted: (String) -> Unit = {}, close: () -> Unit) {
    val openedBudget = remember { budget }
    val toast = LocalToast.current
    val currency = budget.text("currency")
    val today = remember { LocalDate.now().toString() }
    val expense = remember(budget, expenseId) { Reimbursements.find(budget, expenseId) }
    val accountNames = remember(budget) { budget.rows("accounts").associate { it.text("id") to it.text("name") } }
    // Where a new deposit can go: the open budget accounts (the engine's purchaseEligible).
    val accountsView = rememberAccountView(vm, budget)
    val openBudgetAccount = { account: JSONObject -> accountsView?.get(account.text("id"))?.purchaseEligible == true }
    val depositId = remember { UUID.randomUUID().toString() }
    val startCleared = LocalPreferences.current.newCleared
    var details by remember { mutableStateOf<JSONObject?>(null) }
    var loadError by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var howMuch by remember { mutableStateOf("full") }
    val pad = rememberPad(null)
    var keypad by remember { mutableStateOf(false) }
    var source by remember { mutableStateOf("new") }
    var account by remember { mutableStateOf("") }
    var date by remember { mutableStateOf(today) }
    var from by remember(expenseId) { mutableStateOf(expense?.text("payee").orEmpty()) }
    var memo by remember { mutableStateOf("") }
    var candidate by remember { mutableStateOf<String?>(null) }
    var picking by remember { mutableStateOf(false) }
    var dating by remember { mutableStateOf(false) }
    var pickingPayee by remember { mutableStateOf(false) }
    // The budget's payees, most used first, for From.
    val payees by produceState(emptyList<PayeeInfo>(), budget) { value = runCatching { payees(vm.read("payees", payeesRead()), budget).list }.getOrDefault(emptyList()) }
    var saving by remember { mutableStateOf(false) }
    // While it's open, why a command wasn't saved is said over the form alone, not by the app-wide error too.
    val onScreen = rememberShown()
    var confirming by remember(budget) { mutableStateOf<JSONObject?>(null) }
    // Money back that fits the deposit only with less detail: the engine's preview of it, shown for
    // the person to confirm (reimburse.rs, brief 03b). Any change to what's recorded asks again.
    var reduced by remember { mutableStateOf<JSONObject?>(null) }
    // Read when it opens, and again whenever the budget changes (one unlinked here, a sync), the last
    // reading staying in view meanwhile. A reading a newer budget overtook is read again, not said.
    DisposableEffect(budget, expenseId) {
        val job = vm.query("reimbursement", JSONObject().put("expenseId", expenseId), onError = { message ->
            if (vm.state.value.budget === budget) { if (details == null) loadError = message else error = message }
        }) { reply ->
            val candidates = reply.rows("candidates")
            if (details == null) {
                // The purchase account, offered while it takes deposits (checked where it's shown and saved). A matching deposit is only a suggestion.
                account = reply.text("accountId")
                candidate = candidates.firstOrNull()?.takeIf { it.optBoolean("exact") }?.text("transactionId")
            } else if (candidates.none { it.text("transactionId") == candidate })
                candidate = candidates.firstOrNull()?.takeIf { it.optBoolean("exact") }?.text("transactionId")
            details = reply; loadError = null
        }
        onDispose { job.cancel() }
    }
    val read = details
    // The account a new deposit goes into, while it takes deposits.
    val depositAccount = budget.row("accounts", account)?.takeIf(openBudgetAccount)
    val remaining = read?.optLong("remaining") ?: 0L
    val candidates = remember(read) { read?.rows("candidates").orEmpty() }
    val using = if (source == "existing" && candidates.isNotEmpty()) "existing" else "new"
    val chosen = candidates.firstOrNull { it.text("transactionId") == candidate }
    val typed = if (howMuch == "full") remaining else pad.cents ?: 0L
    // Out of a deposit that has less free than that, what it has is what's recorded.
    val amount = if (using == "existing" && chosen != null) minOf(typed, chosen.optLong("free")) else typed
    val valid = read != null && remaining > 0 && typed in 1..remaining && (howMuch == "full" || pad.cents != null) && when (using) {
        "existing" -> chosen != null
        // Money that came back has come: a day ahead would make it a scheduled transaction.
        else -> depositAccount != null && runCatching { LocalDate.parse(date) }.isSuccess && date <= today
    }
    retainEditorDraft(vm, "reimburse", openedBudget, JSONObject().put("expenseId", expenseId).put("depositId", depositId).put("howMuch", howMuch).put("expression", pad.text)
        .put("source", using).put("account", account).put("date", date).put("from", from).put("memo", memo).put("candidate", candidate ?: ""))

    /** A budget command from this sheet: done when it's saved, and why not over the form when it isn't. */
    fun command(method: String, params: JSONObject, done: () -> Unit) {
        error = null
        val failures = vm.operationFailureEpoch
        vm.showingOwnFailure(onScreen) { vm.runCommand(method, params, onSuccess = done) }
        vm.afterPending { if (vm.operationFailureEpoch != failures) { saving = false; error = vm.operationFailureMessage ?: Words[R.string.model_action_not_saved] } }
    }
    LaunchedEffect(using, candidate, account, date, amount) { reduced = null }
    val record = record@{
        if (!valid || saving) return@record
        val params = JSONObject().put("expenseId", expenseId).put("amount", amount)
        if (using == "existing") params.put("existingId", chosen!!.text("transactionId"))
        else params.put("deposit", JSONObject().put("id", depositId).put("accountId", account).put("date", date).put("payee", from.trim()).put("memo", memo.trim())
            // As a new transaction starts in the form: cleared as Settings says.
            .put("status", if (startCleared) "cleared" else "uncleared"))
        val asking = JSONObject(params.toString())
        reduced?.text("previewKey")?.ifBlank { null }?.let { params.put("confirmedPreviewKey", it) }
        val payee = expense?.text("payee").orEmpty()
        val said = if (payee.isBlank()) Words[R.string.reimburse_recorded, money(amount, currency)] else Words[R.string.reimburse_recorded_for, money(amount, currency), payee]
        saving = true
        error = null
        val failures = vm.operationFailureEpoch
        // Every refusal is answered here: said over the form, or read afresh and asked again.
        vm.showingOwnFailure(onScreen) { vm.runCommand("reimburse", params, onSuccess = { close(); toast(said, true) }) }
        vm.afterPending {
            if (vm.operationFailureEpoch == failures) return@afterPending
            saving = false
            val code = vm.operationFailureCode
            if (code == null) { error = vm.operationFailureMessage ?: Words[R.string.model_action_not_saved]; return@afterPending }
            // Nothing was written: read afresh what would be, and ask again. Never sent again by itself.
            reduced = null
            if (code == EngineCodes.STALE) error = Words[R.string.reimburse_stale]
            vm.query("reimbursementPreview", asking, onError = { error = it }) { fresh -> if (fresh.optBoolean("reducedDetail")) reduced = fresh }
        }
    }
    fun reverse(line: JSONObject, delete: Boolean) {
        if (saving) return
        val transaction = line.text("transactionId")
        confirming = null
        saving = true
        command("unreimburse", JSONObject().put("transactionId", transaction).put("expenseId", expenseId).put("deleteTransaction", delete)) {
            saving = false
            if (delete) {
                onDeleted(transaction)
                toast(Words[R.string.deleted_named, Words[R.string.reimburse_chip_deposit]], true)
            } else toast(Words[R.string.reimburse_unlinked], true)
        }
    }
    // The account and the deposit it starts on are the engine's reading, not something typed.
    val leave = rememberLeave(changed(howMuch, pad.text, source, account.takeIf { it != read?.text("accountId") }.orEmpty(), date, from, memo), close)
    UrSheet(leave) {
        // Paid back in full there's nothing to record: Done closes it.
        if (read != null && remaining == 0L) SheetHeader(stringResource(R.string.reimburse_action), leave, null, null)
        else SheetHeader(stringResource(R.string.reimburse_action), leave,
            stringResource(if (reduced == null) R.string.reimburse_record else R.string.reimburse_confirm_record), { record() }, enabled = valid && !saving)
        Column(Modifier.fillMaxWidth().weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(horizontal = Gutter).padding(bottom = 20.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (expense != null) ExpenseCard(expense, budget, accountNames, currency)
            if (read == null) {
                FormError(loadError)
                if (loadError == null) DelayedSpinner(Modifier.fillMaxWidth().height(160.dp))
            } else {
                val back = read.rows("reimbursements")
                if (back.isNotEmpty()) {
                    SheetSection(stringResource(R.string.reimburse_so_far))
                    ListCard {
                        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            val spent = read.optLong("spent")
                            val reach = if (spent > 0) (read.optLong("reimbursed").toFloat() / spent).coerceIn(0f, 1f) else 0f
                            Box(Modifier.fillMaxWidth().height(4.dp).clip(RoundedCornerShape(2.dp)).background(ur.text.copy(alpha = .08f))) {
                                Box(Modifier.fillMaxHeight().fillMaxWidth(reach).clip(RoundedCornerShape(2.dp)).background(ur.positive))
                            }
                            val progress = stringResource(R.string.reimburse_progress, money(read.optLong("reimbursed"), currency), money(spent, currency))
                            Text(progress, Modifier.spokenAmounts(progress), style = MaterialTheme.typography.bodyMedium, color = ur.text)
                        }
                        Hairline()
                        back.forEachIndexed { index, line ->
                            val name = accountNames[line.text("accountId")].orEmpty()
                            ListRow(line.text("payee").ifBlank { name }, Modifier.testTag("reimbursement:${line.text("transactionId")}"),
                                subtitle = Money.joined(listOf(Money.date(line.text("date")), name).filter { it.isNotBlank() }),
                                value = Money.signed(line.optLong("amount"), currency), valueColor = ur.positive, chevron = false, divider = index < back.lastIndex,
                                // At the largest text the amount and its action go under the payee and date, which stay whole.
                                stackable = true, trailing = {
                                    val action = line.text("reversal")
                                    if (action == "delete" || action == "choose") {
                                        SmallAction(stringResource(if (action == "delete") R.string.common_delete else R.string.common_undo),
                                            { if (!saving) confirming = line })
                                    } else SmallAction(stringResource(R.string.reimburse_unlink), { reverse(line, false) })
                                })
                        }
                    }
                }
                if (remaining == 0L) Notice(stringResource(R.string.reimburse_in_full), tone = "positive", icon = Icons.Outlined.CheckCircle)
                else {
                    SheetSection(stringResource(R.string.reimburse_how_much))
                    Segmented(listOf("full" to stringResource(R.string.reimburse_full), "partial" to stringResource(R.string.reimburse_partial)), howMuch, {
                        howMuch = it; keypad = it == "partial"; pad.fresh = true
                    })
                    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(if (keypad) ur.accentSoft else ur.surface2)
                        .then(if (howMuch == "partial") Modifier.clickable(onClickLabel = stringResource(R.string.amount_edit)) { keypad = true; pad.fresh = true } else Modifier)
                        .padding(vertical = 14.dp).testTag("reimburse-amount"), horizontalAlignment = Alignment.CenterHorizontally) {
                        if (howMuch == "full") Money.signed(remaining, currency).let { Text(it, Modifier.spokenAmounts(it), color = ur.positive, fontSize = 40.sp, fontWeight = FontWeight.ExtraBold, style = Tabular, maxLines = 1) }
                        else {
                            PadAmount(pad, currency, color = ur.positive, sign = "+")
                            Text(if (keypad) stringResource(R.string.amount_type) else stringResource(R.string.amount_tap_to_change), color = ur.muted, style = MaterialTheme.typography.bodySmall)
                        }
                    }
                    if (howMuch == "partial") when {
                        pad.cents == null -> Unit
                        typed > remaining -> stringResource(R.string.reimburse_too_much, money(remaining, currency)).let {
                            Text(it, Modifier.padding(horizontal = 4.dp).spokenAmounts(it), color = ur.negative, style = MaterialTheme.typography.bodySmall)
                        }
                        typed in 1 until remaining -> stringResource(R.string.reimburse_left_after, money(remaining - typed, currency)).let {
                            Text(it, Modifier.padding(horizontal = 4.dp).spokenAmounts(it), color = ur.muted, style = MaterialTheme.typography.bodySmall)
                        }
                    }
                    if (candidates.isNotEmpty()) {
                        SheetSection(stringResource(R.string.reimburse_money_in))
                        Segmented(listOf("new" to stringResource(R.string.reimburse_new_deposit), "existing" to stringResource(R.string.reimburse_already_recorded)),
                            using, { source = it; keypad = false })
                    }
                    if (using == "new") {
                        // Money in recorded already that's exactly what's left: offered, rather than a second deposit for it.
                        candidates.firstOrNull()?.takeIf { it.optBoolean("exact") }?.let { match ->
                            val figure = money(match.optLong("free"), currency)
                            val day = Money.date(match.text("date"))
                            Notice(if (match.text("payee").isBlank()) stringResource(R.string.reimburse_match_hint_no_payee, figure, day)
                                else stringResource(R.string.reimburse_match_hint, figure, match.text("payee"), day), tone = "info",
                                action = stringResource(R.string.reimburse_use_it), onAction = { source = "existing"; candidate = match.text("transactionId"); keypad = false })
                        }
                        // The account it goes into is a row like the others, as on the transaction form and Pay card.
                        ListCard {
                            FormRow(depositAccount?.let(::accountIcon) ?: Icons.Outlined.AccountBalance, stringResource(R.string.bank_into_account),
                                depositAccount?.text("name"), stringResource(R.string.account_choose), Modifier.testTag("reimburse-account"),
                                divider = true, attention = depositAccount == null) { keypad = false; picking = true }
                            FormRow(Icons.Outlined.CalendarToday, stringResource(R.string.common_date),
                                if (date == today) stringResource(R.string.date_today_suffix, Money.date(date)) else Money.date(date), "", divider = true) { keypad = false; dating = true }
                            // Who paid it back is a payee, picked or added as on the transaction form.
                            FormRow(Icons.Outlined.Storefront, stringResource(R.string.reimburse_from), from.ifBlank { null }, stringResource(R.string.reimburse_from_hint),
                                Modifier.testTag("reimburse-from"), divider = true) { keypad = false; pickingPayee = true }
                            TextRow(Icons.AutoMirrored.Outlined.Notes, stringResource(R.string.memo_label), stringResource(R.string.reimburse_optional), memo, { memo = it },
                                tag = "reimburse-memo") { keypad = false }
                        }
                    } else {
                        ListCard {
                            candidates.forEachIndexed { index, deposit ->
                                CandidateRow(deposit, deposit.text("transactionId") == candidate, accountNames, currency, divider = index < candidates.lastIndex) {
                                    candidate = deposit.text("transactionId"); keypad = false
                                }
                            }
                        }
                        if (chosen != null && chosen.optLong("free") < typed && typed <= remaining)
                            Notice(stringResource(R.string.reimburse_deposit_covers, money(chosen.optLong("free"), currency)), tone = "info")
                    }
                    Text(helpLine(expense, budget), Modifier.padding(horizontal = 4.dp), color = ur.muted, style = MaterialTheme.typography.bodySmall)
                    reduced?.let { preview -> ReducedDetail(preview, budget, currency) }
                }
                FormError(error)
            }
        }
        AnimatedVisibility(keypad && howMuch == "partial" && remaining > 0, enter = slideInVertically { it } + fadeIn(), exit = slideOutVertically { it } + fadeOut()) {
            AmountKeypad(pad, { keypad = false })
        }
    }
    confirming?.let { line ->
        AlertDialog(onDismissRequest = { confirming = null }, containerColor = ur.surface,
            title = { Text(stringResource(R.string.transaction_delete_title)) },
            text = { Money.joined(listOf(line.text("payee"), accountNames[line.text("accountId")].orEmpty(),
                Money.date(line.text("date")), Money.signed(line.optLong("amount"), currency)).filter { it.isNotBlank() }).let { Text(it, Modifier.spokenAmounts(it)) } },
            confirmButton = { TextButton({ reverse(line, true) }, Modifier.testTag("reimburse-delete")) {
                Text(stringResource(R.string.transaction_delete), color = ur.negative)
            } },
            dismissButton = {
                Row {
                    if (line.text("reversal") == "choose") TextButton({ reverse(line, false) }) { Text(stringResource(R.string.reimburse_unlink)) }
                    TextButton({ confirming = null }) { Text(stringResource(R.string.common_cancel)) }
                }
            })
    }
    if (dating) DatePickerSheet(date, { date = it; dating = false }, latest = today) { dating = false }
    if (pickingPayee) PayeePickerSheet(budget, payees, account, from, "", onPayee = { from = it; pickingPayee = false }, onTransfer = {}, offersTransfers = false) { pickingPayee = false }
    if (picking) AccountPickerSheet(budget, summary, depositAccount?.text("id").orEmpty(), { account = it; picking = false }, offered = openBudgetAccount) { picking = false }
}

/**
 * Why the detail is reduced: a deposit takes at most [Reimbursements.MAX_LINES] lines, as iPhone and
 * the desktop say. Not the preview's `lineCount`, which is the lines the deposit has after this.
 */
internal fun reducedDetailNotice(): String =
    Words[R.string.reimburse_reduced_detail, "%,d".format(java.util.Locale.ROOT, Reimbursements.MAX_LINES)]

/** The shares the engine would write with less detail, one line per category, for the person to confirm. */
@Composable
private fun ReducedDetail(preview: JSONObject, budget: JSONObject, currency: String) {
    val names = remember(budget) { budget.rows("categories").associate { it.text("id") to it.text("name") } }
    val shares = preview.rows("allocations")
    Column(Modifier.testTag("reimburse-reduced"), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Notice(reducedDetailNotice(), tone = "attention")
        ListCard {
            shares.forEachIndexed { index, share ->
                ListRow(names[share.text("categoryId")] ?: stringResource(R.string.category_unassigned), value = money(share.optLong("amount"), currency),
                    chevron = false, divider = index < shares.lastIndex)
            }
        }
    }
}

/** A heading over a part of the sheet. */
@Composable
private fun SheetSection(text: String) {
    Text(text, Modifier.padding(start = 4.dp, top = 6.dp), style = MaterialTheme.typography.titleSmall, color = ur.text)
}

/** The expense being paid back: its payee, date and account, category and amount, as the register shows it. */
@Composable
private fun ExpenseCard(expense: JSONObject, budget: JSONObject, accountNames: Map<String, String>, currency: String) {
    val lines = expense.rows("splits")
    val unassigned = stringResource(R.string.category_unassigned)
    val uncategorized = stringResource(R.string.category_uncategorized)
    val split = stringResource(R.string.category_split)
    val category = remember(budget, expense, unassigned) {
        // A split whose lines all share one category (two of its subcategories, say) is named by it, as
        // on the iPhone and the desktop; "Split" is for lines in different categories.
        val line = lines.singleOrNull() ?: lines.firstOrNull()?.takeIf { first ->
            first.text("categoryId").isNotBlank() && lines.all { it.text("categoryId") == first.text("categoryId") }
        }
        when {
            lines.size > 1 && line == null -> split
            line == null -> null
            line.text("categoryId").isNotBlank() -> budget.row("categories", line.text("categoryId"))?.text("name") ?: Words[R.string.category_fallback]
            Uncategorized(budget).unassigned(expense, line) -> unassigned
            else -> uncategorized
        }
    }
    // The payee and its date and account keep every word beside the amount, or the amount goes under
    // them (at 2.0 text the detail read "12/14/2026 · Rewar…" beside -$96.00).
    val measurer = rememberTextMeasurer()
    val payeeStyle = MaterialTheme.typography.bodyLarge.copy(fontWeight = FontWeight.SemiBold)
    val detailStyle = MaterialTheme.typography.bodySmall
    val payee = Money.own(expense.text("payee").ifBlank { stringResource(R.string.payee_none) })
    val detail = Money.joined(listOf(Money.date(expense.text("date")), accountNames[expense.text("accountId")].orEmpty()).filter { it.isNotBlank() })
    val amount = Money.signed(expense.optLong("amount"), currency)
    ListCard(Modifier.testTag("reimburse-expense")) {
        BesideOrUnder(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp), fits = { room ->
            measurer.keepsWords(payee, payeeStyle, room, ExpensePayeeLines) && measurer.keepsWords(detail, detailStyle, room, ExpenseDetailLines)
        }, start = {
            Column(verticalArrangement = Arrangement.spacedBy(5.dp)) {
                Text(payee, style = payeeStyle, color = ur.text, maxLines = ExpensePayeeLines, overflow = TextOverflow.Ellipsis)
                // Under the amount's line it has the card's width, and wraps between words if it must.
                Text(detail, style = detailStyle, color = ur.muted, maxLines = 2, overflow = TextOverflow.Ellipsis)
                category?.let { TagChip(it) }
            }
        }) {
            Text(amount, Modifier.spokenAmounts(amount), style = MaterialTheme.typography.bodyLarge.merge(Tabular),
                fontWeight = FontWeight.SemiBold, color = ur.text, maxLines = 1)
        }
    }
}

/** The lines the expense's payee may take beside its amount, and its date and account: past them, the amount goes under. */
internal const val ExpensePayeeLines = 2
internal const val ExpenseDetailLines = 1

/** Where the money back goes: the expense's one category, or the categories it was spent from. */
@Composable
private fun helpLine(expense: JSONObject?, budget: JSONObject): String {
    val unassigned = stringResource(R.string.category_unassigned)
    val categories = remember(expense) {
        expense?.rows("splits").orEmpty().filter { it.optLong("amount") < 0 && it.opt("transferAccountId") !is String }.map { it.text("categoryId") }.distinct()
    }
    return if (categories.size == 1) stringResource(R.string.reimburse_help_one,
        categories[0].takeIf { it.isNotBlank() }?.let { id -> budget.row("categories", id)?.text("name") ?: stringResource(R.string.category_fallback) } ?: unassigned)
    else stringResource(R.string.reimburse_help_many)
}

/** Money in recorded already that could be it: one choice of a list, with Match when it's exactly what's left. */
@Composable
private fun CandidateRow(deposit: JSONObject, selected: Boolean, accountNames: Map<String, String>, currency: String, divider: Boolean, choose: () -> Unit) {
    val free = deposit.optLong("free")
    val whole = deposit.optLong("amount")
    Column {
        Row(Modifier.fillMaxWidth().selectable(selected, role = Role.RadioButton, onClick = choose).padding(start = 8.dp, end = 16.dp, top = 8.dp, bottom = 8.dp)
            .testTag("reimburse-candidate:${deposit.text("transactionId")}"), verticalAlignment = Alignment.CenterVertically) {
            RadioButton(selected, null, colors = RadioButtonDefaults.colors(selectedColor = ur.accent))
            Column(Modifier.weight(1f).padding(start = 4.dp)) {
                Text(Money.own(deposit.text("payee").ifBlank { stringResource(R.string.payee_none) }), style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium,
                    color = ur.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                val detail = Money.joined(listOfNotNull(Money.date(deposit.text("date")), accountNames[deposit.text("accountId")]?.takeIf { it.isNotBlank() },
                    if (free != whole) stringResource(R.string.reimburse_free_left, money(free, currency)) else null))
                Text(detail, Modifier.spokenAmounts(detail), style = MaterialTheme.typography.bodySmall, color = ur.muted, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
            if (deposit.optBoolean("exact")) TagChip(stringResource(R.string.reimburse_match), Modifier.padding(start = 8.dp), fill = ur.positiveSoft, color = ur.positive)
            val amount = Money.signed(whole, currency)
            Text(amount, Modifier.padding(start = 8.dp).spokenAmounts(amount), style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = FontWeight.SemiBold,
                color = ur.positive, maxLines = 1)
        }
        if (divider) Hairline(start = 52.dp)
    }
}

/** A field of a card typed into in place, as the transaction form's memo is: its icon, its name over what's typed or a hint. */
@Composable
private fun TextRow(icon: ImageVector, label: String, placeholder: String, value: String, onChange: (String) -> Unit, divider: Boolean = false, tag: String,
                    focused: () -> Unit) {
    Column {
        Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(icon, null, Modifier.size(22.dp), tint = ur.muted)
            Column(Modifier.weight(1f).padding(start = 14.dp)) {
                Text(label, style = MaterialTheme.typography.bodySmall, color = ur.muted)
                Box {
                    if (value.isEmpty()) Text(placeholder, style = MaterialTheme.typography.bodyLarge, color = ur.muted, maxLines = 1)
                    BasicTextField(value, onChange, Modifier.fillMaxWidth().testTag(tag).onFocusChanged { if (it.isFocused) focused() }, singleLine = true,
                        textStyle = MaterialTheme.typography.bodyLarge.copy(color = ur.text), cursorBrush = SolidColor(ur.accent))
                }
            }
        }
        if (divider) Hairline(start = 52.dp)
    }
}
