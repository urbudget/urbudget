package app.urbudget.nativeapp.ui

import android.os.SystemClock
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.Undo
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.Saver
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.coerceIn
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.urbudget.nativeapp.BudgetPlan
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.PlanEdit
import app.urbudget.nativeapp.PlanEditing
import app.urbudget.nativeapp.PlanEntry
import app.urbudget.nativeapp.PlanPeriods
import app.urbudget.nativeapp.PlanShow
import app.urbudget.nativeapp.PlanSpan
import app.urbudget.nativeapp.PlanStep
import app.urbudget.nativeapp.PlanSteps
import app.urbudget.nativeapp.PlanTrial
import app.urbudget.nativeapp.PlannerRules
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Words
import app.urbudget.nativeapp.editable
import app.urbudget.nativeapp.parsePlan
import app.urbudget.nativeapp.shiftMonth
import kotlinx.coroutines.delay
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import kotlin.math.abs

/*
 * The Budget calendar and a category's plan (Requests 72 and 73): a budget's months over a period,
 * category by category. Months up to this one are what happened; later ones are rolled forward by the
 * engine (plan.rs) from the targets, with scheduled transactions, bills and everyday spending as the
 * Forecast expects them. The plan is the targets: what's changed here isn't saved until Apply saves it
 * all as target changes, in one step with one Undo. PlannerModel.kt has its rules, and the desktop's
 * planner (desktop/src/Planner.tsx) the same ones.
 *
 * On a phone the calendar or the plan is the page, and what's edited is a panel at its foot with the
 * calendar still in view, and in use, over it. With room (a tablet, an open Fold, a phone on its side)
 * the panel stands beside the calendar; a hinge is never crossed, and on a table the panel is the flat
 * half. What's open, what's typed and the changes not applied yet are held by PlannerState, above all
 * of that, so folding, turning and coming back to the app leave them as they were.
 */

/** What's being changed: a month of a category or several, one of its plan's tools, or a month's expected income. */
@Stable
internal class PlanEditor(val kind: PlanEditing, val categoryId: String, from: String, through: String = from, span: PlanSpan = PlanSpan.Only, cents: Long? = null) {
    /** The month it's for, or the first of several; a tool's month (Needed by, for saving up). */
    var from by mutableStateOf(from)
    var through by mutableStateOf(through)
    var span by mutableStateOf(span)
    val pad = PadState(cents)
    /** Whether an amount was chosen (− and +, a quick amount); until then, or a digit, it follows the target there is. */
    var chosen by mutableStateOf(false)
    /** Whether the keypad is up. */
    var typing by mutableStateOf(false)
    var problem by mutableStateOf<String?>(null)
    val touched: Boolean get() = chosen || !pad.fresh && pad.text.isNotEmpty()
    /** What's typed, as an amount: null while nothing is, or it's a sum that doesn't work out. */
    val amount: Long? get() = if (pad.text.isBlank()) null else pad.cents?.let(::abs)
    /** The last month it's for. */
    val end: String get() = if (span == PlanSpan.Several) maxOf(from, through) else from
    fun choose(cents: Long) { pad.set(cents); chosen = true; problem = null }

    fun json(): JSONObject = JSONObject().put("kind", kind.name).put("categoryId", categoryId).put("from", from).put("through", through).put("span", span.name)
        .put("text", pad.text).put("fresh", pad.fresh).put("chosen", chosen).put("typing", typing)

    companion object {
        fun parse(json: JSONObject): PlanEditor = PlanEditor(PlanEditing.valueOf(json.getString("kind")), json.getString("categoryId"), json.getString("from"),
            json.getString("through"), PlanSpan.valueOf(json.getString("span"))).apply {
            pad.text = json.getString("text"); pad.fresh = json.getBoolean("fresh"); chosen = json.getBoolean("chosen"); typing = json.getBoolean("typing")
        }
    }
}

