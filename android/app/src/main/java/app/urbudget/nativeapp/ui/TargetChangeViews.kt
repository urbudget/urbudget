package app.urbudget.nativeapp.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.CalendarMonth
import androidx.compose.material.icons.outlined.DeleteOutline
import androidx.compose.material.icons.outlined.EditCalendar
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.FormTours
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.TargetChange
import app.urbudget.nativeapp.TourStop
import app.urbudget.nativeapp.Words
import app.urbudget.nativeapp.formTarget
import org.json.JSONObject

/*
 * Request 59: the target editor's parts for a target that changes from a later month
 * (docs/plans/2026-12-17-implementation/target-changes.md, "Apps"). The editor itself is
 * BudgetSheets.kt's TargetEditor; these are drawn with its cards, rows and help lines.
 */

/** The tour stop at a target's changes: the Changes ahead card, or a new change's From field. */
internal const val TARGET_CHANGES_STOP = "changes"

/**
 * The target form's tour, with a stop at its changes after the engine's while the engine's tour has
 * none of that name; its words are the editor's help line. Any other form's tour is as the engine's.
 */
internal fun withTargetChangesStop(form: String, stops: List<TourStop>): List<TourStop> =
    if (form != FormTours.TARGET || stops.isEmpty() || stops.any { it.name == TARGET_CHANGES_STOP }) stops
    else stops + TourStop(TARGET_CHANGES_STOP, formTarget(FormTours.TARGET, TARGET_CHANGES_STOP), Words[R.string.target_changes_help])

/** A change's usual summary under its month: "Set aside each month", as the category sheet's Target row says it. */
internal fun targetChangeSummary(change: TargetChange): String {
    val shown = JSONObject().put("target", change.target).apply { change.goal?.let { put("goal", it) } }
    return listOfNotNull(targetLabel(shown), cadenceLabel(change.goal)).joinToString(" ")
}

/** Over a change's fields: the month it applies from, "From January 2027". */
@Composable
internal fun TargetChangeFrom(from: String) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(Icons.Outlined.CalendarMonth, null, Modifier.size(18.dp), tint = ur.muted)
        Text(stringResource(R.string.target_change_from, monthLabel(from)), Modifier.padding(start = 8.dp), style = MaterialTheme.typography.titleSmall, color = ur.text)
    }
}

/** A new change's From month, on the app's month field, with why a month can't be its start ([refusal]) under it. */
@Composable
internal fun TargetChangeMonth(from: String, refusal: String?, pick: (String) -> Unit) {
    Column(Modifier.tourTarget(formTarget(FormTours.TARGET, TARGET_CHANGES_STOP)), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        MonthField(from, pick, stringResource(R.string.target_change_from_label))
        if (refusal != null) Text(refusal, Modifier.padding(start = 4.dp), color = ur.negative, style = MaterialTheme.typography.bodySmall)
    }
}

/**
 * Under the fields of the month's own version: the changes after it, each a line that opens it to be
 * edited, with its remove button, then "Change from a later month…". What a change does is the form
 * tour's stop here, and the help line on a new change's form.
 */
@Composable
internal fun TargetChangesAhead(ahead: List<TargetChange>, currency: String, open: (String) -> Unit, remove: (String) -> Unit, add: () -> Unit) {
    Column(Modifier.tourTarget(formTarget(FormTours.TARGET, TARGET_CHANGES_STOP)), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        if (ahead.isNotEmpty()) Text(stringResource(R.string.target_changes_ahead), Modifier.padding(start = 4.dp, top = 4.dp),
            style = MaterialTheme.typography.titleSmall, color = ur.text)
        ListCard {
            ahead.forEach { change ->
                val named = monthLabel(change.from)
                ListRow(stringResource(R.string.target_change_from, named), subtitle = targetChangeSummary(change), value = money(change.target, currency),
                    onClick = { open(change.from) }, divider = true, stackable = true, trailing = {
                        IconButton({ remove(change.from) }) { Icon(Icons.Outlined.DeleteOutline, stringResource(R.string.target_change_remove_named, named), tint = ur.muted) }
                    })
            }
            ListRow(stringResource(R.string.target_change_later), icon = Icons.Outlined.EditCalendar, titleColor = ur.accent, onClick = add, chevron = false)
        }
    }
}

/** What a change does, and what an older UrBudget shows, in the editor's help style: on a new change's form, under its fields. */
@Composable
internal fun TargetChangesHelp() {
    Text(stringResource(R.string.target_changes_help), Modifier.padding(start = 4.dp), color = ur.muted, style = MaterialTheme.typography.bodySmall)
}

/** Removing a whole target that has changes ahead: how many go with it, said before it's done. */
@Composable
internal fun RemoveTargetDialog(name: String, changes: Int, remove: () -> Unit, dismiss: () -> Unit) {
    AlertDialog(onDismissRequest = dismiss, title = { Text(stringResource(R.string.target_remove_title, Money.own(name))) },
        text = { Text(countText(R.plurals.target_remove_changes, changes)) }, containerColor = ur.surface,
        confirmButton = { TextButton(remove) { Text(stringResource(R.string.target_remove), color = ur.negative) } },
        dismissButton = { TextButton(dismiss) { Text(stringResource(R.string.common_cancel)) } })
}
