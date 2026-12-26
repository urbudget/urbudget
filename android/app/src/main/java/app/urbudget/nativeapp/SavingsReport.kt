package app.urbudget.nativeapp

import androidx.compose.runtime.Immutable
import app.urbudget.nativeapp.ui.rows
import app.urbudget.nativeapp.ui.text
import org.json.JSONObject
import java.time.YearMonth

/*
 * The Savings & Deposits report (ui/DepositReport.kt draws it): savings accounts and certificates
 * together, over the reports' months and accounts. Its figures are the engine's `savingsReport`.
 */

/** The report about savings accounts and certificates: there only once an account is for either. */
const val SAVINGS_REPORT = "savingsDeposits"

@Immutable
internal data class SavingsView(
    val balancesOnly: Boolean, val tiles: List<Tile>, val balance: ColumnModel, val balanceLegend: List<LegendItem>,
    val earnings: ColumnModel?, val earningsLegend: List<LegendItem>, val accounts: List<FigureRow>,
    val certificates: List<CertificateLine>, /** What they hold together, when there's more than one. */ val locked: String?,
    val goals: List<SavingsGoal>, val estimates: List<FigureRow>, val projected: String, val incomplete: Boolean,
) : ReportView { override val id get() = SAVINGS_REPORT }

/** The certificates' part of an investment report, whose own figures cover brokerage accounts: a bank's balance, over what its certificates earned. */
@Immutable
data class DepositsPart(val rows: List<FigureRow>, /** All of them, where there is more than one bank. */ val total: FigureRow?, /** Whether the report has investment accounts too. */ val beside: Boolean)

/** An investment report about accounts that hold only certificates. */
@Immutable
data class DepositsOnlyView(override val id: String, val part: DepositsPart) : ReportView

private fun toned(amount: Long) = if (amount > 0) Tone.Positive else if (amount < 0) Tone.Negative else Tone.None

/** The report's body; none where the accounts asked about are neither savings nor certificates. */
internal fun savingsView(report: JSONObject, ctx: ReportBudget): SavingsView? {
    val balancesOnly = report.optBoolean("balancesOnly")
    val accounts = report.rows("accounts")
    val deposits = report.optJSONObject("deposits") ?: JSONObject()
    val banks = deposits.rows("allocation")
    if (accounts.isEmpty() && banks.isEmpty()) return null
    val combined = report.optJSONObject("combined") ?: JSONObject()
    val totals = report.optJSONObject("savings") ?: JSONObject()
    val months = report.rows("months")
    val keys = months.map { it.text("month") }
    val from = report.text("from"); val to = report.text("to")
    val span = if (from == to) reportMonthName(from) else Words[R.string.date_range, reportMonthName(from, short = true), reportMonthName(to, short = true)]
    val savings = Words[R.string.account_type_savings]
    val certificates = Words[R.string.account_type_term_deposit]
    val interest = Words[R.string.deposit_interest]

    val tiles = buildList {
        add(Tile(Words[R.string.deposit_total_balance], ctx.money(combined.optLong("balance")), Words[R.string.report_today]))
        // One kind alone is the total: its own tile would only repeat it.
        if (accounts.isNotEmpty() && banks.isNotEmpty()) {
            add(Tile(savings, ctx.money(combined.optLong("liquid")), Words[R.string.deposit_on_budget]))
            val loose = combined.optLong("unallocated"); val inside = combined.optLong("onBudgetPrincipal")
            add(Tile(certificates, ctx.money(combined.optLong("depositBalance")), when {
                loose != 0L -> Words[R.string.deposit_amount_isnt_in_a_certificate, ctx.money(loose)]
                inside == 0L -> Words[R.string.deposit_off_budget]
                combined.optLong("offBudgetPrincipal") == 0L -> Words[R.string.deposit_on_budget]
                else -> Words[R.string.deposit_amount_on_budget, ctx.money(inside)]
            }))
        }
        val earned = combined.optLong("netEarnings"); val growth = combined.optLong("growth")
        if (!balancesOnly) add(Tile(Words[R.string.deposit_net_earnings], ctx.signed(earned), span, toned(earned)))
        add(Tile(Words[R.string.report_change], ctx.signed(growth), span, toned(growth)))
    }

    /** Savings and certificates as one stack a month, each where there is any. */
    fun columns(label: String, vararg series: ColumnSeries?): Pair<ColumnModel, List<LegendItem>> {
        val drawn = series.filterNotNull()
        return columnModel(label, keys, drawn, { ctx.money(it) }, { compactMoney(it) }, ctx.axisUnit) to
            if (drawn.size > 1) drawn.map { LegendItem(it.label, it.color) } else emptyList()
    }
    fun series(key: String, label: String, color: Int, field: String, shown: Boolean) =
        if (shown) ColumnSeries(key, label, color, months.map { it.optLong(field).toDouble() }) else null
    // Alone, certificates are the first colour, as a chart of one thing is everywhere.
    val second = if (accounts.isNotEmpty()) 1 else 0
    val (balance, balanceLegend) = columns(Words[R.string.deposit_balance_by_month],
        series("savings", savings, 0, "liquid", accounts.isNotEmpty()), series("deposits", certificates, second, "locked", banks.isNotEmpty()))
    val earnings = if (balancesOnly || months.none { it.optLong("netEarnings") != 0L }) null else columns(Words[R.string.deposit_earnings_by_month],
        series("interest", interest, 0, "interest", accounts.isNotEmpty()), series("profit", Words[R.string.deposit_deposit_profit], second, "depositGain", banks.isNotEmpty()))

    val active = Deposits.active(deposits).sortedBy { it.text("maturity") }
    return SavingsView(
        balancesOnly, tiles, balance, balanceLegend, earnings?.first, earnings?.second.orEmpty(),
        accounts.map { a ->
            val rate = a.optJSONObject("current")?.let { Deposits.savingsRate(it.optLong("ratePpm")) }
            // An account with no rate that earned nothing has nothing to say of what it earns.
            val earns = !balancesOnly && (rate != null || a.optLong("earned") != 0L)
            FigureRow(a.text("accountId"), a.text("name"), ctx.money(a.optLong("balance")), Money.joined(listOfNotNull(
                if (balancesOnly) "${Words[R.string.report_change]} ${ctx.signed(a.optLong("growth"))}" else rate, if (earns) "$interest ${ctx.money(a.optLong("earned"))}" else null, if (earns) Deposits.yieldRate(a)?.let { Words[R.string.deposit_rate_yield, it] } else null,
                if (a.optBoolean("archived")) Words[R.string.report_accounts_closed] else null)).ifEmpty { null })
        } + listOfNotNull(if (accounts.size < 2) null else
            FigureRow("total", Words[R.string.report_total], ctx.money(totals.optLong("balance")), if (balancesOnly) null else "$interest ${ctx.money(totals.optLong("earned"))}", style = RowStyle.Total)),
        active.map { c ->
            Deposits.line(c, ctx.currency, Money.joined(listOfNotNull(Money.own(c.text("bank")).ifEmpty { null }, c.optLong("rate").takeIf { it > 0 }?.let(Deposits::certificateRate),
                if (c.isNull("estimatedProfit")) null else Words[R.string.deposit_expected_profit_amount, ctx.money(c.optLong("estimatedProfit"))])).ifEmpty { null }, Deposits.ends(c))
        },
        if (active.size > 1) ctx.money(deposits.optJSONObject("totals")?.optLong("principal") ?: 0L) else null,
        report.rows("goals").map { Deposits.goal(it, ctx.currency) },
        report.rows("estimates").take(6).mapIndexed { i, e ->
            FigureRow("estimate:$i", Money.date(e.text("date")), ctx.money(e.optLong("amount")), ctx.accountName(e.text("accountId")).ifEmpty { null })
        },
        ctx.money(combined.optLong("projectedInterest")), report.optBoolean("incomplete"))
}

