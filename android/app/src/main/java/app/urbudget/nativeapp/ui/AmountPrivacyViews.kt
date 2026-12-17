package app.urbudget.nativeapp.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Visibility
import androidx.compose.material.icons.outlined.VisibilityOff
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.Money
import app.urbudget.nativeapp.R

/*
 * Hide amounts in the app (F16, Request 54): the composables that go with AmountPrivacy.
 *
 * Masked, revealed and accessible, in use:
 *
 *     // An amount: "•••" while hidden, read by TalkBack as "Amount hidden".
 *     MaskedAmount(cents, currency)
 *
 *     // A card the engine wrote, figures in its words: kept off the screen whole, with its eye.
 *     val reveal = rememberAmountReveal()
 *     MaskedBlock(reveal, stringResource(R.string.privacy_card_hidden), stringResource(R.string.privacy_show_card)) {
 *         CardBody()   // inside, LocalAmountsRevealed.current is true: write amounts with revealedMoney()
 *     }
 *
 *     // A chart of amounts: nothing of its shape while they're hidden.
 *     if (concealChart(model.tickLabels)) ConcealedChart(height) else ColumnChart(model)
 *
 *     // Before real figures leave the app (a copy, a share, an export):
 *     val realValues = rememberRealValues()
 *     Button({ realValues.ask(RealValues.Copy) { clipboard.setText(text) } }) { … }
 *     realValues.Host()
 */

/** A reveal above this composable holds: its amounts are written exactly ([revealedMoney]). */
internal val LocalAmountsRevealed = compositionLocalOf { false }

/** A reveal one composable holds: shown until it's hidden again or every reveal ends ([AmountPrivacy.remask]). */
@Stable
internal class AmountReveal {
    private var at by mutableStateOf<Int?>(null)
    val revealed: Boolean get() = AmountPrivacy.hidden && at != null && at == AmountPrivacy.epoch
    fun reveal() { at = AmountPrivacy.epoch }
    fun hide() { at = null }
    fun toggle() { if (revealed) hide() else reveal() }
}

@Composable
internal fun rememberAmountReveal(): AmountReveal = remember { AmountReveal() }

/** [Money.format], following a reveal above ([LocalAmountsRevealed]). */
@Composable
internal fun revealedMoney(cents: Long, currency: String): String =
    if (LocalAmountsRevealed.current) Money.exact(cents, currency) else Money.format(cents, currency)

/** Whether amounts are hidden here: the setting, unless a reveal above holds. */
@Composable
internal fun amountsMasked(): Boolean = AmountPrivacy.hidden && !LocalAmountsRevealed.current

/** An amount as text, read by TalkBack as "Amount hidden" while it's masked. */
@Composable
internal fun MaskedAmount(cents: Long, currency: String, modifier: Modifier = Modifier) {
    val masked = amountsMasked()
    val hidden = stringResource(R.string.privacy_amount_hidden)
    Text(if (masked) AmountPrivacy.MASK else Money.exact(cents, currency),
        if (masked) modifier.clearAndSetSemantics { contentDescription = hidden } else modifier)
}

/** The eye beside hidden amounts, the inline icon button the assistant's notices use: only while they're hidden. */
@Composable
internal fun AmountRevealButton(reveal: AmountReveal, show: String = stringResource(R.string.privacy_show_amounts),
                                hide: String = stringResource(R.string.privacy_hide_amounts)) {
    if (!AmountPrivacy.hidden) return
    IconButton({ reveal.toggle() }) {
        Icon(if (reveal.revealed) Icons.Outlined.VisibilityOff else Icons.Outlined.Visibility, if (reveal.revealed) hide else show, tint = ur.muted)
    }
}

/**
 * Text with figures in its words, as the engine or the assistant wrote it: while amounts are hidden,
 * kept off the screen whole (never filtered), with its eye.
 */
@Composable
internal fun MaskedBlock(reveal: AmountReveal, label: String, show: String, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    when {
        !AmountPrivacy.hidden || LocalAmountsRevealed.current -> content()
        reveal.revealed -> Column(modifier) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) { AmountRevealButton(reveal, show) }
            CompositionLocalProvider(LocalAmountsRevealed provides true) { content() }
        }
        else -> Row(modifier.fillMaxWidth().heightIn(min = 40.dp), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(AmountPrivacy.MASK, Modifier.clearAndSetSemantics { }, color = ur.muted)
            Text(label, Modifier.weight(1f), color = ur.muted, fontSize = 13.sp)
            AmountRevealButton(reveal, show)
        }
    }
}

/** Whether a chart with these axis labels is one of amounts while they're hidden (its labels are masks). */
internal fun concealChart(labels: List<String>): Boolean = AmountPrivacy.hidden && labels.any { it == AmountPrivacy.MASK }

/** In place of a chart while amounts are hidden: its room kept, nothing of its shape or figures. */
@Composable
internal fun ConcealedChart(height: Dp, modifier: Modifier = Modifier) {
    val label = stringResource(R.string.privacy_chart_hidden)
    Box(modifier.fillMaxWidth().heightIn(min = height).clip(RoundedCornerShape(12.dp)).background(ur.surface2)
        .semantics { contentDescription = label; role = Role.Image }, contentAlignment = Alignment.Center) {
        Text(label, Modifier.padding(16.dp).clearAndSetSemantics { }, color = ur.muted, fontSize = 13.sp, textAlign = TextAlign.Center)
    }
}

/** What leaves the app with real figures while amounts are hidden. */
internal enum class RealValues(val title: Int, val message: Int, val action: Int) {
    Copy(R.string.privacy_copy_title, R.string.privacy_copy_message, R.string.privacy_copy),
    Share(R.string.privacy_share_title, R.string.privacy_share_message, R.string.privacy_share),
    Export(R.string.privacy_export_title, R.string.privacy_export_message, R.string.privacy_export),
}

/** Asks before real figures leave the app while amounts are hidden; without hidden amounts the action just runs. */
@Stable
internal class RealValuesAsk {
    private var asking by mutableStateOf<Pair<RealValues, () -> Unit>?>(null)

    fun ask(kind: RealValues, run: () -> Unit) {
        if (AmountPrivacy.hidden) asking = kind to run else run()
    }

    @Composable
    fun Host() {
        val (kind, run) = asking ?: return
        AlertDialog(onDismissRequest = { asking = null }, title = { Text(stringResource(kind.title)) },
            text = { Text(stringResource(kind.message)) },
            confirmButton = { TextButton({ asking = null; run() }) { Text(stringResource(kind.action)) } },
            dismissButton = { TextButton({ asking = null }) { Text(stringResource(R.string.common_cancel)) } })
    }
}

@Composable
internal fun rememberRealValues(): RealValuesAsk = remember { RealValuesAsk() }

/**
 * The plain cover over the app while amounts are hidden and it isn't in front: drawn as it pauses,
 * so the picture the recents screen keeps on older Android shows nothing of the budget (from
 * Android 13, MainActivity also turns the recents picture off while amounts are hidden).
 */
@Composable
internal fun AmountPrivacyCover() {
    Box(Modifier.fillMaxSize().background(ur.bg).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
        Box(Modifier.size(56.dp).clip(RoundedCornerShape(16.dp)).background(ur.accent))
    }
}
