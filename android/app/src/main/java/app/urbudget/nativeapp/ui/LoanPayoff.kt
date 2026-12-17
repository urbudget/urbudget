package app.urbudget.nativeapp.ui

import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Words
import app.urbudget.nativeapp.rateText
import app.urbudget.nativeapp.span
import kotlinx.coroutines.delay
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import java.time.YearMonth
import java.util.UUID

/*
 * Brief 06 (Request 36; Request 41 for which accounts are loans): one quote for every loan screen.
 * The register's loan header, the payment category's loans, the planner, the plan form, the
 * payment sheet, the comparison and the payment-lines sheet all read the engine's loan reads
 * (loan_reads.rs, loan_views.rs) for the same day, and save through its typed writes
 * (loan_writes.rs) with brief 01's review (BudgetViewModel.runCommand). Nothing here works a
 * figure out itself (the desktop's loanQuote.ts, LoanPlanForm.tsx, LoanCompare.tsx, LoanReshape.tsx).
 */

/** The loan reads' sentences and the plans and payments the forms send, as loanQuote.ts. */
internal object LoanQuote {
    fun entry(budget: JSONObject?, accountId: String): JSONObject? = budget?.rows("loans")?.firstOrNull { it.text("accountId") == accountId }

    /** The saved payoff plan, when the loan has one. */
    fun plan(budget: JSONObject?, accountId: String): JSONObject? = entry(budget, accountId)?.optJSONObject("payoffPlan")

    /** A loan read's parameters for the day. */
    fun ask(accountId: String, today: String = LocalDate.now().toString(), more: JSONObject? = null): JSONObject {
        val params = JSONObject().put("accountId", accountId).put("asOfDate", today)
        more?.keys()?.forEach { params.put(it, more.get(it)) }
        return params
    }

    /** Why a loan has no estimate, as a sentence. */
    fun unavailable(code: String): String = Words[when (code) {
        "noLoan" -> R.string.payoff_unavailable_no_loan
        "noPlan" -> R.string.payoff_unavailable_no_plan
        "needsRepair" -> R.string.payoff_unavailable_needs_repair
        "newerVersion" -> R.string.payoff_unavailable_newer_version
        "invalidDate" -> R.string.payoff_unavailable_invalid_date
        "notAmortizing" -> R.string.payoff_unavailable_not_amortizing
        "infeasible" -> R.string.payoff_unavailable_infeasible
        "paidOff" -> R.string.payoff_unavailable_paid_off
        else -> R.string.payoff_unavailable_incomplete
    }]

    private fun JSONObject.estimate(): JSONObject? = optJSONObject("estimate")

    /** "Paid off" only for a confirmed payoff today; else the estimate's month, "—" when there's none. */
    fun payoff(quote: JSONObject?): String = when {
        quote == null -> "—"
        quote.text("unavailable") == "paidOff" -> Words[R.string.loan_status_paid_off]
        else -> quote.estimate()?.let { shortMonthLabel(it.text("payoffDate").take(7)) } ?: "—"
    }

    /** The interest still to pay, "—" without an estimate. */
    fun interest(quote: JSONObject?, currency: String): String = when {
        quote == null -> "—"
        quote.estimate() != null -> money(quote.estimate()!!.optLong("remainingInterest"), currency)
        quote.text("unavailable") == "paidOff" -> money(0, currency)
        else -> "—"
    }

    /** The regular payment: the quote's, else the plan's, else the terms'. */
    fun payment(quote: JSONObject?, terms: JSONObject?, plan: JSONObject?): Long =
        quote?.estimate()?.optLong("regularMonthly") ?: plan?.optLong("acceptedMonthly") ?: terms?.optLong("monthlyPayment") ?: 0L

    /** A charge that needs a look, in words. */
    fun repair(r: JSONObject, currency: String): String = when (r.text("kind")) {
        "missingCharge" -> Words[R.string.payoff_repair_missing_charge, Money.date(r.text("dueDate")), money(r.optLong("estimate"), currency)]
        "chargeOverlap" -> Words[R.string.payoff_repair_charge_overlap, Money.date(r.text("dueDate"))]
        "unneededCharge" -> Words[R.string.payoff_repair_unneeded_charge, Money.date(r.text("dueDate"))]
        else -> Words[R.string.payoff_repair_competing_coverage, Money.date(r.text("scheduledDate"))]
    }

    /** A payment that needs a decision, in words. */
    fun review(r: JSONObject): String = when (r.text("kind")) {
        "nextInstallment" -> Words[R.string.payoff_review_next_installment, Money.date(r.text("dueDate"))]
        "openOccurrence" -> Words[R.string.payoff_review_open_occurrence, Money.date(r.text("scheduledDate"))]
        "unknownCharge" -> Words[R.string.payoff_review_unknown_charge]
        else -> Words[R.string.payoff_review_late_extra]
    }

    /** The next installment's state: upcoming, part paid, paid, late or waived. */
    fun installment(i: JSONObject, currency: String): String {
        val due = Money.date(i.text("dueDate"))
        val left = money(maxOf(0L, i.optLong("required") - i.optLong("waived") - i.optLong("creditedRequired")), currency)
        return when {
            i.text("status") == "covered" -> Words[R.string.payoff_installment_paid, due]
            i.text("status") == "skipped" -> Words[R.string.payoff_installment_waived, due]
            i.optBoolean("overdue") -> Words[R.string.payoff_installment_late, left, due]
            i.optLong("creditedRequired") > 0 -> Words[R.string.payoff_installment_part, left, due]
            else -> Words[R.string.payoff_installment_next, left, due]
        }
    }

