package app.urbudget.nativeapp.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.selection.selectable
import kotlin.math.roundToInt
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowLeft
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.outlined.ShowChart
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.AbsoluteAlignment
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.VectorGroup
import androidx.compose.ui.graphics.vector.VectorNode
import androidx.compose.ui.graphics.vector.VectorPath
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.res.stringResource
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import kotlinx.coroutines.launch

/** The phone's side margin (the desktop's `--gutter` on phones). */
internal val Gutter = 16.dp

// The dock has its own space outside the scroll viewport. Only the floating
// add button (and a little breathing room) needs trailing space inside lists.
private val DockHeight = 66.dp
private val DockGap = 10.dp
internal val DockFootprint = DockHeight + DockGap
internal val DockRoom = 88.dp

/** The tab and transaction selection docks trade places and have the same footprint. */
internal fun Modifier.dockFrame() = navigationBarsPadding()
    .padding(start = 12.dp, end = 12.dp, bottom = DockGap).fillMaxWidth().height(DockHeight)

/** Give the scrollable and its accessibility actions the same visible bounds. */
@Composable
internal fun Modifier.aboveDock(visible: Boolean): Modifier = if (visible)
    windowInsetsPadding(WindowInsets.navigationBars.only(WindowInsetsSides.Bottom))
        .padding(bottom = DockFootprint).clipToBounds()
else this

/** The window's height, for sizing sheets and pickers. */
@Composable
internal fun screenHeight(): Dp = windowHeight()

/**
 * A line rising to the right, in either language. The app's charts run left to right in Arabic
 * too, so the auto-mirrored icon read there as a line falling (net worth, an investment account).
 */
internal val RisingChart: ImageVector by lazy { Icons.AutoMirrored.Outlined.ShowChart.unmirrored() }

/** The same icon, drawn the same way whatever the layout direction. */
private fun ImageVector.unmirrored(): ImageVector =
    ImageVector.Builder(name, defaultWidth, defaultHeight, viewportWidth, viewportHeight, tintColor, tintBlendMode, autoMirror = false)
        .apply { root.forEach { addNode(it) } }.build()

private fun ImageVector.Builder.addNode(node: VectorNode) {
    when (node) {
        is VectorPath -> addPath(node.pathData, node.pathFillType, node.name, node.fill, node.fillAlpha, node.stroke, node.strokeAlpha,
            node.strokeLineWidth, node.strokeLineCap, node.strokeLineJoin, node.strokeLineMiter, node.trimPathStart, node.trimPathEnd, node.trimPathOffset)
        is VectorGroup -> {
            addGroup(node.name, node.rotation, node.pivotX, node.pivotY, node.scaleX, node.scaleY, node.translationX, node.translationY, node.clipPathData)
            node.forEach { addNode(it) }
            clearGroup()
        }
    }
}

/**
 * Shows a short message above the tab bar; with `undo`, it offers Undo for the last change, as the
 * desktop's toasts do after moving money, quick assign, hiding or deleting.
 */
internal val LocalToast = staticCompositionLocalOf<(String, Boolean) -> Unit> { { _, _ -> } }

/** Whether content sits in a sheet, where cards are grey on the sheet's white rather than white on grey. */
internal val LocalSheet = staticCompositionLocalOf { false }

/** A card sets the fill its fields use, so a field always stands out from what it sits on. */
internal val LocalFieldFill = staticCompositionLocalOf<Color?> { null }

/** Fields are grey on white (sheets, cards) and white on the grey page. */
@Composable
internal fun fieldFill(): Color = LocalFieldFill.current ?: if (LocalSheet.current) ur.surface2 else ur.surface

/**
 * Sheets, menus and the drawer rise over a dimmed page; on the dark theme only an edge, no shadow.
 * On a large screen (an unfolded Fold) they float at the window's end instead, a phone wide, where
 * the thumb holding that side reaches them and the page stays in view beside them (FloatingSheet).
 * Half open on a table, a sheet keeps to the flat half below the fold.
 * A form's [onDismiss] is its Leave (rememberLeave), so none of these ways out loses what was typed.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun UrSheet(onDismiss: () -> Unit, holdsTour: Boolean = false, content: @Composable ColumnScope.() -> Unit) {
    if (LocalSheetPane.current) return PaneSheet(onDismiss, content)
    // Which kind is decided as it opens and kept: folding or unfolding with a sheet open resizes it
    // rather than making it again, which would lose what's open or typed inside it.
    // Beside the assistant it always floats, kept to the app's side, where a bottom sheet would span both.
    val wide = wideWindow() || LocalAppArea.current != null
    val floating = remember { wide }
    if (floating) return FloatingSheet(onDismiss, content)
    // On a table the sheet keeps below the fold: its content stops short of the hinge by the handle
    // and the navigation bar the sheet adds under it.
    val table = tableTop()
    val navigation = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val below = table?.let { windowHeight() - it - navigation - 28.dp }
    // A drag down or a tap beside it closes a form's tour inside it first (SheetBack), or asks before what's
    // typed is lost (Leave), and the sheet stays.
    val back = remember { SheetBack() }
    val leave = onDismiss as? Leave
    val latestLeave by rememberUpdatedState(leave)
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true,
        confirmValueChange = { it != SheetValue.Hidden || (back.first?.invoke() != true && latestLeave?.asks() != true) })
    // A bottom sheet's own Back closes it whatever is inside, ahead of any handler there. One that holds a
    // form's tour, or typing, takes Back itself instead, so the tour's own Back (TourOverlay) or the question
    // can come first, and otherwise goes as the sheet's own would: shrinking under the finger, then sliding away.
    val ownBack = holdsTour || leave != null
    val pull = remember { androidx.compose.animation.core.Animatable(0f) }
    val scope = rememberCoroutineScope()
    // The sheet stops below the status bar however tall its content grows.
    ModalBottomSheet(onDismiss, Modifier.windowInsetsPadding(WindowInsets.statusBars).graphicsLayer {
            if (pull.value > 0f && size.width > 0f && size.height > 0f) {
                val scale = 1f - pull.value * minOf(BackPull.toPx(), size.width) / size.width
                scaleX = scale
                scaleY = scale
                // About the sheet's foot: the sheet is drawn its offset below where it's laid out.
                transformOrigin = androidx.compose.ui.graphics.TransformOrigin(.5f, (state.requireOffset() + size.height) / size.height)
            }
        }, sheetState = state,
        shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp), containerColor = ur.surface, contentColor = ur.text,
        scrimColor = ur.scrim, tonalElevation = 0.dp,
        dragHandle = { Box(Modifier.padding(top = 8.dp, bottom = 4.dp).size(36.dp, 5.dp).clip(CircleShape).background(ur.borderStrong)) },
        properties = ModalBottomSheetProperties(shouldDismissOnBackPress = !ownBack)) {
        if (ownBack) androidx.activity.compose.PredictiveBackHandler { progress ->
            try {
                // A form that will ask doesn't move: Back isn't taking it anywhere yet.
                progress.collect { if (leave?.dirty != true) pull.snapTo(BackEasing.transform(it.progress)) }
                if (leave?.asks() != true) scope.launch { state.hide() }.invokeOnCompletion { if (!state.isVisible) onDismiss() }
            } catch (cancelled: kotlinx.coroutines.CancellationException) {
                scope.launch { pull.animateTo(0f) }
                throw cancelled
            }
        }
        FollowLanguage { CompositionLocalProvider(LocalSheet provides true, LocalSheetBack provides back) {
            Column(Modifier.fillMaxWidth().imePadding().then(if (below != null) Modifier.heightIn(max = below) else Modifier), content = content)
        } }
    }
}

/** How far a sheet draws in under a Back swipe, and how that follows the finger: the bottom sheet's own. */
private val BackPull = 48.dp
private val BackEasing = androidx.compose.animation.core.CubicBezierEasing(.1f, .1f, 0f, 1f)

