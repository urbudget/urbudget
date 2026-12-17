package app.urbudget.nativeapp.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Schedule
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.urbudget.nativeapp.FigureRow
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.SecurityInfo

/*
 * The pages opened from inside an investment page or a report: a holding's details, and the
 * performance or month's balance sheet behind a report. Each is a screen of its own over the app,
 * laid out as the app's pages are: a bar with the round Back button and its title, then cards on the
 * page's background.
 */

/**
 * A page of its own over the app: [title] and [subtitle] in its bar beside Back (which [close]s it)
 * and its [actions], anything [top] puts under the bar, then [content] as a list. [spaced] puts room
 * between items that are whole cards; a report's body lays out its own.
 */
@Composable
internal fun DetailScreen(title: String, subtitle: String?, close: () -> Unit, actions: @Composable RowScope.() -> Unit = {},
                          spaced: Dp = 0.dp, top: @Composable ColumnScope.() -> Unit = {}, content: LazyListScope.() -> Unit) {
    ScreenWindow(close) {
        val list = rememberLazyListState()
        GlassTop(Modifier.fillMaxSize(), top = { PhoneTopBar(title, subtitle, onBack = close, actions = actions); top() }) {
            val foot = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding() + 28.dp
            PageList(Modifier.fillMaxSize(), list, PaddingValues(start = Gutter, end = Gutter, top = 4.dp, bottom = foot),
                if (spaced > 0.dp) Arrangement.spacedBy(spaced) else Arrangement.Top, content)
        }
    }
}

/**
 * A holding's own page, opened from its row on an account's page or in a report. A card leads with
 * its value beside its tile, the day its price is from, and its figures (its gain on what it cost,
 * its share); then what each account holds of it, each opening that account's page where [open] can,
 * and the dividends it paid. Opened for one [account] (a report grouped by account), the card says
 * what that account holds, and only its dividends follow.
 */
@Composable
internal fun HoldingDetails(detail: SecurityInfo, account: String?, open: ((String) -> Unit)?, close: () -> Unit) {
    val positions = detail.positions.filter { account == null || account == it.key }
    val payments = detail.payments.filter { account == null || it.key.startsWith("$account:") }
    val part = positions.singleOrNull()?.takeIf { account != null }
    DetailScreen(detail.title, detail.what.ifEmpty { null }, close, spaced = 12.dp) {
        item(key = "holding:summary") { HoldingSummary(detail, part) }
        if (positions.isNotEmpty()) {
            item(key = "holding:accounts:title") { SectionTitle(stringResource(if (positions.size > 1) R.string.reports_by_account else R.string.account_label)) }
            item(key = "holding:accounts") {
                ListCard { positions.forEachIndexed { i, row -> DetailRow(row, i < positions.lastIndex, open?.let { action -> { action(row.key) } }) } }
            }
        }
        if (payments.isNotEmpty()) {
            item(key = "holding:dividends:title") { SectionTitle(stringResource(R.string.ibkr_dividends)) }
            item(key = "holding:dividends") { ListCard { payments.forEachIndexed { i, row -> DetailRow(row, i < payments.lastIndex, null) } } }
        }
    }
}

/** A heading over a page's card, as an investment page's "What it holds". */
@Composable
internal fun SectionTitle(text: String, modifier: Modifier = Modifier) {
    Text(text, modifier.padding(start = 4.dp, top = 8.dp), style = MaterialTheme.typography.titleMedium, color = ur.text)
}

/** The holding's card: its value (or one account's [part] of it) large beside its tile, then its figures two to a row. */
@Composable
private fun HoldingSummary(detail: SecurityInfo, part: FigureRow?) {
    val tint = reportPalette().color(detail.color)
    ListCard {
        Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(part?.title?.let(Money::own) ?: stringResource(R.string.ibkr_value), style = MaterialTheme.typography.bodySmall, color = ur.muted, maxLines = 1,
                    overflow = TextOverflow.Ellipsis)
                val style = MaterialTheme.typography.headlineMedium
                val figure = part?.value ?: detail.value
                BasicText(figure, Modifier.spokenAmounts(figure), style = style.merge(Tabular).merge(TextStyle(color = ur.text, fontWeight = FontWeight.Bold)), maxLines = 1,
                    autoSize = TextAutoSize.StepBased(minFontSize = 18.sp, maxFontSize = style.fontSize.takeIf { it.isSp } ?: 28.sp, stepSize = 1.sp))
                (part?.subtitle ?: detail.note)?.let { Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodySmall.merge(Tabular), color = ur.muted, maxLines = 3, overflow = TextOverflow.Ellipsis) }
            }
            HoldingTile(detail.mark, tint, Modifier.padding(start = 12.dp), size = 52.dp)
        }
        (if (part == null) detail.asOf else detail.datesByAccount[part.key])?.let { Text(it, Modifier.padding(start = 16.dp, end = 16.dp, top = 6.dp), style = MaterialTheme.typography.bodySmall, color = ur.muted) }
        val facts = if (part == null) detail.facts else detail.factsByAccount[part.key].orEmpty()
        val coverage = facts.firstOrNull { it.key == "coverage" }?.subtitle
        val stats = facts.filterNot { it.key == "coverage" }.map { Stat(it.title, it.value, it.subtitle, it.tone) }
        if (facts.isEmpty()) Spacer(Modifier.height(16.dp))
        else {
            Hairline(Modifier.padding(top = 14.dp), start = 16.dp)
            Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                if (stats.isNotEmpty()) StatGrid(stats)
                if (coverage != null) Text(coverage, style = MaterialTheme.typography.bodySmall, color = ur.muted)
            }
        }
    }
}

/** A row of a holding's page: an account and what it holds, or a dividend; with [onClick], a chevron to what it opens. */
@Composable
private fun DetailRow(row: FigureRow, divider: Boolean, onClick: (() -> Unit)?) {
    ListRow(row.title, subtitle = row.subtitle, value = row.value.ifEmpty { null }, valueColor = toneColor(row.tone), onClick = onClick, divider = divider)
}

/**
 * A holding's tile: a few letters of its symbol in its kind's colour, on a wash of that colour; a
 * clock for interest still to be paid, which has none.
 */
@Composable
internal fun HoldingTile(mark: String?, tint: Color, modifier: Modifier = Modifier, size: Dp = 42.dp) {
    Box(modifier.size(size).clip(RoundedCornerShape(size * .29f)).background(tint.copy(alpha = if (ur.dark) .2f else .14f)).padding(horizontal = 4.dp),
        contentAlignment = Alignment.Center) {
        if (mark != null) BasicText(Money.own(mark), style = TextStyle(color = tint, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center), maxLines = 1,
            autoSize = TextAutoSize.StepBased(minFontSize = 8.sp, maxFontSize = if (size > 46.dp) 14.sp else 12.sp, stepSize = .5.sp))
        else Icon(Icons.Outlined.Schedule, null, Modifier.size(size * .48f), tint = tint)
    }
}
