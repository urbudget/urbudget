package app.urbudget.nativeapp.ui

import android.Manifest
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowLeft
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.PhrasePart
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.SETUP_STEPS
import app.urbudget.nativeapp.SetupAccount
import app.urbudget.nativeapp.SetupAmount
import app.urbudget.nativeapp.SetupCardKind
import app.urbudget.nativeapp.SetupCategory
import app.urbudget.nativeapp.SetupRoute
import app.urbudget.nativeapp.SetupTone
import app.urbudget.nativeapp.WeeklyReminder
import app.urbudget.nativeapp.Words

/** The walkthrough, when one is open, over the first screen or the app. */
@Composable
internal fun SetupHost(session: SetupSession, vm: BudgetViewModel) {
    session.flow?.let { key(it) { SetupWalkthrough(it, session, vm) } }
}

/**
 * The setup walkthrough: five short screens, each one question and one filled button, that end with a
 * funded budget ([SetupFlow]). A column down the middle of a wide window; half open like a book, or on a
 * phone on its side, the question and its button are on one side and the answers on the other; half open
 * on a table the question stands on the upright half (SetupPanes).
 */
@Composable
private fun SetupWalkthrough(flow: SetupFlow, session: SetupSession, vm: BudgetViewModel) {
    val state by vm.state.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val prefs = LocalPreferences.current
    // Sync, or a change made elsewhere: the open budget as it is now.
    LaunchedEffect(state.budgetIdentity, state.budgetRevision) { flow.read() }
    LaunchedEffect(flow.step, flow.drafting, state.budgetRevision) { flow.loadPlan() }
    // The weekly reminder is set, and asks to notify, only as the walkthrough finishes; refused, it's off.
    fun remind(on: Boolean) {
        prefs.setGuideReminder(on)
        if (on) { prefs.showGuideReminderTime(flow.reminderAt); WeeklyReminder.choose(context, flow.reminderAt) } else WeeklyReminder.cancel(context)
    }
    val notifications = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        remind(granted)
        if (!granted) session.said = Words[R.string.guide_reminder_blocked]
        flow.finish()
    }
    fun finish() {
        if (flow.keep == SetupRoute.Type) {
            if (flow.reminder && !WeeklyReminder.allowed(context)) return notifications.launch(Manifest.permission.POST_NOTIFICATIONS)
            remind(flow.reminder)
        }
        flow.finish()
    }
    ScreenWindow(flow::back, wide = true) {
        val focus = LocalFocusManager.current
        SetupPanes(
            bar = { SetupBar(flow) },
            question = { SetupQuestion(flow.step, Modifier.verticalScroll(rememberScrollState()).padding(horizontal = Gutter + 4.dp, vertical = 10.dp)) },
            footer = { SetupFooter(flow) { focus.clearFocus(); if (flow.step == SETUP_STEPS) finish() else flow.next() } },
        ) { question ->
            val way = (if (flow.forward) 1 else -1) * (if (LocalLayoutDirection.current == LayoutDirection.Ltr) 1 else -1)
            AnimatedContent(flow.step, Modifier.fillMaxSize(), transitionSpec = {
                (slideInHorizontally(tween(260)) { it * way / 5 } + fadeIn(tween(220, delayMillis = 40))) togetherWith fadeOut(tween(110))
            }, label = "setup step") { step ->
                // Each step opens at its top.
                Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = Gutter).padding(top = 10.dp, bottom = 20.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    if (question) SetupQuestion(step, Modifier.padding(horizontal = 4.dp).padding(bottom = 4.dp))
                    when (step) {
                        1 -> AccountsStep(flow)
                        2 -> CategoriesStep(flow)
                        3 -> AmountsStep(flow)
                        4 -> PlanStep(flow)
                        else -> KeepStep(flow)
                    }
                }
            }
        }
    }
}

/** How wide the walkthrough's one column grows. */
private val SetupWidth = 600.dp
/** A window shorter than this (a phone on its side) has the question beside the answers, as either side of a hinge. */
private val SetupShort = 480.dp
/** The least room the answers keep over the keyboard. */
private val SetupRoom = 96.dp

/**
 * The walkthrough's four parts: the bar, the step's question, its footer and its answers. One column in
 * most windows, with the question at the top of what scrolls; two sides when a hinge runs down the window
 * or it's short and wide; half open on a table, the question above the fold and what's touched on the flat
 * half. There the keyboard covers the flat half, so while it's up everything is above the fold. One
 * layout for all of them, so a field keeps the keyboard as the parts move.
 */