/**
 * What closing a bottom sheet by a drag or a tap beside it does first while something inside it is
 * showing over its content (a form's tour): [first] closes that and says so, and the sheet stays open.
 * Sheets that float or dock have none: a tap beside them closes them, as ever.
 */
@Stable
internal class SheetBack {
    var first: (() -> Boolean)? = null
}

internal val LocalSheetBack = staticCompositionLocalOf<SheetBack?> { null }

/**
 * A sheet on a large screen: a card floating at the bottom of the window's end side, as wide as a
 * phone (the whole end side when a hinge splits the screen; the whole width less its margins once
 * folded), over a dimmed page. Tapping beside it, Back or its own Cancel closes it. It has a window of
 * its own, as a bottom sheet has, so it rises over everything, the assistant and the form included.
 */
@Composable
private fun FloatingSheet(onDismiss: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    val width = panelWidth()
    val table = tableTop()
    val shown = remember { androidx.compose.animation.core.MutableTransitionState(false).apply { targetState = true } }
    val latestDismiss by rememberUpdatedState(onDismiss)
    // What's typed is asked about before the card slides away, not after.
    val dismiss = { if ((onDismiss as? Leave)?.asks() != true) shown.targetState = false }
    LaunchedEffect(shown.isIdle, shown.currentState) {
        if (shown.isIdle && !shown.currentState && !shown.targetState) {
            // Slid away: its owner closes it. One that's still here a couple of frames on was kept open
            // (it asks first, or can't close yet), so it comes back rather than leave an invisible window
            // over the app.
            latestDismiss()
            withFrameNanos {}; withFrameNanos {}
            shown.targetState = true
        }
    }
    val closeLabel = stringResource(R.string.common_close)
    val paneLabel = stringResource(R.string.sheet_pane)
    PanelWindow(LocalAppArea.current) {
        androidx.activity.compose.BackHandler(onBack = dismiss)
        FollowLanguage {
            // One transition for the dimmed page and the card, so it's gone only once both are.
            androidx.compose.animation.AnimatedVisibility(shown, enter = androidx.compose.animation.EnterTransition.None, exit = androidx.compose.animation.ExitTransition.None) {
                Box(Modifier.fillMaxSize()) {
                    Box(Modifier.fillMaxSize()
                        .animateEnterExit(androidx.compose.animation.fadeIn(androidx.compose.animation.core.tween(180)), androidx.compose.animation.fadeOut(androidx.compose.animation.core.tween(PanelOut)))
                        .background(ur.scrim).clickable(null, null, onClickLabel = closeLabel, onClick = dismiss)
                        .semantics { contentDescription = closeLabel })
                    Column(Modifier.align(Alignment.BottomEnd).animateEnterExit(panelEnter(), panelExit())
                        .windowInsetsPadding(RailInsets).imePadding()
                        // On a table it keeps to the flat half; otherwise it may grow to the top of the window.
                        .padding(top = if (table != null) maxOf(table - topInset(), 0.dp) + PanelMargin else PanelMargin)
                        .padding(start = PanelMargin, end = PanelMargin, bottom = PanelMargin)
                        .width(width).floatingPanel(ur.surface, ur.dark, ur.border).semantics { paneTitle = paneLabel }
                        // The room a bottom sheet's handle gives its header.
                        .padding(top = 14.dp, bottom = 8.dp)) {
                        CompositionLocalProvider(LocalSheet provides true, LocalSheetBack provides null, LocalContentColor provides ur.text) { content() }
                    }
                }
            }
        }
    }
}

/**
 * A sheet docked in a page's detail pane (the budget's category beside the budget): the same card as
 * a floating sheet, filling the pane, with no dimmed page behind it, so the list beside it stays in
 * use. Back closes it. Sheets it opens float as usual.
 */
@Composable
private fun PaneSheet(onDismiss: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    val paneLabel = stringResource(R.string.sheet_pane)
    androidx.activity.compose.BackHandler(onBack = onDismiss)
    val shown = remember { androidx.compose.animation.core.MutableTransitionState(false).apply { targetState = true } }
    androidx.compose.animation.AnimatedVisibility(shown, enter = panelEnter()) {
        Column(Modifier.fillMaxSize().windowInsetsPadding(RailInsets.only(WindowInsetsSides.Vertical + WindowInsetsSides.End))
            .padding(top = 8.dp, end = PanelMargin, bottom = PanelMargin)
            .floatingPanel(ur.surface, ur.dark, ur.border).semantics { paneTitle = paneLabel }.imePadding().padding(top = 14.dp, bottom = 8.dp)) {
            CompositionLocalProvider(LocalSheet provides true, LocalSheetPane provides false, LocalSheetFills provides true, LocalSheetBack provides null,
                LocalContentColor provides ur.text) { content() }
        }
    }
}

/**
 * A floating panel's window: the whole screen, undimmed and unanimated (the panel brings its own),
 * making room for the keyboard. It closes only when [content] says so (its Back handler, a tap
 * beside the panel), so a sheet can slide away before it goes. Given the app's [area] beside the
 * assistant, the window covers only that side, and touches beyond it reach the assistant.
 */
