package app.urbudget.nativeapp.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.AccountTypes
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.LegendItem
import app.urbudget.nativeapp.LineSeries
import app.urbudget.nativeapp.LinesModel
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.ReportColors
import app.urbudget.nativeapp.Words
import app.urbudget.nativeapp.compactMoney
import app.urbudget.nativeapp.linesModel
import app.urbudget.nativeapp.monthXTick
import app.urbudget.nativeapp.plainTick
import app.urbudget.nativeapp.rateIn
import app.urbudget.nativeapp.rateText
import app.urbudget.nativeapp.span
import kotlinx.coroutines.delay
import org.json.JSONObject
import java.time.LocalDate

/** A typed planner amount: blank is 0, null when it doesn't read. */
private fun plannerAmount(text: String): Long? = if (text.isBlank()) 0L else runCatching { maxOf(0L, amountValue(text)) }.getOrNull()

private data class CompareRow(val label: String, val current: String, val changed: String?)
private data class PaymentLine(val key: String, val date: String, val payment: String, val detail: String)
/** A year of the payment schedule, one card. */
private data class ScheduleYear(val year: String, val lines: List<PaymentLine>)

/** The planner's figures, formatted away from composition. */
private data class PlanView(val rows: List<CompareRow>, val savings: List<Pair<String, String>>, val chart: LinesModel?, val legend: List<LegendItem>,
                            val years: List<ScheduleYear>, val payments: Int, val scheduleTitle: String)

/** The balance after each payment, the current plan against the changes, from today's (LoanPlanner.tsx's PayoffChart). */
private fun payoffChart(owed: Long, start: Long, base: JSONObject, then: JSONObject?, currency: String): LinesModel? {
    val longest = listOfNotNull(base, then).maxBy { it.rows("schedule").size }
    val dates = longest.rows("schedule").map { it.text("date") }
    if (dates.isEmpty()) return null
    // The first point is now; then one per payment, keyed by its date.
    val keys = listOf("now") + dates
    fun values(p: JSONObject, from: Long): List<Double?> {
        val schedule = p.rows("schedule")
        return keys.indices.map { i -> if (i == 0) from.toDouble() else schedule.getOrNull(i - 1)?.optLong("balance")?.toDouble() }
    }
    val series = listOfNotNull(LineSeries("current", Words[R.string.loan_current_plan], ReportColors.OTHER, values(base, owed), dashed = then != null),
        then?.let { LineSeries("changed", Words[R.string.loan_with_changes], 0, values(it, start)) })
    // Every month's name when there are few, else each new year.
    val many = keys.size > 25
    val unit = Money.exact(0, currency).takeIf { text -> text.any { !it.isDigit() && it !in ".,' - " } }?.let { currency }
    // A plan ahead has no month under way.
    return linesModel(Words[R.string.loan_chart_label], keys, series, { Money.format(Math.round(it), currency) }, { compactMoney(it) }, unit, current = null,
        xTick = { key, _ ->
            when {
                key == "now" -> plainTick(Words[R.string.loan_now])
                many -> if (key.substring(5, 7) == "01") plainTick(key.take(4)) else null
                else -> monthXTick(key.take(7))
            }
        }, title = { key -> if (key == "now") Words[R.string.report_today] else Money.date(key) }, wash = then == null)
        // Both lines end at nothing owed: the readout above the chart says what each point is.
        .let { it.copy(endLabels = it.series.map { null }) }
}

