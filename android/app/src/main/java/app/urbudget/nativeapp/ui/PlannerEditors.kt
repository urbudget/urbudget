package app.urbudget.nativeapp.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ArrowForward
import androidx.compose.material.icons.filled.Bedtime
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.Remove
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.urbudget.nativeapp.BudgetPlan
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.MonthLimits
import app.urbudget.nativeapp.PlanAmounts
import app.urbudget.nativeapp.PlanCell
import app.urbudget.nativeapp.PlanEdit
import app.urbudget.nativeapp.PlanEditing
import app.urbudget.nativeapp.PlanPeriods
import app.urbudget.nativeapp.PlanSpan
import app.urbudget.nativeapp.PlannerRules
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Words
import app.urbudget.nativeapp.editable
import app.urbudget.nativeapp.monthAbbrev
import app.urbudget.nativeapp.outcome
import app.urbudget.nativeapp.shiftMonth
import org.json.JSONObject
import java.time.YearMonth

/*
 * What's changed in the planner, the same way wherever it's changed: a month's target (or several
 * months') from the calendar or a category's plan, the plan's tools, and a month's expected income.
 * The amount has − and + beside it and amounts a tap away; the plan behind shows it as it changes,
 * and the editor says what it does to the category's Available (Request 73).
 */

/**
 * The editor on a phone: a panel at the page's foot with the page still in use over it, neither
 * dimmed nor held. It grows to [max]; on a table ([flat]) it's the whole flat half. [height] hears how
 * much of the page it covers, so the page keeps what's being changed in view above it.
 */
@Composable
internal fun EditorPanel(view: PlannerView?, editor: PlanEditor?, modifier: Modifier, max: Dp, flat: Boolean, height: (Dp) -> Unit) {
    // What was open stays drawn, as it was, while the panel slides away.
    val last = remember { arrayOfNulls<Pair<PlannerView, PlanEditor>>(1) }
    if (editor != null && view != null) last[0] = view to editor
    val label = stringResource(R.string.sheet_pane)
    AnimatedVisibility(editor != null && view != null, modifier, enter = slideInVertically(tween(PanelIn)) { it } + fadeIn(tween(PanelIn)), exit = slideOutVertically(tween(PanelOut)) { it } + fadeOut(tween(PanelOut))) {
        val (seen, open) = last[0] ?: return@AnimatedVisibility
        val density = LocalDensity.current
        if (editor != null) BackHandler { if (editor.typing) editor.typing = false else view?.cancel() }
        Column(Modifier.fillMaxWidth().then(if (flat) Modifier.height(max) else Modifier.heightIn(max = max)).onSizeChanged { height(with(density) { it.height.toDp() }) }
            .padding(start = 8.dp, end = 8.dp, top = if (flat) 6.dp else 0.dp, bottom = 8.dp).widthIn(max = ReadableWidth).floatingPanel(ur.surface, ur.dark, ur.border)
            .semantics { paneTitle = label }.testTag("planner-panel").padding(top = 10.dp)) {
            CompositionLocalProvider(LocalSheet provides true, LocalSheetFills provides flat, LocalEditorRoom provides max, LocalContentColor provides ur.text) { EditorContent(seen, open) }
        }
    }
}

/** What's in the editor, in a panel or a pane alike: what it's for, its fields, what it does, and keeping it. */
@Composable
internal fun ColumnScope.EditorContent(view: PlannerView, editor: PlanEditor) = key(editor) {
    val category = view.categories[editor.categoryId]
    when {
        editor.kind == PlanEditing.Income -> IncomeEditor(view, editor)
        category == null -> LaunchedEffect(Unit) { view.cancel() }
        editor.kind == PlanEditing.Month -> MonthEditor(view, editor, category)
        else -> ToolEditor(view, editor, category)
    }
}

/** "January 2027", or "Jan 2027 to Mar 2027 · 3 months". */
@Composable
private fun spanName(from: String, through: String): String = if (from == through) monthLabel(from)
    else stringResource(R.string.from_to_through, shortMonthLabel(from), shortMonthLabel(through)) + " · " + countText(R.plurals.span_months, PlanPeriods.between(from, through) + 1)

