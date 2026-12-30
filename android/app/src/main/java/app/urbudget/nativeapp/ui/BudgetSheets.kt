package app.urbudget.nativeapp.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.*
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.CategoryStatuses
import app.urbudget.nativeapp.Snooze
import app.urbudget.nativeapp.EffectiveTargets
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.fillPhrase
import app.urbudget.nativeapp.parsePhrase
import app.urbudget.nativeapp.MonthLimits
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.SubcategoryChoice
import app.urbudget.nativeapp.TargetChange
import app.urbudget.nativeapp.TargetChanges
import app.urbudget.nativeapp.activitySpending
import app.urbudget.nativeapp.Words
import app.urbudget.nativeapp.isPracticeBudget
import app.urbudget.nativeapp.FormTours
import app.urbudget.nativeapp.formTarget
import app.urbudget.nativeapp.GuideMemory
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.platform.testTag
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import java.time.YearMonth

/** "5 Oct", with the interface's month names. */
private fun shortDay(iso: String?) = iso?.take(10)?.let { runCatching { Money.ltr(LocalDate.parse(it).format(Money.pattern("d MMM"))) }.getOrNull() }

/** One line of a category's moves in a month (desktop/src/moves.ts). */
internal data class MoveLine(val key: String, val at: String?, val what: String, val detail: String?, val amount: Long)

/**
 * A category's moves in a month as the engine lists them (search/moves.rs `categoryMoves`: every
 * change a move made to the category, oldest first), each named by where the money came from or
 * went. When they don't add up to the month's Assigned, a first line makes up the difference.
 */
internal fun categoryMoves(budget: JSONObject, read: JSONObject): List<MoveLine> {
    val names = budget.rows("categories").associate { it.text("id") to it.text("name") }
    val lines = read.rows("moves").map { m ->
        val amount = m.optLong("amount")
        val what = when (m.text("kind")) {
            "quickAssign" -> m.text("detail").ifBlank { null }?.let { Words[R.string.move_quick_assign_named, it] } ?: Words[R.string.quick_assign]
            "merge" -> Words[R.string.move_merged_from, m.text("detail").ifBlank { Words[R.string.move_deleted_category] }]
            "move" -> m.text("otherCategoryId").ifBlank { null }?.let { other ->
                Words[if (amount > 0) R.string.move_moved_from else R.string.move_moved_to, names[other] ?: Words[R.string.move_deleted_category]]
            } ?: Words[if (amount > 0) R.string.move_assigned else R.string.move_returned]
            "assign" -> Words[if (amount > 0) R.string.move_assigned else R.string.move_returned]
            // Any other kind's description has its figures in its words: while amounts are hidden it's named alone.
            else -> m.text("description").let { if (AmountPrivacy.hidden && it.isNotBlank()) Words[R.string.privacy_change_hidden] else it }
        }
        MoveLine("${m.optInt("index")}", m.text("at"), what, null, amount)
    }
    if (read.isNull("earlier")) return lines
    return listOf(MoveLine("earlier", null, Words[R.string.move_earlier], Words[R.string.move_not_itemised], read.optLong("earlier"))) + lines
}

/** A category's moves in [month], read from the engine for its sheet and its history page. */
@Composable
private fun rememberCategoryMoves(vm: BudgetViewModel, budget: JSONObject, id: String, month: String): List<MoveLine> {
    val read = rememberPage(vm, "category:moves", id to month, budget) {
        vm.await("categoryMoves", JSONObject().put("categoryId", id).put("month", month)).getOrThrow()
    }.value
    val language = languageKey()
    return remember(read, budget, language, AmountPrivacy.hidden) { read?.let { categoryMoves(budget, it) }.orEmpty() }
}

/** A target's kind and how often in the engine's words (`targetFields` words, "Set aside every 2 weeks"), a due date as the budget writes dates. */
internal fun targetWords(words: JSONObject?): String? = parsePhrase(words)?.let { phrase ->
    fillPhrase(phrase.text, emptyList(), emptyList(), phrase.dates.map(Money::date)).joinToString("") { it.text }
}

/** Under the category sheet's Target row: the version in effect in [month], in the engine's words. */
@Composable
internal fun rememberTargetWords(vm: BudgetViewModel, budget: JSONObject, id: String, month: String): String? {
    val read = rememberPage(vm, "category:targetWords", listOf(id, month, languageKey()), budget) {
        vm.await("targetFields", JSONObject().put("categoryId", id).put("month", month).put("from", month).put("newChange", true)).getOrThrow()
    }.value
    return remember(read) { read?.let { targetWords(it.optJSONObject("words")) } }
}

/**
 * A sheet's change, sent and waited for, as the desktop and the iPhone wait for one (C-14): [send] is
 * given the callback to pass as the change's own onSuccess. Saved, [done] runs: its message then
 * belongs to this change (its Undo is this change's), and the sheet closes after it. Refused or
 * declined, [failed] hears why, so the sheet stays open on what was typed and says so under its fields.
 * Saved but not shown yet (SavedNotShown) is saved: [done] runs then too, once the queue gets there.
 * The sheet says why itself, so while it's [shown] the app-wide error doesn't say it too (showingOwnFailure).
 */
internal fun BudgetViewModel.awaitChange(send: (onSaved: () -> Unit) -> Unit, failed: (String) -> Unit, shown: () -> Boolean, done: () -> Unit) {
    val failures = operationFailureEpoch
    var finished = false
    showingOwnFailure(shown) { send { finished = true; done() } }
    afterPending {
        if (operationFailureEpoch != failures) failed(operationFailureMessage ?: Words[R.string.model_action_not_saved])
        else if (!finished) { finished = true; done() }
    }
}

/**
 * Whether the sheet that asked is still on screen: false once it has left the composition. A change it
 * sent that fails after it has gone is then said by the app-wide error, as no sheet is there to say it.
 */
@Composable
internal fun rememberShown(): () -> Boolean {
    val shown = remember { java.util.concurrent.atomic.AtomicBoolean(true) }
    DisposableEffect(shown) { onDispose { shown.set(false) } }
    return remember(shown) { { shown.get() } }
}

/**
 * A category's details, as a sheet: what's available and why, Assigned edited on the keypad (with
 * YNAB's per-category shortcuts), this month's moves, the note, and the category's other editors
 * a step further in. A card payment category says what's set aside and offers to make a payment.
 */