    /** What the plan has set aside and still needs (brief 07's funding), once the engine fills it. */
    fun funding(quote: JSONObject, currency: String): String? =
        if (quote.isNull("funded") || quote.isNull("remaining")) null
        else Words[R.string.payoff_funding, money(quote.optLong("funded"), currency), money(quote.optLong("remaining"), currency)]

    /** One of brief 07's funding reservations for the loan, as a line. */
    fun reservation(r: JSONObject, currency: String): String {
        val due = Money.date(r.text("dueDate"))
        val amount = money(r.optLong("remaining"), currency)
        return when (r.text("status")) {
            "funded" -> Words[R.string.payoff_reservation_funded, due, amount]
            "short" -> Words[R.string.payoff_reservation_short, due,
                money(if (r.has("shortfall")) r.optLong("shortfall") else r.optLong("remaining") - r.optLong("reserved"), currency), amount]
            else -> Words[R.string.payoff_reservation_unknown, due, amount]
        }
    }

    /** The reservations that are this loan's: its installments, and its linked transfer's. */
    fun reservations(reply: JSONObject, accountId: String, plan: JSONObject?): List<JSONObject> = reply.rows("items").filter { r ->
        val key = r.optJSONObject("key") ?: return@filter false
        if (key.text("kind") == "loan") key.text("loanAccountId") == accountId
        else plan?.text("linkedScheduleId").orEmpty().let { it.isNotEmpty() && key.text("scheduleId") == it }
    }

    /** The last day of the month after next: how far ahead the reservations are read. */
    fun reservationsThrough(today: String): String = YearMonth.parse(today.take(7)).plusMonths(2).atEndOfMonth().toString()

    /**
     * The plan to save from the form's choices (loanQuote.ts's draftPlan): unknown keys of the saved
     * plan are kept; the effective month never moves later than a saved one.
     */
    fun draft(base: JSONObject?, firstDueDate: String, dueDay: Long?, mode: String, acceptedMonthly: Long, payoffBy: String?, fund: Boolean,
              source: String?, linkedScheduleId: String?, firstScheduleDate: String?): JSONObject {
        val plan = base?.copyJson() ?: JSONObject()
        val day = firstDueDate.drop(8).take(2).toLongOrNull() ?: 1L
        val month = firstDueDate.take(7)
        val saved = base?.text("effectiveMonth").orEmpty()
        plan.put("version", 1).put("effectiveMonth", if (saved.isNotEmpty() && saved <= month) saved else month).put("firstDueDate", firstDueDate)
            .put("dueDay", dueDay?.takeIf { it >= day } ?: day).put("mode", mode).put("acceptedMonthly", acceptedMonthly).put("fundFromCategory", fund)
        listOf("payoffBy" to payoffBy.takeIf { mode == "deadline" }, "sourceAccountId" to source, "linkedScheduleId" to linkedScheduleId,
            "firstScheduleDate" to firstScheduleDate).forEach { (key, value) -> if (value.isNullOrEmpty()) plan.remove(key) else plan.put(key, value) }
        return plan
    }

    /**
     * `loanSavePlan`'s parameters: the plan (or none, to remove it), the exact funding sets the setup
     * read showed, and a new monthly transfer when one is added.
     */
    fun saveParams(accountId: String, plan: JSONObject?, funding: List<JSONObject>, schedule: Pair<String, String>? = null): JSONObject {
        val params = JSONObject().put("accountId", accountId).put("plan", plan ?: JSONObject.NULL)
            .put("funding", JSONArray(funding.map { JSONObject().put("categoryId", it.text("categoryId")).put("loanAccountIds", it.optJSONArray("after") ?: JSONArray()) }))
        if (schedule != null) params.put("schedule", JSONObject().put("id", schedule.first).put("firstDate", schedule.second))
        return params
    }

    /**
     * `loanRecordPayment`'s parameters (loan_writes.rs): gross, principal and costs together. The
     * category is this payment's; `match` and the cost line only for a planned loan.
     */
    fun paymentParams(id: String, loan: String, from: String, amount: Long, date: String, today: String, category: String,
                      match: String = "", cost: Long = 0, component: String = "interest"): JSONObject {
        val params = JSONObject().put("id", id).put("loanAccountId", loan).put("fromAccountId", from).put("amount", amount).put("date", date)
            .put("asOfDate", today).put("categoryId", category)
        if (match.isNotEmpty()) params.put("match", match)
        if (cost > 0) params.put("costs", JSONArray().put(JSONObject().put("component", component).put("amount", cost)))
        return params
    }

    /** The planned loan a saved transaction pays, whole or as a split's one transfer line: the payments whose lines the review sheet can change. */
    fun plannedLoanPaid(budget: JSONObject?, t: JSONObject): String? {
        fun planned(id: String) = id.takeIf { it.isNotEmpty() && plan(budget, it) != null }
        val transfer = t.text("transferAccountId")
        if (transfer.isNotEmpty()) return if (t.optLong("amount") < 0 && t.rows("splits").size <= 1) planned(transfer) else null
        val legs = t.rows("splits").filter { it.text("transferAccountId").isNotEmpty() }
        return if (legs.size == 1) planned(legs[0].text("transferAccountId")) else null
    }
}

/** The loan's quote for today (loanSummary), kept per loan, read again with the budget. */
@Composable
internal fun rememberLoanQuote(vm: BudgetViewModel, budget: JSONObject, accountId: String, on: Boolean = true): PageState<JSONObject?> {
    val today = remember { LocalDate.now().toString() }
    return rememberPage(vm, "loanQuote", accountId to today, budget, on) {
        if (!on) null else vm.await("loanSummary", LoanQuote.ask(accountId, today)).getOrThrow()
    }
}