@Composable
private fun PanelWindow(area: Dp? = null, content: @Composable () -> Unit) {
    val ltr = androidx.compose.ui.platform.LocalLayoutDirection.current == androidx.compose.ui.unit.LayoutDirection.Ltr
    val areaPx = area?.let { with(androidx.compose.ui.platform.LocalDensity.current) { it.roundToPx() } }
    androidx.compose.ui.window.Dialog({}, androidx.compose.ui.window.DialogProperties(dismissOnBackPress = false, dismissOnClickOutside = false,
        usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        val window = (androidx.compose.ui.platform.LocalView.current.parent as? androidx.compose.ui.window.DialogWindowProvider)?.window
        SideEffect {
            window?.setDimAmount(0f)
            window?.setWindowAnimations(0)
            @Suppress("DEPRECATION") window?.setSoftInputMode(android.view.WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)
            if (window != null && areaPx != null) {
                window.setLayout(areaPx, android.view.ViewGroup.LayoutParams.MATCH_PARENT)
                window.setGravity(android.view.Gravity.TOP or if (ltr) android.view.Gravity.LEFT else android.view.Gravity.RIGHT)
                window.addFlags(android.view.WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL or android.view.WindowManager.LayoutParams.FLAG_WATCH_OUTSIDE_TOUCH)
                if (window.callback !is SharedScreenFocus) window.callback = SharedScreenFocus(window, window.callback)
            }
        }
        content()
    }
}

/**
 * Typing follows the finger between the two screens: a touch on the assistant's side lets go of the
 * keyboard so the assistant can take it (and the sheet stays behind the keyboard rather than over
 * it), and a touch back on the sheet takes it again.
 */
private class SharedScreenFocus(private val window: android.view.Window, private val inner: android.view.Window.Callback) : android.view.Window.Callback by inner {
    private val away = android.view.WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or android.view.WindowManager.LayoutParams.FLAG_ALT_FOCUSABLE_IM
    override fun dispatchTouchEvent(event: android.view.MotionEvent): Boolean {
        when (event.actionMasked) {
            android.view.MotionEvent.ACTION_OUTSIDE -> window.addFlags(away)
            android.view.MotionEvent.ACTION_DOWN -> window.clearFlags(away)
        }
        return inner.dispatchTouchEvent(event)
    }
}

/** The status bar's height, or a cutout's at the top: what a panel's top padding already covers. */
@Composable
private fun topInset(): Dp = RailInsets.only(WindowInsetsSides.Top).asPaddingValues().calculateTopPadding()

/**
 * A panel floating over the page: rounded, its own [fill], a shadow (an edge on the dark theme), and
 * taps on it stay on it rather than reaching the dimmed page behind.
 */
internal fun Modifier.floatingPanel(fill: Color, dark: Boolean, edge: Color): Modifier {
    val shape = RoundedCornerShape(28.dp)
    return this.floating(shape, dark, edge).clip(shape).background(fill)
        .then(if (dark) Modifier.border(1.dp, edge, shape) else Modifier)
        .holdsTaps()
}

/**
 * Keeps taps on a panel or a cover from reaching what's behind it. Not an empty `clickable`: that makes
 * one button of everything inside, so a screen reader reads a whole sheet's words as one lump and offers
 * a tap that does nothing, and Tab stops on it. A cover in the page's own window is named a [pane], which
 * is what hides the page under it from the reader, and says it has opened.
 */
internal fun Modifier.holdsTaps(pane: String? = null): Modifier =
    semantics { isTraversalGroup = true; if (pane != null) paneTitle = pane }.pointerInput(Unit) { detectTapGestures { } }

/**
 * The transaction form on a large screen when it isn't beside the register: a panel floating at the
 * window's end, full height, over the dimmed page (the end side, when a hinge splits the screen).
 * Opened by the app itself it's a layer of the main window; opened from deep inside a page (a
 * schedule, a bank text) it has a window of its own, so it still covers the whole app. Tapping the
 * page doesn't close it, so what's typed isn't lost to a stray touch.
 */
@Composable
internal fun SidePanel(onDismiss: () -> Unit, ownWindow: Boolean, content: @Composable () -> Unit) {
    if (ownWindow) PanelWindow {
        androidx.activity.compose.BackHandler(onBack = onDismiss)
        FollowLanguage { SidePanelBody(content) }
    } else {
        androidx.activity.compose.BackHandler(onBack = onDismiss)
        SidePanelBody(content)
    }
}

@Composable
private fun SidePanelBody(content: @Composable () -> Unit) {
    val width = panelWidth(max = 480.dp)
    val shown = remember { androidx.compose.animation.core.MutableTransitionState(false).apply { targetState = true } }
    androidx.compose.animation.AnimatedVisibility(shown, enter = androidx.compose.animation.EnterTransition.None, exit = androidx.compose.animation.ExitTransition.None) {
        Box(Modifier.fillMaxSize().holdsTaps(stringResource(R.string.sheet_pane))) {
            Box(Modifier.fillMaxSize().animateEnterExit(androidx.compose.animation.fadeIn(androidx.compose.animation.core.tween(180)), androidx.compose.animation.ExitTransition.None)
                .background(ur.scrim))
            // Inside the bars, so the form's own bar padding has nothing left to add; the keyboard's it still takes.
            Box(Modifier.align(Alignment.CenterEnd).animateEnterExit(panelEnter(), androidx.compose.animation.ExitTransition.None)
                .windowInsetsPadding(RailInsets).padding(PanelMargin).width(width).fillMaxHeight().floatingPanel(ur.bg, ur.dark, ur.border)) {
                content()
            }
        }
    }
}

/** Cancel, the title, and the sheet's action, as a phone's sheets put them; a form with a tour has its ? ([help]) beside the title. */
@Composable
internal fun SheetHeader(title: String, onCancel: (() -> Unit)?, confirm: String?, onConfirm: (() -> Unit)?, enabled: Boolean = true,
                         onBack: (() -> Unit)? = null, cancelFirst: Boolean = false, help: FormTour? = null) {
    // The title stays centred, 96 dp clear of the edges for the header's buttons (a header with none: 10,
    // or a ?'s room with a tour). A title longer than that takes a second line. Buttons wider than that, as
    // large text makes them, keep their own width clear, and a title with no room left between goes under them.
    val buttons = onBack != null || onCancel != null || (confirm != null && onConfirm != null)
    val clear = if (buttons) 96.dp else if (help != null) 52.dp else 10.dp
    androidx.compose.ui.layout.Layout(contents = listOf<@Composable () -> Unit>({
        when {
            onBack != null -> IconButton(onBack) { Icon(Icons.AutoMirrored.Outlined.KeyboardArrowLeft, stringResource(R.string.common_back), tint = ur.accent) }
            onCancel != null && (confirm != null || cancelFirst) -> TextButton(onCancel) { Text(stringResource(R.string.common_cancel), color = ur.accent, fontWeight = FontWeight.Normal) }
        }
    }, {
        Text(Money.own(title), Modifier.spokenAmounts(title), style = MaterialTheme.typography.titleMedium, color = ur.text, maxLines = 2, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center)
    }, { if (help != null) FormHelpButton(help) }, {
        if (confirm != null && onConfirm != null) TextButton(onConfirm, enabled = enabled) {
            Text(confirm, Modifier.spokenAmounts(confirm), color = if (enabled) ur.accent else ur.muted, fontWeight = FontWeight.Bold)
        } else if (onCancel != null && !cancelFirst) TextButton(onCancel) { Text(stringResource(R.string.common_done), color = ur.accent, fontWeight = FontWeight.Bold) }
    }), modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = 6.dp)) { (starts, titles, helps, ends), constraints ->
        val width = constraints.maxWidth
        val loose = androidx.compose.ui.unit.Constraints(maxWidth = width)
        val start = starts.firstOrNull()?.measure(loose)
        val end = ends.firstOrNull()?.measure(loose)
        val ask = helps.firstOrNull()?.measure(loose)
        val widest = maxOf(start?.width ?: 0, end?.width ?: 0)
        val between = (width - 2 * maxOf(clear.roundToPx(), widest)).coerceAtLeast(0)
        val label = titles.first()
        // Two lines hold a little less than twice the width: a word that doesn't fit the first goes whole to the second.
        val under = widest > clear.roundToPx() && (label.minIntrinsicWidth(Int.MAX_VALUE) > between || label.maxIntrinsicWidth(Int.MAX_VALUE) > between * 1.7f)
        val side = if (under) (if (help != null) 52.dp else 10.dp).roundToPx() else 0
        val shown = label.measure(androidx.compose.ui.unit.Constraints(maxWidth = if (under) (width - 2 * side).coerceAtLeast(0) else between))
        val row = maxOf(start?.height ?: 0, end?.height ?: 0)
        val titled = maxOf(shown.height, ask?.height ?: 0)
        val height = maxOf(if (under) row + titled + 8.dp.roundToPx() else maxOf(row, titled), constraints.minHeight)
        layout(width, height) {
            // Placed from the start edge, mirrored for right to left: the ? follows the title the way it reads.
            val line = if (under) row else height
            start?.placeRelative(0, (line - start.height) / 2)
            end?.placeRelative(width - end.width, (line - end.height) / 2)
            val top = if (under) row else 0
            val across = if (under) titled else height
            val left = (width - shown.width) / 2
            shown.placeRelative(left, top + (across - shown.height) / 2)
            ask?.placeRelative(left + shown.width, top + (across - ask.height) / 2)
        }
    }
}

/**
 * A header's title centred across it as ever, kept [side] clear of each edge for the header's own
 * buttons, with a form's ? ([help]) just after its end: the title keeps all the room it had, and the ?
 * stands in the gap beside it.
 */
@Composable
internal fun TitleWithHelp(side: Dp, modifier: Modifier = Modifier, title: @Composable () -> Unit, help: @Composable () -> Unit) {
    androidx.compose.ui.layout.Layout(contents = listOf(title, help), modifier = modifier) { (titles, helps), constraints ->
        val width = constraints.maxWidth
        val shown = titles.firstOrNull()?.measure(androidx.compose.ui.unit.Constraints(maxWidth = (width - 2 * side.roundToPx()).coerceAtLeast(0)))
        val button = helps.firstOrNull()?.measure(androidx.compose.ui.unit.Constraints())
        val height = maxOf(shown?.height ?: 0, button?.height ?: 0, constraints.minHeight)
        layout(width, height) {
            val start = (width - (shown?.width ?: 0)) / 2
            // From the start edge, mirrored for right to left: the ? follows the title the way it reads.
            shown?.placeRelative(start, (height - shown.height) / 2)
            button?.placeRelative(start + (shown?.width ?: 0), (height - button.height) / 2)
        }
    }
}

