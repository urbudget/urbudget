package app.urbudget.nativeapp.ui

import android.os.Build
import android.os.SystemClock
import android.view.accessibility.AccessibilityManager
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.Undo
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.isSpecified
import androidx.compose.ui.graphics.BlurEffect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.node.DrawModifierNode
import androidx.compose.ui.node.GlobalPositionAwareModifierNode
import androidx.compose.ui.node.ModifierNodeElement
import androidx.compose.ui.node.invalidateDraw
import androidx.compose.ui.node.requireGraphicsContext
import androidx.compose.ui.platform.InspectorInfo
import androidx.compose.ui.platform.LocalAccessibilityManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.toIntSize
import app.urbudget.nativeapp.R
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.ln
import kotlin.math.max
import kotlin.math.min

/** Something a message offers: Undo ([undo], shown with its arrow), an action in Undo's place, or more on a line of its own. */
internal class ToastAction(val label: String, val undo: Boolean = false, val run: () -> Unit)

/**
 * A short message over the page. [lastChange] marks an Undo that takes back the budget's last
 * change, which a newer change's message takes over.
 */
@Immutable
internal data class Toast(val id: Long, val message: String, val action: ToastAction?, val offer: ToastAction?, val lastChange: Boolean) {
    /** How long it stays: an offer longest, as the desktop's do; one with Undo long enough to reach it. */
    val lifetime: Long get() = when {
        offer != null || (action != null && !action.undo) -> 10_000L
        action != null -> 8_000L
        else -> 4_000L
    }
}

/** The messages showing, oldest first: a few stand at once, the newest in front (ToastHost). */
@Stable
internal class Toasts {
    val shown = mutableStateListOf<Toast>()
    private var next = 0L

    /** How tall the messages stand, or nothing: the add button rises above them. */
    var height by mutableStateOf(0.dp)
        internal set

    fun show(message: String, action: ToastAction? = null, offer: ToastAction? = null, lastChange: Boolean = false) {
        // The same words again replace the ones showing rather than stand twice.
        shown.removeAll { it.message == message }
        // Undo takes back the budget's last change, so once a newer change offers it, an older
        // message's Undo would take back the wrong one.
        if (lastChange) for (index in shown.indices) if (shown[index].lastChange) shown[index] = shown[index].copy(action = null, lastChange = false)
        shown += Toast(++next, message, action, offer, lastChange)
        while (shown.size > MOST) shown.removeAt(0)
    }

    fun dismiss(id: Long) {
        shown.removeAll { it.id == id }
    }

    /** Takes away a message that's no longer so, such as "Amounts are hidden" once they show again. */
    fun withdraw(message: String) {
        shown.removeAll { it.message == message }
    }

    companion object {
        /** A fourth puts the oldest away. */
        const val MOST = 3
    }
}

/** The app's messages, for a page that says something with an action of its own (closing an account, with Undo). */
internal val LocalToasts = staticCompositionLocalOf<Toasts?> { null }

/**
 * What the messages blur behind them: the page, drawn into a layer of its own as well as on
 * screen (see [toastBackdrop]), as the glass tops draw theirs (Glass.kt).
 */
@Stable
internal class ToastBackdrop(internal val layer: GraphicsLayer) {
    /** Where the page lies in the window. */
    internal var origin = Offset.Zero
}

@Composable
internal fun rememberToastBackdrop(): ToastBackdrop {
    val layer = rememberGraphicsLayer()
    return remember(layer) { ToastBackdrop(layer) }
}

/** Draws this page into [backdrop] too, for the messages over it to blur. */
internal fun Modifier.toastBackdrop(backdrop: ToastBackdrop): Modifier = this
    .onGloballyPositioned { backdrop.origin = it.positionInRoot() }
    .drawWithContent {
        backdrop.layer.record { this@drawWithContent.drawContent() }
        drawLayer(backdrop.layer)
    }

/** One message as laid out: kept while it fades out after it's gone from [Toasts.shown]. */
private class Shown(toast: Toast) {
    var toast by mutableStateOf(toast)
    val visible = MutableTransitionState(false).apply { targetState = true }
    /** Where it stood when it went, so it fades out there. */
    var rise = 0.dp
    var scale = 1f
}

