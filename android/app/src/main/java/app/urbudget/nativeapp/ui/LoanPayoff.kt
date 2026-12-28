package app.urbudget.nativeapp.ui

import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.annotation.StringRes
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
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
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import app.urbudget.nativeapp.SavedViews
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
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

    /**
     * What every screen calls "Owed" (A6-F8): the quote's, which adds the estimated interest and
     * fees of paid installments with no saved charge to the register's balance; that balance until
     * the quote is in.
     */
    fun owed(quote: JSONObject?, balance: Long): Long = quote?.optLong("owed") ?: maxOf(0L, -balance)

    /** Why "Owed" is more than the register's balance: the estimate it includes, or null when there's none. */
    fun owedIncludes(quote: JSONObject?, currency: String): String? =
        quote?.optLong("estimatedCharges")?.takeIf { it > 0 }?.let { Words[R.string.loan_owed_includes, money(it, currency)] }

    /** What a previewed payment brings with it (its installments' interest and fees), or null when nothing. */
    fun chargesAdded(payment: JSONObject, currency: String): String? =
        payment.optLong("charges").takeIf { it > 0 }?.let { Words[R.string.payoff_charges_added, money(it, currency)] }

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
        else -> Words[R.string.payoff_review_late_extra, Money.date(r.text("dueDate"))]
    }

    /*
     * The answers' words, one whole sentence for each charge part (Requests 35, 36): a part's name
     * placed into a sentence can't agree with it in languages with case and gender. Each picks the
     * sentence for a waiver's or a charge's `component`; "unclassified" is the other charges.
     */
    /** A saved waiver: its amount and the installment's due date. */
    @StringRes fun waivedLine(component: String): Int = when (component) {
        "interest" -> R.string.payoff_waived_line_interest
        "fees" -> R.string.payoff_waived_line_fees
        "escrow" -> R.string.payoff_waived_line_escrow
        "installment" -> R.string.payoff_waived_line_installment
        else -> R.string.payoff_waived_line_other
    }

    /** After a waiver is restored: the installment's due date. */
    @StringRes fun restored(component: String): Int = when (component) {
        "interest" -> R.string.payoff_restored_interest
        "fees" -> R.string.payoff_restored_fees
        "escrow" -> R.string.payoff_restored_escrow
        "installment" -> R.string.payoff_restored_installment
        else -> R.string.payoff_restored_other
    }

    /** The button that waives one part of a missing charge: its amount. */
    @StringRes fun waivePart(component: String): Int = when (component) {
        "interest" -> R.string.payoff_waive_part_interest
        "fees" -> R.string.payoff_waive_part_fees
        "escrow" -> R.string.payoff_waive_part_escrow
        else -> R.string.payoff_waive_part_other
    }

    /** After one part of a missing charge is waived: the installment's due date. */
    @StringRes fun waivedPart(component: String): Int = when (component) {
        "interest" -> R.string.payoff_waived_part_interest
        "fees" -> R.string.payoff_waived_part_fees
        "escrow" -> R.string.payoff_waived_part_escrow
        else -> R.string.payoff_waived_part_other
    }

    /** One of the charges recorded twice for an installment, the estimate or the lender's: its amount and date. */
    @StringRes fun overlap(component: String, generated: Boolean): Int = when (component) {
        "interest" -> if (generated) R.string.payoff_overlap_estimated_interest else R.string.payoff_overlap_lender_interest
        "fees" -> if (generated) R.string.payoff_overlap_estimated_fees else R.string.payoff_overlap_lender_fees
        "escrow" -> if (generated) R.string.payoff_overlap_estimated_escrow else R.string.payoff_overlap_lender_escrow
        else -> if (generated) R.string.payoff_overlap_estimated_other else R.string.payoff_overlap_lender_other
    }

    /** The estimate being removed: its amount and the installment's due date. */
    @StringRes fun estimate(component: String): Int = when (component) {
        "interest" -> R.string.payoff_estimate_of_interest
        "fees" -> R.string.payoff_estimate_of_fees
        "escrow" -> R.string.payoff_estimate_of_escrow
        else -> R.string.payoff_estimate_of_other
    }

    /** Why removing a paid installment's estimate waives its part. */
    @StringRes fun estimateWaives(component: String): Int = when (component) {
        "interest" -> R.string.payoff_estimate_required_interest
        "fees" -> R.string.payoff_estimate_required_fees
        "escrow" -> R.string.payoff_estimate_required_escrow
        else -> R.string.payoff_estimate_required_other
    }

    /** After an estimate is removed and its part waived: the installment's due date. */
    @StringRes fun removedWaived(component: String): Int = when (component) {
        "interest" -> R.string.payoff_removed_waived_interest
        "fees" -> R.string.payoff_removed_waived_fees
        "escrow" -> R.string.payoff_removed_waived_escrow
        else -> R.string.payoff_removed_waived_other
    }

    /**
     * An answer's typed writes (loanRepairChoices' `Write`s) as the commands of one change; each
     * that asks for one gets a fresh `adj-` ID, made once when the person answers.
     */
    fun commands(writes: List<JSONObject>, id: () -> String = { "adj-${UUID.randomUUID()}" }): List<Pair<String, JSONObject>> = writes.map { w ->
        val params = w.optJSONObject("params")?.copyJson() ?: JSONObject()
        val key = w.text("needsId")
        if (key.isNotEmpty()) params.put(key, id())
        w.text("method") to params
    }

    /** Whether a saved row is a planned loan's generated estimate; the engine decides what removing it takes. */
    fun isEstimate(budget: JSONObject?, t: JSONObject): Boolean = t.text("id").startsWith("loan-charge:") && plan(budget, t.text("accountId")) != null

    /** Whether the installment for a payment's month is already paid: the first open one is due in a later month (L03). */
    fun early(nextDue: String, date: String): Boolean = date.isNotEmpty() && nextDue.take(7) > date.take(7)

    /**
     * What a planned payment counts toward at entry (loanRecordPayment's `match`; L03): once the
     * installment for its month is paid it's extra principal unless the person picks the next
     * installment by its date; otherwise the next installment due ("") or extra principal.
     */
    fun entryMatch(chosen: String, nextDue: String?, date: String): String =
        if (nextDue != null && early(nextDue, date)) (if (chosen == nextDue) nextDue else "principal")
        else if (chosen == "principal") "principal" else ""

    /** loanRepairCharge's `useStatement`: the installment, its parts and the estimates they replace. */
    fun statementParams(loanAccountId: String, transactionId: String, dueDate: String, parts: Map<String, Long>, replaces: Collection<String>): JSONObject {
        val params = JSONObject().put("loanAccountId", loanAccountId).put("dueDate", dueDate).put("action", "useStatement").put("transactionId", transactionId)
        listOf("interest", "fees", "escrow", "unclassified").forEach { params.put(it, parts[it] ?: 0L) }
        return params.put("replaces", JSONArray(replaces.sorted()))
    }

    /**
     * Review payment lines' typed cost lines as loanReshapePayment's `costs`, or null when one
     * doesn't read; blank lines are left out (A5-05: as many lines as the statement has).
     */
    fun costs(lines: List<LoanCostLine>): JSONArray? {
        val out = JSONArray()
        for (line in lines) {
            if (line.amount.isBlank()) continue
            val amount = runCatching { amountValue(line.amount) }.getOrNull()?.takeIf { it > 0 } ?: return null
            out.put(JSONObject().put("component", line.component).put("amount", amount).apply { if (line.category.isNotEmpty()) put("categoryId", line.category) })
        }
        return out
    }

    /** The next installment's state: upcoming, part paid, paid, late or waived. */
    fun installment(i: JSONObject, currency: String): String {
        val due = Money.date(i.text("dueDate"))
        val left = money(i.optLong("requiredRemaining"), currency)
        return when {
            i.text("status") == "covered" -> Words[R.string.payoff_installment_paid, due]
            i.text("status") == "skipped" -> Words[R.string.payoff_installment_waived, due]
            i.optBoolean("overdue") -> Words[R.string.payoff_installment_late, left, due]
            i.optLong("creditedRequired") > 0 -> Words[R.string.payoff_installment_part, left, due]
            else -> Words[R.string.payoff_installment_next, left, due]
        }
    }

    /**
     * What the plan has set aside and still needs (brief 07's funding), once the engine fills it, with
     * the whole they're part of: the month's transfer, extra included, which can be more than the
     * installment named before it ("$170.00 of $250.00 set aside · $80.00 still needed").
     */
    fun funding(quote: JSONObject, currency: String): String? =
        if (quote.isNull("fundingTotal")) null
        else Words[R.string.payoff_funding_of, money(quote.optLong("funded"), currency), money(quote.optLong("fundingTotal"), currency),
            money(quote.optLong("remaining"), currency)]

    /** One of brief 07's funding reservations for the loan, as a line. */
    fun reservation(r: JSONObject, currency: String): String {
        val due = Money.date(r.text("dueDate"))
        val amount = money(r.optLong("remaining"), currency)
        return when (r.text("status")) {
            "funded" -> Words[R.string.payoff_reservation_funded, due, amount]
            "short" -> Words[R.string.payoff_reservation_short, due,
                money(r.optLong("shortfall"), currency), amount]
            else -> Words[R.string.payoff_reservation_unknown, due, amount]
        }
    }

    /** The reservations that are this loan's: its installments, and its linked transfer's. */
    fun reservations(reply: JSONObject, accountId: String, plan: JSONObject?): List<JSONObject> = reply.rows("items").filter { r ->
        val key = r.optJSONObject("key") ?: return@filter false
        if (key.text("kind") == "loan") key.text("loanAccountId") == accountId
        else plan?.text("linkedScheduleId").orEmpty().let { it.isNotEmpty() && key.text("scheduleId") == it }
    }

    /**
     * The loan's late installments still to fund (brief 07's arrears): its own and its linked transfer's,
     * one line per due date, oldest first. The header calls them late; the planner lists them first.
     */
    fun arrears(reply: JSONObject, accountId: String, plan: JSONObject?): List<JSONObject> = reply.rows("arrears").filter { a ->
        a.text("loanAccountId") == accountId || plan?.text("linkedScheduleId").orEmpty().let { it.isNotEmpty() && a.text("scheduleId") == it }
    }.sortedBy { it.text("earliest") }.distinctBy { it.text("earliest") }

    /** A late installment as the header says it: "Late: $320.00 was due 12/05/2026." */
    fun late(arrears: JSONObject, currency: String): String =
        Words[R.string.payoff_installment_late, money(arrears.optLong("total"), currency), Money.date(arrears.text("earliest"))]

    /** The last day of the month after next: how far ahead the reservations are read. */
    fun reservationsThrough(today: String): String = YearMonth.parse(today.take(7)).plusMonths(2).atEndOfMonth().toString()

    /**
     * "Pay off by" when that's chosen with no date yet, as the iPhone fills it: five years from [today]
     * (365 days each), never an empty date with Save off and no word why. [today] as it's stored.
     */
    fun suggestedPayoffBy(today: String): String = runCatching { java.time.LocalDate.parse(today).plusDays(365L * 5).toString() }.getOrDefault("")

    /**
     * Whether the plan sets the money aside in the loan's payment category: the engine refuses a plan
     * that funds no category (`PlanCategory`), so a loan whose [setup] (the `loanPlanSetup` read)
     * names none saves its plan without it. While the read comes, the choice stands, as on the iPhone
     * and desktop: a Save then never turns setting aside off for a loan that has a category.
     */
    fun funds(fund: Boolean, setup: JSONObject?): Boolean = fund && (setup == null || setup.optJSONObject("category") != null)

    /** The first day "Pay off by" offers: the later of [today] and the [firstDue] date, as no payment could pay it off before them. */
    fun payoffByEarliest(today: String, firstDue: String): String = maxOf(today, firstDue)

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
    fun paymentPreview(request: JSONObject): JSONObject = JSONObject(request.toString())
        .put("accountId", request.getString("loanAccountId")).put("from", request.getString("fromAccountId"))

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