@Composable
private fun SetupPanes(bar: @Composable () -> Unit, question: @Composable () -> Unit, footer: @Composable () -> Unit, answers: @Composable (question: Boolean) -> Unit) {
    val density = LocalDensity.current
    val direction = LocalLayoutDirection.current
    val insets = RailInsets.asPaddingValues()
    // The page stands inside the bars: the hinge and the table in its own coordinates.
    val room = windowWidth() - insets.calculateStartPadding(direction) - insets.calculateEndPadding(direction)
    val beside = verticalHinge()?.let { HingeSpan(it.start - insets.calculateStartPadding(direction), it.width) }
        ?: if (windowHeight() < SetupShort && room >= MediumWidth) HingeSpan(room * .42f, 0.dp) else null
    val fold = LocalFold.current
    val across = fold.hinge?.takeIf { fold.stacked }?.let { it.top - insets.calculateTopPadding() to it.bottom - insets.calculateTopPadding() }
    val keyboard = WindowInsets.ime.exclude(RailInsets)
    val typing by remember(keyboard, density) { derivedStateOf { keyboard.getBottom(density) > 0 } }
    val onTable = across != null && !typing
    val apart = beside != null || onTable
    Layout(contents = listOf(bar, { if (apart) Box { question() } }, { Box { answers(!apart) } }, footer), Modifier.fillMaxSize().testTag("setup")) { (bars, questions, lists, feet), size ->
        val width = size.maxWidth
        val height = (size.maxHeight - keyboard.getBottom(this)).coerceAtLeast(0)
        fun box(width: Int, height: Int) = Constraints(minWidth = width.coerceAtLeast(0), maxWidth = width.coerceAtLeast(0), maxHeight = height.coerceAtLeast(0))
        fun fill(width: Int, height: Int) = Constraints.fixed(width.coerceAtLeast(0), height.coerceAtLeast(0))
        val column = minOf(width, SetupWidth.roundToPx())
        val from = (width - column) / 2
        if (beside != null) {
            val near = minOf(beside.start.roundToPx(), width)
            val far = minOf(near + beside.width.roundToPx(), width)
            val top = bars.first().measure(box(near, height))
            val foot = feet.first().measure(box(near, size.maxHeight - top.height))
            // No room for the button over the keyboard (a phone on its side): it waits behind it.
            val under = top.height + foot.height > height
            val asked = questions.first().measure(fill(near, height - top.height - if (under) 0 else foot.height))
            val list = lists.first().measure(fill(minOf(width - far, column), height))
            layout(width, size.maxHeight) {
                top.placeRelative(0, 0)
                asked.placeRelative(0, top.height)
                foot.placeRelative(0, (if (under) size.maxHeight else height) - foot.height)
                list.placeRelative(far + (width - far - list.width) / 2, 0)
            }
        } else {
            // On a table the answers start under the fold; with the keyboard up they end above it.
            val above = across?.first?.roundToPx()?.coerceIn(0, height) ?: height
            val end = if (onTable) height else above
            val top = bars.first().measure(box(column, end))
            val foot = feet.first().measure(box(column, size.maxHeight - top.height))
            // The field typed in comes before the button, which waits behind the keyboard when they don't both fit.
            val under = typing && end - top.height - foot.height < SetupRoom.roundToPx()
            val asked = questions.firstOrNull()?.measure(fill(column, above - top.height))
            val start = if (onTable) across!!.second.roundToPx().coerceIn(0, height) else top.height
            val list = lists.first().measure(fill(column, end - start - if (under) 0 else foot.height))
            layout(width, size.maxHeight) {
                top.placeRelative(from, 0)
                asked?.placeRelative(from, top.height)
                list.placeRelative(from, start)
                foot.placeRelative(from, (if (under) size.maxHeight else end) - foot.height)
            }
        }
    }
}

@Composable
private fun SetupBar(flow: SetupFlow) {
    Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        if (flow.canGoBack) IconButton(flow::back, Modifier.testTag("setup-back"), enabled = !flow.busy) {
            Icon(Icons.AutoMirrored.Outlined.KeyboardArrowLeft, stringResource(R.string.common_back), tint = ur.accent)
        }
        Spacer(Modifier.weight(1f))
        // On the last step the budget is made and there is nothing to skip.
        if (flow.step < SETUP_STEPS) TextButton(flow::skip, Modifier.testTag("setup-skip"), enabled = !flow.busy) {
            Text(stringResource(R.string.skip_setup), color = ur.accent, fontWeight = FontWeight.SemiBold)
        }
    }
}

