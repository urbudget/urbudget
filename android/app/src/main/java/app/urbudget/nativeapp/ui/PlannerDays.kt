package app.urbudget.nativeapp.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowLeft
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowRight
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.PlanDay
import app.urbudget.nativeapp.PlanDayFigure
import app.urbudget.nativeapp.PlanDays
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.compactMoney
import app.urbudget.nativeapp.localeWeekStart
import app.urbudget.nativeapp.parseForecast
import app.urbudget.nativeapp.weekdayName
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate

/*
 * A month day by day (Request 73): what came in and went out through today, and from today what the
 * Forecast expects, with the budget accounts' balance each day and the changes not applied yet in it.
 * Beside the grid it's a calendar whose tapped day is listed under it; a phone's month lists them all
 * (PlanAhead.kt).
 */

/** A month's days as the Forecast has them, with a plan's [steps] in it. */
@Composable
internal fun rememberDays(view: PlannerView, month: String, plan: List<JSONObject>): PageState<PlanDays> {
    val steps = if (month >= view.current) plan else emptyList()
    return rememberPage(view.vm, "planner:days", month, view.budget, view.today, steps) {
        val params = PlanDays.params(month, view.today)
        val json = if (steps.isEmpty()) view.vm.await("forecast", params)
            else view.vm.await("query_budget", JSONObject().put("method", "forecast").put("params", params).put("steps", JSONArray(steps)))
        PlanDays.of(month, view.today, parseForecast(json.getOrThrow())) { id -> view.categories[id]?.text("name") }
    }
}

