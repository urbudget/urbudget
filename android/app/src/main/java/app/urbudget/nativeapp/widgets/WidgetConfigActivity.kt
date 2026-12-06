package app.urbudget.nativeapp.widgets

import android.appwidget.AppWidgetManager
import android.content.Intent
import android.os.Bundle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.appcompat.app.AppCompatActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.lifecycleScope
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.ui.UrBudgetTheme
import app.urbudget.nativeapp.ui.ur
import kotlinx.coroutines.launch

/**
 * Chooses what a placed widget shows: Left to spend's and Target's category (or Automatic), how
 * Envelopes picks its rows and Safe to spend its categories, and Accounts' one account. Android
 * opens it when the widget is placed and from the widget's long-press menu; the categories and
 * accounts come from the widget file, so it works before the app is opened again.
 */
class WidgetConfigActivity : AppCompatActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val widgetId = intent?.extras?.getInt(AppWidgetManager.EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID) ?: AppWidgetManager.INVALID_APPWIDGET_ID
        // Closing without a choice leaves the widget on Automatic (or Needs attention first): it's never left unplaced.
        setResult(RESULT_OK, Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, widgetId))
        if (widgetId == AppWidgetManager.INVALID_APPWIDGET_ID) return finish()
        val provider = AppWidgetManager.getInstance(this).getAppWidgetInfo(widgetId)?.provider?.className.orEmpty()
        val kind = UrWidgets.receiver(provider)
        val data = WidgetData.parse(WidgetRefresher.read(this))
        val prefs = WidgetPrefs(this)
        fun done() {
            lifecycleScope.launch {
                // The widget reads its choice again, whether it's being drawn right now or not.
                WidgetTicks.bump()
                if (kind != null) UrWidgets.redraw(applicationContext, kind)
                finish()
            }
        }
        val title = when (kind) {
            EnvelopesReceiver::class -> R.string.widget_envelopes_name
            GoalReceiver::class -> R.string.widget_target_name
            SafeToSpendReceiver::class -> R.string.widget_safe_name
            AccountsReceiver::class -> R.string.tab_accounts
            else -> R.string.widget_left_name
        }
        setContent {
            UrBudgetTheme {
                Surface(Modifier.fillMaxSize(), color = ur.bg) {
                    Column(Modifier.fillMaxSize().systemBarsPadding().padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        Text(stringResource(title), style = MaterialTheme.typography.headlineSmall, color = ur.text)
                        if (data == null) {
                            Text(stringResource(R.string.widget_open_to_start), color = ur.text2)
                            Button({ finish() }) { Text(stringResource(R.string.common_done)) }
                        } else when (kind) {
                            EnvelopesReceiver::class -> EnvelopesChoice(data, prefs.envelopes(widgetId)) { prefs.setEnvelopes(widgetId, it); done() }
                            SafeToSpendReceiver::class -> SafeChoices(data, prefs.safe(widgetId)) { prefs.setSafe(widgetId, it); done() }
                            AccountsReceiver::class -> AccountChoice(data, prefs.account(widgetId)) { prefs.setAccount(widgetId, it); done() }
                            // Targets first: they're what the ring is for, though any category may be picked.
                            GoalReceiver::class -> CategoryChoice(data.categories.filter { it.ordinary }.sortedByDescending { it.hasTarget },
                                R.string.widget_goal_automatic_detail, prefs.category(widgetId)) { prefs.setCategory(widgetId, it); done() }
                            else -> CategoryChoice(data.categories.filter { it.ordinary }, R.string.widget_automatic_detail, prefs.category(widgetId)) {
                                prefs.setCategory(widgetId, it); done()
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Choice(title: String, subtitle: String?, chosen: Boolean, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(if (chosen) ur.accentSoft else ur.surface).clickable(onClick = onClick)
        .padding(horizontal = 14.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(title, color = ur.text, fontWeight = FontWeight.Medium)
            if (subtitle != null) Text(subtitle, color = ur.muted, style = MaterialTheme.typography.bodySmall)
        }
        if (chosen) Text("✓", color = ur.accent, fontWeight = FontWeight.Bold)
    }
}

@Composable
private fun CategoryChoice(shown: List<WidgetCategory>, automatic: Int, chosen: String?, pick: (String?) -> Unit) {
    LazyColumn(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        item { Choice(stringResource(R.string.widget_automatic), stringResource(automatic), chosen == null) { pick(null) } }
        items(shown, key = { it.id }) { c -> Choice(c.name, c.group, chosen == c.id) { pick(c.id) } }
    }
}

/** Accounts' one account (its small size): the first cash account unless one is picked. */
@Composable
private fun AccountChoice(data: WidgetData, chosen: String?, pick: (String?) -> Unit) {
    LazyColumn(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        item { Choice(stringResource(R.string.widget_automatic), stringResource(R.string.widget_account_automatic_detail), chosen == null) { pick(null) } }
        items(data.accounts, key = { it.id }) { a ->
            val kind = when (a.kind) { "credit" -> R.string.account_kind_credit; "tracking" -> R.string.account_kind_tracking; else -> R.string.account_kind_cash }
            Choice(a.name, stringResource(kind), chosen == a.id) { pick(a.id) }
        }
    }
}

/** Safe to spend's categories: everyday spending as the budget marks it, ones chosen, or one group. */
@Composable
private fun SafeChoices(data: WidgetData, saved: SafeChoice, save: (SafeChoice) -> Unit) {
    var mode by remember { mutableStateOf(saved.mode) }
    var chosen by remember { mutableStateOf(saved.categories) }
    var group by remember { mutableStateOf(saved.group.ifEmpty { data.groups.firstOrNull().orEmpty() }) }
    Column(verticalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxHeight()) {
        Choice(stringResource(R.string.widget_safe_everyday), stringResource(R.string.widget_safe_everyday_detail), mode == SafeChoice.EVERYDAY) { mode = SafeChoice.EVERYDAY }
        Choice(stringResource(R.string.widget_safe_chosen), null, mode == SafeChoice.CHOSEN) { mode = SafeChoice.CHOSEN }
        Choice(stringResource(R.string.widget_mode_group), null, mode == SafeChoice.GROUP) { mode = SafeChoice.GROUP }
        LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            if (mode == SafeChoice.CHOSEN) items(data.categories.filter { it.ordinary }, key = { it.id }) { c ->
                val on = c.id in chosen
                Choice(c.name, c.group, on) { chosen = if (on) chosen - c.id else chosen + c.id }
            }
            if (mode == SafeChoice.GROUP) items(data.groups, key = { it }) { g -> Choice(g, null, g == group) { group = g } }
        }
        Button({ save(SafeChoice(mode, chosen, group)) }, Modifier.fillMaxWidth(), enabled = mode != SafeChoice.CHOSEN || chosen.isNotEmpty()) {
            Text(stringResource(R.string.common_done))
        }
    }
}

@Composable
private fun EnvelopesChoice(data: WidgetData, saved: EnvelopeChoice, save: (EnvelopeChoice) -> Unit) {
    var mode by remember { mutableStateOf(saved.mode) }
    var pinned by remember { mutableStateOf(saved.pinned) }
    var group by remember { mutableStateOf(saved.group.ifEmpty { data.groups.firstOrNull().orEmpty() }) }
    Column(verticalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxHeight()) {
        Choice(stringResource(R.string.widget_mode_attention), stringResource(R.string.widget_mode_attention_detail), mode == EnvelopeChoice.ATTENTION) { mode = EnvelopeChoice.ATTENTION }
        Choice(stringResource(R.string.widget_mode_pinned), stringResource(R.string.widget_mode_pinned_detail), mode == EnvelopeChoice.PINNED) { mode = EnvelopeChoice.PINNED }
        Choice(stringResource(R.string.widget_mode_group), null, mode == EnvelopeChoice.GROUP) { mode = EnvelopeChoice.GROUP }
        LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            if (mode == EnvelopeChoice.PINNED) items(data.categories.filter { it.ordinary }, key = { it.id }) { c ->
                val on = c.id in pinned
                Choice(c.name, c.group, on) { pinned = if (on) pinned - c.id else if (pinned.size < 6) pinned + c.id else pinned }
            }
            if (mode == EnvelopeChoice.GROUP) items(data.groups, key = { it }) { g -> Choice(g, null, g == group) { group = g } }
        }
        Button({ save(EnvelopeChoice(mode, pinned, group)) }, Modifier.fillMaxWidth(), enabled = mode != EnvelopeChoice.PINNED || pinned.isNotEmpty()) {
            Text(stringResource(R.string.common_done))
        }
    }
}
