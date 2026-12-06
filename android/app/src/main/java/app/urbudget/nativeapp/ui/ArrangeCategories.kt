package app.urbudget.nativeapp.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitLongPressOrCancellation
import androidx.compose.foundation.gestures.awaitTouchSlopOrCancellation
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.DriveFileMove
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.AwaitPointerEventScope
import androidx.compose.ui.input.pointer.PointerId
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Words
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import org.json.JSONObject

/** Where the Arrange screen opens: its Categories or its Groups, with one line (by its key) brought into view and marked. */
internal data class ArrangeStart(val tab: String = "categories", val focus: String? = null)

/**
 * Arranging the budget's categories, in one place on a phone: Categories lists every shown category
 * under its group's heading, each with a handle to drag it anywhere, across a heading into another
 * group; tapping categories selects them for Move to group, for a long way or a new group. Groups
 * puts the groups in order, their categories going with them. Nothing changes until Done, which
 * saves the whole arrangement as one change, undone in one step.
 */
@Composable
internal fun ArrangeCategoriesScreen(budget: JSONObject, vm: BudgetViewModel, start: ArrangeStart, close: () -> Unit) {
    // The budget this was opened on. Done saves to it however it has changed meanwhile, and to no other.
    val openedIdentity = remember { vm.state.value.budgetIdentity }
    val original = remember { arrangement(budget) }
    var groups by remember { mutableStateOf(original) }
    var tab by rememberSaveable { mutableStateOf(start.tab) }
    var selected by remember { mutableStateOf(setOf<String>()) }
    var focus by remember { mutableStateOf(start.focus) }
    var picking by remember { mutableStateOf(false) }
    // A new group's name is asked for to add it ("add") or to move the selection into it ("move").
    var naming by remember { mutableStateOf<String?>(null) }
    var discarding by remember { mutableStateOf(false) }
    val toast = LocalToast.current
    val changed = groups != original
    val cancel = { if (changed) discarding = true else close() }
    // Done closes the screen once the arrangement is sent to be saved. A sync or an import while
    // arranging doesn't stop it: the engine applies an arrangement to the budget as it is by then, and
    // whatever the arrangement doesn't list (a category or group that arrived meanwhile) keeps its
    // place. Only another budget opened meanwhile does, and then the screen stays, the arrangement
    // still on it, under the message saying why.
    val done = {
        if (!changed) close()
        else if (vm.state.value.budgetIdentity != openedIdentity) vm.notifyError(Words[R.string.editor_budget_switched])
        else {
            vm.runCommand("workflow", JSONObject().put("action", arrangeAction(groups)))
            toast(Words[R.string.arrange_saved], true)
            close()
        }
    }
    val edit = { next: List<ArrangeGroup> -> groups = next; focus = null }
    ScreenWindow(cancel) {
        Column(Modifier.fillMaxSize().testTag("arrange")) {
            SheetHeader(stringResource(R.string.arrange_title), cancel, stringResource(R.string.common_done), done, cancelFirst = true)
            Segmented(listOf("categories" to stringResource(R.string.arrange_tab_categories), "groups" to stringResource(R.string.arrange_tab_groups)), tab,
                { tab = it; focus = null }, Modifier.padding(horizontal = Gutter))
            Text(stringResource(if (tab == "categories") R.string.arrange_categories_hint else R.string.arrange_groups_hint),
                Modifier.padding(horizontal = Gutter + 4.dp, vertical = 10.dp), color = ur.muted, style = MaterialTheme.typography.bodySmall)
            Box(Modifier.weight(1f)) {
                if (tab == "categories") CategoryLines(groups, selected, focus, edit,
                    toggle = { id -> selected = if (id in selected) selected - id else selected + id; focus = null },
                    moveOne = { id -> selected = setOf(id); picking = true })
                else GroupLines(groups, focus, edit) { naming = "add" }
            }
            if (tab == "categories" && selected.isNotEmpty()) SelectionBar(selected.size, { selected = emptySet() }) { picking = true }
        }
        if (picking) {
            val one = selected.singleOrNull()?.let { id -> groups.flatMap { it.categories }.firstOrNull { it.id == id } }
            MoveToGroupSheet(
                title = if (one != null) stringResource(R.string.move_to_group_named, one.name) else countText(R.plurals.move_to_group_count, selected.size),
                groups = groups.map { it.name to it.categories.size },
                current = one?.let { o -> groups.firstOrNull { g -> g.categories.any { it.id == o.id } }?.name },
                pick = { target -> edit(groups.movedTo(selected, target)); selected = emptySet(); picking = false },
                newGroup = { naming = "move" }, close = { picking = false })
        }
        naming?.let { purpose ->
            GroupNameDialog(groups.map { it.name }, close = { naming = null }) { name ->
                if (purpose == "move") { edit(groups.movedTo(selected, name)); selected = emptySet(); picking = false }
                else edit(groups + ArrangeGroup(name, emptyList()))
                naming = null
            }
        }
        if (discarding) AlertDialog(onDismissRequest = { discarding = false }, containerColor = ur.surface,
            title = { Text(stringResource(R.string.transaction_unsaved_title)) }, text = { Text(stringResource(R.string.arrange_discard_message)) },
            confirmButton = { TextButton({ discarding = false; close() }) { Text(stringResource(R.string.transaction_unsaved_discard), color = ur.negative) } },
            dismissButton = { TextButton({ discarding = false }) { Text(stringResource(R.string.transaction_unsaved_keep)) } })
    }
}