/** How far along, and the step's question. The second step says what its categories are itself, once it has read them. */
@Composable
private fun SetupQuestion(step: Int, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(Modifier.fillMaxWidth().padding(bottom = 4.dp), horizontalArrangement = Arrangement.spacedBy(5.dp)) {
            repeat(SETUP_STEPS) { Box(Modifier.weight(1f).height(5.dp).clip(CircleShape).background(if (it < step) ur.accent else ur.borderStrong)) }
        }
        Text(stringResource(R.string.step_step_of_total, "$step", "$SETUP_STEPS"), style = MaterialTheme.typography.bodySmall, color = ur.muted, fontWeight = FontWeight.SemiBold)
        Text(stringResource(when (step) {
            1 -> R.string.where_is_your_money
            2 -> R.string.what_do_you_spend_on
            3 -> R.string.what_does_a_month_cost
            4 -> R.string.give_your_money_its_jobs
            else -> R.string.how_will_you_keep_it_up_to_date
        }), Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold, color = ur.text)
        when (step) {
            1 -> R.string.add_each_account_you_spend_from_with_today_s
            2 -> null
            3 -> R.string.exact_for_bills_a_guess_for_the_rest_leave_it
            4 -> R.string.each_category_gets_what_its_month_costs_from_the
            else -> R.string.pick_the_one_you_ll_keep_doing_you_can_change_it
        }?.let { Lead(stringResource(it)) }
    }
}

@Composable
private fun Lead(text: String, modifier: Modifier = Modifier) = Text(text, modifier, style = MaterialTheme.typography.bodyMedium, color = ur.text2)

/** The step's one filled button, with what's wrong and the running total over it, in view however long the step is. */
@Composable
private fun SetupFooter(flow: SetupFlow, onNext: () -> Unit) {
    Column(Modifier.fillMaxWidth().background(ur.bg)) {
        Hairline()
        Column(Modifier.padding(horizontal = Gutter + 4.dp).padding(top = 10.dp, bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            FormError(flow.error)
            flow.note?.let { note ->
                val said = figured(note)
                Text(said, Modifier.testTag("setup-note").spokenAmounts(said), style = MaterialTheme.typography.bodyMedium.merge(Tabular), color = if (flow.noteWarns) ur.warning else ur.text2)
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                ButtonProgress(flow.busy, ur.accent)
                PrimaryButton(stringResource(when (flow.step) { 4 -> R.string.assign_it; SETUP_STEPS -> R.string.finish; else -> R.string.common_next }),
                    onNext, Modifier.weight(1f).testTag("setup-next"), enabled = flow.ready && !flow.busy)
            }
        }
    }
}

/** A sentence with its figures in bold. */
@Composable
private fun figured(parts: List<PhrasePart>): AnnotatedString = remember(parts) {
    buildAnnotatedString { parts.forEach { part -> if (part.amount) withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append(part.text) } else append(part.text) } }
}

/** A group's name over its card. */
@Composable
private fun GroupTitle(name: String) = Text(Money.own(name), Modifier.padding(start = 4.dp, top = 6.dp).semantics { heading() }, style = MaterialTheme.typography.titleSmall, color = ur.text2)

/** A quiet way to add one more: another account, a category of one's own. */
@Composable
private fun AddMore(text: String, tag: String, onClick: () -> Unit) = TextButton(onClick, Modifier.testTag(tag)) {
    Icon(Icons.Outlined.Add, null, Modifier.size(20.dp), tint = ur.accent)
    Spacer(Modifier.width(8.dp))
    Text(text, color = ur.accent, fontWeight = FontWeight.SemiBold)
}

// ---------- Step 1: accounts ----------

@Composable
private fun ColumnScope.AccountsStep(flow: SetupFlow) {
    val types = remember(languageKey()) { accountTypes().toMap() }
    val existing = flow.page?.accounts.orEmpty()
    if (existing.isNotEmpty()) ListCard {
        existing.forEachIndexed { index, account ->
            ListRow(account.name, subtitle = types[account.type], value = flow.money(account.balance), valueColor = if (account.balance < 0) ur.negative else ur.text,
                divider = index < existing.lastIndex, stackable = true)
        }
    }
    // The account just added takes the keyboard, on its name.
    var naming by remember { mutableStateOf<String?>(null) }
    val rows = flow.answers.accounts
    // The only row there is stays, and is cleared.
    val alone = rows.size == 1 && existing.isEmpty()
    rows.forEachIndexed { index, account ->
        key(account.key) {
            AccountCard(flow, account, index, types, removable = !alone || account.name.isNotEmpty() || account.balance.isNotEmpty(), naming = naming == account.key,
                remove = { flow.edit { all -> all.copy(accounts = if (alone) listOf(SetupAccount()) else all.accounts.filter { it.key != account.key }) } })
        }
    }
    AddMore(stringResource(R.string.add_another), "setup-add-account") {
        val account = SetupAccount()
        flow.edit { it.copy(accounts = it.accounts + account) }
        naming = account.key
    }
}