@Composable
private fun EditorHead(title: String, detail: String?, close: () -> Unit, pill: (@Composable () -> Unit)? = null) {
    Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(Money.own(title), Modifier.semantics { heading() }, style = MaterialTheme.typography.titleMedium, color = ur.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (detail != null) Rolling(detail) { Text(it, style = MaterialTheme.typography.bodySmall, color = ur.muted, maxLines = 2) }
        }
        pill?.invoke()
        IconButton(close) { Icon(Icons.Outlined.Close, stringResource(R.string.common_close), tint = ur.muted) }
    }
}

/** A month's state for the category, in the squares' words and colour. */
@Composable
internal fun StatePill(cell: PlanCell, planned: Boolean) {
    val color by animateColorAsState(planColor(cell), label = "state")
    val words = PlannerRules.words(cell, planned)
    Row(Modifier.clip(RoundedCornerShape(8.dp)).background(color.copy(alpha = .14f)).padding(horizontal = 9.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        if (cell == PlanCell.Snoozed) Icon(Icons.Filled.Bedtime, null, Modifier.size(12.dp), tint = color)
        Text(words,
        color = if (cell == PlanCell.None || cell == PlanCell.Empty) ur.text2 else color, style = MaterialTheme.typography.labelMedium, fontWeight = FontWeight.Bold, maxLines = 1)
    }
}

/** The fields between an editor's head and its buttons: they scroll when the panel hasn't room for them all. */
@Composable
private fun ColumnScope.EditorBody(content: @Composable ColumnScope.() -> Unit) =
    Column(Modifier.weight(1f, fill = LocalSheetFills.current).verticalScroll(rememberScrollState()).padding(horizontal = 20.dp).padding(top = 8.dp, bottom = 10.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp), content = content)

/** The keypad while an amount is typed, else [buttons]. */
@Composable
private fun EditorFoot(editor: PlanEditor, buttons: @Composable () -> Unit) {
    if (editor.typing) AmountKeypad(editor.pad, { editor.typing = false }, keyHeight = if (LocalEditorRoom.current < ShortRoom) 38.dp else 50.dp)
    else Box(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 2.dp, bottom = 14.dp)) { buttons() }
}

/** The height the editor may take, where it stands: a panel's most, or its pane's. */
internal val LocalEditorRoom = compositionLocalOf { 0.dp }

/** With less room than this (a phone on its side, half a Fold on a table) the keypad is lower. */
internal val ShortRoom = 480.dp

/** Whether only what's typed, and what it does, shows over the keypad: there's room for the rest in a tall pane. */
@Composable
private fun close(editor: PlanEditor): Boolean = editor.typing && LocalEditorRoom.current < 640.dp

/** Whether there's no height even for the head over the keypad (a phone on its side): the amount's label says what it's for. */
@Composable
private fun bare(editor: PlanEditor): Boolean = editor.typing && LocalEditorRoom.current < 360.dp