/**
 * [start] and [end] on one line while [start] fits beside [end] without a word broken, in at most
 * [startLines] lines (null: any); otherwise [start] takes the width and [end] goes under it, at the
 * start edge or with [underAtEnd] the end. [end] keeps its own width while it fits the line, so a
 * figure stays whole at the largest text: a label over its figure, as the budget rows' large layout.
 *
 * The check reads [start]'s intrinsic sizes, which can't see two things: lines a maxLines leaves out
 * (a name cut to one line always "fits" one), and a hyphen, where Compose's widest word ends but
 * Android never breaks a line ("High-Yield" is two words to the one and one to the other, so it's
 * broken inside: "High-Yiel / d"). So a [start] of one text lets it wrap; one that is cut, or holds a
 * name over its detail, answers [fits] itself, from its own words laid out in the room it would
 * have beside [end] ([keepsWords]).
 */
@Composable
internal fun BesideOrUnder(modifier: Modifier = Modifier, gap: Dp = 10.dp, startLines: Int? = 2, underAtEnd: Boolean = false,
                           fits: ((room: Int) -> Boolean)? = null, whole: Boolean = false, start: @Composable () -> Unit, end: @Composable () -> Unit) {
    androidx.compose.ui.layout.Layout(contents = listOf(start, end), modifier = modifier) { (starts, ends), constraints ->
        val first = starts.firstOrNull()
        val second = ends.firstOrNull()
        val width = if (constraints.hasBoundedWidth) constraints.maxWidth else
            (first?.maxIntrinsicWidth(Int.MAX_VALUE) ?: 0) + (second?.maxIntrinsicWidth(Int.MAX_VALUE) ?: 0) + gap.roundToPx()
        val endWidth = minOf(second?.maxIntrinsicWidth(Int.MAX_VALUE) ?: 0, width)
        val room = width - endWidth - (if (second != null) gap.roundToPx() else 0)
        val beside = first == null || second == null || room > 0 && (if (whole) first.maxIntrinsicWidth(Int.MAX_VALUE) <= room else fits?.invoke(room) ?: (first.minIntrinsicWidth(Int.MAX_VALUE) <= room && (startLines == null || run {
            val oneLine = first.minIntrinsicHeight(first.maxIntrinsicWidth(Int.MAX_VALUE).coerceAtLeast(1))
            first.minIntrinsicHeight(room) <= oneLine * startLines + oneLine / 2
        })))
        val loose = androidx.compose.ui.unit.Constraints(maxWidth = width)
        if (beside) {
            val e = second?.measure(loose)
            val s = first?.measure(androidx.compose.ui.unit.Constraints(maxWidth = if (e == null) width else (width - e.width - gap.roundToPx()).coerceAtLeast(0)))
            val height = maxOf(s?.height ?: 0, e?.height ?: 0, constraints.minHeight)
            layout(width, height) {
                s?.placeRelative(0, (height - s.height) / 2)
                e?.placeRelative(width - e.width, (height - e.height) / 2)
            }
        } else {
            val s = first!!.measure(loose)
            val e = second!!.measure(loose)
            val between = 2.dp.roundToPx()
            val height = maxOf(s.height + between + e.height, constraints.minHeight)
            val top = (height - s.height - between - e.height) / 2
            layout(width, height) {
                s.placeRelative(0, top)
                e.placeRelative(if (underAtEnd) width - e.width else 0, top + s.height + between)
            }
        }
    }
}

/**
 * Whether [text] in [style], [width] px wide, takes at most [lines] lines with no word broken, laid
 * out as a Text lays it out: for [BesideOrUnder]'s [fits], where a maxLines or a hyphen would hide it.
 */
internal fun androidx.compose.ui.text.TextMeasurer.keepsWords(text: String, style: TextStyle, width: Int, lines: Int): Boolean {
    val layout = measure(text, style, constraints = androidx.compose.ui.unit.Constraints(maxWidth = width.coerceAtLeast(0)))
    return fitsWhole(text, (0 until layout.lineCount - 1).map { layout.getLineEnd(it) }, lines)
}

/** Whether [text], its lines ending at [ends] (each line's but the last), takes at most [lines] lines with no word broken. */
internal fun fitsWhole(text: String, ends: List<Int>, lines: Int): Boolean = ends.size < lines && wholeWords(text, ends)

/**
 * Whether lines ending at [ends] (where each line but the last ends in [text]) break it only where
 * its language lets a line break: between words, or between the characters of Chinese and Japanese.
 * A word too wide for its line is broken anywhere ("High-Yiel / d"), which is never such a place.
 */
internal fun wholeWords(text: String, ends: List<Int>, locale: java.util.Locale = java.util.Locale.getDefault()): Boolean {
    if (ends.isEmpty()) return true
    val breaks = java.text.BreakIterator.getLineInstance(locale).apply { setText(text) }
    return ends.all { it <= 0 || it >= text.length || breaks.isBoundary(it) }
}

/**
 * Buttons side by side at equal widths while each fits its share on one line; otherwise each on a line
 * of its own, the full width, so "Reconcile" never reads "Reconcil / e" at the largest text. Without
 * [fill], stacked ones keep their own width, at the start (figures rather than buttons).
 */
@Composable
internal fun EvenOrStacked(modifier: Modifier = Modifier, gap: Dp = 10.dp, fill: Boolean = true, content: @Composable () -> Unit) {
    androidx.compose.ui.layout.Layout(content, modifier) { buttons, constraints ->
        val width = constraints.maxWidth
        val space = gap.roundToPx()
        if (buttons.isEmpty()) return@Layout layout(width, 0) {}
        val share = ((width - space * (buttons.size - 1)) / buttons.size).coerceAtLeast(0)
        if (buttons.all { it.maxIntrinsicWidth(Int.MAX_VALUE) <= share }) {
            val placed = buttons.map { it.measure(androidx.compose.ui.unit.Constraints.fixedWidth(share)) }
            val height = placed.maxOf { it.height }
            layout(width, height) { placed.forEachIndexed { i, b -> b.placeRelative(i * (share + space), (height - b.height) / 2) } }
        } else {
            val placed = buttons.map { it.measure(if (fill) androidx.compose.ui.unit.Constraints.fixedWidth(width) else androidx.compose.ui.unit.Constraints(maxWidth = width)) }
            layout(width, placed.sumOf { it.height } + space * (placed.size - 1)) {
                var y = 0
                placed.forEach { b -> b.placeRelative(0, y); y += b.height + space }
            }
        }
    }
}

@Composable
internal fun PrimaryButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true,
                           color: Color = ur.accent, icon: ImageVector? = null, sides: Dp = 22.dp) {
    Button(onClick, modifier.heightIn(min = 48.dp), enabled = enabled, shape = RoundedCornerShape(24.dp),
        colors = ButtonDefaults.buttonColors(containerColor = color, contentColor = if (ur.dark) ur.bg else Color.White,
            disabledContainerColor = ur.zeroSoft, disabledContentColor = ur.muted),
        contentPadding = PaddingValues(horizontal = sides)) {
        if (icon != null) { Icon(icon, null, Modifier.size(20.dp)); Spacer(Modifier.width(8.dp)) }
        Text(text, Modifier.spokenAmounts(text), fontWeight = FontWeight.Bold, fontSize = 16.sp)
    }
}

/** What a [SecondaryButton]'s symbol takes, with the gap after it. */
internal val ButtonSymbolRoom = 27.dp

@Composable
internal fun SecondaryButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true,
                             icon: ImageVector? = null, color: Color = ur.text, sides: Dp = 18.dp) {
    OutlinedButton(onClick, modifier.heightIn(min = 46.dp), enabled = enabled, shape = RoundedCornerShape(23.dp),
        border = BorderStroke(1.dp, ur.borderStrong), colors = ButtonDefaults.outlinedButtonColors(containerColor = ur.surface, contentColor = color),
        contentPadding = PaddingValues(horizontal = sides)) {
        if (icon != null) { Icon(icon, null, Modifier.size(19.dp)); Spacer(Modifier.width(8.dp)) }
        Text(text, Modifier.spokenAmounts(text), fontWeight = FontWeight.SemiBold)
    }
}