@Composable
private fun AccountCard(flow: SetupFlow, account: SetupAccount, index: Int, types: Map<String, String>, removable: Boolean, naming: Boolean, remove: () -> Unit) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(naming) { if (naming) runCatching { focus.requestFocus() } }
    ListCard {
        Column(Modifier.padding(14.dp).animateContentSize(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Field(account.name, { text -> flow.account(account.key) { it.copy(name = text) } }, stringResource(R.string.name_label),
                    modifier = Modifier.weight(1f).focusRequester(focus).testTag("setup-account-name:$index"), placeholder = stringResource(R.string.e_g_main_account))
                if (removable) IconButton(remove, Modifier.padding(start = 4.dp).testTag("setup-account-remove:$index")) {
                    Icon(Icons.Outlined.Close, stringResource(R.string.remove_this_account), Modifier.size(20.dp), tint = ur.muted)
                }
            }
            Choice(stringResource(R.string.inspect_type), account.type, SetupAccount.TYPES.map { it to types[it].orEmpty() }, { type -> flow.account(account.key) { it.copy(type = type) } })
            Field(account.balance, { text -> flow.account(account.key) { it.typed(text) } },
                stringResource(if (!account.card) R.string.today_s_balance else if (account.positive) R.string.account_balance_positive else R.string.what_you_owe),
                numeric = true, ltr = true, modifier = Modifier.testTag("setup-account-balance:$index"), placeholder = flow.format.editable(0))
            if (account.card) Segmented(listOf("owed" to stringResource(R.string.account_balance_owed), "positive" to stringResource(R.string.account_balance_positive)),
                if (account.positive) "positive" else "owed", { side -> flow.account(account.key) { it.copy(positive = side == "positive") } })
        }
    }
}

// ---------- Step 2: categories ----------

@Composable
private fun ColumnScope.CategoriesStep(flow: SetupFlow) {
    val existing = flow.existing
    if (existing != null) {
        val leavable = existing.any { group -> group.categories.any { it.unused } }
        Lead(stringResource(if (leavable) R.string.these_are_your_categories_tap_one else R.string.these_are_your_categories_add_any_that_are), Modifier.padding(horizontal = 4.dp))
        existing.forEach { group ->
            Chips(group.name) {
                group.categories.forEach { category -> SetupChip(category.name, category.id !in flow.removed, if (category.unused) ({ flow.leaveOut(category.id) }) else null) }
            }
        }
    } else if (flow.ready) {
        Lead(stringResource(R.string.tap_a_category_to_leave_it_out), Modifier.padding(horizontal = 4.dp))
        val template = flow.template
        if (template != null) {
            // The set alone: its chips say what it holds.
            Choice(stringResource(R.string.budget_template), template.id, flow.offered.map { it.id to it.name }, { id -> flow.edit { it.choose(id) } })
            template.places.groupBy { it.group }.forEach { (group, places) ->
                Chips(group) {
                    places.forEach { category ->
                        SetupChip(category.name, category.id !in flow.answers.leftOut, {
                            flow.edit { all -> all.copy(leftOut = if (category.id in all.leftOut) all.leftOut - category.id else all.leftOut + category.id) }
                        })
                    }
                }
            }
        }
    } else DelayedSpinner(Modifier.fillMaxWidth().padding(top = 40.dp))
    val other = stringResource(R.string.report_other)
    val own = flow.answers.own(other)
    if (own.isNotEmpty()) Chips(other) {
        own.forEach { category ->
            // Blanked, not dropped, so the others keep the place their amounts are kept under.
            SetupChip(category.name, on = true, removes = true, onClick = {
                val place = category.id.drop(1).toInt()
                flow.edit { all -> all.copy(added = all.added.mapIndexed { i, name -> if (i == place) "" else name }) }
            })
        }
    }
    if (flow.ready) OwnCategory(flow)
}