/**
 * What needs a look on a loan, each with what fixes it (LoanHeader.tsx's LoanIssues): a payment that
 * came without its interest, an estimate no longer needed, a payment that went to the next
 * installment. Every fix is a typed write with brief 01's review; nothing is fixed by itself.
 */
@Composable
internal fun LoanIssues(quote: JSONObject, budget: JSONObject, vm: BudgetViewModel) {
    val toast = LocalToast.current
    val currency = budget.text("currency")
    var splitting by remember { mutableStateOf<String?>(null) }
    val repairs = remember(quote) { quote.rows("repairs") }
    val reviews = remember(quote) { quote.rows("reviews") }
    if (repairs.isEmpty() && reviews.isEmpty()) return
    var busy by remember { mutableStateOf(false) }
    val loan = quote.text("loanAccountId")
    fun run(method: String, params: JSONObject, done: String) {
        if (busy) return
        busy = true
        vm.runCommand(method, params, onFailure = { busy = false }) { busy = false; toast(done, true) }
    }
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(stringResource(R.string.payoff_needs_a_look), style = MaterialTheme.typography.labelLarge, color = ur.warning)
        repairs.forEach { r ->
            Text(LoanQuote.repair(r, currency), style = MaterialTheme.typography.bodySmall, color = ur.text)
            when (r.text("kind")) {
                "missingCharge" -> TextButton({ run("loanRepairCharge", JSONObject().put("loanAccountId", loan).put("dueDate", r.text("dueDate")).put("action", "addEstimate"),
                    Words[R.string.payoff_added_estimate]) }, enabled = !busy) { Text(stringResource(R.string.payoff_add_estimate), color = ur.accent) }
                "unneededCharge" -> TextButton({ run("loanRepairCharge", JSONObject().put("loanAccountId", loan).put("dueDate", r.text("dueDate")).put("action", "delete")
                    .put("transactionId", r.text("transactionId")), Words[R.string.payoff_removed_estimate]) }, enabled = !busy) { Text(stringResource(R.string.payoff_remove_estimate), color = ur.accent) }
            }
        }
        reviews.forEach { r ->
            Text(LoanQuote.review(r), style = MaterialTheme.typography.bodySmall, color = ur.text)
            if (r.text("kind") == "nextInstallment") Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                TextButton({ run("loanRematch", JSONObject().put("transactionId", r.text("transactionId")).put("loanAccountId", loan).put("match", r.text("dueDate")),
                    Words[R.string.payoff_kept_next]) }, enabled = !busy) { Text(stringResource(R.string.payoff_keep_next), color = ur.accent) }
                TextButton({ run("loanRematch", JSONObject().put("transactionId", r.text("transactionId")).put("loanAccountId", loan).put("match", "principal"),
                    Words[R.string.payoff_counted_principal]) }, enabled = !busy) { Text(stringResource(R.string.payoff_count_principal), color = ur.accent) }
            }
            // 04's lender's row and 05's charge that says no month: the person splits it.
            if (r.text("kind") == "unknownCharge") TextButton({ splitting = r.text("transactionId") }, enabled = !busy) {
                Text(stringResource(R.string.payoff_split_statement), color = ur.accent)
            }
            // A payment stood in for the plan's scheduled transfer, or the transfer went too.
            if (r.text("kind") == "openOccurrence") Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                val today = LocalDate.now().toString()
                TextButton({ run("loanPostResidual", JSONObject().put("scheduleId", r.text("scheduleId")).put("scheduledDate", r.text("scheduledDate"))
                    .put("date", today).put("asOfDate", today), Words[R.string.payoff_entered_transfer]) }, enabled = !busy) {
                    Text(stringResource(R.string.payoff_enter_transfer), color = ur.accent)
                }
                TextButton({ run("applySchedules", JSONObject().put("through", r.text("scheduledDate")).put("selected", r.text("scheduleId")).put("skip", true),
                    Words[R.string.payoff_skipped_transfer, Money.date(r.text("scheduledDate"))]) }, enabled = !busy) {
                    Text(stringResource(R.string.payoff_skip_transfer), color = ur.accent)
                }
            }
        }
    }
    splitting?.let { id -> LoanStatementSheet(id, loan, budget, vm) { splitting = null } }
}

/**
 * A lender's charge on a planned loan that says no month (05's UnknownCharge review, 04's lender's
 * row with fees or escrow and no estimate to split from): the installment it's the statement of, its
 * parts adding up to it and the estimates it replaces, previewed by loanStatementSetup and saved
 * through loanRepairCharge's useStatement with brief 01's review (LoanReshape.tsx's LoanStatement).
 */
