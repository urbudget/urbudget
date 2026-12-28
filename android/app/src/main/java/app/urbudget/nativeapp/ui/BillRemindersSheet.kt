package app.urbudget.nativeapp.ui

import android.Manifest
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material.icons.outlined.NotificationsActive
import androidx.compose.material.icons.outlined.NotificationsNone
import androidx.compose.material.icons.outlined.Schedule
import androidx.compose.material3.Icon
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import app.urbudget.nativeapp.BillLead
import app.urbudget.nativeapp.BillReminders
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R
import java.time.LocalTime
import java.time.format.DateTimeFormatter

/** A time of day as this phone writes it, on its 12- or 24-hour clock, in the interface's language. */
@Composable
internal fun clockText(hour: Int, minute: Int): String {
    val context = LocalContext.current
    val locale = Money.interfaceLocale
    return remember(hour, minute, locale) {
        val pattern = android.text.format.DateFormat.getBestDateTimePattern(locale, if (android.text.format.DateFormat.is24HourFormat(context)) "Hm" else "hm")
        LocalTime.of(hour, minute).format(DateTimeFormatter.ofPattern(pattern, locale))
    }
}

/** Bill reminders on the Scheduled page: what's chosen ("Off", "The day before · 09:00"), and its sheet a tap away. */
@Composable
internal fun BillRemindersRow() {
    val at = LocalPreferences.current.billReminder
    var open by rememberSaveable { mutableStateOf(false) }
    val state = stringResource(at.lead.label)
    ListRow(stringResource(R.string.bill_reminders), Modifier.testTag("bill-reminders"),
        subtitle = if (at.on) Money.joined(listOf(state, clockText(at.hour, at.minute))) else state,
        icon = if (at.on) Icons.Outlined.NotificationsActive else Icons.Outlined.NotificationsNone,
        iconTint = if (at.on) ur.accent else ur.muted, iconFill = if (at.on) ur.accentSoft else ur.zeroSoft, onClick = { open = true })
    if (open) BillRemindersSheet { open = false }
}

/**
 * When the bills' reminders come: off, on the day, the day before or three days before, and the time.
 * Each choice is kept as it's made. Leave to notify is asked for as they're turned on, as the weekly
 * check-in's is; refused, they stay off and it says why under them.
 */
@Composable
private fun BillRemindersSheet(close: () -> Unit) {
    val prefs = LocalPreferences.current
    val context = LocalContext.current
    val at = prefs.billReminder
    var blocked by rememberSaveable { mutableStateOf(false) }
    // Read again as the app comes back: leave to notify may have been given or taken in Settings.
    var allowed by remember { mutableStateOf(BillReminders.allowed(context)) }
    LifecycleResumeEffect(Unit) {
        allowed = BillReminders.allowed(context)
        onPauseOrDispose { }
    }
    // What was chosen, while the phone asks: the sheet may be made again before the answer comes.
    var asking by rememberSaveable { mutableStateOf<String?>(null) }
    val notifications = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        blocked = !granted
        allowed = granted
        if (granted) asking?.let { prefs.chooseBillReminder(context, prefs.billReminder.copy(lead = BillLead.of(it))) }
        asking = null
    }
    fun choose(lead: BillLead) {
        if (lead == BillLead.OFF || allowed) { blocked = false; prefs.chooseBillReminder(context, at.copy(lead = lead)) }
        else { asking = lead.key; notifications.launch(Manifest.permission.POST_NOTIFICATIONS) }
    }
    var picking by rememberSaveable { mutableStateOf(false) }
    UrSheet(close) {
        SheetHeader(stringResource(R.string.bill_reminders), close, null, null)
        Column(Modifier.fillMaxWidth().weight(1f, fill = false).verticalScroll(rememberScrollState()).animateContentSize().padding(horizontal = Gutter).padding(top = 4.dp, bottom = 20.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)) {
            ListCard {
                BillLead.entries.forEachIndexed { index, lead ->
                    val chosen = lead == at.lead
                    ListRow(stringResource(lead.label), Modifier.testTag("bill-lead-${lead.key}").semantics { selected = chosen }, onClick = { choose(lead) }, chevron = false,
                        divider = index < BillLead.entries.lastIndex, trailing = if (chosen) ({ Icon(Icons.Outlined.Check, null, tint = ur.accent) }) else null)
                }
            }
            if (blocked || at.on && !allowed) Notice(stringResource(R.string.guide_reminder_blocked))
            else HelpText(stringResource(R.string.bill_reminders_help), Modifier.padding(horizontal = 4.dp))
            if (at.on) ListCard {
                ListRow(stringResource(R.string.guide_reminder_time), Modifier.testTag("bill-reminder-time"), value = clockText(at.hour, at.minute), icon = Icons.Outlined.Schedule, onClick = { picking = true })
            }
        }
    }
    if (picking) TimePickerSheet(at.hour, at.minute, { hour, minute ->
        picking = false
        if (hour != at.hour || minute != at.minute) prefs.chooseBillReminder(context, at.copy(hour = hour, minute = minute))
    }) { picking = false }
}