/** Add your own: its name on a line of its own, kept open for the next one; empty, Done puts it away. */
@Composable
private fun OwnCategory(flow: SetupFlow) {
    var adding by rememberSaveable { mutableStateOf(false) }
    var name by rememberSaveable { mutableStateOf("") }
    val focus = remember { FocusRequester() }
    fun add() {
        val typed = name.trim()
        if (typed.isEmpty()) { adding = false; return }
        flow.edit { it.copy(added = it.added + typed) }
        name = ""
    }
    if (!adding) return AddMore(stringResource(R.string.add_your_own), "setup-add-category") { adding = true }
    LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
    // Each one added is a chip above the field, which would push it under the keyboard: it's kept in view.
    val inView = remember { BringIntoViewRequester() }
    LaunchedEffect(flow.answers.added.size) { withFrameNanos { }; withFrameNanos { }; inView.bringIntoView() }
    Row(Modifier.bringIntoViewRequester(inView), verticalAlignment = Alignment.CenterVertically) {
        androidx.compose.material3.TextField(name, { name = it }, Modifier.weight(1f).focusRequester(focus).testTag("setup-category-name"), singleLine = true,
            label = { Text(stringResource(R.string.category_name)) }, shape = RoundedCornerShape(12.dp), colors = fieldColors(),
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done), keyboardActions = KeyboardActions(onDone = { add() }))
        TextButton(::add, Modifier.testTag("setup-category-add"), enabled = name.isNotBlank()) {
            Text(stringResource(R.string.common_add), color = if (name.isNotBlank()) ur.accent else ur.muted, fontWeight = FontWeight.Bold)
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Chips(group: String, content: @Composable () -> Unit) {
    GroupTitle(group)
    FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) { content() }
}

/** A category to keep, leave out, or (one of your own) take away; one already in use only shows. */
@Composable
private fun SetupChip(name: String, on: Boolean, onClick: (() -> Unit)?, removes: Boolean = false) {
    val shape = RoundedCornerShape(20.dp)
    val edge = ur.borderStrong
    val remove = stringResource(R.string.remove_name, name)
    Row(Modifier.heightIn(min = 40.dp).clip(shape)
        .background(if (!on) androidx.compose.ui.graphics.Color.Transparent else if (onClick == null) ur.zeroSoft else ur.accentSoft)
        .then(if (on) Modifier else Modifier.drawBehind {
            // Left out: only a dashed edge where its fill was.
            drawRoundRect(edge, cornerRadius = CornerRadius(20.dp.toPx()), style = Stroke(2.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(5.dp.toPx(), 4.dp.toPx()))))
        })
        .then(if (onClick == null) Modifier else if (removes) Modifier.clickable(role = Role.Button, onClickLabel = remove, onClick = onClick)
            else Modifier.toggleable(on, role = Role.Checkbox) { onClick() })
        .padding(horizontal = 13.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        if (on && onClick != null && !removes) { Icon(Icons.Outlined.Check, null, Modifier.size(16.dp), tint = ur.accent); Spacer(Modifier.width(6.dp)) }
        Text(Money.own(name), Modifier.weight(1f, fill = false), color = if (on) ur.text else ur.text2, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium)
        if (removes) { Spacer(Modifier.width(6.dp)); Icon(Icons.Outlined.Close, null, Modifier.size(16.dp), tint = ur.muted) }
    }
}

// ---------- Step 3: what a month costs ----------

@Composable
private fun ColumnScope.AmountsStep(flow: SetupFlow) {
    if (!flow.ready) return DelayedSpinner(Modifier.fillMaxWidth().padding(top = 40.dp))
    val listed = flow.costed
    val last = listed.lastOrNull()?.id
    listed.groupBy { it.group }.forEach { (group, categories) ->
        GroupTitle(group)
        ListCard {
            categories.forEachIndexed { index, category ->
                key(category.id) { AmountRow(flow, category, last = category.id == last) }
                if (index < categories.lastIndex) Hairline(start = 16.dp)
            }
        }
    }
    // What comes in: folded away, as it's optional; open once it has a figure.
    var income by rememberSaveable { mutableStateOf(false) }
    val open = income || flow.answers.income.isNotEmpty()
    ListCard(Modifier.padding(top = 6.dp).animateContentSize()) {
        ListRow(stringResource(R.string.what_comes_in_each_month), Modifier.testTag("setup-income"), chevron = false, onClick = { income = !open },
            trailing = { Icon(if (open) Icons.Outlined.KeyboardArrowUp else Icons.Outlined.KeyboardArrowDown, null, tint = ur.muted) })
        if (open) Column(Modifier.padding(horizontal = 14.dp).padding(bottom = 14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            val label = stringResource(R.string.income_you_expect_in_a_month)
            val change = { text: String -> flow.edit { it.copy(income = text) } }
            if (flow.drafting) Field(flow.answers.income, change, label, numeric = true, ltr = true, modifier = Modifier.testTag("setup-income-amount"), placeholder = flow.format.editable(0))
            else PrivateAmountField(flow.answers.income, change, label, Modifier.testTag("setup-income-amount"))
            Text(stringResource(R.string.optional_it_lets_the_budget_say_whether_the), style = MaterialTheme.typography.bodySmall, color = ur.muted)
        }
    }
}

/** A category, what it costs, and whether that's a month's amount or a year's: on one line, or with the amount under the name at large text. */
@Composable
private fun AmountRow(flow: SetupFlow, category: SetupCategory, last: Boolean) {
    val amount = flow.answers.amounts[category.id] ?: SetupAmount()
    val monthly = amount.monthly(flow.format)
    val name = @Composable { modifier: Modifier ->
        Column(modifier) {
            Text(Money.own(category.name), style = MaterialTheme.typography.bodyLarge, color = ur.text)
            if (amount.yearly && monthly > 0) stringResource(R.string.report_a_month, flow.money(monthly)).let {
                Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodySmall.merge(Tabular), color = ur.muted)
            }
        }
    }
    val field = @Composable { modifier: Modifier ->
        CostField(flow, amount.text, { text -> flow.amount(category.id) { it.copy(text = text) } }, category, last, modifier)
        PeriodToggle(category.name, amount.yearly) { flow.amount(category.id) { it.copy(yearly = !it.yearly) } }
    }
    val pad = Modifier.fillMaxWidth().padding(start = 16.dp, end = 10.dp, top = 8.dp, bottom = 8.dp)
    if (LocalDensity.current.fontScale >= 1.5f) Column(pad, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        name(Modifier)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) { field(Modifier.weight(1f)) }
    } else Row(pad, horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        name(Modifier.weight(1f))
        field(Modifier.width(104.dp))
    }
}

