package app.urbudget.nativeapp.ui

import android.os.SystemClock
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedContentTransitionScope
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.ContentTransform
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
import app.urbudget.nativeapp.EngineCodes
import app.urbudget.nativeapp.Money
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
import app.urbudget.nativeapp.words
import kotlinx.coroutines.delay
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import kotlin.math.abs

/*
 * The months ahead and a category's plan (Requests 72 and 73). Months up to this one are what happened;
 * later ones are rolled forward by the engine (plan.rs) from the targets, with scheduled transactions,
 * bills and everyday spending as the Forecast expects them. The plan is the targets.
 *
 * A phone has them on one screen made for it (PlanAhead.kt), where a change is saved by its own button,
 * with Undo; an open Fold has the year on one side and the month on the other. A wide window has the
 * desktop's grid (PlannerCalendar.kt), any period category by category, with what's opened beside it:
 * what's changed there isn't saved until Apply saves it all as target changes, in one step with one
 * Undo. PlannerModel.kt has the rules, and the desktop's planner (desktop/src/Planner.tsx) the same ones.
 *
 * What's open, what's typed and the changes not applied yet are held by PlannerState, above all of that,
 * so folding, turning and coming back to the app leave them as they were.
 */

/** How the planner is laid out in the room it has. */
internal sealed interface PlanLayout {
    /** A phone's: one page under the bars. */
    data object Page : PlanLayout
    /** A phone's, on both sides of a fold, or of a window with no room for the grid. */
    data class Sides(val split: Split) : PlanLayout
    /** A wide window's: the grid, and what's opened from it beside it. */
    data object Grid : PlanLayout

    companion object {
        /** [hinge], a fold that splits the window top to bottom; [crease], where one lying flat runs; on a [table], the page is on the half that lies on it and the bars on the half that stands. */
        fun of(width: Dp, height: Dp, hinge: Split?, crease: Dp?, table: Boolean): PlanLayout = when {
            table -> Page
            hinge != null -> Sides(hinge)
            width < TwoSides -> Page
            crease != null && crease >= LeastSide && width - crease >= LeastSide -> Sides(Split(crease - SplitGap / 2))
            width < WideGrid || height < TallGrid -> Sides(Split((width - SplitGap) / 2))
            else -> Grid
        }
    }
}

/** From this much room the year and a month stand side by side. */
private val TwoSides = 640.dp
/** A side of a fold is no narrower than this. */
private val LeastSide = 300.dp
/** The grid's least room: the names, several months, and what's opened beside them. */
private val WideGrid = 940.dp
private val TallGrid = 600.dp

/** What's being changed: a month of a category or several, one of its plan's tools, or a month's expected income. */
@Stable
internal class PlanEditor(val kind: PlanEditing, categoryId: String, from: String, through: String = from, span: PlanSpan = PlanSpan.Only, cents: Long? = null) {
    /** Empty for income, and while it's still to be chosen: saving up for something that began with no category. */
    var categoryId by mutableStateOf(categoryId)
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
    /** Whether what's typed is being saved on its own, as income is. */
    var busy by mutableStateOf(false)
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
    /** The category whose plan is open; the months ahead with none. */
    var focus by mutableStateOf(focus)
    /** Whether that plan was opened from the months ahead, which Back then goes to. */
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
    /** The month shown day by day, beside the grid. */
    var days by mutableStateOf<String?>(null)
    /** Leaving with changes not applied: asked what to do with them. */
    var asking by mutableStateOf(false)

    /** The month a phone is on; all of them with none. */
    var at by mutableStateOf<String?>(null)
    /** A phone's months show their days rather than their categories. */
    var byDay by mutableStateOf(false)
    /** A phone's months show the categories with no target too. */
    var untargeted by mutableStateOf(false)
    /** The changes are a phone's one change, saved as soon as the plan with it is worked out. */
    var hasty by mutableStateOf(false)
    /** A finger is sliding along a phone's bars: the months it passes just show. */
    var sliding = false
    /** Whether it was last laid out for a phone. */
    private var pocket: Boolean? = null

