package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.supportsPlans

import androidx.activity.compose.BackHandler
import androidx.compose.animation.*
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.VisibilityThreshold
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.*
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.AbsoluteAlignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.openForViewing
import app.urbudget.nativeapp.PlannerRules
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Subcategory
import app.urbudget.nativeapp.SubcategoryChoice
import app.urbudget.nativeapp.SubcategoryIndex
import app.urbudget.nativeapp.activitySpending
import app.urbudget.nativeapp.traced
import app.urbudget.nativeapp.Fresh
import app.urbudget.nativeapp.Words
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import app.urbudget.nativeapp.NativeServices
import app.urbudget.nativeapp.GuideTip
import app.urbudget.nativeapp.TipAction
import app.urbudget.nativeapp.TourStops
import app.urbudget.nativeapp.isSampleBudget
import app.urbudget.nativeapp.isPracticeBudget
import app.urbudget.nativeapp.journeyTicks
import app.urbudget.nativeapp.tipSeen
import app.urbudget.nativeapp.GuideCard
import app.urbudget.nativeapp.guideCard
import app.urbudget.nativeapp.PageHelp
import app.urbudget.nativeapp.GuideMemory
import app.urbudget.nativeapp.nextTask
import app.urbudget.nativeapp.parseJourney
import app.urbudget.nativeapp.parseTasks
import app.urbudget.nativeapp.practiceTask
import app.urbudget.nativeapp.parseTip
import app.urbudget.nativeapp.libraryBudgets
import app.urbudget.nativeapp.sampleExit
import app.urbudget.nativeapp.tipsShown
import app.urbudget.nativeapp.SetupCardKind
import app.urbudget.nativeapp.SetupDraft
import app.urbudget.nativeapp.SetupMark
import app.urbudget.nativeapp.SetupStatus
import app.urbudget.nativeapp.setupCardKind
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import java.time.YearMonth

/** The hidden categories' place in the list, kept as a group named in English; [groupTitle] says it in the interface's language. */
internal const val HiddenGroup = "Hidden categories"
internal const val Unassigned = "__rta"

/** A group's name as the list shows it: the person's own, or the hidden categories' heading. */
@Composable
internal fun groupTitle(name: String): String = if (name == HiddenGroup) stringResource(R.string.group_hidden) else name

/**
 * A group with its categories, as a list of all of them has it (the category picker). [hidden] is the
 * hidden categories' place at the list's end, named [HiddenGroup], which is no group of the budget's:
 * a group the person has given the same name is another one.
 */
internal data class OrderedGroup(val name: String, val categories: List<JSONObject>, val hidden: Boolean = false)

/** The budget's groups in their saved order, each with its shown categories in order, then the hidden categories. */
internal fun orderedGroups(budget: JSONObject, include: (JSONObject) -> Boolean = { true }): List<OrderedGroup> {
    val order = budget.optJSONArray("categoryOrder") ?: JSONArray()
    val ranks = (0 until order.length()).associate { order.optString(it) to it }
    val groupOrder = budget.optJSONArray("groupOrder") ?: JSONArray()
    val groupRanks = (0 until groupOrder.length()).associate { groupOrder.optString(it) to it }
    val (hidden, shown) = budget.rows("categories").filter(include).sortedBy { ranks[it.text("id")] ?: Int.MAX_VALUE }.partition { it.optBoolean("hidden") }
    val groups = shown.groupBy { it.text("group", "Everyday") }.map { (name, categories) -> OrderedGroup(name, categories) }
        .sortedBy { groupRanks[it.name] ?: Int.MAX_VALUE }
    return if (hidden.isEmpty()) groups else groups + OrderedGroup(HiddenGroup, hidden, hidden = true)
}

/**
 * Where a budget figure leads in the register: a category or an account, optionally for a month. A report's
 * category drill adds the subcategory choice it was on ([app.urbudget.nativeapp.SubcategoryChoice]).
 */
internal data class RegisterTarget(val category: String = "", val account: String = "", val from: String = "", val through: String = "", val search: String = "",
                                   val subcategory: String = "") {
    companion object {
        /**
         * Exactly what a Needs-a-category count counts on [day] (the engine's set): the chip, dated
         * through the day. Searching for it without a date still finds what's dated later.
         */
        fun needsCategory(day: String = ""): RegisterTarget =
            RegisterTarget(category = "__none", through = day.ifBlank { java.time.LocalDate.now().toString() })
    }
}

/**
 * The budget on a phone, as YNAB's app lays it out: Unassigned as a solid banner, then each group a
 * band across the screen with its Assigned and Available totals, and each category a row with both,
 * Available as a solid pill. A tap on a category opens its details as a sheet; a tap on Assigned
 * opens them on the keypad; a tap on the pill moves money. The list draws a model built off the
 * main thread once per snapshot, so an edit recomposes only the rows that changed.
 */