/** The certificates' figures for an investment report's [view], from the investments report's `termDeposits`. */
internal fun depositsPart(deposits: JSONObject, view: String, ctx: ReportMoney): DepositsPart {
    // Allocation is of today; the others are of the months chosen.
    fun row(key: String, title: String, r: JSONObject, style: RowStyle = RowStyle.Plain) = FigureRow(key, title, ctx.money(r.optLong("balance")),
        if (view == "allocation") null else "${Words[R.string.deposit_net_earnings]} ${ctx.signed(r.optLong("gain"))}", style = style)
    val banks = deposits.rows("allocation")
    return DepositsPart(banks.map { row(it.text("accountId"), it.text("name"), it) },
        if (banks.size > 1) row("total", Words[R.string.report_total], deposits.optJSONObject("totals") ?: JSONObject(), RowStyle.Total) else null,
        (deposits.optJSONObject("combined")?.optInt("brokerAccounts") ?: 0) > 0)
}

/** The overview's card: what savings and certificates came to each month, and what they earned over them. */
internal fun savingsCard(report: JSONObject, ctx: ReportMoney): OverviewCard? {
    val months = report.rows("months")
    val last = months.lastOrNull() ?: return null
    if (report.rows("accounts").isEmpty() && report.optJSONObject("deposits")?.rows("allocation").isNullOrEmpty()) return null
    val keys = months.map { it.text("month") }
    val values = months.map { it.optLong("combined") }
    val partial = partialIndex(keys, YearMonth.now().toString())
    val combined = report.optJSONObject("combined")
    val note = if (report.optBoolean("balancesOnly")) "${Words[R.string.report_change]} ${ctx.signed(combined?.optLong("growth") ?: 0L)}"
        else "${Words[R.string.deposit_net_earnings]} ${ctx.signed(combined?.optLong("netEarnings") ?: 0L)}"
    val total = last.optLong("combined")
    return OverviewCard(SAVINGS_REPORT, ctx.money(total), if (total < 0) Tone.Negative else Tone.None, note,
        MiniBarsModel(keys.map(::monthAbbrev), listOf(MiniSeries(Words[R.string.deposit_total_balance], 0, values)),
            keys.mapIndexed { i, m -> if (i == partial) soFar(reportMonthName(m)) else reportMonthName(m) },
            listOf(values.map { ctx.money(it) }), listOf(values.map { compactMoney(it.toDouble()) }), partial))
}

/** The accounts to choose from: savings, then certificates, then the closed ones. */
internal fun savingsFilterGroups(budget: JSONObject): List<FilterGroup> {
    val (closed, open) = budget.rows("accounts").filter { it.keepsDeposits() }.partition { it.optBoolean("archived") }
    val (savings, certificates) = open.partition { it.isSavingsAccount() }
    return listOf(R.string.account_type_savings to savings, R.string.account_type_term_deposit to certificates, R.string.report_accounts_closed to closed)
        .filter { it.second.isNotEmpty() }
        .map { (name, accounts) -> FilterGroup(Words[name], accounts.map { FilterItem(it.text("id"), it.text("name")) }) }
}