@Composable
internal fun CategorySheet(category: JSONObject, budget: JSONObject, total: JSONObject?, summary: JSONObject?, month: String, vm: BudgetViewModel,
                           startAssigning: Boolean, close: () -> Unit, move: (String) -> Unit, transactions: (RegisterTarget) -> Unit, payCard: (String) -> Unit,
                           arrange: (() -> Unit)? = null, startPage: String = "main", ask: Int = 0,
                           /** Opens its plan over the months ahead, for a category that has one (Request 72). */
                           openPlan: (() -> Unit)? = null) {
    val currency = budget.text("currency")
    val id = category.text("id")
    val toast = LocalToast.current
    val state = remember(total) { CategoryStatuses.of(total) }
    // The month's version of the target (Request 59): a change's, when its row says one is in effect.
    val shownTarget = remember(category, total) { TargetChanges.inMonth(category, total) }
    // Whether the month has a target to show and edit: an amount, a goal, or a linked loan's plan.
    val hasTarget = shownTarget.optLong("target") > 0 || shownTarget.optJSONObject("goal") != null || EffectiveTargets.linked(category, total)
    // The row's target in the engine's words, every kind of it (the budget row leaves out some).
    val line = remember(total) { CategoryStatuses.line(total) }
    // Where it starts is taken again each time it's asked for ([ask] counts them): docked beside the budget
    // it stays open, and a tap on its row's Assigned, or a tip's button, asks for the one already there.
    var page by remember(ask) { mutableStateOf(startPage) }
    var editingAssigned by remember(ask) { mutableStateOf(startAssigning) }
    // Hidden amounts: Assigned came up on the keypad to be changed (its row, or its figure on the budget
    // row, was tapped), so the figure it opened with shows, as the setting says an amount you can edit does.
    val assignedReveal = rememberAmountReveal()
    LaunchedEffect(editingAssigned, ask) { if (editingAssigned) assignedReveal.reveal() else assignedReveal.hide() }
    // A linked loan target is its loan's plan: with one loan, Edit plan opens that plan, as the loan's own
    // Edit plan row does; with several, the target page lists them.
    val loanActions = LocalLoanActions.current
    val editPlan: () -> Unit = run {
        val loans = EffectiveTargets.loanIds(category).mapNotNull { budget.row("accounts", it) }
        val open = loanActions?.let { it.setup ?: it.plan }
        val single = loans.singleOrNull()
        if (open != null && single != null && EffectiveTargets.linked(category, total)) ({ close(); open(single) }) else ({ page = "target" })
    }
    var noting by remember { mutableStateOf(false) }
    // Move to group: the groups to pick from, then a new group's name when that's the pick.
    var regrouping by remember { mutableStateOf(false) }
    val assigned = total?.optLong("assigned") ?: 0
    val available = total?.optLong("available") ?: 0
    val prefs = LocalPreferences.current
    // Keyed on the category, so a sync arriving while typing doesn't wipe the keypad; and on the month,
    // which can change beside a docked sheet: the keypad then holds that month's amount, so one typed
    // for a month is never assigned to another.
    val pad = rememberPad(assigned, id, month, ask)
    var error by remember(month, ask) { mutableStateOf<String?>(null) }
    // An assignment on its way: the keypad stays open on it until it's saved, or says why it wasn't.
    var saving by remember(month, ask) { mutableStateOf(false) }
    // While it's open, a refused assignment is said under the keypad alone, not by the app-wide error too.
    val shown = rememberShown()
    if (editingAssigned) retainEditorDraft(vm, "assignment", budget, JSONObject().put("categoryId", id).put("month", month).put("expression", pad.text))
    val paymentAccount = category.text("paymentAccountId")
    val payment = paymentAccount.isNotBlank()
    val moves = rememberCategoryMoves(vm, budget, id, month)
    // What the per-category Quick assign options would set Assigned to, worked out while the keypad is open.
    val suggestions = remember(id, month) { mutableStateMapOf<String, Long>() }
    val jobs = rememberPreviewJobs(id, month, editingAssigned)
    LaunchedEffect(editingAssigned, budget, month) {
        if (!editingAssigned) return@LaunchedEffect
        // Every option's effect on this category alone (quick_assign.rs `autoAssignOptions`): what it adds to its Assigned.
        jobs.track(vm.query("autoAssignOptions", quickAssignRead(quickAssignParams(budget, month, "", listOf(id), limit = false)), onError = {}) { options ->
            listOf("assignedLastMonth", "spentLastMonth", "averageAssigned", "averageSpent").forEach { mode ->
                options.optJSONObject(mode)?.let { suggestions[mode] = assigned + it.optLong("net") }
            }
        })
        // Underfunded kept to the money there is, beside Needed, which isn't (F08).
        jobs.track(vm.query("underfundedPreview", underfundedPreviewParams(month, listOf(id), limit = true), onError = {}) { result ->
            suggestions["onlyAvailable"] = result.optLong("assigned")
            suggestions["onlyAvailableNeed"] = result.optLong("neededBefore")
        })
    }
    // How its Available adds up (guide/explain.rs), with the budget's own figures.
    val explanation = rememberExplanation(vm, budget, summary, month, JSONObject().put("kind", "category").put("id", id))
    val guide = LocalGuide.current
    if (page != "main") {
        CategoryEditor(page, category, budget, total, month, vm, back = { page = "main"; error = null }, close = close)
        return
    }
    // An amount on the keypad that isn't assigned yet.
    val leave = rememberLeave(editingAssigned && !saving && pad.cents != assigned, close)
    UrSheet(leave) {
        // Docked beside the budget it fills its pane, so the keypad sits at the pane's foot.
        Column(Modifier.weight(1f, fill = LocalSheetFills.current).verticalScroll(rememberScrollState()).padding(bottom = if (editingAssigned) 0.dp else 20.dp)) {
            Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(category.text("name"), style = MaterialTheme.typography.headlineSmall, color = ur.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    Text(if (category.optBoolean("hidden")) stringResource(R.string.category_group_hidden, category.text("group")) else category.text("group"), style = MaterialTheme.typography.bodyMedium, color = ur.muted)
                }
                val askAssistant = LocalAssistantAsk.current
                // A shopping run on this category (widgets/WidgetWork.kt): what's left, in a notification, while you shop.
                val context = androidx.compose.ui.platform.LocalContext.current
                val startRun = {
                    app.urbudget.nativeapp.widgets.ShoppingRun.start(context, id, app.urbudget.nativeapp.GuideMemory.budgetKey(vm.state.value.budgetIdentity))
                    toast(Words[R.string.widget_shopping_started, category.text("name")], false)
                    close()
                }
                val askToNotify = androidx.activity.compose.rememberLauncherForActivityResult(androidx.activity.result.contract.ActivityResultContracts.RequestPermission()) { startRun() }
                CategoryMenu(payment, category.optBoolean("hidden"), askAssistant != null, { action ->
                    // The assistant's panel opens on a question about this category, unsent; the sheet gets out of its way.
                    if (action == "ask") { askAssistant?.category(category); close() }
                    else if (action == "shopping") {
                        if (android.os.Build.VERSION.SDK_INT >= 33 && androidx.core.content.ContextCompat.checkSelfPermission(context, android.Manifest.permission.POST_NOTIFICATIONS) != android.content.pm.PackageManager.PERMISSION_GRANTED)
                            askToNotify.launch(android.Manifest.permission.POST_NOTIFICATIONS)
                        else startRun()
                    }
                    else if (action == "hide" || action == "show") setCategoryHidden(category, action == "hide", budget, vm, toast, close)
                    else if (action == "move") regrouping = true
                    else page = action
                })
                IconButton(leave) { Icon(Icons.Outlined.Close, stringResource(R.string.common_close), tint = ur.muted) }
            }
            val colors = statusColors(state.status)
            Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 14.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                val shownAvailable = money(available, currency)
                Text(shownAvailable, Modifier.spokenAmounts(shownAvailable), color = if (state.status == "zero") ur.text else colors.ink, fontSize = 36.sp, fontWeight = FontWeight.ExtraBold, style = Tabular)
                Text(when {
                    state.status == "negative" -> stringResource(R.string.category_overspent)
                    state.status == "credit" -> stringResource(R.string.category_overspent_card)
                    payment -> stringResource(R.string.card_set_aside)
                    else -> stringResource(R.string.budget_available)
                }, color = ur.muted, style = MaterialTheme.typography.bodyMedium)
                if (line != null) line.text({ money(it, currency) }, budget.text("dateFormat") == "mdy").let { said -> Text(said,
                    Modifier.padding(top = 6.dp).spokenAmounts(said), fontWeight = FontWeight.SemiBold, style = MaterialTheme.typography.bodyMedium, textAlign = TextAlign.Center,
                    color = when (line.kind) { "needed" -> ur.warning; "eventually", "moreThanNeeded" -> ur.muted; else -> ur.positive }) }
                if (state.progress != null) {
                    Text(stringResource(R.string.target_progress_percent, state.progress.toString()), Modifier.padding(top = 8.dp),
                        color = ur.muted, style = MaterialTheme.typography.bodySmall)
                    if (state.progress < 100) total?.optJSONObject("targetPeriod")?.let { period ->
                        val funded = stringResource(R.string.widget_of, money(period.optLong("funded"), currency), money(period.optLong("total"), currency))
                        Text(funded, Modifier.spokenAmounts(funded),
                            color = ur.text, style = MaterialTheme.typography.bodyMedium, textAlign = TextAlign.Center)
                    }
                    TargetBar(state.progress, state.status, Modifier.padding(top = 6.dp).fillMaxWidth(.7f), state.eventually > 0 && state.needed == 0L)
                }
                if (hasTarget) TargetControls(category, total, editPlan, snooze = { toggleSnooze(category, total, month, budget, vm, toast) }, buttons = !editingAssigned)
            }
            ListCard(Modifier.padding(horizontal = Gutter)) {
                ListRow(stringResource(R.string.category_carried), value = money(total?.optLong("carried") ?: 0, currency), divider = true)
                Column(Modifier.fillMaxWidth().background(if (editingAssigned) ur.accentSoft else Color.Transparent)) {
                    ListRow(stringResource(R.string.category_assigned_in, shortMonthLabel(month)), onClick = { editingAssigned = true; pad.set(assigned); assignedReveal.reveal() }, chevron = false,
                        trailing = {
                            // While amounts are hidden the figure it opened with shows once it's up to change
                            // (assignedReveal, as PadAmount's once tapped), until they're hidden again; what's typed shows.
                            if (editingAssigned) (if (pad.isSum) Money.ltr(pad.display()) else if (pad.fresh && !assignedReveal.revealed) money(pad.cents ?: 0, currency) else Money.exact(pad.cents ?: 0, currency)).let { typed ->
                                Text(typed, Modifier.spokenAmounts(typed), color = ur.accent, fontSize = 20.sp, fontWeight = FontWeight.ExtraBold, style = Tabular) }
                            else Row(verticalAlignment = Alignment.CenterVertically) {
                                val shownAssigned = money(assigned, currency)
                                Text(shownAssigned, Modifier.spokenAmounts(shownAssigned), style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = FontWeight.SemiBold, color = ur.accent)
                                Icon(Icons.Outlined.Edit, null, Modifier.padding(start = 6.dp).size(16.dp), tint = ur.accent)
                            }
                        }, divider = true)
                }
                // A card payment's activity is the card's own register for the month.
                val (from, through) = monthBounds(month)
                ListRow(stringResource(R.string.budget_activity), value = money(total?.optLong("activity") ?: 0, currency),
                    onClick = { transactions(if (payment) RegisterTarget(account = paymentAccount, from = from, through = through) else RegisterTarget(category = id, from = from, through = through)) },
                    divider = (total?.optLong("upcoming") ?: 0) > 0 || total?.optBoolean("hasTarget") == true)
                if ((total?.optLong("upcoming") ?: 0) > 0) ListRow(stringResource(R.string.category_upcoming), subtitle = stringResource(R.string.category_upcoming_detail), value = money(total!!.optLong("upcoming"), currency), divider = total.optBoolean("hasTarget"))
                val linked = EffectiveTargets.of(total)
                if (linked != null) LinkedTargetRows(linked, currency, editPlan)
                else if (shownTarget.optLong("target") > 0) ListRow(stringResource(R.string.target_label), subtitle = rememberTargetWords(vm, budget, id, month),
                    value = money(shownTarget.optLong("target"), currency), onClick = { page = "target" })
            }
            // Request 35: this month's Spending by subcategory, beside Activity (which stays as the budget counts it).
            if (!editingAssigned && !payment) ActivityByChild(vm, budget, total, id, month, currency) { choice ->
                val (from, through) = monthBounds(month)
                transactions(RegisterTarget(category = id, from = from, through = through, subcategory = choice))
            }
            error?.let { Box(Modifier.padding(horizontal = Gutter, vertical = 8.dp)) { FormError(it) } }
            // Covering and the target are the sheet's own buttons just under it, so the sum offers only Assign,
            // which here is the Assigned row's keypad.
            if (!editingAssigned) AddsUpCard(explanation?.let { e -> e.copy(action = e.action?.takeIf { it.kind == "fund" }) }, currency, month, act = {
                editingAssigned = true; pad.set(assigned + maxOf(state.needed, -available, 0L))
            }, learnMore = { guide?.openLearn(it) }, modifier = Modifier.padding(horizontal = Gutter).padding(top = 12.dp))
            if (!editingAssigned) {
                // A loan's payment category: the loans it pays, and paying them (LoanHeader.kt).
                CategoryLoans(category, budget, summary, month, vm, close)
                // Only an open card in the budget takes a payment (the engine's accountView `cardDestination`).
                if (payment && rememberAccountView(vm, budget)?.get(paymentAccount)?.cardDestination == true)
                    PrimaryButton(stringResource(R.string.card_make_payment), { payCard(paymentAccount) }, Modifier.fillMaxWidth().padding(horizontal = Gutter).padding(top = 14.dp), icon = Icons.Outlined.CreditCard)
                Row(Modifier.fillMaxWidth().padding(horizontal = Gutter, vertical = 14.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    SecondaryButton(stringResource(R.string.move_money), { move(if (available < 0) "from" else "to") }, Modifier.weight(1f), icon = Icons.Outlined.SwapHoriz)
                    // A target is edited under its progress above; without one, this makes it.
                    if (!hasTarget) SecondaryButton(stringResource(R.string.target_create), editPlan, Modifier.weight(1f), icon = Icons.Outlined.TrackChanges)
                }
                ListCard(Modifier.padding(horizontal = Gutter)) {
                    if (openPlan != null) ListRow(stringResource(R.string.open_its_plan), icon = Icons.Outlined.CalendarMonth, onClick = openPlan, divider = true)
                    ListRow(if (category.text("note").isBlank()) stringResource(R.string.note_add) else stringResource(R.string.note_label), subtitle = category.text("note").ifBlank { null },
                        icon = Icons.AutoMirrored.Outlined.Notes, iconTint = ur.text2, iconFill = ur.zeroSoft,
                        titleColor = if (category.text("note").isBlank()) ur.accent else ur.text, onClick = { noting = true })
                }
                SubcategoriesRow(category, budget, Modifier.padding(horizontal = Gutter).padding(top = 12.dp)) { page = "subcategories" }
                if (moves.isNotEmpty()) {
                    Text(stringResource(R.string.category_moves_this_month), Modifier.padding(start = Gutter + 4.dp, top = 16.dp, bottom = 6.dp), style = MaterialTheme.typography.titleSmall, color = ur.text)
                    ListCard(Modifier.padding(horizontal = Gutter)) {
                        val shownMoves = moves.takeLast(5)
                        shownMoves.forEachIndexed { index, line ->
                            ListRow(line.what, subtitle = line.detail ?: shortDay(line.at), value = Money.signed(line.amount, currency),
                                valueColor = if (line.amount < 0) ur.negative else ur.text, divider = index < shownMoves.lastIndex || moves.size > 5)
                        }
                        if (moves.size > 5) ListRow(stringResource(R.string.show_all_count, "${moves.size}"), titleColor = ur.accent, onClick = { page = "history" })
                    }
                }
            } else {
                Row(Modifier.fillMaxWidth().horizontalScrollRow().padding(horizontal = Gutter, vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    assignNeeded(state, total, payment)?.let { needed -> FilterPill(stringResource(R.string.assign_needed, Money.signed(needed, currency)), false, { pad.set(assigned + needed) }) }
                    // Less than it needs is all Unassigned can spare: that, as a choice of its own.
                    val onlyAvailable = suggestions["onlyAvailable"] ?: 0
                    if (state.needed > 0 && !payment && onlyAvailable > 0 && onlyAvailable < (suggestions["onlyAvailableNeed"] ?: 0))
                        FilterPill(stringResource(R.string.assign_only_available, Money.signed(onlyAvailable, currency)), false, { pad.set(assigned + onlyAvailable) })
                    if (available < 0) FilterPill(stringResource(R.string.assign_cover, Money.signed(-available, currency)), false, { pad.set(assigned - available) })
                    listOf("assignedLastMonth" to R.string.range_last_month, "spentLastMonth" to R.string.assign_spent_last_month, "averageAssigned" to R.string.assign_average_assigned,
                        "averageSpent" to R.string.assign_average_spent).forEach { (mode, label) ->
                        suggestions[mode]?.takeIf { it != assigned }?.let { value -> FilterPill(stringResource(R.string.assign_suggestion, stringResource(label), money(value, currency)), false, { pad.set(value) }) }
                    }
                    TextButton({ editingAssigned = false; error = null }) { Text(stringResource(R.string.common_cancel), color = ur.muted) }
                }
            }
        }
        if (editingAssigned) AmountKeypad(pad, onDone = {
            if (saving) return@AmountKeypad
            val cents = pad.cents
            if (cents == null) { error = Words[R.string.sum_finish_before_saving]; return@AmountKeypad }
            // The sheet stays open on the new figures, as the desktop's inspector does; the keypad closes once they're saved.
            withCurrentBudget(budget, vm) {
                // Covering an overspending here (its Cover suggestion, or any raise of a red category) is the
                // first month's "The plan bent" too, as covering it from the move sheet is. Not in practice.
                val covers = available < 0 && cents > assigned && !isPracticeBudget(budget)
                saving = true
                error = null
                vm.awaitChange({ saved -> vm.runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "assignAmount").put("month", month).put("categoryId", id).put("amount", cents)), onSuccess = saved) },
                    failed = { saving = false; error = it }, shown = shown) {
                    saving = false
                    if (covers) prefs.journey(GuideMemory.budgetKey(vm.state.value.budgetIdentity)).tick("moved")
                    editingAssigned = false
                    error = null
                }
            }
        }, doneLabel = stringResource(R.string.assign_action))
    }
    // Its note floats over the budget, even while the category is docked beside it.
    if (noting) CompositionLocalProvider(LocalSheetPane provides false) { NoteDialog(category, budget, vm) { noting = false } }
    // As Hide does, a move closes the sheet: the list shows where it went, with Undo in reach.
    if (regrouping) CompositionLocalProvider(LocalSheetPane provides false) {
        MoveCategoryToGroup(category, budget, vm, arrange, close = { regrouping = false }, moved = close)
    }
}

/**
 * Under the target's progress, in sight as soon as the sheet opens: whether it's snoozed and until
 * when, and what can be done with it. The [buttons] step aside while an amount is typed.
 */
@Composable
private fun TargetControls(category: JSONObject, total: JSONObject?, edit: () -> Unit, snooze: () -> Unit, buttons: Boolean) {
    val loan = Snooze.isLoan(total)
    val on = Snooze.isOn(total)
    Snooze.until(total)?.let { SnoozedPill(it, loan, Snooze.hasBills(total), Modifier.padding(top = 10.dp)) }
    // Little at their sides, so they stay beside each other as Snooze becomes End snooze.
    if (buttons) EvenOrStacked(Modifier.fillMaxWidth().padding(top = 14.dp).testTag("target-controls")) {
        SecondaryButton(stringResource(if (EffectiveTargets.linked(category, total)) R.string.target_edit_plan else R.string.target_edit), edit, icon = Icons.Outlined.Edit, sides = 10.dp)
        if (on != null) SnoozeButton(stringResource(Snooze.label(on, loan, short = true)), on, snooze, sides = 10.dp)
    }
}

/**
 * Hides a category or shows it again, saying so with Undo in reach, then [done]: from its sheet's
 * menu and its row's long press (Request 71).
 */