/** A month's target, or several months'; for one that can't change here, how the month stands and why. */
@Composable
private fun ColumnScope.MonthEditor(view: PlannerView, editor: PlanEditor, category: JSONObject) {
    val id = editor.categoryId
    val base = view.base
    val from = editor.from
    val single = editor.span != PlanSpan.Several
    val can = base.editable(category, from, editor.end)
    val row = view.plan.row(from, id)
    val month = view.plan.month(from)
    val card = PlannerRules.isCard(category)
    // Any of the months can still be snoozed; or they're all snoozed already, and ask for no amount to change.
    val open = PlanPeriods.months(from, editor.end).mapNotNull { base.row(it, id) }
    val snoozable = open.any { it.snooze == false }
    val asleep = !snoozable && open.any { it.snooze == true }
    val until = open.lastOrNull()?.snoozedUntil
    // Until it's touched the amount is the target in the month, as the changes kept so far leave it.
    val target = base.target(id, from)
    LaunchedEffect(target, editor.touched) { if (!editor.touched && editor.pad.cents != target) editor.pad.set(target) }
    val tight = close(editor)
    val bare = bare(editor)
    if (!bare) EditorHead(view.name(id), spanName(from, editor.end), { view.cancel() }) { if (single && row != null) StatePill(PlannerRules.cell(row), month?.planned == true) }
    EditorBody {
        if (!tight && single && row != null) {
            val ending = month?.ending?.get(id)?.takeIf { from == view.current && it != row.available }
            FigureGrid(buildList {
                if (!can) add(MonthFigure(stringResource(R.string.target_label), row.monthTarget))
                add(MonthFigure(stringResource(R.string.unassigned_carried), row.carried))
                add(MonthFigure(stringResource(R.string.budget_assigned), row.assigned))
                add(MonthFigure(stringResource(if (card) R.string.budget_activity else R.string.report_spending), if (card) row.activity else row.spending))
                add(MonthFigure(stringResource(R.string.budget_available), row.available, tone = true))
                if (ending != null) add(MonthFigure(stringResource(R.string.available_at_the_end_of_month, monthAbbrev(from)), ending, tone = true))
            }, view)
        }
        if (asleep && until != null) SnoozeNote(until, open.last().loan, open.last().status == "underfunded", Modifier.clip(RoundedCornerShape(14.dp))) {
            SnoozeButton(stringResource(R.string.end_snooze), true, { view.snooze(id, from, editor.end, false) })
        } else if (can) {
            val adds = base.addsUp(id, from)
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                AmountStepper(if (bare) view.name(id) + " · " + spanName(from, editor.end) else stringResource(if (single) R.string.target_label else R.string.target_each_month), editor, view.currency, target)
                val targets = if (single) emptyList() else PlanPeriods.months(from, editor.end).map { base.target(id, it) }
                if (targets.toSet().size > 1) QuietWords(stringResource(R.string.now_from_low_to_high, view.money(targets.min()), view.money(targets.max())))
            }
            if (!tight) {
                val before = shiftMonth(from, -1)
                val previous = base.target(id, before)
                QuickAmounts(editor, buildList {
                    if (previous != target) add(stringResource(R.string.same_as_month, monthAbbrev(before)) to previous)
                    addAll(PlanAmounts.tenPercent(target))
                })
            }
            if (adds) {
                val short = monthAbbrev(from)
                val label = stringResource(R.string.which_months)
                Segmented(listOf(PlanSpan.Only.name to stringResource(R.string.only_month, short), PlanSpan.On.name to stringResource(R.string.from_month_on, short),
                    PlanSpan.Several.name to stringResource(R.string.plan_several_months)), editor.span.name, { editor.span = PlanSpan.valueOf(it); if (editor.through <= from) editor.through = shiftMonth(from, 1) },
                    Modifier.semantics { contentDescription = label })
                AnimatedVisibility(editor.span == PlanSpan.Several, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) {
                    MonthField(editor.through, { editor.through = it }, stringResource(R.string.date_through),
                        MonthLimits(earliest = YearMonth.parse(from).plusMonths(1), latest = YearMonth.parse(from).plusMonths(PlanPeriods.MAX_MONTHS - 1L)))
                }
            }
            FormError(editor.problem)
            Outcome(view, id)
        } else Text(PlannerRules.notPlanned(category) ?: if (from <= view.current) stringResource(R.string.what_happened_or_is_happening_now_targets_can, monthLabel(shiftMonth(view.current, 1)))
            else stringResource(R.string.its_target_saves_up_by_a_date_so_it_changes_from), color = ur.text2, style = MaterialTheme.typography.bodyMedium)
        if (!tight && snoozable) SnoozeButton(stringResource(if (open.last().loan) R.string.snooze_extra_payment else if (single) R.string.target_snooze else R.string.snooze_these_months), false,
            { view.snooze(id, from, editor.end, true) }, Modifier.fillMaxWidth())
        if (!tight) Links(buildList {
            // This month's target, or a first one, is the Budget page's to change: a card's and a linked loan's come from the card and the loan.
            if (single && !card && !PlannerRules.isLoan(category) && (from == view.current || !PlannerRules.plannable(category)))
                add(stringResource(if (PlannerRules.plannable(category)) R.string.target_edit else R.string.target_create) to { view.cancel(); view.editTarget(id) })
            if (single && base.startsIn(id, from)) base.entry(id, from)?.let { entry -> add(stringResource(R.string.remove_this_month_s_change) to { view.remove(id, entry) }) }
            if (view.state.focus == null && PlannerRules.canPlan(category)) add(stringResource(R.string.open_its_plan) to { view.openPlan(id, fromCalendar = true) })
        })
    }
    EditorFoot(editor) {
        if (!can || asleep) SecondaryButton(stringResource(R.string.common_close), { view.cancel() }, Modifier.fillMaxWidth()) else KeepButtons(view)
    }
}

