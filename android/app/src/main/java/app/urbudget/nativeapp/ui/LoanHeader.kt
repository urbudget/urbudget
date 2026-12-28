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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Words
import app.urbudget.nativeapp.rateText
import androidx.compose.ui.res.stringResource
import kotlinx.coroutines.delay
import org.json.JSONObject
import java.time.LocalDate
import java.util.UUID

/*
 * Loans live on their accounts, as on the desktop. A debt account's details (rate, payment, fees or
 * escrow, payment category and dated rate changes) are in its account form (LoanDetails.kt); its
 * register shows where it stands (LoanHeader below) and opens the payoff planner (LoanPlanner.kt),
 * which only reads; its payment category's sheet shows the loans it pays (CategoryLoans). Every
 * figure is the engine's quote for today (loan_reads.rs's loanSummary, brief 06: LoanPayoff.kt).
 */

/** What a loan's header, its payment category and its account menu can open (Planning.tsx's LoanActions). App provides them. */
@Stable
internal class LoanActions(
    /** Records a payment to the loan; without details, asks for them first. */
    val record: (JSONObject) -> Unit,
    /** Opens the account's register with its payoff planner; without details or anything owed, the details. */
    val plan: (JSONObject) -> Unit,
    /** Edits the account at its loan details. */
    val details: (JSONObject) -> Unit,
    /** Brief 06: opens the loan's payoff plan (Edit plan, Set up payoff plan), from wherever it's asked for. */
    val setup: ((JSONObject) -> Unit)? = null,
    /** Brief 06: compares the debts. */
    val compare: (() -> Unit)? = null,
    /** Brief 06: reviews a planned loan payment's lines (transaction id, loan account id). */
    val reshape: ((String, String) -> Unit)? = null,
    /** The account with this ID in the open budget, for actions asked for by ID (a Balance sheet row's). */
    val find: (String) -> JSONObject? = { null },
)
internal val LocalLoanActions = staticCompositionLocalOf<LoanActions?> { null }

/**
 * Where a loan stands, over its register (LoanHeader.tsx): what's owed, the rate and payment, when
 * it's paid off and the interest still to pay, with Record payment, the payoff planner and its
 * details. A debt account without loan details asks for them instead.
 */