/** A month's amount or a year's, as wide for either so the amounts line up. */
@Composable
private fun PeriodToggle(category: String, yearly: Boolean, toggle: () -> Unit) {
    val label = stringResource(R.string.a_year_s_amount_for_name, category)
    Box(Modifier.heightIn(min = 40.dp).clip(RoundedCornerShape(20.dp)).background(if (yearly) ur.accentSoft else ur.zeroSoft)
        .toggleable(yearly, role = Role.Switch) { toggle() }.semantics { contentDescription = label }.padding(horizontal = 12.dp), contentAlignment = Alignment.Center) {
        for ((text, shown) in listOf(R.string.a_month to !yearly, R.string.a_year to yearly)) Text(stringResource(text),
            Modifier.clearAndSetSemantics {}, maxLines = 1,
            color = if (!shown) androidx.compose.ui.graphics.Color.Transparent else if (yearly) ur.accent else ur.text2, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
    }
}

/**
 * What a category costs, typed in place at the row's end. One that opens with a figure of the open
 * budget's is masked while amounts are hidden, until it's tapped or typed over (as PrivateAmountField).
 */
@Composable
private fun CostField(flow: SetupFlow, value: String, onChange: (String) -> Unit, category: SetupCategory, last: Boolean, modifier: Modifier) {
    val reveal = rememberAmountReveal()
    var typed by remember { mutableStateOf(false) }
    var focusNext by remember { mutableStateOf(false) }
    val focus = remember { FocusRequester() }
    val box = modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(12.dp)).background(fieldFill())
    // At the row's end, as its placeholder is: a number is written left to right, whose end isn't the row's in Arabic.
    val end = if (LocalLayoutDirection.current == LayoutDirection.Rtl) TextAlign.Left else TextAlign.Right
    val style = MaterialTheme.typography.bodyLarge.merge(Tabular).copy(color = ur.text, textAlign = end, textDirection = TextDirection.Ltr)
    if (!flow.drafting && AmountPrivacy.hidden && !typed && !reveal.revealed && hasFigure(value)) {
        val spoken = category.name + ", " + stringResource(R.string.privacy_amount_hidden)
        val show = stringResource(R.string.privacy_show_amounts)
        val open = { focusNext = true; reveal.reveal() }
        Box(box.clickable(onClickLabel = show, onClick = open).clearAndSetSemantics { contentDescription = spoken; role = Role.Button; onClick(show) { open(); true } }.padding(horizontal = 12.dp),
            contentAlignment = Alignment.CenterEnd) { Text(AmountPrivacy.MASK, style = style) }
        return
    }
    // Coming to it, by Next or by showing its amount, the cursor is after the figure.
    var at by remember { mutableStateOf(TextFieldValue(value, TextRange(value.length))) }
    val field = if (at.text == value) at else TextFieldValue(value, TextRange(value.length))
    BasicTextField(field, { next -> at = next; if (next.text != value) { typed = true; onChange(next.text) } }, box.focusRequester(focus).testTag("setup-amount:${category.id}").semantics { contentDescription = category.name }, singleLine = true,
        textStyle = style, cursorBrush = SolidColor(ur.accent),
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal, imeAction = if (last) ImeAction.Done else ImeAction.Next)) { inner ->
        Box(Modifier.padding(horizontal = 12.dp, vertical = 10.dp), contentAlignment = Alignment.CenterEnd) {
            if (value.isEmpty()) Text(flow.format.editable(0), Modifier.clearAndSetSemantics {}, style = style, color = ur.muted)
            inner()
        }
    }
    LaunchedEffect(Unit) { if (focusNext) { focusNext = false; runCatching { focus.requestFocus() } } }
}

// ---------- Step 4: giving the money its jobs ----------