/**
 * The loan screens' day (A5-08): today's date, told again when it changes, from the register's
 * own source (SavedViews.days), as the iPhone keys its loan reads on the day and the desktop reads
 * today() on each render.
 */
internal object LoanDay {
    fun flow(clock: () -> LocalDate = LocalDate::now): Flow<String> = SavedViews.days(clock).map { it.toString() }
}

/** Today, for a loan screen: again on coming back to the app, and at midnight while it's open. */
@Composable
internal fun rememberLoanDay(clock: () -> LocalDate = LocalDate::now): String {
    var day by remember { mutableStateOf(clock().toString()) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) { LoanDay.flow(clock).collect { day = it } }
    }
    return day
}

/** The loan's quote for today (loanSummary), kept per loan, read again with the budget. */
@Composable
internal fun rememberLoanQuote(vm: BudgetViewModel, budget: JSONObject, accountId: String, on: Boolean = true): PageState<JSONObject?> {
    val today = rememberLoanDay()
    return rememberPage(vm, "loanQuote", accountId to today, budget, on) {
        if (!on) null else vm.await("loanSummary", LoanQuote.ask(accountId, today)).getOrThrow()
    }
}

/**
 * What needs a look on a loan, each with what fixes it (LoanHeader.tsx's LoanIssues): a payment that
 * came without its interest, an estimate no longer needed, a payment that may be for the next
 * installment, a transfer two payments cover, a late scheduled extra. The answers are the engine's
 * (loanRepairChoices): a missing charge waived part by part, the estimate a lender's charge
 * replaces removed, the payment that is the transfer chosen. Saved waivers show by their
 * installment with Restore. Every fix is a typed write with brief 01's review; several go as one
 * change; nothing is fixed by itself.
 */