private val Gap = 8.dp
private val Peek = 9.dp
private val Guess = 52.dp

/**
 * The messages over the page: the newest in front at the foot of [modifier]'s place, and up to two
 * before it tucked behind until a tap fans them out. Each goes by itself after a while; a swipe to
 * the side puts one away, a swipe down all of them. With [backdrop] their glass blurs the page.
 */
@Composable
internal fun ToastHost(toasts: Toasts, modifier: Modifier = Modifier, backdrop: ToastBackdrop? = null) {
    val talkBack = touchExploring()
    val density = LocalDensity.current
    val scope = rememberCoroutineScope()
    var fanned by remember { mutableStateOf(false) }
    var touches by remember { mutableIntStateOf(0) }
    val heights = remember { mutableStateMapOf<Long, Dp>() }
    val lowered = remember { mutableFloatStateOf(0f) }
    val laid = remember { mutableStateListOf<Shown>() }
    val live = toasts.shown
    val open = live.size > 1 && (fanned || talkBack)

    fun height(id: Long) = heights[id] ?: Guess
    val frontHeight = live.lastOrNull()?.let { height(it.id) } ?: Guess
    val stack = when {
        live.isEmpty() -> 0.dp
        open -> live.fold(0.dp) { sum, it -> sum + height(it.id) } + Gap * (live.size - 1)
        else -> frontHeight + Peek * min(live.size - 1, 2)
    }
    SideEffect { toasts.height = stack }

    // New messages come in; gone ones fade out where they stood.
    // Keyed on the messages themselves, not their ids alone: one whose Undo is taken off (its
    // change is no longer the last) is drawn again without it.
    LaunchedEffect(live.toList()) {
        live.forEach { toast -> laid.firstOrNull { it.toast.id == toast.id }?.let { it.toast = toast } ?: laid.add(Shown(toast)) }
        laid.forEach { shown -> if (live.none { it.id == shown.toast.id }) shown.visible.targetState = false }
        heights.keys.retainAll(laid.map { it.toast.id }.toSet())
        if (live.size < 2) fanned = false
    }
    // Fanned out, they wait while in use and fold back once left alone.
    LaunchedEffect(fanned, touches) {
        if (fanned) { delay(6_000); fanned = false }
    }

    Box(modifier.fillMaxWidth().height(stack), contentAlignment = Alignment.BottomCenter) {
        laid.forEach { shown ->
            key(shown.toast.id) {
                val index = live.indexOfFirst { it.id == shown.toast.id }
                val depth = if (index < 0) -1 else live.size - 1 - index
                if (depth >= 0) {
                    // Fanned out each stands above the newer ones; tucked, a strip of each shows above the front.
                    shown.rise = if (open) live.takeLast(depth).fold(0.dp) { sum, it -> sum + height(it.id) } + Gap * depth
                        else Peek * min(depth, 2)
                    shown.scale = if (open || depth == 0) 1f else 1f - 0.05f * depth
                }
                val rise by animateDpAsState(shown.rise, spring(dampingRatio = 0.82f, stiffness = Spring.StiffnessMediumLow), label = "rise")
                val scale by animateFloatAsState(shown.scale, spring(dampingRatio = 0.82f, stiffness = Spring.StiffnessMediumLow), label = "scale")
                AnimatedVisibility(shown.visible, Modifier.graphicsLayer {
                        translationY = -rise.toPx()
                        scaleX = scale; scaleY = scale
                        transformOrigin = androidx.compose.ui.graphics.TransformOrigin(0.5f, 0f)
                    },
                    enter = slideInVertically(spring(dampingRatio = 0.8f, stiffness = Spring.StiffnessMediumLow)) { it / 3 } +
                        scaleIn(spring(dampingRatio = 0.8f, stiffness = Spring.StiffnessMediumLow), initialScale = 0.9f) + fadeIn(tween(180)),
                    exit = scaleOut(tween(180), targetScale = 0.92f) + fadeOut(tween(160))) {
                    ToastCard(shown.toast, toasts, tucked = depth > 0 && !open, depth = max(depth, 0), tuckedHeight = frontHeight, front = depth == 0,
                        paused = fanned && live.size > 1, backdrop = backdrop, lowered = lowered,
                        measured = { heights[shown.toast.id] = it },
                        tapped = {
                            touches++
                            if (toasts.shown.size > 1) fanned = !fanned
                        },
                        touched = { touches++ },
                        dismissAll = {
                            // A swipe down puts them all away: they go on down out of sight, then leave.
                            val gone = toasts.shown.map { it.id }.toSet()
                            scope.launch {
                                animate(lowered.floatValue, with(density) { (stack + 120.dp).toPx() }, animationSpec = tween(200)) { value, _ -> lowered.floatValue = value }
                                laid.removeAll { it.toast.id in gone }
                                toasts.shown.removeAll { it.id in gone }
                                fanned = false
                                lowered.floatValue = 0f
                            }
                        })
                }
                // Once it has faded out, it goes.
                LaunchedEffect(shown.visible.isIdle, shown.visible.currentState) {
                    if (shown.visible.isIdle && !shown.visible.currentState && !shown.visible.targetState) laid.remove(shown)
                }
            }
        }
    }
}