@Composable
private fun ColumnScope.PlanStep(flow: SetupFlow) {
    val plan = flow.plan
    if (plan == null) {
        if (flow.error == null) Row(Modifier.padding(horizontal = 4.dp, vertical = 12.dp), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            DelayedSpinner(Modifier.size(20.dp), 20.dp)
            Text(stringResource(R.string.working_it_out), color = ur.text2)
        }
        return
    }
    val sparing = plan.spared(flow.toSpare) > 0
    // What it comes to is read first, with the leftover's choice in the same box; the table under it is the detail.
    val fill = when (plan.tone(flow.toSpare)) { SetupTone.Good -> ur.positiveSoft; SetupTone.Warning -> ur.warningSoft; SetupTone.Plain -> ur.surface }
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(fill).padding(16.dp).animateContentSize().testTag("setup-plan"), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        listOfNotNull(plan.month(flow.toSpare, flow::money), plan.cards(flow::money)).forEach { sentence ->
            val said = figured(sentence)
            Text(said, Modifier.spokenAmounts(said), style = MaterialTheme.typography.bodyLarge, color = ur.text)
        }
        if (plan.spare != null) SecondaryButton(if (sparing) stringResource(R.string.keep_it_for_next_month) else stringResource(R.string.put_it_in_category, Money.own(plan.spare)),
            { flow.toSpare = !flow.toSpare }, Modifier.padding(top = 4.dp).testTag("setup-spare"))
    }
    if (plan.groups.isNotEmpty() || sparing) ListCard {
        plan.groups.forEachIndexed { index, group ->
            key(group.name) {
                var open by rememberSaveable { mutableStateOf(false) }
                PlanLine(group.name, flow.money(group.amount), Modifier.clickable(onClickLabel = stringResource(if (open) R.string.common_collapse_all else R.string.common_expand_all)) { open = !open },
                    icon = if (open) Icons.Outlined.KeyboardArrowUp else Icons.Outlined.KeyboardArrowDown)
                AnimatedVisibility(open) { Column { group.categories.forEach { PlanLine(it.name, flow.money(it.amount), quiet = true) } } }
                if (index < plan.groups.lastIndex || sparing) Hairline(start = 16.dp)
            }
        }
        if (sparing) PlanLine(plan.spare.orEmpty(), if (!flow.drafting && AmountPrivacy.hidden) flow.money(plan.left) else Money.ltr("+" + flow.money(plan.left)))
    }
    ListCard {
        PlanLine(stringResource(R.string.you_have), flow.money(plan.have), bold = true)
        Hairline(start = 16.dp)
        PlanLine(stringResource(R.string.left_after_this), flow.money(if (sparing) 0 else plan.left), bold = true)
    }
}

@Composable
private fun PlanLine(name: String, amount: String, modifier: Modifier = Modifier, icon: androidx.compose.ui.graphics.vector.ImageVector? = null, quiet: Boolean = false, bold: Boolean = false) {
    val weight = if (bold) FontWeight.Bold else if (quiet) FontWeight.Normal else FontWeight.Medium
    Row(modifier.fillMaxWidth().heightIn(min = if (quiet) 40.dp else 50.dp).padding(start = if (quiet) 28.dp else 16.dp, end = 16.dp, top = 6.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.weight(1f).padding(end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(Money.own(name), Modifier.weight(1f, fill = false), style = if (quiet) MaterialTheme.typography.bodyMedium else MaterialTheme.typography.bodyLarge, color = if (quiet) ur.text2 else ur.text, fontWeight = weight)
            if (icon != null) Icon(icon, null, Modifier.padding(start = 4.dp).size(20.dp), tint = ur.muted)
        }
        Text(amount, Modifier.spokenAmounts(amount), style = MaterialTheme.typography.bodyLarge.merge(Tabular), color = if (quiet) ur.text2 else ur.text, fontWeight = weight, maxLines = 1)
    }
}

// ---------- Step 5: keeping it up to date ----------

@Composable
private fun ColumnScope.KeepStep(flow: SetupFlow) {
    ListCard(Modifier.selectableGroup()) {
        SetupRoute.entries.forEachIndexed { index, route ->
            val chosen = flow.keep == route
            Row(Modifier.fillMaxWidth().selectable(chosen, role = Role.RadioButton) { flow.keep = route }.padding(horizontal = 16.dp, vertical = 12.dp).testTag("setup-route:${route.key}"),
                horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                Icon(if (chosen) Icons.Outlined.RadioButtonChecked else Icons.Outlined.RadioButtonUnchecked, null, Modifier.padding(top = 1.dp).size(22.dp), tint = if (chosen) ur.accent else ur.muted)
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(stringResource(route.title), style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, color = ur.text)
                    Text(stringResource(route.help), style = MaterialTheme.typography.bodySmall, color = ur.text2)
                }
            }
            if (index < SetupRoute.entries.size - 1) Hairline(start = 52.dp)
        }
    }
    AnimatedVisibility(flow.keep == SetupRoute.Type) {
        // Asked for leave to notify only as setup finishes, so nothing here says it's missing yet.
        ListCard { ReminderRows(flow.reminder, flow.reminderAt, allowed = true, blocked = false, setOn = { flow.reminder = it }, setAt = { flow.reminderAt = it }) }
    }
}