/** What the planner shows and holds, for as long as it's open: kept through a rotation, a fold, and the app being closed behind another. */
@Stable
internal class PlannerState(focus: String? = null) {
    /** The category whose plan is open; the calendar with none. */
    var focus by mutableStateOf(focus)
    /** Whether that plan was opened from the calendar, which Back then goes to. */
    var fromCalendar by mutableStateOf(focus == null)
    var preset by mutableStateOf(PlanPeriods.presets.first())
    /** The months chosen, first and last, while the period is "Months you chose". */
    var custom by mutableStateOf<Pair<String, String>?>(null)
    var show by mutableStateOf(PlanShow.Target)
    var filter by mutableStateOf("all")
    /** How later months count everyday spending: as targets ask, or as recent months went ("usual"). */
    var spending by mutableStateOf("targets")
    var folded by mutableStateOf(emptySet<String>())
    /** The changes not applied yet, in the steps they were made in. */
    var steps by mutableStateOf(emptyList<PlanStep>())
    var editor by mutableStateOf<PlanEditor?>(null)
    /** A way to cover a shortfall, shown in the plan before it's kept. */
    var covering by mutableStateOf<PlanEdit?>(null)
    /** The month shown day by day. */
    var days by mutableStateOf<String?>(null)
    /** Leaving with changes not applied: asked what to do with them. */
    var asking by mutableStateOf(false)

    fun period(current: String): Pair<String, String> = custom?.takeIf { preset == PlanPeriods.CUSTOM } ?: PlanPeriods.of(preset, current)
    fun choose(period: Pair<String, String>) { custom = period; preset = PlanPeriods.CUSTOM }

    companion object {
        val Saver: Saver<PlannerState?, String> = Saver(save = { state ->
            if (state == null) "" else JSONObject().put("focus", state.focus).put("fromCalendar", state.fromCalendar).put("preset", state.preset)
                .put("from", state.custom?.first).put("to", state.custom?.second).put("show", state.show.name).put("filter", state.filter).put("spending", state.spending)
                .put("folded", JSONArray(state.folded.toList())).put("steps", PlanSteps.write(state.steps)).put("editor", state.editor?.json())
                .put("covering", state.covering?.json()).put("days", state.days).put("asking", state.asking).toString()
        }, restore = { text ->
            if (text.isEmpty()) null else runCatching {
                val json = JSONObject(text)
                fun word(key: String) = json.optString(key).ifEmpty { null }
                PlannerState(word("focus")).apply {
                    fromCalendar = json.getBoolean("fromCalendar"); preset = json.getString("preset")
                    word("from")?.let { from -> word("to")?.let { to -> custom = from to to } }
                    show = PlanShow.valueOf(json.getString("show")); filter = json.getString("filter"); spending = json.getString("spending")
                    folded = json.getJSONArray("folded").let { a -> List(a.length()) { a.getString(it) } }.toSet()
                    steps = PlanSteps.read(json.getString("steps"))
                    editor = json.optJSONObject("editor")?.let(PlanEditor::parse); covering = json.optJSONObject("covering")?.let(PlanEdit::parse)
                    days = word("days"); asking = json.getBoolean("asking")
                }
            }.getOrNull()
        })
    }
}

/** The plans worked out for one budget, day, period and choice of spending, by the edits in them: going back to one asks nothing. */
private class PlanCache {
    private val plans = object : LinkedHashMap<String, BudgetPlan>(16, .75f, true) {
        override fun removeEldestEntry(eldest: Map.Entry<String, BudgetPlan>): Boolean = size > 12
    }
    @Synchronized operator fun get(edits: String): BudgetPlan? = plans[edits]
    @Synchronized operator fun set(edits: String, plan: BudgetPlan) { plans[edits] = plan }
}

/** No changes: the plan as it's saved. */
private const val NoEdits = "[]"

/** The plan just applied, shown until the budget's own comes back with it, so the squares don't flash back to what they were. */
private class Landing(val before: JSONObject, val plan: BudgetPlan)

/**
 * The planner as its pages see it. [saved]: the budget's own plan; [base]: with the changes kept here
 * in it, which every change starts from; [plan]: with what's being tried too, which the pages show.
 */