@Composable
internal fun LoanStatementSheet(transactionId: String, loanAccountId: String, budget: JSONObject, vm: BudgetViewModel, close: () -> Unit) {
    val toast = LocalToast.current
    val currency = budget.text("currency")
    val today = remember { LocalDate.now().toString() }
    var due by remember { mutableStateOf("") }
    val parts = remember { mutableStateMapOf("interest" to "", "fees" to "", "escrow" to "", "unclassified" to "") }
    var replaces by remember { mutableStateOf<Set<String>?>(null) }
    var busy by remember { mutableStateOf(false) }
    val base = JSONObject().put("loanAccountId", loanAccountId).put("transactionId", transactionId).put("asOfDate", today).apply { if (due.isNotEmpty()) put("dueDate", due) }
    val baseText = base.toString()
    val setupPage = rememberPage(vm, "loanStatement", transactionId to due, budget, baseText) { vm.await("loanStatementSetup", JSONObject(baseText)).getOrThrow() }
    val setup = setupPage.value
    val estimates = remember(setup) { setup?.rows("estimates").orEmpty() }
    val chosen = replaces ?: estimates.map { it.text("transactionId") }.toSet()
    val keys = listOf("interest", "fees", "escrow", "unclassified")
    val values = keys.associateWith { k -> parts[k].orEmpty().let { if (it.isBlank()) 0L else runCatching { amountValue(it) }.getOrNull()?.takeIf { v -> v >= 0 } } }
        .takeIf { m -> m.values.all { it != null } }?.mapValues { it.value!! }
    val total = values?.values?.sum() ?: 0L
    val answers = if (setup != null && values != null && total == setup.optLong("amount"))
        JSONObject(baseText).apply { values.forEach { (k, v) -> put(k, v) }; put("replaces", JSONArray(chosen.sorted())) } else null
    val answersText = answers?.toString()
    val previewPage = rememberPage(vm, "loanStatementPreview", transactionId to answersText, budget, answersText) {
        if (answersText == null) null else { delay(150); vm.await("loanStatementSetup", JSONObject(answersText)).getOrThrow() }
    }
    val preview = if (answersText != null && previewPage.current) previewPage.value?.optJSONObject("preview") else null
    fun save() {
        val s = setup ?: return
        val a = answers ?: return
        if (busy) return
        busy = true
        val params = JSONObject().put("loanAccountId", loanAccountId).put("dueDate", s.text("dueDate")).put("action", "useStatement").put("transactionId", transactionId)
        keys.forEach { params.put(it, a.optLong(it)) }
        params.put("replaces", a.optJSONArray("replaces"))
        vm.runCommand("loanRepairCharge", params, onFailure = { busy = false }) {
            toast(Words[R.string.payoff_saved_statement, Money.date(s.text("dueDate"))], true); close()
        }
    }
    FormDialog(stringResource(R.string.payoff_split_title), close, onConfirm = ::save, enabled = preview != null && !busy) {
        if (setup != null) {
            Text(stringResource(R.string.payoff_statement_intro, money(setup.optLong("amount"), currency), Money.date(setup.text("date"))),
                style = MaterialTheme.typography.bodyMedium, color = ur.text)
            val dates = setup.optJSONArray("dueDates")?.let { a -> (0 until a.length()).map { a.optString(it) } }.orEmpty()
            Choice(stringResource(R.string.payoff_installment), setup.text("dueDate"), dates.map { it to Words[R.string.payoff_due_on, Money.date(it)] }) { due = it; replaces = null }
            val labels = mapOf("interest" to R.string.loan_interest, "fees" to R.string.loan_fee_fees, "escrow" to R.string.loan_fee_escrow, "unclassified" to R.string.payoff_other_charges)
            keys.forEach { k -> Field(parts[k].orEmpty(), { parts[k] = it }, stringResource(labels.getValue(k)), numeric = true, ltr = true) }
            if (values == null) FormError(stringResource(R.string.loan_amounts_format))
            else if (total != setup.optLong("amount")) Text(stringResource(R.string.payoff_parts_total, money(total, currency), money(setup.optLong("amount"), currency)),
                style = MaterialTheme.typography.bodySmall, color = ur.muted)
            if (estimates.isNotEmpty()) {
                Text(stringResource(R.string.payoff_reshape_replaces), style = MaterialTheme.typography.labelLarge, color = ur.text2)
                estimates.forEach { e ->
                    val id = e.text("transactionId")
                    val sum = e.optLong("interest") + e.optLong("fees") + e.optLong("escrow") + e.optLong("unclassified")
                    CheckRow(stringResource(R.string.payoff_estimated_on, money(sum, currency), Money.date(e.text("date"))), id in chosen, { on ->
                        replaces = if (on) chosen + id else chosen - id
                    })
                }
            }
            if (preview != null) Text(stringResource(R.string.payoff_reshape_owed, money(maxOf(0L, preview.optLong("owedBefore")), currency),
                money(maxOf(0L, preview.optLong("owedAfter")), currency)), style = MaterialTheme.typography.bodyMedium, color = ur.text, fontWeight = FontWeight.Medium)
            FormError(previewPage.error)
        }
        FormError(setupPage.error)
    }
}

/** What the planner's what-if starts a plan with. */
internal data class LoanPlanSeed(val mode: String? = null, val acceptedMonthly: Long? = null, val payoffBy: String? = null)

/**
 * A loan's payoff plan (Request 36, plan 9.1–9.4; LoanPlanForm.tsx): the first due date, how much to
 * pay, whether the payment category sets the money aside, where it comes from and, as its own
 * choice, a monthly transfer. Each decision is the person's: the setup read suggests a date and
 * names every loan a shared category would fund; saving sends the exact sets it showed
 * (loanSavePlan) with brief 01's review.
 */