internal fun setCategoryHidden(category: JSONObject, hidden: Boolean, budget: JSONObject, vm: BudgetViewModel, toast: (String, Boolean) -> Unit, done: () -> Unit = {}) =
    withCurrentBudget(budget, vm) {
        vm.saveCategory(category.text("id"), hidden = hidden)
        toast(Words[if (hidden) R.string.category_hid else R.string.category_shown_again, category.text("name")], true)
        done()
    }

/**
 * Move to group for one category: the groups to pick from, then a new group's name when that's the
 * pick. It goes to the end of the group it joins; [arrange] opens the whole arrangement for anything
 * finer. From its sheet's menu and its row's long press (Request 71); [moved] runs once it has moved.
 */
@Composable
internal fun MoveCategoryToGroup(category: JSONObject, budget: JSONObject, vm: BudgetViewModel, arrange: (() -> Unit)?, close: () -> Unit, moved: () -> Unit = {}) {
    val toast = LocalToast.current
    val id = category.text("id")
    val name = category.text("name")
    val group = category.text("group")
    var naming by remember { mutableStateOf(false) }
    val counts = remember(budget) { budget.rows("categories").filter { !it.optBoolean("hidden") }.groupingBy { it.text("group", "Everyday") }.eachCount() }
    val names = remember(budget) { groupNames(budget) }
    val moveTo = { target: String ->
        close()
        if (target != group) withCurrentBudget(budget, vm) {
            vm.runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "organizeCategory").put("id", id).put("group", target).put("beforeId", JSONObject.NULL)))
            toast(Words[R.string.moved_to_group, name, target], true)
            moved()
        }
    }
    MoveToGroupSheet(stringResource(R.string.move_to_group_named, name), names.map { it to (counts[it] ?: 0) }, group, moveTo,
        newGroup = { naming = true }, arrange = arrange?.let { open -> { close(); open() } }, close = close)
    if (naming) GroupNameDialog(names, close = { naming = false }, done = moveTo)
}

/**
 * What the Assign keypad's Needed chip offers: the Needed the category's Budget row shows ([CategoryStatus.needed]),
 * or null for no chip. A card payment category offers it once the engine says the card needs money, its
 * month row's own `needed` (engine.rs: the card's debt beyond what's set aside, and its scheduled payments).
 */
internal fun assignNeeded(state: app.urbudget.nativeapp.CategoryStatus, total: JSONObject?, payment: Boolean): Long? =
    state.needed.takeIf { it > 0 && (!payment || (total?.optLong("needed") ?: 0L) > 0) }

/** A row that scrolls sideways when its chips don't fit. */
@Composable
private fun Modifier.horizontalScrollRow() = this.then(Modifier.horizontalScroll(rememberScrollState()))

/** The first and last day of a month, for limiting the register to it. */
internal fun monthBounds(month: String): Pair<String, String> = runCatching {
    val ym = YearMonth.parse(month); ym.atDay(1).toString() to ym.atEndOfMonth().toString()
}.getOrDefault("" to "")

@Composable
private fun CategoryMenu(payment: Boolean, hidden: Boolean, assistant: Boolean, open: (String) -> Unit) {
    var expanded by remember { mutableStateOf(false) }
    Box {
        IconButton({ expanded = true }) { Icon(Icons.Outlined.MoreHoriz, stringResource(R.string.category_actions), tint = ur.text2) }
        UrMenu(expanded, { expanded = false }) {
            val items = buildList {
                if (!payment) add(Triple("details", R.string.category_details, Icons.Outlined.Edit))
                if (!payment && !hidden) add(Triple("shopping", R.string.widget_shopping_start, Icons.Outlined.ShoppingCart))
                // A card payment category stays with its card: not moved to another group or hidden, as on
                // iPhone and its long press (one hidden already can still be shown).
                if (!payment) add(Triple("move", R.string.move_to_group, Icons.AutoMirrored.Outlined.DriveFileMove))
                if (!payment) add(Triple("renameGroup", R.string.group_rename_or_merge, Icons.Outlined.DriveFileRenameOutline))
                add(Triple("history", R.string.category_moves_menu, Icons.Outlined.History))
                if (hidden) add(Triple("show", R.string.category_show, Icons.Outlined.Visibility))
                else if (!payment) add(Triple("hide", R.string.category_hide, Icons.Outlined.VisibilityOff))
                if (assistant) add(Triple("ask", R.string.assistant_ask_assistant, Icons.AutoMirrored.Outlined.Chat))
            }
            items.forEach { (id, label, icon) -> UrMenuItem(text = { Text(stringResource(label)) }, leadingIcon = { Icon(icon, null) }, onClick = { open(id); expanded = false }) }
            if (!payment) {
                MenuDivider()
                UrMenuItem(text = { Text(stringResource(R.string.category_delete), color = ur.negative) }, leadingIcon = { Icon(Icons.Outlined.DeleteOutline, null, tint = ur.negative) },
                    onClick = { open("delete"); expanded = false })
            }
        }
    }
}

@Composable
private fun NoteDialog(category: JSONObject, budget: JSONObject, vm: BudgetViewModel, close: () -> Unit) {
    var note by remember { mutableStateOf(category.text("note")) }
    FormDialog(stringResource(R.string.note_label), rememberLeave(changed(note), close), onConfirm = { withCurrentBudget(budget, vm) { vm.saveCategory(category.text("id"), note = note) }; close() }) {
        Field(note, { note = it }, category.text("name"), lines = 6)
    }
}

/** The target kinds the desktop offers, in its words. Imported kinds stay available only to targets that already use them. */
private val targetBehaviours = listOf(
    Triple("set", R.string.target_behaviour_set, R.string.target_behaviour_set_hint),
    Triple("refill", R.string.target_behaviour_refill, R.string.target_behaviour_refill_hint),
    Triple("TB", R.string.target_behaviour_balance, R.string.target_behaviour_balance_hint),
    Triple("TBD", R.string.target_behaviour_by_date, R.string.target_behaviour_by_date_hint),
)

/** The category's editors a step in from its details: target, name and note, order, group, history, delete. */
@Composable
internal fun CategoryEditor(section: String, category: JSONObject, budget: JSONObject, total: JSONObject?, month: String, vm: BudgetViewModel,
                           back: () -> Unit, close: () -> Unit) {
    if (section == "target" && EffectiveTargets.linked(category, total)) { LinkedTargetPage(category, budget, back, close); return }
    if (section == "target") { TargetEditor(category, budget, total, month, vm, back, close); return }
    // Deleting reads the engine's replacement preview and can keep it as a subcategory (CategoryReplacement.kt, brief 03b).
    if (section == "delete") { DeleteCategorySheet(category, budget, vm, back, close); return }
    if (section == "subcategories") { SubcategoriesEditor(category, budget, vm, back, close); return }
    val openedBudget = remember { budget }
    val toast = LocalToast.current
    val currency = budget.text("currency")
    val groups = remember(budget) { groupNames(budget) }
    var note by remember { mutableStateOf(category.text("note")) }
    var name by remember { mutableStateOf(category.text("name")) }
    var group by remember { mutableStateOf(category.text("group")) }
    var hidden by remember { mutableStateOf(category.optBoolean("hidden")) }
    var renameGroup by remember { mutableStateOf(category.text("group")) }
    var error by remember { mutableStateOf<String?>(null) }
    val moves = rememberCategoryMoves(vm, budget, category.text("id"), month)
    if (section != "history") retainEditorDraft(vm, "category:$section", openedBudget,
        JSONObject().put("categoryId", category.text("id")).put("name", name).put("note", note).put("group", group)
            .put("hidden", hidden).put("renameGroup", renameGroup))
    val shown = rememberShown()
    val save: (() -> Unit)? = if (section == "history") null else ({
        runCatching {
            requireCurrentBudget(openedBudget, vm)
            when (section) {
                // The engine's `renameGroup` refuses a blank name and the hidden categories' heading: said under the field.
                "renameGroup" -> {
                    val from = category.text("group")
                    val to = renameGroup.trim()
                    vm.awaitChange({ saved -> vm.runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "renameGroup").put("from", from).put("to", to)), onSuccess = saved) },
                        failed = { error = it }, shown = shown) {
                        if (to in groups && to != from) toast(Words[R.string.group_merged, from, to], true)
                        close()
                    }
                }
                "details" -> { require(name.isNotBlank() && group.isNotBlank()) { Words[R.string.category_name_group_required] }; vm.saveCategory(category.text("id"), name, group, note, hidden); close() }
            }
        }.onFailure { error = it.message }
    })
    val title = when (section) { "details" -> stringResource(R.string.category_details)
        "renameGroup" -> stringResource(R.string.group_rename); else -> stringResource(R.string.category_money_moves) }
    val leave = rememberLeave(changed(name, note, group, hidden, renameGroup), close)
    UrSheet(leave) {
        SheetHeader(title, leave, stringResource(R.string.common_save), save, onBack = { leave.to(back) })
        LazyColumn(Modifier.fillMaxWidth().heightIn(max = screenHeight() * .8f),
            contentPadding = PaddingValues(start = 18.dp, end = 18.dp, bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (section == "history") {
                if (moves.isEmpty()) item { Text(stringResource(R.string.category_no_moves), color = ur.muted) }
                else item {
                    ListCard {
                        moves.forEachIndexed { index, line ->
                            ListRow(line.what, subtitle = line.detail ?: shortDay(line.at), value = Money.signed(line.amount, currency),
                                valueColor = if (line.amount < 0) ur.negative else ur.text, divider = index < moves.lastIndex)
                        }
                    }
                }
                item { Text(stringResource(R.string.category_moves_add_up, monthLabel(month)), color = ur.muted, style = MaterialTheme.typography.bodySmall) }
            } else item {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    when (section) {
                        "details" -> {
                            Field(name, { name = it }, stringResource(R.string.name_label))
                            Choice(stringResource(R.string.group_label), group, groups.map { it to it } + if (group !in groups) listOf(group to group) else emptyList(), { group = it })
                            Field(note, { note = it }, stringResource(R.string.note_label), lines = 4)
                            ListCard { SwitchRow(stringResource(R.string.category_hidden), hidden, { hidden = it }, subtitle = stringResource(R.string.category_hidden_detail)) }
                        }
                        "renameGroup" -> { Field(renameGroup, { renameGroup = it }, stringResource(R.string.group_name)); Text(stringResource(R.string.group_rename_help), color = ur.muted, style = MaterialTheme.typography.bodySmall) }
                    }
                    FormError(error)
                }
            }
        }
    }
}

/** How many periods apart a repeating target comes, as its field has it: left blank (or not a number) it's every one. */
internal fun targetEvery(interval: String): Int = interval.toIntOrNull() ?: 1

/**
 * Whether a repeating target that isn't weekly is due by a date (once, yearly, every few months), not on
 * a day of every month as a plain monthly one is. The form and Save both go by this, so the field
 * shown is the one saved.
 */
internal fun targetDueByDate(cadence: String, interval: String): Boolean = cadence != "1" || targetEvery(interval) > 1

/** Which version of a category's target the editor has open (Request 59). */
internal sealed interface TargetVersion {
    /** The category's own target: from its start until its first change. */
    data object Base : TargetVersion
    /** The change from [from], a month. */
    data class Change(val from: String) : TargetVersion
    /** A new change from a later month. */
    data object New : TargetVersion
}

/**
 * Creating or changing a target, as the desktop's editor does. Opened on [month] it edits the version
 * in effect then (Request 59): the category's own target, or the change its month row says is in
 * effect, named "From January 2027". From there a change ahead opens to be edited, and "Change from a
 * later month…" plans a new one.
 */
@Composable
private fun TargetEditor(category: JSONObject, budget: JSONObject, total: JSONObject?, month: String, vm: BudgetViewModel, back: () -> Unit, close: () -> Unit) {
    // The month's row says which version is in effect, and lists them all (none until the figures come).
    val inEffect = remember(total) { TargetChanges.inRow(total) }
    val home = inEffect?.let { TargetVersion.Change(it.from) } ?: TargetVersion.Base
    var open by remember(home) { mutableStateOf<TargetVersion>(home) }
    // Each version is a form of its own: going to another one starts its fields afresh.
    key(open) {
        val versions = remember(total) { TargetChanges.of(total) }
        val version = open
        // The fields as the engine reads them from the version's stored target (target_changes/form.rs
        // `targetFields`): the category's own, a change's, or for a new change the one in effect then.
        // Read afresh for each opening (its own scope), so one from before a save never fills the form.
        val opening = remember { java.util.UUID.randomUUID().toString() }
        val fields = rememberPage(vm, "target:fields", opening) {
            suspend fun read(from: String?) = vm.await("targetFields", JSONObject().put("categoryId", category.text("id")).put("month", month).put("from", from)
                .put("newChange", version == TargetVersion.New)).getOrThrow()
            when (version) {
                TargetVersion.Base -> read(null)
                is TargetVersion.Change -> read(version.from)
                // A new change's month: by default the first free one after the month shown, this one and the target's start.
                TargetVersion.New -> read(read(null).optString("defaultFrom"))
            }
        }
        val goBack = if (open == home) back else ({ open = home })
        val opened = fields.value
        if (opened == null) UrSheet(close) {
            SheetHeader(stringResource(if (version == TargetVersion.New) R.string.target_change_later_title else R.string.target_edit), close, null, null, onBack = goBack)
            fields.error?.let { PageError(it, fields.retry, Modifier.padding(Gutter)) } ?: DelayedSpinner(Modifier.fillMaxWidth().height(200.dp))
        } else TargetForm(category, budget, month, vm, version, opened, (version as? TargetVersion.Change)?.from ?: opened.optString("defaultFrom").takeIf { version == TargetVersion.New },
            versions, home = open == home, back = goBack, close = close, openVersion = { open = it })
    }
}