/** Taking back what's typed, or keeping it among the changes not applied yet. */
@Composable
internal fun KeepButtons(view: PlannerView) = EvenOrStacked(Modifier.fillMaxWidth()) {
    SecondaryButton(stringResource(R.string.common_cancel), { view.cancel() })
    PrimaryButton(stringResource(if (view.trial != null) R.string.keep_this_change else R.string.common_done), { view.keep() }, enabled = view.problem == null)
}

@Composable
private fun Links(links: List<Pair<String, () -> Unit>>) {
    @OptIn(ExperimentalLayoutApi::class)
    if (links.isNotEmpty()) FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
        links.forEach { (words, go) -> TextButton(go, contentPadding = PaddingValues(0.dp)) { Text(words, color = ur.accent, fontWeight = FontWeight.SemiBold) } }
    }
}

@Composable
internal fun QuietWords(text: String) = Text(text, Modifier.spokenAmounts(text), color = ur.muted, style = MaterialTheme.typography.bodySmall)

private class MonthFigure(val label: String, val amount: Long, val tone: Boolean = false)

/** A month's figures side by side, as many to a row as fit whole. */
@Composable
private fun FigureGrid(figures: List<MonthFigure>, view: PlannerView) {
    val widest = figures.maxOf { view.money(it.amount).length }
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val each = (10.dp * widest * LocalDensity.current.fontScale).coerceAtLeast(92.dp)
        val across = (maxWidth / each).toInt().coerceIn(1, 4).let { if (figures.size == 4 && it == 3) 2 else it }
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            figures.chunked(across).forEach { line ->
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    line.forEach { figure ->
                        Column(Modifier.weight(1f).semantics(mergeDescendants = true) {}) {
                            Text(figure.label, color = ur.muted, style = MaterialTheme.typography.bodySmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
                            Rolling(view.money(figure.amount)) { Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.titleSmall.merge(Tabular), maxLines = 1,
                                color = if (figure.tone && figure.amount < 0) ur.negative else ur.text) }
                        }
                    }
                    repeat(across - line.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        }
    }
}

/** An amount typed on the keypad (a tap on it), or stepped by − and + to the next round figure from what it is, or from [from] while nothing's typed. */
@Composable
private fun AmountStepper(label: String, editor: PlanEditor, currency: String, from: Long) {
    val step = { up: Boolean -> editor.choose(PlanAmounts.stepped(editor.amount ?: from, up)) }
    LaunchedEffect(editor.pad.text) { editor.problem = null }
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(label, color = ur.muted, style = MaterialTheme.typography.bodySmall)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            RoundIconButton(Icons.Outlined.Remove, stringResource(R.string.chart_less), { step(false) })
            val edge by animateColorAsState(if (editor.typing) ur.accent else Color.Transparent, label = "typing")
            Box(Modifier.weight(1f).heightIn(min = 52.dp).clip(RoundedCornerShape(14.dp)).background(if (editor.typing) ur.accentSoft else fieldFill()).border(1.5.dp, edge, RoundedCornerShape(14.dp))
                .clickable(role = Role.Button, onClickLabel = label) { editor.typing = !editor.typing }.padding(horizontal = 10.dp).testTag("planner-amount"), contentAlignment = Alignment.Center) {
                PadAmount(editor.pad, currency, color = if (editor.typing) ur.accent else ur.text, large = 26.sp)
            }
            RoundIconButton(Icons.Outlined.Add, stringResource(R.string.chart_more), { step(true) })
        }
    }
}

/** Amounts a tap away, under the amount: the one that's typed lit. */
@Composable
private fun QuickAmounts(editor: PlanEditor, choices: List<Pair<String, Long>>) {
    if (choices.isNotEmpty()) Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        choices.forEach { (label, amount) ->
            val lit = editor.touched && editor.amount == amount
            Box(Modifier.revealed(amount, lit)) { FilterPill(label, lit, { editor.choose(amount) }) }
        }
    }
}

