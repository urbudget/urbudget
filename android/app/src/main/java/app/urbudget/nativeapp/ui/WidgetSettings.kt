package app.urbudget.nativeapp.ui

import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.os.Build
import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ReceiptLong
import androidx.compose.material.icons.automirrored.outlined.ShowChart
import androidx.compose.material.icons.automirrored.outlined.ViewList
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import app.urbudget.nativeapp.AssistantController
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.widgets.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

/**
 * Settings › Widgets (docs/plans/2026-12-02-widgets.md §5): the widgets to add, which nudges they
 * show (worked out on the phone), the assistant's part (once it's connected, all off until turned
 * on), whether figures show at all, and whose colours they wear.
 */
/** Search's anchor on the Widgets page: the nudges, the third item, where Due within is. */
internal const val WIDGET_NUDGES = "nudges"

@Composable
internal fun WidgetSettingsScreen() {
    val context = LocalContext.current
    val prefs = remember { WidgetPrefs(context) }
    var settings by remember { mutableStateOf(prefs.settings) }
    val assistant: AssistantController = viewModel()
    val status by assistant.state.collectAsStateWithLifecycle()
    val connected = status.status?.optBoolean("ready") == true
    val scope = rememberCoroutineScope()
    fun change(next: WidgetSettings) {
        val noteTurnedOn = next.weeklyNote && !settings.weeklyNote
        settings = next; prefs.settings = next
        // The widgets are drawn again, and a shopping run's notification posted again, with these.
        WidgetRefresher.request(context, 300)
        // Turned on: this week's note is asked for now, rather than next Sunday.
        if (noteTurnedOn) scope.launch(Dispatchers.IO) { runCatching { WeeklyNote.maybeAsk(context.applicationContext) } }
    }
    val manager = remember { AppWidgetManager.getInstance(context) }
    val canPin = remember { Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && manager.isRequestPinAppWidgetSupported }
    val kinds = listOf(
        Triple(R.string.widget_left_name, R.string.widget_left_description, LeftToSpendReceiver::class.java) to Icons.Outlined.Savings,
        Triple(R.string.widget_envelopes_name, R.string.widget_envelopes_description, EnvelopesReceiver::class.java) to Icons.AutoMirrored.Outlined.ViewList,
        Triple(R.string.widget_unassigned_name, R.string.widget_unassigned_description, UnassignedReceiver::class.java) to Icons.Outlined.AccountBalanceWallet,
        Triple(R.string.widget_quick_name, R.string.widget_quick_description, QuickAddReceiver::class.java) to Icons.Outlined.AddCircleOutline,
        Triple(R.string.widget_coming_up, R.string.widget_coming_up_description, ComingUpReceiver::class.java) to Icons.Outlined.Event,
        Triple(R.string.widget_month_name, R.string.widget_month_description, MonthReceiver::class.java) to Icons.AutoMirrored.Outlined.ShowChart,
        Triple(R.string.widget_needs_you, R.string.widget_needs_you_description, NeedsYouReceiver::class.java) to Icons.Outlined.NotificationsActive,
        Triple(R.string.widget_ask_name, R.string.widget_ask_description, AskReceiver::class.java) to Icons.Outlined.AutoAwesome,
        Triple(R.string.widget_assistant_name, R.string.widget_assistant_description, AssistantReceiver::class.java) to Icons.Outlined.AutoAwesome,
        Triple(R.string.sms_title, R.string.widget_bank_description, BankMessagesReceiver::class.java) to Icons.Outlined.Sms,
        Triple(R.string.widget_spending_name, R.string.widget_spending_description, SpendingReceiver::class.java) to Icons.Outlined.Payments,
        Triple(R.string.widget_spending_texts_name, R.string.widget_spending_texts_description, SpendingTextsReceiver::class.java) to Icons.Outlined.Sms,
        Triple(R.string.widget_safe_name, R.string.widget_safe_description, SafeToSpendReceiver::class.java) to Icons.Outlined.Shield,
        Triple(R.string.widget_next_bill, R.string.widget_next_bill_description, NextBillReceiver::class.java) to Icons.AutoMirrored.Outlined.ReceiptLong,
        Triple(R.string.widget_calendar_name, R.string.widget_calendar_description, BillCalendarReceiver::class.java) to Icons.Outlined.CalendarMonth,
        Triple(R.string.widget_payday_name, R.string.widget_payday_description, PaydayReceiver::class.java) to Icons.Outlined.Today,
        Triple(R.string.tab_accounts, R.string.widget_accounts_description, AccountsReceiver::class.java) to Icons.Outlined.AccountBalance,
        Triple(R.string.widget_recent_name, R.string.widget_recent_description, RecentReceiver::class.java) to Icons.Outlined.History,
        Triple(R.string.widget_keypad_name, R.string.widget_keypad_description, KeypadReceiver::class.java) to Icons.Outlined.Dialpad,
        Triple(R.string.widget_usual_name, R.string.widget_usual_description, TheUsualReceiver::class.java) to Icons.Outlined.Repeat,
        Triple(R.string.widget_target_name, R.string.widget_target_description, GoalReceiver::class.java) to Icons.Outlined.TrackChanges,
        Triple(R.string.widget_pace_name, R.string.widget_pace_description, PaceReceiver::class.java) to Icons.Outlined.Speed,
        Triple(R.string.widget_no_spend_name, R.string.widget_no_spend_description, NoSpendReceiver::class.java) to Icons.Outlined.EventAvailable,
        Triple(R.string.widget_runway_name, R.string.widget_runway_description, RunwayReceiver::class.java) to Icons.Outlined.HourglassEmpty,
        Triple(R.string.widget_this_week, R.string.widget_week_description, ThisWeekReceiver::class.java) to Icons.Outlined.AutoAwesome,
    )
    // Search's "Due within" (Request 57): the nudges it belongs to scrolled to the top once, then the page is the person's.
    val list = androidx.compose.foundation.lazy.rememberLazyListState()
    val anchors = LocalPageAnchor.current
    LaunchedEffect(anchors?.key) {
        if (anchors?.take(app.urbudget.nativeapp.search.SearchRoutes.WIDGETS) != WIDGET_NUDGES) return@LaunchedEffect
        withFrameNanos { }
        list.scrollToItem(2)
    }
    PageList(Modifier.fillMaxSize(), state = list, contentPadding = PaddingValues(start = Gutter, end = Gutter, top = 4.dp, bottom = DockRoom), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item { SectionTitle(stringResource(R.string.widget_add_title), stringResource(if (canPin) R.string.widget_add_detail else R.string.widget_add_detail_manual)) }
        item {
            ListCard {
                kinds.forEachIndexed { index, (kind, icon) ->
                    val (name, detail, receiver) = kind
                    ListRow(stringResource(name), subtitle = stringResource(detail), icon = icon as ImageVector, divider = index < kinds.lastIndex,
                        onClick = if (canPin) ({ runCatching { manager.requestPinAppWidget(ComponentName(context, receiver), null, null) } }) else null)
                }
            }
        }
        item { SectionTitle(stringResource(R.string.widget_nudges_title), stringResource(R.string.widget_nudges_detail)) }
        item {
            ListCard {
                SwitchRow(stringResource(R.string.widget_set_overspent), settings.overspent, { change(settings.copy(overspent = it)) }, divider = true)
                SwitchRow(stringResource(R.string.widget_set_bills), settings.bills, { change(settings.copy(bills = it)) },
                    subtitle = pluralStringResource(R.plurals.widget_set_bills_detail, settings.billDays, settings.billDays.toString()), divider = true)
                BillWindowRow(settings.billDays, settings.bills) { change(settings.copy(billDays = it)) }
                SwitchRow(stringResource(R.string.widget_set_needs_category), settings.needsCategory, { change(settings.copy(needsCategory = it)) }, divider = true)
                SwitchRow(stringResource(R.string.widget_set_running_out), settings.runningOut, { change(settings.copy(runningOut = it)) },
                    subtitle = stringResource(R.string.widget_set_running_out_detail), divider = true)
                SwitchRow(stringResource(R.string.widget_set_new_month), settings.newMonth, { change(settings.copy(newMonth = it)) }, divider = true)
                SwitchRow(stringResource(R.string.widget_set_bank_texts), settings.bankTexts, { change(settings.copy(bankTexts = it)) })
            }
        }
        if (connected) {
            item { SectionTitle(stringResource(R.string.widget_assistant_title), stringResource(R.string.widget_assistant_detail)) }
            item {
                ListCard {
                    SwitchRow(stringResource(R.string.widget_set_ask), settings.askAboutNudges, { change(settings.copy(askAboutNudges = it)) },
                        subtitle = stringResource(R.string.widget_set_ask_detail), divider = true)
                    SwitchRow(stringResource(R.string.widget_set_note), settings.weeklyNote, { change(settings.copy(weeklyNote = it)) },
                        subtitle = stringResource(R.string.widget_set_note_detail), divider = true)
                    SwitchRow(stringResource(R.string.widget_set_waiting), settings.waiting, { change(settings.copy(waiting = it)) },
                        subtitle = stringResource(R.string.widget_set_waiting_detail))
                }
            }
        }
        item { SectionTitle(stringResource(R.string.settings_privacy_data)) }
        item {
            ListCard {
                SwitchRow(stringResource(R.string.widget_set_no_amounts), settings.noAmounts, { change(settings.copy(noAmounts = it)) },
                    subtitle = stringResource(R.string.widget_set_no_amounts_detail))
            }
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            item { SectionTitle(stringResource(R.string.widget_colours_title), stringResource(R.string.widget_colours_detail)) }
            item {
                Segmented(listOf("urbudget" to stringResource(R.string.widget_colours_own), "wallpaper" to stringResource(R.string.widget_colours_wallpaper)),
                    if (settings.wallpaper) "wallpaper" else "urbudget", { change(settings.copy(wallpaper = it == "wallpaper")) })
            }
        }
    }
}