private fun buildView(base: JSONObject, then: JSONObject?, changed: Boolean, paidNow: Boolean, owed: Long, left: Long, fees: Long, feeLabel: String, currency: String): PlanView {
    fun payoff(p: JSONObject) = monthLabel(p.text("payoffDate").take(7))
    // Each plan's figures; the total includes what's owed now (a one-off payment is part of it).
    val rows = buildList {
        fun row(label: String, value: (JSONObject) -> String) = add(CompareRow(label, value(base), if (!changed) null else then?.let(value) ?: if (paidNow) "—" else ""))
        row(Words[R.string.loan_paid_off]) { payoff(it) }
        row(Words[R.string.loan_time_left]) { span(it.optInt("months")) }
        row(Words[R.string.loan_interest]) { money(it.optLong("totalInterest"), currency) }
        if (fees > 0) row(feeLabel) { money(it.optLong("totalFees"), currency) }
        row(Words[R.string.loan_total_cost]) { money(owed + it.optLong("totalInterest") + it.optLong("totalFees"), currency) }
    }
    val savings = if (changed && (then != null || paidNow)) listOf(
        Words[R.string.loan_interest_saved] to money(base.optLong("totalInterest") - (then?.optLong("totalInterest") ?: 0L), currency),
        Words[R.string.loan_time_saved] to span(base.optInt("months") - (then?.optInt("months") ?: 0)),
        Words[R.string.loan_paid_off] to if (paidNow || then == null) Words[R.string.loan_now] else payoff(then)) else emptyList()
    val legend = if (then == null) emptyList() else listOf(LegendItem(Words[R.string.loan_current_plan], ReportColors.OTHER, line = true, dashed = true),
        LegendItem(Words[R.string.loan_with_changes], 0, line = true))
    val shown = (then ?: base).rows("schedule")
    val years = shown.mapIndexed { index, r ->
        r.text("date").take(4) to PaymentLine("$index:${r.text("date")}", Money.date(r.text("date")), money(r.optLong("payment"), currency),
            Words[R.string.loan_schedule_line, money(r.optLong("interest"), currency), feeLabel, money(r.optLong("fees"), currency), money(r.optLong("principal"), currency), money(r.optLong("balance"), currency)])
    }.groupBy({ it.first }, { it.second }).map { (year, lines) -> ScheduleYear(year, lines) }
    return PlanView(rows, savings, payoffChart(owed, left, base, then, currency), legend, years, shown.size,
        Words.count(if (then != null) R.plurals.loan_schedule_title_changes else R.plurals.loan_schedule_title, shown.size.toLong()))
}

/**
 * Trying out ways to pay a loan off sooner (LoanPlanner.tsx): more each month, a one-off payment
 * now, or the payment that clears it by a date. A what-if: it never changes the budget; "Use as my
 * plan" opens the payoff plan with it, for the person to save (brief 06). Every figure is the
 * engine's loanSchedule for today: the saved plan (or the loan's details from next month) and the
 * scenario beside it, never worked out here.
 */