/**
 * One version of a target, as the desktop's editor edits it: the four behaviours, the amount on the
 * keypad, how often it repeats and from when. Its tour (the amount, the
 * kinds, how often, when it's due) is its ?'s, and starts by itself once on the practice budget.
 * The version in effect in the month shown ([home]) also lists the changes ahead; a change's month is
 * its start, so it has no Starts field, and only the category's own target says how the Forecast counts it.
 */
@Composable
private fun TargetForm(category: JSONObject, budget: JSONObject, month: String, vm: BudgetViewModel, version: TargetVersion, opened: JSONObject, openedFrom: String?,
                       changes: List<TargetChange>, home: Boolean, back: () -> Unit, close: () -> Unit, openVersion: (TargetVersion) -> Unit) {
    // A change ahead removed from this form is its own edit: the budget it checks against moves on with it.
    var openedBudget by remember { mutableStateOf(budget) }
    val formTour = rememberFormTour(FormTours.TARGET, practice = isPracticeBudget(budget))
    val toast = LocalToast.current
    val currency = budget.text("currency")
    val id = category.text("id")
    // The fields and amount as the engine opened them ([opened], `targetFields`).
    val f = remember { opened.optJSONObject("fields") ?: JSONObject() }
    val amountOpened = remember { opened.optLong("amount") }
    val openedBehaviour = f.text("behaviour").ifBlank { "set" }
    // Whether there's a target to edit or remove: the category's own, a change, but not yet a new change.
    val saved = version is TargetVersion.Change || (version == TargetVersion.Base && (category.optJSONObject("goal") != null || category.optLong("target") > 0))
    var behaviour by remember { mutableStateOf(openedBehaviour) }
    val pad = rememberPad(amountOpened.takeIf { it > 0 }, id)
    var keypad by remember { mutableStateOf(amountOpened <= 0) }
    var from by remember { mutableStateOf(openedFrom.orEmpty()) }
    var due by remember { mutableStateOf(f.text("due")) }
    var cadence by remember { mutableStateOf(f.optInt("cadence", 1).toString()) }
    var interval by remember { mutableStateOf(if (f.isNull("interval")) "1" else f.optInt("interval", 1).toString()) }
    var weekday by remember { mutableStateOf(f.optInt("weekday").toString()) }
    var monthDay by remember { mutableStateOf(f.optInt("monthDay").toString()) }
    var start by remember { mutableStateOf(f.text("start").ifBlank { month }) }
    var error by remember { mutableStateOf<String?>(null) }
    // A save or removal on its way: Save waits, and the form stays until it's saved (C-14).
    var saving by remember { mutableStateOf(false) }
    val shown = rememberShown()
    var confirmRemove by remember { mutableStateOf(false) }
    // How the Forecast counts the target (F11): "automatic", "everyday" or "setAside".
    val savedTreatment = category.text("forecastTreatment")
    var treatment by remember { mutableStateOf(savedTreatment.takeIf { it == "everyday" || it == "setAside" } ?: "automatic") }
    // The amount its effects are worked out for: the keypad's, once it closes, not at each key.
    var forecastAmount by remember { mutableStateOf(amountOpened) }
    val need = behaviour == "set" || behaviour == "refill"
    // A target due once can't be due before the month it starts (its Starts, or a change's From): the date picker begins there.
    val earliestDue = earliestTargetDue(if (version == TargetVersion.Base) start else from, targetDueOnce(behaviour, cadence))
    val payment = category.text("paymentAccountId").isNotBlank()
    val options = targetBehaviours + listOfNotNull(
        if (openedBehaviour == "MF") Triple("MF", R.string.target_kind_monthly_funding, R.string.target_behaviour_monthly_funding_hint) else null,
        if (openedBehaviour == "DEBT") Triple("DEBT", R.string.target_behaviour_debt, R.string.target_behaviour_debt_hint) else null,
    )
    retainEditorDraft(vm, "target", openedBudget, JSONObject().put("categoryId", id).put("behaviour", behaviour)
        .put("amountExpression", pad.text).put("due", due).put("cadence", cadence).put("interval", interval).put("weekday", weekday)
        .put("monthDay", monthDay).put("start", start)
        .apply { if (version != TargetVersion.Base) put("from", from) })
    // The fields as the form opened: the engine rewrites only the timing that changed from them.
    val openedFields = remember { TargetFields(behaviour, cadence, interval, weekday, monthDay, due, start) }
    /** The form as it would be saved for [amount]: the engine builds the goal from it (target_changes/form.rs). */
    fun formFor(amount: Long): JSONObject = targetForm(TargetFields(behaviour, cadence, interval, weekday, monthDay, due, start), openedFields,
        amount, month, from.takeIf { version != TargetVersion.Base }, version == TargetVersion.New)
    // The engine's word on the treatment, for the category's own target alone: a change doesn't say how the Forecast counts it.
    val forecast = if (version == TargetVersion.Base) {
        // One the engine can't save yet (no amount, a date it refuses) previews the saved target.
        val draft = remember(forecastAmount, behaviour, due, cadence, interval, weekday, monthDay, start, month) { formFor(forecastAmount).toString() }
        rememberPage(vm, "target:forecastTreatment", id to draft, budget) {
            vm.await("forecastTreatment", forecastTreatmentParams(id, LocalDate.now().toString(), JSONObject(draft))).getOrThrow()
        }.value
    } else null
    // A new change's month, refused here when it isn't after the month shown or already has a change, in the
    // engine's words (`targetFields` fromRefusal), read again when the month or the changes move under it.
    // One the engine refuses at save (this month or earlier, the target's start or earlier) is refused in its words then.
    var fromRefused by remember { mutableStateOf(opened.optJSONObject("fromRefusal")) }
    val openedChoice = remember { Triple(openedFrom, month, changes) }
    if (version == TargetVersion.New) LaunchedEffect(from, month, changes) {
        if (Triple(from, month, changes) == openedChoice) return@LaunchedEffect
        vm.await("targetFields", JSONObject().put("categoryId", id).put("month", month).put("from", from).put("newChange", true))
            .getOrNull()?.let { fromRefused = it.optJSONObject("fromRefusal") }
    }
    val refusal = if (version == TargetVersion.New) parsePhrase(fromRefused)?.let { p -> fillPhrase(p.text, emptyList(), p.months.map(::monthLabel)).joinToString("") { it.text } } else null
    // The months a new change's From and the target's own Starts can take, as the engine has them.
    val limits = remember {
        val from = opened.optJSONObject("fromLimits")
        val taken = from?.optJSONArray("taken")
        MonthLimits(earliest = from?.optString("earliest")?.let(MonthLimits::parse), taken = (0 until (taken?.length() ?: 0)).map { taken!!.optString(it) }.toSet())
    }
    val startLimits = remember { MonthLimits(latest = opened.optJSONObject("startLimits")?.optString("latest")?.let(MonthLimits::parse)) }
    // Each change ahead in words, by its month.
    val aheadWords = remember {
        val ahead = opened.optJSONArray("ahead")
        (0 until (ahead?.length() ?: 0)).mapNotNull { ahead!!.optJSONObject(it) }.associate { it.optString("from") to targetWords(it.optJSONObject("words")) }
    }
    /** Sends a save or removal and waits for it (awaitChange): [done] once it's saved, why not under the fields when it isn't. */
    fun send(change: (onSaved: () -> Unit) -> Unit, done: () -> Unit) {
        saving = true
        error = null
        vm.awaitChange(change, failed = { saving = false; error = it }, shown = shown) { saving = false; done() }
    }
    // A change's own page opened from the list ahead goes back to it once saved or removed, as the
    // iPhone's does; the month's own version closes the category (§6).
    val leave = { if (home) close() else back() }
    val save: () -> Unit = save@{
        if (saving) return@save
        runCatching {
            requireCurrentBudget(openedBudget, vm)
            val amount = pad.cents ?: error(Words[R.string.transaction_finish_sum])
            require(amount > 0) { Words[if (version == TargetVersion.Base) R.string.target_amount_required else R.string.target_change_amount_required] }
            refusal?.let { throw IllegalArgumentException(it) }
            val form = formFor(amount)
            when (version) {
                TargetVersion.Base -> {
                    val store = { saved: () -> Unit -> vm.saveTargetForm(id, form, onSuccess = saved) }
                    val said = Words[R.string.target_set_toast, category.text("name"), money(amount, currency)]
                    val done = { toast(said, true); close() }
                    // What the treatment becomes is worked out for the target as saved: a choice it can't keep
                    // goes with the old one. Without a choice, saved or made, it's the plain save.
                    if (treatment != "automatic" || savedTreatment.isNotEmpty()) {
                        saving = true
                        error = null
                        vm.query("forecastTreatment", forecastTreatmentParams(id, LocalDate.now().toString(), form), onError = { saving = false; error = it }) { read ->
                            val change = forecastTreatmentToSave(read, treatment)
                            send({ saved -> vm.saveTargetForm(id, form, change, onSuccess = saved) }, done)
                        }
                    } else send(store, done)
                }
                // A change, new or not: the engine keeps the list in order and sets its start month.
                is TargetVersion.Change, TargetVersion.New -> {
                    val said = Words[R.string.target_change_set_toast, category.text("name"), money(amount, currency), monthLabel(from)]
                    send({ saved -> vm.saveTargetForm(id, form, onSuccess = saved) }) { toast(said, true); leave() }
                }
            }
        }.onFailure { error = it.message }
    }
    val removeChange: (String, Boolean) -> Unit = { at, closing ->
        if (!saving) withCurrentBudget(openedBudget, vm) {
            val said = Words[R.string.target_change_removed_toast, category.text("name"), monthLabel(at)]
            send({ saved -> vm.removeTargetChange(id, at, onSuccess = saved) }) {
                toast(said, true)
                if (closing) leave() else vm.state.value.budget?.let { openedBudget = it }
            }
        }
    }
    val removeTarget = {
        if (!saving) withCurrentBudget(openedBudget, vm) {
            val said = Words[R.string.target_removed_toast, category.text("name")]
            send({ saved -> vm.saveTarget(id, null, onSuccess = saved) }) { toast(said, true); close() }
        }
    }
    val unsaved = rememberLeave(changed(behaviour, pad.text, from, due, cadence, interval, weekday, monthDay, start, treatment), close)
    UrSheet(unsaved, holdsTour = true) {
        // All of it in one scrolling column, so every field its tour points at is laid out, shown or scrolled away.
        val scroll = rememberScrollState()
        FormTourFrame(formTour, Modifier.fillMaxWidth(), scroll) {
            Column {
                SheetHeader(when {
                    version == TargetVersion.New -> stringResource(R.string.target_change_later_title)
                    saved -> stringResource(R.string.target_edit)
                    else -> stringResource(R.string.target_create)
                }, unsaved, stringResource(R.string.common_save), { save() }, enabled = !saving, onBack = { unsaved.to(back) }, help = formTour)
                Column(Modifier.fillMaxWidth().weight(1f, fill = false).tourTarget(FormTours.VIEW).verticalScroll(scroll).padding(start = 18.dp, end = 18.dp, bottom = 16.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    // Which version this is: a change says the month it applies from; a new one asks for it.
                    if (version is TargetVersion.Change) TargetChangeFrom(version.from)
                    if (version == TargetVersion.New) TargetChangeMonth(from, refusal, limits) {
                        due = changeDueFrom(due, from, it, targetDueOnce(behaviour, cadence)); from = it; error = null
                    }
                    Column(Modifier.fillMaxWidth().tourTarget(formTarget(FormTours.TARGET, "amount")).clip(RoundedCornerShape(18.dp)).background(if (keypad) ur.accentSoft else ur.surface2).clickable { keypad = true; pad.fresh = true }.padding(vertical = 14.dp),
                        horizontalAlignment = Alignment.CenterHorizontally) {
                        PadAmount(pad, currency, color = if (keypad) ur.accent else ur.text)
                        Text(if (behaviour == "TB" || behaviour == "TBD") stringResource(R.string.target_balance_to_reach) else stringResource(R.string.target_amount_each_period), color = ur.muted, style = MaterialTheme.typography.bodySmall)
                    }
                    ListCard(Modifier.tourTarget(formTarget(FormTours.TARGET, "behavior"))) {
                        options.forEachIndexed { index, (option, label, hint) ->
                            Row(Modifier.fillMaxWidth().clickable(role = Role.RadioButton) { behaviour = option }.padding(horizontal = 12.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                                RadioButton(behaviour == option, { behaviour = option }, colors = RadioButtonDefaults.colors(selectedColor = ur.accent))
                                Column(Modifier.weight(1f).padding(start = 4.dp)) {
                                    Text(stringResource(label), style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, color = ur.text)
                                    Text(stringResource(hint), style = MaterialTheme.typography.bodySmall, color = ur.muted)
                                }
                            }
                            if (index < options.lastIndex) Hairline(start = 52.dp)
                        }
                    }
                    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        if (need) {
                            val language = languageKey()
                            val cadences = remember(language) {
                                listOf("0" to Words[R.string.cadence_option_once], "1" to Words[R.string.repeat_monthly], "2" to Words[R.string.repeat_weekly], "13" to Words[R.string.repeat_yearly]) +
                                    (3..12).map { it.toString() to Words.count(R.plurals.cadence_option_every_months, (it - 1).toLong()) } + listOf("14" to Words[R.string.cadence_option_every_two_years])
                            }
                            // How often: the cadence and its "every so many".
                            Column(Modifier.tourTarget(formTarget(FormTours.TARGET, "repeat")), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                                Choice(stringResource(R.string.target_repeats), cadence, cadences, { cadence = it; interval = "1" })
                                if (cadence in listOf("1", "2", "13")) Field(interval, { interval = it }, stringResource(when (cadence) { "2" -> R.string.target_interval_weeks; "13" -> R.string.target_interval_years; else -> R.string.target_interval_months }), true)
                            }
                            // Day 0 is Sunday, as the desktop and YNAB number them. The day of the week is when a weekly one is due.
                            if (cadence == "2") Box(Modifier.tourTarget(formTarget(FormTours.TARGET, "due"))) {
                                Choice(stringResource(R.string.target_day_of_week), weekday, remember(language) { (0..6).map { i -> i.toString() to Money.weekday(java.time.DayOfWeek.of(if (i == 0) 7 else i)) } }, { weekday = it })
                            }
                            else if (targetDueByDate(cadence, interval)) Box(Modifier.tourTarget(formTarget(FormTours.TARGET, "due"))) {
                                DateField(due, { due = it }, if (cadence == "0") stringResource(R.string.target_needed_by) else stringResource(R.string.target_first_due), earliest = earliestDue)
                            }
                            // A monthly one is due on a day of every month, the last unless one is chosen.
                            else Column(Modifier.tourTarget(formTarget(FormTours.TARGET, "due")), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                val days = remember(language) { listOf("0" to Words[R.string.target_due_last_day]) + (1..31).map { it.toString() to CategoryStatuses.ordinal(it) } }
                                Choice(stringResource(R.string.target_due_day), monthDay, days, { monthDay = it })
                                if ((monthDay.toIntOrNull() ?: 0) > 28) Text(stringResource(R.string.target_due_day_short_months), Modifier.padding(start = 4.dp),
                                    color = ur.muted, style = MaterialTheme.typography.bodySmall)
                            }
                        }
                        if (behaviour == "TBD") Box(Modifier.tourTarget(formTarget(FormTours.TARGET, "due"))) { DateField(due, { due = it }, stringResource(R.string.target_reach_by), earliest = earliestDue) }
                        // The target's own start stays before its first change: moved onto or past one, that change would stop counting without a word.
                        // A target due once moves its date along when it would be due before it starts (Request 65).
                        if (behaviour != "TB" && version == TargetVersion.Base) MonthField(start, { start = it; due = targetDueFrom(due, it, targetDueOnce(behaviour, cadence)) },
                            stringResource(R.string.target_starts), startLimits)
                        forecast?.let { read -> ForecastTreatmentField(read, treatment, currency) { treatment = it } }
                        // The month's own version lists what changes after it, and plans another (not for a target of no ordinary kind).
                        if (home && saved && TargetChanges.ordinary(category)) TargetChangesAhead(changes.filter { it.from > month }, aheadWords, currency,
                            open = { unsaved.to { openVersion(TargetVersion.Change(it)) } }, remove = { removeChange(it, false) }, add = { unsaved.to { openVersion(TargetVersion.New) } })
                        if (version == TargetVersion.New) rememberTargetChangesHelp()?.let { TargetChangesHelp(it) }
                        FormError(error)
                        if (version is TargetVersion.Change) TextButton({ removeChange(version.from, true) }) { Text(stringResource(R.string.target_change_remove), color = ur.negative) }
                        else if (saved) TextButton({ if (changes.isNotEmpty()) confirmRemove = true else removeTarget() }) { Text(stringResource(R.string.target_remove), color = ur.negative) }
                    }
                }
                if (keypad) AmountKeypad(pad, { keypad = false; pad.cents?.let { forecastAmount = it } })
            }
        }
    }
    // Removing the whole target takes its changes ahead with it: how many is said first.
    if (confirmRemove) RemoveTargetDialog(category.text("name"), changes.size, remove = { confirmRemove = false; removeTarget() }) { confirmRemove = false }
}

/**
 * How the Forecast counts the target: the choice where the engine offers one, with what Automatic
 * does and why; a saved choice that can't count now, with a reset; one the target can't keep, said
 * (desktop TargetEditor.tsx).
 */
@Composable
internal fun ForecastTreatmentField(read: JSONObject, treatment: String, currency: String, choose: (String) -> Unit) {
    val saved = read.optString("saved")
    val stale = read.optBoolean("stale")
    if (read.optBoolean("offer")) Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Choice(stringResource(R.string.forecast_treatment), treatment, listOf(
            "automatic" to stringResource(R.string.forecast_treatment_automatic, forecastTreatmentName(read.optString("automatic"))),
            "everyday" to stringResource(R.string.forecast_treatment_everyday),
            "setAside" to stringResource(R.string.forecast_treatment_set_aside),
        ), choose)
        val help = forecastTreatmentHelp(read, treatment, currency)
        Text(help, Modifier.padding(start = 4.dp).spokenAmounts(help), color = ur.muted, style = MaterialTheme.typography.bodySmall)
    } else if (saved.isNotEmpty() && (stale || read.optString("suppressed").isNotEmpty())) Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        ListCard {
            ListRow(stringResource(R.string.forecast_treatment),
                value = if (!stale && treatment == "automatic") stringResource(R.string.forecast_treatment_automatic_plain) else forecastTreatmentName(saved))
        }
        val said = when {
            stale -> stringResource(R.string.forecast_treatment_removed)
            treatment == "automatic" -> stringResource(R.string.forecast_treatment_resets)
            else -> forecastTreatmentHelp(read, treatment, currency)
        }
        Text(said, Modifier.padding(start = 4.dp).spokenAmounts(said), color = ur.muted, style = MaterialTheme.typography.bodySmall)
        if (!stale && treatment != "automatic") TextButton({ choose("automatic") }) { Text(stringResource(R.string.forecast_treatment_reset), color = ur.accent) }
    }
}