@Composable
private fun ToastCard(toast: Toast, toasts: Toasts, tucked: Boolean, depth: Int, tuckedHeight: Dp, front: Boolean, paused: Boolean,
                      backdrop: ToastBackdrop?, lowered: androidx.compose.runtime.MutableFloatState, measured: (Dp) -> Unit,
                      tapped: () -> Unit, touched: () -> Unit, dismissAll: () -> Unit) {
    val density = LocalDensity.current
    val haptics = LocalHapticFeedback.current
    val scope = rememberCoroutineScope()
    var sideways by remember { mutableFloatStateOf(0f) }
    var dragging by remember { mutableStateOf(false) }
    var leaving by remember { mutableStateOf(false) }
    fun dismiss() {
        leaving = true
        toasts.dismiss(toast.id)
    }

    // Its time runs while it's left alone, and a message that comes to the front gets a moment to be read there.
    val accessibility = LocalAccessibilityManager.current
    var left by remember {
        mutableLongStateOf(accessibility?.calculateRecommendedTimeoutMillis(toast.lifetime, containsIcons = toast.action?.undo == true,
            containsText = true, containsControls = toast.action != null || toast.offer != null) ?: toast.lifetime)
    }
    val running = !paused && !dragging && !leaving
    LaunchedEffect(running, front) {
        if (front) left = max(left, 2_500L)
        if (!running) return@LaunchedEffect
        val start = SystemClock.uptimeMillis()
        try {
            delay(left)
            left = 0
            dismiss()
        } finally {
            if (left > 0) left = max(0L, left - (SystemClock.uptimeMillis() - start))
        }
    }

    val shape = RoundedCornerShape(Radius)
    val natural = remember { mutableStateOf<Dp?>(null) }
    val known = natural.value
    val height = if (known == null) null else animateDpAsState(if (tucked) tuckedHeight else known, spring(dampingRatio = 0.85f, stiffness = Spring.StiffnessMediumLow), label = "height").value
    val content by animateFloatAsState(if (tucked) 0f else 1f, tween(160), label = "content")
    // Each one tucked further back is a shade deeper, so the stack reads as one on a light page too.
    val dim by animateFloatAsState(if (tucked) depth * (if (ur.dark) 0.16f else 0.05f) else 0f, tween(200), label = "dim")
    val dismissLabel = stringResource(R.string.common_close)
    val blurs = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
    val sideReach = with(density) { 110.dp.toPx() }
    val downReach = with(density) { 44.dp.toPx() }

    Box(Modifier.fillMaxWidth()
        .then(if (height != null) Modifier.height(height) else Modifier)
        .testTag("toast")
        .then(if (tucked) Modifier.clearAndSetSemantics { } else Modifier.semantics {
            liveRegion = LiveRegionMode.Polite
            customActions = listOf(CustomAccessibilityAction(dismissLabel) { dismiss(); true })
        })
        // A drag across puts this one away; down, all of them. The card moves inside, so the
        // finger's place is measured against where the card stands at rest.
        .pointerInput(tucked) {
            if (tucked) return@pointerInput
            val tracker = VelocityTracker()
            var axis = 0
            var across = 0f
            var down = 0f
            var past = false
            detectDragGestures(
                onDragStart = { axis = 0; across = 0f; down = 0f; past = false; tracker.resetTracking(); dragging = true; touched() },
                onDragCancel = {
                    dragging = false
                    scope.launch { animate(sideways, 0f, animationSpec = spring(dampingRatio = 0.7f)) { value, _ -> sideways = value } }
                    scope.launch { animate(lowered.floatValue, 0f, animationSpec = spring(dampingRatio = 0.7f)) { value, _ -> lowered.floatValue = value } }
                },
                onDragEnd = {
                    dragging = false
                    val speed = tracker.calculateVelocity()
                    if (axis == 1) {
                        if (abs(across) > sideReach || abs(speed.x) > 1_400f) {
                            val side = if (across + speed.x * 0.1f < 0) -1f else 1f
                            leaving = true
                            scope.launch {
                                animate(sideways, side * size.width * 1.3f, animationSpec = tween(200)) { value, _ -> sideways = value }
                                dismiss()
                            }
                        } else scope.launch { animate(sideways, 0f, animationSpec = spring(dampingRatio = 0.65f)) { value, _ -> sideways = value } }
                    } else if (axis == 2 && (down > downReach || speed.y > 1_200f)) {
                        dismissAll()
                    } else {
                        scope.launch { animate(lowered.floatValue, 0f, animationSpec = spring(dampingRatio = 0.65f)) { value, _ -> lowered.floatValue = value } }
                    }
                },
            ) { change, amount ->
                change.consume()
                across += amount.x
                down += amount.y
                tracker.addPosition(change.uptimeMillis, Offset(across, down))
                if (axis == 0) axis = if (abs(across) > abs(down)) 1 else 2
                val beyond = if (axis == 1) {
                    sideways = across
                    abs(across) > sideReach
                } else {
                    // Down follows the finger; up gives a little and no more.
                    lowered.floatValue = if (down > 0) down else -with(density) { 12.dp.toPx() } * ln(1f + -down / with(density) { 24.dp.toPx() })
                    down > downReach
                }
                if (beyond && !past) haptics.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate)
                past = beyond
            }
        }
        // A tap fans the messages out, or folds them back.
        .pointerInput(Unit) { detectTapGestures { tapped() } }
        .graphicsLayer {
            translationX = sideways
            translationY = lowered.floatValue
            alpha = 1f - min(abs(sideways) / (size.width * 0.9f), 0.85f) - min(max(lowered.floatValue, 0f) / 600f, 0.6f)
        }
        // A soft shadow on a light page; on a dark one it wouldn't show, and the glass's edge stands in for it.
        .then(if (ur.dark) Modifier else Modifier.shadow(14.dp, shape, ambientColor = Color(0x2E000000), spotColor = Color(0x33000000)))
        .then(ToastGlass(backdrop.takeIf { blurs }, base = ur.bg,
            tint = if (ur.dark) ur.surface2.copy(alpha = if (blurs) 0.58f else 0.95f) else Color.White.copy(alpha = if (blurs) 0.55f else 0.95f),
            edge = if (ur.dark) Color.White.copy(alpha = 0.12f) else Color.White.copy(alpha = 0.75f), dim = dim))
    ) {
        Column(Modifier.wrapContentHeight(Alignment.Top, unbounded = true)
            .onSizeChanged { size -> with(density) { size.height.toDp() }.let { natural.value = it; measured(it) } }
            .graphicsLayer { alpha = content }
            .padding(start = 18.dp, end = if (toast.action != null) 6.dp else 18.dp, top = 2.dp, bottom = 2.dp)
            .heightIn(min = 48.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(toast.message, Modifier.weight(1f).padding(top = 14.dp, bottom = if (toast.offer != null) 6.dp else 14.dp).spokenAmounts(toast.message),
                    color = ur.text, fontSize = 15.sp, lineHeight = 20.sp, fontWeight = FontWeight.Medium, maxLines = 5, overflow = TextOverflow.Ellipsis)
                toast.action?.let { action ->
                    Spacer(Modifier.width(10.dp))
                    ToastPill(action) { dismiss(); action.run() }
                }
            }
            // Something more the message offers, on a line of its own: its words are longer than there's room for beside Undo.
            toast.offer?.let { offer -> ToastPill(offer, Modifier.padding(bottom = 2.dp)) { dismiss(); offer.run() } }
        }
    }
}