@Composable
internal fun LoanPlanSheet(account: JSONObject, budget: JSONObject, vm: BudgetViewModel, seed: LoanPlanSeed = LoanPlanSeed(), close: () -> Unit) {
    val toast = LocalToast.current
    val currency = budget.text("currency")
    val accountId = account.text("id")
    val name = account.text("name")
    val saved = remember(budget, accountId) { LoanQuote.plan(budget, accountId) }
    val today = remember { LocalDate.now().toString() }
    val setupPage = rememberPage(vm, "loanPlanSetup", accountId to today, budget) { vm.await("loanPlanSetup", LoanQuote.ask(accountId, today)).getOrThrow() }
    val setup = setupPage.value
    var ready by remember { mutableStateOf(false) }
    var firstDue by remember { mutableStateOf(saved?.text("firstDueDate").orEmpty()) }
    var mode by remember { mutableStateOf(seed.mode ?: saved?.text("mode")?.ifEmpty { null } ?: "required") }
    var monthlyText by remember { mutableStateOf(amountText(seed.acceptedMonthly ?: saved?.optLong("acceptedMonthly") ?: 0L)) }
    var by by remember { mutableStateOf(seed.payoffBy ?: saved?.text("payoffBy").orEmpty()) }
    var fund by remember { mutableStateOf(saved?.optBoolean("fundFromCategory", true) ?: true) }
    var source by remember { mutableStateOf(saved?.text("sourceAccountId").orEmpty()) }
    var transfer by remember { mutableStateOf(saved?.text("linkedScheduleId")?.ifEmpty { null } ?: "none") }
    var transferDate by remember { mutableStateOf(saved?.text("firstScheduleDate").orEmpty()) }
    var confirmed by remember { mutableStateOf(setOf<String>()) }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    val scheduleId = remember { "loan-${UUID.randomUUID()}" }
    // The suggestion fills the first due date once, for a loan without a plan.
    LaunchedEffect(setup) {
        if (ready || setup == null) return@LaunchedEffect
        ready = true
        if (firstDue.isEmpty()) firstDue = setup.optJSONObject("suggestion")?.text("firstDueDate").orEmpty()
        if (saved == null && seed.acceptedMonthly == null) monthlyText = amountText(setup.optLong("monthlyPayment"))
        if (saved == null && source.isEmpty()) source = setup.rows("sources").firstOrNull()?.text("accountId").orEmpty()
    }
    val required = setup?.optLong("monthlyPayment") ?: LoanQuote.entry(budget, accountId)?.optLong("monthlyPayment") ?: 0L
    val monthly: Long? = if (mode == "monthly") runCatching { amountValue(monthlyText) }.getOrNull()?.takeIf { it > 0 } else required
    val suggestion = setup?.optJSONObject("suggestion")
    val schedules = remember(setup) { setup?.rows("schedules").orEmpty() }
    val linked = schedules.firstOrNull { it.text("id") == transfer }
    val draft = if (firstDue.isEmpty() || monthly == null || (mode == "deadline" && by.isEmpty())) null else {
        // The day of the month: the suggestion's or the saved plan's when the date is theirs (a 31st shown as February 28 stays the 31st).
        val dueDay = when (firstDue) { suggestion?.text("firstDueDate") -> suggestion.optLong("dueDay"); saved?.text("firstDueDate") -> saved.optLong("dueDay"); else -> null }
        LoanQuote.draft(saved, firstDue, dueDay, mode, monthly, by.takeIf { mode == "deadline" }, fund, source.ifEmpty { null }, linked?.text("id"),
            if (transfer == "new") transferDate.ifEmpty { null } else linked?.text("nextDate")?.ifEmpty { null })
    }
    val draftText = draft?.toString()
    val changes = rememberPage(vm, "loanPlanChanges", accountId to draftText, budget, draftText) {
        if (draftText == null) null else {
            delay(150)
            val plan = JSONObject(draftText)
            val funding = vm.await("loanPlanSetup", LoanQuote.ask(accountId, today, JSONObject().put("plan", plan))).getOrThrow()
            val preview = vm.await("loanSchedule", LoanQuote.ask(accountId, today, JSONObject().put("plan", plan))).getOrThrow()
            funding to preview
        }
    }
    val funding = changes.value?.first?.rows("funding").orEmpty()
    val preview = changes.value?.second
    val unconfirmed = funding.filter { it.text("categoryId") !in confirmed }
    val lateTransfer = transfer == "new" && transferDate.isNotEmpty() && firstDue.isNotEmpty() && transferDate > firstDue
    val savedSchedule = saved?.text("linkedScheduleId")?.ifEmpty { null }?.let { budget.row("schedules", it) }

    fun save() {
        if (busy) return
        val plan = draft ?: run { error = Words[R.string.payoff_choose_date_amount]; return }
        if (unconfirmed.isNotEmpty()) { error = Words[R.string.payoff_review_categories_first]; return }
        if (transfer == "new" && transferDate.isEmpty()) { error = Words[R.string.payoff_choose_transfer_date]; return }
        busy = true; error = null
        vm.runCommand("loanSavePlan", LoanQuote.saveParams(accountId, plan, funding, if (transfer == "new") scheduleId to transferDate else null), onFailure = { busy = false }) {
            toast(Words[R.string.payoff_saved_plan, name], true); close()
        }
    }
    fun remove() {
        val plan = saved ?: return
        if (busy) return
        busy = true; error = null
        val released = plan.copyJson().put("fundFromCategory", false)
        vm.query("loanPlanSetup", LoanQuote.ask(accountId, today, JSONObject().put("plan", released)), onError = { error = it; busy = false }) { release ->
            vm.runCommand("loanSavePlan", LoanQuote.saveParams(accountId, null, release.rows("funding")), onFailure = { busy = false }) {
                toast(Words[R.string.payoff_removed_plan, name], true); close()
            }
        }
    }
    fun pause(resume: Boolean) {
        val id = saved?.text("linkedScheduleId")?.ifEmpty { null } ?: return
        if (busy) return
        busy = true
        val params = if (resume) JSONObject().put("scheduleId", id).put("asOfDate", today) else JSONObject().put("scheduleId", id).put("reason", "manual")
        vm.runCommand(if (resume) "loanResume" else "loanPause", params, onFailure = { busy = false }) {
            busy = false
            toast(Words[if (resume) R.string.payoff_resumed_transfers else R.string.payoff_paused_transfers, name], true)
        }
    }

    FormDialog(stringResource(if (saved == null) R.string.payoff_set_up_plan else R.string.target_edit_plan), close, stringResource(R.string.payoff_save_plan),
        onConfirm = ::save, enabled = draft != null && !busy) {
        DateField(firstDue, { firstDue = it }, stringResource(R.string.payoff_first_due_date))
        if (suggestion != null && suggestion.optBoolean("approximate") && suggestion.text("firstDueDate") == firstDue)
            Text(stringResource(when (suggestion.text("basis")) {
                "schedule" -> R.string.payoff_suggested_schedule
                "lastPayment" -> R.string.payoff_suggested_last_payment
                else -> R.string.payoff_check_first_due
            }), style = MaterialTheme.typography.bodySmall, color = ur.muted)
        Choice(stringResource(R.string.payoff_pay), mode, listOf("required" to stringResource(R.string.payoff_mode_required, money(required, currency)),
            "monthly" to stringResource(R.string.payoff_mode_monthly), "deadline" to stringResource(R.string.payoff_mode_deadline))) { mode = it }
        if (mode == "monthly") Field(monthlyText, { monthlyText = it }, stringResource(R.string.payoff_each_month, currency), numeric = true, ltr = true)
        if (mode == "monthly" && monthly == null) FormError(stringResource(R.string.loan_amounts_format))
        if (mode == "deadline") DateField(by, { by = it }, stringResource(R.string.loan_pay_off_by))
        val category = setup?.optJSONObject("category")
        CheckRow(if (category != null) stringResource(R.string.payoff_fund_in, category.text("name")) else stringResource(R.string.payoff_fund_in_category), fund, { fund = it })
        funding.forEach { change ->
            val categoryName = change.text("categoryName")
            val loans = change.rows("members").joinToString(", ") { it.text("name") }
            val first = if (change.optJSONArray("after")?.length() ?: 0 > 0) stringResource(R.string.payoff_funding_becomes, categoryName, loans)
                else stringResource(R.string.payoff_funding_stops, categoryName)
            val replaces = when {
                change.optLong("replacesTarget") > 0 -> " " + stringResource(R.string.payoff_replaces_target, money(change.optLong("replacesTarget"), currency))
                change.text("replacesGoal").isNotEmpty() -> " " + stringResource(R.string.payoff_replaces_goal)
                else -> ""
            }
            Text(first + replaces, style = MaterialTheme.typography.bodyMedium, color = ur.text)
            CheckRow(stringResource(R.string.payoff_change_category, categoryName), change.text("categoryId") in confirmed, { on ->
                confirmed = if (on) confirmed + change.text("categoryId") else confirmed - change.text("categoryId")
            })
        }
        Choice(stringResource(R.string.payoff_pay_from), source, listOf("" to stringResource(R.string.payoff_choose_each_time)) +
            setup?.rows("sources").orEmpty().map { it.text("accountId") to it.text("name") }) { source = it }
        Choice(stringResource(R.string.payoff_monthly_transfer), transfer, buildList {
            add("none" to Words[R.string.payoff_transfer_none])
            if (source.isNotEmpty()) add("new" to Words[R.string.payoff_transfer_new])
            schedules.filter { !it.optBoolean("linkedElsewhere") }.forEach { s ->
                add(s.text("id") to Words[R.string.payoff_transfer_existing, money(s.optLong("amount"), currency), Money.date(s.text("nextDate").ifEmpty { s.text("anchorDate") })])
            }
        }) { transfer = it; if (it == "new" && transferDate.isEmpty()) transferDate = firstDue }
        if (transfer == "new") DateField(transferDate, { transferDate = it }, stringResource(R.string.payoff_first_transfer))
        if (lateTransfer) Notice(stringResource(R.string.payoff_late_transfer), icon = Icons.Outlined.Event)
        if (draft != null) {
            val quote = preview?.optJSONObject("quote")
            val e = quote?.optJSONObject("estimate")
            Text(when {
                quote == null -> if (changes.error != null) changes.error else "…"
                quote.text("unavailable").isNotEmpty() -> LoanQuote.unavailable(quote.text("unavailable"))
                e == null -> "—"
                else -> stringResource(R.string.payoff_preview, monthLabel(e.text("payoffDate").take(7)), Money.count(e.optLong("paymentsLeft")),
                    money(e.optLong("lastAmount"), currency), money(e.optLong("remainingInterest"), currency)) +
                    (if (e.has("solvedMonthly")) " " + stringResource(R.string.payoff_takes_monthly, money(e.optLong("regularMonthly"), currency)) else "")
            }, style = MaterialTheme.typography.bodyMedium, color = ur.text, fontWeight = FontWeight.Medium)
        }
        if (savedSchedule != null) {
            val paused = savedSchedule.optBoolean("paused")
            Text(stringResource(if (paused) R.string.payoff_transfer_paused else R.string.payoff_transfer_on), style = MaterialTheme.typography.bodySmall, color = ur.muted)
            SecondaryButton(stringResource(if (paused) R.string.payoff_resume_transfers else R.string.payoff_pause_transfers), { pause(paused) }, Modifier.fillMaxWidth(), enabled = !busy)
        }
        if (saved != null) SecondaryButton(stringResource(R.string.payoff_remove_plan), ::remove, Modifier.fillMaxWidth(), enabled = !busy, icon = Icons.Outlined.Delete)
        FormError(error ?: setupPage.error)
    }
}