/** Every shown category under its group's heading; a category dragged past a heading joins that group. */
@Composable
private fun CategoryLines(groups: List<ArrangeGroup>, selected: Set<String>, focus: String?, edit: (List<ArrangeGroup>) -> Unit,
                          toggle: (String) -> Unit, moveOne: (String) -> Unit) {
    val lines = remember(groups) { groups.lines() }
    val current by rememberUpdatedState(lines)
    val list = rememberLazyListState()
    val reorder = rememberReorderState(list) { from, to ->
        val all = current
        val moved = all.movedLine(all.indexOfFirst { it.key == from }, all.indexOfFirst { it.key == to })
        moved?.let { edit(it.groups()) }
        moved != null
    }
    val counts = remember(groups) { groups.associate { it.name to it.categories.size } }
    LaunchedEffect(Unit) { focus?.let { key -> lines.indexOfFirst { it.key == key }.takeIf { it > 0 }?.let { list.scrollToItem((it - 2).coerceAtLeast(0)) } } }
    val up = stringResource(R.string.common_move_up)
    val down = stringResource(R.string.common_move_down)
    val toGroup = stringResource(R.string.move_to_group)
    LazyColumn(Modifier.fillMaxSize().testTag("arrange-categories"), state = list, contentPadding = PaddingValues(start = Gutter, end = Gutter, bottom = 24.dp)) {
        items(lines, key = { it.key }) { line ->
            ReorderableLine(reorder, line.key) { dragging ->
                when (line) {
                    is ArrangeLine.Heading -> GroupHeading(line.name, counts[line.name] ?: 0, first = line === lines.first())
                    is ArrangeLine.Item -> {
                        val index = lines.indexOf(line)
                        val id = line.category.id
                        ArrangeRow(line.category.name, null, id in selected, dragging, focus == line.key, reorder, line.key,
                            handleLabel = stringResource(R.string.arrange_drag_named, line.category.name),
                            actions = listOfNotNull(
                                lines.movedLine(index, index - 1)?.let { moved -> CustomAccessibilityAction(up) { edit(moved.groups()); true } },
                                lines.movedLine(index, index + 1)?.let { moved -> CustomAccessibilityAction(down) { edit(moved.groups()); true } },
                                CustomAccessibilityAction(toGroup) { moveOne(id); true }),
                            onClick = { toggle(id) })
                    }
                }
            }
        }
        item(key = "hidden-note") {
            Text(stringResource(R.string.arrange_hidden_note), Modifier.padding(top = 16.dp, start = 4.dp), color = ur.muted, style = MaterialTheme.typography.bodySmall)
        }
    }
}