/**
 * A month field: the month as the budget's date format writes its dates ("2027-01", "01/2027" or
 * "Jan 2027", [Money.month], Request 65), read out by its whole name. A tap opens the month sheet on
 * it, which offers only the months [limits] lets the form save.
 */
@Composable
internal fun MonthField(month: String, onChange: (String) -> Unit, label: String, limits: MonthLimits = MonthLimits()) {
    var picking by remember { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(fieldFill()).clickable(onClickLabel = stringResource(R.string.month_choose)) { picking = true }
        .padding(start = 16.dp, end = 12.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(label, style = MaterialTheme.typography.bodySmall, color = ur.muted)
            Text(Money.month(month), Modifier.semantics { contentDescription = monthLabel(month) }, style = MaterialTheme.typography.bodyLarge, color = ur.text)
        }
        Icon(Icons.Outlined.CalendarMonth, null, tint = ur.muted)
    }
    if (picking) MonthPickerSheet(month, { onChange(it); picking = false }, limits) { picking = false }
}

/**
 * What covering an overspending of [overspent] takes from a source that has [has]: all of it when
 * the source has enough, otherwise everything the source has. With nothing to give (or no source
 * chosen yet) it's the whole overspending, so the amount still says what's needed.
 */
internal fun coverAmount(overspent: Long, has: Long?): Long = if (has != null && has in 1 until overspent) has else overspent

/**
 * The amount the Move money sheet opens with, for a category (or Unassigned) that has [start]:
 * [cover] when it's covering overspending; what's short when it's below zero; nothing (null, an
 * empty keypad) when assigning from Unassigned, since all of it rarely belongs in one category;
 * otherwise what the category has to move.
 */
internal fun moveStartAmount(fromUnassigned: Boolean, start: Long, cover: Long?): Long? = when {
    cover != null -> cover
    start < 0 -> -start
    fromUnassigned -> null
    else -> start
}

/**
 * Moving money, as a sheet: from one category (or Unassigned) to another, the amount on the keypad.
 * Assigning from Unassigned opens with no amount (moveStartAmount).
 * Covering overspending takes from Unassigned when it has money, and opens with as much of the
 * overspending as the source can give (coverAmount); choosing another source sets the amount again,
 * until one has been typed.
 */
@Composable
internal fun MoveMoneySheet(request: MoveRequest, budget: JSONObject, summary: JSONObject?, month: String, vm: BudgetViewModel, close: () -> Unit) {
    val openedBudget = remember { budget }
    val prefs = LocalPreferences.current
    val toast = LocalToast.current
    val currency = budget.text("currency")
    val totals = remember(summary) { summary?.rows("categories")?.associateBy { it.text("id") }.orEmpty() }
    val names = remember(budget) { budget.rows("categories").associate { it.text("id") to it.text("name") } }
    fun available(id: String) = if (id == Unassigned) summary?.optLong("readyToAssign") ?: 0 else totals[id]?.optLong("available") ?: 0
    val unassignedName = stringResource(R.string.category_unassigned)
    val chooseCategory = stringResource(R.string.category_choose_a)
    fun name(id: String) = if (id == Unassigned) unassignedName else names[id] ?: chooseCategory
    val start = available(request.category)
    val rta = summary?.optLong("readyToAssign") ?: 0
    var from by remember { mutableStateOf(request.from ?: when { request.direction == "to" -> request.category; start < 0 && rta > 0 && request.category != Unassigned -> Unassigned; else -> "" }) }
    var to by remember { mutableStateOf(if (request.direction == "from") request.category else "") }
    // Covering this category's overspending: the amount is what the source can give of it.
    val overspent = if (start < 0 && request.direction != "to" && request.category != Unassigned) -start else 0L
    fun covered(source: String) = coverAmount(overspent, source.takeIf { it.isNotBlank() }?.let(::available))
    val pad = rememberPad(request.amount ?: moveStartAmount(request.category == Unassigned, start, if (overspent > 0) covered(from) else null))
    // The amount the sheet last put in: while it's still there, a new source puts in its own.
    var suggested by remember { mutableStateOf(pad.cents) }
    LaunchedEffect(from) {
        if (overspent > 0 && pad.cents == suggested) covered(from).let { if (it != pad.cents) { pad.set(it); suggested = it } }
    }
    var keypad by remember { mutableStateOf(false) }
    var picking by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    // A move on its way: the sheet stays until it's saved, and says why when it isn't (C-14).
    var saving by remember { mutableStateOf(false) }
    val shown = rememberShown()
    retainEditorDraft(vm, "moveMoney", openedBudget, JSONObject().put("from", from).put("to", to).put("month", month).put("expression", pad.text))
    val title = when {
        request.category == Unassigned && start >= 0 -> stringResource(R.string.unassigned_assign)
        start < 0 && request.category != Unassigned -> stringResource(R.string.cover_overspending)
        else -> stringResource(R.string.move_money)
    }
    // The amount the sheet put in itself isn't something typed.
    val leave = rememberLeave(changed(from, to) || pad.cents != suggested, close)
    UrSheet(leave) {
        SheetHeader(title, leave, null, null, cancelFirst = true)
        Column(Modifier.padding(horizontal = Gutter).padding(bottom = if (keypad) 8.dp else 20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(if (keypad) ur.accentSoft else ur.surface2).clickable { keypad = true; pad.fresh = true }.padding(vertical = 18.dp),
                contentAlignment = Alignment.Center) {
                // Nothing typed yet: the zero is grey with what to do under it, not an amount that looks entered.
                val empty = !keypad && !pad.isSum && (pad.cents ?: 0L) == 0L
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    PadAmount(pad, currency, color = if (keypad) ur.accent else if (empty) ur.muted else ur.text)
                    if (empty) Text(stringResource(R.string.amount_type), color = ur.muted, style = MaterialTheme.typography.bodySmall)
                }
            }
            ListCard(Modifier.border(1.dp, ur.border, RoundedCornerShape(18.dp))) {
                MoveEnd(stringResource(R.string.reimburse_from), from, ::name, ::available, currency) { picking = "from" }
                Box(Modifier.fillMaxWidth()) {
                    Hairline(Modifier.align(Alignment.Center))
                    Box(Modifier.align(Alignment.Center).size(34.dp).clip(CircleShape).background(ur.surface).border(1.dp, ur.border, CircleShape)
                        .clickable(onClickLabel = stringResource(R.string.move_swap)) { val f = from; from = to; to = f }, contentAlignment = Alignment.Center) {
                        Icon(Icons.Outlined.SwapVert, stringResource(R.string.move_swap), Modifier.size(18.dp), tint = ur.accent)
                    }
                }
                MoveEnd(stringResource(R.string.move_to_label), to, ::name, ::available, currency) { picking = "to" }
            }
            FormError(error)
            if (!keypad) PrimaryButton(if (from == Unassigned) stringResource(R.string.assign_action) else stringResource(R.string.move_action), move@{
                if (saving) return@move
                runCatching {
                    requireCurrentBudget(openedBudget, vm)
                    require(from.isNotBlank() && to.isNotBlank()) { Words[R.string.move_choose_both] }
                    require(from != to) { Words[R.string.move_choose_different] }
                    val amount = pad.cents ?: error(Words[R.string.transaction_finish_sum])
                    require(amount > 0) { Words[R.string.move_amount_required] }
                    val said = Words[R.string.move_toast, money(amount, currency), name(from), name(to)]
                    // The first month's "The plan bent": an overspent category covered (from Unassigned too, whichever
                    // sheet it was opened from), or money moved between two categories. Not in practice.
                    val covers = to != Unassigned && available(to) < 0
                    val bent = (covers || from != Unassigned && to != Unassigned) && !isPracticeBudget(openedBudget)
                    saving = true
                    error = null
                    // Said, and closed, once it's moved: refused (more than the source has, a stale sheet), it stays open with why.
                    vm.awaitChange({ saved -> vm.runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "moveMoney").put("month", month).put("from", from).put("to", to).put("amount", amount)), onSuccess = saved) },
                        failed = { saving = false; error = it }, shown = shown) {
                        toast(said, true)
                        if (bent) prefs.journey(GuideMemory.budgetKey(vm.state.value.budgetIdentity)).tick("moved")
                        close()
                    }
                }.onFailure { error = it.message }
            }, Modifier.fillMaxWidth(), enabled = !saving, icon = Icons.Outlined.SwapHoriz)
        }
        if (keypad) AmountKeypad(pad, { keypad = false })
    }
    picking?.let { end ->
        // Unassigned is offered at one end only: from Unassigned, the money goes to a category. A card's
        // payment category is one too, as the engine moves money to and from it (workflows.rs) and its own
        // sheet already offers Move money (H-12).
        CategoryPickerSheet(budget, summary, month, if (end == "from") from else to, if (end == "from") stringResource(R.string.move_from_title) else stringResource(R.string.move_to_title),
            includeUnassigned = (if (end == "from") to else from) != Unassigned, includePayment = true, onPick = { if (end == "from") from = it else to = it; picking = null }) { picking = null }
    }
}