@Composable
internal fun BudgetScreen(budget: JSONObject, summary: JSONObject?, month: String, onMonth: (String) -> Unit, vm: BudgetViewModel,
                          bar: @Composable RowScope.() -> Unit, onTransactions: (RegisterTarget) -> Unit, onPayCard: (String) -> Unit,
                          addAccount: () -> Unit, showing: Showing? = null, request: BudgetRequest? = null) {
    val currency = budget.text("currency")
    // With no accounts there's no money to plan yet, so the list leads with adding one.
    val noAccounts = remember(budget) { budget.rows("accounts").isEmpty() }
    var filter by rememberSaveable { mutableStateOf("all") }
    // Categories an assistant's card named ("Show in the budget"): marked, the first in view, until the tab is left.
    var marked by remember { mutableStateOf(emptySet<String>()) }
    var shownKey by rememberSaveable { mutableIntStateOf(0) }
    val budgetList = rememberLazyListState()
    val askAssistant = LocalAssistantAsk.current
    val coverPrompt = stringResource(R.string.assistant_cover_prompt)
    var showHidden by rememberSaveable { mutableStateOf(false) }
    // The groups folded, each by its key (GroupModel.key). Hidden categories start folded, as on the desktop.
    var collapsed by rememberSaveable { mutableStateOf(listOf(HiddenGroup)) }
    var viewsOpen by remember { mutableStateOf(false) }
    var openCategory by remember { mutableStateOf<String?>(null) }
    var assignOnOpen by remember { mutableStateOf(false) }
    var moving by remember { mutableStateOf<MoveRequest?>(null) }
    var assigning by remember { mutableStateOf(false) }
    var planning by remember { mutableStateOf(false) }
    // The months ahead or a category's plan, over this page (Requests 72 and 73): what's open there and
    // the changes not applied yet are kept through a rotation, a fold and the app being closed behind another.
    var planner by rememberSaveable(stateSaver = PlannerState.Saver) { mutableStateOf<PlannerState?>(null) }
    var adding by remember { mutableStateOf<String?>(null) }
    var addingGroup by remember { mutableStateOf(false) }
    var renaming by remember { mutableStateOf<String?>(null) }
    var deletingGroup by remember { mutableStateOf<String?>(null) }
    var arranging by remember { mutableStateOf<ArrangeStart?>(null) }
    // Request 35: adding a subcategory to a category (its id), and renaming one, from the budget's rows.
    var addingChild by remember { mutableStateOf<String?>(null) }
    var renamingChild by remember { mutableStateOf<Subcategory?>(null) }
    val toast = LocalToast.current
    // Learning the method (GuideViews.kt): the tip this budget is at, How budgeting works opened from it, and the tour.
    val prefs = LocalPreferences.current
    val tour = LocalTour.current
    var tip by remember { mutableStateOf<GuideTip?>(null) }
    var lesson by remember { mutableStateOf(false) }
    // Part two (LearnViews.kt): Learn, the check-in and the app's other flows, and the editor a category opens at.
    val guide = LocalGuide.current
    val guideAct = LocalGuideAct.current
    var categoryStart by remember { mutableStateOf("main") }
    var practiceTasks by remember { mutableStateOf(false) }
    // Opens a category's details: on its keypad to assign, or at one of its editors. Each time is counted,
    // so a category already docked beside the budget goes where it's asked to (CategorySheet starts again
    // from the count). Only a plain tap on the one already open leaves it as it is, with whatever is typed there.
    var categoryAsk by remember { mutableIntStateOf(0) }
    fun showCategory(id: String, assign: Boolean = false, start: String = "main") {
        if (id == openCategory && !assign && start == "main") return
        categoryStart = start; assignOnOpen = assign; openCategory = id; categoryAsk++
    }
    // Request 71: a category's long press does what its sheet, its row and the arrange screen already
    // do, as iPhone's menu does: its pages open in its sheet, where Back leads to its details.
    var regrouping by remember { mutableStateOf<String?>(null) }
    fun categoryAction(row: CategoryRowModel, action: CategoryAction) {
        when (action) {
            CategoryAction.Details -> showCategory(row.id)
            CategoryAction.Assign -> showCategory(row.id, assign = true)
            CategoryAction.MoveMoney -> moving = MoveRequest(row.id, if (row.available < 0) "from" else "to")
            CategoryAction.Target -> showCategory(row.id, start = "target")
            CategoryAction.Snooze -> budget.row("categories", row.id)?.let { toggleSnooze(it, summary?.rows("categories")?.firstOrNull { total -> total.text("id") == row.id }, month, budget, vm, toast) }
            CategoryAction.NameGroupNote -> showCategory(row.id, start = "details")
            CategoryAction.MoveToGroup -> regrouping = row.id
            CategoryAction.AddSubcategory -> addingChild = row.id
            CategoryAction.Hide, CategoryAction.Show -> budget.row("categories", row.id)?.let { setCategoryHidden(it, action == CategoryAction.Hide, budget, vm, toast) }
            CategoryAction.Arrange -> arranging = ArrangeStart("categories", "category:${row.id}")
            CategoryAction.ReorderGroups -> arranging = ArrangeStart("groups", "group:${row.group}")
            CategoryAction.Delete -> showCategory(row.id, start = "delete")
        }
    }
    BackHandler(filter != "all") { filter = "all" }
    // A widget's tap (App.kt): this month's category, Cover or Assign filled in, or the Unassigned sheet.
    var requestDone by rememberSaveable { mutableIntStateOf(0) }
    LaunchedEffect(request?.key, month, summary != null) {
        val asked = request?.takeIf { it.key != requestDone } ?: return@LaunchedEffect
        val thisMonth = asked.month ?: YearMonth.now().toString()
        if (month != thisMonth) { onMonth(thisMonth); return@LaunchedEffect }
        if (summary == null) return@LaunchedEffect
        requestDone = asked.key
        val known = asked.id?.takeIf { budget.row("categories", it) != null }
        when (asked.kind) {
            "category" -> if (known != null) showCategory(known, start = asked.page?.takeIf { it in setOf("target", "subcategories", "history") } ?: "main") else openCategory = null
            "cover" -> known?.let { moving = MoveRequest(it, "from") }
            "assign" -> known?.let { moving = MoveRequest(it, "from", from = Unassigned, amount = asked.amount) }
            "unassigned", "quickAssign", "reduceOverfunding", "onlyAvailable" -> assigning = true
            // Search's results (Request 57): each opens its form or view for review; nothing is done from the result.
            "moveMoney" -> if (known != null) moving = MoveRequest(known, "from") else assigning = true
            "newCategory" -> adding = asked.id.orEmpty()
            "newGroup" -> addingGroup = true
            "moves", "forecastTreatment" -> planning = true
            "group" -> { filter = "all"; collapsed = collapsed - asked.id.orEmpty() }
            "overspent", "underfunded" -> filter = asked.kind
        }
    }
    // The marks are for finding the rows: once a category is opened they've done that.
    LaunchedEffect(openCategory) { if (openCategory != null) marked = emptySet() }
    // The model for this month: built on a worker once per snapshot, and kept, so the tab opens on its
    // rows at once. After an edit made elsewhere the model last drawn for this month stands in (taking
    // no taps) while the new one builds, so the rows update in place rather than the list blanking.
    // The months either side are worked out ahead (App.kt), so stepping to one shows it at once.
    // Another month's or language's figures never stand in: the model has words in it. Stepping to a
    // month not worked out yet, the page stays on the month it shows, whole (its name in the bar, its
    // banner, its rows, taking no taps), until the new month's model is ready, and then all of it
    // changes in one frame: never a month's name over an empty page, nor over another month's rows.
    // Totals that couldn't be had leave the month's last good model on screen, said to be so.
    val page = rememberPage(vm, BudgetPage, month to languageKey(), *budgetKeys(vm, budget, summary), steps = ::sameLanguage) {
        val needs = vm.needsCategory()
        traced("ui.budgetModel") { buildBudgetModel(budget, summary ?: error(Words[R.string.budget_unavailable_detail]), month, needs) }
    }
    // The month the page draws: [month] once its model is ready, the month being left until then.
    // Everything drawn from the model goes by it; what's asked of the engine (sheets, stepping on) goes by [month].
    val shownMonth = ((page.shownScope as? Pair<*, *>)?.first as? String) ?: month
    val leaving = shownMonth != month
    val model = page.value
    val visibleGroups = remember(model, filter, showHidden) {
        model?.groups.orEmpty().filter { showHidden || !it.hidden }.map { g -> g to g.rows.filter { it.inView(filter) } }
            .filter { (g, rows) -> rows.isNotEmpty() || filter == "all" && !g.hidden }
    }
    // Request 35: subcategories as rows under their category. Whether a category's are open is this
    // device's (SubcategoryFolds); what they spent is read for the month once per revision, every
    // category's together, only while an open category has some, and kept with the view model's pages
    // (SubcategoryReads).
    val index = remember(budget) { SubcategoryIndex.of(budget) }
    val folds = remember(budget) { prefs.subcategoryFolds(GuideMemory.budgetKey(vm.state.value.budgetIdentity)) }
    val reads = remember(budget) { vm.pages.derived(SubcategoryReadsPage, vm.state.value.budgetIdentity to vm.replacements) { SubcategoryReads() } }
    val readWanted = remember(budget, folds.closed, showHidden, collapsed) { SubcategoryRows.wanted(budget, index, showHidden, collapsed, folds::isOpen) }
    LaunchedEffect(budget, summary, month, readWanted) {
        if (summary == null || !readWanted || reads.isCurrent(month, budget)) return@LaunchedEffect
        val answer = vm.await("subcategoryActivity", JSONObject().put("month", month))
        // Asked of a later revision meanwhile, it's read again for that one.
        if (vm.state.value.budget === budget) reads.put(month, budget, answer.fold(::activitySpending) { null })
    }
    // Each group's items as the list draws them: its categories in view, each with its rows while open.
    val tables = visibleGroups.associate { (group, rows) ->
        group.key to tableLines(rows) { row -> SubcategoryRows.fold(index, row.id, folds.isOpen(row.id), reads.read(row.id, shownMonth)) }
    }
    val counts = remember(model, showHidden) {
        val rows = model?.groups.orEmpty().filter { showHidden || !it.hidden }.flatMap { it.rows }
        BudgetViews.associate { (id, _) -> id to rows.count { it.inView(id) } }
    }
    // Columns as wide as the widest figure: with tabular digits only the longest strings matter.
    val measurer = rememberTextMeasurer()
    val density = LocalDensity.current
    val widths = remember(model?.widestAssigned, model?.widestAvailable, model?.widestAvailableTotal, density) {
        val style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Bold, fontFeatureSettings = "tnum")
        fun widest(values: List<String>?) = values.orEmpty().maxOfOrNull { measurer.measure(it, style).size.width } ?: 0
        with(density) { maxOf(84.dp, widest(model?.widestAssigned).toDp() + 12.dp) to maxOf(96.dp, widest(model?.widestAvailable).toDp() + 48.dp, widest(model?.widestAvailableTotal).toDp() + 4.dp) }
    }
    // A month with longer figures widens the columns gently, rather than at a jump.
    val assignedWidth by animateDpAsState(widths.first, tween(300), label = "assigned column")
    val availableWidth by animateDpAsState(widths.second, tween(300), label = "available column")
    val current = YearMonth.now().toString()
    // Practice from the beginning: a fresh practice budget, no task done or picked, back on this month,
    // where the first task's Unassigned is.
    fun startPracticeOver() { prefs.clearTasks(); prefs.practiceTask = null; onMonth(current); vm.practiceBudget(currency, restart = true) }
    val sample = remember(budget) { isSampleBudget(budget) }
    // Learn's practice budget has its task bar in place of the tips and the first month: what's tried there isn't the person's own.
    val practicing = remember(budget) { isPracticeBudget(budget) }
    // The engine is asked again whenever the budget, the month, the language or the tips seen change,
    // only for today's month and with the switch on: a tip closed makes way for the next, as on desktop
    // and iPhone.
    val tipLanguage = languageKey()
    val askTip = tipsShown(month, current, prefs.guideTips) && !practicing
    var tipsSeen by remember { mutableIntStateOf(0) }
    val minuteDone = GuideMemory.MINUTE_LESSON in prefs.guideLessons
    LaunchedEffect(budget, month, askTip, tipLanguage, tipsSeen, minuteDone) {
        if (!askTip) { tip = null; return@LaunchedEffect }
        // Having finished How budgeting works, anywhere, the welcome tip leads with the tour instead (tipSeen).
        val seen = tipSeen(prefs.guideSeen, prefs.guideLessons)
        vm.await("guideTip", JSONObject().put("month", month).put("today", LocalDate.now().toString()).put("seen", JSONArray(seen)))
            .onSuccess { reply -> tip = parseTip(reply)?.takeIf { it.id !in prefs.guideSeen } }
    }
    // Budget's own flows for the guide's buttons: covering a category (the overspent ones when none is
    // named), Unassigned's sheet, assigning to a category on its keypad, and its target's editor.
    fun budgetFlow(kind: String, category: String?) {
        when (kind) {
            "cover" -> if (category != null) moving = MoveRequest(category, "from") else filter = "overspent"
            "assign" -> if (summary != null) assigning = true
            "fund" -> category?.let { showCategory(it, assign = true) }
            "target" -> category?.let { showCategory(it, start = "target") }
        }
    }
    // The check-in's Cover it or Assign: once the sheet it opened closes (moving on from Unassigned's sheet to
    // assign counts as still open), back to the check-in for the next step.
    val flowOpen = moving != null || assigning
    var flowWasOpen by remember { mutableStateOf(false) }
    LaunchedEffect(flowOpen) {
        if (!flowOpen && flowWasOpen) guide?.backToCheckin("cover", "assign")
        flowWasOpen = flowOpen
    }
    // The same, asked for from elsewhere (the check-in, How it adds up in Learn): in today's month, where they're about.
    // The ask stays until its flow has opened: it's what keeps this waiting while Budget steps to today's month.
    val shownMonthNow by rememberUpdatedState(month)
    LaunchedEffect(guide?.budgetAsk) {
        val ask = guide?.budgetAsk ?: return@LaunchedEffect
        if (shownMonthNow != current) { onMonth(current); snapshotFlow { shownMonthNow }.first { it == current } }
        budgetFlow(ask.kind, ask.categoryId)
        // Another one asked for meanwhile is still to be taken.
        if (guide.budgetAsk == ask) guide.budgetAsk = null
    }
    // A tip's button, or its close: either way it's been seen, on this device, and goes.
    fun tipDone(shown: GuideTip, action: TipAction?) {
        prefs.markGuideSeen(shown.id)
        tip = null
        tipsSeen++
        when (val kind = action?.kind) {
            null, "done" -> {}
            "lesson" -> lesson = true
            "tour" -> tour?.request()
            "cover", "assign", "fund", "target" -> budgetFlow(kind, shown.categoryId)
            else -> guideAct(GuideAct(kind, shown.categoryId, shown.accountId, shown.lesson, shown.path))
        }
    }
    // Your first month (guide/journey.rs), in today's month on a budget that's new, until it's hidden: the
    // milestones done stay done (kept on the device), and the ticks the app records go with the question.
    val today = LocalDate.now().toString()
    // Each budget's own: practice, or a second budget, never ticks another's milestones.
    val firstMonth = remember(vm) { prefs.journey(GuideMemory.budgetKey(vm.state.value.budgetIdentity)) }
    val askJourney = month == current && !practicing && !firstMonth.hidden
    // The engine counts the app's ticks ("accounts", "moved") and the milestones this device keeps done alike,
    // so its summary comes with the five the card shows done, and stays when Unassigned has money again.
    // "The plan bent" it marks done itself once the budget's money moves include one from a category to
    // another, whichever way it was moved (the assistant's too).
    val journeyNow = rememberPrepared(budget, askJourney, firstMonth.ticks, firstMonth.milestones, tipLanguage, today) {
        if (!askJourney) null else vm.await("guideJourney", JSONObject().put("today", today).put("ticks", JSONArray(journeyTicks(firstMonth.ticks, firstMonth.milestones)))).getOrNull()?.let(::parseJourney)
    }
    LaunchedEffect(journeyNow) { journeyNow?.milestones?.filter { it.done }?.map { it.id }?.let(firstMonth::keep) }
    val journey = journeyNow?.takeIf { askJourney }?.keeping(firstMonth.milestones)
    // What's left of setting the budget up (setup/open.rs `status`), in today's month, with this phone's mark for
    // it. One with no mark is taken in while it isn't in use yet: made from a template or empty, come from
    // another device, or left at the start. The other cards wait for it, so none shows for a moment ahead of it.
    val setup = LocalSetup.current
    val setupKey = remember(vm) { GuideMemory.budgetKey(vm.state.value.budgetIdentity) }
    val setupMark = setup?.mark(setupKey)
    val askSetup = setup != null && month == current && !practicing && summary != null
    val unassigned = summary?.optLong("readyToAssign") ?: 0L
    // Nothing to offer when it can't be read, so the cards waiting for it still come.
    val setupStatus = rememberPrepared(budget, askSetup, unassigned, setupMark?.assigned, setupMark?.keep) {
        if (!askSetup) null else vm.await("setupStatus", SetupStatus.params(unassigned, setupMark)).getOrNull()?.let(SetupStatus::parse) ?: SetupStatus(emptyList(), offered = false)
    }
    LaunchedEffect(setupStatus) { if (askSetup && setupStatus?.takeIn == true && setup?.mark(setupKey) == null) setup?.setMark(setupKey, SetupMark()) }
    // Practice (guide/practice.rs): which tasks the practice budget shows done, kept done once they are.
    val practiceWords = if (practicing) rememberLearn()?.firstOrNull()?.tasks.orEmpty() else emptyList()
    val taskStates = rememberPrepared(budget, practicing, current) {
        if (!practicing) null else vm.await("guideTasks", JSONObject().put("month", current)).getOrNull()?.let(::parseTasks)
    }
    LaunchedEffect(taskStates) { taskStates?.filter { it.second }?.map { it.first }?.let(prefs::markTasksDone) }
    val taskOrder = practiceWords.map { it.id }
    val tasksDone = prefs.guideTasks + taskStates.orEmpty().filter { it.second }.map { it.first }
    val task = practiceTask(taskOrder, tasksDone, prefs.practiceTask)
    // The task shown stays the one shown once it's done, saying what to notice, until Next task.
    LaunchedEffect(task) { if (practicing && task != null && prefs.practiceTask == null) prefs.practiceTask = task }
    // Asked for the tour (Help, the welcome tip, the lesson's last card): once the page is drawn it goes to
    // its top showing every category, and the tour starts on the stops on screen then.
    // Spending categories first, as on desktop and iPhone: a card's payment category fills itself as the
    // card is used, so it's the stop only when no other category is on screen.
    val tourRows by rememberUpdatedState(visibleGroups.filter { it.first.key !in collapsed }.flatMap { (_, rows) -> rows }
        .sortedBy { it.payment }.map { it.id })
    // Whether the month has a model to draw yet, as the tour sees it while it waits for one.
    val modelReady by rememberUpdatedState(model != null)
    LaunchedEffect(tour, tour?.requested) {
        val asked = tour ?: return@LaunchedEffect
        if (asked.requested <= asked.handled || asked.page != PageHelp.BUDGET) return@LaunchedEffect
        asked.handled = asked.requested
        filter = "all"
        snapshotFlow { modelReady }.first { it }
        budgetList.scrollToItem(0)
        // Laid out at its top, with a card leaving it (the tip that asked) gone.
        asked.settle()
        val info = budgetList.layoutInfo
        asked.begin(tourRows, info.beforeContentPadding.toFloat(), info.afterContentPadding.toFloat())
    }
    // "Show in the budget" on an assistant's card: its categories are marked, with whatever hid them
    // out of the way (a view, a folded group, Hidden), and the first of them comes into view. Each
    // request is taken once, so coming back to the tab doesn't mark them again. The month it names is
    // asked for as the tab opens (App.kt) and drawn a little later, so this waits for that month's rows:
    // out here, where the list being drawn afresh for the new month (PageContent) doesn't end the wait.
    val drawnModel by rememberUpdatedState(model)
    val drawnMonth by rememberUpdatedState(shownMonth)
    // The table's rows in the list's order, as last drawn (kept up where the list is built).
    var tableRows by remember { mutableStateOf(emptyList<String>()) }
    LaunchedEffect(showing?.key) {
        val target = showing?.takeIf { it.key != shownKey && it.what.transactions.isEmpty() } ?: return@LaunchedEffect
        shownKey = target.key
        val wanted = target.what.categories.toSet()
        if (wanted.isEmpty()) return@LaunchedEffect
        // A month the budget can't go to is never drawn, so it isn't waited for: the rows are marked in the month shown.
        val named = target.what.month?.takeIf { runCatching { YearMonth.parse(it).toString() == it }.getOrDefault(false) }
        val shown = snapshotFlow { drawnModel?.takeIf { named == null || drawnMonth == named } }.first { it != null } ?: return@LaunchedEffect
        val groups = shown.groups.filter { group -> group.rows.any { it.id in wanted } }
        if (groups.isEmpty()) return@LaunchedEffect
        filter = "all"
        if (groups.any { it.hidden }) showHidden = true
        collapsed = collapsed - groups.map { it.key }.toSet()
        marked = wanted
        // A frame for the list to have the rows (the view, a fold or Hidden may just have changed), and one for it to be laid out.
        repeat(2) { withFrameNanos { } }
        // The table is the list's last items, so a row's place in the list is its place in the table after whatever stands above it.
        val row = tableRows.indexOfFirst { it in wanted }
        if (row >= 0) budgetList.animateScrollToItem((budgetList.layoutInfo.totalItemsCount - tableRows.size + row).coerceAtLeast(0))
    }
    // What the list draws for the month. Stepping to a month whose list has all of these, the list stays
    // and its figures move to the new month's (the banner's figure rolls, the pills' colours fade) in the
    // frame its name changes; a month without some of them is drawn afresh, so none fades out under the
    // new month's name (PageContent).
    val viewOnly = openForViewing(NativeServices.syncStatus.collectAsStateWithLifecycle().value, vm.state.collectAsStateWithLifecycle().value.budgetIdentity)
    val drawn = model?.let { m ->
        buildSet {
            if (shownMonth != current) add("today")
            if (m.futureAssigned != 0L || m.shortfalls.isNotEmpty()) add("future")
            if ((m.needsCategory?.total ?: 0) > 0) add("needs")
            if ((counts["overspent"] ?: 0) > 0 && filter == "all") add("overspent")
            if (m.monthNote != null && filter == "all") add("note")
            if (m.uncategorized < 0 && (filter == "all" || filter == "overspent")) add("uncategorized")
            visibleGroups.forEach { (group, rows) -> add(group.key); rows.forEach { add(it.id) } }
        }
    }
    // On a large screen an open category docks beside the budget rather than floating over it, so the
    // row tapped stays in view and another can be tapped straight away. Beside a hinge the budget keeps
    // to its side all along. The budget stays at one place in the layout, so it keeps its scroll.
    val split = LocalSplitList.current
    val docked = split != null && (openCategory != null || split.hinge)
    // Four round buttons and the month with its arrows need a phone 400dp wide (the pane, beside a rail or hinge).
    val helpInBar = (if (docked) split!!.list else windowWidth()) >= 400.dp
    @Composable
    fun categorySheet(id: String) = key(id) {
        val category = remember(budget, id) { budget.row("categories", id) }
        val total = remember(summary, id) { summary?.rows("categories")?.firstOrNull { it.text("id") == id } }
        if (category != null) CategorySheet(category, budget, total, summary, month, vm, assignOnOpen, close = { openCategory = null; categoryStart = "main" },
            move = { direction -> moving = MoveRequest(id, direction) },
            transactions = { target -> openCategory = null; onTransactions(target) },
            payCard = { account -> openCategory = null; onPayCard(account) },
            arrange = { openCategory = null; arranging = ArrangeStart("categories", "category:$id") }, startPage = categoryStart, ask = categoryAsk,
            openPlan = if (PlannerRules.canPlan(category)) ({ planner = PlannerState(id) }) else null)
    }
    Row(Modifier.fillMaxSize()) {
    Box(if (docked) Modifier.width(split!!.list).fillMaxHeight() else Modifier.weight(1f).fillMaxHeight(), contentAlignment = Alignment.TopCenter) {
    // The bar floats over the list, glass once categories have scrolled under it.
    GlassTop(Modifier.widthIn(max = if (docked) Dp.Infinity else ReadableWidth).fillMaxSize(), top = {
        PhoneTopBar(leading = {
            Box {
                RoundIconButton(Icons.Outlined.FilterList, stringResource(R.string.budget_views), { viewsOpen = true }, tint = if (filter != "all") ur.accent else ur.text, dot = filter != "all")
                ViewsMenu(viewsOpen, { viewsOpen = false }, filter, { filter = it }, counts, showHidden, { showHidden = it },
                    allCollapsed = visibleGroups.isNotEmpty() && visibleGroups.all { it.first.key in collapsed },
                    toggleAll = {
                        val keys = visibleGroups.map { it.first.key }
                        // Expanding keeps Hidden folded; folding folds it too.
                        collapsed = if (keys.all { it in collapsed }) listOf(HiddenGroup) else (keys + HiddenGroup).distinct()
                    },
                    addCategory = { adding = "" }, addGroup = { addingGroup = true }, arrange = { arranging = ArrangeStart() }, planMonth = { planning = true }, calendar = { planner = PlannerState() },
                    checkin = guide?.let { { it.checkin = true } }, help = if (helpInBar) null else guide?.let { { it.help = PageHelp.BUDGET } })
            }
            // Its help, balancing the two buttons at the bar's other end, either side of the month. A narrow
            // phone hasn't the room for it beside the month's arrows: it's in the Views menu there.
            if (helpInBar) PageHelpButton(PageHelp.BUDGET)
        }, center = { MonthSwitcher(shownMonth, month, onMonth) }, actions = bar)
        PageProgress(page)
    }) { val room = glassRoom(budgetList); PageContent(page, drawn) { Column(Modifier.fillMaxSize()) {
        val shown = model
        // Totals asked for again (they're worked out with the budget), then the model.
        val retry = { vm.refresh(); page.retry() }
        if (shown == null) {
            Spacer(Modifier.height(room))
            if (page.error != null) {
                EmptyState(stringResource(R.string.budget_unavailable_title), page.error)
                PageError(stringResource(R.string.budget_unavailable_detail), retry, Modifier.padding(horizontal = Gutter))
            }
            // A model that builds quickly shows nothing first, only a slow one a spinner.
            else DelayedSpinner(Modifier.fillMaxWidth().height(240.dp))
            return@Column
        }
        // On a large screen the budget is a card of its own, inset from its pane: the table's first band
        // rounds at the top and its last row at the foot, and the cards above line up with its edges.
        val wide = split != null
        val cardInset = if (wide) 0.dp else Gutter
        val uncategorizedShown = shown.uncategorized < 0 && (filter == "all" || filter == "overspent")
        val tableKeys = buildList {
            if (uncategorizedShown) add("uncategorized")
            visibleGroups.forEach { (group, rows) ->
                add(group.key)
                if (group.key !in collapsed) {
                    tables[group.key].orEmpty().forEach { add(it.key) }
                    if (rows.isEmpty() && !group.hidden) add("add:${group.name}")
                }
            }
        }
        fun edge(key: String): Modifier = if (!wide) Modifier else when {
            tableKeys.size == 1 && key == tableKeys[0] -> Modifier.clip(RoundedCornerShape(20.dp))
            key == tableKeys.firstOrNull() -> Modifier.clip(PaneListShape)
            key == tableKeys.lastOrNull() -> Modifier.clip(PaneListFoot)
            else -> Modifier
        }
        // The table as the list has it now, for bringing one of its rows into view ("Show in the budget").
        SideEffect { tableRows = tableKeys }
        // Today's month only, and not under a view of some of the categories.
        // One guide card at a time at the top of Budget (guideCard): closing or acting on a tip brings the first month back.
        val tipDue = tip != null && shownMonth == current && month == current && filter == "all" && prefs.guideTips
        val setupCard = if (shownMonth == current && filter == "all") setupCardKind(setupStatus, setupMark) else null
        val setupRead = setup == null || setupStatus != null
        val card = guideCard(practicing, setupCard != null, tipDue && setupRead, journey != null && shownMonth == current && filter == "all" && setupRead)
        val shownSetup = setupCard?.takeIf { card == GuideCard.Setup }
        val shownTip = tip?.takeIf { card == GuideCard.Tip }
        val shownJourney = journey?.takeIf { card == GuideCard.FirstMonth }
        // A notice, or the way back to this month, coming or going while the list is at its top shows
        // there, rather than landing above the screen's edge as the list holds its first row in place.
        // What's assigned to later months, as a note under Unassigned. While the "Assigned ahead" tip says the same
        // above it, the note steps aside, unless a later month is short (a warning the tip doesn't give).
        val futureNote = (shown.futureAssigned != 0L || shown.shortfalls.isNotEmpty()) && (shownTip?.id != "ahead" || shown.shortfalls.isNotEmpty())
        val budgetCD = budget.rows("accounts").any { it.text("accountType") == "termDeposit" && it.optBoolean("onBudget") }
        val leading = listOf(viewOnly, shownMonth != current, !noAccounts || shown.rta != 0L, budgetCD, futureNote,
            (shown.needsCategory?.total ?: 0) > 0, (counts["overspent"] ?: 0) > 0 && filter == "all", shown.monthNote != null && filter == "all", uncategorizedShown, shownTip != null,
            shownJourney != null, practicing, shownSetup != null)
        KeepAtTop(budgetList, leading)
        LazyColumn(Modifier.fillMaxSize().then(if (wide) Modifier.padding(horizontal = 10.dp) else Modifier).testTag("budget-list").tourTarget(TourStops.LIST), state = budgetList, contentPadding = PaddingValues(top = room, bottom = DockRoom)) {
            // The month's last good figures, with why they couldn't be updated.
            page.error?.let { message -> item(key = "error", contentType = "notice") { PageError(message, retry, pageItem().padding(horizontal = cardInset).padding(bottom = 12.dp)) } }
            if (sample) item(key = "sample", contentType = "notice") {
                SampleBanner(budget, vm, pageItem().padding(horizontal = cardInset).padding(top = 4.dp, bottom = 8.dp))
            }
            // Practice's task bar, where the sample's banner would be.
            if (practicing) item(key = "practice", contentType = "notice") {
                val words = practiceWords.firstOrNull { it.id == task }
                PracticeBar(words, taskOrder.indexOf(task) + 1, taskOrder.size, task != null && task in tasksDone,
                    next = { prefs.practiceTask = nextTask(taskOrder, tasksDone, task) },
                    tasks = { practiceTasks = true }, leave = { vm.leavePractice() },
                    startOver = ::startPracticeOver,
                    modifier = pageItem().padding(horizontal = cardInset).padding(top = 4.dp, bottom = 12.dp))
            }
            // What's left of setting up, ahead of the tips and the first month.
            shownSetup?.let { kind -> item(key = "setup", contentType = "notice") {
                SetupCard(kind, noAccounts, proceed = { setup?.open(vm, it) }, addAccount = { guideAct(GuideAct("addAccount")) },
                    // Closed or used, the finished line is said once.
                    keepUp = { route -> setup?.update(setupKey) { it.copy(ready = false) }; guideAct(GuideAct(route.act)) },
                    hide = { setup?.update(setupKey) { if (it.ready) it.copy(ready = false) else it.copy(card = false) } },
                    modifier = pageItem().padding(horizontal = cardInset).padding(top = 4.dp, bottom = 12.dp))
            } }
            // One tip at a time, under the sample's banner and over everything else.
            shownTip?.let { shownOne -> item(key = "guide-tip", contentType = "notice") {
                TipCard(shownOne, currency, month, pageItem().padding(horizontal = cardInset).padding(top = 4.dp, bottom = 12.dp),
                    act = { tipDone(shownOne, it) }, hide = { tipDone(shownOne, null) })
            } }
            // Your first month, under the tip.
            shownJourney?.let { shownOne -> item(key = "guide-journey", contentType = "notice") {
                JourneyCard(shownOne, currency, act = { milestone, action ->
                    when (action.kind) {
                        "tick" -> firstMonth.tick(milestone.id)
                        "assign" -> if (summary != null) assigning = true
                        // Through the guide, as the check-in's are, so the account form knows the guide opened it.
                        else -> guideAct(GuideAct(action.kind, lesson = milestone.lesson, own = true))
                    }
                }, checkin = { guide?.checkin = true }, hide = { firstMonth.hide() },
                    modifier = pageItem().padding(horizontal = cardInset).padding(top = 4.dp, bottom = 12.dp))
            } }
            if (viewOnly) item(key = "view-only", contentType = "notice") { ViewOnlyChip(pageItem().padding(horizontal = cardInset).padding(bottom = 8.dp)) }
            if (shownMonth != current) item(key = "today", contentType = "today") {
                Row(pageItem().fillMaxWidth().padding(bottom = 8.dp), horizontalArrangement = Arrangement.Center) {
                    FilterPill(stringResource(R.string.month_back_to, shortMonthLabel(current)), false, { onMonth(current) }, Icons.Outlined.Today)
                }
            }
            // With no account and nothing assigned there's no money yet: "All of it is assigned" would
            // be the wrong thing to say, and the prompts below ask for the account.
            if (!noAccounts || shown.rta != 0L) item(key = "unassigned", contentType = "banner") {
                // Its sheet is for the month asked for: not to be opened from the figure of the month being left.
                UnassignedBanner(shown.rta, shownMonth, currency, pageItem().padding(horizontal = cardInset).padding(top = 4.dp, bottom = 12.dp).heldBack(leaving, page.slow)
                    .tourTarget(TourStops.UNASSIGNED)) { assigning = true }
            }
            if (budgetCD) item(key = "liquidity", contentType = "notice") {
                LiquidityEntry(budget, vm, pageItem().padding(horizontal = cardInset).padding(bottom = 12.dp))
            }
            if (futureNote) item(key = "future", contentType = "notice") {
                val text = buildList {
                    if (shown.futureAssigned != 0L) add(stringResource(R.string.future_assigned, money(shown.futureAssigned, currency)))
                    if (shown.shortfalls.isNotEmpty()) {
                        shown.shortfalls.forEach { add(stringResource(R.string.future_short_by, monthLabel(it.first), money(it.second, currency))) }
                        add(stringResource(R.string.future_move_back))
                    } else if (shown.futureAssigned > 0 && shown.futureReadyToAssign + shown.futureAssigned >= 0) add(stringResource(R.string.future_held_back))
                }.joinToString(" ")
                Notice(text, pageItem().padding(horizontal = cardInset).padding(bottom = 12.dp).animateContentSize(), tone = if (shown.shortfalls.isNotEmpty()) "negative" else "info",
                    icon = if (shown.shortfalls.isNotEmpty()) Icons.Outlined.WarningAmber else Icons.Outlined.Info)
            }
            val needs = shown.needsCategory
            if (needs != null && needs.total > 0) item(key = "needs", contentType = "notice") {
                Notice(countText(R.plurals.needs_category_notice, needs.total, money(needs.amount, currency)),
                    pageItem().padding(horizontal = cardInset).padding(bottom = 12.dp).animateContentSize(), tone = "attention", action = stringResource(R.string.common_review),
                    onAction = { onTransactions(RegisterTarget.needsCategory(needs.day)) })
            }
            val overspent = counts["overspent"] ?: 0
            if (overspent > 0 && filter == "all") item(key = "overspent", contentType = "notice") {
                OverspentCard(overspent, pageItem().padding(horizontal = cardInset).padding(bottom = 12.dp).animateContentSize(),
                    // The assistant opens with the request in its message field, for the user to send.
                    cover = askAssistant?.let { ask -> { ask.request(coverPrompt, emptyList()) } }) { filter = "overspent" }
            }
            if (filter != "all") item(key = "view", contentType = "view") {
                Row(pageItem().padding(horizontal = cardInset).padding(bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(stringResource(R.string.budget_view_showing) + " ", color = ur.text2, style = MaterialTheme.typography.bodyMedium)
                    Text(stringResource(BudgetViews.first { it.first == filter }.second), Modifier.weight(1f), color = ur.text, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold)
                    FilterPill(stringResource(R.string.view_show_all), false, { filter = "all" }, Icons.Outlined.Close)
                }
            }
            if (shown.monthNote != null && filter == "all") item(key = "note", contentType = "note") {
                Row(pageItem().padding(horizontal = cardInset).padding(bottom = 12.dp).fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(ur.surface).clickable { planning = true }.padding(14.dp)) {
                    Icon(Icons.AutoMirrored.Outlined.Notes, null, Modifier.size(20.dp), tint = ur.muted)
                    Text(shown.monthNote, Modifier.padding(start = 10.dp), color = ur.text2, style = MaterialTheme.typography.bodyMedium, maxLines = 4, overflow = TextOverflow.Ellipsis)
                }
            }
            if (uncategorizedShown) item(key = "uncategorized", contentType = "category") {
                Box(pageItem().then(edge("uncategorized"))) {
                    // Its own month's spending, as the row counts it and the desktop opens it (H-17).
                    UncategorizedLine(shown.uncategorized, uncategorizedOnCredit(shown.uncategorized, shown.uncategorizedCredit), currency, assignedWidth, availableWidth) {
                        val (from, through) = monthBounds(month)
                        onTransactions(RegisterTarget(category = "__none", from = from, through = through))
                    }
                }
            }
            // The setup card asks for the account itself, and leads whatever else is missing.
            if (filter == "all") budgetEmptyPrompts(noAccounts, visibleGroups.isEmpty(), addAccount, settingUp = shownSetup is SetupCardKind.Steps) { adding = "" }
            else if (visibleGroups.isEmpty()) item(key = "empty", contentType = "empty") {
                EmptyState(stringResource(R.string.view_empty_title), stringResource(R.string.view_empty_detail), stringResource(R.string.view_show_all)) { filter = "all" }
            }
            visibleGroups.forEach { (group, rows) ->
                val open = group.key !in collapsed
                item(key = group.key, contentType = "group") {
                    val hiddenToast = stringResource(R.string.group_hid_categories, group.name)
                    // The rows act on the figures drawn, so they take no taps while those are being replaced.
                    Box(pageItem().then(edge(group.key)).heldBack(page)) { GroupBand(if (group.hidden) groupTitle(HiddenGroup) else group.name, open, rows, group.assigned to group.available, currency, assignedWidth, availableWidth,
                        toggle = { collapsed = if (open) collapsed + group.key else collapsed - group.key },
                        menu = if (group.hidden) null else ({ action ->
                            when (action) {
                                "add" -> adding = group.name
                                "rename" -> renaming = group.name
                                "delete" -> deletingGroup = group.name
                                "hide" -> {
                                    withCurrentBudget(budget, vm) {
                                        vm.hideCategories(group.rows.map { it.id }.distinct())
                                        toast(hiddenToast, true)
                                    }
                                }
                                "reorder" -> arranging = ArrangeStart("groups", "group:${group.name}")
                            }
                        })) }
                }
                if (open) {
                    tables[group.key].orEmpty().forEach { line ->
                        when (line) {
                            is TableLine.Category -> item(key = line.key, contentType = "category") {
                                val row = line.row
                                Box(pageItem().then(edge(row.id)).heldBack(page)) {
                                    CategoryLine(row, assignedWidth, availableWidth,
                                        open = { showCategory(row.id) },
                                        assign = { showCategory(row.id, assign = true) },
                                        move = { moving = MoveRequest(row.id, if (row.available < 0) "from" else "to") },
                                        last = line.last, chosen = docked && row.id == openCategory || row.id in marked,
                                        fold = line.fold, toggleFold = { folds.toggle(row.id) },
                                        canHaveChildren = budget.supportsPlans && index.canHaveChildren(row.id), act = { action -> categoryAction(row, action) })
                                }
                            }
                            is TableLine.Child -> item(key = line.key, contentType = if (line.row.kind == SubcategoryBudgetRow.Kind.Add) "subcategory-add" else "subcategory") {
                                val child = line.row
                                Box(pageItem().then(edge(line.key)).heldBack(page)) {
                                    if (child.kind == SubcategoryBudgetRow.Kind.Add) AddSubcategoryLine(line.parent.name, line.last, line.closes) { addingChild = child.categoryId }
                                    else {
                                        val s = child.subcategory
                                        SubcategoryBudgetLine(child, line.parent.name, shownMonth, currency, line.last,
                                            // Its transactions for the month, as the category's sheet opens them (No subcategory: the category's own).
                                            open = {
                                                val (from, through) = monthBounds(shownMonth)
                                                onTransactions(RegisterTarget(category = child.categoryId, from = from, through = through, subcategory = child.choice))
                                            },
                                            rename = s?.takeIf { !it.archived }?.let { { renamingChild = it } },
                                            archive = s?.takeIf { !it.archived }?.let { { setSubcategoryArchived(it, true, budget, vm, toast) } },
                                            restore = s?.takeIf { it.archived }?.let { { setSubcategoryArchived(it, false, budget, vm, toast) } }, closes = line.closes)
                                    }
                                }
                            }
                        }
                    }
                    if (rows.isEmpty() && !group.hidden) item(key = "add:${group.name}", contentType = "add") {
                        Column(pageItem().then(edge("add:${group.name}")).background(ur.surface)) {
                            ListRow(stringResource(R.string.category_add_a), icon = Icons.Outlined.Add, titleColor = ur.accent, onClick = { adding = group.name }, chevron = false)
                        }
                    }
                }
            }
        }
    } } }
    }
    if (docked) Spacer(Modifier.width(split!!.gap))
    // The open category is made at this one place whether it docks in the pane or floats as a sheet, so
    // unfolding or folding with it open moves it between the two and keeps its page and what's typed
    // there (a target's Starts month, say) rather than making it again. A sheet takes no room here.
    Box(if (docked) Modifier.weight(1f).fillMaxHeight() else Modifier) {
        val id = openCategory
        if (id == null) { if (docked) FoldSideHint() }
        else CompositionLocalProvider(LocalSheetPane provides docked) { categorySheet(id) }
    }
    }
    // Each request has a sheet of its own: one made while another's is open starts from its own category and amount.
    moving?.let { request -> key(request) { MoveMoneySheet(request, budget, summary, month, vm) { moving = null } } }
    if (practiceTasks) PracticeTasksSheet(practiceWords, tasksDone, task, pick = { picked -> prefs.practiceTask = picked; practiceTasks = false },
        startOver = { practiceTasks = false; startPracticeOver() }) { practiceTasks = false }
    if (assigning && summary != null) UnassignedSheet(budget, summary, month, vm, close = { assigning = false },
        assignTo = { assigning = false; moving = MoveRequest(Unassigned, if (summary.optLong("readyToAssign") < 0) "from" else "to") },
        editIncome = { assigning = false; planning = true },
        // Its Targets card's Show: the budget's Overspent or Overfunded view (Request 68).
        showView = { view -> filter = view })
    planner?.let { open -> PlannerScreen(budget, summary, vm, open) { planner = null } }
    if (planning) BudgetPlanningDialog(budget, month, vm) { planning = false }
    adding?.let { group -> NewCategoryDialog(budget, vm, group.ifBlank { null }) { adding = null } }
    addingChild?.let { id ->
        budget.row("categories", id)?.let { category -> key(id) { AddSubcategoryDialog(category, budget, vm, close = { addingChild = null }, added = { folds.setOpen(id, true) }) } }
            ?: run { addingChild = null }
    }
    renamingChild?.let { s -> key(s.id) { RenameSubcategoryDialog(s, budget, vm) { renamingChild = null } } }
    regrouping?.let { id ->
        budget.row("categories", id)?.let { category ->
            key(id) { MoveCategoryToGroup(category, budget, vm, arrange = { arranging = ArrangeStart("categories", "category:$id") }, close = { regrouping = null }) }
        } ?: run { regrouping = null }
    }
    if (addingGroup) NewGroupDialog(budget, vm) { addingGroup = false }
    renaming?.let { group -> RenameGroupDialog(group, budget, vm) { renaming = null } }
    deletingGroup?.let { group -> DeleteGroupDialog(group, budget, vm) { deletingGroup = null } }
    arranging?.let { start -> ArrangeCategoriesScreen(budget, vm, start) { arranging = null } }
    // From the welcome tip, How budgeting works ends with a look around this page.
    if (lesson) LessonScreen(LessonEnd.Tour, currency, close = { lesson = false }, finish = { lesson = false; tour?.request() })
}