@Composable
internal fun LoanPlannerSheet(account: JSONObject, terms: JSONObject, budget: JSONObject, summary: JSONObject?, vm: BudgetViewModel,
                              setup: ((LoanPlanSeed) -> Unit)? = null, compare: (() -> Unit)? = null, close: () -> Unit) {
    val currency = budget.text("currency")
    val accountId = account.text("id")
    val today = rememberLoanDay()
    val balance = remember(summary, accountId) { summary?.rows("accounts")?.firstOrNull { it.text("id") == accountId }?.optLong("balance") } ?: account.optLong("openingBalance")
    val saved = remember(budget, accountId) { LoanQuote.plan(budget, accountId) }
    var extraText by remember { mutableStateOf("") }
    var oneOffText by remember { mutableStateOf("") }
    var by by remember { mutableStateOf("") }
    var showAll by remember { mutableStateOf(false) }
    val extra = plannerAmount(extraText)
    val oneOff = plannerAmount(oneOffText)
    val basePage = rememberPage(vm, "loanSchedule", accountId to today, budget) { vm.await("loanSchedule", LoanQuote.ask(accountId, today)).getOrThrow() }
    val quote = basePage.value?.optJSONObject("quote")
    val owed = maxOf(0L, LoanQuote.owed(quote, balance))
    val regular = LoanQuote.payment(quote, terms, saved)
    val changed = (extra ?: 0L) > 0 || (oneOff ?: 0L) > 0 || by.isNotBlank()
    // A date asks the engine for the payment that clears it by then; otherwise more each month.
    val scenario = if (!changed || extra == null || oneOff == null) null
        else if (by.isNotBlank()) JSONObject().put("payoffBy", by).put("lump", oneOff).toString()
        else JSONObject().put("acceptedMonthly", regular + extra).put("lump", oneOff).toString()
    val triedPage = rememberPage(vm, "loanScenario", accountId to scenario, budget, scenario) {
        if (scenario == null) null else {
            delay(200)
            vm.await("loanSchedule", LoanQuote.ask(accountId, today, JSONObject().put("scenario", JSONObject(scenario)))).getOrThrow()
        }
    }
    val tried = if (scenario != null && triedPage.current) triedPage.value else null
    val triedQuote = tried?.optJSONObject("quote")
    val now = basePage.value?.optJSONObject("current")
    val then = tried?.optJSONObject("projected")
    val solved = if (by.isNotBlank()) triedQuote?.optJSONObject("estimate")?.takeIf { it.has("solvedMonthly") }?.optLong("solvedMonthly") else null
    val funding = rememberPage(vm, "loanReservations", accountId to today, budget) {
        val reply = vm.await("fundingReservations", JSONObject().put("asOfDate", today).put("through", LoanQuote.reservationsThrough(today))).getOrThrow()
        LoanQuote.arrears(reply, accountId, saved) to LoanQuote.reservations(reply, accountId, saved)
    }.value
    val late = funding?.first.orEmpty()
    val reservations = funding?.second.orEmpty()
    val mortgage = AccountTypes.infer(account, balance) == "mortgage"
    val feeLabel = stringResource(if (mortgage) R.string.loan_fee_escrow else R.string.loan_fee_fees)
    val fees = terms.optLong("monthlyFees")
    val language = languageKey()
    // Its figures follow Hide amounts: a view worked out under the other setting is never shown.
    val hidden = AmountPrivacy.hidden
    val view = rememberPrepared(now, then, changed, owed, language, hidden) {
        now?.let { hidden to buildView(it, then, changed, false, owed, owed, fees, feeLabel, currency) }
    }?.takeIf { it.first == hidden }?.second
    val waiting = basePage.loading || scenario != null && triedPage.loading
    // What the what-if becomes as a plan: more each month, or paid off by a date.
    val seed = when {
        by.isNotBlank() -> LoanPlanSeed(mode = "deadline", payoffBy = by)
        (extra ?: 0L) > 0 -> LoanPlanSeed(mode = "monthly", acceptedMonthly = regular + (extra ?: 0L))
        else -> LoanPlanSeed()
    }
    val problem = quote?.text("unavailable")?.takeIf { it.isNotEmpty() && it != "paidOff" }?.let(LoanQuote::unavailable) ?: basePage.error

    LazyFormDialog(stringResource(R.string.loan_planner_title, account.text("name")), close, onConfirm = null) {
        item(key = "plan:facts") {
            ListCard {
                Row(Modifier.padding(16.dp)) {
                    Figure(stringResource(R.string.loan_owed), money(owed, currency), Modifier.weight(1f))
                    Figure(stringResource(R.string.loan_interest_rate), Money.ltr("${rateText(rateIn(terms, today.take(7)))}%"), Modifier.weight(1f))
                    Figure(stringResource(R.string.loan_monthly_payment), money(regular, currency), Modifier.weight(1f))
                }
                // A6-F8: "Owed" (and the total cost from it) includes what's estimated but not saved.
                LoanQuote.owedIncludes(quote, currency)?.let { Text(it, Modifier.padding(start = 16.dp, end = 16.dp, bottom = 12.dp).spokenAmounts(it), style = MaterialTheme.typography.bodySmall, color = ur.muted) }
                if (quote != null && !quote.isNull("funded") && !quote.isNull("remaining")) Row(Modifier.padding(start = 16.dp, end = 16.dp, bottom = 14.dp)) {
                    Figure(stringResource(R.string.payoff_set_aside), stringResource(R.string.payoff_set_aside_of, money(quote.optLong("funded"), currency),
                        money(quote.optLong("funded") + quote.optLong("remaining"), currency)), Modifier.weight(1f))
                }
            }
        }
        if (owed == 0L) item(key = "plan:paid") { Notice(stringResource(R.string.loan_nothing_owed), tone = "positive", icon = Icons.Outlined.CheckCircle) }
        item(key = "plan:yours") {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                val yours = if (saved != null) stringResource(R.string.payoff_your_plan, money(saved.optLong("acceptedMonthly"), currency), Money.count(saved.optLong("dueDay")),
                    Money.date(saved.text("firstDueDate"))) else stringResource(R.string.payoff_no_plan_yet)
                Text(yours, Modifier.spokenAmounts(yours), style = MaterialTheme.typography.bodySmall, color = ur.muted)
                // A late installment first, in the warning colour as the header says it; then the next ones,
                // orange only when they're short, the one thing the words say.
                late.forEach { a ->
                    val line = LoanQuote.late(a, currency)
                    Text(line, Modifier.spokenAmounts(line), style = MaterialTheme.typography.bodySmall, color = ur.warning)
                }
                reservations.forEach { r ->
                    val line = LoanQuote.reservation(r, currency)
                    Text(line, Modifier.spokenAmounts(line), style = MaterialTheme.typography.bodySmall,
                        color = if (r.text("status") == "short") ur.warning else ur.text2)
                }
                if (setup != null) TextButton({ setup(LoanPlanSeed()) }, contentPadding = PaddingValues(0.dp)) {
                    Text(stringResource(if (saved != null) R.string.target_edit_plan else R.string.payoff_set_up_plan), color = ur.accent, fontWeight = FontWeight.SemiBold)
                }
            }
        }
        item(key = "plan:try-title") { Text(stringResource(R.string.payoff_what_if), style = MaterialTheme.typography.titleSmall, color = ur.text) }
        item(key = "plan:extra", contentType = "field") { Field(extraText, { extraText = it }, stringResource(R.string.loan_extra_field, currency), true) }
        item(key = "plan:lump", contentType = "field") { Field(oneOffText, { oneOffText = it }, stringResource(R.string.loan_lump_field, currency), true) }
        item(key = "plan:by") {
            if (by.isBlank()) SecondaryButton(stringResource(R.string.loan_pay_off_by_date), { by = LocalDate.now().plusYears(5).toString() }, Modifier.fillMaxWidth(), icon = Icons.Outlined.Event)
            else Row(verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.weight(1f)) { DateField(by, { by = it }, stringResource(R.string.loan_pay_off_by)) }
                IconButton({ by = "" }) { Icon(Icons.Outlined.Close, stringResource(R.string.loan_clear_payoff_date), tint = ur.muted) }
            }
        }
        if (extra == null || oneOff == null) item(key = "plan:amount-error") { FormError(stringResource(R.string.loan_amounts_format)) }
        if (by.isNotBlank() && (triedQuote != null || triedPage.error != null)) item(key = "plan:needed") {
            val month = monthLabel(by.take(7))
            val unavailable = triedQuote?.text("unavailable").orEmpty()
            Notice(when {
                triedQuote == null -> triedPage.error ?: stringResource(R.string.loan_no_payment_repays)
                unavailable.isNotEmpty() -> LoanQuote.unavailable(unavailable)
                solved != null && solved > regular -> stringResource(R.string.payoff_pay_by_needed, month, money(solved, currency), money(solved - regular, currency))
                else -> stringResource(R.string.loan_already_pays_by, month)
            }, tone = if (triedQuote == null || unavailable.isNotEmpty()) "attention" else "info", icon = Icons.Outlined.Event)
        }
        problem?.let { item(key = "plan:base-error") { FormError(it) } }
        if (by.isBlank() && scenario != null) (triedPage.error ?: triedQuote?.text("unavailable")?.ifEmpty { null }?.let(LoanQuote::unavailable))?.let {
            item(key = "plan:then-error") { FormError(it) }
        }
        // Worked out in a moment: only a slow plan says so, in a line that's always there.
        item(key = "plan:progress") { PageProgress(heldFor(waiting)) }
        view?.let { plan ->
            if (plan.savings.isNotEmpty()) item(key = "plan:savings") {
                ListCard(fill = ur.positiveSoft) {
                    // "7 years 1 month" and "September 2044" take a second line on a phone.
                    Row(Modifier.padding(16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        plan.savings.forEach { (label, value) -> Figure(label, value, Modifier.weight(1f), color = ur.positive, lines = 2) }
                    }
                }
            }
            item(key = "plan:compare") {
                ListCard {
                    Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 4.dp)) {
                        Spacer(Modifier.weight(1.1f))
                        Text(stringResource(R.string.loan_current_plan), Modifier.weight(1f), style = MaterialTheme.typography.labelMedium, color = ur.muted)
                        if (changed) Text(stringResource(R.string.loan_with_changes), Modifier.weight(1f), style = MaterialTheme.typography.labelMedium, color = ur.accent)
                    }
                    plan.rows.forEachIndexed { index, row ->
                        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 9.dp), verticalAlignment = Alignment.CenterVertically) {
                            Text(row.label, Modifier.weight(1.1f), style = MaterialTheme.typography.bodyMedium, color = ur.text2)
                            Text(row.current, Modifier.weight(1f).spokenAmounts(row.current), style = MaterialTheme.typography.bodyMedium.merge(Tabular), color = ur.text, fontWeight = FontWeight.SemiBold)
                            if (row.changed != null) Text(row.changed, Modifier.weight(1f).spokenAmounts(row.changed), style = MaterialTheme.typography.bodyMedium.merge(Tabular), color = ur.accent, fontWeight = FontWeight.SemiBold)
                        }
                        if (index < plan.rows.lastIndex) Hairline(start = 16.dp)
                    }
                    Spacer(Modifier.height(6.dp))
                }
            }
            plan.chart?.let { chart ->
                item(key = "plan:chart") {
                    ListCard {
                        Column(Modifier.padding(start = 12.dp, end = 12.dp, top = 12.dp, bottom = 10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            LinesChart(chart, height = 200.dp)
                            if (plan.legend.isNotEmpty()) ChartLegend(plan.legend)
                        }
                    }
                }
            }
            if (plan.years.isNotEmpty()) {
                item(key = "plan:schedule-title") { Text(plan.scheduleTitle, style = MaterialTheme.typography.titleSmall, color = ur.text) }
                val shown = if (showAll) plan.years else plan.years.take(2)
                items(shown, key = { "plan:year:${it.year}" }, contentType = { "year" }) { year ->
                    Column {
                        Text(year.year, Modifier.padding(start = 4.dp, bottom = 6.dp), style = MaterialTheme.typography.labelMedium, color = ur.muted)
                        ListCard {
                            year.lines.forEachIndexed { index, line ->
                                Column(Modifier.padding(horizontal = 16.dp, vertical = 10.dp)) {
                                    Row {
                                        Text(line.date, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium, color = ur.text, fontWeight = FontWeight.SemiBold)
                                        Text(line.payment, Modifier.spokenAmounts(line.payment), style = MaterialTheme.typography.bodyMedium.merge(Tabular), color = ur.text, fontWeight = FontWeight.SemiBold)
                                    }
                                    Text(line.detail, Modifier.spokenAmounts(line.detail), style = MaterialTheme.typography.bodySmall, color = ur.muted)
                                }
                                if (index < year.lines.lastIndex) Hairline(start = 16.dp)
                            }
                        }
                    }
                }
                if (plan.years.size > 2) item(key = "plan:schedule-more") {
                    TextButton({ showAll = !showAll }) { Text(if (showAll) stringResource(R.string.show_fewer) else countText(R.plurals.loan_show_all_payments, plan.payments), color = ur.accent, fontWeight = FontWeight.SemiBold) }
                }
            }
        }
        if ((setup != null && then != null) || compare != null) item(key = "plan:actions") {
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                if (setup != null && then != null) PrimaryButton(stringResource(if (saved != null) R.string.payoff_use_as_plan else R.string.payoff_set_up_like_this),
                    { setup(seed) }, Modifier.weight(1f))
                if (compare != null) SecondaryButton(stringResource(R.string.payoff_compare_debts), compare, Modifier.weight(1f))
            }
        }
        item(key = "plan:note") {
            Text(stringResource(R.string.payoff_what_if_note), style = MaterialTheme.typography.bodySmall, color = ur.muted)
        }
    }
}