/**
 * What a change being tried does, under its fields: [lead] (what it changes, if the form says it) and
 * the category's Available at the plan's end before and after, with the month it would end short, or
 * the shortfall it covers. With nothing tried, where Available ends up as it is.
 */
@Composable
internal fun Outcome(view: PlannerView, categoryId: String, lead: (@Composable () -> Unit)? = null) {
    val was = view.base.outcome(categoryId)
    val now = view.plan.outcome(categoryId)
    val trying = view.trial != null
    val slow = heldFor(view.working)
    val short = now.short
    val covered = was.short
    val fill by animateColorAsState(when { trying && short != null -> ur.negativeSoft; trying && covered != null -> ur.positiveSoft; else -> fieldFill() }, label = "outcome")
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(fill).animateContentSize().padding(horizontal = 14.dp, vertical = 10.dp)
        .semantics { liveRegion = LiveRegionMode.Polite }.testTag("planner-outcome"), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        if (trying) lead?.invoke()
        val end = now.endMonth
        when {
            view.problem != null -> Text(stringResource(R.string.this_can_t_be_applied_reason, view.problem), color = ur.negative, style = MaterialTheme.typography.bodySmall)
            slow -> QuietWords(stringResource(R.string.working_it_out))
            end != null -> BesideOrUnder(Modifier.fillMaxWidth(), startLines = 2, start = { QuietWords(stringResource(R.string.available_at_the_end_of_month, shortMonthLabel(end))) }) {
                Change(if (trying) was.end else null, now.end, view)
            }
        }
        if (short != null) stringResource(R.string.in_month_available_would_be_amount_short, monthLabel(short.month), view.money(short.amount)).let {
            Text(it, Modifier.spokenAmounts(it), color = if (trying) ur.negative else ur.warning, style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.SemiBold)
        } else if (trying && covered != null) Text(stringResource(R.string.that_covers_the_shortfall_in_month, monthLabel(covered.month)), color = ur.positive, style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.SemiBold)
    }
}

/** A figure going from one amount to another: the old one quiet, an arrow, the new one in bold. */
@Composable
private fun Change(from: Long?, to: Long, view: PlannerView) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        if (from != null && from != to) {
            QuietWords(view.money(from))
            Icon(Icons.AutoMirrored.Outlined.ArrowForward, null, Modifier.size(14.dp), tint = ur.muted)
        }
        Rolling(view.money(to), align = Alignment.CenterEnd) { Text(it, Modifier.spokenAmounts(it), color = if (to < 0) ur.negative else ur.text, style = MaterialTheme.typography.bodyMedium.merge(Tabular), fontWeight = FontWeight.Bold, maxLines = 1) }
    }
}