@Stable
internal class PlannerView(
    val vm: BudgetViewModel, val budget: JSONObject, val summary: JSONObject?, val currency: String, val state: PlannerState, val today: String,
    val period: Pair<String, String>, val saved: BudgetPlan, val base: BudgetPlan, val plan: BudgetPlan,
    /** What's being tried, and whether the plan shown has it yet; [problem], why it can't. */
    val trial: PlanEdit?, val working: Boolean, val problem: String?,
    /** The budget's groups in its own order, less hidden categories; and those with a plan to open. */
    val groups: List<Pair<String, List<JSONObject>>>, val categories: Map<String, JSONObject>, val planned: List<JSONObject>,
    /** Saves a month's expected income at once; why it couldn't goes to the callback. */
    val saveIncome: (PlanEdit.Income, failed: (String) -> Unit) -> Unit,
    /** Opens the Budget page's own target editor, for this month's target or a category's first. */
    val editTarget: (String) -> Unit,
) {
    val current: String get() = plan.currentMonth
    /** Whether the plan shown has changes in it that aren't applied. */
    val changed: Boolean get() = plan !== saved
    fun money(cents: Long): String = money(cents, currency)
    fun name(id: String): String = categories[id]?.text("name").orEmpty()

    /** Keeps what's being tried among the changes, and closes its editor. False while what's typed isn't an amount. */
    fun keep(): Boolean {
        val editor = state.editor
        if (editor != null && editor.pad.text.isNotBlank() && editor.pad.cents == null) { editor.problem = Words[R.string.assistant_amount_required]; return false }
        trial?.let { state.steps += listOf(listOf(it)) }
        cancel()
        return true
    }

    /** Going on to something else keeps what's typed; a way to cover a shortfall was only being looked at. */
    private fun settle(): Boolean = if (state.covering != null) { state.covering = null; true } else keep()

    /** Takes back what's being tried. */
    fun cancel() { state.editor = null; state.covering = null }

    /**
     * Opens a category's month, or several, in the editor, keeping what the one open had typed; the
     * month that's open already is kept and closed, as its button would. A month where a change starts
     * opens on that change (from it on), any other on itself alone.
     */
    fun edit(categoryId: String, from: String, through: String = from) {
        val open = state.editor
        val same = open != null && open.kind == PlanEditing.Month && open.categoryId == categoryId && from >= open.from && through <= open.end
        val basis = if (open != null && trial != null) plan else base
        if (!settle() || same) return
        val several = from != through
        val on = !several && (basis.startsIn(categoryId, from) || !basis.addsUp(categoryId, from))
        state.days = null
        state.editor = PlanEditor(PlanEditing.Month, categoryId, from, if (several) through else shiftMonth(from, 1),
            if (several) PlanSpan.Several else if (on) PlanSpan.On else PlanSpan.Only, basis.target(categoryId, from))
    }

    fun editIncome(month: String) {
        val same = state.editor?.let { it.kind == PlanEditing.Income && it.from == month } == true
        if (!settle() || same) return
        val entry = saved.incomeChanges.firstOrNull { !it.removed && month in it.froms }
        // A change for that month only (one the month after puts back) opens as one.
        val only = month > current && (entry == null || entry.from == month && entry.froms.size > 1)
        state.days = null
        state.editor = PlanEditor(PlanEditing.Income, "", month, month, if (only) PlanSpan.Only else PlanSpan.On, income(month))
    }

    /** The income expected in a month from this one on. */
    fun income(month: String): Long? = saved.month(month)?.expectedIncome ?: saved.expectedIncome

    /** Opens one of the plan's tools: a new target starts from the one it replaces, the others from nothing. */
    fun open(tool: PlanEditing, categoryId: String) {
        if (!settle()) return
        val month = shiftMonth(current, if (tool == PlanEditing.Save) 6 else 1)
        state.editor = PlanEditor(tool, categoryId, month, cents = if (tool == PlanEditing.Change) base.target(categoryId, month) else null)
        if (tool != PlanEditing.Change) state.editor?.typing = true
    }

    fun openPlan(categoryId: String, fromCalendar: Boolean) {
        if (!settle()) return
        state.days = null
        state.focus = categoryId
        if (fromCalendar) state.fromCalendar = true
    }

    /** Another category's plan, from the one that's open: what was being tried on that one is taken back. */
    fun switchTo(categoryId: String) { cancel(); state.focus = categoryId }

    fun showDays(month: String) { if (settle()) state.days = month }

    /** Takes away a change ahead, with the one that puts the target back (PlanSteps.without). */
    fun remove(categoryId: String, entry: PlanEntry) { cancel(); state.steps = PlanSteps.without(state.steps, categoryId, entry, saved) }

    /** Snoozes a category's months, or ends their snoozes, keeping what the editor has typed. It closes: the moon in the square, and the changes to apply, are behind it. */
    fun snooze(categoryId: String, from: String, through: String, on: Boolean) {
        if (settle()) state.steps = PlanSteps.withSnooze(state.steps, categoryId, from, through, on, saved)
    }

    /** Keeps a change made with a button of the page's own. */
    fun add(edit: PlanEdit) { cancel(); state.steps += listOf(listOf(edit)) }
}

