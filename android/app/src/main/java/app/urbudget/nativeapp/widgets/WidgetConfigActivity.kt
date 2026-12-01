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
import androidx.glance.appwidget.GlanceAppWidgetManager
import androidx.lifecycle.lifecycleScope
import app.urbudget.nativeapp.R
import app.urbudget.nativeapp.ui.UrBudgetTheme
import app.urbudget.nativeapp.ui.ur
import kotlinx.coroutines.launch

/**
 * Chooses what a placed widget shows: Left to spend's category (or Automatic), and how Envelopes
 * picks its rows. Android opens it when the widget is placed and from the widget's long-press
 * menu; the categories come from the widget file, so it works before the app is opened again.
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
        val envelopes = provider.endsWith("EnvelopesReceiver")
        val data = WidgetData.parse(WidgetRefresher.read(this))
        val prefs = WidgetPrefs(this)
        fun done() {
            lifecycleScope.launch {
                runCatching {
                    val glanceId = GlanceAppWidgetManager(this@WidgetConfigActivity).getGlanceIdBy(widgetId)
                    (if (envelopes) EnvelopesWidget() else LeftToSpendWidget()).update(this@WidgetConfigActivity, glanceId)
                }
                finish()
            }
        }
        setContent {
            UrBudgetTheme {
                Surface(Modifier.fillMaxSize(), color = ur.bg) {
                    Column(Modifier.fillMaxSize().systemBarsPadding().padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        Text(stringResource(if (envelopes) R.string.widget_envelopes_name else R.string.widget_left_name), style = MaterialTheme.typography.headlineSmall, color = ur.text)
                        if (data == null) {
                            Text(stringResource(R.string.widget_open_to_start), color = ur.text2)
                            Button({ finish() }) { Text(stringResource(R.string.common_done)) }
                        } else if (envelopes) EnvelopesChoice(data, prefs.envelopes(widgetId)) { prefs.setEnvelopes(widgetId, it); done() }
                        else CategoryChoice(data, prefs.category(widgetId)) { prefs.setCategory(widgetId, it); done() }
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
private fun CategoryChoice(data: WidgetData, chosen: String?, pick: (String?) -> Unit) {
    val shown = data.categories.filter { it.everyday }
    LazyColumn(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        item { Choice(stringResource(R.string.widget_automatic), stringResource(R.string.widget_automatic_detail), chosen == null) { pick(null) } }
        items(shown, key = { it.id }) { c -> Choice(c.name, c.group, chosen == c.id) { pick(c.id) } }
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
            if (mode == EnvelopeChoice.PINNED) items(data.categories.filter { it.everyday }, key = { it.id }) { c ->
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