/** The top bar's round buttons: 42dp, the surface colour, a hairline ring. */
@Composable
internal fun RoundIconButton(icon: ImageVector, label: String, onClick: () -> Unit, modifier: Modifier = Modifier,
                             tint: Color = ur.text, enabled: Boolean = true, dot: Boolean = false) {
    Box(modifier.size(42.dp)) {
        Box(Modifier.fillMaxSize().clip(CircleShape).background(ur.surface).border(1.dp, ur.border, CircleShape)
            .clickable(enabled = enabled, role = Role.Button, onClickLabel = label, onClick = onClick), contentAlignment = Alignment.Center) {
            Icon(icon, label, Modifier.size(21.dp), tint = if (enabled) tint else ur.muted)
        }
        if (dot) Box(Modifier.align(Alignment.TopEnd).padding(2.dp).size(10.dp).clip(CircleShape).background(ur.accent).border(2.dp, ur.bg, CircleShape))
    }
}

/**
 * A page's top bar on the page's own background: its title large on the left, or something of
 * its own in the middle (the month, on the budget), and round buttons on the right.
 */
@Composable
internal fun PhoneTopBar(title: String? = null, subtitle: String? = null, onBack: (() -> Unit)? = null,
                         leading: (@Composable () -> Unit)? = null, center: (@Composable () -> Unit)? = null,
                         fill: Color = if (LocalGlassBar.current) Color.Transparent else ur.bg, actions: @Composable RowScope.() -> Unit = {}) {
    // Over a page as glass (GlassTop) the bar has no fill of its own.
    Box(Modifier.fillMaxWidth().background(fill).statusBarsPadding().height(64.dp).padding(horizontal = 12.dp)) {
        if (center != null) {
            Row(Modifier.align(Alignment.CenterStart), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (onBack != null) RoundIconButton(Icons.AutoMirrored.Outlined.KeyboardArrowLeft, stringResource(R.string.common_back), onBack)
                leading?.invoke()
            }
            Box(Modifier.align(Alignment.Center)) { center() }
            Row(Modifier.align(Alignment.CenterEnd), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp), content = actions)
        } else Row(Modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (onBack != null) RoundIconButton(Icons.AutoMirrored.Outlined.KeyboardArrowLeft, stringResource(R.string.common_back), onBack)
            leading?.invoke()
            // The title takes what the buttons leave, a long one (an account's full name) a size smaller before it's cut short.
            Column(Modifier.weight(1f).padding(start = if (onBack == null && leading == null) 4.dp else 2.dp)) {
                if (title != null) {
                    val style = if (onBack == null) MaterialTheme.typography.headlineLarge else MaterialTheme.typography.headlineSmall
                    val size = style.fontSize.takeIf { it.isSp } ?: 24.sp
                    BasicText(Money.own(title), style = style.merge(TextStyle(color = ur.text)), maxLines = 1, overflow = TextOverflow.Ellipsis,
                        autoSize = TextAutoSize.StepBased(minFontSize = minOf(size.value, 18f).sp, maxFontSize = size, stepSize = 1.sp))
                }
                subtitle?.let { Text(it, Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodySmall, color = ur.muted, maxLines = 1, overflow = TextOverflow.Ellipsis) }
            }
            actions()
        }
    }
}

/** What a category's state looks like: fill and text for the phone's solid pill. */
internal data class StatusColors(val fill: Color, val content: Color, val ink: Color)

@Composable
internal fun statusColors(status: String): StatusColors {
    val onSolid = if (ur.dark) ur.bg else Color.White
    return when (status) {
        "positive" -> StatusColors(ur.positive, onSolid, ur.positive)
        "underfunded", "credit" -> StatusColors(ur.warning, onSolid, ur.warning)
        "negative" -> StatusColors(ur.negative, onSolid, ur.negative)
        else -> StatusColors(ur.zeroSoft, ur.text2, ur.muted)
    }
}

/** Available as a solid pill: green, amber, red or grey. Tapping it moves money. */
@Composable
internal fun AvailablePill(amount: Long, currency: String, status: String, modifier: Modifier = Modifier, onClick: (() -> Unit)? = null,
                           label: String? = null) {
    val colors = statusColors(status)
    // A pill that turns red or green fades to its colour.
    val fill by androidx.compose.animation.animateColorAsState(colors.fill, androidx.compose.animation.core.tween(220), label = "pill")
    Row(modifier.heightIn(min = 32.dp).clip(RoundedCornerShape(16.dp)).background(fill)
        .then(if (onClick != null) Modifier.clickable(role = Role.Button, onClickLabel = label, onClick = onClick) else Modifier)
        .padding(horizontal = 11.dp), verticalAlignment = Alignment.CenterVertically) {
        if (status == "credit") { Icon(Icons.Outlined.CreditCard, null, Modifier.size(13.dp), tint = colors.content); Spacer(Modifier.width(4.dp)) }
        val shown = money(amount, currency)
        Text(shown, Modifier.spokenAmounts(shown), color = colors.content, fontSize = 15.sp, fontWeight = FontWeight.Bold, style = Tabular, maxLines = 1)
    }
}

/** A target's 4dp bar: amber while short, a lighter green once funded, red when overspent. */
@Composable
internal fun TargetBar(progress: Int, status: String, modifier: Modifier = Modifier, optionalBalance: Boolean = false) {
    // Another month's progress grows or shrinks the bar, and its colour fades to the new one.
    val fill by androidx.compose.animation.animateColorAsState(when {
        status == "negative" -> ur.negative
        optionalBalance && (status == "positive" || status == "zero") -> ur.muted
        status == "positive" || status == "zero" -> ur.positive.copy(alpha = .55f)
        else -> ur.warning
    }, androidx.compose.animation.core.tween(220), label = "target")
    val reach by androidx.compose.animation.core.animateFloatAsState(progress.coerceIn(0, 100) / 100f, androidx.compose.animation.core.tween(320), label = "target")
    Box(modifier.height(4.dp).clip(RoundedCornerShape(2.dp)).background(ur.text.copy(alpha = .08f)), contentAlignment = AbsoluteAlignment.CenterLeft) {
        Box(Modifier.fillMaxHeight().fillMaxWidth(reach).clip(RoundedCornerShape(2.dp)).background(fill))
    }
}

/** A white card of rows on the grey page, rows divided by hairlines. */
@Composable
internal fun ListCard(modifier: Modifier = Modifier, fill: Color = if (LocalSheet.current) ur.surface2 else ur.surface, content: @Composable ColumnScope.() -> Unit) {
    CompositionLocalProvider(LocalFieldFill provides if (fill == ur.surface) ur.surface2 else ur.surface) {
        Column(modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(fill)
            .then(if (ur.dark) Modifier.border(1.dp, ur.border, RoundedCornerShape(18.dp)) else Modifier), content = content)
    }
}

@Composable
internal fun Hairline(modifier: Modifier = Modifier, start: Dp = 0.dp) {
    HorizontalDivider(modifier.padding(start = start), thickness = 0.5.dp, color = ur.border)
}

/** Between rows that fill their card from side to side (a bar under a name and its figure): in from both edges alike, as they are. */
@Composable
internal fun CardLine() = Hairline(Modifier.padding(end = 16.dp), start = 16.dp)