/** One of a plan's tools: a new target from a month on, something extra one month, or saving up for something by a month. */
@Composable
private fun ColumnScope.ToolEditor(view: PlannerView, editor: PlanEditor, category: JSONObject) {
    val id = editor.categoryId
    val base = view.base
    val next = shiftMonth(view.current, 1)
    val kind = editor.kind
    val target = base.target(id, editor.from)
    if (kind == PlanEditing.Change) LaunchedEffect(target, editor.touched) { if (!editor.touched && editor.pad.cents != target) editor.pad.set(target) }
    val amount = editor.amount
    val tight = close(editor)
    if (!bare(editor)) EditorHead(stringResource(when (kind) { PlanEditing.Change -> R.string.change_the_target_from_a_month; PlanEditing.OneOff -> R.string.add_a_one_off; else -> R.string.save_up_for_something }),
        category.text("name"), { view.cancel() })
    EditorBody {
        if (!tight) QuietWords(stringResource(when (kind) {
            PlanEditing.Change -> R.string.its_kind_of_target_stays_the_same_the_amount
            PlanEditing.OneOff -> R.string.that_month_s_target_goes_up_by_this_much_and
            else -> R.string.spread_over_the_months_until_then_and_back_after
        }))
        AmountStepper(stringResource(when (kind) { PlanEditing.Change -> R.string.new_target; PlanEditing.OneOff -> R.string.extra_in_that_month; else -> R.string.what_it_costs }), editor, view.currency,
            if (kind == PlanEditing.Change) target else 0)
        if (kind == PlanEditing.Change && !tight) QuickAmounts(editor, PlanAmounts.tenPercent(target))
        MonthField(editor.from, { editor.from = it }, stringResource(when (kind) { PlanEditing.Change -> R.string.target_change_from_label; PlanEditing.OneOff -> R.string.period_month; else -> R.string.target_needed_by }),
            MonthLimits(earliest = YearMonth.parse(next)))
        // Something extra adds to a target that asks for an amount each month, in the month it's for.
        val adds = kind == PlanEditing.Change || base.addsUp(id, if (kind == PlanEditing.Save) next else editor.from)
        FormError(editor.problem ?: if (adds) null else stringResource(R.string.a_one_off_adds_to_a_target_that_asks_for_an))
        Outcome(view, id) {
            if (amount != null) {
                if (kind == PlanEditing.Save) stringResource(R.string.amount_more_a_month_from_from_through_month_then, view.money(PlanAmounts.perMonth(amount, next, editor.from)), shortMonthLabel(next), shortMonthLabel(editor.from)).let {
                    Text(it, Modifier.spokenAmounts(it), color = ur.text, style = MaterialTheme.typography.bodyMedium)
                } else BesideOrUnder(Modifier.fillMaxWidth(), start = { QuietWords(stringResource(if (kind == PlanEditing.Change) R.string.from_month_on else R.string.only_month, shortMonthLabel(editor.from))) }) {
                    Change(target, if (kind == PlanEditing.Change) amount else target + amount, view)
                }
            }
        }
    }
    EditorFoot(editor) {
        EvenOrStacked(Modifier.fillMaxWidth()) {
            SecondaryButton(stringResource(R.string.common_cancel), { view.cancel() })
            val nothing = view.trial == null && (kind != PlanEditing.Change || !editor.touched)
            PrimaryButton(stringResource(if (view.trial != null) R.string.keep_this_change else R.string.common_done), {
                if (nothing && kind != PlanEditing.Change && editor.amount == null) editor.problem = Words[R.string.assistant_amount_required] else view.keep()
            }, enabled = view.problem == null)
        }
    }
}

/**
 * The income expected in a month. This month's is the budget's own figure, which every month without a
 * change expects; a later month's changes it for that month only, or from then on. Saved at once,
 * with Undo, as the budget's own page saves it.
 */
@Composable
private fun ColumnScope.IncomeEditor(view: PlannerView, editor: PlanEditor) {
    val month = editor.from
    val later = month > view.current
    val was = view.income(month)
    var busy by remember { mutableStateOf(false) }
    val entry = view.saved.incomeChanges.firstOrNull { !it.removed && month in it.froms }
    fun save(amount: Long?) {
        busy = true
        editor.problem = null
        view.saveIncome(PlanEdit.Income(month, amount, later && editor.span == PlanSpan.Only)) { busy = false; editor.problem = it }
    }
    if (!bare(editor)) EditorHead(if (later) stringResource(R.string.income_expected_in_month, monthLabel(month)) else stringResource(R.string.expected_income), null, { view.cancel() })
    EditorBody {
        if (!later) {
            QuietWords(stringResource(R.string.the_income_you_expect_each_month_to_compare_with))
            view.plan.month(month)?.income?.let { if (!editor.typing) FigureGrid(listOf(MonthFigure(stringResource(R.string.unassigned_income), it)), view) }
        }
        AmountStepper(stringResource(R.string.expected_income), editor, view.currency, was ?: 0)
        if (later) Segmented(listOf(PlanSpan.Only.name to stringResource(R.string.only_month, monthAbbrev(month)), PlanSpan.On.name to stringResource(R.string.from_month_on, monthAbbrev(month))),
            editor.span.name, { editor.span = PlanSpan.valueOf(it) })
        FormError(editor.problem)
        if (later && entry != null && !editor.typing) Links(listOf(stringResource(R.string.remove_this_month_s_change) to { if (!busy) save(null) }))
    }
    EditorFoot(editor) {
        EvenOrStacked(Modifier.fillMaxWidth()) {
            SecondaryButton(stringResource(R.string.common_cancel), { view.cancel() })
            PrimaryButton(stringResource(R.string.common_save), {
                val amount = editor.amount
                if (amount == null) editor.problem = Words[R.string.assistant_amount_required] else if (amount == was) view.cancel() else save(amount)
            }, enabled = !busy)
        }
    }
}