/**
 * What an unfinished budget's list says: "Add your first account" while it has none, as the Accounts
 * tab's empty state has it, and "Start your plan" while it has no categories. With both, the account
 * leads and keeps the one filled button; the categories prompt follows, quieter. Under the setup card
 * ([settingUp]), which has the button and offers the account itself, only the quiet one shows.
 */
internal fun LazyListScope.budgetEmptyPrompts(noAccounts: Boolean, noCategories: Boolean, addAccount: () -> Unit, settingUp: Boolean = false, addCategory: () -> Unit) {
    if (noAccounts && !settingUp) item(key = "no-accounts", contentType = "empty") {
        EmptyState(stringResource(R.string.accounts_empty_title), stringResource(R.string.accounts_empty_detail), stringResource(R.string.account_add), addAccount)
    }
    if (noCategories) item(key = "empty", contentType = "empty") {
        if (noAccounts || settingUp) QuietPrompt(stringResource(R.string.budget_empty_title), stringResource(R.string.budget_empty_detail), stringResource(R.string.category_add), addCategory)
        else EmptyState(stringResource(R.string.budget_empty_title), stringResource(R.string.budget_empty_detail), stringResource(R.string.category_add), addCategory)
    }
}

/** Budget steps from month to month (rememberPage's steps) within one language: the model has words in it. */
private fun sameLanguage(from: Any?, to: Any?): Boolean = from is Pair<*, *> && to is Pair<*, *> && from.second == to.second

