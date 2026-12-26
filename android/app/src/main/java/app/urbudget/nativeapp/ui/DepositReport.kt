package app.urbudget.nativeapp.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.DepositsPart
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.RowStyle
import app.urbudget.nativeapp.SavingsView

/** The Savings & Deposits report: what there is, how it grew, what it earned and what's coming, savings and certificates together. */
internal fun LazyListScope.savingsBody(v: SavingsView, a: ReportActions, folds: Folds, pick: ChartPick) {
    tileRows("savings", v.tiles, lead = true)
    panel("savings:balance") {
        PanelTitle(stringResource(R.string.deposit_balance_by_month))
        ColumnChart(v.balance, v.balanceLegend, pin = pick)
        PointStepper(v.balance.keys, v.balance.titles, pick)
    }
    v.earnings?.let { chart ->
        panel("savings:earnings") {
            PanelTitle(stringResource(R.string.deposit_earnings_by_month))
            ColumnChart(chart, v.earningsLegend, height = 200.dp, pin = pick)
        }
    }
    fun opens(account: String) = a.openHoldings?.let { open -> { open(account) } }
    if (v.accounts.isNotEmpty()) card("savings:accounts", v.accounts, { it.key }, "figure", fold = folds.of("savings:accounts"),
        head = { PanelTitle(stringResource(R.string.deposit_savings_accounts)) }) { row, divider ->
        FigureRowView(row, if (v.balancesOnly || row.style == RowStyle.Total) null else opens(row.key), divider)
    }
    if (v.certificates.isNotEmpty()) card("savings:certificates", v.certificates, { it.id }, "certificate", fold = folds.of("savings:certificates"), head = {
        val title = stringResource(R.string.deposit_certificates)
        if (v.locked != null) FigureTitle(title, v.locked) else PanelTitle(title)
    }) { row, divider -> CertificateLineRow(row, divider, opens(row.account), arrow = true) }
    if (v.goals.isNotEmpty()) card("savings:goals", v.goals, { "${it.account}:${it.category}" }, "goal", fold = folds.of("savings:goals"),
        head = { PanelTitle(stringResource(R.string.deposit_savings_goals)) }) { goal, divider ->
        GoalRow(goal, goal.account)
        if (divider) Hairline(start = 16.dp)
    }
    if (v.estimates.isNotEmpty()) card("savings:expected", v.estimates, { it.key }, "figure",
        head = { PanelTitle(stringResource(R.string.deposit_expected_interest), "${stringResource(R.string.next_12_months)} ${v.projected}") },
        foot = { HelpText(stringResource(if (v.incomplete) R.string.deposit_forecast_incomplete else R.string.deposit_an_estimate_from_the_rate_and_whats)) }) { row, divider ->
        FigureRowView(row, null, divider)
    }
}

/** The certificates' part of an investment report, whose own figures cover brokerage accounts: each bank opens its account. */
internal fun LazyListScope.depositsPart(part: DepositsPart, a: ReportActions, folds: Folds) {
    card("deposits", part.rows + listOfNotNull(part.total), { it.key }, "figure", fold = folds.of("deposits"),
        head = { PanelTitle(stringResource(R.string.account_type_term_deposit)) },
        foot = if (!part.beside) null else ({ HelpText(stringResource(R.string.deposit_the_rest_of_this_report_covers_investment)) })) { row, divider ->
        FigureRowView(row, if (row.style == RowStyle.Total) null else a.openHoldings?.let { open -> { open(row.key) } }, divider)
    }
}