/** What [editor] asks of the plan as it's typed, or null while it changes nothing. */
private fun trialOf(editor: PlanEditor, base: BudgetPlan, category: JSONObject?): PlanEdit? = when {
    category == null || !editor.touched || editor.kind == PlanEditing.Income -> null
    editor.kind != PlanEditing.Month -> PlanTrial.tool(base, editor.kind, editor.categoryId, editor.from, editor.amount)
    !base.editable(category, editor.from, editor.end) -> null
    else -> PlanTrial.month(base, editor.categoryId, editor.from, editor.through, editor.span, editor.amount)
}

/** The engine's `budget_plan` for a period, with changes in it. */
internal fun planParams(today: String, period: Pair<String, String>, spending: String, edits: String): JSONObject =
    JSONObject().put("today", today).put("from", period.first).put("to", period.second).put("spending", spending).put("edits", JSONArray(edits))

/** The engine's steps as the edits they are. */
private fun commands(plan: BudgetPlan): List<Pair<String, JSONObject>> = plan.steps.map { it.getString("method") to it.getJSONObject("params") }

@Composable
internal fun PlannerScreen(budget: JSONObject, summary: JSONObject?, vm: BudgetViewModel, state: PlannerState, close: () -> Unit) {
    val today = LocalDate.now().toString()
    val current = today.take(7)
    val period = state.period(current)
    val spending = state.spending
    val toast = LocalToast.current
    val shown = rememberShown()
    val groups = remember(budget) { orderedGroups(budget) { true }.filter { !it.hidden }.map { it.name to it.categories } }
    val categories = remember(budget) { budget.rows("categories").associateBy { it.text("id") } }
    val planned = remember(groups) { groups.flatMap { it.second }.filter(PlannerRules::canPlan) }

    // Three plans, each the engine's: the budget's own, with the changes kept here, and with what's being tried.
    val cache = remember(budget, today, period, spending) { PlanCache() }
    suspend fun read(edits: String): BudgetPlan =
        cache[edits] ?: parsePlan(vm.await("budget_plan", planParams(today, period, spending, edits)).getOrThrow()).also { cache[edits] = it }
    val savedPage = rememberPage(vm, "planner:saved", "plan", budget, today, period.first, period.second, spending) { read(NoEdits) }
    val kept = remember(state.steps) { PlanSteps.json(state.steps.flatten()).toString() }
    val keptPage = rememberPage(vm, "planner:kept", "plan", budget, today, period.first, period.second, spending, kept) { if (kept == NoEdits) null else read(kept) }
    var landing by remember { mutableStateOf<Landing?>(null) }
    val landed = savedPage.current && budget !== landing?.before
    if (landed && landing != null) SideEffect { landing = null }
    val saved = if (landed) savedPage.value else landing?.plan ?: savedPage.value
    // What the view model kept comes back without being read again (the activity made anew): it's the plan asked for too.
    val keptPlan = cache[kept] ?: keptPage.value.takeIf { keptPage.current }
    val base = if (kept == NoEdits) saved else keptPlan ?: keptPage.value ?: saved
    val editor = state.editor
    val trial = if (base == null) null else state.covering ?: editor?.let { trialOf(it, base, categories[it.categoryId]) }
    val tried = remember(state.steps, trial) { if (trial == null) "" else PlanSteps.json(state.steps.flatten() + trial).toString() }
    val triedPage = rememberPage(vm, "planner:tried", "plan", budget, today, period.first, period.second, spending, tried) {
        if (tried.isEmpty()) null else {
            // Typing pauses before the engine is asked.
            if (cache[tried] == null) delay(150)
            read(tried)
        }
    }
    val triedPlan = cache[tried] ?: triedPage.value.takeIf { triedPage.current }
    val plan = if (trial == null) base else triedPlan ?: triedPage.value ?: base
    val fresh = kept == NoEdits || keptPlan != null
    val problem = if (trial != null) triedPage.error else keptPage.error.takeIf { kept != NoEdits }

    var busy by remember { mutableStateOf(false) }
    var refused by remember(kept) { mutableStateOf<String?>(null) }
    val apply: (then: () -> Unit) -> Unit = { then ->
        val steps = keptPlan
        if (!busy && steps != null) {
            busy = true
            refused = null
            val names = PlanSteps.categories(state.steps).map { categories[it]?.text("name").orEmpty() }
            vm.awaitChange({ done -> vm.runCommands(commands(steps), onSuccess = done); if (steps.steps.isEmpty()) done() },
                failed = { busy = false; refused = it }, shown = shown) {
                busy = false
                landing = Landing(budget, steps)
                state.steps = emptyList()
                toast(if (names.size == 1) Words[R.string.applied_the_plan_s_changes_to_name, names[0]] else Words.count(R.plurals.applied_the_plan_s_changes_to_count_categories, names.size.toLong()), true)
                then()
            }
        }
    }
    val saveIncome: (PlanEdit.Income, (String) -> Unit) -> Unit = { edit, failed ->
        // The engine's steps for this alone: the changes not applied yet stay as they are.
        if (!busy) {
            busy = true
            vm.query("budget_plan", planParams(today, period, spending, PlanSteps.json(listOf(edit)).toString()), onError = { busy = false; failed(it) }) { reply ->
                val after = parsePlan(reply)
                if (after.steps.isEmpty()) { busy = false; state.editor = null }
                else vm.awaitChange({ done -> vm.runCommands(commands(after), onSuccess = done) }, failed = { busy = false; failed(it) }, shown = shown) {
                    busy = false
                    if (state.steps.isEmpty()) landing = Landing(budget, after)
                    state.editor = null
                    toast(Words[R.string.plan_income_saved], true)
                }
            }
        }
    }
    var targetOf by remember { mutableStateOf<String?>(null) }
    val leave = { if (state.steps.isNotEmpty()) state.asking = true else close() }
    val back = {
        when {
            state.editor?.typing == true -> state.editor?.typing = false
            state.editor != null || state.covering != null -> { state.editor = null; state.covering = null }
            state.days != null -> state.days = null
            state.focus != null && state.fromCalendar -> state.focus = null
            else -> leave()
        }
    }
    val view = if (saved == null || base == null || plan == null) null
        else PlannerView(vm, budget, summary, budget.text("currency"), state, today, period, saved, base, plan, trial, trial != null && triedPlan == null && triedPage.error == null, problem,
            groups, categories, planned, saveIncome) { targetOf = it }

    ScreenWindow(back, wide = true) {
        val density = LocalDensity.current
        val direction = LocalLayoutDirection.current
        val insets = RailInsets.asPaddingValues()
        // The window's hinge and table, in this page's own coordinates: it stands inside the bars.
        val hinge = verticalHinge()?.let { Split(it.start - insets.calculateStartPadding(direction), it.width, hinge = true) }
        val table = tableTop()?.let { it - insets.calculateTopPadding() }
        val list = rememberLazyListState()
        val planList = rememberLazyListState()
        val planSide = rememberLazyListState()
        val scroll = remember { GridScroll() }
        BoxWithConstraints(Modifier.fillMaxSize().testTag("planner")) {
            val room = maxWidth
            val height = maxHeight
            val beside = hinge ?: if (table == null && room >= BesideWidth) Split(room - (room * .4f).coerceIn(330.dp, 420.dp) - SplitGap) else null
            val open = editor != null || state.days != null
            // The plan page lays itself out in two columns until something is opened beside it.
            val docked = beside != null && (open || beside.hinge && state.focus == null)
            var barHeight by remember { mutableStateOf(0.dp) }
            var panelHeight by remember { mutableStateOf(0.dp) }
            Row(Modifier.fillMaxSize()) {
                Box(if (docked) Modifier.width(beside!!.list).fillMaxHeight() else Modifier.weight(1f).fillMaxHeight()) {
                    val panel = !docked && editor != null
                    // What stands over the page's foot: the panel, or the bar of changes not applied yet.
                    val foot = if (panel) panelHeight else if (state.steps.isNotEmpty()) barHeight else 0.dp
                    val said = savedPage.error
                    if (view == null) PlannerWaiting(back, said, savedPage.retry)
                    else AnimatedContent(state.focus, Modifier.fillMaxSize(), transitionSpec = {
                        val deeper = targetState != null
                        (fadeIn(tween(200, delayMillis = 40)) + slideInHorizontally(tween(240, easing = FastOutSlowInEasing)) { (if (deeper) it else -it) / 12 * (if (direction == LayoutDirection.Ltr) 1 else -1) }) togetherWith
                            fadeOut(tween(110)) using SizeTransform(clip = false)
                    }, label = "planner") { focus ->
                        val category = focus?.let(categories::get)
                        if (category == null) BudgetCalendar(view, list, scroll, savedPage, foot, crowded = panel && height < RoomyHeight || editor != null && height < ShortRoom, docked = docked, back = back)
                        else CategoryPlanPage(view, category, planList, planSide, savedPage, foot, beside.takeIf { !docked }, back = back)
                    }
                    androidx.compose.animation.AnimatedVisibility(state.steps.isNotEmpty() && !panel, Modifier.align(Alignment.BottomCenter), enter = slideInVertically(tween(PanelIn)) { it / 2 } + fadeIn(tween(PanelIn)),
                        exit = slideOutVertically(tween(PanelOut)) { it / 2 } + fadeOut(tween(PanelOut))) {
                        // Each time it comes up, and not while it goes.
                        val up = remember(transition.targetState) { SystemClock.uptimeMillis() }
                        DraftBar(state.steps.size, refused ?: problem, busy, ready = fresh && problem == null, up, Modifier.onSizeChanged { barHeight = with(density) { it.height.toDp() } },
                            takeBack = { state.steps = state.steps.dropLast(1) }, discard = { state.steps = emptyList() }) { apply {} }
                    }
                    if (!docked) EditorPanel(view, editor, Modifier.align(Alignment.BottomCenter), max = if (table != null) height - table else height * PanelShare, flat = table != null) { panelHeight = it }
                    LocalToasts.current?.let { toasts ->
                        ToastHost(toasts, Modifier.align(Alignment.BottomCenter).padding(start = 12.dp, end = 12.dp, bottom = 10.dp + foot))
                    }
                }
                if (docked) Spacer(Modifier.width(beside!!.gap))
                // What's opened is made at this one place whether it docks beside the page or rises over it, so folding keeps it open.
                Box(if (docked) Modifier.weight(1f).fillMaxHeight() else Modifier) {
                    val month = state.days
                    CompositionLocalProvider(LocalSheetPane provides docked, LocalEditorRoom provides height) {
                        if (view != null && month != null) MonthDays(view, month) { state.days = null }
                        else if (view != null && docked && editor != null) UrSheet({ if (editor.typing) editor.typing = false else view.cancel() }) { EditorContent(view, editor) }
                        else if (docked) FoldSideHint()
                    }
                }
            }
        }
        targetOf?.let { id -> categories[id]?.let { TargetSheet(it, budget, summary, current, vm) { targetOf = null } } }
        if (state.asking) AlertDialog(onDismissRequest = { state.asking = false }, containerColor = ur.surface,
            title = { Text(stringResource(R.string.apply_your_changes)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(Words.count(R.plurals.count_changes_to_the_plan_aren_t_applied_yet, state.steps.size.toLong()))
                    (refused ?: problem)?.let { FormError(Words[R.string.this_can_t_be_applied_reason, it]) }
                }
            },
            confirmButton = {
                TextButton({ apply { state.asking = false; close() } }, enabled = !busy && fresh && problem == null) { Text(stringResource(R.string.common_apply), fontWeight = FontWeight.Bold) }
            },
            dismissButton = {
                TextButton({ state.steps = emptyList(); state.asking = false; close() }) { Text(stringResource(R.string.transaction_unsaved_discard), color = ur.negative) }
                TextButton({ state.asking = false }) { Text(stringResource(R.string.keep_planning)) }
            })
    }
}