@Composable
private fun MoveEnd(label: String, id: String, name: (String) -> String, available: (String) -> Long, currency: String, pick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(onClickLabel = stringResource(R.string.choose_field, label), onClick = pick).heightIn(min = 64.dp).padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(label, style = MaterialTheme.typography.bodySmall, color = ur.muted)
            Text(if (id.isBlank()) stringResource(R.string.category_choose_a) else name(id), style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.SemiBold,
                color = if (id.isBlank()) ur.accent else ur.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (id.isNotBlank()) {
            val amount = available(id)
            AvailablePill(amount, currency, if (amount < 0) "negative" else if (amount > 0) "positive" else "zero")
        }
        Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.padding(start = 6.dp), tint = ur.muted)
    }
}

/** One entry of the category picker, prepared once per budget so typing a search does no JSON work. */
@Immutable
private data class PickerEntry(val id: String, val name: String, val group: String, val available: Long?, val status: String, val search: String)

/** A group of the picker with its entries. [hidden] is the hidden categories' heading at the end, whatever a group of the budget's is named. */
@Immutable
private data class PickerGroup(val name: String, val hidden: Boolean, val entries: List<PickerEntry>)

/**
 * Choosing a category: search, then the groups with each category's available pill, as YNAB's
 * picker shows them. Unassigned and Uncategorized come first when offered. Hidden categories are
 * listed last, as the desktop's picker keeps them.
 */
@Composable
internal fun CategoryPickerSheet(budget: JSONObject, summary: JSONObject?, month: String, selected: String, title: String,
                                 includeUnassigned: Boolean = false, includeUncategorized: Boolean = false, includePayment: Boolean = true,
                                 /** Hidden categories, last in the list; a review's purchase can't take one. */ includeHidden: Boolean = true,
                                 top: (@Composable () -> Unit)? = null, onPick: (String) -> Unit,
                                 /** A spending line's subcategories, offered under each category (SubcategoryViews.kt). */
                                 children: ChildOffer? = null, onDismiss: () -> Unit) {
    if (children != null) return CategoryAndChildrenSheet(budget, summary, month, selected, title, includeUnassigned, includeUncategorized, includePayment, top, onPick, children, onDismiss, includeHidden)
    val currency = budget.text("currency")
    var search by remember { mutableStateOf("") }
    val entries by produceState(emptyList<PickerGroup>(), budget, summary, month, includePayment, includeHidden) {
        value = withContext(Dispatchers.Default) {
            val totals = summary?.rows("categories")?.associateBy { it.text("id") }.orEmpty()
            orderedGroups(budget) { (includePayment || it.text("paymentAccountId").isBlank()) && (includeHidden || !it.optBoolean("hidden")) }.map { group ->
                PickerGroup(group.name, group.hidden, group.categories.map { c ->
                    val id = c.text("id")
                    PickerEntry(id, c.text("name"), group.name, totals[id]?.optLong("available"), CategoryStatuses.of(totals[id]).status, "${c.text("name")} ${group.name}".lowercase())
                })
            }
        }
    }
    val shown = remember(entries, search) {
        val q = search.trim().lowercase()
        if (q.isEmpty()) entries else entries.map { group -> group.copy(entries = group.entries.filter { q in it.search }) }.filter { it.entries.isNotEmpty() }
    }
    UrSheet(onDismiss) {
        SheetHeader(title, onDismiss, null, null)
        SearchField(search, { search = it }, stringResource(R.string.category_search), Modifier.padding(horizontal = Gutter))
        LazyColumn(Modifier.fillMaxWidth().height(screenHeight() * .66f).testTag("category-picker"), contentPadding = PaddingValues(top = 8.dp, bottom = 24.dp)) {
            if (top != null && search.isBlank()) item(key = "top") { top() }
            if (includeUnassigned && search.isBlank()) item(key = "unassigned") {
                PickerRow(stringResource(R.string.category_unassigned), stringResource(R.string.unassigned_available_to_assign), summary?.optLong("readyToAssign"), currency, selected == Unassigned) { onPick(Unassigned) }
            }
            if (includeUncategorized && search.isBlank()) item(key = "uncategorized") { PickerRow(stringResource(R.string.category_uncategorized), null, null, currency, selected == "") { onPick("") } }
            shown.forEach { group ->
                // The hidden categories' heading has a key no group's name gives.
                item(key = if (group.hidden) "hidden" else "g:${group.name}", contentType = "group") {
                    Text((if (group.hidden) groupTitle(HiddenGroup) else group.name).uppercase(), Modifier.fillMaxWidth().background(ur.surface2).padding(horizontal = 20.dp, vertical = 8.dp),
                        style = MaterialTheme.typography.labelSmall, color = ur.muted, letterSpacing = headerTracking)
                }
                items(group.entries, key = { "c:${it.id}" }, contentType = { "category" }) { entry ->
                    PickerRow(entry.name, null, entry.available, currency, selected == entry.id, status = entry.status) { onPick(entry.id) }
                }
            }
            if (shown.isEmpty() && search.isNotBlank()) item(key = "none") { Text(stringResource(R.string.category_search_none, search), Modifier.padding(24.dp), color = ur.muted) }
        }
    }
}

@Composable
internal fun PickerRow(name: String, detail: String?, available: Long?, currency: String, chosen: Boolean, status: String? = null, pick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(onClick = pick).heightIn(min = 54.dp).padding(horizontal = 20.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(Money.own(name), style = MaterialTheme.typography.bodyLarge, fontWeight = if (chosen) FontWeight.Bold else FontWeight.Medium, color = ur.text)
            detail?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = ur.muted) }
        }
        if (chosen) Icon(Icons.Outlined.Check, null, Modifier.padding(end = 8.dp), tint = ur.accent)
        if (available != null) AvailablePill(available, currency, status ?: if (available < 0) "negative" else if (available > 0) "positive" else "zero")
    }
}

/** Quick assign's options, grouped as the desktop groups them; the words are string resources. */
internal data class QuickMode(val id: String, val label: Int, val group: Int, val hint: Int)
internal val quickAssignModes = listOf(
    QuickMode("underfunded", R.string.quick_underfunded, R.string.quick_group_fund, R.string.quick_underfunded_hint),
    QuickMode("assignedLastMonth", R.string.quick_assigned_last_month, R.string.quick_group_repeat, R.string.quick_assigned_last_month_hint),
    QuickMode("spentLastMonth", R.string.quick_spent_last_month, R.string.quick_group_repeat, R.string.quick_spent_last_month_hint),
    QuickMode("averageAssigned", R.string.quick_average_assigned, R.string.quick_group_repeat, R.string.quick_average_assigned_hint),
    QuickMode("averageSpent", R.string.quick_average_spent, R.string.quick_group_repeat, R.string.quick_average_spent_hint),
    QuickMode("reduceOverfunding", R.string.quick_reduce_overfunding, R.string.quick_group_clean, R.string.quick_reduce_overfunding_hint),
    QuickMode("resetAvailable", R.string.quick_reset_available, R.string.quick_group_clean, R.string.quick_reset_available_hint),
    QuickMode("resetAssigned", R.string.quick_reset_assigned, R.string.quick_group_clean, R.string.quick_reset_assigned_hint),
)
private val resets = setOf("resetAvailable", "resetAssigned")

/** The engine request for a Quick assign option over the given (default: every visible) categories. */
internal fun quickAssignParams(budget: JSONObject, month: String, mode: String, categories: List<String>? = null, limit: Boolean = true): JSONObject {
    // The day too: a preview kept past midnight is refused at apply, since a loan minimum can fall due overnight (funding.rs).
    val today = java.time.LocalDate.now().toString()
    val reference = today.take(7)
    val ids = categories ?: budget.rows("categories").filterNot { it.optBoolean("hidden") }.map { it.text("id") }
    return JSONObject().put("action", JSONObject().put("type", "autoAssign").put("month", month).put("mode", mode).put("categories", JSONArray(ids))
        .put("limitToAvailable", limit).put("expectedAsOfMonth", reference).put("expectedAsOfDate", today)).put("asOfMonth", reference)
}

/** What an option does, in words, for this month (desktop QuickAssign.tsx explain): this month's name, then last month's. */
private fun explain(mode: String, month: String): String {
    val now = runCatching { YearMonth.parse(month).format(Money.pattern("MMMM")) }.getOrDefault(month)
    val last = runCatching { YearMonth.parse(month).minusMonths(1).format(Money.pattern("MMMM")) }.getOrDefault(Words[R.string.last_month_lower])
    val words = when (mode) {
        "underfunded" -> R.string.quick_explain_underfunded
        "assignedLastMonth" -> R.string.quick_explain_assigned_last_month
        "spentLastMonth" -> R.string.quick_explain_spent_last_month
        "averageAssigned" -> R.string.quick_explain_average_assigned
        "averageSpent" -> R.string.quick_explain_average_spent
        "reduceOverfunding" -> R.string.quick_explain_reduce_overfunding
        "resetAvailable" -> R.string.quick_explain_reset_available
        "resetAssigned" -> R.string.quick_explain_reset_assigned
        else -> return ""
    }
    return Words[words, now, last]
}

/**
 * The engine's read of [params]' option in figures (quick_assign.rs `autoAssignPreview`; without a
 * mode, `autoAssignOptions` of every option), as of the same day the action confirms.
 */
internal fun quickAssignRead(params: JSONObject): JSONObject {
    val action = params.getJSONObject("action")
    return JSONObject().put("month", action.getString("month")).put("mode", action.optString("mode").ifEmpty { null })
        .put("categories", action.getJSONArray("categories")).put("limitToAvailable", action.getBoolean("limitToAvailable"))
        .put("asOfMonth", params.getString("asOfMonth")).put("asOfDate", action.getString("expectedAsOfDate"))
}

/**
 * Unassigned's sheet (Request 68, as desktop's This month): Unassigned and the way to assign it, then
 * what most people come for, how much of the month's targets is funded, what's still needed with one
 * button to fund it, and what's held beyond the targets, beside the month's targets and expected
 * income. The other Quick assign options and how Available adds up fold away, remembered open on this
 * device for those who use them; then the month's recent changes.
 */
