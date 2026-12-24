package app.urbudget.nativeapp.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.semantics.clearAndSetSemantics
import app.urbudget.nativeapp.AmountPrivacy
import org.json.JSONObject
import java.time.LocalDate

/**
 * Only a settled list can opt in. Its permission belongs to the composition that drew
 * the list, and expires on disposal, a failed refresh or a change of inputs. The token
 * contains no model or callbacks. An old disposal cannot revoke a newer permission.
 */
internal class TabSlot {
    private var owner: Any? = null
    private var generation: Any? = null

    fun keep(owner: Any, generation: Any) {
        this.owner = owner
        this.generation = generation
    }

    fun release(owner: Any) {
        if (this.owner === owner) {
            this.owner = null
            generation = null
        }
    }

    fun matches(generation: Any): Boolean = this.generation === generation
}

private class TabVisit(val slot: TabSlot, val generation: Any)
private val LocalVisit = staticCompositionLocalOf<TabVisit?> { null }
internal val LocalTabVisible = compositionLocalOf { true }

/** Call only in a passive root list. A detail, an editor, or an outstanding request
 * must leave composition normally when another tab is selected. */
@Composable
internal fun KeepSettledTab(ready: Boolean) {
    val visit = LocalVisit.current ?: return
    if (ready) DisposableEffect(visit) {
        val owner = Any()
        visit.slot.keep(owner, visit.generation)
        onDispose { visit.slot.release(owner) }
    }
}

/**
 * The saveable state holder still owns restoration. This shorter-lived optimisation
 * keeps only the two passive root lists, never another copy per account or month.
 * Compose measures and places exactly one child. An unplaced child cannot receive
 * pointer events or be drawn, and is excluded from focus and accessibility too.
 */
@Composable
internal fun TabViewport(
    selected: Int, budget: JSONObject, summary: JSONObject?, month: String, replacement: Int,
    split: (Int) -> Split?, content: @Composable (Int) -> Unit,
) {
    val current = selected.takeIf { it in 0..3 } ?: 3
    val generation = remember(budget, summary, month, replacement, LocalDate.now(), languageKey(),
        AmountPrivacy.hidden, LocalConfiguration.current) { Any() }
    Layout(modifier = Modifier.fillMaxSize(), content = {
        for (index in 0..3) key(index) {
            val visible = index == current
            val slot = remember { TabSlot() }
            if (visible || slot.matches(generation)) {
                val visit = remember(generation) { TabVisit(slot, generation) }
                val inactive = if (visible) Modifier else Modifier.focusProperties { canFocus = false }.clearAndSetSemantics { }
                Box(Modifier.layoutId(index).fillMaxSize().then(inactive)) {
                    CompositionLocalProvider(LocalVisit provides visit, LocalTabVisible provides visible,
                        LocalSplitList provides split(index)) { content(index) }
                }
            }
        }
    }) { children, constraints ->
        val page = children.single { it.layoutId == current }.measure(constraints)
        layout(page.width, page.height) { page.place(0, 0) }
    }
}