/** Where the Budget page keeps its models, one for each month it shows. */
private const val BudgetPage = "budget"

/** Where the Budget page keeps its reads of spending by subcategory (SubcategoryReads), one store for the budget open. */
private const val SubcategoryReadsPage = "budget:subcategories"

/**
 * What the Budget page's model is worked out from: the snapshot (the month's totals are worked out with
 * it, so it stands for them too), the language those totals were last worded in (they're read again when it
 * changes), whether there are totals at all, and the month they're as of. The
 * same for a month worked out ahead as for the page, so a month worked out ahead opens as it is.
 */
private fun budgetKeys(vm: BudgetViewModel, budget: JSONObject, summary: JSONObject?): Array<Any?> =
    arrayOf(budget, Fresh.of(vm.state.value.wording), Fresh.of(summary != null), Fresh.of(YearMonth.now().toString()))

/**
 * Works out the budget for the months either side of [month], and [month] itself while the Budget page
 * isn't open ([summary] being its totals), so stepping to one, or opening the page on a month chosen
 * elsewhere (Reports), shows its rows at once. Another month's totals are asked of the engine as a query.
 */
internal fun warmBudgetMonths(vm: BudgetViewModel, budget: JSONObject, summary: JSONObject?, month: String, language: Any?, open: Boolean) {
    val shown = runCatching { YearMonth.parse(month) }.getOrNull() ?: return
    if (!open && summary != null) vm.warm(BudgetPage, month to language, budgetKeys(vm, budget, summary).toList(), lane = "$BudgetPage:this", tab = true) {
        val needs = vm.needsCategory()
        traced("ui.budgetModel") { buildBudgetModel(budget, summary, month, needs) }
    }
    for ((lane, next) in listOf("before" to shown.minusMonths(1), "after" to shown.plusMonths(1))) {
        val other = next.toString()
        vm.warm(BudgetPage, other to language, budgetKeys(vm, budget, summary).toList(), lane = "$BudgetPage:$lane") {
            val today = java.time.LocalDate.now().toString()
            val totals = vm.await("calculate", JSONObject().put("month", other).put("asOfMonth", today.take(7)).put("asOfDate", today)).getOrThrow()
            val needs = vm.needsCategory(today)
            traced("ui.budgetModel") { buildBudgetModel(budget, totals, other, needs) }
        }
    }
}