/** The groups in order, each a row to drag; New group adds one at the end. */
@Composable
private fun GroupLines(groups: List<ArrangeGroup>, focus: String?, edit: (List<ArrangeGroup>) -> Unit, add: () -> Unit) {
    val current by rememberUpdatedState(groups)
    val list = rememberLazyListState()
    val reorder = rememberReorderState(list) { from, to ->
        val all = current
        val a = all.indexOfFirst { "group:${it.name}" == from }
        val b = all.indexOfFirst { "group:${it.name}" == to }
        if (a < 0 || b < 0) false else { edit(all.movedItem(a, b)); true }
    }
    LaunchedEffect(Unit) { focus?.let { key -> groups.indexOfFirst { "group:${it.name}" == key }.takeIf { it > 2 }?.let { list.scrollToItem(it - 2) } } }
    val up = stringResource(R.string.common_move_up)
    val down = stringResource(R.string.common_move_down)
    LazyColumn(Modifier.fillMaxSize().testTag("arrange-groups"), state = list, contentPadding = PaddingValues(start = Gutter, end = Gutter, bottom = 24.dp)) {
        items(groups, key = { "group:${it.name}" }) { group ->
            val key = "group:${group.name}"
            val index = groups.indexOf(group)
            ReorderableLine(reorder, key) { dragging ->
                ArrangeRow(group.name, if (group.categories.isEmpty()) stringResource(R.string.arrange_no_categories) else countText(R.plurals.arrange_category_count, group.categories.size),
                    null, dragging, focus == key, reorder, key, handleLabel = stringResource(R.string.arrange_drag_named, group.name),
                    actions = listOfNotNull(
                        if (index > 0) CustomAccessibilityAction(up) { edit(groups.movedItem(index, index - 1)); true } else null,
                        if (index < groups.lastIndex) CustomAccessibilityAction(down) { edit(groups.movedItem(index, index + 1)); true } else null),
                    onClick = null)
            }
        }
        item(key = "new-group") {
            Row(Modifier.padding(top = 10.dp).fillMaxWidth().clip(RoundedCornerShape(14.dp)).clickable(onClick = add).heightIn(min = 52.dp).padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Outlined.CreateNewFolder, null, Modifier.size(22.dp), tint = ur.accent)
                Text(stringResource(R.string.group_new), Modifier.padding(start = 12.dp), color = ur.accent, fontWeight = FontWeight.SemiBold)
            }
        }
    }
}