@Composable
internal fun LoanIssues(quote: JSONObject, budget: JSONObject, vm: BudgetViewModel) {
    val toast = LocalToast.current
    val currency = budget.text("currency")
    var splitting by remember { mutableStateOf<String?>(null) }
    val repairs = remember(quote) { quote.rows("repairs") }
    val reviews = remember(quote) { quote.rows("reviews") }
    val loan = quote.text("loanAccountId")
    val today = rememberLoanDay()
    val planned = quote.text("basis") == "plan"
    val choices = rememberPage(vm, "loanRepairChoices", loan to today, budget, planned) {
        if (!planned) null else vm.await("loanRepairChoices", JSONObject().put("loanAccountId", loan).put("asOfDate", today)).getOrThrow()
    }.let { if (it.current) it.value else null }
    val waivers = choices?.rows("waivers").orEmpty()
    if (repairs.isEmpty() && reviews.isEmpty() && waivers.isEmpty()) return
    var busy by remember { mutableStateOf(false) }
    fun run(method: String, params: JSONObject, done: String) {
        if (busy) return
        busy = true
        vm.runCommand(method, params, onFailure = { busy = false }) { busy = false; toast(done, true) }
    }
    fun answer(writes: List<JSONObject>, done: String) {
        val commands = LoanQuote.commands(writes)
        if (busy || commands.isEmpty()) return
        busy = true
        vm.runCommands(commands, onFailure = { busy = false }) { busy = false; toast(done, true) }
    }
    // Flush with the sentence they answer, as the planner's Edit plan is.
    @Composable fun action(label: String, onClick: () -> Unit) = TextButton(onClick, enabled = !busy, contentPadding = PaddingValues(horizontal = 0.dp, vertical = 8.dp)) {
        Text(label, Modifier.spokenAmounts(label), color = ur.accent)
    }
    @Composable fun note(text: String) = Text(text, Modifier.spokenAmounts(text), style = MaterialTheme.typography.bodySmall, color = ur.muted)
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        if (waivers.isNotEmpty()) {
            Text(stringResource(R.string.payoff_waived_heading), style = MaterialTheme.typography.labelLarge, color = ur.text2)
            waivers.forEach { w ->
                val component = w.text("component")
                val date = Money.date(w.text("dueDate"))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    val line = stringResource(LoanQuote.waivedLine(component), money(w.optLong("amount"), currency), date)
                    Text(line, Modifier.weight(1f).spokenAmounts(line), style = MaterialTheme.typography.bodySmall, color = ur.text)
                    action(stringResource(R.string.payoff_restore)) { answer(listOfNotNull(w.optJSONObject("restore")), Words[LoanQuote.restored(component), date]) }
                }
            }
        }
        if (repairs.isNotEmpty() || reviews.isNotEmpty())
            Text(stringResource(R.string.payoff_needs_a_look), style = MaterialTheme.typography.labelLarge, color = ur.warning)
        repairs.forEach { r ->
            val said = LoanQuote.repair(r, currency)
            Text(said, Modifier.spokenAmounts(said), style = MaterialTheme.typography.bodySmall, color = ur.text)
            val due = r.text("dueDate")
            when (r.text("kind")) {
                "missingCharge" -> {
                    action(stringResource(R.string.payoff_add_estimate)) {
                        run("loanRepairCharge", JSONObject().put("loanAccountId", loan).put("dueDate", due).put("action", "addEstimate"), Words[R.string.payoff_added_estimate])
                    }
                    choices?.rows("missing")?.firstOrNull { it.text("dueDate") == due }?.let { m ->
                        val date = Money.date(due)
                        m.rows("components").forEach { c ->
                            val component = c.text("component")
                            action(stringResource(LoanQuote.waivePart(component), money(c.optLong("amount"), currency))) {
                                answer(c.rows("waive"), Words[LoanQuote.waivedPart(component), date])
                            }
                        }
                        val all = m.rows("waiveAll")
                        if (all.isNotEmpty()) action(stringResource(R.string.payoff_waive_all)) { answer(all, Words[R.string.payoff_waived_all, date]) }
                    }
                }
                "unneededCharge" -> action(stringResource(R.string.payoff_remove_estimate)) {
                    run("loanRepairCharge", JSONObject().put("loanAccountId", loan).put("dueDate", due).put("action", "delete")
                        .put("transactionId", r.text("transactionId")), Words[R.string.payoff_removed_estimate])
                }
                "chargeOverlap" -> choices?.rows("overlaps")?.firstOrNull { it.text("dueDate") == due && it.text("component") == r.text("component") }?.let { o ->
                    val component = o.text("component")
                    o.rows("charges").forEach { c ->
                        val amount = money(c.optLong("amount"), currency)
                        val date = Money.date(c.text("date"))
                        note(stringResource(LoanQuote.overlap(component, generated = c.text("source") == "generated"), amount, date))
                        c.optJSONObject("remove")?.let { w -> action(stringResource(R.string.payoff_remove_estimate)) { answer(listOf(w), Words[R.string.payoff_removed_estimate]) } }
                        if (c.optBoolean("reassign")) action(stringResource(R.string.payoff_move_installment)) { splitting = c.text("transactionId") }
                    }
                }
                "competingCoverage" -> choices?.rows("coverage")?.firstOrNull { it.text("scheduleId") == r.text("scheduleId") && it.text("scheduledDate") == r.text("scheduledDate") }?.let { c ->
                    note(stringResource(R.string.payoff_which_transfer, money(c.optLong("amount"), currency), Money.date(c.text("scheduledDate"))))
                    c.rows("payments").forEach { p ->
                        val date = Money.date(p.text("date"))
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            val line = stringResource(R.string.payoff_amount_on, money(p.optLong("amount"), currency), date)
                            Text(line, Modifier.weight(1f).spokenAmounts(line), style = MaterialTheme.typography.bodySmall, color = ur.text)
                            action(stringResource(R.string.payoff_is_transfer)) { answer(listOfNotNull(p.optJSONObject("keep")), Words[R.string.payoff_kept_transfer, date]) }
                        }
                    }
                }
            }
        }
        reviews.forEach { r ->
            Text(LoanQuote.review(r), style = MaterialTheme.typography.bodySmall, color = ur.text)
            when (r.text("kind")) {
                "nextInstallment" -> {
                    val date = Money.date(r.text("dueDate"))
                    action(stringResource(R.string.payoff_keep_next, date)) {
                        run("loanRematch", JSONObject().put("transactionId", r.text("transactionId")).put("loanAccountId", loan).put("match", r.text("dueDate")),
                            Words[R.string.payoff_kept_next, date])
                    }
                    action(stringResource(R.string.payoff_count_principal)) {
                        run("loanRematch", JSONObject().put("transactionId", r.text("transactionId")).put("loanAccountId", loan).put("match", "principal"),
                            Words[R.string.payoff_counted_principal])
                    }
                }
                "lateScheduledExtra" -> choices?.rows("lateExtras")?.firstOrNull { it.text("transactionId") == r.text("transactionId") && it.text("dueDate") == r.text("dueDate") }?.let { l ->
                    val amount = money(l.optLong("extra"), currency)
                    action(stringResource(R.string.payoff_keep_late_principal, amount)) { answer(listOfNotNull(l.optJSONObject("principal")), Words[R.string.payoff_kept_late_principal, amount]) }
                    l.optJSONObject("next")?.let { w ->
                        val date = Money.date(l.text("nextDueDate"))
                        action(stringResource(R.string.payoff_keep_next, date)) { answer(listOf(w), Words[R.string.payoff_counted_late_next, amount, date]) }
                    }
                }
                // 04's lender's row and 05's charge that says no month: the person splits it.
                "unknownCharge" -> action(stringResource(R.string.payoff_split_statement)) { splitting = r.text("transactionId") }
                // A payment stood in for the plan's scheduled transfer, or the transfer went too.
                // One under the other: side by side, the second wraps on a phone.
                "openOccurrence" -> Column {
                    action(stringResource(R.string.payoff_enter_transfer)) {
                        run("loanPostResidual", JSONObject().put("scheduleId", r.text("scheduleId")).put("scheduledDate", r.text("scheduledDate"))
                            .put("date", today).put("asOfDate", today), Words[R.string.payoff_entered_transfer])
                    }
                    action(stringResource(R.string.payoff_skip_transfer)) {
                        run("applySchedules", JSONObject().put("through", r.text("scheduledDate")).put("selected", r.text("scheduleId")).put("skip", true),
                            Words[R.string.payoff_skipped_transfer, Money.date(r.text("scheduledDate"))])
                    }
                }
            }
        }
    }
    splitting?.let { id -> LoanStatementSheet(id, loan, budget, vm) { splitting = null } }
}