/**
 * A row of a card: an optional round icon, the title over a detail line, a value, and a chevron.
 * The detail stops at `subtitleLines` lines; one that must be read whole, such as what a privacy
 * switch sends, can take more. A [total] row (the sum of the rows under it) is in bold.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun ListRow(title: String, modifier: Modifier = Modifier, subtitle: String? = null, value: String? = null, valueColor: Color = ur.text,
                     icon: ImageVector? = null, iconTint: Color = ur.accent, iconFill: Color = ur.accentSoft, titleColor: Color = ur.text,
                     onClick: (() -> Unit)? = null, onLongClick: (() -> Unit)? = null, chevron: Boolean = onClick != null,
                     divider: Boolean = false, subtitleLines: Int = 3, stackable: Boolean = false, total: Boolean = false,
                     /** What needs the person, under its detail in the attention colour. */
                     note: String? = null, trailing: (@Composable () -> Unit)? = null) {
    val titleWeight = if (total) FontWeight.Bold else FontWeight.Medium
    val valueWeight = if (total) FontWeight.Bold else FontWeight.SemiBold
    Column(modifier) {
        Row(Modifier.fillMaxWidth()
            .then(if (onClick != null || onLongClick != null) Modifier.combinedClickable(onClick = { onClick?.invoke() }, onLongClick = onLongClick) else Modifier)
            .heightIn(min = 56.dp).padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            if (icon != null) {
                Box(Modifier.size(38.dp).clip(CircleShape).background(iconFill), contentAlignment = Alignment.Center) {
                    Icon(icon, null, Modifier.size(20.dp), tint = iconTint)
                }
                Spacer(Modifier.width(14.dp))
            }
            // [stackable]: the value and trailing go under the words when they'd leave them too little
            // room for a word (the largest text), rather than breaking names and dates inside a word.
            // The name and its detail are laid out in the room beside to tell: their lines are cut
            // (two for the name) and a hyphen hides a word's width from the intrinsic check (A6-F67).
            // In either layout a before-and-after detail ("••• → •••") lifts its arrow to the masks (A6-F101).
            if (stackable && (value != null || trailing != null)) {
                val measurer = androidx.compose.ui.text.rememberTextMeasurer()
                val titleStyle = MaterialTheme.typography.bodyLarge.copy(fontWeight = titleWeight)
                val detailStyle = MaterialTheme.typography.bodySmall
                val name = Money.own(title)
                BesideOrUnder(Modifier.weight(1f), fits = { room ->
                    measurer.keepsWords(name, titleStyle, room, 2) && (subtitle == null || measurer.keepsWords(subtitle, detailStyle, room, subtitleLines))
                }, start = {
                    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(name, Modifier.spokenAmounts(title), style = titleStyle, color = titleColor, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        subtitle?.let { Text(maskArrows(it), Modifier.spokenAmounts(it), style = detailStyle, color = ur.muted, maxLines = subtitleLines, overflow = TextOverflow.Ellipsis) }
                        note?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = ur.warning) }
                    }
                }) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        if (value != null) Text(value, Modifier.spokenAmounts(value), style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = valueWeight, color = valueColor, maxLines = 1)
                        trailing?.let { Box(Modifier.padding(start = if (value != null) 10.dp else 0.dp)) { it() } }
                    }
                }
            } else Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                // A name the person gave (an account, a payee) keeps its own direction in Arabic.
                Text(Money.own(title), Modifier.spokenAmounts(title), style = MaterialTheme.typography.bodyLarge, fontWeight = titleWeight, color = titleColor, maxLines = 2, overflow = TextOverflow.Ellipsis)
                subtitle?.let { Text(maskArrows(it), Modifier.spokenAmounts(it), style = MaterialTheme.typography.bodySmall, color = ur.muted, maxLines = subtitleLines, overflow = TextOverflow.Ellipsis) }
                note?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = ur.warning) }
            }
            if (!stackable || (value == null && trailing == null)) {
                if (value != null) Text(value, Modifier.padding(start = 10.dp).spokenAmounts(value), style = MaterialTheme.typography.bodyLarge.merge(Tabular), fontWeight = valueWeight, color = valueColor, maxLines = 1)
                trailing?.let { Box(Modifier.padding(start = 10.dp)) { it() } }
            }
            if (chevron) Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.padding(start = 4.dp).size(20.dp), tint = ur.muted)
        }
        if (divider) Hairline(start = if (icon != null) 68.dp else 16.dp)
    }
}

/** A row with a switch, for settings in a card. */
@Composable
internal fun SwitchRow(title: String, checked: Boolean, onChange: (Boolean) -> Unit, modifier: Modifier = Modifier, subtitle: String? = null, enabled: Boolean = true, divider: Boolean = false,
                       subtitleLines: Int = 3, icon: ImageVector? = null) {
    ListRow(title, modifier, subtitle = subtitle, icon = icon, onClick = if (enabled) ({ onChange(!checked) }) else null, chevron = false, divider = divider, subtitleLines = subtitleLines) {
        Switch(checked, onChange, enabled = enabled, colors = SwitchDefaults.colors(checkedTrackColor = ur.positive, checkedThumbColor = Color.White,
            uncheckedTrackColor = ur.zeroSoft, uncheckedBorderColor = ur.zeroSoft, uncheckedThumbColor = Color.White))
    }
}

/** A checkbox with its words, aligned on one line. */
@Composable
internal fun CheckRow(text: String, checked: Boolean, onChange: (Boolean) -> Unit, enabled: Boolean = true) {
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).clickable(enabled) { onChange(!checked) }.padding(vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Checkbox(checked, onChange, enabled = enabled, colors = CheckboxDefaults.colors(checkedColor = ur.accent))
        Text(text, Modifier.spokenAmounts(text), style = MaterialTheme.typography.bodyMedium, color = ur.text)
    }
}

/**
 * The app's menus: a card raised off the page rather than one more card on it. On the dark theme,
 * where a shadow barely shows, it's a step lighter than the cards with a light edge; on the light
 * theme it's white over a clear shadow with a hairline. Its items are washed inside its edges
 * (UrMenuItem), and a divider between groups stops short of them (MenuDivider).
 */
@Composable
internal fun UrMenu(expanded: Boolean, onDismissRequest: () -> Unit, modifier: Modifier = Modifier,
                    offset: androidx.compose.ui.unit.DpOffset = androidx.compose.ui.unit.DpOffset(0.dp, 4.dp), content: @Composable ColumnScope.() -> Unit) {
    DropdownMenu(expanded, onDismissRequest, modifier.widthIn(min = 196.dp), offset = offset, shape = RoundedCornerShape(18.dp),
        containerColor = if (ur.dark) Color(0xFF252A3C) else ur.surface, tonalElevation = 0.dp, shadowElevation = if (ur.dark) 18.dp else 14.dp,
        border = BorderStroke(1.dp, if (ur.dark) Color(0xFF363C55) else ur.border)) {
        Column(Modifier.padding(vertical = 2.dp), content = content)
    }
}

/** A menu's item, its press washed in a rounded shape inside the menu's edges. */
@Composable
internal fun UrMenuItem(text: @Composable () -> Unit, onClick: () -> Unit, modifier: Modifier = Modifier, leadingIcon: (@Composable () -> Unit)? = null,
                        trailingIcon: (@Composable () -> Unit)? = null, enabled: Boolean = true, colors: MenuItemColors = MenuDefaults.itemColors()) {
    DropdownMenuItem(text, onClick, modifier.padding(horizontal = 6.dp).clip(RoundedCornerShape(12.dp)), leadingIcon, trailingIcon, enabled, colors,
        contentPadding = PaddingValues(horizontal = 12.dp))
}

/** A line between a menu's groups, inset as its items are. */
@Composable
internal fun MenuDivider() {
    HorizontalDivider(Modifier.padding(horizontal = 14.dp, vertical = 4.dp), color = if (ur.dark) Color(0xFF363C55) else ur.border)
}