@Composable
internal fun LoanHeader(account: JSONObject, budget: JSONObject, balance: Long, vm: BudgetViewModel, modifier: Modifier = Modifier) {
    val actions = LocalLoanActions.current ?: return
    val currency = budget.text("currency")
    val accountId = account.text("id")
    val terms = remember(budget, accountId) { budget.rows("loans").firstOrNull { it.text("accountId") == accountId } }
    // The account's type as the engine reads it (accountView): its own, else the bank's, else a guess.
    val view = rememberAccountView(vm, budget)
    val type = view?.get(accountId)?.type ?: account.text("accountType")
    val loanType = account.text("kind") == "tracking" && view?.loanType(type) == true
    val archived = account.optBoolean("archived")
    val today = rememberLoanDay()
    val page = rememberLoanQuote(vm, budget, accountId, on = terms != null)
    val quote = page.value
    if (terms == null) {
        if (loanType && !archived) LoanPrompt(modifier) { actions.details(account) }
        return
    }
    // What the quote says is owed; the register's balance until it's in.
    val owed = LoanQuote.owed(quote, balance)
    val paidOff = quote?.text("unavailable") == "paidOff"
    val plan = LoanQuote.plan(budget, accountId)
    val linked = plan?.text("linkedScheduleId")?.ifEmpty { null }?.let { budget.row("schedules", it) }
    var confirming by remember { mutableStateOf(false) }
    var asking by remember { mutableStateOf(false) }
    val toast = LocalToast.current
    fun confirm() {
        if (confirming) return
        confirming = true
        vm.runCommand("loanConfirmPayoff", JSONObject().put("loanAccountId", accountId).put("asOfDate", today), onFailure = { confirming = false }) {
            confirming = false
            toast(Words[R.string.payoff_confirmed, account.text("name")], true)
        }
    }
    val problem = quote?.text("unavailable")?.takeIf { it.isNotEmpty() && !paidOff }?.let(LoanQuote::unavailable) ?: page.error
    val charges = when {
        terms.optLong("monthlyFees") <= 0 -> R.string.loan_interest_added
        type == "mortgage" -> R.string.loan_interest_escrow_added
        else -> R.string.loan_interest_fees_added
    }
    // The rate in effect today is the quote's (loans.rs `rate_at`).
    val rate = quote?.takeIf { it.has("rate") }?.let { Money.ltr("${rateText(it.optLong("rate"))}%") } ?: "—"
    LoanFacts(money(maxOf(0L, owed), currency), rate, money(LoanQuote.payment(quote, terms, plan), currency),
        LoanQuote.payoff(quote), LoanQuote.interest(quote, currency), modifier) {
        // A6-F8: "Owed" is more than the register while an estimate isn't saved; say by what.
        LoanQuote.owedIncludes(quote, currency)?.let { Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodySmall, color = ur.text2) }
        val open = quote?.optJSONObject("firstOpen")
        if (quote != null && quote.text("basis") == "plan" && open != null) {
            val standing = LoanQuote.installment(open, currency) + (LoanQuote.funding(quote, currency)?.let { " $it" } ?: "")
            Text(standing, Modifier.spokenAmounts(standing), style = MaterialTheme.typography.bodySmall, color = if (open.optBoolean("overdue")) ur.warning else ur.text2)
        }
        if (paidOff && owed < 0) stringResource(R.string.payoff_credit, money(-owed, currency)).let {
            Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodySmall, color = ur.text2)
        }
        if (owed > 0 && !archived) PrimaryButton(stringResource(R.string.loan_record_payment), { actions.record(account) }, Modifier.fillMaxWidth(), icon = Icons.Outlined.Payments)
        if (paidOff && linked != null && !linked.optBoolean("paused"))
            PrimaryButton(stringResource(R.string.payoff_confirm_paid_off), { asking = true }, Modifier.fillMaxWidth(), enabled = !confirming, icon = Icons.Outlined.CheckCircle)
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            if (owed > 0) SecondaryButton(stringResource(R.string.loan_planner), { actions.plan(account) }, Modifier.weight(1f), icon = RisingChart)
            SecondaryButton(stringResource(R.string.loan_details), { actions.details(account) }, Modifier.weight(1f), icon = Icons.Outlined.Edit)
        }
        // What needs a look comes after the actions, so a long list never pushes them off the screen.
        if (quote != null) LoanIssues(quote, budget, vm)
        (problem ?: stringResource(charges)).let { Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodySmall, color = if (problem != null) ur.warning else ur.muted) }
        if (!loanType && view != null) Text(stringResource(R.string.loan_not_loan_type, accountTypes().firstOrNull { it.first == type }?.second?.lowercase() ?: type),
            style = MaterialTheme.typography.bodySmall, color = ur.muted)
    }
    if (asking) AlertDialog(onDismissRequest = { asking = false },
        title = { Text(stringResource(R.string.payoff_confirm_title, account.text("name"))) },
        text = { Text(stringResource(R.string.payoff_confirm_detail)) },
        confirmButton = { TextButton({ asking = false; confirm() }) { Text(stringResource(R.string.payoff_confirm_paid_off), color = ur.accent) } },
        dismissButton = { TextButton({ asking = false }) { Text(stringResource(R.string.common_cancel)) } })
}

/** A debt with no loan details yet: what they'd show, and a way to add them. */
@Composable
private fun LoanPrompt(modifier: Modifier, add: () -> Unit) {
    ListCard(modifier) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Row {
                Icon(Icons.Outlined.AccountBalance, null, Modifier.padding(top = 2.dp).size(20.dp), tint = ur.accent)
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(stringResource(R.string.loan_prompt_title), style = MaterialTheme.typography.titleSmall, color = ur.text)
                    Text(stringResource(R.string.loan_prompt_detail), style = MaterialTheme.typography.bodySmall, color = ur.muted)
                }
            }
            SecondaryButton(stringResource(R.string.loan_add_details), add, Modifier.fillMaxWidth(), icon = Icons.Outlined.Add)
        }
    }
}

/**
 * A loan's payment category, in its sheet (LoanHeader.tsx's CategoryLoans): each loan it pays,
 * with what's owed, the payoff date and the payment, recording a payment, the planner, and the
 * payment as the category's target. `close` closes the sheet before an action opens elsewhere.
 */
@Composable
internal fun CategoryLoans(category: JSONObject, budget: JSONObject, summary: JSONObject?, month: String, vm: BudgetViewModel, close: () -> Unit) {
    val id = category.text("id")
    val loans = remember(budget, id) {
        budget.rows("loans").mapNotNull { terms -> if (terms.text("categoryId") != id) null else budget.row("accounts", terms.text("accountId"))?.let { terms to it } }
    }
    loans.forEach { (terms, account) -> key(account.text("id")) { CategoryLoan(category, terms, account, budget, summary, month, vm, close) } }
}