private val SetupRoute.title get() = when (this) {
    SetupRoute.Type -> R.string.type_it_in_as_i_spend
    SetupRoute.File -> R.string.import_my_bank_s_file
    SetupRoute.Bank -> R.string.connect_my_bank
    SetupRoute.Texts -> R.string.read_my_bank_s_texts
}
private val SetupRoute.help get() = when (this) {
    SetupRoute.Type -> R.string.add_each_purchase_when_it_happens_or_catch_up
    SetupRoute.File -> R.string.about_once_a_week_from_your_bank_s_website_start
    SetupRoute.Bank -> R.string.us_and_canada_through_simplefin_a_service_you
    SetupRoute.Texts -> R.string.your_assistant_turns_your_bank_s_texts_into
}
/** Once it's set up: what to do next, and the button that starts it. */
private val SetupRoute.ready get() = when (this) {
    SetupRoute.Type -> R.string.add_each_purchase_as_you_spend to R.string.widget_quick_title
    SetupRoute.File -> R.string.import_your_bank_s_file_about_once_a_week to R.string.import_a_bank_file
    SetupRoute.Bank -> R.string.connect_your_bank_when_you_re_ready to R.string.connect_a_bank
    SetupRoute.Texts -> R.string.choose_which_bank_texts_to_read_when_you_re_ready to R.string.sms_title
}
/** The guide's own action for a way of keeping up (App.kt's guideAct). */
internal val SetupRoute.act get() = when (this) { SetupRoute.Type -> "add"; SetupRoute.File -> "import"; SetupRoute.Bank -> "connect"; SetupRoute.Texts -> "texts" }

// ---------- The card on Budget ----------

/**
 * On Budget, for a budget that isn't set up yet, whatever made it. Left unfinished: how many steps are
 * left, and the way back in at the first of them, hidden for good with its close. Just finished: a line
 * that says so, with the first thing to do for the way chosen on the last step; closed or used, it never
 * comes back. With [noAccounts] an account can be added without the walkthrough.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun SetupCard(card: SetupCardKind, noAccounts: Boolean, proceed: (Int) -> Unit, addAccount: () -> Unit, keepUp: (SetupRoute) -> Unit, hide: () -> Unit, modifier: Modifier = Modifier) {
    val done = card is SetupCardKind.Ready
    ListCard(modifier.testTag("setup-card")) {
        Column(Modifier.padding(start = 14.dp, end = 4.dp, top = 4.dp, bottom = 10.dp)) {
            Row(verticalAlignment = Alignment.Top) {
                Box(Modifier.padding(top = 10.dp).size(32.dp).clip(CircleShape).background(if (done) ur.positiveSoft else ur.accentSoft), contentAlignment = Alignment.Center) {
                    Icon(if (done) Icons.Outlined.Check else Icons.Outlined.Checklist, null, Modifier.size(18.dp), tint = if (done) ur.positive else ur.accent)
                }
                Column(Modifier.weight(1f).padding(start = 12.dp, top = 10.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                    Text(stringResource(if (done) R.string.your_budget_is_ready else R.string.finish_setting_up), Modifier.semantics { heading() },
                        style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.SemiBold, color = ur.text)
                    Text(when (card) {
                        is SetupCardKind.Ready -> stringResource(card.route.ready.first)
                        is SetupCardKind.Steps -> countText(R.plurals.count_steps_left, card.left.size)
                    }, style = MaterialTheme.typography.bodyMedium, color = ur.text2)
                }
                IconButton(hide, Modifier.size(44.dp).testTag("setup-card-hide")) {
                    Icon(Icons.Outlined.Close, stringResource(if (done) R.string.common_close else R.string.hide_setup), Modifier.size(18.dp), tint = ur.muted)
                }
            }
            FlowRow(Modifier.padding(start = 44.dp, end = 10.dp, top = 10.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(4.dp),
                itemVerticalAlignment = Alignment.CenterVertically) {
                when (card) {
                    is SetupCardKind.Ready -> PrimaryButton(stringResource(card.route.ready.second), { keepUp(card.route) }, Modifier.testTag("setup-card-action"))
                    is SetupCardKind.Steps -> {
                        PrimaryButton(stringResource(R.string.guide_practice_continue), { proceed(card.left.first()) }, Modifier.testTag("setup-card-action"))
                        if (noAccounts) TextButton(addAccount, Modifier.testTag("setup-card-account")) {
                            Text(stringResource(R.string.add_an_account_myself), color = ur.accent, fontWeight = FontWeight.SemiBold)
                        }
                    }
                }
            }
        }
    }
}