/**
 * Removing a planned loan's estimated charge from the register (LoanReshape.tsx's
 * LoanEstimateRemove): the engine says what it takes (loanRepairChoices' `estimate`). An estimate
 * for a paid installment goes with a waiver, so the loan doesn't count the charge again; one
 * another charge or a waiver covers goes as it is. Saving is one loanRepairCharge delete with
 * brief 01's review; [removed] runs after (an editor showing the row closes too).
 */
@Composable
internal fun LoanEstimateSheet(transactionId: String, loanAccountId: String, budget: JSONObject, vm: BudgetViewModel, removed: () -> Unit = {}, close: () -> Unit) {
    val toast = LocalToast.current
    val currency = budget.text("currency")
    val today = rememberLoanDay()
    val page = rememberPage(vm, "loanEstimate", transactionId to today, budget) {
        vm.await("loanRepairChoices", JSONObject().put("loanAccountId", loanAccountId).put("asOfDate", today).put("transactionId", transactionId)).getOrThrow()
    }
    val e = page.value?.optJSONObject("estimate")
    var busy by remember { mutableStateOf(false) }
    fun remove() {
        val estimate = e ?: return
        val write = estimate.optJSONObject("remove") ?: return
        if (busy) return
        busy = true
        val done = if (estimate.optBoolean("required")) Words[LoanQuote.removedWaived(estimate.text("component")), Money.date(estimate.text("dueDate"))]
            else Words[R.string.payoff_removed_estimate]
        vm.runCommands(LoanQuote.commands(listOf(write)), onFailure = { busy = false }) { busy = false; toast(done, true); close(); removed() }
    }
    FormDialog(stringResource(R.string.payoff_remove_the_estimate), close,
        confirm = stringResource(if (e?.optBoolean("required") == true) R.string.payoff_waive_remove else R.string.payoff_remove_estimate),
        onConfirm = ::remove, enabled = e != null && !busy) {
        if (e != null) {
            val component = e.text("component")
            val estimate = stringResource(LoanQuote.estimate(component), money(e.optLong("amount"), currency), Money.date(e.text("dueDate")))
            Text(estimate, Modifier.spokenAmounts(estimate), style = MaterialTheme.typography.bodyMedium, color = ur.text)
            Text(stringResource(if (e.optBoolean("required")) LoanQuote.estimateWaives(component) else R.string.payoff_estimate_covered),
                style = MaterialTheme.typography.bodySmall, color = ur.text2)
        }
        FormError(page.error)
    }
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
    val today = rememberLoanDay()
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
        val params = LoanQuote.statementParams(loanAccountId, transactionId, s.text("dueDate"), keys.associateWith { a.optLong(it) }, chosen)
        vm.runCommand("loanRepairCharge", params, onFailure = { busy = false }) {
            toast(Words[R.string.payoff_saved_statement, Money.date(s.text("dueDate"))], true); close()
        }
    }
    FormDialog(stringResource(R.string.payoff_split_title), rememberLeave(changed(due, parts.toMap(), replaces), close), onConfirm = ::save, enabled = preview != null && !busy) {
        if (setup != null) {
            val intro = stringResource(R.string.payoff_statement_intro, money(setup.optLong("amount"), currency), Money.date(setup.text("date")))
            Text(intro, Modifier.spokenAmounts(intro), style = MaterialTheme.typography.bodyMedium, color = ur.text)
            val dates = setup.optJSONArray("dueDates")?.let { a -> (0 until a.length()).map { a.optString(it) } }.orEmpty()
            Choice(stringResource(R.string.payoff_installment), setup.text("dueDate"), dates.map { it to Words[R.string.payoff_due_on, Money.date(it)] }) { due = it; replaces = null }
            val labels = mapOf("interest" to R.string.loan_interest, "fees" to R.string.loan_fee_fees, "escrow" to R.string.loan_fee_escrow, "unclassified" to R.string.payoff_other_charges)
            keys.forEach { k -> Field(parts[k].orEmpty(), { parts[k] = it }, stringResource(labels.getValue(k)), numeric = true, ltr = true) }
            if (values == null) FormError(stringResource(R.string.loan_amounts_format))
            else if (total != setup.optLong("amount")) stringResource(R.string.payoff_parts_total, money(total, currency), money(setup.optLong("amount"), currency)).let {
                Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodySmall, color = ur.muted)
            }
            if (estimates.isNotEmpty()) {
                Text(stringResource(R.string.payoff_reshape_replaces), style = MaterialTheme.typography.labelLarge, color = ur.text2)
                estimates.forEach { e ->
                    val id = e.text("transactionId")
                    CheckRow(stringResource(R.string.payoff_estimated_on, money(e.optLong("total"), currency), Money.date(e.text("date"))), id in chosen, { on ->
                        replaces = if (on) chosen + id else chosen - id
                    })
                }
            }
            if (preview != null) stringResource(R.string.payoff_reshape_owed, money(maxOf(0L, preview.optLong("owedBefore")), currency),
                money(maxOf(0L, preview.optLong("owedAfter")), currency)).let {
                Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodyMedium, color = ur.text, fontWeight = FontWeight.Medium)
            }
            FormError(previewPage.error)
        }
        FormError(setupPage.error)
    }
}

