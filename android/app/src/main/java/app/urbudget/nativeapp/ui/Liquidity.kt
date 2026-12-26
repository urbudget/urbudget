package app.urbudget.nativeapp.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowRight
import androidx.compose.material.icons.outlined.WarningAmber
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.Liquidity
import app.urbudget.nativeapp.LiquidityView
import app.urbudget.nativeapp.R
import org.json.JSONObject
import java.time.LocalDate

/** Today's, for the whole budget, whatever month is being edited or a report is of. */
@Composable
internal fun rememberLiquidity(vm: BudgetViewModel, budget: JSONObject): PageState<LiquidityView> {
    val today = LocalDate.now().toString()
    return rememberPage(vm, "liquidity", languageKey(), budget, today) {
        Liquidity.view(vm.await("liquidityReport", JSONObject().put("today", today)).getOrThrow(), budget.text("currency"))
    }
}

/**
 * Under Unassigned while certificates back the budget: how much of its money is locked, and, as the
 * page's other warnings, that cash runs short before a certificate matures. The rest opens from either.
 */
@Composable
internal fun LiquidityEntry(budget: JSONObject, vm: BudgetViewModel, modifier: Modifier = Modifier) {
    val page = rememberLiquidity(vm, budget)
    var open by rememberSaveable { mutableStateOf(false) }
    Column(modifier, verticalArrangement = Arrangement.spacedBy(12.dp)) {
        LockedRow(page.value?.locked ?: "—") { open = true }
        page.value?.warning?.let { Notice(it, action = stringResource(R.string.common_show), onAction = { open = true }, icon = Icons.Outlined.WarningAmber) }
    }
    if (open) LiquidityPage(page) { open = false }
}

@Composable
private fun LockedRow(amount: String, open: () -> Unit) {
    val shape = RoundedCornerShape(18.dp)
    Row(Modifier.fillMaxWidth().clip(shape).background(ur.surface).then(if (ur.dark) Modifier.border(1.dp, ur.border, shape) else Modifier)
        .clickable(role = Role.Button, onClickLabel = stringResource(R.string.deposit_liquidity), onClick = open).heightIn(min = 50.dp).padding(start = 20.dp, end = 14.dp, top = 10.dp, bottom = 10.dp),
        verticalAlignment = Alignment.CenterVertically) {
        BesideOrUnder(Modifier.weight(1f), startLines = null, start = {
            Text(stringResource(R.string.deposit_locked_in_certificates), style = MaterialTheme.typography.bodyLarge, color = ur.text)
        }) { Text(amount, Modifier.spokenAmounts(amount), style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = FontWeight.SemiBold, color = ur.text, maxLines = 1) }
        Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.padding(start = 4.dp).size(18.dp), tint = ur.muted)
    }
}

/** Savings & Deposits' Liquidity over the budget, from the row there. */
@Composable
private fun LiquidityPage(page: PageState<LiquidityView>, close: () -> Unit) {
    val pick = rememberSaveable(saver = ChartPick.Saver) { ChartPick() }
    DetailScreen(stringResource(R.string.deposit_liquidity), null, close, top = { PageProgress(page) }) {
        page.error?.let { item(key = "liquidity:error") { PageError(it, page.retry, Modifier.animateItem()) } }
        val view = page.value
        if (view != null) liquidityBody(view, pick)
        else if (page.error == null) item(key = "liquidity:waiting") { DelayedSpinner(Modifier.fillMaxWidth().height(320.dp)) }
    }
}

/**
 * Savings & Deposits' Liquidity: what the whole budget can spend today and what's locked, where its
 * cash is heading meanwhile (drawn as the forecast is), and the categories whose money is in certificates.
 */
internal fun LazyListScope.liquidityBody(v: LiquidityView, pick: ChartPick) {
    v.warning?.let { item(key = "liquidity:warning", contentType = "notice") { Notice(it, reportItem().padding(top = 12.dp), icon = Icons.Outlined.WarningAmber) } }
    tileRows("liquidity", v.tiles)
    v.chart?.let { chart ->
        panel("liquidity:chart") {
            PanelTitle(v.title)
            LinesChart(chart, v.legend, height = 260.dp, pin = pick)
            PointStepper(chart.keys, chart.titles, pick)
            v.incomplete?.let { HelpText(it) }
        }
    }
    if (v.categories.isNotEmpty()) card("liquidity:categories", v.categories, { it.row.key }, "locked",
        head = { PanelTitle(stringResource(R.string.deposit_categories_with_locked_money), stringResource(R.string.deposit_can_spend_now)) }) { category, divider ->
        Column(Modifier.semantics(mergeDescendants = true) {}) {
            FigureRowView(category.row, null, divider = false)
            category.gap?.let { Text(it, Modifier.padding(start = 16.dp, end = 16.dp, bottom = 10.dp).spokenAmounts(it), color = ur.warning, style = MaterialTheme.typography.bodySmall) }
            if (divider) Hairline(start = 16.dp)
        }
    }
}