/** The desktop's segmented tabs: a grey track with the chosen option raised. */
@Composable
internal fun Segmented(options: List<Pair<String, String>>, selected: String, onSelect: (String) -> Unit, modifier: Modifier = Modifier) {
    // The chosen segment's thumb slides to the next one rather than jumping, with a light tick under the finger.
    val index = options.indexOfFirst { it.first == selected }
    val at by androidx.compose.animation.core.animateFloatAsState(maxOf(index, 0).toFloat(),
        androidx.compose.animation.core.spring(dampingRatio = .86f, stiffness = androidx.compose.animation.core.Spring.StiffnessMediumLow), label = "segment")
    val haptics = androidx.compose.ui.platform.LocalHapticFeedback.current
    BoxWithConstraints(modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(if (ur.dark) Color(0xFF0A0C15) else Color(0xFFE4E4EA)).padding(3.dp)) {
        val each = maxWidth / maxOf(options.size, 1)
        // Long names (the reports' groups on a narrow phone) shrink to fit rather than be cut off, all to the size the longest needs.
        val style = LocalTextStyle.current
        val measurer = rememberTextMeasurer()
        val room = with(LocalDensity.current) { (each - 8.dp).toPx() }
        // At large text the names go no larger than fits, though never smaller than they'd be drawn at the default size.
        val least = minOf(22, with(LocalDensity.current) { 12.5.dp.toSp().value * 2 }.toInt())
        val size = remember(options, room, style, measurer, least) {
            (30 downTo least).firstOrNull { half -> options.all { (_, label) ->
                measurer.measure(label, style.merge(TextStyle(fontSize = (half / 2f).sp, fontWeight = FontWeight.Bold)), softWrap = false, maxLines = 1).size.width <= room
            } } ?: least
        } / 2f
        if (index >= 0) Box(Modifier.offset { androidx.compose.ui.unit.IntOffset((each.toPx() * at).roundToInt(), 0) }.width(each).height(36.dp)
            .clip(RoundedCornerShape(9.dp)).background(if (ur.dark) Color(0xFF2A2F47) else Color.White))
        Row(Modifier.fillMaxWidth()) {
            options.forEach { (id, label) ->
                val chosen = id == selected
                val ink by androidx.compose.animation.animateColorAsState(if (chosen) ur.text else ur.text2, label = "segment ink")
                Box(Modifier.weight(1f).height(36.dp).clip(RoundedCornerShape(9.dp))
                    .selectable(chosen, role = Role.Tab) { if (!chosen) { haptics.performHapticFeedback(androidx.compose.ui.hapticfeedback.HapticFeedbackType.SegmentTick); onSelect(id) } },
                    contentAlignment = Alignment.Center) {
                    Text(label, Modifier.padding(horizontal = 4.dp), color = ink, fontSize = size.sp, fontWeight = if (chosen) FontWeight.Bold else FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
    }
}

/** A category chip under a transaction: 26dp, grey; yellow when it still needs a category. */
@Composable
internal fun TagChip(text: String, modifier: Modifier = Modifier, fill: Color = ur.zeroSoft, color: Color = ur.text, icon: ImageVector? = null) {
    Row(modifier.heightIn(min = 26.dp).clip(RoundedCornerShape(8.dp)).background(fill).padding(horizontal = 9.dp), verticalAlignment = Alignment.CenterVertically) {
        if (icon != null) { Icon(icon, null, Modifier.size(14.dp), tint = color); Spacer(Modifier.width(4.dp)) }
        Text(Money.own(text), Modifier.spokenAmounts(text), color = color, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** A small rounded action in a row, such as a schedule's Enter and Skip. */
@Composable
internal fun SmallAction(text: String, onClick: () -> Unit, primary: Boolean = false) {
    Box(Modifier.heightIn(min = 32.dp).clip(RoundedCornerShape(16.dp)).background(if (primary) ur.accentSoft else ur.zeroSoft)
        .clickable(role = Role.Button, onClick = onClick).padding(horizontal = 14.dp), contentAlignment = Alignment.Center) {
        Text(text, Modifier.spokenAmounts(text), color = if (primary) ur.accent else ur.text2, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
    }
}

/** A filter chip that shows whether it's on; [figure] is what it comes to, after its name. */
@Composable
internal fun FilterPill(text: String, active: Boolean, onClick: () -> Unit, icon: ImageVector? = null, figure: String? = null, enabled: Boolean = true,
                        modifier: Modifier = Modifier) {
    Row(modifier.heightIn(min = 34.dp).clip(RoundedCornerShape(17.dp)).background(if (active) ur.accentSoft else ur.surface)
        .border(1.dp, if (active) ur.accent.copy(alpha = .35f) else ur.border, RoundedCornerShape(17.dp))
        .clickable(enabled, onClick = onClick).padding(horizontal = 13.dp), verticalAlignment = Alignment.CenterVertically) {
        if (icon != null) { Icon(icon, null, Modifier.size(16.dp), tint = if (active) ur.accent else ur.text2); Spacer(Modifier.width(5.dp)) }
        Text(text, Modifier.spokenAmounts(text), color = if (active) ur.accent else ur.text2, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
        if (figure != null) Text(figure, Modifier.padding(start = 7.dp).spokenAmounts(figure), color = if (active) ur.accent else ur.muted,
            style = Tabular, fontSize = 14.sp, maxLines = 1)
    }
}

/** Uncleared is a dashed ring, cleared a green disc with a tick, reconciled a lock. */
@Composable
internal fun ClearedMark(status: String, modifier: Modifier = Modifier, onClick: (() -> Unit)? = null) {
    val clickable = if (onClick != null) Modifier.clip(CircleShape).clickable(role = Role.Checkbox, onClickLabel = stringResource(R.string.cleared_toggle), onClick = onClick) else Modifier
    Box(modifier.size(28.dp).then(clickable), contentAlignment = Alignment.Center) {
        when (status) {
            "cleared" -> Box(Modifier.size(19.dp).clip(CircleShape).background(ur.positive), contentAlignment = Alignment.Center) {
                Icon(Icons.Outlined.Check, stringResource(R.string.status_cleared), Modifier.size(13.dp), tint = ur.surface)
            }
            "reconciled" -> Box(Modifier.size(20.dp).clip(CircleShape).background(ur.positiveSoft), contentAlignment = Alignment.Center) {
                Icon(Icons.Outlined.Lock, stringResource(R.string.status_reconciled), Modifier.size(12.dp), tint = ur.positive)
            }
            else -> {
                val ring = ur.muted
                Canvas(Modifier.size(18.dp)) {
                    val r = size.minDimension / 2 - 1.dp.toPx()
                    val dash = (2 * Math.PI * r / 20).toFloat()
                    drawCircle(ring, r, style = Stroke(1.4.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(dash, dash))))
                }
            }
        }
    }
}

/** A search field's fill: More's Search UrBudget field has it too (Request 70). */
@Composable
internal fun searchFieldFill(): Color = if (ur.dark) ur.surface2 else Color(0xFFE6E6EB)

/** A search box: grey, rounded, with the magnifier and a clear button. */
@Composable
internal fun SearchField(value: String, onChange: (String) -> Unit, placeholder: String, modifier: Modifier = Modifier, inputModifier: Modifier = Modifier) {
    Row(modifier.fillMaxWidth().height(44.dp).clip(RoundedCornerShape(12.dp)).background(searchFieldFill()).padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Icon(Icons.Outlined.Search, null, Modifier.size(20.dp), tint = ur.muted)
        Spacer(Modifier.width(8.dp))
        Box(Modifier.weight(1f)) {
            if (value.isEmpty()) Text(placeholder, color = ur.muted, style = MaterialTheme.typography.bodyLarge, maxLines = 1)
            BasicTextField(value, onChange, inputModifier.fillMaxWidth(), singleLine = true, textStyle = MaterialTheme.typography.bodyLarge.copy(color = ur.text),
                cursorBrush = SolidColor(ur.accent))
        }
        if (value.isNotEmpty()) Icon(Icons.Outlined.Cancel, stringResource(R.string.common_clear_search), Modifier.size(20.dp).clip(CircleShape).clickable { onChange("") }, tint = ur.muted)
    }
}

/** A coloured round dot for a flag. */
@Composable
internal fun FlagDot(color: String, modifier: Modifier = Modifier, size: Dp = 12.dp) {
    Box(modifier.size(size).clip(CircleShape).background(ur.flags[color] ?: ur.muted))
}

/** A label over a figure, for summary strips. */
@Composable
internal fun Figure(label: String, value: String, modifier: Modifier = Modifier, color: Color = ur.text, alignEnd: Boolean = false, lines: Int = 1) {
    val words: @Composable () -> Unit = {
        Text(Money.own(label), style = MaterialTheme.typography.bodySmall, color = ur.muted, maxLines = 1)
        Text(maskArrows(value), Modifier.spokenAmounts(value), style = MaterialTheme.typography.titleMedium.merge(Tabular), color = color, maxLines = lines)
    }
    if (!alignEnd) Column(modifier) { words() }
    // To the end of a column of its own; on a line of its own ([EvenOrStacked] stacked) it starts where the others do.
    else androidx.compose.ui.layout.Layout(words, modifier) { cells, constraints ->
        val placed = cells.map { it.measure(constraints.copy(minWidth = 0, minHeight = 0)) }
        val width = if (constraints.hasFixedWidth) constraints.maxWidth else placed.maxOf { it.width }
        layout(width, placed.sumOf { it.height }) {
            var y = 0
            placed.forEach { it.placeRelative(if (constraints.hasFixedWidth) width - it.width else 0, y); y += it.height }
        }
    }
}

/**
 * A notice card: amber for attention, red for a problem. A short action sits beside the text; a
 * longer one goes under it, so the text keeps the card's width rather than a narrow column.
 */
@Composable
internal fun Notice(text: String, modifier: Modifier = Modifier, tone: String = "attention", action: String? = null, onAction: (() -> Unit)? = null,
                    icon: ImageVector = Icons.Outlined.Info) {
    val fill = when (tone) { "negative" -> ur.negativeSoft; "positive" -> ur.positiveSoft; "info" -> ur.accentSoft; else -> ur.warningSoft }
    val ink = when (tone) { "negative" -> ur.negative; "positive" -> ur.positive; "info" -> ur.accent; else -> ur.warning }
    val shown = action?.takeIf { onAction != null }
    // At the largest text sizes any action goes under, so the sentence keeps the card's width (A6-F57).
    val below = shown != null && (shown.length > NoticeActionBeside || LocalDensity.current.fontScale >= NoticeActionUnderScale)
    // Beside several paragraphs the icon stands at their start, not in their middle.
    val top = below || '\n' in text
    Row(modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(fill).padding(start = 14.dp, end = 8.dp, top = 10.dp, bottom = if (below) 4.dp else 10.dp),
        verticalAlignment = if (top) Alignment.Top else Alignment.CenterVertically) {
        Icon(icon, null, Modifier.padding(top = if (top) 4.dp else 0.dp).size(20.dp), tint = ink)
        Spacer(Modifier.width(10.dp))
        Column(Modifier.weight(1f)) {
            Text(text, Modifier.padding(vertical = 4.dp).spokenAmounts(text), style = MaterialTheme.typography.bodyMedium, color = ur.text)
            if (below && onAction != null) TextButton(onAction, contentPadding = PaddingValues(horizontal = 0.dp, vertical = 8.dp)) {
                Text(shown!!, color = ink, fontWeight = FontWeight.Bold)
            }
        }
        if (!below && shown != null && onAction != null) TextButton(onAction) { Text(shown, color = ink, fontWeight = FontWeight.Bold) }
    }
}

/** The longest action, in characters, that sits beside a notice's text ("Review", "Set up"). */
private const val NoticeActionBeside = 16

/** From this font scale on, a notice's action is under its text whatever its length. */
private const val NoticeActionUnderScale = 1.5f

/**
 * A screen of its own over the app (adding or editing a transaction takes the whole screen). It is a
 * layer of the main window rather than a dialog window, so it draws under the system bars in the
 * app's theme; its pickers and confirmations still rise above it as sheets and dialogs.
 */
@Composable
internal fun FullScreenDialog(onDismiss: () -> Unit, content: @Composable () -> Unit) {
    androidx.activity.compose.BackHandler(onBack = onDismiss)
    val shown = remember { androidx.compose.animation.core.MutableTransitionState(false).apply { targetState = true } }
    // Beside the assistant it covers the app's side only, as the screen it is there.
    val area = LocalAppArea.current
    Box(Modifier.fillMaxSize()) { Box(Modifier.fillMaxHeight().then(if (area != null) Modifier.width(area) else Modifier.fillMaxWidth())) {
    androidx.compose.animation.AnimatedVisibility(shown, enter = androidx.compose.animation.slideInVertically(androidx.compose.animation.core.tween(240)) { it / 6 } +
        androidx.compose.animation.fadeIn(androidx.compose.animation.core.tween(200))) {
        // On a large screen the form keeps the pages' readable width, centred (Adaptive.kt).
        Box(Modifier.fillMaxSize().background(ur.bg).holdsTaps(stringResource(R.string.sheet_pane)),
            contentAlignment = Alignment.TopCenter) { Box(Modifier.widthIn(max = ReadableWidth).fillMaxSize()) { content() } }
    }
    } }
}

/**
 * A screen of its own opened from deep inside a page (arranging the budget's categories): a window of
 * its own, so it covers the whole app (the app's side beside the assistant), drawn under the system
 * bars in the app's theme. Back calls [onDismiss]; its own sheets and dialogs still rise over it.
 * It keeps the pages' readable width, centred, unless it's [wide]: a page that lays itself out for a
 * large screen (an account's Holdings page, in two columns or either side of a hinge). [under]: its
 * lists run on under the navigation bar, and it keeps what stands at its foot clear of that itself.
 */
@Composable
internal fun ScreenWindow(onDismiss: () -> Unit, wide: Boolean = false, under: Boolean = false, content: @Composable () -> Unit) {
    val dark = ur.dark
    PanelWindow(LocalAppArea.current) {
        val view = androidx.compose.ui.platform.LocalView.current
        val window = (view.parent as? androidx.compose.ui.window.DialogWindowProvider)?.window
        SideEffect {
            window?.let { androidx.core.view.WindowCompat.getInsetsController(it, view).apply { isAppearanceLightStatusBars = !dark; isAppearanceLightNavigationBars = !dark } }
        }
        androidx.activity.compose.BackHandler(onBack = onDismiss)
        FollowLanguage {
            val shown = remember { androidx.compose.animation.core.MutableTransitionState(false).apply { targetState = true } }
            androidx.compose.animation.AnimatedVisibility(shown, enter = androidx.compose.animation.slideInVertically(androidx.compose.animation.core.tween(240)) { it / 6 } +
                androidx.compose.animation.fadeIn(androidx.compose.animation.core.tween(200))) {
                Box(Modifier.fillMaxSize().background(ur.bg).windowInsetsPadding(if (under) RailInsets.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal) else RailInsets), contentAlignment = Alignment.TopCenter) {
                    Box(Modifier.then(if (wide) Modifier else Modifier.widthIn(max = ReadableWidth)).fillMaxSize()) { content() }
                }
            }
        }
    }
}

/** The same form in the pane beside a list on a large screen (ListDetail), rather than over the screen. */
@Composable
internal fun FormPane(onDismiss: () -> Unit, content: @Composable () -> Unit) {
    androidx.activity.compose.BackHandler(onBack = onDismiss)
    Box(Modifier.fillMaxSize().background(ur.bg).holdsTaps(stringResource(R.string.sheet_pane))) { content() }
}

/** The shadow floating elements cast on the light theme; dark gets an edge instead. */
internal fun Modifier.floating(shape: androidx.compose.ui.graphics.Shape, dark: Boolean, edge: Color) =
    if (dark) this.border(1.dp, edge, shape) else this.shadow(14.dp, shape, ambientColor = Color(0x33000000), spotColor = Color(0x33000000))