/** One interest or fee line typed on Review payment lines: its charge type, amount and category. */
internal data class LoanCostLine(val component: String = "interest", val amount: String = "", val category: String = "")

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
    val today = rememberLoanDay()
    val setupPage = rememberPage(vm, "loanPlanSetup", accountId to today, budget) { vm.await("loanPlanSetup", LoanQuote.ask(accountId, today)).getOrThrow() }
    val setup = setupPage.value
    var ready by remember { mutableStateOf(false) }
    var firstDue by remember { mutableStateOf(saved?.text("firstDueDate").orEmpty()) }
    var mode by remember { mutableStateOf(seed.mode ?: saved?.text("mode")?.ifEmpty { null } ?: "required") }
    var monthlyText by remember { mutableStateOf(amountText(seed.acceptedMonthly ?: saved?.optLong("acceptedMonthly") ?: 0L)) }
    // Paying it off by a date starts with one, five years ahead, as the iPhone's does.
    var by by remember { mutableStateOf((seed.payoffBy ?: saved?.text("payoffBy").orEmpty()).ifEmpty { if (mode == "deadline") LoanQuote.suggestedPayoffBy(today) else "" }) }
    var fund by remember { mutableStateOf(saved?.optBoolean("fundFromCategory", true) ?: true) }
    var source by remember { mutableStateOf(saved?.text("sourceAccountId").orEmpty()) }
    var transfer by remember { mutableStateOf(saved?.text("linkedScheduleId")?.ifEmpty { null } ?: "none") }
    var transferDate by remember { mutableStateOf(saved?.text("firstScheduleDate").orEmpty()) }
    // Each tick is for a change exactly as shown (its JSON), so one that changes needs a new tick;
    // a sync or a widget's edit meanwhile leaves the others ticked.
    var confirmed by remember(accountId, fund) { mutableStateOf(setOf<String>()) }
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
        LoanQuote.draft(saved, firstDue, dueDay, mode, monthly, by.takeIf { mode == "deadline" }, LoanQuote.funds(fund, setup), source.ifEmpty { null }, linked?.text("id"),
            if (transfer == "new") transferDate.ifEmpty { null } else linked?.text("nextDate")?.ifEmpty { null })
    }
    val draftText = draft?.toString()
    val changes = rememberPage(vm, "loanPlanChanges", Triple(accountId, draftText, today), budget, draftText) {
        if (draftText == null) null else {
            delay(150)
            val plan = JSONObject(draftText)
            val funding = vm.await("loanPlanSetup", LoanQuote.ask(accountId, today, JSONObject().put("plan", plan))).getOrThrow()
            val preview = vm.await("loanSchedule", LoanQuote.ask(accountId, today, JSONObject().put("plan", plan))).getOrThrow()
            funding to preview
        }
    }
    // Save and its check go by the reads of the plan exactly as it stands; while the next ones come
    // (each figure or date typed), the form shows the last ones, so it doesn't jump as it's typed in.
    val current = changes.value.takeIf { changes.current && changes.error == null }
    val shown = changes.value.takeIf { changes.error == null }
    val funding = current?.first?.rows("funding").orEmpty()
    val shownFunding = shown?.first?.rows("funding").orEmpty()
    val preview = shown?.second
    val unconfirmed = funding.filter { it.toString() !in confirmed }
    val lateTransfer = transfer == "new" && transferDate.isNotEmpty() && firstDue.isNotEmpty() && transferDate > firstDue
    val savedSchedule = saved?.text("linkedScheduleId")?.ifEmpty { null }?.let { budget.row("schedules", it) }

    fun save() {
        if (busy) return
        val plan = draft ?: run { error = Words[R.string.payoff_choose_date_amount]; return }
        if (current == null || unconfirmed.isNotEmpty()) { error = Words[R.string.payoff_review_categories_first]; return }
        if (transfer == "new" && transferDate.isEmpty()) { error = Words[R.string.payoff_choose_transfer_date]; return }
        busy = true; error = null
        vm.runCommand("loanSavePlan", LoanQuote.saveParams(accountId, plan, funding, if (transfer == "new") scheduleId to transferDate else null), onFailure = { busy = false }) {
            toast(Words[R.string.payoff_saved_plan, name], true); close()
        }
    }
    // What the engine suggested as it opened isn't something typed.
    val edited = key(ready) { changed(firstDue, mode, monthlyText, by, fund, source, transfer, transferDate) }
    var removing by remember { mutableStateOf(false) }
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

    FormDialog(stringResource(if (saved == null) R.string.payoff_set_up_plan else R.string.target_edit_plan), rememberLeave(edited, close), stringResource(R.string.payoff_save_plan),
        onConfirm = ::save, enabled = draft != null && current != null && !busy) {
        DateField(firstDue, { firstDue = it }, stringResource(R.string.payoff_first_due_date))
        if (suggestion != null && suggestion.optBoolean("approximate") && suggestion.text("firstDueDate") == firstDue)
            Text(stringResource(when (suggestion.text("basis")) {
                "schedule" -> R.string.payoff_suggested_schedule
                "lastPayment" -> R.string.payoff_suggested_last_payment
                else -> R.string.payoff_check_first_due
            }), style = MaterialTheme.typography.bodySmall, color = ur.muted)
        Choice(stringResource(R.string.payoff_pay), mode, listOf("required" to stringResource(R.string.payoff_mode_required, money(required, currency)),
            "monthly" to stringResource(R.string.payoff_mode_monthly), "deadline" to stringResource(R.string.payoff_mode_deadline))) {
            mode = it
            if (it == "deadline" && by.isEmpty()) by = LoanQuote.suggestedPayoffBy(today)
        }
        // The saved plan's monthly payment (or the loan's) is a figure of the budget's: masked until it's shown.
        if (mode == "monthly") PrivateAmountField(monthlyText, { monthlyText = it }, stringResource(R.string.payoff_each_month, currency))
        if (mode == "monthly" && monthly == null) FormError(stringResource(R.string.loan_amounts_format))
        // Not before today or the first due date: no payment could pay it off then.
        if (mode == "deadline") DateField(by, { by = it }, stringResource(R.string.loan_pay_off_by), earliest = LoanQuote.payoffByEarliest(today, firstDue))
        // Offered only for a loan with a payment category: there's nowhere to set it aside without one.
        val category = setup?.optJSONObject("category")
        if (category != null) CheckRow(stringResource(R.string.payoff_fund_in, category.text("name")), fund, { fund = it })
        shownFunding.forEach { change ->
            val categoryName = change.text("categoryName")
            val loans = change.rows("members").joinToString(", ") { it.text("name") }
            val first = if (change.optJSONArray("after")?.length() ?: 0 > 0) stringResource(R.string.payoff_funding_becomes, categoryName, loans)
                else stringResource(R.string.payoff_funding_stops, categoryName)
            val replaces = when {
                change.optLong("replacesTarget") > 0 -> " " + stringResource(R.string.payoff_replaces_target, money(change.optLong("replacesTarget"), currency))
                change.text("replacesGoal").isNotEmpty() -> " " + stringResource(R.string.payoff_replaces_goal)
                else -> ""
            }
            Text(first + replaces, Modifier.spokenAmounts(first + replaces), style = MaterialTheme.typography.bodyMedium, color = ur.text)
            val reviewed = change.toString()
            CheckRow(stringResource(R.string.payoff_change_category, categoryName), reviewed in confirmed, { on ->
                confirmed = if (on) confirmed + reviewed else confirmed - reviewed
            })
        }
        Choice(stringResource(R.string.payoff_pay_from), source, listOf("" to stringResource(R.string.payoff_choose_each_time)) +
            setup?.rows("sources").orEmpty().map { it.text("accountId") to it.text("name") }) {
            source = it
            if (it.isEmpty() && transfer == "new") transfer = "none"
        }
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
            val said = when {
                quote == null -> if (changes.error != null) changes.error else "…"
                quote.text("unavailable").isNotEmpty() -> LoanQuote.unavailable(quote.text("unavailable"))
                e == null -> "—"
                else -> Words.count(R.plurals.payoff_preview, e.optLong("paymentsLeft"), monthLabel(e.text("payoffDate").take(7)),
                    money(e.optLong("lastAmount"), currency), money(e.optLong("remainingInterest"), currency)) +
                    (if (e.has("solvedMonthly")) " " + stringResource(R.string.payoff_takes_monthly, money(e.optLong("regularMonthly"), currency)) else "")
            }
            Text(said, Modifier.spokenAmounts(said), style = MaterialTheme.typography.bodyMedium, color = ur.text, fontWeight = FontWeight.Medium)
        }
        if (savedSchedule != null) {
            val paused = savedSchedule.optBoolean("paused")
            Text(stringResource(if (paused) R.string.payoff_transfer_paused else R.string.payoff_transfer_on), style = MaterialTheme.typography.bodySmall, color = ur.muted)
            SecondaryButton(stringResource(if (paused) R.string.payoff_resume_transfers else R.string.payoff_pause_transfers), { pause(paused) }, Modifier.fillMaxWidth(), enabled = !busy)
        }
        // Red, and asked first, as removing elsewhere is.
        if (saved != null) SecondaryButton(stringResource(R.string.payoff_remove_plan), { removing = true }, Modifier.fillMaxWidth(), enabled = !busy, icon = Icons.Outlined.Delete, color = ur.negative)
        FormError(error ?: setupPage.error)
    }
    if (removing) AlertDialog(onDismissRequest = { removing = false }, containerColor = ur.surface,
        title = { Text(stringResource(R.string.payoff_remove_plan_title)) }, text = { Text(stringResource(R.string.payoff_remove_plan_message)) },
        confirmButton = { TextButton({ removing = false; remove() }) { Text(stringResource(R.string.payoff_remove_plan), color = ur.negative) } },
        dismissButton = { TextButton({ removing = false }) { Text(stringResource(R.string.common_cancel)) } })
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
    val blank = limitText.isBlank()
    val limit = if (blank) 0L else runCatching { maxOf(0L, amountValue(limitText)) }.getOrNull()
    val today = rememberLoanDay()
    val page = rememberPage(vm, "loanCompare", listOf(limit, blank, strategy, today), budget) {
        if (limit == null) null else {
            delay(150)
            suspend fun ask(amount: Long) = vm.await("loanCompare", JSONObject().put("asOfDate", today).put("limit", amount).put("strategy", strategy)).getOrThrow()
            // Without an amount, compared at the minimums together: it opens with every debt's payoff and
            // interest, and an amount typed shows what more does.
            val first = ask(limit)
            if (blank && first.text("unavailable") == "short" && first.optLong("required") > 0) ask(first.optLong("required")) else first
        }
    }
    val c = page.value
    FormDialog(stringResource(R.string.payoff_compare_debts), close, onConfirm = null) {
        Field(limitText, { limitText = it }, stringResource(R.string.payoff_compare_limit, currency), numeric = true, ltr = true)
        if (limit == null) FormError(stringResource(R.string.loan_amounts_format))
        Choice(stringResource(R.string.payoff_pay_extra_to), strategy, listOf("highestRate" to stringResource(R.string.payoff_highest_rate),
            "smallestBalance" to stringResource(R.string.payoff_smallest_balance))) { strategy = it }
        if (c != null) {
            val said = when (c.text("unavailable")) {
                "short" -> stringResource(R.string.payoff_compare_short, money(c.optLong("required"), currency))
                "never" -> stringResource(R.string.payoff_compare_never)
                "tooLong" -> stringResource(R.string.payoff_compare_too_long)
                "noDebts" -> stringResource(R.string.payoff_compare_no_debts)
                else -> if (blank) stringResource(R.string.payoff_compare_minimums, money(c.optLong("required"), currency))
                    else stringResource(R.string.payoff_compare_extra, money(c.optLong("extra"), currency))
            }
            Text(said, Modifier.spokenAmounts(said), style = MaterialTheme.typography.bodySmall, color = ur.muted)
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
                ListRow(stringResource(R.string.loan_interest), value = money(totals.optLong("interest"), currency), divider = !c.isNull("interestSaved"))
                if (!c.isNull("interestSaved")) ListRow(stringResource(R.string.loan_interest_saved), value = money(c.optLong("interestSaved"), currency), valueColor = ur.positive)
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
    val today = rememberLoanDay()
    val base = remember(transactionId, loanAccountId, today) { JSONObject().put("loanAccountId", loanAccountId).put("transactionId", transactionId).put("asOfDate", today) }
    val setupPage = rememberPage(vm, "loanReshape", Triple(transactionId, loanAccountId, today), budget) { vm.await("loanReshapeSetup", base).getOrThrow() }
    val setup = setupPage.value?.takeIf { setupPage.current }
    val chargeId = remember { "loan-statement-${UUID.randomUUID()}" }
    val lines = remember { mutableStateListOf(LoanCostLine()) }
    var picking by remember { mutableStateOf<Int?>(null) }
    var replaces by remember { mutableStateOf<Set<String>?>(null) }
    var busy by remember { mutableStateOf(false) }
    val estimates = remember(setup) { setup?.rows("estimates").orEmpty() }
    val chosen = replaces ?: estimates.map { it.text("transactionId") }.toSet()
    val costs = LoanQuote.costs(lines)
    val answers: JSONObject? = when {
        setup == null -> null
        setup.text("shape") == "collapse" -> JSONObject().put("chargeId", chargeId)
        costs == null || costs.length() == 0 -> null
        else -> JSONObject().put("costs", costs).put("replaces", JSONArray(chosen.sorted()))
    }
    val answersText = answers?.toString()
    val previewPage = rememberPage(vm, "loanReshapePreview", listOf(transactionId, loanAccountId, today, answersText), budget, answersText) {
        if (answersText == null) null else {
            delay(150)
            val ask = base.copyJson()
            JSONObject(answersText).let { a -> a.keys().forEach { ask.put(it, a.get(it)) } }
            vm.await("loanReshapeSetup", ask).getOrThrow()
        }
    }
    val preview = previewPage.value?.takeIf { previewPage.current }?.optJSONObject("preview")
    val categoryNames = remember(budget) { budget.rows("categories").associate { it.text("id") to it.text("name") } }
    fun save() {
        val shape = setup?.text("shape") ?: return
        val a = answers ?: return
        if (busy || preview == null) return
        busy = true
        val params = JSONObject().put("transactionId", transactionId).put("loanAccountId", loanAccountId).put("shape", shape)
        a.keys().forEach { params.put(it, a.get(it)) }
        vm.runCommand("loanReshapePayment", params, onFailure = { busy = false }) {
            toast(Words[if (shape == "split") R.string.payoff_reshaped_split else R.string.payoff_reshaped_collapse], true); close()
        }
    }
    FormDialog(stringResource(R.string.payoff_review_lines), rememberLeave(changed(lines.toList(), replaces), close), onConfirm = ::save, enabled = preview != null && !busy) {
        if (setup != null) {
            val intro = stringResource(R.string.payoff_reshape_intro, money(setup.optLong("gross"), currency), Money.date(setup.text("dueDate")))
            Text(intro, Modifier.spokenAmounts(intro), style = MaterialTheme.typography.bodyMedium, color = ur.text)
            if (setup.text("shape") == "split") {
                Text(stringResource(R.string.payoff_reshape_lines), style = MaterialTheme.typography.labelLarge, color = ur.text2)
                val types = listOf("interest" to stringResource(R.string.loan_interest), "fees" to stringResource(R.string.loan_fee_fees),
                    "escrow" to stringResource(R.string.loan_fee_escrow), "unclassified" to stringResource(R.string.payoff_other_charges))
                lines.forEachIndexed { i, line ->
                    Choice(stringResource(R.string.payoff_charge_type), line.component, types) { lines[i] = line.copy(component = it) }
                    Field(line.amount, { lines[i] = lines[i].copy(amount = it) }, stringResource(R.string.payoff_charge_amount, currency), numeric = true, ltr = true)
                    PickerField(stringResource(R.string.category_label), categoryNames[line.category], stringResource(R.string.payoff_payment_category_hint), { picking = i },
                        onClear = { lines[i] = lines[i].copy(category = "") })
                    if (lines.size > 1) TextButton({ lines.removeAt(i) }, enabled = !busy) { Text(stringResource(R.string.payoff_remove_line), color = ur.accent) }
                }
                if (costs == null) FormError(stringResource(R.string.loan_amounts_format))
                TextButton({ lines.add(LoanCostLine()) }, enabled = !busy) { Text(stringResource(R.string.payoff_add_line), color = ur.accent) }
                if (estimates.isNotEmpty()) {
                    Text(stringResource(R.string.payoff_reshape_replaces), style = MaterialTheme.typography.labelLarge, color = ur.text2)
                    estimates.forEach { e ->
                        val id = e.text("transactionId")
                        CheckRow(stringResource(R.string.payoff_estimated_on, money(e.optLong("total"), currency), Money.date(e.text("date"))), id in chosen, { on ->
                            replaces = if (on) chosen + id else chosen - id
                        })
                    }
                }
            } else {
                val collapse = Words.count(R.plurals.payoff_reshape_collapse, setup.rows("costLines").size.toLong(), money(setup.optLong("costTotal"), currency))
                Text(collapse, Modifier.spokenAmounts(collapse), style = MaterialTheme.typography.bodyMedium, color = ur.text)
            }
            if (preview != null) {
                val removed = preview.optJSONObject("section")?.rows("transactions")?.count { it.isNull("after") } ?: 0
                val owed = stringResource(R.string.payoff_reshape_owed, money(maxOf(0L, preview.optLong("owedBefore")), currency), money(maxOf(0L, preview.optLong("owedAfter")), currency)) +
                    (if (removed > 0) " " + Words.count(R.plurals.payoff_reshape_removed, removed.toLong()) else "")
                Text(owed, Modifier.spokenAmounts(owed), style = MaterialTheme.typography.bodyMedium, color = ur.text, fontWeight = FontWeight.Medium)
            }
            FormError(previewPage.error)
        }
        FormError(setupPage.error)
    }
    picking?.let { i ->
        CategoryPickerSheet(budget, summary, today.take(7), lines.getOrNull(i)?.category.orEmpty(), stringResource(R.string.payoff_charge_category), includePayment = false,
            onPick = { picked -> if (i < lines.size) lines[i] = lines[i].copy(category = picked); picking = null }) { picking = null }
    }
}
