package app.urbudget.nativeapp.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.BarChart
import androidx.compose.material.icons.outlined.UnfoldMore
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.BudgetPlan
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.MonthLimits
import app.urbudget.nativeapp.PlanAmounts
import app.urbudget.nativeapp.PlanCell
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
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import java.time.YearMonth
import kotlin.math.roundToInt

/*
 * What's being changed on a phone's planner: a category's month (or several), the income, or something
 * to save up for. It comes up over the page's foot with the bars still in view, and in use, over it:
 * they show the plan with what's typed as it's typed. On an open Fold it has the far side. Its own
 * button saves it, with Undo; going on to anything else lets it go.
 */

/**
 * The editor over the page's foot, neither dimming nor holding the page. A drag down on its handle lets
 * it go. It grows to [max]; on a table ([flat]) it's the whole flat half. [height] hears how much of the
 * page it covers.
 */
@Composable
internal fun PlanAheadSheet(view: PlannerView, editor: PlanEditor?, modifier: Modifier, max: Dp, flat: Boolean, height: (Dp) -> Unit) {
    // What was open stays drawn, as it was, while it slides away.
    val last = remember { arrayOfNulls<Pair<PlannerView, PlanEditor>>(1) }
    if (editor != null) last[0] = view to editor
    val label = stringResource(R.string.sheet_pane)
    val density = LocalDensity.current
    val scope = rememberCoroutineScope()
    val pulled = remember { Animatable(0f) }
    LaunchedEffect(editor) { if (editor != null) pulled.snapTo(0f) }
    AnimatedVisibility(editor != null, modifier, enter = slideInVertically(spring(dampingRatio = .9f, stiffness = 420f)) { it } + fadeIn(tween(120)), exit = slideOutVertically(tween(PanelOut)) { it } + fadeOut(tween(PanelOut))) {
        val (seen, open) = last[0] ?: return@AnimatedVisibility
        val enough = with(density) { 84.dp.toPx() }
        val pull = Modifier.draggable(rememberDraggableState { by -> scope.launch { pulled.snapTo((pulled.value + by).coerceAtLeast(0f)) } }, Orientation.Vertical,
            onDragStopped = { speed -> if (pulled.value > enough || speed > 1200f && pulled.value > 0f) view.cancel() else pulled.animateTo(0f, spring(stiffness = 500f)) })
        Column(Modifier.widthIn(max = ReadableWidth + 16.dp).fillMaxWidth().then(if (flat) Modifier.height(max) else Modifier.heightIn(max = max)).offset { IntOffset(0, pulled.value.roundToInt()) }
            .padding(start = 8.dp, end = 8.dp, top = if (flat) 6.dp else 0.dp, bottom = 8.dp).floatingPanel(ur.surface, ur.dark, ur.border)
            .semantics { paneTitle = label }.testTag("planner-panel").animateContentSize(spring(dampingRatio = .9f, stiffness = 500f)).onSizeChanged { height(with(density) { it.height.toDp() } + 8.dp) }) {
            Box(pull.fillMaxWidth().height(22.dp), contentAlignment = Alignment.Center) { Box(Modifier.size(36.dp, 5.dp).clip(CircleShape).background(ur.borderStrong)) }
            CompositionLocalProvider(LocalSheet provides true, LocalSheetFills provides flat, LocalEditorRoom provides max, LocalContentColor provides ur.text) { PlanAheadEditor(seen, open) }
        }
    }
}

/** What's in it, over the page or beside it alike. */
@Composable
internal fun ColumnScope.PlanAheadEditor(view: PlannerView, editor: PlanEditor) = key(editor) {
    val category = view.categories[editor.categoryId]
    when {
        editor.kind == PlanEditing.Income -> AheadIncome(view, editor)
        editor.kind == PlanEditing.Save -> AheadSaving(view, editor, category)
        // Begun beside the grid, before the window became a phone's.
        editor.kind != PlanEditing.Month || category == null -> EditorContent(view, editor)
        else -> AheadMonth(view, editor, category)
    }
}

/** What a month would leave, as it was and with what's typed. */
@Composable
private fun LeftLine(view: PlannerView, before: BudgetPlan, month: String) {
    val was = left(before, month)
    val now = if (view.trial == null) was else left(view.plan, month)
    if (now != null) BesideOrUnder(Modifier.fillMaxWidth(), start = { QuietWords(stringResource(R.string.month_leaves, Money.monthName(YearMonth.parse(month)))) }) { Change(if (view.trial == null) null else was, now, view) }
}

private fun left(plan: BudgetPlan, month: String): Long? = plan.outlook.month(month)?.left