@Composable
internal fun MonthDays(view: PlannerView, month: String, close: () -> Unit) {
    val page = rememberDays(view, month, view.base.steps)
    val months = view.plan.months.filter { !it.empty }.map { it.month }
    val at = months.indexOf(month)
    UrSheet(close) {
        Row(Modifier.fillMaxWidth().padding(start = Gutter, end = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            RoundIconButton(Icons.AutoMirrored.Outlined.KeyboardArrowLeft, stringResource(R.string.month_previous), { view.state.days = months[at - 1] }, enabled = at > 0)
            Text(stringResource(R.string.month_day_by_day, monthLabel(month)), Modifier.weight(1f).semantics { heading() }, color = ur.text, style = MaterialTheme.typography.titleMedium, textAlign = TextAlign.Center, maxLines = 2)
            RoundIconButton(Icons.AutoMirrored.Outlined.KeyboardArrowRight, stringResource(R.string.month_next), { view.state.days = months[at + 1] }, enabled = at in 0 until months.lastIndex)
            IconButton(close) { Icon(Icons.Outlined.Close, stringResource(R.string.common_close), tint = ur.muted) }
        }
        val days = page.value
        if (days == null) page.error?.let { PageError(it, page.retry, Modifier.padding(Gutter)) } ?: DelayedSpinner(Modifier.fillMaxWidth().height(320.dp))
        else LazyColumn(Modifier.fillMaxWidth().heldBack(page).testTag("planner-days"), contentPadding = PaddingValues(horizontal = Gutter, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            page.error?.let { item(key = "error") { PageError(it, page.retry) } }
            if (days.noIncome) item(key = "income") { PlanIncomeAsk(view) }
            item(key = "figures") { DayFigures(view, days) }
            // With no income, what's missing is said above, where it can be added.
            if (!days.noIncome) item(key = "words") {
                if (days.below > 0) Notice(countText(R.plurals.your_budget_accounts_balance_would_be_below_zero, days.below), tone = "negative")
                else Text(stringResource(if (days.ahead) R.string.from_today_what_s_scheduled_bills_from_targets else R.string.what_came_in_and_went_out_each_day), color = ur.muted, style = MaterialTheme.typography.bodySmall)
            }
            item(key = "grid") { DayGrid(view, days) }
        }
    }
}

/** Asks for the income a month's days have none of, which opens to be typed. */
@Composable
internal fun PlanIncomeAsk(view: PlannerView, modifier: Modifier = Modifier) = ListCard(modifier) {
    Column(Modifier.fillMaxWidth().padding(16.dp).testTag("planner-days-income"), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(stringResource(R.string.what_do_you_expect_to_earn), Modifier.semantics { heading() }, color = ur.text, style = MaterialTheme.typography.titleMedium)
        Text(stringResource(R.string.until_you_add_your_income_the_days_only_show_what_goes_out), color = ur.text2, style = MaterialTheme.typography.bodyMedium)
        PrimaryButton(stringResource(R.string.add_income), { view.editIncome(view.current) }, Modifier.padding(top = 8.dp))
    }
}

@Composable
private fun DayFigures(view: PlannerView, days: PlanDays) = BoxWithConstraints(Modifier.fillMaxWidth()) {
    val across = (maxWidth / (140.dp * LocalDensity.current.fontScale)).toInt().coerceIn(1, 3)
    ListCard {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            days.figures.chunked(across).forEach { line ->
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    line.forEach { figure ->
                        Column(Modifier.weight(1f).semantics(mergeDescendants = true) {}) {
                            Text(stringResource(figure.label), color = ur.muted, style = MaterialTheme.typography.bodySmall)
                            Rolling(view.money(figure.amount)) { Text(it, Modifier.spokenAmounts(it), color = if (figure.tone && figure.amount < 0) ur.negative else ur.text, style = MaterialTheme.typography.titleSmall.merge(Tabular), maxLines = 1) }
                            val note = when (figure.note) {
                                PlanDayFigure.Note.Entered -> stringResource(R.string.report_scheduled_or_entered)
                                PlanDayFigure.Note.Spread -> stringResource(R.string.spread_evenly_over_the_days)
                                PlanDayFigure.Note.Today -> stringResource(R.string.report_today_lower)
                                PlanDayFigure.Note.On -> figure.date?.let(Money::date)
                                null -> null
                            }
                            if (note != null) Text(note, color = ur.muted, style = MaterialTheme.typography.bodySmall)
                        }
                    }
                    repeat(across - line.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        }
    }
}

/** The days a cell is this wide show what comes in and goes out in figures; narrower ones in dots. */
private val RoomyDay = 78.dp

@Composable
private fun DayGrid(view: PlannerView, days: PlanDays) {
    val month = days.days.first().date.take(7)
    var picked by rememberSaveable(month) {
        mutableStateOf(days.days.firstOrNull { it.date == view.today }?.date ?: days.lowest ?: days.days.firstOrNull { it.items.isNotEmpty() || it.moneyIn != 0L || it.moneyOut != 0L }?.date)
    }
    val start = localeWeekStart()
    val lead = (LocalDate.parse(days.days.first().date).dayOfWeek.value % 7 - start + 7) % 7
    val cells = List<PlanDay?>(lead) { null } + days.days
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val roomy = maxWidth / 7 >= RoomyDay * LocalDensity.current.fontScale
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Row(Modifier.clearAndSetSemantics {}, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                repeat(7) { Text(weekdayName(start + it, short = true), Modifier.weight(1f), color = ur.muted, fontSize = 11.sp, textAlign = TextAlign.Center, maxLines = 1) }
            }
            cells.chunked(7).forEach { week ->
                Row(Modifier.height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    week.forEach { day -> if (day == null) Spacer(Modifier.weight(1f)) else DayCell(view, day, day.date == days.lowest, day.date == picked, roomy, Modifier.weight(1f)) { picked = day.date } }
                    repeat(7 - week.size) { Spacer(Modifier.weight(1f)) }
                }
            }
            days.days.firstOrNull { it.date == picked }?.let { DayLines(view, it, it.date == days.lowest) }
        }
    }
}

/** What a day's money came to: through today what happened, after it what's expected. */
private fun PlanDay.sums(): Pair<Long, Long> = (moneyIn + items.filter { it.amount > 0 }.sumOf { it.amount }) to (moneyOut - items.filter { it.amount < 0 }.sumOf { it.amount })

@Composable
private fun DayCell(view: PlannerView, day: PlanDay, lowest: Boolean, picked: Boolean, roomy: Boolean, modifier: Modifier, pick: () -> Unit) {
    val now = day.date == view.today
    val below = day.balance != null && day.balance < 0
    val (into, out) = day.sums()
    val shape = RoundedCornerShape(8.dp)
    val spoken = listOfNotNull(Money.date(day.date), if (now) stringResource(R.string.report_today) else null, if (lowest) stringResource(R.string.report_lowest_point) else null,
        if (into != 0L) stringResource(R.string.in_amount, view.money(into)) else null, if (out != 0L) stringResource(R.string.out_amount, view.money(out)) else null,
        day.balance?.let { stringResource(R.string.balance_amount, view.money(it)) }).joinToString(", ")
    Column(modifier.fillMaxHeight().clip(shape).background(when { below -> ur.negativeSoft; picked -> ur.accentSoft; else -> ur.surface2 })
        .border(1.5.dp, when { picked -> ur.accent; lowest -> ur.warning; else -> Color.Transparent }, shape).clickable(role = Role.Button, onClick = pick)
        .clearAndSetSemantics { contentDescription = spokenAmounts(spoken); selected = picked }.heightIn(min = if (roomy) 72.dp else 54.dp).padding(horizontal = 3.dp, vertical = 5.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(Money.count(day.date.takeLast(2).toLong()), color = if (now) ur.accent else ur.text, fontSize = 12.sp, lineHeight = 14.sp, fontWeight = if (now) FontWeight.ExtraBold else FontWeight.Medium)
        if (roomy) {
            if (into != 0L) CellAmount(compactMoney(into.toDouble()), ur.positive)
            if (out != 0L) CellAmount(compactMoney(-out.toDouble()), ur.text2)
        } else Row(Modifier.height(6.dp), horizontalArrangement = Arrangement.spacedBy(3.dp), verticalAlignment = Alignment.CenterVertically) {
            if (into != 0L) Box(Modifier.size(5.dp).clip(CircleShape).background(ur.positive))
            if (out != 0L) Box(Modifier.size(5.dp).clip(CircleShape).background(ur.muted))
        }
        Spacer(Modifier.weight(1f))
        day.balance?.let { CellAmount(compactMoney(it.toDouble()), if (below) ur.negative else ur.muted) }
    }
}

@Composable
private fun CellAmount(text: String, color: Color) = Text(text, color = color, fontSize = 10.sp, lineHeight = 12.sp, style = Tabular, maxLines = 1, softWrap = false, overflow = TextOverflow.Clip)

/** The tapped day: what came in and went out, what's expected, and the balance it ends with. */
@Composable
private fun DayLines(view: PlannerView, day: PlanDay, lowest: Boolean) {
    ListCard(Modifier.padding(top = 10.dp)) {
        Column(Modifier.padding(16.dp).testTag("planner-day"), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(Money.date(day.date), color = ur.text, style = MaterialTheme.typography.titleSmall)
                if (day.date == view.today) TagChip(stringResource(R.string.report_today), fill = ur.accentSoft, color = ur.accent)
                if (lowest) TagChip(stringResource(R.string.report_lowest_point), fill = ur.warningSoft, color = ur.warning)
            }
            if (day.moneyIn != 0L) DayLine(stringResource(R.string.report_money_in), view.money(day.moneyIn), ur.positive)
            if (day.moneyOut != 0L) DayLine(stringResource(R.string.report_money_out), view.money(day.moneyOut), ur.text)
            day.items.forEach { DayLine(Money.own(it.name), view.money(it.amount), if (it.amount > 0) ur.positive else ur.text) }
            day.balance?.let {
                val said = stringResource(R.string.balance_amount, view.money(it))
                Text(said, Modifier.spokenAmounts(said), color = if (it < 0) ur.negative else ur.text, style = MaterialTheme.typography.bodyMedium.merge(Tabular), fontWeight = FontWeight.SemiBold)
            }
        }
    }
}

@Composable
private fun DayLine(label: String, amount: String, color: Color) = Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
    Text(label, Modifier.weight(1f), color = ur.text2, style = MaterialTheme.typography.bodyMedium)
    Text(amount, Modifier.spokenAmounts(amount), color = color, style = MaterialTheme.typography.bodyMedium.merge(Tabular), fontWeight = FontWeight.SemiBold, maxLines = 1)
}