/**
 * Several debts paid from one monthly amount (Request 36, plan 9.8; LoanCompare.tsx): every minimum
 * first, then what's left to one debt at a time, in the strategy's order, fixed at the start
 * (loanCompare). It only reads: a debt's plan is changed in its plan, by the person.
 */
@Composable
internal fun LoanCompareSheet(budget: JSONObject, vm: BudgetViewModel, open: ((String) -> Unit)?, close: () -> Unit) {
    val currency = budget.text("currency")
    var limitText by remember { mutableStateOf("") }
    var strategy by remember { mutableStateOf("highestRate") }
    val limit = if (limitText.isBlank()) 0L else runCatching { maxOf(0L, amountValue(limitText)) }.getOrNull()
    val today = remember { LocalDate.now().toString() }
    val page = rememberPage(vm, "loanCompare", Triple(limit, strategy, today), budget) {
        if (limit == null) null else {
            delay(150)
            // Without an amount, the minimums together: the comparison starts from what's needed.
            vm.await("loanCompare", JSONObject().put("asOfDate", today).put("limit", limit).put("strategy", strategy)).getOrThrow()
        }
    }
    val c = page.value
    FormDialog(stringResource(R.string.payoff_compare_debts), close, onConfirm = null) {
        Field(limitText, { limitText = it }, stringResource(R.string.payoff_compare_limit, currency), numeric = true, ltr = true)
        if (limit == null) FormError(stringResource(R.string.loan_amounts_format))
        Choice(stringResource(R.string.payoff_pay_extra_to), strategy, listOf("highestRate" to stringResource(R.string.payoff_highest_rate),
            "smallestBalance" to stringResource(R.string.payoff_smallest_balance))) { strategy = it }
        if (c != null) {
            Text(when (c.text("unavailable")) {
                "short" -> stringResource(R.string.payoff_compare_short, money(c.optLong("required"), currency))
                "never" -> stringResource(R.string.payoff_compare_never)
                "tooLong" -> stringResource(R.string.payoff_compare_too_long)
                "noDebts" -> stringResource(R.string.payoff_compare_no_debts)
                else -> stringResource(R.string.payoff_compare_extra, money(c.optLong("extra"), currency))
            }, style = MaterialTheme.typography.bodySmall, color = ur.muted)
            val byId = c.rows("debts").associateBy { it.text("accountId") }
            val order = c.optJSONArray("order")?.let { a -> (0 until a.length()).mapNotNull { byId[a.optString(it)] } }.orEmpty()
            val totals = c.optJSONObject("total")
            if (order.isNotEmpty()) ListCard {
                order.forEachIndexed { index, d ->
                    val payoff = d.text("payoffDate").ifEmpty { null }?.let { shortMonthLabel(it.take(7)) } ?: "—"
                    val detail = stringResource(R.string.payoff_compare_debt, money(d.optLong("owed"), currency), Money.ltr("${rateText(d.optLong("rate"))}%"),
                        money(d.optLong("minimum"), currency)) + (if (totals != null) " · " + stringResource(R.string.payoff_compare_interest, money(d.optLong("interest"), currency)) else "")
                    ListRow("${d.optLong("rank") + 1}. ${d.text("name")}", subtitle = detail, value = payoff, divider = index < order.lastIndex,
                        onClick = open?.let { { it(d.text("accountId")) } })
                }
            }
            if (totals != null) ListCard {
                ListRow(stringResource(R.string.payoff_all_paid_off), value = totals.text("payoffDate").ifEmpty { null }?.let { monthLabel(it.take(7)) } ?: "—", divider = true)
                ListRow(stringResource(R.string.payoff_time), value = span(totals.optInt("months")), divider = true)
                ListRow(stringResource(R.string.loan_interest), value = money(totals.optLong("interest"), currency), divider = c.optJSONObject("minimumsOnly") != null)
                c.optJSONObject("minimumsOnly")?.let { m -> ListRow(stringResource(R.string.loan_interest_saved), value = money(m.optLong("interest") - totals.optLong("interest"), currency), valueColor = ur.positive) }
            }
            val excluded = c.rows("excluded")
            if (excluded.isNotEmpty()) Text(stringResource(R.string.payoff_compare_excluded, excluded.joinToString(", ") { e ->
                "${e.text("name")} (${Words[when (e.text("reason")) {
                    "noTerms" -> R.string.payoff_excluded_no_terms
                    "needsRepair" -> R.string.payoff_excluded_needs_repair
                    "newerVersion" -> R.string.payoff_excluded_newer_version
                    else -> R.string.loan_status_paid_off
                }]})"
            }), style = MaterialTheme.typography.bodySmall, color = ur.muted)
        }
        FormError(page.error)
        Text(stringResource(R.string.payoff_compare_note), style = MaterialTheme.typography.bodySmall, color = ur.muted)
    }
}

