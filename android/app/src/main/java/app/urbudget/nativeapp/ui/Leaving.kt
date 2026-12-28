package app.urbudget.nativeapp.ui

import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.res.stringResource
import app.urbudget.nativeapp.R

/**
 * How a form that takes typing is left without saving: at once while it's as it opened, else once the
 * person agrees to drop what they typed. It is the form's `onDismiss`, whatever holds the form (a sheet,
 * a dialog, a screen), so Back, a drag down, a tap outside and Cancel all ask alike. Saving closes the
 * form itself and never comes here. A holder that slides away first checks [asks] before it moves.
 */
@Stable
internal class Leave : () -> Unit {
    var dirty by mutableStateOf(false)
        internal set
    internal var close: () -> Unit = {}
    /** Where the person was going when they were asked. */
    internal var going by mutableStateOf<(() -> Unit)?>(null)

    override fun invoke() = to(close)

    /** Leaves the form for somewhere else than its usual close (a step back), asking first just the same. */
    fun to(then: () -> Unit) { if (!asks(then)) then() }

    /** Asks when something would be lost, and says whether it did. */
    fun asks(then: () -> Unit = close): Boolean {
        if (dirty) going = then
        return dirty
    }
}

/** A form's way out, asking first while it's [dirty] ([changed] says so for most). */
@Composable
internal fun rememberLeave(dirty: Boolean, close: () -> Unit): Leave {
    val leave = remember { Leave() }
    SideEffect { leave.dirty = dirty; leave.close = close }
    leave.going?.let { then -> DiscardDialog({ leave.going = null }) { leave.going = null; then() } }
    return leave
}

/** Whether any of a form's [values] is no longer what it was as the form opened. */
@Composable
internal fun changed(vararg values: Any?): Boolean {
    val now = values.asList()
    val opened = remember { now }
    return now != opened
}

@Composable
internal fun DiscardDialog(keep: () -> Unit, discard: () -> Unit) {
    AlertDialog(onDismissRequest = keep, title = { Text(stringResource(R.string.transaction_unsaved_title)) },
        confirmButton = { TextButton(discard) { Text(stringResource(R.string.transaction_unsaved_discard), color = ur.negative) } },
        dismissButton = { TextButton(keep) { Text(stringResource(R.string.transaction_unsaved_keep)) } }, containerColor = ur.surface)
}