@Composable
private fun CategoryLoan(category: JSONObject, terms: JSONObject, account: JSONObject, budget: JSONObject, summary: JSONObject?, month: String, vm: BudgetViewModel, close: () -> Unit) {
    val actions = LocalLoanActions.current
    val toast = LocalToast.current
    val currency = budget.text("currency")
    val accountId = account.text("id")
    val balance = remember(summary, accountId) { summary?.rows("accounts")?.firstOrNull { it.text("id") == accountId }?.optLong("balance") } ?: account.optLong("openingBalance")
    val page = rememberLoanQuote(vm, budget, accountId)
    val quote = page.value
    val owed = LoanQuote.owed(quote, balance)
    val plan = LoanQuote.plan(budget, accountId)
    val payment = terms.optLong("monthlyPayment")
    // A monthly debt payment target of the loan's payment (the engine's `setTarget` with `loanPayment`):
    // a new one starts in the month shown, and one that replaces a target keeps that target's changes
    // from later months.
    fun useAsTarget() = withCurrentBudget(budget, vm) {
        val said = Words[R.string.loan_target_set, category.text("name"), money(payment, currency), account.text("name")]
        // Said once it's saved, so its Undo is this change's.
        vm.runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "setTarget").put("categoryId", category.text("id"))
            .put("loanPayment", JSONObject().put("accountId", accountId).put("month", month)))) { toast(said, true) }
    }
    Text(stringResource(R.string.loan_pays, account.text("name")), Modifier.padding(start = Gutter + 4.dp, end = Gutter, top = 16.dp, bottom = 6.dp),
        style = MaterialTheme.typography.titleSmall, color = ur.text)
    ListCard(Modifier.padding(horizontal = Gutter)) {
        ListRow(stringResource(R.string.loan_still_owed), subtitle = LoanQuote.owedIncludes(quote, currency), value = money(maxOf(0L, owed), currency), divider = true)
        ListRow(stringResource(R.string.loan_paid_off), value = LoanQuote.payoff(quote), divider = true)
        // A linked goal's target is the plan, and so is a saved plan's: edit the plan, never replace it with a payment target.
        val linked = category.optJSONObject("goal")?.text("goal_type") == "LOAN" || plan != null
        // Whether the payment can be the target is the engine's (loanSummary's `offersPaymentTarget`): a
        // payment above zero, no plan, and not already this payment's debt target.
        val offer = quote?.optBoolean("offersPaymentTarget") == true
        val open = actions?.setup ?: actions?.plan
        val planRow = open != null && owed > 0
        ListRow(stringResource(R.string.loan_monthly_payment), value = money(LoanQuote.payment(quote, terms, plan), currency), divider = planRow || offer)
        val due = quote?.optJSONObject("firstOpen")
        if (quote != null && quote.text("basis") == "plan" && due != null) {
            val standing = LoanQuote.installment(due, currency) + (LoanQuote.funding(quote, currency)?.let { " $it" } ?: "")
            Text(standing, Modifier.padding(horizontal = 16.dp, vertical = 8.dp).spokenAmounts(standing), style = MaterialTheme.typography.bodySmall,
                color = if (due.optBoolean("overdue")) ur.warning else ur.muted)
        }
        // The plan's own symbol, apart from the target rows' (Use as target).
        if (planRow) ListRow(stringResource(if (linked) R.string.target_edit_plan else R.string.payoff_set_up_plan), titleColor = ur.accent, icon = Icons.Outlined.EventRepeat,
            onClick = { close(); open!!(account) }, chevron = false, divider = offer)
        if (offer) ListRow(stringResource(R.string.loan_use_as_target), titleColor = ur.accent, icon = Icons.Outlined.TrackChanges, onClick = ::useAsTarget, chevron = false)
    }
    if (actions != null && owed > 0) Row(Modifier.fillMaxWidth().padding(horizontal = Gutter).padding(top = 12.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        if (!account.optBoolean("archived")) PrimaryButton(stringResource(R.string.loan_record_payment), { close(); actions.record(account) }, Modifier.weight(1f))
        SecondaryButton(stringResource(R.string.loan_open_planner), { close(); actions.plan(account) }, Modifier.weight(1f))
    }
}