/** A request to move money: the category it starts from, and whether money goes to or comes from another. */
internal data class MoveRequest(val category: String, val direction: String, val from: String? = null, val amount: Long? = null)

/** Something a widget asked Budget to open (App.kt takes the link): a category, Cover or Assign filled in, or the Unassigned sheet. Each is taken once. */
internal data class BudgetRequest(val key: Int, val kind: String, val id: String? = null, val amount: Long? = null,
                                   /** The month it's for (search's results); a widget's is this month. */
                                   val month: String? = null,
                                   /** Which page of a category's sheet to open on (search: target, subcategories, history). */
                                   val page: String? = null)

/**
 * The month in the middle of the top bar, with the months either side a tap away. It names [shown], the
 * month of the rows under it; the arrows step on from [month], the one asked for, so a second tap made
 * while a month is still being worked out goes on to the next.
 */
@Composable
private fun MonthSwitcher(shown: String, month: String, onMonth: (String) -> Unit) {
    val ym = remember(month) { runCatching { YearMonth.parse(month) }.getOrDefault(YearMonth.now()) }
    // The bar's buttons keep their size at any text size, so the month grows only as far as it has room
    // between them and its arrows: past that its arrows ran under them (A6-F66).
    val scale = LocalDensity.current.fontScale
    val style = MaterialTheme.typography.titleLarge.let { s ->
        if (scale <= MonthTextScale) s else s.copy(fontSize = s.fontSize * (MonthTextScale / scale), lineHeight = s.lineHeight * (MonthTextScale / scale))
    }
    Row(Modifier.tourTarget(TourStops.MONTH), verticalAlignment = Alignment.CenterVertically) {
        IconButton({ onMonth(ym.minusMonths(1).toString()) }, Modifier.size(36.dp)) { Icon(Icons.AutoMirrored.Outlined.KeyboardArrowLeft, stringResource(R.string.month_previous), tint = ur.muted) }
        MonthSelector(month, onMonth, shown, style)
        IconButton({ onMonth(ym.plusMonths(1).toString()) }, Modifier.size(36.dp)) { Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, stringResource(R.string.month_next), tint = ur.muted) }
    }
}