/**
 * How far ahead a short bill warns, under the switch it belongs to: 3, 7 or 14 days from a menu, as the
 * transaction form's Repeat picks from one. Greyed, and not opened, while bill nudges are off.
 */
@Composable
private fun BillWindowRow(days: Int, enabled: Boolean, choose: (Int) -> Unit) {
    var menu by remember { mutableStateOf(false) }
    Box {
        ListRow(stringResource(R.string.widget_set_bill_days), value = pluralStringResource(R.plurals.widget_days, days, days.toString()),
            titleColor = if (enabled) ur.text else ur.muted, valueColor = if (enabled) ur.text else ur.muted,
            // A chevron, as the Learn reminder's day and time rows: the value opens a menu. Kept while
            // it's off (dimmed with the row), so the value doesn't jump sideways as bills are switched.
            onClick = if (enabled) ({ menu = true }) else null, chevron = true, divider = true)
        UrMenu(menu, { menu = false }) {
            WidgetSettings.BILL_DAYS.forEach { option ->
                UrMenuItem(text = { Text(pluralStringResource(R.plurals.widget_days, option, option.toString())) },
                    trailingIcon = if (option == days) ({ Icon(Icons.Outlined.Check, null, tint = ur.accent) }) else null,
                    onClick = { menu = false; if (option != days) choose(option) })
            }
        }
    }
}