private val Radius = 26.dp

/** A message's button: its label in the accent on a tint of it, with the arrow for Undo. */
@Composable
private fun ToastPill(action: ToastAction, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Row(modifier.minimumInteractiveComponentSize().clip(CircleShape).background(ur.accent.copy(alpha = if (ur.dark) 0.22f else 0.13f))
        .clickable(role = Role.Button, onClick = onClick).padding(horizontal = 14.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.Center) {
        if (action.undo) {
            Icon(Icons.AutoMirrored.Outlined.Undo, null, Modifier.size(17.dp), tint = ur.accent)
            Spacer(Modifier.width(6.dp))
        }
        Text(action.label, color = ur.accent, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 2)
    }
}

/** Whether TalkBack (or another screen reader that explores by touch) is on: the messages then stand fanned out. */
@Composable
private fun touchExploring(): Boolean {
    val context = LocalContext.current
    val manager = remember(context) { context.getSystemService(AccessibilityManager::class.java) }
    var on by remember { mutableStateOf(manager?.isTouchExplorationEnabled == true) }
    DisposableEffect(manager) {
        val listener = AccessibilityManager.TouchExplorationStateChangeListener { on = it }
        manager?.addTouchExplorationStateChangeListener(listener)
        onDispose { manager?.removeTouchExplorationStateChangeListener(listener) }
    }
    return on
}

/**
 * A message's glass: the page behind it blurred (from Android 12; [backdrop] is null before),
 * under a light tint and a bright hairline; [dim] shades one tucked behind another.
 */
private data class ToastGlass(val backdrop: ToastBackdrop?, val base: Color, val tint: Color, val edge: Color, val dim: Float) :
    ModifierNodeElement<ToastGlassNode>() {
    override fun create() = ToastGlassNode(backdrop, base, tint, edge, dim)
    override fun update(node: ToastGlassNode) {
        node.backdrop = backdrop; node.base = base; node.tint = tint; node.edge = edge; node.dim = dim
        node.invalidateDraw()
    }
    override fun InspectorInfo.inspectableProperties() { name = "toastGlass" }
}

private class ToastGlassNode(var backdrop: ToastBackdrop?, var base: Color, var tint: Color, var edge: Color, var dim: Float) :
    Modifier.Node(), DrawModifierNode, GlobalPositionAwareModifierNode {
    private var frost: GraphicsLayer? = null
    private var at = Offset.Unspecified

    override fun onAttach() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) frost = requireGraphicsContext().createGraphicsLayer()
    }

    override fun onDetach() {
        frost?.let { requireGraphicsContext().releaseGraphicsLayer(it) }
        frost = null
    }

    // The blur is of what's under the card where it stands now: as it moves, it's drawn again.
    override fun onGloballyPositioned(coordinates: LayoutCoordinates) {
        val now = coordinates.positionInRoot()
        if (now != at) { at = now; invalidateDraw() }
    }

    override fun ContentDrawScope.draw() {
        val radius = min(Radius.toPx(), size.minDimension / 2)
        val outline = RoundRect(Rect(Offset.Zero, size), CornerRadius(radius))
        clipPath(Path().apply { addRoundRect(outline) }) {
            val layer = frost
            val page = backdrop
            if (layer != null && page != null && at.isSpecified) {
                val blur = 22.dp.toPx()
                layer.renderEffect = BlurEffect(blur, blur, TileMode.Clamp)
                layer.clip = true
                layer.record(size.toIntSize()) {
                    drawRect(base)
                    translate(page.origin.x - at.x, page.origin.y - at.y) { drawLayer(page.layer) }
                }
                drawLayer(layer)
            } else {
                drawRect(base)
            }
            drawRect(tint)
            if (dim > 0f) drawRect(Color.Black.copy(alpha = dim))
        }
        val line = 1.dp.toPx()
        drawRoundRect(edge, topLeft = Offset(line / 2, line / 2), size = Size(size.width - line, size.height - line),
            cornerRadius = CornerRadius(radius - line / 2), style = Stroke(line))
        drawContent()
    }
}