/** A group's name over its categories, with how many it has; an empty one says where to drop one. */
@Composable
private fun GroupHeading(name: String, count: Int, first: Boolean) {
    Column(Modifier.fillMaxWidth().padding(top = if (first) 4.dp else 18.dp, bottom = 6.dp, start = 4.dp, end = 4.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(Money.own(name), Modifier.weight(1f), color = ur.text, fontSize = 16.sp, fontWeight = FontWeight.Bold, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (count > 0) Text(Money.count(count.toLong()), color = ur.muted, style = MaterialTheme.typography.bodySmall)
        }
        if (count == 0) Text(stringResource(R.string.arrange_group_empty), Modifier.padding(top = 2.dp), color = ur.muted, style = MaterialTheme.typography.bodySmall)
    }
}

/**
 * A row to arrange: a card with the name (over [subtitle]) and a handle at its end. The handle drags
 * at once; so does a long press anywhere on the row. With [selected] it shows a check for selecting.
 */
@Composable
private fun ArrangeRow(title: String, subtitle: String?, selected: Boolean?, dragging: Boolean, marked: Boolean, reorder: ReorderState, key: Any,
                       handleLabel: String, actions: List<CustomAccessibilityAction>, onClick: (() -> Unit)?) {
    val shape = RoundedCornerShape(14.dp)
    val lift by animateDpAsState(if (dragging) 10.dp else 0.dp, label = "lift")
    val fill = when { selected == true || marked -> ur.accentSoft; else -> ur.surface }
    Row(Modifier.padding(vertical = 3.dp).fillMaxWidth().shadow(lift, shape).clip(shape).background(fill)
        .then(if (ur.dark) Modifier.border(1.dp, if (dragging) ur.borderStrong else ur.border, shape) else Modifier)
        .dragAfterLongPress(reorder, key)
        .then(if (onClick != null) Modifier.clickable { if (!reorder.takeTap()) onClick() } else Modifier)
        .semantics { customActions = actions }
        .heightIn(min = 52.dp).padding(start = 14.dp), verticalAlignment = Alignment.CenterVertically) {
        if (selected != null) {
            if (selected) Icon(Icons.Filled.CheckCircle, null, Modifier.size(22.dp), tint = ur.accent)
            else Icon(Icons.Outlined.RadioButtonUnchecked, null, Modifier.size(22.dp), tint = ur.borderStrong)
            Spacer(Modifier.width(12.dp))
        }
        Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
            Text(Money.own(title), color = ur.text, fontSize = 16.sp, fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis)
            subtitle?.let { Text(it, color = ur.muted, style = MaterialTheme.typography.bodySmall) }
        }
        Box(Modifier.size(52.dp).dragHandle(reorder, key).semantics { contentDescription = handleLabel }, contentAlignment = Alignment.Center) {
            Icon(Icons.Outlined.DragHandle, null, Modifier.size(24.dp), tint = if (dragging) ur.text else ur.muted)
        }
    }
}