@Composable
internal fun UnassignedSheet(budget: JSONObject, summary: JSONObject, month: String, vm: BudgetViewModel, close: () -> Unit, assignTo: () -> Unit, editIncome: () -> Unit,
                             showView: (String) -> Unit) {
    androidx.compose.runtime.LaunchedEffect(Unit) { app.urbudget.nativeapp.NativeServices.reportingSignal("assign") }
    val currency = budget.text("currency")
    val prefs = LocalPreferences.current
    var strategy by remember { mutableStateOf<String?>(null) }
    // The Targets card's buttons open their option's preview under the button's own name.
    var strategyTitle by remember { mutableStateOf<Int?>(null) }
    var allChanges by remember { mutableStateOf(false) }
    val rta = summary.optLong("readyToAssign")
    // What each option would change in total, worked out while the sheet is open; one that couldn't be
    // is marked, and its preview says why when it's opened.
    // Every option's effect (quick_assign.rs `autoAssignOptions`), kept, so opening the sheet again shows them at once.
    val options = rememberPage(vm, "quickAssign:options", month, budget, summary) {
        vm.await("autoAssignOptions", quickAssignRead(quickAssignParams(budget, month, ""))).getOrThrow()
    }
    fun effect(mode: String) = quickEffect(options.value, mode, options.error != null)
    val funding = remember(summary) { monthFunding(summary) }
    val changes = remember(budget, month) { budget.rows("moneyMoves").filter { it.text("month") == month }.reversed() }
    // How Unassigned adds up (guide/explain.rs), with the budget's own figures.
    val explanation = rememberExplanation(vm, budget, summary, month, JSONObject().put("kind", "unassigned"))
    val guide = LocalGuide.current
    strategy?.let { mode -> QuickAssignDialog(budget, summary, month, vm, mode, strategyTitle) { strategy = null; close() }; return }
    UrSheet(close) {
        SheetHeader(stringResource(R.string.category_unassigned), close, null, null)
        Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(horizontal = Gutter).padding(bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            UnassignedHeader(rta, funding, effect("underfunded"), currency, fundTargets = { title -> strategyTitle = title; strategy = "underfunded" }, assignTo = assignTo)
            SectionTitle(stringResource(R.string.unassigned_month_targets, shortMonthLabel(month)), action = if (funding.targets > 0) ({
                Text(stringResource(R.string.funding_met, Money.count(funding.met.toLong()), Money.count(funding.targets.toLong())), style = MaterialTheme.typography.bodyMedium.merge(Tabular), color = ur.text2)
            }) else null)
            MonthTargetsCard(funding, currency, effect("underfunded"), effect("reduceOverfunding"),
                returnExtra = { strategyTitle = R.string.funding_return; strategy = "reduceOverfunding" }, showView = { view -> close(); showView(view) })
            SectionTitle(Money.monthName(YearMonth.parse(month)))
            MonthIncomeCard(funding, budget.rows("ynabMonths").firstOrNull { it.text("month").startsWith(month) }?.text("note").orEmpty(), currency, editIncome)
            // Underfunded and Reduce overfunding are buttons above (Fund targets, Return to Unassigned);
            // the other options are here for those who want them.
            SheetFold(stringResource(R.string.more_ways_to_assign), prefs.monthMoreWays, { prefs.setMonthMoreWays(!prefs.monthMoreWays) }) {
                Text(stringResource(R.string.quick_changes_first), Modifier.padding(horizontal = 4.dp), style = MaterialTheme.typography.bodySmall, color = ur.muted)
                quickAssignModes.filter { it.id != "underfunded" && it.id != "reduceOverfunding" }.groupBy { it.group }.forEach { (group, modes) ->
                    Text(stringResource(group).uppercase(), Modifier.padding(start = 4.dp, top = 4.dp), style = MaterialTheme.typography.labelSmall, color = ur.muted, letterSpacing = headerTracking)
                    ListCard {
                        modes.forEachIndexed { index, mode -> QuickOptionRow(mode, effect(mode.id), currency, divider = index < modes.lastIndex) { strategyTitle = null; strategy = mode.id } }
                    }
                }
            }
            // The month's activity and available include spending that still needs a category.
            val available = summary.optLong("availableWithUncategorized")
            SheetFold(stringResource(R.string.how_available_adds_up), prefs.monthSums, { prefs.setMonthSums(!prefs.monthSums) },
                aside = money(available, currency), asideColor = if (available < 0) ur.negative else ur.text) {
                ListCard {
                    Column(Modifier.padding(horizontal = 16.dp, vertical = 10.dp)) {
                        AddsUpLine(stringResource(R.string.unassigned_carried), summary.optLong("carried"), currency, total = false)
                        AddsUpLine(stringResource(R.string.budget_assigned), summary.optLong("assigned"), currency, total = false)
                        AddsUpLine(stringResource(R.string.budget_activity), summary.optLong("activityWithUncategorized"), currency, total = false)
                        Hairline(Modifier.padding(vertical = 6.dp))
                        AddsUpLine(stringResource(R.string.budget_available), available, currency, total = true)
                    }
                    // The month's income isn't in that sum, so it's under it.
                    val transfers = summary.optLong("depositTransfers")
                    Hairline(start = 16.dp)
                    ListRow(stringResource(R.string.unassigned_income), value = money(summary.optLong("income"), currency), divider = transfers != 0L)
                    if (transfers != 0L) ListRow(stringResource(R.string.account_type_term_deposit), value = money(transfers, currency))
                }
                // Its action is the Assign button at the top, so the sum doesn't offer it twice.
                AddsUpCard(explanation?.copy(action = null), currency, month, act = {}, learnMore = { guide?.openLearn(it) })
            }
            if (changes.isNotEmpty()) {
                SectionTitle(stringResource(R.string.unassigned_recent_changes))
                ListCard {
                    val shownChanges = if (allChanges) changes else changes.take(4)
                    shownChanges.forEachIndexed { index, m ->
                        // The description has the change's figures in its words: while amounts are hidden, it's named alone.
                        ListRow(m.text("description").ifBlank { stringResource(R.string.unassigned_change) }
                            .let { if (AmountPrivacy.hidden && m.text("description").isNotBlank()) stringResource(R.string.privacy_change_hidden) else it }, subtitle = shortDay(m.text("at")), divider = index < shownChanges.lastIndex || changes.size > 4 && !allChanges)
                    }
                    if (changes.size > 4 && !allChanges) ListRow(stringResource(R.string.show_all_count, "${changes.size}"), titleColor = ur.accent, onClick = { allChanges = true })
                }
            }
        }
    }
}

/** One category's change in a Quick assign preview. */
private data class QuickRow(val id: String, val name: String, val before: Long, val after: Long, val availableAfter: Long)

/**
 * A Quick assign option explained with the budget's own numbers before applying it: what it assigns
 * and returns, Unassigned before and after, each category's change, and warnings when it would
 * over-assign or leave categories overspent.
 */
@Composable
internal fun QuickAssignDialog(budget: JSONObject, summary: JSONObject, month: String, vm: BudgetViewModel, mode: String, title: Int? = null, close: () -> Unit) {
    val currency = budget.text("currency")
    val toast = LocalToast.current
    val option = quickAssignModes.first { it.id == mode }
    val params = remember(budget, month, mode) { quickAssignParams(budget, month, mode) }
    // The preview (quick_assign.rs `autoAssignPreview`), and the rows it changes in the budget's
    // order, for this month and option: kept, so opening it again shows it at once; after an edit the
    // last one stands in (and can't be applied) until it's worked out again.
    val quick = rememberPage(vm, "quickAssign", month to mode, budget, summary) {
        val preview = vm.await("autoAssignPreview", quickAssignRead(params)).getOrThrow()
        val names = budget.rows("categories").associate { it.text("id") to it.text("name") }
        val ranks = orderedGroups(budget).flatMap { it.categories }.mapIndexed { i, c -> c.text("id") to i }.toMap()
        preview to preview.rows("changes").map { c ->
            QuickRow(c.text("id"), names[c.text("id")].orEmpty(), c.optLong("before"), c.optLong("after"), c.optLong("availableAfter"))
        }.sortedBy { ranks[it.id] ?: Int.MAX_VALUE }
    }
    val failed = quick.error
    val after = quick.value?.first
    val visible = remember(budget) { budget.rows("categories").count { !it.optBoolean("hidden") } }
    val list = quick.value?.second
    val assigns = after?.optLong("assigns") ?: 0
    val returns = after?.optLong("returns") ?: 0
    // Hidden amounts: the preview is a review of money, so it has its own eye, as the reconciled
    // review does; its figures show, exactly, until the sheet closes (A6-F76).
    val reveal = rememberAmountReveal()
    val amount: (Long) -> String = if (reveal.revealed) { cents -> Money.exact(cents, currency) } else { cents -> money(cents, currency) }
    val signed: (Long) -> String = if (reveal.revealed) { cents -> Money.exactSigned(cents, currency) } else { cents -> Money.signed(cents, currency) }
    // Applying waits for the engine, which can refuse it (a preview kept past midnight, a budget changed meanwhile):
    // said and closed once it's applied, or the dialog stays with why (C-14).
    var saving by remember { mutableStateOf(false) }
    var applyError by remember { mutableStateOf<String?>(null) }
    val shown = rememberShown()
    val apply = {
        if (!saving) withCurrentBudget(budget, vm) {
            val change = after?.optLong("net") ?: 0
            val said = Words[if (change >= 0) R.string.quick_toast_assigned else R.string.quick_toast_removed, Words[title ?: option.label], money(kotlin.math.abs(change), currency)]
            saving = true
            applyError = null
            val confirmed = params.copyJson()
            if (mode == "underfunded" && after != null) confirmed.getJSONObject("action").put("expectedUnassignedAfter", after.getLong("unassignedAfter"))
                .put("expectedFunding", fundingConfirmation(after))
                .put("expectedChanges", JSONArray(after.rows("changes").map { c -> JSONObject().put("id", c.text("id")).put("before", c.getLong("before")).put("after", c.getLong("after")) }))
            vm.awaitChange({ saved -> vm.runCommand("workflow", confirmed, onSuccess = saved) }, failed = { saving = false; applyError = it }, shown = shown) {
                toast(said, true)
                close()
            }
        }
    }
    UrSheet(close) {
        SheetHeader(stringResource(title ?: option.label), close, null, null, cancelFirst = true)
        // The rows take what's left once the header and the Apply button have their room, so a long
        // preview scrolls rather than squeezing the button.
        LazyColumn(Modifier.fillMaxWidth().weight(1f, fill = false).heightIn(max = screenHeight() * .78f), contentPadding = PaddingValues(start = 18.dp, end = 18.dp, bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            // A slow preview says so in a line that's always there; a first one has its rows' room meanwhile.
            item(key = "progress") { PageProgress(quick) }
            failed?.let { item(key = "error") { PageError(it, quick.retry) } }
            applyError?.let { item(key = "applyError") { FormError(it) } }
            if (list == null && failed == null) item(key = "loading") { DelayedSpinner(Modifier.fillMaxWidth().height(160.dp)) }
            if (list != null && after != null) {
                item(key = "figures") {
                    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(ur.surface2).padding(14.dp), verticalAlignment = Alignment.CenterVertically) {
                        Figure(if (returns > assigns) stringResource(R.string.quick_returns) else stringResource(R.string.quick_assigns), amount(if (returns > assigns) returns - assigns else assigns - returns), Modifier.weight(1f),
                            color = if (returns > assigns) ur.negative else ur.positive)
                        Figure(stringResource(R.string.category_unassigned), stringResource(R.string.change_from_to, amount(after.optLong("unassignedBefore")), amount(after.optLong("unassignedAfter"))), Modifier.weight(1.6f),
                            color = if (after.optLong("unassignedAfter") < 0) ur.negative else ur.text)
                        AmountRevealButton(reveal)
                    }
                }
            }
            // What it comes to leads, with what it does under it.
            item(key = "explain") {
                Text(remember(mode, month, languageKey()) { explain(mode, month) }, Modifier.padding(horizontal = 4.dp), color = ur.text2, style = MaterialTheme.typography.bodySmall)
            }
            if (list != null && after != null) {
                if (after.optLong("unassignedAfter") < 0) item(key = "over") {
                    Notice(stringResource(R.string.quick_over_assigns, amount(after.optLong("unassignedAfter"))), tone = "negative", icon = Icons.Outlined.WarningAmber)
                }
                val overspentAfter = after.optInt("overspentAfter")
                if (overspentAfter > 0) item(key = "overspent") {
                    Notice(countText(R.plurals.quick_categories_stay_overspent, overspentAfter), tone = "attention", icon = Icons.Outlined.Info)
                }
                if (list.isEmpty()) item(key = "nothing") { Notice(stringResource(R.string.quick_nothing_to_change, monthLabel(month)), tone = "info") }
                else item(key = "rows") {
                    Text(countText(R.plurals.quick_categories_change_count, visible, Money.count(list.size.toLong())), Modifier.padding(start = 4.dp, bottom = 8.dp), color = ur.text2, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold)
                    ListCard {
                        list.forEachIndexed { index, row ->
                            val change = row.after - row.before
                            ListRow(row.name, subtitle = stringResource(R.string.quick_row_detail, amount(row.before), amount(row.after), amount(row.availableAfter)),
                                value = signed(change), valueColor = if (change > 0) ur.positive else ur.negative,
                                divider = index < list.lastIndex)
                        }
                    }
                    Text(countText(R.plurals.quick_visible_categories, visible, monthLabel(month)), Modifier.padding(start = 4.dp, top = 8.dp), color = ur.muted, style = MaterialTheme.typography.bodySmall)
                }
            }
        }
        val count = list?.size ?: 0
        PrimaryButton(if (count == 0) stringResource(R.string.quick_nothing_to_apply) else countText(R.plurals.quick_apply_to, count), apply,
            Modifier.fillMaxWidth().padding(horizontal = Gutter).padding(bottom = 16.dp), enabled = count > 0 && quick.current && !saving, color = if (mode in resets) ur.negative else ur.accent)
    }
}