/** A category's month, or several: its target, what that does, and saving or snoozing it. */
@Composable
private fun ColumnScope.AheadMonth(view: PlannerView, editor: PlanEditor, category: JSONObject) {
    val id = editor.categoryId
    val base = view.base
    val from = editor.from
    val several = editor.span == PlanSpan.Several
    val can = base.editable(category, from, editor.end)
    val rows = PlanPeriods.months(from, editor.end).mapNotNull { base.row(it, id) }
    val snoozable = rows.any { it.snooze == false }
    val asleep = !snoozable && rows.any { it.snooze == true }
    val until = rows.lastOrNull()?.snoozedUntil
    val loan = rows.lastOrNull()?.loan == true
    val adds = base.addsUp(id, from)
    // Until it's touched the amount is the target in the month.
    val target = base.target(id, from)
    LaunchedEffect(target, editor.touched) { if (!editor.touched && editor.pad.cents != target) editor.pad.set(target) }
    val bare = bare(editor)
    val cell = PlannerRules.cell(view.plan.row(from, id))
    if (!bare) EditorHead(view.name(id), spanName(from, editor.end), { view.cancel() }) { if (!several && (cell == PlanCell.Overspent || cell == PlanCell.Snoozed)) StatePill(cell, planned = true) }
    EditorBody {
        if (asleep && until != null) SnoozeNote(until, loan, rows.last().status == "underfunded", Modifier.clip(RoundedCornerShape(14.dp)))
        else if (can) {
            AmountStepper(if (bare) view.name(id) + " · " + spanName(from, editor.end) else stringResource(if (several) R.string.target_each_month else R.string.target_label), editor, view.currency, target)
            if (!editor.typing) {
                val before = shiftMonth(from, -1)
                val previous = base.target(id, before)
                val usual = base.usualFor(id)?.let { PlanAmounts.usualTarget(it.amount) } ?: 0
                QuickAmounts(editor, buildList {
                    if (adds && usual > 0 && usual != target) add(stringResource(R.string.usually_spends_amount, view.money(usual)) to usual)
                    if (previous != target) add(stringResource(R.string.same_as_month, monthAbbrev(before)) to previous)
                    addAll(PlanAmounts.tenPercent(target))
                })
                if (adds && !several) WhichMonths(editor)
            }
            FormError(editor.problem)
            // It keeps money from month to month, so where that ends up matters.
            val first = base.outlook.months.firstOrNull()?.month
            val keeps = base.outcome(id).let { it.endMonth != null && it.end != first?.let { month -> base.row(month, id) }?.available }
            Outcome(view, id, ends = keeps, lead = if (left(base, from) == null) null else ({ LeftLine(view, base, from) }))
        } else Text(PlannerRules.notPlanned(category) ?: stringResource(R.string.its_target_saves_up_by_a_date_so_it_changes_from), color = ur.text2, style = MaterialTheme.typography.bodyMedium)
    }
    EditorFoot(editor) {
        val year = PlannerRules.canPlan(category) && view.state.focus != id
        // A first target is the Budget page's to give: a card's and a linked loan's come from the card and the loan.
        val first = !can && !asleep && !PlannerRules.isCard(category) && !PlannerRules.isLoan(category) && !PlannerRules.plannable(category)
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (can && !asleep) PrimaryButton(stringResource(R.string.common_save), { view.keep() }, Modifier.fillMaxWidth(), enabled = view.trial != null && view.problem == null)
            if (first) PrimaryButton(stringResource(R.string.target_create), { view.cancel(); view.editTarget(id) }, Modifier.fillMaxWidth())
            if (asleep || snoozable || year) EvenOrStacked(Modifier.fillMaxWidth()) {
                if (asleep) SnoozeButton(stringResource(R.string.end_snooze), true, { view.snooze(id, from, editor.end, false) })
                else if (snoozable) SnoozeButton(stringResource(if (loan) R.string.snooze_extra_payment else R.string.snooze), false, { view.snooze(id, from, editor.end, true) })
                if (year) SecondaryButton(stringResource(R.string.its_year), { view.openPlan(id, fromCalendar = true) }, icon = Icons.Outlined.BarChart, color = ur.accent)
            }
        }
    }
}

/** Only the month, or from it on. */
@Composable
private fun WhichMonths(editor: PlanEditor) {
    val month = monthAbbrev(editor.from)
    val label = stringResource(R.string.which_months)
    Segmented(listOf(PlanSpan.Only.name to stringResource(R.string.only_month, month), PlanSpan.On.name to stringResource(R.string.from_month_on, month)), editor.span.name, { editor.span = PlanSpan.valueOf(it) },
        Modifier.semantics { contentDescription = label })
}