/** How many are selected, Clear, and Move to group. */
@Composable
private fun SelectionBar(count: Int, clear: () -> Unit, move: () -> Unit) {
    Column(Modifier.fillMaxWidth().background(ur.surface)) {
        Hairline()
        Row(Modifier.fillMaxWidth().padding(start = Gutter, end = Gutter, top = 10.dp, bottom = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(countText(R.plurals.arrange_selected, count), Modifier.weight(1f), color = ur.text, fontWeight = FontWeight.SemiBold)
            TextButton(clear) { Text(stringResource(R.string.arrange_clear), color = ur.text2) }
            PrimaryButton(stringResource(R.string.move_to_group), move, icon = Icons.AutoMirrored.Outlined.DriveFileMove)
        }
    }
}

/**
 * Where to move one or more categories: the groups, the one they're in checked, and New group.
 * The category sheet's own Move to group also offers the whole arrangement, with [arrange].
 */
@Composable
internal fun MoveToGroupSheet(title: String, groups: List<Pair<String, Int>>, current: String?, pick: (String) -> Unit, newGroup: () -> Unit,
                              arrange: (() -> Unit)? = null, close: () -> Unit) {
    UrSheet(close) {
        SheetHeader(title, close, null, null, cancelFirst = true)
        LazyColumn(Modifier.fillMaxWidth().heightIn(max = screenHeight() * .75f).testTag("move-to-group"),
            contentPadding = PaddingValues(start = 18.dp, end = 18.dp, bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            item {
                ListCard {
                    groups.forEachIndexed { index, (name, count) ->
                        ListRow(name, subtitle = if (count == 0) stringResource(R.string.arrange_no_categories) else countText(R.plurals.arrange_category_count, count),
                            onClick = { if (name == current) close() else pick(name) }, chevron = false, divider = index < groups.lastIndex,
                            trailing = if (name == current) ({ Icon(Icons.Outlined.Check, stringResource(R.string.move_to_group_current), tint = ur.accent) }) else null)
                    }
                }
            }
            item {
                ListCard { ListRow(stringResource(R.string.group_new_ellipsis), icon = Icons.Outlined.CreateNewFolder, titleColor = ur.accent, onClick = newGroup, chevron = false) }
            }
            if (arrange != null) item {
                TextButton(arrange, Modifier.fillMaxWidth()) {
                    Icon(Icons.Outlined.SwapVert, null, Modifier.size(20.dp), tint = ur.accent); Spacer(Modifier.width(6.dp))
                    Text(stringResource(R.string.arrange_all), color = ur.accent, fontWeight = FontWeight.SemiBold)
                }
            }
        }
    }
}

/** A new group's name, refused while it's blank, another group has it, or it's the hidden categories' heading. */
@Composable
internal fun GroupNameDialog(existing: List<String>, close: () -> Unit, done: (String) -> Unit) {
    var name by remember { mutableStateOf("") }
    val taken = name.trim() in existing
    val reserved = reservedGroupName(name)
    FormDialog(stringResource(R.string.group_new), close, confirm = stringResource(R.string.common_add), onConfirm = { done(name.trim()) }, enabled = name.isNotBlank() && !taken && !reserved) {
        Field(name, { name = it }, stringResource(R.string.group_name))
        if (taken) FormError(stringResource(R.string.group_name_taken, name.trim()))
        else if (reserved) FormError(stringResource(R.string.group_name_reserved, name.trim()))
    }
}

// ---------- Dragging rows of a lazy list ----------

/**
 * Dragging a row of a lazy list to a new place: the row follows the finger, a neighbour makes way
 * once the row's middle is over it, and the list scrolls while the row is held near an edge. [move]
 * takes the dragged row's key and the passed row's and says whether it went there.
 */
@Stable
internal class ReorderState(private val list: LazyListState, private val scope: CoroutineScope, private val edge: Float, private val step: Float) {
    internal var move: (Any, Any) -> Boolean = { _, _ -> false }
    internal var feedback: (HapticFeedbackType) -> Unit = {}
    var dragging by mutableStateOf<Any?>(null)
        private set
    /** The row just let go of, easing from where it was dropped into its place. */
    var settling by mutableStateOf<Any?>(null)
        private set
    internal val settle = Animatable(0f)
    private var travelled by mutableFloatStateOf(0f)
    private var startOffset = 0
    private var scrolling: Job? = null
    // After a move the row is laid out at its new place a frame later; until then it isn't moved again.
    private var awaiting: Int? = null
    private var tapTaken = false

    private fun info(key: Any?) = key?.let { k -> list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == k } }

    /** How far the dragged row is drawn from where the list lays it out. */
    val offset: Float get() = info(dragging)?.let { startOffset + travelled - it.offset } ?: 0f

    fun start(key: Any): Boolean {
        val item = info(key) ?: return false
        dragging = key; travelled = 0f; startOffset = item.offset; awaiting = null; tapTaken = true
        feedback(HapticFeedbackType.LongPress)
        scrolling?.cancel()
        scrolling = scope.launch { while (isActive) { withFrameNanos {}; autoscroll() } }
        return true
    }

    fun drag(dy: Float) { if (dragging != null) { travelled += dy; follow() } }

    fun end() {
        val key = dragging ?: return
        val from = offset
        dragging = null; travelled = 0f; awaiting = null; tapTaken = false
        scrolling?.cancel(); scrolling = null
        settling = key
        scope.launch {
            settle.snapTo(from)
            settle.animateTo(0f, spring(stiffness = Spring.StiffnessMediumLow, visibilityThreshold = 1f))
            if (settling == key) settling = null
        }
    }

    /** Whether a click ends a long press that picked the row up, and so isn't a tap (the row's click runs before the drag ends). */
    fun takeTap(): Boolean = tapTaken.also { tapTaken = false }

    private fun follow() {
        val item = info(dragging) ?: return
        if (awaiting != null && item.index != awaiting) return
        awaiting = null
        val middle = item.offset + offset + item.size / 2f
        val target = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key != item.key && middle >= it.offset && middle <= it.offset + it.size } ?: return
        // A row moved at the top keeps the list where it is, rather than the list following it.
        if (item.index == list.firstVisibleItemIndex || target.index == list.firstVisibleItemIndex)
            list.requestScrollToItem(list.firstVisibleItemIndex, list.firstVisibleItemScrollOffset)
        if (move(item.key, target.key)) { awaiting = target.index; feedback(HapticFeedbackType.SegmentTick) }
    }

    private suspend fun autoscroll() {
        val item = info(dragging) ?: return
        val top = item.offset + offset
        val bottom = top + item.size
        val layout = list.layoutInfo
        val speed = when {
            bottom > layout.viewportEndOffset - edge -> ((bottom - layout.viewportEndOffset + edge) / edge).coerceAtMost(1.5f)
            top < layout.viewportStartOffset + edge -> -((layout.viewportStartOffset + edge - top) / edge).coerceAtMost(1.5f)
            else -> 0f
        }
        if (speed != 0f && list.scrollBy(speed * step) != 0f) follow()
    }
}

