package app.urbudget.nativeapp

import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop

/**
 * Hide amounts in the app (F16, Request 54): a setting of this device alone, off until chosen,
 * kept in [NativePreferences] ("native-preferences"), never in the budget, a backup, sync or what
 * the assistant is sent. The widgets' own "hide amounts" settings are separate, and the widgets
 * write their figures with [Money.unsigned], which this never masks.
 *
 * While amounts are hidden, [Money.format] and [Money.signed] write one constant mask, [MASK], for
 * every figure: its length, sign and size say nothing. What's kept, searched, sent to the engine,
 * typed or exported uses [Money.exact] and [Money.exactSigned], which never mask:
 *
 * ```
 * Text(Money.format(cents, currency))          // "•••" while hidden
 * MaskedAmount(cents, currency)                // the same, read by TalkBack as "Amount hidden"
 * Money.exact(cents, currency)                 // always the figure: search, export, stored text
 * ```
 *
 * Its state is Compose snapshot state, so a composable that formats an amount recomposes when the
 * setting changes; work done outside composition (a page's figures, worked out ahead) counts it in
 * its scope ([scope]), so a page never shows figures from the other setting.
 *
 * A reveal is never global: a composable holds its own ([rememberAmountReveal]), shows its eye
 * ([AmountRevealButton]), and passes it down ([LocalAmountsRevealed]). Every reveal ends at the
 * next [remask]: the setting changing, the app going behind another, or another budget opening.
 */
object AmountPrivacy {
    /** Its key in [NativePreferences]. */
    const val KEY = "hideAmounts"
    /** What's written for any amount while they're hidden: the widgets' mark, three times. */
    const val MASK = "•••"

    private val hiddenState = mutableStateOf(false)
    private val epochState = mutableIntStateOf(0)

    /** Whether amounts are hidden. From any thread; read in composition, the composable follows it. */
    val hidden: Boolean get() = hiddenState.value

    /** Counts the times every reveal ended: a reveal holds only for the count it was made at. */
    val epoch: Int get() = epochState.intValue

    /** The saved setting, read before the first frame (MainActivity.onCreate). */
    fun load(hidden: Boolean) {
        hiddenState.value = hidden
    }

    /**
     * Changes the setting on this device, saving it with [save]. Nothing in the budget changes and
     * nothing is sent.
     */
    fun setHidden(value: Boolean, save: (Boolean) -> Unit = {}) {
        if (value == hiddenState.value) return
        save(value)
        hiddenState.value = value
        remask()
    }

    /**
     * Each time amounts go from shown to hidden (true) or back (false), from [states], the setting as
     * it changes (its value when watching starts first, as `snapshotFlow { hidden }` gives it): never
     * for that first value. Hiding them says so with a way back (Request 64), whichever switch hid
     * them: the page menu, Settings, or one added later; showing them again takes that message away.
     */
    fun changes(states: Flow<Boolean>): Flow<Boolean> = states.distinctUntilChanged().drop(1)

    /** Ends every reveal: the app went behind another, another budget opened, or the setting changed. */
    fun remask() {
        epochState.intValue += 1
    }

    /**
     * A page's scope with the setting in it, so what's kept while amounts show is never given back
     * while they're hidden (and the other way round).
     */
    fun scope(scope: Any?, hidden: Boolean = this.hidden): Any? = if (hidden) HiddenScope(scope) else scope

    private data class HiddenScope(val scope: Any?)
}