/** The largest the top bar's month grows with the text size: it fits between the bar's buttons up to here. */
private const val MonthTextScale = 1.3f

/** Unassigned as a solid banner: green with money to give jobs to, red when more is assigned than there is. */
@Composable
private fun UnassignedBanner(amount: Long, month: String, currency: String, modifier: Modifier = Modifier, onClick: () -> Unit) {
    // An edit rolls the figure to its new value, up when it's more and down when it's less, as the banner
    // fades to its colour. Another month's figure is the one drawn from the first frame, in the same frame
    // as its name and its rows: the figure is drawn afresh for each month, so it never rolls in from the
    // last month's.
    val fill by animateColorAsState(when { amount > 0 -> ur.positive; amount < 0 -> ur.negative; else -> ur.zeroSoft }, tween(260), label = "unassigned")
    val ink by animateColorAsState(if (amount == 0L) ur.text else if (ur.dark) ur.bg else Color.White, tween(260), label = "unassigned text")
    // The figure is never cut: when "Unassigned ›" leaves it too little room (the largest text), the
    // name goes under it.
    BesideOrUnder(modifier.fillMaxWidth().heightIn(min = 68.dp).clip(RoundedCornerShape(18.dp)).background(fill)
        .clickable(role = Role.Button, onClickLabel = stringResource(R.string.unassigned_assign), onClick = onClick).padding(horizontal = 20.dp, vertical = 10.dp),
        startLines = null, start = {
        Column {
            // While amounts are hidden the figure stays put: which way it rolls would say what changed.
            key(month) { AnimatedContent(amount.takeUnless { AmountPrivacy.hidden }, transitionSpec = {
                val up = (targetState ?: 0L) > (initialState ?: 0L)
                (slideInVertically(tween(260)) { if (up) it / 3 else -it / 3 } + fadeIn(tween(200, delayMillis = 40))) togetherWith
                    (slideOutVertically(tween(200)) { if (up) -it / 3 else it / 3 } + fadeOut(tween(120))) using SizeTransform(clip = false)
            }, contentAlignment = Alignment.CenterStart, label = "unassigned amount") { shown ->
                val figure = money(shown ?: amount, currency)
                Text(figure, Modifier.spokenAmounts(figure), color = ink, fontSize = 28.sp, fontWeight = FontWeight.ExtraBold, style = Tabular, maxLines = 1)
            } }
            Text(when { amount > 0 -> stringResource(R.string.unassigned_tap_to_assign); amount < 0 -> stringResource(R.string.unassigned_over_assigned); else -> stringResource(R.string.unassigned_all_assigned) },
                color = ink.copy(alpha = .85f), style = MaterialTheme.typography.bodySmall)
        }
    }) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(stringResource(R.string.category_unassigned), color = ink, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
            Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, tint = ink)
        }
    }
}

/** How many categories are overspent, with Show for the view of them and, with [cover], the assistant to cover them with. */
@Composable
private fun OverspentCard(count: Int, modifier: Modifier = Modifier, cover: (() -> Unit)? = null, show: () -> Unit) {
    Column(modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(ur.surface).clickable(onClick = show).padding(start = 14.dp, end = 6.dp, top = 6.dp, bottom = 6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            // It grows with its number, at large text.
            val size = maxOf(28.dp, with(LocalDensity.current) { 22.sp.toDp() })
            Box(Modifier.defaultMinSize(size, size).clip(CircleShape).background(ur.negative).padding(horizontal = 6.dp), contentAlignment = Alignment.Center) {
                Text("$count", color = if (ur.dark) ur.bg else Color.White, fontWeight = FontWeight.Bold, fontSize = 14.sp)
            }
            Text(pluralStringResource(R.plurals.overspent_categories, count), Modifier.weight(1f).padding(start = 12.dp), color = ur.text,
                style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium)
            TextButton(show) { Text(stringResource(R.string.common_show), color = ur.accent, fontWeight = FontWeight.Bold) }
        }
        // Under the count, at the line's start: the words are too long to stand beside Show on a phone.
        if (cover != null) TextButton(cover, Modifier.offset(x = (-8).dp).testTag("overspent-cover")) {
            Icon(Icons.Outlined.AutoAwesome, null, Modifier.size(18.dp), tint = ur.accent)
            Spacer(Modifier.width(8.dp))
            Text(stringResource(R.string.assistant_cover), color = ur.accent, fontWeight = FontWeight.SemiBold)
        }
    }
}

/**
 * Over a sample budget, as the desktop's banner: back to your own budget, deleting the sample on the
 * way if you like. With no budget of your own yet, both start one first, in the setup walkthrough.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SampleBanner(budget: JSONObject, vm: BudgetViewModel, modifier: Modifier = Modifier) {
    val scope = rememberCoroutineScope()
    var library by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var working by remember { mutableStateOf(false) }
    // The sample's library id while a budget of your own is made, and whether to delete it once that opens.
    var creating by remember { mutableStateOf<Pair<String, Boolean>?>(null) }
    val defaultName = stringResource(R.string.welcome_default_name)
    val setup = LocalSetup.current
    fun listBudgets() = libraryBudgets(NativeServices.call("library_snapshot") as JSONObject)
    LaunchedEffect(Unit) { runCatching { withContext(Dispatchers.IO) { listBudgets() } }.onSuccess { library = it } }
    // Opens the budget to go back to and deletes the sample once it's closed; with none, starts one.
    fun leave(delete: Boolean) {
        if (working) return
        working = true
        scope.launch {
            runCatching { withContext(Dispatchers.IO) { listBudgets() } }.onSuccess { list ->
                library = list
                val sample = list.firstOrNull { it.optBoolean("current") }?.text("id")
                val target = sampleExit(budget, list)
                if (sample != null && target != null) {
                    vm.service("library_open", JSONObject().put("id", target.text("id")), onError = { working = false; vm.notifyError(it) }) {
                        if (delete) vm.service("library_trash", JSONObject().put("id", sample))
                    }
                    return@onSuccess
                }
                if (sample != null) creating = sample to delete
                working = false
            }.onFailure { working = false; vm.notifyError(it.message ?: Words[R.string.library_load_failed]) }
        }
    }
    Column(modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(ur.accentSoft).padding(14.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row {
            Icon(Icons.Outlined.AutoAwesome, null, Modifier.size(20.dp), tint = ur.accent)
            val title = stringResource(R.string.sample_banner_title)
            val detail = stringResource(R.string.sample_banner_detail)
            Text(buildAnnotatedString {
                withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append(title) }
                append(" ")
                append(detail)
            }, Modifier.padding(start = 10.dp), color = ur.text, style = MaterialTheme.typography.bodyMedium)
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            PrimaryButton(stringResource(if (sampleExit(budget, library) != null) R.string.sample_go_to_mine else R.string.welcome_create), { leave(false) }, enabled = !working)
            SecondaryButton(stringResource(R.string.sample_delete), { leave(true) }, enabled = !working)
        }
    }
    creating?.let { (sample, delete) ->
        // Its currency is the sample's until changed, or an earlier start's.
        val draft = remember { setup?.draft ?: SetupDraft.new(defaultName).let { it.copy(format = it.format.withCurrency(budget.text("currency"))) } }
        NewBudgetForm(draft, stringResource(R.string.welcome_create), stringResource(R.string.create_budget_action), { creating = null },
            stringResource(if (delete) R.string.sample_exit_next_delete else R.string.sample_exit_next)) { next ->
            creating = null
            setup?.run { keep(next); open(vm, leaving = LeavingSample(sample, delete)) }
        }
    }
}

@Composable
private fun ViewsMenu(open: Boolean, close: () -> Unit, filter: String, setFilter: (String) -> Unit, counts: Map<String, Int>, showHidden: Boolean,
                      setHidden: (Boolean) -> Unit, allCollapsed: Boolean, toggleAll: () -> Unit, addCategory: () -> Unit, addGroup: () -> Unit, arrange: () -> Unit,
                      planMonth: () -> Unit, calendar: () -> Unit, checkin: (() -> Unit)? = null, help: (() -> Unit)? = null) {
    UrMenu(open, close) {
        BudgetViews.forEach { (id, label) ->
            val count = counts[id] ?: 0
            UrMenuItem(text = { Text(stringResource(label), fontWeight = if (id == filter) FontWeight.SemiBold else FontWeight.Normal) },
                enabled = id == "all" || count > 0,
                trailingIcon = {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        if (id != "all") Text("$count", color = ur.muted, style = MaterialTheme.typography.bodySmall.merge(Tabular))
                        if (id == filter) Icon(Icons.Outlined.Check, null, Modifier.padding(start = 6.dp), tint = ur.accent)
                    }
                },
                onClick = { setFilter(id); close() })
        }
        MenuDivider()
        UrMenuItem(text = { Text(stringResource(R.string.budget_show_hidden)) }, leadingIcon = { Icon(if (showHidden) Icons.Outlined.Visibility else Icons.Outlined.VisibilityOff, null) },
            trailingIcon = if (showHidden) ({ Icon(Icons.Outlined.Check, null, tint = ur.accent) }) else null, onClick = { setHidden(!showHidden); close() })
        UrMenuItem(text = { Text(if (allCollapsed) stringResource(R.string.common_expand_all) else stringResource(R.string.common_collapse_all)) }, leadingIcon = { Icon(if (allCollapsed) Icons.Outlined.UnfoldMore else Icons.Outlined.UnfoldLess, null) },
            onClick = { toggleAll(); close() })
        UrMenuItem(text = { Text(stringResource(R.string.category_new)) }, leadingIcon = { Icon(Icons.Outlined.Add, null) }, onClick = { addCategory(); close() })
        UrMenuItem(text = { Text(stringResource(R.string.group_new)) }, leadingIcon = { Icon(Icons.Outlined.CreateNewFolder, null) }, onClick = { addGroup(); close() })
        UrMenuItem(text = { Text(stringResource(R.string.arrange_title)) }, leadingIcon = { Icon(Icons.Outlined.SwapVert, null) }, onClick = { arrange(); close() })
        UrMenuItem(text = { Text(stringResource(R.string.plan_ahead)) }, leadingIcon = { Icon(Icons.Outlined.CalendarMonth, null) }, onClick = { calendar(); close() })
        UrMenuItem(text = { Text(stringResource(R.string.month_note_income)) }, leadingIcon = { Icon(Icons.AutoMirrored.Outlined.Notes, null) }, onClick = { planMonth(); close() })
        // The weekly routine, a step away from the page it's mostly about.
        if (checkin != null) {
            MenuDivider()
            UrMenuItem(text = { Text(stringResource(R.string.guide_checkin)) }, leadingIcon = { Icon(Icons.Outlined.EventAvailable, null) }, onClick = { checkin(); close() })
        }
        if (help != null) UrMenuItem(text = { Text(stringResource(R.string.guide_page_help)) }, leadingIcon = { Icon(Icons.AutoMirrored.Outlined.HelpOutline, null) },
            onClick = { help(); close() })
    }
}

/** Preserve a readable name when larger text, long amounts or split view crowd the row.
 * Measure the actual pane, including during a resize. The same layout serves headers and
 * rows so a group's labels always line up with its amounts.
 *
 * The cells are the name, Assigned and Available, and for a row what goes under the name: its note,
 * then its meter. On a phone's width the note runs beneath the figures too, the row's whole width, so
 * "6,500.00 SAR needed by the 31st" keeps to one line; a wide pane has room for it beside them. The
 * meter keeps the name's column, so it doesn't read as a second line between the rows. */
