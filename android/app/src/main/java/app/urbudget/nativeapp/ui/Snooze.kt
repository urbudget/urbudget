package app.urbudget.nativeapp.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Bedtime
import androidx.compose.material.icons.outlined.Bedtime
import androidx.compose.material.icons.outlined.WbSunny
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.urbudget.nativeapp.BudgetViewModel
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.Snooze
import app.urbudget.nativeapp.Words
import org.json.JSONObject

/*
 * Snoozing a target for a month (crates/urbudget-core/src/snooze.rs, the desktop's Snooze.tsx): it
 * asks for nothing that month, then goes on as it was. One action and one look wherever a month's
 * target is shown: a category's sheet and its row's long press save it at once, with Undo; the Budget
 * calendar and a category's plan keep it among the changes not applied yet. Snooze (Snooze.kt beside
 * PlannerModel.kt) has its rules.
 */

/** Snoozes the [month] of a category's [row], or ends its snooze, at once, with Undo in reach. */
internal fun toggleSnooze(category: JSONObject, row: JSONObject?, month: String, budget: JSONObject, vm: BudgetViewModel, toast: (String, Boolean) -> Unit) {
    val on = Snooze.isOn(row) ?: return
    val said = Words[when {
        on -> R.string.name_is_no_longer_snoozed_for_month
        Snooze.isLoan(row) -> R.string.the_extra_payment_for_name_is_snoozed_for_month
        else -> R.string.name_is_snoozed_for_month
    }, category.text("name"), monthLabel(month)]
    withCurrentBudget(budget, vm) {
        vm.runCommand("workflow", JSONObject().put("action", Snooze.action(category.text("id"), month, !on)), onSuccess = { toast(said, true) })
    }
}

internal fun snoozeIcon(on: Boolean): ImageVector = if (on) Icons.Outlined.WbSunny else Icons.Outlined.Bedtime

/** Snooze, or End snooze while it's [on], in the snooze's own colour. */
@Composable
internal fun SnoozeButton(text: String, on: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier, sides: Dp = 18.dp) {
    OutlinedButton(onClick, modifier.heightIn(min = 46.dp).testTag("snooze"), shape = RoundedCornerShape(23.dp),
        border = BorderStroke(1.dp, ur.snooze.copy(alpha = .35f)), colors = ButtonDefaults.outlinedButtonColors(containerColor = ur.snoozeSoft, contentColor = ur.snooze),
        contentPadding = PaddingValues(horizontal = sides)) {
        Icon(snoozeIcon(on), null, Modifier.size(19.dp))
        Spacer(Modifier.width(8.dp))
        Text(text, fontWeight = FontWeight.SemiBold)
    }
}

/** That a month is snoozed and [until] when it is, with the way out of it ([action]) beside it, or under it where there isn't the room. */
@Composable
internal fun SnoozeNote(until: String, loan: Boolean, bills: Boolean, modifier: Modifier = Modifier, action: (@Composable () -> Unit)? = null) {
    val words = @Composable {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(38.dp).clip(CircleShape).background(ur.snooze.copy(alpha = .16f)), contentAlignment = Alignment.Center) {
                Icon(Icons.Filled.Bedtime, null, Modifier.size(20.dp), tint = ur.snooze)
            }
            Spacer(Modifier.width(12.dp))
            Column(Modifier.semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(stringResource(if (loan) R.string.extra_payment_snoozed_until_month else R.string.snoozed_until_month, monthLabel(until)),
                    style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.SemiBold, color = ur.text)
                Text(stringResource(Snooze.detail(loan, bills)),
                    style = MaterialTheme.typography.bodySmall, color = ur.text2)
            }
        }
    }
    Box(modifier.fillMaxWidth().background(ur.snoozeSoft).padding(horizontal = 16.dp, vertical = 12.dp).testTag("snoozed")) {
        if (action == null) words() else BesideOrUnder(Modifier.fillMaxWidth(), start = words, end = action)
    }
}

/** That a category's month is snoozed and [until] when it is, under its Available. */
@Composable
internal fun SnoozedPill(until: String, loan: Boolean, bills: Boolean, modifier: Modifier = Modifier) {
    Column(modifier.semantics(mergeDescendants = true) {}.testTag("snoozed"), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(Modifier.clip(RoundedCornerShape(17.dp)).background(ur.snoozeSoft).padding(horizontal = 12.dp, vertical = 7.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Filled.Bedtime, null, Modifier.size(16.dp), tint = ur.snooze)
            Spacer(Modifier.width(6.dp))
            Text(stringResource(if (loan) R.string.extra_payment_snoozed_until_month else R.string.snoozed_until_month, monthLabel(until)),
                color = ur.snooze, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold)
        }
        Text(stringResource(Snooze.detail(loan, bills)),
            style = MaterialTheme.typography.bodySmall, color = ur.muted, textAlign = TextAlign.Center)
    }
}