    /** The window became a phone's, or a wide one: a month open day by day stays open. */
    fun lay(now: Boolean, current: String) {
        val was = pocket
        pocket = now
        if (was == null || was == now) return
        if (now) days?.let { at = it.takeIf { month -> month > current }; byDay = true; days = null }
        else if (byDay && focus == null) days = at
    }

    /**
     * Changes what isn't applied yet. A phone's first change is saved as soon as it's worked out; one
     * made on top of a wide window's (the window became narrow) joins them, to be applied together.
     */
    fun redraft(now: List<PlanStep>, pocket: Boolean) {
        hasty = now.isNotEmpty() && (hasty || pocket && steps.isEmpty())
        steps = now
    }

    fun period(current: String): Pair<String, String> = custom?.takeIf { preset == PlanPeriods.CUSTOM } ?: PlanPeriods.of(preset, current)
    fun choose(period: Pair<String, String>) { custom = period; preset = PlanPeriods.CUSTOM }

    companion object {
        val Saver: Saver<PlannerState?, String> = Saver(save = { state ->
            if (state == null) "" else JSONObject().put("focus", state.focus).put("fromCalendar", state.fromCalendar).put("preset", state.preset)
                .put("from", state.custom?.first).put("to", state.custom?.second).put("show", state.show.name).put("filter", state.filter).put("spending", state.spending)
                .put("folded", JSONArray(state.folded.toList())).put("steps", PlanSteps.write(state.steps)).put("editor", state.editor?.json())
                .put("covering", state.covering?.json()).put("days", state.days).put("asking", state.asking)
                .put("at", state.at).put("byDay", state.byDay).put("untargeted", state.untargeted).put("hasty", state.hasty).put("pocket", state.pocket).toString()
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
                    at = word("at"); byDay = json.getBoolean("byDay"); untargeted = json.getBoolean("untargeted"); hasty = json.getBoolean("hasty")
                    pocket = if (json.has("pocket")) json.getBoolean("pocket") else null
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
    /** It's laid out for a phone: each change is saved at once, by its own button. */
    val pocket: Boolean,
    val period: Pair<String, String>, val saved: BudgetPlan, val base: BudgetPlan, val plan: BudgetPlan,
    /** What's being tried, and whether the plan shown has it yet; [problem], why it can't. */
    val trial: PlanEdit?, val working: Boolean, val problem: String?,
    /** The budget's groups in its own order, less hidden categories; and those with a plan to open. */
    val groups: List<Pair<String, List<JSONObject>>>, val categories: Map<String, JSONObject>, val planned: List<JSONObject>,
    /** Saves a month's expected income at once; why it couldn't goes to the callback. */
    val saveIncome: (PlanEdit.Income, failed: (String) -> Unit) -> Unit,
    /** Opens the Budget page's own target editor, for this month's target or a category's first. */
    val editTarget: (String) -> Unit,
    /** Leaves the planner, asking first where changes aren't applied yet. */
    val leave: () -> Unit,
) {
    val current: String get() = plan.currentMonth
    /** Whether the plan shown has changes in it that aren't applied. */
    val changed: Boolean get() = plan !== saved
    fun money(cents: Long): String = money(cents, currency)
    fun name(id: String): String = categories[id]?.text("name").orEmpty()

    /** Whether what isn't saved yet is marked so: a phone's own change is on its way already. */
    val marks: Boolean get() = !pocket || state.steps.isNotEmpty() && !state.hasty

    /** Keeps what's being tried among the changes, and closes its editor; on a phone, that saves it. Income isn't one of them. False while what's typed isn't an amount. */
    fun keep(): Boolean {
        val editor = state.editor
        if (editor != null && editor.pad.text.isNotBlank() && editor.pad.cents == null) { editor.problem = Words[R.string.assistant_amount_required]; return false }
        val tried = trial?.takeIf { it !is PlanEdit.Income }
        cancel()
        if (tried != null) redraft(state.steps + listOf(listOf(tried)))
        return true
    }

    private fun redraft(steps: List<PlanStep>) = state.redraft(steps, pocket)

    /** Going on to something else keeps what's typed beside the grid; on a phone only its own button does. A way to cover a shortfall was only being looked at. */
    private fun settle(): Boolean = if (pocket || state.covering != null) { cancel(); true } else keep()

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
        val basis = if (!pocket && open != null && trial != null) plan else base
        if (!settle() || same) return
        val several = from != through
        val on = !several && (basis.startsIn(categoryId, from) || !basis.addsUp(categoryId, from))
        state.days = null
        // The bars over it show the month being changed.
        if (pocket && state.focus == null) state.at = from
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
        state.editor = PlanEditor(PlanEditing.Income, "", month, month, if (only) PlanSpan.Only else PlanSpan.On, saved.income(month))
        if (saved.income(month) == null) state.editor?.typing = true
    }

    /** Opens one of the plan's tools: a new target starts from the one it replaces, the others from nothing. Saving up for something can start with no category. */
    fun open(tool: PlanEditing, categoryId: String) {
        val same = state.editor?.let { it.kind == tool && it.categoryId == categoryId } == true
        if (!settle() || pocket && same) return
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
    fun remove(categoryId: String, entry: PlanEntry) { cancel(); redraft(PlanSteps.without(state.steps, categoryId, entry, saved)) }

    /** Snoozes a category's months, or ends their snoozes, keeping what the editor has typed. It closes: the moon in the square, and the changes to apply, are behind it. */
    fun snooze(categoryId: String, from: String, through: String, on: Boolean) {
        if (settle()) redraft(PlanSteps.withSnooze(state.steps, categoryId, from, through, on, saved))
    }

    /** How the Forecast is to count a category's target. */
    fun treat(categoryId: String, treatment: String, saved: String) { cancel(); redraft(PlanSteps.withTreatment(state.steps, categoryId, treatment, saved)) }

    /** Keeps a change made with a button of the page's own. */
    fun add(edit: PlanEdit) { cancel(); redraft(state.steps + listOf(listOf(edit))) }
}

/** What [editor] asks of the plan as it's typed, or null while it changes nothing. */
private fun trialOf(editor: PlanEditor, saved: BudgetPlan, base: BudgetPlan, category: JSONObject?): PlanEdit? = when {
    !editor.touched -> null
    editor.kind == PlanEditing.Income -> PlanTrial.income(saved, editor.from, editor.amount, only = editor.from > base.currentMonth && editor.span == PlanSpan.Only)
    category == null -> null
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
    androidx.compose.runtime.LaunchedEffect(Unit) { app.urbudget.nativeapp.NativeServices.reportingSignal("plan") }
    val today = LocalDate.now().toString()
    val current = today.take(7)
    // Where it stands decides what it is, and which months it asks for: a phone's are the next twelve.
    val direction = LocalLayoutDirection.current
    val insets = RailInsets.asPaddingValues()
    val start = insets.calculateStartPadding(direction)
    // On a table: the top of the half that lies on it, in this page's own coordinates, as the rest is.
    val table = tableTop()?.let { it - insets.calculateTopPadding() }
    val layout = PlanLayout.of(windowWidth() - start - insets.calculateEndPadding(direction), windowHeight() - insets.calculateTopPadding() - insets.calculateBottomPadding(),
        verticalHinge()?.let { Split(it.start - start, it.width, hinge = true) }, flatCrease()?.let { it.start + it.width / 2 - start }, table != null)
    val pocket = layout !is PlanLayout.Grid
    LaunchedEffect(pocket) { state.lay(pocket, current) }
    val period = if (pocket) PlanPeriods.of("next12", current) else state.period(current)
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
    val trial = if (saved == null || base == null) null else state.covering ?: editor?.let { trialOf(it, saved, base, categories[it.categoryId]) }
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
    var leaving by remember { mutableStateOf(false) }
    val currency = budget.text("currency")
    val name = { id: String -> categories[id]?.text("name").orEmpty() }
    // A phone's change that can't be saved is let go, with why.
    val refuse = { why: String -> leaving = false; state.redraft(emptyList(), pocket); toast(Words[R.string.this_can_t_be_applied_reason, EngineCodes.readable(why)], false) }
    val apply: (then: () -> Unit) -> Unit = { then ->
        val steps = keptPlan
        if (!busy && steps != null) {
            busy = true
            refused = null
            val sent = state.steps
            val quick = state.hasty
            val names = PlanSteps.categories(sent).map(name)
            // A phone's one change is said itself.
            val said = sent.flatten().firstOrNull()?.takeIf { quick }?.words(currency, name, ::forecastTreatmentName)?.let(Money::unbroken)
                ?: if (names.size == 1) Words[R.string.applied_the_plan_s_changes_to_name, names[0]] else Words.count(R.plurals.applied_the_plan_s_changes_to_count_categories, names.size.toLong())
            val done = {
                busy = false
                // One made while these were being saved is still to be.
                state.redraft(if (state.steps.size > sent.size && state.steps.take(sent.size) == sent) state.steps.drop(sent.size) else emptyList(), pocket)
            }
            if (steps.steps.isEmpty()) { done(); then() }
            else vm.awaitChange({ saved -> vm.runCommands(commands(steps), onSuccess = saved) }, failed = { busy = false; if (quick) refuse(it) else refused = it }, shown = shown) {
                landing = Landing(budget, steps)
                done()
                toast(said, true)
                then()
            }
        }
    }
    val stuck = keptPage.error.takeIf { kept != NoEdits }
    LaunchedEffect(state.hasty, busy, landing, keptPlan, stuck) {
        if (state.hasty && !busy && landing == null) if (stuck != null) refuse(stuck) else apply {}
    }
    LaunchedEffect(leaving, state.steps.isEmpty()) { if (leaving && state.steps.isEmpty()) close() }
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
    // A phone's change on its way is saved first.
    val leave = { if (state.steps.isEmpty()) close() else if (state.hasty) leaving = true else state.asking = true }
    val back = {
        when {
            state.editor?.typing == true -> state.editor?.typing = false
            state.editor != null || state.covering != null -> { state.editor = null; state.covering = null }
            state.days != null -> state.days = null
            state.focus != null && state.fromCalendar -> state.focus = null
            // Beside the year, a month isn't a page of its own.
            state.at != null && layout == PlanLayout.Page -> state.at = null
            else -> leave()
        }
    }
    val view = if (saved == null || base == null || plan == null) null
        else PlannerView(vm, budget, summary, currency, state, today, pocket, period, saved, base, plan, trial, trial != null && triedPlan == null && triedPage.error == null, problem,
            groups, categories, planned, saveIncome, { targetOf = it }, leave)

    ScreenWindow(back, wide = true, under = pocket) {
        var bar by remember { mutableStateOf(0.dp) }
        val density = LocalDensity.current
        // What stands at the page's foot, clear of [over]: the changes waiting for Apply, and what's said.
        val foot = @Composable { place: Modifier, over: Dp, clear: Boolean ->
            Box(place.navigationBarsPadding()) {
                val waiting = state.steps.isNotEmpty() && !state.hasty
                AnimatedVisibility(waiting && clear, Modifier.align(Alignment.BottomCenter), enter = slideInVertically(tween(PanelIn)) { it / 2 } + fadeIn(tween(PanelIn)),
                    exit = slideOutVertically(tween(PanelOut)) { it / 2 } + fadeOut(tween(PanelOut))) {
                    // Each time it comes up, and not while it goes.
                    val up = remember(transition.targetState) { SystemClock.uptimeMillis() }
                    DraftBar(state.steps.size, refused ?: problem, busy, ready = fresh && problem == null, up, Modifier.onSizeChanged { bar = with(density) { it.height.toDp() } },
                        takeBack = { state.redraft(state.steps.dropLast(1), pocket) }, discard = { state.redraft(emptyList(), pocket) }) { apply {} }
                }
                LocalToasts.current?.let { toasts ->
                    ToastHost(toasts, Modifier.align(Alignment.BottomCenter).padding(start = 12.dp, end = 12.dp, bottom = 10.dp + if (clear && waiting) bar else over))
                }
            }
        }
        val room = if (state.steps.isNotEmpty() && !state.hasty) bar else 0.dp
        Box(Modifier.fillMaxSize().testTag("planner")) {
            if (view == null) PlannerWaiting(back, savedPage.error, savedPage.retry)
            else if (pocket) PlanAhead(view, layout, savedPage, table, room, back, foot)
            else PlannerGrid(view, savedPage, room, back, foot)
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
                TextButton({ state.redraft(emptyList(), pocket); state.asking = false; close() }) { Text(stringResource(R.string.transaction_unsaved_discard), color = ur.negative) }
                TextButton({ state.asking = false }) { Text(stringResource(R.string.keep_planning)) }
            })
    }
}

/** A wide window's: the grid or a category's plan, and beside it what's opened there. */
@Composable
private fun PlannerGrid(view: PlannerView, page: PageState<BudgetPlan>, room: Dp, back: () -> Unit, foot: @Composable (Modifier, over: Dp, clear: Boolean) -> Unit) {
    val state = view.state
    val editor = state.editor
    val list = rememberLazyListState()
    val planList = rememberLazyListState()
    val planSide = rememberLazyListState()
    val scroll = remember { GridScroll() }
    val direction = LocalLayoutDirection.current
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val beside = Split(maxWidth - (maxWidth * .4f).coerceIn(330.dp, 420.dp) - SplitGap)
        val height = maxHeight
        // The plan page lays itself out in two columns until something is opened beside it.
        val docked = editor != null || state.days != null
        Row(Modifier.fillMaxSize()) {
            Box(if (docked) Modifier.width(beside.list).fillMaxHeight() else Modifier.weight(1f).fillMaxHeight()) {
                AnimatedContent(state.focus, Modifier.fillMaxSize(), transitionSpec = { deeper(targetState != null, direction) }, label = "planner") { focus ->
                    val category = focus?.let(view.categories::get)
                    if (category == null) BudgetCalendar(view, list, scroll, page, room, back)
                    else CategoryPlanPage(view, category, planList, planSide, page, room, beside.takeIf { !docked }, back)
                }
                foot(Modifier.matchParentSize(), 0.dp, true)
            }
            if (docked) {
                Spacer(Modifier.width(beside.gap))
                Box(Modifier.weight(1f).fillMaxHeight()) {
                    CompositionLocalProvider(LocalSheetPane provides true, LocalEditorRoom provides height) {
                        val month = state.days
                        if (month != null) MonthDays(view, month) { state.days = null }
                        else if (editor != null) UrSheet({ if (editor.typing) editor.typing = false else view.cancel() }) { EditorContent(view, editor) }
                    }
                }
            }
        }
    }
}

/** Going in to a page, or back out to the one before it: it comes in from the side it's on. */
internal fun AnimatedContentTransitionScope<*>.deeper(deeper: Boolean, direction: LayoutDirection): ContentTransform =
    (fadeIn(tween(200, delayMillis = 40)) + slideInHorizontally(tween(240, easing = FastOutSlowInEasing)) { (if (deeper) it else -it) / 12 * (if (direction == LayoutDirection.Ltr) 1 else -1) }) togetherWith
        fadeOut(tween(110)) using SizeTransform(clip = false)

/** The planner before its first plan has come: its bar, and a spinner once it's slow. */
@Composable
private fun PlannerWaiting(back: () -> Unit, error: String?, retry: () -> Unit) {
    Column(Modifier.fillMaxSize()) {
        PhoneTopBar(stringResource(R.string.plan_ahead), onBack = back)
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