@Composable
private fun BudgetColumns(modifier: Modifier, assignedWidth: Dp, availableWidth: Dp, content: @Composable () -> Unit) {
    Layout(content = content, modifier = modifier) { cells, constraints ->
        val width = constraints.maxWidth
        val amounts = assignedWidth.roundToPx() + availableWidth.roundToPx()
        val stacked = width - amounts < maxOf(108.dp.roundToPx(), 96.sp.roundToPx())
        val separate = amounts > width
        val gap = 5.dp.roundToPx()
        val room = width - amounts
        val beside = !stacked && room >= maxOf(240.dp.roundToPx(), 220.sp.roundToPx())
        val title = cells[0].measure(Constraints.fixedWidth(if (stacked) width else room))
        val column = if (stacked) width else room - 8.dp.roundToPx()
        val note = cells.getOrNull(3)?.measure(Constraints.fixedWidth(if (beside) column else width))
        val meter = cells.getOrNull(4)?.measure(Constraints.fixedWidth(column))
        val noteHeight = note?.height ?: 0
        val lift = if (noteHeight == 0) 0 else if (beside || stacked) 3.dp.roundToPx() else 1.dp.roundToPx()
        val meterHeight = meter?.height ?: 0
        val meterLift = if (meterHeight == 0) 0 else 6.dp.roundToPx()
        val underHeight = lift + noteHeight + meterLift + meterHeight
        val assigned = cells[1].measure(Constraints.fixedWidth(minOf(width, assignedWidth.roundToPx())))
        val available = cells[2].measure(Constraints.fixedWidth(minOf(width, availableWidth.roundToPx())))
        val figuresHeight = if (separate) assigned.height + available.height else maxOf(assigned.height, available.height)
        val named = title.height + underHeight
        val first = maxOf(title.height, figuresHeight)
        val height = maxOf(constraints.minHeight, if (stacked) named + gap + figuresHeight else if (beside) maxOf(named, figuresHeight) else first + underHeight)
        layout(width, height) {
            // Stacked: the name and what's under it, then the figures. Beside: the figures level with the
            // middle of both. Otherwise the figures level with the name, and what's under it beneath them.
            val start = if (stacked) 0 else if (beside) (height - named) / 2 else (height - first - underHeight) / 2
            title.placeRelative(0, if (stacked || beside) start else start + (first - title.height) / 2)
            val below = start + if (stacked || beside) title.height else first
            note?.placeRelative(0, below + lift)
            meter?.placeRelative(0, below + lift + noteHeight + meterLift)
            val top = if (stacked) height - figuresHeight else if (beside) 0 else start
            val rowHeight = if (stacked || beside) height - top else first
            assigned.placeRelative(if (stacked) 0 else title.width, if (separate) top else top + (rowHeight - assigned.height) / 2)
            available.placeRelative(width - available.width, if (separate) top + rowHeight - available.height else top + (rowHeight - available.height) / 2)
        }
    }
}

/**
 * A group as a band across the screen, with the group's Assigned and Available [totals], whichever of
 * its [rows] a view shows. A long press opens its ⋯ menu, as a category's long press opens its own (Request 71).
 */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
private fun GroupBand(name: String, open: Boolean, rows: List<CategoryRowModel>, totals: Pair<Long, Long>, currency: String, assignedWidth: Dp, availableWidth: Dp,
                      toggle: () -> Unit, menu: ((String) -> Unit)?) {
    var menuOpen by remember { mutableStateOf(false) }
    Column(Modifier.background(ur.surface2)) {
        Hairline()
        BudgetColumns(Modifier.fillMaxWidth().combinedClickable(onClickLabel = if (open) stringResource(R.string.fold_collapse, name) else stringResource(R.string.fold_expand, name), onClick = toggle,
            onLongClickLabel = if (menu != null) stringResource(R.string.group_actions_for, name) else null, onLongClick = if (menu != null) ({ menuOpen = true }) else null)
            .heightIn(min = 56.dp).padding(horizontal = Gutter, vertical = 5.dp), assignedWidth, availableWidth) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(if (open) Icons.Outlined.KeyboardArrowDown else Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.size(22.dp), tint = ur.text2)
                Text(Money.own(name), Modifier.weight(1f, fill = false).padding(start = 4.dp), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = ur.text,
                    maxLines = 2, overflow = TextOverflow.Ellipsis, lineHeight = 20.sp)
                if (menu != null) Box {
                    IconButton({ menuOpen = true }, Modifier.size(36.dp)) { Icon(Icons.Outlined.MoreHoriz, stringResource(R.string.group_actions_for, name), Modifier.size(18.dp), tint = ur.muted) }
                    UrMenu(menuOpen, { menuOpen = false }) {
                        UrMenuItem(text = { Text(stringResource(R.string.category_add)) }, leadingIcon = { Icon(Icons.Outlined.Add, null) }, onClick = { menu("add"); menuOpen = false })
                        UrMenuItem(text = { Text(stringResource(R.string.group_rename)) }, leadingIcon = { Icon(Icons.Outlined.Edit, null) }, onClick = { menu("rename"); menuOpen = false })
                        UrMenuItem(text = { Text(stringResource(R.string.arrange_reorder_groups)) }, leadingIcon = { Icon(Icons.Outlined.SwapVert, null) }, onClick = { menu("reorder"); menuOpen = false })
                        if (rows.isNotEmpty()) {
                            UrMenuItem(text = { Text(stringResource(R.string.group_hide_all)) }, leadingIcon = { Icon(Icons.Outlined.VisibilityOff, null) }, onClick = { menu("hide"); menuOpen = false })
                        }
                        MenuDivider()
                        UrMenuItem(text = { Text(stringResource(R.string.group_delete_menu), color = ur.negative) }, leadingIcon = { Icon(Icons.Outlined.DeleteOutline, null, tint = ur.negative) },
                            onClick = { menu("delete"); menuOpen = false })
                    }
                }
            }
            Column(horizontalAlignment = Alignment.End) {
                Text(stringResource(R.string.budget_assigned), fontSize = 12.sp, color = ur.muted, fontWeight = FontWeight.Medium)
                val assigned = money(totals.first, currency)
                Text(assigned, Modifier.spokenAmounts(assigned), fontSize = 15.sp, fontWeight = FontWeight.Bold, color = ur.text, style = Tabular, maxLines = 1)
            }
            Column(horizontalAlignment = Alignment.End) {
                Text(stringResource(R.string.budget_available), fontSize = 12.sp, color = ur.muted, fontWeight = FontWeight.Medium)
                val available = money(totals.second, currency)
                Text(available, Modifier.spokenAmounts(available), fontSize = 15.sp, fontWeight = FontWeight.Bold, color = if (totals.second < 0) ur.negative else ur.text, style = Tabular, maxLines = 1)
            }
        }
        Hairline()
    }
}

/** What a category's long press can do (Request 71), each as the app already does it elsewhere. */
internal enum class CategoryAction { Details, Assign, MoveMoney, Target, Snooze, NameGroupNote, MoveToGroup, AddSubcategory, Hide, Show, Arrange, ReorderGroups, Delete }

/**
 * A category: its name over what it needs (only when there's something to do), Assigned, and the pill.
 * With subcategories to show (Request 35), a small chevron after its name opens and folds their rows,
 * and folded, the name says how many ("Dining Out · 2"). The name and its meter keep the edge and
 * width of the categories beside it (Request 67). A long press opens its actions (Request 71).
 */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