/** From this much room the editor stands beside the calendar: an open Fold, a tablet, a phone on its side. */
private val BesideWidth = 640.dp

/** How much of a phone's page the editor's panel may take, the calendar keeping the rest. */
private const val PanelShare = .64f

/** Taller than this, the calendar keeps its choices in view over an open editor. */
private val RoomyHeight = 1000.dp

/** The planner before its first plan has come: its bar, and a spinner once it's slow. */
@Composable
private fun PlannerWaiting(back: () -> Unit, error: String?, retry: () -> Unit) {
    Column(Modifier.fillMaxSize()) {
        PhoneTopBar(stringResource(R.string.budget_calendar), onBack = back)
        if (error != null) PageError(error, retry, Modifier.padding(Gutter)) else DelayedSpinner(Modifier.fillMaxWidth().height(320.dp))
    }
}

/**
 * The changes not applied yet, at the page's foot: how many, taking the last one back, and dropping or
 * applying them all. It comes [up] under the finger that just pressed the panel's Done, whose second
 * tap (a double tap) isn't one on Apply or Discard.
 */
@Composable
private fun DraftBar(count: Int, problem: String?, busy: Boolean, ready: Boolean, up: Long, modifier: Modifier, takeBack: () -> Unit, discard: () -> Unit, apply: () -> Unit) {
    val label = stringResource(R.string.changes_not_applied_yet)
    val meant = { act: () -> Unit -> { if (SystemClock.uptimeMillis() - up > SettleTime) act() } }
    BoxWithConstraints(modifier.padding(start = 10.dp, end = 10.dp, bottom = 8.dp).widthIn(max = ReadableWidth).floatingPanel(ur.surface, ur.dark, ur.border)
        .semantics { contentDescription = label }.testTag("planner-drafts")) {
        val words = @Composable { modifier: Modifier ->
            Row(modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                ChangedMark()
                Rolling(countText(R.plurals.count_changes_not_applied_yet, count), Modifier.semantics { liveRegion = LiveRegionMode.Polite }) {
                    Text(it, style = MaterialTheme.typography.titleSmall, color = ur.text)
                }
            }
        }
        val undo = @Composable {
            TextButton(takeBack, enabled = !busy, contentPadding = PaddingValues(horizontal = 8.dp)) {
                Icon(Icons.AutoMirrored.Outlined.Undo, null, Modifier.size(18.dp)); Spacer(Modifier.width(6.dp))
                Text(stringResource(R.string.take_back_the_last_one), color = ur.accent, fontWeight = FontWeight.SemiBold)
            }
        }
        val wide = maxWidth >= 560.dp
        Column(Modifier.fillMaxWidth().padding(start = 16.dp, end = 12.dp, top = 10.dp, bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (wide) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                words(Modifier.weight(1f))
                undo()
                SecondaryButton(stringResource(R.string.transaction_unsaved_discard), meant(discard), enabled = !busy)
                PrimaryButton(stringResource(R.string.common_apply), meant(apply), enabled = !busy && ready)
            } else {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    words(Modifier.weight(1f))
                    RoundIconButton(Icons.AutoMirrored.Outlined.Undo, stringResource(R.string.take_back_the_last_one), takeBack, tint = ur.accent, enabled = !busy)
                }
                EvenOrStacked(Modifier.fillMaxWidth()) {
                    SecondaryButton(stringResource(R.string.transaction_unsaved_discard), meant(discard), enabled = !busy)
                    PrimaryButton(stringResource(R.string.common_apply), meant(apply), enabled = !busy && ready)
                }
            }
            FormError(problem?.let { Words[R.string.this_can_t_be_applied_reason, it] })
        }
    }
}