/**
 * The loan-payment review sheet (03a's proposal, L07; LoanReshape.tsx): the one place a planned loan
 * payment's lines change shape. A whole transfer gets its interest and fees as their own lines, each
 * with its charge type and the estimates it replaces; a split one is combined back into one
 * transfer, its costs kept as a charge on the loan. The engine previews the change with the review's
 * own loan section and what's owed before and after; saving is loanReshapePayment with brief 01's review.
 */
@Composable
internal fun LoanReshapeSheet(transactionId: String, loanAccountId: String, budget: JSONObject, summary: JSONObject?, vm: BudgetViewModel, close: () -> Unit) {
    val toast = LocalToast.current
    val currency = budget.text("currency")
    val today = remember { LocalDate.now().toString() }
    val base = remember(transactionId, loanAccountId) { JSONObject().put("loanAccountId", loanAccountId).put("transactionId", transactionId).put("asOfDate", today) }
    val setupPage = rememberPage(vm, "loanReshape", transactionId, budget) { vm.await("loanReshapeSetup", base).getOrThrow() }
    val setup = setupPage.value
    val chargeId = remember { "loan-statement-${UUID.randomUUID()}" }
    var component by remember { mutableStateOf("interest") }
    var amountText by remember { mutableStateOf("") }
    var category by remember { mutableStateOf("") }
    var picking by remember { mutableStateOf(false) }
    var replaces by remember { mutableStateOf<Set<String>?>(null) }
    var busy by remember { mutableStateOf(false) }
    val estimates = remember(setup) { setup?.rows("estimates").orEmpty() }
    val chosen = replaces ?: estimates.map { it.text("transactionId") }.toSet()
    val amount = if (amountText.isBlank()) 0L else runCatching { amountValue(amountText) }.getOrNull()?.takeIf { it > 0 }
    val answers: JSONObject? = when {
        setup == null -> null
        setup.text("shape") == "collapse" -> JSONObject().put("chargeId", chargeId)
        amount == null || amount <= 0 -> null
        else -> JSONObject().put("costs", JSONArray().put(JSONObject().put("component", component).put("amount", amount).apply { if (category.isNotEmpty()) put("categoryId", category) }))
            .put("replaces", JSONArray(chosen.sorted()))
    }
    val answersText = answers?.toString()
    val previewPage = rememberPage(vm, "loanReshapePreview", transactionId to answersText, budget, answersText) {
        if (answersText == null) null else {
            delay(150)
            val ask = base.copyJson()
            JSONObject(answersText).let { a -> a.keys().forEach { ask.put(it, a.get(it)) } }
            vm.await("loanReshapeSetup", ask).getOrThrow()
        }
    }
    val preview = previewPage.value?.optJSONObject("preview")
    val categoryNames = remember(budget) { budget.rows("categories").associate { it.text("id") to it.text("name") } }
    fun save() {
        val shape = setup?.text("shape") ?: return
        val a = answers ?: return
        if (busy) return
        busy = true
        val params = JSONObject().put("transactionId", transactionId).put("loanAccountId", loanAccountId).put("shape", shape)
        a.keys().forEach { params.put(it, a.get(it)) }
        vm.runCommand("loanReshapePayment", params, onFailure = { busy = false }) {
            toast(Words[if (shape == "split") R.string.payoff_reshaped_split else R.string.payoff_reshaped_collapse], true); close()
        }
    }
    FormDialog(stringResource(R.string.payoff_review_lines), close, onConfirm = ::save, enabled = preview != null && !busy) {
        if (setup != null) {
            Text(stringResource(R.string.payoff_reshape_intro, money(setup.optLong("gross"), currency), Money.date(setup.text("dueDate"))),
                style = MaterialTheme.typography.bodyMedium, color = ur.text)
            if (setup.text("shape") == "split") {
                Text(stringResource(R.string.payoff_reshape_lines), style = MaterialTheme.typography.labelLarge, color = ur.text2)
                Choice(stringResource(R.string.payoff_charge_type), component, listOf("interest" to stringResource(R.string.loan_interest),
                    "fees" to stringResource(R.string.loan_fee_fees), "escrow" to stringResource(R.string.loan_fee_escrow),
                    "unclassified" to stringResource(R.string.payoff_other_charges))) { component = it }
                Field(amountText, { amountText = it }, stringResource(R.string.payoff_charge_amount, currency), numeric = true, ltr = true)
                if (amountText.isNotBlank() && amount == null) FormError(stringResource(R.string.loan_amounts_format))
                PickerField(stringResource(R.string.category_label), categoryNames[category], stringResource(R.string.payoff_payment_category_hint), { picking = true },
                    onClear = { category = "" })
                if (estimates.isNotEmpty()) {
                    Text(stringResource(R.string.payoff_reshape_replaces), style = MaterialTheme.typography.labelLarge, color = ur.text2)
                    estimates.forEach { e ->
                        val id = e.text("transactionId")
                        val total = e.optLong("interest") + e.optLong("fees") + e.optLong("escrow") + e.optLong("unclassified")
                        CheckRow(stringResource(R.string.payoff_estimated_on, money(total, currency), Money.date(e.text("date"))), id in chosen, { on ->
                            replaces = if (on) chosen + id else chosen - id
                        })
                    }
                }
            } else {
                val lines = setup.rows("costLines")
                Text(stringResource(R.string.payoff_reshape_collapse, Money.count(lines.size.toLong()), money(lines.sumOf { it.optLong("amount") }, currency)),
                    style = MaterialTheme.typography.bodyMedium, color = ur.text)
            }
            if (preview != null) {
                val removed = preview.optJSONObject("section")?.rows("transactions")?.count { it.isNull("after") } ?: 0
                Text(stringResource(R.string.payoff_reshape_owed, money(maxOf(0L, preview.optLong("owedBefore")), currency), money(maxOf(0L, preview.optLong("owedAfter")), currency)) +
                    (if (removed > 0) " " + stringResource(R.string.payoff_reshape_removed, Money.count(removed.toLong())) else ""),
                    style = MaterialTheme.typography.bodyMedium, color = ur.text, fontWeight = FontWeight.Medium)
            }
            FormError(previewPage.error)
        }
        FormError(setupPage.error)
    }
    if (picking) CategoryPickerSheet(budget, summary, today.take(7), category, stringResource(R.string.payoff_charge_category), includePayment = false,
        onPick = { category = it; picking = false }) { picking = false }
}