/** Where a loan stands: what's owed, the rate and payment, when it's paid off and the interest still to pay (LoanHeader.tsx). */
@Composable
internal fun LoanFacts(owed: String, rate: String, payment: String, payoff: String, interest: String, modifier: Modifier = Modifier,
                       action: (@Composable () -> Unit)? = null) {
    ListCard(modifier) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Row { Figure(stringResource(R.string.loan_owed), owed, Modifier.weight(1f)); Figure(stringResource(R.string.loan_rate), rate, Modifier.weight(1f)); Figure(stringResource(R.string.loan_payment), payment, Modifier.weight(1f)) }
            Row { Figure(stringResource(R.string.loan_paid_off), payoff, Modifier.weight(1f)); Figure(stringResource(R.string.loan_interest_to_pay), interest, Modifier.weight(2f)) }
            action?.invoke()
        }
    }
}

/** A labelled value that opens a picker of its own, such as the category sheet. */
@Composable
internal fun PickerField(label: String, value: String?, placeholder: String, onClick: () -> Unit, onClear: (() -> Unit)? = null) {
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(fieldFill()).clickable(onClickLabel = stringResource(R.string.choose_field, label), onClick = onClick)
        .padding(start = 16.dp, end = 6.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(label, style = MaterialTheme.typography.bodySmall, color = ur.muted)
            Text(value ?: placeholder, style = MaterialTheme.typography.bodyLarge, color = if (value != null) ur.text else ur.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (onClear != null && value != null) IconButton(onClear) { Icon(Icons.Outlined.Close, stringResource(R.string.clear_field, label), tint = ur.muted) }
        else Icon(Icons.Outlined.UnfoldMore, null, Modifier.padding(end = 4.dp), tint = ur.muted)
    }
}

/**
 * Recording a loan payment (LoanPayment.tsx): a transfer from a budget account to the loan,
 * spending its payment category, through loan_writes.rs's loanRecordPayment with brief 01's review.
 * A planned loan (brief 06) shows the engine's preview of which installment it pays, what it counts
 * toward, and any interest and fees paid with it as their own line; the category is this payment's
 * only. Without a plan, the month's interest and fees go onto the loan with its first payment that
 * month, and a category chosen here becomes the loan's when it had none, as before.
 */
@Composable
internal fun LoanPaymentSheet(loan: JSONObject, terms: JSONObject, budget: JSONObject, summary: JSONObject?, vm: BudgetViewModel, close: () -> Unit) {
    val openedBudget = remember { budget }
    val toast = LocalToast.current
    val currency = budget.text("currency")
    val loanId = loan.text("id")
    // Stable across a retry, so a save that failed late records one payment, not two.
    val paymentId = remember { UUID.randomUUID().toString() }
    val balances = remember(summary) { summary?.rows("accounts")?.associate { it.text("id") to it.optLong("balance") }.orEmpty() }
    val view = rememberAccountView(vm, budget)
    // Where it can be paid from: the engine's paymentSource (open, cash and in the budget).
    val sources = remember(budget, view) { budget.rows("accounts").filter { view?.get(it.text("id"))?.paymentSource == true } }
    val sourceChoices = remember(sources, balances, AmountPrivacy.hidden) { sources.map { it.text("id") to "${it.text("name")} (${money(balances[it.text("id")] ?: 0L, currency)})" } }
    val categoryNames = remember(budget) { budget.rows("categories").associate { it.text("id") to it.text("name") } }
    var from by remember { mutableStateOf("") }
    // The payment as the loan's card says it: a payoff plan's when there is one (LoanQuote.payment).
    val plan = remember(budget, loanId) { LoanQuote.plan(budget, loanId) }
    val pad = rememberPad(LoanQuote.payment(null, terms, plan))
    var keypad by remember { mutableStateOf(false) }
    var date by remember { mutableStateOf(LocalDate.now().toString()) }
    var category by remember { mutableStateOf(terms.text("categoryId").takeIf { it in categoryNames }.orEmpty()) }
    var picking by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val planned = plan != null
    var match by remember { mutableStateOf("") }
    var costText by remember { mutableStateOf("") }
    var component by remember { mutableStateOf("interest") }
    val cost = if (costText.isBlank()) 0L else runCatching { amountValue(costText) }.getOrNull()
    val today = rememberLoanDay()
    // A payment dated ahead goes to the next installment with no choices: a matched or itemized
    // payment is entered when it's paid (loan_writes.rs).
    val ahead = date > today
    // Every loan's, so "Owed on the loan" is the figure the header shows (A6-F8).
    val quote = rememberLoanQuote(vm, budget, loanId).value
    // The account it starts on is the quote's (`defaultSource`), ranked as a card payment's: the one
    // that paid this loan last, else checking, then anything but savings, then the most in it.
    val startsOn = quote?.text("defaultSource")?.ifEmpty { null }
    LaunchedEffect(startsOn) { if (from.isBlank() && startsOn != null) from = startsOn }
    // The engine's preview of this payment, for a planned loan without costs split out.
    val shown = pad.cents ?: 0L
    // L03: once the month's installment is paid, a payment is extra principal unless the person
    // picks the next installment here (loanRecordPayment's `match`).
    val nextDue = quote?.optJSONObject("firstOpen")?.text("dueDate")?.ifEmpty { null }?.takeIf { planned && !ahead }
    val counts = LoanQuote.entryMatch(match, nextDue, date)
    val ask = if (!planned || shown <= 0 || from.isBlank() || (!ahead && cost != 0L)) null
        else LoanQuote.paymentPreview(LoanQuote.paymentParams(paymentId, loanId, from, shown, date, today, category,
            match = if (ahead) "" else counts)).toString()
    val applied = rememberPage(vm, "loanPaymentPreview", loanId to ask, budget, ask) {
        if (ask == null) null else { delay(150); vm.await("loanPaymentPreview", JSONObject(ask)).getOrThrow() }
    }.let { if (it.current) it.value else null }
    val owed = maxOf(0L, LoanQuote.owed(quote, balances[loanId] ?: loan.optLong("openingBalance")))
    val mortgage = view?.get(loanId)?.type == "mortgage"
    val note = when {
        terms.optLong("monthlyFees") <= 0 -> R.string.loan_payment_note_interest
        mortgage -> R.string.loan_payment_note_escrow
        else -> R.string.loan_payment_note_fees
    }
    val save = {
        runCatching {
            requireCurrentBudget(openedBudget, vm)
            val amount = pad.cents ?: error(Words[R.string.transaction_finish_sum])
            require(from.isNotBlank()) { Words[R.string.loan_payment_account_required] }
            require(amount > 0) { Words[R.string.loan_payment_amount_required] }
            require(category.isNotBlank()) { Words[R.string.loan_category_required] }
            LocalDate.parse(date)
            val chooses = planned && !ahead
            val costs = (if (chooses) cost else 0L) ?: error(Words[R.string.loan_amounts_format])
            require(costs in 0 until amount) { Words[R.string.payoff_costs_less] }
            // Without a plan, a category chosen here becomes the loan's payment category when it
            // had none (`relink`, which the engine applies only then); a plan's is never relinked by one payment.
            val name = loan.text("name")
            vm.runCommand("loanRecordPayment", LoanQuote.paymentParams(paymentId, loanId, from, amount, date, today, category,
                if (chooses) counts else "", costs, component).put("relink", true)) {
                close()
                toast(if (date > today) Words[R.string.loan_paid_toast_date, money(amount, currency), name, Money.date(date)]
                    else Words[R.string.loan_paid_toast, money(amount, currency), name], true)
            }
        }.onFailure { error = it.message }
        Unit
    }
    // The account it starts on is put in by itself, a moment after it opens.
    val leave = rememberLeave(changed(from.takeIf { it != startsOn }.orEmpty(), pad.text, date, category, match, costText, component), close)
    UrSheet(leave) {
        SheetHeader(stringResource(R.string.loan_pay_title, loan.text("name")), leave, stringResource(R.string.loan_pay_amount, money(pad.cents ?: 0L, currency)), save, enabled = sources.isNotEmpty() && (pad.cents ?: 0L) > 0)
        Column(Modifier.fillMaxWidth().weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(horizontal = 18.dp).padding(bottom = 20.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Row { Figure(stringResource(R.string.loan_owed_on_loan), money(owed, currency), Modifier.weight(1f)); Figure(stringResource(R.string.loan_monthly_payment), money(LoanQuote.payment(quote, terms, plan), currency), Modifier.weight(1f)) }
            LoanQuote.owedIncludes(quote, currency)?.let { Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodySmall, color = ur.muted) }
            Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(if (keypad) ur.accentSoft else ur.surface2)
                .clickable(onClickLabel = stringResource(R.string.amount_edit)) { keypad = true; pad.fresh = true }.padding(vertical = 14.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                PadAmount(pad, currency)
                Text(if (keypad) stringResource(R.string.amount_type) else stringResource(R.string.amount_tap_to_change), color = ur.muted, style = MaterialTheme.typography.bodySmall)
            }
            if (sources.isEmpty()) { if (view != null) Notice(stringResource(R.string.loan_needs_cash_account), tone = "info") }
            else Choice(stringResource(R.string.reimburse_from), from, sourceChoices) { from = it }
            DateField(date, { date = it })
            PickerField(stringResource(R.string.category_label), categoryNames[category], stringResource(R.string.loan_payment_category_hint), { keypad = false; picking = true })
            if (planned) {
                // A late installment in the warning colour, as the loan's card says it.
                quote?.optJSONObject("firstOpen")?.let { open -> LoanQuote.installment(open, currency).let { standing ->
                    Text(standing, Modifier.spokenAmounts(standing), style = MaterialTheme.typography.bodySmall, color = if (open.optBoolean("overdue")) ur.warning else ur.text2) } }
                if (ahead) Text(stringResource(R.string.payoff_dated_ahead), style = MaterialTheme.typography.bodySmall, color = ur.muted)
                else {
                    val first = if (nextDue != null && LoanQuote.early(nextDue, date)) nextDue to stringResource(R.string.payoff_next_installment_on, Money.date(nextDue))
                        else "" to stringResource(R.string.payoff_next_installment)
                    Choice(stringResource(R.string.payoff_counts_toward), counts, listOf(first, "principal" to stringResource(R.string.payoff_extra_principal))) { match = it }
                    Field(costText, { costText = it }, stringResource(R.string.payoff_of_which_costs, currency), numeric = true, ltr = true)
                    if (cost == null) FormError(stringResource(R.string.loan_amounts_format))
                }
                if (!ahead && (cost ?: 0L) > 0) Choice(stringResource(R.string.payoff_charge_type), component, listOf("interest" to stringResource(R.string.loan_interest),
                    "fees" to stringResource(R.string.loan_fee_fees), "escrow" to stringResource(R.string.loan_fee_escrow))) { component = it }
                applied?.optJSONObject("payment")?.let { payment ->
                    val lines = payment.optJSONObject("applied")
                    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        lines?.optJSONObject("installments")?.let { due -> due.keys().asSequence().sorted().forEach { day ->
                            val pair = due.optJSONArray(day)
                            val required = pair?.optLong(0) ?: 0L
                            val extra = pair?.optLong(1) ?: 0L
                            val line = if (extra > 0) stringResource(R.string.payoff_applied_extra, money(required, currency), Money.date(day), money(extra, currency))
                                else stringResource(R.string.payoff_applied, money(required, currency), Money.date(day))
                            Text(line, Modifier.spokenAmounts(line), style = MaterialTheme.typography.bodySmall, color = ur.text)
                        } }
                        if ((lines?.optLong("principal") ?: 0L) > 0) stringResource(R.string.payoff_applied_principal, money(lines!!.optLong("principal"), currency)).let {
                            Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodySmall, color = ur.text)
                        }
                        // A6-F8: what it brings with it, so "Owed after" follows from "Owed on the loan".
                        LoanQuote.chargesAdded(payment, currency)?.let { Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodySmall, color = ur.text) }
                        stringResource(R.string.payoff_owed_after, money(maxOf(0L, applied.optLong("owed")), currency)).let {
                            Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodySmall, color = ur.text)
                        }
                        payment.rows("reviews").forEach { Text(LoanQuote.review(it), style = MaterialTheme.typography.bodySmall, color = ur.warning) }
                    }
                }
                if (!ahead && (cost ?: 0L) > 0) stringResource(R.string.payoff_costs_line, money(cost!!, currency)).let {
                    Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodySmall, color = ur.muted)
                }
            }
            Text(if (planned) stringResource(R.string.payoff_category_this_payment)
                else stringResource(note, sources.firstOrNull { it.text("id") == from }?.text("name") ?: stringResource(R.string.loan_account_you_choose), loan.text("name")),
                style = MaterialTheme.typography.bodySmall, color = ur.muted)
            FormError(error)
        }
        AnimatedVisibility(keypad, enter = slideInVertically { it } + fadeIn(), exit = slideOutVertically { it } + fadeOut()) {
            AmountKeypad(pad, { keypad = false })
        }
    }
    if (picking) CategoryPickerSheet(budget, summary, date.take(7), category, stringResource(R.string.loan_payment_category), includePayment = false,
        onPick = { category = it; picking = false }) { picking = false }
}