@Composable
internal fun rememberReorderState(list: LazyListState, move: (Any, Any) -> Boolean): ReorderState {
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val haptics = LocalHapticFeedback.current
    val state = remember(list) { with(density) { ReorderState(list, scope, edge = 64.dp.toPx(), step = 14.dp.toPx()) } }
    state.move = move
    state.feedback = { haptics.performHapticFeedback(it) }
    return state
}

/** A line of a reorderable list: drawn where the finger has it while dragged, easing into its place once dropped, and sliding as others pass it. */
@Composable
internal fun LazyItemScope.ReorderableLine(state: ReorderState, key: Any, content: @Composable (dragging: Boolean) -> Unit) {
    val dragging = state.dragging == key
    val modifier = when {
        dragging -> Modifier.zIndex(1f).graphicsLayer { translationY = state.offset }
        state.settling == key -> Modifier.zIndex(1f).graphicsLayer { translationY = state.settle.value }
        else -> Modifier.animateItem(fadeInSpec = null, fadeOutSpec = null)
    }
    Box(modifier) { content(dragging) }
}

/**
 * Follows a pointer in the window's coordinates, so the row moving under the finger doesn't count
 * as the finger moving.
 */
private suspend fun AwaitPointerEventScope.track(state: ReorderState, id: PointerId, from: Offset, coordinates: () -> LayoutCoordinates?) {
    var last = coordinates()?.takeIf { it.isAttached }?.localToRoot(from)?.y ?: return state.end()
    // However the gesture ends (lifted, or taken by the system), the row is let go of.
    try {
        drag(id) { change ->
            val now = coordinates()?.takeIf { it.isAttached }?.localToRoot(change.position)?.y ?: return@drag
            state.drag(now - last)
            last = now
            change.consume()
        }
    } finally {
        state.end()
    }
}

/** A handle: dragging it moves its row straight away. */
private fun Modifier.dragHandle(state: ReorderState, key: Any): Modifier = composed {
    var coordinates by remember { mutableStateOf<LayoutCoordinates?>(null) }
    onGloballyPositioned { coordinates = it }.pointerInput(state, key) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false)
            down.consume()
            // The row catches up with the finger's first move past the slop on the first drag.
            val slop = awaitTouchSlopOrCancellation(down.id) { change, _ -> change.consume() } ?: return@awaitEachGesture
            if (state.start(key)) track(state, slop.id, down.position) { coordinates }
        }
    }
}

/** The whole row: held, then dragged, it moves too, as lists do on Android. */
private fun Modifier.dragAfterLongPress(state: ReorderState, key: Any): Modifier = composed {
    var coordinates by remember { mutableStateOf<LayoutCoordinates?>(null) }
    onGloballyPositioned { coordinates = it }.pointerInput(state, key) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false)
            val held = awaitLongPressOrCancellation(down.id) ?: return@awaitEachGesture
            if (state.start(key)) track(state, held.id, held.position) { coordinates }
        }
    }
}
