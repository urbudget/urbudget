package app.urbudget.nativeapp.ui

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import kotlinx.coroutines.flow.drop

/*
 * Something picked on a chart (a slice, a month, a day) lets go when a tap lands where nothing
 * takes it: a margin, a card's blank space, a heading. A tap that a button, a row or the chart
 * itself takes is theirs, and a scroll isn't a tap.
 */

/** How many taps have landed where nothing took them. */
internal val LocalTapAway = staticCompositionLocalOf<State<Int>> { mutableIntStateOf(0) }

/** Counts the taps inside [content] that nothing in it took, for [OnTapAway]. */
@Composable
internal fun TapAwayHost(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val taps = remember { mutableIntStateOf(0) }
    Box(modifier.pointerInput(Unit) {
        awaitEachGesture {
            // After everything inside has had its turn: a tap it took, or a drag, is consumed by then.
            awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Final)
            if (waitForUpOrCancellation(PointerEventPass.Final) != null) taps.intValue++
        }
    }, propagateMinConstraints = true) {
        CompositionLocalProvider(LocalTapAway provides taps, content = content)
    }
}

/** Runs [action] each time a tap lands where nothing took it. */
@Composable
internal fun OnTapAway(action: () -> Unit) {
    val taps = LocalTapAway.current
    val latest by rememberUpdatedState(action)
    LaunchedEffect(taps) { snapshotFlow { taps.value }.drop(1).collect { latest() } }
}