/** How long after the bar comes up a tap on it counts, in milliseconds: the iPhone's too. */
private const val SettleTime = 600L

/**
 * This month's target, or a category's first one, in the Budget page's own editor: the plan's changes
 * start next month. It needs this month's row, which lists the target's versions; with another month
 * open on the Budget page it's asked for.
 */
@Composable
private fun TargetSheet(category: JSONObject, budget: JSONObject, summary: JSONObject?, month: String, vm: BudgetViewModel, close: () -> Unit) {
    val id = category.text("id")
    val shown by vm.state.collectAsStateWithLifecycle()
    val open = shown.month == month
    val read = rememberPage(vm, "planner:month", month, budget, open) {
        if (open) summary else vm.await("calculate", JSONObject().put("month", month).put("asOfMonth", month).put("asOfDate", LocalDate.now().toString())).getOrThrow()
    }
    val rows = if (open) summary else read.value
    if (rows == null) UrSheet(close) {
        SheetHeader(stringResource(R.string.target_edit), close, null, null)
        read.error?.let { PageError(it, read.retry, Modifier.padding(Gutter)) } ?: DelayedSpinner(Modifier.fillMaxWidth().height(200.dp))
    } else CategoryEditor("target", category, budget, rows.rows("categories").firstOrNull { it.text("id") == id }, month, vm, back = close, close = close)
}