/** The income expected each month, or in one of them. */
@Composable
private fun ColumnScope.AheadIncome(view: PlannerView, editor: PlanEditor) {
    val month = editor.from
    val later = month > view.current
    val changed = view.saved.incomeChanges.any { !it.removed && month in it.froms }
    if (!bare(editor)) EditorHead(stringResource(R.string.expected_income), if (later) monthLabel(month) else stringResource(R.string.the_income_you_expect_each_month_to_compare_with), { view.cancel() })
    EditorBody {
        AmountStepper(stringResource(R.string.expected_income), editor, view.currency, view.saved.income(month) ?: 0)
        if (later && !editor.typing) WhichMonths(editor)
        FormError(editor.problem)
        if (later) LeftLine(view, view.saved, month)
    }
    EditorFoot(editor) {
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            PrimaryButton(stringResource(R.string.common_save), { editor.save(view) }, Modifier.fillMaxWidth(), enabled = !editor.busy)
            if (later && changed) SecondaryButton(stringResource(R.string.remove_this_month_s_change), { editor.save(view, null) }, Modifier.fillMaxWidth(), enabled = !editor.busy)
        }
    }
}

/** Saving up for something: what it costs, in which category, and by when. */
@Composable
private fun ColumnScope.AheadSaving(view: PlannerView, editor: PlanEditor, category: JSONObject?) {
    val base = view.base
    val next = shiftMonth(view.current, 1)
    val amount = editor.amount?.takeIf { it > 0 }
    // From a category's own page, it's for that one.
    val fixed = view.state.focus != null
    // It adds to a target that asks for an amount each month.
    val refusal = if (category != null && !base.addsUp(editor.categoryId, next)) stringResource(R.string.a_one_off_adds_to_a_target_that_asks_for_an) else null
    if (!bare(editor)) EditorHead(stringResource(R.string.save_up_for_something), if (fixed) category?.text("name") else stringResource(R.string.split_over_the_months_until_you_need_it), { view.cancel() })
    EditorBody {
        AmountStepper(stringResource(R.string.what_it_costs), editor, view.currency, 0)
        if (!editor.typing) {
            if (!fixed) CategoryField(view, category) { editor.categoryId = it; editor.problem = null }
            MonthField(editor.from, { editor.from = it }, stringResource(R.string.target_needed_by), MonthLimits(earliest = YearMonth.parse(next), latest = YearMonth.parse(view.current).plusMonths(PlanPeriods.MAX_MONTHS.toLong())))
        }
        FormError(editor.problem ?: refusal.takeIf { amount != null })
        if (amount != null && refusal == null) stringResource(R.string.amount_more_a_month_from_from_through_month_then, view.money(PlanAmounts.perMonth(amount, next, editor.from)), shortMonthLabel(next), shortMonthLabel(editor.from)).let {
            Rolling(it) { words -> Text(words, Modifier.spokenAmounts(words), color = ur.text2, style = MaterialTheme.typography.bodyMedium) }
        }
    }
    EditorFoot(editor) {
        PrimaryButton(stringResource(R.string.common_save), {
            when {
                amount == null -> editor.problem = Words[R.string.assistant_amount_required]
                category == null -> editor.problem = Words[R.string.category_choose_a]
                refusal == null -> view.keep()
            }
        }, Modifier.fillMaxWidth(), enabled = view.problem == null)
    }
}

/** The category it's for, of those whose target adds up month to month, so asking for more puts more aside. */
@Composable
private fun CategoryField(view: PlannerView, category: JSONObject?, choose: (String) -> Unit) {
    var picking by remember { mutableStateOf(false) }
    val choice = stringResource(R.string.category_choose_a)
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(fieldFill()).clickable(role = Role.Button, onClickLabel = choice) { picking = true }.padding(start = 16.dp, end = 12.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(stringResource(R.string.category_label), color = ur.muted, style = MaterialTheme.typography.bodySmall)
            Text(category?.text("name")?.let(Money::own) ?: choice, color = if (category == null) ur.accent else ur.text, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Icon(Icons.Outlined.UnfoldMore, null, Modifier.size(20.dp), tint = ur.muted)
    }
    if (picking) {
        val offered = remember(view.budget, view.planned, view.base) {
            JSONObject(view.budget, view.budget.keys().asSequence().toList().toTypedArray()).put("categories", JSONArray(view.planned.filter { view.base.addsUp(it.text("id"), shiftMonth(view.current, 1)) }))
        }
        CategoryPickerSheet(offered, view.summary, view.current, category?.text("id").orEmpty(), choice, onPick = { picking = false; choose(it) }) { picking = false }
    }
}