@Composable
internal fun NewCategoryDialog(budget: JSONObject, vm: BudgetViewModel, presetGroup: String? = null, close: () -> Unit) {
    val existing = remember(budget, presetGroup) { spendingGroupNames(budget, keeping = presetGroup) }
    var name by remember { mutableStateOf("") }
    // A budget's first group is named in the language in use; after that it's the person's own name.
    val starterGroup = stringResource(R.string.starter_group_everyday)
    var group by remember { mutableStateOf(presetGroup ?: existing.firstOrNull() ?: starterGroup) }
    var newGroup by remember { mutableStateOf(existing.isEmpty()) }
    // A group named here is a new one, which can't take the hidden categories' heading for its name.
    val reserved = newGroup && reservedGroupName(group)
    retainEditorDraft(vm, "newCategory", budget, JSONObject().put("name", name).put("group", group))
    FormDialog(stringResource(R.string.category_new), rememberLeave(changed(name, group), close), confirm = stringResource(R.string.common_add), onConfirm = { vm.saveCategory(name = name, group = group); close() }, enabled = name.isNotBlank() && group.isNotBlank() && !reserved) {
        Field(name, { name = it }, stringResource(R.string.category_name))
        if (!newGroup) Choice(stringResource(R.string.group_label), group, existing.map { it to it } + ("__new" to stringResource(R.string.group_new_ellipsis)), { if (it == "__new") { newGroup = true; group = "" } else group = it })
        else Field(group, { group = it }, stringResource(R.string.group_new_name))
        if (reserved) FormError(stringResource(R.string.group_name_reserved, group.trim()))
    }
}

/**
 * A new, empty group: it waits in the group order with an "Add a category" row. The engine's `addGroup`
 * refuses a blank name, one another group has and the hidden categories' heading, in its own words,
 * said under the name while the dialog stays open.
 */
@Composable
internal fun NewGroupDialog(budget: JSONObject, vm: BudgetViewModel, close: () -> Unit) {
    var name by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var saving by remember { mutableStateOf(false) }
    val shown = rememberShown()
    retainEditorDraft(vm, "newGroup", budget, JSONObject().put("name", name))
    FormDialog(stringResource(R.string.group_new), rememberLeave(changed(name), close), confirm = stringResource(R.string.common_add), onConfirm = {
        withCurrentBudget(budget, vm) {
            saving = true
            error = null
            vm.awaitChange({ saved -> vm.runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "addGroup").put("name", name)), onSuccess = saved) },
                failed = { saving = false; error = it }, shown = shown) { saving = false; close() }
        }
    }, enabled = name.isNotBlank() && !saving) {
        Field(name, { name = it; error = null }, stringResource(R.string.group_name))
        FormError(error)
    }
}

@Composable
internal fun RenameGroupDialog(group: String, budget: JSONObject, vm: BudgetViewModel, close: () -> Unit) {
    val toast = LocalToast.current
    val existing = remember(budget) { groupNames(budget) }
    var name by remember { mutableStateOf(group) }
    var error by remember { mutableStateOf<String?>(null) }
    var saving by remember { mutableStateOf(false) }
    val shown = rememberShown()
    retainEditorDraft(vm, "renameGroup", budget, JSONObject().put("group", group).put("name", name))
    // The engine's `renameGroup` refuses the hidden categories' heading (one that has it already can keep it): said under the name.
    FormDialog(stringResource(R.string.group_rename), rememberLeave(changed(name), close), onConfirm = {
        withCurrentBudget(budget, vm) {
            val to = name.trim()
            saving = true
            error = null
            vm.awaitChange({ saved -> vm.runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "renameGroup").put("from", group).put("to", to)), onSuccess = saved) },
                failed = { saving = false; error = it }, shown = shown) {
                saving = false
                if (to in existing) toast(Words[R.string.group_merged, group, to], true)
                close()
            }
        }
    }, enabled = name.isNotBlank() && name != group && !saving) {
        Field(name, { name = it; error = null }, stringResource(R.string.group_name))
        Text(stringResource(R.string.group_rename_merges), color = ur.muted, style = MaterialTheme.typography.bodySmall)
        FormError(error)
    }
}

/** Deleting a group moves its categories to another group (a merge), or drops an empty group from the order. */
@Composable
internal fun DeleteGroupDialog(group: String, budget: JSONObject, vm: BudgetViewModel, close: () -> Unit) {
    val toast = LocalToast.current
    val others = remember(budget) { groupNames(budget).filter { it != group } }
    // Hidden categories count too: they'd be left in a group that no longer shows.
    val members = remember(budget) { budget.rows("categories").filter { it.text("group") == group } }
    val count = members.size
    val hidden = members.count { it.optBoolean("hidden") }
    var target by remember { mutableStateOf(others.firstOrNull().orEmpty()) }
    retainEditorDraft(vm, "deleteGroup", budget, JSONObject().put("group", group).put("target", target))
    FormDialog(stringResource(R.string.delete_named, group), close, confirm = stringResource(R.string.common_delete), onConfirm = {
        withCurrentBudget(budget, vm) {
            // The engine's `deleteGroup` moves its categories, hidden ones too, to the group chosen, then drops it from the order.
            vm.runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "deleteGroup").put("name", group).put("moveTo", target.takeIf { count > 0 })))
            toast(if (count == 0) Words[R.string.deleted_named, group] else Words[R.string.group_deleted_moved, group, target], true)
        }
        close()
    }, enabled = count == 0 || target.isNotBlank()) {
        if (count == 0) Text(stringResource(R.string.group_empty), color = ur.text2)
        else {
            Text(countText(R.plurals.group_move_categories_to, count), color = ur.text2)
            Choice(stringResource(R.string.group_label), target, others.map { it to it }, { target = it })
            if (hidden > 0) Text(countText(R.plurals.group_delete_hidden, hidden), color = ur.muted, style = MaterialTheme.typography.bodySmall)
        }
    }
}

@Composable
internal fun BudgetPlanningDialog(budget: JSONObject, month: String, vm: BudgetViewModel, close: () -> Unit) {
    val openedBudget = remember { budget }
    var note by remember { mutableStateOf(budget.rows("ynabMonths").firstOrNull { it.text("month").startsWith(month) }?.text("note").orEmpty()) }
    var income by remember { mutableStateOf(if (budget.isNull("expectedIncome") || !budget.has("expectedIncome")) "" else amountText(budget.optLong("expectedIncome"))) }
    var error by remember { mutableStateOf<String?>(null) }
    retainEditorDraft(vm, "budgetPlanning", openedBudget, JSONObject().put("month", month).put("note", note).put("income", income))
    FormDialog(monthLabel(month), rememberLeave(changed(note, income), close), onConfirm = {
        runCatching { requireCurrentBudget(openedBudget, vm); val expected = if (income.isBlank()) null else amountValue(income).also { require(it >= 0) { Words[R.string.expected_income_not_negative] } }; vm.runCommand("workflow", JSONObject().put("action", JSONObject().put("type", "setBudgetPlanning").put("month", month).put("note", note).put("expectedIncome", expected ?: JSONObject.NULL))); close() }.onFailure { error = it.message }
    }) {
        Field(note, { note = it }, stringResource(R.string.month_note), lines = 5)
        // A saved expected income is the budget's figure: masked until it's shown, while amounts are hidden.
        PrivateAmountField(income, { income = it }, stringResource(R.string.expected_income_field, budget.text("currency")), ltr = false)
        Text(stringResource(R.string.expected_income_help), style = MaterialTheme.typography.bodySmall, color = ur.muted)
        FormError(error)
    }
}

/**
 * A linked loan goal's target in the category sheet (funding.rs EffectiveTarget): the plan's
 * amount and, under it, its parts (paid, minimum, extras), which add up to it; then earlier
 * months' unpaid installments, asked for on top (A6-F74); and what a later month's money holds
 * for an earlier due date. CategoryRow.tsx / BudgetInspector.tsx on desktop.
 */
@Composable
private fun LinkedTargetRows(e: JSONObject, currency: String, open: () -> Unit) {
    fun long(key: String) = if (e.isNull(key)) 0L else e.optLong(key)
    when (e.optString("review")) {
        "membership" -> { ListRow(stringResource(R.string.target_loan_plan), subtitle = stringResource(R.string.target_loan_membership), onClick = open); return }
        // No member's plan can be read or laid out (funding.rs Review::Unavailable): the engine asks for nothing,
        // which isn't a plan of nothing. Said, with the planner a tap away, rather than a plan of 0 (H-11).
        "unavailable" -> { ListRow(stringResource(R.string.target_loan_plan), subtitle = stringResource(R.string.payoff_unavailable_needs_repair), onClick = open); return }
    }
    val parts = EffectiveTargets.planParts(e).map { (key, amount) ->
        amount to when (key) {
            "paid" -> R.string.target_loan_paid
            "required" -> R.string.target_loan_minimum
            "scheduledExtra" -> R.string.target_loan_scheduled_extra
            else -> if (e.optBoolean("snoozed")) R.string.target_loan_extra_snoozed else R.string.target_loan_extra
        }
    }
    val earlier = EffectiveTargets.earlier(e)
    val held = long("heldForEarlier").takeIf { it > 0 && e.optString("heldUntil").isNotEmpty() }
    ListRow(stringResource(R.string.target_loan_plan), subtitle = held?.let {
        stringResource(R.string.target_loan_held, money(it, currency), Money.date(e.optString("heldUntil")), money(maxOf(0L, long("free")), currency))
    }, value = money(long("amount"), currency), onClick = open, divider = parts.isNotEmpty() || earlier > 0)
    parts.forEachIndexed { i, (amount, label) ->
        ListRow(stringResource(label), value = money(amount, currency), divider = i < parts.lastIndex || earlier > 0)
    }
    if (earlier > 0) ListRow(stringResource(R.string.target_loan_unpaid_earlier), subtitle = stringResource(R.string.target_loan_unpaid_earlier_detail),
        value = money(earlier, currency), titleColor = ur.warning)
    if (e.optBoolean("overdue") && long("unmetRequired") > 0)
        Text(stringResource(R.string.target_loan_past_due), Modifier.padding(horizontal = 16.dp, vertical = 10.dp), color = ur.warning, style = MaterialTheme.typography.bodySmall)
    // A loan of several whose plan couldn't be read or laid out is left out of these figures (`incomplete`): said (H-11).
    if (e.optBoolean("incomplete"))
        Text(stringResource(R.string.payoff_unavailable_incomplete), Modifier.padding(horizontal = 16.dp, vertical = 10.dp), color = ur.warning, style = MaterialTheme.typography.bodySmall)
}

/** A linked loan goal's "target" page: its target is the plan, edited in the payoff planner. */
@Composable
private fun LinkedTargetPage(category: JSONObject, budget: JSONObject, back: () -> Unit, close: () -> Unit) {
    val actions = LocalLoanActions.current
    val loans = remember(budget, category) { EffectiveTargets.loanIds(category).mapNotNull { budget.row("accounts", it) } }
    UrSheet(close) {
        SheetHeader(stringResource(R.string.target_edit_plan), close, null, null, onBack = back)
        Column(Modifier.fillMaxWidth().padding(start = 18.dp, end = 18.dp, bottom = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(stringResource(R.string.target_loan_plan_detail), color = ur.muted, style = MaterialTheme.typography.bodyMedium)
            // Each loan's plan, as its Edit plan row opens it.
            val edit = actions?.let { it.setup ?: it.plan }
            if (edit != null && loans.isNotEmpty()) ListCard {
                loans.forEachIndexed { i, account ->
                    ListRow(account.text("name"), icon = Icons.Outlined.EventRepeat, onClick = { close(); edit(account) }, divider = i < loans.lastIndex)
                }
            }
        }
    }
}

/**
 * This month's Spending by subcategory in a category's sheet (Request 35, plan section 4.2), from the
 * engine's rows for the budget month across every account, with no report's exclusions. Activity
 * above stays as the budget counts it; Spending is narrower, and what it leaves out is said. A row
 * opens the register on that child's lines (the category's own for No subcategory) for the month, the
 * total on all of them: the register keeps the choice. Nothing per child but its spending.
 */
@Composable
private fun ActivityByChild(vm: BudgetViewModel, budget: JSONObject, total: JSONObject?, id: String, month: String, currency: String,
                            open: (String) -> Unit) {
    if (!SubcategoryChoice.has(budget, id)) return
    val page = rememberPage(vm, "category:spending", listOf(id, month, languageKey()), budget, total) {
        activitySpending(vm.await("subcategoryActivity", JSONObject().put("month", month)).getOrThrow())[id] ?: error(Words[R.string.reports_subcategories_failed])
    }
    val spending = page.value
    Column(Modifier.padding(horizontal = Gutter).padding(top = 12.dp)) {
        Text(stringResource(R.string.activity_spending_by_subcategory), Modifier.padding(start = 4.dp, bottom = 6.dp), style = MaterialTheme.typography.titleSmall, color = ur.text)
        when {
            spending == null -> page.error?.let { PageError(it, page.retry) } ?: DelayedSpinner(Modifier.fillMaxWidth().height(48.dp))
            else -> ListCard(Modifier.heldBack(page)) {
                ListRow(stringResource(R.string.report_spending), value = money(spending.total, currency), onClick = { open(SubcategoryChoice.ALL) }, divider = spending.rows.isNotEmpty(), total = true)
                spending.rows.forEachIndexed { i, row ->
                    ListRow(row.name, subtitle = if (row.archived) stringResource(R.string.subcategory_archived) else null, value = money(row.amount, currency),
                        onClick = { open(row.choice) }, divider = i < spending.rows.lastIndex)
                }
            }
        }
        if (spending != null && page.current && spending.excluded != 0L)
            stringResource(R.string.activity_spending_excluded, money(spending.excluded, currency)).let { excluded -> Text(excluded, Modifier.padding(start = 4.dp, top = 6.dp).spokenAmounts(excluded),
                style = MaterialTheme.typography.bodySmall, color = ur.muted) }
    }
}