private fun CategoryLine(row: CategoryRowModel, assignedWidth: Dp, availableWidth: Dp, open: () -> Unit, assign: () -> Unit, move: () -> Unit, last: Boolean,
                         chosen: Boolean = false, fold: SubcategoryFold? = null, toggleFold: () -> Unit = {}, canHaveChildren: Boolean = false,
                         act: (CategoryAction) -> Unit = {}) {
    // Settings can hide what targets still need; overspending always shows, and so does "more than
    // needed", which takes the place of what's hidden (Request 69).
    val needsHidden = row.needs && !LocalPreferences.current.showNeeded
    val detail = if (needsHidden) row.spare else row.detail
    val tone = if (needsHidden) Tone.Muted else row.tone
    var menu by remember { mutableStateOf(false) }
    // The category docked beside the budget is tinted, as the open transaction is beside the register.
    Column(Modifier.chosenWash(chosen, ur.accentSoft, ur.surface)) {
        Box {
        BudgetColumns(Modifier.fillMaxWidth().testTag("category:${row.id}")
            .combinedClickable(onClickLabel = stringResource(R.string.common_open_named, row.name), onClick = open,
                onLongClickLabel = stringResource(R.string.common_actions_for, row.name), onLongClick = { menu = true })
            .heightIn(min = 58.dp).padding(horizontal = Gutter, vertical = 9.dp), assignedWidth, availableWidth) {
            Box(Modifier.padding(end = 8.dp)) {
                val name = Money.own(row.name)
                if (fold == null) Text(name, fontSize = 16.sp, fontWeight = FontWeight.Medium, color = ur.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
                // The chevron follows the name, so the name starts where its siblings' do (Request 67).
                else Row(verticalAlignment = Alignment.CenterVertically) {
                    // The name takes what's left and is cut if it must; folded, its count follows on a line
                    // of its own that's never cut ("Dining Out · 2").
                    Text(name, Modifier.weight(1f, fill = false), fontSize = 16.sp, fontWeight = FontWeight.Medium, color = ur.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    if (!fold.open) Text(" · " + Money.own(Money.count(fold.count.toLong())), fontSize = 16.sp, fontWeight = FontWeight.Medium, color = ur.text, maxLines = 1, softWrap = false)
                    SubcategoryChevron(fold.open, row.name, fold.count, toggleFold)
                }
            }
            Row(Modifier.tourTarget(TourStops.assigned(row.id)).clip(RoundedCornerShape(8.dp)).testTag("assign:${row.id}").clickable(role = Role.Button, onClickLabel = stringResource(R.string.category_assign_to, row.name), onClick = assign).padding(vertical = 8.dp),
                horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically) {
                if (row.moved) Box(Modifier.padding(end = 4.dp).size(6.dp).clip(CircleShape).background(ur.accent))
                Text(row.assignedText, Modifier.spokenAmounts(row.assignedText), fontSize = 15.sp, color = if (row.assigned == 0L) ur.muted else ur.text2, style = Tabular, maxLines = 1)
            }
            Box(contentAlignment = Alignment.CenterEnd) {
                PillText(row, move, Modifier.tourTarget(TourStops.available(row.id)))
            }
            // What it needs comes and goes from month to month: the row eases to its new height.
            Box(Modifier.animateContentSize(tween(220))) {
                if (detail != null) {
                    Text(detail, Modifier.spokenAmounts(detail), fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 2, overflow = TextOverflow.Ellipsis, lineHeight = 16.sp,
                        style = LocalTextStyle.current.copy(lineBreak = LineBreak.Heading),
                        color = when (tone) { Tone.Negative -> ur.negative; Tone.Warning -> ur.warning; Tone.Positive -> ur.positive; Tone.Muted -> ur.muted; Tone.Snoozed -> ur.snooze })
                }
            }
            if (row.progress != null && LocalPreferences.current.showTargetBars) TargetBar(row.progress, row.status, Modifier.fillMaxWidth(), row.optionalBalance)
        }
        CategoryActionsMenu(menu, { menu = false }, row, canHaveChildren, act)
        }
        if (!last) Hairline(start = Gutter)
    }
}

/**
 * A category's actions on a long press (Request 71), as iPhone's category menu has them: its details,
 * Assign and Move money, its target and its own settings, then the arrange screen at this category
 * and at its group, and Delete apart in red. A card payment category has only the first four and
 * the arrange screen; a hidden one isn't on the arrange screen, so it has no way there.
 */
@Composable
private fun CategoryActionsMenu(open: Boolean, close: () -> Unit, row: CategoryRowModel, canHaveChildren: Boolean, act: (CategoryAction) -> Unit) {
    UrMenu(open, close) {
        val items = buildList {
            add(Triple(CategoryAction.Details, R.string.inspect_details, Icons.Outlined.Info))
            add(Triple(CategoryAction.Assign, R.string.assign_action, Icons.Outlined.Exposure))
            add(Triple(CategoryAction.MoveMoney, R.string.move_money, Icons.Outlined.SwapHoriz))
            add(Triple(CategoryAction.Target, if (row.hasTarget) R.string.target_edit else R.string.target_create, Icons.Outlined.TrackChanges))
            // Its month's Snooze, or End snooze: its sheet's own.
            if (row.snooze != null) add(Triple(CategoryAction.Snooze, app.urbudget.nativeapp.Snooze.label(row.snooze, row.loan), snoozeIcon(row.snooze)))
            if (!row.payment) {
                add(Triple(CategoryAction.NameGroupNote, R.string.category_details, Icons.Outlined.Edit))
                add(Triple(CategoryAction.MoveToGroup, R.string.move_to_group, Icons.AutoMirrored.Outlined.DriveFileMove))
                if (canHaveChildren) add(Triple(CategoryAction.AddSubcategory, R.string.subcategory_add, Icons.Outlined.AccountTree))
                add(if (row.hidden) Triple(CategoryAction.Show, R.string.category_show, Icons.Outlined.Visibility)
                    else Triple(CategoryAction.Hide, R.string.category_hide, Icons.Outlined.VisibilityOff))
            }
        }
        // The arrange screen at this category and at its group, apart from its own actions, as on iPhone.
        val arrange = if (row.hidden) emptyList() else listOf(
            Triple(CategoryAction.Arrange, R.string.arrange_title, Icons.Outlined.Reorder),
            Triple(CategoryAction.ReorderGroups, R.string.arrange_reorder_groups, Icons.Outlined.SwapVert),
        )
        items.forEach { (action, label, icon) -> UrMenuItem(text = { Text(stringResource(label)) }, leadingIcon = { Icon(icon, null) }, onClick = { close(); act(action) }) }
        if (arrange.isNotEmpty()) MenuDivider()
        arrange.forEach { (action, label, icon) -> UrMenuItem(text = { Text(stringResource(label)) }, leadingIcon = { Icon(icon, null) }, onClick = { close(); act(action) }) }
        if (!row.payment) {
            MenuDivider()
            UrMenuItem(text = { Text(stringResource(R.string.category_delete), color = ur.negative) }, leadingIcon = { Icon(Icons.Outlined.DeleteOutline, null, tint = ur.negative) },
                onClick = { close(); act(CategoryAction.Delete) })
        }
    }
}

/** The Available pill from text already formatted in the model. */
@Composable
private fun PillText(row: CategoryRowModel, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val colors = statusColors(row.status)
    val label = stringResource(R.string.category_move_money_for, row.name)
    val reason = when (row.indicator) {
        "scheduled" -> stringResource(R.string.schedule_unnamed)
        "payment" -> stringResource(R.string.card_set_aside)
        "met" -> stringResource(R.string.target_funded)
        else -> null
    }
    val percent = if (row.progress != null) stringResource(R.string.target_progress_percent, row.progress.toString()) else null
    val description = spokenAmounts(listOfNotNull(reason, row.detail, percent).joinToString(", "))
    // A pill that turns red or green with the month fades to its colour.
    val fill by animateColorAsState(colors.fill, tween(220), label = "pill")
    val content by animateColorAsState(colors.content, tween(220), label = "pill text")
    Row(modifier.semantics { if (description.isNotEmpty()) stateDescription = description }
        .heightIn(min = 32.dp).clip(RoundedCornerShape(16.dp)).background(fill)
        .clickable(role = Role.Button, onClickLabel = label, onClick = onClick).padding(horizontal = 11.dp), verticalAlignment = Alignment.CenterVertically) {
        // A new mark (funded, a bill due, the card set aside) gives way to the last rather than swapping in; a pill shown first has its mark at once.
        Crossfade(row.indicator, animationSpec = tween(160), label = "pill mark") { indicator ->
            if (indicator != "none") Row(verticalAlignment = Alignment.CenterVertically) {
                AvailabilityMark(indicator, row.progress, content)
                Spacer(Modifier.width(4.dp))
            }
        }
        Text(row.availableText, Modifier.spokenAmounts(row.availableText), color = content, fontSize = 15.sp, fontWeight = FontWeight.Bold, style = Tabular, maxLines = 1)
    }
}

@Composable
private fun AvailabilityMark(indicator: String, progress: Int?, color: Color) {
    if (indicator == "progress") {
        val angle by androidx.compose.animation.core.animateFloatAsState((progress ?: 0) * 3.6f, tween(320), label = "target sector")
        Canvas(Modifier.size(14.dp)) {
            drawCircle(color, radius = size.width * .44f, style = Stroke(size.width * .1f))
            drawArc(color, -90f, angle, true, topLeft = center * .37f, size = size * .63f)
        }
        return
    }
    if (indicator == "credit") {
        Box(Modifier.size(14.dp), contentAlignment = AbsoluteAlignment.CenterLeft) {
            Icon(Icons.Outlined.CreditCard, null, Modifier.size(11.dp), tint = color)
            Canvas(Modifier.fillMaxSize()) {
                val w = size.width
                drawLine(color, Offset(.93f * w, .22f * w), Offset(.93f * w, .6f * w), .11f * w)
                drawCircle(color, .067f * w, Offset(.93f * w, .75f * w))
            }
        }
        return
    }
    val icon = when (indicator) {
        "cash" -> Icons.Outlined.ErrorOutline
        "payment" -> Icons.Outlined.CreditCard
        "scheduled" -> Icons.Outlined.CalendarMonth
        "snoozed" -> Icons.Outlined.Bedtime
        "met" -> Icons.Outlined.CheckCircle
        else -> return
    }
    Icon(icon, null, Modifier.size(14.dp), tint = color)
}

/**
 * Whether the Uncategorized row is amber (card debt) rather than red: only when cards spent all of it
 * beyond their own cash ([credit] covers the whole of [activity]). Any of it from cash makes it red, as
 * a category's cash overspending outranks its credit overspending (desktop uncategorizedStatus, H-17).
 */
internal fun uncategorizedOnCredit(activity: Long, credit: Long): Boolean = credit > 0 && credit >= -activity

/** YNAB's Uncategorized row: this month's spending with no category. */
@Composable
private fun UncategorizedLine(activity: Long, credit: Boolean, currency: String, assignedWidth: Dp, availableWidth: Dp, review: () -> Unit) {
    val status = if (credit) "credit" else "negative"
    Column(Modifier.background(ur.surface)) {
        Hairline()
        BudgetColumns(Modifier.fillMaxWidth().clickable(onClick = review).heightIn(min = 58.dp).padding(horizontal = Gutter, vertical = 8.dp), assignedWidth, availableWidth) {
            Text(stringResource(R.string.category_uncategorized), style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, color = ur.text)
            val zero = money(0, currency)
            Text(zero, Modifier.spokenAmounts(zero), textAlign = TextAlign.End, color = ur.muted, fontSize = 15.sp, style = Tabular)
            Box(contentAlignment = Alignment.CenterEnd) {
                AvailablePill(activity, currency, status, onClick = review, label = stringResource(R.string.uncategorized_show))
            }
            Text(stringResource(R.string.category_needed), style = MaterialTheme.typography.bodySmall, color = ur.negative, fontWeight = FontWeight.SemiBold)
        }
        Hairline()
    }
}
